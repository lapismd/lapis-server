import { createHash } from "node:crypto";
import { isDeepStrictEqual as equal } from "node:util";

// Reviewed source, never loaded from a candidate manifest, actor or environment.
// The immutable receipt is populated after the complete candidate is assembled.
const receipt = {
  sourceSha: "f565784c3a0545162aac88d73becb98cc4309462",
  policy: "1961a4020150c1f7f5e8b9af89609cc6793514bcb9519a66965c3306e6e87596",
  before: {
    "pnpm-workspace.yaml":
      "f44dd022a04ce408d3102d431c8aa0de25234a73ceaca8880851a6b7663e2769",
    "pnpm-lock.yaml":
      "c767c5421beafd36911121b547ad625cd4a3e758dc9fcb768ffc149b63ccf4fb",
    "package.json":
      "8318d6406d1a43f1226b9006fbe8669b2ed62769751a779a6119d4c3f316a53b",
  },
  after: {
    "pnpm-workspace.yaml":
      "f44dd022a04ce408d3102d431c8aa0de25234a73ceaca8880851a6b7663e2769",
    "pnpm-lock.yaml":
      "a46abd95972ad74da4048614f8a2b07f33425d14bf262da2845af2984d33c266",
    "package.json":
      "db780a4f46c344eb86933eecf9ba2b1752d31c74bcc7f911c053fbb2e7f3cc86",
  },
  baseDocuments: {
    "spec/src/current/governance/dependency-automation.md":
      "7500cf4ca18922e4cdc756a5b0fea3ed3dc1cc165fdb6594713cc87733676c00",
    "spec/src/current/governance/dependency-toolchain.md":
      "c33ffecc987f046754338b369332ff33ddcf59624f6c1cbf55f17c94039ceb3e",
    "spec/src/current/governance.md":
      "6421a1779e6e93b17fed9aa030c4aec07b2939bcd3e207ff9a85c92284da27bf",
  },
  documents: {
    "spec/src/current/governance/dependency-automation.md":
      "542c3ce6493af4516a2b5c4915fbd22471eece381a586ee6ba1ab34a3e84a417",
    "spec/src/current/governance/dependency-toolchain.md":
      "4c3440b4c7b85cba64cba62aef7bf47ce84d91a4bf54acd42eff395552ac54f3",
    "spec/src/current/governance.md":
      "439b895dceb687312e7555719caf460a55528a7a363e90a08395c21b2ed894da",
  },
  paths: [
    ".changeset/workflow-plugin-actions.md",
    ".storybook/preview.ts",
    "crates/lapis-app-core/src/services/runtime.rs",
    "crates/lapis-app-core/src/services/workflows/active.rs",
    "crates/lapis-app-core/src/services/workflows/core.rs",
    "crates/lapis-app-core/src/services/workflows/definitions.rs",
    "crates/lapis-app-core/src/services/workflows/executors.rs",
    "crates/lapis-app-core/src/services/workflows/mapping.rs",
    "crates/lapis-app-core/src/services/workflows/mod.rs",
    "crates/lapis-app-core/src/services/workflows/owner.rs",
    "crates/lapis-app-core/src/services/workflows/plugin_actions/catalog.rs",
    "crates/lapis-app-core/src/services/workflows/plugin_actions/declared.rs",
    "crates/lapis-app-core/src/services/workflows/plugin_actions/executor.rs",
    "crates/lapis-app-core/src/services/workflows/plugin_actions/hub.rs",
    "crates/lapis-app-core/src/services/workflows/plugin_actions/mod.rs",
    "crates/lapis-app-core/src/services/workflows/storage.rs",
    "crates/lapis-app-core/src/services/workflows/tests/fake_operations.rs",
    "crates/lapis-app-core/src/services/workflows/tests/mod.rs",
    "crates/lapis-app-core/src/services/workflows/tests/plugin_actions.rs",
    "crates/lapis-app-core/src/services/workflows/tests/plugin_payloads.rs",
    "crates/lapis-app-protocol/bindings/protocol.ts",
    "crates/lapis-app-protocol/bindings/schema.json",
    "crates/lapis-app-protocol/src/bin/workflows/mod.rs",
    "crates/lapis-app-protocol/src/workflows.rs",
    "crates/lapis-app-protocol/tests/workflows.rs",
    "crates/lapis-server/src/host/mod.rs",
    "crates/lapis-server/tests/workflows_http.rs",
    "crates/lapis-workflow-core/src/definition/fingerprint.rs",
    "crates/lapis-workflow-core/src/definition/mod.rs",
    "crates/lapis-workflow-core/src/definition/plugin_check.rs",
    "crates/lapis-workflow-core/src/engine.rs",
    "crates/lapis-workflow-core/src/executor/mod.rs",
    "crates/lapis-workflow-core/src/expr/eval.rs",
    "crates/lapis-workflow-core/src/expr/mod.rs",
    "crates/lapis-workflow-core/src/expr/parse.rs",
    "crates/lapis-workflow-core/src/plugin/action.rs",
    "crates/lapis-workflow-core/src/plugin/mod.rs",
    "crates/lapis-workflow-core/src/plugin/validate.rs",
    "crates/lapis-workflow-core/src/render.rs",
    "crates/lapis-workflow-core/tests/definition_plugin.rs",
    "crates/lapis-workflow-core/tests/engine_run.rs",
    "crates/lapis-workflow-core/tests/expr_eval.rs",
    "crates/lapis-workflow-core/tests/plugin_actions_registry.rs",
    "crates/lapis-workflow-core/tests/render_plugin_input.rs",
    "crates/lapis-workflow-core/tests/steps_scope.rs",
    "docs/openapi.json",
    "package.json",
    "pnpm-lock.yaml",
    "scripts/dependency-automation/reviewed-notes-015-transition.mjs",
    "scripts/dependency-automation/reviewed-notes-015-transition.test.mjs",
    "scripts/dependency-automation/workspace-intake.mjs",
    "scripts/fixtures/reviewed-notes-015-transition.json.gz",
    "spec-validator.config.mjs",
    "spec/records/2026-12-13-notes-0-15-adoption.md",
    "spec/src/SUMMARY.md",
    "spec/src/backlog/native-services.md",
    "spec/src/current/governance.md",
    "spec/src/current/governance/dependency-automation.md",
    "spec/src/current/governance/dependency-toolchain.md",
    "spec/src/current/mcp-apps.md",
    "spec/src/current/plugin-services.md",
    "spec/src/current/server.md",
    "spec/src/current/workflow-plugin-actions.md",
    "spec/src/current/workflows.md",
    "spec/src/verification/workflows.md",
    "stories/spec/current/workflow-plugin-actions.mdx",
  ],
};

