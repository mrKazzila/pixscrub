use crate::common::scan_images;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};

const LIMIT: usize = 8;

pub(crate) struct Plan {
    pub out: PathBuf,
    pub files: Vec<(PathBuf, PathBuf)>,
    pub items: Vec<Value>,
    pub replacements: usize,
}

// Resolve existing prefixes (including symlinks), without creating the missing suffix.
pub(crate) fn absolute(path: &Path) -> io::Result<PathBuf> {
    let path = std::path::absolute(path)?;
    match dunce::canonicalize(&path) {
        Ok(path) => Ok(path),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            // canonicalize cannot follow a dangling link. Resolve its target
            // explicitly so a missing target cannot hide an output escape.
            if let Ok(target) = fs::read_link(&path) {
                let target = if target.is_absolute() {
                    target
                } else {
                    path.parent()
                        .ok_or_else(|| io::Error::other("Invalid symlink path"))?
                        .join(target)
                };
                return absolute(&target);
            }
            let parent = path.parent().ok_or(error)?;
            Ok(absolute(parent)?.join(
                path.file_name()
                    .ok_or_else(|| io::Error::other("Invalid output path"))?,
            ))
        }
        Err(error) => Err(error),
    }
}

impl Plan {
    pub fn new(input: &Path, out: Option<&Path>, include_pdf: bool) -> io::Result<Self> {
        crate::common::report_path(input)?;
        let selected_out = out.unwrap_or(Path::new("result"));
        crate::common::report_path(selected_out)?;
        let out = absolute(selected_out)?;
        crate::common::report_path(&out)?;
        let resolved_input = absolute(input)?;
        let excluded =
            (out != resolved_input && out.starts_with(&resolved_input)).then_some(out.as_path());
        let mut sources = Vec::new();
        let mut skipped = Vec::new();
        scan_images(input, &mut sources, &mut skipped, include_pdf, excluded)?;
        sources.sort();
        skipped.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
        let mut protected_sources = sources.clone();
        protected_sources.extend(skipped.iter().filter_map(|record| {
            let path = PathBuf::from(record["path"].as_str()?);
            fs::metadata(&path)
                .ok()
                .filter(|m| m.is_file())
                .map(|_| path)
        }));
        let mut plan = Self {
            out,
            files: Vec::new(),
            items: skipped
                .into_iter()
                .map(|r| {
                    json!({
                        "src": r["path"], "dst": null, "status": r["status"],
                        "reason": r["reason"], "error": r["error"]
                    })
                })
                .collect(),
            replacements: 0,
        };
        let mut candidates = Vec::with_capacity(sources.len());
        for src in &sources {
            let relative = if input.is_file() {
                Path::new(src.file_name().expect("source name"))
            } else {
                src.strip_prefix(input).expect("source under input")
            };
            let dst = plan.out.join(relative);
            crate::common::report_path(&dst)?;
            candidates.push((src.clone(), dst));
        }
        validate_plan(&plan.out, &protected_sources, &candidates)?;
        for (src, dst) in candidates {
            match destination_check(&src, &dst) {
                Ok(exists) => {
                    plan.replacements += usize::from(exists);
                    plan.files.push((src, dst));
                }
                Err(error) => plan.items.push(json!({
                    "src": src, "dst": null, "status": "error", "reason": null,
                    "error": {"type": if error.kind() == io::ErrorKind::InvalidInput { "ValueError" } else { "OSError" }, "message": error.to_string(), "stderr": ""}
                })),
            }
        }
        Ok(plan)
    }

    pub fn errors(&self) -> usize {
        self.items.iter().filter(|r| r["status"] == "error").count()
    }

