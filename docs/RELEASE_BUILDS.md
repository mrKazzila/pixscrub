# Native Rust release builds

The Cargo project lives at the repository root. Release executables are read
from `target/<triple>/release/`. The configured targets are:

| Target | Configured runner |
| --- | --- |
| `aarch64-apple-darwin` | `macos-15`, ARM64 |
| `x86_64-unknown-linux-gnu` | `ubuntu-24.04`, x86_64 GNU/glibc |
| `x86_64-pc-windows-msvc` | `windows-2022`, Windows Server 2022 x64 |

Configuration does not certify platform compatibility. Consult actual workflow
results and artifacts for the revision being used. No checks were run for this
documentation update. See [PROJECT_STATE.md](PROJECT_STATE.md) for the unresolved
lifecycle-test failure.

## CI and release artifacts

The workflow supports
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
- `top_level_input_symlink_is_resolved`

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

## Local packaging

```bash
cargo build --locked --release --target aarch64-apple-darwin
python3 scripts/release.py --target aarch64-apple-darwin
```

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
   guidance for tag, inspect and clean without creating output. Check actual
   CI evidence for platform coverage.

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
in CI. Unix shell/Python-stub and `std::os::unix` symlink tests remain
under `#![cfg(unix)]`; portable real-tool tests and archive checks cover Windows
instead. Windows symlinks requiring Developer Mode/privileges remain unverified.

All processing commands retain `--workers`: available process parallelism,
fallback one, capped by supported-file count. JSON schemas are preserved.
**Windows 10 and 11 x64 were not verified.** Windows Server 2022 is a distinct
environment; intended compatibility is not evidence of actual compatibility.
