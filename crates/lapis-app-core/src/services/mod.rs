//! One vault owns IO and admitted work; clients only hold scoped attachments.
mod agent_bootstrap;
mod agent_context;
mod agent_skills;
mod backup;
mod byte_writes;
mod client;
pub mod content;
pub mod daily;
mod database;
mod editing_intents;
mod editors;
mod error;
mod file_changes;
mod files;
pub use file_changes::FileObservation;
mod guards;
mod history;
mod jobs;
pub use jobs::{
    CredentialScope as JobCredentialScope, JobStorage,
    NotificationDelivery as JobNotificationDelivery,
    credential_namespace as job_credential_namespace,
};
#[cfg(feature = "local-sibling-projections")]
mod indexing;
#[cfg(not(feature = "local-sibling-projections"))]
#[path = "indexing_closed.rs"]
mod indexing;
mod operations;
mod plugins;
mod protocol;
mod remotes;
pub mod rex;
pub use remotes::{
    NativeRemoteCredentials, RemoteCredentialAction, RemoteCredentialFuture, RemoteCredentials,
    RemoteStorage, RemoteTokenStore,
};
mod runtime;
mod state;
mod streams;
#[cfg(feature = "local-sibling-projections")]
mod tasks;
#[cfg(not(feature = "local-sibling-projections"))]
#[path = "tasks_closed.rs"]
mod tasks;
mod terminal;
mod turns;
mod work;
mod workflows;

pub use backup::{BackupStorage, HistoryIndexStatus};
pub use client::Client;
pub use database::DatabaseStorage;
pub use error::{Error, Result};
pub use history::{HistoryError, HistoryMethod};
pub use indexing::{IndexingStatus, SearchIndexingConfiguration, TrackedTaskStatus};
#[cfg(feature = "local-sibling-projections")]
pub use indexing::{TrackedTaskError, TrackedTaskFailure, TrackedTaskProvider};
pub use runtime::Runtime;
pub use state::VaultService;
pub use streams::FileSnapshot;
#[cfg(feature = "local-sibling-projections")]
pub use tasks::{
    PreparedTaskLifecycle, TaskLifecycleDisposition, TaskLifecycleError, TaskLifecycleFailure,
    TaskLifecycleJournal, TaskLifecyclePartial, TaskLifecyclePolicy, TaskLifecycleRequest,
    TaskLifecycleStatus, TaskLifecycleWrite, TaskObservationWrite, TaskRecoveryError,
    TaskWriteResult,
};
pub use tasks::{TaskStorage, TaskWriteError};
pub use terminal::{EnvInherit, ShellCommand, TerminalLaunchError};
pub use workflows::WorkflowStorage;
pub use turns::{
    AgentPolicy, ParticipantDelivery, ParticipantMessage, ParticipantMessageInput,
    ParticipantState, QueueEntry, QueueInput, QueuePhase, TurnQueue, TurnStorage,
};
pub use work::Work;
mod archive_operations;
pub mod plugin_operations;

mod packaged_skills;

pub mod plugin_services;

pub mod beancount;
