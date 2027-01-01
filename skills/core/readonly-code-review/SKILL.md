---
name: readonly-code-review
description: >-
  Performs read-only codebase exploration, PR review, and bug or concurrency hunting with file:line findings.
  Use when auditing code, reviewing diffs, mapping architecture, or hunting edge-case defects without modifying repository files.
  Do NOT use when implementing bugfixes (root-cause-patch), doing OWASP/secret/supply-chain hardening (app-security-hardening), optimizing hotspots (profile-and-trim), or posting remote GitHub reviews (gh-pr-ci-triage).
license: Apache-2.0
metadata:
  layer: "core"
  version: "1.0.0"
  owner: "zeto-core"
---

# Read-Only Code Review

## Non-Negotiable Guardrails (Compaction-Safe Top Block)

1. **Never** edit repository files during a code audit (because action bias turns read-only reviews into unauthorized workspace mutations); **instead** report verified `file:line` evidence and concrete patch recommendations in prose.
2. **Never** cite a file path, symbol, line number, or behavior you did not directly read in the current session (because extrapolating from filenames fabricates false findings); **instead** open and quote exact lines before reporting.
3. **Never** pad an audit with hollow praise or formatting nits (because low-signal comments bury severe defects); **instead** rank findings strictly by severity (`Correctness/Data Loss > Concurrency/State > Maintainability`).
4. **Never** evaluate a diff hunk in isolation (because local hunks hide violated invariants, lock ordering, and upstream validation gaps); **instead** inspect callers, callees, shared state, and tests touching the changed symbols.
5. **Never** emit a "clean" verdict when files were unreadable or static analyzers errored or skipped (because exit `0` on empty scope mimics a pass); **instead** list exact coverage gaps and tool failures explicitly.
6. **Never** stop after tracing the happy path (because real production failures occur on boundaries); **instead** audit null/empty inputs, retry idempotency, race conditions, resource cleanup, encoding/timezone edges, and error propagation.

## Routing Boundaries

- **Use when**: Read-only codebase comprehension, PR or commit review, defect/race/edge-case hunting, or producing a prioritized audit report without changing code.
- **Do NOT use when**: Fixing defects (`root-cause-patch`), threat modeling/authz/secret/dependency security remediation (`app-security-hardening`), performance profiling (`profile-and-trim`), or posting PR comments via `gh` (`gh-pr-ci-triage`).

## Workflow

1. **Scope Target**: Identify the commit range, PR diff, or directory tree and inspect build, lint, and test configs.
2. **Trace Full Context**: Read full implementations plus upstream callers, downstream consumers, and related tests.
3. **Run Read-Only Analyzers**: Execute available static analyzers or linters strictly without auto-fix flags.
4. **Rank Concrete Findings**: Group verified issues by severity with exact `path:line`, quoted code, failure scenario, and minimal recommended fix.
5. **Report Blind Spots**: Explicitly document untested runtime paths, external dependencies, or skipped checks.

## Mandatory Verification Gate

Do not declare completion until all checks below pass with observed output:

- [ ] Every finding cites a verified `path:line`, quoted snippet, concrete failure trigger, and severity tier.
- [ ] Coverage gaps and any failed/skipped read-only checks are stated explicitly.
- [ ] `git status` confirms the working tree is completely untouched.

## Tool Coverage

- **Free**: `rg`, `fd`, `git log`/`git diff`, `semgrep` OSS, `eslint`, `ruff`, `golangci-lint`, `clippy`, LSP/ctags.
- **Commercial**: SonarQube/SonarCloud, CodeRabbit CLI (read-only), Sourcegraph.
