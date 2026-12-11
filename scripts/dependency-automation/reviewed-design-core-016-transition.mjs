import { createHash } from "node:crypto";
import { isDeepStrictEqual as equal } from "node:util";

// Reviewed source, never loaded from a candidate manifest, actor or environment.
// The immutable receipt is populated after the complete candidate is assembled.
const receipt = {
  sourceSha: "e926dbc48c777f467a4a03dcd91f90f79f19c30d",
  policy: "1961a4020150c1f7f5e8b9af89609cc6793514bcb9519a66965c3306e6e87596",
  before: {
    "pnpm-workspace.yaml":
      "bc64c4693f5c606e687b564e60700659ab0e32ca92d3a0a44c2c223e62f20458",
    "pnpm-lock.yaml":
      "9834c8974d8cca98e6e05976f5188f4fbea332f2d4adc20ebeb838f9f5e470ec",
    "package.json":
      "ac0eae399d4dbfd51965072b1a5fa4bf216ae7202bf0e7f1fa80aacaacc28c93",
  },
  after: {
    "pnpm-workspace.yaml":
      "bc64c4693f5c606e687b564e60700659ab0e32ca92d3a0a44c2c223e62f20458",
    "pnpm-lock.yaml":
      "c6d9d171983ac0f48be68527a95af87da17178d470a55e785ce01bc6cc273e92",
    "package.json":
      "83b87e1d15dfe9cbcab541898d308971e0183fe225f3418f859ed4aba826201b",
  },
  baseDocuments: {
    "spec/src/current/governance/dependency-automation.md":
      "a600cae44f0ad40eed066eecd3f948a77173fae6713048a48ac4aa552bcfa72e",
    "spec/src/current/governance/dependency-toolchain.md":
      "6a7c5a63fef960989318a4d96ad00b00d23334bb68439211c9adb7dce12f7f1b",
    "spec/src/current/governance.md":
      "38f35ba47f95b535b8dc7fefcda5e3cc72914c25645274009fbae328d076adfd",
  },
  documents: {
    "spec/src/current/governance/dependency-automation.md":
      "27e62bb37df18e5b3cf180226abf09a67104fba2be041d94087e8387fcd2ead0",
    "spec/src/current/governance/dependency-toolchain.md":
      "66d0d611209875aa80277dc2252a63a339c3c5974ea9268571572ae527f384ef",
    "spec/src/current/governance.md":
      "c0ffa1298ad186bfe0a31a7ef07315932f90ef5d2d81b1f0eed6b17c50961c51",
  },
  paths: [
    "package.json",
    "pnpm-lock.yaml",
    "scripts/dependency-automation/reviewed-design-core-016-transition.mjs",
    "scripts/dependency-automation/reviewed-design-core-016-transition.test.mjs",
    "scripts/dependency-automation/workspace-intake.mjs",
    "scripts/fixtures/reviewed-design-core-016-transition.json.gz",
    "spec/records/2026-12-11-design-core-016-adoption.md",
    "spec/src/current/governance.md",
    "spec/src/current/governance/dependency-automation.md",
    "spec/src/current/governance/dependency-toolchain.md",
    "web/e2e/rust-tasks-fixture.ts",
  ],
};

// The three minor edges this review admits: Design Core 0.16.0 and the Notes
// API 0.11.0 and App Profile 0.5.0 released against it. Every other selected
// edge still has to be a compatible forward patch. The lockfile's first-party
// metadata moves with the cohort, which the exact receipt binds.
const edges = [
  {
    path: "package.json",
    type: "dependencies",
    name: "@lapis-notes/api",
    from: "0.10.0",
    to: "0.11.0",
    declaredFrom: "^0.10.0",
    declaredTo: "^0.11.0",
  },
  {
    path: "package.json",
    type: "dependencies",
    name: "@lapis-notes/app-profile",
    from: "0.4.0",
    to: "0.5.0",
    declaredFrom: "^0.4.0",
    declaredTo: "^0.5.0",
  },
  {
    path: "package.json",
    type: "dependencies",
    name: "@lapismd/design-core",
    from: "0.14.0",
    to: "0.16.0",
    declaredFrom: "^0.14.0",
    declaredTo: "^0.16.0",
  },
];

const hash = (value) => createHash("sha256").update(value).digest("hex");

export function reviewedDesignCore016Transition(data) {
  if (
    !data.changedFiles.includes(
      "scripts/dependency-automation/reviewed-design-core-016-transition.mjs",
    )
  )
    return null;
  const fail = () => {
    throw Error("Reviewed Design Core 0.16 transition binding mismatch");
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
