//! Background work.
//!
//! [`Job`] runs a closure on its own thread and hands the result back through
//! a channel the UI polls once a frame. [`Progress`] is shared between the
//! worker and the UI: a stage label, a done/total pair, and a cancel flag the
//! worker checks between steps. A waker (egui's `request_repaint`) is called
//! whenever progress moves, so the window repaints only when there is
//! something new to draw.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};

use crate::error::{Error, Result};

pub type Waker = Arc<dyn Fn() + Send + Sync>;

#[derive(Default)]
struct Inner {
    stage: Mutex<String>,
    detail: Mutex<String>,
    done: AtomicU64,
    total: AtomicU64,
    cancelled: AtomicBool,
    waker: Mutex<Option<Waker>>,
}

/// Shared progress of one piece of background work.
#[derive(Clone, Default)]
pub struct Progress {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for Progress {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Progress")
            .field("stage", &self.stage())
            .field("done", &self.done())
            .field("total", &self.total())
            .finish()
    }
}

impl Progress {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_waker(waker: Option<Waker>) -> Self {
        let progress = Self::default();
        if let Ok(mut slot) = progress.inner.waker.lock() {
            *slot = waker;
        }
        progress
    }

    fn wake(&self) {
        if let Ok(slot) = self.inner.waker.lock() {
            if let Some(waker) = slot.as_ref() {
                waker();
            }
        }
    }

    /// Starts a new stage: a label and how many units it has.
    pub fn stage(&self) -> String {
        self.inner.stage.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn detail(&self) -> String {
        self.inner.detail.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn set_stage(&self, label: impl Into<String>, total: u64) {
        if let Ok(mut stage) = self.inner.stage.lock() {
            *stage = label.into();
        }
        if let Ok(mut detail) = self.inner.detail.lock() {
            detail.clear();
        }
        self.inner.total.store(total, Ordering::Relaxed);
        self.inner.done.store(0, Ordering::Relaxed);
        self.wake();
    }

    pub fn set_detail(&self, text: impl Into<String>) {
        if let Ok(mut detail) = self.inner.detail.lock() {
            *detail = text.into();
        }
        self.wake();
    }

    pub fn set_total(&self, total: u64) {
        self.inner.total.store(total, Ordering::Relaxed);
        self.wake();
    }

    pub fn add(&self, amount: u64) {
        self.inner.done.fetch_add(amount, Ordering::Relaxed);
        self.wake();
    }

    pub fn set_done(&self, done: u64) {
        self.inner.done.store(done, Ordering::Relaxed);
        self.wake();
    }

    pub fn done(&self) -> u64 {
        self.inner.done.load(Ordering::Relaxed)
    }

    pub fn total(&self) -> u64 {
        self.inner.total.load(Ordering::Relaxed)
    }

    /// 0..=1, or `None` while the total is unknown.
    pub fn fraction(&self) -> Option<f32> {
        let total = self.total();
        if total == 0 {
            return None;
        }
        Some((self.done() as f64 / total as f64).clamp(0.0, 1.0) as f32)
    }

    pub fn cancel(&self) {
        self.inner.cancelled.store(true, Ordering::Relaxed);
        self.wake();
    }

    pub fn is_cancelled(&self) -> bool {
        self.inner.cancelled.load(Ordering::Relaxed)
    }

    /// `Err(Cancelled)` once the user pressed Cancel. Workers call this between steps.
    pub fn check(&self) -> Result<()> {
        if self.is_cancelled() {
            Err(Error::Cancelled)
        } else {
            Ok(())
        }
    }
}

/// A closure running on a worker thread, with its result waiting in a channel.
pub struct Job<T> {
    rx: Option<Receiver<Result<T>>>,
    pub progress: Progress,
}

impl<T: Send + 'static> Job<T> {
    pub fn spawn<F>(progress: Progress, work: F) -> Self
    where
        F: FnOnce(&Progress) -> Result<T> + Send + 'static,
    {
        let (tx, rx) = channel();
        let worker = progress.clone();
        let spawned = std::thread::Builder::new()
            .name("rus-job".into())
            .spawn(move || {
                let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    work(&worker)
                }))
                .unwrap_or_else(|_| Err(Error::Other("Something went wrong inside the launcher.".into())));
                let _ = tx.send(outcome);
                worker.wake();
            });
        if spawned.is_err() {
            let (tx, rx) = channel();
            let _ = tx.send(Err(Error::Other("Could not start a worker thread.".into())));
            return Self {
                rx: Some(rx),
                progress,
            };
        }
        Self {
            rx: Some(rx),
            progress,
        }
    }

    /// The result, once. `None` while the work is still running.
    pub fn poll(&mut self) -> Option<Result<T>> {
        let rx = self.rx.as_ref()?;
        match rx.try_recv() {
            Ok(value) => {
                self.rx = None;
                Some(value)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.rx = None;
                Some(Err(Error::Other("The worker stopped unexpectedly.".into())))
            }
        }
    }

    pub fn running(&self) -> bool {
        self.rx.is_some()
    }
}

/// A slot for at most one job of a kind. Polling a finished slot empties it.
pub struct Slot<T> {
    job: Option<Job<T>>,
}

impl<T> Default for Slot<T> {
    fn default() -> Self {
        Self { job: None }
    }
}

impl<T: Send + 'static> Slot<T> {
    pub fn start<F>(&mut self, waker: Option<Waker>, work: F)
    where
        F: FnOnce(&Progress) -> Result<T> + Send + 'static,
    {
        if let Some(old) = self.job.as_ref() {
            old.progress.cancel();
        }
        self.job = Some(Job::spawn(Progress::with_waker(waker), work));
    }

    pub fn busy(&self) -> bool {
        self.job.as_ref().is_some_and(|job| job.running())
    }

    pub fn progress(&self) -> Option<&Progress> {
        self.job.as_ref().map(|job| &job.progress)
    }

    pub fn cancel(&mut self) {
        if let Some(job) = self.job.as_ref() {
            job.progress.cancel();
        }
    }

    pub fn poll(&mut self) -> Option<Result<T>> {
        let job = self.job.as_mut()?;
        let out = job.poll();
        if out.is_some() {
            self.job = None;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn wait<T: Send + 'static>(job: &mut Job<T>) -> Result<T> {
        for _ in 0..500 {
            if let Some(out) = job.poll() {
                return out;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("job never finished");
    }

    #[test]
    fn job_returns_value_and_progress() {
        let mut job = Job::spawn(Progress::new(), |p| {
            p.set_stage("Counting", 10);
            p.add(10);
            Ok(42)
        });
        assert_eq!(wait(&mut job).unwrap(), 42);
        assert_eq!(job.progress.fraction(), Some(1.0));
        assert!(!job.running());
    }

    #[test]
    fn panics_become_errors() {
        let mut job: Job<()> = Job::spawn(Progress::new(), |_| panic!("boom"));
        assert!(wait(&mut job).is_err());
    }

    #[test]
    fn cancel_is_seen() {
        let p = Progress::new();
        assert!(p.check().is_ok());
        p.cancel();
        assert_eq!(p.check(), Err(Error::Cancelled));
    }

    #[test]
    fn waker_fires() {
        let hits = Arc::new(AtomicU64::new(0));
        let h = hits.clone();
        let p = Progress::with_waker(Some(Arc::new(move || {
            h.fetch_add(1, Ordering::Relaxed);
        })));
        p.set_stage("a", 1);
        p.add(1);
        assert!(hits.load(Ordering::Relaxed) >= 2);
    }
}
