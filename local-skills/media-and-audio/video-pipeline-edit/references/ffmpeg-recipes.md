# FFmpeg & `ffprobe` Deterministic Recipes Reference

Load this file only when authoring or debugging FFmpeg/ffprobe video pipelines.

## 1. Mandatory Source Inspection (`ffprobe`)

Always probe inputs before building filtergraphs:
```text
ffprobe -v error -show_entries format=duration:stream=index,codec_type,codec_name,width,height,pix_fmt,r_frame_rate,avg_frame_rate,sample_rate -of json input.mp4
```
- If `r_frame_rate` differs noticeably from `avg_frame_rate`, the clip is likely **VFR** (common on screen recordings and phones). Normalize with `-fps_mode cfr -r 30` (or `60`) before timeline compositing.

## 2. Universal Web-Safe H.264 MP4 Export

```text
ffmpeg -y -i input.mov -vf "scale=trunc(iw/2)*2:trunc(ih/2)*2" -c:v libx264 -preset medium -crf 20 -pix_fmt yuv420p -c:a aac -b:a 192k -ar 48000 -movflags +faststart output.mp4
```

## 3. Frame-Accurate Trimming (Avoid Frozen Keyframe Starts)

- **Fast approximate cut (stream copy only when keyframe snap is acceptable)**: `-ss 00:00:10 -i in.mp4 -to 00:00:25 -c copy out.mp4`
- **Frame-accurate cut (required for clean edits)**: put `-ss` right before `-i` for fast coarse seek and re-encode (`-c:v libx264 -pix_fmt yuv420p -c:a aac`) so frame 0 is a clean IDR keyframe.

## 4. `-filter_complex` Mapping & Windows Subtitle Paths

- Place input flags strictly before `-i`, output flags before the output filename, and explicitly `-map "[vout]"` / `-map "[aout]"` for every labeled filtergraph output.
- **Windows `subtitles=` / `ass=` path trap**: `C:\path\subs.srt` breaks FFmpeg filter parsing because `:` and `\` are filter separators. Prefer running from the working directory with a relative filename (`subtitles='subs.srt'`) or escape both drive colon and slashes (`subtitles='C\:/path/subs.srt'`).
- **Caption readability**: Keep rendered captions `<=17–20` characters/second and max `2` lines.

## 5. Frame Extraction Verification

Extract start, middle, and end frames to confirm zero frozen opening frames or clipped overlays:
```text
ffmpeg -y -i output.mp4 -vf "fps=1/5" -vframes 6 verify_%02d.png
```
