#!/bin/sh
# Builds the release archive of train-box for a target:
# target/package/train-box-<version>-<target>.tar.gz, with its SHA-256 next to
# it. The archive holds the binary, the systemd unit and its environment file,
# the installer and the documentation.
#
# Usage: packaging/package.sh [TARGET]
#
# TARGET defaults to aarch64-unknown-linux-musl, the Raspberry Pi 5.

set -eu

target=${1:-aarch64-unknown-linux-musl}
root=$(cd "$(dirname "$0")/.." && pwd)
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/Cargo.toml" | head -n 1)
if [ -z "$version" ]
then
    echo "error: no version in $root/Cargo.toml" >&2
    exit 1
fi
name=train-box-$version-$target
output=$root/target/package

cargo zigbuild --manifest-path "$root/Cargo.toml" --locked --release --target "$target"

rm -rf "${output:?}/$name"
mkdir -p "$output/$name"
cp "$root/target/$target/release/train-box" "$output/$name/"
for file in train-box.service train-box.env install.sh
do
    cp "$root/packaging/$file" "$output/$name/"
done
for file in README.md CHANGELOG.md LICENSE
do
    cp "$root/$file" "$output/$name/"
done
chmod 755 "$output/$name"
chmod 644 "$output/$name"/*
chmod 755 "$output/$name/train-box" "$output/$name/install.sh"

# Reproducible archive: fixed order, owner and modification time.
epoch=${SOURCE_DATE_EPOCH:-$(git -C "$root" log -1 --format=%ct 2>/dev/null || date +%s)}
tar -C "$output" --sort=name --owner=0 --group=0 --numeric-owner \
    --mtime="@$epoch" -cf - "$name" | gzip -n > "$output/$name.tar.gz"
rm -rf "${output:?}/$name"
(cd "$output" && sha256sum "$name.tar.gz" > "$name.tar.gz.sha256")
echo "$output/$name.tar.gz"
