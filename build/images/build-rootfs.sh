#!/usr/bin/env bash
# Install the development platform into a trusted, offline LFS system.
set -euo pipefail
repo=$(cd "$(dirname "$0")/../.." && pwd)
root=$(realpath -e "${1:?Usage: build-rootfs.sh <completed-lfs-root>}")
[[ $(uname -sm) == 'Linux x86_64' && ! $root -ef / && ! "$root/usr" -ef /usr &&
   -f $root/etc/lfs-release && -x $root/usr/lib/systemd/systemd &&
   -x $root/usr/bin/bash && -f $root/etc/passwd ]] || {
    echo "Expected an offline x86_64 LFS/systemd root." >&2; exit 1;
}
cd "$repo"
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
target=$(realpath -m "${CARGO_TARGET_DIR:-$HOME/.cache/myelin-target}")
cargo build --target x86_64-unknown-linux-gnu --target-dir "$target" --release --locked \
    -p myelin-cli -p myelind -p myelin-privileged-helpers
bins="$target/x86_64-unknown-linux-gnu/release"
install -Dm755 "$bins/myelin" "$stage/usr/bin/myelin"
install -Dm755 "$bins/myelind" "$stage/usr/bin/myelind"
install -Dm755 "$bins/myelin-t2-helper" "$stage/usr/libexec/myelin-t2-helper"
install -Dm644 system/service-units/myelind.service "$stage/usr/lib/systemd/system/myelind.service"
install -Dm644 system/service-units/myelin-firstboot.service "$stage/usr/lib/systemd/system/myelin-firstboot.service"
install -Dm644 build/bootstrap/lfs-manifest.toml "$stage/usr/share/myelin/build-profile.toml"
mkdir -p "$stage/etc/systemd/system/multi-user.target.wants"
ln -s /usr/lib/systemd/system/myelind.service "$stage/etc/systemd/system/multi-user.target.wants/"
ln -s /usr/lib/systemd/system/myelin-firstboot.service "$stage/etc/systemd/system/multi-user.target.wants/"
(
    cd "$stage"
    find usr -type f ! -name platform.sha256 -print0 | LC_ALL=C sort -z | xargs -0 sha256sum > usr/share/myelin/platform.sha256
)
# Resolve target symlinks inside the guest. Preserve LFS account databases.
priv=()
if (( EUID )); then priv=(sudo); fi
guest=("${priv[@]}" chroot "$root")
tar -C "$stage" -cf - usr etc | "${guest[@]}" /usr/bin/tar --no-overwrite-dir --no-same-owner -xf - -C /
"${guest[@]}" /bin/bash -eu <<'GUEST'
cd /
sha256sum --quiet -c /usr/share/myelin/platform.sha256
/usr/bin/myelin status --json
/usr/bin/myelind --check
install -d -m 0755 /var/lib/myelin
cat >/usr/lib/os-release <<'IDENTITY'
NAME="MyelinOS"
ID=myelinos
ID_LIKE=lfs
VERSION_ID="0.1.0-alpha.0"
PRETTY_NAME="MyelinOS (LFS development build)"
IDENTITY
ln -sfn ../usr/lib/os-release /etc/os-release
GUEST
