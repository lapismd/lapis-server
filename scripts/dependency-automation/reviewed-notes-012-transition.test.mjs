import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { gunzipSync } from "node:zlib";
import YAML from "yaml";
import { verifyIntake } from "./workspace-intake.mjs";

const fixture = JSON.parse(
  gunzipSync(
    readFileSync(
      new URL(
        "../fixtures/reviewed-notes-012-transition.json.gz",
        import.meta.url,
      ),
    ),
  ),
);
const fresh = () => structuredClone(fixture);

test("real Notes 0.12 transition admits exact immutable source only", () => {
  const data = fresh();
  const saved = structuredClone(data);
  const facts = verifyIntake(data);
  const selected = facts.manifests["package.json"].dependencies;
  for (const [name, version] of Object.entries({
    "@lapis-notes/api": "0.12.0",
    "@lapis-notes/app-profile": "0.5.1",
    "@lapis-notes/file-explorer": "0.2.14",
    "@lapis-notes/language-service": "0.1.12",
    "@lapis-notes/workspace": "0.4.19",
  }))
    assert.equal(selected[name].version, version);
  assert.deepEqual(data, saved);
});

test("ordinary canonical patch cannot admit the API minor edge", () => {
  const data = fresh();
  data.changedFiles = data.changedFiles.filter(
    (path) => !path.endsWith("reviewed-notes-012-transition.mjs"),
  );
  assert.throws(() => verifyIntake(data));
});

for (const [name, mutate] of [
  ["wrong parent", (data) => (data.sourceSha = "f".repeat(40))],
  ["wrong package", (data) => (data.files["package.json"] += "\n")],
  ["wrong lock", (data) => (data.files["pnpm-lock.yaml"] += "\n")],
  ["extra path", (data) => data.changedFiles.push("Cargo.toml")],
  [
    "extra selected metadata",
    (data) => {
      const lock = YAML.parse(data.files["pnpm-lock.yaml"]);
      lock.packages["@lapis-notes/api@0.12.0"].deprecated = "unreviewed";
      data.files["pnpm-lock.yaml"] = YAML.stringify(lock);
    },
  ],
  [
    "unreviewed minor edge",
    (data) => {
      const manifest = JSON.parse(data.files["package.json"]);
      manifest.dependencies["@lapis-notes/ui"] = "^0.3.0";
      data.files["package.json"] = JSON.stringify(manifest, null, 2) + "\n";
    },
  ],
  [
    "unreviewed canonical prose",
    (data) => (data.documents[Object.keys(data.documents)[0]] += "unreviewed"),
  ],
])
  test(`Notes 0.12 transition rejects ${name}`, () => {
    const data = fresh();
    mutate(data);
    assert.throws(() => verifyIntake(data));
  });
