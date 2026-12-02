//! Native-only registration. Guests cannot supply handlers, work or grants.
use super::{Client, Error, Result, Work};
use crate::credentials::PluginGrants;
use lapis_app_protocol::{ErrorCode, plugin_services::*};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};
use uuid::Uuid;

pub type PluginServiceHandler =
    dyn Fn(&str, Arc<Work>, PluginServiceCall) -> Result<Value> + Send + Sync;

struct Registration {
    operations: HashSet<String>,
    grants: PluginGrants,
    handler: Arc<PluginServiceHandler>,
}

#[derive(Default)]
pub struct PluginServiceRegistry {
    entries: HashMap<(String, u16), Registration>,
}

impl PluginServiceRegistry {
    /// Installation-approved identities, independently of attachment leases.
    pub fn approved_plugins(&self) -> Vec<String> {
        self.entries
            .values()
            .flat_map(|entry| entry.grants.ids().into_iter().map(str::to_owned))
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    pub fn register(
        &mut self,
        service: &str,
        version: u16,
        operations: &[&str],
        grants: PluginGrants,
        handler: Arc<PluginServiceHandler>,
    ) -> Result<()> {
        let key = (service.to_owned(), version);
        if !valid_service_name(service)
            || version == 0
            || operations.is_empty()
            || operations.len() > 128
            || operations.iter().any(|name| !valid_operation_name(name))
            || self.entries.len() >= 128
            || self.entries.contains_key(&key)
        {
            return Err(invalid());
        }
        let operation_set: HashSet<_> = operations.iter().map(|s| (*s).to_owned()).collect();
        if operation_set.len() != operations.len() {
            return Err(invalid());
        }
        self.entries.insert(
            key,
            Registration {
                operations: operation_set,
                grants,
                handler,
            },
        );
        Ok(())
    }

    fn allows(&self, plugin: &str) -> bool {
        self.entries
            .values()
            .any(|entry| entry.grants.contains(plugin))
    }

    fn resolve(&self, plugin: &str, call: &PluginServiceCall) -> Result<Arc<PluginServiceHandler>> {
        if !valid_service_name(&call.service)
            || !valid_operation_name(&call.operation)
            || call.version == 0
            || !valid_service_value(&call.input)
        {
            return Err(invalid());
        }
        self.entries
            .get(&(call.service.clone(), call.version))
            .filter(|entry| {
                entry.grants.contains(plugin) && entry.operations.contains(&call.operation)
            })
            .map(|entry| entry.handler.clone())
            .ok_or_else(Error::denied)
    }
}

#[derive(Default)]
pub(super) struct ServiceLeases {
    closed: bool,
    entries: HashMap<Uuid, String>,
}

impl ServiceLeases {
    pub(super) fn revoke(&mut self) {
        self.closed = true;
        self.entries.clear();
    }
}

impl Client {
    pub fn plugin_services(
        &self,
        command: PluginServiceCommand,
        registry: &PluginServiceRegistry,
    ) -> Result<PluginServiceReply> {
        // Always acquire service leases before vault state, including detach.
        let mut leases = self.service_leases.lock().map_err(|_| Error::busy())?;
        self.vault.lock()?.require_client(self.id)?;
        if leases.closed {
            return Err(Error::denied());
        }
        match command {
            PluginServiceCommand::Open { plugin } => {
                if !registry.allows(&plugin) {
                    return Err(Error::denied());
                }
                leases.entries.retain(|_, existing| existing != &plugin);
                if leases.entries.len() >= 128 {
                    return Err(Error::busy());
                }
                let lease = Uuid::new_v4();
                leases.entries.insert(lease, plugin);
                Ok(PluginServiceReply::Opened { lease })
            }
            PluginServiceCommand::Close { lease } => {
                // Idempotent close cannot reveal another attachment's scopes.
                leases.entries.remove(&lease);
                Ok(PluginServiceReply::Done)
            }
            PluginServiceCommand::Call { lease, request } => {
                let plugin = leases
                    .entries
                    .get(&lease)
                    .cloned()
                    .ok_or_else(Error::denied)?;
                let handler = registry.resolve(&plugin, &request)?;
                let work = Arc::new(self.vault.begin_work()?);
                drop(leases);
                let result = handler(&plugin, work, request);
                let leases = self.service_leases.lock().map_err(|_| Error::busy())?;
                self.vault.lock()?.require_client(self.id)?;
                if leases.closed || leases.entries.get(&lease) != Some(&plugin) {
                    return Err(Error::denied());
                }
                let value = result?;
                if !valid_service_value(&value) {
                    return Err(invalid());
                }
                Ok(PluginServiceReply::Value { value })
            }
        }
    }
}

fn invalid() -> Error {
    Error::new(ErrorCode::InvalidRequest, "Invalid plugin service message")
}
