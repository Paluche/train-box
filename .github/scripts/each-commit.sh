#!/bin/sh
# Runs a command on every commit of a range and reports each result in the
# job summary.
#
# Usage: each-commit.sh BASE HEAD COMMAND [ARGUMENT...]
#
# Every commit of BASE..HEAD is checked out in turn, oldest first, and COMMAND
# runs on it. The script fails if COMMAND fails on any commit. HEAD is checked
# out again at the end.

# The backticks in single quotes are Markdown, not command substitutions.
# shellcheck disable=SC2016

set -u

if [ "$#" -lt 3 ]
then
    printf 'Usage: %s BASE HEAD COMMAND [ARGUMENT...]\n' "$0" >&2
    exit 2
fi

base="$1"
head="$2"
shift 2

summary="${GITHUB_STEP_SUMMARY:-/dev/stdout}"
fence='```'
failed=0
total=0

printf '# `%s`\n\n' "$*" >> "$summary"

for commit in $(git rev-list --reverse "$base..$head")
do
    total=$((total + 1))
    title=$(git log -1 --format=%s "$commit")
    printf '::group::%s %s\n' "$commit" "$title"
    git checkout --quiet "$commit"
    if output=$("$@" 2>&1)
    then
        printf '%s\n' "$output"
        printf -- '- ✅ `%s`: %s\n' "$commit" "$title" >> "$summary"
    else
        failed=$((failed + 1))
        printf '%s\n' "$output"
        {
            printf -- '- ❌ `%s`: %s\n\n' "$commit" "$title"
            printf '<details><summary>Output</summary>\n\n'
            printf '%s\n%s\n%s\n\n' "$fence" "$output" "$fence"
            printf '</details>\n\n'
        } >> "$summary"
        printf '::error::`%s` failed on %s %s\n' "$*" "$commit" "$title"
    fi
    printf '::endgroup::\n'
done

git checkout --quiet "$head"

printf '\n%s of %s commits failed.\n' "$failed" "$total" >> "$summary"

if [ "$failed" -ne 0 ]
then
    exit 1
fi
