import { useEffect, useState, type Dispatch, type SetStateAction } from "react";
import {
  AppNotificationStack,
  type AppNotificationItem,
} from "../components/AppNotificationStack";
import { DefaultFolderSetupModal } from "../components/DefaultFolderSetupModal";
import { ChatSettingsModal } from "../components/ChatSettingsModal";
import { ConfirmDeleteModal, type PendingPermanentDelete } from "../components/ConfirmDeleteModal";
import { EditGroupieModal } from "../components/EditGroupieModal";
import { NewGroupieModal } from "../components/NewGroupieModal";
import { SettingsModal } from "../components/SettingsModal";
import { api } from "../lib/api";
import { billingApi } from "../lib/api/apiBilling";
import type { AppearanceSettings, WallpaperThemeId } from "../lib/appearance";
import type {
  ApiProviderItem,
  ChatItem,
  GroupieProject,
  HarnessBridgeStatus,
  MemoryMode,
  ModelCapabilityItem,
  OAuthConnectionItem,
  SettingsTab,
  ThemeMode,
} from "../types";
import { TAKEN_LOCAL_NICKNAMES, type ChatPatch, type GroupiePatch } from "./helpers";

export interface AppModalsProps {
  readonly chatSettingsOpen: boolean;
  readonly setChatSettingsOpen: Dispatch<SetStateAction<boolean>>;
  readonly activeChatForSettings: ChatItem | null;
  readonly defaultChatSystemPrompt: string;
  readonly onUpdateChatPatch: (chatId: string, patch: ChatPatch) => void;
  readonly onSaveDefaultSystemPrompt: (nextPrompt: string) => void;
  readonly newGroupieOpen: boolean;
  readonly setNewGroupieOpen: Dispatch<SetStateAction<boolean>>;
  readonly defaultWorkspacePath: string;
  readonly onCreateGroupie: (
    name: string,
    workspacePath: string,
    memoryType: MemoryMode,
  ) => Promise<void>;
  readonly editingGroupieId: string | null;
  readonly setEditingGroupieId: Dispatch<SetStateAction<string | null>>;
  readonly groupies: readonly GroupieProject[];
  readonly onUpdateGroupie: (groupieId: string, patch: GroupiePatch) => void;
  readonly onAddGroupieSourceFile: (
    groupieId: string,
    name: string,
    path: string,
    snippet: string,
    contentBase64?: string,
    sizeBytes?: number,
  ) => Promise<void>;
  readonly onDeleteGroupieSourceFile: (groupieId: string, fileId: string) => Promise<void>;
  readonly onDeleteGroupie: (groupieId: string) => void;
  readonly settingsOpen: SettingsTab | null;
  readonly setSettingsOpen: Dispatch<SetStateAction<SettingsTab | null>>;
  readonly pendingDelete: PendingPermanentDelete | null;
  readonly setPendingDelete: Dispatch<SetStateAction<PendingPermanentDelete | null>>;
  readonly signedIn: boolean;
  readonly setSignedIn: Dispatch<SetStateAction<boolean>>;
  readonly userEmail: string;
  readonly setUserEmail: Dispatch<SetStateAction<string>>;
  readonly nickname: string;
  readonly setNickname: Dispatch<SetStateAction<string>>;
  readonly apiProviders: readonly ApiProviderItem[];
  readonly setApiProviders: Dispatch<SetStateAction<readonly ApiProviderItem[]>>;
  readonly setModelCapabilities: Dispatch<SetStateAction<readonly ModelCapabilityItem[]>>;
  readonly oauthConnections: readonly OAuthConnectionItem[];
  readonly setOAuthConnections: Dispatch<SetStateAction<readonly OAuthConnectionItem[]>>;
  readonly archivedChats: readonly ChatItem[];
  readonly archivedGroupies?: readonly GroupieProject[];
  readonly computerSkillEnabled: boolean;
  readonly setComputerSkillEnabled: Dispatch<SetStateAction<boolean>>;
  readonly browserSkillEnabled: boolean;
  readonly setBrowserSkillEnabled: Dispatch<SetStateAction<boolean>>;
  readonly notifyOnComplete: boolean;
  readonly setNotifyOnComplete: Dispatch<SetStateAction<boolean>>;
  readonly notifyOnApproval: boolean;
  readonly setNotifyOnApproval: Dispatch<SetStateAction<boolean>>;
  readonly notifySound: boolean;
  readonly setNotifySound: Dispatch<SetStateAction<boolean>>;
  readonly autoArchiveDays: number | null;
  readonly setAutoArchiveDays: Dispatch<SetStateAction<number | null>>;
  readonly autoDeleteArchivedDays: number | null;
  readonly setAutoDeleteArchivedDays: Dispatch<SetStateAction<number | null>>;
  readonly defaultChatFolder: string;
  readonly setDefaultChatFolder: Dispatch<SetStateAction<string>>;
  readonly homeDir: string;
  readonly backendOnline: boolean;
  readonly setBackendOnline: Dispatch<SetStateAction<boolean>>;
  readonly harnessBridge: HarnessBridgeStatus | null;
  readonly onRestoreArchivedChat: (chatId: string) => void;
  readonly onDeleteArchivedChat: (chatId: string) => void;
  readonly onRestoreArchivedGroupie?: (groupieId: string) => void;
  readonly onDeleteArchivedGroupie?: (groupieId: string) => void;
  readonly onRefreshOAuth: () => Promise<void>;
  readonly showToast: (msg: string) => void;
  readonly theme?: ThemeMode;
  readonly appearance?: AppearanceSettings;
  readonly onSelectThemeMode?: (mode: ThemeMode) => void;
  readonly onSelectWallpaper?: (id: WallpaperThemeId) => void;
  readonly onUpdateAppearance?: (patch: Partial<AppearanceSettings>) => void;
  readonly notifications?: readonly AppNotificationItem[];
  readonly onDismissNotification?: (id: string) => void;
}

