//! HTTP host adapter for Rex multiplexer mirroring (SRV-HST-029, SRV-HST-030).
//!
//! The transport-neutral service, per-client holds and owner-added SSH hosts
//! live in `lapis_app_core::services::rex`. This adapter admits the vault
//! client, resolves `cwd` inside its vault, and lends the owner's `RexHosts`
//! credential custody scope.
use super::{Host, Principal, Result};
use crate::credentials::CredentialNamespace;
use lapis_app_core::{
    credentials::{CredentialError, ScopedCredentialStore},
    services::rex::{Connector, MAX_WAIT, Rex, RexHosts},
};
use lapis_app_protocol::terminal::{
    MuxCommand, MuxEvents, MuxOutputs, MuxValue, RexHostCommand, RexHostValue,
};
use std::sync::Arc;
use uuid::Uuid;

/// The comment a generated Rex host key carries.
pub(super) const KEY_COMMENT: &str = "lapis-server";

impl Host {
    pub fn mux(
        &self,
        id: Uuid,
        principal: Principal,
        host: Option<Uuid>,
        command: MuxCommand,
    ) -> Result<MuxValue> {
        let client = self.client(id, principal)?;
        let value = self
            .rex_for(host)?
            .command(&id, |cwd| client.terminal_directory(cwd), command)
            .map_err(|error| error.0)?;
        self.client(id, principal)?;
        Ok(value)
    }

    pub fn mux_outputs(
        &self,
        id: Uuid,
        principal: Principal,
        host: Option<Uuid>,
        streams: &[(Uuid, u64)],
    ) -> Result<MuxOutputs> {
        self.client(id, principal)?;
        let value = self
            .rex_for(host)?
            .outputs(&id, streams, MAX_WAIT)
            .map_err(|error| error.0)?;
        self.client(id, principal)?;
        Ok(value)
    }

    pub fn mux_events(
        &self,
        id: Uuid,
        principal: Principal,
        host: Option<Uuid>,
        cursor: u64,
    ) -> Result<MuxEvents> {
        self.client(id, principal)?;
        let value = self
            .rex_for(host)?
            .events(&id, cursor, MAX_WAIT)
            .map_err(|error| error.0)?;
        self.client(id, principal)?;
        Ok(value)
    }

    /// Enables Rex with a custom connector; tests use the fake Rex Server.
    pub fn with_rex(mut self, connector: Connector) -> Self {
        self.rex = Arc::new(RexHosts::new(Rex::with_connector(connector), KEY_COMMENT));
        self.clients.on_retire(self.rex.clone());
        self
    }

    /// Enables a forwarded Rex with a custom connector, as
    /// `LAPIS_SERVER_REX_FORWARDED_SOCKET` does.
    pub fn with_forwarded_rex(mut self, connector: Connector) -> Self {
        self.rex = Arc::new(RexHosts::new(
            Rex::with_forwarded_connector(connector),
            KEY_COMMENT,
        ));
        self.clients.on_retire(self.rex.clone());
        self
    }
}

impl Host {
    /// The owner's `RexHosts` custody scope; unavailable without custody.
    fn rex_custody(&self) -> std::result::Result<Arc<dyn ScopedCredentialStore>, CredentialError> {
        let credentials = self
            .plugin_credentials
            .as_ref()
            .ok_or(CredentialError::Unavailable)?;
        credentials
            .store
            .scope(credentials.owner, CredentialNamespace::RexHosts)
    }

    /// The Rex a mux request addresses (SRV-HST-029, SRV-HST-030).
    fn rex_for(&self, host: Option<Uuid>) -> Result<Arc<Rex>> {
        self.rex
            .mirror(host, &|| self.rex_custody())
            .map_err(|error| error.0)
    }

    pub fn rex_hosts(
        &self,
        id: Uuid,
        principal: Principal,
        command: RexHostCommand,
    ) -> Result<RexHostValue> {
        self.client(id, principal)?;
        let value = self
            .rex
            .command(&|| self.rex_custody(), command)
            .map_err(|error| error.0)?;
        self.client(id, principal)?;
        Ok(value)
    }

    /// Lends credential custody to Rex hosts, as an installation does; tests
    /// use a disposable store.
    pub fn with_credential_custody(
        mut self,
        store: Arc<crate::credentials::CredentialStore>,
        owner: Uuid,
    ) -> Self {
        self.plugin_credentials = Some(super::plugin_credentials::PluginCredentials {
            store,
            owner,
            grants: Default::default(),
        });
        self
    }
}
