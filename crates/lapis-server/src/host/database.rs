use super::{Host, Principal, Result};
use crate::config::Config;
use lapis_app_core::{
    embedding::host::NativeEmbeddingHost,
    services::{BackupStorage, DatabaseStorage, Runtime},
    vault::VaultRoot,
};
use lapis_app_protocol::database::call::{DatabaseCall, DatabaseValue};
use std::{io, path::Path};
use uuid::Uuid;

impl Host {
    pub(crate) fn observation_client(
        &self,
        id: Uuid,
        principal: Principal,
        vault: Uuid,
        generation: Uuid,
    ) -> Result<std::sync::Arc<lapis_app_core::services::Client>> {
        let client = self.client(id, principal)?;
        let descriptor = client.descriptor();
        if descriptor.vault_id != vault || descriptor.generation != generation {
            return Err(super::error(
                lapis_app_protocol::ErrorCode::PermissionDenied,
                "Database observation scope is not admitted",
            ));
        }
        Ok(client)
    }
    /// Installation-only selection; HTTP callers never supply this profile.
    pub fn with_profile(config: Config, profile: &Path) -> io::Result<Self> {
        Self::with_profile_and_agents(config, profile, Vec::new())
    }
    pub fn with_profile_and_agents(
        config: Config,
        profile: &Path,
        agents: Vec<super::turns::AgentConfig>,
    ) -> io::Result<Self> {
        Self::profile(config, profile, agents, false, None, false)
    }
    /// Explicit installation selection. Browser commands cannot select storage.
    pub fn with_indexed_history(
        config: Config,
        profile: &Path,
        agents: Vec<super::turns::AgentConfig>,
    ) -> io::Result<Self> {
        Self::profile(config, profile, agents, true, None, false)
    }
    /// Executable startup explicitly selects credential custody and host transport.
    pub fn with_remote_profile(
        config: Config,
        profile: &Path,
        agents: Vec<super::turns::AgentConfig>,
        indexed_history: bool,
        remotes: super::RemoteInstallation,
    ) -> io::Result<Self> {
        Self::profile(config, profile, agents, indexed_history, Some(remotes), false)
    }
    /// Explicit installation opt-in to declarative workflows, which run
    /// commands from `.lapis/workflows/` once a definition is approved.
    pub fn with_workflows(
        config: Config,
        profile: &Path,
        agents: Vec<super::turns::AgentConfig>,
        indexed_history: bool,
        remotes: Option<super::RemoteInstallation>,
    ) -> io::Result<Self> {
        Self::profile(config, profile, agents, indexed_history, remotes, true)
    }
    fn profile(
        config: Config,
        profile: &Path,
        agents: Vec<super::turns::AgentConfig>,
        indexed_history: bool,
        remotes: Option<super::RemoteInstallation>,
        workflows: bool,
    ) -> io::Result<Self> {
        if !config.vaults.is_empty() {
            config.validate()?;
        }
        let (database, backup) = storage(profile, &config)?;
        let root = VaultRoot::open(profile)?;
        if let Err(error) = root.mkdir("plugin-jobs", false)
            && error.kind() != io::ErrorKind::AlreadyExists
        {
            return Err(error);
        }
        let mut jobs = lapis_app_core::services::JobStorage::new(&profile.join("plugin-jobs"))
            .map_err(io::Error::other)?;
        let selected_remotes = remotes
            .map(|remotes| remotes.select(profile, &config))
            .transpose()?;
        if let Some((_, credentials)) = &selected_remotes {
            jobs = jobs.with_credentials(credentials.jobs());
        }
        let mut runtime = Runtime::with_database(database)
            .with_jobs(jobs)
            .with_backup(backup.with_history_indexing(indexed_history))
            .with_tasks(super::tasks::storage::select(profile)?);
        if let Some(storage) = super::turns::storage::select(profile, &config, agents)? {
            runtime = runtime.with_turns(storage);
        }
        if workflows {
            runtime = runtime.with_workflows(super::workflows::select(profile)?);
        }
        let credentials = if let Some((remote, credentials)) = selected_remotes {
            runtime = runtime.with_remotes(remote);
            Some(credentials)
        } else {
            None
        };
        let mut host = Self::with_runtime(config, runtime)?;
        host.automatic_backup = true;
        host.plugin_credentials = credentials;
        Ok(host)
    }
    pub async fn database(
        &self,
        client: Uuid,
        principal: Principal,
        call: DatabaseCall,
    ) -> Result<DatabaseValue> {
        self.client(client, principal)?
            .call_database(call)
            .await
            .map_err(|error| error.0)
    }
}

fn storage(profile: &Path, config: &Config) -> io::Result<(DatabaseStorage, BackupStorage)> {
    if !profile.is_absolute()
        || !std::fs::symlink_metadata(profile).is_ok_and(|entry| entry.is_dir())
    {
        return Err(io::Error::other(
            "Server profile requires an existing physical directory",
        ));
    }
    let root = VaultRoot::open(profile)?;
    let database = root.path().join("databases");
    let models = root.path().join("models");
    let history = root.path().join("vault-history");
    for vault in &config.vaults {
        let vault = vault.root.canonicalize()?;
        if root.path().starts_with(&vault)
            || [&database, &models, &history]
                .iter()
                .any(|storage| storage.starts_with(&vault) || vault.starts_with(storage))
        {
            return Err(io::Error::other(
                "Server database/cache/history storage must stay outside vault content",
            ));
        }
    }
    for name in ["databases", "models", "vault-history"] {
        if let Err(error) = root.mkdir(name, false)
            && error.kind() != io::ErrorKind::AlreadyExists
        {
            return Err(error);
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            root.open_directory(name)?
                .open(".")?
                .into_std()
                .set_permissions(std::fs::Permissions::from_mode(0o700))?;
        }
    }
    root.verify_physical_root()?;
    let embeddings = NativeEmbeddingHost::managed(&models).map_err(io::Error::other)?;
    let storage = DatabaseStorage::new(&database, embeddings).map_err(io::Error::other)?;
    root.verify_physical_root()?;
    let backup = BackupStorage::new(&history).map_err(io::Error::other)?;
    Ok((storage, backup))
}