export function AppModals({
  chatSettingsOpen,
  setChatSettingsOpen,
  activeChatForSettings,
  defaultChatSystemPrompt,
  onUpdateChatPatch,
  onSaveDefaultSystemPrompt,
  newGroupieOpen,
  setNewGroupieOpen,
  defaultWorkspacePath,
  onCreateGroupie,
  editingGroupieId,
  setEditingGroupieId,
  groupies,
  onUpdateGroupie,
  onAddGroupieSourceFile,
  onDeleteGroupieSourceFile,
  onDeleteGroupie,
  settingsOpen,
  setSettingsOpen,
  pendingDelete,
  setPendingDelete,
  signedIn,
  setSignedIn,
  userEmail,
  setUserEmail,
  nickname,
  setNickname,
  apiProviders,
  setApiProviders,
  setModelCapabilities,
  oauthConnections,
  setOAuthConnections,
  archivedChats,
  archivedGroupies = [],
  computerSkillEnabled,
  setComputerSkillEnabled,
  browserSkillEnabled,
  setBrowserSkillEnabled,
  notifyOnComplete,
  setNotifyOnComplete,
  notifyOnApproval,
  setNotifyOnApproval,
  notifySound,
  setNotifySound,
  autoArchiveDays,
  setAutoArchiveDays,
  autoDeleteArchivedDays,
  setAutoDeleteArchivedDays,
  defaultChatFolder,
  setDefaultChatFolder,
  homeDir,
  backendOnline,
  setBackendOnline,
  harnessBridge,
  onRestoreArchivedChat,
  onDeleteArchivedChat,
  onRestoreArchivedGroupie,
  onDeleteArchivedGroupie,
  onRefreshOAuth,
  showToast,
  theme,
  appearance,
  onSelectThemeMode,
  onSelectWallpaper,
  onUpdateAppearance,
  notifications = [],
  onDismissNotification,
}: AppModalsProps) {
  const [askFolder, setAskFolder] = useState(false);
  useEffect(() => {
    if (!backendOnline || !homeDir.trim()) return;
    if (defaultChatFolder.trim()) {
      try { window.localStorage.setItem("zeto:default-folder-configured", "1"); } catch { /* ignore */ }
      setAskFolder(false);
      return;
    }
    try {
      setAskFolder(!window.localStorage.getItem("zeto:default-folder-configured"));
    } catch {
      // ignore
    }
  }, [backendOnline, homeDir, defaultChatFolder]);
  return (
    <>
      {/* PER-CHAT SETTINGS MODAL */}
      {chatSettingsOpen && activeChatForSettings ? (
        <ChatSettingsModal
          chat={activeChatForSettings}
          isGroupieChat={Boolean(activeChatForSettings.groupieId)}
          isIsolatedGroupie={
            groupies.find((g) => g.id === activeChatForSettings.groupieId)?.memoryType ===
            "individual"
          }
          defaultSystemPrompt={defaultChatSystemPrompt}
          onClose={() => setChatSettingsOpen(false)}
          onUpdate={(patch) => onUpdateChatPatch(activeChatForSettings.id, patch)}
          onSaveDefaultSystemPrompt={onSaveDefaultSystemPrompt}
        />
      ) : null}

      {/* NEW GROUPIE MODAL */}
      {newGroupieOpen ? (
        <NewGroupieModal
          defaultWorkspaceDir={defaultWorkspacePath}
          onClose={() => setNewGroupieOpen(false)}
          onCreate={(name, workspacePath, memoryType) => {
            void onCreateGroupie(name, workspacePath, memoryType);
          }}
        />
      ) : null}

      {/* EDIT GROUPIE SETTINGS MODAL (Blurred Backdrop) */}
      {editingGroupieId
        ? (() => {
            const targetGroupie = groupies.find((g) => g.id === editingGroupieId);
            if (!targetGroupie) return null;
            return (
              <EditGroupieModal
                groupie={targetGroupie}
                onClose={() => setEditingGroupieId(null)}
                onUpdateGroupie={onUpdateGroupie}
                onAddSourceFile={(gid, name, path, snippet, contentBase64, sizeBytes) =>
                  onAddGroupieSourceFile(gid, name, path, snippet, contentBase64, sizeBytes)
                }
                onDeleteSourceFile={(gid, fileId) => {
                  void onDeleteGroupieSourceFile(gid, fileId);
                }}
                onDeleteGroupie={onDeleteGroupie}
              />
            );
          })()
        : null}

      {/* ALL OPTIONS UNDER SETTINGS MODAL */}
      {askFolder && settingsOpen === null ? (
        <DefaultFolderSetupModal
          onSave={(folder) => {
            try { window.localStorage.setItem("zeto:default-folder-configured", "1"); } catch { /* ignore */ }
            setAskFolder(false);
            setDefaultChatFolder(folder);
            if (backendOnline) {
              void api.settings.update({ defaultChatFolder: folder, defaultFolderConfigured: true }).catch(() => undefined);
            }
          }}
          onSkip={() => {
            try { window.localStorage.setItem("zeto:default-folder-configured", "1"); } catch { /* ignore */ }
            setAskFolder(false);
            if (backendOnline) {
              void api.settings.update({ defaultFolderConfigured: true }).catch(() => undefined);
            }
          }}
        />
      ) : null}
      {onDismissNotification ? null : null}
      {settingsOpen !== null ? (
        <SettingsModal
          initialTab={settingsOpen}
          signedIn={signedIn}
          email={userEmail}
          nickname={nickname}
          apiProviders={apiProviders}
          oauthConnections={oauthConnections}
          archivedChats={archivedChats}
          archivedGroupies={archivedGroupies}
          computerSkillEnabled={computerSkillEnabled}
          browserSkillEnabled={browserSkillEnabled}
          notifyOnComplete={notifyOnComplete}
          notifyOnApproval={notifyOnApproval}
          notifySound={notifySound}
          autoArchiveDays={autoArchiveDays}
          autoDeleteArchivedDays={autoDeleteArchivedDays}
          defaultChatFolder={defaultChatFolder}
          homeDir={homeDir}
          backendOnline={backendOnline}
          harnessBridge={harnessBridge}
          theme={theme}
          appearance={appearance}
          onSelectThemeMode={onSelectThemeMode}
          onSelectWallpaper={onSelectWallpaper}
          onUpdateAppearance={onUpdateAppearance}
          onClose={() => setSettingsOpen(null)}
          onCheckNickname={async (candidate) => {
            if (backendOnline) {
              try {
                const res = await api.account.checkNickname(candidate, userEmail);
                return { available: res.available, reason: res.reason };
              } catch (err) {
                return {
                  available: false,
                  reason: err instanceof Error ? err.message : "Could not check nickname.",
                };
              }
            }
            const normalized = candidate.trim().toLowerCase();
            if (TAKEN_LOCAL_NICKNAMES.includes(normalized)) {
              return {
                available: false,
                reason: `"${candidate}" is already taken. Choose a unique nickname.`,
              };
            }
            return { available: true };
          }}
          onSaveNickname={async (next) => {
            if (backendOnline) {
              try {
                const res = await api.account.updateNickname(next, userEmail);
                const saved = (res.nickname ?? res.account?.nickname ?? next).trim() || next;
                setNickname(saved);
                showToast(`Preferred name saved as ${saved}`);
                return { ok: true };
              } catch (err) {
                return {
                  ok: false,
                  error: err instanceof Error ? err.message : "Could not save preferred name.",
                };
              }
            }
            setNickname(next);
            showToast(`Preferred name saved as ${next}`);
            return { ok: true };
          }}
          onAccountSynced={(payload) => {
            setSignedIn(payload.signedIn);
            setUserEmail(payload.email);
            if (payload.connections) setOAuthConnections(payload.connections);
          }}
          onModelCapabilitiesChange={(caps) => setModelCapabilities(caps)}
          onNotify={showToast}
          onLogout={() => {
            setSignedIn(false);
            setUserEmail("");
            if (backendOnline) {
              void billingApi.logoutDesktopAccount().then((res) => {
                setOAuthConnections(res.connections);
              }).catch(() => undefined);
            }
            showToast("Signed out — keeping your preferred name in local mode.");
          }}
          onDeleteAccount={() => {
            setPendingDelete({
              title: "Delete account permanently?",
              targetName: `${nickname || "Account"}${userEmail ? ` (${userEmail})` : ""}`,
              warning:
                "This will permanently remove your local account profile, release your unique nickname, and return Zeto to local mode. This action cannot be undone.",
              confirmLabel: "Delete account",
              onConfirm: () => {
                setPendingDelete(null);
                setSettingsOpen(null);
                const prevEmail = userEmail;
                if (backendOnline) {
                  void api.account.deleteAccount(prevEmail).catch(() => undefined);
                }
                setSignedIn(false);
                setUserEmail("");
                setNickname("");
                showToast(prevEmail ? `Account ${prevEmail} removed.` : "Account profile removed.");
              },
            });
          }}
          onToggleComputerSkill={() => {
            setComputerSkillEnabled((prev) => {
              const next = !prev;
              if (backendOnline) {
                void api.settings.update({ computerSkillEnabled: next }).catch(() => undefined);
              }
              return next;
            });
          }}
          onToggleBrowserSkill={() => {
            setBrowserSkillEnabled((prev) => {
              const next = !prev;
              if (backendOnline) {
                void api.settings.update({ browserSkillEnabled: next }).catch(() => undefined);
              }
              return next;
            });
          }}
          onToggleNotifyOnComplete={() => {
            setNotifyOnComplete((prev) => {
              const next = !prev;
              if (backendOnline) {
                void api.settings.update({ notifyOnComplete: next }).catch(() => undefined);
              }
              return next;
            });
          }}
          onToggleNotifyOnApproval={() => {
            setNotifyOnApproval((prev) => {
              const next = !prev;
              if (backendOnline) {
                void api.settings.update({ notifyOnApproval: next }).catch(() => undefined);
              }
              return next;
            });
          }}
          onToggleNotifySound={() => {
            setNotifySound((prev) => {
              const next = !prev;
              if (backendOnline) {
                void api.settings.update({ notifySound: next }).catch(() => undefined);
              }
              return next;
            });
          }}
          onChangeAutoArchiveDays={(days) => {
            setAutoArchiveDays(days);
            if (backendOnline) {
              void api.settings.update({ autoArchiveDays: days }).catch(() => undefined);
            }
          }}
          onChangeAutoDeleteArchivedDays={(days) => {
            setAutoDeleteArchivedDays(days);
            if (backendOnline) {
              void api.settings.update({ autoDeleteArchivedDays: days }).catch(() => undefined);
            }
          }}
          onChangeDefaultChatFolder={(folder) => {
            const clean = folder.trim();
            setDefaultChatFolder(clean);
            try { window.localStorage.setItem("zeto:default-folder-configured", "1"); } catch { /* ignore */ }
            if (backendOnline) {
              void api.settings.update({ defaultChatFolder: clean, defaultFolderConfigured: true }).catch(() => undefined);
            }
            showToast(
              clean
                ? `Default chat folder set to ${clean}`
                : "Default chat folder reset to system home directory",
            );
          }}
          onRestoreArchivedChat={onRestoreArchivedChat}
          onDeleteArchivedChat={onDeleteArchivedChat}
          onRestoreArchivedGroupie={onRestoreArchivedGroupie}
          onDeleteArchivedGroupie={onDeleteArchivedGroupie}
          onAddApiProvider={async (payload) => {
            if (backendOnline) {
              const res = (await api.settings.createProvider(payload)) as {
                readonly ok: boolean;
                readonly providerId?: string;
                readonly fetchOk?: boolean | null;
                readonly fetchDetail?: string | null;
                readonly addedModelsCount?: number;
                readonly providers: readonly ApiProviderItem[];
                readonly modelCapabilities?: readonly ModelCapabilityItem[];
              };
              setApiProviders(res.providers);
              if (Array.isArray(res.modelCapabilities)) {
                setModelCapabilities(res.modelCapabilities);
              }
              return {
                providerId: res.providerId,
                fetchOk: res.fetchOk,
                fetchDetail: res.fetchDetail,
                addedModelsCount: res.addedModelsCount,
              };
            }
            const suffix = payload.apiKey.slice(-4) || "9a2f";
            setApiProviders((prev) => [
              ...prev,
              {
                id: `prov-${Date.now()}`,
                name: payload.name,
                provider: payload.provider,
                maskedKey: payload.apiKey ? `sk-••••••••${suffix}` : "Not configured",
                endpoint: payload.endpoint,
                models: [],
                status: payload.apiKey ? "verified" : "unconfigured",
                latencyLabel: "Saved locally",
              },
            ]);
          }}
          onUpdateApiProvider={async (id, patch) => {
            if (backendOnline) {
              const res = (await api.settings.updateProvider(id, patch)) as {
                readonly ok: boolean;
                readonly providers: readonly ApiProviderItem[];
                readonly modelCapabilities?: readonly ModelCapabilityItem[];
              };
              setApiProviders(res.providers);
              if (Array.isArray(res.modelCapabilities)) {
                setModelCapabilities(res.modelCapabilities);
              }
              return;
            }
            setApiProviders((prev) =>
              prev.map((p) =>
                p.id === id
                  ? {
                      ...p,
                      ...(patch.endpoint ? { endpoint: patch.endpoint } : {}),
                      ...(patch.apiKey
                        ? { maskedKey: `••••••••${patch.apiKey.slice(-4)}`, status: "verified" }
                        : {}),
                      ...(patch.models ? { models: patch.models } : {}),
                    }
                  : p,
              ),
            );
          }}
          onDeleteApiProvider={async (id) => {
            const target = apiProviders.find((p) => p.id === id);
            return new Promise<void>((resolve) => {
              setPendingDelete({
                title: "Permanently delete API provider?",
                targetName: target?.name ?? id,
                warning:
                  "This action cannot be undone. The saved provider endpoint and API key will be permanently removed.",
                confirmLabel: "Permanently delete",
                onConfirm: async () => {
                  if (backendOnline) {
                    const res = await api.settings.deleteProvider(id);
                    setApiProviders(res.providers);
                  } else {
                    setApiProviders((prev) => prev.filter((p) => p.id !== id));
                  }
                  resolve();
                },
              });
            });
          }}
          onTestApiProvider={async (id) => {
            if (backendOnline) {
              const res = await api.settings.testProvider(id);
              if (res.providers) setApiProviders(res.providers);
              return res;
            }
            return {
              ok: true,
              reachable: false,
              latencyMs: 0,
              detail: "Local Zeto backend is offline. Restart the app or check backend status.",
            };
          }}
          onFetchProviderModels={async (id, payload) => {
            const res = await api.settings.fetchProviderModels(id, payload);
            setBackendOnline(true);
            return res;
          }}
          onStartOAuth={async (id) => {
            const res = await api.oauth.start(id);
            setBackendOnline(true);
            return res;
          }}
          onDisconnectOAuth={async (id) => {
            const res = await api.oauth.disconnect(id);
            setBackendOnline(true);
            setOAuthConnections(res.connections);
          }}
          onCompleteOAuthManual={async (id, accessToken, handle) => {
            const res = await api.oauth.completeManual(id, { accessToken, handle });
            setBackendOnline(true);
            setOAuthConnections(res.connections);
          }}
          onRefreshOAuth={onRefreshOAuth}
        />
      ) : null}

      {/* PERMANENT DELETE WARNING MODAL (Blurred Backdrop, layered above Settings) */}
      {pendingDelete ? (
        <ConfirmDeleteModal
          pending={pendingDelete}
          onCancel={() => setPendingDelete(null)}
        />
      ) : null}
      {onDismissNotification && !new URLSearchParams(window.location.search).has("popupChat") ? (
        <AppNotificationStack notifications={notifications} onDismiss={onDismissNotification} />
      ) : null}
    </>
  );
}
