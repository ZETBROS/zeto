---
name: screenplay-shot-craft
description: >-
  Develops screenplays (Fountain/Courier), storyboards, 180-degree blocking shot lists, continuity ledgers, and look/VFX breakdowns.
  Use when writing or diagnosing film scripts, tracking scene continuity, planning camera blocking/pacing, or building VFX/color shot lists.
  Do NOT use when executing timeline edits, FFmpeg pipelines, Remotion/Manim code, or NLE scripts (video-pipeline-edit), or mixing/mastering audio stems (sound-mix-master).
license: Apache-2.0
metadata:
  layer: "media-and-audio"
  version: "1.0.0"
  owner: "zeto-core"
---

# Movie, Screenwriting, and Story Craft

## Non-Negotiable Guardrails (Compaction-Safe Top Block)

1. **Never** write unfilmable internal thoughts ("She silently remembers..."), >4-line prose walls, or unsolicited camera/scene-number clutter in a spec script (because industry readers immediately reject novelistic prose); **instead** show strictly what the camera sees and microphone hears in present tense using Fountain / 12-pt Courier standard.
2. **Never** revise scenes across drafts without updating a scene-by-scene 5-axis continuity ledger (because revisions silently introduce time, travel, injury/state, prop, and character-knowledge breaks); **instead** maintain a continuity ledger and flag unresolved gaps explicitly as `[TO CONFIRM]`.
3. **Never** silently rewrite the writer's voice into generic dialogue during a continuity or script-doctor pass (because unrequested rewrites flatten character voice into cliché exposition); **instead** output a numbered diagnostic log or propose 3 bounded beat options for the writer to choose.
4. **Never** design a shot list as isolated frames without an overhead blocking map (because ignoring spatial axis breaks the 180-degree line, eyelines, and screen direction); **instead** lock the 180-degree axis, direction of travel, eyelines, and `>=30-degree` angle/shot-size shifts (unless explicitly motivated by a transitional move).
5. **Never** mix multiple numbered screenplay drafts inside one chat thread or paste NDA-protected scripts into unvetted external tools (because mixed threads hallucinate deleted scenes and risk leaks); **instead** isolate one context per numbered draft and confirm data-retention bounds first.
6. **Never** ship stiff essay-like speeches as everyday dialogue (because long written blocks fail when actors speak them aloud); **instead** keep routine dialogue beats crisp (`~30`-word ceiling unless deliberately a monologue), differentiate character rhythms, and verify via read-aloud check.

## Routing Boundaries

- **Use when**: Screenwriting (Fountain/Final Draft format), beat sheets, storyboarding, overhead blocking and shot lists, 5-axis continuity audits, pacing, look/color planning, and VFX shot breakdowns.
- **Do NOT use when**: Video timeline editing, FFmpeg transcoding, NLE scripting, or Remotion/Manim rendering (`video-pipeline-edit`), or audio/SFX mixing and mastering (`sound-mix-master`).

## Workflow

1. **Lock Format & Target Runtime**: Confirm spec vs. shooting script, genre/tone, logline, and target page count (`~1 page ~= 1 min +-20%`).
2. **Maintain Master Continuity Ledger**: Track story day/time, location slugline, character physical/emotional state, who-knows-what, wardrobe, and key props per scene.
3. **Draft or Diagnose One Scene at a Time**: Follow clean Fountain syntax with visual present-tense action (`<=4` lines/paragraph) and playable dialogue; during critiques, report issues without hijacking the author's voice.
4. **Map Spatial Blocking & Shot List**: Draw an overhead blocking map locking the 180-degree line, screen direction, eyelines, lens/angle shifts (`>=30` deg), and color/VFX handoff notes.
5. **Audit Continuity & Speakability**: Cross-check all 5 continuity axes against the ledger and run a read-aloud pacing check.

## Mandatory Verification Gate

Do not declare completion until all checks below pass with observed output:

- [ ] Valid Fountain/screenplay format confirmed (consistent location sluglines, zero unfilmable thought lines, `<=4`-line action blocks).
- [ ] 5-axis continuity ledger (time, travel, state/injury, props, knowledge) updated with unresolved items marked `[TO CONFIRM]`.
- [ ] Shot lists include an overhead blocking map verifying 180-degree axis, screen direction, eyelines, and `>=30-degree` cut separation.

## Tool Coverage

- **Free**: Fountain syntax, Beat, Highland (free tier), Storyboarder, Blender Grease Pencil (previs), Markdown/CSV continuity ledgers.
- **Commercial**: Final Draft, Fade In, StudioBinder, Celtx, Frame.io, ShotGrid / Flow Production Tracking.