    pub fn render(&self, command: &str, tags: Option<&Map<String, Value>>) {
        println!("{command} plan (no files or reports written):");
        for (src, dst) in self.files.iter().take(LIMIT) {
            println!(
                "  {} -> {} [{}]",
                src.display(),
                dst.display(),
                if fs::symlink_metadata(dst).is_ok() {
                    "replace"
                } else {
                    "new"
                }
            );
        }
        if self.files.len() > LIMIT {
            println!(
                "  ... {} more copies included in the plan",
                self.files.len() - LIMIT
            );
        }
        details(&self.items, command, None);
        if let Some(tags) = tags {
            println!(
                "Resolved tags: {}",
                serde_json::to_string(tags).expect("tags JSON")
            );
        }
        println!(
            "Planned copies: {} · New: {} · Replacements: {} · Skipped: {} · Known errors: {}",
            self.files.len(),
            self.files.len() - self.replacements,
            self.replacements,
            self.items
                .iter()
                .filter(|r| r["status"] == "skipped")
                .count(),
            self.errors()
        );
        println!("Copies: {}", self.out.display());
        println!("Metadata reading and write errors may only become known during processing.");
    }
}

// Compare the whole batch before any worker (or report writer) can mutate it.
// Canonical prefixes identify aliases of missing destinations; same_file also
// detects hard links, which canonical paths alone cannot identify.
fn validate_plan(out: &Path, sources: &[PathBuf], files: &[(PathBuf, PathBuf)]) -> io::Result<()> {
    let unsafe_plan = |message: String| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("Unsafe output plan: {message}"),
        )
    };
    let source_paths: HashMap<_, _> = sources
        .iter()
        .map(|src| absolute(src).map(|path| (path_key(&path), src)))
        .collect::<io::Result<_>>()?;
    let mut destinations = HashMap::new();
    let mut existing_destinations: Vec<PathBuf> = Vec::new();
    let report = out.join("pixscrub_report.json");
    for dst in files
        .iter()
        .map(|(_, dst)| dst)
        .chain(std::iter::once(&report))
    {
        let resolved = absolute(dst).map_err(|error| {
            unsafe_plan(format!(
                "cannot resolve destination {}: {error}",
                dst.display()
            ))
        })?;
        if !resolved.starts_with(out) {
            return Err(unsafe_plan(format!(
                "destination {} resolves outside selected output {} to {}",
                dst.display(),
                out.display(),
                resolved.display()
            )));
        }
        let identity = path_key(&resolved);
        let existing = fs::metadata(dst).is_ok();
        let source_alias = source_paths
            .get(&identity)
            .copied()
            .map(Ok)
            .or_else(|| {
                if !existing {
                    return None;
                }
                sources
                    .iter()
                    .find_map(|src| match crate::common::same_file(src, dst) {
                        Ok(true) => Some(Ok(src)),
                        Ok(false) => None,
                        Err(error) => Some(Err(error)),
                    })
            })
            .transpose()?;
        if let Some(src) = source_alias {
            return Err(unsafe_plan(format!(
                "destination {} and source {} refer to the same file",
                dst.display(),
                src.display()
            )));
        }
        let destination_alias = destinations
            .get(&identity)
            .map(Ok)
            .or_else(|| {
                if !existing {
                    return None;
                }
                existing_destinations.iter().find_map(|previous| {
                    match crate::common::same_file(previous, dst) {
                        Ok(true) => Some(Ok(previous)),
                        Ok(false) => None,
                        Err(error) => Some(Err(error)),
                    }
                })
            })
            .transpose()?;
        if let Some(previous) = destination_alias {
            return Err(unsafe_plan(format!(
                "destination collision: {} and {} refer to the same file",
                previous.display(),
                dst.display()
            )));
        }
        destinations.insert(identity, dst.clone());
        if existing {
            existing_destinations.push(dst.clone());
        }
    }
    Ok(())
}

fn path_key(path: &Path) -> PathBuf {
    // Missing names cannot be queried for file identity. Be conservative on
    // platforms commonly using case-insensitive filesystems, even on a
    // case-sensitive volume: refusing an ambiguous plan is safe.
    if cfg!(any(windows, target_os = "macos")) {
        PathBuf::from(path.to_string_lossy().to_lowercase())
    } else {
        path.to_owned()
    }
}

