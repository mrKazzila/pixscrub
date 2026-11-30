use std::fs::OpenOptions;
use std::io::{ErrorKind, Write};
use std::path::Path;

const TEMPLATE: &str = include_str!("tags-template.toml");
const EXIF: &str = include_str!("templates/exif.toml");
const IPTC: &str = include_str!("templates/iptc.toml");
const PNG: &str = include_str!("templates/png.toml");
const PDF: &str = include_str!("templates/pdf.toml");

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum FileType {
    #[value(alias = "jpg")]
    Jpeg,
    Png,
    Webp,
    Heic,
    Pdf,
}

fn template(path: &Path, file_type: Option<FileType>, all: bool) -> (String, &'static str) {
    let example_file = match file_type {
        Some(FileType::Png) => "photo.png",
        Some(FileType::Webp) => "photo.webp",
        Some(FileType::Heic) => "photo.heic",
        Some(FileType::Pdf) => "document.pdf",
        _ => "photo.jpg",
    };
    let blocks: &[&str] = if all {
        &[EXIF, IPTC, PNG, PDF]
    } else {
        match file_type {
            Some(FileType::Jpeg) => &[EXIF, IPTC],
            Some(FileType::Png) => &[PNG],
            Some(FileType::Webp | FileType::Heic) => &[EXIF],
            Some(FileType::Pdf) => &[PDF],
            None => &[],
        }
    };
    let mut format_tags = String::new();
    if all {
        format_tags.push_str(
            "# All formats: choose fields for the target file format.\n\
             # PNG/PDF/IPTC fields are not supported by every format.\n\n",
        );
    }
    for block in blocks {
        format_tags.push_str(block);
        format_tags.push('\n');
    }
    let template = TEMPLATE
        .replace("{{format_tags}}", &format_tags)
        .replace("{{example_file}}", example_file)
        .replace("{{tags_file}}", &path.to_string_lossy());
    (template, example_file)
}

pub fn run(path: &Path, file_type: Option<FileType>, all: bool) -> Result<(), String> {
    let (template, example_file) = template(path, file_type, all);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| {
            if error.kind() == ErrorKind::AlreadyExists {
                format!(
                    "File {} already exists. Choose another name: pixscrub init \"new-tags.toml\"",
                    path.display()
                )
            } else {
                format!("Cannot create {}: {error}", path.display())
            }
        })?;
    file.write_all(template.as_bytes())
        .map_err(|error| format!("Cannot write {}: {error}", path.display()))?;
    println!("Created file: {}", path.display());
    println!(
        "Open it, fill in and uncomment the fields you need. Preview from the folder containing your file:\npixscrub tag \"{example_file}\" --tags-file \"{}\" --out \"result\" --dry-run",
        path.display()
    );
    Ok(())
}
