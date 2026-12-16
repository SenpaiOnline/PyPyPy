use std::any::Any;
use std::future::Future;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll, Waker};
use std::thread;

struct SharedState<T> {
    outcome: Option<Result<T, Box<dyn Any + Send + 'static>>>,
    completed: bool,
    waker: Option<Waker>,
}

pub(crate) fn spawn_blocking<T, F>(work: F) -> impl Future<Output = T> + Send + 'static
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    let state = Arc::new(Mutex::new(SharedState {
        outcome: None,
        completed: false,
        waker: None,
    }));
    let worker_state = Arc::clone(&state);

    thread::spawn(move || {
        let outcome = catch_unwind(AssertUnwindSafe(work));
        // Drop the lock before waking so the resumed executor task does not immediately contend on it.
        let waker = {
            let mut guard = worker_state.lock().unwrap_or_else(PoisonError::into_inner);
            guard.outcome = Some(outcome);
            guard.completed = true;
            guard.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    });

    BlockingFuture { state }
}

struct BlockingFuture<T> {
    state: Arc<Mutex<SharedState<T>>>,
}

impl<T> Future for BlockingFuture<T> {
    type Output = T;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(outcome) = guard.outcome.take() {
            match outcome {
                Ok(value) => Poll::Ready(value),
                Err(payload) => resume_unwind(payload),
            }
        } else {
            assert!(!guard.completed, "BlockingFuture polled after completion");
            let needs_update = guard
                .waker
                .as_ref()
                .is_none_or(|existing| !existing.will_wake(cx.waker()));
            if needs_update {
                guard.waker = Some(cx.waker().clone());
            }
            Poll::Pending
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Condvar;
    use std::task::Wake;
    use std::time::Duration;

    struct SignalWake {
        notified: Mutex<bool>,
        cvar: Condvar,
    }

    impl Wake for SignalWake {
        fn wake(self: Arc<Self>) {
            *self.notified.lock().unwrap() = true;
            self.cvar.notify_all();
        }
    }

    fn block_on<T>(fut: impl Future<Output = T>) -> T {
        let signal = Arc::new(SignalWake {
            notified: Mutex::new(false),
            cvar: Condvar::new(),
        });
        let waker = Waker::from(Arc::clone(&signal));
        let mut cx = Context::from_waker(&waker);
        let mut pinned = Box::pin(fut);

        loop {
            if let Poll::Ready(val) = pinned.as_mut().poll(&mut cx) {
                return val;
            }
            let mut notified = signal.notified.lock().unwrap();
            while !*notified {
                notified = signal.cvar.wait(notified).unwrap();
            }
            *notified = false;
        }
    }

    #[test]
    fn executes_work_on_background_thread_and_wakes_caller() {
        let caller_id = thread::current().id();
        let (worker_id, sum) = block_on(spawn_blocking(|| {
            thread::sleep(Duration::from_millis(10));
            (thread::current().id(), 20 + 22)
        }));

        assert_ne!(worker_id, caller_id);
        assert_eq!(sum, 42);
    }

    #[test]
    #[should_panic(expected = "worker boom")]
    fn propagates_worker_panics_to_poller() {
        block_on(spawn_blocking(|| panic!("worker boom")));
    }
}
