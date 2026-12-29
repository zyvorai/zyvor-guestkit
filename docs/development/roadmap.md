# Roadmap

High-level direction for GuestKit / GuestCtl. Full release notes are in [CHANGELOG.md](CHANGELOG.md).

## Shipped (recent)

- **v1.4.1** — Host-side QGA client synchronises before each command; fixes to `users.unlock` and the user inventory.
- **v1.4.0** — Unit enable/disable/mask, user lock/unlock/expiry, `packages.rebootRequired`.
- **v1.3.7** — Fixes to DNS and disk-pressure guest health.
- **v1.3.6** — Hardening of agent package, unit and file operations; `zbus` security update.
- **v1.3.5** — `guestkit mcp-agent` for running VMs, promise check across migration, `guestkit.packages.upgrade`/`status`, `guestkit.users.create`/`delete`, security fixes to the agent's root helper.
- **v1.3.4** — Fixes: `command_with_mounts` binds `/dev`, `/proc` and `/sys` into the chroot; no in-place read-write remount over a `noload` ext* mount; the published `guestkitd` is built with the agent feature and checked against QGA.
- **v1.3.3** — New web console (`console/`), Kairon machines in the cluster list, the QGA commands FluxVM needs (SSH keys, password, vCPUs, memory blocks), and the static agent published as `guestkitd`.
- **v1.3.2** — Offline `image-audit` and `image-audit-diff`: hardening, boot, identity, network and cloudinit scopes, opt-in telecom scope, SARIF, waivers, baselines, custom rules. See [offline-audit.md](../features/offline-audit.md).
- **v1.3.1** — Licensing and documentation refresh; no new commands.
- **v1.3.0** — Supply chain and assurance: `guestkit cve` (OpenVEX/CSAF, EPSS/KEV, offline DB), `attest create|verify` (in-toto/DSSE), secrets scanner v2, `host-check`, `passport show` and `passport diff`, `migrate-assess --explain`, `-o yaml`, and a working `--cache-dir`; Python 3.10 minimum; releases ship tar.gz only.
- **v1.2.11** — Security hardening: guest paths resolve chroot-style, `nodev,nosuid` guest mounts, `read_file` caps (1 GiB, regular files only), `grep` option-injection fix, mount/archive/cpio traversal closed, NBD lock moved out of `/tmp`, job-id validation, GPT/mdstat parser fixes, `zyvor-api` import hardening. Released as tar.gz only (the RPM workflow was dropped in #81 after the tag; spec files stay for local builds).
- **v1.2.10** — Ubuntu 26.04 (kernel 7.x) loop/NBD readiness via sysfs, VHDX/VDI/VHD/VMDK detection, apk version split, nine RustSec advisories cleared.
- **v1.2.7 to v1.2.9** — Release and image-build pipeline fixes (crates.io publish order, GHCR/MCP Registry jobs, `zyvor-api` Dockerfile).
- **v1.2.6** — Agent: per-container eBPF network policy and BPF-LSM controls. `guestkit mcp-serve` packaged for the MCP Registry (OCI). `exists()` follows guest symlinks. ratatui 0.30 (drops the `lru` advisory).
- **v1.2.5** — Agent: freeze/thaw go through the privileged helper (online snapshots of PVC-backed VMs no longer fail), udev rule for the virtio channel, NBD allocate+connect lock, offline inject on `run_migrate_repair`.
- **v1.2.4** — Docs: GitHub Release install, `zyvor-guestkit` on PyPI, GHCR pins, serial console without `grubby`.
- **v1.2.3** — Serial console without `grubby` (grub2, BLS, syslinux, extlinux, zipl). XFS remount, real guest `/` resolution, Windows root mounted read-write for offline `guestkitd` inject. Python package is [`zyvor-guestkit`](https://pypi.org/project/zyvor-guestkit/) on the [zyvor](https://pypi.org/user/zyvor/) account. GHCR is `ghcr.io/zyvorai`.
- **v1.2.2** — Web Image Vault TUI parity (inspect, Assurance, Profiles, Files) and `POST /api/v1/vms/:id/profile` / `explore`.
- **v1.2.0** — GuestKit-assured QEMU/VirtIO runtime (`guestkit-qemu plan|run|qmp`) — evidence → boot gate → QEMU argv + QMP day-2 control; see [qemu-runtime.md](../features/qemu-runtime.md). Dump `virsh` from the live QGA path (`guestkit qga`) — [virsh-to-guestkit.md](../user-guides/virsh-to-guestkit.md).
- **v1.1.0** — Python assurance bindings (`run_doctor` / `run_migrate_repair`), h2kvm offline fixer integration. The PyPI name is now `zyvor-guestkit` (was `hypersdk-guestkit`).
- **v1.0.0** — GitHub Action for the Passport CI gate (`action.yml`,
  dogfooded by `passport-gate-demo.yml`); CI reliability pass (missing
  `libsystemd-dev`/`libhivex-dev` on Linux runners, loop/NBD device
  permissions, stale RPM spec version, doc-test compile fixes, k3s E2E
  musl/mingw/MinIO credential fixes, `zyvor-api` mTLS bootstrap-token
  crash-loop); Helm chart CI (`helm lint`/`template` across all real
  overlays) and a manual-dispatch workflow for the NBD tests hosted
  runners can't run; native OpenAI tool-calling (rig-core), cross-run AI
  memory, and an MCP server for the AI copilot (`guestkit mcp-serve`);
  fleet dependency-aware migration waves (`fleet wave-plan`) and
  scheduled drift monitoring against a stored baseline (`fleet watch`)
- **v0.3.21** — Fixed `rescue -o reset-password` SEGV (`hivex_value_type`
  FFI signature); `ntfsfix` now actually clears the NTFS dirty flag;
  fixed Windows cross-compile break from ungated Unix-only guestfs modules
- **v0.3.20** — DevOps runbooks + wiki; package mirror; Windows AES SAM / domain-leave RunOnce; UEFI fix-grub; host package fetch; worker profiles
- **v0.3.19** — Cutover Passport (`passport emit|verify`, BitLocker hard-block, live attestation, HyperSDK/hyper2kvm suite handoff); Windows day-0 `windows-domain-leave` / `windows-timezone` / `windows-static-ip`
- **v0.3.18** — Day-0 plans (`windows-hostname`, `windows-winrm`, hardened `linux-ssh` + key inject), `Symlink`/`FileDelete` ops, Windows SAM blank rescue, `rescue --export-plan`, offline `DriverInject` via `GUESTKIT_VIRTIO_WIN` / `migrate-repair --virtio-win`, heuristic offline remediations + preview live-only tags
- **v0.3.12** — Offline Windows registry writes in fix-plan apply (`registry-write` feature, libhivex FFI)
- **v0.3.11** — Guest Control Fabric (7-tier ladder, `guest/*` APIs, Agent Doctor, airgap poll)
- **v0.3.7–0.3.10** — `zyvor-guest-agent`, Windows forensics, KubeVirt QGA, web Copilot API, k3s E2E
- **v0.3.6** — In-guest agent, offline `--inject-agent`, worker jobs, TUI LIVE / Assurance
- **v0.3.5** — Migration assurance platform (`doctor`, `migrate-plan`, `policy`, `fleet`, `forensic-diff`)
- **v0.3.3–0.3.4** — `guestctl` binary, user release tarballs, TUI theming
- **v0.3.1** — VM migration (fstab/crypttab rewriter), Windows registry detection, LVM cleanup

### AI Guest Agent (all phases shipped)

Phases 0–4 of the optional AI layer are complete — richer systemd/Windows evidence, semantic analysis, the agentic loop (now with native rig-core tool-calling for OpenAI and cross-run memory), local Ollama + what-if simulation, and platform integration (CIS-lite profiles, Machina export, full `.evtx` forensics, an MCP server for external hosts). See [ai-guest-agent-roadmap.md](ai-guest-agent-roadmap.md).

## In progress / next

Next work is issue-driven — pick from [GitHub Issues](https://github.com/zyvorai/zyvor-guestkit/issues) or propose a small PR.

## Parked (later)

None currently.

## Not planned

- Hosted control plane (see [zyvor-enterprise.md](../zyvor-enterprise.md))
- Automatic apply without dry-run/backup guardrails

## How to contribute

Pick an item from [GitHub Issues](https://github.com/zyvorai/zyvor-guestkit/issues) or propose a small PR with tests. See [CONTRIBUTING.md](CONTRIBUTING.md).

## Docs

- User guides: [docs/INDEX.md](../INDEX.md)
- Fix plans / rescue: [fix-plans.md](../features/fix-plans.md)
- QEMU runtime: [qemu-runtime.md](../features/qemu-runtime.md)
- Dump virsh: [virsh-to-guestkit.md](../user-guides/virsh-to-guestkit.md)
- CLI cheat sheet: [quick-reference.md](../user-guides/quick-reference.md)
- TUI: [tui-enhancements.md](../features/tui-enhancements.md)
