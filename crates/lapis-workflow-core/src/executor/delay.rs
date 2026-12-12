use std::time::Duration;

use async_trait::async_trait;
use serde_json::Value;

use super::{ActionContext, Executor, Outcome};
use crate::definition::{DurationSpec, MAX_DELAY};

/// Sleeps for `with.duration` (SRV-WFL-016).
///
/// The wait holds no process, file or network handle, and ends at once when
/// the run is cancelled. The action `timeout` does not apply: the duration
/// itself, capped at [`MAX_DELAY`], is the bound.
#[derive(Debug, Default, Clone, Copy)]
pub struct DelayExecutor;

fn duration_of(ctx: &ActionContext<'_>) -> Result<Duration, String> {
    let text = match ctx.action.with.get("duration") {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        _ => return Err("`delay` needs `with.duration`".into()),
    };
    let duration = DurationSpec::parse_str(&text)?;
    if duration.is_zero() {
        return Err("`with.duration` must be greater than zero".into());
    }
    if duration > MAX_DELAY {
        return Err("`with.duration` must not exceed 1d".into());
    }
    Ok(duration)
}

#[async_trait]
impl Executor for DelayExecutor {
    async fn execute(&self, ctx: &ActionContext<'_>) -> Outcome {
        let duration = match duration_of(ctx) {
            Ok(duration) => duration,
            Err(message) => {
                return Outcome::Failed {
                    message,
                    exit_code: None,
                };
            }
        };
        tokio::select! {
            () = tokio::time::sleep(duration) => Outcome::Succeeded,
            () = ctx.cancel.cancelled() => Outcome::Cancelled,
        }
    }
}
