import { createHash } from "node:crypto";
const hash = (value) => createHash("sha256").update(value).digest("hex");
const fail = (reason) => {
  throw Error("Dependency intake: " + reason);
};

export function intakeContractSlot(policy) {
  return `<!-- dependency-intake:${policy.slot}:start -->\n\nDependency versions and integrity are verified from manifests and lockfiles.\nRoutine version updates do not require changes to this specification contract.\n\n<!-- dependency-intake:${policy.slot}:end -->`;
}
export function intakeSlot(policy, facts) {
  const rows = [];
  for (const [path, groups] of Object.entries(facts.manifests))
    for (const [type, entries] of Object.entries(groups))
      for (const [name, fact] of Object.entries(entries))
        rows.push(
          `| \`${path}\` (${type}) | \`${name}\` | \`${fact.range.replaceAll("|", "\\|")}\` | ${fact.version ? `\`${fact.version}\`` : "Peer support"} |`,
        );
  return [
    `<!-- dependency-intake:${policy.slot}:start -->`,
    "",
    "Current registry dependency coordinates; qualification remains separate.",
    "",
    "<!-- prettier-ignore -->",
    "| Manifest | Dependency | Range | Locked version |",
    "| --- | --- | --- | --- |",
    ...rows,
    "",
    `Manifest, peer and integrity facts SHA256: \`${hash(JSON.stringify(facts))}\`.`,
    "",
    `<!-- dependency-intake:${policy.slot}:end -->`,
  ].join("\n");
}
export function slot(text, policy) {
  const start = `<!-- dependency-intake:${policy.slot}:start -->`,
    end = `<!-- dependency-intake:${policy.slot}:end -->`;
  if (
    typeof text !== "string" ||
    text.split(start).length !== 2 ||
    text.split(end).length !== 2 ||
    text.indexOf(end) < text.indexOf(start)
  )
    fail("missing or ambiguous managed source slot");
  const a = text.indexOf(start),
    b = text.indexOf(end) + end.length;
  return {
    managed: text.slice(a, b),
    outside: text.slice(0, a) + text.slice(b),
  };
}
