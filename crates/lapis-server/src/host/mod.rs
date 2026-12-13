mod attachments;
mod backup;
pub(crate) mod content;
mod database;
mod history_index;
mod history_reader;
mod indexing;
mod management;
mod mcp_apps;
mod plugin_credentials;
mod plugin_oauth;
mod plugin_services;
mod remote_installation;
mod rex;
pub use lapis_app_core::services::rex::{
    REX_COMMAND_ENV, REX_FORWARDED_SOCKET_ENV, REX_SOCKET_ENV, start_server as start_rex_server,
};
pub use remote_installation::RemoteInstallation;
mod repository_backup;
mod repository_remotes;
mod repository_restore;
mod repository_sources;
mod tasks;
mod terminal;
pub mod turns;
mod workflows;
pub(crate) use management::Command as ManagementCommand;

use crate::config::Config;
use lapis_app_core::services::{Client, Runtime};
use lapis_app_protocol::{ClientDescriptor, ErrorCode, ManagedVault, Reply, Request, ServiceError};
use std::{
    collections::HashMap,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use uuid::Uuid;

pub type Result<T> = std::result::Result<T, ServiceError>;
pub const CLIENT_IDLE_TIMEOUT: Duration = Duration::from_secs(5 * 60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Principal {
    Token,
    Session(Uuid),
}

pub struct Host {
    ready: AtomicBool,
    pub(crate) content: Arc<content::Access>,
    pub(crate) mcp_apps: lapis_content_mcp::AppRegistry,
    runtime: Runtime,
    vaults: Vec<ManagedVault>,
    clients: attachments::Attachments,
    automatic_backup: bool,
    plugin_credentials: Option<plugin_credentials::PluginCredentials>,
    plugin_oauth: Option<Arc<lapis_app_core::plugin_oauth::PluginOAuth>>,
    plugin_services: lapis_app_core::services::plugin_services::PluginServiceRegistry,
    roots: HashMap<Uuid, lapis_app_core::vault::VaultRoot>,
    management: OnceLock<Arc<management::Management>>,
    rex: Arc<lapis_app_core::services::rex::RexHosts>,
}

pub fn error(code: ErrorCode, message: &str) -> ServiceError {
    ServiceError {
        code,
        message: message.into(),
    }
}

impl Host {
    /// Load immutable resources supplied by the owning application package before serving.
    pub fn with_bundled_skills(
        mut self,
        bundles: Vec<lapis_app_core::skills::PackagedSkill>,
    ) -> Self {
        self.content = Arc::new(content::Access::with_bundled(bundles));
        self.bind_workflow_operations();
        self
    }
    pub fn new(config: Config) -> std::io::Result<Self> {
        config.validate()?;
        Self::with_runtime(config, Runtime::default())
    }
    fn with_runtime(config: Config, runtime: Runtime) -> std::io::Result<Self> {
        let profile = crate::terminal_profile::enabled(
            std::env::var_os("LAPIS_SERVER_TERMINAL_PROFILE").as_deref(),
        );
        let runtime = runtime.with_terminal_shell(move |root, id| {
            crate::terminal_profile::command(root, id, profile)
        });
        if !config.vaults.is_empty() {
            config.validate()?;
        }
        let rex = Arc::new(lapis_app_core::services::rex::RexHosts::new(
            lapis_app_core::services::rex::Rex::from_env(
                std::env::var_os(REX_SOCKET_ENV).as_deref(),
                std::env::var_os(REX_COMMAND_ENV).as_deref(),
                std::env::var_os(REX_FORWARDED_SOCKET_ENV).as_deref(),
            )?,
            rex::KEY_COMMENT,
        ));
        let mut vaults = Vec::new();
        let mut roots = HashMap::new();
        for vault in config.vaults {
            let root = lapis_app_core::vault::VaultRoot::open(&vault.root)?;
            runtime
                .admit_root(vault.id, root.try_clone()?)
                .map_err(std::io::Error::other)?;
            roots.insert(vault.id, root);
            vaults.push(ManagedVault {
                vault_id: vault.id,
                name: vault.name,
                archived_at: None,
            });
        }
        let host = Self {
            ready: AtomicBool::new(true),
            content: Arc::new(content::Access::default()),
            mcp_apps: Default::default(),
            runtime,
            vaults,
            clients: attachments::Attachments::default(),
            automatic_backup: false,
            plugin_credentials: None,
            plugin_oauth: None,
            plugin_services: Default::default(),
            roots,
            management: OnceLock::new(),
            rex,
        };
        host.clients.on_retire(host.rex.clone());
        host.bind_workflow_operations();
        Ok(host)
    }

    /// Workflow plugin actions run the same native operations the content
    /// grants use, so they share the registry the host currently holds.
    fn bind_workflow_operations(&self) {
        self.runtime
            .bind_workflow_operations(self.content.operations.clone());
    }

    pub fn vaults(&self) -> Result<Vec<ManagedVault>> {
        match self.management.get() {
            Some(manager) => manager.catalogue.list(),
            None => Ok(self.vaults.clone()),
        }
    }

    pub fn attach(&self, vault: Uuid, principal: Principal) -> Result<ClientDescriptor> {
        self.expire_idle(Instant::now())?;
        let _admission = self
            .management
            .get()
            .map(|manager| manager.catalogue.admission(vault))
            .transpose()?;
        let client = self
            .runtime
            .get(vault)
            .and_then(|owner| owner.attach())
            .map_err(|e| e.0)?;
        let descriptor = client.descriptor();
        self.clients.insert(Arc::new(client), principal)?;
        Ok(descriptor)
    }

    pub fn execute(&self, client: Uuid, principal: Principal, request: Request) -> Result<Reply> {
        // Do not hold the attachment registry during file IO or service drain.
        let client = self.client(client, principal)?;
        Ok(client.execute(request))
    }

    pub fn detach(&self, client: Uuid, principal: Principal) -> Result<()> {
        self.expire_idle(Instant::now())?;
        self.clients.remove(client, principal)
    }

    pub fn heartbeat(&self, client: Uuid, principal: Principal) -> Result<()> {
        self.client(client, principal)?;
        Ok(())
    }

    pub fn expire_idle(&self, now: Instant) -> Result<usize> {
        let count = self.clients.expire(now)?;
        self.content
            .grants
            .prune_expired()
            .map_err(content::native)?;
        Ok(count)
    }

    pub(super) fn client(&self, id: Uuid, principal: Principal) -> Result<Arc<Client>> {
        self.clients.get(id, principal)
    }

    pub fn detach_principal(&self, principal: Principal) -> Result<()> {
        self.clients.retire_principal(principal)
    }

    pub fn close(&self, vault: Uuid) -> Result<()> {
        let _admission = self.content.admission()?;
        self.content.retire_generation();
        self.content
            .grants
            .revoke_vault(vault)
            .map_err(content::native)?;
        self.runtime.close_vault(vault).map_err(|e| e.0)?;
        self.clients.retire(Some(vault))?;
        Ok(())
    }

    pub(crate) fn ready(&self) -> bool {
        self.ready.load(Ordering::Acquire)
    }

    pub fn shutdown(&self) -> Result<()> {
        self.ready.store(false, Ordering::Release);
        let result = self.shutdown_owned();
        if result.is_err() {
            self.ready.store(true, Ordering::Release);
        }
        result
    }

    fn shutdown_owned(&self) -> Result<()> {
        if let Some(manager) = self.management.get() {
            manager.pause_and_drain()?;
        }
        self.content.stop_and_drain()?;
        let _admission = self.content.admission()?;
        self.content.cancellation.cancel();
        self.content.grants.shutdown().map_err(content::native)?;
        if let Err(error) = self.runtime.shutdown() {
            if let Some(manager) = self.management.get() {
                manager.resume();
            }
            return Err(error.0);
        }
        self.clients.retire(None)?;
        self.rex.shutdown();
        Ok(())
    }
}
mod plugin_operations;
