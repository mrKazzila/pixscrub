//! Bounded Unix signal tests. Drop guards kill the exact recorded children even
//! if an assertion fails; no process-name matching or global temp-file cleanup.
#![cfg(unix)]

use std::fs;
use std::os::unix::{fs::PermissionsExt, process::CommandExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

struct Run {
    child: Child,
    root: PathBuf,
}

fn pids(root: &Path) -> Vec<i32> {
    fs::read_to_string(root.join("pids"))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| line.parse().ok())
        .collect()
}

impl Drop for Run {
    fn drop(&mut self) {
        // Stop task issuance before reading the log, including on test failure.
        let running = self.child.try_wait().is_ok_and(|status| status.is_none());
        if running {
            unsafe {
                libc::kill(self.child.id() as i32, libc::SIGSTOP);
            }
        }
        for pid in pids(&self.root) {
            unsafe {
                libc::kill(-pid, libc::SIGKILL);
            }
        }
        if running {
            unsafe {
                libc::kill(-(self.child.id() as i32), libc::SIGKILL);
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Run {
    fn start(root: &Path, args: &[&str], fake: bool) -> Self {
        let mut command = Command::new(env!("CARGO_BIN_EXE_pixscrub"));
        command
            .current_dir(root)
            .args(args)
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(fs::File::create(root.join("stdout")).unwrap())
            .stderr(fs::File::create(root.join("stderr")).unwrap());
        if fake {
            command.env("PATH", root.join("bin"));
        }
        Self {
            child: command.spawn().unwrap(),
            root: root.to_owned(),
        }
    }

    fn wait(&mut self) -> ExitStatus {
        let deadline = Instant::now() + Duration::from_secs(12);
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status;
            }
            assert!(Instant::now() < deadline, "CLI exceeded test deadline");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn assert_children_dead(&self) {
        for pid in pids(&self.root) {
            assert_eq!(unsafe { libc::kill(pid, 0) }, -1, "child {pid} survived");
            assert_eq!(
                std::io::Error::last_os_error().raw_os_error(),
                Some(libc::ESRCH)
            );
        }
    }
}

fn setup(mode: &str) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("bin")).unwrap();
    fs::create_dir(root.path().join("input")).unwrap();
    fs::create_dir(root.path().join("out")).unwrap();
    let script = format!(
        r#"#!/bin/sh
trap '' INT
if [ "$1" = '-ver' ]; then
    if [ '{mode}' != 'version' ]; then printf '13.55\n'; exit 0; fi
    printf '%s\n' "$$" >> pids
    while :; do :; done
fi
dst=''
previous=''
for arg in "$@"; do
    if [ "$previous" = '-o' ]; then dst="$arg"; fi
    previous="$arg"
done
if [ -n "$dst" ]; then printf 'partial' > "$dst"; fi
printf '%s\n' "$$" >> pids
case "$*" in
    *ok.jpg*)
        if [ -n "$dst" ]; then printf 'complete' > "$dst"; else printf '[{{"SourceFile":"ok.jpg"}}]\n'; fi
        exit 0;;
esac
while :; do :; done
"#
    );
    let tool = root.path().join("bin/exiftool");
    fs::write(&tool, script).unwrap();
    fs::set_permissions(tool, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(root.path().join("input/hang.jpg"), "source").unwrap();
    fs::write(root.path().join("out/hang.jpg"), "old destination").unwrap();
    fs::write(root.path().join("out/.tmp.control"), "unrelated").unwrap();
    root
}

fn assert_clean(root: &Path) {
    assert_eq!(
        fs::read_to_string(root.join("out/hang.jpg")).unwrap(),
        "old destination"
    );
    assert_eq!(
        fs::read_to_string(root.join("out/.tmp.control")).unwrap(),
        "unrelated"
    );
    let temps: Vec<_> = fs::read_dir(root.join("out"))
        .unwrap()
        .map(Result::unwrap)
        .filter(|entry| {
            entry.file_name().to_string_lossy().starts_with(".tmp.")
                && entry.file_name() != ".tmp.control"
        })
        .collect();
    assert!(temps.is_empty(), "owned temporary files remain: {temps:?}");
}

#[test]
fn hanging_version_has_short_deadline_and_never_starts_files() {
    let root = setup("version");
    let mut run = Run::start(root.path(), &["clean", "input", "--out", "out"], true);
    assert_eq!(run.wait().code(), Some(1));
    run.assert_children_dead();
    assert_eq!(pids(root.path()).len(), 1);
    let stderr = fs::read_to_string(root.path().join("stderr")).unwrap();
    assert!(stderr.contains("timed out after 5 seconds"), "{stderr}");
    assert!(stderr.contains("File processing has not started"));
    assert!(!root.path().join("out/pixscrub_report.json").exists());
    assert_clean(root.path());
}

#[test]
fn per_file_timeout_preserves_destination_and_continues_batch() {
    for action in ["clean", "tag", "inspect"] {
        let root = setup("files");
        fs::write(root.path().join("input/ok.jpg"), "source").unwrap();
        let mut args = vec![
            action,
            "input",
            "--out",
            "out",
            "--workers",
            "2",
            "--timeout",
            "1",
        ];
        if action == "tag" {
            args.extend(["--tag", "XMP:Title=test"]);
        }
        if action == "inspect" {
            args.push("--json");
        }
        let mut run = Run::start(root.path(), &args, true);
        assert_eq!(run.wait().code(), Some(1));
        run.assert_children_dead();
        let report = if action == "inspect" {
            "pixscrub_inspect.json"
        } else {
            "pixscrub_report.json"
        };
        let data: serde_json::Value =
            serde_json::from_slice(&fs::read(root.path().join("out").join(report)).unwrap())
                .unwrap();
        let items = if action == "inspect" {
            data.as_array().unwrap()
        } else {
            data["items"].as_array().unwrap()
        };
        assert_eq!(
            items.iter().filter(|item| item["status"] == "ok").count(),
            1
        );
        let failed = items.iter().find(|item| item["status"] == "error").unwrap();
        assert_eq!(failed["error"]["type"], "TimeoutError");
        assert!(
            failed["error"]["message"]
                .as_str()
                .unwrap()
                .contains("after 1 seconds")
        );
        let path = if action == "inspect" { "path" } else { "src" };
        assert!(failed[path].as_str().unwrap().ends_with("hang.jpg"));
        if action != "inspect" {
            assert_eq!(
                fs::read_to_string(root.path().join("out/ok.jpg")).unwrap(),
                "complete"
            );
        }
        assert_clean(root.path());
    }
}

#[test]
fn ctrl_c_stops_active_workers_and_keeps_old_report_and_foreign_temp() {
    for action in ["clean", "tag", "inspect"] {
        let root = setup("files");
        fs::write(root.path().join("input/00ok.jpg"), "source").unwrap();
        for name in ["hang2.jpg", "queued3.jpg", "queued4.jpg"] {
            fs::write(root.path().join("input").join(name), "source").unwrap();
            fs::write(root.path().join("out").join(name), "old destination").unwrap();
        }
        let report = if action == "inspect" {
            "pixscrub_inspect.json"
        } else {
            "pixscrub_report.json"
        };
        fs::write(root.path().join("out").join(report), "previous report").unwrap();
        let mut args = vec![action, "input", "--out", "out", "--workers", "2"];
        if action == "tag" {
            args.extend(["--tag", "XMP:Title=test"]);
        }
        if action == "inspect" {
            args.push("--json");
        }
        let mut run = Run::start(root.path(), &args, true);
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let temps = fs::read_dir(root.path().join("out"))
                .unwrap()
                .map(Result::unwrap)
                .filter(|entry| {
                    entry.file_name().to_string_lossy().starts_with(".tmp.")
                        && entry.file_name() != ".tmp.control"
                })
                .count();
            if pids(root.path()).len() == 3 && (action == "inspect" || temps == 2) {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "children/temporary files did not appear"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        // Signal the CLI's console group. The children own separate groups and
        // explicitly ignore SIGINT, so only lifecycle management can stop them.
        assert_eq!(
            unsafe { libc::kill(-(run.child.id() as i32), libc::SIGINT) },
            0
        );
        assert_eq!(run.wait().code(), Some(130));
        run.assert_children_dead();
        assert_eq!(
            pids(root.path()).len(),
            3,
            "queued tasks started after cancellation"
        );
        assert_eq!(
            fs::read_to_string(root.path().join("out").join(report)).unwrap(),
            "previous report"
        );
        let stderr = fs::read_to_string(root.path().join("stderr")).unwrap();
        assert!(stderr.contains("Cancelled:"), "{stderr}");
        assert!(
            stderr.contains("Previous run's report remains unchanged"),
            "{stderr}"
        );
        if action == "inspect" {
            assert!(fs::read(root.path().join("stdout")).unwrap().is_empty());
        }
        for name in ["hang2.jpg", "queued3.jpg", "queued4.jpg"] {
            assert_eq!(
                fs::read_to_string(root.path().join("out").join(name)).unwrap(),
                "old destination"
            );
        }
        if action != "inspect" {
            assert_eq!(
                fs::read_to_string(root.path().join("out/00ok.jpg")).unwrap(),
                "complete"
            );
        }
        assert_clean(root.path());
    }
}

#[test]
fn real_exiftool_succeeds_with_managed_lifecycle() {
    for action in ["clean", "tag", "inspect"] {
        let root = setup("files");
        fs::write(
            root.path().join("input/hang.jpg"),
            include_bytes!("fixtures/clean.jpg"),
        )
        .unwrap();
        let mut args = vec![
            action,
            "input",
            "--out",
            "out",
            "--timeout",
            "10",
            "--quiet",
        ];
        if action == "tag" {
            args.extend(["--tag", "XMP:Title=managed"]);
        }
        if action == "inspect" {
            args.push("--json");
        }
        let mut run = Run::start(root.path(), &args, false);
        assert!(
            run.wait().success(),
            "{}",
            fs::read_to_string(root.path().join("stderr")).unwrap()
        );
        if action == "inspect" {
            let data: serde_json::Value =
                serde_json::from_slice(&fs::read(root.path().join("stdout")).unwrap()).unwrap();
            assert_eq!(data[0]["status"], "ok");
        } else {
            assert!(
                fs::metadata(root.path().join("out/hang.jpg"))
                    .unwrap()
                    .len()
                    > 100
            );
        }
    }
}
