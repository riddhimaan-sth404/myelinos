#!/bin/sh
# Non-interactive installation backend for the MyelinOS GTK installer.
#
# Partitions and formats the target disk, copies the system payload, creates
# the user account and installs the EFI bootloader. Progress is reported on
# stdout as MYELIN_* lines for the graphical frontend. Passwords are read from
# stdin ("user password" then "root password", one per line) so they never
# appear in the process list.
set -eu

target_disk=
media=
username=
hostname=
target_shell=/bin/bash
domain_tier=standard
root_fs=btrfs
enable_timeshift=1
timezone=UTC
locale=en_US.UTF-8
desktop_json=
pkg_list=
offline=0
root_part=
esp_part=
home_part=
format_root=1

usage() {
    printf '%s\n' "Usage: $0 --disk DEV --media DIR --username NAME --hostname NAME [--fs btrfs|ext4|xfs] [--timeshift|--no-timeshift] [--timezone ZONE] [--locale LOCALE] [--shell PATH] [--tier TIER] [--desktop-json FILE] [--root-part DEV] [--esp-part DEV] [--home-part DEV] [--format-root 0|1]" >&2
    exit 2
}

while [ $# -gt 0 ]; do
    case "$1" in
        --disk) target_disk=$2; shift 2 ;;
        --media) media=$2; shift 2 ;;
        --username) username=$2; shift 2 ;;
        --hostname) hostname=$2; shift 2 ;;
        --fs) root_fs=$2; shift 2 ;;
        --timeshift) enable_timeshift=1; shift ;;
        --no-timeshift) enable_timeshift=0; shift ;;
        --timezone) timezone=$2; shift 2 ;;
        --locale) locale=$2; shift 2 ;;
        --shell) target_shell=$2; shift 2 ;;
        --tier) domain_tier=$2; shift 2 ;;
        --desktop-json) desktop_json=$2; shift 2 ;;
        --pkg-list) pkg_list=$2; shift 2 ;;
        --offline) offline=1; shift ;;
        --root-part) root_part=$2; shift 2 ;;
        --esp-part) esp_part=$2; shift 2 ;;
        --home-part) home_part=$2; shift 2 ;;
        --format-root) format_root=$2; shift 2 ;;
        *) usage ;;
    esac
done

stage() { printf 'MYELIN_STAGE %s\n' "$*"; }
fail() { printf 'MYELIN_STAGE FAILED %s\n' "$*" >&2; exit 1; }
target=/run/target

cleanup() {
    for mountpoint in "$target/dev" "$target/proc" "$target/sys" "$target/run" "$target/boot/efi" "$target/var/lib/myelin/domains" "$target/var" "$target/home" "$target/.snapshots" "$target"; do
        if /sbin/mountpoint -q "$mountpoint"; then umount "$mountpoint" || :; fi
    done
}
trap cleanup EXIT
trap 'exit 1' INT TERM

[ -b "$target_disk" ] || fail "Target disk $target_disk is not a block device."
[ -d "$media" ] && [ -f "$media/myelinos.tar.zst" ] || fail "Installation payload not found under $media."
[ -n "$username" ] || fail "No user name was provided."

# --- Safety checks --------------------------------------------------------
stage "CHECKINGTARGET"
target_disk=$(readlink -f "$target_disk")
[ -b "$target_disk" ] && [ "$(lsblk -dnro TYPE "$target_disk")" = disk ] &&
    [ "$(lsblk -dnro RO "$target_disk")" = 0 ] ||
    fail "Expected a writable whole disk."
boot_device=$(findmnt -n -o SOURCE "$media" 2>/dev/null || :)
if [ -n "$boot_device" ]; then
    boot_parent=$(lsblk -dnro PKNAME "$boot_device" 2>/dev/null || :)
    [ "$target_disk" != "$(readlink -f "$boot_device")" ] &&
        [ "${target_disk##*/}" != "$boot_parent" ] ||
        fail "The selected disk contains the installer."
fi
required_bytes=$(cat "$media/setup/minimum-disk-bytes" 2>/dev/null || printf '8589934592')
[ "$(/sbin/blockdev --getsize64 "$target_disk")" -ge "$required_bytes" ] ||
    fail "This image needs a target with at least $required_bytes bytes."

# --- Credentials (stdin, never argv) --------------------------------------
IFS= read -r user_password || fail "Missing user password."
IFS= read -r root_password || fail "Missing root password."

# --- Partitioning ---------------------------------------------------------
stage "PREPARINGDISK"
find_partition() {
    attempt=0
    while [ "$attempt" -lt 20 ]; do
        partition=$(lsblk -rpn -o NAME,PARTN "$target_disk" | awk -v n="$1" '$2 == n {print $1}')
        if [ -b "$partition" ]; then printf '%s\n' "$partition"; return 0; fi
        attempt=$((attempt + 1))
        sleep 1
    done
    return 1
}

