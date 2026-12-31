# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Changed
- Agent: accounts with UID 60000-65535 are system accounts. The user inventory marks them as such, and `users.delete`, `lock`, `unlock` and `setExpiry` refuse them.

### Fixed
- `zyvor-vm-tools.iso` now carries every file its `linux/install.sh` needs; the installer stopped at the first missing one.
- `virtctl-guestkit` defaults to `ghcr.io/zyvorai/guestkit-mcp:<its version>`; the previous default, `ghcr.io/zyvorai/guestkit:latest`, cannot be pulled.
- `values-prod.yaml` pins the `v1.4.1` images.
- `install-k3s-ubuntu.sh` refuses to install k3s on a host that already runs another Kubernetes.
- `guestkit.users.lock` saves the previous account expiry in `/etc/zyvor/locked-accounts/<user>`, and `guestkit.users.unlock` restores it instead of clearing it.

## [1.4.1] - 2026-12-29

### Fixed
- The host-side QEMU guest-agent client no longer takes a late reply to an earlier request as the answer to the current one: each call now synchronises with `guest-sync-delimited` first.
- `guestkit.users.unlock` reports `password_enabled` from the shadow entry, so an account that never had a password is no longer reported as having one.
- The user inventory lists `nobody` as a system account.

## [1.4.0] - 2026-12-28

### Added
- `guestkit.units.enable`, `disable`, `mask` and `unmask`, off by default (`capabilities.unit_files`).
- `guestkit.users.lock`, `unlock` and `setExpiry` (`capabilities.user_management`).
- `guestkit.packages.rebootRequired`.

### Changed
- `guestkit.reboot` and `shutdown` are refused while a package operation runs, unless `force` is set.

## [1.3.7] - 2026-12-28

### Fixed
- Guest health no longer reports DNS as unhealthy when systemd-resolved has servers; DNS servers and search domains are now listed.
- Guest health no longer reports disk pressure because of read-only mounts made by the agent's sandbox or by read-only media.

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

### Added
- New web console in `console/` (Vite, React, TypeScript): Overview, Machines (Inspect, Doctor, Plan, Repair, Passport, Profiles, Files, Ask, History), Compare as a worker job, and a Cluster page. Sign-in follows `/auth/config` (local operator or SSO). The Cluster page lists KubeVirt and Kairon VMs with a Platform column.
- `zyvor-api` lists Kairon machines next to KubeVirt VMs (`platform` field) and counts both in the cluster VM total; the Helm chart grants read-only access to `machines.kairon.zyvor.dev`.
- Guest agent QGA commands for FluxVM: `guest-ssh-add-authorized-keys`, `guest-ssh-remove-authorized-keys`, `guest-ssh-get-authorized-keys`, `guest-set-user-password`, `guest-get-vcpus` and `guest-get-memory-blocks`. The account commands honour the new `capabilities.accounts` policy switch (on by default). Checked on Ubuntu 24.04: key install and SSH login, removal, password hash, vCPU and memory-block listing.
- The release workflow publishes the static agent as a plain `guestkitd` asset with a checksum.

### Changed
- `guest-suspend-disk`, `guest-suspend-ram` and `guest-suspend-hybrid` return an error. They used to return an empty success without suspending.
- The Pages site has a new home page and updated screenshots.

### Security
- `serde_json` 1.0.154 → 1.0.157 in the workspace, `guestkit-worker` and `zyvor-api` lockfiles, for RUSTSEC-2026-0649 (deserializing `RawValue` from a map skips JSON validation) and RUSTSEC-2026-0650 (parsing a `Value` from untrusted input can overflow the stack).

### Fixed (NBD allocation lock)
- A local user could stop root from attaching any disk: `/run/lock` is world-writable, so a `guestkit-nbd.lock` created there by another user cannot be opened by root, and under `sudo` there is often no `/run/user/0` to fall back to ("Failed to acquire NBD allocation lock"). Root now locks `/run/guestkit-nbd.lock`, which only root can create. A root process of an older version still locks `/run/lock`, so the two do not serialize against each other; allocation retries the next device if one is taken.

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

