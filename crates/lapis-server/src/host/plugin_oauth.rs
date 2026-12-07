use super::{Host, Principal, Result, error};
use lapis_app_core::plugin_oauth::{
    Availability, ConnectionSummary, PluginOAuth, PluginOAuthCommand, PluginOAuthReply,
};
use lapis_app_protocol::ErrorCode;
use std::sync::Arc;
use uuid::Uuid;

impl Host {
    /// Enable host-run plugin OAuth. Composition supplies it only when the
    /// master key, the control database and a provider client are configured.
    pub fn with_plugin_oauth(mut self, oauth: Arc<PluginOAuth>) -> Self {
        self.plugin_oauth = Some(oauth);
        self
    }

    pub(crate) fn has_plugin_oauth(&self) -> bool {
        self.plugin_oauth.is_some()
    }

    fn oauth(&self) -> Result<&Arc<PluginOAuth>> {
        self.plugin_oauth
            .as_ref()
            .ok_or_else(|| error(ErrorCode::Unsupported, "Plugin OAuth is unavailable"))
    }

    pub(crate) fn plugin_oauth_availability(
        &self,
        client: Uuid,
        principal: Principal,
    ) -> Result<Availability> {
        self.client(client, principal)?;
        Ok(self.oauth()?.availability())
    }

    pub(crate) async fn plugin_oauth(
        &self,
        client: Uuid,
        principal: Principal,
        command: PluginOAuthCommand,
    ) -> Result<PluginOAuthReply> {
        let vault = self.client(client, principal)?.descriptor().vault_id;
        let oauth = self.oauth()?.clone();
        oauth.call(vault, client, command).await
    }

    pub(crate) async fn complete_plugin_oauth(
        &self,
        state: Option<&str>,
        code: Option<&str>,
        provider_error: Option<&str>,
    ) -> Result<ConnectionSummary> {
        let oauth = self.oauth()?.clone();
        oauth.complete(state, code, provider_error).await
    }
}
