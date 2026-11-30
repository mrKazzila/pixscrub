use serde_json::{Value, json};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

pub(crate) fn exiftool_output(command: &mut Command) -> io::Result<std::process::Output> {
    crate::process::output(command, crate::process::file_timeout())
}

// Exercise the Windows transport against real ExifTool on every test platform.
#[cfg(any(windows, test))]
pub(crate) fn exiftool_argfile<'a>(
    args: impl IntoIterator<Item = &'a std::ffi::OsStr>,
) -> io::Result<String> {
    let mut encoded = String::new();
    for arg in args {
        let arg = arg.to_str().filter(|arg| {
            !arg.is_empty() && !arg.contains(['\0', '\r', '\n'])
                && !arg.starts_with('#') && !arg.starts_with(char::is_whitespace)
        }).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput,
                "ExifTool stdin argument is not representable: use Unicode without NUL, CR/LF, or leading whitespace/#")
        })?;
        // Plain argfile records preserve $, @, quotes and backslashes literally.
        // ExifTool removes ONE space immediately after a tag assignment '=';
        // add one transport space to preserve an intentional leading value space.
        // Our tag keys contain only letters/digits/colon/hyphen/underscore.
        if let Some((key, value)) = arg.split_once('=')
            && key.starts_with('-')
            && key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_:".contains(&b))
            && value.starts_with(' ')
        {
            encoded.push_str(key);
            encoded.push_str("= ");
            encoded.push_str(value);
        } else {
            encoded.push_str(arg);
        }
        encoded.push('\n');
    }
    Ok(encoded)
}

fn exiftool_install_hint() -> &'static str {
    if cfg!(target_os = "macos") {
        "On macOS with Homebrew, install ExifTool: brew install exiftool."
    } else if cfg!(target_os = "windows") {
        "On Windows 10/11, download the Windows archive from https://exiftool.org/, extract it, rename exiftool(-k).exe to exiftool.exe, keep the exiftool_files folder beside it, add the directory to your user PATH, and open a new terminal."
    } else if cfg!(target_os = "linux") {
        "On Ubuntu, install ExifTool: sudo apt install libimage-exiftool-perl."
    } else {
        "Install ExifTool for your platform from https://exiftool.org/."
    }
}

const EXIFTOOL_RETRY: &str = "Run exiftool -ver. Once a version number appears, retry pixscrub.";

pub(crate) fn ensure_exiftool() -> Result<String, String> {
    let output = crate::process::output(Command::new("exiftool").arg("-ver"), crate::process::VERSION_TIMEOUT)
        .map_err(|error| {
            match error.kind() {
                io::ErrorKind::NotFound => format!(
                    "pixscrub could not find exiftool in PATH. File processing has not started.\n{}\nIf ExifTool is already installed, check your PATH.\n{EXIFTOOL_RETRY}",
                    exiftool_install_hint()
                ),
                io::ErrorKind::PermissionDenied => format!(
                    "pixscrub does not have permission to run exiftool. File processing has not started.\nCheck execute permissions for ExifTool.\n{EXIFTOOL_RETRY}"
                ),
                _ => format!(
                    "ExifTool version check failed: {error}. File processing has not started.\n{EXIFTOOL_RETRY}"
                ),
            }
        })?;
    let version = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if !output.status.success() || version.is_empty() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let detail: String = stderr
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(300)
            .collect();
        let reason = if !output.status.success() {
            format!("process returned {}", output.status)
        } else {
            "empty version output".to_owned()
        };
        let detail = if detail.is_empty() {
            String::new()
        } else {
            format!(": {detail}")
        };
        return Err(format!(
            "ExifTool version check failed ({reason}){detail}. File processing has not started.\n{EXIFTOOL_RETRY}"
        ));
    }
    Ok(version)
}

fn skipped(path: &Path, reason: &str) -> Value {
    json!({"path": path, "status": "skipped", "reason": reason,
           "metadata": null, "error": null})
}

fn supported(path: &Path, include_pdf: bool) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "png" | "jpeg" | "jpg" | "webp" | "heic"
            ) || (include_pdf && ext.eq_ignore_ascii_case("pdf"))
        })
}

pub(crate) fn scan(
    path: &Path,
    files: &mut Vec<PathBuf>,
    records: &mut Vec<Value>,
) -> io::Result<()> {
    scan_images(path, files, records, true, None)
}

