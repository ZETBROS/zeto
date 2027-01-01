---
name: multi-agent-fanout
description: >-
  Orchestrates concurrent sub-agents across disjoint file scopes with contract freezes, isolated worktrees, and post-merge integration tests.
  Use when decomposing a large multi-module build into genuinely independent workstreams executed in parallel (fan-out/fan-in).
  Do NOT use when subtasks touch shared files, require sequential design discovery, or need tight shared-state edits (use one writer plus read-only scouts instead).
license: Apache-2.0
metadata:
  layer: "core"
  version: "1.0.0"
  owner: "zeto-core"
---

# Multi-Agent Fan-Out Orchestration

## Non-Negotiable Guardrails (Compaction-Safe Top Block)

1. **Never** let two writer agents share the same working directory checkout (because concurrent last-write-wins edits silently clobber files before Git records them); **instead** isolate every writer in its own `git worktree` and unique branch.
2. **Never** parallelize tightly coupled subtasks that edit shared files or negotiate evolving interfaces (because inter-agent misalignment drives multi-agent failure and heavy token overhead); **instead** freeze shared types/contracts in a preparatory commit first or use a single writer with read-only scouts.
3. **Never** dispatch parallel writers without disjoint file/directory ownership manifests and explicit input/output contracts (because overlapping scopes collide at merge time); **instead** assign non-overlapping paths and exact verification commands per worker.
4. **Never** declare a fan-in complete based solely on per-branch test passes (because independently green branches can break semantically after merging); **instead** merge all branches into an integration branch and run the full combined build, typecheck, and test suite.
5. **Never** allow a coding subagent to self-approve its own merge or run without a timeout (because self-review misses blind spots and wedged workers stall indefinitely); **instead** enforce independent review/verification and clean idle/timeout reaping.
6. **Never** broadcast the full orchestrator conversation transcript to every worker (because bloated history wastes tokens quadratically and injects stale assumptions); **instead** give each worker a minimal scoped brief (contract, owned paths, acceptance command).

## Routing Boundaries

- **Use when**: Fan-out/fan-in parallel execution of 2+ genuinely independent workstreams with frozen interfaces and isolated write scopes.
- **Do NOT use when**: Single-stream edits, shared-file changes, sequential design discovery (`blueprint-before-code`), or local-only single-branch Git commands (`local-git-ops`).

## Workflow

1. **Verify Independence**: Confirm workstreams have disjoint write scopes; if coupled, abort fan-out and run single-writer with optional read-only helpers.
2. **Freeze Contracts**: Commit shared types, schemas, or API interfaces on the base branch before spawning writers.
3. **Isolate & Brief Workers**: Spin up one `git worktree add -b <branch>` per writer with a compact scoped brief (owned files, contract, acceptance command, timeout).
4. **Supervise & Reap**: Track completion, handle stalled or failed workers cleanly, and run independent review before merging.
5. **Integrate & Clean Up**: Merge worker branches into an integration branch, run the full combined build/lint/test suite, and remove temporary worktrees (`git worktree remove`).

## Mandatory Verification Gate

Do not declare completion until all checks below pass with observed output:

- [ ] Disjoint file-ownership manifest verified with zero overlapping writer paths.
- [ ] Combined integration merge builds, typechecks, and passes the full test suite (not just per-branch checks).
- [ ] `git worktree list` confirms all temporary worker worktrees are cleaned up.

## Tool Coverage

- **Free**: `git worktree`, Zeto sub-agent runner (`spawn_sub_agent`/`ask_agent`), structured JSONL task boards.
- **Commercial**: Managed multi-agent workspaces (Codespaces, cloud sandbox pools).
