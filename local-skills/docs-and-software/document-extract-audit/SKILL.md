---
name: document-extract-audit
description: >-
  Extracts, OCRs, audits, and diffs existing PDFs, DOCX, PPTX, and XLSX files with layout preservation and page-anchored citations.
  Use when reading complex/scanned PDFs, pulling multi-column tables, inspecting Excel formulas or hidden sheets, or comparing document revisions.
  Do NOT use when authoring new formatted deliverables (office-doc-builder) or automating Notion/Obsidian/IDE workspaces (workspace-app-automation).
license: Apache-2.0
metadata:
  layer: "docs-and-software"
  version: "1.0.0"
  owner: "zeto-core"
---

# Document Viewer, Parser, and OCR Audit

## Non-Negotiable Guardrails (Compaction-Safe Top Block)

1. **Never** treat empty or garbled output from PyMuPDF/`pdfplumber`/`pypdf` as blank pages or guess missing prose from headings (because scanned image-only PDFs yield empty text streams); **instead** sample text character density per page first and route image-only pages to OCR (`ocrmypdf`/Docling) or vision inspection.
2. **Never** quote critical financial, medical, or legal figures solely from a single-pass VLM parse (because vision-language parsers hallucinate digits in dense tables); **instead** cross-check numbers deterministically via `pdfplumber` coordinates, arithmetic row/column reconciliation, or high-DPI cropped inspection.
3. **Never** run naive linear `get_text()` dumps on multi-column or merged-cell PDFs (because linear extraction reads straight across column gutters and scrambles table spans); **instead** use layout-aware parsers (Docling, `pymupdf4llm`) or `pdfplumber` with bounding-box inspection.
4. **Never** dump a 100+ page document verbatim into the context window (because context bloat degrades middle-section recall); **instead** extract TOC/page index first, search or chunk by section, and anchor every extracted claim with `[page X]`.
5. **Never** recommend `PyMuPDF` (AGPL) or commercial-threshold model weights like `Marker` for closed commercial redistribution without flagging their license; **instead** default to MIT/Apache-2.0 parsers (`Docling`, `pdfplumber`, `pypdf`, `MarkItDown`).
6. **Never** rely solely on `pandas.read_excel()` when auditing spreadsheets or Word files (because pandas drops formulas, reads only sheet 0 by default, and misses hidden sheets/comments/tracked changes); **instead** inspect all sheet names with `openpyxl` (`data_only=False` and `data_only=True`) and OOXML revision/comment parts.

## Routing Boundaries

- **Use when**: Reading, extracting text/tables/formulas, OCR-ing scanned PDFs, inspecting metadata/forms/revisions, or diffing existing PDF, DOCX, PPTX, or XLSX files.
- **Do NOT use when**: Authoring new polished Office/PDF deliverables (`office-doc-builder`), statistical modeling/plotting (`data-analysis-and-viz`), or Notion/Obsidian workspace automation (`workspace-app-automation`).

## Workflow

1. **Probe Document Profile**: Check file format, page/sheet count, encryption, and digital-vs.-scanned text density per page.
2. **Select Parser Tier**:
   - Clean digital prose -> `pypdf` / `pdftotext` / `MarkItDown`
   - Ruled tables -> `pdfplumber` with coordinate verification
   - Multi-column / mixed Office / OCR -> `Docling` (MIT) or `ocrmypdf`
   - Poor scans / handwriting -> cropped high-DPI image inspection + deterministic reconciliation
3. **Index Before Reading**: Build a TOC/page or worksheet map for large files before targeted extraction.
4. **Reconcile & Spot-Check**: Verify table sums/totals mathematically and inspect rendered page crops for any ambiguous region.
5. **Emit Grounded Citations**: Cite `[page X]` or `[sheet!cell]` for every claim and mark illegible spans explicitly as `[unreadable/OCR uncertain]`.

## Mandatory Verification Gate

Do not declare completion until all checks below pass with observed output:

- [ ] Report states exact parser used, page/sheet coverage (`M/N`), and scanned-vs.-digital detection result.
- [ ] Extracted numeric tables reconciled arithmetically (row/column sums verified or discrepancies flagged).
- [ ] Every quoted figure or clause carries an explicit `[page X]` / `[sheet!cell]` anchor (zero fabricated fills).

## Tool Coverage

- **Free**: Docling (MIT), `pdfplumber` (MIT), `pypdf`, `ocrmypdf` (Tesseract), MarkItDown, Pandoc, `openpyxl`, `pdftotext`/`pdfimages`, PyMuPDF (AGPL — flag for closed commercial distribution).
- **Commercial**: LlamaParse, Azure AI Document Intelligence, Google Document AI, Amazon Textract, Mistral OCR.
