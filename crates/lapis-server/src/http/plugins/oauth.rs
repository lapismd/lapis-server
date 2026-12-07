use super::super::{State, errors::Failure, routes::body};
use crate::host::Principal;
use axum::{
    Extension, Json,
    extract::{Path, Query, State as AxumState, rejection::JsonRejection},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use lapis_app_core::plugin_oauth::{Availability, PluginOAuthCommand, PluginOAuthReply};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use uuid::Uuid;

type NoStore = [(header::HeaderName, &'static str); 1];

pub(crate) async fn availability(
    AxumState(state): AxumState<State>,
    Path(client): Path<Uuid>,
    Extension(principal): Extension<Principal>,
) -> Result<(NoStore, Json<Availability>), Failure> {
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(state.host.plugin_oauth_availability(client, principal)?),
    ))
}

pub(crate) async fn call(
    AxumState(state): AxumState<State>,
    Path(client): Path<Uuid>,
    Extension(principal): Extension<Principal>,
    input: Result<Json<PluginOAuthCommand>, JsonRejection>,
) -> Result<(NoStore, Json<PluginOAuthReply>), Failure> {
    let command = body(input)?;
    let reply = state.host.plugin_oauth(client, principal, command).await?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(reply)))
}

#[derive(Deserialize)]
pub(crate) struct Callback {
    state: Option<String>,
    code: Option<String>,
    error: Option<String>,
}

const CLOSE: &str = "window.close()";

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The provider redirect target. The single-use state, not the browser session,
/// binds the result to the vault, plugin and client that started consent.
pub(crate) async fn callback(
    AxumState(state): AxumState<State>,
    Query(query): Query<Callback>,
) -> Response {
    let outcome = state
        .host
        .complete_plugin_oauth(
            query.state.as_deref(),
            query.code.as_deref(),
            query.error.as_deref(),
        )
        .await;
    let (status, message) = match &outcome {
        Ok(_) => (
            StatusCode::OK,
            "The account is linked. You can close this window.".to_owned(),
        ),
        Err(error) => (StatusCode::BAD_REQUEST, error.message.clone()),
    };
    let hash = STANDARD.encode(Sha256::digest(CLOSE.as_bytes()));
    let html = format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Lapis sign-in</title></head><body><p>{}</p>{}</body></html>",
        escape(&message),
        if outcome.is_ok() {
            format!("<script>{CLOSE}</script>")
        } else {
            String::new()
        },
    );
    (
        status,
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8".to_owned()),
            (
                header::CONTENT_SECURITY_POLICY,
                format!("default-src 'none'; script-src 'sha256-{hash}'; frame-ancestors 'none'"),
            ),
            (header::REFERRER_POLICY, "no-referrer".to_owned()),
        ],
        html,
    )
        .into_response()
}
