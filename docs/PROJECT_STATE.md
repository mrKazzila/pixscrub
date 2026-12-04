# Project state

## Known limitation

A recorded `just test` run failed in `tests/lifecycle.rs`:
`ctrl_c_stops_active_workers_and_keeps_old_report_and_foreign_temp` reported
`children/temporary files did not appear`. This recorded failure remains unresolved.

## Current architecture and behavior

Rust is the sole CLI implementation. `Cargo.toml` and `Cargo.lock` live at the
root; modules are in `src/`, integration tests in `tests/`, shared JPEG fixture
in `tests/fixtures/clean.jpg`. Build output `/target/` is ignored. Installation:
`cargo install --locked --path .`. Installed metadata commands/menu require
ExifTool, without Python/uv. Help, init and dry-runs work without ExifTool.

| Module | Responsibility |
| --- | --- |
| `src/main.rs` | Clap commands, argument validation, dispatch and exit codes |
| `src/menu.rs` | Terminal menu, paths, tag/profile selection and confirmation |
| `src/common.rs` | ExifTool checks, scanning, paths, transport, atomic JSON/image writes |
| `src/process.rs` | Process lifetime, I/O, deadlines, cancellation and publication synchronization |
| `src/batch.rs` | Shared clean/tag plan, output safety, progress and summary |
| `src/clean.rs` | Metadata removal preserving color-space tags |
| `src/tag.rs` | CLI/TOML/profile resolution, validated assignments and tagging |
| `src/inspect.rs` | Metadata reading, sorted JSON records and human output |
| `src/init.rs`, `src/templates/` | Embedded editable templates and format selection |
| `scripts/release.py` | Native packaging and extracted-binary PATH smoke check |
| `scripts/ci_verify.py` | Cargo suite, mandatory-test evidence, release and smoke logs |

Extensions are case-insensitive. Clean accepts PNG/JPEG/JPG/WebP/HEIC; tag and
inspect also accept PDF. Clean skips PDF as `unsupported_extension`. The input
symlink itself is resolved; nested symlinks, including broken/directory links,
are skipped. Scanning is recursive and records are sorted by path. The actual
strictly nested output is excluded before file collection, including dry-runs
and output that does not yet exist. Same-named folders in other branches and
explicit input `./result` with a sibling output are ordinary inputs.

Real processing checks ExifTool once before scanning or output creation; tag
checks it before resolving tags. Missing-tool guidance is platform-specific;
permission denied, nonzero status and empty version are distinct failures.
Diagnostics go to stderr, with no stdout on check failure, including JSON mode.
A short stderr reason is reduced to one line and at most 300 characters.
Users are asked to confirm `exiftool -ver` produces a version before retrying.

Clean/tag preserve file names or relative input structure in `cwd/result` or
explicit `--out`. Worker count defaults to available process parallelism,
fallback one, capped by supported-file count. Positive `--workers` overrides it.
Clean uses separate ExifTool arguments
`-all= -TagsFromFile @ -ColorSpaceTags -o TMP -q -q SRC`.
Tag merges `[tags]` → selected `[profiles.<name>.tags]` → CLI, with the last CLI
assignment winning. Arrays remain lists in `applied_tags` and become repeated
assignments; numbers become strings and booleans become `True`/`False`.
An empty resolved tag set, invalid TOML/tag or unknown profile yields code 2.

The entire batch plan is checked before workers: no destination/report may
alias any source or another destination. Canonical existing prefixes detect
aliases of missing paths through directory symlinks; intermediate links cannot
escape canonical output. Missing names are compared conservatively without
case sensitivity on macOS/Windows. An unsafe plan returns
`Unsafe output plan`, code 1, and writes no copies, directories or report.
Dry-run has the same safety checks, and writers recheck before publication.

ExifTool writes an adjacent unique temporary path with the source extension.
`TempPath::persist` replaces a destination only after success; errors preserve
the old destination and remove the owned temporary file. JSON publication uses
`NamedTempFile::persist`. This protects against runtime errors; fsync and
power-loss durability were not added. Unrelated per-file errors do not stop
the remaining batch. No production operation uses a shell.

Tag keys must be `Comment` or `GROUP:NAME`. Allowed groups include XMP and XMP
namespaces, IPTC, PDF, EXIF, IFD0/IFD1, ExifIFD, GPS, InteropIFD, PNG,
ICC_Profile and Photoshop. NAME starts with an ASCII letter and contains only
ASCII letters, digits, `_`, `-`. File pseudo-tags, paths, options, wildcards
and read/write operators are rejected with the offending key and `XMP:Title`
example. NUL is rejected on all platforms; Windows also rejects CR/LF in CLI,
base/profile values and lists, including dry-runs. Unix retains multiline argv.

Windows uses `exiftool.exe -charset filename=UTF8 -@ -` with ordinary UTF-8
stdin records. Spaces, tabs, backslashes, quotes, `$`, `@` and `=` remain
literal; `#[CSTR]` was removed after ExifTool 13.55 altered `$`/`@` during
decoding. `dunce::canonicalize` resolves the input and normalizes equivalent
Windows verbatim paths; `same-file` detects identity/hard links on both systems.

