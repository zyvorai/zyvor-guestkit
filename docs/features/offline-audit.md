# Offline image audit

`guestkit image-audit` inspects a disk image **without booting it and without
any agent**, using a read-only mount, and reports hardening problems and boot
hazards with a severity and a confidence for every finding.

```
guestkit image-audit disk.qcow2                       # text, scopes hardening + boot + identity + network + cloudinit (+ multidisk with 2+ disks)
guestkit image-audit disk.qcow2 --scope hardening     # hardening | boot | identity | network | cloudinit | multidisk | telecom | all
guestkit image-audit disk.qcow2 --scope network       # multi-NIC network-config validation
guestkit image-audit disk.qcow2 --scope cloudinit     # cloud-init config and NoCloud seed validation
guestkit image-audit root.qcow2 data1.qcow2 data2.qcow2   # one VM, several disks (see "Multi-disk VMs")
guestkit image-audit disk.qcow2 --scope telecom       # opt-in: DPDK / SR-IOV readiness (not part of all)
guestkit image-audit /mnt/ro-guest-root               # an already mounted or extracted guest root works too
guestkit image-audit disk.qcow2 -o json > audit.json  # json | yaml | text | sarif
guestkit image-audit disk.qcow2 --fail-on high        # exit 2 if any finding >= high
guestkit image-audit disk.qcow2 --rules org.yaml --waivers waivers.yaml --baseline golden-audit.json

guestkit image-audit-diff golden.qcow2 candidate.qcow2
guestkit image-audit-diff before.json after.json --fail-on-regression medium -o json
```

The flags above match `guestkit image-audit --help` and
`guestkit image-audit-diff --help` at the commit this page was last checked
against (`--scope`, `-o/--output`, `--fail-on`, `--rules`, `--waivers`,
`--baseline`; the diff command takes `--scope`, `-o text|json|yaml` and
`--fail-on-regression`, and has no `sarif` output).

## Scopes at a glance

