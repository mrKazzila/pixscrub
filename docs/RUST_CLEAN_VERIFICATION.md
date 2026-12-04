# Clean verification scenarios

These scenarios describe what to verify; they are not results of a new run.
Use generated fixtures without personal data and a dedicated output directory.

## Metadata and source preservation

Prepare a JPEG with GPS coordinates, XMP:Title and EXIF:ColorSpace using
ExifTool. Save the source bytes, run `pixscrub clean` with an explicit `--out`,
and inspect the output with ExifTool. GPS and Title should be absent, ColorSpace
should be retained, and the source bytes should be unchanged.

Repeat with PNG, WebP and HEIC files. Check actual color tags for each format;
these scenarios do not establish preservation of every color tag.

## Mixed inputs and repeated runs

A directory with one JPEG and one PDF should report one success and one skip.
The PDF should have reason `unsupported_extension` and no output copy.
Repeated cleaning with a nested output directory should exclude that output
from scanning. Dry-run should create no files or directories.

## Reports and failures

Inspect JSON stdout should match the saved report, with sorted records.
A failed write or serialization should preserve the existing destination or
report and remove only owned temporary files. Unsafe output plans and invalid
UTF-8 paths should be rejected before processing.

## Coverage and limitations

Relevant regression coverage lives in `tests/clean.rs`, `tests/tag.rs`,
`tests/inspect.rs`, `tests/safety.rs`, `tests/non_utf8.rs` and `tests/lifecycle.rs`.
Real-tool checks require ExifTool; platform-specific cases require their native
OS. Test presence does not establish a passing run. See
[project state](PROJECT_STATE.md) for the unresolved lifecycle-test failure and
[release builds](RELEASE_BUILDS.md) for CI artifacts and platform limitations.
