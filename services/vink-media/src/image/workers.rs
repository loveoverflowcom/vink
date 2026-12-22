//! A fixed set of threads for codec work. Callers await a runtime-neutral future, so decoding
//! never runs on an async executor's thread and the number of concurrent jobs has a ceiling.

use std::future::Future;
use std::io;
use std::num::NonZeroUsize;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, Waker};
use std::thread::{self, JoinHandle};

use super::limits::Control;
use super::{ImageError, ImageLimits, NormalizedImage, normalize};

type Outcome = Result<NormalizedImage, ImageError>;

/// Size of the pool. Peak memory is about `threads × max_working_bytes` plus
/// `(threads + waiting) × max_input_bytes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageWorkersConfig {
    /// Images processed at the same time.
    pub threads: NonZeroUsize,
    /// Uploads that may wait for a thread before [`ImageError::Busy`].
    pub waiting: usize,
    pub limits: ImageLimits,
}

impl Default for ImageWorkersConfig {
    fn default() -> Self {
        Self {
            threads: NonZeroUsize::MIN,
            waiting: 4,
            limits: ImageLimits::default(),
        }
    }
}

/// Owns the threads. Dropping it stops running jobs at their next check, answers waiting ones
/// with [`ImageError::Cancelled`] and joins the threads.
#[derive(Debug)]
pub struct ImageWorkers {
    jobs: Option<SyncSender<Job>>,
    threads: Vec<JoinHandle<()>>,
    stopping: Arc<AtomicBool>,
    limits: ImageLimits,
}

struct Job {
    declared_mime: String,
    bytes: Vec<u8>,
    control: Control,
    reply: Reply,
    // Dropped only after the worker gives up the input, even when the caller disconnects.
    _guard: Box<dyn Send>,
}

impl ImageWorkers {
    pub fn start(config: ImageWorkersConfig) -> io::Result<Self> {
        let (jobs, waiting) = sync_channel(config.waiting);
        let waiting = Arc::new(Mutex::new(waiting));
        let mut workers = Self {
            jobs: Some(jobs),
            threads: Vec::with_capacity(config.threads.get()),
            stopping: Arc::new(AtomicBool::new(false)),
            limits: config.limits,
        };
        for index in 0..config.threads.get() {
            let waiting = Arc::clone(&waiting);
            workers.threads.push(
                thread::Builder::new()
                    .name(format!("vink-image-{index}"))
                    .spawn(move || run(&waiting, &config.limits))?,
            );
        }
        Ok(workers)
    }

    /// Hands one upload to the pool without blocking. The caller must already have checked who is
    /// uploading; nothing here grants access.
    pub fn submit(&self, declared_mime: &str, bytes: Vec<u8>) -> Result<ImageTask, ImageError> {
        self.submit_with_guard(declared_mime, bytes, ())
    }

    /// Like [Self::submit], retaining the caller's admission guard until the input is released.
    /// Cancelling a task cannot free its place while its bytes are queued or being decoded.
    pub fn submit_with_guard(
        &self,
        declared_mime: &str,
        bytes: Vec<u8>,
        guard: impl Send + 'static,
    ) -> Result<ImageTask, ImageError> {
        self.limits.check_input_bytes(bytes.len())?;
        let dropped = Arc::new(AtomicBool::new(false));
        let slot = Arc::new(Mutex::new(Slot::default()));
        let job = Job {
            declared_mime: declared_mime.to_owned(),
            bytes,
            control: Control::new(
                self.limits.deadline,
                Arc::clone(&dropped),
                Arc::clone(&self.stopping),
            ),
            reply: Reply(Arc::clone(&slot)),
            _guard: Box::new(guard),
        };
        let jobs = self.jobs.as_ref().ok_or(ImageError::Cancelled)?;
        jobs.try_send(job).map_err(|refused| match refused {
            TrySendError::Full(_) => ImageError::Busy,
            TrySendError::Disconnected(_) => ImageError::Failed,
        })?;
        Ok(ImageTask { slot, dropped })
    }
}

impl Drop for ImageWorkers {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::Relaxed);
        self.jobs = None;
        for thread in self.threads.drain(..) {
            // A worker catches codec panics, so there is nothing to recover from a failed join.
            let _ = thread.join();
        }
    }
}

fn run(waiting: &Mutex<Receiver<Job>>, limits: &ImageLimits) {
    loop {
        // The guard is released before the job starts.
        let next = lock(waiting).recv();
        let Ok(job) = next else { return };
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            normalize(&job.declared_mime, &job.bytes, limits, &job.control)
        }));
        drop(job.bytes);
        job.reply.send(outcome.unwrap_or(Err(ImageError::Failed)));
    }
}

/// Resolves when the pool has an answer. Dropping it cancels the job; its thread is only free
/// again once the current codec stage returns.
#[derive(Debug)]
#[must_use = "dropping the task cancels the job"]
pub struct ImageTask {
    slot: Arc<Mutex<Slot>>,
    dropped: Arc<AtomicBool>,
}

#[derive(Debug, Default)]
struct Slot {
    outcome: Option<Outcome>,
    waker: Option<Waker>,
}

impl Future for ImageTask {
    type Output = Outcome;

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Outcome> {
        let mut slot = lock(&self.slot);
        match slot.outcome.take() {
            Some(outcome) => Poll::Ready(outcome),
            None => {
                slot.waker = Some(context.waker().clone());
                Poll::Pending
            }
        }
    }
}

impl Drop for ImageTask {
    fn drop(&mut self) {
        self.dropped.store(true, Ordering::Relaxed);
    }
}

/// Answers exactly once; a job discarded unanswered reports [`ImageError::Cancelled`].
#[derive(Debug)]
struct Reply(Arc<Mutex<Slot>>);

impl Reply {
    fn send(self, outcome: Outcome) {
        lock(&self.0).outcome = Some(outcome);
    }
}

impl Drop for Reply {
    fn drop(&mut self) {
        let mut slot = lock(&self.0);
        slot.outcome.get_or_insert(Err(ImageError::Cancelled));
        let waker = slot.waker.take();
        drop(slot);
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

/// No code panics while holding these locks, so a poisoned value is still consistent.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cancelled_job_keeps_its_place_until_the_queue_releases_the_bytes() {
        // Control when a worker can take the job without timing a real codec.
        let (jobs, queue) = sync_channel(1);
        let workers = ImageWorkers {
            jobs: Some(jobs),
            threads: vec![],
            stopping: Arc::new(AtomicBool::new(false)),
            limits: ImageLimits::default(),
        };
        let place = Arc::new(());
        let task = workers
            .submit_with_guard("image/png", vec![1], Arc::clone(&place))
            .unwrap();
        drop(task);
        assert_eq!(Arc::strong_count(&place), 2);
        drop(queue.try_recv().unwrap());
        assert_eq!(Arc::strong_count(&place), 1);
    }
}