pub(crate) fn scan_images(
    path: &Path,
    files: &mut Vec<PathBuf>,
    records: &mut Vec<Value>,
    include_pdf: bool,
    excluded: Option<&Path>,
) -> io::Result<()> {
    report_path(path)?;
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            records.push(skipped(path, "not_found"));
            return Ok(());
        }
        Err(error) => {
            records.push(json!({"path": path, "status": "error", "reason": null,
                "metadata": null, "error": {"type": "OSError", "message": error.to_string(), "stderr": ""}}));
            return Ok(());
        }
    };
    // Only directories can contain the excluded tree. Keep symlink/error
    // handling unchanged and resolve the directory before collecting entries.
    if metadata.is_dir()
        && let Some(excluded) = excluded
        && crate::batch::absolute(path)? == excluded
    {
        return Ok(());
    }
    if metadata.is_symlink() {
        records.push(skipped(path, "symlink"));
    } else if metadata.is_file() {
        if supported(path, include_pdf) {
            files.push(path.to_owned());
        } else {
            records.push(skipped(path, "unsupported_extension"));
        }
    } else if metadata.is_dir() {
        // Never traverse directory symlinks. Ignore sockets/devices/FIFOs as pathlib does.
        let entries = match fs::read_dir(path) {
            Ok(entries) => entries,
            Err(error) => {
                records.push(json!({"path": path, "status": "error", "reason": null,
                    "metadata": null, "error": {"type": "OSError", "message": error.to_string(), "stderr": ""}}));
                return Ok(());
            }
        };
        for entry in entries {
            scan_images(&entry?.path(), files, records, include_pdf, excluded)?;
        }
    }
    Ok(())
}

// Reject lossy JSON paths before workers can publish any part of a batch.
pub(crate) fn report_path(path: &Path) -> io::Result<&str> {
    path.to_str().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("Path cannot be represented losslessly as UTF-8 in JSON report: {path:?}"),
        )
    })
}

pub(crate) fn write_json<T: serde::Serialize + ?Sized>(
    path: &Path,
    payload: &T,
) -> Result<(), Box<dyn std::error::Error>> {
    let parent = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let mut temp = tempfile::Builder::new()
        .prefix(".tmp.")
        .suffix(".json")
        .tempfile_in(parent)?;
    serde_json::to_writer_pretty(&mut temp, payload)?;
    writeln!(temp)?;
    let _publication = crate::process::publication()?;
    temp.persist(path)?;
    crate::process::report_published(path);
    Ok(())
}

fn failure(src: &Path, kind: &str, message: &str, stderr: &str) -> Value {
    json!({"src": src, "dst": null, "status": "error", "reason": null,
        "error": {"type": kind, "message": message, "stderr": stderr}})
}

