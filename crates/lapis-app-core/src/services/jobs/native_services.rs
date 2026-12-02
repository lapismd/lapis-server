use super::*;
use crate::credentials::ScopedCredentialStore;

impl Work {
    pub(in crate::services) fn require_native_service_trust(&self) -> Result<()> {
        if self.cancellation_requested() {
            return Err(Error::denied());
        }
        let owner = self.vault.jobs()?;
        let stored = owner.store()?;
        if owner.stopped.load(Ordering::Acquire)
            || !stored.catalog.trusted
            || stored.catalog.safe_mode
        {
            return Err(Error::denied());
        }
        Ok(())
    }

    pub(in crate::services) fn native_service_runtime(&self) -> Result<tokio::runtime::Handle> {
        self.require_native_service_trust()?;
        Ok(self.vault.jobs()?.executor.handle.clone())
    }

    pub(in crate::services) fn native_service_credentials(
        &self,
        plugin: &str,
        scope: &str,
    ) -> Result<Arc<dyn ScopedCredentialStore>> {
        self.require_native_service_trust()?;
        let owner = self.vault.jobs()?;
        owner
            .credential_scope
            .as_ref()
            .ok_or_else(|| invalid("Native service credential custody unavailable"))?(
            self.vault.id,
            plugin,
            scope,
        )
        .map_err(|_| invalid("Native service credential custody unavailable or locked"))
    }
}
