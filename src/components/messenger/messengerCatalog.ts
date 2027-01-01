import type { MessagingConnectorKind } from "../../lib/api";

export type ConnectorTransport = "polling" | "webhook" | "mobile";

export interface ConnectorFieldOption {
  readonly value: string;
  readonly label: string;
}

export interface ConnectorFieldSpec {
  readonly key: string;
  readonly label: string;
  readonly secret?: boolean;
  readonly placeholder: string;
  readonly required?: boolean;
  readonly defaultValue?: string;
  readonly options?: readonly ConnectorFieldOption[];
}

export interface ConnectorCatalogItem {
  readonly kind: MessagingConnectorKind;
  readonly label: string;
  readonly badge: string;
  readonly summary: string;
  readonly freeNote: string;
  readonly docsAnchor: string;
  readonly transport: ConnectorTransport;
  readonly setupSteps: readonly string[];
  readonly fields: readonly ConnectorFieldSpec[];
}

export const CONNECTOR_DOCS_BASE_URL =
  "https://github.com/zetbros/zeto/blob/main/docs/CONNECTORS.md";

// Only connectors that work immediately out of the box via outbound polling
// (no missing mobile app, no custom Discord Gateway relay, and no fixed-port public HTTPS tunnel needed).
export const CONNECTOR_CATALOG: readonly ConnectorCatalogItem[] = [
  {
    kind: "telegram",
    label: "Telegram",
    badge: "Long-poll",
    summary: "Direct Telegram Bot API polling — works behind home NAT with zero port forwarding.",
    freeNote: "Free · No card or paid plan",
    docsAnchor: "telegram",
    transport: "polling",
    setupSteps: [
      "Message @BotFather on Telegram and run /newbot.",
      "Copy the bot token it gives you and paste it below.",
      "Add your Telegram user ID or @username in Allowed Senders to lock it down.",
    ],
    fields: [
      {
        key: "botToken",
        label: "Telegram Bot Token (@BotFather)",
        secret: true,
        required: true,
        placeholder: "123456789:AAH...",
      },
    ],
  },
  {
    kind: "matrix",
    label: "Matrix",
    badge: "Client-Server",
    summary: "Syncs directly with any Matrix homeserver (Element, Synapse, Conduit). Unencrypted rooms only.",
    freeNote: "Free · Open source (matrix.org or self-hosted)",
    docsAnchor: "matrix",
    transport: "polling",
    setupSteps: [
      "Create a bot account on your Matrix homeserver (e.g., matrix.org or self-hosted Synapse).",
      "Copy its access token from Element settings (Help & About) or the login API.",
      "Invite the bot to an unencrypted room and click Start — old backlog is skipped automatically.",
    ],
    fields: [
      {
        key: "homeserverUrl",
        label: "Homeserver URL",
        required: true,
        placeholder: "https://matrix-client.matrix.org",
      },
      {
        key: "accessToken",
        label: "Access Token",
        secret: true,
        required: true,
        placeholder: "syt_...",
      },
    ],
  },
  {
    kind: "zulip",
    label: "Zulip",
    badge: "Event Queue",
    summary: "Real-time Zulip bot using long-polling event queues — no public endpoint needed.",
    freeNote: "Free · Cloud Free plan or self-hosted",
    docsAnchor: "zulip",
    transport: "polling",
    setupSteps: [
      "In Zulip settings, add a new generic bot under Your bots.",
      "Copy the bot email and API key (or download zuliprc).",
      "Enter your Zulip site URL, bot email, and API key, then start the connector.",
    ],
    fields: [
      {
        key: "siteUrl",
        label: "Zulip Site URL",
        required: true,
        placeholder: "https://your-org.zulipchat.com",
      },
      {
        key: "botEmail",
        label: "Bot Email",
        required: true,
        placeholder: "zeto-bot@your-org.zulipchat.com",
      },
      {
        key: "apiKey",
        label: "Bot API Key",
        secret: true,
        required: true,
        placeholder: "Zulip bot API key",
      },
    ],
  },
  {
    kind: "signal",
    label: "Signal",
    badge: "REST Bridge",
    summary: "Connects to a local signal-cli-rest-api container to send and receive Signal messages.",
    freeNote: "Free · Requires local signal-cli-rest-api",
    docsAnchor: "signal",
    transport: "polling",
    setupSteps: [
      "Run signal-cli-rest-api locally (default port 8080) and link or register your number.",
      "Leave the API Base URL as http://127.0.0.1:8080 or point to your instance.",
      "Enter the registered phone number in E.164 format and restrict Allowed Senders.",
    ],
    fields: [
      {
        key: "apiBaseUrl",
        label: "signal-cli REST API URL",
        required: true,
        defaultValue: "http://127.0.0.1:8080",
        placeholder: "http://127.0.0.1:8080",
      },
      {
        key: "phoneNumber",
        label: "Registered Phone Number",
        required: true,
        placeholder: "+15551234567",
      },
    ],
  },
];

