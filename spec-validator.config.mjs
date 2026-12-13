import {
  defineConfig,
  headingRequirements,
  singleIdVerification,
} from "@lapismd/spec-validator";

export default defineConfig(headingRequirements(), {
  name: "lapis-server",
  idPattern: /^SRV-[A-Z]+-\d{3}$/,
  ruleIds: {
    governance: "SRV-GOV-001",
    fileLimits: "SRV-GOV-001",
    qmd: "SRV-GOV-001",
    summary: "SRV-GOV-001",
    verification: "SRV-GOV-001",
    book: "SRV-GOV-001",
    bookIgnore: "SRV-GOV-001",
    specFirst: "SRV-GOV-001",
    internal: "SRV-GOV-001",
    storybookMirrors: "SRV-GOV-002",
  },
  validators: {
    summary: true,
    governance: { extras: ["AGENTS.md", "README.md"] },
    fileLimits: { maxLines: 400, maxBytes: 32768 },
    verification: singleIdVerification({
      files: ["^verification(?:/.*)?\\.md$"],
    }),
    book: true,
    qmd: { collection: "lapis-server", configPath: ".qmd/index.yml" },
    storybookMirrors: {
      style: "src-spec-mdx",
      directory: "stories/spec",
      titlePrefix: "Specification",
      verifyTarget: true,
      verifyTitle: true,
      verifyContent: true,
      previewPath: ".storybook/preview.ts",
      verifyOrder: true,
    },
    specFirst: {
      dependencyUpdates: true,
      mode: "mapped",
      canonicalPattern:
        "^spec/src/current/(?:server|plugin-services|plugin-operations|beancount|background-jobs|sync|content|mcp-apps|cli|governance(?:/(?:ci|dependency-automation|dependency-toolchain))?|hosted|delivery|mods|workflows|workflow-plugin-actions|plugin-oauth|rex)\\.md$",
      protected: [
        "^(?:crates/|scripts/|web/|stories/|\\.storybook/|package\\.json$|\\.github/|Cargo\\.toml$|Dockerfile$)",
      ],
      ignore: ["(^|/)(?:node_modules|target|spec/book)/"],
      rules: [
        {
          pattern:
            "^(?:crates/lapis-server/(?:src/(?:host/rex|http/terminal)\\.rs$|tests/rex\\.rs$)|crates/lapis-app-protocol/src/terminal\\.rs$|crates/lapis-app-core/src/services/terminal\\.rs$|stories/spec/current/rex\\.mdx$|web/src/hosted/rust/terminal-mux)",
          chapters: ["spec/src/current/rex.md"],
        },
        {
          pattern:
            "^(?:crates/lapis-app-core/(?:src/(?:plugins/|services/(?:archive_operations|plugin_operations|content/grants/issuance))|skills/lapis-cli/)|crates/lapis-server/src/(?:host/(?:content/|plugin_operations)|http/(?:content/personal|mcp_oauth/consent|openapi/document))|scripts/plugin-operations\\.test\\.mjs$|web/e2e/fixtures/tasks-[^/]+/)",
          chapters: ["spec/src/current/plugin-operations.md"],
        },
        {
          pattern:
            "^(?:crates/lapis-app-core/(?:src/plugin_oauth/|tests/plugin_oauth\\.rs$)|crates/lapis-server/(?:src/(?:plugin_oauth\\.rs$|host/plugin_oauth\\.rs$|control/plugin_oauth\\.rs$|http/plugins/oauth\\.rs$)|tests/plugin_oauth_http\\.rs$)|web/src/hosted/rust/plugin-oauth)",
          chapters: ["spec/src/current/plugin-oauth.md"],
        },
        {
          pattern:
            "^crates/lapis-server/(?:src/(?:host/plugin_services\\.rs$|http/plugins/services\\.rs$)|tests/plugin_services\\.rs$)",
          chapters: ["spec/src/current/plugin-services.md"],
        },
        {
          pattern:
            "^crates/lapis-app-core/(?:src/services/(?:beancount/|jobs/native_services\\.rs$)|tests/service_beancount)",
          chapters: ["spec/src/current/beancount.md"],
        },
        {
          pattern:
            "^crates/(?:lapis-app-core/(?:src/services/(?:plugin_services/|(?:client|mod)\\.rs$)|tests/plugin_services)|lapis-app-protocol/)",
          chapters: ["spec/src/current/plugin-services.md"],
        },
        {
          pattern: "^crates/lapis-app-core/(?:src/beancount/|tests/beancount_)",
          chapters: ["spec/src/current/beancount.md"],
        },
        {
          pattern:
            "^(?:crates/lapis-content-mcp/|docs/plugin-operations\\.md$|crates/lapis-cli/(?:src/mcp/|tests/mcp)|crates/lapis-server/(?:Dockerfile$|src/(?:host/(?:mod|mcp_apps)\\.rs$|http/content/mod\\.rs$|main\\.rs$))|web/(?:mcp-apps/|e2e/mcp-apps|playwright\\.rust-mcp-apps)|scripts/(?:build-mcp-apps|test-hosted)\\.mjs$|stories/spec/current/mcp-apps\\.mdx$|\\.storybook/preview\\.ts$|tsconfig\\.json$)",
          chapters: ["spec/src/current/mcp-apps.md"],
        },
        {
          pattern: "^crates/lapis-cli/",
          chapters: ["spec/src/current/cli.md"],
        },
        {
          pattern:
            "^(?:\\.ci/|\\.github/workflows/(?:ci|container-mods|publish-ci-image)\\.yml$|scripts/ci-(?:image|plan|required|rust))",
          chapters: ["spec/src/current/governance/ci.md"],
        },
        {
          pattern:
            "^(?:package\\.json|pnpm-workspace\\.yaml|pnpm-lock\\.yaml|\\.github/dependency-automation/canonical-intake\\.json|scripts/dependency-automation/(?:check-canonical-intake|source-intake-reader|maintenance-note|check-workspace-intake|workspace-intake|workspace-catalog|workspace-note)\\.mjs)$",
          chapters: [
            "spec/src/current/governance/dependency-automation.md",
            "spec/src/current/governance/dependency-toolchain.md",
          ],
        },
        {
          pattern:
            "^crates/(?:lapis-app-(?:core|protocol)/src/sync|lapis-server/src/(?:control|http)/sync)(?:/|\\.rs$)",
          chapters: ["spec/src/current/sync.md", "spec/src/current/server.md"],
        },
        {
          pattern: "^crates/lapis-container-mods/",
          chapters: ["spec/src/current/mods.md"],
        },
        {
          pattern: "^crates/lapis-plugin-jobs/",
          chapters: ["spec/src/current/background-jobs.md"],
        },
        {
          pattern: "^crates/lapis-workflow-core/",
          chapters: [
            "spec/src/current/workflows.md",
            "spec/src/current/workflow-plugin-actions.md",
          ],
        },
        { pattern: "^crates/", chapters: ["spec/src/current/server.md"] },
        { pattern: ".*", chapters: ["spec/src/current/governance.md"] },
      ],
    },
  },
  check: { build: true, first: true },
});