if [ -n "$root_part" ]; then
    [ -b "$root_part" ] || fail "Selected root partition $root_part is not a block device."
    umount -R "$root_part" 2>/dev/null || :
    system=$root_part
    if [ -n "$esp_part" ]; then
        [ -b "$esp_part" ] || fail "Selected EFI partition $esp_part is not a block device."
        esp=$esp_part
    else
        esp=$(lsblk -nrpo NAME,PARTTYPE "$target_disk" | awk 'tolower($2) == "c12a7328-f81f-11d2-ba4b-00a0c93ec93b" {print $1; exit}')
        if [ -z "$esp" ]; then
            esp=$(find_partition 1) || fail "No EFI partition found; select or create an EFI partition."
        fi
    fi
    umount -R "$esp" 2>/dev/null || :
    if [ -n "$home_part" ]; then
        [ -b "$home_part" ] || fail "Selected home partition $home_part is not a block device."
        umount -R "$home_part" 2>/dev/null || :
    fi
else
    for partition in $(lsblk -nrpo NAME "$target_disk" | tail -n +2); do
        umount -R "$partition" 2>/dev/null || :
        swapoff "$partition" 2>/dev/null || :
    done
    /sbin/wipefs --all --force "$target_disk" >/dev/null 2>&1 || :
    /sbin/sfdisk --lock=yes "$target_disk" <<'PARTITIONS'
label: gpt
size=128MiB, type=uefi
type=linux
PARTITIONS
    /sbin/blockdev --rereadpt "$target_disk" 2>/dev/null || :
    esp=$(find_partition 1) || fail "The EFI partition was not created."
    system=$(find_partition 2) || fail "The system partition was not created."
fi

stage "FORMATTING"
if [ -z "$root_part" ] || [ "$(/sbin/blkid -c /dev/null -s TYPE -o value "$esp" 2>/dev/null || :)" != "vfat" ]; then
    /sbin/mkfs.fat -F 32 "$esp" >/dev/null
fi
if [ -n "${MYELIN_MEDIA_DEVICE:-}" ] && [ -b "${MYELIN_MEDIA_DEVICE:-}" ]; then
    /sbin/blockdev --setra 4096 "$MYELIN_MEDIA_DEVICE" 2>/dev/null || :
fi
/sbin/blockdev --setra 4096 "$system" 2>/dev/null || :
mkdir -p "$target"

case "$root_fs" in
    btrfs)
        [ -x /sbin/mkfs.btrfs ] || fail "mkfs.btrfs is missing from the live environment."
        if [ -z "$root_part" ] || [ "$format_root" -eq 1 ]; then
            /sbin/mkfs.btrfs -f -L MYELINROOT "$system" >/dev/null
        fi
        if [ "$enable_timeshift" -eq 1 ]; then
            mount -t btrfs "$system" "$target"
            for subvol in @ @var @home @snapshots @domains; do
                [ -e "$target/$subvol" ] || /sbin/btrfs subvolume create "$target/$subvol" >/dev/null
            done
            umount "$target"
            mount -t btrfs -o subvol=@,compress=zstd:3,noatime "$system" "$target"
            mkdir -p "$target/var" "$target/home" "$target/.snapshots"
            mount -t btrfs -o subvol=@var,compress=zstd:3,noatime "$system" "$target/var"
            if [ -n "$home_part" ] && [ -b "$home_part" ]; then
                mount "$home_part" "$target/home"
            else
                mount -t btrfs -o subvol=@home,compress=zstd:3,noatime "$system" "$target/home"
            fi
            mount -t btrfs -o subvol=@snapshots,compress=zstd:3,noatime "$system" "$target/.snapshots"
            mkdir -p "$target/var/lib/myelin/domains" "$target/var/lib/myelin/etc-upper" "$target/var/lib/myelin/etc-work"
            mount -t btrfs -o subvol=@domains,compress=zstd:3,noatime "$system" "$target/var/lib/myelin/domains"
        else
            mount -t btrfs -o compress=zstd:3,noatime "$system" "$target"
            if [ -n "$home_part" ] && [ -b "$home_part" ]; then
                mkdir -p "$target/home"
                mount "$home_part" "$target/home"
            fi
        fi
        ;;
    xfs)
        [ -x /sbin/mkfs.xfs ] || fail "mkfs.xfs is missing from the live environment."
        if [ -z "$root_part" ] || [ "$format_root" -eq 1 ]; then
            /sbin/mkfs.xfs -f -L MYELINROOT "$system" >/dev/null
        fi
        mount -t xfs -o noatime "$system" "$target"
        if [ -n "$home_part" ] && [ -b "$home_part" ]; then
            mkdir -p "$target/home"
            mount "$home_part" "$target/home"
        fi
        ;;
    ext4|*)
        root_fs=ext4
        if [ -z "$root_part" ] || [ "$format_root" -eq 1 ]; then
            /sbin/mke2fs -q -t ext4 -L MYELINROOT -E lazy_itable_init=1,lazy_journal_init=1 "$system"
        fi
        mount -t ext4 -o noatime,nobarrier,commit=600,data=writeback "$system" "$target"
        if [ -n "$home_part" ] && [ -b "$home_part" ]; then
            mkdir -p "$target/home"
            mount "$home_part" "$target/home"
        fi
        ;;
