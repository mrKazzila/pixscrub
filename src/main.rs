use clap::{CommandFactory, Parser, Subcommand};
use std::io::IsTerminal;
use std::path::PathBuf;

mod batch;
mod clean;
mod common;
mod init;
mod inspect;
mod menu;
mod process;
mod tag;

#[derive(Parser)]
#[command(
    name = "pixscrub",
    version,
    about = "Scrub image metadata and tag image/PDF files using ExifTool",
    after_help = "Examples:\n  pixscrub init\n  pixscrub clean ./photos --out ./export --dry-run\n  pixscrub tag ./photo.jpg --tag XMP:Title=Holiday\n  pixscrub inspect ./photo.jpg"
)]
struct Cli {
    /// ExifTool timeout per file in seconds (version check: 5 seconds)
    #[arg(long, global = true, default_value = "120", value_parser = positive_timeout)]
    timeout: u64,
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Create an editable tags template without ExifTool (never overwrite).
    Init {
        /// New TOML file path
        #[arg(default_value = "tags.toml")]
        path: PathBuf,
        /// File format for typical tags (jpg is an alias for jpeg)
        #[arg(long = "type", value_enum, ignore_case = true, conflicts_with = "all")]
        file_type: Option<init::FileType>,
        /// Include typical tags for all supported formats
        #[arg(long)]
        all: bool,
    },
    /// Remove metadata while preserving ICC/color-space tags.
    Clean {
        /// Input file or directory
        path: PathBuf,
        /// Output directory (default: ./result)
        #[arg(long)]
        out: Option<PathBuf>,
        /// Parallel worker count (default: logical CPU count)
        #[arg(long, value_parser = positive_workers)]
        workers: Option<usize>,
        #[arg(long, conflicts_with = "quiet")]
        verbose: bool,
        #[arg(long)]
        quiet: bool,
        /// Preview the plan without writing files or reports
        #[arg(long)]
        dry_run: bool,
    },
    /// Apply/overwrite metadata tags for supported image/PDF files through ExifTool.
    Tag {
        /// Input file or directory
        path: PathBuf,
        /// Output directory (default: ./result)
        #[arg(long)]
        out: Option<PathBuf>,
        /// Parallel worker count (default: logical CPU count)
        #[arg(long, value_parser = positive_workers)]
        workers: Option<usize>,
        /// Tag assignment KEY=VALUE (repeatable)
        #[arg(long = "tag")]
        tags: Vec<String>,
        /// TOML file with tags/profiles
        #[arg(long)]
        tags_file: Option<PathBuf>,
        /// Profile name from tags file
        #[arg(long)]
        profile: Option<String>,
        #[arg(long, conflicts_with = "quiet")]
        verbose: bool,
        #[arg(long)]
        quiet: bool,
        /// Preview the plan without writing files or reports
        #[arg(long)]
        dry_run: bool,
    },
    /// Inspect supported image/PDF files without modifying them.
    Inspect {
        /// Input file or directory
        path: PathBuf,
        /// Print raw JSON to stdout; send diagnostics to stderr
        #[arg(long = "json")]
        json_output: bool,
        /// Output directory for pixscrub_inspect.json (directories default to ./result)
        #[arg(long)]
        out: Option<PathBuf>,
        /// Parallel worker count (default: logical CPU count)
        #[arg(long, value_parser = positive_workers)]
        workers: Option<usize>,
        #[arg(long, conflicts_with = "quiet")]
        verbose: bool,
        #[arg(long)]
        quiet: bool,
    },
}

fn positive_workers(value: &str) -> Result<usize, String> {
    value
        .parse::<usize>()
        .ok()
        .filter(|count| *count > 0)
        .ok_or_else(|| "workers must be an integer greater than zero".to_owned())
}

fn positive_timeout(value: &str) -> Result<u64, String> {
    value
        .parse::<u64>()
        .ok()
        .filter(|seconds| *seconds > 0)
        .ok_or_else(|| "timeout must be an integer greater than zero".to_owned())
}

fn main() -> std::process::ExitCode {
    let cli = Cli::parse();
    if let Err(error) = process::initialize(cli.timeout) {
        eprintln!("Cannot install Ctrl+C handler: {error}");
        return 1.into();
    }
    let code = run(cli);
    if process::cancelled() {
        process::cancellation_summary();
        return 130.into();
    }
    code
}

fn run(cli: Cli) -> std::process::ExitCode {
    let command = match cli.command {
        Some(command) => command,
        None if std::io::stdin().is_terminal() && std::io::stdout().is_terminal() => {
            return match menu::run() {
                Ok(code) => code.into(),
                Err(error) => {
                    eprintln!("{error}");
                    1.into()
                }
            };
        }
        None => {
            let _ = Cli::command().print_help();
            println!();
            return 0.into();
        }
    };
    execute(command)
}

fn execute(command: Commands) -> std::process::ExitCode {
    if let Commands::Init {
        path,
        file_type,
        all,
    } = &command
    {
        return match init::run(path, *file_type, *all) {
            Ok(()) => 0.into(),
            Err(error) => {
                eprintln!("{error}");
                1.into()
            }
        };
    }
    let path = match &command {
        Commands::Init { .. } => unreachable!(),
        Commands::Inspect { path, .. }
        | Commands::Tag { path, .. }
        | Commands::Clean { path, .. } => path,
    };
    // Typer's exists=True, resolve_path=True resolves the top-level symlink too.
    let path = match dunce::canonicalize(path) {
        Ok(path) => path,
        Err(error) => {
            eprintln!("Invalid input path {}: {error}", path.display());
            return 2.into();
        }
    };
    let default_workers = || std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let result = match command {
        Commands::Init { .. } => unreachable!(),
        Commands::Clean {
            out,
            workers,
            verbose,
            quiet,
            dry_run,
            ..
        } => clean::run(&clean::Options {
            path,
            out,
            workers: workers.unwrap_or_else(default_workers),
            verbose,
            quiet,
            dry_run,
        }),
        Commands::Inspect {
            out,
            workers,
            json_output,
            verbose,
            quiet,
            ..
        } => inspect::run(&inspect::Options {
            path,
            out,
            workers: workers.unwrap_or_else(default_workers),
            json_output,
            verbose,
            quiet,
        }),
        Commands::Tag {
            out,
            workers,
            tags,
            tags_file,
            profile,
            verbose,
            quiet,
            dry_run,
            ..
        } => tag::run(&tag::Options {
            path,
            out,
            workers: workers.unwrap_or_else(default_workers),
            tags,
            tags_file,
            profile,
            verbose,
            quiet,
            dry_run,
        }),
    };
    match result {
        Ok(code) => code.into(),
        Err(error) => {
            eprintln!("{error}");
            1.into()
        }
    }
}
