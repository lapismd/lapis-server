use super::super::{
    State,
    errors::{Failure, blocking},
    routes::body,
};
use crate::host::Principal;
use axum::{
    Extension, Json,
    extract::{Path, State as AxumState, rejection::JsonRejection},
    http::header,
};
use lapis_app_protocol::plugin_services::{PluginServiceCommand, PluginServiceReply};
use uuid::Uuid;

pub(crate) async fn grants(
    AxumState(state): AxumState<State>,
    Path(client): Path<Uuid>,
    Extension(principal): Extension<Principal>,
) -> Result<([(header::HeaderName, &'static str); 1], Json<Vec<String>>), Failure> {
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(state.host.plugin_service_grants(client, principal)?),
    ))
}

pub(crate) async fn call(
    AxumState(state): AxumState<State>,
    Path(client): Path<Uuid>,
    Extension(principal): Extension<Principal>,
    input: Result<Json<PluginServiceCommand>, JsonRejection>,
) -> Result<
    (
        [(header::HeaderName, &'static str); 1],
        Json<PluginServiceReply>,
    ),
    Failure,
> {
    let command = body(input)?;
    let reply = blocking(move || state.host.plugin_services(client, principal, command)).await?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(reply)))
}