// The one minor edge this review admits is API 0.13.0 to 0.15.0; the published 0.14.0 is not an
// intermediate edge. The four patch edges travel with it so the whole cohort is bound to one receipt.
const edge = (name, from, to) => ({
  path: "package.json",
  type: "dependencies",
  name,
  from,
  to,
  declaredFrom: `^${from}`,
  declaredTo: `^${to}`,
});
const edges = [
  edge("@lapis-notes/api", "0.13.0", "0.15.0"),
  edge("@lapis-notes/app-profile", "0.5.2", "0.5.4"),
  edge("@lapis-notes/file-explorer", "0.2.15", "0.2.17"),
  edge("@lapis-notes/language-service", "0.1.13", "0.1.15"),
  edge("@lapis-notes/workspace", "0.4.20", "0.4.22"),
];

const hash = (value) => createHash("sha256").update(value).digest("hex");

export function reviewedNotes015Transition(data) {
  if (
    !data.changedFiles.includes(
      "scripts/dependency-automation/reviewed-notes-015-transition.mjs",
    )
  )
    return null;
  const fail = () => {
    throw Error("Reviewed Notes 0.15 transition binding mismatch");
  };
  if (
    data.sourceSha !== receipt.sourceSha ||
    hash(data.policyBytes) !== receipt.policy ||
    hash(data.basePolicyBytes) !== receipt.policy ||
    !equal([...data.changedFiles].sort(), receipt.paths)
  )
    fail();
  for (const [field, values] of Object.entries({
    before: receipt.before,
    files: receipt.after,
    baseDocuments: receipt.baseDocuments,
    documents: receipt.documents,
  })) {
    if (!data[field]) fail();
    for (const [path, digest] of Object.entries(values))
      if (
        typeof data[field][path] !== "string" ||
        hash(data[field][path]) !== digest
      )
        fail();
  }
  return { paths: receipt.paths, edges };
}
