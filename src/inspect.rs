use crate::common::{ensure_exiftool, scan, write_json};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, mpsc};

pub struct Options {
    pub path: PathBuf,
    pub out: Option<PathBuf>,
    pub workers: usize,
    pub json_output: bool,
    pub verbose: bool,
    pub quiet: bool,
}

impl Options {
    fn log(&self, message: &str) {
        if self.json_output {
            eprintln!("{message}");
        } else {
            println!("{message}");
        }
    }
}

fn failure(path: &Path, kind: &str, message: &str, stderr: &str) -> Value {
    json!({"path": path, "status": "error", "metadata": null,
           "error": {"type": kind, "message": message, "stderr": stderr}})
}

fn inspect_file(path: &Path) -> Value {
    let output = match crate::common::exiftool_output(
        Command::new("exiftool")
            .args(["-j", "-G1", "-a", "-s"])
            .arg(path),
    ) {
        Ok(output) => output,
        Err(error) => {
            let kind = match error.kind() {
                io::ErrorKind::TimedOut => "TimeoutError",
                io::ErrorKind::Interrupted => "Cancelled",
                io::ErrorKind::NotFound => "FileNotFoundError",
                io::ErrorKind::PermissionDenied => "PermissionError",
                _ => "OSError",
            };
            return failure(path, kind, &error.to_string(), "");
        }
    };
    if !output.status.success() {
        return failure(
            path,
            "ExifToolError",
            "exiftool failed while inspecting",
            String::from_utf8_lossy(&output.stderr).trim(),
        );
    }
    let parsed: Value = match serde_json::from_slice(&output.stdout) {
        Ok(parsed) => parsed,
        Err(error) => return failure(path, "JSONDecodeError", &error.to_string(), ""),
    };
    let metadata = parsed
        .as_array()
        .and_then(|array| array.first())
        .filter(|first| first.is_object())
        .cloned()
        .unwrap_or_else(|| json!({}));
    json!({"path": path, "status": "ok", "error": null, "metadata": metadata})
}

fn render_human(records: &[Value]) {
    let snippets = [
        "gps", "date", "time", "software", "creator", "artist", "author", "keyword", "title",
        "subject",
    ];
    for record in records {
        println!("\n{}", record["path"].as_str().unwrap_or_default());
        if record["status"] != "ok" {
            println!("error: {}", record["error"]);
            continue;
        }
        let metadata = record["metadata"].as_object().expect("metadata object");
        let mut groups = BTreeMap::<&str, usize>::new();
        for key in metadata.keys() {
            *groups
                .entry(key.split_once(':').map_or("Unknown", |p| p.0))
                .or_default() += 1;
        }
        if groups.is_empty() {
            println!("groups: none");
        } else {
            println!(
                "groups: {}",
                groups
                    .iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        let interesting: Vec<_> = metadata
            .iter()
            .filter(|(key, _)| {
                let lower = key.to_lowercase();
                snippets.iter().any(|snippet| lower.contains(snippet))
            })
            .take(8)
            .collect();
        if interesting.is_empty() {
            println!("interesting: none");
        } else {
            println!("interesting:");
            for (key, value) in interesting {
                println!(
                    "  {key}: {}",
                    value
                        .as_str()
                        .map_or_else(|| value.to_string(), str::to_owned)
                );
            }
        }
    }
}

pub fn run(options: &Options) -> Result<u8, Box<dyn std::error::Error>> {
    crate::process::remember_report(
        options.out.as_deref(),
        &options.path,
        "pixscrub_inspect.json",
        false,
    );
    if let Some(out) = &options.out {
        crate::common::report_path(out)?;
        crate::common::report_path(&crate::batch::absolute(out)?)?;
    }
    ensure_exiftool()?;
    let mut files = Vec::new();
    let mut records = Vec::new();
    scan(&options.path, &mut files, &mut records)?;
    let total_files = files.len();
    let queue = Mutex::new(files.into_iter());
    let (sender, receiver) = mpsc::channel();
    // A fixed number of synchronous workers; no shell and no persistent ExifTool process.
    std::thread::scope(|scope| {
        for _ in 0..options.workers.min(total_files) {
            let sender = sender.clone();
            let queue = &queue;
            scope.spawn(move || {
                loop {
                    if crate::process::cancelled() {
                        break;
                    }
                    let Some(path) = queue.lock().expect("work queue").next() else {
                        break;
                    };
                    if options.verbose {
                        options.log(&format!("inspect: {}", path.display()));
                    }
                    if sender.send(inspect_file(&path)).is_err() {
                        break;
                    }
                }
            });
        }
        drop(sender);
        let mut ok = 0;
        let mut errors = 0;
        for (index, record) in receiver.into_iter().enumerate() {
            if record["status"] == "ok" {
                ok += 1;
            } else {
                errors += 1;
            }
            records.push(record);
            if !options.quiet {
                options.log(&format!(
                    "Inspecting | ok={ok} skipped=0 error={errors} {}/{total_files}",
                    index + 1
                ));
            }
        }
    });
    if crate::process::cancelled() {
        return Ok(130);
    }
    records.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
    if options.json_output {
        let encoded = serde_json::to_vec_pretty(&records)?;
        let _publication = crate::process::publication()?;
        let stdout = io::stdout();
        let mut stdout = stdout.lock();
        stdout.write_all(&encoded)?;
        writeln!(stdout)?;
    } else if !options.quiet {
        render_human(&records);
    }
    let output_dir = options
        .out
        .clone()
        .or_else(|| options.path.is_dir().then(|| PathBuf::from("result")));
    if let Some(dir) = output_dir {
        let path = dir.join("pixscrub_inspect.json");
        write_json(&path, &records)?;
        if !options.quiet {
            options.log(&format!("inspect json saved: {}", path.display()));
        }
    }
    let ok = records.iter().filter(|r| r["status"] == "ok").count();
    let skipped = records.iter().filter(|r| r["status"] == "skipped").count();
    let errors = records.iter().filter(|r| r["status"] == "error").count();
    options.log(&format!("inspect summary: total={} ok={ok}", records.len()));
    options.log(&format!(
        "inspect summary: skipped={skipped} errors={errors}"
    ));
    Ok(u8::from(errors > 0))
}
