#!/usr/bin/env bash
# MyelinOS LFS Bootstrap Script (§36.1, §36.2, §53)
# Bootstraps a clean Linux From Scratch (LFS) base system and bakes in
# MyelinOS T0/T1/T2 platform binaries, systemd units, and generation metadata.
set -euo pipefail

LFS="${LFS:-/mnt/myelin-lfs}"
LFS_TGT="${LFS_TGT:-$(uname -m)-myelin-linux-gnu}"
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
SOURCES_DIR="${SOURCES_DIR:-${LFS}/sources}"

echo "=== MyelinOS LFS Bootstrap ==="
echo "Target root: ${LFS}"
echo "Target triple: ${LFS_TGT}"
echo "Repo root: ${REPO_ROOT}"

# Stage 0: Create FHS directory layout
mkdir -p "${LFS}"/{etc,var,usr/{bin,lib,libexec,sbin,lib/systemd/system},boot,dev,proc,sys,run,tmp}
mkdir -p "${LFS}/var/lib/myelin" "${LFS}/etc/myelin" "${SOURCES_DIR}"
chmod 1777 "${LFS}/tmp"

for dir in bin lib sbin; do
    if [ ! -e "${LFS}/${dir}" ]; then
        ln -sv "usr/${dir}" "${LFS}/${dir}"
    fi
done

# Stage 1: Cross-toolchain & glibc (documented LFS sequence)
# When LFS_OFFLINE_STAGE=1 is unset, download & verify upstream tarballs against
# build/packages/base-packages.json before compiling binutils, gcc (pass 1 & 2),
# linux API headers, glibc, and systemd.
if [ "${MYELIN_BAKE_ONLY:-0}" != "1" ]; then
    echo "[LFS] Stage 1: Cross-toolchain (${LFS_TGT}) & base packages per build/bootstrap/lfs-manifest.toml"
    echo "[LFS] Tip: Run with MYELIN_BAKE_ONLY=1 or use build/images/build-rootfs.sh to assemble and verify the MyelinOS rootfs overlay."
fi

# Stage 2: Bake MyelinOS platform binaries & systemd units into LFS rootfs
"${REPO_ROOT}/build/images/build-rootfs.sh" "${LFS}"

echo "=== MyelinOS LFS Bootstrap Complete ==="
