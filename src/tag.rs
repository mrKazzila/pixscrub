use crate::common::{ensure_exiftool, write_json};
use serde_json::{Map, Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, mpsc};

pub struct Options {
    pub path: PathBuf,
    pub out: Option<PathBuf>,
    pub workers: usize,
    pub tags: Vec<String>,
    pub tags_file: Option<PathBuf>,
    pub profile: Option<String>,
    pub verbose: bool,
    pub quiet: bool,
    pub dry_run: bool,
}

fn key(raw: &str) -> Result<String, String> {
    let key = raw.trim();
    // Only metadata namespaces, never ExifTool options, filesystem pseudo-tags,
    // wildcards or assignment operators (notably '<' for reading from a file).
    let identifier = |part: &str| {
        part.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    };
    let valid = key.eq_ignore_ascii_case("Comment")
        || key.split_once(':').is_some_and(|(group, name)| {
            let group = group.to_ascii_lowercase();
            let metadata_group = matches!(
                group.as_str(),
                "xmp"
                    | "iptc"
                    | "pdf"
                    | "exif"
                    | "ifd0"
                    | "ifd1"
                    | "exififd"
                    | "gps"
                    | "interopifd"
                    | "png"
                    | "icc_profile"
                    | "photoshop"
            ) || group.strip_prefix("xmp-").is_some_and(identifier);
            metadata_group && identifier(name)
        });
    if valid {
        Ok(key.into())
    } else {
        Err(format!(
            "Invalid metadata tag key {raw:?}. Use a metadata key such as XMP:Title, IPTC:Keywords or PDF:Author"
        ))
    }
}

// Python str(float) uses shortest round-trip digits, signed exponents with at
// least two digits, and retains .0 for integral floats (including negative zero).
fn python_float(value: f64) -> String {
    if value.is_nan() {
        return "nan".into();
    }
    let raw = format!("{value:?}");
    if let Some((mantissa, exponent)) = raw.split_once('e') {
        let exponent: i32 = exponent.parse().expect("float exponent");
        format!("{mantissa}e{exponent:+03}")
    } else {
        raw
    }
}

fn scalar(value: &toml::Value, name: &str) -> Result<String, String> {
    match value {
        toml::Value::String(value) => Ok(value.clone()),
        toml::Value::Integer(value) => Ok(value.to_string()),
        toml::Value::Float(value) => Ok(python_float(*value)),
        toml::Value::Boolean(value) => Ok(if *value { "True" } else { "False" }.into()),
        other => Err(format!(
            "Unsupported value type for tag '{name}': {}",
            match other {
                toml::Value::Datetime(value) if value.date.is_none() => "time",
                toml::Value::Datetime(value) if value.time.is_none() => "date",
                toml::Value::Datetime(_) => "datetime",
                toml::Value::Table(_) => "dict",
                _ => "list",
            }
        )),
    }
}

fn extend_table(tags: &mut Map<String, Value>, table: &toml::Table) -> Result<(), String> {
    for (name, value) in table {
        let normalized = key(name)?;
        let value = match value {
            toml::Value::Array(items) => Value::Array(
                items
                    .iter()
                    .map(|v| scalar(v, name).map(Value::String))
                    .collect::<Result<_, _>>()?,
            ),
            value => Value::String(scalar(value, name)?),
        };
        tags.insert(normalized, value);
    }
    Ok(())
}

pub(crate) fn read_tags_file(path: &Path) -> Result<toml::Table, String> {
    fs::read_to_string(path)
        .map_err(|e| e.to_string())?
        .parse::<toml::Table>()
        .map_err(|e| e.to_string())
}

