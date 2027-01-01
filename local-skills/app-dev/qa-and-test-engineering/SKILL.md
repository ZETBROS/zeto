---
name: qa-and-test-engineering
description: >-
  Designs test pyramids, contract/property-based/load test suites, deterministic mocks, and eliminates flaky tests and weak oracles.
  Use when architecting test coverage, writing property/contract/fuzz/load tests, fixing flaky CI suites, or strengthening weak assertions.
  Do NOT use when fixing one specific bug with a regression test (root-cause-patch) or running ad-hoc live browser checks (live-browser-qa).
license: Apache-2.0
metadata:
  layer: "app-dev"
  version: "1.0.0"
  owner: "zeto-core"
---

# QA and Test Engineering

## Non-Negotiable Guardrails (Compaction-Safe Top Block)

1. **Never** write tautological or weak assertions that only check `!= null`, status `200`, or mock-return echoes (because weak test oracles let broken implementations pass CI); **instead** assert concrete state transitions, domain invariants, error codes, and boundary edge cases (confirming tests fail when the implementation is mutated).
2. **Never** mock internal business logic or database queries so heavily that tests only verify your own mocks (because over-mocking hides SQL, serialization, and contract bugs); **instead** mock strictly external third-party boundaries and run integration tests against real ephemeral databases/containers.
3. **Never** introduce non-deterministic clocks (`Date.now()`), unseeded RNGs, shared mutable DB state, or `sleep()` calls in tests (because timing and shared-state races create chronic CI flakiness); **instead** inject fake clocks, seeded generators, isolated per-test transactions/temp dirs, and explicit readiness polling.
4. **Never** rely solely on unit tests when services communicate across API/event boundaries (because unit mocks drift from real wire formats); **instead** enforce schema/contract tests (OpenAPI/Pact/JSON Schema) and property-based tests for parsers, serializers, and state machines.
5. **Never** delete or `skip` a flaky test to turn CI green (because silencing flakes masks real race conditions and regressions); **instead** reproduce with stress-repeat runs (`--repeat` / loop), isolate the nondeterministic dependency, and verify 10–20 consecutive clean runs.
6. **Never** treat line-coverage percentage as proof of correctness (because executing a line without asserting its effect yields false confidence); **instead** validate oracle strength with negative/boundary inputs and targeted mutation checks on critical paths.

## Routing Boundaries

- **Use when**: System-wide test-pyramid design, contract/property-based/fuzz/load test authoring, test-harness isolation, oracle strengthening, and flaky-test root-cause elimination.
- **Do NOT use when**: Patching a single production defect (`root-cause-patch`), performing live manual/Playwright UI dogfooding (`live-browser-qa`), or profiling production CPU/memory (`profile-and-trim`).

## Workflow

1. **Audit Risk & Gaps**: Map critical business invariants, external contracts, current test layers (unit / integration / contract / E2E / load), and known flaky tests.
2. **Isolate Fixtures**: Establish deterministic clocks, seeded inputs, and isolated temp/containerized storage so tests run safely in parallel.
3. **Author Strong Oracles**: Write unit, property-based (`fast-check`/`hypothesis`/`proptest`), contract, and real-DB integration tests covering happy paths, boundaries, and failure modes.
4. **Verify Oracle Sensitivity**: Confirm new tests fail against broken/mutated behavior and pass against valid implementations.
5. **Stress-Check Flakiness**: Execute targeted suites repeatedly in parallel to confirm deterministic zero-flake passes.

## Mandatory Verification Gate

Do not declare completion until all checks below pass with observed output:

- [ ] Test suite runs deterministically across multiple consecutive/parallel executions (`0` flakes, `0` skipped regressions).
- [ ] Assertions validate real outputs, persisted state, and negative/boundary failure cases (not mock echoes).
- [ ] Integration/contract suites run against isolated ephemeral fixtures and clean up temp state on exit.

## Tool Coverage

- **Free**: Vitest, Jest, Pytest, `cargo test`, `go test -race`, Hypothesis, `fast-check`, `proptest`, Pact, k6 OSS, Locust, Testcontainers, Stryker / `cargo-mutants`.
- **Commercial**: Grafana Cloud k6, BrowserStack Automate, Datadog CI Visibility, Buildkite Test Engine.
