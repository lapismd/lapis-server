use super::{
    State,
    errors::{Failure, blocking},
    routes::body,
};
use crate::host::Principal;
use axum::{
    Extension, Json,
    extract::{Path, State as AxumState, rejection::JsonRejection},
};
use lapis_app_protocol::workflows::{WorkflowCommand, WorkflowValue};
use uuid::Uuid;

pub(super) async fn call(
    AxumState(state): AxumState<State>,
    Path(client): Path<Uuid>,
    Extension(principal): Extension<Principal>,
    input: Result<Json<WorkflowCommand>, JsonRejection>,
) -> Result<Json<WorkflowValue>, Failure> {
    let command = body(input)?;
    blocking(move || state.host.workflows(client, principal, command))
        .await
        .map(Json)
}
