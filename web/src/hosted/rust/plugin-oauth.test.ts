import { expect, it, vi } from "vitest";
import { RustHttpClient } from "./client";
import { preparePluginOAuth } from "./plugin-oauth";

const READ = "https://www.googleapis.com/auth/contacts.readonly";
const wire = {
  id: "c1",
  provider: "google",
  account: { id: "sub", email: "a@example.com" },
  scopes: [READ],
  expires_at: 42,
};

async function attach(
  advertised: boolean,
  replies: (command: Record<string, unknown>) => unknown,
) {
  const commands: Record<string, unknown>[] = [];
  const fetch = vi.fn<typeof globalThis.fetch>(async (input, init) => {
    const url = String(input);
    if (url.endsWith("/vaults/vault/clients"))
      return Response.json(
        { client_id: "client", vault_id: "vault", generation: "g" },
        { headers: advertised ? { "x-lapis-plugin-oauth": "1" } : {} },
      );
    if (url.endsWith("/clients/client") && init?.method === "DELETE")
      return new Response(null, { status: 204 });
    if (url.endsWith("/clients/client/plugin-oauth") && init?.method === "GET")
      return Response.json({
        plugins: ["contacts"],
        providers: [{ id: "google", scopes: [READ] }],
      });
    const command = JSON.parse(String(init?.body)) as Record<string, unknown>;
    commands.push(command);
    return Response.json(replies(command));
  });
  const client = await new RustHttpClient("", fetch).attach("vault");
  return { client, fetch, commands };
}

it("is not offered without the Server advertisement", async () => {
  const { client, fetch } = await attach(false, () => ({}));
  expect(await preparePluginOAuth(client)).toBeUndefined();
  expect(fetch).toHaveBeenCalledTimes(1);
  await client.close();
});

it("runs consent in a popup and reads completion from the Server", async () => {
  let polls = 0;
  const { client, commands } = await attach(true, (command) => {
    if (command.kind === "start")
      return {
        kind: "started",
        attempt: "a1",
        url: "https://accounts.google.com/o/oauth2/v2/auth?state=s",
      };
    if (command.kind === "attempt")
      return ++polls < 2
        ? { kind: "attempt", status: "pending" }
        : { kind: "attempt", status: "connected", connection: wire };
    return {};
  });
  const popup = { close: vi.fn() };
  const open = vi.fn(() => popup);
  const host = await preparePluginOAuth(client, { open, wait: async () => {} });
  expect(host?.allows("contacts")).toBe(true);
  expect(host?.allows("tasks")).toBe(false);
  const lease = await host!.open("contacts");
  await expect(
    lease.oauth.connect({ provider: "google", scopes: [READ] }),
  ).resolves.toEqual({
    id: "c1",
    provider: "google",
    account: { id: "sub", email: "a@example.com" },
    scopes: [READ],
    expiresAt: 42,
  });
  expect(open).toHaveBeenCalledWith(
    "https://accounts.google.com/o/oauth2/v2/auth?state=s",
  );
  expect(popup.close).toHaveBeenCalled();
  expect(commands[0]).toEqual({
    kind: "start",
    plugin: "contacts",
    provider: "google",
    scopes: [READ],
  });
  expect(commands.slice(1)).toEqual([
    { kind: "attempt", plugin: "contacts", attempt: "a1" },
    { kind: "attempt", plugin: "contacts", attempt: "a1" },
  ]);
  await client.close();
  expect(host?.allows("contacts")).toBe(false);
});

it("reports blocked popups and failed consent", async () => {
  const { client } = await attach(true, (command) =>
    command.kind === "start"
      ? { kind: "started", attempt: "a1", url: "https://accounts.google.com/" }
      : {
          kind: "attempt",
          status: "failed",
          message: "OAuth consent failed: access_denied",
        },
  );
  const blocked = await preparePluginOAuth(client, { open: () => null });
  await expect(
    (await blocked!.open("contacts")).oauth.connect({
      provider: "google",
      scopes: [READ],
    }),
  ).rejects.toThrow("popup was blocked");
  const host = await preparePluginOAuth(client, {
    open: () => ({ close() {} }),
    wait: async () => {},
  });
  await expect(
    (await host!.open("contacts")).oauth.connect({
      provider: "google",
      scopes: [READ],
    }),
  ).rejects.toThrow("access_denied");
  await client.close();
});

it("forwards list, fetch and disconnect and fences a closed lease", async () => {
  const { client, commands } = await attach(true, (command) => {
    if (command.kind === "list")
      return { kind: "connections", connections: [wire] };
    if (command.kind === "fetch")
      return {
        kind: "response",
        status: 200,
        headers: { "content-type": "application/json" },
        body: "{}",
      };
    return { kind: "done" };
  });
  const host = await preparePluginOAuth(client);
  const lease = await host!.open("contacts");
  expect((await lease.oauth.list())[0]?.expiresAt).toBe(42);
  await expect(
    lease.oauth.fetch("c1", "https://people.googleapis.com/v1/people/me", {
      headers: { accept: "application/json" },
    }),
  ).resolves.toEqual({
    status: 200,
    headers: { "content-type": "application/json" },
    body: "{}",
  });
  await lease.oauth.disconnect("c1");
  expect(commands.slice(1)).toEqual([
    {
      kind: "fetch",
      plugin: "contacts",
      connection: "c1",
      url: "https://people.googleapis.com/v1/people/me",
      headers: { accept: "application/json" },
    },
    { kind: "disconnect", plugin: "contacts", connection: "c1" },
  ]);
  await lease.close();
  await expect(lease.oauth.list()).rejects.toThrow("closed");
  await client.close();
});
