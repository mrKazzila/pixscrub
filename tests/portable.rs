//! Real-tool coverage shared by Unix and Windows; no shell or symlink privileges.
use std::fs;
use std::path::Path;
use std::process::{Command, Output};

fn available() -> bool {
    let ok = Command::new("exiftool")
        .arg("-ver")
        .output()
        .is_ok_and(|output| output.status.success());
    assert!(
        ok || std::env::var_os("PIXSCRUB_REQUIRE_EXIFTOOL").is_none(),
        "CI requires real ExifTool"
    );
    if !ok {
        eprintln!("SKIP portable real-tool test: install ExifTool");
    }
    ok
}

fn cli(command: &str, source: &Path, out: &Path) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_pixscrub"));
    cmd.arg(command)
        .arg(source)
        .arg("--out")
        .arg(out)
        .args(["--workers", "4"]);
    if command == "tag" {
        cmd.args(["--tag", "XMP:Title=Тест Unicode"]);
    }
    cmd.output().unwrap()
}

fn code(output: Output, expected: i32) {
    assert_eq!(
        output.status.code(),
        Some(expected),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn real_tool_replacement_failure_and_hardlink_safety() {
    if !available() {
        return;
    }
    let root = tempfile::tempdir().unwrap();
    let input = root.path().join("исходник с пробелом");
    let out = root.path().join("результат с пробелом");
    fs::create_dir(&input).unwrap();
    fs::create_dir(&out).unwrap();
    let source = input.join("фото с пробелом.jpg");
    let destination = out.join(source.file_name().unwrap());
    let original = include_bytes!("fixtures/clean.jpg");
    fs::write(&source, original).unwrap();
    for command in ["tag", "clean"] {
        fs::write(&destination, b"old destination").unwrap();
        fs::write(out.join("pixscrub_report.json"), b"old report").unwrap();
        code(cli(command, &source, &out), 0);
        assert_ne!(fs::read(&destination).unwrap(), b"old destination");
        assert_eq!(fs::read(&source).unwrap(), original);
        let bad = input.join("сломанный файл.jpg");
        fs::write(&bad, b"not an image").unwrap();
        fs::write(out.join(bad.file_name().unwrap()), b"keep DST").unwrap();
        code(cli(command, &bad, &out), 1);
        assert_eq!(
            fs::read(out.join(bad.file_name().unwrap())).unwrap(),
            b"keep DST"
        );

        // Commit/rename failure: a nonempty directory occupies the destination.
        fs::remove_file(&destination).unwrap();
        fs::create_dir(&destination).unwrap();
        fs::write(destination.join("sentinel"), b"keep directory").unwrap();
        code(cli(command, &source, &out), 1);
        assert_eq!(
            fs::read(destination.join("sentinel")).unwrap(),
            b"keep directory"
        );
        fs::remove_file(destination.join("sentinel")).unwrap();
        fs::remove_dir(&destination).unwrap();

        fs::hard_link(&source, &destination).unwrap();
        code(cli(command, &source, &out), 1);
        assert_eq!(fs::read(&source).unwrap(), original);
        assert_eq!(fs::read(&destination).unwrap(), original);
        fs::remove_file(&destination).unwrap();
        assert!(fs::read_dir(&out).unwrap().all(|entry| {
            !entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".tmp.")
        }));
    }
}

#[cfg(windows)]
#[test]
fn locked_windows_destination_survives_failed_replacement() {
    use std::os::windows::fs::OpenOptionsExt;
    if !available() {
        return;
    }
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("фото с пробелом.jpg");
    fs::write(&source, include_bytes!("fixtures/clean.jpg")).unwrap();
    let out = root.path().join("out");
    fs::create_dir(&out).unwrap();
    let destination = out.join(source.file_name().unwrap());
    fs::write(&destination, b"keep locked DST").unwrap();
    for command in ["tag", "clean"] {
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&destination)
            .unwrap();
        code(cli(command, &source, &out), 1);
        drop(lock);
        assert_eq!(fs::read(&destination).unwrap(), b"keep locked DST");
        assert!(fs::read_dir(&out).unwrap().all(|entry| {
            !entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".tmp.")
        }));
    }
}
