# Shadow Vault

**Shadow Vault** is Zeto's built-in, non-Git, pure-Rust version tracking and rollback engine (`src-tauri/src/shadow_vault.rs`, `src-tauri/src/shadow_vault_fs.rs`, `src-tauri/src/shadow_diff.rs`). It protects local workspace folders that do not have a `.git` repository — automatically capturing snapshots, computing word-level diffs, previewing rollbacks, and letting you safely revert an entire checkpoint or a single file.

> When a workspace already contains a `.git` directory, Zeto automatically uses native Git status/diff/checkpoint flows instead of activating Shadow Vault for agent turns.

---

## Storage Architecture

Shadow Vault separates **content blobs** (on disk) from **workspace manifests and checkpoint records** (in `redb`):

### Content-Addressed Blobs
- **Location:** `<data_dir>/snapshots/blobs/<xx>/<sha256>.z`
  - `<xx>` is the first 2 lowercase hex characters of the file's SHA-256 digest (256-bucket directory sharding).
  - Each file payload is compressed using pure-Rust zlib (`flate2::Compression::fast()`).
- **Deduplication:** Identical file contents across different revisions, checkpoints, or workspaces share a single blob file on disk.
- **Atomic Writes:** New blobs are written to a temporary `tmp-<uuid>` sibling file and renamed into place so crashes never leave half-written blobs.
- **Fast Stat Cache:** During workspace walks, unchanged files whose byte size and `mtime_ms` match the cached manifest (and whose blob file exists) skip re-reading and re-hashing.
- **Space Accounting:** `GET /api/vault/stats` computes `uniqueBlobs`, `logicalBytes`, `storedBytes`, and `dedupSavedPct`.

### Metadata & Checkpoint Records (`redb`)
Per-workspace state is stored in the `kv_state` table of `<data_dir>/zeto.redb` under key:

```text
shadow_vault_v1::<lexically_normalized_workspace_path>
```

Each workspace vault stores:
- `initialized` — Whether the initial baseline scan has completed.
- `head` — Latest known manifest mapping normalized relative keys to `FileRef` (`sha256`, `size`, `mtime_ms`, `is_binary`).
- `baseline` — Per-file snapshot reference captured before active turn/edit changes (used to power the **Diff** tab).
- `display_paths` — Original casing of relative paths (map keys are lowercased on Windows).
- `checkpoints` — Ordered list of `CheckpointRecord` entries containing `id`, `label`, `trigger` (`turn`, `command`, `manual`, `rollback`), `created_at`, `created_at_ms`, `files_changed`, `added`, `removed`, `truncated`, `skipped_paths`, and full `manifest`.

---

## Diff Engine (`shadow_diff.rs`)

Shadow Vault ships a pure-Rust diff engine with zero external `diff` or `git` binaries required:

- **Algorithm:** Myers `O((N + M)D)` edit script over line slices after trimming matching prefixes and suffixes.
- **Safety Bounds:**
  - `MAX_MYERS_D = 400` — If a single file's edit distance exceeds `400`, the engine falls back cleanly to a contiguous delete+add block rather than stalling memory or CPU.
  - `MAX_DIFF_LINES = 400` — Large diffs keep `3` lines of context around each change and fold intervening unchanged spans into gap markers (`⋯ N unchanged lines omitted ⋯`).
- **Inline Word-Level Segments:** For adjacent deleted/added line blocks (pairing up to `24` lines per hunk, skipping lines longer than `600` characters), lines are tokenized into alphanumeric/underscore words, whitespace runs, and punctuation, then diffed with Myers (`max_d = 96`). Each emitted line carries optional `segs` entries (`ctx`, `del`, `add`) for crisp inline highlighting.
- **Binary File Detection:** Files containing a null byte (`\0`) or invalid UTF-8 are marked `is_binary: true` and summarized as `Binary file added / deleted / modified (X → Y)`.
- **Line-Ending Cleanliness:** Files whose normalized lines match identically (`a.lines().eq(b.lines())`) are pruned from the active baseline so CRLF/trailing-newline noise does not clutter the Diff view.

---

## Snapshots, Dry-Run Preview & Restore Safety

### Automatic & Manual Capture
- **Turn Lifecycle:** `ensure_turn_vault` initializes tracking before an agent turn starts; `finish_turn_vault` captures a `"turn"` checkpoint when files changed.
- **Direct Edits:** `record_direct_edit` immediately stores old and new blobs and updates `baseline` / `head`.
- **Manual Checkpoints:** Click **Snapshot** in the Workbench Vault History panel (or call `POST /api/vault/checkpoints`) to record a named `"manual"` checkpoint.

