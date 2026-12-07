import { expect, test, type Request } from "@playwright/test";
import { randomBytes } from "node:crypto";
import { mkdtemp, mkdir, writeFile } from "node:fs/promises";
import { join, resolve } from "node:path";
import type {
  WorkflowCommand,
  WorkflowValue,
} from "@lapis-notes/api/native-workflows";
import { signOutHostedWorkspace } from "./rust-hosted-session";
import { RustServerRuntime, unusedLoopbackPort } from "./rust-server-runtime";

const DEFINITION = `name: Greet
on: [manual]
actions:
  - id: hello
    run: echo hello from the vault
`;

test("hosted sessions list, approve, run and read evidence through the workflows route", async ({
  page,
}) => {
  const repository = resolve(import.meta.dirname, "../..");
  await mkdir(join(repository, ".local"), { recursive: true });
  const root = await mkdtemp(join(repository, ".local/hosted-workflows-"));
  const origin = `http://localhost:${await unusedLoopbackPort()}`;
  const password = randomBytes(32).toString("base64url");
  const runtime = new RustServerRuntime(root, repository, origin, password);
  runtime.workflows = true;
  // The hosted client's own requests carry the session's client path and
  // CSRF token; the check reuses them exactly as the admitted port does.
  let client: { path: string; csrf: string } | undefined;
  page.on("request", (request: Request) => {
    const match = /\/api\/v\d+\/clients\/[^/]+/u.exec(request.url());
    const csrf = request.headers()["x-lapis-csrf"];
    if (match && csrf) client = { path: match[0], csrf };
  });
  try {
    await runtime.start();
    await mkdir(join(runtime.vault, ".lapis/workflows"), { recursive: true });
    await writeFile(
      join(runtime.vault, ".lapis/workflows/greet.yml"),
      DEFINITION,
    );
    await page.goto(origin);
    await page.getByLabel("Username").fill("owner");
    await page.getByLabel("Password").fill(password);
    await page.getByRole("button", { name: "Sign in", exact: true }).click();
    await page
      .getByRole("button", {
        name: "Open Rust vault owner · server-hosted",
        exact: true,
      })
      .click();
    await expect.poll(() => client).toBeDefined();
    const call = async (command: WorkflowCommand): Promise<WorkflowValue> => {
      const response = await page.request.post(
        `${origin}${client!.path}/workflows`,
        {
          data: command,
          headers: {
            origin,
            "x-lapis-protocol": "3",
            "x-lapis-csrf": client!.csrf,
          },
        },
      );
      expect(response.status(), await response.text()).toBe(200);
      return (await response.json()) as WorkflowValue;
    };

    const listed = await call({ kind: "list" });
    if (listed.kind !== "workflows") throw Error("Expected workflows");
    expect(listed.workflows).toHaveLength(1);
    const [greet] = listed.workflows;
    expect(greet).toMatchObject({
      name: "Greet",
      approved: false,
      triggers: ["manual"],
    });

    await call({
      kind: "approve",
      workflow: "Greet",
      fingerprint: greet!.fingerprint!,
    });
    const started = await call({ kind: "run", workflow: "Greet" });
    if (started.kind !== "started") throw Error("Expected a started run");

    let text = "";
    await expect
      .poll(
        async () => {
          const page = await call({
            kind: "evidence",
            run_id: started.run_id,
            after: 0,
            limit: 100,
          });
          if (page.kind !== "evidence") return false;
          text = JSON.stringify(page.page.evidence);
          return page.page.finished;
        },
        { timeout: 30_000 },
      )
      .toBe(true);
    expect(text).toContain("hello from the vault");
    const runs = await call({ kind: "runs", workflow: "Greet" });
    if (runs.kind !== "runs") throw Error("Expected runs");
    expect(runs.runs.at(-1)?.status).toBe("completed");
    // Release the retained editor so the host may shut down.
    await signOutHostedWorkspace(page);
  } finally {
    await runtime.stop();
  }
});
