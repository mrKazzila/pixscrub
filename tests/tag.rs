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
if mode != 'no_output': dst.write_bytes(b'tagged')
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
            .arg("tag");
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
fn precedence_lists_scalars_separate_arguments_and_report() {
    let f = Fixture::new();
    let name = "a ; $(echo unsafe).JPG";
    fs::write(f.path().join(name), "original").unwrap();
    fs::write(
        f.path().join("tags.toml"),
        r#"
[tags]
"XMP:Title" = "base"
"XMP:Subject" = ["one", "two"]
"XMP:Rating" = 5
"XMP:Bool" = true
"XMP:Float" = 1e-5
[profiles.work.tags]
"XMP:Title" = "profile"
"XMP:Creator" = "work"
"#,
    )
    .unwrap();
    let output = f
        .command()
        .arg(name)
        .args([
            "--tags-file",
            "tags.toml",
            "--profile",
            "work",
            "--tag",
            " XMP:Title =first",
            "--tag",
            "XMP:Title=cli=last",
            "--workers",
            "1",
            "--verbose",
        ])
        .output()
        .unwrap();
    code(&output, 0);
    let report = f.report("result");
    assert_eq!(
        report["applied_tags"],
        json!({"XMP:Title":"cli=last", "XMP:Subject":["one","two"],
        "XMP:Rating":"5", "XMP:Bool":"True", "XMP:Float":"1e-05", "XMP:Creator":"work"})
    );
    assert_eq!(
        report["stats"],
        json!({"total":1,"ok":1,"skipped":0,"errors":0})
    );
    assert_eq!(
        report["settings"],
        json!({"workers":1,"recursive":true,"exiftool_version":"13.00"})
    );
    assert_eq!(report["tool"], "pixscrub");
    assert_eq!(report["version"], "0.1.0");
    assert_eq!(report["command"], "tag");
    assert_eq!(
        report["input"],
        json!(f.path().join(name).canonicalize().unwrap())
    );
    assert_eq!(
        report["output_dir"],
        json!(f.path().canonicalize().unwrap().join("result"))
    );
    for field in ["started_at", "finished_at"] {
        chrono::DateTime::parse_from_rfc3339(report[field].as_str().unwrap()).unwrap();
    }
    assert_eq!(report.as_object().unwrap().len(), 11);
    assert_eq!(
        report["items"],
        json!([{"src": f.path().join(name).canonicalize().unwrap(),
        "dst":f.path().canonicalize().unwrap().join("result").join(name),"status":"ok","reason":null,"error":null}])
    );
    let calls = f.calls();
    assert_eq!(calls[0], ["-ver"]);
    assert_eq!(calls.len(), 2);
    assert_eq!(
        &calls[1][..7],
        [
            "-XMP:Title=cli=last",
            "-XMP:Subject=one",
            "-XMP:Subject=two",
            "-XMP:Rating=5",
            "-XMP:Bool=True",
            "-XMP:Float=1e-05",
            "-XMP:Creator=work"
        ]
    );
    assert_eq!(fs::read(f.path().join(name)).unwrap(), b"original");
    assert_eq!(
        fs::read(f.path().join("result").join(name)).unwrap(),
        b"tagged"
    );
    no_temps(f.path());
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
            .args([
                "input",
                "--tag",
                "XMP:Title=hello",
                "--out",
                "out",
                "--quiet",
                "--workers",
                "2",
            ])
            .output()
            .unwrap(),
        1,
    );
    assert_eq!(fs::read(f.path().join("out/bad.jpg")).unwrap(), b"existing");
    assert_eq!(
        fs::read(f.path().join("out/nested/good.png")).unwrap(),
        b"tagged"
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
        "status":"error","reason":null,"error":{"type":"ExifToolError","message":"exiftool failed while applying tags","stderr":"boom"}})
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
            .args(["entry", "--tag", "XMP:Title=x", "--workers", "2"])
            .env("FAKE_MODE", "slow")
            .output()
            .unwrap(),
        0,
    );
    let report = f.report("result");
    assert_eq!(
        report["stats"],
        json!({"total":10,"ok":6,"skipped":4,"errors":0})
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
    assert_eq!(f.calls().len(), 7);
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
                .args(["input/a.jpg", "--tag", "XMP:Title=x", "--out", alias])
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
            .args(["input", "--out", "out", "--tag", "XMP:Title=x"])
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
                .args(["input", "--out", "out", "--tag", "XMP:Title=x"])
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
fn input_errors_and_exiftool_validation_order() {
    for (contents, args) in [
        ("[tags]", vec![]),
        ("not toml [", vec![]),
        ("tags=1", vec![]),
        ("[tags]\nx=1979-05-27", vec![]),
        ("[tags]\nx=[[1]]", vec![]),
        ("[tags]\nx={a=1}", vec![]),
        ("[tags]\nx=1", vec!["--profile", "missing"]),
        ("profiles=1", vec!["--profile", "p"]),
        ("[profiles]\np=1", vec!["--profile", "p"]),
        ("[profiles.p]\ntags=1", vec!["--profile", "p"]),
        ("[tags]\nx=1", vec!["--tag", "broken"]),
        ("[tags]\nx=1", vec!["--tag", " =x"]),
    ] {
        let f = Fixture::new();
        fs::write(f.path().join("a.jpg"), "original").unwrap();
        fs::write(f.path().join("tags.toml"), contents).unwrap();
        code(
            &f.command()
                .args(["a.jpg", "--tags-file", "tags.toml"])
                .args(args)
                .output()
                .unwrap(),
            2,
        );
        assert_eq!(f.calls(), vec![vec!["-ver".to_owned()]]);
        assert!(!f.path().join("result").exists());
    }
    for mode in ["version_fail", "empty_version"] {
        let f = Fixture::new();
        fs::write(f.path().join("a.jpg"), "original").unwrap();
        let output = f
            .command()
            .args(["a.jpg", "--tag", "broken"])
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
        assert!(!String::from_utf8_lossy(&output.stderr).contains("tag input error"));
    }
    let f = Fixture::new();
    fs::write(f.path().join("a.jpg"), "original").unwrap();
    code(&f.command().arg("a.jpg").output().unwrap(), 2);
    code(
        &f.command()
            .args(["a.jpg", "--tags-file", "missing.toml"])
            .output()
            .unwrap(),
        2,
    );
    fs::remove_file(f.path().join("bin/exiftool")).unwrap();
    code(&f.command().arg("a.jpg").output().unwrap(), 1);
}

#[test]
fn only_skips_empty_lists_and_cli_validation() {
    let f = Fixture::new();
    fs::write(f.path().join("skip.txt"), "original").unwrap();
    code(
        &f.command()
            .args(["skip.txt", "--tag", "XMP:Title=x", "--quiet"])
            .output()
            .unwrap(),
        0,
    );
    assert_eq!(
        f.report("result")["stats"],
        json!({"total":1,"ok":0,"skipped":1,"errors":0})
    );
    fs::write(f.path().join("a.jpg"), "original").unwrap();
    fs::write(f.path().join("tags.toml"), "[tags]\n\"XMP:Subject\"=[]").unwrap();
    code(
        &f.command()
            .args(["a.jpg", "--tags-file", "tags.toml"])
            .output()
            .unwrap(),
        0,
    );
    assert_eq!(
        f.report("result")["applied_tags"],
        json!({"XMP:Subject":[]})
    );
    for args in [
        vec!["missing"],
        vec!["a.jpg", "--workers", "0"],
        vec!["a.jpg", "--verbose", "--quiet"],
    ] {
        code(&f.command().args(args).output().unwrap(), 2);
    }
}

const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0,
    0, 0, 144, 119, 83, 222, 0, 0, 0, 12, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 0, 0, 3, 1,
    1, 0, 201, 254, 146, 239, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

fn test_pdf() -> Vec<u8> {
    let mut data = b"%PDF-1.4\n".to_vec();
    let mut offsets = vec![0];
    for object in [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 72 72] >>",
    ] {
        offsets.push(data.len());
        data.extend_from_slice(
            format!("{} 0 obj\n{object}\nendobj\n", offsets.len() - 1).as_bytes(),
        );
    }
    let xref = data.len();
    data.extend_from_slice(b"xref\n0 4\n0000000000 65535 f \n");
    for offset in &offsets[1..] {
        data.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    data.extend_from_slice(
        format!("trailer\n<< /Size 4 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    data
}

#[test]
fn real_exiftool_image_precedence_subject_list_repeated_cli_and_pdf() {
    if Command::new("exiftool").arg("-ver").output().is_err() {
        eprintln!("SKIP real ExifTool readback: exiftool unavailable");
        return;
    }
    let root = tempfile::tempdir().unwrap();
    // Resolve macOS /var -> /private/var for SRC=DST and absolute report paths.
    let root = root.path().canonicalize().unwrap();
    fs::write(root.join("photo.png"), PNG).unwrap();
    let pdf = test_pdf();
    fs::write(root.join("document.pdf"), &pdf).unwrap();
    fs::write(
        root.join("tags.toml"),
        r#"
[tags]
"XMP:Title" = "base"
"XMP:Subject" = ["one", "two"]
[profiles.work.tags]
"XMP:Title" = "profile"
"#,
    )
    .unwrap();
    let run = |args: &[&str], expected| {
        code(
            &Command::new(env!("CARGO_BIN_EXE_pixscrub"))
                .current_dir(&root)
                .arg("tag")
                .args(args)
                .output()
                .unwrap(),
            expected,
        );
    };
    let read = |path: &str, tag: &str| -> Value {
        let output = Command::new("exiftool")
            .current_dir(&root)
            .args(["-j", "-s", tag, path])
            .output()
            .unwrap();
        code(&output, 0);
        serde_json::from_slice::<Value>(&output.stdout).unwrap()[0].clone()
    };
    // Verify each level, then verify all three competing values together.
    for (out, args, title) in [
        ("base", vec![], "base"),
        ("profile", vec!["--profile", "work"], "profile"),
        (
            "cli",
            vec!["--profile", "work", "--tag", "XMP:Title=cli"],
            "cli",
        ),
    ] {
        let mut command = vec!["photo.png", "--tags-file", "tags.toml", "--out", out];
        command.extend(args);
        run(&command, 0);
        let written = read(&format!("{out}/photo.png"), "-XMP:Title");
        assert_eq!(written["Title"], title);
        eprintln!("real ExifTool {out} XMP:Title={title}");
    }
    let subjects = read("cli/photo.png", "-XMP:Subject");
    assert_eq!(subjects["Subject"], json!(["one", "two"]));
    eprintln!("real ExifTool TOML XMP:Subject={}", subjects["Subject"]);
    run(
        &[
            "photo.png",
            "--tags-file",
            "tags.toml",
            "--tag",
            "XMP:Subject=first",
            "--tag",
            "XMP:Subject=last",
            "--out",
            "repeated",
        ],
        0,
    );
    let repeated = read("repeated/photo.png", "-XMP:Subject");
    assert_eq!(repeated["Subject"], "last");
    eprintln!(
        "real ExifTool repeated CLI XMP:Subject={}",
        repeated["Subject"]
    );
    run(
        &[
            "document.pdf",
            "--tag",
            "PDF:Author=Rust tag author",
            "--out",
            "pdf",
        ],
        0,
    );
    let author = read("pdf/document.pdf", "-PDF:Author");
    assert_eq!(author["Author"], "Rust tag author");
    eprintln!("real ExifTool PDF:Author={}", author["Author"]);
    for src in ["photo.png", "document.pdf"] {
        run(&[src, "--tag", "XMP:Title=blocked", "--out", "."], 1);
    }
    symlink(&root, root.join("alias")).unwrap();
    run(
        &["photo.png", "--tag", "XMP:Title=blocked", "--out", "alias"],
        1,
    );
    fs::remove_file(root.join("alias")).unwrap();
    assert_eq!(fs::read(root.join("photo.png")).unwrap(), PNG);
    assert_eq!(fs::read(root.join("document.pdf")).unwrap(), pdf);
    no_temps(&root);
}

#[test]
fn nested_output_excludes_only_actual_subtree_and_allows_explicit_result_input() {
    let f = Fixture::new();
    fs::create_dir_all(f.path().join("input/nested/export")).unwrap();
    fs::create_dir_all(f.path().join("input/other/export")).unwrap();
    fs::write(f.path().join("input/a.jpg"), "original").unwrap();
    fs::write(f.path().join("input/nested/export/old.jpg"), "old").unwrap();
    fs::write(
        f.path().join("input/nested/export/pixscrub_report.json"),
        "old report",
    )
    .unwrap();
    fs::write(f.path().join("input/other/export/b.jpg"), "original").unwrap();
    // Resolve an existing symlink prefix and a missing output suffix too.
    symlink("input/nested", f.path().join("alias")).unwrap();
    for out in ["alias/export", "alias/new-export"] {
        let dry = f
            .command()
            .args(["input", "--tag", "XMP:Title=x", "--out", out, "--dry-run"])
            .output()
            .unwrap();
        code(&dry, 0);
        let plan = String::from_utf8_lossy(&dry.stdout);
        let expected = if out == "alias/export" { 2 } else { 3 };
        assert!(
            plan.contains(&format!("Planned copies: {expected}")),
            "{plan}"
        );
    }
    code(
        &f.command()
            .args([
                "input",
                "--tag",
                "XMP:Title=x",
                "--out",
                "alias/export",
                "--quiet",
            ])
            .output()
            .unwrap(),
        0,
    );
    assert_eq!(
        f.report("input/nested/export")["stats"],
        json!({"total":2,"ok":2,"skipped":0,"errors":0})
    );
    assert!(
        f.path()
            .join("input/nested/export/other/export/b.jpg")
            .exists()
    );
    assert!(!f.path().join("input/nested/export/nested").exists());

    fs::create_dir(f.path().join("result")).unwrap();
    fs::write(f.path().join("result/a.jpg"), "original").unwrap();
    code(
        &f.command()
            .args([
                "./result",
                "--tag",
                "XMP:Title=x",
                "--out",
                "sibling",
                "--quiet",
            ])
            .output()
            .unwrap(),
        0,
    );
    assert_eq!(f.report("sibling")["stats"]["ok"], 1);
    assert_eq!(fs::read(f.path().join("sibling/a.jpg")).unwrap(), b"tagged");
}