pub(crate) fn resolve_tags(options: &Options) -> Result<Map<String, Value>, String> {
    let mut tags = Map::new();
    if let Some(path) = &options.tags_file {
        let data = read_tags_file(path)?;
        if let Some(base) = data.get("tags") {
            extend_table(
                &mut tags,
                base.as_table().ok_or("[tags] section must be a table")?,
            )?;
        }
        if let Some(profile) = options.profile.as_deref().filter(|p| !p.is_empty()) {
            let missing = format!("Profile '{profile}' not found in tags file");
            let profiles = match data.get("profiles") {
                Some(value) => value
                    .as_table()
                    .ok_or("[profiles] section must be a table")?,
                None => return Err(missing),
            };
            let profile_data = profiles
                .get(profile)
                .and_then(toml::Value::as_table)
                .ok_or(missing)?;
            if let Some(values) = profile_data.get("tags") {
                extend_table(
                    &mut tags,
                    values
                        .as_table()
                        .ok_or_else(|| format!("[profiles.{profile}.tags] must be a table"))?,
                )?;
            }
        }
    }
    for pair in &options.tags {
        let (name, value) = pair
            .split_once('=')
            .ok_or_else(|| format!("Invalid --tag value '{pair}'. Expected KEY=VALUE"))?;
        tags.insert(key(name)?, Value::String(value.into()));
    }
    if tags.is_empty() {
        return Err("No tags were provided. Use --tag and/or --tags-file.".into());
    }
    for (name, value) in &tags {
        #[cfg(windows)]
        {
            let multiline =
                |value: &Value| value.as_str().is_some_and(|s| s.contains(['\r', '\n']));
            if multiline(value)
                || value
                    .as_array()
                    .is_some_and(|items| items.iter().any(multiline))
            {
                return Err(format!(
                    "Invalid value for metadata tag key {name:?}: CR/LF cannot be represented by Windows ExifTool stdin. Use one line such as XMP:Title=Example"
                ));
            }
        }
        let has_nul = |value: &Value| value.as_str().is_some_and(|s| s.contains('\0'));
        if has_nul(value)
            || value
                .as_array()
                .is_some_and(|items| items.iter().any(has_nul))
        {
            return Err(format!(
                "Invalid value for metadata tag key {name:?}: NUL is not representable. Use text such as XMP:Title=Example"
            ));
        }
    }
    Ok(tags)
}

fn process_file(src: &Path, dst: &Path, tags: &Map<String, Value>) -> Value {
    let mut command = Command::new("exiftool");
    for (name, value) in tags {
        if let Some(items) = value.as_array() {
            for item in items {
                command.arg(format!("-{name}={}", item.as_str().expect("tag string")));
            }
        } else {
            command.arg(format!("-{name}={}", value.as_str().expect("tag string")));
        }
    }
    crate::common::write_image(src, dst, command, "exiftool failed while applying tags")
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
    let tags = match resolve_tags(options) {
        Ok(tags) => tags,
        Err(error) => {
            eprintln!("tag input error: {error}");
            return Ok(2);
        }
    };
    let plan = crate::batch::Plan::new(&options.path, options.out.as_deref(), true)?;
    if options.dry_run {
        plan.render("tag", Some(&tags));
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
            let tags = &tags;
            scope.spawn(move || {
                loop {
                    if crate::process::cancelled() {
                        break;
                    }
                    let Some((src, dst)) = queue.lock().expect("work queue").next() else {
                        break;
                    };
                    if options.verbose {
                        println!("tag: {} -> {}", src.display(), dst.display());
                    }
                    if sender.send(process_file(&src, &dst, tags)).is_err() {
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
                "Tagging | ok={ok} skipped={} error={errors} {}/{total_files}",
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
        "tool": "pixscrub", "version": env!("CARGO_PKG_VERSION"), "command": "tag",
        "started_at": started_at, "finished_at": now(), "input": options.path, "output_dir": out,
        "settings": {"workers": options.workers, "recursive": true, "exiftool_version": version},
        "stats": {"total": items.len(), "ok": ok, "skipped": skipped, "errors": errors},
        "items": items, "applied_tags": tags,
    });
    let report_path = out.join("pixscrub_report.json");
    let saved = write_json(&report_path, &report);
    crate::batch::summary(
        "tag",
        &report,
        out,
        saved.as_ref().ok().map(|_| report_path.as_path()),
    );
    saved?;
    Ok(u8::from(errors > 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn python_scalar_strings() {
        for (input, expected) in [
            ("true", "True"),
            ("false", "False"),
            ("5", "5"),
            ("1.0", "1.0"),
            ("-0.0", "-0.0"),
            ("1e-5", "1e-05"),
            ("1e16", "1e+16"),
            ("1e15", "1000000000000000.0"),
            ("inf", "inf"),
            ("-inf", "-inf"),
            ("nan", "nan"),
        ] {
            let table: toml::Table = format!("v = {input}").parse().unwrap();
            assert_eq!(scalar(&table["v"], "v").unwrap(), expected);
        }
    }
}
