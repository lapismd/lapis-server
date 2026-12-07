import { expect, test } from "@playwright/test";
import { parse } from "yaml";
import { readFile, writeFile, readdir } from "node:fs/promises";
import { join, resolve } from "node:path";
import { createServer } from "node:http";
import { randomBytes } from "node:crypto";
import type { JobSnapshot } from "../../crates/lapis-app-protocol/bindings/protocol";
import { buildTasksArtifact } from "./tasks-installed-plugin";
import { createHostedTasksFixture } from "./rust-tasks-fixture";
import { signOutHostedWorkspace } from "./rust-hosted-session";

let artifact: string;
test.beforeAll(async () => {
  artifact = await buildTasksArtifact(resolve(import.meta.dirname, "../.."));
  const manifest = JSON.parse(
    await readFile(join(artifact, "manifest.json"), "utf8"),
  );
  manifest.lapis.contributes = {
    backgroundJobs: [
      {
        id: "refresh",
        title: "Background refresh",
        description: "Native host acceptance",
        entry: "job.js",
        schedule: { kind: "interval", seconds: 86400 },
        permissions: {
          metadataRead: false,
          frontmatterRead: true,
          frontmatterFields: ["jobCount"],
          notifications: false,
        },
      },
    ],
  };
  await writeFile(join(artifact, "manifest.json"), JSON.stringify(manifest));
  await writeFile(
    join(artifact, "job.js"),
    `export function run(ctx) {
    const count = (ctx.state.load()?.count ?? 0) + 1;
    const until = Date.now() + 5000;
    if (ctx.signal.aborted) throw Error("Cancelled");
    while (Date.now() < until) {}
    const note = ctx.notes.frontmatter("Note.md");
    ctx.notes.patchFrontmatter({path:"Note.md", expectedVersion:note.version, set:{jobCount:count}});
    ctx.state.save({count});
  }`,
  );
});

test("installed background jobs run after browser detach and restore private checkpoints on cold restart", async ({
  page,
}, info) => {
  const f = await createHostedTasksFixture(page, artifact);
  async function jobs(command: Record<string, unknown>): Promise<JobSnapshot> {
    const reply = await f.execute({
      kind: "plugin_jobs",
      command,
    } as Parameters<typeof f.execute>[0]);
    expect(reply.outcome.status).toBe("ok");
    expect(reply.outcome.value.kind).toBe("plugin_jobs");
    return reply.outcome.value.snapshot;
  }
  const control = { pluginId: "tasks", jobId: "refresh" };
  const text = () => readFile(join(f.service.vault, "Note.md"), "utf8");
  const savedCount = async () => {
    const saved = await text();
    const yaml = /^---\r?\n([\s\S]*?)\r?\n---(?:\r?\n|$)/u.exec(saved)?.[1];
    return yaml ? parse(yaml).jobCount : undefined;
  };
  try {
    await f.open({ tasks: false });
    const declared = await jobs({ kind: "list" });
    expect(declared.jobs).toHaveLength(1);
    expect(declared.jobs[0]!.configuration).toBeNull();
    await page
      .getByRole("button", { name: "Open settings", exact: true })
      .click();
    const settings = page.getByRole("dialog", {
      name: "Settings",
      exact: true,
    });
    await settings
      .getByRole("button", { name: "Background jobs", exact: true })
      .click();
    // Settings owns vault-wide approval; per-job controls live in the
    // Background jobs leaf.
    const approve = settings.getByRole("button", {
      name: "Approve background execution",
      exact: true,
    });
    const approved = settings.getByRole("heading", {
      name: "Background execution approved",
      exact: true,
    });
    await expect(approve.or(approved)).toBeVisible();
    if (await approve.isVisible()) await approve.click();
    await expect(
      settings.getByRole("heading", {
        name: "Background execution approved",
        exact: true,
      }),
    ).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(settings).toBeHidden();
    await page
      .getByRole("button", { name: "Background jobs", exact: true })
      .first()
      .click();
    await page
      .getByRole("checkbox", { name: "Enable Background refresh", exact: true })
      .check();
    await page
      .getByRole("button", { name: "Background refresh", exact: true })
      .click();
    const detail = page.getByRole("article", { name: "Background refresh" });
    await expect(
      detail.getByRole("button", { name: "Run now", exact: true }),
    ).toBeEnabled();
    await detail.getByRole("button", { name: "Run now", exact: true }).click();
    await expect
      .poll(
        async () => (await jobs({ kind: "list" })).jobs[0]!.runs.at(-1)?.phase,
      )
      .toBe("running");
    await signOutHostedWorkspace(page);
    await expect.poll(savedCount).toBe(1);
    expect(await text()).toContain("# Native hosted note");
    await f.open({ tasks: false });
    await expect
      .poll(
        async () => (await jobs({ kind: "list" })).jobs[0]!.runs.at(-1)?.phase,
      )
      .toBe("completed");
    await f.restart();
    await f.open({ tasks: false });
    expect((await jobs({ kind: "list" })).jobs[0]!.configuration?.enabled).toBe(
      true,
    );
    await jobs({ kind: "runNow", ...control });
    await expect.poll(savedCount).toBe(2);
    await expect
      .poll(
        async () => (await jobs({ kind: "list" })).jobs[0]!.runs.at(-1)?.phase,
      )
      .toBe("completed");
    await jobs({ kind: "pause", ...control });
    expect((await jobs({ kind: "list" })).jobs[0]!.configuration?.enabled).toBe(
      false,
    );
  } finally {
    if (info.status !== info.expectedStatus) {
      const directory = join(
        f.service.root,
        "profile/plugin-jobs",
        f.service.vaultId,
      );
      for (const name of await readdir(directory).catch(() => [])) {
        if (name.endsWith(".json"))
          console.log(
            "BACKGROUND_JOB_FAILURE",
            await readFile(join(directory, name), "utf8"),
          );
      }
    }
    await f.stop(info);
  }
});

