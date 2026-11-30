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
        fs::create_dir(root.path().join("bin")).unwrap();
        let tool = root.path().join("bin/exiftool");
        fs::write(
            &tool,
            r#"#!/usr/bin/python3
import json, os, sys, time
from pathlib import Path
args = sys.argv[1:]
with open(os.environ['CALL_LOG'], 'a') as log:
    log.write(json.dumps(args) + '\n')
mode = os.environ.get('FAKE_MODE', '')
if args == ['-ver']:
    if mode == 'version_fail':
        sys.stderr.write('broken version\n'); sys.exit(1)
    if mode != 'empty_version': print('13.00')
    if mode == 'vanish': Path(sys.argv[0]).unlink()
    sys.exit(0)
if mode == 'slow':
    with open(os.environ['EVENT_LOG'], 'a') as log: log.write('start\n')
    time.sleep(.1)
    with open(os.environ['EVENT_LOG'], 'a') as log: log.write('end\n')
dst = Path(args[args.index('-o') + 1])
assert dst.parent.is_dir()
assert not dst.exists()
assert dst.suffix == Path(args[-1]).suffix
if mode != 'no_output': dst.write_bytes(b'cleaned')
if Path(args[-1]).name == 'bad.jpg':
    sys.stderr.write('boom\n'); sys.exit(1)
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
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_pixscrub"));
        cmd.current_dir(self.path())
            .env("PATH", self.path().join("bin"))
            .env("CALL_LOG", self.path().join("calls"))
            .env("EVENT_LOG", self.path().join("events"))
            .arg("clean");
        cmd
    }
    fn calls(&self) -> Vec<Vec<String>> {
        fs::read_to_string(self.path().join("calls"))
            .unwrap()
            .lines()
            .map(|s| serde_json::from_str(s).unwrap())
            .collect()
    }
    fn report(&self, out: &str) -> Value {
        serde_json::from_slice(
            &fs::read(self.path().join(out).join("pixscrub_report.json")).unwrap(),
        )
        .unwrap()
    }
}
fn code(output: &Output, expected: i32) {
    assert_eq!(
        output.status.code(),
        Some(expected),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
fn no_temps(dir: &Path) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        assert!(
            !path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(".tmp."),
            "{}",
            path.display()
        );
        if path.is_dir() && !path.is_symlink() {
            no_temps(&path);
        }
    }
}

