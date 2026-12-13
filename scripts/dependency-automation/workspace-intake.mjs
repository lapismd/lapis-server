import { intakeContractSlot, intakeSlot, slot } from "./intake-slot.mjs";
export { intakeSlot } from "./intake-slot.mjs";
import { assertWorkspaceIntakePolicy } from "./workspace-intake-policy.mjs";
import { isDeepStrictEqual as equal } from "node:util";
import semver from "semver";
import { verifyWorkspaceNotes } from "./workspace-note.mjs";
import YAML from "yaml";
import {
  verifyCatalogTransition,
  verifyImmutablePackages,
} from "./workspace-catalog.mjs";

import { reviewedTasksTransition } from "./reviewed-tasks-transition.mjs";
import { reviewedTasksMcpAppTransition } from "./reviewed-tasks-mcp-app-transition.mjs";
import { reviewedNotesPeerTransition } from "./reviewed-notes-peer-transition.mjs";
import { reviewedNotesCohortTransition } from "./reviewed-notes-cohort-transition.mjs";
import { reviewedCredentialCohortTransition } from "./reviewed-credential-cohort-transition.mjs";
import { reviewedTerminalTransition } from "./reviewed-terminal-transition.mjs";
import { reviewedAppProfileTransition } from "./reviewed-app-profile-transition.mjs";
import { reviewedWorkflowsHostTransition } from "./reviewed-workflows-host-transition.mjs";
import { reviewedTerminalMuxTransition } from "./reviewed-terminal-mux-transition.mjs";
import { reviewedTerminalHostsTransition } from "./reviewed-terminal-hosts-transition.mjs";
import { reviewedTerminalProgramsTransition } from "./reviewed-terminal-programs-transition.mjs";
import { reviewedTerminalWorkspaceTransition } from "./reviewed-terminal-workspace-transition.mjs";
import { reviewedNotes012Transition } from "./reviewed-notes-012-transition.mjs";
import { reviewedNotes013Transition } from "./reviewed-notes-013-transition.mjs";
import { reviewedNotes015Transition } from "./reviewed-notes-015-transition.mjs";
import { reviewedDesignCore016Transition } from "./reviewed-design-core-016-transition.mjs";

import { reviewedBackgroundJobsTransition } from "./reviewed-background-jobs-transition.mjs";

