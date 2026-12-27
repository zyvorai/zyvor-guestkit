# Promise check: does the VM still do its job after a migration?

A VM can boot cleanly on the new platform and still have lost a service, a port
or a data mount. The promise check records what the running VM does before the
move and reports afterwards what no longer holds.

## What is recorded

| Promise | Meaning | If missing afterwards |
|---|---|---|
| Service | a running service | broken (source hypervisor tools: expected gone) |
| Port | a listening TCP port, outside the ephemeral range | broken |
| Mount | a disk or network filesystem mountpoint | broken |
| Peer | an `address:port` the VM had an open connection to | not seen (it may not have reconnected) |

Device names are not compared, since they change across hypervisors. A section
that could not be read is reported as `unchecked`, never as broken. UDP ports
are not recorded.

## Use it

From the host, over the VM's agent channel socket:

```bash
# Before the move, while the VM is still on the source
guestkit agent-call --socket "$SOCK" --method guestkit.baseline.capture

# After first boot on the destination
guestkit agent-call --socket "$SOCK" --method guestkit.migration.validate
```

The baseline is stored inside the guest, under `/var/lib/guestkit/migration/`,
so it moves with the disk. `guestkit.migration.preCheck` captures one too.

The validation result carries a `promises` object with `kept`, `broken`,
`not_kept` (broken first) and `unchecked`. An AI agent gets the same answer from
the `check_promises` tool of [`guestkit mcp-agent`](../guides/MCP.md#a-running-vm).

The promise check is not part of the Cutover Passport yet.
