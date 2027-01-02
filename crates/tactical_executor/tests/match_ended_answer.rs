//! What the shared transport host answers to a theater plan once the campaign has a victor: the
//! fog-of-war code that tells a caller that the match is over (`wasm_bridge` design §2.1, §2.3.1).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::{sandbox_world, uk_west_request};
use fog_of_war::FowErrorCode;
use ground_and_supply::GroundSliceEngine;
use sim_core::PlayableSide;
use tactical_executor::{
    EngineTransportErrorCode, EngineTransportHost, EngineTransportRequest, EngineTransportResponse,
    FallbackPolicyMode, MatchSeedHex,
};

/// Seed of the match.
const MATCH_SEED: u64 = 1939;

/// A plan for a won match is a tactical error that carries `MatchEnded`.
#[test]
fn theater_plan_after_the_victory_is_answered_with_match_ended() {
    let mut world = sandbox_world(MATCH_SEED);
    world
        .set_victor(PlayableSide::Allies)
        .expect("fixture: the campaign has no victor yet");
    let engine = GroundSliceEngine::new(world).expect("fixture: a won world is a valid world");
    let mut host = EngineTransportHost::from_engine(engine, MatchSeedHex::from_u64(MATCH_SEED));
    let request = uk_west_request(MATCH_SEED, None, FallbackPolicyMode::Hold, None);
    let response = host.handle_request(EngineTransportRequest::ExecuteTheaterPlan { request });
    let EngineTransportResponse::Error { error } = response else {
        panic!("the plan must be refused: {response:?}");
    };
    assert_eq!(error.code, EngineTransportErrorCode::TacticalError);
    assert_eq!(error.fow_error_code, Some(FowErrorCode::MatchEnded));
}
