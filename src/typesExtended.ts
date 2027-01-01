export interface HarnessBridgeStatus {
  readonly ok: boolean;
  readonly connected: boolean;
  readonly url: string;
  readonly endpoint?: string;
  readonly status: number;
  readonly latencyMs: number;
  readonly detail: string;
}

export interface BackendHealthStatus {
  readonly ok: boolean;
  readonly service: string;
  readonly host: string;
  readonly port: number;
  readonly nodeVersion: string;
  readonly dbPath: string;
  readonly shell?: { readonly exe: string; readonly version: string };
  readonly modules?: {
    readonly pluginsMcp: boolean;
    readonly browserSkills: boolean;
    readonly computerSkills: boolean;
  };
  readonly uptimeSec: number;
}

export interface OAuthStartResult {
  readonly ok: boolean;
  readonly connectionId: string;
  readonly authUrl?: string;
  readonly callbackUrl?: string;
  readonly state?: string;
  readonly pkceMethod?: string;
  readonly comingSoon?: boolean;
  readonly requiresClientId?: boolean;
  readonly envVar?: string;
  readonly message?: string;
  readonly connection?: OAuthConnectionItem;
}

export interface ProviderTestResult {
  readonly ok: boolean;
  readonly reachable: boolean;
  readonly latencyMs: number;
  readonly status?: number;
  readonly detail: string;
  readonly provider?: ApiProviderItem;
  readonly providers?: readonly ApiProviderItem[];
  readonly discoveredModels?: readonly string[];
}

export interface ApiProviderItem {
  readonly id: string;
  readonly name: string;
  readonly provider: "openai" | "anthropic" | "gemini" | "grok" | "deepseek" | "ollama";
  readonly maskedKey: string;
  readonly endpoint: string;
  readonly models: readonly string[];
  readonly status: "verified" | "local" | "unconfigured";
  readonly latencyLabel: string;
}

export interface OAuthUsageWindow {
  readonly usedPct: number | null;
  readonly label: string;
  readonly resetAt?: string;
}

export interface OAuthProviderUsage {
  readonly fiveHour: OAuthUsageWindow;
  readonly weekly: OAuthUsageWindow;
  readonly source: "provider" | "unavailable" | "disconnected";
  readonly fetchedAt?: string;
}

export interface OAuthConnectionItem {
  readonly id: string;
  readonly name: string;
  readonly subtitle?: string;
  readonly description?: string;
  readonly connected: boolean;
  readonly comingSoon?: boolean;
  readonly handle?: string;
  readonly scopes: readonly string[];
  readonly usage?: OAuthProviderUsage;
}

export interface PowerShellLine {
  readonly id: string;
  readonly kind: "cmd" | "ok" | "info" | "warn" | "err";
  readonly text: string;
}

export interface PowerShellTab {
  readonly id: string;
  readonly title: string;
  readonly cwd: string;
  readonly lines: readonly PowerShellLine[];
}

export interface ModelRoutingConfig {
  readonly headAgent: string;
  readonly powershellEngineer: string;
  readonly browserOperator: string;
  readonly fastCompaction: string;
}

export interface TtsVoiceInfo {
  readonly id: string;
  readonly name: string;
  readonly gender: string;
  readonly age: string;
  readonly description: string;
  readonly installed: boolean;
}

export interface TtsStatusResponse {
  readonly ok: boolean;
  readonly engine: string;
  readonly license: string;
  readonly installed: boolean;
  readonly downloading: boolean;
  readonly downloadedBytes: number;
  readonly totalBytes: number;
  readonly stage: string;
  readonly error?: string | null;
  readonly activeVoiceId: string;
  readonly voices: readonly TtsVoiceInfo[];
}
