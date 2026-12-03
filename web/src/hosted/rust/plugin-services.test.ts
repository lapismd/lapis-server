import { expect, it, vi } from "vitest";
import { RustHttpClient } from "./client";
import { preparePluginServices } from "./plugin-services";

function attachment(advertised = true) {
  return Response.json(
    { client_id: "client", vault_id: "vault", generation: "generation" },
    { headers: advertised ? { "x-lapis-plugin-services": "1" } : {} },
  );
}
it.each([false, true])(
  "discovers services only on an advertising attachment (%s)",
  async (advertised) => {
    const fetch = vi
      .fn<typeof globalThis.fetch>()
      .mockResolvedValueOnce(attachment(advertised));
    if (advertised) fetch.mockResolvedValueOnce(Response.json(["beancount"]));
    fetch.mockResolvedValueOnce(new Response(null, { status: 204 }));
    const client = await new RustHttpClient("", fetch).attach("vault");
    const host = await preparePluginServices(client);
    if (advertised) {
      expect(host?.allows("beancount")).toBe(true);
      expect(host?.allows("other")).toBe(false);
      expect(fetch.mock.calls[1][0]).toBe(
        "/api/v3/clients/client/plugin-services",
      );
    } else {
      expect(host).toBeUndefined();
      expect(fetch).toHaveBeenCalledTimes(1);
    }
    await client.close();
    if (advertised) expect(host?.allows("beancount")).toBe(false);
  },
);
it.each([null, [3], { grants: ["beancount"] }])(
  "rejects invalid grant discovery %j",
  async (grants) => {
    const fetch = vi
      .fn<typeof globalThis.fetch>()
      .mockResolvedValueOnce(attachment())
      .mockResolvedValueOnce(Response.json(grants))
      .mockResolvedValueOnce(new Response(null, { status: 204 }));
    const client = await new RustHttpClient("", fetch).attach("vault");
    expect(await preparePluginServices(client)).toBeUndefined();
    await client.close();
  },
);
it("uses the same admitted attachment for SDK calls and never retries a failed mutation", async () => {
  const fetch = vi
    .fn<typeof globalThis.fetch>()
    .mockResolvedValueOnce(attachment())
    .mockResolvedValueOnce(Response.json(["beancount"]))
    .mockResolvedValueOnce(Response.json({ kind: "opened", lease: "lease" }))
    .mockResolvedValueOnce(
      Response.json({ kind: "value", value: { configured: true } }),
    )
    .mockRejectedValueOnce(new TypeError("Connection lost"))
    .mockResolvedValueOnce(Response.json({ kind: "done" }))
    .mockResolvedValueOnce(new Response(null, { status: 204 }));
  const client = await new RustHttpClient("", fetch).attach("vault");
  const host = await preparePluginServices(client);
  const lease = await host!.open("beancount");
  const request = {
    service: "beancount",
    version: 1,
    operation: "credential.status",
    input: {
      project: { id: "project", entry: "main.beancount" },
      source: "bank",
    },
  };
  expect(await lease.services.call(request)).toEqual({ configured: true });
  await expect(
    lease.services.call({ ...request, operation: "account.sync" }),
  ).rejects.toThrow("Connection lost");
  expect(fetch).toHaveBeenCalledTimes(5);
  expect(JSON.parse(fetch.mock.calls[3][1]!.body as string)).toEqual({
    kind: "call",
    lease: "lease",
    request,
  });
  await lease.close();
  await expect(lease.services.call(request)).rejects.toThrow("closed");
  await client.close();
});
