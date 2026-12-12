import { expect, it, vi } from "vitest";
import { createHostedTerminal } from "./terminal-client";
import type { RustVaultClient } from "./vault-client";
import { readTerminalStream } from "./terminal-stream";

type TerminalReply = { kind: string; session_id?: string };

function fixture() {
  let trusted = true;
  const abort = new AbortController();
  const json = vi.fn(
    async (
      _path: string,
      _method: string,
      command: { kind: string },
    ): Promise<TerminalReply> =>
      command.kind === "create"
        ? { kind: "created", session_id: "session" }
        : { kind: "done" },
  );
  const response = vi.fn(
    async (_path: string, _options?: RequestInit) =>
      new Response(new ReadableStream({ start() {} }), {
        headers: { "content-type": "text/event-stream" },
      }),
  );
  const client = {
    path: "/clients/owner",
    signal: abort.signal,
    requireOpen: vi.fn(),
    host: { json, response },
  } as unknown as RustVaultClient;
  const terminal = createHostedTerminal(client, () => trusted, vi.fn());
  return {
    terminal,
    json,
    response,
    trust: (value: boolean) => {
      trusted = value;
    },
  };
}

it("gates shell creation by trust and sends only admitted portable options", async () => {
  const f = fixture();
  f.trust(false);
  await expect(f.terminal.sessions.create()).rejects.toThrow(/trusted/);
  expect(f.json).not.toHaveBeenCalled();
  f.trust(true);
  await expect(
    f.terminal.sessions.create({ shell: "/bin/zsh" }),
  ).rejects.toThrow(/host shell/);
  expect(
    await f.terminal.sessions.create({ cwd: "notes", cols: 90, rows: 25 }),
  ).toEqual({ sessionId: "session", status: "running" });
  expect(f.json).toHaveBeenCalledWith("/clients/owner/terminal", "POST", {
    kind: "create",
    cwd: "notes",
    cols: 90,
    rows: 25,
  });
  await f.terminal.closeAll();
  expect(f.response.mock.calls).toHaveLength(1);
  await f.terminal.sessions.create();
  await f.terminal.dispose();
  expect(f.terminal.sessions.available).toBe(false);
});

it("decodes split raw-byte output frames and rejects oversized byte arrays", async () => {
  const bytes = new TextEncoder();
  const frame =
    "event: output\ndata: " +
    JSON.stringify({
      cursor: 3,
      bytes: [0, 128, 255],
      running: false,
      truncated: false,
      exit_code: 0,
    }) +
    "\n\n";
  const accept = vi.fn();
  await readTerminalStream(
    new Response(
      new ReadableStream({
        start(controller) {
          controller.enqueue(bytes.encode(frame.slice(0, 30)));
          controller.enqueue(bytes.encode(frame.slice(30)));
          controller.close();
        },
      }),
      { headers: { "content-type": "text/event-stream" } },
    ),
    new AbortController().signal,
    accept,
  );
  expect(accept).toHaveBeenCalledWith({
    cursor: 3,
    bytes: [0, 128, 255],
    running: false,
    truncated: false,
    exit_code: 0,
  });
  const bad = frame.replace("[0,128,255]", "[256]");
  await expect(
    readTerminalStream(
      new Response(bad, { headers: { "content-type": "text/event-stream" } }),
      new AbortController().signal,
      accept,
    ),
  ).rejects.toThrow(/Invalid terminal/);
});

it("stops a creation that finishes after admission is revoked", async () => {
  const f = fixture();
  let resolve!: (value: TerminalReply) => void;
  f.json.mockImplementationOnce(
    () =>
      new Promise((done) => {
        resolve = done;
      }),
  );
  const creating = f.terminal.sessions.create();
  f.trust(false);
  const closing = f.terminal.closeAll();
  resolve({ kind: "created", session_id: "late" });
  await expect(creating).rejects.toThrow(/admission changed/);
  await closing;
  expect(f.json).toHaveBeenCalledWith("/clients/owner/terminal", "POST", {
    kind: "stop",
    session_id: "late",
  });
  await f.terminal.dispose();
});