esac

# --- Payload --------------------------------------------------------------
stage "INSTALLING"
extract_total=$(cat "$media/setup/payload.tar-bytes" 2>/dev/null || :)
if [ -n "$extract_total" ]; then
    printf 'MYELIN_EXTRACT_TOTAL %s\n' "$(( (extract_total + 10239) / 10240 ))"
fi
# Verify the archive checksum in parallel with extraction to read it once.
payload_hash=$(awk '$2 == "myelinos.tar.zst" {print $1}' /payload.sha256 2>/dev/null || :)
grep -v ' myelinos.tar.zst$' /payload.sha256 >/run/payload-small.sha256 2>/dev/null || :
if [ -s /run/payload-small.sha256 ]; then
    (cd "$media" && sha256sum -c /run/payload-small.sha256 >/dev/null)
fi
if [ -n "$payload_hash" ]; then
    (sha256sum "$media/myelinos.tar.zst" >/run/payload.actual) &
    verify_pid=$!
fi
extract_rc=0
/sbin/tar --zstd --numeric-owner --no-xattrs --no-acls -xpf "$media/myelinos.tar.zst" \
    --checkpoint=1000 --checkpoint-action=echo='MYELIN_EXTRACT %u' -C "$target" || extract_rc=$?
if [ -n "$payload_hash" ]; then
    wait "$verify_pid" || :
    [ "$(awk '{print $1}' /run/payload.actual)" = "$payload_hash" ] ||
        fail "The installation payload is corrupt. Reinstall from the medium."
fi
[ "$extract_rc" -eq 0 ] || fail "Extracting the filesystem failed."

# --- System configuration -------------------------------------------------
stage "CONFIGURING"
mkdir -p "$target/boot/efi" "$target/dev" "$target/proc" "$target/sys" "$target/run"
mount -t vfat "$esp" "$target/boot/efi"
mount -t devtmpfs devtmpfs "$target/dev"
mount -t proc proc "$target/proc"
mount -t sysfs sysfs "$target/sys"
if [ -d "$target/run/systemd" ]; then mount --bind /run "$target/run"; fi

chroot_bin=$(command -v chroot || printf '/sbin/chroot')
[ -x "$chroot_bin" ] || [ -x /sbin/chroot ] && chroot_bin=${chroot_bin:-/sbin/chroot}
if [ -x /sbin/chroot ]; then chroot_bin=/sbin/chroot; fi

if [ -n "$hostname" ]; then
    printf '%s\n' "$hostname" >"$target/etc/hostname"
    printf '127.0.0.1 localhost\n::1 localhost\n127.0.1.1 %s\n' "$hostname" >"$target/etc/hosts"
fi
mkdir -p "$target/etc/myelin" "$target/etc/systemd/network"
printf '%s\n' "$domain_tier" >"$target/etc/myelin/default-tier"
if [ "$offline" -eq 1 ]; then
    # Offline install: only resources that were prepared on the medium are
    # used. A pre-staged package repository is copied for later use.
    printf '1\n' >"$target/etc/myelin/offline-install"
    if [ -d "$media/setup/offline-repo" ]; then
        mkdir -p "$target/var/cache/myelin/offline-repo"
        cp -a "$media/setup/offline-repo/." "$target/var/cache/myelin/offline-repo/"
    fi
fi
printf '[Match]\nName=en* eth*\n\n[Network]\nDHCP=yes\n' >"$target/etc/systemd/network/20-wired.network"
if [ -f "$target/usr/lib/systemd/system/systemd-networkd.service" ]; then
    mkdir -p "$target/etc/systemd/system/multi-user.target.wants"
    ln -sf /usr/lib/systemd/system/systemd-networkd.service "$target/etc/systemd/system/multi-user.target.wants/systemd-networkd.service"
fi
if [ ! -x "$target$target_shell" ]; then
    target_shell=/bin/bash
