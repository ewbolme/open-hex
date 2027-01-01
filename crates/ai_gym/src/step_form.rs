//! JSON form of `turn_engine::ReplayStep`, which has none of its own.

/// Message of every conversion until the form is built.
const NOT_IMPLEMENTED: &str = "the JSON form of steps is not implemented yet";

/// Serde functions for a list of steps.
pub(crate) mod steps {
    use serde::de::Error as _;
    use serde::ser::Error as _;
    use serde::{Deserializer, Serializer};
    use turn_engine::ReplayStep;

    /// Writes a list of steps.
    pub(crate) fn serialize<S: Serializer>(
        _steps: &[ReplayStep],
        _serializer: S,
    ) -> Result<S::Ok, S::Error> {
        Err(S::Error::custom(super::NOT_IMPLEMENTED))
    }

    /// Reads a list of steps.
    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(
        _deserializer: D,
    ) -> Result<Vec<ReplayStep>, D::Error> {
        Err(D::Error::custom(super::NOT_IMPLEMENTED))
    }
}

/// Serde functions for a list of steps that may be absent.
pub(crate) mod optional_steps {
    use serde::de::Error as _;
    use serde::ser::Error as _;
    use serde::{Deserializer, Serializer};
    use turn_engine::ReplayStep;

    /// Writes an optional list of steps.
    pub(crate) fn serialize<S: Serializer>(
        _steps: &Option<Vec<ReplayStep>>,
        _serializer: S,
    ) -> Result<S::Ok, S::Error> {
        Err(S::Error::custom(super::NOT_IMPLEMENTED))
    }

    /// Reads an optional list of steps.
    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(
        _deserializer: D,
    ) -> Result<Option<Vec<ReplayStep>>, D::Error> {
        Err(D::Error::custom(super::NOT_IMPLEMENTED))
    }
}
