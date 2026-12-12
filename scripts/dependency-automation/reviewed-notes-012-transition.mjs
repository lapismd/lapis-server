import { createHash } from "node:crypto";
import { isDeepStrictEqual as equal } from "node:util";

// Reviewed source, never loaded from a candidate manifest, actor or environment.
// The immutable receipt is populated after the complete candidate is assembled.
const receipt = {
  sourceSha: "f933dd0b23d3d8ff0097a44f68ffc21634a7e98b",
  policy: "1961a4020150c1f7f5e8b9af89609cc6793514bcb9519a66965c3306e6e87596",
  before: {
    "pnpm-workspace.yaml":
      "f44dd022a04ce408d3102d431c8aa0de25234a73ceaca8880851a6b7663e2769",
    "pnpm-lock.yaml":
      "6f8143c6c767db538e7ae1e978a8dca2d7f7504dcf471f642444c5b10d909eff",
    "package.json":
      "b5b4fbd33f09d1103234b83e2115050bc85940a5aca85758c8eb1d6a7a228a2b",
  },
  after: {
    "pnpm-workspace.yaml":
      "f44dd022a04ce408d3102d431c8aa0de25234a73ceaca8880851a6b7663e2769",
    "pnpm-lock.yaml":
      "c42cdf40208694bf65ee8e33dd7bff36496d2ee6a8fcca7fae34698225b5bf31",
    "package.json":
      "6974b06948f907051291cdcd37fe32adaada0cf9a950fb78ddbf8dabe1223391",
  },
  baseDocuments: {
    "spec/src/current/governance/dependency-automation.md":
      "ba93b6c597cbe01c6c8b2a9a56ffcd8f4fcfc69e0234830038f9a0877f469da1",
    "spec/src/current/governance/dependency-toolchain.md":
      "d44e951c83622c14cd1ddb9daf7f1d0a1591ec9cc19adf6c40538abef7ef26ff",
    "spec/src/current/governance.md":
      "d619ef41bb23fedc256dee512a96cfff3fa30069228d21c4a46eb62727488fd5",
  },
  documents: {
    "spec/src/current/governance/dependency-automation.md":
      "0066383f4a1265fe8fd81fada800de64f95661d19276cd2d66937072c8bdb429",
    "spec/src/current/governance/dependency-toolchain.md":
      "abe5175c93fc5bb48b21d75f05921d6a77465aae4eca69bb5e93577494a41b44",
    "spec/src/current/governance.md":
      "9769bbe4b6450deb32e725a30ed5c2b352864cefddb16e1a435d5d1f71e3bab6",
  },
  paths: [
    ".changeset/workflow-app-wiring.md",
    "Cargo.lock",
    "crates/lapis-app-core/Cargo.toml",
    "crates/lapis-app-core/src/database/actor.rs",
    "crates/lapis-app-core/src/database/authority/tests.rs",
    "crates/lapis-app-core/src/database/indexed/schema.sql",
    "crates/lapis-app-core/src/database/mod.rs",
    "crates/lapis-app-core/src/database/readonly/guard.rs",
    "crates/lapis-app-core/src/database/readonly/mod.rs",
    "crates/lapis-app-core/src/database/readonly/run.rs",
    "crates/lapis-app-core/src/database/readonly/walk.rs",
    "crates/lapis-app-core/src/database/store.rs",
    "crates/lapis-app-core/src/services/database.rs",
    "crates/lapis-app-core/src/services/runtime.rs",
    "crates/lapis-app-core/src/services/workflows/active.rs",
    "crates/lapis-app-core/src/services/workflows/approvals.rs",
    "crates/lapis-app-core/src/services/workflows/core.rs",
    "crates/lapis-app-core/src/services/workflows/criteria.rs",
    "crates/lapis-app-core/src/services/workflows/dispatch/classify.rs",
    "crates/lapis-app-core/src/services/workflows/dispatch/fire.rs",
    "crates/lapis-app-core/src/services/workflows/dispatch/matcher.rs",
    "crates/lapis-app-core/src/services/workflows/dispatch/mod.rs",
    "crates/lapis-app-core/src/services/workflows/dispatch/payload.rs",
    "crates/lapis-app-core/src/services/workflows/dispatch/pending.rs",
    "crates/lapis-app-core/src/services/workflows/dispatch/snapshot.rs",
    "crates/lapis-app-core/src/services/workflows/executors.rs",
    "crates/lapis-app-core/src/services/workflows/mod.rs",
    "crates/lapis-app-core/src/services/workflows/note_writer.rs",
    "crates/lapis-app-core/src/services/workflows/owner.rs",
    "crates/lapis-app-core/src/services/workflows/preview.rs",
    "crates/lapis-app-core/src/services/workflows/query_trigger.rs",
    "crates/lapis-app-core/src/services/workflows/scheduler.rs",
    "crates/lapis-app-core/src/services/workflows/state.rs",
    "crates/lapis-app-core/src/services/workflows/storage.rs",
    "crates/lapis-app-core/src/services/workflows/tests/dispatch.rs",
    "crates/lapis-app-core/src/services/workflows/tests/e2e.rs",
    "crates/lapis-app-core/src/services/workflows/tests/mod.rs",
    "crates/lapis-app-core/src/services/workflows/tests/own_write.rs",
    "crates/lapis-app-core/src/services/workflows/tests/preview.rs",
    "crates/lapis-app-core/src/services/workflows/tests/query.rs",
    "crates/lapis-app-core/src/services/workflows/tests/schedule.rs",
    "crates/lapis-app-core/tests/database_readonly.rs",
    "crates/lapis-app-protocol/bindings/protocol.ts",
    "crates/lapis-app-protocol/bindings/schema.json",
    "crates/lapis-app-protocol/src/bin/workflows/mod.rs",
    "crates/lapis-app-protocol/src/workflows.rs",
    "crates/lapis-app-protocol/tests/workflows.rs",
    "crates/lapis-server/src/host/workflows.rs",
    "crates/lapis-workflow-core/Cargo.toml",
    "crates/lapis-workflow-core/src/criteria/column.rs",
    "crates/lapis-workflow-core/src/criteria/compile.rs",
    "crates/lapis-workflow-core/src/criteria/mod.rs",
    "crates/lapis-workflow-core/src/criteria/value.rs",
    "crates/lapis-workflow-core/src/definition/validate.rs",
    "crates/lapis-workflow-core/src/lib.rs",
    "crates/lapis-workflow-core/src/schedule/cron.rs",
    "crates/lapis-workflow-core/src/schedule/mod.rs",
    "crates/lapis-workflow-core/src/schedule/next.rs",
    "crates/lapis-workflow-core/tests/criteria.rs",
    "crates/lapis-workflow-core/tests/schedule.rs",
    "docs/openapi.json",
    "package.json",
    "pnpm-lock.yaml",
    "scripts/dependency-automation/reviewed-notes-012-transition.mjs",
    "scripts/dependency-automation/reviewed-notes-012-transition.test.mjs",
    "scripts/dependency-automation/workspace-intake.mjs",
    "scripts/fixtures/reviewed-notes-012-transition.json.gz",
    "spec/records/2026-12-12-notes-0-12-adoption.md",
    "spec/src/backlog/native-services.md",
    "spec/src/current/governance.md",
    "spec/src/current/governance/dependency-automation.md",
    "spec/src/current/governance/dependency-toolchain.md",
    "spec/src/current/workflows.md",
    "spec/src/verification/workflows.md",
  ],
};

// The one minor edge this review admits is API 0.11.0 to 0.12.0. The four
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
  edge("@lapis-notes/api", "0.11.0", "0.12.0"),
  edge("@lapis-notes/app-profile", "0.5.0", "0.5.1"),
  edge("@lapis-notes/file-explorer", "0.2.13", "0.2.14"),
  edge("@lapis-notes/language-service", "0.1.11", "0.1.12"),
  edge("@lapis-notes/workspace", "0.4.18", "0.4.19"),
];

const hash = (value) => createHash("sha256").update(value).digest("hex");

export function reviewedNotes012Transition(data) {
  if (
    !data.changedFiles.includes(
      "scripts/dependency-automation/reviewed-notes-012-transition.mjs",
    )
  )
    return null;
  const fail = () => {
    throw Error("Reviewed Notes 0.12 transition binding mismatch");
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
