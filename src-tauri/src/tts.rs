use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use tokio::sync::{broadcast, Semaphore};

pub const DEFAULT_VOICE_ID: &str = "juniper";
pub const PHONON_MODEL_REPO: &str = "gradium/phonon-31m-en";
pub const PHONON_MODEL_REV: &str = "a924866d9e6e2ad91fc3c797d3ef28587f021026";
pub const PHONON_VOICES_REPO: &str = "gradium/phonon-voices";
pub const PHONON_VOICES_REV: &str = "6eb682034a8b7ddf8b0cc14664975b93f1bcb403";
pub const PTTS_VERSION: &str = "0.10.1";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub hf_voice_id: &'static str,
    pub hf_filename: &'static str,
    pub gender: &'static str,
    pub age: &'static str,
    pub description: &'static str,
}

pub const VOICE_CATALOG: &[VoiceInfo] = &[
    VoiceInfo {
        id: "juniper",
        name: "Juniper",
        hf_voice_id: "NIWIOv5vTi5eRMj8",
        hf_filename: "voices/NIWIOv5vTi5eRMj8.safetensors",
        gender: "female",
        age: "Young Adult",
        description: "Cheerful presence with real resonance, personable and decisive.",
    },
    VoiceInfo {
        id: "marlowe",
        name: "Marlowe",
        hf_voice_id: "Bla6SbVMczYnOhfK",
        hf_filename: "voices/Bla6SbVMczYnOhfK.safetensors",
        gender: "female",
        age: "Young Adult",
        description: "Bubbly, warm young American voice ideal for friendly assistant chats.",
    },
    VoiceInfo {
        id: "everly",
        name: "Everly",
        hf_voice_id: "vjFyp2BcCyTlUmYb",
        hf_filename: "voices/vjFyp2BcCyTlUmYb.safetensors",
        gender: "female",
        age: "Middle-age",
        description: "Rounded, soft-edged tone with an easy, relaxed delivery.",
    },
    VoiceInfo {
        id: "trevor",
        name: "Trevor",
        hf_voice_id: "0zLApsZfVLLNaEGl",
        hf_filename: "voices/0zLApsZfVLLNaEGl.safetensors",
        gender: "male",
        age: "Middle-age",
        description: "Buoyant energy over a resonant mid-low core, crisp consonants.",
    },
    VoiceInfo {
        id: "russell",
        name: "Russell",
        hf_voice_id: "_6Aslh2DxfmnRLmP",
        hf_filename: "voices/_6Aslh2DxfmnRLmP.safetensors",
        gender: "male",
        age: "Adult",
        description: "High-energy American voice that pushes and encourages.",
    },
    VoiceInfo {
        id: "preston",
        name: "Preston",
        hf_voice_id: "qIxlZ7Ei8KvWlyQH",
        hf_filename: "voices/qIxlZ7Ei8KvWlyQH.safetensors",
        gender: "male",
        age: "Middle-age",
        description: "Trim, focused delivery with steady, low-set clarity.",
    },
];

const MODEL_FILES: &[&str] = &[
    "config.json",
    "tokenizer.json",
    "model.q8.gguf",
    "default-voice.safetensors",
];

struct DownloadState {
    downloaded: u64,
    total: u64,
    stage: String,
    error: Option<String>,
}

static DOWNLOADING: AtomicBool = AtomicBool::new(false);
static DL_STATE: OnceLock<Mutex<DownloadState>> = OnceLock::new();
static SYNTH_LOCK: OnceLock<Semaphore> = OnceLock::new();

fn dl_state() -> &'static Mutex<DownloadState> {
    DL_STATE.get_or_init(|| {
        Mutex::new(DownloadState {
            downloaded: 0,
            total: 75_000_000,
            stage: "idle".to_string(),
            error: None,
        })
    })
}

fn synth_sem() -> &'static Semaphore {
    SYNTH_LOCK.get_or_init(|| Semaphore::new(1))
}

pub fn find_voice(id_or_name: &str) -> Option<&'static VoiceInfo> {
    let q = id_or_name.trim().to_ascii_lowercase();
    if q.is_empty() {
        return None;
    }
    VOICE_CATALOG.iter().find(|v| {
        v.id.eq_ignore_ascii_case(&q)
            || v.name.eq_ignore_ascii_case(&q)
            || v.hf_voice_id.eq_ignore_ascii_case(&q)
    })
}

