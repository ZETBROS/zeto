---
name: safe-restructure
description: >-
  Executes behavior-preserving multi-file refactors, module extractions, and library or API migrations in verified slices.
  Use when restructuring working code, upgrading frameworks/SDKs, converting sync to async, or migrating interfaces.
  Do NOT use when fixing active bugs (root-cause-patch), profiling hotspots or trimming bloat (profile-and-trim), exploring read-only (readonly-code-review), or testing feasibility in scratch space (scratch-feasibility-test).
license: Apache-2.0
metadata:
  layer: "core"
  version: "1.0.0"
  owner: "zeto-core"
---

# Safe Code Restructuring & Upgrades

## Non-Negotiable Guardrails (Compaction-Safe Top Block)

1. **Never** rewrite an entire subsystem in one unverified batch (because big-bang multi-file edits make failures impossible to bisect); **instead** migrate in small, compiling, test-verified slices using expand-contract or strangler steps.
2. **Never** refactor code without characterization tests covering edge cases (because "equivalent" rewrites subtly drift on null handling, error types, ordering, or async timing); **instead** lock observable inputs and outputs before moving code.
3. **Never** combine feature changes or bugfixes with a structural refactor (because mixed diffs break reviewability and bisection); **instead** keep structural moves strictly behavior-preserving in separate commits.
4. **Never** migrate to target library APIs from training memory (because models conflate v(N-1) and v(N) signatures); **instead** inspect installed type definitions (`node_modules`, `.pyi`, crate docs) or run official codemods (`dart fix`, `jscodeshift`) first.
5. **Never** leave unrequested legacy wrappers, dual code paths, or dead imports behind (because partial migrations accumulate dead shims); **instead** grep all callers across the repo and delete code orphaned by your migration.
6. **Never** rename exported symbols, JSON keys, or database columns without auditing all consumers (because reflection, barrel exports, and external clients break silently); **instead** map all dynamic and static callers and add an explicit compatibility adapter when external consumers exist.

## Routing Boundaries

- **Use when**: Multi-file structural refactors, framework/API/library upgrades, sync-to-async conversions, or module extractions where external observable behavior must stay invariant.
- **Do NOT use when**: Fixing broken behavior (`root-cause-patch`), optimizing measured latency/memory or trimming newly written bloat (`profile-and-trim`), read-only exploration (`readonly-code-review`), or throwaway feasibility checks (`scratch-feasibility-test`).

## Workflow

1. **Map Surface Area**: Locate all callers, re-exports, serialization keys, configs, and dynamic references via ripgrep/LSP.
2. **Lock Baseline**: Run existing typecheck and tests; add characterization tests wherever edge-case coverage is thin.
3. **Migrate in Atomic Slices**: Run official codemods or LSP renames where available, then execute manual edits slice by slice.
4. **Verify Every Slice**: Run typechecker, linter, and test suite after each slice before moving to the next.
5. **Clean Up Orphans**: Grep the repo for retired internal symbols, dead imports, and unused shims and confirm public contracts remain intact.

## Mandatory Verification Gate

Do not declare completion until all checks below pass with observed output:

- [ ] Baseline and post-migration test suites pass with zero behavioral drift.
- [ ] Strict typecheck (`tsc --noEmit`, `mypy`, `cargo check`) and linter exit `0`.
- [ ] Repo-wide grep confirms zero leftover references to retired internal symbols and preserved public signatures.

## Tool Coverage

- **Free**: `rg` (ripgrep), `ast-grep`, `jscodeshift`, `ts-morph`, `ruff`, `dart fix`, `comby`, language servers (LSP).
- **Commercial**: JetBrains Refactoring Engine, Sourcegraph Batch Changes, Moderne/OpenRewrite Enterprise.
