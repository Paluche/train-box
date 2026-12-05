#!/bin/sh
# Checks that a release tag matches the version of the crate, and prints
# the notes of that release: its section of CHANGELOG.md. Only release tags,
# such as v0.1.0, are accepted: there are no pre-releases.
#
# Usage: release-notes.sh TAG

set -eu

if [ $# -ne 1 ]
then
    echo "Usage: $0 TAG" >&2
    exit 2
fi
tag=$1
if ! printf '%s\n' "$tag" | grep -Eqx 'v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)'
then
    echo "error: the tag $tag is not a release tag vX.Y.Z: pre-releases are not published" >&2
    exit 1
fi
root=$(cd "$(dirname "$0")/../.." && pwd)

version=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/Cargo.toml" | head -n 1)
if [ "$tag" != "v$version" ]
then
    echo "error: the tag $tag does not match the version $version of Cargo.toml" >&2
    exit 1
fi

# Prints the section of CHANGELOG.md titled [$1], without its title.
section() {
    awk -v title="## [$1]" '
        index($0, "## [") == 1 {
            if (found) exit
            found = index($0, title) == 1
            next
        }
        found
    ' "$root/CHANGELOG.md"
}

notes=$(section "$version")
if [ -z "$(printf '%s' "$notes" | tr -d '[:space:]')" ]
then
    echo "error: CHANGELOG.md has no notes for $version" >&2
    exit 1
fi
printf '%s\n' "$notes"
