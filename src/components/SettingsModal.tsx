import { useEffect, useState } from "react";
import {
  Archive,
  BarChart3,
  Bell,
  BookOpen,
  CreditCard,
  Globe,
  KeyRound,
  Monitor,
  Palette,
  RefreshCw,
  RotateCcw,
  Trash2,
  User,
  X,
} from "lucide-react";
import type {
  ApiProviderItem,
  ChatItem,
  GroupieProject,
  HarnessBridgeStatus,
  ModelCapabilityItem,
  OAuthConnectionItem,
  OAuthStartResult,
  ProviderTestResult,
  SettingsTab,
  ThemeMode,
} from "../types";
import type { AppearanceSettings, WallpaperThemeId } from "../lib/appearance";
import { AccountTab } from "./settings/AccountTab";
import { AppearanceTab } from "./settings/AppearanceTab";
import { BillingTab } from "./settings/BillingTab";
import { ModelsTab } from "./settings/ModelsTab";
import { OAuthTab, useProviderAndOAuthState } from "./settings/OAuthTabAndState";
import { UpdatesAndCrashTab } from "./settings/UpdatesAndCrashTab";
import { UsageTab } from "./settings/UsageTab";

const SETTINGS_NAV: readonly {
  readonly id: SettingsTab;
  readonly label: string;
  readonly icon: typeof BookOpen;
}[] = [
  { id: "account", label: "Account", icon: User },
  { id: "billing", label: "Billing", icon: CreditCard },
  { id: "appearance", label: "Appearance", icon: Palette },
  { id: "skills", label: "Skills", icon: BookOpen },
  { id: "api-keys", label: "Models", icon: KeyRound },
  { id: "notifications", label: "Notifications", icon: Bell },
  { id: "archived", label: "Archived", icon: Archive },
  { id: "usage", label: "Usage", icon: BarChart3 },
  { id: "updates", label: "Updates", icon: RefreshCw },
];

