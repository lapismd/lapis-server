use lapis_app_protocol::beancount::{BeancountServiceReply, BeancountServiceRequest};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub(super) const RECORD_SCHEMA: u32 = 1;
pub(super) const MAX_RECORDS: usize = 128;
pub(super) const MAX_RECORD_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RequestRecord {
    pub request_id: Uuid,
    pub fingerprint: String,
    pub request: BeancountServiceRequest,
    pub reply: BeancountServiceReply,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LedgerRecords {
    pub schema_version: u32,
    pub ledger_path: String,
    pub revision: u64,
    pub requests: Vec<RequestRecord>,
}

impl LedgerRecords {
    pub fn empty(ledger_path: &str) -> Self {
        Self {
            schema_version: RECORD_SCHEMA,
            ledger_path: ledger_path.to_owned(),
            revision: 0,
            requests: Vec::new(),
        }
    }
}
