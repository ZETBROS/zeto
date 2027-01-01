import { apiFetch } from "./apiClient";
import type { ModelCapabilityItem, OAuthConnectionItem } from "../../types";

export const DEFAULT_ACCOUNT_ORIGIN = "https://zeto.zetbros.com";
export const DASHBOARD_CREDITS_URL = "https://zeto.zetbros.com/dashboard?tab=credits";

export interface CreditPack {
  readonly id: string;
  readonly label: string;
  readonly credits: number;
  readonly priceUsd: number;
  readonly amountUsd: number;
  readonly bonusPct?: number;
  readonly popular?: boolean;
}

export interface CreditOrder {
  readonly id?: string;
  readonly credits?: number;
  readonly priceUsd?: number;
  readonly status?: string;
  readonly createdAt?: string;
}

export interface ZetBrosModelItem {
  readonly id: string;
  readonly displayName: string;
  readonly provider: string;
  readonly providerLabel: string;
  readonly contextLength?: number | null;
  readonly supportsVision?: boolean | null;
}

export interface ZetBrosUsageByModel {
  readonly model: string;
  readonly provider?: string;
  readonly requests: number;
  readonly credits: number;
}

export interface ZetBrosUsageSummary {
  readonly range?: string;
  readonly totalCredits?: number;
  readonly totalEvents?: number;
  readonly totalInputTokens?: number;
  readonly totalOutputTokens?: number;
  readonly topModel?: string | null;
  readonly byModel?: readonly ZetBrosUsageByModel[];
  readonly recentEvents?: readonly Record<string, unknown>[];
}

export interface RemoteCreditsSummary {
  readonly balanceCredits: number | null;
  readonly balanceMicroCredits: number | null;
  readonly currency: string;
}

export interface AutoTopUpConfig {
  readonly enabled: boolean;
  readonly thresholdUsd: number;
  readonly amountUsd: number;
  readonly monthlyCapUsd: number | null;
  readonly updatedAt?: string;
}

export interface AccountBillingResponse {
  readonly ok: boolean;
  readonly accountOrigin: string;
  readonly linked: boolean;
  readonly signedIn: boolean;
  readonly email: string;
  readonly handle: string;
  readonly displayName: string;
  readonly deviceId: string;
  readonly deviceName: string;
  readonly expiresAt: string;
  readonly onboardingCompleted: boolean;
  readonly buyCreditsUrl: string;
  readonly billingPortalUrl: string;
  readonly buyPageConfigured: boolean;
  readonly stripeEnabled: boolean;
  readonly creditPacks: readonly CreditPack[];
  readonly orders: readonly CreditOrder[];
  readonly batches: readonly Record<string, unknown>[];
  readonly credits: RemoteCreditsSummary;
  readonly usage: ZetBrosUsageSummary;
  readonly models: readonly ZetBrosModelItem[];
  readonly selectedModel: string;
  readonly selectedModelIds?: readonly string[];
  readonly lastSyncAt: string;
  readonly lastSyncStatus: "not_connected" | "pending" | "synced" | "unavailable" | string;
  readonly lastSyncError: string;
  readonly autoTopUp: AutoTopUpConfig;
}

export interface DesktopLoginStartResponse {
  readonly ok: boolean;
  readonly connectUrl: string;
  readonly port: number;
  readonly deviceName: string;
  readonly expiresInSecs: number;
}

export interface DesktopLoginStatusResponse {
  readonly ok: boolean;
  readonly state: "idle" | "waiting" | "exchanging" | "connected" | "expired" | "error" | string;
  readonly connectUrl: string;
  readonly port: number;
  readonly deviceName: string;
  readonly error: string;
  readonly signedIn: boolean;
  readonly email: string;
  readonly billing: AccountBillingResponse;
}

export interface AccountSyncResponse {
  readonly ok: boolean;
  readonly account: {
    readonly email?: string;
    readonly nickname?: string;
    readonly signedIn?: boolean;
  };
  readonly billing: AccountBillingResponse;
  readonly connections: readonly OAuthConnectionItem[];
}

export const billingApi = {
  getBilling: () => apiFetch<AccountBillingResponse>("/api/billing"),
  updateAutoTopUp: (patch: {
    readonly enabled: boolean;
    readonly thresholdUsd: number;
    readonly amountUsd: number;
    readonly monthlyCapUsd: number | null;
  }) =>
    apiFetch<{
      readonly ok: boolean;
      readonly autoTopUp: AutoTopUpConfig;
      readonly syncedToRemote: boolean;
    }>("/api/billing/auto-topup", {
      method: "PATCH",
      body: patch,
    }),
  startDesktopLogin: () =>
    apiFetch<DesktopLoginStartResponse>("/api/account/zetbros/login/start", {
      method: "POST",
      body: {},
    }),
  cancelDesktopLogin: () =>
    apiFetch<{ readonly ok: boolean; readonly state: string }>("/api/account/zetbros/login/cancel", {
      method: "POST",
      body: {},
    }),
  getDesktopLoginStatus: () =>
    apiFetch<DesktopLoginStatusResponse>("/api/account/zetbros/login/status"),
  syncZetBrosAccount: () =>
    apiFetch<AccountSyncResponse>("/api/account/zetbros/sync", {
      method: "POST",
      body: {},
    }),
  getZetBrosModels: () =>
    apiFetch<{
      readonly ok: boolean;
      readonly signedIn: boolean;
      readonly selectedModel: string;
      readonly selectedModelIds: readonly string[];
      readonly models: readonly ZetBrosModelItem[];
      readonly lastSyncAt: string;
    }>("/api/account/zetbros/models"),
  saveSelectedZetBrosModels: (selectedModelIds: readonly string[]) =>
    apiFetch<{
      readonly ok: boolean;
      readonly selectedModelIds: readonly string[];
      readonly modelCapabilities: readonly ModelCapabilityItem[];
    }>("/api/account/zetbros/models/selection", {
      method: "PATCH",
      body: { selectedModelIds },
    }),
  logoutDesktopAccount: () =>
    apiFetch<AccountSyncResponse>("/api/account/zetbros/logout", {
      method: "POST",
      body: {},
    }),
};

export function openExternalUrl(url: string): void {
  const w = window as unknown as {
    zetoDesktop?: { readonly openExternal?: (u: string) => Promise<boolean> };
    zetbrosWindow?: { readonly openExternal?: (u: string) => Promise<boolean> };
  };
  const fn = w.zetoDesktop?.openExternal ?? w.zetbrosWindow?.openExternal;
  if (typeof fn === "function") {
    void fn(url);
  } else {
    window.open(url, "_blank", "noopener,noreferrer");
  }
}
