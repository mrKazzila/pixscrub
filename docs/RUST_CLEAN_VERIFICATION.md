# Historical Rust clean verification

Source-project record dated 2026-11-29, translated for this repository.
These checks were not rerun during the import. Historical `rust/`, Python
package paths and temporary artifacts refer to the source project's earlier
layout; the current Rust executable is built from the repository root.

Environment: macOS, ExifTool 13.55. At the time, Python ran directly from
`src/` and Rust used `rust/target/debug/pixscrub`.

## JPEG values before and after cleaning

A 16×16 test JPEG was generated with ImageMagick:
`magick -size 16x16 xc:red base.jpg`. A copy, `source.JPG`, was prepared with
real ExifTool:

```bash
exiftool -overwrite_original -GPSLatitude=53.9 -GPSLatitudeRef=N -GPSLongitude=27.5667 -GPSLongitudeRef=E '-XMP:Title=pixscrub clean test' '-EXIF:ColorSpace#=1' source.JPG
exiftool -j -G1 -n -GPS:all -XMP:Title -EXIF:ColorSpace source.JPG
```

All table values were read and checked before cleaning. Python and Rust used
the same source, separate `--out` directories, `--quiet` and `--workers 2`.
Python was invoked as
`.venv/bin/python -c 'from pixscrub.cli import app; app()' clean ...` with
PYTHONPATH pointing to the checkout's absolute `src/`; Rust was invoked as
`rust/target/debug/pixscrub clean ...`. Both exited with 0. Each output was
read with the same ExifTool arguments.

| Tag | Source | Python output | Rust output |
| --- | --- | --- | --- |
| GPS:GPSLatitude | 53.9 | absent | absent |
| GPS:GPSLatitudeRef | N | absent | absent |
| GPS:GPSLongitude | 27.5667 | absent | absent |
| GPS:GPSLongitudeRef | E | absent | absent |
| GPS:GPSVersionID | 2 3 0 0 | absent | absent |
| XMP-dc:Title (XMP:Title) | pixscrub clean test | absent | absent |
| ExifIFD:ColorSpace (EXIF:ColorSpace) | 1 (sRGB) | 1 (sRGB) | 1 (sRGB) |

The color tag was checked numerically (`-n`: `1`) and as text (`sRGB`). After
each run, the source matched its saved bytes. Source SHA256:
`415fb4e11a137a183805e15808bac4599e59ebdea7df429bf837ba1bd9c49d27`.

## Mixed directory and formats

Each implementation received its own directory containing a JPEG copy and
`skip.PDF`. Both exited with 0 and reported
`total=2, ok=1, skipped=1, errors=0`. Output JPEG GPS/Title were absent and
ColorSpace was 1. PDF was `skipped/unsupported_extension`, with no output PDF.
An ExifTool wrapper logged argv then forwarded via `execv`: exactly two calls
per command, `[-ver]` and JPEG cleaning. PDF was never passed to ExifTool.
Cleaning used separate arguments:
`-all=`, `-TagsFromFile`, `@`, `-ColorSpaceTags`, `-o`, temporary path,
`-q`, `-q`, source path.

| Format | Real files / both implementations | Recorded check |
| --- | --- | --- |
| JPEG (.JPG) | Yes | GPS/Title removed; ColorSpace retained; source unchanged |
| PNG | Yes | Title written/read before, absent after; source unchanged; exit 0 |
| WebP | Yes | Title written/read before, absent after; source unchanged; exit 0 |
| HEIC | Yes | Title written/read before, absent after; source unchanged; exit 0 |

PNG/WebP/HEIC were generated with
`magick -size 16x16 xc:blue sample.<extension>`. ExifTool identified PNG, WEBP
and HEIF; `.heic` had `CompatibleBrands=mif1, heix`. Before cleaning, each
source had `XMP:Title=pixscrub <extension>`, and Python/Rust used separate
outputs. This does not establish preservation of every color tag in every
format. All four formats were exercised on real files; case variants
`.PNG/.JPEG/.JPG/.WebP/.HEIC` and the separate `.JPEG` spelling were covered
only by extension-filter tests.

## Output rescanning: third review stage

