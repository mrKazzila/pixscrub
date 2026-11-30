use crate::{batch::Plan, clean, inspect, tag};
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn prompt(input: &mut impl BufRead, output: &mut impl Write, text: &str) -> Result<Option<String>> {
    write!(output, "{text}")?;
    output.flush()?;
    let mut line = String::new();
    if input.read_line(&mut line)? == 0 {
        return Ok(None);
    }
    Ok(Some(line.trim_end_matches(['\r', '\n']).to_owned()))
}

fn path(value: &str) -> PathBuf {
    // Accept quoted paths pasted from a shell as well as native separators and spaces.
    let value = value.trim();
    let value = value
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .or_else(|| value.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')))
        .unwrap_or(value);
    PathBuf::from(value)
}

pub fn run() -> Result<u8> {
    run_with(&mut io::stdin().lock(), &mut io::stdout())
}

pub(crate) fn run_with(input: &mut impl BufRead, output: &mut impl Write) -> Result<u8> {
    writeln!(
        output,
        "1. Clean photo metadata\n2. Inspect file or folder metadata\n3. Add author, title or other tags\n0. Exit"
    )?;
    let Some(action) = prompt(input, output, "Action [0]: ")? else {
        return Ok(0);
    };
    if action.trim().is_empty() || action.trim() == "0" {
        return Ok(0);
    }
    if !matches!(action.trim(), "1" | "2" | "3") {
        writeln!(output, "Invalid action; cancelled.")?;
        return Ok(2);
    }
    let Some(source) = prompt(input, output, "File or folder path: ")? else {
        return Ok(0);
    };
    let source = path(&source);
    let source = match dunce::canonicalize(&source) {
        Ok(source) => source,
        Err(error) => {
            writeln!(output, "Invalid input path {}: {error}", source.display())?;
            return Ok(2);
        }
    };
    let workers = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    if action.trim() == "2" {
        return inspect::run(&inspect::Options {
            path: source,
            out: None,
            workers,
            json_output: false,
            verbose: false,
            quiet: false,
        });
    }
    let default = crate::batch::absolute(std::path::Path::new("result"))?;
    let Some(out) = prompt(
        input,
        output,
        &format!("Output directory [{}]: ", default.display()),
    )?
    else {
        return Ok(0);
    };
    let out = if out.trim().is_empty() {
        default
    } else {
        path(&out)
    };
    let is_tag = action.trim() == "3";
    let mut tag_options = tag::Options {
        path: source.clone(),
        out: Some(out.clone()),
        workers,
        tags: Vec::new(),
        tags_file: None,
        profile: None,
        verbose: false,
        quiet: false,
        dry_run: false,
    };
    let tags = if is_tag {
        let config = PathBuf::from("tags.toml");
        if config.is_file() {
            let data = tag::read_tags_file(&config).map_err(io::Error::other)?;
            let mut profiles = vec![None];
            writeln!(output, "0. Enter a tag manually\n1. tags.toml base [tags]")?;
            if let Some(table) = data.get("profiles").and_then(toml::Value::as_table) {
                for name in table.keys() {
                    profiles.push(Some(name.clone()));
                    writeln!(output, "{}. Profile {name}", profiles.len())?;
                }
            }
            let Some(choice) = prompt(input, output, "Tag source [1]: ")? else {
                return Ok(0);
            };
            let choice = if choice.trim().is_empty() {
                1
            } else {
                choice.trim().parse::<usize>().unwrap_or(usize::MAX)
            };
            if choice > 0 {
                let Some(profile) = profiles.get(choice - 1) else {
                    writeln!(output, "Invalid profile; cancelled.")?;
                    return Ok(2);
                };
                tag_options.tags_file = Some(config);
                tag_options.profile = profile.clone();
            }
        }
        if tag_options.tags_file.is_none() {
            let Some(value) = prompt(input, output, "Tag (KEY=VALUE): ")? else {
                return Ok(0);
            };
            tag_options.tags.push(value);
        }
        match tag::resolve_tags(&tag_options) {
            Ok(tags) => Some(tags),
            Err(error) => {
                writeln!(output, "tag input error: {error}")?;
                return Ok(2);
            }
        }
    } else {
        None
    };
    let plan = Plan::new(&source, Some(&out), is_tag)?;
    plan.render(if is_tag { "tag" } else { "clean" }, tags.as_ref());
    if plan.replacements > 0 {
        writeln!(
            output,
            "Warning: {} existing files will be replaced.",
            plan.replacements
        )?;
    }
    let report = plan.out.join("pixscrub_report.json");
    if report.exists() {
        writeln!(
            output,
            "Existing report will be replaced: {}",
            report.display()
        )?;
    }
    let Some(confirm) = prompt(input, output, "Start writing? [y/N]: ")? else {
        return Ok(0);
    };
    if !matches!(confirm.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
        writeln!(output, "Cancelled; no files written.")?;
        return Ok(0);
    }
    if is_tag {
        tag::run(&tag_options)
    } else {
        clean::run(&clean::Options {
            path: source,
            out: Some(out),
            workers,
            verbose: false,
            quiet: false,
            dry_run: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cancel_and_eof_preserve_files() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("фото с пробелом.jpg");
        let out = root.path().join("out");
        std::fs::write(&source, b"original").unwrap();
        std::fs::create_dir(&out).unwrap();
        std::fs::write(out.join(source.file_name().unwrap()), b"old copy").unwrap();
        for answer in ["n\n", "\n", ""] {
            let text = format!("1\n{}\n{}\n{answer}", source.display(), out.display());
            let mut output = Vec::new();
            assert_eq!(
                run_with(&mut io::Cursor::new(text), &mut output).unwrap(),
                0
            );
            assert_eq!(std::fs::read(&source).unwrap(), b"original");
            assert_eq!(
                std::fs::read(out.join(source.file_name().unwrap())).unwrap(),
                b"old copy"
            );
            assert!(!out.join("pixscrub_report.json").exists());
            assert!(
                String::from_utf8(output)
                    .unwrap()
                    .contains("1 existing files")
            );
        }
    }
}
