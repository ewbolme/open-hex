//! Distribution of the jobs of a batch over operating-system threads.

use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::{Builder, ScopedJoinHandle, scope};

use crate::error::{StandardAiError, StandardAiErrorCode};
use crate::failure::failure;
use crate::match_runner::MatchJob;

/// Plays every job with `play` on at most `worker_count` threads and returns the results in the
/// order of `jobs`. Returns after all workers have finished.
///
/// # Errors
///
/// Returns `WorkerFailed` when a worker cannot start or stops abnormally.
pub(super) fn play_on_workers<Played: Send>(
    jobs: &[&MatchJob],
    worker_count: NonZeroUsize,
    play: impl Fn(&MatchJob) -> Played + Sync,
) -> Result<Vec<Played>, StandardAiError> {
    let next_position = AtomicUsize::new(0);
    let work = || play_remaining_jobs(jobs, &next_position, &play);
    let worker_results = scope(|threads| {
        let mut workers = Vec::new();
        let mut start_failure = None;
        for number in 1..=worker_count.get().min(jobs.len()) {
            let worker = Builder::new().name(format!("standard-ai-worker-{number}"));
            match worker.spawn_scoped(threads, work) {
                Ok(handle) => workers.push(handle),
                Err(error) => {
                    // The batch is lost, so the workers that run take no further job.
                    next_position.store(jobs.len(), Ordering::Relaxed);
                    start_failure = Some(worker_failure(format!(
                        "worker {number} could not start: {error}"
                    )));
                    break;
                }
            }
        }
        // Every worker is joined, even after a failure: one that panicked and was not joined would
        // make the scope panic.
        let results: Vec<_> = workers.into_iter().map(join_worker).collect();
        start_failure.map_or(Ok(results), Err)
    })?;

    let mut played_jobs = Vec::with_capacity(jobs.len());
    for result in worker_results {
        played_jobs.extend(result?);
    }
    played_jobs.sort_unstable_by_key(|(position, _)| *position);
    Ok(played_jobs.into_iter().map(|(_, played)| played).collect())
}

/// Plays jobs until none is left and returns each result with the position of its job.
fn play_remaining_jobs<Played>(
    jobs: &[&MatchJob],
    next_position: &AtomicUsize,
    play: impl Fn(&MatchJob) -> Played,
) -> Vec<(usize, Played)> {
    let mut played_jobs = Vec::new();
    loop {
        let position = next_position.fetch_add(1, Ordering::Relaxed);
        let Some(job) = jobs.get(position) else {
            return played_jobs;
        };
        played_jobs.push((position, play(job)));
    }
}

/// Waits for a worker and returns its results.
fn join_worker<Results>(worker: ScopedJoinHandle<'_, Results>) -> Result<Results, StandardAiError> {
    worker
        .join()
        .map_err(|_| worker_failure("a worker stopped abnormally".to_owned()))
}

/// Builds the error of a batch that lost a worker.
fn worker_failure(message: String) -> StandardAiError {
    failure(StandardAiErrorCode::WorkerFailed, message)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    //! What a batch reports when it loses a worker (design §2.2.5, `WorkerFailed`).

    use super::*;
    use crate::pack_job::pack_job;

    /// A worker that panics gives an error and does not take the caller down.
    #[test]
    fn a_worker_that_panics_is_reported_as_worker_failed() {
        let result = play_on_workers(&[&pack_job()], NonZeroUsize::MIN, |_| -> u32 {
            panic!("injected panic of a worker")
        });

        let error = result.expect_err("the worker is lost");
        assert_eq!(error.code, StandardAiErrorCode::WorkerFailed);
    }
}
