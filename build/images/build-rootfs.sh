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
ln -sf myelin "$stage/usr/bin/axon"
install -Dm755 "$bins/myelind" "$stage/usr/bin/myelind"
install -Dm755 "$bins/myelin-t2-helper" "$stage/usr/libexec/myelin-t2-helper"
install -Dm644 system/service-units/myelind.service "$stage/usr/lib/systemd/system/myelind.service"
install -Dm644 system/service-units/myelin-firstboot.service "$stage/usr/lib/systemd/system/myelin-firstboot.service"
install -Dm644 system/service-units/myelin-t1-policy.service "$stage/usr/lib/systemd/system/myelin-t1-policy.service"
install -Dm644 system/service-units/myelin-t2-helper.service "$stage/usr/lib/systemd/system/myelin-t2-helper.service"
install -Dm644 system/service-units/myelin-immutable-base.service "$stage/usr/lib/systemd/system/myelin-immutable-base.service"
install -Dm644 system/service-units/myelin-desktop-profile.service "$stage/usr/lib/systemd/system/myelin-desktop-profile.service"
install -Dm644 system/service-units/myelin-desktop-launch.service "$stage/usr/lib/systemd/system/myelin-desktop-launch.service"
install -Dm755 build/installer/myelin-installer.py "$stage/usr/libexec/myelin-installer.py"
install -Dm755 build/installer/myelin-apply-choices.py "$stage/usr/libexec/myelin-apply-choices.py"
install -Dm644 build/installer/org.myelinos.Setup.desktop "$stage/etc/xdg/autostart/org.myelinos.Setup.desktop"
install -Dm755 build/installer/install-backend.sh "$stage/usr/libexec/myelin-install-backend.sh"
install -Dm755 build/installer/myelin-live-session.sh "$stage/usr/bin/myelin-live-session"
for icon in build/installer/icons/*.svg; do
    install -Dm644 "$icon" "$stage/usr/share/myelin/installer/icons/${icon##*/}"
done
install -Dm755 desktop/myelin-security-center.py "$stage/usr/bin/myelin-security-center"
install -Dm644 desktop/org.myelinos.SecurityCenter.desktop "$stage/usr/share/applications/org.myelinos.SecurityCenter.desktop"
install -Dm644 build/bootstrap/lfs-manifest.toml "$stage/usr/share/myelin/build-profile.toml"
mkdir -p "$stage/etc/systemd/system/multi-user.target.wants"
mkdir -p "$stage/etc/systemd/system/sysinit.target.wants"
mkdir -p "$stage/etc/systemd/system/graphical.target.wants"
ln -s /usr/lib/systemd/system/graphical.target "$stage/etc/systemd/system/default.target"
ln -s /usr/lib/systemd/system/myelin-desktop-launch.service "$stage/etc/systemd/system/graphical.target.wants/"
ln -s /usr/lib/systemd/system/myelind.service "$stage/etc/systemd/system/multi-user.target.wants/"
ln -s /usr/lib/systemd/system/myelin-firstboot.service "$stage/etc/systemd/system/multi-user.target.wants/"
ln -s /usr/lib/systemd/system/myelin-t1-policy.service "$stage/etc/systemd/system/multi-user.target.wants/"
ln -s /usr/lib/systemd/system/myelin-t2-helper.service "$stage/etc/systemd/system/multi-user.target.wants/"
ln -s /usr/lib/systemd/system/myelin-immutable-base.service "$stage/etc/systemd/system/multi-user.target.wants/"
ln -s /usr/lib/systemd/system/myelin-desktop-profile.service "$stage/etc/systemd/system/sysinit.target.wants/"
(
    cd "$stage"
    find usr -type f ! -name platform.sha256 -print0 | LC_ALL=C sort -z | xargs -0 sha256sum > usr/share/myelin/platform.sha256
)
# Resolve target symlinks inside the guest. Preserve LFS account databases.
priv=()
if (( EUID )); then priv=(sudo); fi
"${priv[@]}" chown root:root "$root"
guest=("${priv[@]}" chroot "$root")
tar -C "$stage" -cf - usr etc | "${guest[@]}" /usr/bin/tar --no-overwrite-dir --no-same-owner -xf - -C /
"${guest[@]}" /bin/bash -eu <<'GUEST'
cd /
rm -f /etc/systemd/system/multi-user.target.wants/myelin-desktop-profile.service /etc/systemd/system/multi-user.target.wants/myelin-phase2.service /usr/lib/systemd/system/myelin-phase2.service /usr/libexec/myelin-phase2
sha256sum --quiet -c /usr/share/myelin/platform.sha256
/usr/bin/myelin status --json
/usr/bin/myelind --check
/usr/libexec/myelin-t2-helper --check
id myelin-t1 >/dev/null 2>&1 || /usr/sbin/useradd --system --no-create-home --shell /usr/sbin/nologin myelin-t1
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
