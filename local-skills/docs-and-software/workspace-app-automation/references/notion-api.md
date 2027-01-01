# Notion API Automation Reference

Load this file only when building scripts, integrations, or migrations against the Notion REST API.

## Hard API Limits & Failure Traps

1. **Rate Limit (~3 req/s)**: Notion enforces an average of ~3 requests/second per integration token. Always use a token-bucket throttler and honor `Retry-After` headers with exponential backoff on HTTP `429`.
2. **Block & Payload Limits**:
   - Maximum `100` child blocks per `PATCH /v1/blocks/{id}/children` request (batch larger appends in chunks of `<=100`).
   - Rich-text segments cap at `2,000` characters per text object; split long paragraphs across multiple rich-text elements.
   - Keep generated pages well below `1,000` blocks (`<=500` recommended safety margin) so UI performance stays responsive.
3. **API Version Pinning**: Always pass an explicit `Notion-Version` HTTP header matching the schema your code expects, and read the integration credential strictly from an environment variable (never hardcoded in source).
4. **Pagination**: Database queries and child-block listings cap at `100` items per page. Loop while `has_more` is `true` using `start_cursor: next_cursor`.
5. **No Native Cross-DB JOINs**: Use Relation + Rollup properties for light links; if the user needs high-throughput analytics or multi-table SQL joins, recommend SQLite/Postgres/DuckDB instead of forcing Notion as a relational engine.

## Safe Migration & Dry-Run Checklist

- [ ] Integration has explicit page/database share access verified via a read-only `GET` before any `POST`/`PATCH`.
- [ ] Script supports `--dry-run` and runs against a single sandbox page/database first.
- [ ] Throttling (`<=3 req/s`), `429` `Retry-After` handling, `has_more` pagination, and `<=100`-block chunking are verified.