test("synthetic bank jobs retain encrypted custody across detach, cold restart and key rotation", async ({
  page,
}, info) => {
  const environment = [
    "LAPIS_SERVER_CREDENTIAL_KEY",
    "LAPIS_SERVER_CREDENTIAL_KEY_FILE",
    "LAPIS_SERVER_CREDENTIAL_PLUGINS",
  ] as const;
  const previous = environment.map((name) => process.env[name]);
  const keys = [
    randomBytes(32).toString("hex"),
    randomBytes(32).toString("hex"),
  ];
  let currentKey = keys[0];
  const authenticated: boolean[] = [];
  let release = () => {};
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  const bank = createServer(async (request, response) => {
    const authorized = request.headers.authorization === `Bearer ${currentKey}`;
    authenticated.push(authorized);
    if (authenticated.length === 1) await held;
    response.writeHead(authorized ? 200 : 401, {
      "content-type": "application/json",
    });
    response.end(
      JSON.stringify({
        nextCursor: "fixture-cursor",
        transactions: ["fixture-1", "fixture-2"],
      }),
    );
  });
  let fixture: Awaited<ReturnType<typeof createHostedTasksFixture>> | undefined;
  try {
    await new Promise<void>((resolve, reject) => {
      bank.once("error", reject);
      bank.listen(0, "127.0.0.1", resolve);
    });
    const address = bank.address();
    if (!address || typeof address === "string")
      throw Error("No synthetic bank port");
    const origin = `http://127.0.0.1:${address.port}`;
    const manifest = JSON.parse(
      await readFile(join(artifact, "manifest.json"), "utf8"),
    );
    manifest.lapis.contributes.backgroundJobs = [
      {
        id: "bank-sync",
        title: "Synthetic bank sync",
        description: "Native custody acceptance",
        entry: "bank-job.js",
        schedule: { kind: "interval", seconds: 86400 },
        permissions: {
          metadataRead: false,
          frontmatterRead: false,
          frontmatterFields: [],
          notifications: false,
          network: [
            {
              origin,
              methods: ["GET"],
              allowPrivateNetwork: true,
              credentials: [
                { id: "bank", header: "authorization", prefix: "Bearer " },
              ],
            },
          ],
        },
      },
    ];
    await writeFile(join(artifact, "manifest.json"), JSON.stringify(manifest));
    await writeFile(
      join(artifact, "bank-job.js"),
      `export function run(ctx) {
      const response = ctx.network.request({url:${JSON.stringify(origin + "/transactions")},credential:"bank"});
      if (response.status !== 200) throw Error("Synthetic provider refused request");
      const result = JSON.parse(response.body);
      ctx.state.save({count:(ctx.state.load()?.count ?? 0)+1,cursor:result.nextCursor,importIds:result.transactions});
    }`,
    );
    process.env.LAPIS_SERVER_CREDENTIAL_KEY =
      randomBytes(32).toString("base64");
    delete process.env.LAPIS_SERVER_CREDENTIAL_KEY_FILE;
    process.env.LAPIS_SERVER_CREDENTIAL_PLUGINS = "tasks";
    const f = (fixture = await createHostedTasksFixture(page, artifact));
    await f.open({ tasks: false });
    async function jobs(
      command: Record<string, unknown>,
    ): Promise<JobSnapshot> {
      const reply = await f.execute({
        kind: "plugin_jobs",
        command,
      } as Parameters<typeof f.execute>[0]);
      expect(reply.outcome.status).toBe("ok");
      expect(reply.outcome.value.kind).toBe("plugin_jobs");
      return reply.outcome.value.snapshot;
    }
    const control = { pluginId: "tasks", jobId: "bank-sync" };
    const declared = (await jobs({ kind: "list" })).jobs[0]!;
    expect(declared.credentials?.[0]?.configured).toBe(false);
    await jobs({
      kind: "storeCredential",
      ...control,
      credentialId: "bank",
      value: keys[0],
    });
    await jobs({
      kind: "configure",
      ...control,
      configuration: {
        fingerprint: declared.fingerprint,
        schedule: declared.descriptor.schedule,
        permissions: declared.descriptor.permissions,
        enabled: true,
        nativeNotifications: false,
      },
    });
    const directory = join(
      f.service.root,
      "profile/plugin-jobs",
      f.service.vaultId,
    );
    async function journal() {
      const name = (await readdir(directory)).find((name) =>
        name.endsWith(".json"),
      );
      if (!name) throw Error("Missing private job journal");
      return readFile(join(directory, name), "utf8");
    }
    const count = async () => JSON.parse(await journal()).jobs[0].state?.count;
    await jobs({ kind: "runNow", ...control });
    await expect.poll(() => authenticated.length).toBe(1);
    await signOutHostedWorkspace(page);
    release();
    await expect.poll(count).toBe(1);
    await f.open({ tasks: false });
    await expect
      .poll(
        async () => (await jobs({ kind: "list" })).jobs[0]!.runs.at(-1)?.phase,
      )
      .toBe("completed");
    await f.restart();
    await f.open({ tasks: false });
    expect(
      (await jobs({ kind: "list" })).jobs[0]!.credentials?.[0]?.configured,
    ).toBe(true);
    currentKey = keys[1];
    await jobs({
      kind: "storeCredential",
      ...control,
      credentialId: "bank",
      value: keys[1],
    });
    await jobs({ kind: "runNow", ...control });
    await expect.poll(count).toBe(2);
    await expect
      .poll(
        async () => (await jobs({ kind: "list" })).jobs[0]!.runs.at(-1)?.phase,
      )
      .toBe("completed");
    expect(authenticated).toEqual([true, true]);
    const record = await journal();
    expect(keys.some((key) => record.includes(key))).toBe(false);
    expect(JSON.parse(record).jobs[0].state.importIds).toEqual([
      "fixture-1",
      "fixture-2",
    ]);
    await jobs({
      kind: "storeCredential",
      ...control,
      credentialId: "bank",
      value: null,
    });
    await jobs({ kind: "runNow", ...control });
    await expect
      .poll(
        async () => (await jobs({ kind: "list" })).jobs[0]!.runs.at(-1)?.phase,
      )
      .toBe("failed");
    expect(authenticated).toEqual([true, true]);
    await jobs({ kind: "pause", ...control });
  } finally {
    release();
    try {
      if (fixture) await fixture.stop(info);
    } finally {
      bank.closeAllConnections();
      await new Promise<void>((resolve) => bank.close(() => resolve()));
      environment.forEach((name, index) => {
        if (previous[index] === undefined) delete process.env[name];
        else process.env[name] = previous[index];
      });
    }
  }
});