### Fixed (dashboard)
- The panel search box keeps focus while you type, resets when you switch panel, and the Summary panel no longer shows a filter that did nothing.
- Selecting or importing another image clears the previous image's results, and a late result for the previous image is dropped.
- A job that cannot be read fails with the API's message after five tries instead of showing "running" for five minutes.
- Pasted JSON with no doctor or inspect data says so instead of "Offline JSON rendered"; an empty firewall object shows a dash.
- Enter submits the sign-in form, and buttons and inputs use the page font.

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
- Licensed under the Zyvor Production License v1.0 (superseded on `main` by the Zyvor Production Licence v2.0): free for non-production use, a commercial license is required for production. SPDX headers added to every source file.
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

## [1.2.5] - 2026-10-03

### Fixed
- **Online snapshots failed at the filesystem freeze, and the agent claimed it had frozen.** `guestkitd` runs as `zyvor-agent` with an empty capability set, but the QGA handlers `guest-fsfreeze-freeze`/`-thaw` ran `fsfreeze` themselves, so every freeze failed with `Operation not permitted` and KubeVirt failed the snapshot of any VM with PVC-backed disks (measured on Ubuntu 24.04 under KubeVirt 1.9: a freshly installed agent cannot freeze; with `CAP_SYS_ADMIN` it can). The unit file already says privileged operations run in `guestkitd-exec`; freeze and thaw now do: a new `fsfreeze` action in the helper (`freeze`/`thaw` only, always `/`) and `executor_ipc::fsfreeze()` for the agent, falling back to an in-process call only when no helper is running (agent run as root). Also, `snapshot_hooks::freeze_filesystems`/`thaw_filesystems` treated a successfully *spawned* `fsfreeze` as success (`status().is_ok()`), so `snapshot.prepare` reported `fs_frozen: true` while nothing was frozen; they now use the same checked path. Covered by a test that starts the real `guestkitd-exec` with a fake `fsfreeze`. Requires the helper service (`zyvor-guest-agent-exec.service`, enabled by the packages) to be running.
- **Linux agent never connected to the hypervisor channel on stock distros.** The virtio port (`/dev/virtio-ports/org.qemu.guest_agent.0`) is `root:root 0600` but `guestkit-agent.service` runs as `zyvor-agent`, so the agent started, logged `failed to open virtio channel`, and KubeVirt reported no guest agent. The DEB, RPM and tarball now ship `60-zyvor-guest-agent.rules` (group `zyvor-agent`, mode 0660 for `org.qemu.guest_agent.0` and `com.zyvor.guestkit.0`) and reload/trigger udev on install. Verified on Ubuntu 24.04 under KubeVirt 1.9: with the rule the agent connects (`agentConnected`), without it it does not.
- **Concurrent NBD allocate+connect** — `NbdDevice::connect` holds a cross-process `flock` (`/run/lock/guestkit-nbd.lock`, fallback `/tmp`) across free-device selection and `qemu-nbd -c`, and retries the next free index on failure. Fixes races where two mounts claimed the same `/dev/nbdN` (fluxvm#104: `/dev/nbd0p1 already mounted`, wrong guest-agent token). `new()` no longer claims a device index before connect.

### Added
- **Offline inject on `run_migrate_repair`** — optional `inject_json` appends hostname, network files, users, services, first-boot scripts, cloud-init user-data, Active Directory rejoin, Windows KMS reactivation, and RDP enable to the repair plan. Empty or `"null"` is a no-op. `guestkit migrate-repair` has no inject flag; h2kvm passes the JSON from Python.
- **Live guest fix helpers** — `live_fix_commands()` returns shell lines (regenerate initramfs, update GRUB, optionally remove `open-vm-tools`). `run_live_plan(commands, dry_run=False)` runs those lines on the machine where Python is executing. It does not SSH.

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
- **PyPI** — Python distribution is `zyvor-guestkit`, owned by [pypi.org/user/zyvor](https://pypi.org/user/zyvor/). `hypersdk-guestkit` is retired. Import name stays `guestkit`.
- **GHCR registry** — container images publish/pull from `ghcr.io/zyvorai/{zyvor-ui,zyvor-api,guestkit-worker}` (was `ghcr.io/hypersdk`).
- **Docs** — customer wording is now users; CE vs Enterprise licensing is spelled out; docs site is Docusaurus.

### Removed
- Zyvor company terms and the distribution acceptance gate.

## [1.2.2] - 2026-09-06

### Added
- **Web Image Vault TUI parity** — OSS `deploy/ui` detail workspace: inspect inventory tabs, Assurance (plan/passport/repair preview + gated apply), Profiles, and Files browse.
- **API / worker** — `POST /api/v1/vms/:id/profile`, `POST /api/v1/vms/:id/explore` (`guestkit.explore` ls/stat/cat), repair `dry_run` query; larger inspect samples.

## [1.2.1] - 2026-09-03

### Security
- Patched RUSTSEC-2026-0176/0177 (pyo3 0.27.2 -> 0.29.2: out-of-bounds read in `PyList`/`PyTuple` iterators, missing `Sync` bound on `PyCFunction::new_closure` closures) and RUSTSEC-2026-0258 (h2 0.4.14 -> 0.4.16: unbounded empty DATA frames). `cargo audit` now reports zero vulnerabilities.
- Verified the pyo3 bump beyond `cargo check`: a real `maturin build --release --features python-bindings` produced a working wheel, installed cleanly into a fresh venv, and `import guestkit` reports the right version -- no breaking API changes hit this crate's bindings code between 0.27 and 0.29.

## [1.2.0] - 2026-09-03

### Added
- **GuestKit-assured QEMU/VirtIO runtime and `guestkit-qemu` CLI**, replacing `virsh qemu-agent-command` with direct QGA socket access.
- **`guestkit vm`** — local QEMU lifecycle management without libvirt.
- **`virtctl-guestkit guestfs`** — a drop-in for `virtctl guestfs`.
- **Cutover bundle**: gate, SELinux/sysprep/BitLocker handling, virtio-initramfs, agent-sign.
- **Cloud cutover profiles**, Rego policy checks, and an offline cloud-init datasource.
- **Passport handoff, fleet quarantine**, and the `virtctl-guestkit` plugin.
- **`guestkit img`, domain-disks, virtio-win, and firstboot** commands.
- `sbom-diff`, rescue dry-run Action, and Passport Action extras.
- **`guestkit shrink <image>`** -- shrinks an oversized-but-mostly-empty guest disk's declared virtual size to match its real data footprint, so it stops looking far bigger than it actually is to downstream tools. Motivated by a real KubeVirt/CDI import failure: a VMware "growable" VMDK declared at 500GB virtual holding 6GB of actual data uploaded successfully, then was rejected by CDI at the finish line because the cluster's storage didn't have 500GB free -- CDI requires the destination to fit the full declared virtual size regardless of real usage.
  - `--dry-run` -- report what would happen without changing anything.
  - `--min-ratio N` (default `3.0`) -- only shrink when virtual/actual size ratio is at least this much.
  - `--headroom-pct N` (default `20`) -- extra space left over the filesystem's true minimum size.
  - `--json` -- machine-readable output, consumed by hyper2kvm's `--shrink-oversized-disk` pipeline step.
  - v1 scope is intentionally narrow for safety: a single/last ext2/3/4 partition, MBR or GPT, no LVM/LUKS -- any other layout is reported and left untouched, never a hard error and never a guess, since this operation mutates the guest filesystem and partition table.
  - **Implementation: build a fresh, correctly-sized destination and copy files across (`rsync -aHAX`), not an in-place `resize2fs` shrink.** In-place shrink was tried first and rejected by measurement: `resize2fs` relocates data per-inode, so a real OS install (tens of thousands of files scattered across block groups sized for the original huge nominal capacity) took 40+ minutes and was still running, vs. ~50s for the same nominal size with one large test file -- the cost is dominated by how scattered the real data is, not its total size. The copy-based approach's cost scales with actual bytes copied (a couple of minutes for ~6GB), matching what `virt-resize` does internally. No new dependency on the libguestfs appliance -- built from the same lightweight tools (`resize2fs`, `sgdisk`, `mke2fs`, `rsync`, `dd`, `qemu-img`) guestkit already shells to elsewhere.
  - GPT disks are resized via `sgdisk -d/-n` (delete + recreate the partition, new bounds and backup-header repair in one write) rather than `parted resizepart` + `sgdisk -e`: after copying the original partition table bytes into the smaller destination container, the copied primary GPT header still points its backup/AlternateLBA at the *original* disk's end -- `parted` can't even open the disk to inspect it ("Invalid argument during seek for read"), and `sgdisk -e` alone refuses too ("Problem: partition 2 is too big for the disk. Aborting write operation!", since it validates every partition against the current device size before writing anything, and the still-huge partition 2 fails that check even though fixing the header is what would resolve it). Deleting and recreating the partition at its new, valid bounds sidesteps that chicken-and-egg validation entirely.
  - New `Guestfs::disk_actual_size()` and `Guestfs::disk_resize_shrink()` in `guestfs::disk_mgmt`.

### Fixed
- **`disk_virtual_size()` / `disk_format()` returned the wrong value for VMDK and other formats with a nested `children` block in `qemu-img info --output=json`** -- both parsed the JSON by scanning raw text for the first line containing `"virtual-size"`/`"format"`, but qemu-img's JSON nests a `children[].info` object (the underlying file's own size/format) that repeats those same keys *earlier* in the text than the real top-level values. For a VMDK this silently returned the file's raw byte length (e.g. 6GB) instead of its declared virtual size (e.g. 500GB) -- caught while building the `shrink` command above, whose whole purpose is telling those two numbers apart. Both now parse the full JSON via `serde_json` and read only the top-level keys.
- **Two simultaneous `Guestfs` handles in one process silently mounted on top of each other, discarding one filesystem's contents** (`guestfs::mount::create_mount_root`) -- the per-handle mount directory was named `guestkit-<pid>` using only the process ID, so a second handle created in the same process (needed by `shrink` for its simultaneous source + destination filesystems) computed the *identical* path; `fs::create_dir_all` on an already-existing directory succeeds silently, so the second `mount()` call mounted its filesystem directly on top of the first's, shadowing it. Caught by verifying `shrink`'s output disk's actual contents rather than trusting its "success" log line -- the very first working end-to-end run had silently produced an empty destination filesystem (`lost+found` only, all real data discarded). Fixed with a per-process atomic counter appended to the directory name; every prior caller only ever used one handle at a time, so this was previously latent.
- `guestfs::mount()` now remounts read-write when a caller's mount hits an already-mounted device, instead of failing.
- Gate passport writes on non-writable image directories; companion CLIs are now installed on deploy.
- BOOT-003 false positive when `/boot` is a separate fstab partition.
- `guestkit qga_client` build failure (missing `FileTypeExt` import for `is_socket`).
- Stopped flagging `open-vm-tools` as a proprietary VMware remnant.
- Patched RUSTSEC-2026-0185 (quinn-proto, remote memory exhaustion via unbounded out-of-order stream reassembly) and cleared rustfmt drift that was blocking CI.
- Various stale CLI names, dead links, and a license contradiction in the docs.

### Security
- RUSTSEC-2026-0185 (see above).

### Docs
- Documented the split: GuestKit certifies disks, Ephemera (now FluxVM) runs and manages VMs — including pointing the suite handoff and virsh guide at FluxVM.
