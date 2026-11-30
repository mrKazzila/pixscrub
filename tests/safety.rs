//! File-preservation regressions. Every case owns an isolated temporary tree.
use std::fs;
use std::path::Path;
use std::process::{Command, Output};

fn run(command: &str, input: &Path, out: &Path, dry: bool, extra: &[&str]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_pixscrub"));
    cmd.arg(command).arg(input).arg("--out").arg(out);
    if command == "tag" {
        cmd.args(["--tag", "XMP:Title=ordinary"]);
    }
    if dry {
        cmd.arg("--dry-run");
    }
    cmd.args(extra).output().unwrap()
}

fn rejected(output: &Output, message: &str) {
    assert!(
        !output.status.success(),
        "unexpected success: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    let diagnostic = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(diagnostic.contains(message), "{diagnostic}");
}

#[test]
fn output_equal_to_input_preserves_all_sources_and_previous_report() {
    for command in ["clean", "tag"] {
        for dry in [true, false] {
            let root = tempfile::tempdir().unwrap();
            let input = root.path().join("input");
            fs::create_dir(&input).unwrap();
            fs::write(input.join("a.jpg"), b"source a").unwrap();
            fs::write(input.join("b.jpg"), b"source b").unwrap();
            fs::write(input.join("pixscrub_report.json"), b"old report").unwrap();
            rejected(
                &run(command, &input, &input, dry, &[]),
                "Unsafe output plan",
            );
            assert_eq!(fs::read(input.join("a.jpg")).unwrap(), b"source a");
            assert_eq!(fs::read(input.join("b.jpg")).unwrap(), b"source b");
            assert_eq!(
                fs::read(input.join("pixscrub_report.json")).unwrap(),
                b"old report"
            );
        }
    }
}

#[test]
fn cross_source_hardlink_is_rejected_for_the_whole_batch() {
    for command in ["clean", "tag"] {
        for dry in [true, false] {
            let root = tempfile::tempdir().unwrap();
            let input = root.path().join("in");
            let out = root.path().join("out");
            fs::create_dir(&input).unwrap();
            fs::create_dir(&out).unwrap();
            fs::write(input.join("a.jpg"), b"source a").unwrap();
            fs::write(input.join("b.jpg"), b"neighbor b").unwrap();
            fs::hard_link(input.join("b.jpg"), out.join("a.jpg")).unwrap();
            fs::write(out.join("b.jpg"), b"old DST b").unwrap();
            rejected(&run(command, &input, &out, dry, &[]), "Unsafe output plan");
            assert_eq!(fs::read(input.join("a.jpg")).unwrap(), b"source a");
            assert_eq!(fs::read(input.join("b.jpg")).unwrap(), b"neighbor b");
            assert_eq!(fs::read(out.join("a.jpg")).unwrap(), b"neighbor b");
            assert_eq!(fs::read(out.join("b.jpg")).unwrap(), b"old DST b");
            assert!(!out.join("pixscrub_report.json").exists());
        }
    }
}

#[cfg(unix)]
#[test]
fn directory_symlinks_cannot_escape_or_alias_destinations_even_when_missing() {
    use std::os::unix::fs::symlink;
    for command in ["clean", "tag"] {
        for dry in [true, false] {
            let mut scenarios = vec![
                "escape",
                "dangling_escape",
                "missing_collision",
                "existing_collision",
                "hardlink_collision",
            ];
            if cfg!(target_os = "macos") {
                scenarios.push("missing_case_collision");
            }
            for scenario in scenarios {
                let root = tempfile::tempdir().unwrap();
                let input = root.path().join("in");
                let out = root.path().join("out");
                let external = root.path().join("outside");
                for dir in [
                    input.join("one"),
                    input.join("two"),
                    out.join("shared"),
                    external.clone(),
                ] {
                    fs::create_dir_all(dir).unwrap();
                }
                let first = if scenario == "missing_case_collision" {
                    "one/A.jpg"
                } else {
                    "one/a.jpg"
                };
                fs::write(input.join(first), b"source one").unwrap();
                fs::write(input.join("two/a.jpg"), b"source two").unwrap();
                fs::write(out.join("sentinel.jpg"), b"old DST").unwrap();
                if scenario == "hardlink_collision" {
                    for dir in [out.join("one"), out.join("two")] {
                        fs::create_dir(dir).unwrap();
                    }
                    fs::write(out.join("one/a.jpg"), b"old alias DST").unwrap();
                    fs::hard_link(out.join("one/a.jpg"), out.join("two/a.jpg")).unwrap();
                } else {
                    let target = match scenario {
                        "escape" => external.clone(),
                        "dangling_escape" => external.join("not-created"),
                        _ => out.join("shared"),
                    };
                    symlink(target, out.join("one")).unwrap();
                    symlink(out.join("shared"), out.join("two")).unwrap();
                    if scenario == "existing_collision" {
                        fs::write(out.join("shared/a.jpg"), b"old alias DST").unwrap();
                    }
                }
                fs::write(external.join("a.jpg"), b"outside sentinel").unwrap();
                rejected(&run(command, &input, &out, dry, &[]), "Unsafe output plan");
                assert_eq!(fs::read(input.join(first)).unwrap(), b"source one");
                assert_eq!(fs::read(input.join("two/a.jpg")).unwrap(), b"source two");
                assert_eq!(fs::read(out.join("sentinel.jpg")).unwrap(), b"old DST");
                assert_eq!(
                    fs::read(external.join("a.jpg")).unwrap(),
                    b"outside sentinel"
                );
                assert!(!external.join("not-created").exists());
                if scenario == "existing_collision" {
                    assert_eq!(
                        fs::read(out.join("shared/a.jpg")).unwrap(),
                        b"old alias DST"
                    );
                }
                if scenario == "hardlink_collision" {
                    assert_eq!(fs::read(out.join("one/a.jpg")).unwrap(), b"old alias DST");
                }
                if scenario.starts_with("missing_") {
                    assert!(!out.join("shared/a.jpg").exists());
                    assert!(!out.join("shared/A.jpg").exists());
                }
                assert!(!out.join("pixscrub_report.json").exists());
            }
        }
    }
}

#[test]
fn unsafe_tag_keys_from_cli_base_and_profile_leave_all_files_untouched() {
    for key in [
        "FileName",
        "Directory",
        "HardLink",
        "SymLink",
        "TestName",
        "System:FileName",
        "File:Directory",
        "XMP:Title<",
        "XMP:Title+",
        "XMP:Title#",
        "XMP:Title\n-FileName",
        "../outside",
        "-o",
    ] {
        for origin in ["cli", "base", "profile"] {
            for dry in [true, false] {
                let root = tempfile::tempdir().unwrap();
                let source = root.path().join("photo.jpg");
                let out = root.path().join("out");
                fs::create_dir(&out).unwrap();
                let original = include_bytes!("fixtures/clean.jpg");
                fs::write(&source, original).unwrap();
                fs::write(out.join("photo.jpg"), b"old DST").unwrap();
                let neighbor = root.path().join("neighbor.jpg");
                fs::write(&neighbor, b"neighbor contents").unwrap();
                let pair = format!("{key}={}", neighbor.display());
                let config = root.path().join("tags.toml");
                let config_name = config.to_str().unwrap();
                // JSON strings are also valid TOML basic strings for these keys/values.
                fs::write(
                    &config,
                    format!(
                        "{}\n{} = {}\n",
                        if origin == "profile" {
                            "[profiles.work.tags]"
                        } else {
                            "[tags]"
                        },
                        serde_json::to_string(key).unwrap(),
                        serde_json::to_string(neighbor.to_str().unwrap()).unwrap()
                    ),
                )
                .unwrap();
                let cli_pair = format!("--tag={pair}");
                let extra = match origin {
                    "cli" => vec![cli_pair.as_str()],
                    "base" => vec!["--tags-file", config_name],
                    _ => vec!["--tags-file", config_name, "--profile", "work"],
                };
                let output = run("tag", &source, &out, dry, &extra);
                assert_eq!(
                    output.status.code(),
                    Some(2),
                    "{key:?}: {}",
                    String::from_utf8_lossy(&output.stderr)
                );
                let error = String::from_utf8_lossy(&output.stderr);
                assert!(error.contains("XMP:Title"), "{error}");
                assert!(error.contains(&format!("{key:?}")), "{error}");
                assert_eq!(fs::read(&source).unwrap(), original);
                assert_eq!(fs::read(&neighbor).unwrap(), b"neighbor contents");
                assert_eq!(fs::read(out.join("photo.jpg")).unwrap(), b"old DST");
                assert_eq!(fs::read_dir(&out).unwrap().count(), 1);
            }
        }
    }
}

#[test]
fn documented_metadata_lists_and_text_are_written_by_real_exiftool() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("photo.jpg");
    let out = root.path().join("out");
    let config = root.path().join("tags.toml");
    let original = include_bytes!("fixtures/clean.jpg");
    fs::write(&source, original).unwrap();
    let text = if cfg!(windows) {
        "  Привет = <> $@() \\n # comment\t  "
    } else {
        "  Привет = <> $@() \\n\n-FileName=neighbor.jpg\n# comment\t  "
    };
    fs::write(
        &config,
        format!(
            r#"[tags]
"XMP:Description" = {}
"XMP:Subject" = ["one", "two"]
"IPTC:Keywords" = ["travel", "work"]
"IPTC:Caption-Abstract" = "Documented caption"
"IPTC:By-line" = "Author"
"Comment" = "Ordinary comment"
"EXIF:Artist" = "Ordinary artist"
"#,
            serde_json::to_string(text).unwrap()
        ),
    )
    .unwrap();
    let output = run(
        "tag",
        &source,
        &out,
        false,
        &["--tags-file", config.to_str().unwrap()],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let read = Command::new("exiftool")
        .args([
            "-j",
            "-s",
            "-XMP:Title",
            "-XMP:Description",
            "-XMP:Subject",
            "-IPTC:Keywords",
            "-IPTC:Caption-Abstract",
            "-IPTC:By-line",
            "-Comment",
            "-EXIF:Artist",
        ])
        .arg(out.join("photo.jpg"))
        .output()
        .unwrap();
    assert!(read.status.success());
    let data: serde_json::Value = serde_json::from_slice(&read.stdout).unwrap();
    assert_eq!(data[0]["Title"], "ordinary");
    assert_eq!(data[0]["Description"], text);
    assert_eq!(data[0]["Subject"], serde_json::json!(["one", "two"]));
    assert_eq!(data[0]["Keywords"], serde_json::json!(["travel", "work"]));
    assert_eq!(data[0]["Caption-Abstract"], "Documented caption");
    assert_eq!(data[0]["By-line"], "Author");
    assert_eq!(data[0]["Comment"], "Ordinary comment");
    assert_eq!(data[0]["Artist"], "Ordinary artist");
    assert_eq!(fs::read(source).unwrap(), original);
    assert!(!root.path().join("neighbor.jpg").exists());
}

#[test]
fn nul_values_in_base_and_profile_are_rejected_before_writing() {
    for section in ["tags", "profiles.work.tags"] {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("photo.jpg");
        let out = root.path().join("out");
        let config = root.path().join("tags.toml");
        fs::write(&source, b"original").unwrap();
        fs::create_dir(&out).unwrap();
        fs::write(out.join("photo.jpg"), b"old DST").unwrap();
        fs::write(
            &config,
            format!("[{section}]\n\"XMP:Description\" = \"bad\\u0000value\"\n"),
        )
        .unwrap();
        for dry in [true, false] {
            let mut extra = vec!["--tags-file", config.to_str().unwrap()];
            if section != "tags" {
                extra.extend(["--profile", "work"]);
            }
            let output = run("tag", &source, &out, dry, &extra);
            assert_eq!(output.status.code(), Some(2));
            rejected(&output, "XMP:Title");
            assert_eq!(fs::read(&source).unwrap(), b"original");
            assert_eq!(fs::read(out.join("photo.jpg")).unwrap(), b"old DST");
        }
    }
}

#[cfg(windows)]
#[test]
fn windows_multiline_values_are_rejected_with_the_key_before_writing() {
    for value in [
        "text\n-FileName=neighbor.jpg",
        "text\r-o",
        "text\r\n#comment",
    ] {
        for origin in ["cli", "base", "profile"] {
            let root = tempfile::tempdir().unwrap();
            let source = root.path().join("photo.jpg");
            let out = root.path().join("out");
            let config = root.path().join("tags.toml");
            fs::create_dir(&out).unwrap();
            fs::write(&source, b"source").unwrap();
            fs::write(out.join("photo.jpg"), b"old DST").unwrap();
            let pair = format!("XMP:Description={value}");
            fs::write(
                &config,
                format!(
                    "[{}]\n\"XMP:Description\" = {}\n",
                    if origin == "profile" {
                        "profiles.work.tags"
                    } else {
                        "tags"
                    },
                    serde_json::to_string(value).unwrap()
                ),
            )
            .unwrap();
            let extra = match origin {
                "cli" => vec!["--tag", pair.as_str()],
                "base" => vec!["--tags-file", config.to_str().unwrap()],
                _ => vec!["--tags-file", config.to_str().unwrap(), "--profile", "work"],
            };
            for dry in [true, false] {
                let output = run("tag", &source, &out, dry, &extra);
                assert_eq!(output.status.code(), Some(2));
                rejected(&output, "XMP:Description");
                rejected(&output, "CR/LF");
                assert_eq!(fs::read(&source).unwrap(), b"source");
                assert_eq!(fs::read(out.join("photo.jpg")).unwrap(), b"old DST");
                assert_eq!(fs::read_dir(&out).unwrap().count(), 1);
            }
        }
    }
}

#[test]
fn documented_pdf_author_is_written_by_real_exiftool() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("document.pdf");
    let out = root.path().join("out");
    let mut original = b"%PDF-1.4\n".to_vec();
    let mut offsets = vec![0];
    for object in [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 72 72] >>",
    ] {
        offsets.push(original.len());
        original.extend_from_slice(
            format!("{} 0 obj\n{object}\nendobj\n", offsets.len() - 1).as_bytes(),
        );
    }
    let xref = original.len();
    original.extend_from_slice(b"xref\n0 4\n0000000000 65535 f \n");
    for offset in &offsets[1..] {
        original.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    original.extend_from_slice(
        format!("trailer\n<< /Size 4 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    fs::write(&source, &original).unwrap();
    let output = run(
        "tag",
        &source,
        &out,
        false,
        &["--tag", "PDF:Author=Ordinary author"],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let read = Command::new("exiftool")
        .args(["-j", "-s", "-PDF:Author"])
        .arg(out.join("document.pdf"))
        .output()
        .unwrap();
    assert!(read.status.success());
    let data: serde_json::Value = serde_json::from_slice(&read.stdout).unwrap();
    assert_eq!(data[0]["Author"], "Ordinary author");
    assert_eq!(fs::read(source).unwrap(), original);
}
