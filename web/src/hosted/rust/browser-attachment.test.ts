import { afterEach, beforeEach, expect, it, vi } from "vitest";
import {
  recoverBrowserAttachments,
  trackBrowserAttachment,
} from "./browser-attachment";
import type { OfflineWorkspace } from "../../offline/workspace";
import type { RustHttpClient } from "./client";
import { RustVaultClient } from "./vault-client";
import { RustHostError } from "./client";
import { PROTOCOL_MAJOR } from "../../../../crates/lapis-app-protocol/bindings/protocol";

const descriptor = {
  client_id: "11111111-1111-4111-8111-111111111111",
  vault_id: "22222222-2222-4222-8222-222222222222",
  generation: "33333333-3333-4333-8333-333333333333",
};
const editor = "44444444-4444-4444-8444-444444444444";
const key = "lapis-server:editor-attachment:" + descriptor.client_id;
const client = { descriptor } as RustVaultClient;
let available = true;
let subscription: () => void;
let grant: { account: string } | undefined;
const offline = {
  current: {
    get grant() {
      return grant;
    },
  },
  subscribe(callback: () => void) {
    subscription = callback;
    callback();
    return () => {};
  },
} as unknown as OfflineWorkspace;

beforeEach(() => {
  localStorage.clear();
  sessionStorage.clear();
  grant = undefined;
  available = true;
  vi.stubGlobal("navigator", {
    locks: {
      request: async (
        _key: string,
        options: unknown,
        callback?: (lock: unknown) => unknown,
      ) => {
        const handler = callback ?? (options as (lock: unknown) => unknown);
        return handler(available ? {} : null);
      },
    },
  });
});
afterEach(() => vi.unstubAllGlobals());

async function remember() {
  const tracking = await trackBrowserAttachment(client, "owner", offline);
  expect(tracking).toBeDefined();
  tracking!.acquire(editor);
  tracking!.dispose();
}
function host(dirty = false, conflict = false) {
  const commands: unknown[] = [];
  const json = vi.fn(
    async (
      path: string,
      method: string,
      body?: {
        request_id: string;
        command: { kind: string; command?: { kind: string } };
      },
    ) => {
      if (path.endsWith("/heartbeat") || method === "DELETE") return {};
      commands.push(body?.command);
      if (conflict && body?.command.command?.kind === "yield")
        throw Error("Saved snapshot changed");
      const value =
        body?.command.kind === "read_text"
          ? { kind: "text", snapshot: { version: "saved", text: "" } }
          : {
              kind: "editing_intents",
              value:
                body?.command.command?.kind === "inspect"
                  ? {
                      kind: "state",
                      state: {
                        path: ".lapis/app.json",
                        generation: 1,
                        revision: 0,
                        active: true,
                        dirty,
                      },
                    }
                  : { kind: "retired" },
            };
      return {
        protocol_version: PROTOCOL_MAJOR,
        request_id: body?.request_id,
        outcome: { status: "ok", value },
      };
    },
  );
  return { client: { json } as unknown as RustHttpClient, json, commands };
}

it("retains only attachment identities in the current tab without offline consent", async () => {
  await remember();
  expect(JSON.parse(sessionStorage.getItem(key)!)).toEqual({
    account: "owner",
    descriptor,
    editors: [editor],
  });
  expect(localStorage.length).toBe(0);
});

it("recovers and retires a clean same-tab claim after authentication reload", async () => {
  await remember();
  const server = host();
  await recoverBrowserAttachments(server.client, client, "owner");
  expect(server.commands).toEqual([
    {
      kind: "editing_intents",
      command: { kind: "inspect", editor_id: editor },
    },
    { kind: "read_text", path: ".lapis/app.json" },
    {
      kind: "editing_intents",
      command: {
        kind: "yield",
        editor_id: editor,
        generation: 1,
        revision: 0,
        expected: { kind: "version", version: "saved" },
      },
    },
    {
      kind: "editing_intents",
      command: { kind: "retire", editor_id: editor, generation: 1 },
    },
  ]);
  expect(sessionStorage.getItem(key)).toBeNull();
});

