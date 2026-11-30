# CLI Reference

## pixscrub --help
```text
Scrub image metadata and tag image/PDF files using ExifTool

Usage: pixscrub [OPTIONS] [COMMAND]

Commands:
  init     Create an editable tags template without ExifTool (never overwrite)
  clean    Remove metadata while preserving ICC/color-space tags
  tag      Apply/overwrite metadata tags for supported image/PDF files through ExifTool
  inspect  Inspect supported image/PDF files without modifying them
  help     Print this message or the help of the given subcommand(s)

Options:
      --timeout <TIMEOUT>  ExifTool timeout per file in seconds (version check: 5 seconds) [default: 120]
  -h, --help               Print help
  -V, --version            Print version

Examples:
  pixscrub init
  pixscrub clean ./photos --out ./export --dry-run
  pixscrub tag ./photo.jpg --tag XMP:Title=Holiday
  pixscrub inspect ./photo.jpg
```

## pixscrub init --help
```text
Create an editable tags template without ExifTool (never overwrite)

Usage: pixscrub init [OPTIONS] [PATH]

Arguments:
  [PATH]  New TOML file path [default: tags.toml]

Options:
      --timeout <TIMEOUT>  ExifTool timeout per file in seconds (version check: 5 seconds) [default: 120]
      --type <FILE_TYPE>   File format for typical tags (jpg is an alias for jpeg) [possible values: jpeg, png, webp, heic, pdf]
      --all                Include typical tags for all supported formats
  -h, --help               Print help
```

## pixscrub clean --help
```text
Remove metadata while preserving ICC/color-space tags

Usage: pixscrub clean [OPTIONS] <PATH>

Arguments:
  <PATH>  Input file or directory

Options:
      --out <OUT>          Output directory (default: ./result)
      --timeout <TIMEOUT>  ExifTool timeout per file in seconds (version check: 5 seconds) [default: 120]
      --workers <WORKERS>  Parallel worker count (default: logical CPU count)
      --verbose
      --quiet
      --dry-run            Preview the plan without writing files or reports
  -h, --help               Print help
```

## pixscrub tag --help
```text
Apply/overwrite metadata tags for supported image/PDF files through ExifTool

Usage: pixscrub tag [OPTIONS] <PATH>

Arguments:
  <PATH>  Input file or directory

Options:
      --out <OUT>              Output directory (default: ./result)
      --timeout <TIMEOUT>      ExifTool timeout per file in seconds (version check: 5 seconds) [default: 120]
      --workers <WORKERS>      Parallel worker count (default: logical CPU count)
      --tag <TAGS>             Tag assignment KEY=VALUE (repeatable)
      --tags-file <TAGS_FILE>  TOML file with tags/profiles
      --profile <PROFILE>      Profile name from tags file
      --verbose
      --quiet
      --dry-run                Preview the plan without writing files or reports
  -h, --help                   Print help
```

## pixscrub inspect --help
```text
Inspect supported image/PDF files without modifying them

Usage: pixscrub inspect [OPTIONS] <PATH>

Arguments:
  <PATH>  Input file or directory

Options:
      --json               Print raw JSON to stdout; send diagnostics to stderr
      --timeout <TIMEOUT>  ExifTool timeout per file in seconds (version check: 5 seconds) [default: 120]
      --out <OUT>          Output directory for pixscrub_inspect.json (directories default to ./result)
      --workers <WORKERS>  Parallel worker count (default: logical CPU count)
      --verbose
      --quiet
  -h, --help               Print help
```