// Fallback metadata kept strictly so any previously saved legacy connector row can still be viewed/edited/removed.
const LEGACY_CONNECTOR_META: readonly ConnectorCatalogItem[] = [
  {
    kind: "discord",
    label: "Discord",
    badge: "Bot + Webhook",
    summary: "Requires a custom Discord Gateway relay forwarding to a fixed port + HTTPS tunnel.",
    freeNote: "Free · Requires relay + tunnel",
    docsAnchor: "discord",
    transport: "webhook",
    setupSteps: [
      "Set ZET_OPERATOR_PORT and expose the webhook URL via an HTTPS tunnel.",
      "Forward Discord messages with X-Zeto-Connector-Secret.",
    ],
    fields: [
      { key: "botToken", label: "Discord Bot Token", secret: true, required: true, placeholder: "Bot token" },
      { key: "verifyToken", label: "Webhook Shared Secret", secret: true, required: true, placeholder: "X-Zeto-Connector-Secret" },
    ],
  },
  {
    kind: "slack",
    label: "Slack",
    badge: "Events API",
    summary: "Requires a fixed ZET_OPERATOR_PORT and public HTTPS tunnel for Slack Events API.",
    freeNote: "Free workspace apps (10-app, 90-day history limit)",
    docsAnchor: "slack",
    transport: "webhook",
    setupSteps: [
      "Set ZET_OPERATOR_PORT and expose the webhook URL via an HTTPS tunnel.",
      "Paste the webhook URL into Slack Event Subscriptions.",
    ],
    fields: [
      { key: "botToken", label: "Slack Bot Token (xoxb-…)", secret: true, required: true, placeholder: "xoxb-..." },
      { key: "signingSecret", label: "Slack Signing Secret", secret: true, required: true, placeholder: "For X-Slack-Signature" },
    ],
  },
  {
    kind: "line",
    label: "LINE",
    badge: "Reply API",
    summary: "Requires a fixed ZET_OPERATOR_PORT and public HTTPS tunnel for LINE webhooks.",
    freeNote: "Free tier · Unlimited webhook replies (no push quota used)",
    docsAnchor: "line",
    transport: "webhook",
    setupSteps: [
      "Set ZET_OPERATOR_PORT and expose the webhook URL via an HTTPS tunnel.",
      "Paste the webhook URL into LINE Messaging API settings.",
    ],
    fields: [
      { key: "channelSecret", label: "Channel Secret", secret: true, required: true, placeholder: "For X-Line-Signature HMAC" },
      { key: "channelAccessToken", label: "Channel Access Token", secret: true, required: true, placeholder: "Long-lived Messaging API token" },
    ],
  },
  {
    kind: "mattermost",
    label: "Mattermost",
    badge: "Outgoing Hook",
    summary: "Requires a fixed ZET_OPERATOR_PORT reachable from your Mattermost server.",
    freeNote: "Free · Self-hosted open-source Team Edition",
    docsAnchor: "mattermost",
    transport: "webhook",
    setupSteps: [
      "Set ZET_OPERATOR_PORT and make the webhook URL reachable from Mattermost.",
      "Paste the outgoing webhook verification token below.",
    ],
    fields: [
      { key: "serverUrl", label: "Mattermost Server URL", required: true, placeholder: "https://chat.example.com" },
      { key: "botToken", label: "Bot Access Token", secret: true, required: true, placeholder: "Personal / bot access token" },
      { key: "webhookToken", label: "Outgoing Webhook Token", secret: true, required: true, placeholder: "Webhook verification token" },
    ],
  },
  {
    kind: "mobile_companion",
    label: "Mobile App (Android / iOS)",
    badge: "Device Pair",
    summary: "Companion app not shipped yet; backend API listens on localhost only unless proxied.",
    freeNote: "Requires proxy / LAN exposure + companion client",
    docsAnchor: "mobile-companion",
    transport: "mobile",
    setupSteps: [
      "Enter a remote relay URL and copy the one-time pairing JSON payload.",
    ],
    fields: [
      {
        key: "platform",
        label: "Mobile OS",
        defaultValue: "any",
        placeholder: "Android & iOS",
        options: [
          { value: "any", label: "Android & iOS" },
          { value: "android", label: "Android" },
          { value: "ios", label: "Apple iOS" },
        ],
      },
      { key: "relayUrl", label: "Remote Relay / Tailscale URL (optional)", placeholder: "https://my-pc.tailnet.ts.net" },
    ],
  },
];

export function getCatalogItem(kind: MessagingConnectorKind): ConnectorCatalogItem {
  return (
    CONNECTOR_CATALOG.find((item) => item.kind === kind) ??
    LEGACY_CONNECTOR_META.find((item) => item.kind === kind) ??
    CONNECTOR_CATALOG[0]
  );
}
