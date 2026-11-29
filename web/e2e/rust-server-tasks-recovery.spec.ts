import { expect, test } from "@playwright/test";
import { readFile } from "node:fs/promises";
import { join, resolve } from "node:path";
import { buildTasksArtifact } from "./tasks-installed-plugin";
import { createHostedTasksFixture } from "./rust-tasks-fixture";
import { inspectRetainedTaskUpdate } from "./tasks-recovery-controls";
import { signOutHostedWorkspace } from "./rust-hosted-session";
import { withHostedCleanup } from "./hosted-failures";

test.use({ locale: "en-GB", timezoneId: "Europe/London" });
let artifact: string;
test.beforeAll(async () => {
  artifact = await buildTasksArtifact(resolve(import.meta.dirname, "../.."));
});

test("another App saving ordinary settings preserves interrupted native Task references", async ({
  page,
  browser,
}, info) => {
  const f = await createHostedTasksFixture(page, artifact);
  // Independent account sessions let each App await guarded logout without
  // revoking the other App's authentication while it still owns observers.
  const otherContext = await browser.newContext({
    locale: "en-GB",
    timezoneId: "Europe/London",
  });
  const other = await otherContext.newPage();
  let requestId: string | undefined;
  await withHostedCleanup(
    async () => {
      await f.open();
      await f.openOther(other);
      await page.getByRole("button", { name: "Inbox", exact: true }).click();
      let responseLost = false;
      await page.route("**/api/v3/clients/*/tasks", async (route) => {
        if (responseLost || route.request().postDataJSON()?.kind !== "submit")
          return route.continue();
        responseLost = true;
        const accepted = await (await route.fetch()).json();
        expect(accepted).toMatchObject({
          kind: "operation",
          operation: { disposition: "completed" },
        });
        requestId = accepted.operation.request.request_id;
        await route.abort("failed");
      });
      await page
        .getByRole("checkbox", {
          name: "Mark Review the hosted migration complete",
          exact: true,
        })
        .first()
        .click();
      await expect(
        page.getByRole("alert").filter({ hasText: /unknown|inspect/i }),
      ).toBeVisible();
      expect(requestId).toEqual(expect.any(String));
      expect(responseLost).toBe(true);
      const navigation = other.getByRole("button", {
        name: "Toggle Tasks navigation",
        exact: true,
      });
      await expect(navigation).toBeVisible();
      await navigation.click();
      await expect
        .poll(async () => {
          const value = await readFile(
            join(f.plugin, "data.json"),
            "utf8",
          ).catch((error: NodeJS.ErrnoException) => {
            if (error.code === "ENOENT") return "null";
            throw error;
          });
          return JSON.parse(value);
        })
        .toMatchObject({
          settings: { planner: { navigationColumnState: "collapsed" } },
        });
      // Keep request interception stable while the App owns native requests.
      // The one-shot fault stays inert until the page context is torn down.
      const previousClient = f.client().client_id;
      const lifetime: string[] = [];
      page.on("response", (response) => {
        if (
          response.url() === `${f.origin}/api/v3/clients/${previousClient}` &&
          response.request().method() === "DELETE" &&
          response.ok()
        )
          lifetime.push("released");
        if (
          response.url().endsWith(`/vaults/${f.service.vaultId}/clients`) &&
          response.request().method() === "POST" &&
          response.ok()
        )
          lifetime.push("admitted");
      });
      await f.open();
      expect(lifetime).toEqual(["released", "admitted"]);
      await inspectRetainedTaskUpdate(page, requestId!);
      expect(
        f.calls.filter(({ command }) => command.kind === "submit"),
      ).toHaveLength(1);
      expect(
        f.calls.filter(({ command }) => command.kind === "retry"),
      ).toHaveLength(0);
      expect(
        await readFile(join(f.service.vault, "Hosted.md"), "utf8"),
      ).toContain("status: completed");
    },
    [
      async () => {
        if (!other.isClosed()) {
          await signOutHostedWorkspace(other);
          await other.goto("about:blank");
        }
      },
      async () => {
        await otherContext.close();
      },
      async () => {
        await f.stop(info);
      },
    ],
    async (error) => {
      await info.attach("Concurrent Tasks original failure", {
        body:
          error instanceof Error
            ? (error.stack ?? error.message)
            : String(error),
        contentType: "text/plain",
      });
      await info.attach("Concurrent Tasks page before teardown", {
        body: await page.locator("body").ariaSnapshot(),
        contentType: "text/yaml",
      });
      await info.attach("Concurrent Tasks calls", {
        body: JSON.stringify(f.calls),
        contentType: "application/json",
      });
      await info.attach("Concurrent Tasks native log", {
        body: f.service.logs,
        contentType: "text/plain",
      });
    },
  );
});
