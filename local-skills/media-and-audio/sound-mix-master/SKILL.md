---
name: sound-mix-master
description: >-
  Designs SFX/Foley, voiceover/TTS processing, noise cleanup, mixing, and EBU R128 LUFS mastering using FFmpeg, SoX, Audacity, Reaper, or DAWs.
  Use when cleaning dialogue, normalizing loudness, mixing stems, checking mono compatibility/phase, or eliminating clipping and mud.
  Do NOT use when editing video timelines, codecs, or subtitles (video-pipeline-edit) or writing scripts/storyboards (screenplay-shot-craft).
license: Apache-2.0
compatibility: "Requires ffmpeg/ffprobe (or SoX/DAW) for loudness metering and audio processing"
metadata:
  layer: "media-and-audio"
  version: "1.0.0"
  owner: "zeto-core"
---

# Audio, Voiceover, SFX, Mixing, and Mastering

## Non-Negotiable Guardrails (Compaction-Safe Top Block)

1. **Never** run FFmpeg `loudnorm` without explicitly pinning output sample rate (`-ar 48000` for video/broadcast or `-ar 44100` for music) (because `loudnorm` internally upsamples to 192 kHz for true-peak analysis and silently writes 4x bloated 192 kHz WAV / 96 kHz AAC files); **instead** always pass `-ar 48000` or `-ar 44100`.
2. **Never** use 1-pass `loudnorm` for final delivery (because single-pass dynamic normalization drifts >2.5 LU off target and pumps dynamics, and 2-pass silently falls back to dynamic mode if target LRA < measured LRA or gain clips true peak); **instead** run 2-pass measurement + `linear=true` (setting target `LRA >= measured_LRA`) and re-measure with `ebur128`.
3. **Never** try to fix muddy track balance on the master bus or push a limiter into digital clipping (because global master EQ >2–3 dB and over-limiting crush transients); **instead** balance individual stems, apply per-track high-pass filtering (~30 Hz rumble, ~80–100 Hz voice) and subtractive EQ, leave `-3` to `-6 dB` headroom pre-master, and cap True Peak at `<= -1.0 dBTP`.
4. **Never** deliver a stereo mix or SFX bed without checking mono compatibility (because stereo wideners and phase-inverted layers vanish on phones, Bluetooth speakers, and club PAs); **instead** sum to mono to verify vocals/bass/kick survive and keep low frequencies below ~150 Hz centered in mono.
5. **Never** apply one generic loudness target across every platform (because broadcast, podcasts, web video, and music differ dramatically); **instead** match delivery spec (`-14 LUFS / -1 dBTP` web streaming, `-16 LUFS` podcasts/stereo video, `-23/-24 LUFS` EBU/ATSC broadcast, `-10` to `-12 LUFS` mastered music).
6. **Never** judge EQ or compression without loudness-matched A/B comparison (because louder always tricks the ear into sounding better and additive boosts pile up mud); **instead** prefer subtractive EQ carving and level-match against 2–3 genre reference tracks.

## Routing Boundaries

- **Use when**: SFX/Foley design, voiceover/TTS cleanup, dialogue leveling, noise reduction, stem mixing, EBU R128 loudness normalization, and mastering across FFmpeg, SoX, Audacity, Reaper, FL Studio, or Ableton Live.
- **Do NOT use when**: Video timeline editing, container/codec transcoding, or subtitles (`video-pipeline-edit`), or screenplay/storyboarding (`screenplay-shot-craft`).

## Workflow

1. **Inspect Raw Stems**: Probe all files via `ffprobe` and `ffmpeg -i in.wav -af "astats,ebur128=peak=true" -f null -` to inspect sample rate, bit depth, DC offset, noise floor, LUFS, and clipping.
2. **Clean & Gain-Stage Tracks**: High-pass sub-rumble, tame harsh sibilance, carve masking frequencies subtractively per stem, and establish dialogue > SFX > music hierarchy leaving `-3` to `-6 dB` peak headroom.
3. **Check Mono & Dynamics**: Apply gentle staged compression and sum mix to mono to verify zero phase cancellation (low end `<150 Hz` centered).
4. **Master / Normalize (2-Pass)**: Execute 2-pass FFmpeg `loudnorm` (`print_format=json` pass 1 -> measured inputs + `linear=true` + pinned `-ar 48000`/`44100` pass 2) or DAW limiter targeting delivery LUFS and `<= -1.0 dBTP`.
5. **Meter Final Output Independently**: Run a standalone `ebur128=peak=true` and `ffprobe` check on the final bounced file.

## Mandatory Verification Gate

Do not declare completion until all checks below pass with observed output:

- [ ] Independent `ffmpeg -af ebur128=peak=true` confirms Integrated LUFS within `+-0.5 LU` of target and True Peak `<= -1.0 dBTP` (zero clipping).
- [ ] `ffprobe` confirms intended output sample rate (`48000` or `44100 Hz`, NOT `192000 Hz`) and channel layout.
- [ ] Mono-sum check passed with zero phase-cancelled vocals/kick/bass.

## Tool Coverage

- **Free**: FFmpeg (`loudnorm`/`ebur128`/`astats`), `ffmpeg-normalize`, SoX, Audacity, Ardour, Vital/Surge XT, Freesound (CC0/CC-BY).
- **Commercial**: Reaper, Ableton Live, FL Studio, Logic Pro, Pro Tools, iZotope Ozone/RX, FabFilter, ElevenLabs.