fn destination_check(src: &Path, dst: &Path) -> io::Result<bool> {
    if crate::common::same_file(src, dst)? {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Source and destination refer to the same file",
        ));
    }
    let exists = match fs::symlink_metadata(dst) {
        Ok(metadata) if metadata.is_dir() => {
            return Err(io::Error::other("Destination is a directory"));
        }
        Ok(_) => true,
        Err(error) if error.kind() == io::ErrorKind::NotFound => false,
        Err(error) => return Err(error),
    };
    let mut parent = dst.parent();
    while let Some(path) = parent {
        match fs::metadata(path) {
            Ok(metadata) if !metadata.is_dir() => {
                return Err(io::Error::other(format!(
                    "Destination parent is not a directory: {}",
                    path.display()
                )));
            }
            Ok(_) => break,
            Err(error) if error.kind() == io::ErrorKind::NotFound => parent = path.parent(),
            Err(error) => return Err(error),
        }
    }
    Ok(exists)
}

fn details(items: &[Value], command: &str, report: Option<&Path>) {
    let mut reasons = BTreeMap::<String, usize>::new();
    for item in items.iter().filter(|r| r["status"] == "skipped") {
        let reason = match item["reason"].as_str().unwrap_or("unknown") {
            "unsupported_extension" => {
                let ext = Path::new(item["src"].as_str().unwrap_or_default())
                    .extension()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_uppercase();
                format!(
                    "{} — unsupported format for {command}{}",
                    if ext.is_empty() { "no extension" } else { &ext },
                    if command == "clean" {
                        " (clean supports images only)"
                    } else {
                        ""
                    }
                )
            }
            "symlink" => "symbolic link — not followed".into(),
            reason => reason.replace('_', " "),
        };
        *reasons.entry(reason).or_default() += 1;
    }
    for (reason, count) in reasons {
        println!("Skipped: {count} {reason}");
    }
    for status in ["skipped", "error"] {
        let records: Vec<_> = items.iter().filter(|r| r["status"] == status).collect();
        for record in records.iter().take(LIMIT) {
            let message = if status == "skipped" {
                record["reason"].as_str().unwrap_or_default().to_owned()
            } else {
                let error = &record["error"];
                let message = error["message"].as_str().unwrap_or_default();
                let stderr = error["stderr"].as_str().unwrap_or_default();
                format!("{message} {stderr}")
            };
            let message = message.split_whitespace().collect::<Vec<_>>().join(" ");
            println!(
                "  {} — {}: {}",
                record["src"].as_str().unwrap_or_default(),
                status,
                message.chars().take(350).collect::<String>()
            );
        }
        if records.len() > LIMIT {
            println!(
                "  ... {} more {status} items{}",
                records.len() - LIMIT,
                report
                    .map(|p| format!("; see {}", p.display()))
                    .unwrap_or_else(|| "; included in plan totals".into())
            );
        }
    }
}

pub(crate) fn summary(command: &str, report: &Value, out: &Path, saved: Option<&Path>) {
    let stats = &report["stats"];
    println!(
        "{command} summary: Copies written: {} · Skipped: {} · Errors: {}",
        stats["ok"], stats["skipped"], stats["errors"]
    );
    details(
        report["items"].as_array().expect("report items"),
        command,
        saved,
    );
    println!("Copies: {}", out.display());
    if let Some(path) = saved {
        println!("Report: {}", path.display());
    }
}

pub(crate) struct Progress {
    quiet: bool,
    terminal: bool,
    active: bool,
}
impl Progress {
    pub fn new(quiet: bool) -> Self {
        Self {
            quiet,
            terminal: io::stdout().is_terminal(),
            active: false,
        }
    }
    pub fn update(&mut self, text: &str) {
        if self.quiet {
            return;
        }
        if self.terminal {
            print!("\r{text}");
            let _ = io::stdout().flush();
            self.active = true;
        } else {
            println!("{text}");
        }
    }
    pub fn finish(&mut self) {
        if self.active {
            println!();
            self.active = false;
        }
    }
}
