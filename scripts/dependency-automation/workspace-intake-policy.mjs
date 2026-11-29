import assert from "node:assert/strict";
import { isDeepStrictEqual as equal } from "node:util";

export function assertWorkspaceIntakePolicy(policy) {
  const dependencies = [
    "@lapis-notes/api",
    "@lapis-notes/app-profile",
    "@lapis-notes/file-explorer",
    "@lapis-notes/history",
    "@lapis-notes/language-service",
    "@lapis-notes/lapis-plugin-terminal",
    "@lapis-notes/lapis-plugin-tasks",
    "@lapis-notes/markdown",
    "@lapis-notes/search",
    "@lapis-notes/source-editor",
    "@lapis-notes/ui",
    "@lapis-notes/workspace",
    "@lapismd/design-core",
    "@lapismd/jj-history",
    "@lapismd/mira",
    "@lapismd/spec-validator",
  ];
  const legacyChapters = [
    "spec/src/current/governance/dependency-automation.md",
    "spec/src/current/governance/dependency-toolchain.md",
  ];
  const expected = (selected, chapters) => ({
    schemaVersion: 2,
    kind: "workspace-dependency-intake",
    repository: "lapismd/lapis-server",
    slot: "server-registry",
    dependencies: selected,
    manifests: ["package.json"],
    chapters,
    lockClosure: "registry-transitives",
  });
  // The two-chapter policy remains valid for immutable historical receipts.
  const dependencySets = [
    dependencies,
    dependencies.filter(
      (name) => name !== "@lapis-notes/lapis-plugin-terminal",
    ),
  ];
  const chapterSets = [
    legacyChapters,
    [...legacyChapters, "spec/src/current/governance.md"],
  ];
  assert(
    dependencySets.some((selected) =>
      chapterSets.some((chapters) =>
        equal(policy, expected(selected, chapters)),
      ),
    ),
    "Unsupported Server dependency intake policy",
  );
}
