import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { gunzipSync } from "node:zlib";
import { intakeFacts, intakeSlot, verifyIntake } from "./workspace-intake.mjs";

const fixture = JSON.parse(
  gunzipSync(
    readFileSync(
      new URL("../fixtures/workspace-intake.json.gz", import.meta.url),
    ),
  ),
);
const parent = "spec/src/current/governance.md";
function current() {
  const data = structuredClone(fixture.core);
  const previousPolicy = JSON.parse(data.policyBytes);
  const policy = {
    ...previousPolicy,
    chapters: [...previousPolicy.chapters, parent],
  };
  data.policyBytes = JSON.stringify(policy);
  data.basePolicyBytes = data.policyBytes;
  data.baseDocuments[parent] =
    "# Governance\n\n" +
    intakeSlot(policy, intakeFacts(previousPolicy, data.before)) +
    "\n";
  data.documents[parent] =
    "# Governance\n\n" +
    intakeSlot(policy, intakeFacts(previousPolicy, data.files)) +
    "\n";
  data.changedFiles.push(parent);
  return data;
}

test("complete governance facts accompany a compatible registry intake", () => {
  const data = current();
  const saved = structuredClone(data);
  verifyIntake(data);
  assert.deepEqual(data, saved);
});

for (const [name, mutate] of [
  [
    "missing parent slot",
    (data) => {
      data.documents[parent] = "# Governance\n";
    },
  ],
  [
    "stale parent facts",
    (data) => {
      data.documents[parent] = data.baseDocuments[parent];
    },
  ],
  [
    "duplicate parent slot",
    (data) => {
      data.documents[parent] += data.documents[parent];
    },
  ],
  [
    "unreviewed parent prose",
    (data) => {
      data.documents[parent] += "Unreviewed policy change";
    },
  ],
  [
    "unregistered canonical chapter",
    (data) => {
      const policy = JSON.parse(data.policyBytes);
      policy.chapters.push("spec/src/current/foreign.md");
      data.policyBytes = JSON.stringify(policy);
    },
  ],
  [
    "downgrade to legacy policy during intake",
    (data) => {
      const policy = JSON.parse(data.policyBytes);
      policy.chapters.pop();
      data.policyBytes = JSON.stringify(policy);
      delete data.documents[parent];
      data.changedFiles = data.changedFiles.filter((path) => path !== parent);
    },
  ],
])
  test(`governance intake rejects ${name}`, () =>
    assert.throws(() => verifyIntake(mutateData(mutate))));
function mutateData(mutate) {
  const data = current();
  mutate(data);
  return data;
}