it("preserves input order while earlier HTTP writes are pending", async () => {
  const f = fixture();
  await f.terminal.sessions.create();
  let release!: (value: TerminalReply) => void;
  f.json.mockImplementationOnce(
    () =>
      new Promise((done) => {
        release = done;
      }),
  );
  const first = f.terminal.sessions.write("session", "first");
  const second = f.terminal.sessions.write("session", "second");
  await Promise.resolve();
  expect(
    f.json.mock.calls.filter(([, , command]) => command.kind === "write"),
  ).toHaveLength(1);
  release({ kind: "done" });
  await Promise.all([first, second]);
  expect(
    f.json.mock.calls
      .filter(([, , command]) => command.kind === "write")
      .map(([, , command]) => (command as { data?: string }).data),
  ).toEqual(["first", "second"]);
  await f.terminal.dispose();
});

it("reports an older server without a Terminal route as unavailable", async () => {
  const { RustHostError } = await import("./client");
  const f = fixture();
  f.json.mockRejectedValueOnce(
    new RustHostError("IO", "Server request failed (404)", 404),
  );
  await expect(f.terminal.sessions.create()).rejects.toThrow();
  expect(f.terminal.sessions.available).toBe(false);
  expect(f.terminal.sessions.reason).toContain("Update the server");
  await f.terminal.dispose();
});

it("can retire an older server client before any Terminal is opened", async () => {
  const { RustHostError } = await import("./client");
  const f = fixture();
  f.json.mockRejectedValueOnce(
    new RustHostError("IO", "Server request failed (404)", 404),
  );
  await expect(f.terminal.dispose()).resolves.toBeUndefined();
});

it("resumes finite output responses without replaying earlier bytes", async () => {
  const f = fixture();
  const output = vi.fn();
  f.terminal.sessions.onOutput(output);
  f.response.mockResolvedValueOnce(
    new Response(
      'event: output\ndata: {"cursor":3,"bytes":[97,98,99],"running":true,"truncated":false,"exit_code":null}\n\n',
      { headers: { "content-type": "text/event-stream" } },
    ),
  );
  await f.terminal.sessions.create();
  await vi.waitFor(() => expect(f.response).toHaveBeenCalledTimes(2));
  expect(f.response.mock.calls[1][0]).toBe(
    "/clients/owner/terminal/session/events?cursor=3",
  );
  expect(output).toHaveBeenCalledOnce();
  await f.terminal.dispose();
});

const MUX_VIEW = {
  provider: "rex",
  sessionId: "session:s",
  revision: 3,
  label: "work",
  activeWindowId: "window:w",
  windows: [],
  panes: {
    "block:1": {
      paneId: "block:1",
      streamId: "stream-1",
      label: "shell",
      kind: "terminal",
      remote: false,
      ownership: "self",
    },
    "block:2": {
      paneId: "block:2",
      streamId: "stream-2",
      label: "shell",
      kind: "terminal",
      remote: false,
      ownership: "self",
    },
  },
};

function sse(event: string, data: unknown) {
  return new Response(`event: ${event}\ndata: ${JSON.stringify(data)}\n\n`, {
    headers: { "content-type": "text/event-stream" },
  });
}

