# Excel (`openpyxl`) Formula & Headless Recalculation Reference

Load this file only when creating or editing `.xlsx` workbooks with dynamic formulas.

## Formula Authoring Rules

1. **Dynamic Formulas Only**: Write Excel formulas (`=SUM(B2:B10)`, `=IFERROR(C2/B2,0)`) instead of pre-computed Python floats so downstream edits recalculate accurately.
2. **Never Save `data_only=True`**: Opening with `openpyxl.load_workbook(path, data_only=True)` discards all formula strings in memory. Use `data_only=True` strictly on a **read-only evaluated copy** to inspect cached results.
3. **Number Formatting & Column Width**: Set explicit number formats (`#,##0`, `0.0%`, `$#,##0.00`) and compute generous column widths (`max_len + 4` with a sensible floor) so LibreOffice/Excel never displays `###`.
4. **Standard Model Styling**: Visually distinguish editable inputs (blue text), same-sheet formulas (dark/black text), and cross-sheet links (green text) when building financial or analytical models.

## Deterministic LibreOffice Recalculation Flow

1. Save your authored workbook to `output.xlsx`.
2. Recalculate into a temporary directory using an isolated LibreOffice profile so parallel runs never collide:
   - `soffice -env:UserInstallation=file:///tmp/lo_profile_recalc --headless --convert-to xlsx --outdir /tmp/recalc output.xlsx`
3. Open `/tmp/recalc/output.xlsx` with `openpyxl.load_workbook(..., data_only=True)` in read-only inspection mode and scan every cell across all sheets for error literals:
   - `#REF!`, `#DIV/0!`, `#VALUE!`, `#NAME?`, `#N/A`, `#NUM!`, `#NULL!`, `Err:`
4. Verify every formula cell in the original workbook (`data_only=False`) now resolves to a non-`None` cached value in the evaluated copy.
5. Also render to PDF + PNG to verify no `###` numeric truncation or awkward print page splits occur.

## Checklist

- [ ] Original `.xlsx` retains all dynamic formula strings (`data_only=False`).
- [ ] LibreOffice evaluated copy has `0` Excel error cells across all worksheets.
- [ ] Column widths prevent `###` overflow on PDF/PNG render.
