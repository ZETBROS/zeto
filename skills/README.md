# Zeto Harness Core Skills (Layer 1 — Built-In)

This directory holds the **14 Layer 1 Core Engineering & Agent Skills** bundled directly into Zeto's Rust runtime (`src-tauri/src/skills/builtin_core.rs`) and exposed via progressive disclosure (`use_skill` / `list_skills`).

> Whenever a core skill is added, renamed, or removed, update this `README.md` alongside `skills/core/<slug>/SKILL.md` and `src-tauri/src/skills/builtin_core.rs`.

## Core Skills (`skills/core/`)

1. `root-cause-patch` — Reproducing bugs, isolating root cause, and shipping minimal fixes with regression tests.
2. `safe-restructure` — Multi-file behavior-preserving refactors and library/API upgrades in verified slices.
3. `readonly-code-review` — Read-only codebase/PR review and bug/concurrency hunting with verified `file:line` findings.
4. `live-browser-qa` — Live web UI E2E flows, console/network cleanliness, hydration, and responsive layout checks.
5. `local-git-ops` — Local Git branching, explicit staging, worktrees, rebases, semantic conflict resolution, and reflog recovery.
6. `zeto-skill-forge` — Authoring or refining reusable Zeto `SKILL.md` playbooks, updating skill library `README.md` catalogs, and running evals.
7. `blueprint-before-code` — Clarifying ambiguous requirements (2–4 targeted questions) and drafting testable RFCs/specs before coding.
8. `gh-pr-ci-triage` — Remote GitHub workflows via `gh` CLI (PRs, paginated review comments, Actions CI log triage, releases).
9. `app-security-hardening` — Threat modeling, OWASP/authz hardening, injection prevention, secret rotation, and supply-chain audits.
10. `untrusted-artifact-safety` — Vetting untrusted GitHub repos, HuggingFace models/datasets, downloads, archives, and third-party installers for malware before loading or executing them.
11. `profile-and-trim` — Profiling measured CPU/memory/SQL/bundle bottlenecks and trimming speculative post-implementation bloat.
12. `scratch-feasibility-test` — Time-boxed throwaway prototyping in isolated scratch space to resolve one empirical technical unknown.
13. `multi-agent-fanout` — Fan-out/fan-in concurrent sub-agent orchestration with disjoint file ownership and worktree isolation.
14. `plugin-creator` — Guides designing and building a Zeto plugin bundle by asking targeted scoping questions before creating files.

*(Layer 2 domain packs live locally in [`../local-skills/README.md`](../local-skills/README.md).)*