function muxFixture(enabled = true) {
  const abort = new AbortController();
  const commands: Array<{ path: string; command: Record<string, unknown> }> =
    [];
  const json = vi.fn(
    async (path: string, _method: string, command: Record<string, unknown>) => {
      commands.push({ path, command });
      switch (command.kind) {
        case "status":
          return { kind: "status", available: enabled };
        case "attach":
        case "view":
          return { kind: "view", view: MUX_VIEW, window_moves: enabled };
        case "split":
          return { kind: "pane", pane_id: "block:2" };
        default:
          return { kind: "done" };
      }
    },
  );
  const response = vi.fn(async (path: string) =>
    path.includes("/mux/output?")
      ? sse("outputs", {
          outputs: [
            {
              stream_id: "stream-1",
              output: {
                cursor: 2,
                bytes: [104, 105],
                running: true,
                truncated: false,
                exit_code: null,
              },
            },
            // A pane Rex closed reads as gone.
            ...(path.includes("stream-2")
              ? [{ stream_id: "stream-2", output: null }]
              : []),
          ],
        })
      : sse("events", {
          cursor: 1,
          events: [{ session_id: "session:s", revision: 4, closed: false }],
          truncated: false,
          available: true,
        }),
  );
  const client = {
    path: "/clients/owner",
    signal: abort.signal,
    requireOpen: vi.fn(),
    host: { json, response },
  } as unknown as RustVaultClient;
  const changed = vi.fn();
  const terminal = createHostedTerminal(client, () => true, vi.fn(), changed);
  return { terminal, commands, response, changed, abort };
}

it("reports Rex unavailable until the server enables mirroring", async () => {
  const f = muxFixture(false);
  const mux = f.terminal.sessions.mux!;
  expect(mux.provider).toBe("rex");
  expect(mux.available).toBe(false);
  await vi.waitFor(() => expect(mux.reason).toMatch(/not enabled/));
  expect(f.changed).not.toHaveBeenCalled();

  const on = muxFixture(true);
  expect(on.terminal.sessions.mux!.available).toBe(false);
  await vi.waitFor(() =>
    expect(on.terminal.sessions.mux!.available).toBe(true),
  );
  expect(on.changed).toHaveBeenCalled();
});

it("probes Rex when the plugin reads host availability", async () => {
  // The plugin reads mux.available only from command checks, so the host
  // must learn it early and refresh the plugin once the answer arrives.
  const f = muxFixture(true);
  expect(f.terminal.sessions.available).toBe(true);
  await vi.waitFor(() => expect(f.changed).toHaveBeenCalled());
  expect(f.commands.map((c) => c.command.kind)).toEqual(["status"]);
  expect(f.terminal.sessions.mux!.available).toBe(true);
  expect(f.terminal.sessions.available).toBe(true);
  expect(f.commands).toHaveLength(1);
});

it("maps mux commands to the protocol and routes pane I/O by stream", async () => {
  const f = muxFixture();
  const mux = f.terminal.sessions.mux!;
  expect(await mux.attach("session:s")).toEqual(MUX_VIEW);
  expect(
    await mux.split({
      sessionId: "session:s",
      anchorPaneId: "block:1",
      direction: "row",
      side: "after",
    }),
  ).toEqual({ paneId: "block:2" });
  await mux.floatPane({
    sessionId: "session:s",
    paneId: "block:1",
    floating: true,
  });
  await mux.renameSession!({ sessionId: "session:s", label: "ops" });
  await mux.renameWindow!({
    sessionId: "session:s",
    windowId: "window:w",
    label: "editor",
  });
  await expect(mux.createSession({ shell: "/bin/zsh" })).rejects.toThrow(
    /shell/,
  );
  await f.terminal.sessions.write("stream-1", "ls\r");
  await f.terminal.sessions.resize("stream-1", 100, 30);
  await f.terminal.sessions.stop("stream-1");
  void mux.available;
  await vi.waitFor(() => expect(mux.moveWindow).toBeTypeOf("function"));
  await mux.moveWindow!({
    sessionId: "session:s",
    windowId: "window:w",
    toSessionId: "destination",
  });
  const mine = f.commands.filter((c) => c.path.endsWith("/terminal/mux"));
  expect(mine.map((c) => c.command)).toEqual(
    expect.arrayContaining([
      {
        kind: "move_window",
        session_id: "session:s",
        window_id: "window:w",
        to_session_id: "destination",
        before_window_id: null,
      },
      { kind: "attach", session_id: "session:s" },
      {
        kind: "split",
        session_id: "session:s",
        anchor_pane_id: "block:1",
        direction: "row",
        side: "after",
        ratio: null,
      },
      { kind: "rename_session", session_id: "session:s", label: "ops" },
      {
        kind: "rename_window",
        session_id: "session:s",
        window_id: "window:w",
        label: "editor",
      },
      {
        kind: "float_pane",
        session_id: "session:s",
        pane_id: "block:1",
        floating: true,
        bounds: null,
      },
      { kind: "write", stream_id: "stream-1", data: "ls\r" },
      { kind: "resize", stream_id: "stream-1", cols: 100, rows: 30 },
    ]),
  );
  // Stopping a mirrored pane never reaches the native PTY routes.
  expect(f.commands.some((c) => c.command.kind === "stop")).toBe(false);
  await f.terminal.closeAll();
  expect(f.commands.at(-1)?.command).toEqual({
    kind: "close_all",
  });
  expect(
    f.commands.some(
      (c) => c.command.kind === "detach" && c.path.endsWith("/terminal/mux"),
    ),
  ).toBe(true);
  await f.terminal.dispose();
});

