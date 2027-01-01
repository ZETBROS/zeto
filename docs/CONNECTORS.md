# Free Messaging Connectors & Mobile Companion

Zeto connects to **9 free messaging platforms and companion modes** — zero paid API plans, zero per-message fees, and zero credit cards required. Click any connector card in **Messenger** inside Zeto to open the setup popup modal, paste your credentials, and optionally restrict access with **Allowed Senders**.

All connector secrets are encrypted at rest inside Zeto's local `redb` database using the OS vault (Windows DPAPI, macOS Keychain, or Linux Secret Service with an AES-256-GCM fallback).

---

## AI Agent Quick-Reference (Machine-Readable Spec)

If you are an AI assistant helping a user connect Zeto to a messaging app (or configuring Zeto via its local REST API), use this exact schema. Do **not** invent endpoints, field names, or paid connectors.

| `kind` | Label | Transport | Public Endpoint Needed? | Free-Tier Constraint | Required `config` Keys (`*` = encrypted secret) | Inbound Auth Header / Check |
|---|---|---|---|---|---|---|
| `telegram` | Telegram | `polling` | No | Completely free, no card | `botToken*` | Outbound long-poll (`getUpdates`) |
| `discord` | Discord | `webhook` | Yes (for relay ingress) | Completely free, no card | `botToken*`, `verifyToken*` | `X-Zeto-Connector-Secret: <verifyToken>` |
| `slack` | Slack | `webhook` | Yes | Free Slack workspace (10-app, 90-day history limit) | `botToken*`, `signingSecret*` | `X-Slack-Signature` + `X-Slack-Request-Timestamp` (HMAC-SHA256 `v0=`) |
| `line` | LINE | `webhook` | Yes | Free Communication Plan (unlimited free `replyToken` replies; Push API is not used) | `channelSecret*`, `channelAccessToken*` | `X-Line-Signature` (HMAC-SHA256 Base64) |
| `matrix` | Matrix | `polling` | No | Completely free / open source (unencrypted rooms only) | `homeserverUrl`, `accessToken*` | Outbound `/_matrix/client/v3/sync` |
| `zulip` | Zulip | `polling` | No | Free Zulip Cloud plan or self-hosted | `siteUrl`, `botEmail`, `apiKey*` | Outbound event queue polling |
| `mattermost` | Mattermost | `webhook` | Yes (or LAN) | Free self-hosted Team Edition | `serverUrl`, `botToken*`, `webhookToken*` | Body/form `token` == `webhookToken` (constant-time) |
| `signal` | Signal | `polling` | No (local container) | Free open-source `signal-cli-rest-api` | `apiBaseUrl`, `phoneNumber` | Local HTTP poll against `apiBaseUrl` |
| `mobile_companion` | Mobile App (Android / iOS) | `mobile` | Optional (LAN or free Tailscale) | Free local LAN / Tailscale | `platform` (`any` \| `android` \| `ios`), `relayUrl` (optional); `pairToken*` auto-generated | `Authorization: Bearer <pairToken>` |

### Local REST Management Endpoints (Bearer Auth Required)

All management routes require `Authorization: Bearer <session_token>` from the embedded local API server (`http://127.0.0.1:<port>`):

- `GET /api/connectors` — list all configured connectors (secrets masked).
- `POST /api/connectors` — create connector (auto-starts if `enabled: true`).
- `PUT` / `PATCH /api/connectors/{id}` — update connector (omit secret keys to keep existing saved values).
- `DELETE /api/connectors/{id}` — stop task and delete connector.
- `POST /api/connectors/{id}/start` — start polling / mark active.
- `POST /api/connectors/{id}/stop` — stop running connector task.
- `POST /api/connectors/{id}/test` — verify token/credentials against the platform API.

### Webhook URL Pattern (Public — Verified by Platform Signature)

```text
POST http://<your-public-host>/api/connectors/<kind>/<connector_id>/webhook
```

Supported `<kind>` values for webhooks: `discord`, `slack`, `line`, `mattermost`.

> **Tip for Webhook Connectors behind Home NAT:** Use a free HTTPS tunnel such as **Cloudflare Tunnel** (`cloudflared tunnel --url http://127.0.0.1:<port>`) or **Tailscale Funnel** to expose only the webhook path over HTTPS. Polling connectors (`telegram`, `matrix`, `zulip`, `signal`) need **zero** inbound ports or tunnels.

### Generic `POST /api/connectors` Request Body

