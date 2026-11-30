use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::process::{Command, Output};

fn cli(root: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_pixscrub"));
    command.current_dir(root);
    command
}

fn success(output: Output) -> String {
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn generate(root: &Path, name: &str) -> String {
    let stdout = success(
        cli(root)
            .env("PATH", "")
            .args(["init", name])
            .output()
            .unwrap(),
    );
    assert!(stdout.contains(name));
    assert!(stdout.contains("--dry-run"));
    let text = fs::read_to_string(root.join(name)).unwrap();
    let parsed: toml::Table = text.parse().unwrap();
    assert!(parsed["tags"].as_table().unwrap().is_empty());
    assert!(!parsed.contains_key("profiles"));
    text
}

fn fill(root: &Path) -> Value {
    let text = generate(root, "my tags.toml");
    let filled = text
        .lines()
        .map(|line| {
            if line.starts_with("# \"XMP:") || line == "# [profiles.social.tags]" {
                &line[2..]
            } else {
                line
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(root.join("my tags.toml"), &filled).unwrap();
    fs::write(root.join("photo.jpg"), include_bytes!("fixtures/clean.jpg")).unwrap();
    let parsed: toml::Table = filled.parse().unwrap();
    serde_json::to_value(&parsed["tags"]).unwrap()
}

#[test]
fn default_and_custom_names_without_external_tools() {
    let root = tempfile::tempdir().unwrap();
    success(
        cli(root.path())
            .env("PATH", "")
            .arg("init")
            .output()
            .unwrap(),
    );
    for name in [
        "tags.toml",
        "youtube.toml",
        "my tags.toml",
        "шаблон.toml",
        "nested/my tags.toml",
    ] {
        if name != "tags.toml" {
            fs::create_dir_all(root.path().join("nested")).unwrap();
            generate(root.path(), name);
        }
        let text = fs::read_to_string(root.path().join(name)).unwrap();
        let _: toml::Table = text.parse().unwrap();
        for suffix in [
            " --out \"result\" --dry-run",
            " --out \"result\"",
            " --profile social --out \"result\"",
        ] {
            assert!(text.lines().any(|line| line
                == format!("# pixscrub tag \"photo.jpg\" --tags-file \"{name}\"{suffix}")));
        }
    }
    assert!(success(cli(root.path()).arg("--help").output().unwrap()).contains("init"));
}

#[test]
fn collision_preserves_bytes_and_suggests_another_name() {
    let root = tempfile::tempdir().unwrap();
    generate(root.path(), "tags.toml");
    // Include invalid UTF-8 to ensure collision handling never reads/rewrites it.
    let original = b"user contents\r\n\x00\xff";
    fs::write(root.path().join("tags.toml"), original).unwrap();
    let output = cli(root.path())
        .env("PATH", "")
        .arg("init")
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert_eq!(fs::read(root.path().join("tags.toml")).unwrap(), original);
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("pixscrub init \"new-tags.toml\"")
    );
}

#[test]
fn concurrent_creation_has_one_winner() {
    let root = tempfile::tempdir().unwrap();
    let mut first = cli(root.path())
        .env("PATH", "")
        .arg("init")
        .spawn()
        .unwrap();
    let mut second = cli(root.path())
        .env("PATH", "")
        .arg("init")
        .spawn()
        .unwrap();
    let statuses = [first.wait().unwrap(), second.wait().unwrap()];
    assert_eq!(statuses.iter().filter(|s| s.success()).count(), 1);
    let expected = include_str!("../src/tags-template.toml")
        .replace("{{format_tags}}", "")
        .replace("{{example_file}}", "photo.jpg")
        .replace("{{tags_file}}", "tags.toml");
    assert_eq!(
        fs::read_to_string(root.path().join("tags.toml")).unwrap(),
        expected
    );
}

#[test]
fn format_templates_select_tags_and_examples_without_external_tools() {
    let root = tempfile::tempdir().unwrap();
    for (format, example, groups) in [
        ("jpeg", "photo.jpg", vec!["EXIF", "IPTC"]),
        ("jpg", "photo.jpg", vec!["EXIF", "IPTC"]),
        ("PNG", "photo.png", vec!["PNG"]),
        ("webp", "photo.webp", vec!["EXIF"]),
        ("heic", "photo.heic", vec!["EXIF"]),
        ("pdf", "document.pdf", vec!["PDF"]),
        ("all", "photo.jpg", vec!["EXIF", "IPTC", "PNG", "PDF"]),
    ] {
        let name = format!("{format} tags.toml");
        let mut command = cli(root.path());
        command.env("PATH", "").arg("init").arg(&name);
        if format == "all" {
            command.arg("--all");
        } else {
            command.args(["--type", format]);
        }
        let stdout = success(command.output().unwrap());
        assert!(stdout.contains(&format!("\"{example}\"")));
        let text = fs::read_to_string(root.path().join(&name)).unwrap();
        assert!(text.contains(&format!("\"{example}\" --tags-file \"{name}\"")));
        assert!(!text.contains("{{"));
        let parsed: toml::Table = text.parse().unwrap();
        assert!(parsed["tags"].as_table().unwrap().is_empty());
        for group in ["EXIF", "IPTC", "PNG", "PDF"] {
            assert_eq!(text.contains(&format!("# \"{group}:")), groups.contains(&group));
        }
        // Every suggested assignment can be enabled together without duplicate keys.
        let filled = text
            .lines()
            .map(|line| {
                if line.starts_with("# \"") || line == "# [profiles.social.tags]" {
                    &line[2..]
                } else {
                    line
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        let _: toml::Table = filled.parse().unwrap();
        fs::write(root.path().join(&name), filled).unwrap();
        fs::write(root.path().join(example), b"dry-run fixture").unwrap();
        success(
            cli(root.path())
                .env("PATH", "")
                .args(["tag", example, "--tags-file", &name, "--dry-run"])
                .output()
                .unwrap(),
        );
    }
}

#[test]
fn invalid_or_conflicting_formats_do_not_create_files() {
    let root = tempfile::tempdir().unwrap();
    for args in [
        vec!["init", "--type", "gif"],
        vec!["init", "--type", "png", "--all"],
        vec!["init", "--type"],
    ] {
        let output = cli(root.path()).args(args).output().unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(!root.path().join("tags.toml").exists());
    }
}

#[test]
fn filled_template_resolves_all_fields_and_profile_without_exiftool() {
    let root = tempfile::tempdir().unwrap();
    let base = fill(root.path());
    assert_eq!(base.as_object().unwrap().len(), 5);
    assert_eq!(base["XMP:Subject"], json!(["nature", "park"]));
    for profile in [false, true] {
        let mut command = cli(root.path());
        command.env("PATH", "").args([
            "tag",
            "photo.jpg",
            "--tags-file",
            "my tags.toml",
            "--out",
            "result",
            "--dry-run",
        ]);
        if profile {
            command.args(["--profile", "social"]);
        }
        let stdout = success(command.output().unwrap());
        let resolved: Value = serde_json::from_str(
            stdout
                .lines()
                .find_map(|line| line.strip_prefix("Resolved tags: "))
                .unwrap(),
        )
        .unwrap();
        let mut expected = base.clone();
        if profile {
            expected["XMP:Title"] = json!("A walk for social media");
        }
        assert_eq!(resolved, expected);
        assert!(!root.path().join("result").exists());
    }
}

#[test]
fn real_exiftool_jpeg_template_readback() {
    if !Command::new("exiftool")
        .arg("-ver")
        .output()
        .is_ok_and(|o| o.status.success())
    {
        assert!(std::env::var_os("PIXSCRUB_REQUIRE_EXIFTOOL").is_none());
        eprintln!("SKIP: real ExifTool unavailable");
        return;
    }
    let root = tempfile::tempdir().unwrap();
    let base = fill(root.path());
    for (out, profile) in [("base", false), ("social", true)] {
        let mut command = cli(root.path());
        command.args([
            "tag",
            "photo.jpg",
            "--tags-file",
            "my tags.toml",
            "--out",
            out,
        ]);
        if profile {
            command.args(["--profile", "social"]);
        }
        success(command.output().unwrap());
        let readback = success(
            Command::new("exiftool")
                .current_dir(root.path())
                .args([
                    "-j",
                    "-s",
                    "-XMP:Title",
                    "-XMP:Description",
                    "-XMP:Creator",
                    "-XMP:Subject",
                    "-XMP:Rights",
                    &format!("{out}/photo.jpg"),
                ])
                .output()
                .unwrap(),
        );
        let values: Value = serde_json::from_str(&readback).unwrap();
        assert_eq!(
            values[0]["Title"],
            if profile {
                json!("A walk for social media")
            } else {
                base["XMP:Title"].clone()
            }
        );
        for key in ["Description", "Subject", "Rights"] {
            assert_eq!(values[0][key], base[format!("XMP:{key}")]);
        }
        assert_eq!(values[0]["Creator"], base["XMP:Creator"]);
    }
    assert_eq!(
        fs::read(root.path().join("photo.jpg")).unwrap(),
        include_bytes!("fixtures/clean.jpg")
    );
}
