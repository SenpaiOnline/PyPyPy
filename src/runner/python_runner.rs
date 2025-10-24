use crate::py::types::PyArg;
use pyo3::ffi::PyExc_KeyboardInterrupt;
use pyo3::types::{PyAnyMethods, PyTuple};
use pyo3::{Py, PyErr, PyResult, Python, pyclass, pymethods};
use std::ffi::c_long;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::{ptr, thread};
use tracing::{debug, error, info, warn};

#[derive(Debug)]
pub(crate) enum RunnerMessage {
    Stdout(String),
    Result(String),
}

#[derive(Default, Debug)]
pub(crate) struct PythonRunner {
    state: RunnerState,
}

#[derive(Default, Debug)]
enum RunnerState {
    #[default]
    Idle,
    Running {
        stdout_receiver: Receiver<RunnerMessage>,
        handle: thread::JoinHandle<()>,
        python_thread_id: Arc<Mutex<Option<c_long>>>,
    },
}

impl PythonRunner {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn is_running(&self) -> bool {
        matches!(self.state, RunnerState::Running { .. })
    }

    pub(crate) fn cancel(&mut self) {
        if let RunnerState::Running {
            python_thread_id, ..
        } = &self.state
        {
            if let Some(thread_id) = *python_thread_id.lock().unwrap() {
                debug!(thread_id, "Sending cancellation signal");

                let handle = thread::spawn(move || {
                    Python::try_attach(|py| unsafe {
                        match raise_exception_in_thread(py, thread_id, PyExc_KeyboardInterrupt) {
                            0 => error!(thread_id, "Python thread was not found"),
                            1 => debug!(thread_id, "Successfully raised exception"),
                            _ => {
                                error!(
                                    thread_id,
                                    "More than one thread was affected, attempting to cancel..."
                                );
                                raise_exception_in_thread(py, thread_id, ptr::null_mut());
                            }
                        }
                    })
                });

                if let Err(e) = handle.join() {
                    error!(thread_id, err = ?e, "Thread panicked while raising exception")
                }
            };
        } else {
            error!("Could not send cancellation signal: Python thread ID not yet available.");
        }

        self.state = RunnerState::Idle;
    }

    pub(crate) fn poll_messages(&mut self) -> Vec<RunnerMessage> {
        let mut messages = Vec::new();
        if let RunnerState::Running {
            stdout_receiver,
            handle,
            ..
        } = &mut self.state
        {
            while let Ok(msg) = stdout_receiver.try_recv() {
                messages.push(msg);
            }

            if handle.is_finished() {
                if let RunnerState::Running { handle, .. } = std::mem::take(&mut self.state) {
                    if let Err(e) = handle.join() {
                        error!("Python runner thread panicked: {e:?}");
                    }
                }
            }
        }
        messages
    }

    pub(crate) fn execute(
        &mut self,
        function_name: String,
        absolute_module_path: PathBuf,
        argument_inputs: Vec<PyArg>,
    ) {
        if self.is_running() {
            warn!("Tried to execute a function while another was already running");
            return;
        }

        let (tx, rx) = std::sync::mpsc::channel();
        let python_thread_id = Arc::new(Mutex::new(None));

        let handle = thread::spawn({
            let python_thread_id = python_thread_id.clone();
            move || {
                let tx1 = tx.clone();
                let result: PyResult<()> = Python::attach(|py| {
                    let threading = py.import("threading")?;
                    let ident = threading
                        .getattr("get_ident")?
                        .call0()?
                        .extract::<c_long>()?;
                    *python_thread_id.lock().unwrap() = Some(ident);

                    let sys = py.import("sys")?;
                    let stdout = Py::new(py, StdoutCapturer { tx: tx1.clone() })?;
                    sys.setattr("stdout", stdout)?;

                    let importlib_util = py.import("importlib.util")?;
                    let spec = importlib_util
                        .getattr("spec_from_file_location")?
                        .call1(("", absolute_module_path.as_path()))?;
                    let module = importlib_util
                        .getattr("module_from_spec")?
                        .call1((&spec,))?;
                    spec.getattr("loader")?
                        .call_method1("exec_module", (&module,))?;

                    let py_func = module.getattr(&function_name)?;
                    let args = PyTuple::new(py, argument_inputs)?;
                    debug!("Calling {function_name} with {args:?}");
                    let call_result = py_func.call1(args)?.to_string();

                    tx1.send(RunnerMessage::Result(call_result)).map_err(|e| {
                        PyErr::new::<pyo3::exceptions::PyRuntimeError, _>(e.to_string())
                    })?;

                    Ok(())
                });
                if let Err(e) = result {
                    Python::attach(|py| {
                        if e.is_instance_of::<pyo3::exceptions::PyKeyboardInterrupt>(py) {
                            info!("Python script execution was cancelled.");
                            let _ =
                                tx.send(RunnerMessage::Result("Execution cancelled.".to_string()));
                        } else {
                            error!("Python execution error: {e}");
                            let _ = tx.send(RunnerMessage::Result(e.to_string()));
                        }
                    });
                }
            }
        });

        self.state = RunnerState::Running {
            stdout_receiver: rx,
            handle,
            python_thread_id,
        };
    }
}

/// Sets or clears an asynchronous exception in another Python thread.
///
/// This is a direct wrapper around Python's C-API function `PyThreadState_SetAsyncExc`.
///
/// # Arguments
///
/// * `_`: The `pyo3` marker token, proving the GIL is held.
/// * `thread_id`: The Python-level thread identifier of the target thread.
/// * `exc`: A pointer to a Python exception object to be raised, or a null pointer
///   to clear any pending asynchronous exception for the thread.
///
/// # Returns
///
/// Returns the number of thread states modified as an `i32`. This is typically:
/// * `1`: If the operation was successful (one thread was affected).
/// * `0`: If the `thread_id` was not found.
///
/// # Safety
///
/// The caller must ensure that:
/// 1. `thread_id` is a valid, active Python thread identifier.
/// 2. `exc` is either a valid pointer to a Python exception object or a null pointer.
unsafe fn raise_exception_in_thread(
    _: Python,
    thread_id: c_long,
    exc: *mut pyo3::ffi::PyObject,
) -> i32 {
    unsafe { pyo3::ffi::PyThreadState_SetAsyncExc(thread_id, exc) }
}

#[pyclass]
struct StdoutCapturer {
    tx: Sender<RunnerMessage>,
}

#[pymethods]
impl StdoutCapturer {
    fn write(&self, data: String) {
        let _ = self.tx.send(RunnerMessage::Stdout(data));
    }

    /// File-like object compatibility
    fn flush(&self) {}
}
