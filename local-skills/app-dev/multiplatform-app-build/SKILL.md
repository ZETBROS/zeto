---
name: multiplatform-app-build
description: >-
  Builds and secures cross-platform apps with Flutter, React Native New Architecture, Electron, Tauri v2, and Capacitor/Skip.
  Use when choosing a shared-codebase framework, building native IPC bridges, hardening desktop/mobile configs, or packaging multi-OS releases.
  Do NOT use when building single-platform native Android (native-android-build), native Apple (native-apple-build), or pure browser web apps (web-frontend-craft).
license: Apache-2.0
metadata:
  layer: "app-dev"
  version: "1.0.0"
  owner: "zeto-core"
---

# Cross-Platform App Development

## Non-Negotiable Guardrails (Compaction-Safe Top Block)

1. **Never** generate legacy React Native JS-bridge modules or unverified pre-0.82 native libraries (because RN 0.82+ is New Architecture-only and RN 0.84+ defaults to Hermes V1, breaking legacy bridges); **instead** target TurboModules/Fabric + Hermes V1 and verify plugin compatibility first.
2. **Never** ship Tauri v2 with wildcard `windows: ["*"]`, unscoped `CommandScope` ACLs, `freezePrototype: false`, or open webview navigation (because permissive capabilities grant global IPC access); **instead** scope capabilities per window/platform in `src-tauri/capabilities/*.json`, enable `freezePrototype`, and allowlist navigation URLs.
3. **Never** set `nodeIntegration: true` or `contextIsolation: false` in Electron `BrowserWindow` (because disabling isolation turns any XSS into immediate host RCE); **instead** enforce `contextIsolation: true`, `nodeIntegration: false`, `sandbox: true`, narrow `preload` bridges, and main-process sender validation.
4. **Never** emit removed Flutter APIs like `MaterialState`, `textScaleFactor`, or v1 Android embeddings (because Flutter 3.22+ removed them and requires Impeller on iOS); **instead** use `WidgetState`, `TextScaler`, declarative Gradle plugins, and run `dart fix`.
5. **Never** promise zero native OS divergence or assume Tauri Linux WebKitGTK matches Chromium/Safari CSS (because native APIs, WebKitGTK CSS support, Android 16 KB `.so`, and iOS privacy manifests still require OS-specific verification); **instead** test every target OS explicitly.
6. **Never** choose a desktop/mobile framework without specifying update mechanics and signing pipelines upfront (because Flutter Desktop lacks a built-in updater, Tauri ships signed full binaries, and Electron can leak `devDependencies`/source maps); **instead** design signing, notarization, and updater channels at architecture time.

## Routing Boundaries

- **Use when**: Flutter, React Native (Expo/CLI), Electron, Tauri v2, Capacitor, or Skip architecture selection, native bridges/IPC, security hardening, and cross-OS packaging.
- **Do NOT use when**: Single-platform native Kotlin/Compose (`native-android-build`), native Swift/SwiftUI (`native-apple-build`), or pure browser web apps (`web-frontend-craft`).

## Workflow

1. **Validate Framework & Manifest**: Inspect `pubspec.yaml`, `package.json`/`app.json`, or `src-tauri/tauri.conf.json` against target OSes, native hardware needs, bundle budgets, and update cadence.
2. **Harden IPC & Capabilities**: Audit Tauri capabilities, Electron `webPreferences`/preload surfaces, and mobile permissions/manifests.
3. **Implement Typed Bridges**: Keep shared UI/business logic clean and validate all IPC/native-bridge payloads on the native side.
4. **Verify Per-OS Quirks**: Test across declared targets (Linux WebKitGTK CSS, Android 16 KB `.so`, iOS `PrivacyInfo.xcprivacy`, Windows installer/code signing).
5. **Dry-Run Packaging & Updates**: Run target release bundle commands and verify artifact cleanliness and update channel configuration.

## Mandatory Verification Gate

Do not declare completion until all checks below pass with observed output:

- [ ] Target OS builds succeed with zero deprecated-API or missing-architecture errors.
- [ ] IPC security config audited (zero `nodeIntegration: true` / `contextIsolation: false` in Electron; zero wildcard windows or unscoped commands in Tauri v2).
- [ ] Native-bridge integration test passes and packaging excludes dev artifacts/secrets.

## Tool Coverage

- **Free**: Flutter 3.x / Dart, React Native 0.84+ / Expo OSS, Electron / `electron-builder`, Tauri v2 / Rust, Capacitor, Skip.
- **Commercial**: Expo EAS Build & Update, Apple/EV Code Signing Certificates, Sentry Mobile/Electron.
