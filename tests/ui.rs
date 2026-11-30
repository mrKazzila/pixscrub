use serde_json::Value;
use std::fs;
use std::process::{Command, Stdio};

#[test]
fn redirected_no_arguments_and_help_finish_without_a_dialog() {
    let output = Command::new(env!("CARGO_BIN_EXE_pixscrub"))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("Usage:"));
    assert!(text.contains("pixscrub clean"));
    assert!(text.contains("pixscrub tag"));
    assert!(text.contains("pixscrub inspect"));
    assert!(!text.contains("Action [0]"));
}

#[test]
fn dry_run_never_creates_output_or_modifies_existing_files() {
    for command in ["clean", "tag"] {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("фото с пробелом.JPG");
        let out = root.path().join("new output");
        fs::write(&source, b"source").unwrap();
        let run = || {
            let mut cmd = Command::new(env!("CARGO_BIN_EXE_pixscrub"));
            cmd.arg(command)
                .arg(&source)
                .arg("--out")
                .arg(&out)
                .arg("--dry-run");
            if command == "tag" {
                cmd.args(["--tag", "XMP:Title=Привет мир"]);
            }
            cmd.output().unwrap()
        };
        let output = run();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(String::from_utf8_lossy(&output.stdout).contains("New: 1 · Replacements: 0"));
        assert!(!out.exists());
        fs::create_dir(&out).unwrap();
        let dst = out.join(source.file_name().unwrap());
        fs::write(&dst, b"keep copy").unwrap();
        let output = run();
        assert!(output.status.success());
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(text.contains("New: 0 · Replacements: 1"));
        assert!(!text.contains('\r') && !text.contains('\u{1b}'));
        assert_eq!(fs::read(&dst).unwrap(), b"keep copy");
        assert_eq!(fs::read(&source).unwrap(), b"source");
        assert_eq!(fs::read_dir(&out).unwrap().count(), 1);
    }
}

#[test]
fn plan_matches_real_sources_destinations_and_resolved_tags() {
    if !Command::new("exiftool")
        .arg("-ver")
        .output()
        .is_ok_and(|o| o.status.success())
    {
        assert!(std::env::var_os("PIXSCRUB_REQUIRE_EXIFTOOL").is_none());
        eprintln!("SKIP: real ExifTool unavailable");
        return;
    }
    for command in ["clean", "tag"] {
        let root = tempfile::tempdir().unwrap();
        let input = root.path().join("photos");
        let out = root.path().join("export");
        fs::create_dir_all(input.join("nested")).unwrap();
        for file in ["фото с пробелом.JPG", "nested/b.jpg"] {
            fs::write(input.join(file), include_bytes!("fixtures/clean.jpg")).unwrap();
        }
        fs::write(input.join("skip.txt"), b"skip").unwrap();
        let config = root.path().join("tags.toml");
        fs::write(&config, "[tags]\n\"XMP:Title\" = \"base\"\n[profiles.work.tags]\n\"XMP:Title\" = \"profile\"\n\"XMP:Creator\" = [\"Alice\", \"Bob\"]\n").unwrap();
        let run = |dry_run| {
            let mut cmd = Command::new(env!("CARGO_BIN_EXE_pixscrub"));
            cmd.current_dir(root.path())
                .arg(command)
                .arg(&input)
                .arg("--out")
                .arg(&out)
                .stdin(Stdio::null());
            if command == "tag" {
                cmd.arg("--tags-file").arg(&config).args([
                    "--profile",
                    "work",
                    "--tag",
                    "XMP:Title=CLI",
                ]);
            }
            if dry_run {
                cmd.arg("--dry-run");
            }
            cmd.output().unwrap()
        };
        let preview = run(true);
        assert!(preview.status.success());
        let text = String::from_utf8(preview.stdout).unwrap();
        assert!(!out.exists());
        let actual = run(false);
        assert!(
            actual.status.success(),
            "{}",
            String::from_utf8_lossy(&actual.stderr)
        );
        assert!(!String::from_utf8_lossy(&actual.stdout).contains("Start writing?"));
        let report: Value =
            serde_json::from_slice(&fs::read(out.join("pixscrub_report.json")).unwrap()).unwrap();
        assert_eq!(report["stats"]["ok"], 2);
        assert_eq!(report["stats"]["skipped"], 1);
        for record in report["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["status"] == "ok")
        {
            assert!(text.contains(&format!(
                "{} -> {} [new]",
                record["src"].as_str().unwrap(),
                record["dst"].as_str().unwrap()
            )));
        }
        if command == "tag" {
            let resolved = text
                .lines()
                .find_map(|l| l.strip_prefix("Resolved tags: "))
                .unwrap();
            assert_eq!(
                serde_json::from_str::<Value>(resolved).unwrap(),
                report["applied_tags"]
            );
        }
        let json = Command::new(env!("CARGO_BIN_EXE_pixscrub"))
            .args(["inspect", "--json"])
            .arg(input.join("nested/b.jpg"))
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(json.status.success());
        assert!(
            serde_json::from_slice::<Value>(&json.stdout)
                .unwrap()
                .is_array()
        );
    }
}
