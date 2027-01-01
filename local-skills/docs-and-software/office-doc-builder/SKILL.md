---
name: office-doc-builder
description: >-
  Generates print- and share-ready DOCX, PDF, PPTX, XLSX, and Markdown deliverables with visual rendering QA and live Excel formula recalculation.
  Use when authoring polished Office files, spreadsheets with dynamic formulas, slide decks, LaTeX/ReportLab PDFs, or LibreOffice exports.
  Do NOT use when extracting, OCR-ing, or auditing existing complex documents (document-extract-audit), or automating Notion/Obsidian/VS Code workspaces (workspace-app-automation).
license: Apache-2.0
metadata:
  layer: "docs-and-software"
  version: "1.0.0"
  owner: "zeto-core"
---

# Document and Spreadsheet Creation

## Non-Negotiable Guardrails (Compaction-Safe Top Block)

1. **Never** write hardcoded totals or derived metrics into `.xlsx` cells (because static floats break live financial models and spreadsheet reuse); **instead** emit dynamic Excel formulas (`=SUM()`, `=INDEX/MATCH`) with clean formatting.
2. **Never** save an `openpyxl` workbook opened with `data_only=True` or ship an `.xlsx` without headless LibreOffice recalculation (because saving `data_only=True` strips every formula permanently and `openpyxl` writes no cached formula values); **instead** evaluate via LibreOffice headless and inspect the evaluated copy for `#REF!`, `#DIV/0!`, `#VALUE!`, `#NAME?`, `#N/A`, or `###` overflows.
3. **Never** deliver a generated `.docx`, `.pptx`, or `.pdf` blindly from XML or scripts alone (because script-authored layouts frequently cause clipped tables, overlapping boxes, and orphan headings); **instead** render every page/slide via `soffice --headless --convert-to pdf` + `pdftoppm` and visually inspect the rendered PNGs.
4. **Never** leave ZIP directory entries inside repackaged `.docx`/`.pptx`/`.xlsx` archives (because folder entries prevent Word/Office 365 cloud viewers from opening OOXML files); **instead** strip directory entries (`zip -d ... '*/'`) and run OOXML validation.
5. **Never** cram dense walls of 8+ bullets onto unstyled slides (because text walls make decks unreadable); **instead** use structured slide masters, visual hierarchy, concise scannable blocks, and speaker notes.
6. **Never** silently skip visual QA when `soffice`, `pdftoppm`, or `pandoc` is missing from `PATH` (because silent skips hide broken layouts); **instead** probe host binaries first and report or install missing renderers explicitly.

## Routing Boundaries

- **Use when**: Creating or formatting polished deliverables (`.docx`, `.pdf`, `.pptx`, `.xlsx`, `.tex`, `.md`) with visual and formula QA.
- **Do NOT use when**: Reading, extracting tables, OCR-ing, or diffing existing documents (`document-extract-audit`), exploratory statistical data analysis (`data-analysis-and-viz`), or Notion/Obsidian/IDE automation (`workspace-app-automation`).

## Workflow

1. **Probe Tools & Format**: Confirm target format, audience, page/slide dimensions, and verify host binaries (`soffice`, `pdftoppm`, `pandoc`, `pdflatex`).
2. **Load Matching Reference**: Read ONLY the relevant 1-level reference playbook below if using Excel recalc, DOCX/PPTX visual QA, or LibreOffice headless conversion.
3. **Author Structured Source**: Generate the deliverable cleanly via `openpyxl`, `python-docx`/`docx`, `PptxGenJS`/`python-pptx`, ReportLab, or LaTeX.
4. **Evaluate & Render**: Recalculate spreadsheets via LibreOffice headless; convert DOCX/PPTX/PDF to PNGs via `soffice` + `pdftoppm`.
5. **Inspect Visually & Repair**: Check every rendered page/slide for clipping, overlap, contrast, and page breaks; fix defects and re-render until clean.

## Mandatory Verification Gate

Do not declare completion until all checks below pass with observed output:

- [ ] Spreadsheets evaluated via LibreOffice headless confirm zero `#REF!`, `#DIV/0!`, `#VALUE!`, `#NAME?`, `#N/A`, or `###` errors on an inspected evaluated copy.
- [ ] Every page/slide rendered via `pdftoppm` visually verified for zero text overlap, clipping, or broken pagination.
- [ ] Output file opens cleanly as valid OOXML/PDF with zero ZIP directory entries.

## On-Demand Resources (1-Level Flat — Load Only When Triggered)

- If generating or auditing `.xlsx` formulas with `openpyxl`: read `references/excel-openpyxl-recalc.md`.
- If verifying `.pptx` or `.docx` visual layout and OOXML integrity: read `references/pptx-docx-visual-qa.md`.
- If running LibreOffice headless conversions or font/PDF checks: read `references/libreoffice-headless.md`.

## Tool Coverage

- **Free**: LibreOffice (`soffice`), Poppler (`pdftoppm`), Pandoc, `openpyxl`, `python-docx`, `docx` (npm), `PptxGenJS`, `python-pptx`, ReportLab, LaTeX, Google Docs/Slides/Sheets.
- **Commercial**: Microsoft 365, Adobe Acrobat/InDesign, Overleaf Pro.
