# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

Unreleased entries are kept in the repository-root [CHANGELOG.md](https://github.com/zyvorai/zyvor-guestkit/blob/main/CHANGELOG.md).

## [1.4.1] - 2026-12-29

### Fixed
- The host-side QEMU guest-agent client no longer takes a late reply to an earlier request as the answer to the current one: each call now synchronises with `guest-sync-delimited` first.
- `guestkit.users.unlock` reports `password_enabled` from the shadow entry, so an account that never had a password is no longer reported as having one.
- The user inventory lists `nobody` as a system account.

## [1.4.0] - 2026-12-28

### Added
- `guestkit.units.enable`, `disable`, `mask`, `unmask` and `guestkit.users.lock`, `unlock`, `setExpiry`, off by default.
- `guestkit.packages.rebootRequired`.

### Changed
- `guestkit.reboot` and `shutdown` are refused while a package operation runs, unless `force` is set.

## [1.3.7] - 2026-12-28

### Fixed
- Guest health no longer reports DNS as unhealthy when systemd-resolved has servers.
- Guest health no longer reports disk pressure because of sandbox or read-only media mounts.

## [1.3.6] - 2026-12-27

### Fixed
- Agent package install and upgrade reject names ending in `-`, and on apt accept only exact package names.
- Agent reads of user-controlled files require a regular file, and SSH key handling has a time limit.
- `guestkit.fileWrite` creates its temporary and backup files anew.
- Unit start, stop and restart reject names starting with `-`.

### Security
- Update `zbus` to 6.9 for RUSTSEC-2026-0724: a D-Bus message with an unknown header field could cut the guest agent off from the bus. Building now needs Rust 1.89 or newer.

## [1.3.5] - 2026-12-27

### Security
- Linux agent: the root helper answered any process running as `zyvor-agent` and ran disk-expansion text through a shell. It now accepts only root or the agent service, checks policy itself, runs no shell and uses its own root-owned runtime directory.

### Added
- Promise check: the pre-migration baseline now records running services, listening TCP ports, mounts and outbound peers, and post-migration validation reports which still hold. `mcp-agent` offers it as `check_promises`.
- `guestkit.packages.upgrade` and `packages.status`; long package operations run in the background.
- `guestkit.users.create` and `users.delete`, off by default (`capabilities.user_management`).
- `guestkit mcp-agent --allow-actions`: `start_service`, `stop_service` and `restart_service`. The guest's policy must also allow them under `actions.mcp` (off by default, named units only, optional expiry), and each is audited with `via=mcp`.
- `guestkit mcp-agent`: a read-only MCP server for a **running** VM, forwarding eleven tools to its guest agent, over the VM's agent channel on the host or the agent's local socket inside the guest. See the [MCP guide](https://github.com/zyvorai/zyvor-guestkit/blob/main/docs/guides/MCP.md#a-running-vm).
- The glibc release bundle is built with the `mcp` and `agent` features.

### Fixed
- Package install and SSH authorized-key commands failed with "Permission denied" because they ran unprivileged.
- Guest agent: a `systemctl` call that systemd refused was reported (and audited) as success. Start, stop, restart and remediation plans now report the failure.
- `mcp-agent`: `list_systemd_units` answered "too large" on a normal host. It now returns one short row per unit and can filter by type and state.
- Guest agent: live systemd units, jobs, login sessions and shutdown inhibitors were always empty because the D-Bus replies were read as the wrong type, so systemd state showed as `unknown`; inhibitor fields were also read two places off. A single unit lookup now reports its load, active and sub state, and unit collection takes far fewer D-Bus calls.

## [1.3.4] - 2026-12-24

### Fixed
- Guest mounts leaked into other mount namespaces on hosts where `/run` is shared (any systemd host). After `command_with_mounts`, `umount_all` could not reach the copies, so the guest filesystem stayed mounted while the NBD device was disconnected: shutdown took about 30 s, warned that `/dev/nbdN` was still connected, and left ext4 images with `needs_recovery` set. The mount root is now a private mount.
- Operations on a symlink acted on its target: every guest path was resolved through the final component. `is_symlink()` was always false for a working link, `rm(link)` deleted the target, and `ln_s()` onto an existing or dangling link created the link at the old target. `rm`, `rm_f`, `rm_rf`, `ln`, `ln_f`, `ln_s`, `ln_sf`, `mv`, `readlink`, `lreadlink`, `lstat`, `is_symlink`, `get_timezone` and `set_timezone` now keep the last component as is; parent directories are still resolved inside the guest root. This left converted Ubuntu/Debian guests with `/etc/machine-id` pointing at itself.
- Guest agent in KubeVirt guests: `guest-info` now lists commands as objects and `guest-get-timezone` returns `offset`, so virt-launcher and libvirt parse both; `guest-get-load` is implemented.
- The `guestkitd` service may use `AF_NETLINK`, so `ip addr` works and guests report their IP addresses.
- The example `zeus_url` is commented out and treated as unset, so agents no longer fail a push every minute.
- `command_with_mounts` now does what its name says. It was a plain chroot, so `update-grub`/`grub-mkconfig` failed with `grub-probe: error: cannot find a device for / (is /dev mounted?)`. It now bind-mounts the host `/dev`, `/proc` and `/sys` (recursive, made slave so unmounts never propagate to the host) into the guest root for the call and always unmounts them afterwards (also on error or panic, with a lazy-unmount fallback). Mount points that are symlinks are not followed; a bind that fails is skipped with a warning and listed in the error message. The Python signature is unchanged. A SIGKILL of the calling process can still leave the binds behind.
- `mount` of an ext* filesystem that was first mounted read-only with `noload` (as `inspect_os()` does) no longer remounts it read-write in place. The kernel cleared `needs_recovery` without replaying the journal, so guest images written afterwards could fail fsck at boot ("needs_recovery flag is clear, but journal has data"). `remount_rw` now checks the mount options with `findmnt` and, for `noload`/`norecovery` or an unknown state, unmounts and mounts fresh so the journal is replayed.

### Changed
- The `guestkitd` release asset is now built with the agent feature and the release workflow checks that it answers `guest-ping` and `guest-info` over a pty before publishing it. The v1.3.3 asset was unpacked from the musl tarball, which has no agent feature, so it started and printed `--help` but could not run the agent (#149). A manual `workflow_dispatch` run of the Release workflow builds and checks the static agent without publishing anything (#150).
- The RPM spec files (`guestkit.spec`, `guestkit-full.spec`) and `docs/development/RPM-BUILD.md` are removed; nothing built an rpm or deb any more (#148).

## [1.3.3] - 2026-12-13

### Fixed (offline audit and repair, found testing on cloud images)
- `rescue`, `repair`, `harden`, `copy`, `cleanup` and `simulate` mounted child filesystems before their parents, so every write failed with "Read-only file system" on XFS-root guests (RHEL, Rocky, Alma). Other commands mounted in random order; all now mount parents first.
- `image-audit` reported High BOOT-022/030/031 on untouched vendor cloud images: XFS and FAT tags were never read. It now takes UUID, LABEL and PARTUUID from `blkid`. GRUB variables in boot entries (`$tuned_initrd`) are no longer "missing files", and a repeated cloud-init key (Debian cloud images) is Low, not invalid YAML.
- `harden --apply` printed "APPLIED" without writing anything. It now fails and says so.
- `repair -t permissions` no longer sets Debian's `/etc/shadow` to 000 or loosens tighter modes.
- `migrate-plan --export` turned advice sentences into commands staged for first boot, and the virtio module list could not be applied. Advice is now listed as manual steps and the list is written as a file.
- `plan apply` exits non-zero when an operation fails, and honours `-b/--backup`; `plan rollback` help says it takes the backup file.
- `migrate-plan -o json --export` keeps stdout to JSON.
- `convert -f vhd` and `create -f vhd` work (qemu-img calls it `vpc`), and dynamic VHD is detected as VHD.
- `img snapshots` no longer passes a flag qemu-img does not have.
- `inspect --profile` is no longer silently dropped when a cached inspection exists.
- `validate` reports a rule it cannot evaluate as that rule's error instead of aborting.
- `scan` no longer lists installed packages as issues or calls a mode 640 file world-readable.
- `shrink` gave the shrunk GPT partition a new PARTUUID and dropped its name, so Debian cloud images (`root=PARTUUID=`) no longer booted. Both are now kept.
- LVM scans no longer leave a directory in `/run` per invocation.

See the repository-root [CHANGELOG.md](https://github.com/zyvorai/zyvor-guestkit/blob/main/CHANGELOG.md) for the 1.3.3 entries added after this mirror was last synced.

## [1.3.2] - 2026-12-03

### Fixed (install and first run)
- One unprivileged run no longer breaks later `sudo` runs with `Failed to acquire NBD allocation lock`: only root takes `/run/lock/guestkit-nbd.lock` first. The quickstart gives a source build that works on a clean Ubuntu server.

### Changed
- **`libsystemd-sys` (LGPL-2.1-or-later) is no longer a dependency.** The `journal-native` feature (still default, same name) now runs `journalctl -o json` and parses the documented JSON output in-house instead of linking libsystemd; cursors use the `__CURSOR` field with `--after-cursor`. `libsystemd-dev` is no longer needed to build. `journalctl` must be on `PATH` at run time (otherwise the existing fallback path is used, as before). Removed from `Cargo.lock` and `crates/guestkit-worker/Cargo.lock`.

### Fixed
- Journal collection through `journalctl -o json` ignored `PRIORITY` and `__REALTIME_TIMESTAMP` (journalctl emits them as JSON strings, the parser expected numbers), so priority was always 6 and the timestamp empty. Binary (byte-array) and repeated fields are now decoded too.

### Added
- **`guestkit image-audit IMAGE`** — offline hardening and boot-readiness audit over a read-only mount (no boot, no agent, no guest code executed). `--scope hardening|boot|all`, `-o text|json|yaml`, `--fail-on SEVERITY` (exit 2). Hardening: sshd (Include, first-match, weak ciphers/MACs, root/password/empty-password login, host keys and authorized keys by count only), sudoers (NOPASSWD, `!authenticate`, `!env_reset`, include dirs, file modes), PAM (`nullok`, `pam_permit` sufficient, weak hashing, no lockout), `login.defs`, accounts (extra UID 0, empty or MD5/DES password hashes, NIS entries, shadow permissions). Boot: kernel/initramfs/modules pairing, dangling or truncated boot files, BLS and GRUB entry targets, `root=`/`resume=`/fstab UUID and LABEL resolution against the image's filesystems, duplicate and network mounts without `nofail`, cloud-init and netplan validity, MAC-pinned network config. Every finding has a severity and a `confirmed|likely|heuristic` confidence; the report lists the limits that applied; no password hashes, keys or other secret values are ever copied. See `docs/features/offline-audit.md`.
- **`guestkit image-audit-diff OLD NEW`** — machine-readable diff of two audits (disk images or saved `image-audit -o json` reports): added, resolved and severity-changed findings, verdict `unchanged|improved|regressed|mixed`, `--fail-on-regression SEVERITY`. Findings are matched by rule, file and subject, not line number.
- **Hardening rules SSH-015..018, LOGIN-004, LOGIN-005**: sshd `PermitTunnel`, `GatewayPorts`, `LogLevel QUIET`, `LoginGraceTime` over 120 s or 0 (explicit values only); `login.defs` `PASS_WARN_AGE` under 7 and `SHA_CRYPT_MIN_ROUNDS` under 5000. No new dependencies. See `docs/features/offline-audit.md`.
- **Library**: new `guestkit::offline` module (`GuestRoot`, `run_audit`, `audit_hardening`, `audit_boot_readiness`, `diff_reports`, `AuditReport`, `Finding`, `Severity`, `Confidence`), `Guestfs::guest_root_dir()`, `GuestkitMcpServer::with_offline_audit()` and the MCP tool `get_offline_audit`. All additive; no existing public item changed. `GuestRoot` confines symlinks to the guest root, refuses FIFOs/devices, and caps file size (1 MiB), directory fan-out (4096), include depth (8) and files per rule group (256).
- `docs/RESEARCH.md`: survey of offline inspection tools (libguestfs, Trivy, Syft, OpenSCAP, Lynis, Amazon Inspector, gitleaks) and ranked ideas, including those rejected as duplicates of existing features (SBOM export, secrets scanning).
- **`image-audit DISK1 DISK2 ...` and `--scope multidisk`** (MDISK-001..006, 010, 020): one VM given as several disks. The first disk with an OS is mounted read-only and audited as before; the others are read for filesystem, PARTUUID, LUKS, md-RAID and LVM PV signatures (including the PV's LVM text metadata). fstab/crypttab/mdadm.conf references that match no supplied disk (severity by `nofail`/swap), partial LVM VGs, degraded or memberless md arrays, fstab `/dev/sdX`/`vdX` names that are unstable or point past the last disk, and unreferenced filesystems on extra disks. `BOOT-031` now resolves against the union of disks. Part of `--scope all` only when two or more disks are given. Library: `offline::{audit_multidisk, DiskSet, DiskInfo, DevProbe, LvmMeta, DiskRole}`, `AuditScope::Multidisk`. See `docs/features/offline-audit.md`.
- **`image-audit --scope identity`** (IDENT-001..014): baked-in identity and leftover state in the virt-sysprep sense. machine-id, DHCP leases, shell and tool history, saved random seed, cron/at spool, account-file backups, mail spool, subscription and registration identity, Salt/Chef/Puppet/Zabbix node identity, Kerberos host keytab (High), `/tmp`, crash dumps, package caches, logs. Part of `--scope all`. Contents are never copied. See `docs/features/offline-audit.md`.
- **`image-audit -o sarif`**: SARIF 2.1.0 with rules, `security-severity`, relative guest-path locations (`GUESTROOT`), stable `partialFingerprints`, notes as tool notifications and waived findings as `suppressions`.
- **`image-audit --waivers FILE`** and **`--baseline REPORT`**: reviewed accepted risks (required `reason`, optional `owner` and `expires`, `*`/`?` wildcards on id, path and subject) and "only new findings" mode. Suppressed findings leave the counts and `--fail-on` but stay in the report under `waived`; expired and stale waivers are reported in `notes`.
- **`image-audit --rules FILE`**: your own rules as YAML (`file-present`, `file-missing`, `line-matches`, `line-missing`, `max-mode`), validated strictly, run through the confined reader; findings give line numbers, never the matched content.
- **`image-audit` and `image-audit-diff` accept a mounted or extracted guest root directory** as well as a disk image (no libguestfs needed).
- Library: `offline::{audit_identity, RuleSet, CustomRule, WaiverSet, Waiver, WaivedFinding, apply_baseline, to_sarif}`, `AuditScope::Identity`, `AuditReport::waived` (omitted from JSON when empty; schema stays `guestkit.offline-audit/1`).
- `docs/RESEARCH.md`: round 3 survey (virt-sysprep, Trivy ignore files, gitleaks baselines, Wazuh SCA, SARIF).
- **`image-audit --scope network`** (NET-001..012): offline multi-NIC network-config validation over cloud-init network-config v1/v2 (inline and `/var/lib/cloud/seed`), netplan, NetworkManager keyfiles, ifupdown and ifcfg. Syntax errors, hypervisor-dependent interface names (`ens3` vs `eth0`), `set-name`/`match` conflicts, duplicate or missing DHCP/static definitions, MAC-pinned udev rules and `.link` files from a cloned VM, uninstalled netplan renderers, VLAN/bond/bridge references to undefined interfaces, NetworkManager keyfile permissions, and info notes for static addressing without a gateway or DNS. Reuses the BOOT-040/050..053 checks instead of repeating them; part of `--scope all`; works with SARIF and waivers. Library: `offline::audit_network_config`, `AuditScope::Network`. See `docs/features/offline-audit.md`.
- **`image-audit --scope telecom`** (TEL-001..013): opt-in, read-only telecom/NFV data-plane readiness checks, not part of `--scope all` and never above `Low`. Hugepages (command line, sysctl.d, tuned), `isolcpus`/`nohz_full`/`rcu_nocbs`, IOMMU (`intel_iommu`, `amd_iommu`, `iommu=pt`), `vfio`/`vfio_pci`/`vfio_iommu_type1` in `modules.dep`/`modules.builtin`, DPDK userspace (informational), VF/NIC drivers (`iavf`, `ice`, `ixgbevf`, `i40evf`, `mlx5_core`, `mlx5_ib`) for the guest kernel and in the initramfs (cpio listing of gzip/zstd/plain archives, never extracted; xz/lz4/bzip2 noted as unsupported), hugetlbfs mounts, tuned `cpu-partitioning`, cpufreq governor. Works with SARIF, waivers and baselines. See `docs/features/offline-audit.md`.
- Library: `offline::audit_telecom`, `AuditScope::Telecom`, `GuestRoot::open_regular` and `GuestRoot::read_text_capped`.
- **`image-audit --scope cloudinit`** (CI-001..051): offline cloud-init validation of `cloud.cfg`, `cloud.cfg.d/*.cfg` and NoCloud seeds, never executing guest code. YAML errors, missing `#cloud-config` header, unknown top-level keys (low, heuristic), datasource lists that cannot work off-cloud or exclude the seed, `users`/`disable_root`/`ssh_pwauth` lockouts, `runcmd`/`bootcmd` programs missing from the image (info), seed without cloud-init installed or with it disabled. Part of `--scope all`; works with SARIF and waivers. Secrets are never copied. See `docs/features/offline-audit.md`.

### Changed (licences)
- `rustyline` removed in favour of an in-house line editor (`src/cli/readline.rs`: prompt, cursor editing, up/down history using the same history files, Tab completion, Ctrl-C/Ctrl-D, plain-stdin fallback when not a terminal), built on the existing `crossterm` dependency. This takes the BSL-1.0 crates `clipboard-win` and `error-code` (Windows-only dependencies of `rustyline`, not removable by feature) out of every lockfile, along with `radix_trie`, `nibble_vec`, `endian-type`, `home` and the `rustyline`-only `nix`/`windows-sys` versions in the nested lockfiles. Interactive shell behaviour is unchanged apart from dropping unused features (hints, highlighting, kill-ring/yank, reverse search).

### Changed (dependency and CI upgrades)
- **GPL-3.0 crates removed from the dependency tree.** The `nt_hive2` crate (GPL-3.0) and its two transitive dependencies `marvin32` and `memoverlay` (also GPL-3.0) are gone. Windows registry hive reading now uses an in-house read-only regf reader, `guestfs::regf`, written from the public regf format documentation. Same call sites and behaviour (SOFTWARE/SYSTEM/SAM/SECURITY parsing, `hivex_*` read operations); read-only, no transaction-log replay. `marvin32` and `memoverlay` were only used inside `nt_hive2` and are not needed by a read-only reader. The nested lockfiles of `crates/zyvor-api` and `crates/guestkit-worker` were re-resolved.
- `flate2` and `zstd` are now regular (non-optional) dependencies, used to list compressed initramfs archives offline. They were already in the lockfile through the `agent` feature.
- **Semver-compatible `cargo update`** of the whole lockfile.
- **Major version bumps** (each compile-checked with `cargo check --workspace --all-targets --all-features`): `toml` 0.8 to 1.2, `rand` 0.8 to 0.10 (`thread_rng`/`gen_range` replaced by `rng`/`random_range`, `RngCore` by `Rng`, `OsRng` by `SysRng`), `rustyline` 17 to 19, `dirs` 6 to 7, `base64` 0.22 to 0.23, `sha2` 0.10 to 0.11, `md-5` and `md4` 0.10 to 0.11, `aes` 0.8 to 0.9, `cbc` 0.1 to 0.2, `cipher` 0.4 to 0.5, `des` 0.8 to 0.9 (SAM crypto moved to the `BlockModeEncrypt`/`BlockCipherEncrypt` traits), `sysinfo` 0.33 to 0.40 (fallible constructors: the agent heartbeat, telemetry sampler, metrics and `process_info` now degrade to zeroed values or an RPC error instead of panicking), `nix` 0.29 to 0.32, `zstd` 0.13 to 0.14, `libsystemd-sys` 0.9 to 0.10, `ed25519-dalek` 2 to 3, `pyo3` 0.29 to 0.30 (builds with `--features python-bindings`), `mockall` 0.14 to 0.15, `validator` 0.20 to 0.21, `schemars` 0.8 to 1.2, `ulid` 1 to 3 (`Ulid::new` is now `Ulid::generate`), and compatible-requirement refreshes (`csv`, `clap_complete`, `miette`, `owo-colors`, `tempfile`, `tar`, ...).
- New `core::hexfmt::hex_lower`: RustCrypto digests no longer implement `LowerHex`, so digest hex formatting goes through this helper (additive; replaces `format!("{:x}", digest)` in the cache, fleet, passport and storage code).
- **Held back, with reasons:**
  - `reqwest` 0.13 and `rig-core` 0.47: `rig-core` 0.29 is typed over `reqwest` 0.12 clients (`openai::Client::<reqwest::Client>`), so they must move together, and `rig-core` 0.47 restructured its API (library renamed `rig_core`, `agent`, `client::completion`, `Tool::definition` and `openai::Client` all changed) across six AI modules that cannot be exercised here without provider access. When `reqwest` 0.13 is adopted it must use `rustls-no-provider` with an explicit `ring` provider, because its `rustls` feature pulls `aws-lc-rs`, which this project avoids (the lockfile has `ring` only).
  - `zbus` 6: the blocking API (`zbus::blocking`, feature `blocking-api`) was removed; the systemd1, login1 and resolve1 D-Bus collectors would need an async rewrite that cannot be tested without a live D-Bus.
  - `bincode` 3.0.0 is a placeholder crate that fails with `compile_error!("https://xkcd.com/2347/")`; stay on 1.3.
  - `aya` 0.14 to 0.16 (`guestkit-ebpf-common`, `guestkit-ebpf-runtime`): the kernel-side `guestkit-ebpf` crate (`aya-ebpf` 0.2.1) needs nightly and `bpf-linker`, so the user/kernel pair cannot be compile-checked here.
  - `windows-service` 0.8 (`zyvor-guest-agent`): the Windows target is not installed on the build host, so the Windows-only service code cannot be compile-checked; stay on 0.7.
  - Crates under `crates/` that are not workspace members (`zyvor-api`, `guestkit-worker`) were not touched.
- **CI**: `actions/checkout` v7, `actions/setup-node` v7, `actions/setup-python` v7, `actions/upload-artifact` v7, `actions/download-artifact` v8, `docker/build-push-action` v7, `docker/setup-buildx-action` v4, `docker/login-action` v4, `docker/setup-qemu-action` v4, `azure/setup-helm` v5, `sigstore/cosign-installer` v4; Node 22 to 24; Python 3.11/3.12 pins to 3.14 and 3.14 added to the wheel test matrix. Not verified and left unchanged: `actions/cache` v4, `actions/upload-pages-artifact` v3, `actions/deploy-pages` v4, `softprops/action-gh-release` v2, `PyO3/maturin-action` v1, `codecov/codecov-action` v4, `Swatinem/rust-cache` v2, `dtolnay/rust-toolchain`, `taiki-e/install-action`, `pypa/gh-action-pypi-publish`. No `github/codeql-action` is used.
- **Docker**: builder `rust:1.70-slim-bookworm` to `rust:1-slim-bookworm` (1.70 cannot build the current lockfile; tag verified on Docker Hub), `Dockerfile.mcp` `rust:slim-bookworm` to `rust:1-slim-bookworm`, LVM worker `fedora:43` to `fedora:44` (tag verified). Runtime base stays `debian:bookworm-slim` (matches the builder's glibc). Images were not built here (no Docker on the build host).

### Documentation
- README and `docs/features/offline-audit.md` refreshed: scope table (`hardening`, `boot`, `identity`, `network`, `cloudinit`, `telecom`, `all`; telecom opt-in), `--help`-checked examples, Kairon and FluxVM consumer notes, Maturity rows for `image-audit` and `cloudinit`, licence badge corrected to v2.0, version references moved to 1.3.1 (the `Cargo.toml` and PyPI version), `docs/RESEARCH.md` ranked-ideas table brought up to date.
- The `docs/development/CHANGELOG.md` copy is not kept in sync with this file; its `[Unreleased]` section now points here.

## [1.3.1] - 2026-11-20

### Changed
- Licensed under the Zyvor Production License v1.0: free for non-production use, a commercial license is required for production. SPDX headers added to every source file.
- Documentation and social cards refreshed.

## [1.3.0] - 2026-11-19

### Added
- **`guestkit cve`** — vulnerability report from an image or inventory JSON: OpenVEX and CSAF 2.0 output (`-f openvex|csaf`), `--vex FILE` suppression of `not_affected` / `fixed` statements, EPSS and CISA KEV enrichment from locally cached feed files (`--epss`, `--kev`; no network), `--fail-on SEVERITY` / `--fail-on-kev` exit code 2 for CI, and an offline vulnerability DB bundle (`--db-export` / `--db-import`, SHA-256 checked) for air-gapped use; `--offline` / `GUESTKIT_OFFLINE=1` stops OSV lookups from using the network or caching empty results. See `docs/features/supply-chain-and-secrets.md`.
- **`guestkit attest create|verify`** — in-toto Statement v1 (subject = image SHA-256, CycloneDX or SPDX predicate) in a DSSE envelope signed with the passport Ed25519 key format; verify requires an explicit trusted key and can check the image digest. Needs `--features agent`. Sigstore/cosign compatibility is a follow-up.
- **Secrets scanner v2** (`guestkit secrets`) — Shannon-entropy detection, gitleaks-style TOML rule files (`--rules`), allowlists (`--allow-path`, `--allow-regex`, inline `guestkit:allow`), baseline files (`--baseline`, `--write-baseline`), `--format text|json|sarif`, `--fail-on-findings`, redaction in every output, and wider default coverage (`/srv`, `/var/lib/cloud`, cloud creds, `.kube`, `.docker`, `.netrc`, `.pgpass`, shell history).
- **`guestkit host-check`** — offline host-readiness check: `qemu-img` and helper tools on `PATH`, `nbd`/`loop` kernel modules, privileges, NBD lock directory and cache directory writability; `-o text|json|yaml`, `--strict` exits non-zero on warnings for provisioning/CI gates. See `docs/user-guides/cli-guide.md`.
- **`guestkit passport show PASSPORT`** — one-screen summary of a Cutover Passport (scores and gate score, age, expiry state, issuer, signature presence and signer key, policy verdict, blockers); `-o text|json|yaml`. Offline, does not verify (use `passport verify`). Library API `assurance::summarize_passport`. See `docs/devops/01-passport-ci-gate.md`.
- **Global `--cache-dir DIR` is now honoured** (it was parsed but never read): one root for the inspection, binary, TUI, CVE, package, cloud, AI-memory and fleet-baseline caches, also settable via `GUESTKIT_CACHE_DIR`; per-subsystem overrides still win. Library API `core::cache_root::guestkit_cache_root`. See `docs/user-guides/cli-guide.md`.
- **`-o yaml` for the assurance commands** — `doctor`, `migrate-plan`, `migrate-assess`, `forensic-diff`, `fleet analyze|wave-plan|watch|quarantine` and `passport diff` now emit YAML with the same structure as `-o json`, via the shared `cli::output::render_structured` helper.
- **`guestkit passport diff OLD NEW`** — machine-readable drift between two Cutover Passports (score deltas, readiness/hard-block changes, blockers added/resolved, fix-plan and Windows flag changes, verdict `unchanged|improved|regressed|mixed`); `-o json`, `--tolerance`, `--fail-on-regression` for CI. Library API `assurance::diff_passports`. See `docs/devops/01-passport-ci-gate.md`.
- **`guestkit migrate-assess --explain`** — "path to ready": ordered fixes with per-fix score gain, cumulative score/readiness and projected outcomes (blockers fixed / all fixed); JSON adds an `explain` object. Library API `migration::explain_assessment`; scoring aggregation is now shared (`aggregate_scores`, `readiness_of`) so the explanation cannot drift from the real score. See `docs/user-guides/cli-guide.md`.

### Changed
- **`guestkit secrets` path handling**: file paths returned by the guest `find` are now rebuilt from the scan base directory (they were passed on without it, so files under `/etc`, `/home` and the other bases could be looked up at the wrong path). Custom `--patterns` are reported as `custom-pattern-N`.
- **Unknown `-o` formats are rejected** by the assurance commands listed above (they used to fall back to text silently, so a typo like `-o jsno` in CI printed text); the check runs before the image is opened. Accepted: `text` (alias `human`), `json`, `yaml` (alias `yml`).
- **Helm chart fixes**: `values.yaml` and `values-prod.yaml` use the pinned, pullable `docker.io/bitnamilegacy/minio` image with `minio.command: ["minio"]` (same as CI); the Ingress sends HTTPS to the TLS-only `zyvor-ui` Service (new value `ingress.uiBackendProtocol`, default `HTTPS`; nginx backend-protocol annotation, Traefik `serversscheme` Service annotation); `values-prod.yaml` images are `v1.2.11`; `deploy-remote-k3s.sh` prints an `https://` UI URL.
- **Python 3.10 is the minimum for `zyvor-guestkit`** (was 3.8; `abi3-py310`, wheel install test on 3.10 to 3.13).
- **CI: "Minimal Versions" replaced by "Latest Dependencies"** (advisory `cargo update` + `cargo check --all-features --all-targets` on stable).
- **k3s E2E** runs via `workflow_call` from `release.yml` after the GHCR images are published (90 minute timeout). Helm chart: UI targets 8443 over HTTPS, PostgreSQL readiness probe, new values `postgresql.memoryRequest`, `postgresql.securityContext`, `minio.command`; CI uses a pinned `bitnamilegacy` MinIO and an `Unconfined` AppArmor profile for PostgreSQL (Ubuntu 26.04 `cri-containerd` profile blocks `gosu` signalling).
- **Releases ship tar.gz only.** The `RPM Build` workflow (Mock builds, GitHub Release upload and COPR publish) is removed; the `.spec` files and `docs/development/RPM-BUILD.md` stay for anyone building locally. The Zeus VM tools `.deb` is a separate guest artifact and is unchanged.

### Documentation
- Install snippets, "current release" pins and GHCR/MCP tags updated from v1.2.10 (and older pins in `deploy/README.md`, `integration/README.md`) to v1.2.11; `scripts/check-doc-versions.py` reports docs that lag behind `Cargo.toml`.
- Tarball install steps (`tar xzf`, `./install.sh`) are documented, and the docs now say the release tarball holds `guestkit` and a `guestctl` symlink only: `guestkit-qemu` and `virtctl-guestkit` need a source build, and the `agent` (`qga`, `agent-*`, `passport keygen`), `ai`, `mcp`, `cloud-*` and offline `DriverInject` (`registry-write` + `agent`) features are not in the release binary.
- No RPM, COPR or `dnf install guestkit` is promised anywhere; `RPM-BUILD.md` and the Zeus VM Tools page say RPMs are local builds only.
- CLI reference rewritten against the clap definitions: real command names and aliases (there is no `cp`, `download`, `upload`, `profile` or `command-catalog`), global flags (and that `--read-only`, `--timeout` and `--cache-dir` are not read anywhere in the source), per-command flags, accepted targets.
- v1.2.11 behaviour documented: chroot-style guest path resolution, `nodev,nosuid` mounts, `read_file` limits, `grep` option injection fix, NBD lock location, job-id rules, worker convert allowlist, `zyvor-api` import hardening (CLI reference, troubleshooting, architecture overview, prerequisites, `SECURITY.md`).
- OpenAPI now covers every `zyvor-api` route (55 of the 115 paths were missing), declares path parameters, and describes authentication.
- Broken documentation links fixed; stale `getting-started.md` CLI examples (`convert --source`, `detect --image`, `-v`) corrected.

## [1.2.11] - 2026-11-12

### Changed (behaviour)
- Guest filesystems are mounted `nodev,nosuid`; device nodes inside a guest image are no longer usable through the mount.
- `read_file`/`cat` read at most 1 GiB and refuse non-regular files (FIFOs, device nodes, directories).
- The NBD allocation lock lives in `/run/lock` or `$XDG_RUNTIME_DIR` (`/run/user/<uid>`), never in `/tmp`.
- Worker job ids must match `[A-Za-z0-9._-]` (single path component, no leading `.`, at most 128 chars).

### Fixed
- **Guest path resolution** — guest paths are resolved chroot-style inside the guest root. Absolute guest symlinks are no longer re-evaluated against the host, a dangling absolute symlink can no longer make `write` reach a host path, and file names that merely contain `..` (for example `app..log`) are accepted.
- **Mount and archive traversal** — `mount` rejects `..` in mount points (it could create directories and mount outside the mount root); tar/archive operations confine their directory argument to the guest root instead of joining it onto an arbitrary mount.
- **Loop and NBD devices** — image paths are made absolute before `losetup`/`qemu-nbd` (a relative `-x.img` or `json:{..}` was parsed as an option or protocol spec); a connect failure no longer disconnects an NBD device that became busy under another owner; a loop device attached by `losetup` whose node never appears is detached instead of leaked.
- **Worker convert** — output formats are allowlisted and an output path that would overwrite the source image is refused.
- **`glob_expand`, `grub_update`, `selinux_relabel`** — no longer pick an arbitrary mount (`HashMap` order); they use the guest root mount like the other file operations. `glob_expand` now always resolves patterns against the guest root (never the host cwd), rejects `..`, drops hits that escape the root via symlinked directories, and returns guest paths instead of host paths.
- **NBD allocation lock** — no longer falls back to the predictable `/tmp/guestkit-nbd.lock`. It uses `/run/lock`, then `$XDG_RUNTIME_DIR` / `/run/user/<uid>`, opened with `O_NOFOLLOW`, mode 0600, and must be a regular file owned by the caller; failure is reported as an error.
- **`NbdDevice::disconnect`** — when the device stays busy it now keeps `connected` set (and the qemu-nbd child), so a retry or `Drop` attempts the disconnect again instead of leaking the device.
- **Job ids** — `JobValidator` rejects job ids that are not a single safe path component (`../`, `/`, leading `.`, >128 chars); the file transport also refuses them in `ack_job`/`nack_job`. Job ids were used to build spool/result file names.
- **`zyvor-api` storage import** — importing a file from a subdirectory of the storage root no longer overwrites an unrelated file already stored under the same name.
- **Guest mounts** — every host `mount` of a guest filesystem now adds `nodev,nosuid`. Without `nodev`, a device node planted in a malicious image (e.g. `/etc/shadow` as block device 8,0) was opened by the host kernel when guest files were read.
- **`read_file`/`cat`** — refuse FIFOs, device nodes and directories (opening a planted FIFO blocked forever) and files over 1 GiB instead of reading them into memory.
- **`grep`/`egrep`/`fgrep`** — the pattern is passed with `-e` and `--`, so a pattern starting with `-` is no longer interpreted as a `grep` option (e.g. `-f <host file>`).
- **`cpio_in`/`cpio_extract`** — refuse archives with absolute or `..` member names and pass `--no-absolute-filenames`, so an archive can no longer write outside the target directory. The archive is read with `-I` instead of being piped, which also fixes a deadlock in `cpio_extract`/`cpio_list` when the member list exceeded the pipe buffer.
- **GPT parsing** — a hostile header (`partition_entries_lba * 512` overflow, or a partition spanning `0..u64::MAX`) returns an error / saturates instead of panicking.
- **RAID inspection** — `/proc/mdstat` lines with brackets in reverse order (`]x[`) panicked the parser, and `[n/m]` counts were never read from the usual `[2/2] [UU]` line (the last bracket group was used).
- **Binary cache** — the directory is created owner-only (0700), the fallback is per-user (`/tmp/guestkit-<uid>`) and rejected if it is a symlink or owned by someone else, and concurrent saves of one key no longer share a temp file.
- **`zyvor-api` VM import** — the stored extension is allowlisted (it ended up in the object key and job payload) and a partially written upload is removed when the stream or the database insert fails.

## [1.2.10] - 2026-11-11

### Fixed
- **Disk images on current Ubuntu (26.04, kernel 7.x)** — loop and NBD devices attached through `sudo` are `root:disk 0660`, so the readiness check's unprivileged `open()` failed every time with "Loop device ... did not become ready in time". Readiness is now read from sysfs (`/sys/class/block/<dev>/size`, world-readable) first.
- **Disk format detection** — VHDX, VDI, dynamic VHD and VMDK descriptor images are recognised.
- **Package inspection** — apk package names and versions are split correctly.

### Security
- Cleared nine RustSec advisories by updating `rmcp` (3.1.2 → 3.9.0), `rustls-webpki`, `webpki-roots`, `zstd`, `zstd-safe` and `zstd-sys`; `evtx` 0.15.1 (RUSTSEC-2026-0431). `cargo audit` reports no vulnerabilities (only "unmaintained crate" notices).

### Changed
- All semver-compatible dependency updates in the root and per-crate lockfiles. Major-version updates are not included.
- `zyvor-api` and `guestkit-worker` lockfiles now carry `sonic-number` 0.1.3 (the image build failed to compile `sonic-rs` 0.5.10 against 0.1.2).
- CI: runs for superseded commits are cancelled; `actions/cache` v4; Ubuntu 26.04 device-node permissions and the `qemu-system-x86` package; bounded memory for the RPM builds.

## [1.2.9] - 2026-10-18

### Fixed
- **`zyvor-api` image build** — the Dockerfile now copies the eBPF workspace crates that `guestkit` depends on.

## [1.2.8] - 2026-10-18

### Fixed
- **Release workflow** — the self-hosted GHCR and MCP Registry jobs reclaim workspace ownership before checkout, so root-owned files from earlier container builds no longer break them.

## [1.2.7] - 2026-10-18

### Fixed
- **crates.io publish** — the release workflow now publishes `guestkit-ebpf-common` and `guestkit-ebpf-runtime` before `guestkit`; v1.2.6 could not be published because those crates were not on the registry.

## [1.2.6] - 2026-10-17

### Added
- **Per-container eBPF network policy and LSM MAC in the guest agent** (`guestkit.netpolicy` / `guestkit.lsm`).
- **MCP Registry packaging** — `guestkit mcp-serve` is packaged as an OCI image (`ghcr.io/zyvorai/guestkit-mcp`) with `server.json` for the MCP Registry; the MCP server and registry listing are documented.
- **Docs** — sales-ready README with capability, comparison and architecture cards, new hero and social cards, a voluntary donation link (Support section, page, `FUNDING.yml`).

### Fixed
- **`exists()` resolves symlinks inside the guest** — `Guestfs::exists` follows guest symlinks relative to the guest root instead of the host filesystem.

### Changed
- **Dependencies** — ratatui 0.30 and crossterm 0.29, which drops `lru` 0.12 and its RUSTSEC `IterMut` soundness advisory.
- **Docs site** — served from `/zyvor-guestkit/` after the organization rename, dark by default.
- **CI** — heavy trusted jobs run on self-hosted `zyvor-build` runners.

### Added

- **MCP Registry packaging** — `Dockerfile.mcp` (`ghcr.io/zyvorai/guestkit-mcp`,
  entrypoint `guestkit mcp-serve`, nonroot), `server.json`
  (`io.github.zyvorai/guestkit`), `publish-mcp` release job and
  `scripts/check-mcp-registry.sh` version/label gate.

## [1.2.5] - 2026-10-03

### Fixed
- **Online snapshots failed at the filesystem freeze, and the agent claimed it had frozen.** `guestkitd` runs as `zyvor-agent` with an empty capability set, but the QGA handlers `guest-fsfreeze-freeze`/`-thaw` ran `fsfreeze` themselves, so every freeze failed with `Operation not permitted` and KubeVirt failed the snapshot of any VM with PVC-backed disks (measured on Ubuntu 24.04 under KubeVirt 1.9: a freshly installed agent cannot freeze; with `CAP_SYS_ADMIN` it can). The unit file already says privileged operations run in `guestkitd-exec`; freeze and thaw now do: a new `fsfreeze` action in the helper (`freeze`/`thaw` only, always `/`) and `executor_ipc::fsfreeze()` for the agent, falling back to an in-process call only when no helper is running (agent run as root). Also, `snapshot_hooks::freeze_filesystems`/`thaw_filesystems` treated a successfully *spawned* `fsfreeze` as success (`status().is_ok()`), so `snapshot.prepare` reported `fs_frozen: true` while nothing was frozen; they now use the same checked path. Covered by a test that starts the real `guestkitd-exec` with a fake `fsfreeze`. Requires the helper service (`zyvor-guest-agent-exec.service`, enabled by the packages) to be running.
- **Linux agent never connected to the hypervisor channel on stock distros.** The virtio port (`/dev/virtio-ports/org.qemu.guest_agent.0`) is `root:root 0600` but `guestkit-agent.service` runs as `zyvor-agent`, so the agent started, logged `failed to open virtio channel`, and KubeVirt reported no guest agent. The DEB, RPM and tarball now ship `60-zyvor-guest-agent.rules` (group `zyvor-agent`, mode 0660 for `org.qemu.guest_agent.0` and `com.zyvor.guestkit.0`) and reload/trigger udev on install. Verified on Ubuntu 24.04 under KubeVirt 1.9: with the rule the agent connects (`agentConnected`), without it it does not.
- **Concurrent NBD allocate+connect** — `NbdDevice::connect` holds a cross-process `flock` (`/run/lock/guestkit-nbd.lock`, fallback `/tmp`) across free-device selection and `qemu-nbd -c`, and retries the next free index on failure. Fixes races where two mounts claimed the same `/dev/nbdN` (fluxvm#104: `/dev/nbd0p1 already mounted`, wrong guest-agent token). `new()` no longer claims a device index before connect.

### Added
- **Offline inject on `run_migrate_repair`** — optional `inject_json` appends hostname, network files, users, services, first-boot scripts, cloud-init user-data, Active Directory rejoin, Windows KMS reactivation, and RDP enable to the repair plan. Empty or `"null"` is a no-op. `guestkit migrate-repair` has no inject flag; h2kvm passes the JSON from Python.
- **Live guest fix helpers** — `live_fix_commands()` returns shell lines (regenerate initramfs, update GRUB, optionally remove `open-vm-tools`). `run_live_plan(commands, dry_run=False)` runs those lines on the machine where Python is executing. It does not SSH.
- **Docs: README is now a landing page** — the detailed sections moved into `docs/` (`quick-start`, `who-does-what`, `capabilities`, `oss-vs-enterprise`, `platform-layout`, `repository-layout`, `documentation-map`, ...); every earlier README anchor still resolves.

## [1.2.4] - 2026-09-18

### Changed
- **Docs** — install instructions use the GitHub Release and `pip install zyvor-guestkit`. GHCR examples pin `v1.2.4`. Serial console without `grubby` is documented. crates.io `guestkit` is still 0.3.2.

## [1.2.3] - 2026-09-18

### Fixed
- **Serial console without `grubby`** — Photon and other guests have no `grubby`. Kernel console args are written into the bootloader the guest already uses (grub2, BLS, syslinux, extlinux, zipl) instead of failing first-boot with exit 127.
- **XFS remount** — pick a valid remount option set after `norecovery` inspect mounts.
- **Guest root resolution** — path resolve uses the real guest `/`, not `sda1`/`sda2`.
- **Windows agent inject** — mount the Windows root read-write for offline `guestkitd` inject.

### Changed
- **PyPI** — Python distribution is `zyvor-guestkit`, owned by [pypi.org/user/zyvor](https://pypi.org/user/zyvor/). `hypersdk-guestkit` is retired. Import name stays `guestkit`. Wheel artifact: `zyvor_guestkit-*.whl`.
- **GHCR registry** — container images publish/pull from `ghcr.io/zyvorai/{zyvor-ui,zyvor-api,guestkit-worker}` (was `ghcr.io/hypersdk`).
- **Docs** — customer wording is now users; CE vs Enterprise licensing is spelled out; docs site is Docusaurus.

### Removed
- Zyvor company terms and the distribution acceptance gate.

## [1.2.2] - 2026-09-06

### Added
- **Web Image Vault TUI parity** — OSS `deploy/ui` renders inspect inventory tabs, Assurance (doctor / migration plan / passport / repair preview + gated apply), Profiles/Issues, and read-only Files browse (`guestkit.explore`). Docs: [using-the-dashboard.md](../user/using-the-dashboard.md).
- **`POST /api/v1/vms/:id/profile`** and **`POST /api/v1/vms/:id/explore`** — enqueue existing/new worker ops; repair-plan accepts `dry_run` query (default true).
- **OpenAPI** documents profile, explore, and repair `dry_run`.

### Changed
- **Inspect worker summary** — larger package/service samples (200/100) for UI lists.

## [1.1.0] - 2026-08-31

### Added
- **Python assurance bindings** (`guestkit.pyi`, `src/python.rs`) — native PyO3 wrappers for the migration assurance engine:
  - `run_doctor(image, target="kvm")` — bootability score, blockers, evidence
  - `run_boot_inspect(image, target="kvm")` — OS release, fstab, bootloader summary
  - `run_migrate_plan(image, target="kvm")` — hypervisor-aware fix plan
  - `run_repair_plan(image, dry_run=True)` — repair plan with before/after scores
  - `run_migrate_repair(image, apply=False)` — primary offline fix path used by **h2kvm**
- **h2kvm integration** — `h2kvm.core.guestkit_client` delegates to these APIs; VMCraft removed from h2kvm
- Documentation: [python-bindings.md](../user-guides/python-bindings.md), [hyper2kvm-integration.md](../features/hyper2kvm-integration.md)

### Changed
- Python package remains **`hypersdk-guestkit`** on PyPI; wheel artifact: `hypersdk_guestkit-*.whl`
- Assurance APIs return structured `dict` results matching CLI JSON output
- **Published:** PyPI [`hypersdk-guestkit==1.1.0`](https://pypi.org/project/hypersdk-guestkit/1.1.0/), GitHub Release binaries, crates.io

### Fixed
- Python 3.13+ builds: document `PYO3_USE_ABI3_FORWARD_COMPATIBILITY=1` for maturin when needed

## [1.0.1] - 2026-08-15

### Fixed
- **`guestkit-worker`'s Docker release build failed for every release past
  the `0.x` line** — `crates/guestkit-worker/Cargo.toml` pinned its own
  `guestkit` path dependency to `version = "0.3.3"`; the worker's
  `Dockerfile` never copies a `Cargo.lock` in, so each build freshly
  resolves dependencies and cargo enforces the version requirement even
  against a `path` dependency — `1.0.0` didn't satisfy `^0.3.3` and the
  `Publish GHCR Release Images` job in `v1.0.0`'s release run failed.
  Dropped the version pin (path-only, matching `zyvor-api` and
  `zyvor-guest-agent`'s existing pattern for the same in-workspace
  dependency).

## [1.0.0] - 2026-08-15

### Added
- **GitHub Action for the Passport CI gate** (`action.yml`) — reusable
  composite action wrapping `doctor → migrate-plan → passport emit →
  passport verify` as a single CI step; installs a checksum-verified
  release binary, no build step. Dogfooded against a real disk image by
  `.github/workflows/passport-gate-demo.yml` on every change. See
  `docs/devops/01-passport-ci-gate.md`.
- **Native OpenAI tool-calling for the AI copilot** (`src/ai/rig_tools.rs`)
  — rig-core `AgentBuilder`/`multi_turn` with real JSON-schema tool
  definitions, replacing regex/JSON-scraped completion text for OpenAI.
  xAI/Anthropic/Ollama still use the original text-instructed loop.
- **Cross-run AI memory** (`src/ai/memory.rs`) — a repeated `doctor --ai`/
  `migrate-plan --ai` run against the same VM folds a summary of prior
  findings into the query, capped at the last 20 runs.
  `GUESTKIT_AI_MEMORY_DIR`/`GUESTKIT_AI_MEMORY=0` to relocate/disable.
- **MCP server for the AI copilot** (`src/ai/mcp.rs`, `--features mcp`) —
  `guestkit mcp-serve <disk> [--target <target>]` exposes the same 6
  read-only evidence tools over stdio to Claude Desktop / other MCP
  hosts, independent of guestkit's own agent loop.
- **`guestkit fleet wave-plan`** (`src/fleet/wave.rs`) — orders a fleet's
  disk images into dependency-aware migration waves (DB-role priority +
  NFS storage-dependency edges, Kahn's-algorithm topological sort,
  cycles reported rather than dropped or arbitrarily ordered).
- **`guestkit fleet watch`** (`src/fleet/baseline.rs`) — scheduled drift
  monitoring: diffs each VM's current evidence against a stored golden
  baseline (first run establishes it), `--fail-on-drift` for pipeline
  gating. Includes a Kubernetes `CronJob` template
  (`deploy/helm/zyvor/templates/fleet-drift-watch-cronjob.yaml`) as the
  reference scheduled-invocation path.
- **Helm chart CI** — `ci.yml`'s new `helm-chart` job runs `helm lint` and
  `helm template` against `deploy/helm/zyvor`, which previously had zero
  CI coverage, across default values, every optional PVC-backed feature
  enabled at once, hostPath-backed persistence, and all three real
  deployment overlays (`values-ci.yaml`, `values-k3s.yaml`,
  `values-prod.yaml`).
- **Manual-dispatch workflow for NBD-dependent tests**
  (`self-hosted-nbd-tests.yml`) — runs the full test suite with none of
  `ci.yml`'s NBD skips, for self-hosted runners with working loop/NBD
  support. `workflow_dispatch` only, deliberately never wired to
  `pull_request`/`push`.

### Fixed
- **k3s E2E's `zyvor-api` pod crash-looped on every run** — the Helm chart's
  default `zyvorApi.agentMtls.enabled: true` requires `AGENT_BOOTSTRAP_TOKEN`
  (zyvor-api refuses to start otherwise: "AGENT_MTLS_BIND_ADDR is set but
  AGENT_BOOTSTRAP_TOKEN is unset"), but the Deployment template only ever
  wired that env var — and the Secret holding it — inside the
  `zyvorApi.auth.enabled` block. `values-ci.yaml` (mTLS on, full auth off)
  hit exactly that gap; `values-prod.yaml` masked it by having both auth and
  a token on together, and `values-k3s.yaml` worked around it by disabling
  mTLS outright (its own comment already described the bug). Decoupled the
  `zyvor-api-auth` Secret and `AGENT_BOOTSTRAP_TOKEN` env var from
  `auth.enabled` — gated only on the token itself being set, matching what
  `zyvor-api`'s own config validation actually requires — and set a
  CI-only placeholder token in `values-ci.yaml` so the E2E job now exercises
  the mTLS path instead of crash-looping. `ci.yml`'s Helm Chart job now also
  `helm template`s all three real overlays (`values-ci.yaml`,
  `values-k3s.yaml`, `values-prod.yaml`) so a rendering break here is caught
  without needing a live k3s cluster.
- **k3s E2E multi-round debugging** — the job was failing on every run;
  fixing it required peeling through several layers, each masking the
  next:
  - `poll_job` (`deploy/scripts/e2e-smoke.sh`) only recognized
    `"completed"` as terminal, so a `"failed"` job status looked
    identical to "still pending" for the full 5-minute poll budget, and
    the worker's own error message (`live_status.error`) was never
    printed. Now treats `failed`/`cancelled`/`timeout` as terminal and
    prints the error immediately.
  - `install-k3s-ubuntu.sh` never got the loop/NBD device setup
    `ci.yml` needed earlier this session (`guestkit-worker`'s pod
    bind-mounts the host's `/dev`, so the same root:disk-0660-node /
    EACCES-looks-like-timeout issue applies here too). Added it —
    confirmed live afterward: `inspect`/`doctor` both complete in one
    poll with a real bootability score. This specific k3s stack path
    does not hit the deeper NBD-attach limitation `ci.yml`'s plain
    `cargo test` job still has to skip around.
  - `curl -sf` swallows the response body on any non-2xx status, so the
    next failure (`provision`) looked like an empty response
    (`Expecting value: line 1 column 1`) instead of a real API error.
    Added a `curl_or_die` helper (splits HTTP status from body via
    curl's `-w`, prints both on failure).
  - That revealed a real HTTP 500: `"No operating system found in disk
    image"` from `provision` (`POST /vms/{id}/provision`, which mounts
    the disk *synchronously in zyvor-api's own process*), on the same
    image `doctor` had just inspected successfully. Suspected (and
    partially fixed) an unawaited async `migration-plan` job racing
    provision's own mount via `NbdDevice::find_available_device`
    (`src/disk/nbd.rs`) — that function does check device availability
    and connect as two separate, unlocked steps with no cross-process
    coordination, a real bug now flagged with a code comment — but
    serializing migration-plan before provision did **not** fix it,
    disproving the race as *this* failure's cause.
  - `provision_vm`'s `.map_err(|e| ApiError::internal(e.to_string()))`
    (`crates/zyvor-api/src/routes/vms.rs`) only shows anyhow's outermost
    `.context()` layer via plain `Display`. Changed to `format!("{e:#}")`
    (alternate Display, full chain) for `provision_vm`'s three
    `guestkit`/`export::kubevirt`-derived `map_err` calls — correct and
    worth keeping, but the next run's error was *still* byte-identical to
    before, because there was no chain to reveal: `mount_all_ro`
    (`src/cli/commands/mod.rs`) returns `Option<String>`, not
    `Result<String>`, and `.context("No operating system found in disk
    image")` on a `None` (anyhow's `Context` impl for `Option`) produces
    an error with *no* wrapped source at all — the context message
    genuinely is the entire error. Left the other ~90
    `.map_err(|e| ApiError::internal(e.to_string()))` sites in the crate
    alone; most wrap simple error types (`serde_json`, `std::io`) where
    `.to_string()` isn't lossy.
  - The real swallowed information was one layer further down:
    `mount_all_ro` calls `g.inspect_os().unwrap_or_default()` —
    `inspect_os()` failing for *any* reason (guestfs launch issue, mount
    error, permission problem) collapses to the identical empty-roots
    `None` as "genuinely no OS found," discarding whatever `inspect_os`'s
    real error was before it could reach any context message. Changed to
    log the real error (`log::warn!`) before discarding it. Didn't widen
    `mount_all_ro`'s `Option<String>` return type to `Result` — it's used
    across 9 files where callers only ever branch on `Some`/`None`, and
    that ripple is out of scope for this investigation. Widened the
    default `EnvFilter` (was "nothing enabled" without `RUST_LOG` set,
    now falls back to `warn` globally) so `mount_all_ro`'s new
    `log::warn!` — and any other `log::*!` from guestkit's dependency
    graph — actually reaches the pod's logs. First attempt at this also
    added an explicit `tracing_log::LogTracer::init()` call, reasoning
    that `zyvor-api` only sets up a `tracing` subscriber and guestkit
    logs through the plain `log` facade — **wrong, and a real
    regression**: `tracing-subscriber`'s "tracing-log" feature (on by
    default) already bridges `log` into the subscriber as part of
    `.init()`, so the explicit call double-registered the global `log`
    logger and panicked at startup with `SetLoggerError`, crash-looping
    `zyvor-api` again. Confirmed via `kubectl logs` from the next E2E
    run (once the "dump pod logs on failure" step below existed to
    capture it) and reproduced in an isolated 10-line binary before
    re-pushing — removed the explicit `LogTracer::init()` call and the
    now-unneeded direct `tracing-log` dependency; the isolated repro
    confirmed `log::warn!` still reaches the subscriber correctly
    without it.
  - Also: nothing in `k3s-e2e.yml` ever captured pod logs on failure —
    every fix in this list up to this point was diagnosed purely from
    HTTP response bodies, each requiring a full ~20-40min re-run just to
    test. Added a failure-only step dumping `kubectl logs` (all
    containers, prefixed by pod) for every deployed component, plus
    `get pods -o wide` and `describe pods`.
  - That finally showed it: no panic, no error, no `mount_all_ro`
    warning — `inspect_os()` genuinely returned an empty root list.
    `validate_root_partition`/`validate_initrd_boot_partition`
    (`src/guestfs/inspect.rs`) treat mount/extraction failures as
    "not a valid root" *by design*, not as errors — a real mount
    failure and "genuinely no OS" are indistinguishable at that layer
    on purpose (LVM volumes on read-only NBD devices can legitimately
    fail to mount for benign reasons). `validate_initrd_boot_partition`
    is the cirros-cloud-image path — root filesystem lives inside the
    initrd, not on a directly-mountable partition — and shells out to
    `zcat <initrd> | cpio -t` to look inside it.
    `crates/zyvor-api/Dockerfile` never installed `cpio` (or `gzip`),
    unlike `crates/guestkit-worker/Dockerfile`'s otherwise-identical
    package list, which does. That shell command silently failing
    inside `zyvor-api`'s container is why `provision` (`run_migrate_plan`
    called synchronously in zyvor-api's own process) couldn't find an
    OS on exactly the image `doctor`/`inspect` (via `guestkit-worker`,
    which has `cpio`) found one on every time. Added `cpio`/`gzip` to
    `zyvor-api`'s Dockerfile, matching `guestkit-worker`'s package list.
    Confirmed live afterward: `provision` succeeds, generating a real
    PVC-referencing manifest — this was the fix. The remaining unguarded
    `curl -sf | python3` call sites past `provision` (`/config`,
    `/kubevirt/vms`, `/kubevirt/namespaces`, `/vmtools/coverage`,
    `/vmtools/policy`, `/storage/roots`, the `E2E_KUBEVIRT` cluster-inspect
    calls) got the same `curl_or_die` treatment for consistency.
  - One more layer, different in kind from everything above:
    `/vmtools/coverage` now fails with a real, visible error —
    `kube list virtualmachines: ... 404 page not found`. `values-ci.yaml`
    sets `kubevirt.enabled: true` (zyvor-api/worker assume the KubeVirt
    CRDs exist), but neither `install-k3s-ubuntu.sh` nor
    `deploy-remote-k3s.sh` ever installed the KubeVirt operator that
    registers them — this repo already has that install (pinned
    `v1.4.0`, operator + CR manifests, tolerant wait) in
    `deploy/scripts/kind-kubevirt-quickstart.sh`, just never ported to
    the script this CI workflow actually uses. Ported it. GitHub-hosted
    runners have no `/dev/kvm` (no nested virtualization), so
    `virt-handler` won't reach fully healthy and starting a real
    `VirtualMachineInstance` still won't work here — but the CRDs
    register and the `kubevirt.io/v1` API group routes real (empty)
    responses instead of 404 as soon as the operator applies them, which
    is all this job's default (non-`E2E_KUBEVIRT`) path needs.
- **Main CI (`ci.yml`) had been broken for a while** — `journal-native`
  (a *default* feature) needs `libsystemd-dev`, missing from every job
  except `release.yml`'s; `Code Coverage`'s `--all-features` also needs
  `libhivex-dev`; the musl release build tried to link glibc's
  `libsystemd` into a musl target instead of building
  `--no-default-features`. Loop/NBD device nodes were root:disk 0660 —
  unreadable by the unprivileged test process, which read that as "not
  ready" instead of a permissions error; the `nbd` kernel module was
  never loaded in `ci.yml` at all. `guestkit.spec` / `guestkit-full.spec`
  were two releases stale, breaking `rpmbuild`. The k3s E2E workflow was
  missing `musl-tools` / `gcc-mingw-w64-x86-64` for the vmtools
  cross-builds, and its MinIO upload used `mc`'s default `local` alias
  credentials instead of this deployment's actual root user/password.
- **`Guestfs::launch()`** didn't transition to `Error` state when failing
  on the "no drives added" precondition — only later failures did.
- **Windows cross-compile regression** in `agent/rdp.rs` — an automated
  lint pass removed the `json` import as unused (true when checked on a
  non-Windows host) but it's real, used code behind
  `#[cfg(target_os = "windows")]`.
- **6 pre-existing doc-test compile failures** (`mem_optimize.rs`,
  `cli/parallel.rs`, `fstab_rewriter.rs`) — ambiguous generic return
  types and stale API usage in doc examples, never caught because CI
  never previously got far enough to reach the doc-test phase.

## [0.3.21] - 2026-08-08

### Fixed
- **`rescue -o reset-password` SEGV** — `hivex_value_type` FFI declaration was
  missing its two out-params (`*mut c_int`, `*mut usize`); calling it with the
  wrong signature corrupted the argument registers and crashed. Fixed the
  binding and the RID-lookup call site.
- **`ntfsfix` never actually cleared the NTFS dirty flag** — write-mode
  Windows rescue ops (`reset-password`, `enable-rdp`, ...) against a VM disk
  that wasn't cleanly shut down from inside the guest (the norm, not the
  exception, for a hypervisor-level stop) silently mounted read-only and
  no-opped until the final write, which then failed deep in the SAM upload
  step with a confusing "Read-only file system" error. `ntfsfix()` is now
  `ntfsfix_opts()` with a real `clear_dirty` flag that passes `--clear-dirty`,
  wired into all three Windows rescue-mount call sites; an interim
  `remove_hiberfile` mount-option attempt is superseded by this.
- **Windows cross-compile broken** — offline package/firstboot-stage modules
  (`cli::plan::{firstboot_stage,package_fetch,package_stage,preview}`)
  referenced Unix-only `guestfs` types with no `cfg` gate, breaking builds
  targeting `windows` for the in-guest agent. Gated with
  `#[cfg(not(target_os = "windows"))]`.

## [0.3.20] - 2026-08-07

### Added
- **DevOps runbooks** — `docs/devops/` Passport CI gate, offline repair worker,
  air-gap packages/VirtIO, fleet analyze, cutover weekend, failure triage,
  cloud disk sources (S3/GCS/Azure), forensic IR, SBOM/inventory CI.
- **GitHub Wiki** — operator cheat sheets (Passport, day-0, packages, env,
  TUI, KubeVirt/GCF/agent) linked from README / docs INDEX.
- **`GUESTKIT_PACKAGE_MIRROR`** — HTTP fallback via `curl`/`wget` when host
  `dnf`/`apt-get` is missing or fails (comma-separated bases; optional
  `{name}`/`{ext}` templates). Helps macOS hosts stage PackageInstall.
- **Domain-leave first-boot RunOnce** — `windows-domain-leave` stages
  `GuestKitDomainLeave` RunOnce (`Add-Computer -WorkGroupName`) in addition
  to Tcpip/Winlogon markers (DC computer-account delete still needs live AD).
- **Worker performance + migration profiles** — `guestkit.profile` jobs run
  the same CLI `InspectionProfile` implementations as `guestkit profile`.
- **Offline ServiceOperation / CommandExec staging** — enable/disable via
  systemd wants Symlink/FileDelete; start/restart and other commands stage
  `guestkit-firstboot-live.service` when chroot cannot run them.
- **UEFI-aware `fix-grub --force`** — detects ESP under the guest root and
  runs `grub-install --target=x86_64-efi|arm64-efi --efi-directory=…
  --no-nvram --removable` (BIOS path unchanged).
- **Windows AES/RC4 SAM NT-hash write** — `rescue -o reset-password --password`
  reconstructs the SYSKEY bootkey from SYSTEM LSA class names, derives the
  hashed bootkey from SAM `F`, and writes an AES-128-CBC (or legacy RC4)
  encrypted NT hash into the user `V` blob. Falls back to SAM blank + RunOnce
  `net user` if SYSTEM/bootkey/crypto fails.
- **PackageInstall host fetch** — with `GUESTKIT_PACKAGE_FETCH=1`, offline
  `plan apply` downloads missing `.rpm`/`.deb` on the host (`dnf download` /
  `yumdownloader` / `apt-get download`) into `GUESTKIT_PACKAGE_CACHE` or
  `~/.cache/guestkit/packages`, then stages the first-boot oneshot as before.
- **Offline GRUB repair (`fix-grub`)** — `rescue -o fix-grub` bind-mounts
  proc/sys/dev and runs chroot `grub2-mkconfig` / `grub-mkconfig` /
  `update-grub`; `--force` also attempts `grub-install` onto the NBD device
  (BIOS) or EFI removable path when an ESP is present;
  if chroot mkconfig fails, stages `guestkit-firstboot-grub.service`.
  `--export-plan` writes the first-boot FileWrite/Symlink ops. `check-grub`
  remains diagnose-only.
- **System Reserved / ESP detection** — offline Windows evidence probes
  non-OS NTFS/FAT volumes for `bootmgr` + BCD (legacy System Reserved) or
  EFI Microsoft Boot (ESP). Surfaces on `windows.system_reserved`, promotes
  `bcd_store_found` / `bootmgr_found`, fixes `esp_present` (no longer aliased
  to bootmgr). Boot check **BOOT-014**, migration **MIG-W-011**, Passport
  flags `system_reserved_layout` + `bcd_store_found`.
- **Windows driver/hotfix migration diagnostics** — offline HotFix registry +
  `$NtUninstall*` / `$hf_mig$` / CBS.log tail; VirtIO `.sys` presence on
  `WindowsDriverEntry.sys_present`; BCD UTF-16 probe for testsigning /
  nointegritychecks. Migration **MIG-W-012** (hotfixes/servicing),
  **MIG-W-013** (VirtIO files); Passport `hotfix_count` /
  `hf_mig_present` / `driver_signature_enforcement`. Hive paths resolve via
  guestfs mount root.
- **Offline activation / ghost-NIC depth** — SOFTWARE ProductId/EditionID/
  DigitalProductId + `oeminfo.ini` → `windows.activation` (OEM/Retail/Volume);
  SYSTEM `Enum\PCI` remnant/problem NICs → `ghost_nics`; Tcpip static
  interfaces → `static_nic_configs`. Enriches **MIG-W-006/007/008**; Passport
  `activation_channel`, `ghost_nic_count`, `static_nic_count`.
- **Offline BitLocker / VSS enrichment** — `BitLockerStatus\BootStatus` (On →
  hard block), FVE/`$BitLocker`/fvevol artifacts (`offline_uncertain` warning),
  VSS+swprv services + System Volume Information inference. Fills
  `windows.bitlocker` / `windows.vss` for **MIG-W-005/009**; Passport
  `bitlocker_uncertain`.
- **Day-0 plan/rescue depth** — `windows-dhcp` / `windows-dns` / `linux-hostname`
  profiles; rescue `enable-rdp` / `enable-winrm` / `set-timezone`; Windows
  `set-hostname` applies registry day-0 plan (was Linux `/etc/hostname`).
- **Cutover Passport signed-enterprise workflows** — `passport keygen` (Ed25519
  seed + pubkey); emit `--issuer` / `--expires-hours`; verify `--trust-keys`
  allowlist + `--max-age-hours` freshness gate (signing/verify need `agent`).
- **Production Helm** — `values-prod.yaml`: PVC-backed Postgres/Redis/MinIO
  (eval still `emptyDir`); Ingress TLS + cert-manager annotations; pinned
  GHCR `v0.3.19` images; nightly image-vault backup CronJob + backup PVC.
- **Guest Control Fabric poll telemetry** — airgap reconciler records per-method
  latency + transport attempts; Redis fleet rollup; `GET .../guest/poll-telemetry`
  (VM + fleet); `guest/status` exposes `lastPoll` / `telemetryMode`.
- **Fleet analyze performance** — parallel `--jobs` / `GUESTKIT_FLEET_JOBS`
  (default min(4, CPUs)); evidence-cache hit skips remount.
- **Cloud disk source depth** — persistent `~/.cache/guestkit/cloud` pulls;
  S3 `GUESTKIT_S3_ENDPOINT`/`AWS_ENDPOINT_URL`; `azure://` URIs; GCS
  `gcloud storage` fallback; CI recipe `scripts/ci-cloud-disk-sources.sh`.
- **Offline heuristic remediations + linux-grub** — `systemctl enable/disable`
  → Symlink/FileDelete; fail2ban/auditd/chrony/apparmor/sshd enable offline;
  ufw default deny FileEdit; day-0 `linux-grub` (`--grub-timeout` /
  `--grub-cmdline`) for `/etc/default/grub`.
- **Offline PackageInstall staging** — when `GUESTKIT_PACKAGE_CACHE` (or
  `host_cache`) holds matching `.rpm`/`.deb`, offline `plan apply` stages
  packages + a first-boot systemd oneshot instead of skipping; optional
  `GUESTKIT_PACKAGE_FETCH=1` downloads missing packages on the host first;
  live install unchanged.
- **Windows offline password set** — `rescue -o reset-password --password`
  prefers AES/RC4 SAM NT-hash write via SYSKEY; falls back to SAM blank +
  HKLM RunOnce `net user` for first boot; omit `--password` to blank only.

### Changed
- **Docs** — Roadmap parked list cleared; CLI / quick-reference / feature guide /
  fix-plans updated for AES SAM passwords, `fix-grub`, and
  `GUESTKIT_PACKAGE_FETCH` offline staging.

## [0.3.19] - 2026-08-06

### Added
- **Cutover Passport** — `guestkit passport emit|verify`: versioned CI-gateable
  assurance artifact (evidence digest, boot/migration scores, FixPlan digest,
  Windows BitLocker hard-block + `windows_offline_ready`, optional live
  attestation via agent-proxy, optional Ed25519 sign). Suite handoff points to
  HyperSDK (export) + hyper2kvm (convert/deploy). Web: `POST /vms/:id/passport`
  + dock download. Worker op `guestkit.passport`.
- **`plan generate -p windows-domain-leave`** — offline domain→workgroup
  markers (`--workgroup`, default `WORKGROUP`).
- **`plan generate -p windows-timezone`** — offline `TimeZoneKeyName`
  (`--timezone`).
- **`plan generate -p windows-static-ip`** — offline static IPv4 on a known
  interface GUID (`--interface-guid --ip --mask [--gateway] [--dns]`).

## [0.3.18] - 2026-08-06

### Added
- **`plan generate --profile windows-hostname`** — offline ComputerName + Tcpip
  Hostname / NV Hostname (`--hostname` required). Apply with `--skip-backup`.
- **`plan generate --profile windows-winrm`** — WinRM Automatic +
  `WINRM-HTTP-In-TCP` firewall rule. Apply with `--skip-backup`.
- **`Symlink` / `FileDelete` plan ops** — offline guestfs `ln_sf` / `rm`
  (used by hardened `linux-ssh`).
- **`plan generate -p linux-ssh --user` + `--key` / `--key-file`** — inject
  `authorized_keys` into the enable plan.
- **Windows `rescue -o reset-password`** — offline SAM blank (chntpw-style)
  via `registry-write` / libhivex; clears password so interactive logon works.
- **`rescue --export-plan PLAN.yaml`** — emit a reviewable FixPlan for
  enable-ssh / inject-ssh-key / set-hostname / reset-password / fix-fstab.
- **Offline `DriverInject`** — apply uses `host_dir` / `GUESTKIT_VIRTIO_WIN`
  + `inject_windows_driver_dir` when built with `registry-write,agent`.
- **`migrate-repair --virtio-win DIR`** — wires VirtIO host tree into
  migration repair `DriverInject` (same as `$GUESTKIT_VIRTIO_WIN`).
- **Heuristic offline remediations** — firewalld enable → `Symlink`, ufw →
  conf edit, more sshd FileEdits; preview tags live-only ops as offline-skip.

### Fixed
- **`linux-ssh` plan fidelity** — wants enable via `Symlink` (not `CommandExec
  ln`), removes `/etc/ssh/sshd_not_to_be_run`, matches rescue enable path.
- **`from_security_profile` naming** — plan profile/tags follow the inspect
  profile name (not hardcoded `"security"`).
- **`rescue check-grub`** — diagnose-only rename (`fix-grub` kept as alias).

## [0.3.17] - 2026-08-06

### Added
- **`plan generate --profile linux-ssh`** — offline Linux SSH enablement
  (systemd `ssh`/`sshd` wants symlink + `/etc/ssh/sshd_config.d/99-guestkit.conf`
  with `PubkeyAuthentication yes`). Apply with `--skip-backup`.
- **`plan` `FileWrite` operation** — create/overwrite a guest file offline.
- **`rescue inject-ssh-key`** — `--user` + `--key` / `--key-file` appends to
  `authorized_keys`.
- **`rescue set-hostname`** — `--hostname` writes `/etc/hostname` and patches
  `/etc/hosts`.

### Fixed
- **`rescue enable-ssh`** — actually creates the systemd wants symlink and
  writes an sshd drop-in (previously only printed a manual `systemctl` note);
  write drop-in before unit enable; prefer real wants dirs / relative
  symlinks / `ln -sfn` when guestfs `ln_sf` rejects unit paths.
- **Windows `guest-fsfreeze-freeze`/`thaw`** — route to VSS marker shadows
  instead of the Linux `fsfreeze` binary so KubeVirt quiesced snapshots work
  on Windows guests.

## [0.3.16] - 2026-08-06

### Added
- **`plan apply --skip-backup`** — skip the mandatory full-image qcow2/raw copy
  before apply. For low-risk registry-only plans (enable RDP, etc.) a 30–40 GiB
  Windows golden backup is slower than the edit; default remains refuse-without-backup.
- **`plan generate --profile windows-rdp`** — offline Windows Remote Desktop
  enablement plan (fDenyTSConnections, NLA, TermService/UmRdpService Automatic,
  port 3389, inbound TCP/UDP firewall Active=TRUE). Apply with `--skip-backup`.

### Fixed
- **`plan apply` dirty NTFS** — run `ntfsfix` on NTFS devices before mount
  (same path as `agent-inject --windows`) so force-off / fast-startup disks
  mount read-write and hive edits are not silently skipped (0 operations).

## [0.3.15] - 2026-07-29

### Added
- **In-guest Windows agent, fully offline install** — `guestkit agent-inject --windows`
  provisions a Windows guest with no boot required: registers the `GuestKitAgent`
  service in the `SYSTEM` hive via hivex, and installs the virtio-serial (`vioser`)
  driver the QGA channel needs (driver files, `DevicePath`, service key, and
  `CriticalDeviceDatabase` entries parsed from the INF, including the KMDF binding).
- **Stock `qemu-guest-agent` takeover** — any `QEMU-GA`/`qemu-ga`/`QEMUGuestAgent`
  service found during Windows injection is disabled (`Start=4`) so GuestKit answers
  the virtio-serial channel uncontended, while remaining QGA-compatible so
  KubeVirt/libvirt see no difference.
- **Converted-image driver fix** — deletes the stale cached
  `SYSTEM\...\Enum\PCI\VEN_1AF4&DEV_1043` device key on converted images (e.g.
  VirtualBox eval → qcow2) so the PCI bus re-detects the virtio-serial device and
  runs a full driver install on next boot instead of staying stuck on "no driver."
- **Generic `guestkit-rpc` QGA passthrough** — every in-guest agent RPC method is
  now reachable through the standard QGA channel, so host automation only needs
  `virsh qemu-agent-command`.
- **Windows agent default channel** — the Windows service now defaults to the
  virtio QGA port, matching the Linux agent's channel selection.
- Fall back to `systemctl restart` when the D-Bus `RestartUnit` call fails.

### Documentation
- Page-by-page user manual (`docs/user/`) with per-page PDFs, linked from
  the README.
- `docs/features/guest-agent.md` documents the Windows offline install path
  end-to-end, including the stock-QGA disable step.
- README now surfaces the in-guest agent (previously undocumented at the top
  level) with a dedicated "What's New" section, plus CI/crates.io/PyPI/license
  badges.

## [0.3.14] - 2026-07-11

### Added
- **Boot-score trend** (`guestkit-ux.js`) — every boot score is recorded per disk
  in localStorage; a re-scan after a repair toasts the delta (`▲ +N` / `▼ −N`),
  and a new **📈 Boot-score trend** command renders the history as an inline SVG
  sparkline (CSP-safe, no external assets, reduced-motion aware).
- **Zyvor brand footer + logo** — the web console and login page now carry the
  `zyvor.dev` logo (linked) and a `zyvor.dev · HyperSDK · © 2026` credit line,
  matching the PacketWolf branding treatment.

### Documentation
- **Default web console login documented** — the seeded `admin` / `Admin@321`
  (previously only printed at install time by `package-auth-bootstrap.sh`) is now
  in the remote-deploy guide, getting-started, and README, each with a
  change-on-first-login warning. Also surfaced as a first-run hint on the login
  page, shown only when local login/bypass is available.
- **Run the web stack from GHCR** — new `deploy/docker-compose.ghcr.yml` (pulls
  only the public `ghcr.io/zyvorai/{zyvor-ui,zyvor-api,guestkit-worker}` images)
  plus a "Published images (GHCR)" guide covering pull, Compose (eval), and Helm
  (prod), cross-linked from the README and deployment docs.

## [0.3.13] - 2026-07-11

### Added
- **Deep offline inspection panels** — the `guestkit.inspect` worker handler now
  collects and surfaces, from a mounted disk: partitions (device/fstype/UUID) +
  fstab, installed kernels + default, boot-load kernel modules, systemd unit
  inventory, and user accounts (`/etc/passwd` → name/uid/home/shell/login). A
  second wave adds network detail (DNS servers, default gateway), machine-id,
  cloud-init presence, VM guest tools (open-vm-tools/vmware/vbox/hyperv/qemu-ga),
  firewall (ufw/firewalld/iptables) and SSH policy (root-login/password-auth).
  The web report renders each as a token-driven panel (Storage table, Kernels,
  Drivers, Systemd units, Users table, Guest platform), all reduced-motion aware.
- **Premium web-console UX layer** (`guestkit-ux.js`) — ⌘K fuzzy command palette
  (with `>` Ask-Zeus mode), dock cursor-magnify, event-bus rich toasts, activity
  log, cinematic Zeus scan overlay + verdict burst, ambient aurora, theme wipe,
  keyboard-driven fleet nav, click-to-copy, shortcut cheat sheet, skeleton
  loaders, Ask-Zeus starter chips, global drag-to-analyze overlay, first-run
  coach-mark tour, a canvas verdict share-card (PNG export), synthesized Web
  Audio cues, a Konami "storm mode", and a client-side fleet compare view.
- **OVA + cloud-image ingest** and **multi-node CephFS RWX vault** for shared
  image storage across cluster nodes.

### Fixed
- **Windows boot doctor** — Linux-only checks (BOOT-003 Initramfs, BOOT-004 GRUB)
  are now gated as N/A on Windows guests instead of failing as false blockers.
- **Legacy-BIOS Windows BCD/bootmgr detection** — the evidence builder checked
  only EFI paths, falsely flagging `BCD store not found` on legacy installs;
  now also detects `/Boot/BCD` and `/bootmgr` at the boot-volume root.
- **Security: JWT signing key fails closed** — with `AUTH_ENABLED=true`, the API
  refuses to start unless `JWT_SECRET` is a real value (previously fell back to a
  hardcoded, globally-known `change-me-in-production` key → forgeable tokens).
- **Security: DB password out of plaintext env** — `DATABASE_URL` now comes from
  the `zyvor-secrets` Secret via `secretKeyRef` instead of being interpolated
  into the API Deployment env (visible in `kubectl describe`).
- **`delete_vm` no longer 500s on analyzed disks** — the handler tears down
  `job_results → jobs → vm_images` transactionally instead of hitting the
  `jobs_vm_id_fkey` foreign-key constraint.
- **Helm multi-tenant collision** — the KubeVirt ClusterRole/Binding names are
  namespace-scoped (`zyvor-api-kubevirt-<ns>`) so a second install doesn't clash.

## [0.3.12] - 2026-07-10

### Added
- **Offline Windows registry writes** — `registry-write` feature links libhivex (hand-rolled FFI, LGPL-2.1 dynamic link — no copyleft crate) so fix-plan `RegistryEdit` operations mutate offline SOFTWARE/SYSTEM/SAM/SECURITY hives (`HKLM`) instead of being skipped; supports REG_SZ/EXPAND_SZ/DWORD/QWORD/MULTI_SZ/BINARY with whole-disk backup. Build with `--features registry-write` (needs `libhivex-dev`/`hivex-devel`)

## [0.3.11] - 2026-06-15

### Added
- **Guest Control Fabric** — transport-independent guest control with 7-tier ladder (virtio-serial → QGA exec → QGA builtin → push cache → offline disk)
- **New API routes** — `guest/status`, `guest/capabilities`, `guest/doctor`, `guest/readiness`, `guest/install-agent`, `guest/repair-plan`, `guest/file/read|write`, `guest/poll-reconcile`
- **QGA file bootstrap** — airgap agent install via `guest-file-write` + `guest-exec` (no guest network)
- **Agent Doctor** — probe tree, readiness score (0–100), live `guestkit.doctor` via transport ladder
- **Host-mediated polling** — background reconciler for `airgap_live` VMs without push telemetry
- **GuestActionPolicy extensions** — `execAllowlist`, `fileReadAllowlist`, `fileWriteAllowlist`, `freezeAllowed`, `maxExecOutputBytes`
- **UI** — Guest Control panel, Agent Doctor tree, control-state chips, host-mediated exec warning banner
- **Docs** — [guest-control-fabric.md](../features/guest-control-fabric.md)

### Changed
- **Guest intel routes** — `/guest/*` intel endpoints return `GuestControlEnvelope` with legacy fields in `data`
- **Exec policy** — when `GuestActionPolicy` exists, `execAllowlist` is required (no raw shell by default)
- **Repair worker** — honors `inject_qga`, `fix_cloud_init_network`, `validate_fstab`, `enable_systemd` job payload fields
- **Transport ladder** — attempts VirtioSerial (daemon + socket) and InGuestSocket before QGA exec RPC
- **Offline inject** — agent binary path aligned to `/usr/local/bin/zyvor-guest-agent` and `zyvor-guest-agent` systemd unit
- **Worker repair** — honors `inject_zyvor_agent` from job payload

## [0.3.10] - 2026-06-14

### Added
- **`deploy/scripts/e2e-ubuntu-k3s.sh`** — Ubuntu 22.04 k3s E2E: offline inspect/doctor, CDI VM, live guest intel, cluster offline inspect

### Fixed
- **Release CI** — optional `journal-native` feature for musl/static builds; install `libsystemd-dev` for gnu tarballs; fix `ApiError` mapping in guest pull; align VM tools `.sha256` artifact name
- **KubeVirt QGA transport** — virt-launcher pod lookup uses `kubevirt.io/vm` (KubeVirt 1.8 labels) with fallbacks
- **Guest agent install** — KubeVirt 1.8+ virtio guestagent disk (`serial: org.qemu.guest_agent.0`) instead of rejected `devices.channels`
- **Per-VM guest pull** — install/RPC paths use `/usr/local/bin/zyvor-guest-agent`; QGA failures no longer silently fall back to in-cluster `AGENT_PROXY_URL`

## [0.3.9] - 2026-06-13

### Fixed
- `cargo fmt` formatting in security profile score calculation
- Integration tests treat `unknown` OS distro as undetected and fall back to `/etc/debian_version`
- RPM workflow installs binary package when optional Python RPM is absent; verify step uses `command -v`
- Python wheel CI installs locally built artifacts instead of stale PyPI releases
- PyPI publish uses wheel-only upload with version synced from `Cargo.toml`

## [0.3.8] - 2026-06-12

### Fixed
- CI clippy warnings across agent, AI, guestfs, and assurance modules
- Integration test uses disk-to-disk `guestkit copy` with four arguments
- `Cargo.lock` synced for RPM `--locked` builds

## [0.3.7] - 2026-06-12

### Added
- **Abyss web console** — GuestKit deploy UI with deep-navy design system (aurora background, indigo/violet accents, frosted-glass cards), local Inter fonts, and GuestKit-branded brain/dock/mission rail
- **Console Copilot API** — briefing, ask, fleet overview, compare narrative, launch advice, and system status endpoints in `zyvor-api`
- **`zyvor-guest-agent` crate** — in-guest agent daemon for Windows and Linux VM Tools
- **Windows forensic depth** — EVTX parsing, persistence run keys, forensic profile merge in evidence collectors
- **QGA helpers** — KubeVirt guest-agent transport improvements for live inspection

### Changed
- Renamed Abyss UI modules to `guestkit-console.js`, `guestkit-ai.js`, `guestkit-features.js`
- Integration tests use `guestkit copy` (replacing removed `cp` alias)
- TUI view registry includes Assurance, SystemdDeep, and AiInsights (21 views)

### Fixed
- AI agent tool-call parser accepts JSON embedded in prose lines
- Failed-disk UX in web console (deduped job tracker, disk switch guidance)
- RPM spec `%changelog` weekday dates for Fedora builds

## [0.3.6] - 2026-05-27

### Added
- **In-guest agent** — optional `agent` feature: `guestkit agent` (virtio-serial JSON-RPC daemon), `guestkit agent-proxy` (host HTTP bridge), live evidence + fix-plan execution inside running VMs
- **`guestkit-agent-protocol`** — shared length-prefixed JSON-RPC types for agent and proxy
- **`repair --inject-agent` / `migrate-plan --export --inject-agent`** — offline guestfs injection of agent binary + systemd unit
- **Worker jobs** — `guestkit.agent.evidence` and `guestkit.agent.fix` via agent-proxy HTTP
- **TUI LIVE badge** — assurance view when `GUESTKIT_AGENT_SOCKET` responds to ping
- **CI** — `agent-release.yml` musl artifact workflow; integration tests behind `--features agent`
- **TUI fix-plan preview** — read-only modal of migration plan operations (`p` in Assurance, `: plan preview`)
- **TUI Assurance shortcuts** — dashboard `a` opens Assurance; global search indexes boot blockers and migration items
- **TUI Assurance view** — Security-group panel for `doctor` boot gate and `migrate-plan` scoring; `d`/`t`/`e` keys; palette commands `doctor`, `migrate-plan`, `export plan`
- **TUI config** — `[behavior]` `default_migration_target`, `assurance_on_startup`, `show_assurance_hint`
- **TUI UX** — scrollable view tab row (`,` / `.`); compact density on Issues list rows; palette `goto` aliases for all views

### Changed
- **Dashboard** — boot score line when assurance data is loaded
- **Documentation** — pruned CLI guide and CHANGELOG; TUI assurance docs updated

## [0.3.5] - 2026-05-26

### Added
- **Migration assurance platform** — evidence snapshot model (`EvidenceSnapshot`) as the digital twin primitive for scoring engines
- **`guestkit doctor`** — bootability prediction with weighted score, blockers, and `--explain` root-cause analysis
- **`guestkit migrate-plan`** — hypervisor-aware migration scoring (KVM/Proxmox/cloud) with driver injections and downtime estimate
- **`guestkit migrate-plan --export`** — write migration guidance as an executable fix plan (YAML/JSON)
- **`guestkit policy check`** — policy-as-code alias with expression DSL over evidence fields (`bootability.score >= 80`)
- **`guestkit fleet analyze`** — cluster identical VMs, detect snowflakes, flag migration blockers
- **`guestkit forensic-diff`** — security drift scoring between two disk snapshots
- **`guestkit repair --fix boot`** — transactional boot repair via fix plans with post-apply doctor validation
- **`--profile windows-migration`** — BitLocker, domain join, RDP, hypervisor remnants, driver gaps
- **Windows registry depth** — SAM/SECURITY hive parsing, BitLocker detection, pending reboot, domain/RDP audit
- **OSV CVE lookup** — offline cache at `~/.cache/guestkit/cve/` with static fallback database
- **Cloud disk sources** — optional S3/Azure/GCS backends (`--features cloud-s3`, etc.)
- **AI evidence tools** — deterministic bootability and evidence snapshot for the optional AI assistant
- **Assurance integration tests** — CLI and plan-generation coverage for doctor/migrate-plan/repair workflow
- **Documentation** — [migration-assurance.md](../features/migration-assurance.md); VM migration and fix-plans guides updated

### Changed
- **TUI navigation** — two-tier tabs (group + view rows); scrollable jump menu and help; `{`/`}` switch groups ([tui-enhancements.md](../features/tui-enhancements.md))

## [0.3.4] - 2026-05-25

### Added
- **`guestctl` binary** — separate crate binary (alias entry point); install via `cargo install guestkit` or client tarball symlink
- **GitHub Release user bundles** — full install tarball (`guestkit-<version>-linux-amd64.tar.gz`) matching remote deploy packaging
- **`scripts/package-binary-release.sh`** — local/CI packaging shared with GitHub Actions
- **TUI visual polish** — shared `widgets.rs` (stat chips, severity rail, progress bar, risk donut)
- **Theme variants** — `high-contrast` and `minimal` via `[ui] theme` in `tui.toml`
- **Config** — `show_emoji`, `density` under `[ui]`

### Changed
- CLI entry split into `guestkit::cli` module tree (`entry`, `invocation`, `commands_list`, `welcome`)
- TUI header, stats bar, tabs, footer, loading bar, fleet sidebar, and modal dim layer
- Dashboard and Issues views use carbon gauges, sparklines, and risk summary donut
- GitHub release workflow uploads user bundles (gnu + musl) instead of bare binaries
- Documentation: [tui-enhancements.md](../features/tui-enhancements.md) updated for carbon theme and visual polish

## [0.3.3] - 2026-05-22

### Added
- **Carbon control-plane TUI theme** — graphite surfaces (`#0B0E12`), orange accent (`#FF7A00`) on focus and risk states only
- **Zyvor branding** on TUI splash (`zyvor.dev` wordmark)
- **Risk-aware header border** — subtle red/amber glow from security issue counts
- **Documentation hub** (`docs/INDEX.md`) with pruned user-facing docs

### Changed
- TUI footer uses muted key hints; orange reserved for primary actions
- Default TUI theme config: `carbon`
- README: open-source branding (removed Community Edition wording)

### Fixed
- TUI dashboard and issues views use consistent `content_block` pane styling

## [0.3.1] - 2026-01-26

### Added
- Killer summary view on inspect; Windows registry-based version detection
- Universal fstab/crypttab rewriter for VM migration; loop-device primary path for RAW/IMG/ISO
- LVM volume group cleanup on shutdown

## [0.3.0] and earlier

Release notes for v0.3.0 (interactive REPL, expanded inspect), v0.2.0 (extended guestfs API coverage), and v0.1.0 (initial toolkit) are in [GitHub Releases](https://github.com/zyvorai/zyvor-guestkit/releases) and git history.
