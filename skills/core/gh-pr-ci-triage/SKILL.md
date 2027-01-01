---
name: gh-pr-ci-triage
description: >-
  Executes remote GitHub workflows via gh CLI for PRs, paginated review comments, Actions CI triage, issues, and releases.
  Use when creating or updating pull requests, reading all PR review threads, diagnosing failing GitHub Actions logs, or querying issues/releases.
  Do NOT use when managing local Git branches, rebases, worktrees, or reflog (local-git-ops), or authoring complex multi-stage CI/CD infrastructure from scratch (devops-and-infra).
license: Apache-2.0
compatibility: "Requires GitHub CLI (gh) authenticated for target repository"
metadata:
  layer: "core"
  version: "1.0.0"
  owner: "zeto-core"
---

# GitHub Operations (`gh` CLI)

## Non-Negotiable Guardrails (Compaction-Safe Top Block)

1. **Never** rely solely on `gh pr view --json comments` to check PR feedback (because GitHub splits PR discussion, inline code review comments, and review summaries across three endpoints); **instead** query `pulls/<N>/comments`, `issues/<N>/comments`, and `pulls/<N>/reviews` with `--paginate`.
2. **Never** assume a default `gh` list or API call returns all items (because default pagination caps at 30 entries and silently hides newer comments or failing jobs); **instead** pass `--paginate` on `gh api` calls or explicit `--limit` flags.
3. **Never** assume `GITHUB_TOKEN` has write permissions on fork PRs or new repositories (because default tokens are read-only on fork `pull_request` triggers and restricted in modern defaults); **instead** inspect explicit `permissions:` blocks and fork trigger rules before editing workflows.
4. **Never** propose a CI fix from workflow check titles alone (because check names hide the failing step and exact assertion); **instead** fetch logs with `gh run view <id> --log-failed` and reproduce the failing command locally first.
5. **Never** open a duplicate PR or merge a PR autonomously (because duplicate PRs fragment reviews and unapproved merges bypass human release checks); **instead** check `gh pr view --json number,url,state` first and require explicit user approval plus green required checks before merging.
6. **Never** paste raw tokens, cookies, auth diagnostics, or secret environment variables into PR bodies, comments, or logs (because GitHub threads are persisted and indexed); **instead** redact all sensitive values before posting.

## Routing Boundaries

- **Use when**: Remote GitHub workflows via `gh` CLI—creating/updating PRs, retrieving all PR reviews/comments, triaging failing GitHub Actions runs, managing issues, and inspecting releases.
- **Do NOT use when**: Local-only Git operations (`local-git-ops`), read-only local code review (`readonly-code-review`), or authoring full infrastructure/IaC pipelines (`devops-and-infra`).

## Workflow

1. **Verify Context**: Confirm auth and target repo via `gh auth status`, `gh repo view --json nameWithOwner`, and `git branch --show-current`.
2. **Fetch Complete Remote State**: Pull paginated review threads across all three PR endpoints or fetch failing CI logs via `gh run view <id> --log-failed`.
3. **Reproduce & Fix Locally**: Apply fixes locally and run the exact test/lint commands executed by CI before pushing.
4. **Sync Remote PR**: Check whether an open PR already exists; push branch (using `--force-with-lease` only on an unshared rebased feature branch) and create or update the PR with concise summary and test evidence.
5. **Verify Remote Checks**: Inspect `gh pr checks` to confirm CI status and report exact URLs and any remaining failures.

## Mandatory Verification Gate

Do not declare completion until all checks below pass with observed output:

- [ ] Target PR URL/number and repository confirmed via `gh` output.
- [ ] All three PR comment/review endpoints checked with `--paginate` when addressing review feedback.
- [ ] `gh pr checks` or `gh run view` confirms green CI (or quotes exact remaining failed-step logs).

## Tool Coverage

- **Free**: GitHub CLI (`gh`), `jq`, `act` (local Actions runner), GitHub Free Actions.
- **Commercial**: GitHub Enterprise/Team, GitHub Advanced Security (CodeQL, Secret Scanning), Graphite.
