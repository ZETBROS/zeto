# Contributing to Zeto

Thank you for helping. Zeto is open source: fix a bug, add a skill, improve the docs, or fork it and take it somewhere else. This guide covers what we look for, how to set up, and how a pull request gets in. There is no contributor license agreement to sign.

- [Priorities](#priorities)
- [Before you start: search first](#before-you-start-search-first)
- [Skill, built-in tool, or MCP server?](#skill-built-in-tool-or-mcp-server)
- [Development setup](#development-setup)
- [Tests](#tests)
- [Code rules](#code-rules)
- [Security-sensitive changes](#security-sensitive-changes)
- [Dependencies](#dependencies)
- [Pull requests](#pull-requests)
- [Forking](#forking)
- [License of contributions](#license-of-contributions)

## Priorities

Most wanted first:

1. **Bugs**: crashes, wrong behaviour, lost data.
2. **Cross-platform fixes**: releases have only been published for Windows. Making macOS and Linux work well is very useful.
3. **Security hardening**: see [SECURITY.md](./SECURITY.md). Report vulnerabilities privately, not as a pull request.
4. **Reliability and performance**: error handling, retries, startup time, memory use.
5. **Skills** that many people would use.
6. **Documentation**.
7. **New built-in tools and large features**: please open an issue first.

## Before you start: search first

- Search open and closed issues and pull requests: `gh search issues --repo ZETBROS/zeto "<terms>"` and `gh pr list --repo ZETBROS/zeto --state all --search "<terms>"`.
- Search the code too. The thing you want may already exist.
- If an open pull request covers it, help with that one.
- For anything large, say in an issue that you are working on it.

## Skill, built-in tool, or MCP server?

Pick the smallest of these that does the job.

| Choose | When | Where it lives |
| --- | --- | --- |
| **Skill** | It can be written as instructions that use tools Zeto already has. This is the usual answer. | A `SKILL.md` under `local-skills/<pack>/<slug>/` (optional packs), or `skills/core/<slug>/` (bundled with every install, so the bar is high) |
| **MCP server or plugin** | It wraps a particular product or service, or needs its own dependencies. | Your own repository. Users connect it in Zeto; nothing here has to change. |
| **Built-in tool** | It needs deep integration (permissions, streaming, the app window, the database) and has to behave exactly the same every time. | Rust in `src-tauri/src/`: tool definitions, execution, and permission rules in `permissions.rs` |

Working on skills:

- A core skill is listed in three places that must stay in step: `skills/core/<slug>/SKILL.md`, `src-tauri/src/skills/builtin_core.rs`, and [skills/README.md](./skills/README.md).
- For a local skill, also update [local-skills/README.md](./local-skills/README.md). Keep references one level deep (`references/<name>.md`).
- Skills must pass Skill Guard (`src-tauri/src/skill_guard.rs`) and carry `license: Apache-2.0`.

## Development setup

You need:

- **Node.js 24** and npm
- **Rust stable** (`rustup`)
- The Tauri v2 system dependencies:
  - **Windows:** MSVC Build Tools and the WebView2 Runtime. The GNU toolchain fails to build when the folder path contains spaces.
  - **macOS:** Xcode Command Line Tools (macOS 12.0 or later)
  - **Ubuntu 22.04+:**
    ```bash
    sudo apt-get update && sudo apt-get install -y \
      libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev \
      patchelf libxdo-dev libssl-dev pkg-config
    ```

Fork the repository, clone your fork, then:

```bash
npm ci
npm run tauri:dev
```

The frontend dev server listens on `127.0.0.1:4200` and the Rust API on a random loopback port.

**A build from source uses the same data folder and keychain entry as an installed Zeto.** Point it somewhere else while you work:

```powershell
$env:ZETO_DATA_DIR = "$env:TEMP\zeto-dev"     # PowerShell
```

```bash
export ZETO_DATA_DIR="$(mktemp -d)"           # macOS and Linux
```

To run only the API, without a window: `cargo run --manifest-path src-tauri/Cargo.toml -- --web-only`.

Read [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md) before larger changes.

## Tests

These are the checks in [`.github/workflows/ci.yml`](./.github/workflows/ci.yml), which runs on Ubuntu, macOS and Windows. Run the frontend build first: the Rust build embeds `dist/`.

```bash
npm ci
npm run build          # type check and frontend build
npm test               # frontend unit tests

(cd src-tauri && cargo test --locked --lib)
cargo test --locked --manifest-path zeto-cli/Cargo.toml

node --test packaging/release/verify-updater-signatures.test.mjs
```

Installer tests (offline, with mocks; they install nothing):

```powershell
# Windows PowerShell 5.1; CI also runs it with PowerShell 7 (pwsh)
powershell -NoProfile -ExecutionPolicy Bypass -File packaging/installers/tests/test-install.ps1
```

```bash
# macOS and Linux
sh packaging/installers/tests/test-install.sh
```

CI also fails if any JavaScript file in `dist/assets/` is larger than 500 kB.

- A bug fix comes with a test that fails without it.
- Do not delete or weaken a test to make a change pass.
- Say in the pull request which platforms you tried, and what you could not test.

## Code rules

- **Local first.** State lives in the embedded `redb` database. Do not add database servers or background services.
- **No hard-coded model lists.** Discover models and their capabilities from what the provider reports.
- **Secrets stay encrypted and masked.** Store them through `credentials.rs`, mask them in API responses, and keep them out of backups and logs.
- **New `/api/*` routes require the session token**, unless they are a health check or verify a signed request.
- **File access goes through the permission checks** in `permissions.rs`. Reject path traversal in anything that unpacks or imports.
- **Do not loosen** the content security policy in `tauri.conf.json`, the Tauri capabilities, or CORS without saying why.
- **Say only what is true** in the UI and docs. Label unfinished features (such as ZetBros account sign-in, which is coming soon).
- **No personal data** in code, tests or docs: no real names, email addresses, home folder paths or keys. Use obviously fake values.
- Match the style around your change, and leave unrelated code alone.

## Security-sensitive changes

Say so in the pull request if you touch any of these: API authentication or public routes (`server.rs`), `permissions.rs`, the credential vault, the updater, `install.ps1` or `install.sh`, connectors and webhooks, backup import, Skill Guard, the CSP or capabilities, or the release workflow. Explain what an attacker could try and how your change handles it, and add tests for the refusals.

## Dependencies

- Add one only when the standard library or an existing dependency cannot reasonably do the job, and say why in the pull request.
- It must be maintained and under a license compatible with MIT distribution.
- Commit the lock file change (`package-lock.json`, `src-tauri/Cargo.lock` or `zeto-cli/Cargo.lock`). CI installs with `npm ci` and `--locked`.
- Do not update unrelated packages in the same pull request.
- `zeto-cli` has no third-party dependencies. Keep it that way.

## Pull requests

**Branch names:** `fix/...`, `feat/...`, `docs/...`, `test/...`, `refactor/...` or `chore/...`.

**Commits** follow [Conventional Commits](https://www.conventionalcommits.org/): `type(scope): description`. Types: `fix`, `feat`, `docs`, `test`, `refactor`, `chore`. Scopes are free form, for example `ui`, `backend`, `cli`, `install`, `connectors`, `skills`, `security`, `ci`.

```text
fix(connectors): reject messages from senders outside the allowlist
docs(readme): correct the Linux build dependencies
```

**Process:**

1. Branch from `main` in your fork.
2. Keep one logical change per pull request.
3. Run the [tests](#tests).
4. Update the docs in `docs/` and add a line under `[Unreleased]` in [CHANGELOG.md](./CHANGELOG.md) for anything users will notice.
5. Open a pull request against `main` and fill in the template.
6. A maintainer reviews it. CI has to pass before it is merged.

## Forking

You may fork Zeto and ship your own build under the [license](./LICENSE). Change these first, or your users will be pointed at ZetBros:

| What | Where | Why |
| --- | --- | --- |
| Updater public key and feed | `plugins.updater` in `src-tauri/tauri.conf.json` | Left as they are, your users are offered official ZetBros releases as updates. Make your own key with `npx tauri signer generate`. |
| Fallback feed and expected key ID | `DEFAULT_UPDATER_ENDPOINT` and `EXPECTED_RELEASE_KEY_ID` in `src-tauri/src/updater.rs` | The feed is used when the config names none. A unit test fails if the key ID does not match your key. |
| Feed baked in by the release workflow | Set the repository variable `ZETO_UPDATER_ENDPOINT`, or edit the default in `.github/workflows/release.yml` | The workflow's default is the ZetBros feed, and it **overrides** `tauri.conf.json`. |
| Signing secrets | Your repository's secrets; see [docs/SIGNING-AND-RELEASES.md](./docs/SIGNING-AND-RELEASES.md) | The private updater key is required; OS code signing certificates are optional. |
| App identity | `productName`, `identifier` and `publisher` in `src-tauri/tauri.conf.json`; the `Zeto` data folder name (`db.rs`, `lib.rs`); the `com.zetbros.zeto` keychain service (`credentials_vault.rs`) | Otherwise your build shares data and an install location with official Zeto. |
| Download source | `$Repo` in `install.ps1`, `REPO` in `install.sh` and `zeto-cli/src/main.rs`, and the raw script links | So your installers fetch your releases. |
| Account sign-in | Client ID and URLs in `src-tauri/src/server/account_billing.rs` and `server/desktop_auth.rs` | Use your own OAuth client and service, or remove sign-in. |
| Name and logo | `public/brand/`, `src-tauri/icons/`, the CLI banner | So a fork is not mistaken for an official build. |

Run the [tests](#tests) after changing any of these.

## License of contributions

By contributing, you agree that your contribution is licensed under the [MIT License](./LICENSE). Contributions inside `skills/` and `local-skills/` are licensed under the Apache License 2.0 ([skills/LICENSE](./skills/LICENSE)).
