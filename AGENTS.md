# Repository guidance

The CLI is implemented in Rust. Python is used only for standard-library
release/CI helpers and some Unix test stubs.

## Development

- Build: `cargo build --locked`.
- CLI help: `cargo run --locked -- --help`.
- Install: `cargo install --locked --path .`.
- Metadata processing requires ExifTool on PATH; macOS: `brew install exiftool`.
- Modules: `src/`; integration tests and fixture: `tests/`; documentation: `docs/`.
- Dependency versions: `Cargo.toml` and `Cargo.lock`; task recipes: `justfile`.

## Changes

- Keep code comments, CLI messages, templates, documentation and commit messages
  in English. Retain Unicode fixtures where they test Unicode behavior.
- Use actual commands from justfile, README.md and Cargo.toml/Cargo.lock.
- Update docs/PROJECT_STATE.md with changes to CLI behavior, reports, output
  layout or tag handling. Keep historical verification separate from current runs.
- Preserve source/destination safety and cancellation publication guarantees.
- Commit and push only when the user requests them. Avoid destructive Git
  operations without explicit authorization.

## Validation

Follow the user's validation policy. By default, do not automatically run tests,
linters, formatters, type checks, builds or pre-commit checks. Run requested or
essential focused checks; keep existing commit hooks enabled when committing.
Report checks not run and do not describe historical passes as current results.

When requested, recipes include `just lint`, `just type`, `just test`,
`just scripts-check`, `just fmt` and `just doc`; `just group` runs the full group.
Use the narrowest relevant check unless broader validation is authorized.
