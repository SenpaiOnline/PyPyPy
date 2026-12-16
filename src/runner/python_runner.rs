use crate::py::types::PyArg;
use crate::runner::env::resolve_python_env;
use crate::runner::process::{configure_command, kill_process_tree};
use crate::runner::stream::stream_pipe;
use serde::Deserialize;
use serde_json::json;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread::{self, JoinHandle};
use tempfile::NamedTempFile;
use tracing::{debug, error, info, warn};

const BOOTSTRAP_SCRIPT: &str = include_str!("bootstrap.py");

#[derive(Debug)]
pub(crate) enum RunnerMessage {
    Stdout(String),
    Result(String),
}

#[derive(Default, Debug)]
pub(crate) struct PythonRunner {
    state: RunnerState,
}

#[derive(Debug)]
struct ActiveRun {
    pid: u32,
    tree_alive: bool,
    child: Option<Child>,
    exit_status: Option<ExitStatus>,
    receiver: Receiver<RunnerMessage>,
    io_handle: Option<JoinHandle<()>>,
    result_file: NamedTempFile,
}

impl Drop for ActiveRun {
    fn drop(&mut self) {
        if self.tree_alive {
            let _ = kill_process_tree(self.pid, self.child.as_mut());
        }
        if let Some(child) = &mut self.child {
            let _ = child.wait();
        }
    }
}

#[derive(Default, Debug)]
enum RunnerState {
    #[default]
    Idle,
    Running(ActiveRun),
    Cancelling(ActiveRun),
    Failed(String),
}

#[derive(Deserialize)]
enum ExecutionOutcome {
    #[serde(rename = "ok")]
    Ok(String),
    #[serde(rename = "err")]
    Err(String),
}

impl PythonRunner {
    #[cfg(test)]
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn is_running(&self) -> bool {
        matches!(self.state, RunnerState::Running(_))
    }

    pub(crate) fn is_cancelling(&self) -> bool {
        matches!(self.state, RunnerState::Cancelling(_))
    }

    pub(crate) fn is_active(&self) -> bool {
        !matches!(self.state, RunnerState::Idle)
    }

    pub(crate) fn cancel(&mut self) {
        if let RunnerState::Running(mut run) = std::mem::take(&mut self.state) {
            debug!(
                from = "Running",
                to = "Cancelling",
                "Runner state transition"
            );
            if run.tree_alive
                && let Err(e) = kill_process_tree(run.pid, run.child.as_mut())
            {
                warn!("Failed to kill Python process tree: {e}");
            }
            self.state = RunnerState::Cancelling(run);
        }
    }

    pub(crate) fn execute(
        &mut self,
        function_name: impl Into<String>,
        absolute_module_path: PathBuf,
        argument_inputs: Vec<PyArg>,
    ) {
        if self.is_active() {
            warn!("Tried to execute a function while runner was already active");
            return;
        }

        let function_name = function_name.into();
        match spawn_run(&function_name, &absolute_module_path, &argument_inputs) {
            Ok(run) => self.state = RunnerState::Running(run),
            Err(e) => {
                error!("Failed to spawn Python runner: {e}");
                self.state = RunnerState::Failed(format!("Failed to start Python: {e}"));
            }
        }
    }

    pub(crate) fn poll_messages(&mut self) -> Vec<RunnerMessage> {
        let mut messages = Vec::new();

        if matches!(self.state, RunnerState::Failed(_)) {
            if let RunnerState::Failed(err) = std::mem::take(&mut self.state) {
                messages.push(RunnerMessage::Result(err));
            }
            return messages;
        }

        let is_finished = match &mut self.state {
            RunnerState::Running(run) | RunnerState::Cancelling(run) => {
                while let Ok(msg) = run.receiver.try_recv() {
                    messages.push(msg);
                }

                if let Some(child) = &mut run.child {
                    match child.try_wait() {
                        Ok(Some(status)) => {
                            run.exit_status = Some(status);
                            run.child = None;
                        }
                        Ok(None) => {}
                        Err(e) => {
                            error!("Failed polling Python child process: {e}");
                            run.child = None;
                        }
                    }
                }

                let finished =
                    run.child.is_none() && run.io_handle.as_ref().is_none_or(JoinHandle::is_finished);
                if finished {
                    run.tree_alive = false;
                }
                finished
            }
            RunnerState::Idle | RunnerState::Failed(_) => false,
        };

        if is_finished {
            match std::mem::take(&mut self.state) {
                RunnerState::Running(run) => finalize_run(run, false, &mut messages),
                RunnerState::Cancelling(run) => finalize_run(run, true, &mut messages),
                RunnerState::Idle | RunnerState::Failed(_) => {}
            }
        }

        messages
    }
}