```json
{
  "kind": "telegram",
  "name": "Personal Telegram",
  "enabled": true,
  "targetChatId": "head-assistant",
  "allowedUsers": ["123456789", "@yourhandle"],
  "rotateToken": false,
  "config": {
    "botToken": "123456789:AAH..."
  }
}
```

### Security Rules for All Connectors
1. **Always set `allowedUsers`** in production. An empty `allowedUsers` list permits any sender who can reach the bot or webhook.
2. **Never commit or paste real bot tokens, signing secrets, or pairing tokens** into Git, screenshots, or crash reports.
3. **Paid connectors are intentionally excluded.** Zeto excludes integrations that require a credit card, paid business billing, or enterprise seat plans (e.g., WhatsApp Business Cloud API, Microsoft Teams, Google Chat).

---

## Step-by-Step Setup Guides

### Telegram
<a id="telegram"></a>

- **Cost:** Free (no card required).
- **Transport:** `polling` (works behind NAT with no tunnel or port forwarding).
- **Target use:** Fastest way to message Zeto from phone or desktop.

**Steps:**
1. Open Telegram and message **`@BotFather`**.
2. Send `/newbot`, choose a display name and a username ending in `bot`.
3. Copy the HTTP API **Bot Token** (`123456789:AAH...`).
4. In Zeto → **Messenger**, click the **Telegram** card to open the setup popup.
5. Paste the token into **Telegram Bot Token (@BotFather)**.
6. In **Allowed Senders**, enter your numeric Telegram user ID (get it from `@userinfobot`) or `@username` (comma-separated if multiple).
7. Leave **Auto-start connector on launch** checked and click **Create Connector**.
8. Click **Test** on the created row — it verifies `GET https://api.telegram.org/bot<token>/getMe` and displays `@<yourbot>`.

**API example:**
```json
{
  "kind": "telegram",
  "name": "Telegram Bot",
  "enabled": true,
  "targetChatId": "head-assistant",
  "allowedUsers": ["123456789"],
  "config": { "botToken": "123456789:AAH..." }
}
```

---

### Discord
<a id="discord"></a>

- **Cost:** Free (no card required).
- **Transport:** `webhook` (bot token for outbound replies + signed relay webhook for inbound messages).

