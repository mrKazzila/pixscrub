//! Unix byte paths must fail before publishing any part of a batch.
#![cfg(unix)]

use std::ffi::OsString;
use std::fs;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

#[cfg(target_os = "linux")]
#[test]
fn non_utf8_paths_preserve_entire_batch() {
    for command in ["inspect", "clean", "tag"] {
        for location in ["supported", "unsupported", "directory", "output"] {
            for dry in [false, true] {
                if command == "inspect" && dry {
                    continue;
                }
                let root = tempfile::tempdir().unwrap();
                let input = root.path().join("input");
                let out = root.path().join("out");
                fs::create_dir(&input).unwrap();
                fs::create_dir(&out).unwrap();
                fs::write(input.join("a.jpg"), b"neighbor source").unwrap();
                fs::write(out.join("a.jpg"), b"old DST").unwrap();
                let report = out.join(if command == "inspect" {
                    "pixscrub_inspect.json"
                } else {
                    "pixscrub_report.json"
                });
                fs::write(&report, b"previous report").unwrap();
                let bad = OsString::from_vec(if location == "unsupported" {
                    b"bad-\xff.txt".to_vec()
                } else {
                    b"bad-\xff.jpg".to_vec()
                });
                let bad_input = input.join(&bad);
                if location == "directory" {
                    fs::create_dir(&bad_input).unwrap();
                } else if location != "output" {
                    fs::write(&bad_input, b"invalid name source").unwrap();
                }
                let tool = root.path().join("exiftool");
                fs::write(&tool, "#!/bin/sh\nif [ \"$1\" = -ver ]; then echo 13.00; exit 0; fi\necho unexpected-processing >> \"$CALL_LOG\"\nexit 1\n").unwrap();
                fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
                let selected_out = if location == "output" {
                    out.join(&bad)
                } else {
                    out.clone()
                };
                let mut cmd = Command::new(env!("CARGO_BIN_EXE_pixscrub"));
                cmd.arg(command)
                    .arg(&input)
                    .arg("--out")
                    .arg(&selected_out)
                    .env("PATH", root.path())
                    .env("CALL_LOG", root.path().join("calls"));
                if command == "tag" {
                    cmd.args(["--tag", "XMP:Title=x"]);
                }
                if dry {
                    cmd.arg("--dry-run");
                }
                let output = cmd.output().unwrap();
                assert_eq!(
                    output.status.code(),
                    Some(1),
                    "{command}/{location}: {output:?}"
                );
                let error = String::from_utf8_lossy(&output.stderr);
                assert!(
                    error.contains("losslessly as UTF-8 in JSON report"),
                    "{error}"
                );
                assert!(!error.contains("panicked"), "{error}");
                assert!(!root.path().join("calls").exists());
                assert_eq!(fs::read(input.join("a.jpg")).unwrap(), b"neighbor source");
                assert_eq!(fs::read(out.join("a.jpg")).unwrap(), b"old DST");
                assert_eq!(fs::read(&report).unwrap(), b"previous report");
                if location == "supported" || location == "unsupported" {
                    assert_eq!(fs::read(bad_input).unwrap(), b"invalid name source");
                }
                assert_eq!(fs::read_dir(&out).unwrap().count(), 2);
            }
        }
    }
}

#[test]
fn non_utf8_output_is_rejected_before_processing() {
    for command in ["inspect", "clean", "tag"] {
        let root = tempfile::tempdir().unwrap();
        let input = root.path().join("a.jpg");
        fs::write(&input, b"original").unwrap();
        let tool = root.path().join("exiftool");
        fs::write(&tool, "#!/bin/sh\necho 13.00\n").unwrap();
        fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
        let out = root.path().join(OsString::from_vec(b"out-\xff".to_vec()));
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_pixscrub"));
        cmd.arg(command)
            .arg(&input)
            .arg("--out")
            .arg(&out)
            .env("PATH", root.path());
        if command == "tag" {
            cmd.args(["--tag", "XMP:Title=x"]);
        }
        let output = cmd.output().unwrap();
        assert_eq!(output.status.code(), Some(1));
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(
            error.contains("losslessly as UTF-8 in JSON report"),
            "{error}"
        );
        assert!(!error.contains("panicked"));
        assert_eq!(fs::read(input).unwrap(), b"original");
        assert!(!out.exists());
    }
}
