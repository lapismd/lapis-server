import {
  createNativePluginServicesHost,
  type PluginServiceReply,
} from "@lapis-notes/api";
import type { RustVaultClient } from "./vault-client";

export async function preparePluginServices(client: RustVaultClient) {
  if (!client.hasPluginServiceGrants) return undefined;
  const path = `${client.path}/plugin-services`;
  const grants = await client.host
    .json<unknown>(path, "GET", undefined, client.signal)
    .catch(() => undefined);
  if (!Array.isArray(grants) || !grants.every((id) => typeof id === "string"))
    return undefined;
  return createNativePluginServicesHost(
    grants,
    (command, signal) => {
      client.requireOpen();
      return client.host.json<PluginServiceReply>(
        path,
        "POST",
        command,
        signal ? AbortSignal.any([client.signal, signal]) : client.signal,
      );
    },
    client.signal,
  );
}