const sections = [
  "dependencies",
  "optionalDependencies",
  "devDependencies",
  "peerDependencies",
];
const fail = (reason) => {
  throw Error(`Server dependency intake: ${reason}`);
};
export function intakeFacts(policy, files) {
  assertWorkspaceIntakePolicy(policy);
  const lock = YAML.parse(files["pnpm-lock.yaml"]),
    workspace = YAML.parse(files["pnpm-workspace.yaml"]);
  const facts = {
    schemaVersion: 2,
    repository: policy.repository,
    manifests: {},
  };
  for (const [path, entry] of Object.entries(lock.importers ?? {}))
    for (const type of sections)
      for (const name of policy.dependencies)
        if (
          entry[type]?.[name] &&
          !policy.manifests.includes(
            path === "." ? "package.json" : `${path}/package.json`,
          )
        )
          fail("undeclared selected importer");
  for (const path of [...policy.manifests].sort()) {
    const manifest = JSON.parse(files[path]),
      importer =
        path === "." || path === "package.json" ? "." : path.slice(0, -13),
      selected = {};
    if (manifest.name !== "@lapismd/lapis-server" || manifest.private !== true)
      fail("private Server owner identity changed");
    for (const type of sections)
      for (const name of [...policy.dependencies].sort()) {
        const declared = manifest[type]?.[name];
        if (declared === undefined) continue;
        const range = declared.startsWith("catalog:")
          ? declared.slice(8)
            ? workspace.catalogs?.[declared.slice(8)]?.[name]
            : workspace.catalog?.[name]
          : declared;
        if (
          !semver.validRange(range) ||
          /^(?:file:|link:|workspace:|https?:|git)/.test(range)
        )
          fail("non-registry selected dependency");
        let version = null,
          integrity = null;
        if (type !== "peerDependencies") {
          const entry = lock.importers?.[importer]?.[type]?.[name];
          version = entry?.version?.split("(")[0];
          integrity =
            lock.packages?.[`${name}@${version}`]?.resolution?.integrity;
          if (
            !semver.valid(version) ||
            semver.prerelease(version) ||
            !semver.satisfies(version, range) ||
            !/^sha512-[A-Za-z0-9+/]{86}==$/.test(integrity ?? "") ||
            !(
              entry.specifier === declared ||
              (declared.startsWith("catalog:") && entry.specifier === range)
            )
          )
            fail("selected range or registry integrity mismatch");
        }
        (selected[type] ??= {})[name] = { declared, range, version, integrity };
      }
    facts.manifests[path] = selected;
  }
  const sdk = "@lapismd/spec-validator";
  const sdkVersion =
    facts.manifests["package.json"].devDependencies?.[sdk]?.version;
  if (
    !/^0\.2\.\d+$/.test(sdkVersion ?? "") ||
    JSON.parse(files["package.json"]).devDependencies[sdk] !== sdkVersion ||
    workspace.overrides?.[sdk] !== sdkVersion ||
    lock.overrides?.[sdk] !== sdkVersion
  )
    fail("validator exact override or supported series mismatch");
  for (const name of policy.dependencies) {
    const versions = new Set(
      Object.values(facts.manifests).flatMap((m) =>
        Object.values(m).flatMap((g) =>
          g[name]?.version ? [g[name].version] : [],
        ),
      ),
    );
    if (versions.size !== 1)
      fail("selected dependency must have one registry identity");
  }
  return facts;
}
export function verifyIntake({
  policyBytes,
  files,
  documents,
  before,
  basePolicyBytes,
  baseDocuments,
  changedFiles = [],
  sourceSha,
}) {
  const policy = JSON.parse(policyBytes),
    facts = intakeFacts(policy, files);
  for (const path of policy.chapters)
    if (
      ![intakeSlot(policy, facts), intakeContractSlot(policy)].includes(
        slot(documents[path], policy).managed,
      )
    )
      fail("managed source facts differ from actual inputs");
  if (!before) return facts;
  const terminal = reviewedTerminalTransition({
    policyBytes,
    files,
    documents,
    before,
    basePolicyBytes,
    baseDocuments,
    changedFiles,
    sourceSha,
  });
  const basePolicy = JSON.parse(basePolicyBytes ?? policyBytes);
  const old = intakeFacts(terminal ? basePolicy : policy, before);
  for (const [path, groups] of Object.entries(old.manifests))
    for (const [type, entries] of Object.entries(groups))
      for (const [name, previous] of Object.entries(entries)) {
        const next = facts.manifests[path][type]?.[name];
        if (!next) fail("selected edge removed");
        if (
          previous.version === next.version &&
          previous.integrity !== next.integrity
        )
          fail("same-version registry integrity changed");
      }
  verifyImmutablePackages(policy, before, files, old, facts);
  if (equal(old, facts)) return facts;
  if (policyBytes !== basePolicyBytes && !terminal)
    fail("missing or changed source opt-in");
  const reviewed =
    terminal ??
    reviewedTerminalMuxTransition({
      sourceSha,
      policyBytes,
      basePolicyBytes,
      before,
      files,
      documents,
      baseDocuments,
      changedFiles,
    }) ??
    reviewedDesignCore016Transition({
      sourceSha,
      policyBytes,
      basePolicyBytes,
      before,
      files,
      documents,
      baseDocuments,
      changedFiles,
    }) ??
    reviewedTerminalHostsTransition({
      sourceSha,
      policyBytes,
      basePolicyBytes,
      before,
      files,
      documents,
      baseDocuments,
      changedFiles,
    }) ??
    reviewedTerminalProgramsTransition({
      sourceSha,
      policyBytes,
      basePolicyBytes,
      before,
      files,
      documents,
      baseDocuments,
      changedFiles,
    }) ??
    reviewedTerminalWorkspaceTransition({
      sourceSha,
      policyBytes,
      basePolicyBytes,
      before,
      files,
      documents,
      baseDocuments,
      changedFiles,
    }) ??
    reviewedNotes012Transition({
      sourceSha,
      policyBytes,
      basePolicyBytes,
      before,
      files,
      documents,
      baseDocuments,
      changedFiles,
    }) ??
    reviewedNotes013Transition({
      sourceSha,
      policyBytes,
      basePolicyBytes,
      before,
      files,
      documents,
      baseDocuments,
      changedFiles,
    }) ??
    reviewedNotes015Transition({
      sourceSha,
      policyBytes,
      basePolicyBytes,
      before,
      files,
      documents,
      baseDocuments,
      changedFiles,
    }) ??
    reviewedWorkflowsHostTransition({
      sourceSha,
      policyBytes,
      basePolicyBytes,
      before,
      files,
      documents,
      baseDocuments,
      changedFiles,
    }) ??
    reviewedBackgroundJobsTransition({
      sourceSha,
      policyBytes,
      basePolicyBytes,
      before,
      files,
      documents,
      baseDocuments,
      changedFiles,
    }) ??
    reviewedAppProfileTransition({
      sourceSha,
      policyBytes,
      basePolicyBytes,
      before,
      files,
      documents,
      baseDocuments,
      changedFiles,
    }) ??
    reviewedTasksMcpAppTransition({
      sourceSha,
      policyBytes,
      basePolicyBytes,
      before,
      files,
      documents,
      baseDocuments,
      changedFiles,
    }) ??
    reviewedTasksTransition({
      sourceSha,
      policyBytes,
      basePolicyBytes,
      before,
      files,
      documents,
      baseDocuments,
      changedFiles,
    }) ??
    reviewedNotesPeerTransition({
      sourceSha,
      policyBytes,
      basePolicyBytes,
      before,
      files,
      documents,
      baseDocuments,
      changedFiles,
    }) ??
    reviewedCredentialCohortTransition({
      sourceSha,
      policyBytes,
      basePolicyBytes,
      before,
      files,
      documents,
      baseDocuments,
      changedFiles,
    }) ??
    reviewedNotesCohortTransition({
      sourceSha,
      policyBytes,
      basePolicyBytes,
      before,
      files,
      documents,
      baseDocuments,
      changedFiles,
    });
  const allowed = new Set([
    ...(reviewed ? reviewed.paths : []),
    ...policy.manifests,
    "pnpm-workspace.yaml",
    "pnpm-lock.yaml",
    ...policy.chapters,
  ]);
  const changesets = changedFiles.filter((p) =>
    /^\.changeset\/lapis-dependencies-[a-f0-9]{12}\.md$/.test(p),
  );
  if (
    changesets.length > 1 ||
    changedFiles.some((p) => !allowed.has(p) && !changesets.includes(p))
  )
    fail("unexpected intake source scope");
  const release = {};
  for (const path of policy.manifests) {
    const a = JSON.parse(before[path]),
      b = JSON.parse(files[path]);
    const strip = (m) => {
      const result = structuredClone(m);
      for (const type of sections)
        for (const name of policy.dependencies)
          if (Object.hasOwn(result[type] ?? {}, name))
            result[type][name] = "<selected>";
      if (reviewed?.added) delete result.dependencies?.[reviewed.added];
      return result;
    };
    if (!equal(strip(a), strip(b)))
      fail("unrelated manifest or public contract changed");
    for (const type of sections)
      for (const name of policy.dependencies) {
        const x = old.manifests[path][type]?.[name],
          y = facts.manifests[path][type]?.[name];
        if (!x && !y) continue;
        if (!x || !y) {
          if (
            reviewed?.added === name &&
            !x &&
            y &&
            path === "package.json" &&
            type === "dependencies"
          )
            continue;
          fail("selected edge added or removed");
        }
        const reviewedEdge =
          (reviewed &&
            path === "package.json" &&
            type === "devDependencies" &&
            name === "@lapis-notes/lapis-plugin-tasks" &&
            x.version === "0.1.1" &&
            y.version === "0.2.1" &&
            x.declared === "^0.1.1" &&
            y.declared === "^0.2.1") ||
          (reviewed?.tasksMcpAppTransition &&
            path === "package.json" &&
            type === "devDependencies" &&
            name === "@lapis-notes/lapis-plugin-tasks" &&
            x.version === "0.2.1" &&
            y.version === "0.3.0" &&
            x.declared === "^0.2.1" &&
            y.declared === "^0.3.0") ||
          (reviewed?.appProfileTransition &&
            path === "package.json" &&
            type === "dependencies" &&
            name === "@lapis-notes/app-profile" &&
            x.version === "0.2.8" &&
            y.version === "0.3.0" &&
            x.declared === "^0.2.8" &&
            y.declared === "^0.3.0") ||
          reviewed?.edges?.some(
            (edge) =>
              edge.path === path &&
              edge.type === type &&
              edge.name === name &&
              edge.from === x.version &&
              edge.to === y.version &&
              edge.declaredFrom === x.declared &&
              edge.declaredTo === y.declared,
          );
        if (
          !reviewedEdge &&
          y.version &&
          (semver.lt(y.version, x.version) ||
            ![null, "patch"].includes(semver.diff(x.version, y.version)))
        )
          fail("only compatible forward patches are supported");
        if (x.declared !== y.declared) {
          if (
            type === "peerDependencies" ||
            x.declared.startsWith("catalog:") !==
              y.declared.startsWith("catalog:") ||
            (!reviewedEdge &&
              !semver.subset(y.range, x.range) &&
              !(
                name === "@lapismd/spec-validator" &&
                type === "devDependencies" &&
                semver.valid(x.range) &&
                semver.valid(y.range) &&
                semver.diff(x.range, y.range) === "patch"
              ))
          )
            fail("unsupported public range or routing change");
          if (!b.private && b.name && type !== "devDependencies")
            release[b.name] = "patch";
        }
      }
  }
  verifyWorkspaceNotes(changesets, files, release);
  verifyCatalogTransition(policy, before, files, old, facts, reviewed);
  for (const path of policy.chapters) {
    const a = slot(baseDocuments?.[path], policy),
      b = slot(documents[path], policy);
    if (
      ![
        intakeSlot(terminal ? basePolicy : policy, old),
        intakeContractSlot(terminal ? basePolicy : policy),
      ].includes(a.managed) ||
      (!reviewed && a.outside !== b.outside)
    )
      fail("manual canonical prose or stale baseline");
  }
  return facts;
}
