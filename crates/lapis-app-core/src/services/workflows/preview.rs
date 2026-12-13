//! The `criteria_preview` command (SRV-WFL-026).
use lapis_app_protocol::ErrorCode;
use lapis_app_protocol::workflows::{
    WORKFLOW_PREVIEW_LIMIT, WorkflowCriteria, WorkflowCriteriaPreview,
};
use serde_json::{Map, Value};

use super::core::Core;
use super::criteria::{Criteria, prepare};
use crate::services::{Error, Result};

const DEFAULT_LIMIT: u32 = 20;

impl Core {
    /// Validates criteria and runs them read-only; no run starts.
    pub(super) async fn preview(
        &self,
        criteria: WorkflowCriteria,
        limit: Option<u32>,
    ) -> Result<WorkflowCriteriaPreview> {
        let limit = limit
            .unwrap_or(DEFAULT_LIMIT)
            .clamp(1, WORKFLOW_PREVIEW_LIMIT) as usize;
        let criteria = match criteria {
            WorkflowCriteria::Filters { filters } => Criteria::Filters(filters),
            WorkflowCriteria::Sql { sql } => Criteria::Sql(sql),
        };
        let prepared = prepare(&criteria, false)?;
        let database = self.database().ok_or_else(|| {
            Error::new(
                ErrorCode::IndexRequired,
                "Select the metadata index before previewing note criteria",
            )
        })?;
        let rows = prepared.rows(&database, limit).await?;
        let path = rows.columns.iter().position(|c| c == "path").unwrap_or(0);
        let paths = rows
            .rows
            .iter()
            .filter_map(|row| row.get(path).and_then(Value::as_str).map(str::to_owned))
            .collect();
        let sample = rows
            .rows
            .iter()
            .map(|row| -> Map<String, Value> {
                rows.columns
                    .iter()
                    .cloned()
                    .zip(row.iter().cloned())
                    .collect()
            })
            .collect();
        let total = prepared.count(&database).await?;
        Ok(WorkflowCriteriaPreview {
            paths,
            total,
            truncated: rows.truncated || total as usize > limit,
            sample,
        })
    }
}
