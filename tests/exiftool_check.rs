use std::fs;
use std::process::Command;

#[test]
fn missing_exiftool_stops_all_commands_but_allows_help() {
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("empty-bin");
    fs::create_dir(&bin).unwrap();
    fs::write(root.path().join("a.jpg"), "original").unwrap();
    for subcommand in ["clean", "tag", "inspect"] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_pixscrub"));
        command.current_dir(root.path()).env("PATH", &bin);
        command.args([subcommand, "a.jpg", "--out", "out"]);
        if subcommand == "inspect" {
            command.arg("--json");
        }
        if subcommand == "tag" {
            command.args(["--tag", "XMP:Title=test"]);
        }
        let output = command.output().unwrap();
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.contains("pixscrub could not find exiftool in PATH"));
        assert!(stderr.contains("File processing has not started"));
        assert!(stderr.contains("already installed, check your PATH"));
        assert!(
            stderr.ends_with("Run exiftool -ver. Once a version number appears, retry pixscrub.\n")
        );
        assert_eq!(
            stderr.contains("brew install exiftool"),
            cfg!(target_os = "macos")
        );
        assert_eq!(
            stderr.contains("sudo apt install libimage-exiftool-perl"),
            cfg!(target_os = "linux")
        );
        assert_eq!(stderr.contains("Windows 10/11"), cfg!(windows));
        if cfg!(windows) {
            for hint in [
                "https://exiftool.org/",
                "exiftool(-k).exe to exiftool.exe",
                "exiftool_files",
                "user PATH",
                "open a new terminal",
            ] {
                assert!(stderr.contains(hint));
            }
        }
        assert!(!root.path().join("out").exists());
        assert_eq!(
            fs::read_to_string(root.path().join("a.jpg")).unwrap(),
            "original"
        );
    }
    for args in [
        vec!["--help"],
        vec!["clean", "--help"],
        vec!["tag", "--help"],
        vec!["inspect", "--help"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_pixscrub"))
            .current_dir(root.path())
            .env("PATH", &bin)
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success());
        assert!(String::from_utf8_lossy(&output.stdout).contains("Usage:"));
        assert!(output.stderr.is_empty());
    }
}

#[cfg(unix)]
#[test]
fn version_failures_stop_before_file_processing() {
    use std::os::unix::fs::PermissionsExt;

    for (body, permissions, reason) in [
        ("exit 0", 0o644, "does not have permission to run exiftool"),
        (
            "printf 'broken version\\nextra detail\\n' >&2; exit 1",
            0o755,
            "process returned exit status: 1): broken version extra detail",
        ),
        (
            "printf 'empty version reason\\n' >&2; printf '  \\n'",
            0o755,
            "empty version output): empty version reason",
        ),
        ("exit 1", 0o755, "process returned exit status: 1)"),
    ] {
        for subcommand in ["clean", "tag", "inspect"] {
            let root = tempfile::tempdir().unwrap();
            let tool = root.path().join("exiftool");
            fs::write(
                &tool,
                format!("#!/bin/sh\nprintf '%s\\n' \"$*\" >> calls\n{body}\n"),
            )
            .unwrap();
            fs::set_permissions(&tool, fs::Permissions::from_mode(permissions)).unwrap();
            fs::write(root.path().join("a.jpg"), "original").unwrap();
            let mut command = Command::new(env!("CARGO_BIN_EXE_pixscrub"));
            command
                .current_dir(root.path())
                .env("PATH", root.path())
                .args([subcommand, "a.jpg", "--out", "out"]);
            if subcommand == "inspect" {
                command.arg("--json");
            }
            let output = command.output().unwrap();
            assert_eq!(output.status.code(), Some(1));
            assert!(output.stdout.is_empty());
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(stderr.contains(reason), "{stderr}");
            assert!(stderr.contains("File processing has not started"));
            assert!(!stderr.contains("brew install"));
            assert!(!root.path().join("out").exists());
            if permissions == 0o755 {
                assert_eq!(
                    fs::read_to_string(root.path().join("calls")).unwrap(),
                    "-ver\n"
                );
            } else {
                assert!(!root.path().join("calls").exists());
            }
        }
    }
}