Clean/tag reports contain
`tool/version/command/started_at/finished_at/input/output_dir/settings/stats/items`;
tag also includes `applied_tags`. Error/skipped items have `dst=null`.
Stats include total/ok/skipped/errors. Inspect reads `-j -G1 -a -s` and emits
an array with path/status/metadata/error and skip reason. `--json` stdout is
only that array; progress, verbose messages, report notification and summary
use stderr. A file saves inspect JSON only with explicit output; directory
input defaults to `./result/pixscrub_inspect.json`. The generic JSON writer
serializes borrowed `&records`, avoiding an intermediate complete Value copy.
Paths must be representable in UTF-8 before batch processing; filesystem
operations retain Path/PathBuf. Invalid paths fail with code 1 instead of panic
or lossy JSON names.

Exit codes: 0 success including skips, 1 processing/ExifTool failure, 2 argument
or tag-configuration error, 130 cancellation. Quiet retains summaries;
verbose/quiet conflict. Clean/tag show written copies, skip reasons, errors
and absolute output/report paths after successful publication, with the first
eight errors and the rest in JSON. TTY progress updates one line; redirected
output contains ordinary lines. Directory-read errors are surfaced.

Dry-run resolves the same paths/tags as a write and prints up to eight pairs
and eight entries per skip/error kind, plus totals/new/replacement counts.
It invokes no ExifTool and creates no directories, temporary files, copies or
reports. Later metadata/write failures cannot all be predicted.
The no-argument menu runs only with terminal stdin and stdout; otherwise help
is printed with code 0. Menu clean/tag show a plan and require `y/yes`; refusal,
Enter or EOF writes nothing. It accepts complete quoted/Unicode paths,
default/custom output, cwd tags.toml profiles or manual tags. Inspect runs
immediately. Direct commands do not prompt.

All ExifTool calls use the process controller. Version deadline is five
seconds; file deadline defaults to 120 seconds, overridden by global positive
`--timeout SECONDS`. Parallel stdin/stdout/stderr I/O is included in deadlines.
The controller checks cancellation before/after spawn and polls process/I/O
completion every 10 ms. RAII teardown kills, waits and joins all I/O threads.
Unix uses process groups; Windows uses kill-on-close Job Objects assigned
while the process is suspended, before ResumeThread.

First Ctrl+C stops task assignment and active children, waits workers/I/O,
and exits 130 with stderr summary. Publication is synchronized with
cancellation. Completed copies stay; unfinished copies preserve previous
destinations. Only owned temporary files are removed. The old report is
preserved and explicitly identified; cancelled inspect JSON emits nothing.
A per-file timeout records `TimeoutError`, path and deadline, continues the
batch and exits 1. A version timeout exits before file processing.

## Embedded templates

`init [PATH]` embeds `src/tags-template.toml`, defaults to `./tags.toml`, and
uses `OpenOptions::create_new(true)` to preserve existing files even during
concurrent creation. Errors suggest another name. Header commands quote the
chosen file path and run from the image/document folder. Five commented XMP
fields are Title, Description, Creator, Subject (array) and Rights, with a
fully commented optional social profile and inheritance/list guidance.

`--type FORMAT` accepts JPEG/JPG, PNG, WebP, HEIC, PDF without case sensitivity:
XMP+EXIF+IPTC for JPEG, XMP+PNG text for PNG, XMP+EXIF for WebP/HEIC, XMP+PDF
fields for PDF. `--all` combines blocks without duplicate keys. These are
representative tags rather than the full catalog. Invalid/conflicting options
are rejected before creating files. Example extensions follow the format;
without either option the original five-field template is used.

`tests/init.rs` covers no external tools, UTF-8/TOML, spaces/Unicode names,
collisions/concurrency, format blocks/aliases/case/union, uncommenting all
fields, dry-run/profile resolution and JPEG real-tool readback.

## Development references and remaining uncertainties

Current sources of truth are Cargo.toml/Cargo.lock, justfile and README.md.
Use just group/fmt/lint/type/test/scripts-check/doc/clean-result, run-clean,
run-tag, run-inspect and the fzf helpers as documented in README. Python 3.13
is needed only for development helpers; Unix fake-tool tests may require
/usr/bin/python3. The CI-only `PIXSCRUB_REQUIRE_EXIFTOOL=1` makes missing
real ExifTool an error. Installed runtime depends on ExifTool on PATH.

The fzf interactive recipe searches input/ and offers clean/tag, one file,
base tags and profiles from tags.toml. Clean-fzf searches the current directory
without recursion and supports multiple selection; the preserved recipe passes
selected paths to a CLI accepting one PATH, so multiple-file selection remains
a limitation. These helpers require zsh/fzf.

ColorSpaceTags semantics across every format/version and per-format writable
tag support remain uncertain. Check real files with ExifTool, inspect JSON,
stderr and report items[].error before broad use. See [CLI.md](CLI.md) for
current subcommand help. The Ctrl+C lifecycle-test failure above remains
unresolved. Windows console Ctrl+C requires native verification.
