use super::{NetworkAuthority, request, validate_grants};
use crate::services::Result;
use lapis_plugin_jobs::{JobHost, JobNetworkGrant};
use serde_json::Value;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

/// A network-only guest port for native-owned service modules. Grants and
/// authority are installed by the native owner, never supplied by the guest.
pub struct NetworkBroker {
    authority: Arc<dyn NetworkAuthority>,
    grants: Vec<JobNetworkGrant>,
}
impl NetworkBroker {
    pub fn new(authority: Arc<dyn NetworkAuthority>, grants: Vec<JobNetworkGrant>) -> Result<Self> {
        validate_grants(&grants)?;
        authority.check_admission()?;
        Ok(Self { authority, grants })
    }
}
impl JobHost for NetworkBroker {
    fn invoke(&self, action: &str, input: Value) -> std::result::Result<Value, String> {
        self.invoke_until(action, input, Instant::now() + Duration::from_secs(30))
    }
    fn invoke_until(
        &self,
        action: &str,
        input: Value,
        deadline: Instant,
    ) -> std::result::Result<Value, String> {
        if action != "network.request" {
            return Err("Native service broker action denied".into());
        }
        request(self.authority.as_ref(), input, &self.grants, deadline)
            .map_err(|error| error.to_string())
    }
    fn cancelled(&self) -> bool {
        self.authority.check_admission().is_err()
    }
}
