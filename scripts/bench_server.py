"""Local-only SSH terminal benchmark. The fixture never executes client input."""
import asyncio
import json
import os
import re
import time
from pathlib import Path

import asyncssh

base = Path(os.environ["PX_BENCH"]).resolve()
base.mkdir(exist_ok=True, parents=True)
samples = base / "sessions.jsonl"
identity = base / "host-key"
if not identity.exists():
    asyncssh.generate_private_key("ssh-rsa", key_size=3072).write_private_key(identity)
host_key = asyncssh.read_private_key(identity)
print("127.0.0.1:22479", host_key.get_fingerprint(), flush=True)


class Server(asyncssh.SSHServer):
    def connection_made(self, conn):
        conn.set_extra_info(start=time.perf_counter())

    def password_auth_supported(self):
        return True

    def validate_password(self, user, password):
        return user == "pilot" and password == "loopback-test"


async def session(p):
    if p.command or not p.get_terminal_type():
        p.exit(1)
        return
    conn = p.channel.get_connection()
    if conn.get_extra_info("seen"):
        await asyncio.sleep(5)
        p.exit(0)
        return
    conn.set_extra_info(seen=True)
    connected = time.perf_counter()
    record = dict(handshake_ms=round((connected-p.get_extra_info("start"))*1000, 3),
                  terminal=p.get_terminal_type(), responses_ms=[], ping_ms=[])
    print("PTY", record, flush=True)
    p.stdout.write("PX Shell local benchmark\r\n")
    await asyncio.sleep(0.6)
    try:
        # Same SSH request on each transport. Either success or rejection is a reply.
        for i in range(21):
            started = time.perf_counter()
            response, _ = await asyncio.wait_for(
                conn._make_global_request(b"keepalive@openssh.com"), 2)
            if not response or conn.is_closed():
                print("Connection closed early", flush=True)
                return
            if i:
                record["ping_ms"].append(round((time.perf_counter()-started)*1000, 3))
            await asyncio.sleep(0.025)
        # DSR 6 requests the cursor position after processing the preceding text.
        for i in range(21):
            started = time.perf_counter()
            p.stdout.write(f"sample {i:02} " + "x"*50 + "\r\n\x1b[6n")
            async with asyncio.timeout(2):
                reply = ""
                while not re.search(r"\x1b\[\d+;\d+R", reply):
                    try:
                        chunk = await p.stdin.read(1024)
                    except asyncssh.TerminalSizeChanged:
                        continue
                    if not chunk or len(reply) > 8192:
                        return
                    reply += chunk
            elapsed = round((time.perf_counter()-started)*1000, 3)
            if i:
                record["responses_ms"].append(elapsed)
            await asyncio.sleep(0.025)
    except (TimeoutError, asyncssh.TerminalSizeChanged, asyncssh.BreakReceived):
        pass
    finally:
        with samples.open("a", encoding="utf-8") as output:
            output.write(json.dumps(record)+"\n")
        print("Responses", len(record["responses_ms"]), len(record["ping_ms"]), flush=True)
    p.stdout.write("Benchmark complete\r\n")
    await asyncio.sleep(0.2)
    p.exit(0)


async def main():
    async with await asyncssh.create_server(
        Server, "127.0.0.1", 22479, server_host_keys=[host_key],
        process_factory=session, line_editor=False
    ) as server:
        print("Ready", flush=True)
        await server.wait_closed()


if __name__ == "__main__":
    asyncio.run(main())
