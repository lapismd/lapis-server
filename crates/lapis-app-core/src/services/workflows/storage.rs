//! Host storage and operator policy for workflows (SRV-WFL-009, SRV-WFL-017).
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use chrono_tz::Tz;
use lapis_workflow_core::executor::WebhookConfig;
use lapis_workflow_core::run::{Clock, SystemClock};

use crate::services::plugin_operations::OperationRegistry;

const DEFAULT_MAX_RUNS: usize = 200;
const DEFAULT_MAX_RUNNING: usize = 4;
/// How often plugin trigger sidecar files are compared with their baselines.
const DEFAULT_PLUGIN_POLL: Duration = Duration::from_millis(500);

/// Comma-separated webhook hosts the operator allows; unset allows none.
pub const WEBHOOK_HOSTS_ENV: &str = "LAPIS_SERVER_WORKFLOW_WEBHOOK_HOSTS";
/// `1` lets webhooks reach loopback, private and link-local addresses.
pub const WEBHOOK_PRIVATE_ENV: &str = "LAPIS_SERVER_WORKFLOW_WEBHOOK_ALLOW_PRIVATE";
/// IANA zone used by `cron` triggers that name none; `TZ` is the fallback, then UTC.
pub const TIMEZONE_ENV: &str = "LAPIS_SERVER_WORKFLOW_TIMEZONE";

/// The host's native operations, which may be supplied after the storage is
/// built because the host assembles its registry later (SRV-WFL-034).
#[derive(Default)]
pub(super) struct OperationSlot(RwLock<Option<Arc<OperationRegistry>>>);

impl OperationSlot {
    pub(super) fn get(&self) -> Option<Arc<OperationRegistry>> {
        self.0.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn set(&self, registry: Arc<OperationRegistry>) {
        *self.0.write().unwrap_or_else(|e| e.into_inner()) = Some(registry);
    }
}

/// Host storage for workflow approvals and limits. Supplying it is how an
/// operator enables workflows; a runtime without it reports them unsupported.
pub struct WorkflowStorage {
    pub(super) directory: PathBuf,
    pub(super) max_runs: usize,
    pub(super) max_running: usize,
    pub(super) webhook: WebhookConfig,
    pub(super) clock: Arc<dyn Clock>,
    pub(super) zone: Tz,
    pub(super) plugin_poll: Duration,
    pub(super) operations: Arc<OperationSlot>,
}

impl WorkflowStorage {
    pub fn new(directory: impl Into<PathBuf>) -> io::Result<Self> {
        let directory = directory.into();
        std::fs::create_dir_all(&directory)?;
        Ok(Self {
            directory,
            max_runs: DEFAULT_MAX_RUNS,
            max_running: DEFAULT_MAX_RUNNING,
            webhook: WebhookConfig::default(),
            clock: Arc::new(SystemClock),
            zone: Tz::UTC,
            plugin_poll: DEFAULT_PLUGIN_POLL,
            operations: Arc::default(),
        })
    }

    pub fn with_limits(mut self, max_runs: usize, max_running: usize) -> Self {
        self.max_runs = max_runs.max(1);
        self.max_running = max_running.max(1);
        self
    }

    /// Webhook policy; the default refuses every host.
    pub fn with_webhook(mut self, config: WebhookConfig) -> Self {
        self.webhook = config;
        self
    }

    /// The native operations plugin actions run. Without them every plugin
    /// action declaration is refused.
    pub fn with_operations(self, registry: Arc<OperationRegistry>) -> Self {
        self.bind_operations(registry);
        self
    }

    /// Supplies or replaces the native operations after construction.
    pub fn bind_operations(&self, registry: Arc<OperationRegistry>) {
        self.operations.set(registry);
    }

    /// Time source for debounce and schedules, injectable for tests.
    pub fn with_clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = clock;
        self
    }

    /// How often plugin trigger sidecar files are observed.
    pub fn with_plugin_poll(mut self, every: Duration) -> Self {
        self.plugin_poll = every.max(Duration::from_millis(10));
        self
    }

    /// Zone for `cron` triggers that name none.
    pub fn with_timezone(mut self, zone: Tz) -> Self {
        self.zone = zone;
        self
    }

    /// Reads the operator variables through `lookup`: the webhook allowlist,
    /// private-address permission and default time zone. A zone named in
    /// `LAPIS_SERVER_WORKFLOW_TIMEZONE` that does not parse is an error; an
    /// unusable `TZ` is ignored.
    pub fn with_operator_env(
        mut self,
        lookup: impl Fn(&str) -> Option<String>,
    ) -> io::Result<Self> {
        if let Some(hosts) = lookup(WEBHOOK_HOSTS_ENV) {
            self.webhook.allowed_hosts = hosts
                .split(',')
                .map(|host| host.trim().to_lowercase())
                .filter(|host| !host.is_empty())
                .collect();
        }
        self.webhook.allow_private = lookup(WEBHOOK_PRIVATE_ENV).as_deref() == Some("1");
        if let Some(name) = lookup(TIMEZONE_ENV) {
            self.zone = name.trim().parse().map_err(|_| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("{TIMEZONE_ENV} `{name}` is not an IANA time zone"),
                )
            })?;
        } else if let Some(zone) = lookup("TZ").and_then(|name| name.trim().parse().ok()) {
            self.zone = zone;
        }
        Ok(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &'static [(&'static str, &'static str)]) -> io::Result<WorkflowStorage> {
        let directory = tempfile::tempdir()?;
        WorkflowStorage::new(directory.path())?.with_operator_env(|name| {
            pairs
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, v)| (*v).to_string())
        })
    }

    #[test]
    fn webhook_policy_comes_from_the_operator_variables() {
        let storage = env(&[
            (WEBHOOK_HOSTS_ENV, " Hooks.Example.com, ,api.example.com "),
            (WEBHOOK_PRIVATE_ENV, "1"),
        ])
        .unwrap();
        assert_eq!(
            storage.webhook.allowed_hosts,
            ["hooks.example.com", "api.example.com"]
        );
        assert!(storage.webhook.allow_private);
        let bare = env(&[]).unwrap();
        assert!(bare.webhook.allowed_hosts.is_empty() && !bare.webhook.allow_private);
        assert!(
            !env(&[(WEBHOOK_PRIVATE_ENV, "true")])
                .unwrap()
                .webhook
                .allow_private
        );
    }

    #[test]
    fn the_default_zone_prefers_the_operator_variable_then_tz_then_utc() {
        assert_eq!(
            env(&[(TIMEZONE_ENV, "Europe/London"), ("TZ", "Asia/Tokyo")])
                .unwrap()
                .zone,
            Tz::Europe__London
        );
        assert_eq!(env(&[("TZ", "Asia/Tokyo")]).unwrap().zone, Tz::Asia__Tokyo);
        assert_eq!(env(&[("TZ", "not a zone")]).unwrap().zone, Tz::UTC);
        assert_eq!(env(&[]).unwrap().zone, Tz::UTC);
        let error = env(&[(TIMEZONE_ENV, "Mars/Olympus")])
            .err()
            .expect("rejected");
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    }
}
