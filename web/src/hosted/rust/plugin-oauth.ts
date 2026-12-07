import type { RustVaultClient } from "./vault-client";

/*
 * Structural mirror of the `PluginOAuthHost` contract from `@lapis-notes/api`
 * 0.9 (LN-PLUG-150). The Server keeps the provider client, consent state and
 * tokens; this adapter only forwards plugin calls to the attachment route.
 */
export interface PluginOAuthConnection {
  id: string;
  provider: string;
  account: { id: string; email?: string };
  scopes: string[];
  expiresAt?: number;
}
export interface PluginOAuthRequestInit {
  method?: "GET" | "POST" | "PUT" | "PATCH" | "DELETE";
  headers?: Record<string, string>;
  body?: string;
}
export interface PluginOAuthResponse {
  status: number;
  headers: Record<string, string>;
  body: string;
}
export interface PluginOAuth {
  connect(request: {
    provider: string;
    scopes: string[];
  }): Promise<PluginOAuthConnection>;
  list(): Promise<PluginOAuthConnection[]>;
  fetch(
    connectionId: string,
    url: string,
    init?: PluginOAuthRequestInit,
  ): Promise<PluginOAuthResponse>;
  disconnect(connectionId: string): Promise<void>;
}
export interface PluginOAuthHost {
  allows(pluginId: string): boolean;
  open(pluginId: string): Promise<{
    readonly oauth: PluginOAuth;
    close(): void | Promise<void>;
  }>;
}

interface Availability {
  plugins: string[];
  providers: { id: string; scopes: string[] }[];
}
interface WireConnection {
  id: string;
  provider: string;
  account: { id: string; email?: string };
  scopes: string[];
  expires_at?: number;
}
type Reply =
  | { kind: "started"; attempt: string; url: string }
  | {
      kind: "attempt";
      status: "pending" | "connected" | "failed";
      connection?: WireConnection;
      message?: string;
    }
  | { kind: "connections"; connections: WireConnection[] }
  | ({ kind: "response" } & PluginOAuthResponse)
  | { kind: "done" };

export interface ConsentWindow {
  close(): void;
}
export interface ServerPluginOAuthOptions {
  /** Opens the provider consent page; the default is a browser popup. */
  open?: (url: string) => ConsentWindow | null;
  /** Waits between consent status checks. */
  wait?: (ms: number) => Promise<void>;
  pollMs?: number;
  timeoutMs?: number;
}

const connection = ({
  expires_at,
  ...rest
}: WireConnection): PluginOAuthConnection => ({
  ...rest,
  ...(expires_at !== undefined && { expiresAt: expires_at }),
});

/**
 * Consent opens the provider page in a popup and completes at the Server's
 * callback. Provider pages may sever `window.opener`, so completion is read
 * from the Server rather than from the popup.
 */
export function createServerPluginOAuthHost(
  client: RustVaultClient,
  availability: Availability,
  options: ServerPluginOAuthOptions = {},
): PluginOAuthHost {
  const path = `${client.path}/plugin-oauth`;
  const admitted = new Set(availability.plugins);
  const open =
    options.open ??
    ((url: string) =>
      globalThis.open(url, "lapis-plugin-oauth", "popup,width=520,height=720"));
  const wait =
    options.wait ??
    ((ms: number) => new Promise<void>((done) => setTimeout(done, ms)));
  const allows = (pluginId: string) =>
    !client.signal.aborted && admitted.has(pluginId);

  return {
    allows,
    async open(plugin) {
      let closed = false;
      const call = async <K extends Reply["kind"]>(
        expected: K,
        command: Record<string, unknown>,
      ) => {
        if (closed || !allows(plugin))
          throw new Error("The plugin OAuth session is closed or unavailable");
        const reply = await client.host.json<Reply>(
          path,
          "POST",
          { ...command, plugin },
          client.signal,
        );
        if (reply.kind !== expected)
          throw new Error("Invalid plugin OAuth response");
        return reply as Extract<Reply, { kind: K }>;
      };
      const oauth: PluginOAuth = {
        async connect({ provider, scopes }) {
          const started = await call("started", {
            kind: "start",
            provider,
            scopes,
          });
          const popup = open(started.url);
          if (!popup) throw new Error("The sign-in popup was blocked");
          const deadline = Date.now() + (options.timeoutMs ?? 300_000);
          try {
            for (;;) {
              const attempt = await call("attempt", {
                kind: "attempt",
                attempt: started.attempt,
              });
              if (attempt.status === "connected" && attempt.connection)
                return connection(attempt.connection);
              if (attempt.status === "failed")
                throw new Error(attempt.message ?? "OAuth consent failed");
              if (Date.now() >= deadline) throw new Error("Sign-in timed out");
              await wait(options.pollMs ?? 1000);
            }
          } finally {
            try {
              popup.close();
            } catch {
              // A provider page may have severed the window handle.
            }
          }
        },
        async list() {
          const reply = await call("connections", { kind: "list" });
          return reply.connections.map(connection);
        },
        async fetch(connectionId, url, init = {}) {
          const { status, headers, body } = await call("response", {
            kind: "fetch",
            connection: connectionId,
            url,
            ...(init.method && { method: init.method }),
            ...(init.headers && { headers: init.headers }),
            ...(init.body !== undefined && { body: init.body }),
          });
          return { status, headers, body };
        },
        async disconnect(connectionId) {
          await call("done", { kind: "disconnect", connection: connectionId });
        },
      };
      return {
        oauth,
        close() {
          closed = true;
        },
      };
    },
  };
}

/** Offered only when the Server advertises OAuth on this attachment. */
export async function preparePluginOAuth(
  client: RustVaultClient,
  options?: ServerPluginOAuthOptions,
): Promise<PluginOAuthHost | undefined> {
  if (!client.hasPluginOAuth) return undefined;
  const availability = await client.host
    .json<Availability>(
      `${client.path}/plugin-oauth`,
      "GET",
      undefined,
      client.signal,
    )
    .catch(() => undefined);
  if (
    !Array.isArray(availability?.plugins) ||
    !availability.plugins.every((id) => typeof id === "string") ||
    availability.plugins.length === 0
  )
    return undefined;
  return createServerPluginOAuthHost(client, availability, options);
}
