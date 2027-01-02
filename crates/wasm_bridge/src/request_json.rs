//! Reading requests and writing results as JSON text.

use scenario_schema::SideId;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::BridgeError;
use crate::dto::error::BridgeErrorCode;

/// Reads a request that must be one JSON object of type `Request`.
///
/// # Errors
///
/// `INVALID_REQUEST` when the text is not JSON, not an object, has an unknown field or does not
/// fit the type.
pub(crate) fn parse_request<Request: DeserializeOwned>(
    request_json: &str,
) -> Result<Request, BridgeError> {
    let malformed = || BridgeError::new(BridgeErrorCode::InvalidRequest);
    let request_value: serde_json::Value =
        serde_json::from_str(request_json).map_err(|_| malformed())?;
    // serde would also read a struct from a JSON array of its fields; the wire form is an object.
    if !request_value.is_object() {
        return Err(malformed());
    }
    serde_json::from_value(request_value).map_err(|_| malformed())
}

/// Reads a side identifier that a caller passed as plain text.
///
/// # Errors
///
/// `INVALID_REQUEST` when the text is not a valid identifier.
pub(crate) fn parse_side_id(side_id: &str) -> Result<SideId, BridgeError> {
    side_id
        .parse()
        .map_err(|_| BridgeError::invalid_request("the side identifier is not valid"))
}

/// Writes a result as JSON text.
///
/// # Errors
///
/// `INTERNAL_ERROR` when the value cannot be written.
pub(crate) fn to_json<Response: Serialize>(response: &Response) -> Result<String, BridgeError> {
    serde_json::to_string(response).map_err(|_| BridgeError::new(BridgeErrorCode::InternalError))
}
