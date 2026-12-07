import { afterEach, expect, it, vi } from "vitest";
import type { App } from "@lapis-notes/api";
import { createRustHostedBackend } from "./backend";
import { RustHttpClient } from "./client";
import type { HostedResources } from "../backend";

const resources: HostedResources[] = [];
afterEach(async () => {
  for (const resource of resources.splice(0)) await resource.release();
});

async function fixture(nativeWorkflows: boolean) {
  const fetch = vi.fn<typeof globalThis.fetch>(async (url, request) => {
    if (request?.method === "DELETE")
      return new Response(null, { status: 204 });
    if (String(url).endsWith("/clients"))
      return Response.json({
        client_id: "client-vault",
        vault_id: "vault",
        generation: "gen",
      });
    return Response.json({ kind: "workflows", workflows: [] });
  });
  const backend = createRustHostedBackend(new RustHttpClient("", fetch), {
    nativeWorkflows,
  });
  const prepared = await backend.prepare({
    id: "vault",
    name: "Notes",
    kind: "server-hosted",
    role: "owner",
    archived: false,
    createdAt: 0,
    updatedAt: 0,
  });
  resources.push(prepared);
  return { prepared, fetch };
}

it("leaves workflows absent unless the host opts in", async () => {
  const { prepared, fetch } = await fixture(false);
  expect(prepared.nativeWorkflows).toBeUndefined();
  expect(fetch).toHaveBeenCalledTimes(1);
});

it("sends workflow commands to the vault workflows route", async () => {
  const { prepared, fetch } = await fixture(true);
  const native = prepared.nativeWorkflows!({} as App);
  expect(await native.call({ kind: "list" })).toEqual({
    kind: "workflows",
    workflows: [],
  });
  expect(fetch.mock.calls[1][0]).toBe("/api/v3/clients/client-vault/workflows");
  expect(JSON.parse(String(fetch.mock.calls[1][1]?.body))).toEqual({
    kind: "list",
  });
});