it("preserves dirty same-tab claims for explicit native recovery", async () => {
  await remember();
  const server = host(true);
  await recoverBrowserAttachments(server.client, client, "owner");
  expect(server.commands).toEqual([
    {
      kind: "editing_intents",
      command: { kind: "inspect", editor_id: editor },
    },
  ]);
  expect(sessionStorage.getItem(key)).not.toBeNull();
});

it("preserves ownership when clean-state verification fails", async () => {
  await remember();
  const server = host(false, true);
  await recoverBrowserAttachments(server.client, client, "owner");
  expect(server.commands).toHaveLength(3);
  expect(server.json.mock.calls.some(([, method]) => method === "DELETE")).toBe(
    false,
  );
  expect(sessionStorage.getItem(key)).not.toBeNull();
});

it.each([
  { dirty: false, detached: true, discarded: true },
  { dirty: true, detached: true, discarded: false },
  { dirty: false, detached: false, discarded: false },
])(
  "after revocation preserves the captured dirty/detached boundary: %j",
  async ({ dirty, detached, discarded }) => {
    await remember();
    const server = host();
    const commands: string[] = [];
    server.json.mockImplementation(async (path, _method, body) => {
      if (path.endsWith("/heartbeat"))
        throw new RustHostError("PERMISSION_DENIED", "Revoked attachment", 403);
      const kind = body!.command.command!.kind;
      commands.push(kind);
      return {
        protocol_version: PROTOCOL_MAJOR,
        request_id: body!.request_id,
        outcome: {
          status: "ok",
          value: {
            kind: "editing_intents",
            value:
              kind === "list"
                ? {
                    kind: "states",
                    states: [
                      {
                        editor_id: editor,
                        generation: 1,
                        revision: 0,
                        dirty,
                        detached,
                      },
                    ],
                  }
                : { kind: "retired" },
          },
        },
      };
    });
    const current = RustVaultClient.admitted(
      server.client,
      { ...descriptor, client_id: editor },
      descriptor.vault_id,
      false,
    );
    await recoverBrowserAttachments(server.client, current, "owner", false);
    expect(commands).toEqual(discarded ? ["list", "discard"] : ["list"]);
    expect(sessionStorage.getItem(key) === null).toBe(discarded);
  },
);

it("does not use durable tracking without the account grant or cross a vault", async () => {
  grant = { account: "owner" };
  await remember();
  sessionStorage.clear();
  const server = host();
  await recoverBrowserAttachments(server.client, client, "owner", false);
  expect(server.json).not.toHaveBeenCalled();
  sessionStorage.setItem(key, localStorage.getItem(key)!);
  const foreign = {
    descriptor: { ...descriptor, vault_id: editor },
  } as RustVaultClient;
  await recoverBrowserAttachments(server.client, foreign, "owner");
  expect(server.json).not.toHaveBeenCalled();
});

it("does not retire a live writer or another account's attachment", async () => {
  await remember();
  const server = host();
  await recoverBrowserAttachments(server.client, client, "other");
  available = false;
  await recoverBrowserAttachments(server.client, client, "owner");
  expect(server.json).not.toHaveBeenCalled();
  expect(sessionStorage.getItem(key)).not.toBeNull();
});

it("revoking durable offline consent preserves only same-tab ownership metadata", async () => {
  grant = { account: "owner" };
  const tracking = await trackBrowserAttachment(client, "owner", offline);
  tracking!.acquire(editor);
  expect(localStorage.getItem(key)).not.toBeNull();
  grant = undefined;
  subscription();
  expect(localStorage.getItem(key)).toBeNull();
  expect(sessionStorage.getItem(key)).not.toBeNull();
  tracking!.dispose();
});
