use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::{Command, CommandError};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct JobId(u64);

impl JobId {
    pub const fn from_value(value: u64) -> Self {
        Self(value)
    }

    pub const fn value(self) -> u64 {
        self.0
    }
}

#[derive(Debug, Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }

    pub fn check<C: Command>(&self) -> Result<(), CommandError> {
        if self.is_cancelled() {
            return Err(CommandError::Cancelled(C::NAME));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub job: JobId,
    pub done: u64,
    pub total: Option<u64>,
}

const PER_MILLE: u64 = 1000;

type Step = (Option<u64>, u64);

impl Progress {
    pub fn fraction(&self) -> Option<f64> {
        let total = self.total.filter(|total| *total > 0)?;
        Some(self.done.min(total) as f64 / total as f64)
    }

    pub fn is_complete(&self) -> bool {
        self.total.is_some_and(|total| self.done >= total)
    }

    fn bucket(&self) -> Step {
        match self.total {
            Some(total) if total > 0 => {
                let done = u128::from(self.done.min(total));
                let mille = done * u128::from(PER_MILLE) / u128::from(total);
                (self.total, u64::try_from(mille).unwrap_or(PER_MILLE))
            }
            _ => (self.total, self.done),
        }
    }
}

pub trait ProgressSink: Send + Sync + 'static {
    fn report(&self, progress: Progress);
}

impl<F> ProgressSink for F
where
    F: Fn(Progress) + Send + Sync + 'static,
{
    fn report(&self, progress: Progress) {
        self(progress)
    }
}

struct SilentSink;

impl ProgressSink for SilentSink {
    fn report(&self, _: Progress) {}
}

#[derive(Clone)]
pub struct JobContext {
    id: JobId,
    token: CancelToken,
    sink: Arc<dyn ProgressSink>,
    last: Arc<Mutex<Option<Step>>>,
}

impl JobContext {
    pub fn new(id: JobId, token: CancelToken, sink: Arc<dyn ProgressSink>) -> Self {
        Self {
            id,
            token,
            sink,
            last: Arc::new(Mutex::new(None)),
        }
    }

    pub fn silent() -> Self {
        Self::new(JobId(0), CancelToken::new(), Arc::new(SilentSink))
    }

    pub fn id(&self) -> JobId {
        self.id
    }

    pub fn token(&self) -> &CancelToken {
        &self.token
    }

    pub fn is_cancelled(&self) -> bool {
        self.token.is_cancelled()
    }

    pub fn check<C: Command>(&self) -> Result<(), CommandError> {
        self.token.check::<C>()
    }

    pub fn advance<C: Command>(&self, done: u64, total: Option<u64>) -> Result<(), CommandError> {
        if self.step(done, total) {
            Ok(())
        } else {
            Err(CommandError::Cancelled(C::NAME))
        }
    }

    pub fn step(&self, done: u64, total: Option<u64>) -> bool {
        if self.is_cancelled() {
            return false;
        }
        let progress = Progress {
            job: self.id,
            done,
            total,
        };
        let step = progress.bucket();
        let mut last = lock(&self.last);
        if *last != Some(step) {
            *last = Some(step);
            drop(last);
            self.sink.report(progress);
        }
        true
    }
}

impl std::fmt::Debug for JobContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JobContext")
            .field("id", &self.id)
            .field("cancelled", &self.is_cancelled())
            .finish_non_exhaustive()
    }
}

#[derive(Default)]
struct Registry {
    next: AtomicU64,
    running: Mutex<BTreeMap<JobId, CancelToken>>,
}

#[derive(Clone, Default)]
pub struct JobRegistry(Arc<Registry>);

impl JobRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn begin(&self, sink: Arc<dyn ProgressSink>) -> JobGuard {
        let id = JobId(self.0.next.fetch_add(1, Ordering::Relaxed).wrapping_add(1));
        let token = CancelToken::new();
        lock(&self.0.running).insert(id, token.clone());
        JobGuard {
            registry: self.clone(),
            context: JobContext::new(id, token, sink),
        }
    }

    pub fn cancel(&self, id: JobId) -> bool {
        match lock(&self.0.running).get(&id) {
            Some(token) => {
                token.cancel();
                true
            }
            None => false,
        }
    }

    pub fn cancel_all(&self) -> usize {
        let running = lock(&self.0.running);
        running.values().for_each(CancelToken::cancel);
        running.len()
    }

    pub fn running(&self) -> Vec<JobId> {
        lock(&self.0.running).keys().copied().collect()
    }
}

impl std::fmt::Debug for JobRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JobRegistry").field("running", &self.running()).finish()
    }
}

#[derive(Debug)]
pub struct JobGuard {
    registry: JobRegistry,
    context: JobContext,
}

impl JobGuard {
    pub fn id(&self) -> JobId {
        self.context.id
    }

    pub fn context(&self) -> JobContext {
        self.context.clone()
    }
}

impl Drop for JobGuard {
    fn drop(&mut self) {
        lock(&self.registry.0.running).remove(&self.context.id);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
