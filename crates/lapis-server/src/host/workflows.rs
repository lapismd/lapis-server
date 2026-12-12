use super::{Host, Principal, Result};
use lapis_app_core::{services::WorkflowStorage, vault::VaultRoot};
use lapis_app_protocol::workflows::{WorkflowCommand, WorkflowValue};
use std::{io, path::Path};
use uuid::Uuid;

/// Approval storage under the profile. Supplying it is the operator opt-in:
/// workflows run commands, so no profile enables them implicitly.
pub(super) fn select(profile: &Path) -> io::Result<WorkflowStorage> {
    let root = VaultRoot::open(profile)?;
    if let Err(error) = root.mkdir("workflows", false)
        && error.kind() != io::ErrorKind::AlreadyExists
    {
        return Err(error);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        root.open_directory("workflows")?
            .open(".")?
            .into_std()
            .set_permissions(std::fs::Permissions::from_mode(0o700))?;
    }
    root.verify_physical_root()?;
    WorkflowStorage::new(root.path().join("workflows"))?
        .with_operator_env(|name| std::env::var(name).ok())
}

impl Host {
    pub fn workflows(
        &self,
        id: Uuid,
        principal: Principal,
        command: WorkflowCommand,
    ) -> Result<WorkflowValue> {
        let value = self
            .client(id, principal)?
            .workflows(command)
            .map_err(|error| error.0)?;
        self.client(id, principal)?;
        Ok(value)
    }
}
