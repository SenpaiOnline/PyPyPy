use std::io;
use std::process::{Child, Command};

pub(super) fn configure_command(cmd: &mut Command) {
    // Force UTF-8 on piped stdio so Windows codepages and `LC_ALL=C` environments match `stream_pipe`'s UTF-8 decoder.
    cmd.env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8");

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Isolate the child in its own process group (PGID == child PID) so cancelling kills grandchildren holding stdio pipes open.
        cmd.process_group(0);
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Prevents a transient console window from flashing on every GUI execution.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
}

#[cfg(unix)]
pub(super) fn kill_process_tree(pid: u32, child: Option<&mut Child>) -> io::Result<()> {
    if let Ok(pgid) = libc::pid_t::try_from(pid)
        && pgid > 0
    {
        // SAFETY: `libc::kill` is an FFI syscall with no memory aliasing hazards; `-pgid` signals the dedicated process group created via `process_group(0)`.
        let rc = unsafe { libc::kill(-pgid, libc::SIGKILL) };
        if rc == 0 {
            return Ok(());
        }
        let err = io::Error::last_os_error();
        if err.raw_os_error() == Some(libc::ESRCH) {
            return Ok(());
        }
        if let Some(proc_child) = child {
            return proc_child.kill();
        }
        return Err(err);
    }

    if let Some(proc_child) = child {
        proc_child.kill()
    } else {
        Ok(())
    }
}

#[cfg(windows)]
pub(super) fn kill_process_tree(pid: u32, child: Option<&mut Child>) -> io::Result<()> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let Some(proc_child) = child else {
        return Ok(());
    };

    let status = Command::new("taskkill")
        .args(["/F", "/T", "/PID", &pid.to_string()])
        .creation_flags(CREATE_NO_WINDOW)
        .status();

    match status {
        Ok(s) if s.success() => Ok(()),
        _ => proc_child.kill(),
    }
}

#[cfg(not(any(unix, windows)))]
pub(super) fn kill_process_tree(_pid: u32, child: Option<&mut Child>) -> io::Result<()> {
    if let Some(proc_child) = child {
        proc_child.kill()
    } else {
        Ok(())
    }
}
