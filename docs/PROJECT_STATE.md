# Project state

## GitHub Pages preparation (2026-12-03)

Added a buildless English website in `site/` and a dedicated Pages deployment
workflow for relevant pushes to `main` or manual dispatch from `main`. Only
`site/` is published. Publication still requires enabling GitHub Actions as
the Pages source and a successful deployment; no live deployment is claimed.
See [the setup and maintenance guide](GITHUB_PAGES.md).

The site explains metadata disclosure, ExifTool-based cleaning, supported
formats, copies/reports, dry-runs, parallel workers, installation and usage
on macOS ARM64, Ubuntu 24.04 x86_64 and Windows x64. It explicitly distinguishes
configured targets from verified OS compatibility, does not invent benchmark
numbers, and preserves the known lifecycle-test limitation. It describes
runtime safety boundaries, sensitive report contents and reversible PDF edits.
An original SVG and a terminal command illustration are labeled as examples,
not fresh screenshots or executed evidence. Development provenance states
OpenAI Codex assistance with manual human validation.

Search-facing content includes semantic static HTML, canonical metadata,
SoftwareApplication JSON-LD, a sitemap and an optional `llms.txt` reference.
Discovery/rankings are not guaranteed. No CLI behavior, output layout, report
schema or tag handling changed. No tests, lint, formatting, builds, browser
checks, benchmarks, install commands or deployment were run for this work.

## Independent English import (2026-11-30)

This repository imports the tracked project files from `my-pixscrub` at
`9e08cef` while retaining its own initial commit, `e5ffea2`, and independent
Git history. No source-project commits are merged. The Rust implementation,
Cargo manifest/lockfile, integration tests, generated JPEG fixture, development
recipes, release scripts, CI workflow and documentation are retained.

Init diagnostics, embedded TOML instructions/example values, repository guidance
and documentation are in English. Init test expectations follow the translated
example values. Unicode fixture names and values in other tests/release smoke
checks remain intentional coverage. The source checkout is unchanged. Generated
build output, local media/results, verification output, caches, virtual
environments and editor state are excluded.

No tests, lint, formatting, type checks, builds, installation or release smoke
checks were run for this import. Commit-message hooks are separate from runtime
validation. Historical results below belong to the source project and do not
certify this checkout. Historical descriptions have been translated and grouped;
obsolete Python paths/commands refer to former layouts, not current setup.

**Known source-project failure:** the latest recorded `just test` run failed in
`tests/lifecycle.rs`. A focused rerun had three passes and failed
`ctrl_c_stops_active_workers_and_keeps_old_report_and_foreign_temp` at line 258:
`children/temporary files did not appear`. Suites after lifecycle were not run
by that full run. This failure is preserved as an unresolved limitation;
process handling was not changed by the init/template work or this import.

## Current architecture and behavior

Rust is the sole CLI implementation. `Cargo.toml` and `Cargo.lock` live at the
root; modules are in `src/`, integration tests in `tests/`, shared JPEG fixture
in `tests/fixtures/clean.jpg`. Build output `/target/` is ignored. There was no
`.cargo/` configuration to transfer. Installation:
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

## Embedded templates (source changes dated 2026-11-29 and 2026-11-30)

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

Recorded source checks on 2026-11-29: formatting and 18 tests from init/tag/ui
passed with `PIXSCRUB_REQUIRE_EXIFTOOL=1`; help was updated with `just doc`.
Full tests, Clippy and cargo check were not run for that initial init task.
On 2026-11-30, lint/type/doc and all seven init tests passed, including real
JPEG readback. The later full test run failed in lifecycle as described above.

## Historical root migration (2026-11-29)

The Rust crate moved from `rust/` to the root with an unchanged Cargo.lock and
retained include paths/resources. The Python package `src/pixscrub/`, its six
importing pytest modules, console entry point, Hatch packaging, pyproject.toml
and uv.lock were removed. The two standard-library Python release/CI scripts
and embedded Unix test stubs remained. No active Rust test launched the old
Python CLI; `file_json_and_explicit_report_match_python_shape` uses fixed JSON.
The source notes local tags.toml/user changes and examples were preserved at
that stage; tags.toml is not tracked in the imported source revision.

Recorded environment: macOS 27.2.1 ARM64, Rust 1.99.0, ExifTool 13.55.
Recorded checks:

- `cargo fmt --check` passed after formatting Windows tests in process.rs.
- `PIXSCRUB_REQUIRE_EXIFTOOL=1 cargo test --locked`: 53 passes across 10 suites.
- `just lint`, `just type`, `just scripts-check`, `just doc` and help through
  `just run-clean/tag/inspect` passed.
- Cargo installation to
  `/private/tmp/pixscrub-rust-migration-install-20261129` passed after network
  access was granted; the initial sandbox attempt could not resolve crates.io.
- Installed bytes matched target/release/pixscrub. Outside the checkout,
  help, tag→inspect→clean and PTY menu exit succeeded with only the installed
  binary and real ExifTool on PATH; source JPEG bytes were preserved.
- `python3 scripts/ci_verify.py --target aarch64-apple-darwin` passed the suite,
  mandatory tests, release, packaging, extraction and smoke check. The ignored
  dist archive had an adjacent SHA256.
- External-folder just clean/tag/inspect using `pixscrub=pixscrub`, clean-fzf,
  interactive tag/default profile, clean and cancellation passed. Real fzf
  used `--filter`; manual fzf inspection was not performed.
- Diff whitespace check passed; lockfile and local tags.toml bytes matched
  pre-migration state. Rust resources/tests were retained.

