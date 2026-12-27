# GuestKit documentation

![GuestKit — offline VM intelligence and migration assurance](social/guestkit-share-card.png)

**Offline VM intelligence and migration assurance.** Score boot readiness before power-on, repair disks offline, and certify cutover with a Passport.

📖 Published at **[zyvorai.github.io/zyvor-guestkit](https://zyvorai.github.io/zyvor-guestkit/)** · source: [`docs/`](https://github.com/zyvorai/zyvor-guestkit/tree/main/docs)

## Product tour

The source-available web console in its offline demo mode (the JSON that ships in `deploy/ui`, not a live deployment). Walkthrough: [Using the dashboard](user/using-the-dashboard.md).

![Assurance — doctor score, decision and ranked findings](img/ui-00-doctor-demo.png)

![Summary — OS identity and inventory counts from inspect](img/ui-01-inspect-demo.png)

## Start Here

| Goal | Document |
|------|----------|
| Getting started | [getting-started.md](user-guides/getting-started.md) |
| Run from GHCR (Docker/Helm) | [guides/DOCKER.md](guides/DOCKER.md#published-images-ghcr) |
| MCP server (`guestkit mcp-serve`) | [guides/MCP.md](guides/MCP.md) |
| Web Image Vault (source-available UI) | [user/using-the-dashboard.md](user/using-the-dashboard.md) |
| CLI guide | [cli-guide.md](user-guides/cli-guide.md) |
| Migration assurance | [migration-assurance.md](features/migration-assurance.md) |
| **QEMU / VirtIO runtime** | [qemu-runtime.md](features/qemu-runtime.md) |
| **Dump virsh → GuestKit** | [virsh-to-guestkit.md](user-guides/virsh-to-guestkit.md) |
| **h2kvm integration** | [hyper2kvm-integration.md](features/hyper2kvm-integration.md) |
| Python bindings | [python-bindings.md](user-guides/python-bindings.md) |
| Roadmap | [roadmap.md](development/roadmap.md) |
| Full index | [INDEX.md](INDEX.md) |
| **User journeys & acceptance criteria** | [User Stories](USER_STORIES.md) |
| **Industry use cases & Zyvor stack** | [INDUSTRY_USE_CASES.md](INDUSTRY_USE_CASES.md) |

## User Stories

Persona-based journeys with acceptance criteria: **[USER_STORIES.md](USER_STORIES.md)**

| Persona | Focus |
|---------|-------|
| Alex (Migration Engineer) | Pre-flight VM inspection before cutover |
| Morgan (SRE) | Fleet drift analysis and forensic diff |
| Jordan (Platform Architect) | Boot probability scoring and fix plans |

## Ecosystem

| Product | Role |
|---------|------|
| [Transiva](https://github.com/zyvorai/zyvor-transiva) | Exports VMs out of the source hypervisor |
| [h2kvm](https://github.com/zyvorai/zyvor-h2kvm) | Converts and deploys to KVM |
| **GuestKit** | Offline VM assurance: boot score, repair, Cutover Passport |
| [Zorvia](https://github.com/zyvorai/zyvor-zorvia) | KubeVirt VM platform to operate the migrated VMs |
| [FluxVM](https://github.com/zyvorai/zyvor-fluxvm) | Runs and manages VMs |

More at [zyvor.dev](https://zyvor.dev). Use cases: [INDUSTRY_USE_CASES.md](INDUSTRY_USE_CASES.md).
