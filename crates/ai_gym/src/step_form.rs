//! JSON form of `turn_engine::ReplayStep`, which has none of its own (design §2.5).

use std::borrow::Cow;

use serde::{Deserialize, Serialize, Serializer};
use sim_core::TurnAction;
use turn_engine::ReplayStep;

/// One step as the seat protocol and the record write it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum StepForm<'step> {
    // The braces make serde refuse unknown fields, which it accepts in a variant without them.
    /// Opens the strategic stage.
    BeginStage2 {},
    /// Closes the strategic stage.
    FinishStage2 {},
    /// One action.
    Action {
        /// The action in its own JSON form.
        action: Cow<'step, TurnAction>,
    },
    /// Ends the turn.
    EndTurn {},
}

impl<'step> From<&'step ReplayStep> for StepForm<'step> {
    fn from(step: &'step ReplayStep) -> Self {
        match step {
            ReplayStep::BeginStage2 => Self::BeginStage2 {},
            ReplayStep::FinishStage2 => Self::FinishStage2 {},
            ReplayStep::Action(action) => Self::Action {
                action: Cow::Borrowed(action),
            },
            ReplayStep::EndTurn => Self::EndTurn {},
        }
    }
}

impl From<StepForm<'_>> for ReplayStep {
    fn from(form: StepForm<'_>) -> Self {
        match form {
            StepForm::BeginStage2 {} => Self::BeginStage2,
            StepForm::FinishStage2 {} => Self::FinishStage2,
            StepForm::Action { action } => Self::Action(action.into_owned()),
            StepForm::EndTurn {} => Self::EndTurn,
        }
    }
}

/// Writes `steps` as a list.
struct StepList<'step>(&'step [ReplayStep]);

impl Serialize for StepList<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.0.iter().map(StepForm::from))
    }
}

/// Converts a list that was read.
fn into_steps(forms: Vec<StepForm<'_>>) -> Vec<ReplayStep> {
    forms.into_iter().map(ReplayStep::from).collect()
}

/// Writes one step as JSON text for a message to a reader.
pub(crate) fn step_text(step: &ReplayStep) -> String {
    serde_json::to_string(&StepForm::from(step)).unwrap_or_else(|_| format!("{step:?}"))
}

/// Serde functions for a list of steps.
pub(crate) mod steps {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use turn_engine::ReplayStep;

    use super::{StepForm, StepList, into_steps};

    /// Writes a list of steps.
    pub(crate) fn serialize<S: Serializer>(
        steps: &[ReplayStep],
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        StepList(steps).serialize(serializer)
    }

    /// Reads a list of steps.
    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Vec<ReplayStep>, D::Error> {
        Vec::<StepForm<'_>>::deserialize(deserializer).map(into_steps)
    }
}

/// Serde functions for a list of steps that may be absent.
pub(crate) mod optional_steps {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use turn_engine::ReplayStep;

    use super::{StepForm, StepList, into_steps};

    /// Writes an optional list of steps.
    pub(crate) fn serialize<S: Serializer>(
        steps: &Option<Vec<ReplayStep>>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        steps.as_deref().map(StepList).serialize(serializer)
    }

    /// Reads an optional list of steps.
    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<Vec<ReplayStep>>, D::Error> {
        let forms = Option::<Vec<StepForm<'_>>>::deserialize(deserializer)?;
        Ok(forms.map(into_steps))
    }
}
