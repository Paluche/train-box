#!/bin/sh
# Installs or upgrades train-box as a systemd service on a Raspberry Pi, from a
# release of GitHub or from a local archive. Run it as root. Running it again
# upgrades the service and keeps its settings.
#
# Usage: see usage() below, or run install.sh --help.
#
# curl -fsSL https://github.com/Paluche/train-box/releases/latest/download/install.sh | sudo sh

set -eu

repository=https://github.com/Paluche/train-box
user=train-box
binary=/usr/local/bin/train-box
configuration=/etc/train-box

# Prints the usage and exits with the status $1.
usage() {
    cat >&2 << EOF
Usage: install.sh [--version VERSION] [--archive ARCHIVE] [--verify-provenance]

  --version VERSION     release to install, such as 0.1.0, the latest by
                        default
  --archive ARCHIVE     archive to install, built by packaging/package.sh,
                        instead of a download
  --verify-provenance   check that GitHub Actions built the downloaded
                        archive from the repository, with the gh command
EOF
    exit "$1"
}

# Prints an error and exits.
fail() {
    echo "error: $*" >&2
    exit 1
}

version=
archive=
provenance=false
while [ $# -gt 0 ]
do
    case $1 in
        --version)
            [ $# -ge 2 ] || usage 2
            version=${2#v}
            shift 2
            ;;
        --archive)
            [ $# -ge 2 ] || usage 2
            archive=$2
            shift 2
            ;;
        --verify-provenance)
            provenance=true
            shift
            ;;
        --help | -h)
            usage 0
            ;;
        *)
            usage 2
            ;;
    esac
done

[ "$(id -u)" -eq 0 ] || fail "run the installer as root"
command -v systemctl > /dev/null || fail "the service needs systemd"
# The unit takes the bluetooth group, which comes with BlueZ, and the gpio
# group, which Raspberry Pi OS gives the GPIO devices.
getent group bluetooth > /dev/null || fail "the service needs BlueZ: apt install bluez"
getent group gpio > /dev/null || fail "no gpio group: the service needs Raspberry Pi OS"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

if [ -z "$archive" ]
then
    case $(uname -m) in
        aarch64)
            target=aarch64-unknown-linux-musl
            ;;
        *)
            fail "no release for $(uname -m): train-box runs on a 64-bit Raspberry Pi OS"
            ;;
    esac
    command -v curl > /dev/null || fail "downloading the release needs curl"
    if [ -z "$version" ]
    then
        # The latest release redirects to its tag.
        tag=$(curl -fsSIL -o /dev/null -w '%{url_effective}' "$repository/releases/latest")
        version=${tag##*/v}
        [ "$version" != "$tag" ] || fail "cannot find the latest release"
    fi
    name=train-box-$version-$target
    echo "Downloading $name"
    curl -fsSL -o "$work/$name.tar.gz" \
        "$repository/releases/download/v$version/$name.tar.gz"
    curl -fsSL -o "$work/SHA256SUMS" "$repository/releases/download/v$version/SHA256SUMS"
    (cd "$work" && sha256sum --check --ignore-missing --quiet SHA256SUMS) \
        || fail "the checksum of $name.tar.gz does not match"
    if [ "$provenance" = true ]
    then
        command -v gh > /dev/null || fail "verifying the provenance needs gh"
        gh attestation verify "$work/$name.tar.gz" --repo Paluche/train-box \
            || fail "the provenance of $name.tar.gz cannot be verified"
    fi
    archive=$work/$name.tar.gz
elif [ "$provenance" = true ]
then
    fail "--verify-provenance checks a download, not a local archive"
fi

tar -C "$work" -xzf "$archive"
package=$(find "$work" -mindepth 1 -maxdepth 1 -type d -name 'train-box-*' | head -n 1)
[ -n "$package" ] || fail "$archive is not a train-box archive"
echo "Installing $(basename "$package")"

if ! id "$user" > /dev/null 2>&1
then
    useradd --system --no-create-home --home-dir /nonexistent \
        --shell /usr/sbin/nologin "$user"
fi

install -m 755 "$package/train-box" "$binary"
install -m 644 "$package/train-box.service" /etc/systemd/system/train-box.service
install -d -m 755 "$configuration"
if [ ! -e "$configuration/train-box.env" ]
then
    install -m 644 "$package/train-box.env" "$configuration/train-box.env"
fi

if command -v rfkill > /dev/null
then
    rfkill unblock bluetooth || true
fi

systemctl daemon-reload
systemctl enable train-box.service
systemctl restart train-box.service
echo "train-box is running: journalctl -u train-box -f"
