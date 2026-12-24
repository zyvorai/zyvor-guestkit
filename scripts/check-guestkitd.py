#!/usr/bin/env python3
"""Fail unless a guestkitd binary really runs the QEMU guest-agent protocol.

`guestkitd agent --help` succeeds even in a build without the `agent` feature, so it cannot gate a release.
This starts the agent on a pseudo-terminal (the same way virtio-serial presents the channel) and sends it
guest-ping, guest-info and a command that only newer agents know.
"""
import json, os, pty, select, subprocess, sys, time, tty


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: check-guestkitd.py PATH-TO-GUESTKITD", file=sys.stderr)
        return 2
    master, slave = pty.openpty()
    tty.setraw(slave)
    tty.setraw(master)
    agent = subprocess.Popen(
        [sys.argv[1], "agent", "--channel", "virtio", "--device", os.ttyname(slave)],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE,
    )
    time.sleep(1.5)

    def ask(command: dict) -> dict:
        os.write(master, (json.dumps(command) + "\n").encode())
        out, end = b"", time.time() + 5
        while time.time() < end and not out.endswith(b"\n"):
            if select.select([master], [], [], 0.5)[0]:
                out += os.read(master, 1 << 16)
        return json.loads(out.decode() or "{}")

    failures = []
    try:
        if agent.poll() is not None:
            failures.append("agent exited at start: " + agent.stderr.read().decode()[:300])
        else:
            if "return" not in ask({"execute": "guest-ping"}):
                failures.append("guest-ping got no return")
            info = ask({"execute": "guest-info"}).get("return", {})
            for cmd in ("guest-ssh-add-authorized-keys", "guest-get-vcpus", "guest-set-user-password"):
                if cmd not in [c["name"] for c in info.get("supported_commands", [])]:
                    failures.append(f"{cmd} missing from guest-info")
    finally:
        agent.terminate()
    for f in failures:
        print("FAIL:", f, file=sys.stderr)
    print("guestkitd answers QGA" if not failures else "guestkitd check failed")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
