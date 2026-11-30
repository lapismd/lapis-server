use super::BankProvider;
use lapis_plugin_jobs::{ExecutionLimits, JobHost, execute_value};
use reqwest::Url;
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, sync::Arc, time::Instant};

/// Installation-owned factory. It binds each connection to the existing native
/// network broker and shared host credential custody before any guest call.
pub type BankBrokerFactory = Arc<dyn Fn(&str) -> Result<Arc<dyn JobHost>, String> + Send + Sync>;

pub struct BankModuleProvider {
    source: String,
    brokers: BankBrokerFactory,
}
impl BankModuleProvider {
    /// The native installation must first admit the plugin artifact and obtain
    /// its expected digest. Neither module bytes nor digests come from IPC.
    pub fn new(
        source: String,
        expected: [u8; 32],
        brokers: BankBrokerFactory,
    ) -> Result<Self, String> {
        let actual: [u8; 32] = Sha256::digest(source.as_bytes()).into();
        if source.len() > 1024 * 1024 || actual != expected {
            return Err("Bank provider module identity mismatch".into());
        }
        Ok(Self { source, brokers })
    }
}
impl BankProvider for BankModuleProvider {
    fn execute(&self, request: &Value) -> Result<Value, String> {
        let source = request["sourceId"]
            .as_str()
            .ok_or("Invalid bank provider scope")?;
        let action = request["action"]
            .as_str()
            .ok_or("Invalid bank provider action")?;
        let mut url =
            Url::parse("https://www.lunchflow.app/api/v1/accounts").expect("Static provider URL");
        match action {
            "discover" => {}
            "sync" => {
                let account = request["accountId"]
                    .as_str()
                    .filter(|id| super::sync_model::text(id, 256))
                    .ok_or("Invalid bank account scope")?;
                url.path_segments_mut()
                    .map_err(|_| "Invalid provider URL")?
                    .push(account)
                    .push("transactions");
            }
            _ => return Err("Unsupported bank provider action".into()),
        }
        let broker = NetworkOnly {
            inner: (self.brokers)(source)?,
            expected: url,
            discovery: action == "discover",
        };
        execute_value(
            &self.source,
            request,
            Arc::new(broker),
            ExecutionLimits::default(),
        )
    }
}
struct NetworkOnly {
    inner: Arc<dyn JobHost>,
    expected: Url,
    discovery: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    url: String,
    method: String,
    credential: String,
    headers: BTreeMap<String, String>,
}
impl NetworkOnly {
    fn check(&self, action: &str, input: &Value) -> Result<(), String> {
        let denied = || "Bank provider network authority denied".to_string();
        if action != "network.request" {
            return Err(denied());
        }
        let request: Request = serde_json::from_value(input.clone()).map_err(|_| denied())?;
        let url = Url::parse(&request.url).map_err(|_| denied())?;
        if request.method != "GET"
            || request.credential != "api-key"
            || request.headers != BTreeMap::from([("accept".into(), "application/json".into())])
            || url.origin() != self.expected.origin()
            || url.path() != self.expected.path()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.fragment().is_some()
            || (self.discovery && url.query().is_some())
        {
            return Err(denied());
        }
        let mut keys = std::collections::HashSet::new();
        for (key, value) in url.query_pairs() {
            if !keys.insert(key.clone())
                || !match key.as_ref() {
                    "start_date" | "end_date" => {
                        chrono::NaiveDate::parse_from_str(&value, "%Y-%m-%d").is_ok()
                    }
                    "include_pending" => value == "true",
                    _ => false,
                }
            {
                return Err(denied());
            }
        }
        Ok(())
    }
}
impl JobHost for NetworkOnly {
    fn invoke(&self, action: &str, input: Value) -> Result<Value, String> {
        self.check(action, &input)?;
        self.inner.invoke(action, input)
    }
    fn invoke_until(&self, action: &str, input: Value, deadline: Instant) -> Result<Value, String> {
        self.check(action, &input)?;
        self.inner.invoke_until(action, input, deadline)
    }
    fn cancelled(&self) -> bool {
        self.inner.cancelled()
    }
}
