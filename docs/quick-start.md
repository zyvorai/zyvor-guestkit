# Quick start

> Part of the [GuestKit README](https://github.com/zyvorai/zyvor-guestkit/blob/main/README.md). Back to the [documentation map](documentation-map.md).

> If v1.3.5 is not on the [releases page](https://github.com/zyvorai/zyvor-guestkit/releases) yet, use the newest release listed there (v1.3.4) and replace the version in the commands.

```bash
# v1.3.5 GitHub Release (tar.gz only, no RPM/COPR) — crates.io `guestkit` is still 0.3.2
curl -fsSL -O https://github.com/zyvorai/zyvor-guestkit/releases/download/v1.3.5/guestkit-1.3.5-linux-amd64.tar.gz
tar xzf guestkit-1.3.5-linux-amd64.tar.gz && cd guestkit-1.3.5-linux-amd64
./install.sh                    # host deps (qemu-utils, nbd); run ./guestkit in place or add it to PATH
export PATH="$PWD:$PATH"

guestkit doctor vm.qcow2 --target proxmox --explain
guestkit migrate-plan vm.vmdk --target kvm --export plan.yaml
guestkit passport emit vm.qcow2 --target kvm -o passport.json
guestctl tui vm.qcow2           # Assurance · preview · export
guestkit-qemu plan vm.qcow2 --json   # assurance → QEMU definition (build from source: not in the tarball)

# Shrink an oversized-but-mostly-empty disk to its real footprint before import
guestkit shrink disk.qcow2 --dry-run                     # report only
guestkit shrink disk.qcow2 --min-ratio 3 --headroom-pct 20
```

**CI gate** — same score, no CLI install step:

```yaml
- uses: zyvorai/zyvor-guestkit@v1
  with:
    disk: vm.qcow2
    target: kvm
    fail-below: '80'
```

Targets: `kvm` · `proxmox` · `qemu` · `kubevirt` · `aws` · `azure` · `gcp` · `hyperv`

Host needs: Linux with `qemu-img`, `losetup` and `qemu-nbd` (Debian/Ubuntu `qemu-utils`), plus the `loop` and `nbd` kernel modules. Attaching and mounting a disk needs root (run as root, or GuestKit uses `sudo`). On Ubuntu 26.04 device nodes are created on demand and are `root:disk 0660`; see [device-node permissions](prerequisites-and-build.md#device-node-permissions-ubuntu-2604-and-other-recent-kernels).

## Python (v1.1.0+)

Same assurance engine as the CLI — on **[PyPI](https://pypi.org/project/zyvor-guestkit/)** and used by **h2kvm** offline fixer:

On Debian and Ubuntu use a virtual environment; opening a disk needs root (`sudo gk/bin/python your_script.py`).

```bash
sudo apt-get install -y python3-venv qemu-utils
python3 -m venv gk && gk/bin/pip install zyvor-guestkit
```

```python
import guestkit

guestkit.run_doctor("vm.qcow2", target="kvm", explain=True)
guestkit.run_migrate_repair("vm.qcow2", target="kvm", apply=False)  # dry-run
guestkit.run_migrate_repair("vm.qcow2", target="kvm", apply=True)   # apply fixes
# Optional inject_json= (hostname, network, users, first-boot). CLI has no inject flag.
```

See [python-bindings.md](user-guides/python-bindings.md) and [examples/python/assurance_doctor.py](https://github.com/zyvorai/zyvor-guestkit/blob/main/examples/python/assurance_doctor.py).

| You want… | Go here |
|-----------|---------|
| First hour | [Getting started](user-guides/getting-started.md) |
| Python assurance APIs | [python-bindings.md](user-guides/python-bindings.md) |
| **Assured QEMU launch** | [qemu-runtime.md](features/qemu-runtime.md) |
| **h2kvm pipeline** | [hyper2kvm-integration.md](features/hyper2kvm-integration.md) |
| Remote SSH deploy | [DEPLOY-REMOTE.md](guides/DEPLOY-REMOTE.md) |
| Cheat sheet | [Quick reference](user-guides/quick-reference.md) |
| Full feature map | [User feature guide](guestkit-user-feature-guide.md) |
