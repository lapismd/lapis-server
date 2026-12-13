use lapis_app_protocol::workflows::*;
use ts_rs::{Config, TS};
pub(super) fn declarations(config: &Config) -> Vec<String> {
    vec![
        WorkflowSummary::decl(config),
        WorkflowRunStatus::decl(config),
        WorkflowRun::decl(config),
        WorkflowStream::decl(config),
        WorkflowStepStatus::decl(config),
        WorkflowEvidenceData::decl(config),
        WorkflowEvidence::decl(config),
        WorkflowEvidencePage::decl(config),
        WorkflowCriteria::decl(config),
        WorkflowCriteriaPreview::decl(config),
        PluginTriggerScalar::decl(config),
        PluginTriggerRule::decl(config),
        PluginTriggerSource::decl(config),
        PluginTriggerFieldType::decl(config),
        PluginTriggerPayloadField::decl(config),
        PluginTriggerDeclaration::decl(config),
        PluginActionInputType::decl(config),
        PluginActionInput::decl(config),
        PluginActionDeclaration::decl(config),
        WorkflowConditionScope::decl(config),
        WorkflowConditionErrorKind::decl(config),
        WorkflowConditionResult::decl(config),
        WorkflowCommand::decl(config),
        WorkflowValue::decl(config),
    ]
}
