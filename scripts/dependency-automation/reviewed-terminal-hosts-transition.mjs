import { createHash } from "node:crypto";
import { isDeepStrictEqual as equal } from "node:util";

// Reviewed source, never loaded from a candidate manifest, actor or environment.
// The immutable receipt is populated after the complete candidate is assembled.
const receipt = {
  sourceSha: "db456bf0de44665b6ace7ea5870bf183b5262267",
  policy: "1961a4020150c1f7f5e8b9af89609cc6793514bcb9519a66965c3306e6e87596",
  before: {
    "package.json":
      "845e03c3b559ae5e34931088bb66e7f1f299baaccca20975a134bf5550975494",
    "pnpm-lock.yaml":
      "1c0943d8bd1b5ab990669193d8f3c56eef78f6351807ffcd47cbeee3eba5c238",
    "pnpm-workspace.yaml":
      "bc64c4693f5c606e687b564e60700659ab0e32ca92d3a0a44c2c223e62f20458",
  },
  after: {
    "package.json":
      "306fa9e4064872aa7c13580ff4de35cbc3ded3434eca9d4c88b188f17bd3acd4",
    "pnpm-lock.yaml":
      "04f56ea348a05125c8a57d95cabf58844431a980491060ba029bf1860b325cb8",
    "pnpm-workspace.yaml":
      "bc64c4693f5c606e687b564e60700659ab0e32ca92d3a0a44c2c223e62f20458",
  },
  baseDocuments: {
    "spec/src/current/governance.md":
      "d77e905ddca91c02555392e450b9cd9c66027b0e96e274e4e8ee9add82c1300d",
    "spec/src/current/governance/dependency-automation.md":
      "56a189223f2367254a0a7903af39265ebf4dd056fd8316a9045c9a6590d9ead9",
    "spec/src/current/governance/dependency-toolchain.md":
      "2798143df10312afbd4d6411316341f026b94993588ee4b7692113fe125b5419",
  },
  documents: {
    "spec/src/current/governance.md":
      "38f35ba47f95b535b8dc7fefcda5e3cc72914c25645274009fbae328d076adfd",
    "spec/src/current/governance/dependency-automation.md":
      "a600cae44f0ad40eed066eecd3f948a77173fae6713048a48ac4aa552bcfa72e",
    "spec/src/current/governance/dependency-toolchain.md":
      "6a7c5a63fef960989318a4d96ad00b00d23334bb68439211c9adb7dce12f7f1b",
  },
  paths: [
    "package.json",
    "pnpm-lock.yaml",
    "scripts/dependency-automation/reviewed-terminal-hosts-transition.mjs",
    "scripts/dependency-automation/reviewed-terminal-hosts-transition.test.mjs",
    "scripts/dependency-automation/workspace-intake.mjs",
    "scripts/fixtures/reviewed-terminal-hosts-transition.json.gz",
    "spec/records/2026-12-11-terminal-hosts-adoption.md",
    "spec/src/current/governance.md",
    "spec/src/current/governance/dependency-automation.md",
    "spec/src/current/governance/dependency-toolchain.md",
  ],
};

// The one minor edge this review admits: Terminal 0.6.0 streams remote mux
// panes and adds the optional Rex hosts capability and settings. Every other
// selected edge still has to be a compatible forward patch.
const edges = [
  {
    path: "package.json",
    type: "dependencies",
    name: "@lapis-notes/lapis-plugin-terminal",
    from: "0.4.0",
    to: "0.6.0",
    declaredFrom: "^0.4.0",
    declaredTo: "^0.6.0",
  },
];

const hash = (value) => createHash("sha256").update(value).digest("hex");

export function reviewedTerminalHostsTransition(data) {
  if (
    !data.changedFiles.includes(
      "scripts/dependency-automation/reviewed-terminal-hosts-transition.mjs",
    )
  )
    return null;
  const fail = () => {
    throw Error("Reviewed Terminal hosts transition binding mismatch");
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
