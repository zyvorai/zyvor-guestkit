<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/social/guestkit-banner-dark.png">
  <img src="docs/social/guestkit-banner-light.png" width="840" alt="GuestKit: know it will boot before power-on. Offline inspection and repair of VM disks.">
</picture>

[![CI](https://github.com/zyvorai/zyvor-guestkit/actions/workflows/ci.yml/badge.svg)](https://github.com/zyvorai/zyvor-guestkit/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/zyvorai/zyvor-guestkit?label=release&color=0071e3)](https://github.com/zyvorai/zyvor-guestkit/releases)
[![License: Zyvor Production Licence v2.0](https://img.shields.io/badge/license-Zyvor_Production_Licence_v2.0-0071e3)](LICENSE)

[Quickstart](#quickstart) &nbsp;·&nbsp; [Documentation](https://zyvorai.github.io/zyvor-guestkit/) &nbsp;·&nbsp; [Gallery](docs/gallery.md) &nbsp;·&nbsp; [Wiki](https://github.com/zyvorai/zyvor-guestkit/wiki)

</div>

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

| Feature | What it does |
|---|---|
| **Doctor** | A boot-readiness score with a root-cause chain for each blocker. |
| **Repair** | Fix plans you can read, applied with backups and rollback; never implicit. |
| **Migration assurance** | `migrate-plan`, day-0 packs, dependency-aware fleet waves, a CI gate and a signed Cutover Passport. |
| **Image audit** | Static hardening, boot, identity, network and cloud-init checks, with SARIF output. [Offline audit](docs/features/offline-audit.md) |
| **Surfaces** | CLI, TUI, Python, web console, in-guest agent and a GitHub Action. |
| **MCP server** | Read-only evidence tools for one disk image. [MCP](docs/guides/MCP.md) |

Opening disks is Linux only, and `image-audit` does not read LVM or LUKS inner filesystems. The GHCR web stack is for evaluation only: it is unauthenticated, so keep it on localhost. [Status by area](docs/OVERVIEW.md#maturity)

## How it works

![Read the disk offline; decide before power-on](docs/ux/readme-how-it-works.jpg)

## Documentation

| Topic | Pages |
|---|---|
| Start | [Overview](docs/OVERVIEW.md) · [Quick start](docs/quick-start.md) · [All pages](docs/documentation-map.md) |
| Reference | [CLI](docs/user-guides/cli-guide.md) · [QEMU runtime](docs/features/qemu-runtime.md) |
| <a id="who-does-what-users"></a>Fit | <a id="h2kvm-integration"></a>[Who does what](docs/who-does-what.md) · [h2kvm](docs/h2kvm-at-a-glance.md) |
| <a id="run-the-web-stack-ghcr"></a>Run it | [Web stack](docs/web-stack-ghcr.md) · [Prerequisites and build](docs/prerequisites-and-build.md) · [Enterprise trial](docs/enterprise-trial-install.md) |
| Project | [Changelog](CHANGELOG.md) · [Security](SECURITY.md) |

<a id="gallery"></a><a id="what-you-can-do"></a><a id="platform-layout"></a><a id="repository"></a><a id="prerequisites"></a><a id="build"></a><a id="documentation"></a><a id="the-cutover-problem--solved-offline"></a>

## Support

Under the [Free Use Addendum](FREE-USE-ADDENDUM.md), evaluation is free for 60 days on any number of nodes (no production use), and use on up to 3 nodes for your own internal operations, production included, is free; beyond that a paid Order is needed. See [pricing](https://zyvor.dev/pricing). If it helps you, you can donate any amount you like: <https://zyvor.dev/donate>. A donation is voluntary and supports development and maintenance. It is not a purchase: it buys no support, SLA, features, priority or license, and it is not tax-deductible (Zyvor AI Labs Private Limited is a company, not a charity). Zyvor Enterprise (supported releases, SLAs, a named contact and enterprise features) is separate: [sales@zyvor.dev](mailto:sales@zyvor.dev).

## License

**Free, with no order** ([GuestKit Free Use Addendum](FREE-USE-ADDENDUM.md)): evaluate on any number of nodes for 60 days (no production use), or run up to 3 nodes, production included. This applies where other text here says a paid order is needed.

GuestKit is source-available under the **[Zyvor Production Licence v2.0](LICENSE)** (SPDX `LicenseRef-Zyvor-Production-2.0`, also in [LICENSES/](LICENSES/LicenseRef-Zyvor-Production-2.0.txt)). Under the [Free Use Addendum](FREE-USE-ADDENDUM.md), evaluation is free for 60 days on any number of nodes (no production use), and use on up to 3 nodes for your own internal operations, production included, is free; beyond that a paid Order is needed. Buy / get a quote: [zyvor.dev/buy](https://zyvor.dev/buy) · [sales@zyvor.dev](mailto:sales@zyvor.dev). See [NOTICE](NOTICE) and `docs/legal/`.

**Price:** INR 4,999 per seat per year incl. 18% GST in India; US$50 per seat per year excl. tax elsewhere. Buy: [zyvor.dev/buy](https://zyvor.dev/buy). Orders of USD 5,000 or more and quotes are invoiced in USD through Skydo.

**Zyvor Enterprise** adds what production teams ask for: supported releases, deployment and upgrade guidance, priority incident triage, a named technical contact and 24x7 critical intake. Production support, SLAs, and Zyvor Enterprise products are licensed separately. Plans and terms: [docs/SUBSCRIPTION-MODEL.md](docs/SUBSCRIPTION-MODEL.md) · [Pricing](https://zyvor.dev/pricing?utm_source=github&utm_medium=guestkit&utm_campaign=readme_license) · [sales@zyvor.dev](mailto:sales@zyvor.dev).

Report vulnerabilities privately per [SECURITY.md](SECURITY.md). More at [zyvor.dev/guestkit](https://zyvor.dev/guestkit?utm_source=github&utm_medium=guestkit&utm_campaign=readme_footer) · [docs](https://zyvor.dev/docs?utm_source=github&utm_medium=guestkit&utm_campaign=readme_footer) · [blog](https://zyvor.dev/blog?utm_source=github&utm_medium=guestkit&utm_campaign=readme_footer).
