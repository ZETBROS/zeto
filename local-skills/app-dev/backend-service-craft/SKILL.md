---
name: backend-service-craft
description: >-
  Designs and implements backend APIs, zero-downtime DB migrations, queues, caching, validation, and structured observability.
  Use when building REST/GraphQL/gRPC services, schemas, migrations, background workers, or transactional backend logic.
  Do NOT use when conducting dedicated security/threat audits (app-security-hardening), profiling measured latency/SQL bottlenecks (profile-and-trim), or writing frontend UI (web-frontend-craft).
license: Apache-2.0
metadata:
  layer: "app-dev"
  version: "1.0.0"
  owner: "zeto-core"
---

# Backend Development

## Non-Negotiable Guardrails (Compaction-Safe Top Block)

1. **Never** combine expand, backfill, and contract DDL (`RENAME`, `DROP`, unbatched `NOT NULL`) in one deploy (because rolling-deploy app instances break and `ACCESS EXCLUSIVE` locks queue traffic); **instead** use multi-step expand-contract migrations with `lock_timeout` (e.g., `3s`) and batched idempotent backfills.
2. **Never** run plain `CREATE INDEX` on hot production tables or wrap `CREATE INDEX CONCURRENTLY` inside a transaction (because plain creation blocks writes and `CONCURRENTLY` errors inside a transaction or leaves `INVALID` indexes); **instead** execute `CONCURRENTLY` non-transactionally and verify no `INVALID` index remains.
3. **Never** implement state-mutating webhooks, payment endpoints, or queue consumers without idempotency keys and bounded retries (because at-least-once delivery causes duplicate charges and state corruption); **instead** store idempotency keys, apply jittered backoff, and route poison messages to a dead-letter queue.
4. **Never** fetch lists with ORM lazy-loaded N+1 loops or unbounded `SELECT *` queries (because small seed fixtures hide production collapse); **instead** enforce server-side pagination limits and explicit eager joins or batch loaders.
5. **Never** trust client-validated inputs or leak raw DB/stack errors to API callers (because missing boundary validation and raw errors expose vulnerabilities); **instead** validate every payload at the API boundary (Zod/Pydantic/typed structs) and return structured error envelopes.
6. **Never** issue outbound HTTP or DB calls without explicit connect/read timeouts, bounded pools, and structured correlation logs (because default clients hang forever during upstream outages); **instead** configure explicit timeouts, pool ceilings, and correlation IDs.

## Routing Boundaries

- **Use when**: Implementing REST/GraphQL/gRPC services, relational/NoSQL schemas, zero-downtime migrations, queues, caching, and backend observability.
- **Do NOT use when**: Deep OWASP/authz/secret threat audits (`app-security-hardening`), measured DB/CPU profiling (`profile-and-trim`), IaC/Kubernetes/CI ops (`devops-and-infra`), or frontend UI (`web-frontend-craft`).

## Workflow

1. **Inspect Stack & Contracts**: Read schema definitions, migration runner, OpenAPI/protobuf specs, and runtime config.
2. **Plan Safe Schema Change**: Design backwards-compatible expand-contract migrations with explicit rollback steps.
3. **Implement Validated Handlers**: Add boundary validation, object-level authz checks, idempotent writes, timeouts, and structured error/log envelopes.
4. **Test Against Real Storage**: Run unit and real-database/container integration tests covering retries, duplicates, and failure paths.
5. **Verify Migrations & Plans**: Execute migration up/down dry runs and inspect SQL query plans on representative cardinality.

## Mandatory Verification Gate

Do not declare completion until all checks below pass with observed output:

- [ ] Unit and real-database integration tests pass (including duplicate-retry and error cases).
- [ ] Migration dry-run and rollback pass with zero lock-unsafe DDL on hot tables.
- [ ] API request/response schemas match OpenAPI/contract definitions and return sanitized error envelopes.

## Tool Coverage

- **Free**: PostgreSQL, SQLite, Redis/Valkey, FastAPI, Django 5, Node/Express/Hono, Go `net/http`, Rust Axum, Prisma/Drizzle/Alembic/Atlas, Docker Compose, OpenTelemetry.
- **Commercial**: Supabase, Neon, PlanetScale, AWS RDS/SQS, Datadog, Honeycomb.
