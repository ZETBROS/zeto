# PPTX & DOCX Visual QA and OOXML Hygiene Reference

Load this file only when generating or modifying PowerPoint (`.pptx`) or Word (`.docx`) deliverables.

## OOXML Packaging Hygiene

1. **No ZIP Directory Entries**: When manually unzipping/repacking OOXML parts (`word/document.xml`, `ppt/slides/slide1.xml`), exclude directory entries (`zip -r -D` or `zip -d archive.docx '*/'`) so Word Web / Office 365 opens the archive cleanly.
2. **Valid Relationship & Content-Type IDs**: Every added image, chart, or slide part must have matching entries in `[Content_Types].xml` and the relevant `.rels` file.
3. **Preserve Existing Styles**: When editing an existing `.docx` or `.pptx`, reuse the document's existing theme colors, font scheme, and paragraph styles rather than overriding every run inline.

## Visual Render QA Pipeline

1. Probe `soffice` and `pdftoppm` availability before claiming visual QA will run.
2. Convert to PDF with an isolated user profile:
   - `soffice -env:UserInstallation=file:///tmp/lo_profile_qa --headless --convert-to pdf --outdir /tmp/qa deliverable.pptx`
3. Rasterize every page/slide to PNG (`150` DPI is crisp and compact):
   - `pdftoppm -png -r 150 /tmp/qa/deliverable.pdf /tmp/qa/page`
4. Inspect every generated `page-*.png` visually for:
   - Clipped text boxes or overflowing tables
   - Overlapping labels, icons, or chart legends
   - Orphan headings at the bottom of a DOCX page
   - Low-contrast text over tinted shapes or images
   - Dense bullet walls (keep slides scannable with concise blocks and speaker notes)

## Checklist

- [ ] Every rendered PNG slide/page inspected with zero clipping, overlap, or orphan headings.
- [ ] Repackaged OOXML contains zero directory entries and opens cleanly in LibreOffice without repair warnings.
