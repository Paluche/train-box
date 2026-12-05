#!/bin/sh
# Installs or upgrades train-box on a Raspberry Pi over ssh: the release
# VERSION, or else an archive built from the working copy. The user on the
# host must be allowed to run sudo.
#
# Usage: packaging/deploy.sh HOST [VERSION]

set -eu

repository=https://github.com/Paluche/train-box

if [ $# -lt 1 ] || [ $# -gt 2 ] || [ -z "$1" ]
then
    echo "Usage: $0 HOST [VERSION]" >&2
    exit 2
fi
host=$1
version=${2:-}
version=${version#v}

if [ -n "$version" ]
then
    # The version is put in a remote command line.
    case $version in
        *[!0-9A-Za-z.+-]*)
            echo "error: $version is not a version" >&2
            exit 2
            ;;
    esac
else
    root=$(cd "$(dirname "$0")/.." && pwd)
    archive=$("$root/packaging/package.sh" | tail -n 1)
fi

remote=$(ssh "$host" mktemp -d)
if [ -n "$version" ]
then
    # The installer of the release downloads and checks its archive.
    url=$repository/releases/download/v$version/install.sh
    command="curl -fsSL -o $remote/install.sh $url && sudo sh $remote/install.sh --version $version"
else
    scp "$archive" "$root/packaging/install.sh" "$host:$remote/"
    command="sudo sh $remote/install.sh --archive $remote/$(basename "$archive")"
fi
ssh -t "$host" "$command; status=\$?; rm -rf $remote; exit \$status"