export function SettingsModal({
  initialTab,
  signedIn = false,
  email,
  nickname,
  apiProviders,
  oauthConnections,
  archivedChats,
  archivedGroupies = [],
  computerSkillEnabled,
  browserSkillEnabled,
  notifyOnComplete,
  notifyOnApproval,
  notifySound,
  autoArchiveDays,
  autoDeleteArchivedDays,
  defaultChatFolder = "",
  homeDir: _homeDir = "",
  backendOnline,
  harnessBridge: _harnessBridge,
  theme = "dark",
  appearance,
  onSelectThemeMode,
  onSelectWallpaper,
  onUpdateAppearance,
  onClose,
  onSaveNickname,
  onAccountSynced,
  onModelCapabilitiesChange,
  onNotify,
  onLogout,
  onDeleteAccount,
  onToggleComputerSkill,
  onToggleBrowserSkill,
  onToggleNotifyOnComplete,
  onToggleNotifyOnApproval,
  onToggleNotifySound,
  onChangeAutoArchiveDays,
  onChangeAutoDeleteArchivedDays,
  onChangeDefaultChatFolder,
  onRestoreArchivedChat,
  onDeleteArchivedChat,
  onRestoreArchivedGroupie,
  onDeleteArchivedGroupie,
  onAddApiProvider,
  onUpdateApiProvider,
  onDeleteApiProvider,
  onTestApiProvider,
  onFetchProviderModels,
  onStartOAuth,
  onDisconnectOAuth,
  onCompleteOAuthManual,
  onRefreshOAuth,
}: {
  readonly initialTab: SettingsTab;
  readonly signedIn?: boolean;
  readonly email: string;
  readonly nickname: string;
  readonly apiProviders: readonly ApiProviderItem[];
  readonly oauthConnections: readonly OAuthConnectionItem[];
  readonly archivedChats: readonly ChatItem[];
  readonly archivedGroupies?: readonly GroupieProject[];
  readonly computerSkillEnabled: boolean;
  readonly browserSkillEnabled: boolean;
  readonly notifyOnComplete: boolean;
  readonly notifyOnApproval: boolean;
  readonly notifySound: boolean;
  readonly autoArchiveDays: number | null;
  readonly autoDeleteArchivedDays: number | null;
  readonly defaultChatFolder?: string;
  readonly homeDir?: string;
  readonly backendOnline: boolean;
  readonly harnessBridge: HarnessBridgeStatus | null;
  readonly theme?: ThemeMode;
  readonly appearance?: AppearanceSettings;
  readonly onSelectThemeMode?: (mode: ThemeMode) => void;
  readonly onSelectWallpaper?: (id: WallpaperThemeId) => void;
  readonly onUpdateAppearance?: (patch: Partial<AppearanceSettings>) => void;
  readonly onClose: () => void;
  readonly onCheckNickname?: (
    candidate: string,
  ) => Promise<{ readonly available: boolean; readonly reason?: string }>;
  readonly onSaveNickname: (
    next: string,
  ) => Promise<{ readonly ok: boolean; readonly error?: string }>;
  readonly onAccountSynced?: (payload: {
    readonly signedIn: boolean;
    readonly email: string;
    readonly connections?: readonly OAuthConnectionItem[];
  }) => void;
  readonly onModelCapabilitiesChange?: (caps: readonly ModelCapabilityItem[]) => void;
  readonly onNotify?: (msg: string) => void;
  readonly onLogout: () => void;
  readonly onDeleteAccount: () => void;
  readonly onToggleComputerSkill: () => void;
  readonly onToggleBrowserSkill: () => void;
  readonly onToggleNotifyOnComplete: () => void;
  readonly onToggleNotifyOnApproval: () => void;
  readonly onToggleNotifySound: () => void;
  readonly onChangeAutoArchiveDays: (days: number | null) => void;
  readonly onChangeAutoDeleteArchivedDays: (days: number | null) => void;
  readonly onChangeDefaultChatFolder?: (folder: string) => void;
  readonly onRestoreArchivedChat: (chatId: string) => void;
  readonly onDeleteArchivedChat: (chatId: string) => void;
  readonly onRestoreArchivedGroupie?: (groupieId: string) => void;
  readonly onDeleteArchivedGroupie?: (groupieId: string) => void;
  readonly onAddApiProvider: (payload: {
    readonly name: string;
    readonly provider: ApiProviderItem["provider"];
    readonly endpoint: string;
    readonly apiKey: string;
  }) => Promise<{
    readonly providerId?: string;
    readonly fetchOk?: boolean | null;
    readonly fetchDetail?: string | null;
    readonly addedModelsCount?: number;
  } | void>;
  readonly onUpdateApiProvider: (
    id: string,
    patch: {
      readonly endpoint?: string;
      readonly apiKey?: string;
      readonly models?: readonly string[];
    },
  ) => Promise<void>;
  readonly onDeleteApiProvider: (id: string) => Promise<void>;
  readonly onTestApiProvider: (id: string) => Promise<ProviderTestResult | null>;
  readonly onFetchProviderModels: (
    id: string,
    payload?: { readonly apiKey?: string; readonly endpoint?: string },
  ) => Promise<{
    readonly ok: boolean;
    readonly models: readonly { readonly id: string; readonly label: string }[];
    readonly detail: string;
  }>;
  readonly onStartOAuth: (id: string) => Promise<OAuthStartResult | null>;
  readonly onDisconnectOAuth: (id: string) => Promise<void>;
  readonly onCompleteOAuthManual: (
    id: string,
    accessToken: string,
    handle?: string,
  ) => Promise<void>;
  readonly onRefreshOAuth: () => Promise<void>;
}) {
  const [tab, setTab] = useState<SettingsTab>(initialTab);

  const providerState = useProviderAndOAuthState({
    onUpdateApiProvider,
    onTestApiProvider,
    onFetchProviderModels,
    onStartOAuth,
    onDisconnectOAuth,
    onRefreshOAuth,
  });

  useEffect(() => {
    function handleEsc(e: KeyboardEvent) {
      if (e.key === "Escape") onClose();
    }
    window.addEventListener("keydown", handleEsc);
    return () => window.removeEventListener("keydown", handleEsc);
  }, [onClose]);

  return (
    <div
      className="zbModalBackdrop zbModalBackdrop--blur"
      role="dialog"
      aria-modal="true"
      aria-label="Zeto Settings"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="zbSettingsModal">
        <nav className="zbSettingsRail" aria-label="Settings categories">
          <h2 className="zbSettingsRailTitle">Settings</h2>
          {SETTINGS_NAV.map((item) => {
            const Icon = item.icon;
            return (
              <button
                key={item.id}
                type="button"
                className={`zbNavItem${tab === item.id ? " zbNavItem--active" : ""}`}
                onClick={() => setTab(item.id)}
              >
                <Icon size={15} />
                <span>{item.label}</span>
                {item.id === "archived" && archivedChats.length + archivedGroupies.length > 0 ? (
                  <span className="zbBadge" style={{ marginLeft: "auto", fontSize: 11 }}>
                    {archivedChats.length + archivedGroupies.length}
                  </span>
                ) : null}
              </button>
            );
          })}

            <div style={{ marginTop: "auto" }} />
        </nav>

        <section className="zbSettingsMain">
          <header className="zbSettingsHeader">
            <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
              <h3 className="zbCardTitle" style={{ fontSize: 17 }}>
                {SETTINGS_NAV.find((i) => i.id === tab)?.label}
              </h3>
            </div>
            <button
              type="button"
              className="zbIconBtn"
              style={{ width: 34, padding: 0 }}
              aria-label="Close settings"
              onClick={onClose}
            >
              <X size={16} />
            </button>
          </header>

          <div className="zbSettingsBody">
            {tab === "account" ? (
              <AccountTab
                signedIn={signedIn}
                email={email}
                nickname={nickname}
                defaultChatFolder={defaultChatFolder}
                backendOnline={backendOnline}
                oauthConnections={oauthConnections}
                onSaveNickname={onSaveNickname}
                onStartOAuth={onStartOAuth}
                onRefreshOAuth={onRefreshOAuth}
                onAccountSynced={onAccountSynced}
                onLogout={onLogout}
                onDeleteAccount={onDeleteAccount}
                onChangeDefaultChatFolder={onChangeDefaultChatFolder}
                onGoToBilling={() => setTab("billing")}
                onNotify={onNotify}
              />
            ) : tab === "billing" ? (
              <BillingTab
                backendOnline={backendOnline}
                signedIn={signedIn}
                onGoToAccount={() => setTab("account")}
                onNotify={onNotify}
              />
            ) : tab === "skills" ? (
              <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
                <div className="zbCard" style={{ display: "flex", flexDirection: "column", gap: 14 }}>
                  <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 14 }}>
                    <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
                      <span
                        style={{
                          width: 36,
                          height: 36,
                          borderRadius: 10,
                          display: "inline-flex",
                          alignItems: "center",
                          justifyContent: "center",
                          background: computerSkillEnabled ? "var(--accent-soft)" : "var(--bg-surface-2)",
                          color: computerSkillEnabled ? "var(--accent)" : "var(--ink-muted)",
                          border: "1px solid var(--border)",
                          flexShrink: 0,
                        }}
                      >
                        <Monitor size={18} />
                      </span>
                      <div>
                        <strong style={{ fontSize: 14, color: "var(--ink)" }}>Computer Use Skill</strong>
                        <div className="zbMuted" style={{ fontSize: 12.5, marginTop: 2 }}>
                          Allow agents to inspect desktop windows, capture screen previews, and run armed desktop actions.
                        </div>
                      </div>
                    </div>
                    <button
                      type="button"
                      role="switch"
                      aria-checked={computerSkillEnabled}
                      aria-label="Toggle Computer Use Skill"
                      className={`zbSwitch${computerSkillEnabled ? " zbSwitch--on" : ""}`}
                      onClick={onToggleComputerSkill}
                    >
                      <span className="zbSwitchThumb" />
                    </button>
                  </div>
                </div>

                <div className="zbCard" style={{ display: "flex", flexDirection: "column", gap: 14 }}>
                  <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 14 }}>
                    <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
                      <span
                        style={{
                          width: 36,
                          height: 36,
                          borderRadius: 10,
                          display: "inline-flex",
                          alignItems: "center",
                          justifyContent: "center",
                          background: browserSkillEnabled ? "var(--accent-soft)" : "var(--bg-surface-2)",
                          color: browserSkillEnabled ? "var(--accent)" : "var(--ink-muted)",
                          border: "1px solid var(--border)",
                          flexShrink: 0,
                        }}
                      >
                        <Globe size={18} />
                      </span>
                      <div>
                        <strong style={{ fontSize: 14, color: "var(--ink)" }}>Browser Skill</strong>
                        <div className="zbMuted" style={{ fontSize: 12.5, marginTop: 2 }}>
                          Allow agents to navigate live pages, inspect DOM elements, capture screenshots, and audit network/console logs.
                        </div>
                      </div>
                    </div>
                    <button
                      type="button"
                      role="switch"
                      aria-checked={browserSkillEnabled}
                      aria-label="Toggle Browser Skill"
                      className={`zbSwitch${browserSkillEnabled ? " zbSwitch--on" : ""}`}
                      onClick={onToggleBrowserSkill}
                    >
                      <span className="zbSwitchThumb" />
                    </button>
                  </div>
                </div>
              </div>
            ) : null}

            {tab === "api-keys" ? (
              <ModelsTab
                backendOnline={backendOnline}
                signedIn={signedIn}
                apiProviders={apiProviders}
                state={providerState}
                onAddApiProvider={onAddApiProvider}
                onUpdateApiProvider={onUpdateApiProvider}
                onDeleteApiProvider={onDeleteApiProvider}
                onGoToAccount={() => setTab("account")}
                onModelCapabilitiesChange={onModelCapabilitiesChange}
                onNotify={onNotify}
              />
            ) : null}

            {tab === "oauth" ? (
              <OAuthTab
                oauthConnections={oauthConnections}
                state={providerState}
                onCompleteOAuthManual={onCompleteOAuthManual}
                onRefreshOAuth={onRefreshOAuth}
              />
            ) : null}

            {tab === "notifications" ? (
              <div className="zbCard" style={{ display: "flex", flexDirection: "column", gap: 16 }}>
                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 12 }}>
                  <div>
                    <strong style={{ fontSize: 14, color: "var(--ink)" }}>Task completion notifications</strong>
                    <div className="zbMuted" style={{ fontSize: 12.5, marginTop: 2 }}>
                      Notify when an agent finishes running a task or background automation.
                    </div>
                  </div>
                  <button
                    type="button"
                    role="switch"
                    aria-checked={notifyOnComplete}
                    aria-label="Toggle task completion notifications"
                    className={`zbSwitch${notifyOnComplete ? " zbSwitch--on" : ""}`}
                    onClick={onToggleNotifyOnComplete}
                  >
                    <span className="zbSwitchThumb" />
                  </button>
                </div>

                <div style={{ height: 1, background: "var(--border)" }} />

                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 12 }}>
                  <div>
                    <strong style={{ fontSize: 14, color: "var(--ink)" }}>Approval request alerts</strong>
                    <div className="zbMuted" style={{ fontSize: 12.5, marginTop: 2 }}>
                      Highlight when an agent pauses waiting for command or desktop approval.
                    </div>
                  </div>
                  <button
                    type="button"
                    role="switch"
                    aria-checked={notifyOnApproval}
                    aria-label="Toggle approval request alerts"
                    className={`zbSwitch${notifyOnApproval ? " zbSwitch--on" : ""}`}
                    onClick={onToggleNotifyOnApproval}
                  >
                    <span className="zbSwitchThumb" />
                  </button>
                </div>

                <div style={{ height: 1, background: "var(--border)" }} />

                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 12 }}>
                  <div>
                    <strong style={{ fontSize: 14, color: "var(--ink)" }}>Notification sound</strong>
                    <div className="zbMuted" style={{ fontSize: 12.5, marginTop: 2 }}>
                      Play a subtle chime when a long-running agent turn completes.
                    </div>
                  </div>
                  <button
                    type="button"
                    role="switch"
                    aria-checked={notifySound}
                    aria-label="Toggle notification sound"
                    className={`zbSwitch${notifySound ? " zbSwitch--on" : ""}`}
                    onClick={onToggleNotifySound}
                  >
                    <span className="zbSwitchThumb" />
                  </button>
                </div>
              </div>
            ) : null}

            {tab === "appearance" && appearance && onSelectThemeMode && onSelectWallpaper && onUpdateAppearance ? (
              <AppearanceTab
                theme={theme}
                appearance={appearance}
                onSelectThemeMode={onSelectThemeMode}
                onSelectWallpaper={onSelectWallpaper}
                onUpdateAppearance={onUpdateAppearance}
              />
            ) : null}

            {tab === "usage" ? (
              <UsageTab backendOnline={backendOnline} />
            ) : null}

            {tab === "updates" ? (
              <UpdatesAndCrashTab backendOnline={backendOnline} />
            ) : null}

            {tab === "archived" ? (
              <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
                <div className="zbCard" style={{ display: "flex", flexDirection: "column", gap: 14 }}>
                  <div className="zbRetentionRow">
                    <div>
                      <strong style={{ fontSize: 13.5, color: "var(--ink)" }}>
                        Auto-archive inactive chats
                      </strong>
                      <div className="zbMuted" style={{ fontSize: 12, marginTop: 2 }}>
                        Automatically move inactive chats to Archived after a set number of days.
                      </div>
                    </div>
                    <div className="zbRetentionControls">
                      <button
                        type="button"
                        className={`zbRetentionPill${autoArchiveDays === null ? " zbRetentionPill--active" : ""}`}
                        onClick={() => onChangeAutoArchiveDays(null)}
                      >
                        None
                      </button>
                      <div className="zbRetentionDaysWrap">
                        <input
                          type="number"
                          min={1}
                          max={3650}
                          className="zbRetentionDaysInput"
                          aria-label="Auto-archive custom days"
                          placeholder="—"
                          value={autoArchiveDays === null ? "" : String(autoArchiveDays)}
                          onChange={(e) => {
                            const raw = e.target.value.trim();
                            if (!raw) {
                              onChangeAutoArchiveDays(null);
                              return;
                            }
                            const n = Math.floor(Number(raw));
                            if (Number.isFinite(n) && n >= 1) {
                              onChangeAutoArchiveDays(Math.min(3650, n));
                            }
                          }}
                        />
                        <span className="zbMuted" style={{ fontSize: 11.5 }}>days</span>
                      </div>
                    </div>
                  </div>

                  <div style={{ height: 1, background: "var(--border)" }} />

                  <div className="zbRetentionRow">
                    <div>
                      <strong style={{ fontSize: 13.5, color: "var(--ink)" }}>
                        Auto-delete archived chats
                      </strong>
                      <div className="zbMuted" style={{ fontSize: 12, marginTop: 2 }}>
                        Permanently delete archived chats after a set number of days.
                      </div>
                    </div>
                    <div className="zbRetentionControls">
                      <button
                        type="button"
                        className={`zbRetentionPill${autoDeleteArchivedDays === null ? " zbRetentionPill--active" : ""}`}
                        onClick={() => onChangeAutoDeleteArchivedDays(null)}
                      >
                        None
                      </button>
                      <div className="zbRetentionDaysWrap">
                        <input
                          type="number"
                          min={1}
                          max={3650}
                          className="zbRetentionDaysInput"
                          aria-label="Auto-delete custom days"
                          placeholder="—"
                          value={autoDeleteArchivedDays === null ? "" : String(autoDeleteArchivedDays)}
                          onChange={(e) => {
                            const raw = e.target.value.trim();
                            if (!raw) {
                              onChangeAutoDeleteArchivedDays(null);
                              return;
                            }
                            const n = Math.floor(Number(raw));
                            if (Number.isFinite(n) && n >= 1) {
                              onChangeAutoDeleteArchivedDays(Math.min(3650, n));
                            }
                          }}
                        />
                        <span className="zbMuted" style={{ fontSize: 11.5 }}>days</span>
                      </div>
                    </div>
                  </div>
                </div>

                <div className="zbCard" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
                {archivedChats.length === 0 && archivedGroupies.length === 0 ? (
                  <div style={{ padding: "26px 12px", textAlign: "center" }}>
                    <Archive size={24} style={{ color: "var(--ink-muted)", marginBottom: 8 }} />
                    <div style={{ fontSize: 14, fontWeight: 500, color: "var(--ink)" }}>
                      No archived items
                    </div>
                    <div className="zbMuted" style={{ fontSize: 12.5, marginTop: 4 }}>
                      Archive any chat or right-click a Groupie folder to store it here.
                    </div>
                  </div>
                ) : (
                  <>
                  {archivedGroupies.map((g) => (
                    <div
                      key={g.id}
                      style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, padding: "10px 12px", borderRadius: 10, background: "var(--bg-surface-2)", border: "1px solid var(--border)" }}
                    >
                      <div style={{ minWidth: 0 }}>
                        <div style={{ fontSize: 13.5, fontWeight: 500, color: "var(--ink)", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                          {g.name}
                        </div>
                        <div className="zbMuted" style={{ fontSize: 12, marginTop: 2 }}>
                          Groupie · {g.workspacePath || g.workspaceName}
                        </div>
                      </div>
                      <div style={{ display: "flex", alignItems: "center", gap: 6, flexShrink: 0 }}>
                        <button type="button" className="zbBtn" style={{ padding: "5px 10px", fontSize: 12 }} onClick={() => onRestoreArchivedGroupie?.(g.id)}>
                          <RotateCcw size={13} /> Restore
                        </button>
                        <button type="button" className="zbRowActionBtn zbRowActionBtn--danger" title={`Permanently delete ${g.name}`} aria-label={`Permanently delete ${g.name}`} onClick={() => onDeleteArchivedGroupie?.(g.id)}>
                          <Trash2 size={14} />
                        </button>
                      </div>
                    </div>
                  ))}
                  {archivedChats.map((chat) => (
                    <div
                      key={chat.id}
                      style={{
                        display: "flex",
                        alignItems: "center",
                        justifyContent: "space-between",
                        gap: 12,
                        padding: "10px 12px",
                        borderRadius: 10,
                        background: "var(--bg-surface-2)",
                        border: "1px solid var(--border)",
                      }}
                    >
                      <div style={{ minWidth: 0 }}>
                        <div
                          style={{
                            fontSize: 13.5,
                            fontWeight: 500,
                            color: "var(--ink)",
                            overflow: "hidden",
                            textOverflow: "ellipsis",
                            whiteSpace: "nowrap",
                          }}
                        >
                          {chat.title}
                        </div>
                        <div className="zbMuted" style={{ fontSize: 12, marginTop: 2 }}>
                          {chat.workspaceName} · {chat.createdAt}
                        </div>
                      </div>
                      <div style={{ display: "flex", alignItems: "center", gap: 6, flexShrink: 0 }}>
                        <button
                          type="button"
                          className="zbBtn"
                          style={{ padding: "5px 10px", fontSize: 12 }}
                          onClick={() => onRestoreArchivedChat(chat.id)}
                        >
                          <RotateCcw size={13} /> Restore
                        </button>
                        <button
                          type="button"
                          className="zbRowActionBtn zbRowActionBtn--danger"
                          title={`Permanently delete ${chat.title}`}
                          aria-label={`Permanently delete ${chat.title}`}
                          onClick={() => onDeleteArchivedChat(chat.id)}
                        >
                          <Trash2 size={14} />
                        </button>
                      </div>
                    </div>
                  ))}
                  </>
                )}
                </div>
              </div>
            ) : null}
          </div>
        </section>
      </div>
    </div>
  );
}
