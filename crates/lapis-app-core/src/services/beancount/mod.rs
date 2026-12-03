//! Native bank admission and dispatch. No renderer supplies an executor or custody.
mod admission;
mod network;
mod pages;

use super::{Error, Result, Work, plugin_services::PluginServiceRegistry};
use crate::{
    beancount::{BankConnection, BankRecordStore, BankSyncService},
    credentials::{PluginGrants, SecretBytes, SecretName},
    network::{NetworkAuthority, NetworkBroker},
};
use lapis_app_protocol::{ErrorCode, plugin_services::PluginServiceCall};
use lapis_plugin_jobs::{JobHost, JobNetworkGrant};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

pub type BankNetworkFactory = Arc<
    dyn Fn(Arc<dyn NetworkAuthority>, Vec<JobNetworkGrant>) -> Result<Arc<dyn JobHost>>
        + Send
        + Sync,
>;

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Project {
    id: String,
    entry: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Collection {
    Connections,
    Transactions,
    Operations,
    Batches,
}

// Arbitrary input may include a write-only credential; never derive Debug.
#[derive(Deserialize)]
#[serde(tag = "operation", deny_unknown_fields)]
enum Command {
    #[serde(rename = "credential.status")]
    CredentialStatus { project: Project, source: String },
    #[serde(rename = "credential.set")]
    CredentialSet {
        project: Project,
        source: String,
        value: Option<String>,
    },
    #[serde(rename = "connection.configure")]
    Configure {
        project: Project,
        connection: BankConnection,
    },
    #[serde(rename = "connections.replace")]
    Replace {
        project: Project,
        connections: Vec<BankConnection>,
        expected: String,
    },
    #[serde(rename = "accounts.discover")]
    Discover { project: Project, source: String },
    #[serde(rename = "account.sync")]
    Sync {
        project: Project,
        source: String,
        account: String,
    },
    #[serde(rename = "source.sync")]
    SourceSync { project: Project, source: String },
    #[serde(rename = "run.page")]
    RunPage {
        project: Project,
        run: String,
        cursor: Option<String>,
        limit: Option<u16>,
    },
    #[serde(rename = "snapshot.page")]
    Page {
        project: Project,
        collection: Collection,
        cursor: Option<String>,
        limit: Option<u16>,
    },
}
impl Command {
    fn project(&self) -> &Project {
        match self {
            Self::CredentialStatus { project, .. }
            | Self::CredentialSet { project, .. }
            | Self::Configure { project, .. }
            | Self::Replace { project, .. }
            | Self::Discover { project, .. }
            | Self::Sync { project, .. }
            | Self::SourceSync { project, .. }
            | Self::RunPage { project, .. }
            | Self::Page { project, .. } => project,
        }
    }
}

pub fn register_bank_service(
    registry: &mut PluginServiceRegistry,
    grants: PluginGrants,
) -> Result<()> {
    register_bank_service_with_network(
        registry,
        grants,
        Arc::new(|authority, grants| {
            Ok(Arc::new(NetworkBroker::new(authority, grants)?) as Arc<dyn JobHost>)
        }),
    )
}

/// A native-only transport port for host composition and acceptance. Never wire
/// a guest-selected factory or bypass the network authority in production.
pub fn register_bank_service_with_network(
    registry: &mut PluginServiceRegistry,
    grants: PluginGrants,
    factory: BankNetworkFactory,
) -> Result<()> {
    if !grants.contains("beancount") {
        return Ok(());
    }
    let grants = PluginGrants::parse("beancount").expect("Static plugin identity");
    registry.register(
        "beancount",
        1,
        &[
            "credential.status",
            "credential.set",
            "connection.configure",
            "connections.replace",
            "accounts.discover",
            "account.sync",
            "source.sync",
            "run.page",
            "snapshot.page",
        ],
        grants,
        Arc::new(move |plugin, work, call| {
            if plugin != "beancount" {
                return Err(Error::denied());
            }
            dispatch(work, call, factory.clone())
        }),
    )
}

fn dispatch(
    work: Arc<Work>,
    call: PluginServiceCall,
    factory: BankNetworkFactory,
) -> Result<Value> {
    let mut fields = match call.input {
        Value::Object(fields) => fields,
        _ => return Err(invalid("Invalid bank request")),
    };
    if fields.contains_key("operation") {
        return Err(invalid("Invalid bank request"));
    }
    fields.insert("operation".into(), Value::String(call.operation));
    let command: Command = serde_json::from_value(Value::Object(fields))
        .map_err(|_| invalid("Invalid bank request"))?;
    let project = command.project().clone();
    let installed = admission::admit(&work, &project, None)?;
    let records =
        BankRecordStore::open(&installed.root, work.vault.id, &project.id, &project.entry)?;
    let provider = network::provider(work.clone(), project.clone(), &installed, factory)?;
    let mut service = BankSyncService::open(records, provider.clone())?;
    let slot = SecretName::new("api-key").expect("Static slot");
    let reply = match command {
        Command::CredentialStatus { source, .. } => {
            let configured = network::credentials(&work, &project, &source)?
                .get(&slot)
                .map_err(|_| invalid("Bank credential unavailable or locked"))?
                .is_some();
            json!({"configured":configured})
        }
        Command::CredentialSet { source, value, .. } => {
            let store = network::credentials(&work, &project, &source)?;
            let configured = value.is_some();
            if let Some(value) = value {
                let bytes = SecretBytes::new(value.into_bytes())
                    .map_err(|_| invalid("Bank credential exceeds bounds"))?;
                if bytes.expose_secret().is_empty() {
                    return Err(invalid("Bank credential cannot be empty"));
                }
                store.set(&slot, &bytes)
            } else {
                store.delete(&slot)
            }
            .map_err(|_| invalid("Bank credential unavailable or locked"))?;
            json!({"configured":configured})
        }
        Command::Configure { connection, .. } => {
            service.configure(connection)?;
            json!({"configured":true})
        }
        Command::Replace {
            connections,
            expected,
            ..
        } => {
            service.replace_connections(connections, &expected)?;
            json!({"configured":true})
        }
        Command::Discover { source, .. } => {
            network::credentials(&work, &project, &source)?
                .get(&slot)
                .map_err(|_| invalid("Bank credential unavailable or locked"))?
                .ok_or_else(|| invalid("Bank credential is not configured"))?;
            provider.execute(&json!({"action":"discover","sourceId":source,"now":chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis,true)}))
                .map_err(|_| invalid("Bank discovery failed"))?
        }
        Command::Sync {
            source, account, ..
        } => json!({"operationId":service.sync(&source,&account)?.to_string()}),
        Command::SourceSync { source, .. } => {
            json!({"batchId":service.sync_source(&source)?.to_string()})
        }
        Command::RunPage {
            run, cursor, limit, ..
        } => pages::run(
            service.snapshot()?,
            service.record_version().unwrap_or("empty"),
            &run,
            cursor,
            limit,
        )?,
        Command::Page {
            collection,
            cursor,
            limit,
            ..
        } => {
            let snapshot = service.snapshot()?;
            pages::page(
                snapshot,
                service.record_version().unwrap_or("empty"),
                collection,
                cursor,
                limit,
            )?
        }
    };
    admission::admit(&work, &project, Some(&installed.fingerprint))?;
    Ok(reply)
}

fn invalid(message: &str) -> Error {
    Error::new(ErrorCode::InvalidRequest, message)
}
