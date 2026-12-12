import { createHash } from "node:crypto";
import { isDeepStrictEqual as equal } from "node:util";

// Reviewed source, never loaded from a candidate manifest, actor or environment.
// The immutable receipt is populated after the complete candidate is assembled.
const receipt = {
  sourceSha: "5f03cec02751fdee51f9221f7dc96735e35abf35",
  policy: "1961a4020150c1f7f5e8b9af89609cc6793514bcb9519a66965c3306e6e87596",
  before: {
    "pnpm-workspace.yaml":
      "f44dd022a04ce408d3102d431c8aa0de25234a73ceaca8880851a6b7663e2769",
    "pnpm-lock.yaml":
      "b9691d6d0192baa9b631542b5f35a3f64393c8247e259b92f2fb8ce4eebceed7",
    "package.json":
      "32b6375b9967aa05436dc42a9ee2b055e2ac57b971da2e694b0dffb26f26c053",
  },
  after: {
    "pnpm-workspace.yaml":
      "f44dd022a04ce408d3102d431c8aa0de25234a73ceaca8880851a6b7663e2769",
    "pnpm-lock.yaml":
      "896a1dd50b0f4603c087e27ed07b4b3d6226c9a0d5446175aa024ec6527be026",
    "package.json":
      "a7ba850f8baafbe69814af3dc3fc6d9c09e02c9a4cf48fa75eacf2cbadc5c701",
  },
  baseDocuments: {
    "spec/src/current/governance/dependency-automation.md":
      "e75e62769bc19abbb971adb6510f6d12ca0017b40f9fc6ef7e3caf64e0f902eb",
    "spec/src/current/governance/dependency-toolchain.md":
      "de2c96a65d4671749057113725f2cccf4c64b7b1d1a4589c203d343032437d26",
    "spec/src/current/governance.md":
      "20edfb59130c14a5081fc2b99797a3c7b030d82df3a8db4bfcf0cee2712a802a",
  },
  documents: {
    "spec/src/current/governance/dependency-automation.md":
      "7500cf4ca18922e4cdc756a5b0fea3ed3dc1cc165fdb6594713cc87733676c00",
    "spec/src/current/governance/dependency-toolchain.md":
      "c33ffecc987f046754338b369332ff33ddcf59624f6c1cbf55f17c94039ceb3e",
    "spec/src/current/governance.md":
      "6421a1779e6e93b17fed9aa030c4aec07b2939bcd3e207ff9a85c92284da27bf",
  },
  paths: [
    "package.json",
    "pnpm-lock.yaml",
    "scripts/dependency-automation/reviewed-terminal-workspace-transition.mjs",
    "scripts/dependency-automation/reviewed-terminal-workspace-transition.test.mjs",
    "scripts/dependency-automation/workspace-catalog.mjs",
    "scripts/dependency-automation/workspace-intake.mjs",
    "scripts/fixtures/reviewed-terminal-workspace-transition.json.gz",
    "spec/records/2026-12-12-terminal-workspace-adoption.md",
    "spec/src/current/governance.md",
    "spec/src/current/governance/dependency-automation.md",
    "spec/src/current/governance/dependency-toolchain.md",
    "spec/src/current/terminal-presentation.md",
    "stories/ServerTerminal.stories.ts",
    "web/src/hosted/rust/terminal-appearance.ts",
  ],
};

// Adopt the shared workspace and its supported host peers from the published Terminal package.
const edges = [
  {
    path: "package.json",
    type: "dependencies",
    name: "@lapis-notes/lapis-plugin-terminal",
    from: "0.7.0",
    to: "0.10.0",
    declaredFrom: "^0.7.0",
    declaredTo: "^0.10.0",
  },
];

const hash = (value) => createHash("sha256").update(value).digest("hex");

export function reviewedTerminalWorkspaceTransition(data) {
  if (
    !data.changedFiles.includes(
      "scripts/dependency-automation/reviewed-terminal-workspace-transition.mjs",
    )
  )
    return null;
  const fail = () => {
    throw Error("Reviewed Terminal workspace transition binding mismatch");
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
  return { paths: receipt.paths, edges, terminalWorkspaceTransition: true };
}
