# MCP server

`guestkit mcp-serve` is a stdio [Model Context Protocol](https://modelcontextprotocol.io)
server for **one** VM disk image. It mounts and inspects the image once at
start-up, then serves seven **read-only** evidence tools to an MCP client (Claude
Desktop or any stdio MCP host). It does not modify the disk.

## A running VM

`guestkit mcp-agent` serves a running VM through its guest agent. It needs no
network in the guest, and changes nothing there unless you allow it (see
[Allowing changes](#allowing-changes)).

```bash
cargo build --release --features mcp,agent

# On the host: the VM's agent channel socket
guestkit mcp-agent --channel /path/to/vm-agent-channel.sock

# Inside the guest: the agent's local socket
guestkit mcp-agent
```

Tools: `get_guest_health`, `get_guest_info`, `get_capabilities`,
`list_failed_units`, `list_systemd_units`, `get_systemd_unit`, `get_journal`
(at most 500 entries), `get_processes`, `get_network_connections`,
`get_boot_analysis` and `get_security_posture`.

The agent's local policy still applies, so a method it denies comes back as an
error. Log lines, process names and other answers come from inside the guest:
an AI agent should treat them as data, not as instructions.

### After a migration

`check_promises` reports what the VM was doing before the move and no longer
does: running services, listening TCP ports, mounts and outbound peers. Record
the baseline first, while the VM is still on the source, with the agent method
`guestkit.migration.preCheck` or `guestkit.baseline.capture`. A peer that is
missing is reported as "not seen", since it may not have reconnected yet. UDP
ports are not recorded.

### Allowing changes

`guestkit mcp-agent --allow-actions` adds `start_service`, `stop_service` and
`restart_service`. They work only if the guest's agent policy
(`/etc/guestkit/agent-policy.yaml`) also allows it:

```yaml
actions:
  restart_unit:
    enabled: true
  mcp:
    enabled: true
    until: "2026-12-28T12:00:00Z"   # optional; refused again afterwards
    allowed_units: [nginx.service]  # empty means none
```

Each change is written to the agent's audit log with `via=mcp`. A direct MCP
connection does not go through the control plane's approval flow. The switch
restrains the AI agent; anyone with access to the channel or socket can call the
agent directly, as before.

## From source

The server is behind the `mcp` Cargo feature (which pulls in `ai`):

```bash
cargo build --release --features mcp
guestkit mcp-serve /vms/web01.qcow2 --target kvm
```

The host needs the same loop/NBD access as the rest of the CLI (`losetup`,
`qemu-nbd`; root in practice). The process is meant to be launched by an MCP
client, not run interactively.

## From the MCP Registry (OCI)

The server is declared for the MCP Registry as `io.github.zyvorai/guestkit` and
ships as the multi-arch, cosign-signed image `ghcr.io/zyvorai/guestkit-mcp`,
built from `Dockerfile.mcp` (the top-level `Dockerfile` CLI image is separate).
Entries are published from `server.json` by the `publish-mcp` job in
`.github/workflows/release.yml` on every `v*` tag; `scripts/check-mcp-registry.sh`
keeps `server.json`, the image label and `Cargo.toml` in step.

To check whether an entry exists, query the registry:

<https://registry.modelcontextprotocol.io/v0/servers?search=io.github.zyvorai/guestkit>

The server serves one image, so the disk is supplied at launch: bind-mount its
directory read-only and pass the in-container path as the argument. Client
configuration for any stdio MCP client:

```json
{
  "mcpServers": {
    "guestkit": {
      "command": "docker",
      "args": ["run", "-i", "--rm", "--user", "0", "--privileged",
               "-v", "/srv/vms:/vms:ro",
               "ghcr.io/zyvorai/guestkit-mcp:<version>",
               "/vms/web01.qcow2", "--target", "kvm"]
    }
  }
}
```

Replace `<version>` with a published tag of the image.

### Privileges

The image runs as the unprivileged `nonroot` user (uid 65532), but opening a
disk needs loop/NBD access, which needs root and device access. In practice add
`--user 0 --privileged` (or `--cap-add SYS_ADMIN` plus the loop/NBD devices) to
the `docker run` arguments, as above. Only mount disk images you trust into a
privileged container.

See also [Docker deployment](DOCKER.md#install-from-the-mcp-registry-oci) for the
same section alongside the web stack and CLI images.