fi
"$chroot_bin" "$target" /usr/sbin/useradd --create-home --shell "$target_shell" "$username" ||
    fail "Could not create the user account."
if grep -q '^wheel:' "$target/etc/group" 2>/dev/null; then
    "$chroot_bin" "$target" /usr/sbin/usermod -aG wheel "$username" || :
fi
printf '%s:%s\n' "$username" "$user_password" | "$chroot_bin" "$target" /usr/sbin/chpasswd ||
    fail "Could not set the user password."
printf 'root:%s\n' "$root_password" | "$chroot_bin" "$target" /usr/sbin/chpasswd ||
    fail "Could not set the root password."

# sudo authenticates with the administrator (root) password given during
# installation instead of the invoking user's password.
if [ -f "$target/etc/sudoers" ] && grep -qE '^[@#]includedir /etc/sudoers\.d' "$target/etc/sudoers"; then
    mkdir -p "$target/etc/sudoers.d"
    printf '# Authenticate with the administrator (root) password.\nDefaults rootpw\n' \
        >"$target/etc/sudoers.d/10-myelin-rootpw"
    chmod 0440 "$target/etc/sudoers.d/10-myelin-rootpw"
elif [ -f "$target/etc/sudoers" ]; then
    cp -p "$target/etc/sudoers" "$target/etc/sudoers.myelin-backup"
    printf '\n# Authenticate with the administrator (root) password.\nDefaults rootpw\n' \
        >>"$target/etc/sudoers"
fi
mkdir -p "$target/var/lib/AccountsService/icons" "$target/var/lib/AccountsService/users"
python3 - "$target/var/lib/AccountsService/icons/$username" <<'PYAVATAR' 2>/dev/null || :
import struct, sys, zlib
w, h = 128, 128
rows = []
for y in range(h):
    row = bytearray([0])
    for x in range(w):
        dx, dy = x - 64, y - 64
        if dx * dx + dy * dy <= 62 * 62:
            # Head or shoulders silhouette in light slate on deep blue
            head = (x - 64) ** 2 + (y - 46) ** 2 <= 20 ** 2
            body = (x - 64) ** 2 / (36 ** 2) + (y - 102) ** 2 / (30 ** 2) <= 1.0 and y >= 72
            if head or body:
                row.extend((226, 232, 240, 255))
            else:
                row.extend((37, 99, 235, 255))
        else:
            row.extend((0, 0, 0, 0))
    rows.append(bytes(row))
raw = b"".join(rows)
def chunk(tag, data):
    return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xffffffff)
png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(raw, 6)) + chunk(b"IEND", b"")
open(sys.argv[1], "wb").write(png)
PYAVATAR
chmod 0644 "$target/var/lib/AccountsService/icons/$username" 2>/dev/null || :
cp "$target/var/lib/AccountsService/icons/$username" "$target/home/$username/.face" 2>/dev/null || :
"$chroot_bin" "$target" /bin/chown "$username:$username" "/home/$username/.face" 2>/dev/null || :
cat >"$target/var/lib/AccountsService/users/$username" <<ACCTS
[User]
Icon=/var/lib/AccountsService/icons/$username
SystemAccount=false
ACCTS
chmod 0644 "$target/var/lib/AccountsService/users/$username"
if [ -n "$desktop_json" ] && [ -f "$desktop_json" ]; then
    cp "$desktop_json" "$target/etc/myelin/installer-choices.json"
    chmod 0644 "$target/etc/myelin/installer-choices.json"
fi
# Enable the non-interactive first-boot application of installer choices.
if [ -e "$target/etc/systemd/system/multi-user.target.wants/myelin-firstboot.service" ] ||
    [ -e "$target/usr/lib/systemd/system/myelin-firstboot.service" ]; then
    "$chroot_bin" "$target" /usr/bin/systemctl enable myelin-firstboot.service >/dev/null 2>&1 || :
fi
root_uuid=$(/sbin/blkid -c /dev/null -s UUID -o value "$system")
esp_uuid=$(/sbin/blkid -c /dev/null -s UUID -o value "$esp")
root_partuuid=$(/sbin/blkid -c /dev/null -s PARTUUID -o value "$system")
[ -n "$root_uuid" ] && [ -n "$esp_uuid" ] && [ -n "$root_partuuid" ] ||
    fail "Could not identify the new partitions."
home_uuid=
home_fstype=
if [ -n "$home_part" ] && [ -b "$home_part" ]; then
    home_uuid=$(/sbin/blkid -c /dev/null -s UUID -o value "$home_part" 2>/dev/null || :)
    home_fstype=$(/sbin/blkid -c /dev/null -s TYPE -o value "$home_part" 2>/dev/null || :)