On 2026-11-29 macOS, a fixture `source.JPG` was processed twice with real
ExifTool using `pixscrub clean . --quiet --workers 1` without explicit `--out`.
Both runs exited with 0 and `total=1, ok=1, skipped=0, errors=0`. A later
`clean . --dry-run` planned one copy; the previous report was not counted and
`result/result/` did not exist. Historical temporary directory:
`/var/folders/p2/pc6b76pd1y5dp0b_5qwxpdtm0000gn/T/pixscrub-stage3-repeat-krpvw9pb`.

The clean regression additionally uses JPEG+PDF: both runs report
`total=2, ok=1, skipped=1, errors=0`; dry-run shows one copy and one skip.
Tag covers arbitrary nested output through a parent symlink, missing output
in dry-run, a same-named folder in another branch, and explicit input
`./result` with sibling output. Only the strictly nested actual output is
excluded. Source/destination safety checks remain. The former Python behavior
was not changed by that work.

## Inspect JSON and memory: third review stage

A macOS binary was saved before the change; old and new binaries then processed
the same directory (JPEG, Unicode-named PNG, invalid JPEG, TXT), same output,
deterministic fake ExifTool and `--workers 2 --json --quiet`. Both exited with
1 because of the invalid JPEG. Parsed four-record JSON matched before/after,
including array order; each stdout matched its saved report. Historical
artifacts: `/tmp/pixscrub-stage3-json/{before,after}.json`.

The generic atomic writer accepts borrowed `&records` rather than constructing
an intermediate `serde_json::Value`. A unit test compares old/new representation
and injects serialization failure, checking that the previous report survives
and the temporary file is removed. The review's RSS measurement script was
not found in the repository or available temporary material. RSS was not
measured; eliminating the full copy was confirmed only by code inspection.

## Non-UTF-8 paths: third review stage

The scanner validates paths before JSON record creation or worker startup;
clean/tag also validate input/output/destinations, inspect validates the chosen
output. Filesystem operations retain Path/PathBuf. Invalid UTF-8 returns code
1 without panic.

On macOS, a Unix test with non-UTF-8 `--out` succeeded for inspect/clean/tag.
Creating a file name containing byte `0xff` failed with `Operation not permitted`
during fixture setup, so this was not a CLI test on such a file. The complete
`non_utf8_paths_preserve_entire_batch` test is Linux-only: supported and
unsupported files, directory and output; ordinary execution and dry-run;
no per-file ExifTool call, with bad-name source, neighboring source, old
destination and previous report preserved. **The Linux test was not run:**
no Linux runner was available and Docker daemon was absent.

## Automated checks recorded for the third review stage

All were on macOS (Darwin), using the historical layout:

- `cargo test --locked --manifest-path rust/Cargo.toml --test clean --test tag --test inspect --test safety --test non_utf8 --test ui --bin pixscrub`
  passed 46 tests: unit 8, clean 9, tag 10, inspect 8, safety 7, non_utf8 1,
  ui 3. The Linux-only case was excluded on this OS.
- `cargo clippy --locked --manifest-path rust/Cargo.toml --all-targets -- -D warnings`
  passed.
- `cargo fmt --manifest-path rust/Cargo.toml --check` passed for the entire
  project; affected Rust files included batch.rs and tests/clean.rs.
- Python lint/type/test were not run at that stage because Python was unchanged.

## Earlier clean-port checks

- `cargo fmt --manifest-path rust/Cargo.toml --check` passed.
- `cargo test --manifest-path rust/Cargo.toml --test clean --test tag --test inspect`
  passed 26 tests: clean 9, tag 9, inspect 8. The clean regression uses real
  ExifTool and the JPEG fixture to compare GPS/Title/ColorSpace and source
  bytes; without ExifTool it reports a skip.
- `cargo test --manifest-path rust/Cargo.toml --bin pixscrub tag::tests`
  passed one test.
- `PYTHONPATH=src .venv/bin/python -m pytest -q tests/test_cli_core.py tests/test_exiftool.py tests/test_fs.py -k clean`
  passed six tests. The initial run without PYTHONPATH could not import the
  package from a relocated environment; retrying with current `src/` passed.
- Full Python lint/type/test were not run; only focused clean verification
  was requested. Installation and just recipes were unchanged at that stage.

The JPEG fixture, historically `rust/tests/fixtures/clean.jpg` and now
`tests/fixtures/clean.jpg`, is a generated solid-color JPEG without user data.
Manual-check artifacts were saved in `/tmp/pixscrub-clean-check/`, including
`verify.py` and `results.json`; those temporary artifacts were not imported.
