import { createHash } from "node:crypto";
import { isDeepStrictEqual as equal } from "node:util";

// Reviewed source, never loaded from a candidate manifest, actor or environment.
// The immutable receipt is populated after the complete candidate is assembled.
const receipt = {
  sourceSha: "43075116761f149a8e2dcc4a29291aee79bfdb1a",
  policy: "1961a4020150c1f7f5e8b9af89609cc6793514bcb9519a66965c3306e6e87596",
  before: {
    "pnpm-workspace.yaml":
      "bc64c4693f5c606e687b564e60700659ab0e32ca92d3a0a44c2c223e62f20458",
    "pnpm-lock.yaml":
      "0ef37a9489506dd4aa13df16d09af285bab0d7ab7bf1ac103693b33f22a37d18",
    "package.json":
      "cceece5cf9bc8056a60f2f23857b64f732dafa75f42178504f0aa309f4b251f6",
  },
  after: {
    "pnpm-workspace.yaml":
      "bc64c4693f5c606e687b564e60700659ab0e32ca92d3a0a44c2c223e62f20458",
    "pnpm-lock.yaml":
      "1c0943d8bd1b5ab990669193d8f3c56eef78f6351807ffcd47cbeee3eba5c238",
    "package.json":
      "845e03c3b559ae5e34931088bb66e7f1f299baaccca20975a134bf5550975494",
  },
  baseDocuments: {
    "spec/src/current/governance/dependency-automation.md":
      "f7fdfc71a46c78fe3cfa09c7c59a86b393c284881ff68269964e03f9dea38597",
    "spec/src/current/governance/dependency-toolchain.md":
      "d80dcd05ac059bc0f06eabb401df78bb4379b579d46ffc4bfd3304b5288e759f",
    "spec/src/current/governance.md":
      "ec19d9769dd1b1154a71a97f722005800581d4102316fb6d4a0e24b138941984",
  },
  documents: {
    "spec/src/current/governance/dependency-automation.md":
      "56a189223f2367254a0a7903af39265ebf4dd056fd8316a9045c9a6590d9ead9",
    "spec/src/current/governance/dependency-toolchain.md":
      "91fd42cde41330ca38b22052d13d00fc82e3580805eada9545ba067c81262006",
    "spec/src/current/governance.md":
      "d3f59016da6dbb6e92985b048328d586a5697e122600ca3b26f455545153347f",
  },
  paths: [
    "package.json",
    "pnpm-lock.yaml",
    "scripts/dependency-automation/reviewed-terminal-mux-transition.mjs",
    "scripts/dependency-automation/reviewed-terminal-mux-transition.test.mjs",
    "scripts/dependency-automation/workspace-intake.mjs",
    "scripts/fixtures/reviewed-terminal-mux-transition.json.gz",
    "spec/records/2026-12-10-terminal-mux-adoption.md",
    "spec/src/current/governance.md",
    "spec/src/current/governance/dependency-automation.md",
    "spec/src/current/governance/dependency-toolchain.md",
  ],
};

// The one minor edge this review admits: Terminal 0.4.0 adds the optional
// provider-neutral multiplexer contract, including session and window renames. Every other selected edge still has
// to be a compatible forward patch.
const edges = [
  {
    path: "package.json",
    type: "dependencies",
    name: "@lapis-notes/lapis-plugin-terminal",
    from: "0.1.1",
    to: "0.4.0",
    declaredFrom: "^0.1.1",
    declaredTo: "^0.4.0",
  },
];

const hash = (value) => createHash("sha256").update(value).digest("hex");

export function reviewedTerminalMuxTransition(data) {
  if (
    !data.changedFiles.includes(
      "scripts/dependency-automation/reviewed-terminal-mux-transition.mjs",
    )
  )
    return null;
  const fail = () => {
    throw Error("Reviewed Terminal multiplexer transition binding mismatch");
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