pub fn active_voice_or_default(id_opt: Option<&str>) -> &'static VoiceInfo {
    id_opt
        .and_then(find_voice)
        .unwrap_or(&VOICE_CATALOG[0])
}

pub fn tts_root(data_dir: &Path) -> PathBuf {
    data_dir.join("tts")
}

pub fn ptts_bin_path(data_dir: &Path) -> PathBuf {
    let bin_name = if cfg!(windows) { "ptts.exe" } else { "ptts" };
    tts_root(data_dir).join("bin").join(bin_name)
}

pub fn model_dir(data_dir: &Path) -> PathBuf {
    tts_root(data_dir).join("model")
}

pub fn voices_dir(data_dir: &Path) -> PathBuf {
    tts_root(data_dir).join("voices")
}

pub fn voice_file_path(data_dir: &Path, voice: &VoiceInfo) -> PathBuf {
    voices_dir(data_dir).join(format!("{}.safetensors", voice.id))
}

pub fn is_installed(data_dir: &Path) -> bool {
    if !ptts_bin_path(data_dir).is_file() {
        return false;
    }
    let mdir = model_dir(data_dir);
    for f in MODEL_FILES {
        if !mdir.join(f).is_file() {
            return false;
        }
    }
    VOICE_CATALOG.iter().all(|v| voice_file_path(data_dir, v).is_file())
}

pub fn status(data_dir: &Path, current_voice_id: Option<&str>) -> Value {
    let installed = is_installed(data_dir);
    let downloading = DOWNLOADING.load(Ordering::SeqCst);
    let (downloaded, total, stage, error) = dl_state()
        .lock()
        .map(|s| (s.downloaded, s.total, s.stage.clone(), s.error.clone()))
        .unwrap_or((0, 75_000_000, "idle".to_string(), None));
    let active = active_voice_or_default(current_voice_id);
    let voices: Vec<Value> = VOICE_CATALOG
        .iter()
        .map(|v| {
            json!({
                "id": v.id,
                "name": v.name,
                "gender": v.gender,
                "age": v.age,
                "description": v.description,
                "installed": voice_file_path(data_dir, v).is_file(),
            })
        })
        .collect();
    json!({
        "ok": true,
        "engine": "phonon-31m-en",
        "license": "Apache-2.0 / MIT",
        "installed": installed,
        "downloading": downloading,
        "downloadedBytes": downloaded,
        "totalBytes": total,
        "stage": if installed && !downloading { "ready".to_string() } else { stage },
        "error": error,
        "activeVoiceId": active.id,
        "voices": voices,
    })
}

fn ptts_archive_spec() -> Result<(&'static str, &'static str, bool), String> {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    return Ok((
        "https://github.com/gradium-ai/xn-ptts/releases/download/v0.10.1/ptts-0.10.1-x86_64-pc-windows-msvc.zip",
        "b401dbd4f839ada94c448a7aeb1b06a9bc8240ab056bb33bee3bc2e807c24c11",
        true,
    ));
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    return Ok((
        "https://github.com/gradium-ai/xn-ptts/releases/download/v0.10.1/ptts-0.10.1-aarch64-apple-darwin.tar.gz",
        "63961312023640d2c941a48352e0e8519f5899e35665c7fdc3cd440f0608a0a3",
        false,
    ));
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    return Ok((
        "https://github.com/gradium-ai/xn-ptts/releases/download/v0.10.1/ptts-0.10.1-x86_64-apple-darwin.tar.gz",
        "ee56ecf3ac45e8df523cca190b300f7fd1998b11af9d46b7e33e5644057d6f87",
        false,
    ));
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    return Ok((
        "https://github.com/gradium-ai/xn-ptts/releases/download/v0.10.1/ptts-0.10.1-x86_64-unknown-linux-gnu.tar.gz",
        "e0a03ede9b6e9759339fab4427e0f63b5d4b5a310a4d587491166583ef02df35",
        false,
    ));
    #[cfg(not(any(
        all(target_os = "windows", target_arch = "x86_64"),
        all(target_os = "macos", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "x86_64"),
    )))]
    Err("Prebuilt ptts binary is not available for this OS/architecture.".to_string())
}

