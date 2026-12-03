import { expect, test } from "@playwright/test";
import { mkdir, mkdtemp, readFile, writeFile } from "node:fs/promises";
import { randomBytes } from "node:crypto";
import { join, resolve } from "node:path";
import { RustServerRuntime, unusedLoopbackPort } from "./rust-server-runtime";

test("empty agent catalogues preserve AI draft tabs and History across reload", async ({
  page,
}, testInfo) => {
  const repository = resolve(import.meta.dirname, "../..");
  const root = await mkdtemp(join(repository, ".local/rust-chat-layout-"));
  const password = randomBytes(32).toString("base64url");
  const service = new RustServerRuntime(
    root,
    repository,
    `http://localhost:${await unusedLoopbackPort()}`,
    password,
  );
  await mkdir(join(service.vault, ".lapis"), { recursive: true });
  await writeFile(
    join(service.vault, ".lapis/core-plugins.json"),
    JSON.stringify({ disabled: [], enabled: ["ai"] }),
  );
  const chat = page.locator('[data-native-chat="true"]').filter({
    has: page.getByRole("textbox", { name: "Message", exact: true }),
  });
  const tabs = page
    .getByRole("toolbar", { name: "Workspace tabs" })
    .getByRole("button", { name: "AI", exact: true });
  const history = page.getByTestId("ai-conversation-history");
  await service.start();
  try {
    await page.goto(service.origin);
    await page.getByLabel("Username").fill("owner");
    await page.getByLabel("Password").fill(password);
    await page.getByRole("button", { name: "Sign in", exact: true }).click();
    await page
      .getByRole("button", {
        name: "Open Rust vault owner · server-hosted",
        exact: true,
      })
      .click();
    await expect(
      page.locator('[data-notes-session-ready="true"]'),
    ).toBeVisible();
    await page.getByRole("button", { name: "Open Chat", exact: true }).click();
    await chat
      .getByRole("button", { name: "Conversation actions", exact: true })
      .click();
    await page
      .getByRole("menuitem", { name: "AI conversations", exact: true })
      .click();
    await expect(history).toBeVisible();
    await history
      .getByRole("button", { name: "New chat in Vault root", exact: true })
      .click();
    await expect(tabs).toHaveCount(2);
    await expect
      .poll(async () => {
        const saved = await readFile(
          join(service.vault, ".lapis/workspace.json"),
          "utf8",
        ).catch((error: NodeJS.ErrnoException) => {
          if (error.code === "ENOENT") return "";
          throw error;
        });
        return {
          chats: saved.match(/"type":\s*"ai"/g)?.length ?? 0,
          history: /"type":\s*"ai-conversation-history"/.test(saved),
        };
      })
      .toEqual({ chats: 2, history: true });
    await page.reload();
    await expect(
      page.locator('[data-notes-session-ready="true"]'),
    ).toBeVisible();
    await expect(tabs).toHaveCount(2);
    await expect(history).toBeVisible();
    await expect(
      chat.getByRole("button", { name: "Send message", exact: true }),
    ).toBeDisabled();
    await expect(
      page.getByText("Native turns are not selected", { exact: true }),
    ).toHaveCount(0);
  } catch (error) {
    await testInfo.attach("Rust draft-layout host log", {
      body: service.logs,
      contentType: "text/plain",
    });
    throw error;
  } finally {
    await service.stop();
  }
});