**Steps:**
1. Open the [Discord Developer Portal](https://discord.com/developers/applications) and click **New Application**.
2. Go to **Bot** → **Add Bot** → **Reset Token** and copy the **Bot Token**.
3. Under **OAuth2 → URL Generator**, select `bot`, grant `Send Messages` and `Read Message History`, and invite the bot to your server.
4. Generate a random shared secret string (e.g., 32+ random characters) for **`verifyToken`**.
5. In Zeto → **Messenger**, click **Discord** and enter:
   - **Discord Bot Token** (`botToken`)
   - **Webhook Shared Secret** (`verifyToken`)
   - **Allowed Senders** (Discord numeric user IDs or usernames)
6. Click **Create Connector**, then copy the displayed webhook URL:
   `POST <baseUrl>/api/connectors/discord/<id>/webhook`
7. Configure your Discord relay/gateway forwarder to POST JSON with header `X-Zeto-Connector-Secret: <verifyToken>`:
   ```json
   {
     "senderId": "123456789012345678",
     "senderName": "yourname",
     "channelId": "987654321098765432",
     "text": "Summarize my open tasks"
   }
   ```
8. Click **Test** to verify `GET https://discord.com/api/v10/users/@me`.

---

### Slack
<a id="slack"></a>

- **Cost:** Free on a Slack Free workspace (workspace limits: up to 10 installed apps and 90-day message history).
- **Transport:** `webhook` (Slack Events API, verified with `X-Slack-Signature` HMAC-SHA256).

**Steps:**
1. Go to [Slack API Apps](https://api.slack.com/apps) → **Create New App → From scratch** and select your free workspace.
2. Under **OAuth & Permissions**, add Bot Token Scopes: `chat:write`, `im:history`, `channels:history`, `groups:history` (as needed).
3. Install the app to your workspace and copy the **Bot User OAuth Token** (`xoxb-...`).
4. Under **Basic Information → App Credentials**, copy the **Signing Secret**.
5. In Zeto → **Messenger**, click **Slack**, paste **Slack Bot Token** (`botToken`) and **Slack Signing Secret** (`signingSecret`), set **Allowed Senders** (Slack member IDs like `U01234567`), and click **Create Connector**.
6. Copy the webhook URL shown on the connector row:
   `POST <public-https-url>/api/connectors/slack/<id>/webhook`
7. In Slack → **Event Subscriptions**, enable events, paste the Request URL (Zeto automatically responds to Slack's `url_verification` challenge), and subscribe to bot events (e.g., `message.im`, `message.channels`).
8. Click **Test** to verify `POST https://slack.com/api/auth.test`.

---

### LINE
<a id="line"></a>

- **Cost:** Free on LINE's **Communication Plan** (¥0/month, no credit card).
- **Free reply guarantee:** Zeto uses **only** LINE's `/v2/bot/message/reply` endpoint with the event's single-use `replyToken`. On LINE Official Accounts, webhook replies do **not** count against the monthly 200-message proactive push quota, so inbound Q&A stays free indefinitely. Zeto never calls `/v2/bot/message/push`.
- **Transport:** `webhook` (verified with `X-Line-Signature` HMAC-SHA256 Base64, fail-closed).

**Steps:**
1. Create a free Messaging API channel (Communication Plan) in the [LINE Developers Console](https://developers.line.biz/console/).
2. Under **Basic settings**, copy the **Channel Secret**.
3. Under **Messaging API**, issue a long-lived **Channel Access Token** and toggle **Use webhook** ON (disable Auto-reply messages if you want only Zeto to reply).
4. In Zeto → **Messenger**, click **LINE**, paste **Channel Secret** (`channelSecret`) and **Channel Access Token** (`channelAccessToken`), set **Allowed Senders** (LINE `userId` values starting with `U...`), and click **Create Connector**.
5. Copy the webhook URL shown on the connector row:
   `POST <public-https-url>/api/connectors/line/<id>/webhook`
6. Paste that URL into **Webhook URL** in the LINE Console and click **Verify**.
7. Click **Test** in Zeto to confirm `GET https://api.line.me/v2/bot/info` returns `(free replyToken mode)`.

> **Note:** Single-use `replyToken` values expire quickly, so long-running prompts should be fast or split into concise answers. Up to 5 text bubbles (5,000 chars each) are sent per reply.

---

### Matrix
<a id="matrix"></a>

- **Cost:** Free & open source (use a free `matrix.org` account or self-hosted Synapse / Conduit).
- **Transport:** `polling` (`/_matrix/client/v3/sync`, no public endpoint needed).
- **Important limitation:** Unencrypted rooms only (E2EE room decryption is not enabled).

**Steps:**
1. Register a dedicated bot account on your Matrix homeserver (e.g., `https://matrix-client.matrix.org` or your self-hosted Synapse URL).
2. Log into Element with the bot account → **Settings → Help & About → Access Token** and copy the token (`syt_...`).
3. Invite the bot account into an **unencrypted** room or DM.
4. In Zeto → **Messenger**, click **Matrix**, enter:
   - **Homeserver URL** (`homeserverUrl`)
   - **Access Token** (`accessToken`)
   - **Allowed Senders** (Matrix IDs like `@you:matrix.org`)
5. Click **Create Connector** and **Start** — Zeto skips historical backlog automatically and replies only to new messages.

---

### Zulip
<a id="zulip"></a>

- **Cost:** Free (Zulip Cloud Free plan or self-hosted open-source server).
- **Transport:** `polling` (real-time event queue long-polling, no public endpoint needed).

**Steps:**
1. Open your Zulip organization → **Settings → Your bots → Add a new bot**.
2. Choose **Generic bot**, give it a name, and create it.
3. Copy the **Site URL** (e.g., `https://your-org.zulipchat.com`), **Bot Email**, and **API Key** (from the bot card or `zuliprc`).
4. In Zeto → **Messenger**, click **Zulip**, enter `siteUrl`, `botEmail`, `apiKey`, and **Allowed Senders** (your Zulip email or user ID).
5. Click **Create Connector** and **Start**.

---

### Mattermost
<a id="mattermost"></a>

- **Cost:** Free (self-hosted open-source Mattermost Team Edition).
- **Transport:** `webhook` (Outgoing Webhook verified via constant-time token check).

**Steps:**
1. In Mattermost **System Console → Integrations → Bot Accounts**, create a bot account and copy its **Bot Access Token** (`botToken`).
2. Add the bot to your target channel/team.
3. Go to **Integrations → Outgoing Webhooks → Add Outgoing Webhook**, set the callback URL to the webhook URL shown after saving in Zeto (`POST <host>/api/connectors/mattermost/<id>/webhook`), and copy the generated **Outgoing Webhook Token** (`webhookToken`).
4. In Zeto → **Messenger**, click **Mattermost**, enter `serverUrl`, `botToken`, `webhookToken`, and **Allowed Senders** (Mattermost usernames or user IDs).
5. Save and **Test**. Both JSON and `application/x-www-form-urlencoded` outgoing webhook payloads are accepted.

---

### Signal
<a id="signal"></a>

- **Cost:** Free & open source (runs locally via [`signal-cli-rest-api`](https://github.com/bbernhard/signal-cli-rest-api)).
- **Transport:** `polling` (local HTTP bridge — no public endpoint needed).

**Steps:**
1. Start `signal-cli-rest-api` locally (e.g., Docker on `http://127.0.0.1:8080`) in `normal` or `native` mode.
2. Link or register a Signal phone number in E.164 format (e.g., `+15551234567`).
3. In Zeto → **Messenger**, click **Signal**, confirm **signal-cli REST API URL** (`apiBaseUrl`, default `http://127.0.0.1:8080`), enter **Registered Phone Number** (`phoneNumber`), and set **Allowed Senders** (phone numbers allowed to control Zeto).
4. Click **Create Connector**, **Test**, and **Start**.

---

### Mobile App (Android / iOS)
<a id="mobile-companion"></a>

- **Cost:** Free (works over your local LAN or free [Tailscale](https://tailscale.com/)).
- **Transport:** `mobile` (Bearer pairing token, encrypted at rest).

**Steps:**
1. In Zeto → **Messenger**, click **Mobile App (Android / iOS)**.
2. Choose **Mobile OS** (`any`, `android`, or `ios`).
3. Optionally enter your Tailscale or remote HTTPS URL in **Remote Relay / Tailscale URL** (leave blank to default to `http://127.0.0.1:<api_port>` for LAN/local testing).
4. Click **Create Connector** and copy the **one-time pairing JSON payload** immediately — the raw `pairToken` is encrypted in the OS vault and is never displayed again:
   ```json
   {
     "version": 1,
     "connectorId": "conn-...",
     "deviceName": "Mobile App (Android / iOS)",
     "endpoint": "https://my-pc.tailnet.ts.net",
     "pairToken": "zeto_mob_...",
     "commands": {
       "status": "/api/mobile/status",
       "command": "/api/mobile/command"
     }
   }
   ```
5. To revoke/rotate the token later, click **Edit** on the connector and press **Rotate Pair Token**.

**Mobile API usage:**
- `GET /api/mobile/status` with `Authorization: Bearer <pairToken>`
- `POST /api/mobile/command` with `Authorization: Bearer <pairToken>` and `{ "message": "...", "chatId": "head-assistant" }`

---

## Troubleshooting Connectors

| Symptom | Cause | Fix |
|---|---|---|
| `Test` fails with HTTP `401` / `403` | Wrong or revoked bot token / API key | Regenerate the token in the platform developer console and edit the connector popup. |
| Webhook returns `401 INVALID_SIGNATURE` | Mismatched `signingSecret`, `channelSecret`, `verifyToken`, or `webhookToken` | Re-copy the secret carefully with no trailing spaces; confirm no proxy modifies the raw request body. |
| Incoming messages show `blocked` in log | Sender ID or `@username` is missing from `allowedUsers` | Copy the exact sender ID from the log row into **Allowed Senders** and save. |
| Webhook never reaches Zeto | Localhost `127.0.0.1` is not reachable from the internet | Expose Zeto via a free HTTPS tunnel (Cloudflare Tunnel or Tailscale Funnel), or switch to a polling connector (`telegram`, `matrix`, `zulip`, `signal`). |
| LINE replies fail with expired token | `replyToken` took too long before responding | Keep requests concise or use `telegram` / `discord` / `matrix` for long-running background tasks. |
| Mobile pairing token lost | Raw token is only shown once on creation/rotation | Open **Edit** on the connector and click **Rotate Pair Token**. |

---

## Related Documentation

- [USER-GUIDE.md](./USER-GUIDE.md) — General desktop usage and navigation
- [FEATURES.md](./FEATURES.md) — Overview of all Zeto capabilities
- [API-REFERENCE.md](./API-REFERENCE.md) — Full embedded REST API specification
- [SECURITY-AND-PRIVACY.md](./SECURITY-AND-PRIVACY.md) — OS vault encryption, auth, and webhook verification details
