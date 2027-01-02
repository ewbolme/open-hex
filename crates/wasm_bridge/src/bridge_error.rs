//! The typed failure of a bridge method (design §2.7.2).

/// Why a method of [`crate::BridgeCore`] failed, without any text of the caller's input.
#[derive(Debug)]
pub struct BridgeError {}

impl BridgeError {
    /// Returns the bridge error code, for example `MATCH_NOT_OPEN`.
    #[must_use]
    pub fn code(&self) -> &str {
        todo!("wasm_bridge: BridgeError::code")
    }

    /// Returns the whole `BridgeErrorDto` as JSON text.
    #[must_use]
    pub fn to_json(&self) -> String {
        todo!("wasm_bridge: BridgeError::to_json")
    }
}
