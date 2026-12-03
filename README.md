# pixscrub

A Rust CLI for removing image metadata, tagging images and PDF documents, and
inspecting metadata through ExifTool. The CLI and its interactive menu run
without Python or uv. Native builds target macOS Apple Silicon, Ubuntu x86_64
and Windows x64.

## Project website

The [pixscrub website](https://mrkazzila.github.io/pixscrub/) covers metadata
privacy, the processing workflow, performance evidence, safety limits and
installation/usage on each target OS. It becomes available after the first
successful Pages deployment. Website source is in `site/`; see the
[GitHub Pages setup guide](docs/GITHUB_PAGES.md) for publication and search
indexing steps.

pixscrub was created with OpenAI Codex assistance and manual human validation.
This development disclosure does not imply an independent security audit or
replace the platform-specific verification evidence linked below.

## Installation

ExifTool is installed separately; it is not bundled with pixscrub. Reading and
writing metadata require it. `pixscrub init` works without ExifTool, Python or
network access.

- macOS: `brew install exiftool`
- Ubuntu: `sudo apt-get install libimage-exiftool-perl`
- Windows: download the Windows x64 package from [exiftool.org](https://exiftool.org/),
  extract it to `%LOCALAPPDATA%\ExifTool`, rename `exiftool(-k).exe` to
  `exiftool.exe`, and keep `exiftool_files` beside it. Add the directory containing
  `exiftool.exe` to your user PATH.

### Build from source

Install Rust and Cargo through [rustup](https://rustup.rs/). On Windows, install
MSVC Build Tools with the C++ components. From the repository root:

```bash
# macOS / Ubuntu
cargo install --locked --path . --root "$HOME/.local"
```

```powershell
# Windows PowerShell
cargo install --locked --path . --root "$env:LOCALAPPDATA\pixscrub"
```

Add the resulting `bin` directory to your user PATH as shown below. The standard
Cargo installation, `cargo install --locked --path .`, is also supported.

### Prebuilt native archives

After a successful [Native release archives workflow](https://github.com/mrKazzila/pixscrub/actions/workflows/release-builds.yml),
download the matching artifact from **Artifacts**. The outer GitHub ZIP contains
the application archive and its SHA256 checksum. Artifacts become available only
after a successful workflow run. Publishing a GitHub Release is a separate action.

| Platform | Application archive | Executable |
| --- | --- | --- |
| macOS Apple Silicon | `pixscrub-macos-aarch64-aarch64-apple-darwin.tar.gz` | `pixscrub` |
| Ubuntu 24.04 x86_64 | `pixscrub-ubuntu-24.04-x86_64-x86_64-unknown-linux-gnu.tar.gz` | `pixscrub` |
| Windows x64 | `pixscrub-windows-x86_64-x86_64-pc-windows-msvc.zip` | `pixscrub.exe` |

Ubuntu builds use **Ubuntu 24.04 (GNU/glibc)**; older Ubuntu versions and other
distributions have not been verified. macOS CI uses macOS 15 ARM64. Windows CI
uses **Windows Server 2022 x64**; Windows 10/11 compatibility requires separate
verification. Actual build OS and compiler details are recorded in `BUILD.txt`.

**macOS (zsh):**

```bash
tar -xzf pixscrub-macos-aarch64-aarch64-apple-darwin.tar.gz
mkdir -p "$HOME/.local/bin"
cp pixscrub "$HOME/.local/bin/pixscrub"
chmod +x "$HOME/.local/bin/pixscrub"
echo 'export PATH="$HOME/.local/bin:$PATH"' >> "$HOME/.zshrc"
export PATH="$HOME/.local/bin:$PATH"
exiftool -ver
pixscrub --help
```

**Ubuntu (bash):**

```bash
tar -xzf pixscrub-ubuntu-24.04-x86_64-x86_64-unknown-linux-gnu.tar.gz
mkdir -p "$HOME/.local/bin"
cp pixscrub "$HOME/.local/bin/pixscrub"
chmod +x "$HOME/.local/bin/pixscrub"
echo 'export PATH="$HOME/.local/bin:$PATH"' >> "$HOME/.bashrc"
export PATH="$HOME/.local/bin:$PATH"
exiftool -ver
pixscrub --help
```

**Windows (PowerShell):**

```powershell
$bin = "$env:LOCALAPPDATA\pixscrub\bin"
New-Item -ItemType Directory -Force $bin | Out-Null
Expand-Archive .\pixscrub-windows-x86_64-x86_64-pc-windows-msvc.zip .\pixscrub-unpacked
Copy-Item .\pixscrub-unpacked\pixscrub.exe "$bin\pixscrub.exe"
$folders = @($bin, "$env:LOCALAPPDATA\ExifTool")
$userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
$newPath = (($userPath -split ';') + $folders | Where-Object { $_ } | Select-Object -Unique) -join ';'
[Environment]::SetEnvironmentVariable('Path', $newPath, 'User')
$env:Path = ($folders -join ';') + ';' + $env:Path
exiftool -ver
pixscrub --help
```

For Cargo installation, skip extraction and copying; configure PATH and run the
two checks. The saved PATH applies to new terminals; `export` / `$env:Path` also
updates the current process. If an older Python CLI is installed, check executable
selection with `command -v pixscrub` or `Get-Command pixscrub`.

## Create a tag template

Run from the folder containing your image or document:

```text
pixscrub init
pixscrub init "youtube.toml"
pixscrub init "my tags.toml"
pixscrub init --type png "png-tags.toml"
pixscrub init --type pdf "document-tags.toml"
pixscrub init --type jpeg "photo-tags.toml"
pixscrub init --all "all-tags.toml"
```

The template is embedded in the executable and creates a new UTF-8 TOML file
(default: `./tags.toml`). Existing files are preserved, including when two
processes try to create the same file concurrently.

`--type` accepts `jpeg` (alias `jpg`), `png`, `webp`, `heic` or `pdf`, ignoring
case. Each template includes common XMP fields plus EXIF/IPTC for JPEG, PNG text
fields for PNG, EXIF for WebP/HEIC, or PDF document fields. Example commands use
the selected extension. `--all` combines the sets without duplicate keys; choose
fields for the actual target format. These are typical tags, not the entire
ExifTool catalog. `--type` and `--all` are mutually exclusive. Without either
option, the template contains five common XMP fields.

Open the file, fill in and uncomment at least one field under `[tags]`, then run
the commands in its header from the same folder:

```text
pixscrub tag "photo.jpg" --tags-file "my tags.toml" --out "result" --dry-run
pixscrub tag "photo.jpg" --tags-file "my tags.toml" --out "result"
```

Replace `photo.jpg` with your file name. `--out` selects the directory for the
finished copy. For `--profile social`, uncomment `[profiles.social.tags]` and its
title field. A profile overrides matching base fields and inherits the others;
overridden lists are replaced in full.

## Commands

Supported extensions are case-insensitive:

| Command | Formats |
| --- | --- |
| `clean` | PNG, JPEG/JPG, WebP, HEIC |
| `tag`, `inspect` | PNG, JPEG/JPG, WebP, HEIC, PDF |

### Remove metadata

```bash
pixscrub clean ./photos
pixscrub clean ./photo.jpg --out ./cleaned --workers 8
pixscrub clean ./photos --out ./export --dry-run
```

`clean` removes metadata while preserving ICC/color-space tags through
`-all= -TagsFromFile @ -ColorSpaceTags -o TMP -q -q SRC`. PDF files are reported
as `skipped/unsupported_extension` without a per-file ExifTool call.

Options: `PATH`, `--out`, `--workers`, `--verbose`, `--quiet`, `--dry-run`, and
the global `--timeout`. Default output is `./result`. A file keeps its name;
a directory keeps its relative structure. Originals remain unchanged.

### Add or overwrite tags

```bash
pixscrub tag ./photos --tag XMP:Title="My title" --tag IPTC:Keywords="travel"
pixscrub tag ./photo.jpg --tags-file ./tags.toml --profile work
pixscrub tag ./document.pdf --tag XMP:Title="Project brief" --tag PDF:Author="LiNk"
pixscrub tag ./photos --tags-file ./tags.toml --profile work --dry-run
```

Example `tags.toml`:

```toml
[tags]
"XMP:Creator" = "LiNk"
"XMP:Title" = "My title"
"XMP:Subject" = ["one", "two", "three"]

[profiles.work.tags]
"XMP:Creator" = "LiNk (work)"

[profiles.social.tags]
"XMP:Title" = "Social title"
"XMP:Subject" = ["social", "promo"]
```

Options: `PATH`, `--out`, `--workers`, repeatable `--tag KEY=VALUE`,
`--tags-file`, `--profile`, `--verbose`, `--quiet`, `--dry-run`, and `--timeout`.
Precedence is `[tags]` → `[profiles.<name>.tags]` → `--tag`. The last repeated CLI
key wins. TOML lists become repeated ExifTool assignments; numbers become strings
and booleans become `True` / `False`.

Tag keys must be `Comment` or an allowed `GROUP:NAME`, such as `XMP:Title`.
File pseudo-tags, paths, options, wildcards and read/write operators are rejected.
NUL is rejected in values on every platform; Windows also rejects CR/LF before
writing, including for lists and dry-runs. See [tag examples](tags.md).

### Inspect metadata

```bash
pixscrub inspect ./photo.jpg
pixscrub inspect ./document.pdf
pixscrub inspect ./photos --json --workers 4
pixscrub inspect ./photos --out ./reports
```

`inspect` reads through `exiftool -j -G1 -a -s` without modifying files.
With `--json`, stdout contains only the path-sorted JSON array; progress, report
messages and the summary go to stderr. `--quiet` retains the summary.
Records contain `path`, `status`, `metadata`, `error`, and `reason` for skips.

For a single file, a report is saved only with `--out`. Directory input defaults
to `./result/pixscrub_inspect.json`; explicit `--out DIR` selects
`DIR/pixscrub_inspect.json`. Options also include `--workers`, `--verbose`,
`--quiet`, and the global `--timeout`.

### Planning, safety and reports

`clean` and `tag` share their file selection, destination planning and write
logic. `--dry-run` resolves tags and prints up to eight source/destination pairs,
up to eight skips/errors of each kind, replacement counts and known destination
errors. Remaining entries are included in totals. It works without ExifTool and
creates no directories, temporary files, copies or reports. Metadata and write
errors may become known only during processing; the plan reflects the current
filesystem state, and write-time safety checks run again.

The top-level input symlink is resolved. Symlinks found inside a directory are
skipped. Scanning is recursive. A strictly nested output subtree is excluded,
so repeated processing does not create `result/result/`. An explicitly selected
input named `result` remains an ordinary input.

The entire output plan is rejected if any destination or report aliases a
source, if destinations collide, or if directory symlinks escape the output.
This includes hard links, equivalent paths and aliases of not-yet-created
files. Unsafe plans write nothing. Each successful ExifTool operation publishes
its adjacent temporary file by replacing the destination. A processing or
replacement error preserves an existing destination and removes the temporary
file; other files continue. These guarantees concern runtime errors, not
power-loss durability.

`pixscrub_report.json` is replaced atomically. It includes `settings`, `stats`
and `items` with `ok/skipped/error` statuses; `tag` also includes `applied_tags`.
After processing, the CLI reports written copies, skips and reasons, errors,
and absolute output/report paths after successful publication. The first eight
errors are shown; the rest are in the report. `--quiet` retains this summary;
`--verbose` and `--quiet` conflict. TTY progress updates one line; redirected
progress uses ordinary lines.

All three processing commands default to `std::thread::available_parallelism()`,
falling back to one worker. This is the parallelism available to the process,
not necessarily every CPU on the machine. Worker count is capped by supported
file count. `--workers` must be greater than zero.

Exit codes: `0` for success including skips; `1` for processing/ExifTool errors;
`2` for invalid arguments, missing input, invalid tags/TOML or unknown profiles;
`130` for cancellation. Real writes check ExifTool once before scanning; `tag`
checks it before parsing tags. Help, init and dry-runs do not require ExifTool.

### Timeouts and cancellation

ExifTool version checks have a fixed **5-second** deadline. Per-file processing
has a default **120-second** deadline covering stdin transfer and stdout/stderr
collection. Override it with a positive integer, for example:

```bash
pixscrub clean ./photos --out ./cleaned --timeout 600
```

`--timeout SECONDS` is global and may appear before or after the subcommand.
It does not change the version-check deadline; the menu uses the same file limit.
A version-check timeout exits with code 1 before processing. A file timeout kills
the process, removes its temporary file, preserves the old destination and records
`TimeoutError` with the deadline. The remaining batch continues and exits with 1.

The first Ctrl+C stops scheduling, terminates active ExifTool processes, joins
workers and I/O threads, and exits with **130** with a stderr summary. Published
copies remain; unfinished copies do not replace existing destinations. Only
current-operation temporary files are removed. A cancelled batch publishes no
report and explicitly notes a previous report if one remains. Cancelled
`inspect --json` publishes nothing to stdout. Unix uses process groups; Windows
uses Job Objects and retains the UTF-8 stdin argument protocol.

### Interactive menu

```bash
pixscrub
```

When stdin and stdout are terminals, this opens the built-in English menu:
clean / inspect / tag / exit. Enter a complete path; spaces, Unicode, native
separators and surrounding quotes are supported. Accept `result` in the current
folder or provide another output directory. For tagging, select base tags or a
profile from the current folder's `tags.toml`, or enter `KEY=VALUE` manually.

Before writing, the menu shows the plan and highlights replacements of copies
and reports. Only `y` / `yes` confirms; Enter, refusal or EOF cancels without
writing. Inspect runs immediately. With redirected stdin or stdout, running
without arguments prints help and exits. Direct commands do not prompt.

## Development

The Cargo project lives at the repository root: `src/`, `tests/`, `Cargo.toml`
and `Cargo.lock`. ExifTool is the external runtime dependency.

```bash
cargo build --locked
cargo run --locked -- --help
cargo run -- inspect ./photo.jpg
cargo run -- tag ./document.pdf --tag 'PDF:Author=LiNk'
cargo run -- clean ./photos --out ./result --workers 4
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
just scripts-check
```

Available just recipes:

```bash
just group
just fmt
just lint
just type
just test
just scripts-check
just doc
just clean-result
just run-clean ./photos
just run-tag ./photo.jpg --tags-file ./tags.toml
just run-inspect ./photo.jpg
just run-interactive
just run-clean-fzf
```

By default, recipes run `cargo run --quiet --locked --`. To use an installed
binary: `just pixscrub=pixscrub run-inspect ./photo.jpg`. The justfile uses zsh.

The fzf helpers require `fzf` (`brew install fzf` on macOS).
`just run-interactive` chooses clean/tag and one matching file in `./input/`;
clean lists images, tag also lists PDFs. Tagging requires `./tags.toml` and offers
`default` when `[tags]` exists plus any `[profiles.<name>.tags]` profiles.
`just run-clean-fzf` lists supported images in the current folder without
recursion and supports multiple selection. Its original implementation is
preserved; the CLI itself accepts one input path per invocation.

Python 3.13 is used only for standard-library development helpers:

- `scripts/release.py` packages a native release and checks the extracted binary
  by name through PATH from a temporary working folder with real ExifTool.
- `scripts/ci_verify.py` runs Cargo tests, checks mandatory scenarios, builds the
  release and calls `release.py`, retaining CI evidence.

Some Unix tests generate ExifTool stubs using `#!/usr/bin/python3`; those tests
need `/usr/bin/python3` on macOS/Linux. The shared generated JPEG fixture is
`tests/fixtures/clean.jpg`. Unicode fixture names and values intentionally remain
in tests. `tags.md` documents tag examples; use `init` to create `tags.toml`.

CI runs on native macOS, Ubuntu and Windows runners for Rust/build changes,
pull requests and manual dispatch. It runs tests, builds the release, packages
it, and verifies the extracted binary through PATH from another folder. The
real-tool smoke test writes/reads Title, cleans it, replaces existing copies
and preserves them on failure, using spaces and Unicode paths. Successful
archives and SHA256 files are retained for 30 days.

```bash
cargo build --locked --release --target aarch64-apple-darwin
python3 scripts/release.py --target aarch64-apple-darwin
```

On Windows use `python` and `x86_64-pc-windows-msvc`; on Ubuntu use
`x86_64-unknown-linux-gnu`. See the [CLI reference](docs/CLI.md),
[project state and known limitations](docs/PROJECT_STATE.md),
[release evidence](docs/RELEASE_BUILDS.md) and
[historical clean verification](docs/RUST_CLEAN_VERIFICATION.md).

## Import provenance

The Rust implementation, tests, fixture and development tooling were imported
from `my-pixscrub` at `9e08cef`. This repository retains its own initial commit
and independent Git history. Documentation, init messages and embedded templates
are in English. Historical verification records describe source-project runs;
they do not certify this import. Tests, lint, formatting and builds were not run
as part of the import. The source records an unresolved Ctrl+C lifecycle-test
failure; see [project state](docs/PROJECT_STATE.md).
