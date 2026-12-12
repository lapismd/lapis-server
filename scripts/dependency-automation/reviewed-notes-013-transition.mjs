import { createHash } from "node:crypto";
import { isDeepStrictEqual as equal } from "node:util";

// Reviewed source, never loaded from a candidate manifest, actor or environment.
// The immutable receipt is populated after the complete candidate is assembled.
const receipt = {
  sourceSha: "2329b0bf6e50372817e58b6953fbcc2b42e31b1c",
  policy: "1961a4020150c1f7f5e8b9af89609cc6793514bcb9519a66965c3306e6e87596",
  before: {
    "pnpm-workspace.yaml":
      "f44dd022a04ce408d3102d431c8aa0de25234a73ceaca8880851a6b7663e2769",
    "pnpm-lock.yaml":
      "c42cdf40208694bf65ee8e33dd7bff36496d2ee6a8fcca7fae34698225b5bf31",
    "package.json":
      "5d3b1e00361adf95edb762d928dad5d51db3bf220d412d36333850649a9fdfe4",
  },
  after: {
    "pnpm-workspace.yaml":
      "f44dd022a04ce408d3102d431c8aa0de25234a73ceaca8880851a6b7663e2769",
    "pnpm-lock.yaml":
      "b9691d6d0192baa9b631542b5f35a3f64393c8247e259b92f2fb8ce4eebceed7",
    "package.json":
      "766b11b6a0361a2fdf426d7933e799821b4babdf06395b5ce1b70d6b94ac1990",
  },
  baseDocuments: {
    "spec/src/current/governance/dependency-automation.md":
      "0066383f4a1265fe8fd81fada800de64f95661d19276cd2d66937072c8bdb429",
    "spec/src/current/governance/dependency-toolchain.md":
      "abe5175c93fc5bb48b21d75f05921d6a77465aae4eca69bb5e93577494a41b44",
    "spec/src/current/governance.md":
      "9e09b46cd0e9f3054a3c2c3b99f158112af0a672d6df10fdf12dae9e0960493a",
  },
  documents: {
    "spec/src/current/governance/dependency-automation.md":
      "e75e62769bc19abbb971adb6510f6d12ca0017b40f9fc6ef7e3caf64e0f902eb",
    "spec/src/current/governance/dependency-toolchain.md":
      "de2c96a65d4671749057113725f2cccf4c64b7b1d1a4589c203d343032437d26",
    "spec/src/current/governance.md":
      "87c55b4aaa944cd5a26d8bec26f3e3b1f7ddda9142a37560b2c05557822ef0da",
  },
  paths: [
    ".changeset/plugin-workflow-triggers.md",
    "Cargo.lock",
    "crates/lapis-app-core/src/services/workflows/active.rs",
    "crates/lapis-app-core/src/services/workflows/core.rs",
    "crates/lapis-app-core/src/services/workflows/definitions.rs",
    "crates/lapis-app-core/src/services/workflows/mapping.rs",
    "crates/lapis-app-core/src/services/workflows/mod.rs",
    "crates/lapis-app-core/src/services/workflows/owner.rs",
    "crates/lapis-app-core/src/services/workflows/plugin_triggers/declared.rs",
    "crates/lapis-app-core/src/services/workflows/plugin_triggers/fire.rs",
    "crates/lapis-app-core/src/services/workflows/plugin_triggers/mod.rs",
    "crates/lapis-app-core/src/services/workflows/plugin_triggers/observer.rs",
    "crates/lapis-app-core/src/services/workflows/plugin_triggers/scan.rs",
    "crates/lapis-app-core/src/services/workflows/plugin_triggers/walk.rs",
    "crates/lapis-app-core/src/services/workflows/storage.rs",
    "crates/lapis-app-core/src/services/workflows/tests/mod.rs",
    "crates/lapis-app-core/src/services/workflows/tests/plugin_payloads.rs",
    "crates/lapis-app-core/src/services/workflows/tests/plugin_triggers.rs",
    "crates/lapis-app-protocol/bindings/protocol.ts",
    "crates/lapis-app-protocol/bindings/schema.json",
    "crates/lapis-app-protocol/src/bin/workflows/mod.rs",
    "crates/lapis-app-protocol/src/workflows.rs",
    "crates/lapis-app-protocol/tests/workflows.rs",
    "crates/lapis-workflow-core/Cargo.toml",
    "crates/lapis-workflow-core/src/definition/fingerprint.rs",
    "crates/lapis-workflow-core/src/definition/mod.rs",
    "crates/lapis-workflow-core/src/definition/plugin_check.rs",
    "crates/lapis-workflow-core/src/definition/trigger.rs",
    "crates/lapis-workflow-core/src/definition/uses.rs",
    "crates/lapis-workflow-core/src/definition/validate.rs",
    "crates/lapis-workflow-core/src/lib.rs",
    "crates/lapis-workflow-core/src/plugin/diff.rs",
    "crates/lapis-workflow-core/src/plugin/glob.rs",
    "crates/lapis-workflow-core/src/plugin/mod.rs",
    "crates/lapis-workflow-core/src/plugin/payload.rs",
    "crates/lapis-workflow-core/src/plugin/registry.rs",
    "crates/lapis-workflow-core/src/plugin/validate.rs",
    "crates/lapis-workflow-core/tests/definition_plugin.rs",
    "crates/lapis-workflow-core/tests/plugin_declarations.rs",
    "crates/lapis-workflow-core/tests/plugin_rules.rs",
    "docs/openapi.json",
    "package.json",
    "pnpm-lock.yaml",
    "scripts/dependency-automation/reviewed-notes-013-transition.mjs",
    "scripts/dependency-automation/reviewed-notes-013-transition.test.mjs",
    "scripts/dependency-automation/workspace-intake.mjs",
    "scripts/fixtures/reviewed-notes-013-transition.json.gz",
    "spec/records/2026-12-12-notes-0-13-adoption.md",
    "spec/src/backlog/native-services.md",
    "spec/src/current/governance.md",
    "spec/src/current/governance/dependency-automation.md",
    "spec/src/current/governance/dependency-toolchain.md",
    "spec/src/current/plugin-services.md",
    "spec/src/current/server.md",
    "spec/src/current/workflows.md",
    "spec/src/verification/workflows.md",
  ],
};

// The one minor edge this review admits is API 0.12.0 to 0.13.0. The four
// patch edges travel with it so the whole cohort is bound to one receipt.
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
  edge("@lapis-notes/api", "0.12.0", "0.13.0"),
  edge("@lapis-notes/app-profile", "0.5.1", "0.5.2"),
  edge("@lapis-notes/file-explorer", "0.2.14", "0.2.15"),
  edge("@lapis-notes/language-service", "0.1.12", "0.1.13"),
  edge("@lapis-notes/workspace", "0.4.19", "0.4.20"),
];

const hash = (value) => createHash("sha256").update(value).digest("hex");

export function reviewedNotes013Transition(data) {
  if (
    !data.changedFiles.includes(
      "scripts/dependency-automation/reviewed-notes-013-transition.mjs",
    )
  )
    return null;
  const fail = () => {
    throw Error("Reviewed Notes 0.13 transition binding mismatch");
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
