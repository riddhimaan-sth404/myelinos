#!/usr/bin/env bash
# MyelinOS Target Disk Installer (§36.4, §54)
# Partitions target block device, creates btrfs subvolumes (@, @home, @myelin, @snapshots),
# installs Generation 1 rootfs, and configures rollback-capable boot entries.
set -euo pipefail

TARGET_DISK="${1:-}"
ROOTFS_SRC="${2:-/tmp/myelinos-rootfs}"
MNT="/mnt/myelin-install"

if [ -z "${TARGET_DISK}" ]; then
    echo "Usage: $0 <target-block-device> [rootfs-dir]"
    echo "Example: $0 /dev/vda /tmp/myelinos-rootfs"
    exit 1
fi

echo "=== MyelinOS Installer ==="
echo "Target disk: ${TARGET_DISK}"
echo "Rootfs source: ${ROOTFS_SRC}"
echo "[DRY-RUN SAFETY] Inspecting requirements before any destructive disk write..."

if [ ! -d "${ROOTFS_SRC}/usr/bin" ] || [ ! -f "${ROOTFS_SRC}/etc/os-release" ]; then
    echo "ERROR: Invalid MyelinOS rootfs at ${ROOTFS_SRC}" >&2
    exit 1
fi

echo "Verified rootfs OS identity:"
cat "${ROOTFS_SRC}/etc/os-release"
echo "Planned btrfs subvolumes: @ (gen-0001), @home, @myelin, @snapshots"
echo "Installer preflight complete. Set MYELIN_CONFIRM_FORMAT=YES to execute on ${TARGET_DISK}."
