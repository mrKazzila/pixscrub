# Native Rust release builds

The Cargo project lives at the repository root. Release executables are read
from `target/<triple>/release/`. This document preserves source-project evidence
from 2026-11-29. No tests, builds, archive checks or CI jobs were run for the
2026-11-30 import into this repository. Local archives and verification output
were not imported. Earlier Python results below describe historical checks.

## Source-project root migration (2026-11-29)

On macOS 27.2.1 ARM64 with ExifTool 13.55,
`python3 scripts/ci_verify.py --target aarch64-apple-darwin` reportedly completed:
53 Rust tests, mandatory scenarios, release build and extracted-archive PATH
checks. Separately, `cargo install --locked --path . --root <tmp>` and running
the installed binary outside the checkout without Python/uv/Cargo in PATH
succeeded. Ubuntu and Windows were not run for that migration.
See [PROJECT_STATE.md](PROJECT_STATE.md) for the later lifecycle-test failure.

## Prepared Ubuntu and Windows CI (2026-11-29)

**Historical status: jobs prepared; no actual CI execution.** At the time,
`gh auth status` reported `You are not logged into any GitHub hosts`,
`gh workflow list --all` required authentication, and the available GitHub
connector could rerun jobs but could not perform the initial workflow dispatch.
The then-untracked Rust, script and workflow files were not committed or pushed;
running an older remote revision would not have checked those changes.
These are historical statements, not the current repository's commit status.

| Target | Configured runner | Historical execution | Available CI archive |
| --- | --- | --- | --- |
| `aarch64-apple-darwin` | `macos-15`, ARM64 | Prepared; separate local macOS checks below | None recorded |
| `x86_64-unknown-linux-gnu` | `ubuntu-24.04`, x86_64 GNU/glibc | Not run; Linux non-UTF-8 test not executed | None recorded |
| `x86_64-pc-windows-msvc` | `windows-2022`, Windows Server 2022 x64 | Not run; console Ctrl+C not verified | None recorded |

The existing workflow matrix was reused, including macOS. The workflow supports
manual dispatch and push/pull-request changes to Rust/build files.
`scripts/ci_verify.py` requires real ExifTool and checks not just Cargo's exit
status but successful execution of mandatory named tests.

All platforms require:

- `missing_exiftool_stops_all_commands_but_allows_help`
- `real_tool_replacement_failure_and_hardlink_safety`
- `documented_metadata_lists_and_text_are_written_by_real_exiftool`

Linux additionally requires:

- `non_utf8_paths_preserve_entire_batch`
- `non_utf8_output_is_rejected_before_processing`
- `directory_symlinks_cannot_escape_or_alias_destinations_even_when_missing`
- `scan_formats_symlinks_and_workers` (clean/tag suites)
- `recursive_scan_extensions_links_sorting_and_default_report`
- `top_level_link_is_resolved_like_typer`

Windows additionally requires:

- `locked_windows_destination_survives_failed_replacement`
- `windows_multiline_values_are_rejected_with_the_key_before_writing`
- `process::windows_tests::deadline_covers_blocked_stdin_and_reaps_child_pid`

The real-tool text scenario covers Unicode, spaces, tabs, `$`, `@`, `=`,
backslashes and lists through Windows stdin. CR, LF and CRLF are rejected in
CLI values, base configuration and profiles before writing, including dry-runs.
A zero-test run, cfg exclusion or missing mandatory test name is a failure even
when Cargo exits successfully.

The script next builds the target release and calls `scripts/release.py` to
extract it, change working directory, resolve pixscrub by name through PATH,
check help, exercise a real Title cycle on a Unicode file name, preserve the
source/old destination, and check the platform installation hint without
ExifTool on PATH.

**Windows timeout and console Ctrl+C are separate checks.** The Windows unit
test uses the actual process controller with a hung test child and blocked
stdin. A held process handle proves termination of that PID; a watchdog bounds
the test and fails it if the watchdog must terminate the process. This does not
verify console Ctrl+C delivery, the CLI cancellation handler or an interactive
Windows console, even if that test eventually passes in CI.

Future runs record actual OS (Windows `Win32_OperatingSystem.Caption`),
architecture, commit SHA, stage results and confirmed test names in Actions
summaries and `verification-<target>` artifacts:

- `REPORT.md`, `result.json`
- `tests.log`, `release.log`, `archive_smoke.log`

Later logs appear only if earlier stages succeed. Evidence is uploaded even on
failure. Successful jobs separately upload application archives and SHA256:

- `pixscrub-aarch64-apple-darwin`:
  `pixscrub-macos-aarch64-aarch64-apple-darwin.tar.gz`
