# GuestKit overview

What GuestKit does, the console, installing and first checks, maturity by area and where it fits.

[Back to the README](https://github.com/zyvorai/zyvor-guestkit/blob/main/README.md)

## What's new

| Release | What changed |
|---|---|
| **1.4.1** | `guestkit qga` synchronises with the guest agent before each command, so a late reply to an earlier request is not taken as the answer. `users.unlock` reports the password state correctly and `nobody` is listed as a system account |
| **1.4.0** | Agent methods to enable, disable and mask units, lock and unlock users and set their expiry (off by default), and `packages.rebootRequired`. `reboot` and `shutdown` are refused during a package operation unless forced |
| **1.3.7** | Guest health no longer reports false DNS problems or disk pressure |
| **1.3.6** | Tighter checks on agent package, unit and file operations, and a `zbus` security update (building needs Rust 1.89 or newer) |
| **1.3.5** | Running VMs: `guestkit mcp-agent` (MCP server for a live VM, with opt-in service control), the [promise check](features/promise-check.md) across a migration, agent methods to upgrade packages and to create and delete users (both off by default), and security fixes to the agent's root helper. See the [changelog](https://github.com/zyvorai/zyvor-guestkit/blob/main/CHANGELOG.md) |
| **1.3.4** | Fixes: `command_with_mounts` now bind-mounts `/dev`, `/proc` and `/sys` so `update-grub` works in the chroot; `mount` no longer remounts a `noload` ext* filesystem read-write in place, which left a journal that failed fsck at boot. The published `guestkitd` is built with the agent feature and checked against QGA before release |
| **1.3.3** | New web console in `console/`: Overview, Machines (Inspect, Doctor, Plan, Repair preview and apply, Passport, Profiles, Files, Ask, History), Compare as a worker job, and a Cluster page that lists KubeVirt and Kairon VMs with a Platform column; sign-in matches the API (local operator or SSO). The in-guest agent answers the QGA commands FluxVM needs: `guest-ssh-{add,remove,get}-authorized-keys`, `guest-set-user-password` (behind `capabilities.accounts`), `guest-get-vcpus` and `guest-get-memory-blocks`; `guest-suspend-*` now returns an error instead of a fake success. The release workflow publishes the static agent as a plain `guestkitd` asset |
| **1.3.2** | Offline `guestkit image-audit` and `image-audit-diff`: hardening, boot, identity, network (NET-001..012), cloudinit (CI-001..051), multidisk (MDISK, 2+ disks) and opt-in telecom (TEL-001..013) scopes, SARIF, waivers, baselines, custom rules. See [Offline image audit](features/offline-audit.md) and the [changelog](https://github.com/zyvorai/zyvor-guestkit/blob/main/CHANGELOG.md) |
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

Full history: [CHANGELOG.md](https://github.com/zyvorai/zyvor-guestkit/blob/main/CHANGELOG.md).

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
<b>Boot-readiness scoring</b><br/>
First-boot probability 0–100, the blockers explained, and a reviewable fix plan.<br/>
<a href="https://github.com/zyvorai/zyvor-guestkit/blob/main/docs/cutover-offline.md">The cutover problem</a>
</td>
<td valign="top" width="33%">
<b>Offline repair</b><br/>
Repairs go through a plan you can read, applied with backups and rollback.<br/>
<a href="https://github.com/zyvorai/zyvor-guestkit/blob/main/docs/capabilities.md">What you can do</a>
</td>
<td valign="top" width="33%">
<b>Migration assurance</b><br/>
The same score drives the CI gate, the signed Cutover Passport and assured QEMU launch.<br/>
<a href="https://github.com/zyvorai/zyvor-guestkit/blob/main/docs/quick-start.md">Quick start</a>
</td>
</tr>
<tr>
<td valign="top" width="33%">
<b>Engine and formats</b><br/>
A pure-Rust engine over qcow2, VMDK, VHDX, VHD, VDI and raw, through NBD or loop mount.<br/>
<a href="https://github.com/zyvorai/zyvor-guestkit/blob/main/docs/platform-layout.md">Platform layout</a>
</td>
<td valign="top" width="33%">
<b>Suite hand-offs</b><br/>
Export with Transiva, convert and deploy with h2kvm, assure with GuestKit, operate on Zorvia or Zeus OS.<br/>
<a href="https://github.com/zyvorai/zyvor-guestkit/blob/main/docs/who-does-what.md">Who does what</a>
</td>
<td valign="top" width="33%">
<b>CLI, TUI, web, CI</b><br/>
CLI, TUI, QEMU, Python, web console, in-guest agent and a GitHub Action.<br/>
<a href="https://github.com/zyvorai/zyvor-guestkit/blob/main/docs/web-stack-ghcr.md">Run the web stack</a>
</td>
</tr>
</table>

<div align="center">

**100+** subcommands · **6** disk formats · **0** appliance daemons · **8** migration targets · **Zyvor Production Licence**

</div>

![Capabilities at a glance: Assure, Repair, Certify, Surfaces](ux/readme-capabilities.jpg)

---

## See it live

<div align="center">

<img src="img/console-04-doctor.jpg" alt="GuestKit console: Doctor tab showing a boot score of 74 with a high, a medium and a low finding, each with a fix" width="820">

<sub>Doctor: a boot score of 74, the verdict, and ranked findings with a fix for each.</sub>

<img src="img/console-06-repair.jpg" alt="GuestKit console: Repair tab previewing the operations a repair would make" width="820">

<sub>Repair: preview every operation before anything is applied.</sub>

<img src="img/console-08-cluster.jpg" alt="GuestKit console: Cluster page listing KubeVirt and Kairon VMs with a Platform column" width="820">

<sub>Cluster: KubeVirt and Kairon VMs side by side, with node, address and guest-agent state.</sub>

<sub>The web console in `console/`, in its dark theme, rendering sample data from `console/dev/mock-api.mjs`, not a live deployment. More screens and demo videos are in the <a href="https://github.com/zyvorai/zyvor-guestkit/blob/main/docs/gallery.md">gallery</a>.</sub>

</div>

---

## How it fits together

![Read the disk offline; decide before power-on](ux/readme-how-it-works.jpg)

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

**Export with [Transiva](https://github.com/zyvorai/zyvor-transiva) (Zyvor Production Licence) → convert & deploy with [h2kvm](https://github.com/zyvorai/zyvor-h2kvm) (Zyvor Production Licence) → assure with [GuestKit](https://github.com/zyvorai/zyvor-guestkit) (Zyvor Production Licence) → operate on [Zorvia](https://github.com/zyvorai/zyvor-zorvia) or [Zeus OS](https://zyvor.dev/zeus-os?utm_source=github&utm_medium=guestkit&utm_campaign=readme_suite).** Run and manage VMs with [FluxVM](https://github.com/zyvorai/zyvor-fluxvm). [Who does what](who-does-what.md) · [h2kvm integration](h2kvm-at-a-glance.md)

Architecture in depth: [docs/architecture/overview.md](architecture/overview.md).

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

With a release tarball. If v1.3.5 is not on the [releases page](https://github.com/zyvorai/zyvor-guestkit/releases) yet, use the newest release listed there (v1.3.4) and replace the version in the commands.

```bash
# v1.3.5 GitHub Release (tar.gz only, no RPM/COPR) — crates.io `guestkit` is still 0.3.2
curl -fsSL -O https://github.com/zyvorai/zyvor-guestkit/releases/download/v1.4.1/guestkit-1.4.1-linux-amd64.tar.gz
tar xzf guestkit-1.4.1-linux-amd64.tar.gz && cd guestkit-1.4.1-linux-amd64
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

`cargo build --release` without `--bin` also builds `guestctl`, `guestkit-qemu` and `virtctl-guestkit` ([Prerequisites and build](prerequisites-and-build.md)).

### Python

The PyPI package [`zyvor-guestkit`](https://pypi.org/project/zyvor-guestkit/) (prebuilt wheels for Linux x86_64, Python 3.10 or newer; releases before 1.3.2 do not include `image-audit`). On Debian and Ubuntu install it into a virtual environment, and run as root to open a disk:

```bash
sudo apt-get install -y python3-venv qemu-utils
python3 -m venv gk && gk/bin/pip install zyvor-guestkit
sudo gk/bin/python -c 'import guestkit; print(guestkit.run_doctor("vm.qcow2", target="kvm", explain=True))'
```

### Uninstall

Nothing is installed system-wide by the steps above apart from the distribution packages. Delete the `zyvor-guestkit` checkout, the `gk` virtual environment and the downloaded image. `rustup self uninstall` removes the Rust toolchain if you installed it only for this. If you ran `make install`, delete the installed `guestkit` binary (default prefix `$HOME/.local`).

### Limits

- `image-audit` is in 1.3.2 and later. The crates.io `guestkit` crate is an old 0.3.2.
- Linux only for opening disks; no LVM or LUKS inner filesystems in `image-audit` (see [Maturity](#maturity)).

Targets (each command lists its own accepted set in `--help`): `kvm` · `proxmox` · `qemu` · `kubevirt` · `aws` · `azure` · `gcp` · `hyperv`. Host needs: Linux with `qemu-img`, `losetup` and `qemu-nbd` (Debian/Ubuntu `qemu-utils`), plus the `loop` and `nbd` kernel modules. Attaching and mounting a disk needs root: run as root, or GuestKit calls `sudo` for `losetup`, `qemu-nbd`, `modprobe`, `mount` and `umount`. On Ubuntu 26.04 the `/dev/loopN` and `/dev/nbdN` nodes are created on demand and are `root:disk 0660`, so unprivileged reads need `sudo`, the `disk` group or a udev rule: see [Prerequisites](prerequisites-and-build.md#device-node-permissions-ubuntu-2604-and-other-recent-kernels).

Full quick start, shrink and Python examples: [docs/quick-start.md](quick-start.md).

**Offline image audit** — `guestkit image-audit IMAGE [DISK2 ...]` checks a disk image (or several disks of one VM), or an already mounted guest root directory, for hardening problems and boot hazards without booting it: `--scope hardening|boot|identity|network|cloudinit|multidisk|telecom|all` (the default `all` is the first five, plus `multidisk` when two or more disks are given; `telecom`, DPDK/SR-IOV readiness, is opt-in and never above Low), `-o text|json|yaml|sarif`, `--fail-on SEVERITY` (exit 2), `--rules`, `--waivers`, `--baseline`. `guestkit image-audit-diff OLD NEW` compares two images or saved JSON reports. Rule tables, confidence levels, SARIF and waivers: [docs/features/offline-audit.md](features/offline-audit.md).

**MCP server** — `guestkit mcp-serve <image> [--target kvm]` is a stdio [MCP](https://modelcontextprotocol.io) server exposing six read-only evidence tools for one disk image. Build with `cargo build --release --features mcp`. Registry name `io.github.zyvorai/guestkit`; OCI image `ghcr.io/zyvorai/guestkit-mcp`. Opening a disk needs loop/NBD, so the container must run as root with `--privileged` (or `SYS_ADMIN` plus devices) despite its `nonroot` default user. See [docs/guides/MCP.md](guides/MCP.md) and [DOCKER.md](guides/DOCKER.md#install-from-the-mcp-registry-oci).

---

<a id="documentation"></a>

## Documentation

| Goal | Document |
|------|----------|
| Docs site | [zyvorai.github.io/zyvor-guestkit](https://zyvorai.github.io/zyvor-guestkit/) |
| Docs home | [docs/README.md](README.md) · [INDEX](INDEX.md) |
| DevOps runbooks | [docs/devops](devops/README.md) |
| Feature guide | [guestkit-user-feature-guide.md](guestkit-user-feature-guide.md) |
| h2kvm integration | [h2kvm integration](features/hyper2kvm-integration.md) |
| Offline image audit | [offline-audit.md](features/offline-audit.md) · [research notes](RESEARCH.md) |
| CLI reference | [cli-guide.md](user-guides/cli-guide.md) · `guestkit --help` · `guestkit commands` |
| QEMU / VirtIO runtime | [qemu-runtime.md](features/qemu-runtime.md) |
| Dump virsh → GuestKit | [virsh-to-guestkit.md](user-guides/virsh-to-guestkit.md) |
| Architecture | [overview](architecture/overview.md) |

The complete map, with the changelog and roadmap, is in [docs/documentation-map.md](documentation-map.md).

## Go deeper

- <a id="gallery"></a>**Gallery:** console screenshots and demo videos — [docs/gallery.md](gallery.md).
- <a id="who-does-what-users"></a>**Who does what:** the suite split and the libvirt/virsh map — [docs/who-does-what.md](who-does-what.md).
- <a id="h2kvm-integration"></a>**h2kvm integration:** [docs/h2kvm-at-a-glance.md](h2kvm-at-a-glance.md).
- <a id="what-you-can-do"></a>**What you can do:** assure, plan, certify, repair, launch — [docs/capabilities.md](capabilities.md).
- <a id="run-the-web-stack-ghcr"></a>**Web stack (GHCR):** [docs/web-stack-ghcr.md](web-stack-ghcr.md).
- <a id="platform-layout"></a>**Platform layout:** [docs/platform-layout.md](platform-layout.md).
- <a id="repository"></a>**Repository:** [docs/repository-layout.md](repository-layout.md).
- <a id="prerequisites"></a><a id="build"></a>**Prerequisites and build:** [docs/prerequisites-and-build.md](prerequisites-and-build.md); `docs/` and the README are authoritative.

## Source-available, Enterprise

**Source-available under the Zyvor Production Licence v2.0.** This repo. Under the [Free Use Addendum](https://github.com/zyvorai/zyvor-guestkit/blob/main/FREE-USE-ADDENDUM.md), evaluation is free for 60 days on any number of nodes (no production use), and use on up to 3 nodes for your own internal operations, production included, is free; beyond that a paid Order is needed. See [pricing](https://zyvor.dev/pricing). Full offline **doctor**, migrate-plan, repair, fleet, policy · CLI · TUI · Python · self-hosted web/workers.

**Enterprise — buy for programs.** Same engine — **not** a locked doctor. Command Center · Portfolio · Assurance · Migration Factory · Passport Authority · OIDC / RBAC / audit · SLA · air-gap · hypervisor exit workshops.

[Pricing](https://zyvor.dev/pricing?utm_source=github&utm_medium=guestkit&utm_campaign=readme_edition)

---

## Maturity

The latest published release is **v1.3.4** and `main` is at 1.3.5 (crates.io `guestkit` is still 0.3.2). The architecture overview states the engine's scope plainly:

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
| **Kairon** (`kaironctl import preflight`) | Runs `guestkit doctor` from `PATH`, and with `--audit` also `guestkit image-audit`; needs a guestkit that has `image-audit`, which is in 1.3.2 and later. See [Consumers](features/offline-audit.md#consumers) |

→ [zyvor.dev](https://zyvor.dev)

---
