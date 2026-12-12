//! Engine types to protocol types.
use lapis_app_protocol::workflows::{
    WorkflowEvidence, WorkflowEvidenceData, WorkflowRun, WorkflowRunStatus, WorkflowStepStatus,
    WorkflowStream, WorkflowSummary,
};
use lapis_workflow_core::definition::Trigger;
use lapis_workflow_core::run::{Evidence, EvidenceData, Run, RunStatus, StepStatus, Stream};

use super::definitions::Loaded;

pub(super) fn summary(loaded: &Loaded, approved: Option<&str>) -> WorkflowSummary {
    match &loaded.definition {
        Ok(definition) => {
            let fingerprint = loaded
                .fingerprint
                .clone()
                .unwrap_or_else(|| definition.fingerprint());
            WorkflowSummary {
                name: loaded.name.clone(),
                path: loaded.path.clone(),
                enabled: definition.enabled,
                approved: approved == Some(fingerprint.as_str()),
                fingerprint: Some(fingerprint),
                triggers: definition.on.iter().map(trigger_kind).collect(),
                actions: definition.actions.len() as u32,
                problem: None,
            }
        }
        Err(problem) => WorkflowSummary {
            name: loaded.name.clone(),
            path: loaded.path.clone(),
            enabled: false,
            fingerprint: None,
            approved: false,
            triggers: Vec::new(),
            actions: 0,
            problem: Some(problem.clone()),
        },
    }
}

fn trigger_kind(trigger: &Trigger) -> String {
    match trigger {
        Trigger::Manual => "manual",
        Trigger::Schedule(_) => "schedule",
        Trigger::Note(_) => "note",
        Trigger::Query(_) => "query",
        Trigger::Plugin(_) => "plugin",
    }
    .into()
}

pub(super) fn run(run: Run) -> WorkflowRun {
    WorkflowRun {
        id: run.id,
        workflow: run.workflow,
        status: status(run.status),
        trigger: run.trigger.kind,
        created_ms: run.created_ms,
        finished_ms: run.finished_ms,
    }
}

pub(super) fn status(status: RunStatus) -> WorkflowRunStatus {
    match status {
        RunStatus::Pending => WorkflowRunStatus::Pending,
        RunStatus::Running => WorkflowRunStatus::Running,
        RunStatus::CancelRequested => WorkflowRunStatus::CancelRequested,
        RunStatus::Completed => WorkflowRunStatus::Completed,
        RunStatus::Failed => WorkflowRunStatus::Failed,
        RunStatus::Cancelled => WorkflowRunStatus::Cancelled,
        RunStatus::Skipped => WorkflowRunStatus::Skipped,
    }
}

pub(super) fn evidence(row: Evidence) -> WorkflowEvidence {
    let data = match row.data {
        EvidenceData::Log { step, stream, text } => WorkflowEvidenceData::Log {
            step,
            stream: match stream {
                Stream::Stdout => WorkflowStream::Stdout,
                Stream::Stderr => WorkflowStream::Stderr,
            },
            text,
        },
        EvidenceData::Step {
            step,
            status,
            output,
        } => WorkflowEvidenceData::Step {
            step,
            status: match status {
                StepStatus::Running => WorkflowStepStatus::Running,
                StepStatus::Completed => WorkflowStepStatus::Completed,
                StepStatus::Failed => WorkflowStepStatus::Failed,
                StepStatus::Cancelled => WorkflowStepStatus::Cancelled,
            },
            output,
        },
        EvidenceData::Note { text } => WorkflowEvidenceData::Note { text },
    };
    WorkflowEvidence {
        sequence: row.sequence,
        at_ms: row.at_ms,
        data,
    }
}
