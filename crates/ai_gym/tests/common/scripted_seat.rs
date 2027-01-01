//! A seat that follows a script instead of an AI, and that can be told to misbehave.

use std::collections::BTreeMap;

use ai_gym::{GameJob, Seat, SeatDescription, SeatDiagnostics, SeatFault, SeatTurn};
use fog_of_war::SimulationEngine;
use turn_engine::{ReplayStep, TurnEngine, replay_steps};

/// Steps of each power turn by round and power. A turn without an entry has no steps.
pub type Script = BTreeMap<(u32, String), Vec<ReplayStep>>;

/// Builds a script from rounds, powers and steps.
pub fn script(turns: Vec<(u32, &str, Vec<ReplayStep>)>) -> Script {
    turns
        .into_iter()
        .map(|(round, power, steps)| ((round, power.to_owned()), steps))
        .collect()
}

/// Seat that plays a script on its own engine and writes down what the referee tells it.
///
/// The fields from `played_hash` on make it misbehave; they are `None` in a sound seat.
pub struct ScriptedSeat {
    /// What the seat says about itself.
    pub description: SeatDescription,
    /// What the seat says about every turn.
    pub diagnostics: SeatDiagnostics,
    /// Batches of steps the referee told it, in order.
    pub observed: Vec<Vec<ReplayStep>>,
    /// Steps of the turns it played, in order.
    pub played: Vec<Vec<ReplayStep>>,
    /// How often it was stopped.
    pub stops: u32,
    /// Hash it reports after its own turn instead of the true one.
    pub played_hash: Option<String>,
    /// Answer it gives to `observe` instead of the true hash.
    pub observe_answer: Option<Result<String, SeatFault>>,
    /// Steps it reports in place of its turn without playing them.
    pub unplayed_steps: Option<Vec<ReplayStep>>,
    /// Fault of every turn it is asked to play.
    pub play_fault: Option<SeatFault>,
    engine: TurnEngine,
    script: Script,
}

impl ScriptedSeat {
    /// Starts a sound seat of the entry `entry_name` for the game `job`.
    pub fn new(entry_name: &str, job: &GameJob, script: Script) -> Self {
        let engine = TurnEngine::from_static_scenario(job.scenario.clone(), job.seed)
            .expect("fixture: the scenario starts a game");
        Self {
            description: SeatDescription {
                entry_name: entry_name.to_owned(),
                ai_version: 1,
                scenario_bundle_hash: job.scenario.bundle_hash().to_hex(),
                protocol: 1,
                state_hash: engine.state_hash().to_hex(),
                baseline_commit: None,
                entry_commit: None,
            },
            diagnostics: SeatDiagnostics::default(),
            observed: Vec::new(),
            played: Vec::new(),
            stops: 0,
            played_hash: None,
            observe_answer: None,
            unplayed_steps: None,
            play_fault: None,
            engine,
            script,
        }
    }

    /// Plays the scripted steps up to the one that decides the game.
    fn play_script(&mut self) -> Vec<ReplayStep> {
        let turn = (
            self.engine.turn(),
            self.engine.active_power().as_str().to_owned(),
        );
        let steps = self.script.get(&turn).cloned().unwrap_or_default();
        for step in &steps {
            if self.engine.victor().is_some() {
                break;
            }
            replay_steps(&mut self.engine, std::slice::from_ref(step))
                .unwrap_or_else(|error| panic!("fixture: {turn:?} {step:?} is refused: {error}"));
        }
        steps
    }
}

impl Seat for ScriptedSeat {
    fn describe(&self) -> SeatDescription {
        self.description.clone()
    }

    fn observe(&mut self, steps: &[ReplayStep]) -> Result<String, SeatFault> {
        self.observed.push(steps.to_vec());
        if let Some(answer) = &self.observe_answer {
            return answer.clone();
        }
        replay_steps(&mut self.engine, steps)
            .expect("the referee tells only steps that it applied");
        Ok(self.engine.state_hash().to_hex())
    }

    fn play_power_turn(&mut self) -> Result<SeatTurn, SeatFault> {
        if let Some(fault) = &self.play_fault {
            return Err(fault.clone());
        }
        let steps = match &self.unplayed_steps {
            Some(steps) => steps.clone(),
            None => self.play_script(),
        };
        self.played.push(steps.clone());
        let true_hash = self.engine.state_hash().to_hex();
        Ok(SeatTurn {
            steps,
            diagnostics: self.diagnostics,
            state_hash: self.played_hash.clone().unwrap_or(true_hash),
        })
    }

    fn stop(&mut self) {
        self.stops += 1;
    }
}