#[test]
fn mixed_batch_failure_preserves_existing_destination_and_continues() {
    let f = Fixture::new();
    fs::create_dir_all(f.path().join("input/nested")).unwrap();
    fs::create_dir_all(f.path().join("out")).unwrap();
    for name in ["bad.jpg", "nested/good.png"] {
        fs::write(f.path().join("input").join(name), "original").unwrap();
    }
    fs::write(f.path().join("out/bad.jpg"), "existing").unwrap();
    fs::write(f.path().join("out/pixscrub_report.json"), "old report").unwrap();
    code(
        &f.command()
            .args(["input", "--out", "out", "--quiet", "--workers", "2"])
            .output()
            .unwrap(),
        1,
    );
    assert_eq!(fs::read(f.path().join("out/bad.jpg")).unwrap(), b"existing");
    assert_eq!(
        fs::read(f.path().join("out/nested/good.png")).unwrap(),
        b"cleaned"
    );
    for name in ["bad.jpg", "nested/good.png"] {
        assert_eq!(
            fs::read(f.path().join("input").join(name)).unwrap(),
            b"original"
        );
    }
    let report = f.report("out");
    assert_eq!(
        report["stats"],
        json!({"total":2,"ok":1,"skipped":0,"errors":1})
    );
    let error = report["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["status"] == "error")
        .unwrap();
    assert_eq!(
        error,
        &json!({"src": f.path().join("input/bad.jpg").canonicalize().unwrap(), "dst": null,
        "status":"error","reason":null,"error":{"type":"ExifToolError","message":"exiftool failed while cleaning metadata","stderr":"boom"}})
    );
    assert_eq!(f.calls().iter().filter(|a| *a == &["-ver"]).count(), 1);
    no_temps(f.path());
}

#[test]
fn scan_formats_symlinks_and_workers() {
    let f = Fixture::new();
    fs::create_dir_all(f.path().join("input/sub")).unwrap();
    for name in [
        "a.PNG",
        "b.JPEG",
        "c.JPG",
        "d.WebP",
        "e.HEIC",
        "sub/f.PDF",
        "skip.txt",
    ] {
        fs::write(f.path().join("input").join(name), "original").unwrap();
    }
    symlink("a.PNG", f.path().join("input/link.png")).unwrap();
    symlink("missing", f.path().join("input/broken.jpg")).unwrap();
    symlink(".", f.path().join("input/loop")).unwrap();
    symlink("input", f.path().join("entry")).unwrap();
    code(
        &f.command()
            .args(["entry", "--workers", "2"])
            .env("FAKE_MODE", "slow")
            .output()
            .unwrap(),
        0,
    );
    let report = f.report("result");
    assert_eq!(
        report["stats"],
        json!({"total":10,"ok":5,"skipped":5,"errors":0})
    );
    assert_eq!(
        report["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["reason"] == "symlink")
            .count(),
        3
    );
    for row in report["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["status"] == "skipped")
    {
        assert!(row["dst"].is_null() && row["error"].is_null());
        assert_eq!(row.as_object().unwrap().len(), 5);
    }
    let mut active = 0;
    let mut peak = 0;
    for event in fs::read_to_string(f.path().join("events")).unwrap().lines() {
        active += if event == "start" { 1 } else { -1 };
        peak = peak.max(active);
    }
    assert_eq!(active, 0);
    assert!(peak > 0 && peak <= 2);
    assert_eq!(f.calls().len(), 6);
    no_temps(f.path());
}

#[test]
fn same_file_aliases_and_hardlinks_are_rejected_before_write() {
    for alias in ["input", "./input/../input", "alias", "hardlinks"] {
        let f = Fixture::new();
        fs::create_dir(f.path().join("input")).unwrap();
        fs::write(f.path().join("input/a.jpg"), "original").unwrap();
        symlink("input", f.path().join("alias")).unwrap();
        fs::create_dir(f.path().join("hardlinks")).unwrap();
        fs::hard_link(
            f.path().join("input/a.jpg"),
            f.path().join("hardlinks/a.jpg"),
        )
        .unwrap();
        code(
            &f.command()
                .args(["input/a.jpg", "--out", alias])
                .output()
                .unwrap(),
            1,
        );
        assert_eq!(fs::read(f.path().join("input/a.jpg")).unwrap(), b"original");
        assert!(!f.path().join(alias).join("pixscrub_report.json").exists());
        assert_eq!(f.calls(), vec![vec!["-ver".to_owned()]]);
        no_temps(f.path());
    }
}

#[test]
fn same_file_stops_all_files_and_destination_link_is_detected() {
    let f = Fixture::new();
    fs::create_dir(f.path().join("input")).unwrap();
    fs::create_dir(f.path().join("out")).unwrap();
    for name in ["a.jpg", "b.jpg"] {
        fs::write(f.path().join("input").join(name), "original").unwrap();
    }
    symlink(f.path().join("input/a.jpg"), f.path().join("out/a.jpg")).unwrap();
    code(
        &f.command()
            .args(["input", "--out", "out"])
            .output()
            .unwrap(),
        1,
    );
    assert!(!f.path().join("out/pixscrub_report.json").exists());
    assert_eq!(fs::read(f.path().join("input/a.jpg")).unwrap(), b"original");
    assert_eq!(fs::read(f.path().join("input/b.jpg")).unwrap(), b"original");
    assert!(!f.path().join("out/b.jpg").exists());
    assert_eq!(f.calls(), vec![vec!["-ver".to_owned()]]);
}

#[test]
fn file_write_errors_are_reported_and_cleaned_up() {
    for mode in ["no_output", "vanish", "blocked_parent", "rename_error"] {
        let f = Fixture::new();
        fs::create_dir_all(f.path().join("input/sub")).unwrap();
        fs::write(f.path().join("input/sub/a.jpg"), "original").unwrap();
        fs::create_dir(f.path().join("out")).unwrap();
        if mode == "blocked_parent" {
            fs::write(f.path().join("out/sub"), "block").unwrap();
        }
        if mode == "rename_error" {
            fs::create_dir_all(f.path().join("out/sub/a.jpg")).unwrap();
        }
        code(
            &f.command()
                .args(["input", "--out", "out"])
                .env("FAKE_MODE", mode)
                .output()
                .unwrap(),
            1,
        );
        if mode == "blocked_parent" {
            assert!(!f.path().join("out/pixscrub_report.json").exists());
            assert_eq!(fs::read(f.path().join("out/sub")).unwrap(), b"block");
            assert_eq!(f.calls(), vec![vec!["-ver".to_owned()]]);
            continue;
        }
        let report = f.report("out");
        assert_eq!(report["stats"]["errors"], 1);
        assert_eq!(report["items"][0]["status"], "error");
        assert!(report["items"][0]["dst"].is_null());
        assert_eq!(
            fs::read(f.path().join("input/sub/a.jpg")).unwrap(),
            b"original"
        );
        no_temps(f.path());
    }
}

#[test]
fn arguments_defaults_and_report() {
    let f = Fixture::new();
    let name = "a ; $(echo unsafe).JPG";
    fs::write(f.path().join(name), "original").unwrap();
    let output = f
        .command()
        .args([name, "--workers", "1", "--quiet"])
        .output()
        .unwrap();
    code(&output, 0);
    let calls = f.calls();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0], ["-ver"]);
    assert_eq!(
        &calls[1][..5],
        ["-all=", "-TagsFromFile", "@", "-ColorSpaceTags", "-o"]
    );
    assert_eq!(&calls[1][6..8], ["-q", "-q"]);
    assert_eq!(calls[1].len(), 9);
    assert_eq!(
        Path::new(&calls[1][5]).parent().unwrap(),
        f.path().canonicalize().unwrap().join("result")
    );
    assert_eq!(
        calls[1][8],
        f.path()
            .join(name)
            .canonicalize()
            .unwrap()
            .to_str()
            .unwrap()
    );
    let report = f.report("result");
    assert_eq!(report.as_object().unwrap().len(), 10);
    assert_eq!(report["command"], "clean");
    assert_eq!(report["tool"], "pixscrub");
    assert_eq!(report["version"], "0.1.0");
    assert_eq!(
        report["input"],
        json!(f.path().join(name).canonicalize().unwrap())
    );
    assert_eq!(
        report["output_dir"],
        json!(f.path().canonicalize().unwrap().join("result"))
    );
    assert_eq!(
        report["settings"],
        json!({"workers":1,"recursive":true,"exiftool_version":"13.00"})
    );
    assert_eq!(
        report["stats"],
        json!({"total":1,"ok":1,"skipped":0,"errors":0})
    );
    for field in ["started_at", "finished_at"] {
        chrono::DateTime::parse_from_rfc3339(report[field].as_str().unwrap()).unwrap();
    }
    assert_eq!(
        report["items"],
        json!([{"src": f.path().join(name).canonicalize().unwrap(),
        "dst": f.path().canonicalize().unwrap().join("result").join(name),
        "status":"ok", "reason":null,"error":null}])
    );
    assert_eq!(fs::read(f.path().join(name)).unwrap(), b"original");
    assert!(String::from_utf8_lossy(&output.stdout).contains("clean summary:"));
    assert!(String::from_utf8_lossy(&output.stdout).contains("Report:"));
    no_temps(f.path());
}

#[test]
fn pdf_is_skipped_without_processing_and_cli_errors() {
    let f = Fixture::new();
    fs::write(f.path().join("a.PDF"), "pdf").unwrap();
    code(&f.command().arg("a.PDF").output().unwrap(), 0);
    assert_eq!(f.calls(), vec![vec!["-ver".to_owned()]]);
    assert_eq!(
        f.report("result")["stats"],
        json!({"total":1,"ok":0,"skipped":1,"errors":0})
    );
    assert_eq!(
        f.report("result")["items"][0]["reason"],
        "unsupported_extension"
    );
    for args in [
        vec!["missing"],
        vec!["a.PDF", "--workers", "0"],
        vec!["a.PDF", "--verbose", "--quiet"],
    ] {
        code(&f.command().args(args).output().unwrap(), 2);
    }
    for mode in ["version_fail", "empty_version"] {
        let output = f
            .command()
            .arg("a.PDF")
            .env("FAKE_MODE", mode)
            .output()
            .unwrap();
        code(&output, 1);
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("ExifTool version check failed"));
        assert!(stderr.contains(if mode == "version_fail" {
            "broken version"
        } else {
            "empty version output"
        }));
    }
    fs::remove_file(f.path().join("bin/exiftool")).unwrap();
    code(&f.command().arg("a.PDF").output().unwrap(), 1);
}

