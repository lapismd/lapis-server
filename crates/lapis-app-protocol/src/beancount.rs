//! Transport-neutral Beancount application-service requests. Vault and plugin
//! authority are supplied by the admitted host session, never by this payload.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;
use uuid::Uuid;

use crate::content::validate_content_path;

pub const BEANCOUNT_API_MAJOR: u32 = 1;
pub const MAX_BEANCOUNT_BODY_BYTES: usize = 1024 * 1024;
pub const MAX_BEANCOUNT_BINARY_BYTES: usize = 2 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema, TS)]
#[serde(rename_all = "UPPERCASE")]
#[ts(rename_all = "UPPERCASE")]
pub enum BeancountMethod {
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema, TS)]
#[serde(deny_unknown_fields)]
pub struct BeancountQueryParameter {
    pub name: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, JsonSchema, TS)]
#[serde(deny_unknown_fields)]
pub struct BeancountServiceRequest {
    pub api_version: u32,
    pub request_id: Uuid,
    pub ledger_path: String,
    pub method: BeancountMethod,
    pub route: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub query: Vec<BeancountQueryParameter>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "unknown", optional)]
    pub body: Option<Value>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, JsonSchema, TS)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[ts(tag = "kind", rename_all = "snake_case")]
pub enum BeancountBody {
    Empty {},
    Json {
        #[ts(type = "unknown")]
        value: Value,
    },
    Text {
        media_type: String,
        text: String,
    },
    Binary {
        media_type: String,
        bytes: Vec<u8>,
    },
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, JsonSchema, TS)]
#[serde(deny_unknown_fields)]
pub struct BeancountServiceReply {
    pub request_id: Uuid,
    pub status: u16,
    pub body: BeancountBody,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BeancountValidationError {
    UnsupportedVersion,
    InvalidRequestId,
    InvalidLedgerPath,
    InvalidRoute,
    InvalidQuery,
    BodyTooLarge,
    InvalidReply,
}

fn bounded_text(value: &str, max: usize) -> bool {
    !value.is_empty() && value.len() <= max && !value.chars().any(char::is_control)
}

impl BeancountServiceRequest {
    /// Validate wire bounds before host admission. Physical confinement and
    /// plugin permission checks remain mandatory host responsibilities.
    pub fn validate(&self) -> Result<(), BeancountValidationError> {
        use BeancountValidationError::*;
        if self.api_version != BEANCOUNT_API_MAJOR {
            return Err(UnsupportedVersion);
        }
        if self.request_id.is_nil() {
            return Err(InvalidRequestId);
        }
        if validate_content_path(&self.ledger_path).is_err()
            || !self.ledger_path.ends_with(".beancount")
        {
            return Err(InvalidLedgerPath);
        }
        if self.route.len() > 1024
            || (!self.route.starts_with("/ingestion") && !self.route.starts_with("/rules"))
            || self.route.contains(['?', '#', '\\'])
            || self.route.chars().any(char::is_control)
            || self
                .route
                .split('/')
                .skip(1)
                .any(|part| part.is_empty() || matches!(part, "." | ".."))
        {
            return Err(InvalidRoute);
        }
        if self.query.len() > 32
            || self.query.iter().any(|part| {
                !bounded_text(&part.name, 128)
                    || part.value.len() > 4096
                    || part.value.chars().any(char::is_control)
            })
        {
            return Err(InvalidQuery);
        }
        if self.body.as_ref().is_some_and(|body| {
            serde_json::to_vec(body).map_or(true, |bytes| bytes.len() > MAX_BEANCOUNT_BODY_BYTES)
        }) {
            return Err(BodyTooLarge);
        }
        Ok(())
    }
}

impl BeancountServiceReply {
    pub fn validate(&self) -> Result<(), BeancountValidationError> {
        use BeancountValidationError::*;
        if self.request_id.is_nil() || !(100..=599).contains(&self.status) {
            return Err(InvalidReply);
        }
        let valid = match &self.body {
            BeancountBody::Empty {} => true,
            BeancountBody::Json { value } => {
                serde_json::to_vec(value).is_ok_and(|bytes| bytes.len() <= MAX_BEANCOUNT_BODY_BYTES)
            }
            BeancountBody::Text { media_type, text } => {
                bounded_text(media_type, 128) && text.len() <= MAX_BEANCOUNT_BODY_BYTES
            }
            BeancountBody::Binary { media_type, bytes } => {
                bounded_text(media_type, 128) && bytes.len() <= MAX_BEANCOUNT_BINARY_BYTES
            }
        };
        valid.then_some(()).ok_or(InvalidReply)
    }
}