it("carries every followed pane on one output request", async () => {
  // A long-poll per pane exhausts the browser's six HTTP/1.1 connections
  // and stalls input; panes must share one output stream.
  const f = muxFixture();
  const mux = f.terminal.sessions.mux!;
  const output = vi.fn();
  const exit = vi.fn();
  f.terminal.sessions.onOutput(output);
  f.terminal.sessions.onExit(exit);
  await mux.attach("session:s");
  await mux.openStream!({ sessionId: "session:s", paneId: "block:1" });
  await mux.openStream!({ sessionId: "session:s", paneId: "block:2" });
  await vi.waitFor(() => expect(exit).toHaveBeenCalledWith("stream-2", null));
  await vi.waitFor(() =>
    expect(output).toHaveBeenCalledWith("stream-1", new Uint8Array([104, 105])),
  );
  const outputs = f.response.mock.calls
    .map(([path]) => path as string)
    .filter((path) => path.includes("/mux/output"));
  expect(
    outputs.some(
      (path) => path.includes("stream-1") && path.includes("stream-2"),
    ),
  ).toBe(true);
  expect(
    f.response.mock.calls.some(([path]) => path.includes("/mux/streams/")),
  ).toBe(false);
  // After the gone pane, the stream resumes the live one at its cursor.
  await vi.waitFor(() =>
    expect(
      outputs
        .concat(f.response.mock.calls.map(([path]) => path as string))
        .some((path) => path.endsWith(encodeURIComponent("stream-1:2"))),
    ).toBe(true),
  );
  await f.terminal.dispose();
});

it("replays pane output and follows view events", async () => {
  const f = muxFixture();
  const mux = f.terminal.sessions.mux!;
  const output = vi.fn();
  f.terminal.sessions.onOutput(output);
  const changes = vi.fn();
  mux.onViewChanged(changes);
  await mux.attach("session:s");
  await expect(
    mux.openStream!({ sessionId: "session:s", paneId: "missing" }),
  ).rejects.toThrow(/not attached/);
  await mux.openStream!({ sessionId: "session:s", paneId: "block:1" });
  await vi.waitFor(() =>
    expect(output).toHaveBeenCalledWith("stream-1", new Uint8Array([104, 105])),
  );
  expect(f.response.mock.calls[0]?.[0] ?? "").toMatch(/mux\/(events|output)/);
  expect(
    f.response.mock.calls.some(
      ([path]) =>
        path ===
        "/clients/owner/terminal/mux/output?streams=" +
          encodeURIComponent("stream-1:0"),
    ),
  ).toBe(true);
  await vi.waitFor(() =>
    expect(changes).toHaveBeenCalledWith({
      sessionId: "session:s",
      revision: 4,
    }),
  );
  await f.terminal.dispose();
});