Evidence names: verification/result.json, tests.log, release.log,
archive_smoke.log, installed.json, just-smoke.txt. These ignored local artifacts
were not imported. Ubuntu/Windows and Windows Ctrl+C were not tested; only
macOS execution was confirmed. No commit/push was made during that old task.

## Earlier source-project implementation and review stages (2026-11-29)

The earliest implementation was Python 3.13 (`>=3.13,<3.14`), a Typer/rich CLI
with ThreadPoolExecutor, temporary files plus os.replace, and pytest/ruff/ty
development tools. Its modules were cli.py, exiftool.py, fs.py, tags.py,
report.py; fs scanned/skipped/mapped paths, tags merged configuration, report
aggregated stats and published JSON. The console entry point was
`pixscrub = "pixscrub.cli:app"`. Commands included uv sync/run/tool install
and an old `just import`; these are historical, absent from current setup.
No explicit project ENV variables were used by that Python runtime.

Rust was ported in three stages: inspect, tag, then clean, initially under
`rust/` with Python as the reference. Inspect retained sorted records,
recursive scanning, top-level symlink resolution and reports, deliberately
making JSON stdout pure and routing diagnostics to stderr. Tag added common
helpers, TOML/chrono dependencies, profile/list/scalar semantics, adjacent
temporary writes and stricter SRC=DST refusal. The original per-item refusal
was later strengthened to rejection of the entire unsafe plan. Clean reused
those helpers, omitted PDF and preserved color tags. Earlier notes saying
other files continue after unsafe aliases are superseded by whole-plan safety.

Real ExifTool clean comparison removed GPS and Title while retaining
`EXIF:ColorSpace=1 (sRGB)` and unchanged source bytes in Python and Rust. Real
PNG/WebP/HEIC (HEIF compatible brand heix) had Title removed. Mixed JPEG+PDF
reported total=2/ok=1/skipped=1/errors=0, with one version check and no per-PDF
ExifTool call. Focused Rust clean/tag/inspect tests and the scalar unit test
passed, along with six focused Python clean tests; full Python checks were
not run for that stage. See [RUST_CLEAN_VERIFICATION.md](RUST_CLEAN_VERIFICATION.md).

Third-review changes excluded nested output before scanning (avoiding repeated
result/result), serialized inspect records by reference and rejected non-UTF-8
paths before processing. On macOS, two `clean .` runs each processed one JPEG;
dry-run planned one copy, excluding the old report. Before/after parsed JSON
matched for four files with workers=2; stdout matched saved JSON. Serialization
failure preserved the old report and removed temporary output. RSS was not
measured because the review script was unavailable. MacOS non-UTF-8 output
was tested; the filesystem refused a bad-name input fixture. Linux-only full
bad-path batch preservation was not run because a runner/Docker daemon was
unavailable.

Safety regressions cover plan aliases, missing-path symlink aliases, output
escapes, strict tag keys and transport. MacOS recorded 34 focused tests and
Clippy passing, with real XMP/IPTC/EXIF/Comment/PDF:Author, lists/text and stdin
checks. Windows-native stdin/CR-LF, aliases and locking still required native
execution, as did Linux symlink scenarios. No full Rust/Python suite was run
for that safety task.

UI changes added shared dry-run/menu planning, explicit replacement notices,
quiet summaries and redirected/TTY progress. MacOS recorded formatting and
34 affected tests passing with real ExifTool; a PTY menu and direct-binary
clean/dry-run were also checked. Inspect human field selection and an inspect
all-fields option were left for separate work. Ubuntu/Windows were not checked.

ExifTool-check tests isolate PATH across all commands/help; Unix fakes cover
permissions, failed/empty versions and exactly one pre-processing check.
Lifecycle tests isolate temporary directories, use deadlines and Drop cleanup
for specific PIDs, and send Ctrl+C after hung children/temporary files appear
(children ignore SIGINT). They check old destinations/report, a published copy,
owned-temp cleanup, foreign `.tmp.control` survival and empty inspect stdout.
Watchdog unit tests cover blocked stdin and simultaneous output exceeding both
pipe buffers. Historical macOS checks passed hung version/file cases, mixed
success, active-worker Ctrl+C and real-tool processing across all commands:
50 affected Rust tests and Clippy passed. Formatting initially failed on then
unmodified batch.rs/clean.rs/safety.rs; those were formatted later. At that
stage the old Python lint/type/test commands passed 35 tests. These older
passes do not resolve the later lifecycle failure.

Native packaging introduced macos-15 ARM64, ubuntu-24.04 x86_64 and
windows-2022 x64 runners, manual dispatch, archives/SHA256 and evidence uploads.
Portable real-tool cases supplement Unix-only stub/symlink suites, including
Windows locked-destination coverage. An earlier local macOS release check
passed 28 Rust tests and 35 Python tests plus lint/type. Later CI preparation
added mandatory named-test log checks, including Linux non-UTF-8 coverage and
a Windows blocked-stdin PID-termination test. Actual Ubuntu/Windows runs and
artifacts were not obtained at that stage due to missing GitHub authentication;
Windows console Ctrl+C remains distinct and unverified. Full details and
limitations are in [RELEASE_BUILDS.md](RELEASE_BUILDS.md).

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
a source-project limitation. These helpers require zsh/fzf.

ColorSpaceTags semantics across every format/version and per-format writable
tag support remain uncertain. Check real files with ExifTool, inspect JSON,
stderr and report items[].error before broad use. The old note that CLI.md was
incomplete belonged to Python history; the imported CLI.md contains all current
subcommand help sections. The init Unicode/localization changes have no newly
executed validation, and the source's Ctrl+C-test failure remains unresolved.

Any change to CLI behavior, report format, output layout or tag logic must
update this document in the same change.
