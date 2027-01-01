//! Distribution of the games of a run over threads.

use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread::{Builder, scope};

/// Gives every one of `jobs` to `work`, on at most `worker_count` threads at once, and returns the
/// results in the order of the jobs. `work` must not panic.
///
/// The calling thread is one of the workers. A thread that the system refuses therefore only makes
/// the run slower.
pub(crate) fn work_on_all<Job: Sync, Finished: Send>(
    jobs: &[Job],
    worker_count: NonZeroUsize,
    work: impl Fn(&Job) -> Finished + Sync,
) -> Vec<Finished> {
    let next_position = AtomicUsize::new(0);
    let finished_jobs = Mutex::new(Vec::with_capacity(jobs.len()));
    let work_until_done = || {
        loop {
            let position = next_position.fetch_add(1, Ordering::Relaxed);
            let Some(job) = jobs.get(position) else {
                return;
            };
            let finished = work(job);
            finished_jobs
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((position, finished));
        }
    };
    scope(|threads| {
        for number in 2..=worker_count.get().min(jobs.len()) {
            let helper = Builder::new().name(format!("ai-gym-worker-{number}"));
            if helper.spawn_scoped(threads, work_until_done).is_err() {
                break;
            }
        }
        work_until_done();
    });
    let mut finished_jobs = finished_jobs
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner);
    finished_jobs.sort_unstable_by_key(|(position, _)| *position);
    finished_jobs
        .into_iter()
        .map(|(_, finished)| finished)
        .collect()
}
