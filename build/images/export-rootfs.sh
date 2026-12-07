#!/usr/bin/env bash
# Stream only the installed guest filesystem. The input must be trusted and offline.
set -euo pipefail
root=$(realpath -e "${1:?Missing assembled LFS root}")
[[ $EUID == 0 && ! $root -ef / && ! "$root/usr" -ef /usr &&
   -f $root/usr/share/myelin/platform.sha256 && -s $root/etc/lfs-release &&
   -x $root/usr/lib/systemd/systemd ]] || { echo "Invalid offline LFS root" >&2; exit 1; }
chroot "$root" /bin/sh -ec '
    . /etc/os-release
    test "$ID" = myelinos
    cd /
    sha256sum --quiet -c /usr/share/myelin/platform.sha256
' >&2
kernel_excludes=()
store_excludes=()
for arg in "${@:2}"; do
    case "$arg" in
        --omit-kernel)
            kernel_excludes=(
                '--exclude=./boot/vmlinuz-*' '--exclude=./boot/config-*'
                '--exclude=./boot/System.map-*' '--exclude=./usr/lib/modules' '--exclude=./lib/modules'
            )
            ;;
        --omit-store)
            store_excludes=(
                '--exclude=./var/lib/myelin/store/blobs/*'
                '--exclude=./var/lib/myelin/store/packages/*'
                '--exclude=./var/lib/myelin/store/profiles/desktop/*'
                '--exclude=./var/lib/myelin/store/profiles/desktop.json'
                '--exclude=./var/lib/myelin/store/generations/*'
            )
            ;;
        *)
            echo "Unknown export-rootfs option: $arg" >&2
            exit 1
            ;;
    esac
done
exec tar -C "$root" --one-file-system --numeric-owner --xattrs --acls \
    "${kernel_excludes[@]}" "${store_excludes[@]}" \
    --exclude=./sources --exclude=./jhalfs --exclude=./tools --exclude='./dev/*' \
    --exclude='./proc/*' --exclude='./sys/*' --exclude='./run/*' --exclude='./tmp/*' \
    --exclude='./var/tmp/*' --exclude=./etc/machine-id --exclude=./var/lib/dbus/machine-id \
    --exclude=./var/lib/systemd/random-seed -cf - .