- `pixscrub-x86_64-unknown-linux-gnu`:
  `pixscrub-ubuntu-24.04-x86_64-x86_64-unknown-linux-gnu.tar.gz`
- `pixscrub-x86_64-pc-windows-msvc`:
  `pixscrub-windows-x86_64-x86_64-pc-windows-msvc.zip`

Every archive includes `BUILD.txt` with actual host, architecture, compiler and
ExifTool version. Workflow permissions are `contents: read`; it uploads
artifacts with 30-day retention and does not publish a GitHub Release.
Ubuntu 24.04 builds do not establish compatibility with older glibc versions.
After publishing the intended revision, dispatch **Native release archives**
for that ref and wait for its jobs to obtain actual platform results.

During the historical CI preparation, `just lint`, `just type` and `just test`
(35 Python tests at that stage) passed locally. Ubuntu/Windows Rust tests,
release builds and smoke checks were not run; the new Windows-only unit test
was not compiled locally.

## Earlier local release verification (2026-11-29)

| Target | Actual environment | Recorded result |
| --- | --- | --- |
| `aarch64-apple-darwin` | macOS 27.2.1, build 26B131, Apple Silicon ARM64 | Built, extracted and checked |

Tools: `rustc 1.99.0 (b940084d7 2026-09-28)`, ExifTool 13.55.
The local archive was `dist/pixscrub-macos-aarch64-aarch64-apple-darwin.tar.gz`
with an adjacent `.sha256`. `dist/` is ignored and that archive is not part of
this import.

Current-layout reproduction commands:

```bash
cargo test --locked
cargo build --locked --release --target aarch64-apple-darwin
python3 scripts/release.py --target aarch64-apple-darwin
```

At that earlier stage, 28 Rust tests passed, including the portable real-tool
check; `just lint` and `just type` passed; `just test` ran 35 Python tests.
No separate Windows/Linux format/build/check run was performed.

Archive smoke sequence:

1. Extract to a temporary directory whose name contains spaces and Cyrillic.
2. Prepend it to PATH, change to another Unicode folder, and verify that
   pixscrub resolves to the extracted executable.
3. Run `pixscrub --help` and `exiftool -ver`.
4. Copy the real generated JPEG fixture to a Unicode name with spaces.
5. Run `tag --workers 4`, replacing an existing destination and JSON report;
   write a Unicode `XMP:Title` and read it with `inspect --json`.
6. Run `clean`, replacing an existing destination; confirm Title is absent.
7. Use a corrupt JPEG to make real ExifTool fail in tag and clean; verify that
   the previous destination and source remain intact and `.tmp.*` files vanish.
8. Remove ExifTool from PATH, rerun help, and require platform installation
   guidance for tag, inspect and clean without creating output. This added
   scenario had not yet run on Ubuntu/Windows in the historical record.

## Portability and destination preservation

Production Rust code invokes processes without a shell. Unix passes argv through
`Command`. Windows invokes `exiftool.exe -charset filename=UTF8 -@ -` and sends
ordinary UTF-8 argfile records through stdin. This preserves spaces, backslashes
and Unicode values without ANSI conversion. CR/LF values are rejected first.
`#[CSTR]` is not used because the observed ExifTool version changed `$`/`@`
when decoding it. The Windows package needs the renamed actual executable and
`exiftool_files`, rather than a `.cmd` wrapper.

`dunce::canonicalize` resolves top-level input symlinks and removes verbatim
Windows prefixes where an ordinary equivalent exists. `same-file` detects
file identity and hard links on both systems.

ExifTool writes to a unique adjacent temporary path. `TempPath::persist`
replaces an existing destination only after success; it is not deleted first.
ExifTool/replacement errors preserve it and clean temporary files. JSON uses
`NamedTempFile::persist`. No fsync/power-loss durability guarantee was added.

`tests/portable.rs` requires neither a Unix shell nor symlink privileges. It
covers Unicode/spaces, replacement, corrupt input, replacement failure when the
destination is a directory, hard links and temporary-file cleanup. A Windows
case locks the destination with `share_mode(0)`. Missing ExifTool is a failure
in CI. Legacy Unix shell/Python-stub and `std::os::unix` symlink tests remain
under `#![cfg(unix)]`; portable real-tool tests and archive checks cover Windows
instead. Windows symlinks requiring Developer Mode/privileges remain unverified.

All processing commands retain `--workers`: available process parallelism,
fallback one, capped by supported-file count. JSON schemas are preserved.
**Windows 10 and 11 x64 were not verified.** Windows Server 2022 is a distinct
environment; intended compatibility is not evidence of actual compatibility.
