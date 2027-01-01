# Security Policy

Zeto is an AI agent that runs on your own computer, under your own user account, and can read files, run commands, drive a browser and talk to services you connect. This document says how to report a vulnerability, what Zeto does and does not protect you from, and which reports count as vulnerabilities.

The technical details are in [docs/SECURITY-AND-PRIVACY.md](./docs/SECURITY-AND-PRIVACY.md).

## 1. Reporting a Vulnerability

Report privately through [GitHub Security Advisories](https://github.com/ZETBROS/zeto/security/advisories/new). **Do not** describe a suspected vulnerability in a public issue, discussion or pull request. If that form is not available to you, open an issue that only asks the maintainers for a private way to get in touch, with no details.

**There is no bug bounty.** We are glad to get reports and will credit you, but we cannot pay for them.

A useful report has:

- what an attacker can do, and what they need to have first;
- the file and function, or the API route, that is affected;
- the Zeto version or commit, your operating system and CPU architecture;
- steps or a small proof of concept that reproduce it on the latest release or `main`;
- which item in [In scope](#in-scope) you believe it falls under.

Leave out real API keys, tokens, passwords and private files.

## 2. Trust Model

Zeto is built for **one person on their own machine**. Its trust envelope is everything your user account can reach.

### The boundary is the operating system

**The only real security boundary against a hostile or misled model is the one your operating system enforces.** Zeto does not run the agent in a container or OS sandbox. Shell commands, hooks, MCP servers and terminal sessions are ordinary processes with your rights, and they inherit Zeto's environment.

If you let Zeto work on content you do not trust (web pages, inbound messages, third-party skills or MCP servers) and that matters, run it as a separate OS user, or inside a virtual machine or other isolation that you set up.

### In-process checks are helpful, not boundaries

These reduce accidents and make problems easier to see. A model that is trying, or has been tricked into trying, may get around them.

| Check | What it actually does |
| --- | --- |
| **Sandbox** permission level | Refuses Zeto's file-writing tools, terminal sessions, browser clicks and typing, and desktop control. Shell commands must match a read-only allowlist, checked on the command text. It does **not** restrict what an MCP tool or a lifecycle hook does, and it does not stop network access. |
| **Standard** permission level | Keeps Zeto's file tools inside the workspace. One-off shell commands are screened for system-level and out-of-workspace changes by matching the command text. Terminal (PTY) sessions only have their starting folder checked: what is typed into them is not screened. MCP tools and hooks are not restricted. |
| **Full** permission level | No restrictions, apart from the file tools refusing to overwrite Zeto's own database and program files. |
| Approval cards and Plan mode | Ask you before creating a dedicated agent, acting on a plan, or carrying out an organization proposal. They are **not** a prompt before every command. |
| Skill Guard | Pattern scan that rejects obviously dangerous skill text. Read a skill before you install it. |
| Secret redaction and masking | Keeps known secret shapes out of memory files, crash reports and API responses. It cannot recognise every secret. |

**Sandbox and Standard are not operating-system isolation.**

### Skills, MCP servers, hooks and plugins

Anything you add can act with your rights. The protection is your review before you add it. A malicious third-party skill or server is not a vulnerability in Zeto; a flaw that hides what is being installed, or runs it without your action, is.

### Surfaces that other parties can reach

- **Local API.** Binds to `127.0.0.1` only. In the desktop app every launch creates a random 256-bit token that `/api/*` requests must carry. This keeps web pages and callers without the token out. It does not protect against software already running as you, which can read your files directly. `--web-only` mode prints its token to the terminal.
- **Routes without that token:** `/api/health`, `/api/oauth/callback`, `/api/webhooks/*`, `/api/connectors/*/webhook` and `/api/mobile/*`. Each has its own gate (pending sign-in state, webhook credential, platform signature or shared secret, or pairing token). A workflow webhook whose authentication you set to `none` has no gate. If you expose these with a tunnel or proxy, everyone who can reach the address can try them.
- **Messaging connectors.** The sender allowlist is the authorization, and **an empty allowlist accepts anyone who can message the bot**. Set one before you enable a connector. Incoming messages run with the permission level of the chat they are sent to (the Main Assistant uses Standard, and your home folder counts as the workspace if you have not added one).
- **Paired mobile devices** can send messages to any chat, including a Full access one. Treat the pairing token like a password.

### Secrets at rest

API keys and connector tokens are encrypted in the local database: with Windows DPAPI on Windows, and with AES-256-GCM on macOS and Linux using a key from Keychain or Secret Service (or a `0600` key file if neither is available). This protects a copied database file. It does not protect against programs running as your user.

### Updates and installs

- The in-app updater needs an `https://` feed (plain `http://` only on loopback) and verifies a Minisign signature against the public key built into the app.
- `install.ps1` and `install.sh` refuse to install unless the download matches its entry in the release's `SHA256SUMS`.
- **Releases are not operating-system code signed.** The checksum comes from the same release as the download, so it catches corruption or a swapped file, but does not prove who built it.

## 3. Scope

### In scope

- A web page, another user, or a process without the session token using the local API, or the token leaking somewhere it can be picked up.
- A public route or webhook accepting a request that its gate should have rejected.
- A sender who is not on a configured allowlist, or an unpaired device, getting Zeto to act or reply.
- Stored secrets ending up in logs, backups, crash reports or API responses, or being sent anywhere other than the service they belong to.
- Content that Zeto only displays or imports (a web page, message, document, backup archive) running code in the app window, writing outside the intended folders, or enabling something that runs commands, without the user choosing it.
- The updater or install scripts installing a file that fails the signature or checksum checks they claim to make.
- Zeto doing something this policy says it does not.

### Out of scope

These are not handled as vulnerabilities. Most are still welcome as normal issues or pull requests.

- Getting around a permission level, command screening, Skill Guard, redaction, Plan mode or an approval card by what the model writes or runs.
- Prompt injection on its own, without one of the in-scope outcomes.
- What a Full access chat, or a skill, MCP server, hook or plugin that you added, is able to do.
- Attacks that need code already running as your user or as an administrator.
- Your own configuration: an empty connector allowlist, a webhook set to `none`, or exposing the local API to a network.
- The lack of operating-system code signing, and the warnings it causes.
- Forks and modified builds, and problems only in a dependency that Zeto does not reach (report those upstream).

## 4. Disclosure

- We ask for **90 days** from your report, or until a fix is released, whichever comes first, before you publish.
- We discuss the report in the advisory thread.
- Reporters are credited in the release notes unless they prefer not to be.

## Supported Versions

| Version | Security fixes |
| --- | --- |
| The [latest release](https://github.com/ZETBROS/zeto/releases/latest) and `main` | Yes |
| Older releases | No; please update first |

## Maintainer Release Checklist

1. Keep the updater private key (`TAURI_SIGNING_PRIVATE_KEY`) out of the repository and backed up; the public key in `src-tauri/tauri.conf.json` must match it.
2. Publish `SHA256SUMS` with every release's installers.
3. Operating-system code signing is optional (paid certificates); see [docs/SIGNING-AND-RELEASES.md](./docs/SIGNING-AND-RELEASES.md).
4. If you set `ZETO_CRASH_REPORT_ENDPOINT`, decide how reports are stored and deleted first.
5. Keep ZetBros account sign-in and credits marked **Coming soon** until they have had their own security review.