test("uncertain mutating jobs remain disabled across cold restart until explicit owner resolution", async ({
  page,
}, info) => {
  let mutations = 0;
  const provider = createServer((request, response) => {
    expect(request.method).toBe("POST");
    mutations += 1;
    if (mutations === 1) request.socket.destroy();
    else {
      response.writeHead(200);
      response.end("accepted");
    }
  });
  let fixture: Awaited<ReturnType<typeof createHostedTasksFixture>> | undefined;
  try {
    await new Promise<void>((resolve, reject) => {
      provider.once("error", reject);
      provider.listen(0, "127.0.0.1", resolve);
    });
    const address = provider.address();
    if (!address || typeof address === "string")
      throw Error("No mutation provider port");
    const origin = `http://127.0.0.1:${address.port}`;
    const manifest = JSON.parse(
      await readFile(join(artifact, "manifest.json"), "utf8"),
    );
    manifest.lapis.contributes.backgroundJobs = [
      {
        id: "mutate",
        title: "External mutation",
        description: "Uncertain outcome recovery",
        entry: "mutation.js",
        schedule: { kind: "interval", seconds: 86400 },
        permissions: {
          metadataRead: false,
          frontmatterRead: false,
          frontmatterFields: [],
          notifications: false,
          network: [
            {
              origin,
              methods: ["POST"],
              allowPrivateNetwork: true,
              credentials: [],
            },
          ],
        },
      },
    ];
    await writeFile(join(artifact, "manifest.json"), JSON.stringify(manifest));
    await writeFile(
      join(artifact, "mutation.js"),
      `export function run(ctx) {
      try { ctx.network.request({url:${JSON.stringify(origin + "/mutation")},method:"POST"}); }
      catch (_) { return {caught:true}; }
    }`,
    );
    const f = (fixture = await createHostedTasksFixture(page, artifact));
    await f.open({ tasks: false });
    const control = { pluginId: "tasks", jobId: "mutate" };
    async function jobs(
      command: Record<string, unknown>,
    ): Promise<JobSnapshot> {
      const reply = await f.execute({
        kind: "plugin_jobs",
        command,
      } as Parameters<typeof f.execute>[0]);
      expect(reply.outcome.status).toBe("ok");
      expect(reply.outcome.value.kind).toBe("plugin_jobs");
      return reply.outcome.value.snapshot;
    }
    const declared = (await jobs({ kind: "list" })).jobs[0]!;
    const configuration = {
      fingerprint: declared.fingerprint,
      schedule: declared.descriptor.schedule,
      permissions: declared.descriptor.permissions,
      enabled: true,
      nativeNotifications: false,
    };
    await jobs({ kind: "configure", ...control, configuration });
    await jobs({ kind: "runNow", ...control });
    const current = async () => (await jobs({ kind: "list" })).jobs[0]!;
    await expect
      .poll(async () => (await current()).runs.at(-1)?.phase)
      .toBe("interrupted");
    expect(mutations).toBe(1);
    const interrupted = (await current()).runs.at(-1)!;
    expect((await current()).configuration?.enabled).toBe(false);
    await f.restart();
    await f.open({ tasks: false });
    expect((await current()).runs.at(-1)?.id).toBe(interrupted.id);
    expect((await current()).runs.at(-1)?.phase).toBe("interrupted");
    expect((await current()).configuration?.enabled).toBe(false);
    for (const command of [
      { kind: "runNow", ...control },
      { kind: "configure", ...control, configuration },
      { kind: "resolve", ...control, runId: "wrong-run" },
    ]) {
      const refused = await f.execute({
        kind: "plugin_jobs",
        command,
      } as Parameters<typeof f.execute>[0]);
      expect(refused.outcome.status).not.toBe("ok");
    }
    expect(mutations).toBe(1);
    const acknowledged = (
      await jobs({ kind: "resolve", ...control, runId: interrupted.id })
    ).jobs[0]!;
    expect(acknowledged.runs.at(-1)?.phase).toBe("failed");
    expect(acknowledged.runs.at(-1)?.error).toContain(
      "invocation was not replayed",
    );
    expect(acknowledged.configuration?.enabled).toBe(false);
    await f.restart();
    await f.open({ tasks: false });
    expect((await current()).runs).toHaveLength(1);
    expect(mutations).toBe(1);
    await jobs({ kind: "configure", ...control, configuration });
    await jobs({ kind: "runNow", ...control });
    await expect
      .poll(async () => (await current()).runs.at(-1)?.phase)
      .toBe("completed");
    expect(mutations).toBe(2);
    expect((await current()).runs).toHaveLength(2);
    await jobs({ kind: "pause", ...control });
  } finally {
    try {
      if (fixture) await fixture.stop(info);
    } finally {
      provider.closeAllConnections();
      await new Promise<void>((resolve) => provider.close(() => resolve()));
    }
  }
});
