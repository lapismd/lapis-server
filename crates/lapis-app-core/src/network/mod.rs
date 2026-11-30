//! Shared bounded native IO. Hosts retain admission, effects and credentials.
mod broker;
mod policy;
mod transport;

pub use broker::NetworkBroker;

use crate::{
    credentials::ScopedCredentialStore,
    services::{Error, Result},
};
use lapis_app_protocol::ErrorCode;
use lapis_plugin_jobs::JobNetworkGrant;
use serde_json::Value;
use std::{sync::Arc, time::Instant};

/// A counted, installation-owned authority retained through request completion.
/// Implementations must fence revoked or closed scopes on every admission check.
pub trait NetworkAuthority: Send + Sync {
    fn runtime(&self) -> &tokio::runtime::Handle;
    fn check_admission(&self) -> Result<()>;
    fn credentials(&self) -> Result<Arc<dyn ScopedCredentialStore>>;
    fn mutation_started(&self);
    fn mutation_uncertain(&self);
}
fn invalid(message: &str) -> Error {
    Error::new(ErrorCode::InvalidRequest, message)
}

pub fn validate_grants(grants: &[JobNetworkGrant]) -> Result<()> {
    policy::validate(grants)
}

/// Call only on the owning native blocking worker. DNS, headers and body reads
/// share one terminal deadline, admission checks and protected credential scope.
pub fn request(
    authority: &dyn NetworkAuthority,
    input: Value,
    grants: &[JobNetworkGrant],
    deadline: Instant,
) -> Result<Value> {
    authority.check_admission()?;
    transport::Transport { authority }.request(input, grants, deadline)
}
