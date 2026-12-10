use super::{
    State, auth,
    errors::{Failure, blocking},
    routes::body,
};
use crate::host::Principal;
use axum::{
    Extension, Json,
    extract::{Path, Query, State as AxumState, rejection::JsonRejection},
    http::HeaderMap,
    response::{IntoResponse, Response, Sse, sse::Event},
};
use futures_util::stream;
use lapis_app_protocol::{
    ErrorCode,
    terminal::{MuxCommand, MuxValue, TerminalCommand, TerminalValue},
};
use serde::Deserialize;
use std::{
    convert::Infallible,
    time::{Duration, Instant},
};
use tokio::sync::OwnedSemaphorePermit;
use uuid::Uuid;

pub(super) async fn call(
    AxumState(state): AxumState<State>,
    Path(client): Path<Uuid>,
    Extension(principal): Extension<Principal>,
    input: Result<Json<TerminalCommand>, JsonRejection>,
) -> Result<Json<TerminalValue>, Failure> {
    let command = body(input)?;
    blocking(move || state.host.terminal(client, principal, command))
        .await
        .map(Json)
}
pub(super) async fn mux_call(
    AxumState(state): AxumState<State>,
    Path(client): Path<Uuid>,
    Extension(principal): Extension<Principal>,
    input: Result<Json<MuxCommand>, JsonRejection>,
) -> Result<Json<MuxValue>, Failure> {
    let command = body(input)?;
    blocking(move || state.host.mux(client, principal, command))
        .await
        .map(Json)
}
#[derive(Clone, Copy)]
enum Source {
    Pty,
    Mux,
    Events,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Cursor {
    cursor: Option<u64>,
}
struct Observer {
    state: State,
    principal: Principal,
    headers: HeaderMap,
    client: Uuid,
    session: Uuid,
    source: Source,
    cursor: u64,
    done: bool,
    deadline: Instant,
    remaining: u8,
    _permit: OwnedSemaphorePermit,
}
impl Observer {
    async fn admitted(&self) -> Option<()> {
        if auth::validate_stream(&self.state, self.principal, &self.headers)
            .await
            .is_err()
        {
            let host = self.state.host.clone();
            let principal = self.principal;
            let _ = blocking(move || host.detach_principal(principal)).await;
            return None;
        }
        Some(())
    }
    async fn next(&mut self) -> Option<Event> {
        if self.done || self.remaining == 0 || Instant::now() >= self.deadline {
            return None;
        }
        self.admitted().await?;
        let host = self.state.host.clone();
        let (client, principal, session, cursor, source) = (
            self.client,
            self.principal,
            self.session,
            self.cursor,
            self.source,
        );
        let (event, next, idle, data) = blocking(move || match source {
            Source::Pty => host
                .terminal_output(client, principal, session, cursor)
                .map(|output| {
                    (
                        "output",
                        output.cursor,
                        output.bytes.is_empty(),
                        serde_json::to_string(&output),
                    )
                }),
            Source::Mux => host
                .mux_output(client, principal, session, cursor)
                .map(|output| {
                    (
                        "output",
                        output.cursor,
                        output.bytes.is_empty(),
                        serde_json::to_string(&output),
                    )
                }),
            Source::Events => host.mux_events(client, principal, cursor).map(|events| {
                (
                    "events",
                    events.cursor,
                    events.events.is_empty(),
                    serde_json::to_string(&events),
                )
            }),
        })
        .await
        .ok()?;
        // Revalidate after the bounded blocking read, before releasing bytes.
        self.admitted().await?;
        self.state.host.heartbeat(client, principal).ok()?;
        self.cursor = next;
        // A finite response releases scarce browser HTTP/1 connections even
        // while the shell remains alive. Resume uses the replay byte cursor.
        self.remaining -= 1;
        self.done = idle;
        Some(Event::default().event(event).data(data.ok()?))
    }
}
pub(super) async fn observe(
    AxumState(state): AxumState<State>,
    Path((client, session)): Path<(Uuid, Uuid)>,
    Extension(principal): Extension<Principal>,
    Query(cursor): Query<Cursor>,
    headers: HeaderMap,
) -> Result<Response, Failure> {
    stream_observer(
        state,
        client,
        session,
        Source::Pty,
        principal,
        cursor,
        headers,
    )
    .await
}
/// Rex pane output, scoped to sessions the client attached (SRV-HST-029).
pub(super) async fn mux_observe(
    AxumState(state): AxumState<State>,
    Path((client, stream)): Path<(Uuid, Uuid)>,
    Extension(principal): Extension<Principal>,
    Query(cursor): Query<Cursor>,
    headers: HeaderMap,
) -> Result<Response, Failure> {
    stream_observer(
        state,
        client,
        stream,
        Source::Mux,
        principal,
        cursor,
        headers,
    )
    .await
}
/// Rex view events for sessions the client attached (SRV-HST-029).
pub(super) async fn mux_events(
    AxumState(state): AxumState<State>,
    Path(client): Path<Uuid>,
    Extension(principal): Extension<Principal>,
    Query(cursor): Query<Cursor>,
    headers: HeaderMap,
) -> Result<Response, Failure> {
    stream_observer(
        state,
        client,
        Uuid::nil(),
        Source::Events,
        principal,
        cursor,
        headers,
    )
    .await
}
async fn stream_observer(
    state: State,
    client: Uuid,
    session: Uuid,
    source: Source,
    principal: Principal,
    cursor: Cursor,
    headers: HeaderMap,
) -> Result<Response, Failure> {
    let permit = state
        .observations
        .clone()
        .try_acquire_owned()
        .map_err(|_| Failure::new(ErrorCode::Busy, "Terminal observer limit reached"))?;
    // Reject foreign/retired clients before opening a successful stream.
    state.host.heartbeat(client, principal)?;
    let mut observer = Observer {
        state,
        principal,
        headers,
        client,
        session,
        source,
        cursor: cursor.cursor.unwrap_or(0),
        done: false,
        deadline: Instant::now() + Duration::from_secs(1),
        remaining: 16,
        _permit: permit,
    };
    let first = observer
        .next()
        .await
        .ok_or_else(|| Failure::new(ErrorCode::NotFound, "Terminal output is unavailable"))?;
    let frames = stream::unfold(
        (observer, Some(first)),
        |(mut observer, first)| async move {
            let event = match first {
                Some(event) => event,
                None => observer.next().await?,
            };
            Some((Ok::<_, Infallible>(event), (observer, None)))
        },
    );
    Ok(Sse::new(frames).into_response())
}