#[test]
fn mixed_image_pdf_and_nested_output_is_excluded() {
    let f = Fixture::new();
    fs::create_dir(f.path().join("input")).unwrap();
    fs::write(f.path().join("input/a.jpg"), "original").unwrap();
    fs::write(f.path().join("input/a.pdf"), "pdf").unwrap();
    for _ in 0..2 {
        code(
            &f.command()
                .args([".", "--quiet"])
                .current_dir(f.path().join("input"))
                .output()
                .unwrap(),
            0,
        );
        let r = f.report("input/result");
        assert_eq!(r["stats"], json!({"total":2,"ok":1,"skipped":1,"errors":0}));
    }
    let dry = f
        .command()
        .args([".", "--dry-run"])
        .current_dir(f.path().join("input"))
        .output()
        .unwrap();
    code(&dry, 0);
    let plan = String::from_utf8_lossy(&dry.stdout);
    assert!(plan.contains("Planned copies: 1 · New: 0 · Replacements: 1 · Skipped: 1"));
    assert!(!plan.contains("pixscrub_report.json"));
    assert!(!f.path().join("input/result/result").exists());
    assert_eq!(
        fs::read(f.path().join("input/result/a.jpg")).unwrap(),
        b"cleaned"
    );
    assert!(
        f.calls()
            .iter()
            .filter(|a| a.len() > 1)
            .all(|a| !a.last().unwrap().ends_with(".pdf"))
    );
    assert_eq!(fs::read(f.path().join("input/a.jpg")).unwrap(), b"original");
}

