<div align="center">

<img src="docs/assets/hero.svg" width="100%" alt="GuestKit: know it will boot before power-on. Offline inspection and repair of VM disks.">

[![CI](https://github.com/zyvorai/zyvor-guestkit/actions/workflows/ci.yml/badge.svg)](https://github.com/zyvorai/zyvor-guestkit/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/zyvorai/zyvor-guestkit?label=release&color=0071e3)](https://github.com/zyvorai/zyvor-guestkit/releases)
[![License: Zyvor Production Licence v2.0](https://img.shields.io/badge/license-Zyvor_Production_Licence_v2.0-0071e3)](LICENSE)

[Quickstart](#quickstart) &nbsp;·&nbsp; [Documentation](https://zyvorai.github.io/zyvor-guestkit/) &nbsp;·&nbsp; [Gallery](docs/gallery.md) &nbsp;·&nbsp; [Wiki](https://github.com/zyvorai/zyvor-guestkit/wiki)

</div>

<p align="center"><b>Find the boot failure while the VM is still off.</b></p>

![GuestKit console: the Doctor tab with a boot score and ranked findings, each with a fix](docs/img/console-04-doctor.jpg)

<a id="see-it-in-action"></a><a id="-see-it-in-action"></a>

GuestKit reads a VM disk (qcow2, VMDK, VHDX, VHD, VDI or raw) while the guest is off, scores first-boot readiness 0-100, repairs it through a plan you can read, and certifies cutover with a signed Passport. The screenshot shows sample data from the console's mock API.

<a id="quick-start"></a>

## Quickstart

Linux x86_64 with `sudo`; root is needed to open a disk. On Debian or Ubuntu:

```bash
sudo apt-get update && sudo apt-get install -y build-essential git curl qemu-utils
curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal && . ~/.cargo/env
git clone https://github.com/zyvorai/zyvor-guestkit.git && cd zyvor-guestkit
cargo build --release --bin guestkit

# any Linux disk image will do; this downloads an Ubuntu 24.04 cloud image
curl -fL -o vm.qcow2 https://cloud-images.ubuntu.com/noble/current/noble-server-cloudimg-amd64.img
sudo target/release/guestkit doctor vm.qcow2 --target proxmox --explain
```

Release tarball, the PyPI package `zyvor-guestkit` and uninstall: [Install options](docs/OVERVIEW.md#quickstart). The crates.io `guestkit` crate is an old release; do not use it.

## What you get

<table>
<tr>
<td width="33%" valign="top">

**Doctor**

A boot-readiness score with a root-cause chain for each blocker.

</td>
<td width="33%" valign="top">

**Repair**

Fix plans you can read, applied with backups and rollback; never implicit.

</td>
<td width="33%" valign="top">

**Migration assurance**

`migrate-plan`, day-0 packs, dependency-aware fleet waves, a CI gate and a signed Cutover Passport. After the move, the [promise check](docs/features/promise-check.md) shows which services, ports and mounts were lost.

</td>
</tr>
<tr>
<td width="33%" valign="top">

**Image audit**

Static hardening, boot, identity, network and cloud-init checks, with SARIF output. [Offline audit](docs/features/offline-audit.md)

</td>
<td width="33%" valign="top">

**Surfaces**

CLI, TUI, Python, web console, in-guest agent and a GitHub Action.

</td>
<td width="33%" valign="top">

**MCP server**

AI agents read a disk image, or a running VM through its guest agent with no guest network. Starting and stopping services is off unless the guest's policy allows it. [MCP](docs/guides/MCP.md)

</td>
</tr>
</table>

Opening disks is Linux only, and `image-audit` does not read LVM or LUKS inner filesystems. The GHCR web stack is for evaluation only: it is unauthenticated, so keep it on localhost. [Status by area](docs/OVERVIEW.md#maturity)

## How it works

![Read the disk offline; decide before power-on](docs/ux/readme-how-it-works.jpg)

## Documentation

| Topic | Pages |
|---|---|
| Start | [Overview](docs/OVERVIEW.md) · [Quick start](docs/quick-start.md) · [All pages](docs/documentation-map.md) |
| Reference | [CLI](docs/user-guides/cli-guide.md) · [QEMU runtime](docs/features/qemu-runtime.md) |
| Running VMs | [Guest agent](docs/features/guest-agent.md) · [MCP](docs/guides/MCP.md#a-running-vm) · [Promise check](docs/features/promise-check.md) |
| <a id="who-does-what-users"></a>Fit | <a id="h2kvm-integration"></a>[Who does what](docs/who-does-what.md) · [h2kvm](docs/h2kvm-at-a-glance.md) |
| <a id="run-the-web-stack-ghcr"></a>Run it | [Web stack](docs/web-stack-ghcr.md) · [Prerequisites and build](docs/prerequisites-and-build.md) · [Enterprise trial](docs/enterprise-trial-install.md) |
| Project | [Changelog](CHANGELOG.md) · [Security](SECURITY.md) |

<a id="gallery"></a><a id="what-you-can-do"></a><a id="platform-layout"></a><a id="repository"></a><a id="prerequisites"></a><a id="build"></a><a id="documentation"></a><a id="the-cutover-problem--solved-offline"></a>

## Licence

**Free** on up to 3 nodes for your own use, production included.\
**Free to evaluate** for 60 days on any number of nodes (not for production).\
**Anything else** needs a paid order: [pricing](https://zyvor.dev/pricing) · sales@zyvor.dev

Source-available under the [Zyvor Production Licence v2.0](LICENSE) with the
[Free Use Addendum](FREE-USE-ADDENDUM.md). Those files are the terms; this is a summary.
Earlier releases keep the licence they shipped with.

Report vulnerabilities privately per [SECURITY.md](SECURITY.md). More at [zyvor.dev/guestkit](https://zyvor.dev/guestkit?utm_source=github&utm_medium=guestkit&utm_campaign=readme_footer) · [docs](https://zyvor.dev/docs?utm_source=github&utm_medium=guestkit&utm_campaign=readme_footer) · [blog](https://zyvor.dev/blog?utm_source=github&utm_medium=guestkit&utm_campaign=readme_footer).
