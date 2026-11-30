use super::*;
use crate::{credentials::ScopedCredentialStore, network::NetworkAuthority};
use serde_json::Value;
use std::time::Instant;

impl NetworkAuthority for broker::Broker {
    fn runtime(&self) -> &tokio::runtime::Handle {
        &self.owner.executor.handle
    }
    fn check_admission(&self) -> Result<()> {
        broker::Broker::check_admission(self)
    }
    fn credentials(&self) -> Result<Arc<dyn ScopedCredentialStore>> {
        self.credential_store()
    }
    fn mutation_started(&self) {
        self.external_effect.store(true, Ordering::Release);
    }
    fn mutation_uncertain(&self) {
        self.external_uncertain.store(true, Ordering::Release);
    }
}
impl broker::Broker {
    pub(super) fn network(
        &self,
        input: Value,
        grants: &[JobNetworkGrant],
        deadline: Instant,
    ) -> Result<Value> {
        crate::network::request(self, input, grants, deadline)
    }
}
