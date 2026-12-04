#![cfg(unix)]

use serde_json::{Value, json};
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;
use std::process::{Command, Output};
use tempfile::TempDir;

struct Fixture {
    root: TempDir,
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("bin");
        fs::create_dir(&bin).unwrap();
        let tool = bin.join("exiftool");
        fs::write(
            &tool,
            r#"#!/bin/sh
printf '%s\n' "$*" >> "$CALL_LOG"
if [ "$1" = '-ver' ]; then
    case "$FAKE_MODE" in
        version_fail) printf 'broken version\n' >&2; exit 1;;
        empty_version) exit 0;;
    esac
    printf '13.00\n'
    exit 0
fi
case "$FAKE_MODE" in
    fail) printf 'boom\n' >&2; exit 1;;
    malformed) printf 'not json'; exit 0;;
    empty) printf '[]'; exit 0;;
    object) printf '{}'; exit 0;;
esac
if [ "$FAKE_MODE" = 'slow' ]; then
    printf 'start\n' >> "$EVENT_LOG"
    /bin/sleep 0.1
    printf 'end\n' >> "$EVENT_LOG"
fi
printf '[{"XMP:Title":"hello","File:ImageWidth":1}]\n'
"#,
        )
        .unwrap();
        fs::set_permissions(tool, fs::Permissions::from_mode(0o755)).unwrap();
        Self { root }
    }

    fn path(&self) -> &Path {
        self.root.path()
    }

    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_pixscrub"));
        // Only this child sees the fake ExifTool; tests can run concurrently.
        command
            .current_dir(self.path())
            .env("PATH", self.path().join("bin"))
            .env("CALL_LOG", self.path().join("calls"));
        command.arg("inspect");
        command
    }

    fn calls(&self) -> Vec<String> {
        fs::read_to_string(self.path().join("calls"))
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

fn records(output: &Output, code: i32) -> Value {
    assert_eq!(
        output.status.code(),
        Some(code),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    // Parse ALL stdout, including in verbose mode and on per-file errors.
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn file_json_and_explicit_report_match_expected_schema() {
    let f = Fixture::new();
    let file = f.path().join("a ; $(echo unsafe).JPG");
    fs::write(&file, "fixture").unwrap();
    let output = f
        .command()
        .arg(&file)
        .args(["--json", "--verbose", "--workers", "1", "--out", "report"])
        .output()
        .unwrap();
    let data = records(&output, 0);
    assert_eq!(
        data,
        json!([{"path": file.canonicalize().unwrap(), "status": "ok", "error": null,
        "metadata": {"XMP:Title": "hello", "File:ImageWidth": 1}}])
    );
    let saved: Value =
        serde_json::from_slice(&fs::read(f.path().join("report/pixscrub_inspect.json")).unwrap())
            .unwrap();
    assert_eq!(saved, data);
    assert!(String::from_utf8_lossy(&output.stderr).contains("inspect summary"));
    assert_eq!(
        f.calls(),
        vec![
            "-ver".to_string(),
            format!("-j -G1 -a -s {}", file.canonicalize().unwrap().display())
        ]
    );
    assert!(!f.path().join("result").exists());
    assert_eq!(fs::read_to_string(file).unwrap(), "fixture");
}

#[test]
fn recursive_scan_extensions_links_sorting_and_default_report() {
    let f = Fixture::new();
    let input = f.path().join("input");
    fs::create_dir_all(input.join("nested")).unwrap();
    for file in [
        "z.PNG",
        "nested/a.pdf",
        "b.jpeg",
        "c.jpg",
        "d.webp",
        "e.heic",
        "skip.txt",
        "bad.gif",
    ] {
        fs::write(input.join(file), "fixture").unwrap();
    }
    symlink(input.join("z.PNG"), input.join("link.png")).unwrap();
    symlink(input.join("missing"), input.join("broken.jpg")).unwrap();
    symlink(&input, input.join("loop")).unwrap();
    let output = f
        .command()
        .arg(&input)
        .args(["--json", "--workers", "2"])
        .output()
        .unwrap();
    let data = records(&output, 0);
    let rows = data.as_array().unwrap();
    assert_eq!(rows.len(), 11);
    assert_eq!(rows.iter().filter(|r| r["status"] == "ok").count(), 6);
    assert_eq!(rows.iter().filter(|r| r["reason"] == "symlink").count(), 3);
    assert_eq!(
        rows.iter()
            .filter(|r| r["reason"] == "unsupported_extension")
            .count(),
        2
    );
    assert!(
        rows.windows(2)
            .all(|r| r[0]["path"].as_str() < r[1]["path"].as_str())
    );
    assert_eq!(f.calls().len(), 7);
    assert_eq!(f.calls().iter().filter(|s| *s == "-ver").count(), 1);
    let saved: Value =
        serde_json::from_slice(&fs::read(f.path().join("result/pixscrub_inspect.json")).unwrap())
            .unwrap();
    assert_eq!(saved, data);
}

#[test]
fn top_level_input_symlink_is_resolved() {
    let f = Fixture::new();
    let file = f.path().join("file.png");
    fs::write(&file, "fixture").unwrap();
    let link = f.path().join("link.txt");
    symlink(&file, &link).unwrap();
    let output = f
        .command()
        .arg(link)
        .args(["--json", "--quiet"])
        .output()
        .unwrap();
    let data = records(&output, 0);
    assert_eq!(data[0]["path"], json!(file.canonicalize().unwrap()));
    assert_eq!(data[0]["status"], "ok");
}

#[test]
fn per_file_errors_and_unusual_json_shapes() {
    for (mode, status, kind) in [
        ("fail", "error", "ExifToolError"),
        ("malformed", "error", "JSONDecodeError"),
        ("empty", "ok", ""),
        ("object", "ok", ""),
    ] {
        let f = Fixture::new();
        fs::write(f.path().join("a.jpg"), "fixture").unwrap();
        let output = f
            .command()
            .arg("a.jpg")
            .args(["--json", "--quiet"])
            .env("FAKE_MODE", mode)
            .output()
            .unwrap();
        let data = records(&output, i32::from(status == "error"));
        assert_eq!(data[0]["status"], status);
        if status == "error" {
            assert_eq!(data[0]["error"]["type"], kind);
            assert!(data[0]["metadata"].is_null());
            if mode == "fail" {
                assert_eq!(
                    data[0]["error"],
                    json!({"type":"ExifToolError", "message":"exiftool failed while inspecting", "stderr":"boom"})
                );
            }
        } else {
            assert_eq!(data[0]["metadata"], json!({}));
        }
    }
}

#[test]
fn setup_errors_exit_one_without_file_processes() {
    for mode in ["version_fail", "empty_version", "missing"] {
        let f = Fixture::new();
        fs::write(f.path().join("a.jpg"), "fixture").unwrap();
        let mut command = f.command();
        command.arg("a.jpg").arg("--json").env("FAKE_MODE", mode);
        if mode == "missing" {
            command.env("PATH", f.path().join("absent"));
        }
        let output = command.output().unwrap();
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("File processing has not started"));
        if mode == "missing" {
            assert!(stderr.contains("could not find exiftool in PATH"));
        } else {
            assert!(stderr.contains("ExifTool version check failed"));
            assert!(stderr.contains(if mode == "version_fail" {
                "broken version"
            } else {
                "empty version output"
            }));
        }
        if mode != "missing" {
            assert_eq!(f.calls(), ["-ver"]);
        }
    }
}

#[test]
fn invalid_arguments_exit_two_before_exiftool() {
    let f = Fixture::new();
    fs::write(f.path().join("a.jpg"), "fixture").unwrap();
    for args in [
        vec!["missing"],
        vec!["a.jpg", "--workers", "0"],
        vec!["a.jpg", "--workers", "-1"],
        vec!["a.jpg", "--verbose", "--quiet"],
    ] {
        let output = f.command().args(args).output().unwrap();
        assert_eq!(output.status.code(), Some(2));
    }
    assert!(!f.path().join("calls").exists());
}

#[test]
fn empty_directory_and_unsupported_file_are_successful() {
    let f = Fixture::new();
    fs::create_dir(f.path().join("empty")).unwrap();
    let output = f.command().args(["empty", "--json"]).output().unwrap();
    assert_eq!(records(&output, 0), json!([]));
    fs::write(f.path().join("skip.txt"), "fixture").unwrap();
    let output = f.command().args(["skip.txt", "--json"]).output().unwrap();
    let data = records(&output, 0);
    assert_eq!(data[0]["status"], "skipped");
    assert_eq!(data[0]["reason"], "unsupported_extension");
    assert_eq!(f.calls(), ["-ver", "-ver"]);
}

#[test]
fn worker_count_bounds_concurrent_processes() {
    for workers in [1, 2] {
        let f = Fixture::new();
        fs::create_dir(f.path().join("input")).unwrap();
        for index in 0..6 {
            fs::write(f.path().join(format!("input/{index}.jpg")), "fixture").unwrap();
        }
        let output = f
            .command()
            .args(["input", "--json", "--workers", &workers.to_string()])
            .env("FAKE_MODE", "slow")
            .env("EVENT_LOG", f.path().join("events"))
            .output()
            .unwrap();
        assert_eq!(records(&output, 0).as_array().unwrap().len(), 6);
        let mut active = 0;
        let mut starts = 0;
        for event in fs::read_to_string(f.path().join("events")).unwrap().lines() {
            if event == "start" {
                active += 1;
                starts += 1;
            } else {
                active -= 1;
            }
            assert!((0..=workers).contains(&active));
        }
        assert_eq!(active, 0);
        assert_eq!(starts, 6);
        assert_eq!(f.calls().len(), 7);
    }
}
