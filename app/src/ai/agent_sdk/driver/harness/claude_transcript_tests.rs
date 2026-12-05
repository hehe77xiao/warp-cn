use std::fs;
use std::path::Path;

use tempfile::TempDir;
use uuid::Uuid;

use super::*;

#[test]
fn encode_cwd_replaces_slashes_and_dots() {
    assert_eq!(
        encode_cwd(Path::new("/Users/ben/src/foo")),
        "-Users-ben-src-foo"
    );
    assert_eq!(encode_cwd(Path::new("/")), "-");
    assert_eq!(encode_cwd(Path::new("/a/b")), "-a-b");
    assert_eq!(
        encode_cwd(Path::new("/Users/ben/.config/foo")),
        "-Users-ben--config-foo"
    );
    assert_eq!(encode_cwd(Path::new("/a.b/c.d")), "-a-b-c-d");
}

#[test]
fn write_session_index_entry_fails_when_index_path_is_a_directory() {
    let tmp = TempDir::new().unwrap();
    fs::create_dir_all(tmp.path().join(SESSIONS_INDEX_FILENAME)).unwrap();

    let uuid = Uuid::new_v4();
    let err = write_session_index_entry(uuid, Path::new("/my/project"), tmp.path()).unwrap_err();
    assert!(
        err.to_string().contains(SESSIONS_INDEX_FILENAME),
        "unexpected error message: {err:#}"
    );
}

#[test]
fn write_session_index_entry_creates_missing_file() {
    let tmp = TempDir::new().unwrap();
    let uuid = Uuid::new_v4();
    let cwd = Path::new("/my/project");

    write_session_index_entry(uuid, cwd, tmp.path()).unwrap();

    let index: serde_json::Value =
        serde_json::from_slice(&fs::read(tmp.path().join("sessions-index.json")).unwrap()).unwrap();
    let entry = &index[uuid.to_string()];
    assert_eq!(entry["sessionId"], uuid.to_string());
    assert_eq!(entry["cwd"], "/my/project");
    assert_eq!(entry["projectPath"], "-my-project");
    assert_eq!(
        entry["transcriptPath"],
        format!("projects/-my-project/{uuid}.jsonl")
    );
}

#[test]
fn write_session_index_entry_preserves_other_entries() {
    let tmp = TempDir::new().unwrap();
    let other_uuid = Uuid::new_v4();
    fs::write(
        tmp.path().join("sessions-index.json"),
        serde_json::to_vec_pretty(&serde_json::json!({
            other_uuid.to_string(): {"sessionId": other_uuid.to_string(), "custom_field": 42},
        }))
        .unwrap(),
    )
    .unwrap();

    let new_uuid = Uuid::new_v4();
    write_session_index_entry(new_uuid, Path::new("/my/project"), tmp.path()).unwrap();

    let index: serde_json::Value =
        serde_json::from_slice(&fs::read(tmp.path().join("sessions-index.json")).unwrap()).unwrap();
    // New entry landed.
    assert_eq!(
        index[new_uuid.to_string()]["sessionId"],
        new_uuid.to_string()
    );
    // Old entry preserved verbatim, including unknown fields.
    assert_eq!(
        index[other_uuid.to_string()]["sessionId"],
        other_uuid.to_string()
    );
    assert_eq!(index[other_uuid.to_string()]["custom_field"], 42);
}

#[test]
fn write_session_index_entry_overwrites_same_session() {
    let tmp = TempDir::new().unwrap();
    let uuid = Uuid::new_v4();

    write_session_index_entry(uuid, Path::new("/old/cwd"), tmp.path()).unwrap();
    write_session_index_entry(uuid, Path::new("/new/cwd"), tmp.path()).unwrap();

    let index: serde_json::Value =
        serde_json::from_slice(&fs::read(tmp.path().join("sessions-index.json")).unwrap()).unwrap();
    // Only one entry for this session id, with the newer cwd.
    assert_eq!(index.as_object().unwrap().len(), 1);
    assert_eq!(index[uuid.to_string()]["cwd"], "/new/cwd");
}

#[test]
fn write_session_index_entry_overwrites_malformed_file() {
    let tmp = TempDir::new().unwrap();
    fs::write(tmp.path().join("sessions-index.json"), b"not json").unwrap();

    let uuid = Uuid::new_v4();
    write_session_index_entry(uuid, Path::new("/my/project"), tmp.path()).unwrap();

    let index: serde_json::Value =
        serde_json::from_slice(&fs::read(tmp.path().join("sessions-index.json")).unwrap()).unwrap();
    assert_eq!(index[uuid.to_string()]["sessionId"], uuid.to_string());
}
