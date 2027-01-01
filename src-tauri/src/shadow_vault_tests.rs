use super::*;
use std::path::PathBuf;

fn temp_db(tag: &str) -> (ZetoDb, PathBuf) {
    let dir = std::env::temp_dir().join(format!("zeto-vault-{tag}-{}", uuid::Uuid::new_v4().simple()));
    fs::create_dir_all(&dir).unwrap();
    let db = ZetoDb::open(Some(dir.clone())).unwrap();
    (db, dir)
}

#[test]
fn shell_delta_checkpoints_binary_dedup_and_rollback() {
    let (db, dir) = temp_db("full");
    let ws = dir.join("proj");
    fs::create_dir_all(&ws).unwrap();
    let ws_str = ws.to_string_lossy().to_string();
    let app = ws.join("app.py");
    fs::write(&app, "x = 1\ny = 2\n").unwrap();

    ensure_initialized(&db, &ws_str);
    // Simulate a PowerShell / Python script creating a new file + modifying app.py + writing binary
    fs::write(&app, "x = 10\ny = 2\n").unwrap();
    let gen = ws.join("gen.txt");
    fs::write(&gen, "hello from script\n").unwrap();
    let bin = ws.join("img.bin");
    fs::write(&bin, [0u8, 1, 2, 3, 255]).unwrap();

    let ck = capture_workspace_snapshot(&db, &ws_str, "command", "python script.py").unwrap();
    let ck_id = ck["id"].as_str().unwrap().to_string();
    assert_eq!(ck["filesChanged"], 3);

    let (diffs, add, rem) = get_active_diffs(&db, &ws_str);
    assert_eq!(diffs.len(), 3);
    assert_eq!((add, rem), (2, 1));
    assert!(diffs.iter().any(|d| d["path"] == "img.bin" && d["isBinary"] == true));
    let app_d = diffs.iter().find(|d| d["path"] == "app.py").unwrap();
    assert!(app_d["lines"][0]["segs"].is_array());

    // Single-file revert restores app.py and keeps gen.txt + img.bin
    let res = restore_single_file(&db, &ws_str, "app.py", None).unwrap();
    assert_eq!(res["action"], "restored");
    assert_eq!(fs::read_to_string(&app).unwrap(), "x = 1\ny = 2\n");

    // External edit then full rollback back to ck_id restores modified state
    fs::write(&app, "x = 999\n").unwrap();
    let rb = restore_checkpoint(&db, &ws_str, &ck_id, false).unwrap();
    assert_eq!(rb["ok"], true);
    assert_eq!(fs::read_to_string(&app).unwrap(), "x = 10\ny = 2\n");

    // Deduplicated stats report saved space & safety rollback checkpoints
    let stats = get_vault_stats(&db, &ws_str);
    assert!(stats["uniqueBlobs"].as_u64().unwrap() >= 3);
    assert!(stats["checkpoints"].as_u64().unwrap() >= 2);

    let _ = fs::remove_dir_all(&dir);
}