fn update_progress(
    events_tx: Option<&broadcast::Sender<Value>>,
    stage: &str,
    downloaded: u64,
    total: u64,
    error: Option<String>,
) {
    if let Ok(mut s) = dl_state().lock() {
        s.stage = stage.to_string();
        s.downloaded = downloaded;
        s.total = total;
        s.error = error.clone();
    }
    if let Some(tx) = events_tx {
        let _ = tx.send(json!({
            "type": "tts_download_progress",
            "stage": stage,
            "downloadedBytes": downloaded,
            "totalBytes": total,
            "error": error,
        }));
    }
}

async fn download_bytes(
    client: &reqwest::Client,
    url: &str,
    base_downloaded: u64,
    total_est: u64,
    stage: &str,
    events_tx: Option<&broadcast::Sender<Value>>,
) -> Result<Vec<u8>, String> {
    use futures_util::StreamExt;
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Download failed for {url}: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Download failed ({}) for {url}", resp.status()));
    }
    let mut stream = resp.bytes_stream();
    let mut buf = Vec::new();
    let mut last_emit = 0u64;
    while let Some(chunk) = stream.next().await {
        let bytes = chunk.map_err(|e| format!("Stream error for {url}: {e}"))?;
        buf.extend_from_slice(&bytes);
        let cur = base_downloaded + buf.len() as u64;
        if cur.saturating_sub(last_emit) >= 128 * 1024 {
            last_emit = cur;
            update_progress(events_tx, stage, cur, total_est.max(cur), None);
        }
    }
    Ok(buf)
}

fn verify_sha256(bytes: &[u8], expected_hex: &str) -> Result<(), String> {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let actual = format!("{:x}", hasher.finalize());
    if !actual.eq_ignore_ascii_case(expected_hex) {
        return Err(format!(
            "SHA-256 verification failed for ptts archive (expected {expected_hex}, got {actual})."
        ));
    }
    Ok(())
}

fn extract_ptts_zip(archive: &[u8], dest_exe: &Path) -> Result<(), String> {
    let cursor = std::io::Cursor::new(archive);
    let mut zip = zip::ZipArchive::new(cursor).map_err(|e| format!("Invalid ptts zip: {e}"))?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| format!("Zip entry error: {e}"))?;
        let name = entry.name().replace('\\', "/");
        if name.ends_with("/ptts.exe") || name == "ptts.exe" {
            if let Some(parent) = dest_exe.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let tmp = dest_exe.with_extension("exe.tmp");
            let mut out = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
            out.flush().map_err(|e| e.to_string())?;
            drop(out);
            std::fs::rename(&tmp, dest_exe).map_err(|e| e.to_string())?;
            return Ok(());
        }
    }
    Err("ptts.exe not found inside release archive.".to_string())
}

