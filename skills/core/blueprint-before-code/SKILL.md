---
name: blueprint-before-code
description: >-
  Clarifies ambiguous requirements and drafts structured RFCs, architecture specs, and verifiable milestones before coding.
  Use when scoping new features, resolving product or API ambiguity, writing acceptance criteria, or decomposing complex builds prior to implementation.
  Do NOT use when testing technical feasibility via throwaway code (scratch-feasibility-test), auditing existing code read-only (readonly-code-review), or executing an already-specified multi-agent build (multi-agent-fanout).
license: Apache-2.0
metadata:
  layer: "core"
  version: "1.0.0"
  owner: "zeto-core"
---

# Blueprint Before Code

## Non-Negotiable Guardrails (Compaction-Safe Top Block)

1. **Never** write implementation code during planning (because action bias locks in unverified assumptions and triggers costly rework); **instead** resolve material ambiguities and obtain spec alignment before coding begins.
2. **Never** interrogate the user with more than 4 clarifying questions per turn (because long questionnaires stall progress on low-stakes defaults); **instead** propose sensible defaults for minor choices and ask only 2–4 high-leverage questions that affect architecture, data contracts, or UX.
3. **Never** leave acceptance criteria subjective like "fast, clean, handles errors" (because vague prose cannot be verified deterministically); **instead** write testable input/output predicates, latency or size budgets, and explicit failure behaviors.
4. **Never** omit a `Non-Goals / Out of Scope` section (because unbounded specs invite scope creep and speculative bloat); **instead** explicitly list deferred work and untouched boundaries.
5. **Never** finalize a technical spec covering only the greenfield happy path (because real deploys hit live data and outages); **instead** define error/degradation behavior, data migration steps, and a rollback path.
6. **Never** reference existing repository files, schemas, or APIs from guesswork (because imagined interfaces fail on step one); **instead** read the repo first and ground every touchpoint in verified paths.

## Routing Boundaries

- **Use when**: Clarifying ambiguous product or engineering asks (2–4 targeted questions), authoring an RFC/PRD/architecture spec, defining acceptance criteria, or decomposing a complex build before writing code.
- **Do NOT use when**: Writing throwaway scratch prototypes to answer an empirical unknown (`scratch-feasibility-test`), read-only code review (`readonly-code-review`), or executing concurrent subagents against an existing spec (`multi-agent-fanout`).

## Workflow

1. **Ground in Repo**: Read relevant existing files, configs, and schemas to verify real constraints and touchpoints.
2. **Resolve Key Ambiguities**: Ask 2–4 concise multiple-choice or targeted questions with recommended defaults for decisions that materially change architecture or contracts.
3. **Draft Structured Spec**: Document `Goal`, `Non-Goals`, `User & Data Contracts`, `Architecture & Verified Touchpoints`, `Failure Modes & Rollback`, and `Verifiable Acceptance Criteria`.
4. **Decompose Milestones**: Break work into ordered, independently testable slices (`Slice -> Verification check`).
5. **Confirm Sign-Off**: Present the concise spec and obtain explicit user approval before starting implementation.

## Mandatory Verification Gate

Do not declare completion until all checks below pass with observed output:

- [ ] Spec explicitly defines `Non-Goals`, failure/degradation modes, migration steps (if stateful), and rollback path.
- [ ] Every referenced repo path, schema, or API symbol was verified directly by reading the workspace.
- [ ] Every milestone has a concrete pass/fail verification check, and user approval is requested before coding.

## Tool Coverage

- **Free**: Markdown RFCs, Mermaid/PlantUML text specs, GitHub Issues/Projects, OpenAPI/JSON Schema specs.
- **Commercial**: Linear, Jira, Notion, Confluence, Miro.