### Dry-Run Preview
Calling `POST /api/vault/restore` with `dryRun: true` inspects the target checkpoint against the current workspace without modifying a single file on disk, returning:

- `restoreCount` & `restoreFiles` — Files that will be created or overwritten.
- `deleteCount` & `deleteFiles` — Newly added files that will be removed.

In the Workbench UI, clicking **Restore** triggers this dry-run preview first and displays the exact file counts; changes apply only after clicking **Confirm**.

### Safety Checkpoints Before Restore
Both full checkpoint rollback and single-file revert follow a strict **verify → snapshot → mutate** protocol:

1. **Containment & Blob Verification:** Every target path is verified with `is_path_within_ws` (lexical normalization plus canonicalized parent symlink checking), and every required blob is decompressed in memory **before** touching disk.
2. **Pre-Restore Safety Backup:** A `"rollback"` checkpoint labeled `Before rollback to <label>` (or `Before revert <relative_path>`) is persisted to `redb` **before** any file is overwritten or deleted — ensuring every rollback is itself reversible.
3. **Atomic Disk Writes:** Restored files are written to a temporary `.zeto-tmp-<uuid>` file, clearing any read-only attribute first, and atomically renamed into place. Deletions similarly clear read-only flags and refuse to delete directories or non-regular files.
4. **Truncation & Skip Protection:** If a checkpoint was marked `truncated` (hit the scan cap) or a file appeared in `skipped_paths` (e.g., exceeded `5 MB` or was unreadable), Shadow Vault **refuses to auto-delete** that file during rollback or infer its deletion during single-file revert.

### Per-File Revert
`POST /api/vault/restore-file` reverts a single file either to:
- The active turn **baseline** (when no `checkpointId` is provided), or
- A specific historical **checkpoint** (`checkpointId` provided).

If the file did not exist in the baseline/checkpoint (and the checkpoint was neither truncated nor skipped it), reverting removes the newly added file and reports `action: "deleted_added_file"`. Otherwise it restores the prior contents and reports `action: "restored"`.

---

## Limits & Skipped Directories

| Limit / Rule | Value | Behavior |
| --- | --- | --- |
| **Per-File Size Cap** | `5 MB` (`5,242,880` bytes) | Files larger than 5 MB are skipped and recorded in `skipped_paths` (never auto-deleted on rollback). |
| **Scan File Cap** | `4,000` files | Walks exceeding 4,000 regular files set `truncated: true` so rollback will not delete unvisited files. |
| **Symlinks** | Skipped | Directory walks skip symbolic links; restores reject symlinked parent directories escaping the workspace. |
| **Skipped Directories** | 18 built-in names (case-insensitive) | `.git`, `node_modules`, `target`, `dist`, `build`, `__pycache__`, `.venv`, `venv`, `.next`, `.nuxt`, `.cache`, `.cargo`, `vendor`, `.idea`, `.vscode`, `coverage`, `.pytest_cache`, `.mypy_cache` |
| **Diff Line Cap** | `400` lines (`MAX_DIFF_LINES`) | Excess unchanged lines fold into gap markers; extreme diffs truncate cleanly. |
| **Myers Edit Distance Cap** | `400` (lines) / `96` (inline word tokens) | Graceful fallback when files are heavily rewritten. |

---

## Retention Policy

- **Local Blobs — Unlimited Retention:** Compressed SHA-256 blobs under `<data_dir>/snapshots/blobs/` have **no automatic time-based expiration, TTL, or background cleanup job**. Your snapshot data stays stored locally until you explicitly delete it or revert/remove tracked files.
- **Checkpoint Ring:** Each workspace maintains up to `40` checkpoint records (`MAX_CHECKPOINTS = 40`) in `redb` to keep manifest lookups instant, while underlying content-addressed blobs persist on disk with no scheduled purge.

---

## HTTP API Endpoints

All Shadow Vault endpoints require the local Bearer session token:

| Method & Path | Purpose |
| --- | --- |
| `GET /api/vault/checkpoints` | List checkpoints for a workspace (newest first) |
| `POST /api/vault/checkpoints` | Create a manual named checkpoint |
| `GET /api/vault/diff` | Diff a specific checkpoint against the current workspace on disk |
| `POST /api/vault/restore` | Dry-run preview (`dryRun: true`) or full restore (`dryRun: false`) with automatic safety checkpoint |
| `POST /api/vault/restore-file` | Revert a single file to its active baseline or a chosen checkpoint |
| `GET /api/vault/stats` | Return checkpoint count, tracked files, unique blobs, logical/stored bytes, and dedup savings % |
