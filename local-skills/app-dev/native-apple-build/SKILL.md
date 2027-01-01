---
name: native-apple-build
description: >-
  Builds native iOS, iPadOS, macOS, watchOS, and visionOS apps with Swift 6, SwiftUI, xcodebuild, simctl, signing, and PrivacyInfo.xcprivacy.
  Use when writing Swift/SwiftUI/UIKit/AppKit apps, fixing Swift 6 concurrency, managing SwiftPM/CocoaPods, or preparing App Store bundles.
  Do NOT use when building cross-platform Flutter/RN/Tauri apps (multiplatform-app-build) or native Android apps (native-android-build).
license: Apache-2.0
compatibility: "Requires macOS with Xcode command line tools (xcodebuild, xcrun simctl) for builds"
metadata:
  layer: "app-dev"
  version: "1.0.0"
  owner: "zeto-core"
---

# Native Apple Platforms Development

## Non-Negotiable Guardrails (Compaction-Safe Top Block)

1. **Never** emit deprecated SwiftUI APIs like `NavigationView` (deprecated iOS 16+) or `.foregroundColor()` (deprecated iOS 17+) on modern targets (because deprecated navigation/theming APIs break layout behavior); **instead** use `NavigationStack`/`NavigationSplitView`, `.foregroundStyle()`, and `@Observable` on iOS 17+.
2. **Never** silence Swift 6 strict concurrency errors with blanket `@unchecked Sendable` or `nonisolated(unsafe)` (because unchecked escapes reintroduce data races that Swift 6 language mode enforces as compile errors); **instead** isolate UI state with `@MainActor`, prefer value types/actors, and audit GCD closures.
3. **Never** set `CODE_SIGNING_ALLOWED=NO` to "fix" physical-device or release archive signing errors (because disabling signing masks missing certificates, profiles, team IDs, or `.xcconfig` overrides and is valid only for unsigned Simulator CI compilation); **instead** inspect `xcodebuild -showBuildSettings` and `security find-identity -v -p codesigning`.
4. **Never** place `PrivacyInfo.xcprivacy` at a repo root or XCFramework container root outside target resources/platform slices (because Xcode silently omits misplaced privacy manifests from the Privacy Report, causing App Store rejection); **instead** bundle inside SwiftPM target `resources:` or each XCFramework slice and verify inside the built `.xcarchive`/`.app`.
5. **Never** build `.xcodeproj` when a CocoaPods `.xcworkspace` exists, and never claim device/App Store readiness from a Simulator-only build (because `.xcodeproj` drops Pods linking and Simulator skips arm64 signing and hardware entitlements); **instead** build `.xcworkspace` and explicitly state Simulator vs. signed Device status.
6. **Never** use `@ObservedObject` for a model created and owned by the view itself or mutate UI state off `@MainActor` (because parent redraws reset `@ObservedObject` and background mutations crash UI frameworks); **instead** use `@StateObject` (or `@State` with `@Observable`) and isolate UI updates on `@MainActor`.

## Routing Boundaries

- **Use when**: Native iOS, iPadOS, macOS, watchOS, or visionOS engineering in Swift/SwiftUI/UIKit/AppKit, SwiftPM/CocoaPods, `xcodebuild`/`simctl`, code signing, and App Store compliance.
- **Do NOT use when**: Cross-platform Flutter/RN/Tauri/Electron (`multiplatform-app-build`) or native Android (`native-android-build`).

## Workflow

1. **Inspect Project Setup**: Check deployment targets, Swift language mode (5 vs. 6), `.xcworkspace` vs. `.xcodeproj`, and `.xcconfig` settings.
2. **Implement Modern Swift/SwiftUI**: Write actor-isolated Swift 6 code with current SwiftUI APIs and Required Reason API declarations.
3. **Build & Test**: Run `xcodebuild -scheme <Scheme> -destination 'platform=iOS Simulator,...' test` (passing `-workspace` when present).
4. **Audit Signing & Privacy Bundle**: Inspect `xcodebuild -showBuildSettings` and confirm `PrivacyInfo.xcprivacy` exists inside built artifacts (`find <archive> -name '*.xcprivacy'`).
5. **Verify Entitlements & Plist**: Check `Info.plist` usage descriptions and explicitly separate Simulator vs. signed Device verification in the summary.

## Mandatory Verification Gate

Do not declare completion until all checks below pass with observed output:

- [ ] `xcodebuild test` passes with zero Swift 6 concurrency errors.
- [ ] `PrivacyInfo.xcprivacy` verified inside the built `.app`/`.xcarchive` when Required Reason APIs are used.
- [ ] Report clearly separates unsigned Simulator verification from signed physical-device/archive status.

## Tool Coverage

- **Free**: Xcode, `xcodebuild`, `xcrun simctl`, SwiftPM, Instruments, SwiftLint, SwiftFormat.
- **Commercial**: Apple Developer Program, Xcode Cloud, Fastlane/Match, TestFlight, RevenueCat.
