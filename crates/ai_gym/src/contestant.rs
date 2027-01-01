//! An entry that is ready to play: its seat program is built, and it can start a seat for a game.

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::entry::{Entry, EntrySource};
use crate::error::{GymError, GymErrorCode};
use crate::game::GameJob;
use crate::identity::{SeatIdentity, identity_path};
use crate::in_process_seat::InProcessSeat;
use crate::process_seat::ProcessSeat;
use crate::seat::{Seat, SeatFault, SeatFaultKind};
use crate::seat_builder::{Baseline, build_seat};

/// An entry whose seats can be started.
pub(crate) struct Contestant {
    /// The entry as it was given.
    entry: Entry,
    /// The program to start, unless its seats run in this process.
    program: Option<SeatProgram>,
}

/// A program that plays for an entry.
struct SeatProgram {
    /// Its absolute path.
    path: PathBuf,
    /// The identity file beside it, when it has one.
    identity_file: Option<PathBuf>,
    /// Commit of its AI, when an identity file tells it.
    entry_commit: Option<String>,
}

/// Where a run builds the seats of its revisions.
pub(crate) struct BuildSite<'run> {
    /// Repository that the revisions come from.
    pub(crate) repository: &'run Path,
    /// Where seats are built and kept.
    pub(crate) work_dir: &'run Path,
    /// Baseline of the run, or why it has none.
    pub(crate) baseline: &'run Result<Baseline, GymError>,
}

impl Contestant {
    /// Gets `entry` ready, which for a revision means to build its seat at `site`.
    ///
    /// # Errors
    ///
    /// Returns the error of the baseline or of the build.
    pub(crate) fn prepare(entry: &Entry, site: &BuildSite<'_>) -> Result<Self, GymError> {
        let program = match &entry.source {
            EntrySource::InProcess => None,
            EntrySource::Program(path) => Some(SeatProgram::find(path)?),
            EntrySource::Revision(revision) => {
                let baseline = site.baseline.as_ref().map_err(Clone::clone)?;
                let seat = build_seat(site.repository, site.work_dir, baseline, revision)?;
                Some(SeatProgram {
                    path: seat.program,
                    identity_file: Some(seat.identity_file),
                    entry_commit: Some(seat.entry_commit),
                })
            }
        };
        Ok(Self {
            entry: entry.clone(),
            program,
        })
    }

    /// Returns the name of the entry.
    pub(crate) fn name(&self) -> &str {
        &self.entry.name
    }

    /// Returns where the seats come from.
    pub(crate) const fn source(&self) -> &EntrySource {
        &self.entry.source
    }

    /// Returns the commit of the AI, when it is known.
    pub(crate) fn entry_commit(&self) -> Option<&str> {
        self.program.as_ref()?.entry_commit.as_deref()
    }

    /// Starts a seat for the game `job`, whose scenario lies at `scenario_path`.
    ///
    /// # Errors
    ///
    /// Returns a fault of the kind `Start`.
    pub(crate) fn start_seat(
        &self,
        job: &GameJob,
        scenario_path: &Path,
        turn_timeout: Duration,
    ) -> Result<Box<dyn Seat>, SeatFault> {
        let started = match &self.program {
            None => InProcessSeat::new(self.name(), job.scenario.clone(), job.seed)
                .map(|seat| Box::new(seat) as Box<dyn Seat>),
            Some(program) => ProcessSeat::spawn(
                self.name(),
                &program.path,
                program.identity_file.as_deref(),
                scenario_path,
                job.seed,
                turn_timeout,
            )
            .map(|seat| Box::new(seat) as Box<dyn Seat>),
        };
        started.map_err(|error| SeatFault::new(SeatFaultKind::Start, error.message))
    }
}

impl SeatProgram {
    /// Describes the program at `path`, which is a built seat when it has an identity file.
    fn find(path: &Path) -> Result<Self, GymError> {
        // Without a directory the system would look for the program in its search path.
        let path = std::path::absolute(path).map_err(|error| {
            let message = format!("seat program {}: {error}", path.display());
            GymError::new(GymErrorCode::SeatBuild, message)
        })?;
        let identity_file = Some(identity_path(&path)).filter(|file| is_there(file));
        // An unusable identity file keeps each seat from starting, which then tells the reason.
        let identity = identity_file
            .as_deref()
            .and_then(|file| SeatIdentity::load(file).ok());
        Ok(Self {
            path,
            identity_file,
            entry_commit: identity.map(|identity| identity.entry_commit),
        })
    }
}

/// Tells whether there is something at `path`, be it unreadable or a broken link.
fn is_there(path: &Path) -> bool {
    path.symlink_metadata()
        .map_or_else(|error| error.kind() != io::ErrorKind::NotFound, |_| true)
}
