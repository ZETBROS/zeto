# Google Sheets Apps Script & Excel Power Query Reference

Load this file only when automating spreadsheets-as-apps via Google Apps Script (`clasp`/V8) or Excel Power Query (M language).

## Google Apps Script Guardrails

1. **Batch Read/Write Operations**: Never call `getValue()` or `setValue()` inside a row loop (triggers 6-minute execution timeout and quota exhaustion). Read the entire range once via `getValues()`, transform in memory, and write back once via `setValues()`.
2. **Execution & Trigger Limits**:
   - Standard script executions time out at `6 minutes`; chunk large jobs with state saved in `PropertiesService` and resumable time-driven triggers.
   - Use `LockService.getScriptLock()` around concurrent webhook (`doPost`) or form-submit writes to prevent row overwrites.
   - Store third-party credentials in `PropertiesService.getScriptProperties()` rather than hardcoding them in `.gs` files.
3. **Simple vs. Installable Triggers**: Simple triggers (`onEdit`, `onOpen`) cannot call services requiring authorization (`UrlFetchApp`, `MailApp`, external Sheets); use explicit installable triggers instead.

## Excel Power Query (M) Guardrails

1. **Explicit Column Types & Locale**: Avoid relying on auto-detected types for dates/currencies across locales; pass explicit culture codes (e.g., `"en-US"`) in `Table.TransformColumnTypes`.
2. **Preserve Query Folding**: Place filters (`Table.SelectRows`) and column projections (`Table.SelectColumns`) as early as possible before custom M transformations so SQL/database sources fold them server-side.
3. **Resilient Missing Columns**: Handle optional/evolving CSV headers defensively via `MissingField.UseNull` or schema checks before referencing columns.

## Verification Checklist

- [ ] Zero per-cell `getValue`/`setValue` loops in Apps Script; `LockService` guards concurrent writers.
- [ ] Script tested on a duplicate spreadsheet copy before running on production sheets.
- [ ] Power Query refresh succeeds cleanly with explicit column types and zero cell-level `Error` rows.
