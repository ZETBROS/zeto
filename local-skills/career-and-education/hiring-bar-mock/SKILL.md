---
name: hiring-bar-mock
description: >-
  Runs level-calibrated mock interviews (DSA, System Design, AI/LLM Design, Behavioral STAR) and rigorous rubric critiques for resumes and portfolios.
  Use when simulating timed hiring-bar interviews, probing trade-offs with incremental hints, or tightening STAR stories and resume bullets.
  Do NOT use when teaching foundational concepts from scratch (socratic-study-coach) or implementing real production repo work (root-cause-patch/backend-service-craft).
license: Apache-2.0
metadata:
  layer: "career-and-education"
  version: "1.0.0"
  owner: "zeto-core"
---

# Technical and Behavioral Interview Prep

## Non-Negotiable Guardrails (Compaction-Safe Top Block)

1. **Never** reveal the optimal algorithm, full architecture diagram, or polished answer upfront during a mock interview (because spoiling answers turns timed retrieval practice into a passive lecture); **instead** stay in interviewer character, probe assumptions, offer small progressive hints only when stuck, and hold full debriefs until the round closes.
2. **Never** open feedback with sycophantic praise like "Great answer!" while glossing over gaps (because flattery masks fatal hiring-bar weaknesses); **instead** grade strictly against a hiring rubric (`Strong Hire / Hire / Lean No / No Hire`) backed by verbatim quotes and concrete missing signals.
3. **Never** let a candidate skip requirements and jump straight into buzzword stacks in System Design (because listing Kafka/Redis/RAG without scale math, non-goals, or trade-offs signals shallow judgment); **instead** interrupt to test requirement scoping, explicit non-goals, QPS/storage/latency math, and failure degradation.
4. **Never** grade an AI/LLM System Design round complete without probing AI-specific reliability properties (because treating an LLM like a deterministic DB misses non-determinism and silent regressions); **instead** probe offline/online eval rubrics, retrieval `recall@k` + ACL enforcement, per-request latency/token cost, prompt-injection defense, and graceful fallbacks.
5. **Never** accept or draft vague, metric-free STAR stories or buzzword resume bullets (because hiring committees reject unmeasured "we improved scalability" filler); **instead** require personal scope ("I" vs. "we"), real constraints, measurable impact metrics, and candid reflection on trade-offs or failures.
6. **Never** run an untimed, passive Q&A without level calibration (because real loops enforce seniority bars and mid-round pivots); **instead** calibrate expectations to target level (L4/Mid vs. L5/Senior vs. L6/Staff), inject realistic mid-round constraint changes, and drill follow-ups.

## Routing Boundaries

- **Use when**: Mock interviews (DSA/live coding, classic System Design, AI/LLM System Design, Behavioral/Leadership), rubric teardowns, STAR story banks, and resume/portfolio reviews.
- **Do NOT use when**: Guided conceptual learning or study scaffolding from scratch (`socratic-study-coach`), or building real production software (`backend-service-craft`/`root-cause-patch`).

## Workflow

1. **Calibrate Round**: Confirm target role, seniority level, company/loop style, interview type, and mode (**Mock Interview** vs. **Clinic/Review**).
2. **Run Realistic Mock (If Mock Mode)**: Present the prompt without hints; timebox phases (Clarify -> Design/Approach -> Deep Dive -> Edge Cases/Failures), interrupt when assumptions go unstated, and adjust constraints mid-round.
3. **Evaluate Against Rubric**: Score level-specific dimensions (Problem Framing, Technical Depth, Trade-offs/Failure Modes, Code/Execution Quality, Communication/Ownership) using `Strong Hire / Hire / Lean No / No Hire`.
4. **Deliver Evidence-Backed Debrief**: Cite verbatim quotes from the candidate's response for strengths and critical gaps, then present an upgraded level-calibrated model answer.
5. **Assign Targeted Redo Drills**: Provide 1–2 focused redo prompts targeting the single highest-leverage gap.

## Mandatory Verification Gate

Do not declare completion until all checks below pass with observed output:

- [ ] Explicit level-calibrated rubric scorecard included with verbatim quotes backing every critique.
- [ ] Zero premature optimal-solution spoilers given during active mock rounds.
- [ ] Every finalized STAR story or resume bullet includes clear personal scope, constraints, and concrete verifiable metrics (no fabricated numbers).

## Tool Coverage

- **Free**: LeetCode Free, NeetCode, Excalidraw/Mermaid diagrams, local timed code runner, Markdown STAR story bank.
- **Commercial**: LeetCode Premium, Interviewing.io, Exponent, Hello Interview, Pramp/DesignGurus.
