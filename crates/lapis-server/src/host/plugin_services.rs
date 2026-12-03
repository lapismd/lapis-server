use super::{Host, Principal, Result};
use lapis_app_core::services::plugin_services::PluginServiceRegistry;
use lapis_app_protocol::plugin_services::{PluginServiceCommand, PluginServiceReply};
use uuid::Uuid;

impl Host {
    /// Native installation composition only; never selected from an HTTP body.
    pub fn with_plugin_services(mut self, registry: PluginServiceRegistry) -> Self {
        self.plugin_services = registry;
        self
    }
    pub(crate) fn has_plugin_service_grants(&self) -> bool {
        !self.plugin_services.approved_plugins().is_empty()
    }
    pub(crate) fn plugin_service_grants(
        &self,
        client: Uuid,
        principal: Principal,
    ) -> Result<Vec<String>> {
        self.client(client, principal)?;
        Ok(self.plugin_services.approved_plugins())
    }
    pub(crate) fn plugin_services(
        &self,
        client: Uuid,
        principal: Principal,
        command: PluginServiceCommand,
    ) -> Result<PluginServiceReply> {
        self.client(client, principal)?
            .plugin_services(command, &self.plugin_services)
            .map_err(|e| e.0)
    }
}
