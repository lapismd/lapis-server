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
        "../fixtures/reviewed-design-core-016-transition.json.gz",
        import.meta.url,
      ),
    ),
  ),
);
const fresh = () => structuredClone(fixture);

test("real Design Core 0.16 transition admits exact immutable source only", () => {
  const data = fresh();
  const saved = structuredClone(data);
  const facts = verifyIntake(data);
  const selected = facts.manifests["package.json"].dependencies;
  assert.equal(selected["@lapismd/design-core"].version, "0.16.0");
  assert.equal(selected["@lapis-notes/api"].version, "0.11.0");
  assert.equal(selected["@lapis-notes/app-profile"].version, "0.5.0");
  assert.deepEqual(data, saved);
});

test("ordinary canonical patch cannot admit the Design Core minor edges", () => {
  const data = fresh();
  data.changedFiles = data.changedFiles.filter(
    (path) => !path.endsWith("reviewed-design-core-016-transition.mjs"),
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
      lock.packages["@lapismd/design-core@0.16.0"].deprecated = "unreviewed";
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
    "unrelated manifest change",
    (data) => {
      const manifest = JSON.parse(data.files["package.json"]);
      manifest.dependencies.fflate = "^0.8.4";
      data.files["package.json"] = JSON.stringify(manifest, null, 2) + "\n";
    },
  ],
  [
    "unreviewed canonical prose",
    (data) => (data.documents[Object.keys(data.documents)[0]] += "unreviewed"),
  ],
])
  test(`Design Core 0.16 transition rejects ${name}`, () => {
    const data = fresh();
    mutate(data);
    assert.throws(() => verifyIntake(data));
  });
