---
name: profile-and-trim
description: >-
  Profiles measured CPU, memory, SQL, or bundle bottlenecks and trims speculative post-implementation bloat without altering behavior.
  Use when optimizing slow hot paths, fixing memory leaks or N+1 queries, shrinking bundles, or running a post-feature simplification pass.
  Do NOT use when fixing broken behavior (root-cause-patch), executing multi-file API/framework migrations (safe-restructure), or writing initial specs (blueprint-before-code).
license: Apache-2.0
metadata:
  layer: "core"
  version: "1.0.0"
  owner: "zeto-core"
---

# Profile Bottlenecks and Trim Bloat

## Non-Negotiable Guardrails (Compaction-Safe Top Block)

1. **Never** optimize code before measuring a baseline (because guessing hotspots micro-optimizes cold paths while missing real I/O, lock, or query bottlenecks); **instead** capture a reproducible profile, benchmark, bundle stat, or `EXPLAIN ANALYZE` plan first.
2. **Never** introduce unbounded in-memory caches or ad-hoc concurrency without bounds and tests (because speculative caching causes memory leaks, stale reads, and race conditions); **instead** eliminate redundant work, N+1 queries, and excessive allocations first, and bound any cache with TTL/size limits.
3. **Never** keep single-use wrappers, speculative config flags, or defensive checks for impossible internal states during simplification (because unused abstractions bloat maintenance cost); **instead** inline and trim until only necessary complexity remains.
4. **Never** validate performance solely on toy 100-row fixtures or unoptimized debug builds (because small inputs and debug builds hide `O(N^2)` scaling, GC pauses, and index misses); **instead** benchmark in release/production mode with realistic data cardinality.
5. **Never** delete seemingly unused exported symbols without checking dynamic or external callers (because webhooks, reflection, and downstream consumers fail silently); **instead** run repo-wide grep and tests first and flag uncertain pre-existing dead code to the user.

## Routing Boundaries

- **Use when**: Profiling measured CPU/memory/latency/SQL/bundle bottlenecks, diagnosing memory leaks or N+1 queries, OR running a post-implementation simplification pass after code works.
- **Do NOT use when**: Fixing functional bugs (`root-cause-patch`), performing framework/library migrations (`safe-restructure`), read-only reviews (`readonly-code-review`), or authoring specs (`blueprint-before-code`).

## Workflow

1. **Lock Correctness Baseline**: Run existing tests to confirm green behavior before changing anything.
2. **Measure Before Touching**:
   - *Optimization mode*: Capture quantitative baseline metrics (p50/p95 latency, allocations/heap, SQL `EXPLAIN (ANALYZE, BUFFERS)`, or production bundle sizes).
   - *Simplification mode*: Review the recent diff for single-use abstractions, dead branches, and duplicate logic.
3. **Apply One Change at a Time**: Make targeted improvements sequentially so each impact is attributable.
4. **Re-Measure Identical Workload**: Compare before-and-after metrics under the same release/production conditions.
5. **Verify Full Correctness**: Re-run typecheck, linter, and full test suite to confirm zero behavioral regression.

## Mandatory Verification Gate

Do not declare completion until all checks below pass with observed output:

- [ ] Concrete before-and-after numbers reported (latency/allocations/query plan/bundle bytes or LOC diff).
- [ ] Benchmarks ran in release/production configuration on realistic input scale (not debug/toy fixtures).
- [ ] Full test suite and typecheck pass proving external behavior is unchanged.

## Tool Coverage

- **Free**: `perf`, `py-spy`, `cProfile`, `node --prof`/Clinic.js, Go `pprof`, `cargo flamegraph`, PostgreSQL `EXPLAIN (ANALYZE, BUFFERS)`, Lighthouse/Bundle Analyzer, `hyperfine`.
- **Commercial**: Datadog Continuous Profiler, Sentry Profiling, Xcode Instruments, Intel VTune.