pub(crate) fn same_file(src: &Path, dst: &Path) -> io::Result<bool> {
    match fs::metadata(dst) {
        Ok(_) => same_file::is_same_file(src, dst),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

pub(crate) fn write_image(
    src: &Path,
    dst: &Path,
    mut command: Command,
    error_message: &str,
) -> Value {
    let mut write = || -> Result<Value, io::Error> {
        if same_file(src, dst)? {
            return Ok(failure(
                src,
                "ValueError",
                "Source and destination refer to the same file",
                "",
            ));
        }
        let parent = dst.parent().expect("destination parent");
        fs::create_dir_all(parent)?;
        let suffix = src
            .extension()
            .map(|ext| format!(".{}", ext.to_string_lossy()))
            .unwrap_or_default();
        // ExifTool -o needs a path that does not exist. TempPath keeps cleanup
        // ownership even when ExifTool creates partial output or rename fails.
        let temp = tempfile::Builder::new()
            .prefix(".tmp.")
            .suffix(&suffix)
            .tempfile_in(parent)?
            .into_temp_path();
        fs::remove_file(&temp)?;
        command.arg("-o").arg(&temp).args(["-q", "-q"]).arg(src);
        let output = exiftool_output(&mut command)?;
        if !output.status.success() {
            return Ok(failure(
                src,
                "ExifToolError",
                error_message,
                String::from_utf8_lossy(&output.stderr).trim(),
            ));
        }
        // Replace only after successful ExifTool output. Never unlink the old DST.
        let _publication = crate::process::publication()?;
        temp.persist(dst).map_err(|error| error.error)?;
        Ok(json!({"src": src, "dst": dst, "status": "ok", "reason": null, "error": null}))
    };
    write().unwrap_or_else(|error| {
        let kind = match error.kind() {
            io::ErrorKind::TimedOut => "TimeoutError",
            io::ErrorKind::Interrupted => "Cancelled",
            io::ErrorKind::NotFound => "FileNotFoundError",
            io::ErrorKind::PermissionDenied => "PermissionError",
            io::ErrorKind::AlreadyExists => "FileExistsError",
            io::ErrorKind::NotADirectory => "NotADirectoryError",
            io::ErrorKind::IsADirectory => "IsADirectoryError",
            _ => "OSError",
        };
        failure(src, kind, &error.to_string(), "")
    })
}

#[cfg(test)]
mod transport_tests {
    use super::*;
    use std::ffi::OsStr;

    #[test]
    fn argfile_rejects_unrepresentable_arguments() {
        for arg in [
            "-XMP:Title=bad\0value",
            "-XMP:Title=bad\n-FileName=x",
            "-XMP:Title=bad\rvalue",
            " leading",
            "#comment",
            "",
        ] {
            assert!(exiftool_argfile([OsStr::new(arg)]).is_err(), "{arg:?}");
        }
    }

    fn via_argfile(command: &Command) -> std::process::Output {
        let encoded = exiftool_argfile(command.get_args()).unwrap();
        crate::process::managed_output(
            Command::new("exiftool").args(["-charset", "filename=UTF8", "-@", "-"]),
            std::time::Duration::from_secs(10),
            encoded.into_bytes(),
        )
        .expect("real ExifTool is required for transport coverage")
    }

    #[test]
    fn real_exiftool_argfile_writes_literal_tag_text_and_lists() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("source with spaces.jpg");
        let dst = root.path().join("copy with spaces.jpg");
        fs::write(&source, include_bytes!("../tests/fixtures/clean.jpg")).unwrap();
        let text = "  Привет $@ \\n \"quote\" = <>\t  ";
        let mut command = Command::new("exiftool");
        command
            .arg(format!("-XMP:Description={text}"))
            .args(["-XMP:Subject=one", "-XMP:Subject=two", "-o"])
            .arg(&dst)
            .arg(&source);
        let output = via_argfile(&command);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let mut read = Command::new("exiftool");
        read.args(["-j", "-s", "-XMP:Description", "-XMP:Subject"])
            .arg(&dst);
        let read = via_argfile(&read);
        assert!(read.status.success());
        let data: Value = serde_json::from_slice(&read.stdout).unwrap();
        assert_eq!(data[0]["Description"], text);
        assert_eq!(data[0]["Subject"], json!(["one", "two"]));
        assert_eq!(
            fs::read(source).unwrap(),
            include_bytes!("../tests/fixtures/clean.jpg")
        );
    }

    #[test]
    fn real_exiftool_argfile_preserves_argument_boundaries_and_text() {
        let text = "Привет\t# comment \\n\\\"$@=<>  ";
        let encoded =
            exiftool_argfile([OsStr::new("-echo"), OsStr::new(text), OsStr::new("-ver")]).unwrap();
        assert_eq!(encoded.lines().count(), 3);
        assert_eq!(
            exiftool_argfile([OsStr::new("-XMP:Title=  hello $@")]).unwrap(),
            "-XMP:Title=   hello $@\n"
        );
        let output = crate::process::managed_output(
            Command::new("exiftool").args(["-charset", "filename=UTF8", "-@", "-"]),
            std::time::Duration::from_secs(10),
            encoded.into_bytes(),
        )
        .expect("real ExifTool is required for argument transport coverage");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8(output.stdout)
            .unwrap()
            .replace("\r\n", "\n");
        assert!(stdout.starts_with(&format!("{text}\n")), "{stdout:?}");
        assert!(!stdout[text.len() + 1..].trim().is_empty());
    }
}

#[cfg(test)]
mod json_tests {
    use super::*;

    #[test]
    fn borrowed_records_match_value_and_serialization_failure_preserves_report() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("report.json");
        let records = vec![
            json!({"path":"a.jpg", "status":"ok", "metadata":{"Title":"Привет"}}),
            json!({"path":"b.txt", "status":"skipped", "metadata":null}),
        ];
        let previous_encoding = json!(records);
        write_json(&path, records.as_slice()).unwrap();
        let bytes = fs::read(&path).unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&bytes).unwrap(),
            previous_encoding
        );

        struct Fails;
        impl serde::Serialize for Fails {
            fn serialize<S: serde::Serializer>(&self, _serializer: S) -> Result<S::Ok, S::Error> {
                Err(serde::ser::Error::custom("injected serialization failure"))
            }
        }
        assert!(
            write_json(&path, &Fails)
                .unwrap_err()
                .to_string()
                .contains("injected serialization failure")
        );
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
    }
}
