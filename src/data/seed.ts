import type {
  ApiProviderItem,
  AssistantProfile,
  AutomationItem,
  ChatItem,
  GroupieProject,
  MemoryEntry,
  ModelRoutingConfig,
  OAuthConnectionItem,
  PluginItem,
  PowerShellTab,
} from "../types";

export const AVAILABLE_MODELS: readonly {
  readonly id: string;
  readonly label: string;
  readonly hint: string;
}[] = [];

export const INITIAL_GROUPIES: readonly GroupieProject[] = [];

export const INITIAL_CHATS: readonly ChatItem[] = [];

export const INITIAL_HEAD_AGENT_MEMORIES: readonly MemoryEntry[] = [];

export const INITIAL_ASSISTANT_PROFILE: AssistantProfile = {
  name: "Zeto",
  modelId: "",
  reasoning: "medium",
  instructions:
    "You are Zeto, a concise local-first operator assistant. Respect operator approval gates and user instructions.",
  mode: "goal",
  voiceId: "juniper",
  messages: [],
};

export const INITIAL_AUTOMATIONS: readonly AutomationItem[] = [];

export const INITIAL_PLUGINS: readonly PluginItem[] = [];

export const INITIAL_API_PROVIDERS: readonly ApiProviderItem[] = [
  {
    id: "prov-anthropic",
    name: "Anthropic Claude API",
    provider: "anthropic",
    maskedKey: "Not configured",
    endpoint: "https://api.anthropic.com/v1",
    models: [],
    status: "unconfigured",
    latencyLabel: "Not configured",
  },
  {
    id: "prov-openai",
    name: "OpenAI API",
    provider: "openai",
    maskedKey: "Not configured",
    endpoint: "https://api.openai.com/v1",
    models: [],
    status: "unconfigured",
    latencyLabel: "Not configured",
  },
  {
    id: "prov-gemini",
    name: "Google Gemini API",
    provider: "gemini",
    maskedKey: "Not configured",
    endpoint: "https://generativelanguage.googleapis.com/v1beta",
    models: [],
    status: "unconfigured",
    latencyLabel: "Not configured",
  },
  {
    id: "prov-deepseek",
    name: "DeepSeek API",
    provider: "deepseek",
    maskedKey: "Not configured",
    endpoint: "https://api.deepseek.com/v1",
    models: [],
    status: "unconfigured",
    latencyLabel: "Not configured",
  },
  {
    id: "prov-ollama",
    name: "Local",
    provider: "ollama",
    maskedKey: "Local",
    endpoint: "http://127.0.0.1:11434/v1",
    models: [],
    status: "local",
    latencyLabel: "Local",
  },
  {
    id: "prov-grok",
    name: "xAI Grok API",
    provider: "grok",
    maskedKey: "Not configured",
    endpoint: "https://api.x.ai/v1",
    models: [],
    status: "unconfigured",
    latencyLabel: "Not configured",
  },
];

export const INITIAL_OAUTH_CONNECTIONS: readonly OAuthConnectionItem[] = [];

export const INITIAL_MODEL_ROUTING: ModelRoutingConfig = {
  headAgent: "",
  powershellEngineer: "",
  browserOperator: "",
  fastCompaction: "",
};

export const INITIAL_POWERSHELL_TABS: readonly PowerShellTab[] = [
  {
    id: "ps-1",
    title: "PS 1: terminal",
    cwd: "",
    lines: [],
  },
];