fn spawn_run(
    function_name: &str,
    script_path: &Path,
    args: &[PyArg],
) -> std::io::Result<ActiveRun> {
    let result_file = NamedTempFile::new()?;
    let (python_bin, working_dir) = resolve_python_env(script_path);

    debug!(
        python = %python_bin.display(),
        cwd = %working_dir.display(),
        function_name,
        "Spawning Python subprocess"
    );

    // `-B` avoids polluting user script folders with `__pycache__` and prevents stale `.pyc` hits when files change within the same integer-second mtime.
    let mut cmd = Command::new(python_bin);
    cmd.args(["-B", "-u", "-c", BOOTSTRAP_SCRIPT])
        .current_dir(working_dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    configure_command(&mut cmd);

    let mut child = cmd.spawn()?;
    let pid = child.id();
    let mut stdin = child.stdin.take().expect("stdin was piped");
    let stdout = child.stdout.take().expect("stdout was piped");
    let stderr = child.stderr.take().expect("stderr was piped");

    let payload = json!({
        "script_path": script_path,
        "function_name": function_name,
        "args": args.iter().map(PyArg::to_json).collect::<Vec<_>>(),
        "result_path": result_file.path(),
    })
    .to_string();

    // Write asynchronously so payloads larger than the OS pipe buffer cannot deadlock before Python reads stdin.
    thread::spawn(move || {
        let _ = stdin.write_all(payload.as_bytes());
    });

    let (tx, receiver) = mpsc::channel();
    let io_handle = thread::spawn(move || {
        thread::scope(|s| {
            s.spawn(|| stream_pipe(stdout, &tx));
            s.spawn(|| stream_pipe(stderr, &tx));
        });
    });

    Ok(ActiveRun {
        pid,
        tree_alive: true,
        child: Some(child),
        exit_status: None,
        receiver,
        io_handle: Some(io_handle),
        result_file,
    })
}

fn finalize_run(mut run: ActiveRun, cancelled: bool, messages: &mut Vec<RunnerMessage>) {
    if let Some(handle) = run.io_handle.take()
        && let Err(e) = handle.join()
    {
        error!("Output reader thread panicked: {e:?}");
    }
    while let Ok(msg) = run.receiver.try_recv() {
        messages.push(msg);
    }

    let result = if cancelled {
        info!("Python script execution was cancelled.");
        "Execution cancelled".to_owned()
    } else {
        read_outcome(run.result_file.path(), run.exit_status)
    };
    messages.push(RunnerMessage::Result(result));
}

fn read_outcome(result_path: &Path, status: Option<ExitStatus>) -> String {
    if let Ok(raw) = fs::read_to_string(result_path)
        && !raw.is_empty()
        && let Ok(outcome) = serde_json::from_str::<ExecutionOutcome>(&raw)
    {
        return match outcome {
            ExecutionOutcome::Ok(val) => val,
            ExecutionOutcome::Err(err) => err,
        };
    }

    match status {
        Some(s) => format!("Python process exited without result ({s})"),
        None => "Python process terminated unexpectedly".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use num_bigint::BigInt;
    use std::time::{Duration, Instant};
    use tempfile::{TempDir, tempdir};

    fn write_script(dir: &Path, relative_path: &str, code: &str) -> PathBuf {
        let full_path = dir.join(relative_path);
        fs::create_dir_all(full_path.parent().unwrap()).unwrap();
        fs::write(&full_path, textwrap::dedent(code)).unwrap();
        full_path
    }

    fn create_temp_script(code: &str) -> (TempDir, PathBuf) {
        let dir = tempdir().unwrap();
        let path = write_script(dir.path(), "script.py", code);
        (dir, path)
    }

    fn collect_until_idle(runner: &mut PythonRunner, timeout: Duration) -> (String, Option<String>) {
        let start = Instant::now();
        let mut stdout = String::new();
        let mut result = None;

        while runner.is_active() && start.elapsed() < timeout {
            for msg in runner.poll_messages() {
                match msg {
                    RunnerMessage::Stdout(chunk) => stdout.push_str(&chunk),
                    RunnerMessage::Result(res) => result = Some(res),
                }
            }
            if runner.is_active() {
                thread::sleep(Duration::from_millis(15));
            }
        }

        assert!(!runner.is_active(), "Runner did not become idle within {timeout:?}");
        (stdout, result)
    }

    #[test]
    fn executes_typed_arguments_and_captures_stdout_and_stderr() {
        let (_dir, script) = create_temp_script(
            r#"
            import sys

            def inspect_args(big, ratio, z, raw, items, flag):
                print("out-line")
                print("err-line", file=sys.stderr)
                return f"{type(big).__name__}:{big}|{ratio:.2f}|{z}|{raw.hex()}|{items}|{flag}"
            "#,
        );

        let mut runner = PythonRunner::new();
        let big: BigInt = "123456789012345678901234567890".parse().unwrap();
        runner.execute(
            "inspect_args",
            script,
            vec![
                PyArg::Int(big),
                PyArg::Float(2.5),
                PyArg::Complex(1.0, -3.0),
                PyArg::Bytes(vec![0xca, 0xfe]),
                PyArg::List(vec![PyArg::Str("a".into()), PyArg::Int(7.into())]),
                PyArg::Bool(true),
            ],
        );

        let (output, result) = collect_until_idle(&mut runner, Duration::from_secs(10));
        assert!(output.contains("out-line"));
        assert!(output.contains("err-line"));
        assert_eq!(
            result.as_deref(),
            Some("int:123456789012345678901234567890|2.50|(1-3j)|cafe|['a', 7]|True")
        );
    }

    #[test]
    fn supports_relative_package_imports_and_reloads_edited_dependencies() {
        let dir = tempdir().unwrap();
        write_script(dir.path(), "pkg/__init__.py", "");
        write_script(dir.path(), "pkg/helper.py", "VALUE = 'v1'\n");
        let entry = write_script(
            dir.path(),
            "pkg/sub/__init__.py",
            "",
        );
        let _ = entry;
        let task_script = write_script(
            dir.path(),
            "pkg/sub/tasks.py",
            r#"
            from ..helper import VALUE

            def read_val():
                return VALUE
            "#,
        );

        let mut runner = PythonRunner::new();
        runner.execute("read_val", task_script.clone(), vec![]);
        let (_, res1) = collect_until_idle(&mut runner, Duration::from_secs(10));
        assert_eq!(res1.as_deref(), Some("v1"));

        write_script(dir.path(), "pkg/helper.py", "VALUE = 'v2'\n");
        runner.execute("read_val", task_script, vec![]);
        let (_, res2) = collect_until_idle(&mut runner, Duration::from_secs(10));
        assert_eq!(res2.as_deref(), Some("v2"));
    }

    #[test]
    fn cancels_infinite_loop_and_allows_subsequent_execution() {
        let (_dir1, slow_script) = create_temp_script(
            r#"
            import time

            def spin():
                print("started", flush=True)
                while True:
                    time.sleep(0.05)
            "#,
        );

        let mut runner = PythonRunner::new();
        runner.execute("spin", slow_script, vec![]);

        let start = Instant::now();
        let mut saw_output = false;
        while start.elapsed() < Duration::from_secs(10) && !saw_output {
            for msg in runner.poll_messages() {
                if let RunnerMessage::Stdout(s) = msg
                    && s.contains("started")
                {
                    saw_output = true;
                }
            }
            thread::sleep(Duration::from_millis(15));
        }
        assert!(saw_output, "Expected child process to start and flush stdout");
        assert!(runner.is_running());

        runner.cancel();
        assert!(!runner.is_running());

        let (_, cancel_result) = collect_until_idle(&mut runner, Duration::from_secs(10));
        assert_eq!(cancel_result.as_deref(), Some("Execution cancelled"));

        let (_dir2, fast_script) = create_temp_script(
            r#"
            def quick():
                return "after-cancel"
            "#,
        );
        runner.execute("quick", fast_script, vec![]);
        let (_, next_result) = collect_until_idle(&mut runner, Duration::from_secs(10));
        assert_eq!(next_result.as_deref(), Some("after-cancel"));
    }

    #[test]
    fn reports_python_exceptions_and_abrupt_process_exit() {
        let (_dir, script) = create_temp_script(
            r#"
            import os

            def boom():
                raise ValueError("bad input")

            def hard_crash():
                os._exit(42)
            "#,
        );

        let mut runner = PythonRunner::new();
        runner.execute("boom", script.clone(), vec![]);
        let (_, err_result) = collect_until_idle(&mut runner, Duration::from_secs(10));
        assert!(err_result.unwrap().contains("ValueError: bad input"));

        runner.execute("hard_crash", script, vec![]);
        let (_, crash_result) = collect_until_idle(&mut runner, Duration::from_secs(10));
        assert!(crash_result.unwrap().contains("exited without result"));
    }

    #[test]
    fn supports_builtin_exec_task_kwonly_args_pathlib_none_and_async_functions() {
        let (_dir, script) = create_temp_script(
            r#"
            @exec_task(display_name="Zero Import Task")
            async def run_job(target: FilePath, p, *, limit=None, force=False):
                return f"{target}|{type(p).__name__}:{p.name}|{limit is None}|{force}"
            "#,
        );

        let mut runner = PythonRunner::new();
        runner.execute(
            "run_job",
            script,
            vec![
                PyArg::FilePath(PathBuf::from("/tmp/cert.pem")),
                PyArg::PathlibPath(PathBuf::from("/var/log/app.log")),
                PyArg::None,
                PyArg::Bool(true),
            ],
        );

        let (_, result) = collect_until_idle(&mut runner, Duration::from_secs(10));
        let path_cls = if cfg!(windows) {
            "WindowsPath"
        } else {
            "PosixPath"
        };
        assert_eq!(
            result.as_deref(),
            Some(format!("/tmp/cert.pem|{path_cls}:app.log|True|True").as_str())
        );
    }

    #[test]
    fn cancels_grandchild_subprocesses_holding_stdio_pipes() {
        let (_dir, script) = create_temp_script(
            r#"
            import subprocess
            import sys

            def spawn_grandchild():
                subprocess.call(
                    [
                        sys.executable,
                        "-c",
                        "import time; print('grandchild-ready', flush=True); time.sleep(30)",
                    ]
                )
            "#,
        );

        let mut runner = PythonRunner::new();
        runner.execute("spawn_grandchild", script, vec![]);

        let start = Instant::now();
        let mut saw_grandchild = false;
        while start.elapsed() < Duration::from_secs(10) && !saw_grandchild {
            for msg in runner.poll_messages() {
                if let RunnerMessage::Stdout(s) = msg
                    && s.contains("grandchild-ready")
                {
                    saw_grandchild = true;
                }
            }
            thread::sleep(Duration::from_millis(15));
        }
        assert!(saw_grandchild, "Expected grandchild process to flush stdout");

        let cancel_start = Instant::now();
        runner.cancel();
        let (_, result) = collect_until_idle(&mut runner, Duration::from_secs(3));
        assert!(
            cancel_start.elapsed() < Duration::from_secs(3),
            "Grandchild holding pipes should be terminated with process group"
        );
        assert_eq!(result.as_deref(), Some("Execution cancelled"));
    }

    #[test]
    fn streams_non_ascii_utf8_output_intact() {
        let (_dir, script) = create_temp_script(
            r#"
            import sys

            def emit_unicode():
                print("Привет 🚀 世界")
                print("Ошибка ⚠️", file=sys.stderr)
                return "готово ✓"
            "#,
        );

        let mut runner = PythonRunner::new();
        runner.execute("emit_unicode", script, vec![]);
        let (output, result) = collect_until_idle(&mut runner, Duration::from_secs(10));

        assert!(output.contains("Привет 🚀 世界"));
        assert!(output.contains("Ошибка ⚠️"));
        assert_eq!(result.as_deref(), Some("готово ✓"));
    }

    #[test]
    fn cancel_when_idle_is_noop() {
        let mut runner = PythonRunner::new();
        runner.cancel();
        assert!(!runner.is_active());
    }
}
