---
name: scratch-feasibility-test
description: >-
  Runs a strict time-boxed throwaway prototype in an isolated scratch directory to answer one empirical technical unknown before touching the repo.
  Use when testing library feasibility, performance limits, API behavior, or binary compatibility without polluting the main repository.
  Do NOT use when building production features (web-frontend-craft/backend-service-craft), clarifying product specs without code (blueprint-before-code), or fixing bugs in production code (root-cause-patch).
license: Apache-2.0
metadata:
  layer: "core"
  version: "1.0.0"
  owner: "zeto-core"
---

# Scratch Feasibility Test (Isolated Prototype)

## Non-Negotiable Guardrails (Compaction-Safe Top Block)

1. **Never** run a feasibility prototype inside the main repository working tree (because experimental dependencies and throwaway files pollute `package.json`, lockfiles, and source trees); **instead** isolate all prototype files in a dedicated scratch directory (such as a temp folder) or disposable worktree.
2. **Never** promote throwaway prototype code directly into production (because scratch shortcuts lack error handling, tests, and architecture fit); **instead** extract concrete findings, discard the scratch code, and re-implement cleanly under a spec.
3. **Never** build UI polish, auth flows, or reusable abstractions inside a feasibility test (because mini-product scaffolding wastes the timebox); **instead** write the minimum harness required to prove or disprove the single riskiest assumption.
4. **Never** start a feasibility test without an explicit falsifiable hypothesis and time/step cap (because open-ended tinkering burns tokens without producing a decision); **instead** stop the moment the hypothesis is answered or the cap expires.
5. **Never** mock the subsystem, binary, API, or hardware constraint under investigation (because synthetic mocks invalidate the entire feasibility check); **instead** run against the real library, runtime, file format, or endpoint.

## Routing Boundaries

- **Use when**: Time-boxed empirical prototyping outside the repo to resolve one specific technical unknown (API behavior, throughput limit, binary format, compatibility).
- **Do NOT use when**: Delivering production features (`web-frontend-craft`, `backend-service-craft`), scoping requirements without code (`blueprint-before-code`), or fixing existing code (`root-cause-patch`).

## Workflow

1. **Define Hypothesis & Box**: State the single falsifiable question, quantitative pass/fail threshold, and step/time limit.
2. **Isolate Workspace**: Create a clean temporary scratch directory completely outside the main repository's tracked files.
3. **Exercise Real Constraint**: Write the smallest runnable harness targeting the real tool, SDK, or workload with zero mocking of the risky surface.
4. **Capture Real Evidence**: Execute, record raw stdout/stderr, timings, failure modes, and version details.
5. **Deliver Decision & Clean Up**: Write a concise Go / No-Go / Trade-offs memo and remove (or archive outside the repo) the scratch workspace.

## Mandatory Verification Gate

Do not declare completion until all checks below pass with observed output:

- [ ] Explicit Go / No-Go / Trade-offs answer backed by real execution logs from the isolated scratch environment.
- [ ] The risky constraint was exercised directly without mocking it out.
- [ ] `git status` confirms zero contamination of the main repository working tree.

## Tool Coverage

- **Free**: OS temp sandboxes, Docker/Podman ephemeral containers, `uv run --with`, `npx`, disposable `git worktree`, in-memory SQLite/DuckDB.
- **Commercial**: Ephemeral cloud sandboxes (E2B, Modal, GitHub Codespaces).
