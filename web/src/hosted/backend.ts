import type { DraftRemote, OfflineWorkspace } from "../offline/workspace";
import type { HostedConnection } from "../connection/connection";
import type { NativeTasks } from "@lapis-notes/api/native-tasks";
import type { NativeEditingIntents } from "@lapis-notes/api/native-editing-intents";
import type { RepositoryServices } from "../history/services";
import type { NativeHistoryIndex } from "@lapis-notes/api/native-history-index";
import type { App, NativeBackgroundIndexing } from "@lapis-notes/api";
import type { NativeChatHost } from "@lapis-notes/app-profile/native-chat";
import type { AppDatabaseProvider } from "@lapis-notes/api/app-database";
import type { ServerVaultProfile } from "@lapis-notes/api/server-host";
import type { VaultAdapter } from "@lapis-notes/api/vault";
import type { AppPluginDistributionOptions } from "@lapis-notes/api";
import type { PluginAssetServer } from "@lapis-notes/api/plugin-assets";
import type { NotesWorkspaceHost } from "@lapis-notes/app-profile/workspace-session";

export type HostedVault = {
  id: string;
  name: string;
  role: "owner" | "editor" | "viewer";
  archivedAt?: number;
};
export type HostedResources = {
  skillManagement?: import("@lapis-notes/api").SkillManagementHost;
  nativeTasks?: NativeTasks;
  nativeBackgroundJobs?: import("@lapis-notes/api/background-jobs").NativeBackgroundJobs;
  nativeEditingIntents?: NativeEditingIntents;
  repositoryFactory?: (app: App) => RepositoryServices;
  nativeChat?: (app: App) => NativeChatHost;
  nativeWorkflows?: (
    app: App,
  ) => import("@lapis-notes/api/native-workflows").NativeWorkflows;
  backgroundIndexing?: NativeBackgroundIndexing;
  nativeHistoryIndex?: NativeHistoryIndex;
  adapter: VaultAdapter;
  database: AppDatabaseProvider;
  pluginAssetServer?: PluginAssetServer;
  pluginDistributionOptions?: AppPluginDistributionOptions;
  workspaceHost?: NotesWorkspaceHost;
  draftRemote?: DraftRemote;
  revalidate?(signal: AbortSignal): Promise<boolean>;
  release(): Promise<void>;
};
export interface HostedBackend {
  readonly connection?: HostedConnection;
  readonly offline?: OfflineWorkspace;
  readonly security?: import("../account/passkeys").AccountSecurity;
  readonly runtime: "node-server" | "rust-server";
  readonly protocolMajor: number;
  readonly capabilities: { manageVaults: boolean; transferVaults: boolean };
  info(signal?: AbortSignal): Promise<{
    buildId: string;
    protocolMajor: number;
    passkeys?: boolean;
  }>;
  current(
    signal?: AbortSignal,
  ): Promise<{ username: string; expires_at?: number }>;
  login(username: string, password: string): Promise<void>;
  logout(): Promise<void>;
  vaults(signal?: AbortSignal): Promise<HostedVault[]>;
  create(name: string): Promise<{ vaultId: string }>;
  rename(vaultId: string, name: string): Promise<unknown>;
  archive(vaultId: string): Promise<unknown>;
  restore(vaultId: string): Promise<unknown>;
  importArchive(name: string, archive: Blob): Promise<void>;
  exportUrl(vaultId: string): string;
  prepare(profile: ServerVaultProfile): Promise<HostedResources>;
}
