use crate::common::{ensure_exiftool, write_image, write_json};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, mpsc};

pub struct Options {
    pub path: PathBuf,
    pub out: Option<PathBuf>,
    pub workers: usize,
    pub verbose: bool,
    pub quiet: bool,
    pub dry_run: bool,
}

fn process_file(src: &Path, dst: &Path) -> Value {
    let mut command = Command::new("exiftool");
    command.args(["-all=", "-TagsFromFile", "@", "-ColorSpaceTags"]);
    write_image(src, dst, command, "exiftool failed while cleaning metadata")
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Micros, false)
}

pub fn run(options: &Options) -> Result<u8, Box<dyn std::error::Error>> {
    crate::process::remember_report(
        options.out.as_deref(),
        &options.path,
        "pixscrub_report.json",
        true,
    );
    let version = if options.dry_run {
        String::new()
    } else {
        ensure_exiftool()?
    };
    let plan = crate::batch::Plan::new(&options.path, options.out.as_deref(), false)?;
    if options.dry_run {
        plan.render("clean", None);
        return Ok(u8::from(plan.errors() > 0));
    }
    let out = &plan.out;
    let started_at = now();
    let mut items = plan.items;
    let total_files = plan.files.len();
    let queue = Mutex::new(plan.files.into_iter());
    let (sender, receiver) = mpsc::channel();
    let mut progress = crate::batch::Progress::new(options.quiet || options.verbose);
    std::thread::scope(|scope| {
        for _ in 0..options.workers.min(total_files) {
            let sender = sender.clone();
            let queue = &queue;
            scope.spawn(move || {
                loop {
                    if crate::process::cancelled() {
                        break;
                    }
                    let Some((src, dst)) = queue.lock().expect("work queue").next() else {
                        break;
                    };
                    if options.verbose {
                        println!("clean: {} -> {}", src.display(), dst.display());
                    }
                    if sender.send(process_file(&src, &dst)).is_err() {
                        break;
                    }
                }
            });
        }
        drop(sender);
        let mut ok = 0;
        let mut errors = items.iter().filter(|r| r["status"] == "error").count();
        let skipped_count = items.iter().filter(|r| r["status"] == "skipped").count();
        for (index, item) in receiver.into_iter().enumerate() {
            if item["status"] == "ok" {
                ok += 1;
            } else {
                errors += 1;
            }
            items.push(item);
            progress.update(&format!(
                "Cleaning | ok={ok} skipped={} error={errors} {}/{total_files}",
                skipped_count,
                index + 1
            ));
        }
    });
    progress.finish();
    if crate::process::cancelled() {
        return Ok(130);
    }
    let ok = items.iter().filter(|r| r["status"] == "ok").count();
    let skipped = items.iter().filter(|r| r["status"] == "skipped").count();
    let errors = items.iter().filter(|r| r["status"] == "error").count();
    let report = json!({
        "tool": "pixscrub", "version": env!("CARGO_PKG_VERSION"), "command": "clean",
        "started_at": started_at, "finished_at": now(), "input": options.path, "output_dir": out,
        "settings": {"workers": options.workers, "recursive": true, "exiftool_version": version},
        "stats": {"total": items.len(), "ok": ok, "skipped": skipped, "errors": errors},
        "items": items,
    });
    let report_path = out.join("pixscrub_report.json");
    let saved = write_json(&report_path, &report);
    crate::batch::summary(
        "clean",
        &report,
        out,
        saved.as_ref().ok().map(|_| report_path.as_path()),
    );
    saved?;
    Ok(u8::from(errors > 0))
}