#[cfg(not(windows))]
fn extract_ptts_tgz(archive: &[u8], dest_bin: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let parent = dest_bin.parent().ok_or("Missing bin parent dir")?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let tmp_tgz = parent.join("ptts.tmp.tar.gz");
    std::fs::write(&tmp_tgz, archive).map_err(|e| e.to_string())?;
    let status = std::process::Command::new("tar")
        .args(["-xzf"])
        .arg(&tmp_tgz)
        .arg("-C")
        .arg(parent)
        .status()
        .map_err(|e| format!("Failed to extract ptts archive: {e}"))?;
    let _ = std::fs::remove_file(&tmp_tgz);
    if !status.success() {
        return Err("tar extraction failed for ptts archive.".to_string());
    }
    if !dest_bin.is_file() {
        if let Ok(entries) = std::fs::read_dir(parent) {
            for ent in entries.flatten() {
                let candidate = ent.path().join("ptts");
                if candidate.is_file() {
                    std::fs::rename(&candidate, dest_bin).map_err(|e| e.to_string())?;
                    break;
                }
            }
        }
    }
    if !dest_bin.is_file() {
        return Err("ptts binary not found after extraction.".to_string());
    }
    let mut perms = std::fs::metadata(dest_bin).map_err(|e| e.to_string())?.permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(dest_bin, perms).map_err(|e| e.to_string())?;
    Ok(())
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension(format!(
        "{}.tmp",
        path.extension().and_then(|e| e.to_str()).unwrap_or("bin")
    ));
    std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

/// Atomically marks the download as started before spawning the background task
/// so the immediate HTTP response always reports `downloading: true`.
pub fn begin_download(events_tx: Option<&broadcast::Sender<Value>>) -> bool {
    if DOWNLOADING.swap(true, Ordering::SeqCst) {
        return false;
    }
    update_progress(events_tx, "Starting download…", 0, 75_000_000, None);
    true
}

pub async fn run_marked_install(
    data_dir: PathBuf,
    events_tx: Option<broadcast::Sender<Value>>,
) -> Result<(), String> {
    let res = install_inner(&data_dir, events_tx.as_ref()).await;
    DOWNLOADING.store(false, Ordering::SeqCst);
    if let Err(ref e) = res {
        let cur = dl_state().lock().map(|s| s.downloaded).unwrap_or(0);
        update_progress(events_tx.as_ref(), "error", cur, 75_000_000, Some(e.clone()));
    }
    res
}

pub async fn ensure_installed(
    data_dir: PathBuf,
    events_tx: Option<broadcast::Sender<Value>>,
) -> Result<(), String> {
    if is_installed(&data_dir) {
        update_progress(events_tx.as_ref(), "ready", 75_000_000, 75_000_000, None);
        return Ok(());
    }
    if !begin_download(events_tx.as_ref()) {
        return Err("Phonon TTS download is already in progress.".to_string());
    }
    run_marked_install(data_dir, events_tx).await
}

async fn install_inner(
    data_dir: &Path,
    events_tx: Option<&broadcast::Sender<Value>>,
) -> Result<(), String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(180))
        .user_agent(format!("Zeto/{PTTS_VERSION}"))
        .build()
        .map_err(|e| e.to_string())?;
    let total_est: u64 = 75_000_000;
    let mut done: u64 = 0;

    // 1. Download & SHA-256 verify official ptts binary.
    let bin_path = ptts_bin_path(data_dir);
    if !bin_path.is_file() {
        let (url, sha256, is_zip) = ptts_archive_spec()?;
        update_progress(events_tx, "Downloading Phonon runtime…", done, total_est, None);
        let bytes = download_bytes(&client, url, done, total_est, "Downloading Phonon runtime…", events_tx).await?;
        verify_sha256(&bytes, sha256)?;
        if is_zip {
            extract_ptts_zip(&bytes, &bin_path)?;
        } else {
            #[cfg(not(windows))]
            extract_ptts_tgz(&bytes, &bin_path)?;
            #[cfg(windows)]
            return Err("Unexpected archive format on Windows.".to_string());
        }
        done += bytes.len() as u64;
        update_progress(events_tx, "Runtime verified", done, total_est, None);
    }

    // 2. Download Phonon 31M Q8 checkpoint files (Apache 2.0, ungated).
    let mdir = model_dir(data_dir);
    for fname in MODEL_FILES {
        let dest = mdir.join(fname);
        if dest.is_file() {
            done += std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
            continue;
        }
        let url = format!("https://huggingface.co/{PHONON_MODEL_REPO}/resolve/{PHONON_MODEL_REV}/{fname}");
        let stage = format!("Downloading {fname}…");
        update_progress(events_tx, &stage, done, total_est, None);
        let bytes = download_bytes(&client, &url, done, total_est, &stage, events_tx).await?;
        write_atomic(&dest, &bytes)?;
        done += bytes.len() as u64;
    }

    // 3. Download the 6 requested English voices (Apache 2.0, ungated).
    for v in VOICE_CATALOG {
        let dest = voice_file_path(data_dir, v);
        if dest.is_file() {
            done += std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
            continue;
        }
        let url = format!(
            "https://huggingface.co/{PHONON_VOICES_REPO}/resolve/{PHONON_VOICES_REV}/{}",
            v.hf_filename
        );
        let stage = format!("Downloading voice {}…", v.name);
        update_progress(events_tx, &stage, done, total_est, None);
        let bytes = download_bytes(&client, &url, done, total_est, &stage, events_tx).await?;
        write_atomic(&dest, &bytes)?;
        done += bytes.len() as u64;
    }

    update_progress(events_tx, "ready", done, done.max(total_est), None);
    Ok(())
}

