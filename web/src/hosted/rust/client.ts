import {
  HostedConnection,
  HostedTransportError,
  recordHostedTransportFailure,
} from "../../connection/connection";
import { createAccountSecurity } from "../../account/passkeys";
import {
  PROTOCOL_MAJOR,
  type HostInfo,
  type ManagedVault,
  type SessionInfo,
} from "../../../../crates/lapis-app-protocol/bindings/protocol";
import { RustVaultClient } from "./vault-client";

export class RustHostError extends Error {
  constructor(
    readonly code: string,
    message: string,
    readonly status: number,
    readonly details?: unknown,
  ) {
    super(message);
    this.name = "RustHostError";
  }
}

export class RustHttpClient {
  readonly protocolMajor = PROTOCOL_MAJOR;
  readonly connection = new HostedConnection();
  #csrfToken?: string;

  constructor(
    readonly baseUrl = "",
    readonly fetch: typeof globalThis.fetch = (...args) =>
      globalThis.fetch(...args),
  ) {}

  url(path: string): string {
    return `${this.baseUrl.replace(/\/$/u, "")}/api/v${PROTOCOL_MAJOR}${path}`;
  }

  async response(path: string, init: RequestInit = {}): Promise<Response> {
    const headers = new Headers(init.headers);
    headers.set("x-lapis-protocol", String(PROTOCOL_MAJOR));
    const method = init.method ?? "GET";
    if (method !== "GET" && method !== "HEAD" && this.#csrfToken)
      headers.set("x-lapis-csrf", this.#csrfToken);
    const response = await this.fetch(this.url(path), {
      ...init,
      headers,
      credentials: "same-origin",
    }).catch((error: unknown) => {
      if (!(error instanceof TypeError) || init.signal?.aborted) throw error;
      this.connection.suspect();
      recordHostedTransportFailure(error);
      throw error;
    });
    if (!response.ok) {
      let error: { code?: string; message?: string } = {};
      try {
        const value = await response.json();
        error =
          value?.outcome?.status === "error" ? value.outcome.error : value;
      } catch {
        // A proxy can replace structured failures; never retry a mutation.
      }
      if (!error?.code && [502, 503, 504].includes(response.status)) {
        this.connection.suspect();
        throw new HostedTransportError(response.status);
      }
      const invalidAttachment =
        response.status === 403 &&
        path.startsWith("/clients/") &&
        method !== "DELETE" &&
        error?.code === "PERMISSION_DENIED" &&
        error.message === "Client attachment is not valid";
      if (
        (response.status === 401 && !path.startsWith("/auth/")) ||
        invalidAttachment
      )
        this.connection.suspect();
      throw new RustHostError(
        error?.code ?? "IO",
        error?.message ?? `Server request failed (${response.status})`,
        response.status,
        error,
      );
    }
    return response;
  }

  async json<T>(
    path: string,
    method = "GET",
    value?: unknown,
    signal?: AbortSignal,
  ): Promise<T> {
    const response = await this.response(path, {
      method,
      ...(signal ? { signal } : {}),
      ...(value === undefined
        ? {}
        : {
            headers: { "content-type": "application/json" },
            body: JSON.stringify(value),
          }),
    });
    return response.status === 204 ? (undefined as T) : response.json();
  }

  readonly security = createAccountSecurity(
    (path, method, value) => this.json(path, method, value),
    (session) => {
      this.#csrfToken = session.csrf_token;
    },
  );

  info(signal?: AbortSignal): Promise<HostInfo> {
    return this.json("/system/info", "GET", undefined, signal);
  }

  async current(signal?: AbortSignal): Promise<SessionInfo> {
    const session = await this.json<SessionInfo>(
      "/auth/current",
      "GET",
      undefined,
      signal,
    );
    this.#csrfToken = session.csrf_token;
    return session;
  }

  async login(username: string, password: string): Promise<void> {
    const session = await this.json<SessionInfo>("/auth/login", "POST", {
      username,
      password,
    });
    this.#csrfToken = session.csrf_token;
  }

  async logout(): Promise<void> {
    await this.json("/auth/logout", "POST");
    this.#csrfToken = undefined;
  }

  vaults(signal?: AbortSignal): Promise<ManagedVault[]> {
    return this.json("/vaults", "GET", undefined, signal);
  }

  async attach(vaultId: string): Promise<RustVaultClient> {
    const response = await this.response(
      `/vaults/${encodeURIComponent(vaultId)}/clients`,
      {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ protocol_version: PROTOCOL_MAJOR }),
      },
    );
    return RustVaultClient.admitted(
      this,
      await response.json(),
      vaultId,
      true,
      response.headers.get("x-lapis-plugin-credentials") === "1",
      response.headers.get("x-lapis-plugin-services") === "1",
      response.headers.get("x-lapis-plugin-oauth") === "1",
    );
  }
}
