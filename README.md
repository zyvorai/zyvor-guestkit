<div align="center">

# GuestKit

[![CI](https://img.shields.io/github/actions/workflow/status/zyvorai/zyvor-guestkit/ci.yml?branch=main&style=flat-square&labelColor=1d1d1f&label=CI)](https://github.com/zyvorai/zyvor-guestkit/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/guestkit?style=flat-square&color=0071e3&labelColor=1d1d1f)](https://crates.io/crates/guestkit)
[![PyPI](https://img.shields.io/pypi/v/zyvor-guestkit?style=flat-square&color=0071e3&labelColor=1d1d1f)](https://pypi.org/project/zyvor-guestkit/)
[![License: Zyvor Production 2.0](https://img.shields.io/badge/License-Zyvor%20Production%202.0-0071e3?style=flat-square&labelColor=1d1d1f)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-engine%20%C2%B7%20CLI%20%C2%B7%20agent-dea584?style=flat-square&labelColor=1d1d1f&logo=rust&logoColor=white)](Cargo.toml)
[![GHCR](https://img.shields.io/badge/GHCR-zyvorai-0071e3?style=flat-square&labelColor=1d1d1f&logo=github)](https://github.com/orgs/zyvorai/packages)
[![Docs](https://img.shields.io/badge/Docs-zyvorai.github.io%2Fzyvor--guestkit-0071e3?style=flat-square&labelColor=1d1d1f)](https://zyvorai.github.io/zyvor-guestkit/)

[![Book a demo](https://img.shields.io/badge/Book_a_demo-0071e3?style=for-the-badge)](https://zyvor.dev/schedule?utm_source=github&utm_medium=guestkit&utm_campaign=readme_hero)
[![30-day PoC](https://img.shields.io/badge/30--day_PoC-000000?style=for-the-badge)](https://zyvor.dev/poc?utm_source=github&utm_medium=guestkit&utm_campaign=readme_hero)
[![Quickstart](https://img.shields.io/badge/Quickstart-5e9cff?style=for-the-badge)](#quickstart)

<img src="docs/social/guestkit-hero-dark.jpg" alt="GuestKit - Know it will boot. Before you power it on." width="100%">

### Know it will boot. Before you power it on.

**Offline VM intelligence and migration assurance.** GuestKit reads a VM disk while the guest is off, scores first-boot readiness 0–100, repairs it through a plan you can read, and certifies cutover with a signed Passport.

**6 disk formats** · **0–100 boot score** · **0 appliance daemons** · **8 migration targets** · **Zyvor Production Licence**

[Gallery](docs/gallery.md) · [Docs](https://zyvorai.github.io/zyvor-guestkit/) · [Product](https://zyvor.dev/guestkit?utm_source=github&utm_medium=guestkit&utm_campaign=readme_hero) · [Wiki](https://github.com/zyvorai/zyvor-guestkit/wiki) · [30-day Enterprise trial](docs/enterprise-trial-install.md)

</div>

---

## What's new

| Release | What changed |
|---|---|
| **1.3.4** | Fixes: `command_with_mounts` now bind-mounts `/dev`, `/proc` and `/sys` so `update-grub` works in the chroot; `mount` no longer remounts a `noload` ext* filesystem read-write in place, which left a journal that failed fsck at boot. The published `guestkitd` is built with the agent feature and checked against QGA before release |
| **1.3.3** | New web console in `console/`: Overview, Machines (Inspect, Doctor, Plan, Repair preview and apply, Passport, Profiles, Files, Ask, History), Compare as a worker job, and a Cluster page that lists KubeVirt and Kairon VMs with a Platform column; sign-in matches the API (local operator or SSO). The in-guest agent answers the QGA commands FluxVM needs: `guest-ssh-{add,remove,get}-authorized-keys`, `guest-set-user-password` (behind `capabilities.accounts`), `guest-get-vcpus` and `guest-get-memory-blocks`; `guest-suspend-*` now returns an error instead of a fake success. The release workflow publishes the static agent as a plain `guestkitd` asset |
| **1.3.2** | Offline `guestkit image-audit` and `image-audit-diff`: hardening, boot, identity, network (NET-001..012), cloudinit (CI-001..051), multidisk (MDISK, 2+ disks) and opt-in telecom (TEL-001..013) scopes, SARIF, waivers, baselines, custom rules. See [Offline image audit](docs/features/offline-audit.md) and the [changelog](CHANGELOG.md) |
| **1.3.1** | Licensing and docs only: Zyvor Production Licence terms and SPDX headers, docs and social cards refreshed; no new commands |
| **1.3.0** | Supply chain and assurance: `guestkit cve` (OpenVEX/CSAF, EPSS/KEV, offline DB), `attest create|verify` (in-toto/DSSE), secrets scanner v2, `host-check`, `passport show` and `passport diff`, `migrate-assess --explain`, `-o yaml`, and a working `--cache-dir`; Python 3.10 minimum; releases ship tar.gz only |
| **1.2.11** | Security hardening: guest paths resolve chroot-style, mount/archive/cpio traversal closed, guest filesystems mount `nodev,nosuid`, `read_file` refuses non-regular files and caps at 1 GiB, NBD lock moved to `/run/lock` or `XDG_RUNTIME_DIR`, job ids restricted to `[A-Za-z0-9._-]`, plus loop/NBD cleanup, GPT, mdstat and `grep` option-injection fixes |
| **1.2.10** | Disk access works on Ubuntu 26.04 (loop and NBD readiness is read from sysfs, so `root:disk 0660` device nodes no longer time out); VHDX, VDI, VHD and VMDK images are detected; nine RustSec advisories cleared |
| **Agent (1.2.6)** | Per-container eBPF network policy and BPF-LSM controls in the guest agent (`guestkit.netpolicy` / `guestkit.lsm`), off by default, audit first, enforce only under a time-bound lease |
| **1.2.5** | Offline inject on `run_migrate_repair`: hostname, network, users, services, first-boot scripts, cloud-init, AD rejoin, Windows KMS and RDP, appended to the repair plan |
| **1.2.5** | Online snapshots freeze the filesystem through the privileged helper, so KubeVirt snapshots of PVC-backed VMs work with the unprivileged agent |
| **1.2.5** | Linux agent connects to the virtio channel on stock distros (udev rule shipped in DEB, RPM and tarball); concurrent NBD mounts no longer race |
| **1.2.2** | Web Image Vault reaches TUI parity: inventory tabs, Assurance (plan, passport, repair preview and gated apply), Profiles and Files |
| **1.2.0** | `guestkit-qemu` assured QEMU/VirtIO runtime, `guestkit vm`, `virtctl-guestkit guestfs`, the cutover bundle and `guestkit shrink` for oversized disks |

Full history: [CHANGELOG.md](CHANGELOG.md).

## Why GuestKit

Every hypervisor exit fails the same way: you discover the disk was broken **at 2am**, in the cutover window, after power-on. GuestKit reads the disk **while the guest is off** — qcow2, VMDK, VHDX, VHD, VDI or raw — through its own pure-Rust engine (NBD or loop mount). There is no appliance daemon and no "power it on and see".

| When this happens… | GuestKit gives you… |
|---|---|
| "Will it boot?" is answered at power-on | An offline **doctor** score (0–100) with a root-cause chain for each blocker |
| Each migration relies on scripts and tribal knowledge | Structured plans in JSON/YAML and a CI gate on the same score |
| Cutover weekend is full of surprises | Hypervisor-aware **migrate-plan** and day-0 packs, for 8 targets |
| There is no audit trail of what was checked | A signed **Cutover Passport** per disk |
| Repairs are hand edits inside a mounted image | Fix plans you can read, applied with backups and rollback |
| Migration order is guessed by hand | `fleet wave-plan`: dependency-aware waves |

Fixes are never implicit. Repairs go through a plan you can read, applied with backups and rollback, and the same score drives the CI gate, the signed Cutover Passport, and assured QEMU launch.

<a id="-see-it-in-action"></a>

<table>
<tr>
<td valign="top" width="33%">
<b>Boot-readiness scoring</b><br>
First-boot probability 0–100, the blockers explained, and a reviewable fix plan.<br>
<a href="docs/cutover-offline.md">The cutover problem</a>
</td>
<td valign="top" width="33%">
<b>Offline repair</b><br>
Repairs go through a plan you can read, applied with backups and rollback.<br>
<a href="docs/capabilities.md">What you can do</a>
</td>
<td valign="top" width="33%">
<b>Migration assurance</b><br>
The same score drives the CI gate, the signed Cutover Passport and assured QEMU launch.<br>
<a href="docs/quick-start.md">Quick start</a>
</td>
</tr>
<tr>
<td valign="top" width="33%">
<b>Engine and formats</b><br>
A pure-Rust engine over qcow2, VMDK, VHDX, VHD, VDI and raw, through NBD or loop mount.<br>
<a href="docs/platform-layout.md">Platform layout</a>
</td>
<td valign="top" width="33%">
<b>Suite hand-offs</b><br>
Export with Transiva, convert and deploy with h2kvm, assure with GuestKit, operate on Zorvia or Zeus OS.<br>
<a href="docs/who-does-what.md">Who does what</a>
</td>
<td valign="top" width="33%">
<b>CLI, TUI, web, CI</b><br>
CLI, TUI, QEMU, Python, web console, in-guest agent and a GitHub Action.<br>
<a href="docs/web-stack-ghcr.md">Run the web stack</a>
</td>
</tr>
</table>

<div align="center">

**100+** subcommands · **6** disk formats · **0** appliance daemons · **8** migration targets · **Zyvor Production Licence**

</div>

![Capabilities at a glance: Assure, Repair, Certify, Surfaces](docs/ux/readme-capabilities.jpg)

---

## See it live

<div align="center">

<img src="docs/img/console-04-doctor.jpg" alt="GuestKit console: Doctor tab showing a boot score of 74 with a high, a medium and a low finding, each with a fix" width="820">

<sub>Doctor: a boot score of 74, the verdict, and ranked findings with a fix for each.</sub>

<img src="docs/img/console-06-repair.jpg" alt="GuestKit console: Repair tab previewing the operations a repair would make" width="820">

<sub>Repair: preview every operation before anything is applied.</sub>

<img src="docs/img/console-08-cluster.jpg" alt="GuestKit console: Cluster page listing KubeVirt and Kairon VMs with a Platform column" width="820">

<sub>Cluster: KubeVirt and Kairon VMs side by side, with node, address and guest-agent state.</sub>

<sub>The web console in `console/`, in its dark theme, rendering sample data from `console/dev/mock-api.mjs`, not a live deployment. More screens and demo videos are in the <a href="docs/gallery.md">gallery</a>.</sub>

</div>

---

## How it fits together

![Read the disk offline; decide before power-on](docs/ux/readme-how-it-works.jpg)

<a id="the-cutover-problem--solved-offline"></a>

```text
  disk.qcow2 / .vmdk / .vhdx / .vhd / .vdi / .raw
                    │
                    ▼
         ┌──────────────────────┐
         │  Pure-Rust engine    │──►  doctor 0–100 + blockers
         │  NBD / loop mount    │──►  migrate-plan YAML
         └──────────────────────┘──►  Passport · repair · CI gate
                    │                 guestkit-qemu (assured launch)
      CLI · TUI · QEMU · Python · Web · Agent · GitHub Action
```

**Export with [Transiva](https://github.com/zyvorai/zyvor-transiva) (Zyvor Production Licence) → convert & deploy with [h2kvm](https://github.com/zyvorai/zyvor-h2kvm) (Zyvor Production Licence) → assure with [GuestKit](https://github.com/zyvorai/zyvor-guestkit) (Zyvor Production Licence) → operate on [Zorvia](https://github.com/zyvorai/zyvor-zorvia) or [Zeus OS](https://zyvor.dev/zeus-os?utm_source=github&utm_medium=guestkit&utm_campaign=readme_suite).** Run and manage VMs with [FluxVM](https://github.com/zyvorai/zyvor-fluxvm). [Who does what](docs/who-does-what.md) · [h2kvm integration](docs/h2kvm-at-a-glance.md)

Architecture in depth: [docs/architecture/overview.md](docs/architecture/overview.md).

---

<a id="quick-start"></a>

## Quickstart

**Ways to install:** the CLI from source (Linux), the release tarball, or the Python package from PyPI.

### Prerequisites

- Linux x86_64 with `sudo`. The commands below are for Debian or Ubuntu.
- `build-essential` (a C compiler and linker), `git`, `curl`, `qemu-utils`, and a stable Rust toolchain from [rustup](https://rustup.rs).
- Root to open a disk: GuestKit attaches it with `losetup` or `qemu-nbd` and mounts it.

### Build and first check

This route was run on a clean Ubuntu 24.04 server; the build took about 11 minutes on 4 vCPUs.

```bash
sudo apt-get update && sudo apt-get install -y build-essential git curl qemu-utils
curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal && . ~/.cargo/env
git clone https://github.com/zyvorai/zyvor-guestkit.git && cd zyvor-guestkit
cargo build --release --bin guestkit
target/release/guestkit --version

# any Linux disk image will do; this downloads an Ubuntu 24.04 cloud image
curl -fL -o vm.qcow2 https://cloud-images.ubuntu.com/noble/current/noble-server-cloudimg-amd64.img
sudo target/release/guestkit image-audit vm.qcow2 --fail-on high     # exit 0 = nothing at that level, 2 = findings
```

More to try on the same disk:

```bash
sudo target/release/guestkit doctor vm.qcow2 --target proxmox --explain
sudo target/release/guestkit migrate-plan vm.qcow2 --target kvm --export plan.yaml
sudo target/release/guestkit passport emit vm.qcow2 --target kvm -o passport.json
sudo target/release/guestkit image-audit root.qcow2 data.qcow2     # one VM, several disks: adds the multidisk scope
```

With the v1.3.4 release tarball:

```bash
# v1.3.4 GitHub Release (tar.gz only, no RPM/COPR) — crates.io `guestkit` is still 0.3.2
curl -fsSL -O https://github.com/zyvorai/zyvor-guestkit/releases/download/v1.3.4/guestkit-1.3.4-linux-amd64.tar.gz
tar xzf guestkit-1.3.4-linux-amd64.tar.gz && cd guestkit-1.3.4-linux-amd64
./install.sh                    # host deps (qemu-utils, nbd); run ./guestkit in place or add it to PATH
export PATH="$PWD:$PATH"

guestkit doctor vm.qcow2 --target proxmox --explain
guestkit migrate-plan vm.vmdk --target kvm --export plan.yaml
guestkit passport emit vm.qcow2 --target kvm -o passport.json
guestctl tui vm.qcow2           # Assurance · preview · export
guestkit image-audit vm.qcow2 --fail-on high   # hardening, boot, identity, network, cloudinit (since 1.3.2)
guestkit image-audit root.qcow2 data.qcow2     # one VM, several disks: adds the multidisk scope (since 1.3.2)
guestkit-qemu plan vm.qcow2 --json   # assurance → QEMU definition (build from source: not in the tarball)
```

`cargo build --release` without `--bin` also builds `guestctl`, `guestkit-qemu` and `virtctl-guestkit` ([Prerequisites and build](docs/prerequisites-and-build.md)).

### Python

The PyPI package [`zyvor-guestkit`](https://pypi.org/project/zyvor-guestkit/) (prebuilt wheels for Linux x86_64, Python 3.10 or newer; releases before 1.3.2 do not include `image-audit`). On Debian and Ubuntu install it into a virtual environment, and run as root to open a disk:

```bash
sudo apt-get install -y python3-venv qemu-utils
python3 -m venv gk && gk/bin/pip install zyvor-guestkit
sudo gk/bin/python -c 'import guestkit; print(guestkit.run_doctor("vm.qcow2", target="kvm", explain=True))'
```

**Install check:** the tarball commands name the v1.3.4 release assets and have not been run against the published files; if a URL answers 404, use PyPI (`zyvor-guestkit`) or build from source (`cargo build --release`, see [Prerequisites](docs/prerequisites-and-build.md)). `image-audit` is in 1.3.2 and later.

### Uninstall

Nothing is installed system-wide by the steps above apart from the distribution packages. Delete the `zyvor-guestkit` checkout, the `gk` virtual environment and the downloaded image. `rustup self uninstall` removes the Rust toolchain if you installed it only for this. If you ran `make install`, delete the installed `guestkit` binary (default prefix `$HOME/.local`).

### Limits

- `image-audit` is in 1.3.2 and later. The crates.io `guestkit` crate is an old 0.3.2.
- Linux only for opening disks; no LVM or LUKS inner filesystems in `image-audit` (see [Maturity](#maturity)).

Targets (each command lists its own accepted set in `--help`): `kvm` · `proxmox` · `qemu` · `kubevirt` · `aws` · `azure` · `gcp` · `hyperv`. Host needs: Linux with `qemu-img`, `losetup` and `qemu-nbd` (Debian/Ubuntu `qemu-utils`), plus the `loop` and `nbd` kernel modules. Attaching and mounting a disk needs root: run as root, or GuestKit calls `sudo` for `losetup`, `qemu-nbd`, `modprobe`, `mount` and `umount`. On Ubuntu 26.04 the `/dev/loopN` and `/dev/nbdN` nodes are created on demand and are `root:disk 0660`, so unprivileged reads need `sudo`, the `disk` group or a udev rule: see [Prerequisites](docs/prerequisites-and-build.md#device-node-permissions-ubuntu-2604-and-other-recent-kernels).

Full quick start, shrink and Python examples: [docs/quick-start.md](docs/quick-start.md).

**Offline image audit** — `guestkit image-audit IMAGE [DISK2 ...]` checks a disk image (or several disks of one VM), or an already mounted guest root directory, for hardening problems and boot hazards without booting it: `--scope hardening|boot|identity|network|cloudinit|multidisk|telecom|all` (the default `all` is the first five, plus `multidisk` when two or more disks are given; `telecom`, DPDK/SR-IOV readiness, is opt-in and never above Low), `-o text|json|yaml|sarif`, `--fail-on SEVERITY` (exit 2), `--rules`, `--waivers`, `--baseline`. `guestkit image-audit-diff OLD NEW` compares two images or saved JSON reports. Rule tables, confidence levels, SARIF and waivers: [docs/features/offline-audit.md](docs/features/offline-audit.md).

**MCP server** — `guestkit mcp-serve <image> [--target kvm]` is a stdio [MCP](https://modelcontextprotocol.io) server exposing six read-only evidence tools for one disk image. Build with `cargo build --release --features mcp`. Registry name `io.github.zyvorai/guestkit`; OCI image `ghcr.io/zyvorai/guestkit-mcp`. Opening a disk needs loop/NBD, so the container must run as root with `--privileged` (or `SYS_ADMIN` plus devices) despite its `nonroot` default user. See [docs/guides/MCP.md](docs/guides/MCP.md) and [DOCKER.md](docs/guides/DOCKER.md#install-from-the-mcp-registry-oci).

---

<a id="documentation"></a>

## Documentation

| Goal | Document |
|------|----------|
| Docs site | [zyvorai.github.io/zyvor-guestkit](https://zyvorai.github.io/zyvor-guestkit/) |
| Docs home | [docs/README.md](docs/README.md) · [INDEX](docs/INDEX.md) |
| DevOps runbooks | [docs/devops](docs/devops/README.md) |
| Feature guide | [guestkit-user-feature-guide.md](docs/guestkit-user-feature-guide.md) |
| h2kvm integration | [h2kvm integration](docs/features/hyper2kvm-integration.md) |
| Offline image audit | [offline-audit.md](docs/features/offline-audit.md) · [research notes](docs/RESEARCH.md) |
| CLI reference | [cli-guide.md](docs/user-guides/cli-guide.md) · `guestkit --help` · `guestkit commands` |
| QEMU / VirtIO runtime | [qemu-runtime.md](docs/features/qemu-runtime.md) |
| Dump virsh → GuestKit | [virsh-to-guestkit.md](docs/user-guides/virsh-to-guestkit.md) |
| Architecture | [overview](docs/architecture/overview.md) |

The complete map, with the changelog and roadmap, is in [docs/documentation-map.md](docs/documentation-map.md).

## Go deeper

- <a id="gallery"></a>**Gallery:** console screenshots and demo videos — [docs/gallery.md](docs/gallery.md).
- <a id="who-does-what-users"></a>**Who does what:** the suite split and the libvirt/virsh map — [docs/who-does-what.md](docs/who-does-what.md).
- <a id="h2kvm-integration"></a>**h2kvm integration:** [docs/h2kvm-at-a-glance.md](docs/h2kvm-at-a-glance.md).
- <a id="what-you-can-do"></a>**What you can do:** assure, plan, certify, repair, launch — [docs/capabilities.md](docs/capabilities.md).
- <a id="run-the-web-stack-ghcr"></a>**Web stack (GHCR):** [docs/web-stack-ghcr.md](docs/web-stack-ghcr.md).
- <a id="platform-layout"></a>**Platform layout:** [docs/platform-layout.md](docs/platform-layout.md).
- <a id="repository"></a>**Repository:** [docs/repository-layout.md](docs/repository-layout.md).
- <a id="prerequisites"></a><a id="build"></a>**Prerequisites and build:** [docs/prerequisites-and-build.md](docs/prerequisites-and-build.md); `docs/` and this README are authoritative.

## Source-available, Enterprise

**Source-available under the Zyvor Production Licence v2.0.** This repo. A 30-day trial is available on request from sales@zyvor.dev (a paid evaluation Order at no charge); production and any other use needs a paid Order under the Zyvor Production Licence v2.0. See [pricing](https://zyvor.dev/pricing). Full offline **doctor**, migrate-plan, repair, fleet, policy · CLI · TUI · Python · self-hosted web/workers.

**Enterprise — buy for programs.** Same engine — **not** a locked doctor. Command Center · Portfolio · Assurance · Migration Factory · Passport Authority · OIDC / RBAC / audit · SLA · air-gap · hypervisor exit workshops.

[30-day Enterprise trial](docs/enterprise-trial-install.md) · [Pricing](https://zyvor.dev/pricing?utm_source=github&utm_medium=guestkit&utm_campaign=readme_edition)

**Trial expired or want a guided evaluation?** [Book a demo](https://zyvor.dev/schedule?utm_source=github&utm_medium=guestkit&utm_campaign=readme_edition) or [start a 30-day PoC](https://zyvor.dev/poc?utm_source=github&utm_medium=guestkit&utm_campaign=readme_edition) — no email needed. [sales@zyvor.dev](mailto:sales@zyvor.dev) remains as a fallback.

---

## Maturity

GuestKit is at **v1.3.4** (crates.io `guestkit` is still 0.3.2). The architecture overview states the engine's scope plainly:

| Area | Status |
|---|---|
| Pure-Rust parsing: partition tables, filesystem signatures, evidence schema, boot engine, assurance APIs | Shipped |
| Web UI (`deploy/ui`: inventory, Assurance, Profiles, Files), GHCR `zyvor-ui` | Shipped |
| New web console (`console/`: Overview, Machines, Compare, Cluster) | In 1.3.3 as source; not yet in a published image. Tested in a browser against a real zyvor-api and worker; the Kairon machine list was checked against the mock API only |
| In-process QCOW2 read | Partial: format detection and selective reads; full cluster walk defers to `qemu-nbd` |
| File access inside guests | Through loop devices / `qemu-nbd` and a host mount, not in-process ext4/NTFS parsers |
| `guestkit shrink` | Narrow by design: a single/last ext2/3/4 partition, MBR or GPT, no LVM/LUKS; other layouts are reported and left untouched |
| GHCR web stack (`deploy/docker-compose.ghcr.yml`) | Eval only: unauthenticated, do not expose beyond localhost |
| Guest-agent eBPF policy and LSM | Opt-in: gated by `capabilities.ebpf`, off by default |
| `guestkit image-audit` (hardening, boot, identity, network, cloudinit) | Since 1.3.2. Read-only and static: findings carry `confirmed`, `likely` or `heuristic` confidence, and `notes` list every limit hit. No LVM or LUKS inner filesystems, no SCAP/OVAL, no CIS control mapping. Disk images need the same loop/NBD host setup as other commands; a mounted directory does not |
| `image-audit --scope telecom` | Since 1.3.2, opt-in and not in `all`. Static checks of configuration, module index files and an initramfs listing (gzip, zstd, plain; xz, lz4 and bzip2 are skipped with a note). Command-line findings are `likely` only, because a hypervisor or orchestrator can pass parameters the image lacks. Cannot see actual hardware, IOMMU groups or NUMA placement |
| `image-audit --scope network` | Since 1.3.2. Parses cloud-init network-config, netplan, NetworkManager keyfiles, ifupdown and ifcfg together; hypervisor-dependent interface names (NET-002) are Low and `likely` because the target hypervisor is not visible offline |
| `image-audit --scope cloudinit` | Since 1.3.2, part of `all`. Static and read-only: parses `cloud.cfg`, `cloud.cfg.d/*.cfg` and NoCloud seeds as data and never runs cloud-init or `runcmd`/`bootcmd`. Lockout findings (CI-030, CI-031) are `likely` only, because the effective configuration is approximated (a later file replaces an earlier top-level key; `merge_how` deep-merging is not modelled) and platform-injected keys are invisible; unknown top-level keys (CI-010) are Low and heuristic against a schema snapshot |
| `image-audit --scope multidisk` (`image-audit DISK1 DISK2 ...`) | Since 1.3.2. Static and read-only; only runs with two or more disks. The real-image path (reading extra disks' signatures through libguestfs) is compile-checked only, not exercised against real multi-disk images. A root filesystem spanning disks (root on LVM/md across disks) is unsupported |
| SARIF output | Waived findings are emitted with SARIF `suppressions`; whether a given dashboard honours them is unconfirmed (GitHub code scanning is reported to ignore them), so use `--waivers` to drop findings from an upload |

---

## Part of the Zyvor stack

| Product | Role next to GuestKit |
|---|---|
| **GuestKit** | Offline VM assurance: boot score, repair, Cutover Passport |
| **[Transiva](https://github.com/zyvorai/zyvor-transiva)** | Exports VMs out of the source hypervisor, upstream of GuestKit |
| **[h2kvm](https://github.com/zyvorai/zyvor-h2kvm)** | Converts and deploys to KVM; uses the GuestKit Python package for offline fixes |
| **[Zorvia](https://github.com/zyvorai/zyvor-zorvia)** | KubeVirt VM platform to operate the migrated VMs |
| **[FluxVM](https://github.com/zyvorai/zyvor-fluxvm)** | Runs and manages VMs; production run, network and TTL sit there, not in `guestkit vm`. Its `fluxvm-image` crate depends on guestkit as a library through a relative path (`../../../guestkit`, features `registry-write`, `agent`), so it builds against a sibling checkout, not a release |
| **Kairon** (`kaironctl import preflight`) | Runs `guestkit doctor` from `PATH`, and with `--audit` also `guestkit image-audit`; needs a guestkit that has `image-audit`, which is in 1.3.2 and later. See [Consumers](docs/features/offline-audit.md#consumers) |

→ [zyvor.dev](https://zyvor.dev)

---

## Support

A 30-day trial is available on request from sales@zyvor.dev (a paid evaluation Order at no charge); production and any other use needs a paid Order under the Zyvor Production Licence v2.0. See [pricing](https://zyvor.dev/pricing). If it helps you, you can donate any amount you like: <https://zyvor.dev/donate>. A donation is voluntary and supports development and maintenance. It is not a purchase: it buys no support, SLA, features, priority or license, and it is not tax-deductible (Zyvor AI Labs Private Limited is a company, not a charity). Zyvor Enterprise (supported releases, SLAs, a named contact and enterprise features) is separate: [sales@zyvor.dev](mailto:sales@zyvor.dev).

## License

**Free, with no order** ([GuestKit Free Use Addendum](FREE-USE-ADDENDUM.md)): evaluate on any number of nodes for 60 days (no production use), or run up to 3 nodes, production included. This applies where other text here says a paid order is needed.

GuestKit is source-available under the **[Zyvor Production Licence v2.0](LICENSE)** (SPDX `LicenseRef-Zyvor-Production-2.0`, also in [LICENSES/](LICENSES/LicenseRef-Zyvor-Production-2.0.txt)). A 30-day trial is available on request from sales@zyvor.dev (a paid evaluation Order at no charge); production and any other use needs a paid Order under the Zyvor Production Licence v2.0. Buy / get a quote: [zyvor.dev/buy](https://zyvor.dev/buy) · [sales@zyvor.dev](mailto:sales@zyvor.dev). See [NOTICE](NOTICE) and `docs/legal/`.

**Price:** INR 4,999 per seat per year incl. 18% GST in India; US$50 per seat per year excl. tax elsewhere. Buy: [zyvor.dev/buy](https://zyvor.dev/buy). Orders of USD 5,000 or more and quotes are invoiced in USD through Skydo.

**Zyvor Enterprise** adds what production teams ask for: supported releases, deployment and upgrade guidance, priority incident triage, a named technical contact and 24x7 critical intake. Production support, SLAs, and Zyvor Enterprise products are licensed separately. Plans and terms: [docs/SUBSCRIPTION-MODEL.md](docs/SUBSCRIPTION-MODEL.md) · [Pricing](https://zyvor.dev/pricing?utm_source=github&utm_medium=guestkit&utm_campaign=readme_license) · [sales@zyvor.dev](mailto:sales@zyvor.dev).

Report vulnerabilities privately per [SECURITY.md](SECURITY.md). More at [zyvor.dev/guestkit](https://zyvor.dev/guestkit?utm_source=github&utm_medium=guestkit&utm_campaign=readme_footer) · [docs](https://zyvor.dev/docs?utm_source=github&utm_medium=guestkit&utm_campaign=readme_footer) · [blog](https://zyvor.dev/blog?utm_source=github&utm_medium=guestkit&utm_campaign=readme_footer).

---

<div align="center">

### Know every disk will boot before cutover weekend

[![Book a demo](https://img.shields.io/badge/Book_a_demo-0071e3?style=for-the-badge)](https://zyvor.dev/schedule?utm_source=github&utm_medium=guestkit&utm_campaign=readme_footer)
[![30-day PoC](https://img.shields.io/badge/Start_a_30--day_PoC-000000?style=for-the-badge)](https://zyvor.dev/poc?utm_source=github&utm_medium=guestkit&utm_campaign=readme_footer)
[![Pricing](https://img.shields.io/badge/Pricing-1d1d1f?style=for-the-badge)](https://zyvor.dev/pricing?utm_source=github&utm_medium=guestkit&utm_campaign=readme_footer)
[![Contact sales](https://img.shields.io/badge/Contact_sales-5e9cff?style=for-the-badge)](mailto:sales@zyvor.dev?subject=GuestKit)
[![Star on GitHub](https://img.shields.io/github/stars/zyvorai/zyvor-guestkit?style=for-the-badge&logo=github&label=Star&color=2997ff)](https://github.com/zyvorai/zyvor-guestkit)

</div>
