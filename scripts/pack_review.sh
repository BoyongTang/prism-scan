#!/usr/bin/env bash
# Package the project from any working directory, including before its first commit.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$(git rev-parse --show-toplevel)
cd "$root"
tmp=$(mktemp .review_bundle.XXXXXX)
trap 'rm -f "$tmp"' EXIT

# Git supplies the same exclusions used for staging. The temporary bundle lives
# beside its destination so the final rename is atomic.
files() {
    git -c core.quotepath=false ls-files --cached --others --exclude-standard -- "$@" ':!.review_bundle.*'
}

section() {
    printf '\n===== %s =====\n' "$1"
}

{
    section "Recent commits (up to 3)"
    if git rev-parse --verify -q HEAD >/dev/null; then
        git log -3 --format='%h %s'
    else
        printf 'No commits yet.\n'
    fi

    section "Workspace tree"
    printf '.\n'
    files '.' | LC_ALL=C sort -u | awk -F/ '{
        prefix = ""
        for (i = 1; i <= NF; i++) {
            prefix = prefix "/" $i
            if (!seen[prefix]++) {
                for (j = 1; j < i; j++) printf "  "
                print $i (i < NF ? "/" : "")
            }
        }
    }'

    files ':(glob)SPEC-P*.md' ':(glob)docs/bench-*.md' ':(glob)**/Cargo.toml' ':(glob)**/*.rs' ':(glob)**/*.metal' \
        ':(glob)**/*.wgsl' ':(glob)scripts/*.sh' ':(glob)scripts/*.py' ':(glob).github/workflows/*.yml' 'docs/i18n/*.md' ':(glob)crates/prism-cli/locales/*.txt' 'vendor/block/README.md' 'vendor/block/LICENSE' README.md README.zh-CN.md LICENSE Cargo.lock .gitignore |
        LC_ALL=C sort -u |
        while IFS= read -r path; do
            section "$path"
            cat "$path"
        done
} > "$tmp"

mv -f "$tmp" review_bundle.txt
printf 'Generated %s/review_bundle.txt\n' "$root"
