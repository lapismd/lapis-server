import { createHash } from "node:crypto";
import { isDeepStrictEqual as equal } from "node:util";

// Reviewed source, never loaded from a candidate manifest, actor or environment.
// The immutable receipt is populated after the complete candidate is assembled.
const receipt = {
  sourceSha: "59ab9132d42f43fa33a504b494b86c8270076edd",
  policy: "1961a4020150c1f7f5e8b9af89609cc6793514bcb9519a66965c3306e6e87596",
  before: {
    "package.json":
      "7cf51ea1168290c581d58f738017d05f3ec8465c5eb2831d167c92dd65dbad01",
    "pnpm-workspace.yaml":
      "bc64c4693f5c606e687b564e60700659ab0e32ca92d3a0a44c2c223e62f20458",
    "pnpm-lock.yaml":
      "fa3ddc5e8f229826fea7c2caa50a3be6274877f0cf9f9aacb37e44f0bd84d67d",
  },
  after: {
    "package.json":
      "7139a8e28b0e6787a882672b75d0b85e5bac667de9d256a5eb7ba54ca38b1cb7",
    "pnpm-workspace.yaml":
      "bc64c4693f5c606e687b564e60700659ab0e32ca92d3a0a44c2c223e62f20458",
    "pnpm-lock.yaml":
      "0ef37a9489506dd4aa13df16d09af285bab0d7ab7bf1ac103693b33f22a37d18",
  },
  baseDocuments: {
    "spec/src/current/governance/dependency-automation.md":
      "d06675d9c1f6304ba85efc9245c3bd17ef9b99d5dd3c1983131c09e52571a7fd",
    "spec/src/current/governance/dependency-toolchain.md":
      "2d8624808d5fe5764e87901c0e2e0bd98a28105f80c06751f3c3de9aff0ad65a",
  },
  documents: {
    "spec/src/current/governance/dependency-automation.md":
      "f7fdfc71a46c78fe3cfa09c7c59a86b393c284881ff68269964e03f9dea38597",
    "spec/src/current/governance/dependency-toolchain.md":
      "d80dcd05ac059bc0f06eabb401df78bb4379b579d46ffc4bfd3304b5288e759f",
  },
  paths: [
    ".changeset/hosted-native-workflows.md",
    "package.json",
    "pnpm-lock.yaml",
    "scripts/dependency-automation/reviewed-workflows-host-transition.mjs",
    "scripts/dependency-automation/reviewed-workflows-host-transition.test.mjs",
    "scripts/dependency-automation/workspace-intake.mjs",
    "scripts/fixtures/reviewed-workflows-host-transition.json.gz",
    "spec/records/2026-12-07-workflows-host-adoption.md",
    "spec/src/current/governance.md",
    "spec/src/current/governance/dependency-automation.md",
    "spec/src/current/governance/dependency-toolchain.md",
    "web/e2e/rust-server-background-jobs.spec.ts",
    "web/src/ServerVaultHost.svelte",
    "web/src/hosted/backend.ts",
    "web/src/hosted/rust/backend.ts",
    "web/src/hosted/rust/native-workflows.test.ts",
    "web/src/hosted/rust/vault-client.ts",
    "web/src/main.ts",
  ],
};

// The minor edges this review admits. Every other selected edge still has to be
// a compatible forward patch.
const edges = [
  ["@lapis-notes/api", "0.6.22", "0.10.0"],
  ["@lapis-notes/app-profile", "0.3.4", "0.4.0"],
  ["@lapismd/design-core", "0.13.9", "0.14.0"],
].map(([name, from, to]) => ({
  path: "package.json",
  type: "dependencies",
  name,
  from,
  to,
  declaredFrom: `^${from}`,
  declaredTo: `^${to}`,
}));

const hash = (value) => createHash("sha256").update(value).digest("hex");

export function reviewedWorkflowsHostTransition(data) {
  if (
    !data.changedFiles.includes(
      "scripts/dependency-automation/reviewed-workflows-host-transition.mjs",
    )
  )
    return null;
  const fail = () => {
    throw Error("Reviewed workflows host transition binding mismatch");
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
  return { paths: receipt.paths, notesCohortTransition: true, edges };
}
