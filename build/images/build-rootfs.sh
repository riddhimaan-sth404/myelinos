#!/usr/bin/env bash
# MyelinOS Base Rootfs Assembler & Verification Script (§36.2, §53, §54)
# Builds pinned release binaries (--locked) and bakes them into an FHS MyelinOS rootfs.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
ROOTFS="${1:-/tmp/myelinos-rootfs}"
TARGET_DIR="${CARGO_TARGET_DIR:-/tmp/myelin-linux-target}"

echo "=== Building MyelinOS Platform Release Binaries (--locked) ==="
cd "${REPO_ROOT}"
CARGO_TARGET_DIR="${TARGET_DIR}" cargo build --release --locked \
    -p myelin-cli \
    -p myelind \
    -p myelin-privileged-helpers

echo "=== Assembling MyelinOS Rootfs at ${ROOTFS} ==="
rm -rf "${ROOTFS}"
mkdir -p "${ROOTFS}"/{etc/myelin,usr/bin,usr/libexec,usr/lib/systemd/system,var/lib/myelin,run/myelin,tmp}
chmod 1777 "${ROOTFS}/tmp"

# 1. OS Identity (/etc/os-release)
cat > "${ROOTFS}/etc/os-release" <<'EOF'
NAME="MyelinOS"
ID=myelinos
VERSION="0.1.0-alpha.0"
VERSION_ID="0.1"
PRETTY_NAME="MyelinOS 0.1 (LFS Base + Platform v0.1)"
HOME_URL="https://github.com/riddhimaan-sth404/myelinos"
EOF

# 2. Privilege-separated system accounts (§7.2)
cat > "${ROOTFS}/etc/passwd" <<'EOF'
root:x:0:0:root:/root:/bin/sh
myelin-t0:x:900:900:Myelin T0 Orchestrator:/var/lib/myelin:/usr/sbin/nologin
myelin-t1:x:901:901:Myelin T1 Policy Service:/var/lib/myelin:/usr/sbin/nologin
EOF

cat > "${ROOTFS}/etc/group" <<'EOF'
root:x:0:
myelin-t0:x:900:
myelin-t1:x:901:
EOF

# 3. Install baked-in MyelinOS binaries
install -m 0755 "${TARGET_DIR}/release/myelin" "${ROOTFS}/usr/bin/myelin"
install -m 0755 "${TARGET_DIR}/release/myelind" "${ROOTFS}/usr/bin/myelind"
install -m 0755 "${TARGET_DIR}/release/myelin-t2-helper" "${ROOTFS}/usr/libexec/myelin-t2-helper"

# 4. Install systemd service units & package manifest
install -m 0644 "${REPO_ROOT}/system/service-units/"*.service "${ROOTFS}/usr/lib/systemd/system/"
install -m 0644 "${REPO_ROOT}/build/packages/base-packages.json" "${ROOTFS}/etc/myelin/base-packages.json"

# 5. Generate SHA-256 SBOM & artifact digest manifest (§40, §54)
(
    cd "${ROOTFS}"
    find usr etc -type f | sort | xargs sha256sum > "${ROOTFS}/etc/myelin/sbom.sha256"
)

echo "=== Verifying Baked-in MyelinOS Binaries ==="
"${ROOTFS}/usr/bin/myelin" status --json
"${ROOTFS}/usr/bin/myelin" probe
"${ROOTFS}/usr/bin/myelind" --check
"${ROOTFS}/usr/libexec/myelin-t2-helper" --check

echo "=== MyelinOS Rootfs Assembled & Verified: ${ROOTFS} ==="