fi
if [ "$root_fs" = "btrfs" ] && [ "$enable_timeshift" -eq 1 ]; then
    cat >"$target/etc/fstab" <<FSTAB
UUID=$root_uuid / btrfs subvol=@,compress=zstd:3,ro,noatime 0 0
UUID=$root_uuid /var btrfs subvol=@var,compress=zstd:3,defaults,noatime 0 0
UUID=$root_uuid /.snapshots btrfs subvol=@snapshots,compress=zstd:3,defaults,noatime 0 0
UUID=$root_uuid /var/lib/myelin/domains btrfs subvol=@domains,compress=zstd:3,defaults,noatime 0 0
overlay /etc overlay lowerdir=/etc,upperdir=/var/lib/myelin/etc-upper,workdir=/var/lib/myelin/etc-work,x-systemd.requires-mounts-for=/var 0 0
UUID=$esp_uuid /boot/efi vfat umask=0077 0 2
FSTAB
    if [ -n "$home_uuid" ]; then
        printf 'UUID=%s /home %s defaults,nodev,nosuid,noatime 0 2\n' "$home_uuid" "${home_fstype:-auto}" >>"$target/etc/fstab"
    else
        printf 'UUID=%s /home btrfs subvol=@home,compress=zstd:3,defaults,nodev,nosuid,noatime 0 0\n' "$root_uuid" >>"$target/etc/fstab"
    fi
    mkdir -p "$target/etc/timeshift"
    cat >"$target/etc/timeshift/timeshift.json" <<TSCFG
{
  "backup_device_uuid" : "$root_uuid",
  "parent_device_uuid" : "",
  "do_first_run" : "false",
  "btrfs_mode" : "true",
  "include_btrfs_home_for_backup" : "true",
  "include_btrfs_home_for_restore" : "true",
  "stop_cron_emails" : "true",
  "schedule_monthly" : "false",
  "schedule_weekly" : "false",
  "schedule_daily" : "true",
  "schedule_hourly" : "false",
  "schedule_boot" : "true",
  "count_monthly" : "2",
  "count_weekly" : "3",
  "count_daily" : "5",
  "count_hourly" : "6",
  "count_boot" : "3",
  "snapshot_size" : "0",
  "snapshot_count" : "0",
  "date_format" : "%Y-%m-%d %H:%M:%S",
  "exclude" : [],
  "exclude-apps" : []
}
TSCFG
elif [ "$root_fs" = "btrfs" ]; then
    printf 'UUID=%s / btrfs compress=zstd:3,defaults,noatime 0 0\nUUID=%s /boot/efi vfat umask=0077 0 2\n' "$root_uuid" "$esp_uuid" >"$target/etc/fstab"
else
    printf 'UUID=%s / %s defaults,noatime 0 1\nUUID=%s /boot/efi vfat umask=0077 0 2\n' "$root_uuid" "$root_fs" "$esp_uuid" >"$target/etc/fstab"
fi
tr -d '-' </proc/sys/kernel/random/uuid >"$target/etc/machine-id"
chmod 0444 "$target/etc/machine-id"
printf 'LANG=%s\n' "$locale" >"$target/etc/locale.conf"
if [ -e "$target/usr/share/zoneinfo/$timezone" ]; then
    ln -sf "/usr/share/zoneinfo/$timezone" "$target/etc/localtime"
fi
mkdir -p "$target/etc/sysctl.d"
cat >"$target/etc/sysctl.d/99-myelin-hardening.conf" <<'SYSCTL'
kernel.kptr_restrict = 2
kernel.dmesg_restrict = 1
kernel.unprivileged_bpf_disabled = 1
kernel.yama.ptrace_scope = 2
fs.protected_hardlinks = 1
fs.protected_symlinks = 1
net.ipv4.conf.all.rp_filter = 1
net.ipv4.conf.default.rp_filter = 1
SYSCTL

if [ "$offline" -eq 0 ] && { [ -f "$media/setup/netinstall" ] || { [ -n "$pkg_list" ] && [ -s "$pkg_list" ]; }; }; then
    if ! grep -q '^nameserver ' /etc/resolv.conf 2>/dev/null || grep -q '^nameserver 127\.0\.0\.53$' /etc/resolv.conf 2>/dev/null; then
        if command -v udhcpc >/dev/null 2>&1 && [ -x /etc/udhcpc.script ]; then
            ip link set lo up 2>/dev/null || :
            for iface in /sys/class/net/*; do
                name=${iface##*/}
                [ "$name" = "lo" ] && continue
                ip link set "$name" up 2>/dev/null || :
                udhcpc -t 3 -T 2 -n -q -i "$name" -s /etc/udhcpc.script 2>/dev/null && break || :
            done
        fi
    fi
    rm -f "$target/etc/resolv.conf"
    if [ -s /etc/resolv.conf ] && grep -vq '127\.0\.0\.53' /etc/resolv.conf 2>/dev/null; then
        cp -L /etc/resolv.conf "$target/etc/resolv.conf" 2>/dev/null || :
    fi
    if [ ! -s "$target/etc/resolv.conf" ]; then
        printf 'nameserver 1.1.1.1\nnameserver 8.8.8.8\n' >"$target/etc/resolv.conf"
    fi
