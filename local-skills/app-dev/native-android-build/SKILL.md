---
name: native-android-build
description: >-
  Builds native Android apps with Kotlin, Jetpack Compose, Gradle/AGP, ADB, and Google Play 16 KB page-size compliance.
  Use when authoring Android Kotlin/Compose features, debugging Gradle builds, configuring insets/ViewModels, or auditing .so alignment.
  Do NOT use when building shared Flutter/React Native/Tauri apps (multiplatform-app-build) or native iOS/macOS apps (native-apple-build).
license: Apache-2.0
compatibility: "Requires Android SDK, Gradle wrapper, and adb/llvm-objdump for native verification"
metadata:
  layer: "app-dev"
  version: "1.0.0"
  owner: "zeto-core"
---

# Native Android Development

## Non-Negotiable Guardrails (Compaction-Safe Top Block)

1. **Never** mix Jetpack Compose artifact versions manually or emit deprecated modifiers like `Modifier.onFirstVisible()` (because mismatched BOM/AGP/`compileSdk` combinations break compilation and Compose 1.12+ replaced legacy visibility modifiers with `onVisibilityChanged()`); **instead** pin a single Compose BOM in `gradle/libs.versions.toml` and verify AGP and `compileSdk` alignment.
2. **Never** assume a Kotlin-only Android repo is automatically 16 KB page-size compliant (because transitive analytics, DB, or media SDKs bundle native `.so` files that crash on 16 KB devices and fail Play checks); **instead** audit built APK/AAB `lib/` `.so` alignments via `llvm-objdump` (`2**14`), require NDK r28+/AGP 8.5.1+, and test on a 16 KB emulator (`adb shell getconf PAGE_SIZE` = `16384`).
3. **Never** rely on legacy packaging tricks or 16 KB backcompat mode to fake compliance (because 4 KB ELF segments still break at runtime); **instead** upgrade or rebuild offending native dependencies at the compiler/NDK level and verify with `zipalign -c -P 16 -v 4`.
4. **Never** perform side effects directly during composition or blindly replace `LaunchedEffect` with keyed `SideEffect` (because state writes during composition trigger infinite recomposition and `SideEffect` timing differs from post-frame coroutine launch); **instead** use the exact Compose effect API matching lifecycle timing.
5. **Never** hardcode status/navigation bar heights or keep critical UI state solely in `remember` (because Android 15+ edge-to-edge clips hardcoded padding and rotation/process death wipes `remember`); **instead** consume `WindowInsets` (`safeDrawing`/`ime`) and hoist state into `ViewModel` + `SavedStateHandle`/`rememberSaveable`.
6. **Never** guess Gradle fixes from truncated terminal summary lines (because root failures sit inside nested task traces); **instead** run `./gradlew <task> --stacktrace` and inspect the exact failing task and dependency tree.

## Routing Boundaries

- **Use when**: Native Android development in Kotlin, Jetpack Compose, Android SDK/NDK, Gradle/AGP, ADB, emulators, and Google Play packaging/compliance.
- **Do NOT use when**: Shared Dart/JS/Rust frameworks (`multiplatform-app-build`) or native Apple platforms (`native-apple-build`).

## Workflow

1. **Inspect Project Manifest**: Read `build.gradle.kts`, `gradle/libs.versions.toml`, `AndroidManifest.xml`, and installed SDK/NDK/AGP versions.
2. **Implement Unidirectional State**: Build `UiState` + `ViewModel` + Compose screens handling `WindowInsets`, configuration changes, and runtime permissions.
3. **Build & Test**: Run `./gradlew assembleDebug`, `./gradlew testDebugUnitTest`, and `./gradlew lintDebug` (plus `connectedDebugAndroidTest` when emulator/device is available).
4. **Audit Native 16 KB Alignment**: When built APK/AAB includes `.so` libraries, verify `llvm-objdump -p` `LOAD` alignment (`2**14`), `zipalign -c -P 16 -v 4`, and 16 KB emulator page size.
5. **Verify Release Shrinking**: Check ProGuard/R8 keep rules with `assembleRelease`/`bundleRelease`.

## Mandatory Verification Gate

Do not declare completion until all checks below pass with observed output:

- [ ] `./gradlew testDebugUnitTest` and `./gradlew lintDebug` pass with exit code `0`.
- [ ] If native `.so` libraries exist, `llvm-objdump` confirms `2**14` alignment and `zipalign -c -P 16 -v 4` passes.
- [ ] Edge-to-edge `WindowInsets` and process-death state survival verified on affected screens.

## Tool Coverage

- **Free**: Android Studio, Kotlin, Jetpack Compose BOM, Gradle/AGP, `adb`, Android Emulator (including 16 KB system images), `llvm-objdump`, `zipalign`, `bundletool`.
- **Commercial**: Firebase Test Lab, Gradle Develocity, Sentry/Bugsnag, Google Play Console.