| `--scope` | Rule ids | In `all`? | Notes |
|---|---|---|---|
| `hardening` | SSH, SUDO, PAM, LOGIN, ACCT | yes | [Hardening rules](#hardening-rules---scope-hardening) |
| `boot` | BOOT-001..053 | yes | [Boot rules](#boot-rules---scope-boot) |
| `identity` | IDENT-001..014 | yes | [Identity and leftover state](#identity-and-leftover-state---scope-identity) |
| `network` | NET-001..012 | yes | [Network configuration](#network-configuration---scope-network) |
| `cloudinit` | CI-001..051 | yes | [Cloud-init validation](#cloud-init-validation---scope-cloudinit) |
| `multidisk` | MDISK-001..006, 010, 020 | only with 2+ disks | [Multi-disk VMs](#multi-disk-vms-image-audit-disk1-disk2----scope-multidisk) |
| `telecom` | TEL-001..013 | **no, opt-in** | [Telecom data-plane readiness](#telecom-data-plane-readiness---scope-telecom); no rule is above Low |
| `all` (default) | hardening + boot + identity + network + cloudinit (+ multidisk with 2+ disks) | | telecom must be requested explicitly |

Custom rules (`--rules`, ids of your choosing) run with every scope.

`image-audit-diff` accepts disk images or saved `image-audit -o json` reports
(schema `guestkit.offline-audit/1`), so a golden image can be audited once and
compared against later builds in CI. The diff output has schema
`guestkit.offline-audit-diff/1` with `added`, `resolved`, `severity_changed`,
`unchanged` and a `verdict` of `unchanged`, `improved`, `regressed` or `mixed`.
Findings are matched by rule id, file and subject, not by line number.
`--fail-on-regression SEVERITY` exits 2 when a new or worsened finding is at or
above the severity.

## Identity and leftover state (`--scope identity`)

An image that still carries a machine-id, DHCP leases, shell history, a
registration or a node identity makes every clone share it. The rules follow
the operations of `virt-sysprep`, and each remediation names the matching
operation. History, keytabs, keys and mail are counted or named, never copied.

| Id | Rule |
|---|---|
| IDENT-001 | machine-id baked in (empty, `uninitialized` and all-zero are fine; `/var/lib/dbus/machine-id` only when it differs) |
| IDENT-002 | DHCP client lease files with content |
| IDENT-003 | shell and tool history (bash, zsh, python, mysql, psql, sqlite, node, less) for `/root` and `/home/*` |
| IDENT-004 | saved random seed (`/var/lib/systemd/random-seed`) |
| IDENT-005 | user cron and at jobs in the spool |
| IDENT-006 | account file backups (`passwd-`, `shadow-`, `group-`, `gshadow-`, `.bak`, `.old`); Medium when a shadow file is among them |
| IDENT-007 | local mail spool |
| IDENT-008 | subscription or registration identity (`/etc/pki/consumer`, `/etc/pki/entitlement`, RHN `systemid`, `yum/uuid`) |
| IDENT-009 | enrolled config-management identity (Salt minion key, Chef client key, Puppet agent key, Zabbix PSK) |
| IDENT-010 | Kerberos host keytab (High) |
| IDENT-011..014 | leftovers: files in `/tmp` and `/var/tmp`, crash dumps, package caches, logs and login records |

## Network configuration (`--scope network`)

Multi-NIC network configuration that is valid on the machine it was built on
often fails on another hypervisor or on a clone. This scope reads cloud-init
`network-config` (v1 and v2: inline in `/etc/cloud/cloud.cfg*` and in the
`/var/lib/cloud/seed/*` NoCloud seeds), netplan, NetworkManager keyfiles,
ifupdown (`/etc/network/interfaces*`) and RHEL `ifcfg` files, and checks them
together. Nothing from the image is executed. MAC addresses are never copied
into the report. It is part of `--scope all`.

Not repeated here because `--scope boot` already reports them: netplan YAML
errors (BOOT-050), cloud-init YAML errors in `cloud.cfg.d` (BOOT-040), MAC pins
in netplan and `ifcfg` (BOOT-051), the presence of `70-persistent-net.rules`
(BOOT-052) and the netplan version (BOOT-053).

| Id | Rule |
|---|---|
| NET-001 | syntax: invalid YAML in a cloud-init seed, invalid NetworkManager keyfile, cloud-init network `version` not 1 or 2, v1 `config` not a list |
| NET-002 | interface matched by a hypervisor-dependent name (`eth0`, `ens3`, `enp1s0`, `eno1`) instead of `driver` or MAC (Low, likely) |
| NET-003 | `set-name` without `match`, empty `match`, one `set-name` used twice, `set-name` colliding with a name-matched definition |
| NET-004 | the same interface configured by several managers (netplan, NetworkManager, ifupdown, ifcfg), or defined twice with different settings. cloud-init is exempt: netplan rendered from it repeats its interfaces |
| NET-005 | interface with neither DHCP nor a static address (bond/bridge members and VLAN parents excluded), `auto X` without `iface X`, `static` without `address` |
| NET-006 | DHCP and a static address on the same interface |
| NET-007 | NIC naming pinned to the imaged machine's MACs: `ATTR{address}` rules in `/etc/udev/rules.d`, `[Match] MACAddress` in `/etc/systemd/network/*.link`; notes names bound to several MACs (clone renumbering) |
| NET-008 | netplan present without netplan installed, or its renderer (`networkd`, `NetworkManager`) not in the image |
| NET-009 | VLAN parent, bond member, bridge port or controller that is not defined. High for netplan references and controllers; Low (heuristic) where the target may be a plain kernel NIC |
| NET-010, 011 | info: static addresses but no default route, or no DNS server anywhere (suppressed when any interface uses DHCP) |
| NET-012 | NetworkManager keyfile not mode 0600, which NetworkManager ignores |

NET-002 is a Low "likely": it depends on the target hypervisor, which an
offline view cannot see. Prefer `match: {driver: ...}` or let cloud-init render
the config on first boot. Use `--waivers` for interfaces you accept.

## Cloud-init validation (`--scope cloudinit`)

Reads `/etc/cloud/cloud.cfg`, `/etc/cloud/cloud.cfg.d/*.cfg` and any NoCloud seed
(`/var/lib/cloud/seed/nocloud*/user-data`, `meta-data`, `vendor-data`) as data.
cloud-init and the commands in `runcmd`/`bootcmd` are never run. Part of
`--scope all`; `cloud-init` is accepted as a spelling of the scope.

| Rule | What it finds |
| --- | --- |
| CI-001 | file is not valid YAML (High, confirmed). `BOOT-040` reports the same for `cloud.cfg*` under `--scope boot`; CI-001 also covers seed files |
| CI-002 | seed `user-data` has no `#cloud-config` first line (High when the content parses as a mapping, otherwise Medium). Scripts, `#include`, MIME and `## template: jinja` are valid user-data and not flagged |
| CI-003 | document is a list or scalar, not a mapping |
| CI-004 | duplicate key (cloud-init keeps the last one; Low) |
| CI-010 | unknown top-level key (Low, heuristic) |
| CI-020 | `datasource_list` holds only platform-specific sources (Ec2, Azure, GCE, ...) and no `None`: on KVM the first boot waits for metadata that never comes |
| CI-021 | a seed exists but `NoCloud` is not in `datasource_list` |
| CI-030 | seed present but no SSH key, password or `chpasswd` entry anywhere (High, likely) |
| CI-031 | `users` omits `default`, `disable_root` is on (the default) and no listed user has a key or password: platform keys have no account to land in (High, likely) |
| CI-032 | only passwords configured while `ssh_pwauth: false` (console login only; Low) |
| CI-040 | `runcmd`/`bootcmd` starts a program that is not in the image (Info, heuristic) |
| CI-050 | seed baked in but no cloud-init executable or unit in the image |
| CI-051 | seed baked in but `/etc/cloud/cloud-init.disabled` exists |

What this cannot know, and how the findings are hedged:

* Unknown keys are compared with a snapshot of upstream
  `schema-cloud-config-v1.json` (top-level properties, read 2026-12-02) plus the
  system-config keys that are not in that schema (`datasource`,
  `datasource_list`, `network`, `def_log_file`, ...). Other cloud-init versions
  differ, hence Low and heuristic. Nothing deeper than the top level is
  validated.
* The effective configuration is approximated: a later file replaces an earlier
  top-level key and seed user-data replaces system config. cloud-init can
  deep-merge (`merge_how`), so lockout findings are *likely*, not confirmed.
  They are skipped altogether when any config file or the seed user-data could
  not be parsed or is not `#cloud-config`.
* Keys injected by a cloud platform at runtime, and the image's own accounts
  (console access), are invisible. `meta-data` `public-keys` count as a key.
* `runcmd`/`bootcmd`: only the first word of each command is checked, against
  the standard system directories; shell builtins, variables, relative paths and
  files created by `write_files` in the same document are skipped. Packages
  installed by cloud-init itself at boot are not modelled.
* Passwords, hashes, keys and command lines are never copied into a finding;
  only key names, paths and counts.
## Multi-disk VMs (`image-audit DISK1 DISK2 ...`, `--scope multidisk`)

A VM's storage topology is written in the root disk's `/etc/fstab`,
`/etc/crypttab` and `/etc/mdadm.conf`, but the devices they name live on the
other disks. Pass every disk of the VM, in boot order:

```
guestkit image-audit root.qcow2 data.qcow2 --scope multidisk
guestkit image-audit root.qcow2 data.qcow2          # --scope all adds multidisk when 2+ disks are given
```

How it works. GuestKit attaches one disk per handle, so each disk is opened
read-only on its own. The first disk with an operating system is mounted and
audited exactly as before; every other disk is read for signatures only
(filesystem UUID/label, PARTUUID, `crypto_LUKS`, `linux_raid_member`, and for
LVM physical volumes the text metadata of the PV: VG name, PV ids, LV names).
Nothing is executed and nothing is mounted beyond the root disk. The union of
all disks is also what `BOOT-031` resolves fstab UUID/LABEL/PARTUUID against, so
a data disk you supplied no longer shows up as unresolved. The report's `notes`
list every disk and whether it was mounted or only read. If a disk cannot be
read, "missing device" findings are skipped rather than guessed. A single disk
with `--scope multidisk` works but cannot tell "on another disk" from "missing",
and says so. A directory cannot be combined with other disks.

| Id | Rule |
|---|---|
| MDISK-001 | fstab entry (UUID, LABEL, PARTUUID, `/dev/disk/by-*`, `/dev/mapper/vg-lv`, `/dev/vg/lv`) matches nothing on the supplied disks, or names an LV its VG does not have. Severity High; Medium for swap; Low with `nofail`/`noauto`. UUID/LABEL/PARTUUID cases are `BOOT-031` when the boot rules run |
| MDISK-002 | crypttab source device on none of the supplied disks (High, Low with `nofail`) |
| MDISK-003 | mdadm.conf `ARRAY` with no member on the supplied disks (High when a required fstab mount uses it) |
| MDISK-004 | md array with fewer members than `num-devices` (High when the missing count exceeds the level's redundancy, e.g. RAID0 or two lost of RAID5) |
| MDISK-005 | LVM VG whose metadata lists physical volumes that are not on the supplied disks (partial VG; High when a required fstab mount uses it; Confirmed, read from the PV metadata) |
| MDISK-006 | fstab `/dev/sdX`, `vdX`, `xvdX`, `nvmeN` name that points past the last supplied disk |
| MDISK-010 | fstab kernel device name on a multi-disk VM: sdX/vdX order changes with controller, hypervisor and attach order (Medium; the detail names the UUID of the partition that holds that slot in the supplied order). `BOOT-034` is the single-disk Low version |
| MDISK-020 | Info: a filesystem, LUKS container or md member on a non-root disk that no fstab, crypttab or mdadm.conf entry refers to (skipped when kernel names make the mapping a guess) |

Limits. A root filesystem that itself spans disks (LVM across PVs or md RAID)
cannot be mounted one disk at a time; the command fails with that message
instead of auditing a partial root. md arrays without `num-devices` in
`mdadm.conf` are checked for "no member" only. LVM metadata is parsed from the
first 2 MiB of each PV (single metadata area, no wrapped ring buffer); a PV whose
metadata cannot be parsed is listed but yields no VG findings. `doctor` and
`migrate-plan` still take one image.

## Output as SARIF

`-o sarif` writes SARIF 2.1.0 for code-scanning dashboards and other SARIF
consumers. Rule ids become SARIF rules, severity maps to `error` (critical,
high), `warning` (medium) and `note` (low, info), and the rule carries a
`security-severity` score. Locations are guest paths relative to the guest root
(`uriBaseId` `GUESTROOT`, with `startLine` when known). Each result has a stable
`partialFingerprints` key (rule, file and subject, not the line). The report's
`notes` become tool notifications. Waived findings are kept as results with a
SARIF `suppressions` entry (`kind: external`, the justification and owner).
Whether a given dashboard honours `suppressions` varies; GitHub code scanning is
reported by several projects to ignore them, which was not confirmed against its
documentation. Filter with `--waivers` if you need the findings gone from the
upload.

## Waivers and baselines

```
guestkit image-audit disk.qcow2 --waivers waivers.yaml
guestkit image-audit disk.qcow2 --baseline golden-audit.json
```

```yaml
waivers:
  - id: SSH-*                       # rule id, * and ? wildcards
    path: /etc/ssh/*                # optional, matched against the file (no line number)
    subject: PermitRootLogin        # optional
    reason: bastion host needs it   # required
    owner: security-team            # optional
    expires: 2027-03-31             # optional, valid through that day
```

A waiver is a documented decision, so `reason` is required and the file is
validated strictly (unknown keys, bad dates and an empty reason are errors).
Waived findings leave `findings` (and the counts and `--fail-on`) but stay in the
report under `waived` with the reason, owner and expiry. An **expired** waiver no
longer suppresses and is listed in `notes`; a waiver that matches nothing is
listed as **stale**, so the file cannot silently rot. `--baseline` takes a saved
`image-audit -o json` report and suppresses findings that were already in it
(matched by rule, file and subject, so a moved line does not make a finding new),
which is the "only fail on new problems" mode for existing images. A baseline that
is not an audit report is an error, not "no baseline".

## Your own rules (`--rules FILE`)

```yaml
rules:
  - id: ORG-001
    title: Corporate login banner is missing
    severity: medium            # info | low | medium | high | critical
    confidence: confirmed       # optional: confirmed (default) | likely | heuristic
    category: policy            # optional, default custom
    kind: line-missing
    path: /etc/issue            # absolute; * and ? allowed in the last component only
    pattern: "Authorized use only"
    remediation: Install the standard banner.
```

Kinds: `file-present` (fails when a matching file exists), `file-missing`,
`line-matches` (fails per matching line), `line-missing` (fails when no line
matches; `missing_ok: true` ignores an absent file) and `max-mode` (fails when
permission bits exceed `max_mode`, for example `0640`). Rules run through the
same confined reader as the built-in rules. A finding gives the line number and
the pattern, never the matching line, so a rule aimed at a credentials file
cannot leak the value. The file is validated before the image is opened: unknown
keys, duplicate ids, relative or `..` paths, wildcards in directory components,
invalid or oversized regexes (linear-time engine, 1 KiB, size-limited) and more
than 500 rules are errors.

## Audit a directory

`image-audit` also accepts an already mounted or extracted guest root directory
instead of a disk image. The same confined reader and rules run; filesystem
UUID/label references cannot be resolved without an image, which is stated in the
report's `notes`. This needs no libguestfs, root or KVM, so it also works in CI
over an unpacked container or rootfs tarball.

## Boundaries

* Read-only: the image is opened and mounted read-only; nothing is written.
* Zero boot, no agent: files are read from the mounted tree only. No guest code
  is executed.
* Hostile images are expected. All reads go through `offline::GuestRoot`:
  symlinks are resolved against the guest root (an absolute link such as
  `/etc/passwd` cannot reach the host), loops fail cleanly, FIFOs, sockets and
  devices are never opened, and caps apply (1 MiB per file, 4096 directory
  entries, include depth 8, 256 files per rule group, YAML documents with many
  aliases are not parsed).
* No secrets in output. Password hashes, host private keys and authorized keys
  are never copied: findings contain rule ids, locations, account names and
  counts.

## Confidence

| Value | Meaning |
|---|---|
| `confirmed` | The exact setting or missing file was read from the image. |
| `likely` | Observed, but the effect depends on distribution defaults or on devices the offline scan cannot see (LVM, LUKS inner filesystems, swap). |
| `heuristic` | Cannot be proven offline (for example an apparently missing kernel when `/boot` may be a separate partition that was not part of the image). |

The report's `notes` list states every limit that applied (oversized or
unreadable files, caps reached, `Match` blocks not evaluated, device references
that could not be verified). A clean report with notes is not "all clear" for
the noted items.

## Telecom data-plane readiness (`--scope telecom`)

Opt-in checks for images meant to run DPDK, SR-IOV or other NFV data-plane
workloads. It is **not** part of `--scope all`, and no rule is above `Low`, so a
general-purpose image reports a handful of low and informational findings
instead of failing a gate. Nothing is executed: configuration is parsed, the
module index files are read, and the initramfs is only *listed* (cpio entry
names; gzip, zstd and plain archives, with early-microcode prefixes; xz, lz4 and
bzip2 are reported in `notes` and skipped, never guessed).

```
guestkit image-audit disk.qcow2 --scope telecom
guestkit image-audit disk.qcow2 --scope telecom -o sarif
```

| Id | Severity | Rule |
|---|---|---|
| TEL-001 | Low | no hugepage reservation: no non-zero `hugepages=` on the kernel command line, `vm.nr_hugepages` in sysctl.d, or tuned `[sysctl]` |
| TEL-002..004 | Low | kernel command line (GRUB defaults, `grub.cfg`, `grubenv`, BLS entries, `/etc/kernel/cmdline`, tuned `[bootloader]`) lacks `isolcpus=`, `nohz_full=` or `rcu_nocbs=` |
| TEL-005 | Low | IOMMU not enabled (`intel_iommu=on`, `amd_iommu=`, `iommu=`) or switched off |
| TEL-006 | Info | IOMMU enabled without `iommu=pt` |
| TEL-007 | Low | kernel has no loadable or built-in `vfio`, `vfio_pci`, `vfio_iommu_type1` (or `iommufd`) in `modules.dep` / `modules.builtin` |
| TEL-008 | Info | DPDK userspace present (`dpdk-testpmd`, `dpdk-devbind`, `/usr/share/dpdk`, `librte_eal`) or absent |
| TEL-009 | Low / Info | none of `iavf ice ixgbevf i40evf mlx5_core mlx5_ib` exists for the kernel (Low); which ones do (Info) |
| TEL-010 | Info | loadable NIC/VF drivers missing from the initramfs listing (matters only for early-boot networking) |
| TEL-011 | Low / Info | 1 GiB hugepages on the command line without a `pagesize=1G` hugetlbfs mount (Low); no hugetlbfs mount or `dev-hugepages.mount` at all (Info) |
| TEL-012 | Low / Info | tuned `cpu-partitioning` active with empty `isolated_cores` (Low); profile not active (Info). When active, `isolated_cores` counts as satisfying TEL-002..004 |
| TEL-013 | Low / Info | cpufreq governor configured but not `performance` (Low); none configured (Info, heuristic) |

Command-line findings are `Likely`, never `Confirmed`: the hypervisor, firmware
or an orchestrator can pass parameters the image does not contain. When the
image has no command-line source at all the checks are skipped and a note says
so. Module checks run once per kernel in `/lib/modules` (up to 8) and are
skipped with a note when there is no `modules.dep`. Initramfs reads are bounded
(512 MiB file, 1 GiB unpacked, 400k entries). Use `--waivers` to accept findings
that do not apply, for example `TEL-0*` on a general-purpose image.

## Hardening rules (`--scope hardening`)

| Id | Rule |
|---|---|
| SSH-001..009, 013..018 | sshd: root login, password auth, empty passwords, protocol 1, X11, weak ciphers/MACs, MaxAuthTries, host-based auth, IgnoreRhosts, PermitUserEnvironment, PermitTunnel, GatewayPorts, `LogLevel QUIET`, LoginGraceTime over 120 s or 0 (SSH-015..018 only fire on an explicit value). `Include` is followed, first value wins, `Match` blocks are noted but not evaluated. |
| SSH-010, 011, 012 | baked-in host keys (names only), loose host key permissions, authorized keys present (counts only) |
| SUDO-001..004 | NOPASSWD (High for ALL commands), `!authenticate`, `!env_reset`, group/world-writable sudoers files; `@includedir` and `#include` followed with sudo's file-name rules |
| PAM-001..004 | `nullok`, `pam_permit` as `sufficient`, weak `pam_unix` hashing, no lockout module |
| LOGIN-001..005 | `ENCRYPT_METHOD` MD5/DES, `PASS_MAX_DAYS`, `UMASK`, `PASS_WARN_AGE` under 7, `SHA_CRYPT_MIN_ROUNDS` under 5000 |
| ACCT-001..006 | extra UID 0, empty passwords, NIS `+` entries, system accounts with login shells, MD5/DES password hashes, `/etc/shadow` and `/etc/passwd` permissions |

## Boot rules (`--scope boot`)

| Id | Rule |
|---|---|
| BOOT-001..007 | no kernel, kernel without initramfs, no `/lib/modules/VERSION`, dangling boot symlinks, empty or truncated kernel/initramfs, orphan initramfs |
| BOOT-010 | BLS entry (`/boot/loader/entries`) references a missing file |
| BOOT-020..023 | GRUB config without entries, missing `linux`/`initrd` target, `search --fs-uuid` for a UUID not in the image, no bootloader config |
| BOOT-030, 036 | `root=` / `resume=` does not resolve to a filesystem in the image |
| BOOT-031..035 | fstab: unresolved UUID/LABEL, duplicate mount points, network mounts without `nofail`/`_netdev`, kernel device names, no root entry |
| BOOT-040..043 | cloud-init config not valid YAML, disabled, per-instance state baked in, bad `datasource_list` |
| BOOT-050..053 | netplan not valid YAML or no `network:`, MAC-pinned network config (netplan, ifcfg `HWADDR`), persistent net udev rules, netplan version |

Filesystem UUIDs and labels come from the image's partitions. PARTUUID and
PARTLABEL, `/dev/disk/by-id`, `/dev/mapper` and LVM names are reported as
unverifiable (counted in the notes) rather than guessed.

## Library and MCP

```rust
use guestkit::offline::{GuestRoot, AuditScope, run_audit, diff_reports};
let root = GuestRoot::new("/mnt/ro-guest-root")?;          // any mounted tree
let report = run_audit(&root, AuditScope::All, &[], "disk.img");
```

`AuditScope` has the variants `Hardening`, `Boot`, `Identity`, `Network`,
`CloudInit`, `Multidisk`, `Telecom` and `All` (`All` excludes `Telecom`). The per-scope entry points are
`audit_hardening`, `audit_boot_readiness`, `audit_identity`,
`audit_network_config`, `audit_cloudinit`, `audit_multidisk` and `audit_telecom`.

`Guestfs::guest_root_dir()` returns the host directory of a read-only guest
mount. `guestkit mcp-serve` (feature `mcp`) exposes the report through the
`get_offline_audit` tool. Everything is additive; no existing public item
changed.

## Consumers

* **Kairon `kaironctl import preflight SOURCE`** runs `guestkit doctor
  --target kvm -o json -- IMAGE` through `PATH` (or reads a saved doctor JSON
  with `--from-json`). With `--audit` it also runs `guestkit image-audit
  --scope S -o json [--rules F] [--waivers F] -- IMAGE`, where `--scope` is
  only passed when `--audit-scope` is set (for example `telecom`). It passes no
  `--fail-on`, so the audit itself exits 0 and Kairon decides what a finding
  means. Scope, rules and waivers are validated by guestkit, not by Kairon.
  If the installed guestkit lacks `image-audit` or a scope, Kairon reports the
  guestkit error instead of silently skipping. Source: `internal/kaironctl/import_preflight.go`
  and `docs/guides/machine-image-import.md` in the Kairon repository.
* **FluxVM** links guestkit as a library, not through the CLI: the
  `fluxvm-image` crate declares `guestkit = { path = "../../../guestkit",
  features = ["registry-write", "agent"] }`, a relative path to a sibling
  `guestkit` checkout. A change to this repository's `Cargo.toml` (for example
  the `flate2` and `zstd` dependencies that became non-optional for the
  telecom scope) therefore reaches FluxVM builds as soon as that checkout is
  updated, without a release or a version bump.

## Tests

The rule sets are tested on synthetic trees built in temporary directories,
including hostile cases: absolute and `..` symlink escapes, symlink loops, FIFOs,
oversized files, directory and include fan-out, include cycles, truncated and
non-UTF-8 account files, YAML alias bombs and path traversal in boot entries.
No image, root, KVM or libguestfs is needed to run them
(`cargo test --lib offline::`).
