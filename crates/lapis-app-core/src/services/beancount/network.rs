use super::{BankNetworkFactory, Project, admission, invalid};
use crate::{
    beancount::{BankModuleProvider, BankProvider},
    credentials::ScopedCredentialStore,
    network::NetworkAuthority,
    services::{Result, Work},
};
use lapis_plugin_jobs::{JobCredentialBinding, JobNetworkGrant};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

struct Authority {
    work: Arc<Work>,
    project: Project,
    fingerprint: String,
    source: String,
    runtime: tokio::runtime::Handle,
    deadline: Instant,
}
impl NetworkAuthority for Authority {
    fn runtime(&self) -> &tokio::runtime::Handle {
        &self.runtime
    }
    fn check_admission(&self) -> Result<()> {
        if Instant::now() >= self.deadline {
            return Err(invalid("Bank request budget expired"));
        }
        admission::admit(&self.work, &self.project, Some(&self.fingerprint))?;
        Ok(())
    }
    fn credentials(&self) -> Result<Arc<dyn ScopedCredentialStore>> {
        self.check_admission()?;
        credentials(&self.work, &self.project, &self.source)
    }
    fn mutation_started(&self) {}
    fn mutation_uncertain(&self) {}
}

pub(super) fn credentials(
    work: &Work,
    project: &Project,
    source: &str,
) -> Result<Arc<dyn ScopedCredentialStore>> {
    if source.is_empty()
        || source.len() > 128
        || !source
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(invalid("Invalid bank source identity"));
    }
    // Colons cannot occur in project/source identifiers or real job IDs.
    work.native_service_credentials(
        "beancount",
        &format!("bank-service:{}:{source}", project.id),
    )
}

pub(super) fn provider(
    work: Arc<Work>,
    project: Project,
    installed: &admission::Installed,
    factory: BankNetworkFactory,
) -> Result<Arc<dyn BankProvider>> {
    let runtime = work.native_service_runtime()?;
    let fingerprint = installed.fingerprint.clone();
    let module = installed.module.clone();
    let digest: [u8; 32] = Sha256::digest(module.as_bytes()).into();
    let admitted_work = work.clone();
    let admitted_project = project.clone();
    let admitted_fingerprint = fingerprint.clone();
    let brokers = Arc::new(move |source: &str| {
        let authority = Arc::new(Authority {
            work: work.clone(),
            project: project.clone(),
            fingerprint: fingerprint.clone(),
            source: source.into(),
            runtime: runtime.clone(),
            deadline: Instant::now() + Duration::from_secs(30),
        });
        authority.check_admission().map_err(|e| e.to_string())?;
        factory(
            authority,
            vec![JobNetworkGrant {
                origin: "https://www.lunchflow.app".into(),
                methods: vec!["GET".into()],
                allow_private_network: false,
                credentials: vec![JobCredentialBinding {
                    id: "api-key".into(),
                    header: "x-api-key".into(),
                    prefix: String::new(),
                }],
            }],
        )
        .map_err(|e| e.to_string())
    });
    Ok(Arc::new(AdmittedProvider {
        inner: BankModuleProvider::new(module, digest, brokers)
            .map_err(|_| invalid("Bank module unavailable"))?,
        work: admitted_work,
        project: admitted_project,
        fingerprint: admitted_fingerprint,
    }))
}

// Recheck after normalization, before BankSyncService can publish records or
// advance its checkpoint. Observer closure does not revoke this counted Work.
struct AdmittedProvider {
    inner: BankModuleProvider,
    work: Arc<Work>,
    project: Project,
    fingerprint: String,
}
impl BankProvider for AdmittedProvider {
    fn execute(&self, request: &Value) -> std::result::Result<Value, String> {
        let check = || {
            admission::admit(&self.work, &self.project, Some(&self.fingerprint))
                .map(|_| ())
                .map_err(|_| "Bank provider admission revoked".to_string())
        };
        check()?;
        let result = self.inner.execute(request)?;
        check()?;
        Ok(result)
    }
}
