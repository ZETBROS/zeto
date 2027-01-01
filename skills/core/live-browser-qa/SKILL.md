---
name: live-browser-qa
description: >-
  Verifies live web UI flows, DOM/accessibility state, console/network errors, and responsive visuals in a real browser.
  Use when testing E2E user journeys, checking hydration/console/network cleanliness, inspecting desktop and mobile layouts, or diagnosing blocked browser pages.
  Do NOT use when writing frontend components (web-frontend-craft), creating design systems or Figma specs (interface-systems-ux), or running unit/API tests without a browser (root-cause-patch).
license: Apache-2.0
metadata:
  layer: "core"
  version: "1.0.0"
  owner: "zeto-core"
---

# Live Browser QA

## Non-Negotiable Guardrails (Compaction-Safe Top Block)

1. **Never** declare a web page healthy from HTTP 200 or a green build alone (because React hydration errors and async client loops pass compilers while spamming console errors and duplicate requests); **instead** assert zero uncaught console/page errors, zero unexpected 4xx/5xx network responses, and clean DOM hydration.
2. **Never** rely on brittle `nth-child` CSS/XPath selectors or fixed `sleep()` waits (because dynamic rendering and layout edits make them flake); **instead** locate elements by accessible role, label, or `data-testid` and wait on explicit DOM or network predicates.
3. **Never** guess blindly when a target site blocks automation (because anti-bot defenses act across four layers: IP reputation, fingerprint, rate/quota, and behavior timing); **instead** isolate the blocking layer in order and escalate cleanly for human handoff on CAPTCHA, WAF, or MFA gates.
4. **Never** reuse stale tokens, OTPs, or auth assumptions across browser resets or rebuilds (because sessions expire and live codes invalidate); **instead** re-verify auth state and re-read live page values immediately before submission.
5. **Never** test exclusively at a single desktop viewport (because mobile layouts expose hidden navigation, clipped controls, and click-blocking overlays); **instead** verify key flows at both desktop and mobile (`375px`) viewports and dismiss blocking banners/modals explicitly.
6. **Never** click irreversible external submit, delete, payment, or account-mutating actions autonomously (because live browser writes cannot be rolled back); **instead** pause with a screenshot and state summary for explicit user confirmation.

## Routing Boundaries

- **Use when**: Live headless or interactive browser E2E verification, DOM/a11y tree inspection, console/network error audits, responsive screenshot checks, and auth/block diagnostics.
- **Do NOT use when**: Authoring React/Next/Vite/CSS code (`web-frontend-craft`), creating design tokens or Figma handoffs (`interface-systems-ux`), or running pure unit/backend tests (`root-cause-patch`).

## Workflow

1. **Confirm Target & Baseline**: Verify dev server or target URL readiness and capture clean initial viewport and auth state.
2. **Drive Real User Flow**: Interact using accessible role/label/testid selectors with explicit state or network waits.
3. **Audit Runtime Telemetry**: Collect browser console messages, uncaught page errors, failed network calls, and desktop + `375px` mobile screenshots.
4. **Handle Blocks Cleanly**: If gated by CAPTCHA, WAF, or MFA, diagnose which layer triggered and request human handoff instead of looping.
5. **Confirm End State**: Assert final DOM state, persistence across reload when relevant, and close temporary tabs/sessions cleanly.

## Mandatory Verification Gate

Do not declare completion until all checks below pass with observed output:

- [ ] Console and uncaught page error count verified (`0` uncaught errors, or exact failures reported).
- [ ] Network log audited for unexpected `4xx`/`5xx` or duplicate loop requests.
- [ ] Final screenshot or accessibility-tree snapshot inspected across both desktop and mobile (`375px`) layouts.

## Tool Coverage

- **Free**: Playwright, Chrome DevTools Protocol (CDP), Puppeteer, Lighthouse CLI, `axe-core` (`@axe-core/playwright`), Cypress OSS.
- **Commercial**: BrowserStack, Sauce Labs, Browserbase, Checkly.
