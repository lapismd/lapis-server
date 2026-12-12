import { createHash } from "node:crypto";
import { isDeepStrictEqual as equal } from "node:util";

// Reviewed source, never loaded from a candidate manifest, actor or environment.
// The immutable receipt is populated after the complete candidate is assembled.
const receipt = {
  sourceSha: "3a011bb61d014d628cf8bdf105c9984b478cfb7a",
  policy: "1961a4020150c1f7f5e8b9af89609cc6793514bcb9519a66965c3306e6e87596",
  before: {
    "pnpm-workspace.yaml":
      "f44dd022a04ce408d3102d431c8aa0de25234a73ceaca8880851a6b7663e2769",
    "pnpm-lock.yaml":
      "6446b367e199e0f3c981f0fe02d50cc35a90043c2ed719c667c0eac27205800d",
    "package.json":
      "8988bab05b1d32c3536ac0686654b022c85fc3b97e50987fc28671ea9cc64b54",
  },
  after: {
    "pnpm-workspace.yaml":
      "f44dd022a04ce408d3102d431c8aa0de25234a73ceaca8880851a6b7663e2769",
    "pnpm-lock.yaml":
      "6f8143c6c767db538e7ae1e978a8dca2d7f7504dcf471f642444c5b10d909eff",
    "package.json":
      "3d0ecb68190f0966a7cba287019687e14ad3d874afa91399b627f5fefb63b681",
  },
  baseDocuments: {
    "spec/src/current/governance/dependency-automation.md":
      "cf5337dd59ce113fe7a770c7e14dcc95c42e8ab50b709786cc04a28c3e8a8c49",
    "spec/src/current/governance/dependency-toolchain.md":
      "4166383b2b0f4b0bfddbac56347c6bb4db50648cb7d5284ec24fed162b793c29",
    "spec/src/current/governance.md":
      "e9cd48130f11be2edeff667af00d3c3628a001140914791602fb50608ac5dc05",
  },
  documents: {
    "spec/src/current/governance/dependency-automation.md":
      "ba93b6c597cbe01c6c8b2a9a56ffcd8f4fcfc69e0234830038f9a0877f469da1",
    "spec/src/current/governance/dependency-toolchain.md":
      "d44e951c83622c14cd1ddb9daf7f1d0a1591ec9cc19adf6c40538abef7ef26ff",
    "spec/src/current/governance.md":
      "2e60d650e291a21777e489cabf90a134ea12251c1cb13655fce6a4286d05a30a",
  },
  paths: [
    "package.json",
    "pnpm-lock.yaml",
    "scripts/dependency-automation/reviewed-terminal-programs-transition.mjs",
    "scripts/dependency-automation/reviewed-terminal-programs-transition.test.mjs",
    "scripts/dependency-automation/workspace-intake.mjs",
    "scripts/fixtures/reviewed-terminal-programs-transition.json.gz",
    "spec/records/2026-12-12-terminal-programs-adoption.md",
    "spec/src/current/governance.md",
    "spec/src/current/governance/dependency-automation.md",
    "spec/src/current/governance/dependency-toolchain.md",
  ],
};

// The one minor edge this review admits: Terminal 0.7.0 shows each Rex
// terminal's application icon and optional OSC 7501 program status. Every
// other selected edge still has to be a compatible forward patch.
const edges = [
  {
    path: "package.json",
    type: "dependencies",
    name: "@lapis-notes/lapis-plugin-terminal",
    from: "0.6.2",
    to: "0.7.0",
    declaredFrom: "^0.6.2",
    declaredTo: "^0.7.0",
  },
];

const hash = (value) => createHash("sha256").update(value).digest("hex");

export function reviewedTerminalProgramsTransition(data) {
  if (
    !data.changedFiles.includes(
      "scripts/dependency-automation/reviewed-terminal-programs-transition.mjs",
    )
  )
    return null;
  const fail = () => {
    throw Error("Reviewed Terminal programs transition binding mismatch");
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
