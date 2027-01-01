---
name: ai-and-llm-engineering
description: >-
  Builds production LLM apps, RAG pipelines, structured-output schemas, MCP servers, eval harnesses, and prompt-injection defenses.
  Use when designing RAG chunking/retrieval/reranking, MCP servers (@modelcontextprotocol/server v2), agent loops, or LLM eval suites.
  Do NOT use when authoring Zeto SKILL.md playbooks (zeto-skill-forge), running general backend CRUD (backend-service-craft), or doing mock AI system design interviews (hiring-bar-mock).
license: Apache-2.0
metadata:
  layer: "app-dev"
  version: "1.0.0"
  owner: "zeto-core"
---

# AI, RAG, and LLM Engineering

## Non-Negotiable Guardrails (Compaction-Safe Top Block)

1. **Never** emit deprecated MCP SDK v1 boilerplate or guess tool/transport signatures from memory (because MCP server packages and transports evolve rapidly); **instead** inspect the installed SDK version (`@modelcontextprotocol/server` v2 / official Python SDK) and validate `tools/list` and `tools/call` against a live client.
2. **Never** ship a RAG pipeline without measuring retrieval `recall@k` / MRR separately from generation quality and enforcing document-level ACLs before retrieval (because blind end-to-end tuning hides broken chunking and post-retrieval filtering leaks restricted documents); **instead** enforce metadata/ACL filters inside the retrieval query and benchmark retrieval metrics first.
3. **Never** parse LLM JSON output with fragile regexes or trust free-text prose for downstream tool/DB writes (because malformed JSON and extra fields break production parsers); **instead** use native Structured Outputs / JSON Schema validation (Zod/Pydantic) with explicit retry/fallback on schema failure.
4. **Never** interpolate untrusted retrieved documents, emails, or web content directly into system-instruction authority or allow unconfirmed destructive tool calls (because indirect prompt injection hijacks agent goals); **instead** delimit external context strictly as untrusted data, allowlist tools per role, and gate external/destructive writes.
5. **Never** deploy prompt, chunking, or model swaps based on "vibes" from 2–3 manual chats (because silent regressions degrade edge cases and inflate latency/cost); **instead** run a versioned golden evaluation dataset checking task accuracy, schema validity, p95 latency, and token cost per request.
6. **Never** run unbounded agent tool loops without step caps, token budgets, timeouts, and duplicate-call circuit breakers (because stuck loops burn unbounded API spend); **instead** enforce explicit `max_steps`, per-call timeouts, and idempotent tool error handling.

## Routing Boundaries

- **Use when**: Production LLM/agent applications, RAG ingestion/chunking/hybrid retrieval/reranking, structured outputs, MCP server implementation, LLM eval harnesses, and latency/cost/safety guardrails.
- **Do NOT use when**: Authoring Zeto `SKILL.md` files (`zeto-skill-forge`), general non-AI backend services (`backend-service-craft`), or AI System Design mock interviews (`hiring-bar-mock`).

## Workflow

1. **Check SDKs & Constraints**: Verify exact model provider SDK, MCP SDK version, latency/cost targets, and data privacy/ACL requirements.
2. **Isolate Trust & Schemas**: Define strict input/output JSON Schemas, tool allowlists, loop/budget limits, and untrusted-data boundaries.
3. **Build & Verify Retrieval / Tool Layer**: Test hybrid search (BM25 + vector + ACL filter + reranker) or live MCP `tools/list` + `tools/call` independently before wiring generation.
4. **Run Versioned Evals**: Execute deterministic checks (schema validity, retrieval `recall@k`, prompt-injection red-team cases, p95 latency/cost) against a held-out eval set.
5. **Log & Guard Production**: Emit structured traces (prompt version, model, tokens, latency, tool errors) with graceful fallback behavior on provider 429/5xx.

## Mandatory Verification Gate

Do not declare completion until all checks below pass with observed output:

- [ ] Structured-output schema tests and negative prompt-injection / malformed-input tests pass.
- [ ] For RAG: retrieval `recall@k` and cross-tenant ACL isolation verified on test corpus; for MCP: live `tools/list` and `tools/call` round-trip succeeds.
- [ ] Golden eval suite reports accuracy, p95 latency, and token cost delta vs. baseline with step/budget caps enforced.

## Tool Coverage

- **Free**: Official OpenAI/Anthropic/Google GenAI SDKs, MCP SDKs (`@modelcontextprotocol/server`, `mcp` Python), Promptfoo, Ragas, DeepEval, Qdrant/pgvector/SQLite-vec, Pydantic/Zod.
- **Commercial**: LangSmith, Braintrust, Arize Phoenix/AX, Weights & Biases Weave, Cohere Rerank.
