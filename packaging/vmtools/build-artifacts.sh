#!/usr/bin/env bash
# Copyright 2026 Zyvor AI Labs · https://zyvor.dev
# SPDX-License-Identifier: LicenseRef-Zyvor-Production-2.0
# Build zyvor-vm-tools release artifacts (tar.gz and iso). No deb or rpm packages.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
VERSION="${VERSION:-0.1.0}"
DIST="${ROOT}/dist/vmtools"
ISO_DIR="${DIST}/iso-root"

echo "Building guestkitd (musl)..."
cd "${ROOT}"
rustup target add x86_64-unknown-linux-musl 2>/dev/null || true
cargo build --release -p zyvor-guest-agent \
  --target x86_64-unknown-linux-musl

mkdir -p "${DIST}/linux" "${ISO_DIR}/linux"
cp "target/x86_64-unknown-linux-musl/release/guestkitd" "${DIST}/linux/guestkitd"
cp "target/x86_64-unknown-linux-musl/release/guestkitd-exec" "${DIST}/linux/guestkitd-exec"
cp "target/x86_64-unknown-linux-musl/release/guestkitctl" "${DIST}/linux/guestkitctl"
# Compatibility artifact names for pre-rebrand updaters/installers
cp "${DIST}/linux/guestkitd" "${DIST}/linux/zyvor-guest-agent"
cp "${DIST}/linux/guestkitd-exec" "${DIST}/linux/zyvor-guest-agent-exec"
cp templates/agent/guestkit-agent.service "${DIST}/linux/"
cp templates/agent/zyvor-guest-agent-exec.service "${DIST}/linux/"
cp templates/agent/zyvor-guest-updater.service "${DIST}/linux/"
cp templates/agent/zyvor-guest-updater.timer "${DIST}/linux/"
cp templates/agent/agent-policy.yaml "${DIST}/linux/"
cp templates/agent/60-zyvor-guest-agent.rules "${DIST}/linux/"
cp templates/agent/guest-agent.toml "${DIST}/linux/"
mkdir -p "${DIST}/linux/hooks/pre-snapshot"
cp templates/agent/hooks/pre-snapshot/*.sh "${DIST}/linux/hooks/pre-snapshot/"
chmod 755 "${DIST}/linux/hooks/pre-snapshot/"*.sh
tar czf "${DIST}/linux/zyvor-vm-tools-linux-amd64.tar.gz" \
  -C "${DIST}/linux" guestkitd guestkitd-exec \
  guestkit-agent.service zyvor-guest-agent-exec.service \
  zyvor-guest-updater.service zyvor-guest-updater.timer \
  agent-policy.yaml guest-agent.toml 60-zyvor-guest-agent.rules hooks
LINUX_TAR_SHA256="$(sha256sum "${DIST}/linux/zyvor-vm-tools-linux-amd64.tar.gz" | awk '{print $1}')"
echo "${LINUX_TAR_SHA256}" > "${DIST}/linux/zyvor-vm-tools-linux-amd64.tar.gz.sha256"
MANIFEST_JSON=$(printf '{"version":"%s","channel":"stable","linux_tar_sha256":"%s"}' "$VERSION" "$LINUX_TAR_SHA256")
LINUX_TAR_SIGNATURE=$(cargo run -q -p zyvor-guest-agent -- sign-manifest "${MANIFEST_JSON}" 2>/dev/null || true)
if [ -n "${LINUX_TAR_SIGNATURE}" ]; then
  echo "${LINUX_TAR_SIGNATURE}" > "${DIST}/linux/zyvor-vm-tools-linux-amd64.sig"
fi

echo "Building DEB..."
# No .deb or .rpm is built: the release ships the tar.gz, the plain guestkitd binary and the ISO.

cat > "${ISO_DIR}/linux/install.sh" <<'EOF'
#!/bin/sh
set -eu
# Paths below are relative to the root of the CD.
cd "$(dirname "$0")/.."
install -Dm755 linux/guestkitd /usr/bin/guestkitd
install -Dm755 linux/guestkitd-exec /usr/bin/guestkitd-exec
ln -sf guestkitd /usr/bin/zyvor-guest-agent
ln -sf guestkitd-exec /usr/bin/zyvor-guest-agent-exec
install -Dm644 linux/guestkit-agent.service /etc/systemd/system/guestkit-agent.service
install -Dm644 linux/zyvor-guest-agent-exec.service /etc/systemd/system/zyvor-guest-agent-exec.service
install -Dm644 linux/zyvor-guest-updater.service /etc/systemd/system/zyvor-guest-updater.service
install -Dm644 linux/zyvor-guest-updater.timer /etc/systemd/system/zyvor-guest-updater.timer
install -Dm644 linux/agent-policy.yaml /etc/zyvor/agent-policy.yaml
install -Dm644 linux/guest-agent.toml /etc/zyvor/guest-agent.toml
install -Dm644 linux/60-zyvor-guest-agent.rules /etc/udev/rules.d/60-zyvor-guest-agent.rules
mkdir -p /etc/zyvor/hooks/pre-snapshot
install -m755 linux/hooks/pre-snapshot/*.sh /etc/zyvor/hooks/pre-snapshot/ 2>/dev/null || true
if ! getent group zyvor-agent >/dev/null 2>&1; then
  addgroup --system zyvor-agent 2>/dev/null || groupadd -r zyvor-agent 2>/dev/null || true
fi
if ! getent passwd zyvor-agent >/dev/null 2>&1; then
  adduser --system --ingroup zyvor-agent --home /var/lib/zyvor --shell /usr/sbin/nologin zyvor-agent 2>/dev/null || \
    useradd -r -g zyvor-agent -d /var/lib/zyvor -s /sbin/nologin zyvor-agent 2>/dev/null || true
fi
mkdir -p /var/lib/zyvor
chown zyvor-agent:zyvor-agent /var/lib/zyvor 2>/dev/null || true
chmod 750 /var/lib/zyvor 2>/dev/null || true
udevadm control --reload 2>/dev/null || true
udevadm trigger --subsystem-match=virtio-ports --action=change 2>/dev/null || true
systemctl daemon-reload
systemctl enable --now zyvor-guest-agent-exec
systemctl enable --now guestkit-agent
systemctl enable --now zyvor-guest-updater.timer
echo "Zyvor VM Tools installed"
EOF
chmod +x "${ISO_DIR}/linux/install.sh"
# Everything install.sh reads.
for f in guestkitd guestkitd-exec guestkit-agent.service zyvor-guest-agent-exec.service \
  zyvor-guest-updater.service zyvor-guest-updater.timer agent-policy.yaml guest-agent.toml \
  60-zyvor-guest-agent.rules hooks; do
  cp -R "${DIST}/linux/${f}" "${ISO_DIR}/linux/"
done

cat > "${ISO_DIR}/manifest.json" <<EOF
{"version":"${VERSION}","product":"Zeus VM Tools","platforms":["linux-amd64","windows-amd64"],"linuxTarSha256":"${LINUX_TAR_SHA256}","linuxTarSignature":"${LINUX_TAR_SIGNATURE}"}
EOF

if command -v genisoimage >/dev/null; then
  genisoimage -o "${DIST}/zyvor-vm-tools.iso" -V ZYVOR_VM_TOOLS -r "${ISO_DIR}"
  echo "ISO: ${DIST}/zyvor-vm-tools.iso"
elif command -v mkisofs >/dev/null; then
  mkisofs -o "${DIST}/zyvor-vm-tools.iso" -V ZYVOR_VM_TOOLS -r "${ISO_DIR}"
  echo "ISO: ${DIST}/zyvor-vm-tools.iso"
fi

echo "Artifacts in ${DIST}/linux"
ls -la "${DIST}/linux"

echo "Building Windows artifacts..."
bash "${ROOT}/packaging/vmtools/windows/build-msi.sh"
mkdir -p "${DIST}/windows"
cp -a "${ROOT}/dist/vmtools/windows/"* "${DIST}/windows/" 2>/dev/null || true