pub fn speed_to_duration_delta(speed: f32) -> f32 {
    // 1.0 = normal (0.0), >1.0 = faster (negative delta), <1.0 = slower (positive delta).
    ((1.0 - speed.clamp(0.7, 1.4)) * 0.6).clamp(-0.3, 0.3)
}

pub async fn synthesize_wav(
    data_dir: PathBuf,
    voice_id: Option<&str>,
    text: &str,
    speed: Option<f32>,
) -> Result<(Vec<u8>, &'static VoiceInfo), String> {
    if !is_installed(&data_dir) {
        return Err("TTS_NOT_INSTALLED".to_string());
    }
    let clean = text.trim();
    if clean.is_empty() {
        return Err("Nothing to speak.".to_string());
    }
    let voice = active_voice_or_default(voice_id);
    let _permit = synth_sem()
        .acquire()
        .await
        .map_err(|_| "TTS synthesizer unavailable.".to_string())?;

    let tmp_dir = tts_root(&data_dir).join("tmp");
    std::fs::create_dir_all(&tmp_dir).map_err(|e| e.to_string())?;
    let nonce = uuid::Uuid::new_v4().simple().to_string();
    let in_txt = tmp_dir.join(format!("say-{nonce}.txt"));
    let out_wav = tmp_dir.join(format!("say-{nonce}.wav"));
    let capped: String = clean.chars().take(4_000).collect();
    std::fs::write(&in_txt, capped.as_bytes()).map_err(|e| e.to_string())?;

    let bin = ptts_bin_path(&data_dir);
    let mdir = model_dir(&data_dir);
    let vfile = voice_file_path(&data_dir, voice);
    let delta = speed.map(speed_to_duration_delta);

    let res = tokio::task::spawn_blocking(move || {
        let mut cmd = std::process::Command::new(&bin);
        cmd.arg("--model")
            .arg(&mdir)
            .args(["--lang", "en", "--quant", "q8"])
            .arg("--voice")
            .arg(&vfile)
            .arg("--file")
            .arg(&in_txt)
            .arg("-o")
            .arg(&out_wav);
        if let Some(d) = delta {
            if d.abs() >= 0.02 {
                cmd.args(["--condition", &format!("duration_delta={d:.2}")]);
            }
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let output = cmd.output().map_err(|e| format!("Failed to run ptts: {e}"));
        let _ = std::fs::remove_file(&in_txt);
        let output = output?;
        if !output.status.success() {
            let _ = std::fs::remove_file(&out_wav);
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("Phonon TTS failed: {}", stderr.trim()));
        }
        let wav = std::fs::read(&out_wav).map_err(|e| format!("Failed to read WAV output: {e}"));
        let _ = std::fs::remove_file(&out_wav);
        wav
    })
    .await
    .map_err(|e| format!("TTS task failed: {e}"))??;

    Ok((res, voice))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_contains_all_six_requested_voices() {
        for name in ["Juniper", "Marlowe", "Everly", "Trevor", "Russell", "Preston"] {
            let found = find_voice(name).unwrap_or_else(|| panic!("missing voice {name}"));
            assert_eq!(found.name, name);
            assert!(find_voice(found.id).is_some());
            assert!(find_voice(&name.to_uppercase()).is_some());
            assert!(find_voice(found.hf_voice_id).is_some());
        }
        assert!(find_voice("nonexistent_voice").is_none());
        assert_eq!(active_voice_or_default(None).id, "juniper");
        assert_eq!(active_voice_or_default(Some("invalid")).id, "juniper");
        assert_eq!(active_voice_or_default(Some("Trevor")).id, "trevor");
    }

    #[test]
    fn speed_maps_to_safe_duration_delta() {
        assert!((speed_to_duration_delta(1.0)).abs() < 1e-6);
        assert!(speed_to_duration_delta(1.3) < 0.0);
        assert!(speed_to_duration_delta(0.8) > 0.0);
        assert!(speed_to_duration_delta(5.0) >= -0.3);
        assert!(speed_to_duration_delta(0.1) <= 0.3);
    }
}
