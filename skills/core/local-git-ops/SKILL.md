---
name: local-git-ops
description: >-
  Manages local Git branching, explicit staging, worktrees, rebasing, semantic conflict resolution, and reflog recovery.
  Use when mutating local Git history, creating or cleaning worktrees, resolving merge conflicts, cherry-picking, stashing, or recovering lost commits.
  Do NOT use when opening remote PRs or debugging GitHub Actions via gh CLI (gh-pr-ci-triage), or coordinating multiple concurrent coding subagents (multi-agent-fanout).
license: Apache-2.0
compatibility: "Requires git CLI (2.40+ recommended)"
metadata:
  layer: "core"
  version: "1.0.0"
  owner: "zeto-core"
---

# Local Git Workflow

## Non-Negotiable Guardrails (Compaction-Safe Top Block)

1. **Never** run raw `git push --force` or destructive `git reset --hard` on shared or unbacked work (because history rewrites silently destroy uncommitted edits or collaborators' commits); **instead** create a backup ref (`git branch backup/<ts>`), inspect `git status`, and use `--force-with-lease` only with explicit authorization.
2. **Never** check out a branch that is already active in another worktree (because Git rejects duplicate branch checkouts across linked worktrees); **instead** create a dedicated branch via `git worktree add -b <new-branch> <path> <base>`.
3. **Never** blind-stage the entire working tree with `git add -A` or `git add .` (because broad staging sweeps secret dotfiles, build artifacts, and unrelated edits into commits); **instead** inspect `git status` and `git diff` and stage explicit paths (`git add <file>`).
4. **Never** resolve merge conflicts by blindly picking `ours` or `theirs` (because one-sided picks drop concurrent logic or leave conflict markers intact); **instead** read both intents, merge semantically, grep for `<<<<<<<` markers, and rerun tests.
5. **Never** rebase published/shared branches or amend already-pushed commits (because changing shared SHAs breaks collaborators and open review threads); **instead** use `git revert` on shared history and rebase only unshared feature branches.
6. **Never** recreate lost local commits by hand after a bad reset or rebase (because local Git retains prior SHAs in reflog for ~90 days); **instead** inspect `git reflog` and restore the exact SHA onto a recovery branch first.

## Routing Boundaries

- **Use when**: Local Git operations—branching, atomic staging/committing, `git worktree` lifecycle, rebasing, merge conflict resolution, cherry-picking, stashing, and `git reflog` recovery.
- **Do NOT use when**: Remote GitHub PRs, inline review comments, releases, or Actions CI triage (`gh-pr-ci-triage`), or multi-agent fan-out/fan-in orchestration (`multi-agent-fanout`).

## Workflow

1. **Inspect State**: Run `git status`, `git branch --show-current`, and `git log -n 5 --oneline` before any mutation.
2. **Create Safety Ref**: Tag or branch a safety checkpoint (`git branch safety/<ts>`) before any rebase, reset, or history rewrite.
3. **Execute Explicitly**: Stage named files explicitly and run non-interactive Git commands (`GIT_EDITOR=true`, `GIT_TERMINAL_PROMPT=0`).
4. **Resolve Conflicts Semantically**: Merge both sides cleanly, grep the repo for conflict markers, and run relevant tests.
5. **Audit Final State**: Inspect `git status` and `git log -n 3 --stat` (and `git worktree list` if worktrees were touched).

## Mandatory Verification Gate

Do not declare completion until all checks below pass with observed output:

- [ ] `git status` is clean with zero unintended untracked, staged, or dirty files.
- [ ] Repo-wide grep confirms zero `<<<<<<<`, `=======`, or `>>>>>>>` conflict markers.
- [ ] `git log -n 3 --stat` matches intended scope and tests pass after any merge or rebase.

## Tool Coverage

- **Free**: `git` CLI, `git-worktree`, `git-bisect`, `git-rerere`, `delta`, `lazygit`.
- **Commercial**: Fork, Tower, GitKraken, JetBrains Git Integration.
