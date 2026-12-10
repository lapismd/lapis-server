import type {
  MuxSessionSummary,
  MuxSessionView,
  MuxViewChangedEvent,
  TerminalMuxClient,
} from "@lapis-notes/lapis-plugin-terminal";
import type {
  MuxCommand,
  MuxEvents,
  MuxValue,
} from "../../../../crates/lapis-app-protocol/bindings/protocol";
import type { RustVaultClient } from "./vault-client";
import { readEventStream, readTerminalStream } from "./terminal-stream";

const DISABLED = "Rex is not enabled on this server.";

type Emit = {
  output(streamId: string, bytes: Uint8Array): void;
  exit(streamId: string, code: number | null): void;
};

/**
 * Hosted `TerminalMuxClient` over the server's Rex mirroring routes
 * (SRV-HST-029). Pane I/O keeps the owning `TerminalSessionClient` methods,
 * keyed by `MuxPane.streamId`; this client owns those streams.
 */
export function createHostedMux(
  client: RustVaultClient,
  allowed: () => boolean,
  report: (error: unknown) => void,
  changed: () => void,
  emit: Emit,
) {
  let enabled: boolean | null = null;
  let probing: Promise<void> | undefined;
  let closed = false;
  let epoch = 0;
  /** Stream ID to the session whose view listed it. */
  const streamSessions = new Map<string, string>();
  /** Latest pane-to-stream map for each attached session. */
  const sessionPanes = new Map<string, Map<string, string>>();
  const streams = new Map<string, AbortController>();
  const listeners = new Set<(event: MuxViewChangedEvent) => void>();
  let events: AbortController | undefined;
  const available = () => !closed && !client.signal.aborted && allowed();

  const call = async (command: MuxCommand): Promise<MuxValue> => {
    if (!available()) throw Error("Terminal requires a trusted vault");
    client.requireOpen();
    return client.host.json(`${client.path}/terminal/mux`, "POST", command);
  };
  function expect<K extends MuxValue["kind"]>(
    value: MuxValue,
    kind: K,
  ): Extract<MuxValue, { kind: K }> {
    if (value.kind !== kind) throw Error("Invalid Rex reply");
    return value as Extract<MuxValue, { kind: K }>;
  }
  async function done(command: MuxCommand): Promise<void> {
    expect(await call(command), "done");
  }

  function probe(): Promise<void> {
    if (enabled !== null || !available()) return Promise.resolve();
    probing ??= call({ kind: "status" })
      .then((value) => {
        enabled = expect(value, "status").available;
        if (enabled) changed();
      })
      .catch(report)
      .finally(() => {
        probing = undefined;
      });
    return probing;
  }

  function track(view: MuxSessionView): MuxSessionView {
    const panes = new Map<string, string>();
    for (const pane of Object.values(view.panes))
      if (pane.streamId) {
        panes.set(pane.paneId, pane.streamId);
        streamSessions.set(pane.streamId, view.sessionId);
      }
    const previous = sessionPanes.get(view.sessionId);
    if (previous)
      for (const stream of previous.values())
        if (![...panes.values()].includes(stream)) forgetStream(stream);
    sessionPanes.set(view.sessionId, panes);
    return view;
  }
  function forgetStream(stream: string) {
    streams.get(stream)?.abort();
    streams.delete(stream);
    streamSessions.delete(stream);
  }
  function forgetSession(sessionId: string) {
    for (const stream of sessionPanes.get(sessionId)?.values() ?? [])
      forgetStream(stream);
    sessionPanes.delete(sessionId);
  }

  async function view(command: MuxCommand): Promise<MuxSessionView> {
    return track(expect(await call(command), "view").view as MuxSessionView);
  }

  /** Replays a pane's screen from cursor 0, then follows live output. */
  function open(stream: string) {
    streams.get(stream)?.abort();
    const controller = new AbortController();
    streams.set(stream, controller);
    const generation = epoch;
    const live = () =>
      !controller.signal.aborted && generation === epoch && available();
    void (async () => {
      let cursor = 0;
      let finished = false;
      while (live() && !finished) {
        const response = await client.host.response(
          `${client.path}/terminal/mux/streams/${encodeURIComponent(stream)}/events?cursor=${cursor}`,
          { signal: controller.signal },
        );
        await readTerminalStream(
          response,
          controller.signal,
          (output) => {
            if (!live()) return;
            cursor = output.cursor;
            if (output.bytes.length)
              emit.output(stream, new Uint8Array(output.bytes));
            if (!output.running && output.bytes.length === 0) {
              finished = true;
              emit.exit(stream, output.exit_code);
            }
          },
          cursor,
        );
        if (!finished && live()) await pause(controller.signal);
      }
    })()
      .catch((error) => {
        if (!controller.signal.aborted) {
          report(error);
          emit.exit(stream, null);
        }
      })
      .finally(() => {
        if (streams.get(stream) === controller) streams.delete(stream);
      });
  }

  /** Follows view events while anyone listens; responses are finite. */
  function follow() {
    if (events || !listeners.size || !available()) return;
    const controller = new AbortController();
    events = controller;
    void (async () => {
      let cursor = 0;
      while (!controller.signal.aborted && listeners.size && available()) {
        const response = await client.host.response(
          `${client.path}/terminal/mux/events?cursor=${cursor}`,
          { signal: controller.signal },
        );
        await readEventStream(
          response,
          controller.signal,
          "events",
          "Rex",
          (data) => {
            const batch = data as MuxEvents;
            if (!Number.isSafeInteger(batch.cursor) || batch.cursor < cursor)
              throw Error("Invalid Rex events");
            cursor = batch.cursor;
            for (const event of batch.events) {
              if (event.closed) forgetSession(event.session_id);
              const change: MuxViewChangedEvent = {
                sessionId: event.session_id,
                revision: event.revision,
                ...(event.closed ? { closed: true } : {}),
              };
              for (const listener of listeners) listener(change);
            }
          },
        );
        await pause(controller.signal);
      }
    })()
      .catch((error) => {
        if (!controller.signal.aborted) report(error);
      })
      .finally(() => {
        if (events === controller) events = undefined;
      });
  }

  const mux: TerminalMuxClient = {
    provider: "rex",
    get available() {
      void probe();
      return available() && enabled === true;
    },
    get reason() {
      if (!available())
        return "Trust this vault and enable optional plugins to use Terminal.";
      return enabled === false ? DISABLED : null;
    },
    async listSessions() {
      const value = expect(await call({ kind: "list_sessions" }), "sessions");
      return value.sessions as MuxSessionSummary[];
    },
    async createSession(options = {}) {
      if (options.shell)
        throw Error("Rex sessions use the host shell; a shell is not accepted");
      const value = expect(
        await call({
          kind: "create_session",
          label: options.label ?? null,
          cwd: options.cwd ?? null,
          cols: options.cols ?? null,
          rows: options.rows ?? null,
        }),
        "session",
      );
      return value.session as MuxSessionSummary;
    },
    async attach(sessionId) {
      const attached = await view({ kind: "attach", session_id: sessionId });
      follow();
      return attached;
    },
    async detach(sessionId) {
      forgetSession(sessionId);
      await done({ kind: "detach", session_id: sessionId });
    },
    view: (sessionId) => view({ kind: "view", session_id: sessionId }),
    onViewChanged(listener) {
      listeners.add(listener);
      follow();
      return () => {
        listeners.delete(listener);
        if (!listeners.size) events?.abort();
      };
    },
    async newWindow({ sessionId, label }) {
      const value = expect(
        await call({
          kind: "new_window",
          session_id: sessionId,
          label: label ?? null,
        }),
        "window",
      );
      return { windowId: value.window_id };
    },
    closeWindow: ({ sessionId, windowId }) =>
      done({
        kind: "close_window",
        session_id: sessionId,
        window_id: windowId,
      }),
    async split({ sessionId, anchorPaneId, direction, side, ratio }) {
      const value = expect(
        await call({
          kind: "split",
          session_id: sessionId,
          anchor_pane_id: anchorPaneId,
          direction,
          side,
          ratio: ratio ?? null,
        }),
        "pane",
      );
      return { paneId: value.pane_id };
    },
    closePane: ({ sessionId, paneId }) =>
      done({ kind: "close_pane", session_id: sessionId, pane_id: paneId }),
    resizeSplit: ({ sessionId, direction, beforePaneId, afterPaneId, ratio }) =>
      done({
        kind: "resize_split",
        session_id: sessionId,
        direction,
        before_pane_id: beforePaneId,
        after_pane_id: afterPaneId,
        ratio,
      }),
    focusPane: ({ sessionId, paneId }) =>
      done({ kind: "focus_pane", session_id: sessionId, pane_id: paneId }),
    zoomPane: ({ sessionId, paneId, zoomed }) =>
      done({
        kind: "zoom_pane",
        session_id: sessionId,
        pane_id: paneId,
        zoomed,
      }),
    claimPane: ({ sessionId, paneId, mode }) =>
      done({
        kind: "claim_pane",
        session_id: sessionId,
        pane_id: paneId,
        mode,
      }),
    async openStream({ sessionId, paneId }) {
      const stream = sessionPanes.get(sessionId)?.get(paneId);
      if (!stream) throw Error("Rex pane is not attached");
      open(stream);
    },
    floatPane: ({ sessionId, paneId, floating, bounds }) =>
      done({
        kind: "float_pane",
        session_id: sessionId,
        pane_id: paneId,
        floating,
        bounds: bounds ?? null,
      }),
    moveLayer: ({ sessionId, layerId, bounds }) =>
      done({
        kind: "move_layer",
        session_id: sessionId,
        layer_id: layerId,
        bounds,
      }),
    movePane: ({ sessionId, paneId, targetPaneId, direction, side }) =>
      done({
        kind: "move_pane",
        session_id: sessionId,
        pane_id: paneId,
        target_pane_id: targetPaneId,
        direction,
        side,
      }),
    minimizeLayer: ({ sessionId, layerId, minimized }) =>
      done({
        kind: "minimize_layer",
        session_id: sessionId,
        layer_id: layerId,
        minimized,
      }),
  };

  return {
    mux,
    /**
     * Learns whether the server mirrors Rex. The plugin reads `mux.available`
     * only from command checks, so the host probes when its own availability
     * is read and refreshes the plugin once the answer arrives.
     */
    probe,
    /** Whether a stream ID names an attached Rex pane. */
    owns: (stream: string) => streamSessions.has(stream),
    write: (stream: string, data: string) =>
      done({ kind: "write", stream_id: stream, data }),
    resize: (stream: string, cols: number, rows: number) =>
      done({ kind: "resize", stream_id: stream, cols, rows }),
    /** Stops a pane's output stream; Rex keeps the pane. */
    stop: (stream: string) => {
      streams.get(stream)?.abort();
      streams.delete(stream);
    },
    /** Releases every stream and attachment; Rex keeps its sessions. */
    async close() {
      ++epoch;
      events?.abort();
      events = undefined;
      const sessions = [...sessionPanes.keys()];
      for (const session of sessions) forgetSession(session);
      if (client.signal.aborted || !sessions.length) return;
      await Promise.allSettled(
        sessions.map((session) =>
          client.host.json(`${client.path}/terminal/mux`, "POST", {
            kind: "detach",
            session_id: session,
          } satisfies MuxCommand),
        ),
      );
    },
    dispose() {
      closed = true;
      listeners.clear();
    },
  };
}

function pause(signal: AbortSignal): Promise<void> {
  return new Promise((resolve) => {
    const finish = () => {
      clearTimeout(timer);
      signal.removeEventListener("abort", finish);
      resolve();
    };
    const timer = setTimeout(finish, 50);
    signal.addEventListener("abort", finish, { once: true });
    if (signal.aborted) finish();
  });
}
