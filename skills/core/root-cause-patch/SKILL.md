---
name: root-cause-patch
description: >-
  Reproduces bugs, isolates root cause, and ships minimal fixes with regression tests.
  Use when investigating runtime crashes, failing tests, stack traces, or regressions where code must be fixed.
  Do NOT use when running read-only audits without edits (readonly-code-review), restructuring working code (safe-restructure), triaging remote CI logs (gh-pr-ci-triage), or verifying live browser DOM/network state (live-browser-qa).
license: Apache-2.0
metadata:
  layer: "core"
  version: "1.0.0"
  owner: "zeto-core"
---

# Root-Cause Patching

## Non-Negotiable Guardrails (Compaction-Safe Top Block)

1. **Never** modify, weaken, or skip existing test assertions to match buggy behavior (because oracle tampering hides real defects behind green exit codes); **instead** fix the implementation or escalate explicitly if the test contradicts the specification.
2. **Never** edit production code before reproducing the defect locally (because shotgun patches from an error string miss actual state); **instead** capture a failing minimal reproduction or unit test first.
3. **Never** suppress errors with silent catch blocks or broad fallback defaults (because hiding stack traces corrupts downstream state silently); **instead** propagate or handle the exact root-cause failure mode.
4. **Never** hypothesize solely from the final error line (because the top frame often masks an earlier state mutation or config mismatch); **instead** trace data flow back to the originating mutation with logs, breakpoints, or minimal instrumentation.
5. **Never** refactor or reformat untouched adjacent code during a bugfix (because drive-by edits inflate diffs and introduce secondary regressions); **instead** keep the diff strictly surgical to the root cause and its regression test.
6. **Never** stop after patching one call site (because sibling sites often share the same flawed assumption); **instead** grep the repository for matching patterns across the module.

## Routing Boundaries

- **Use when**: Investigating a reproducible bug, runtime crash, failing test, stack trace, or regression where the goal is isolating root cause and shipping a minimal verified fix.
- **Do NOT use when**: Read-only analysis without modifying files (`readonly-code-review`), behavior-preserving multi-file restructuring or library upgrades (`safe-restructure`), remote GitHub Actions log triage (`gh-pr-ci-triage`), live web UI/hydration/network checks (`live-browser-qa`), or profiling slow working code (`profile-and-trim`).

## Workflow

1. **Reproduce & Capture**: Run the exact failing command or input and record raw stdout, stderr, and exit code.
2. **Isolate Root Cause**: Inspect the full stack trace, recent `git log`/`git bisect`, and upstream data flow until the exact faulty state transition is confirmed.
3. **Lock With Regression Test**: Write a focused test that fails on the current code for the right reason before changing production code.
4. **Apply Surgical Fix**: Make the smallest root-cause edit, check sibling call sites via grep, and strip any temporary debug logging.
5. **Verify Suite & Diff**: Run the new regression test plus the affected test suite and inspect `git diff --stat`.

## Mandatory Verification Gate

Do not declare completion until all checks below pass with observed output:

- [ ] Before-fix failing output and after-fix passing output captured for the new regression test.
- [ ] Affected module test suite and typecheck pass after the final edit (with zero weakened assertions).
- [ ] `git diff --stat` confirms zero unrelated refactors, formatting churn, or leftover debug instrumentation.

## Tool Coverage

- **Free**: `git bisect`, `pytest`, `jest`/`vitest`, `go test`, `cargo test`, `gdb`/`lldb`, `pdb`, `delve`, `node --inspect`.
- **Commercial**: JetBrains Debugger, Sentry/Datadog stack-trace inspection (read-only).
