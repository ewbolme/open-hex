//! The AI's own random streams (design INV-3). They share nothing with the random numbers of the
//! engine. Only strategic planning draws; no theatre rule needs a draw.

use sim_core::{AiRngKey, RoleArchetype, RoleId};

use crate::error::{StandardAiError, StandardAiErrorCode};
use crate::failure::failure;
use crate::planner_input::PlannerInput;

use super::planner_errors::integer_overflow;

/// Role under which a power without a high-command role draws.
const FALLBACK_HIGH_COMMAND_ROLE: &str = "standard_ai_high_command";

/// Sequence of repeatable random choices of one role in one turn.
#[derive(Debug)]
pub(crate) struct AiRandomStream {
    /// Key of the next choice.
    next_key: AiRngKey,
}

impl AiRandomStream {
    /// Opens the stream of strategic planning, under the power's high-command role.
    pub(crate) fn for_high_command(input: &PlannerInput<'_>) -> Result<Self, StandardAiError> {
        Ok(Self {
            next_key: AiRngKey {
                match_seed: input.match_seed,
                turn: input.view.turn,
                major_power_id: input.major_power_id.clone(),
                role_id: high_command_role(input)?,
                ai_step_seq: 0,
            },
        })
    }

    /// Chooses one of `options` with equal chances; `None` when there is none. A single option
    /// needs no draw and leaves the stream where it is.
    pub(crate) fn choose<'options, Choice>(
        &mut self,
        options: &'options [Choice],
    ) -> Result<Option<&'options Choice>, StandardAiError> {
        if options.len() <= 1 {
            return Ok(options.first());
        }
        let overflow = || integer_overflow("an AI random draw");
        let mut draw_index = 0;
        let chosen_index = self
            .next_key
            .draw_bounded_u64(options.len() as u64, &mut draw_index)
            .map_err(|_| overflow())?;
        self.next_key.ai_step_seq = self
            .next_key
            .ai_step_seq
            .checked_add(1)
            .ok_or_else(overflow)?;
        Ok(usize::try_from(chosen_index)
            .ok()
            .and_then(|index| options.get(index)))
    }
}

/// Finds the high-command role of the power or returns the fixed stand-in.
fn high_command_role(input: &PlannerInput<'_>) -> Result<RoleId, StandardAiError> {
    let power_topology = input.role_topology.major_powers.get(input.major_power_id);
    let bound_role = power_topology.and_then(|topology| {
        let mut roles = topology.roles.iter();
        roles.find(|(_, binding)| binding.archetype == RoleArchetype::HighCommand)
    });
    match bound_role {
        Some((role_id, _)) => Ok(role_id.clone()),
        None => RoleId::new(FALLBACK_HIGH_COMMAND_ROLE).map_err(|_| {
            failure(
                StandardAiErrorCode::EngineFault,
                "the fixed high-command role is no valid identifier",
            )
        }),
    }
}
