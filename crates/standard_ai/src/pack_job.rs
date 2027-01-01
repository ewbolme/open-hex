//! A game on the pack of the repository, for the tests inside this crate. They reach functions that
//! no test outside the crate can call, and the small scenarios of the integration tests are out of
//! their reach.

use sim_core::StaticScenario;

use crate::match_runner::MatchJob;

/// Describes a game on the pack of the repository.
pub(crate) fn pack_job() -> MatchJob {
    let directory = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../scenarios/europe_atlantic"
    );
    let pack = scenario_schema::load_from_dir(directory.as_ref()).expect("fixture: a pack");
    MatchJob {
        scenario_id: "pack".to_owned(),
        scenario: StaticScenario::from_bundle(pack.bundle).expect("fixture: a valid pack"),
        seed: 1,
    }
}