#[test]
fn real_exiftool_removes_gps_title_and_preserves_color_and_source() {
    if Command::new("exiftool").arg("-ver").output().is_err() {
        eprintln!("SKIP real ExifTool clean readback: exiftool unavailable");
        return;
    }
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("photo.JPG");
    fs::write(&source, include_bytes!("fixtures/clean.jpg")).unwrap();
    code(
        &Command::new("exiftool")
            .args([
                "-overwrite_original",
                "-GPSLatitude=53.9",
                "-GPSLatitudeRef=N",
                "-GPSLongitude=27.5667",
                "-GPSLongitudeRef=E",
                "-XMP:Title=pixscrub clean test",
                "-EXIF:ColorSpace#=1",
            ])
            .arg(&source)
            .output()
            .unwrap(),
        0,
    );
    let read = |path: &Path| -> Value {
        let output = Command::new("exiftool")
            .args([
                "-j",
                "-G1",
                "-n",
                "-GPS:all",
                "-XMP:Title",
                "-EXIF:ColorSpace",
            ])
            .arg(path)
            .output()
            .unwrap();
        code(&output, 0);
        serde_json::from_slice::<Value>(&output.stdout).unwrap()[0].clone()
    };
    let before = read(&source);
    assert_eq!(before["GPS:GPSLatitude"], 53.9);
    assert_eq!(before["GPS:GPSLongitude"], 27.5667);
    assert_eq!(before["XMP-dc:Title"], "pixscrub clean test");
    assert_eq!(before["ExifIFD:ColorSpace"], 1);
    let original = fs::read(&source).unwrap();
    let out = root.path().join("out");
    code(
        &Command::new(env!("CARGO_BIN_EXE_pixscrub"))
            .arg("clean")
            .arg(&source)
            .arg("--out")
            .arg(&out)
            .arg("--quiet")
            .output()
            .unwrap(),
        0,
    );
    let after = read(&out.join("photo.JPG"));
    assert!(
        !after
            .as_object()
            .unwrap()
            .keys()
            .any(|key| key.starts_with("GPS:"))
    );
    assert!(after.get("XMP-dc:Title").is_none());
    assert_eq!(after["ExifIFD:ColorSpace"], before["ExifIFD:ColorSpace"]);
    assert_eq!(fs::read(&source).unwrap(), original);
    eprintln!(
        "real ExifTool EXIF:ColorSpace: before={} after={}",
        before["ExifIFD:ColorSpace"], after["ExifIFD:ColorSpace"]
    );
    no_temps(root.path());
}
