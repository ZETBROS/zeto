# Adobe Premiere Pro UXP (25.6+) vs. CEP Reference

Load this file only when automating timelines, markers, sequences, or exports in Adobe Premiere Pro.

## Version & Platform Split (CEP -> UXP)

1. **Check Installed Premiere Pro Version First**:
   - **Premiere Pro 25.6+**: Supports modern **UXP** plugins (asynchronous JS APIs, `premierepro` module, explicit `executeTransaction` undo grouping).
   - **Premiere Pro < 25.6 (or missing UXP API parity)**: Uses legacy **CEP** panels + ExtendScript (`app.project`, `qe` undocumented DOM). Note that Adobe is phasing out CEP (new marketplace submissions stop Dec 2027, runtime disabled Dec 2028) — prefer UXP whenever the needed API exists on 25.6+.
2. **Project Backup Mandate**:
   - Scripted edits in Premiere Pro do not always produce a single atomic Ctrl+Z undo across bin/sequence/effect operations. Always duplicate the `.prproj` file (or sequence) before running automation.
3. **Timebase Precision**:
   - Premiere Pro internally stores timeline positions in **ticks** (`254,016,000,000` ticks/second). Avoid floating-point drift when computing frame boundaries (`23.976` / `29.97` drop-frame vs. non-drop-frame); convert cleanly using the sequence timebase APIs.
4. **Verify Readback**:
   - After inserting clips, markers, or transitions, query sequence clip count/in-out points via the API and confirm expected changes without offline media warnings.
