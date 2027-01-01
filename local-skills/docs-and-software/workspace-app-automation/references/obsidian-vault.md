# Obsidian Vault, YAML Frontmatter, and Bases Reference

Load this file only when scripting, cleaning, querying, or migrating local Obsidian vaults.

## Obsidian YAML Frontmatter Rules

Obsidian's Properties parser is stricter than generic Markdown parsers:
1. Opening `---` MUST be on **line 1** (zero leading blank lines, comments, or BOM characters).
2. Quote every wikilink value in YAML: use `related: "[[Project Note]]"` (unquoted `[[Note]]` parses as nested YAML arrays and breaks Properties).
3. Keep properties **flat** (scalars or flat lists of scalars); avoid nested YAML objects inside frontmatter.
4. Avoid duplicate keys, trailing tabs, or missing space after `:` (`key:value` fails; use `key: value`).
5. Use ISO dates (`YYYY-MM-DD` or `YYYY-MM-DDTHH:mm:ss`) for date/datetime properties, and valid `tags` arrays without leading `#` inside YAML (`tags: [work, q4]`).

## Cloud Sync & Safe Batch Edits

1. **Check Cloud Hydration**: For vaults in iCloud Drive, OneDrive, or Dropbox, confirm files are marked locally available ("Keep Downloaded") before running Python/Node scripts so cloud stubs are not misread as empty files.
2. **Preserve `.obsidian/`**: Never blindly overwrite `.obsidian/workspace.json` or plugin configs without closing Obsidian or backing up `.obsidian/`.
3. **Obsidian Bases (`.base`) vs. Dataview**: Check whether the user relies on core `.base` files or the community Dataview plugin before generating query syntax.
4. **Obsidian -> Notion Export Caveats**: Explicitly convert or flag `[[wikilinks]]`, `![[embeds]]`, `> [!callout]` blocks, `%%comments%%`, and Dataview/Bases blocks before importing into Notion.

## Verification Checklist

- [ ] Backup copy or Git commit created before batch editing notes.
- [ ] YAML frontmatter parsed cleanly with a strict YAML parser (`pyyaml` `safe_load`) on every modified note.
- [ ] Dry-run tested on 1–3 notes and opened in Obsidian Properties view without "Invalid YAML" warnings.
