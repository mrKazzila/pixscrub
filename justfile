set shell := ["zsh", "-lc"]

pixscrub := "cargo run --quiet --locked --"
images_dir := "input"
image_patterns := "'*.png' '*.jpeg' '*.jpg' '*.webp' '*.heic'"
tag_patterns := "'*.png' '*.jpeg' '*.jpg' '*.webp' '*.heic' '*.pdf'"
supported_extensions := ".png, .jpeg, .jpg, .webp, .heic"
taggable_extensions := ".png, .jpeg, .jpg, .webp, .heic, .pdf"


_default:
    @just --list --unsorted

group: fmt lint type test scripts-check


fmt:
    cargo fmt

lint:
    cargo clippy --locked --all-targets -- -D warnings

type:
    cargo check --locked --all-targets

test:
    cargo test --locked

# Standard-library-only release/CI helpers; Python is a development dependency.
scripts-check:
    python3 -m py_compile scripts/release.py scripts/ci_verify.py


clean-result:
    rm -rf result *_out
    rm -f pixscrub_inspect.json

doc:
    mkdir -p docs
    echo "# CLI Reference" > docs/CLI.md
    echo >> docs/CLI.md
    echo "## pixscrub --help" >> docs/CLI.md
    echo '```text' >> docs/CLI.md
    set -o pipefail; {{pixscrub}} --help | sed 's/[[:space:]]*$//' >> docs/CLI.md
    echo '```' >> docs/CLI.md
    echo >> docs/CLI.md
    echo "## pixscrub init --help" >> docs/CLI.md
    echo '```text' >> docs/CLI.md
    set -o pipefail; {{pixscrub}} init --help | sed 's/[[:space:]]*$//' >> docs/CLI.md
    echo '```' >> docs/CLI.md
    echo >> docs/CLI.md
    echo "## pixscrub clean --help" >> docs/CLI.md
    echo '```text' >> docs/CLI.md
    set -o pipefail; {{pixscrub}} clean --help | sed 's/[[:space:]]*$//' >> docs/CLI.md
    echo '```' >> docs/CLI.md
    echo >> docs/CLI.md
    echo "## pixscrub tag --help" >> docs/CLI.md
    echo '```text' >> docs/CLI.md
    set -o pipefail; {{pixscrub}} tag --help | sed 's/[[:space:]]*$//' >> docs/CLI.md
    echo '```' >> docs/CLI.md
    echo >> docs/CLI.md
    echo "## pixscrub inspect --help" >> docs/CLI.md
    echo '```text' >> docs/CLI.md
    set -o pipefail; {{pixscrub}} inspect --help | sed 's/[[:space:]]*$//' >> docs/CLI.md
    echo '```' >> docs/CLI.md

run-clean *args:
    {{pixscrub}} clean {{args}}

run-clean-fzf:
    #!/usr/bin/env zsh
    setopt local_options null_glob
    if ! command -v fzf >/dev/null 2>&1; then
        echo "fzf is required. Install it with: brew install fzf"
        exit 1
    fi
    typeset -a patterns=({{image_patterns}})
    collect_images() {
        local dir="$1"
        local -a files=()
        local pattern
        for pattern in "${patterns[@]}"; do
            files+=("${dir}"/$~pattern(N.))
        done
        printf '%s\n' "${files[@]#./}" | sed '/^$/d' | sort -u
    }
    files=$(collect_images ".")
    if [[ -z "$files" ]]; then
        echo "No supported images found in the current directory."
        exit 0
    fi
    selected=$(printf '%s\n' "$files" | fzf --multi || true)
    if [[ -z "$selected" ]]; then
        exit 0
    fi
    selected_args=(${(f)selected})
    {{pixscrub}} clean "${selected_args[@]}"

run-interactive:
    #!/usr/bin/env zsh
    setopt local_options null_glob
    collect_files() {
        local dir="$1"
        shift
        local -a files=()
        local -a patterns=("$@")
        local pattern
        for pattern in "${patterns[@]}"; do
            files+=("${dir}"/$~pattern(N.))
        done
        printf '%s\n' "${files[@]#./}" | sed '/^$/d' | sort -u
    }
    input_dir="{{images_dir}}"
    if ! command -v fzf >/dev/null 2>&1; then
        echo "fzf is required. Install it with: brew install fzf"
        exit 1
    fi
    action=$(printf 'clean\ntag\n' | fzf --prompt="Action > " --height=10 --reverse || true)
    if [[ -z "$action" ]]; then
        exit 0
    fi
    case "$action" in
        clean)
            files=$(collect_files "$input_dir" {{image_patterns}})
            if [[ -z "$files" ]]; then
                echo "No supported images found in '$input_dir/'. Put files with extensions {{supported_extensions}} into that directory."
                exit 0
            fi
            selected=$(printf '%s\n' "$files" | fzf --prompt="Image > " --height=40% --reverse || true)
            if [[ -z "$selected" ]]; then
                exit 0
            fi
            {{pixscrub}} clean "$selected"
            ;;
        tag)
            files=$(collect_files "$input_dir" {{tag_patterns}})
            if [[ -z "$files" ]]; then
                echo "No supported taggable files found in '$input_dir/'. Put files with extensions {{taggable_extensions}} into that directory."
                exit 0
            fi
            selected=$(printf '%s\n' "$files" | fzf --prompt="File > " --height=40% --reverse || true)
            if [[ -z "$selected" ]]; then
                exit 0
            fi
            tags_file="tags.toml"
            if [[ ! -f "$tags_file" ]]; then
                echo "Tag scenario requires '$tags_file' in the repo root."
                exit 0
            fi
            has_base_tags=$(sed -nE '/^\[tags\]$/p' "$tags_file")
            profiles=$(sed -nE 's/^\[profiles\.([^]]+)\.tags\]$/\1/p' "$tags_file" | sort -u)
            choices=""
            if [[ -n "$has_base_tags" ]]; then
                choices="default"
            fi
            if [[ -n "$profiles" ]]; then
                if [[ -n "$choices" ]]; then
                    choices+=$'\n'
                fi
                choices+="$profiles"
            fi
            if [[ -z "$choices" ]]; then
                echo "No tags found in '$tags_file'. Add [tags] or [profiles.<name>.tags] sections."
                exit 0
            fi
            profile=$(printf '%s\n' "$choices" | fzf --prompt="Profile > " --height=20 --reverse || true)
            if [[ -z "$profile" ]]; then
                exit 0
            fi
            if [[ "$profile" == "default" ]]; then
                {{pixscrub}} tag "$selected" --tags-file "$tags_file"
            else
                {{pixscrub}} tag "$selected" --tags-file "$tags_file" --profile "$profile"
            fi
            ;;
    esac

run-tag *args:
    {{pixscrub}} tag {{args}}

run-inspect *args:
    {{pixscrub}} inspect {{args}}