fi

if [ "$offline" -eq 0 ] && { [ -f "$media/setup/netinstall" ] || { [ -n "$pkg_list" ] && [ -s "$pkg_list" ]; }; } && [ -f "$media/setup/alpm-bootstrap.tar.zst" ]; then
    /sbin/tar --zstd --no-xattrs --no-acls -xpf "$media/setup/alpm-bootstrap.tar.zst" -C "$target"
    [ ! -f "$target/usr/bin/curl" ] || chmod 0755 "$target/usr/bin/curl"
    "$chroot_bin" "$target" /sbin/ldconfig || :
fi

if [ "$offline" -eq 0 ] && [ -f "$media/setup/netinstall" ] && [ -f "$media/setup/alpm-bootstrap.tar.zst" ]; then
    stage "PACKAGES"
    printf 'MYELIN_STAGE SYNC\n'
    MYELIN_PROGRESS=1 "$chroot_bin" "$target" /usr/bin/axon sync ||
        printf 'MYELIN_WARN repository sync failed\n'
    if [ -s "$media/setup/desktop-packages.txt" ]; then
        d_total=$(grep -c . "$media/setup/desktop-packages.txt" || :)
        d_idx=0
        while IFS= read -r d_pkg; do
            [ -n "$d_pkg" ] || continue
            d_idx=$((d_idx + 1))
            printf 'MYELIN_STAGE INSTALL %s/%s %s\n' "$d_idx" "$d_total" "$d_pkg"
            MYELIN_PROGRESS=1 "$chroot_bin" "$target" /usr/bin/axon install "$d_pkg" --profile desktop ||
                printf 'MYELIN_WARN desktop %s failed\n' "$d_pkg"
        done <"$media/setup/desktop-packages.txt"
        "$chroot_bin" "$target" /bin/sh -eu <<'GNOME_PREP' || printf 'MYELIN_WARN gnome finalize warning\n'
prof=/var/lib/myelin/store/profiles/desktop/overlay
schemas=/usr/share/glib-2.0/schemas
if [ -d "$prof/usr" ]; then
    cp /usr/lib/os-release "$prof/usr/lib/os-release" 2>/dev/null || true
    mkdir -p "$prof$schemas" "$prof/etc/gdm" "$prof/usr/share/polkit-1/rules.d" /etc/systemd/system/user@.service.d
    printf "[org.gnome.login-screen]\nlogo=''\n\n[org.gnome.mutter]\noverlay-key=''\n\n[org.gnome.desktop.interface]\nenable-hot-corners=false\ncolor-scheme='prefer-dark'\n\n[org.gnome.shell.keybindings]\ntoggle-overview=@as []\ntoggle-application-view=@as []\n" >"$prof$schemas/99_myelinos.gschema.override"
    printf "[daemon]\nWaylandEnable=true\n" >"$prof/etc/gdm/custom.conf"
    if [ -f "$prof/usr/lib/polkit-1/polkit-agent-helper-1" ]; then
        chmod 4755 "$prof/usr/lib/polkit-1/polkit-agent-helper-1"
    fi
    cat >"$prof/usr/share/polkit-1/rules.d/49-myelin-admin.rules" <<'POLKIT'
