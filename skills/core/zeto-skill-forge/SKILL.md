---
name: zeto-skill-forge
description: >-
  Authors, refines, and evaluates reusable Zeto SKILL.md playbooks with crisp routing fences and causal guardrails.
  Use when creating a new skill, distilling a repeatable workflow into SKILL.md, optimizing trigger descriptions, or benchmarking with-skill vs baseline evals.
  Do NOT use when editing static repo docs (AGENTS.md) or building production LLM/RAG/MCP services (ai-and-llm-engineering).
license: Apache-2.0
metadata:
  layer: "core"
  version: "1.0.0"
  owner: "zeto-core"
---

# Zeto Skill Forge

## Non-Negotiable Guardrails (Compaction-Safe Top Block)

1. **Never** write vague topic summaries in `description` such as "Helps with PDFs" (because generic summaries fail to trigger routing and collide with adjacent skills); **instead** write a third-person `Trigger + Scope + Output` summary with concrete user keywords in the first 200 characters plus explicit `Do NOT use when` exclusions naming adjacent slugs.
2. **Never** fill `SKILL.md` with tutorial background the model already knows (because explanatory prose bloats context without changing execution paths); **instead** write crisp, testable imperative steps and causal guardrails.
3. **Never** exceed 500 lines (target `<=200` lines) in `SKILL.md` or nest reference chains two levels deep (because oversized bodies blow compaction budgets and 2-level reference chains degrade routing); **instead** place detailed playbooks in flat 1-level `references/<topic>.md` files and deterministic validators in `scripts/`.
4. **Never** write bare "MUST NOT X" rules without explaining why (because naked imperatives invite rule evasion); **instead** pair every prohibition with its concrete failure mechanism and exact replacement (`Never X (because Y); instead Z`).
5. **Never** ship or revise a skill from a single ad-hoc prompt (because unmeasured edits hide false triggers and zero-delta rules); **instead** validate with isolated baseline vs. with-skill evals plus positive and negative trigger queries (60/40 train/test split).
6. **Never** overfit rules to one failing prompt or keep assertions that already pass 100% without the skill (because brittle rules hurt generalization and waste tokens); **instead** extract general preventive rules and prune non-discriminating checks.
7. **Never** add, rename, or remove a skill without updating its skill library `README.md` (because stale catalog READMEs hide newly created skills from maintainers and onboarding workflows); **instead** update the relevant `README.md` (`skills/README.md` for core skills, `local-skills/README.md` for local domain skills, or the target skill folder's `README.md`) with the skill's slug, pack/layer, one-line summary, and any `references/` files.

## Routing Boundaries

- **Use when**: Authoring a new `SKILL.md`, turning a repeatable multi-step workflow into a reusable Zeto skill, auditing skill routing collisions, or designing baseline vs. with-skill evals.
- **Do NOT use when**: Documenting static repository facts (`AGENTS.md`) or building production LLM apps, RAG pipelines, or MCP servers (`ai-and-llm-engineering`).

## Workflow

1. **Validate Repeatability**: Confirm the workflow is procedural and reusable across tasks (not a one-off repo fact) and check existing skill boundaries for overlap.
2. **Author Frontmatter**: Set `name` matching the folder (`^[a-z0-9-]+$`), write a front-loaded `<=200`-char third-person `description` with `Use when` and `Do NOT use when`, and set `license` and `metadata`.
3. **Draft Compaction-Safe Body**: Keep `SKILL.md` `<=200` lines with `Non-Negotiable Guardrails` at the top, `Routing Boundaries`, `Workflow`, `Mandatory Verification Gate`, and optional 1-level `references/` or `scripts/` pointers.
4. **Update Skill Library `README.md`**: Add or update the new skill entry (slug, layer/pack, one-line summary, and any flat 1-level `references/*.md` files) in the matching skill directory `README.md` (`skills/README.md`, `local-skills/README.md`, or target catalog README).
5. **Build Trigger & Task Evals**: Define 3–5 realistic task prompts plus 8–10 positive and 8–10 negative trigger prompts (`evals/evals.json`).
6. **Benchmark & Prune**: Compare baseline vs. with-skill pass rate, token delta, and trigger precision; generalize fixes and remove zero-delta prose.

## Mandatory Verification Gate

Do not declare completion until all checks below pass with observed output:

- [ ] Frontmatter `name` matches parent folder (`^[a-z0-9-]+$`, no consecutive `--`) and `description` includes `Use when` + `Do NOT use when`.
- [ ] `SKILL.md` is `<=200` lines (hard cap `500`), passes Zeto `skill_guard` cleanly (`safe: true`), and any `references/*.md` has zero links to other reference files (flat 1-level depth).
- [ ] Matching skill library `README.md` updated with the new/changed skill's slug, category/pack, summary, and reference files (and counts kept accurate).
- [ ] Positive vs. negative trigger checks and baseline vs. with-skill evals confirm measurable lift without false-trigger regressions.

## Tool Coverage

- **Free**: Agent Skills open spec (`agentskills.io`), Zeto `create_skill`/`skill_guard`, `waza check`/`eval`, `evals/evals.json`.
- **Commercial**: LangSmith, Braintrust, model-graded eval APIs.
