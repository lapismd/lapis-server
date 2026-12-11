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
    terminal::{
        MuxCommand, MuxValue, RexHostCommand, RexHostValue, TerminalCommand, TerminalValue,
    },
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
/// Which Rex a mux request addresses: the server's own without `host`, or an
/// owner-added host (SRV-HST-030).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MuxHost {
    host: Option<Uuid>,
}
pub(super) async fn mux_call(
    AxumState(state): AxumState<State>,
    Path(client): Path<Uuid>,
    Extension(principal): Extension<Principal>,
    Query(target): Query<MuxHost>,
    input: Result<Json<MuxCommand>, JsonRejection>,
) -> Result<Json<MuxValue>, Failure> {
    let command = body(input)?;
    blocking(move || state.host.mux(client, principal, target.host, command))
        .await
        .map(Json)
}
/// Owner-only commands on Rex hosts reached over SSH (SRV-HST-030).
pub(super) async fn rex_hosts_call(
    AxumState(state): AxumState<State>,
    Path(client): Path<Uuid>,
    Extension(principal): Extension<Principal>,
    input: Result<Json<RexHostCommand>, JsonRejection>,
) -> Result<Json<RexHostValue>, Failure> {
    let command = body(input)?;
    blocking(move || state.host.rex_hosts(client, principal, command))
        .await
        .map(Json)
}
#[derive(Clone, Copy)]
enum Source {
    Pty,
    MuxOutputs,
    Events,
}
/// Most panes one output stream may follow (TH-REX-015).
const MAX_MUX_STREAMS: usize = 64;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Cursor {
    cursor: Option<u64>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MuxCursor {
    cursor: Option<u64>,
    host: Option<Uuid>,
}
struct Observer {
    state: State,
    principal: Principal,
    headers: HeaderMap,
    client: Uuid,
    session: Uuid,
    source: Source,
    /// The Rex host a mux source reads; the server's own when absent.
    host: Option<Uuid>,
    cursor: u64,
    /// Pane streams and their cursors, for `Source::MuxOutputs`.
    streams: Vec<(Uuid, u64)>,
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
        let (client, principal, session, cursor, source, target) = (
            self.client,
            self.principal,
            self.session,
            self.cursor,
            self.source,
            self.host,
        );
        let streams = self.streams.clone();
        let (event, next, idle, data, followed) = blocking(move || match source {
            Source::Pty => host
                .terminal_output(client, principal, session, cursor)
                .map(|output| {
                    (
                        "output",
                        output.cursor,
                        output.bytes.is_empty(),
                        serde_json::to_string(&output),
                        streams,
                    )
                }),
            Source::MuxOutputs => {
                host.mux_outputs(client, principal, target, &streams)
                    .map(|outputs| {
                        // Advance each answered pane; drop gone and finished ones.
                        let mut followed = streams;
                        for answer in &outputs.outputs {
                            match &answer.output {
                                Some(output) if output.running => {
                                    for entry in &mut followed {
                                        if entry.0 == answer.stream_id {
                                            entry.1 = output.cursor;
                                        }
                                    }
                                }
                                _ => followed.retain(|entry| entry.0 != answer.stream_id),
                            }
                        }
                        (
                            "outputs",
                            cursor,
                            outputs.outputs.is_empty() || followed.is_empty(),
                            serde_json::to_string(&outputs),
                            followed,
                        )
                    })
            }
            Source::Events => host
                .mux_events(client, principal, target, cursor)
                .map(|events| {
                    (
                        "events",
                        events.cursor,
                        events.events.is_empty(),
                        serde_json::to_string(&events),
                        streams,
                    )
                }),
        })
        .await
        .ok()?;
        // Revalidate after the bounded blocking read, before releasing bytes.
        self.admitted().await?;
        self.state.host.heartbeat(client, principal).ok()?;
        self.cursor = next;
        self.streams = followed;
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
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Streams {
    /// Comma-separated `stream:cursor` pairs.
    streams: String,
    host: Option<Uuid>,
}
fn parse_streams(query: &str) -> Result<Vec<(Uuid, u64)>, Failure> {
    let invalid = || Failure::new(ErrorCode::InvalidRequest, "Invalid Rex output streams");
    let mut streams: Vec<(Uuid, u64)> = Vec::new();
    for pair in query.split(',') {
        let (stream, cursor) = pair.split_once(':').ok_or_else(invalid)?;
        let stream = Uuid::parse_str(stream).map_err(|_| invalid())?;
        let cursor = cursor.parse::<u64>().map_err(|_| invalid())?;
        if streams.iter().any(|entry| entry.0 == stream) {
            return Err(invalid());
        }
        streams.push((stream, cursor));
    }
    if streams.is_empty() || streams.len() > MAX_MUX_STREAMS {
        return Err(invalid());
    }
    Ok(streams)
}
/// Output for every followed Rex pane on one finite stream, scoped to
/// sessions the client attached (SRV-HST-029).
pub(super) async fn mux_outputs(
    AxumState(state): AxumState<State>,
    Path(client): Path<Uuid>,
    Extension(principal): Extension<Principal>,
    Query(query): Query<Streams>,
    headers: HeaderMap,
) -> Result<Response, Failure> {
    let streams = parse_streams(&query.streams)?;
    open_observer(
        state,
        client,
        Uuid::nil(),
        Source::MuxOutputs,
        query.host,
        principal,
        0,
        streams,
        headers,
    )
    .await
}
/// Rex view events for sessions the client attached (SRV-HST-029).
pub(super) async fn mux_events(
    AxumState(state): AxumState<State>,
    Path(client): Path<Uuid>,
    Extension(principal): Extension<Principal>,
    Query(cursor): Query<MuxCursor>,
    headers: HeaderMap,
) -> Result<Response, Failure> {
    open_observer(
        state,
        client,
        Uuid::nil(),
        Source::Events,
        cursor.host,
        principal,
        cursor.cursor.unwrap_or(0),
        Vec::new(),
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
    open_observer(
        state,
        client,
        session,
        source,
        None,
        principal,
        cursor.cursor.unwrap_or(0),
        Vec::new(),
        headers,
    )
    .await
}
#[allow(clippy::too_many_arguments)]
async fn open_observer(
    state: State,
    client: Uuid,
    session: Uuid,
    source: Source,
    host: Option<Uuid>,
    principal: Principal,
    cursor: u64,
    streams: Vec<(Uuid, u64)>,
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
        host,
        cursor,
        streams,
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
