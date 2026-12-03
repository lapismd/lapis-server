use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use uuid::Uuid;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BankAccount {
    pub id: String,
    pub source_account: String,
    pub default_currency: Option<String>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BankConnection {
    pub id: String,
    pub accounts: Vec<BankAccount>,
    pub config: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub presentation: Option<Value>,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Transaction {
    pub source: String,
    pub account: String,
    pub import_id: Option<String>,
    pub record: Value,
    pub normalization: Value,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Status {
    Running,
    Interrupted,
    Completed,
    Failed,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Operation {
    pub id: Uuid,
    pub source: String,
    pub account: String,
    pub status: Status,
    pub count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transactions: Option<BTreeMap<String, Transaction>>,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Batch {
    pub id: Uuid,
    pub source: String,
    pub status: Status,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub operations: Vec<Uuid>,
    pub count: usize,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct State {
    pub version: u32,
    pub connections: BTreeMap<String, BankConnection>,
    pub transactions: BTreeMap<String, Transaction>,
    pub checkpoints: BTreeMap<String, Value>,
    pub operations: Vec<Operation>,
    #[serde(default)]
    pub batches: Vec<Batch>,
}
impl Default for State {
    fn default() -> Self {
        Self {
            version: 1,
            connections: BTreeMap::new(),
            transactions: BTreeMap::new(),
            checkpoints: BTreeMap::new(),
            operations: Vec::new(),
            batches: Vec::new(),
        }
    }
}
pub(super) fn text(value: &str, max: usize) -> bool {
    !value.is_empty() && value.len() <= max && !value.chars().any(char::is_control)
}
pub(super) fn valid(connection: &BankConnection) -> bool {
    let id = &connection.id;
    let mut ids = std::collections::HashSet::new();
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        && connection.accounts.len() <= 128
        && connection.accounts.iter().all(|account| {
            text(&account.id, 256)
                && ids.insert(&account.id)
                && text(&account.source_account, 256)
                && account
                    .source_account
                    .split(':')
                    .next()
                    .is_some_and(|root| {
                        matches!(
                            root,
                            "Assets" | "Liabilities" | "Equity" | "Expenses" | "Income"
                        )
                    })
                && account.source_account.split(':').count() >= 2
                && account
                    .default_currency
                    .as_ref()
                    .is_none_or(|currency| text(currency, 16))
        })
        && connection
            .presentation
            .as_ref()
            .is_none_or(|value| super::presentation::valid(value, &connection.accounts))
        && connection.config.as_object().is_some_and(|config| {
            config.iter().all(|(key, value)| match key.as_str() {
                "includePending" => value.is_boolean(),
                "lookbackDays" => value.as_u64().is_some_and(|days| days <= 90),
                "syncStartDate" => value.as_str().is_some_and(|date| {
                    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").is_ok()
                }),
                _ => false,
            })
        })
}