polkit.addAdminRule(function(action, subject) {
    return ["unix-group:wheel", "unix-user:0"];
});
polkit.addRule(function(action, subject) {
    if (action.id == "org.freedesktop.policykit.exec" && subject.local && subject.active) {
        var prog = action.lookup("program");
        if (prog == "/usr/bin/myelin" || prog == "/bin/sh" || prog == "/usr/bin/sh") {
            return polkit.Result.AUTH_ADMIN_KEEP;
        }
    }
});
POLKIT
    printf "[Service]\nEnvironment=XDG_RUNTIME_DIR=/run/user/%%i\n" >/etc/systemd/system/user@.service.d/50-myelin-runtime-dir.conf
    mkdir -p "$prof/usr/lib/environment.d"
    printf 'GLYCIN_DISABLE_SANDBOX=i-know-the-risks\n' >"$prof/usr/lib/environment.d/90-glycin.conf"
    grep -q GLYCIN_DISABLE_SANDBOX /etc/environment 2>/dev/null || \
        printf 'GLYCIN_DISABLE_SANDBOX=i-know-the-risks\n' >>/etc/environment
    ln -sfn /usr/lib/systemd/system/graphical.target /etc/systemd/system/default.target
    LD_LIBRARY_PATH="$prof/usr/lib:/usr/lib" "$prof/usr/bin/glib-compile-schemas" "$prof$schemas" || \
        glib-compile-schemas "$prof$schemas" || \
        printf 'MYELIN_WARN glib-compile-schemas failed\n'
    [ -s "$prof$schemas/gschemas.compiled" ] || printf 'MYELIN_WARN missing gschemas.compiled\n'
    if [ -x "$prof/usr/bin/gdk-pixbuf-query-loaders" ] && [ -d "$prof/usr/lib/gdk-pixbuf-2.0/2.10.0/loaders" ]; then
        LD_LIBRARY_PATH="$prof/usr/lib:/usr/lib" \
        GDK_PIXBUF_MODULEDIR="$prof/usr/lib/gdk-pixbuf-2.0/2.10.0/loaders" \
        "$prof/usr/bin/gdk-pixbuf-query-loaders" >"$prof/usr/lib/gdk-pixbuf-2.0/2.10.0/loaders.cache" 2>/dev/null || true
    fi
    for theme in "$prof"/usr/share/icons/*; do
        if [ -f "$theme/index.theme" ]; then
            LD_LIBRARY_PATH="$prof/usr/lib:/usr/lib" \
            GDK_PIXBUF_MODULE_FILE="$prof/usr/lib/gdk-pixbuf-2.0/2.10.0/loaders.cache" \
            "$prof/usr/bin/gtk4-update-icon-cache" -f "$theme" 2>/dev/null || \
                gtk-update-icon-cache -f "$theme" 2>/dev/null || true
        fi
    done
    if [ -f "$prof/usr/lib/gdk-pixbuf-2.0/2.10.0/loaders.cache" ]; then
        sed -i "s|$prof||g" "$prof/usr/lib/gdk-pixbuf-2.0/2.10.0/loaders.cache" 2>/dev/null || true
    fi
fi
GNOME_PREP
    fi
fi

if [ "$offline" -eq 0 ] && [ -n "$pkg_list" ] && [ -s "$pkg_list" ]; then
    stage "PACKAGES"
    total=$(grep -c . "$pkg_list" || :)
    index=0
    printf 'MYELIN_STAGE SYNC\n'
    MYELIN_PROGRESS=1 "$chroot_bin" "$target" /usr/bin/axon sync ||
        printf 'MYELIN_WARN repository sync failed\n'
    while IFS="$(printf '\t')" read -r profile package; do
        [ -n "$package" ] || continue
        index=$((index + 1))
        printf 'MYELIN_STAGE INSTALL %s/%s %s\n' "$index" "$total" "$package"
        MYELIN_PROGRESS=1 "$chroot_bin" "$target" /usr/bin/axon install "$package" --profile "$profile" ||
            printf 'MYELIN_WARN %s failed\n' "$package"
    done <"$pkg_list"
fi

stage "BOOTLOADER"
kernel=$(cat "$media/boot/kernel-name")
cp "$media/boot/vmlinuz" "$target/boot/$kernel"
cp "$media/boot/kernel-config" "$target/boot/config-${kernel#vmlinuz-}"

root_flags=
boot_prefix=
fs_mod=ext2
case "$root_fs" in
    btrfs)
        fs_mod=btrfs
        if [ "$enable_timeshift" -eq 1 ]; then
            root_flags="rootflags=subvol=@ ro "
            boot_prefix="/@"
        else
            root_flags="ro "
        fi
        ;;
    xfs)
        fs_mod=xfs
        ;;
esac

grub_cfg_body=$(cat <<GRUB
insmod part_gpt
insmod $fs_mod
insmod ls
insmod cat
insmod echo
insmod reboot
insmod halt
if [ "\$grub_platform" = "efi" ]; then
    insmod efifwsetup
fi
search --no-floppy --fs-uuid --set=root $root_uuid
set timeout=2
menuentry 'MyelinOS' {
    linux ${boot_prefix}/boot/$kernel root=PARTUUID=$root_partuuid ${root_flags}rootwait rw
}
if [ "\$grub_platform" = "efi" ]; then
    menuentry 'UEFI Firmware Settings' {
        fwsetup
    }
fi
menuentry 'Reboot' {
    reboot
}
menuentry 'Shutdown' {
    halt
}
GRUB
)

if [ -d /sys/firmware/efi ]; then
    for rel in "EFI/BOOT:BOOTX64.EFI" "EFI/MYELINOS:grubx64.efi"; do
        dir_part=${rel%%:*}
        file_part=${rel#*:}
        efi_dir="$target/boot/efi/$dir_part"
        mkdir -p "$efi_dir"
        cp "$media/boot/installed.efi" "$efi_dir/$file_part"
        if [ -d "$media/boot/grub/x86_64-efi" ]; then
            mkdir -p "$efi_dir/x86_64-efi"
            cp -f "$media/boot/grub/x86_64-efi/"*.mod "$efi_dir/x86_64-efi/" 2>/dev/null || :
            cp -f "$media/boot/grub/x86_64-efi/moddep.lst" "$efi_dir/x86_64-efi/" 2>/dev/null || :
        fi
        printf '%s\n' "$grub_cfg_body" >"$efi_dir/grub.cfg"
    done
    if command -v python3 >/dev/null 2>&1 && [ -d /sys/firmware/efi/efivars ]; then
        esp_partuuid=$(/sbin/blkid -c /dev/null -s PARTUUID -o value "$esp" 2>/dev/null || :)
        if [ -n "$esp_partuuid" ]; then
            python3 - "$esp" "$esp_partuuid" <<'UEFI_BOOT' || :
import fcntl, os, pathlib, struct, sys

esp_dev, partuuid = sys.argv[1], sys.argv[2]
efivars = pathlib.Path("/sys/firmware/efi/efivars")
guid_global = "8be4df61-93ca-11d2-aa0d-00e098032b8c"
esp_name = os.path.basename(esp_dev)
part_num = int(pathlib.Path(f"/sys/class/block/{esp_name}/partition").read_text().strip())
part_start = int(pathlib.Path(f"/sys/class/block/{esp_name}/start").read_text().strip())
part_size = int(pathlib.Path(f"/sys/class/block/{esp_name}/size").read_text().strip())
p = partuuid.split("-")
part_guid = struct.pack("<IHH", int(p[0], 16), int(p[1], 16), int(p[2], 16)) + bytes.fromhex(p[3] + p[4])
desc = "MyelinOS".encode("utf-16-le") + b"\x00\x00"
fpath = "\\EFI\\MYELINOS\\grubx64.efi".encode("utf-16-le") + b"\x00\x00"
dp = (
    struct.pack("<BBHIQQ", 0x04, 0x01, 42, part_num, part_start, part_size) + part_guid + b"\x02\x02"
    + struct.pack("<BBH", 0x04, 0x04, 4 + len(fpath)) + fpath
    + b"\x7f\xff\x04\x00"
)
opt = struct.pack("<IH", 1, len(dp)) + desc + dp
used, slot = set(), None
for f in efivars.iterdir():
    name = f.name
    if name.startswith("Boot") and name.endswith(f"-{guid_global}") and len(name) == 8 + 1 + len(guid_global):
        try:
            num = int(name[4:8], 16)
            used.add(num)
            data = f.read_bytes()
            if slot is None and len(data) >= 10 + len(desc) and data[10:10 + len(desc)] == desc:
                slot = num
        except Exception:
            pass
if slot is None:
    slot = next(i for i in range(0x10000) if i not in used)

def write_efivar(var_name, payload):
    path = efivars / f"{var_name}-{guid_global}"
    if path.exists():
        fd = os.open(path, os.O_RDONLY)
        try:
            flags = struct.unpack("i", fcntl.ioctl(fd, 0x80086601, b"\x00\x00\x00\x00"))[0]
            if flags & 0x10:
                fcntl.ioctl(fd, 0x40086602, struct.pack("i", flags & ~0x10))
        except Exception:
            pass
        finally:
            os.close(fd)
    path.write_bytes(b"\x07\x00\x00\x00" + payload)

write_efivar(f"Boot{slot:04X}", opt)
order_path = efivars / f"BootOrder-{guid_global}"
existing = order_path.read_bytes()[4:] if order_path.exists() else b""
entries = [struct.unpack("<H", existing[i:i+2])[0] for i in range(0, len(existing) - 1, 2)]
new_order = [slot] + [e for e in entries if e != slot]
write_efivar("BootOrder", b"".join(struct.pack("<H", e) for e in new_order))
UEFI_BOOT
        fi
    fi
else
    "$chroot_bin" "$target" /usr/sbin/grub-install --target=i386-pc --recheck "$target_disk" ||
        fail "Legacy BIOS GRUB installation failed."
    mkdir -p "$target/boot/grub"
    printf '%s\n' "$grub_cfg_body" >"$target/boot/grub/grub.cfg"
fi
sync
if [ "$root_fs" = "btrfs" ] && [ "$enable_timeshift" -eq 1 ]; then
    /sbin/btrfs property set "$target" ro true 2>/dev/null || :
fi

stage "DONE"
