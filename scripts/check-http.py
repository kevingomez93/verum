#!/usr/bin/env python3
"""Exercise the loopback HTTP example in the interpreter and both native profiles."""
import concurrent.futures
import http.client
import json
import os
from pathlib import Path
import select
import socket
import subprocess
import sys
import tempfile

os.chdir(Path(__file__).resolve().parents[1])
cli = "./target/debug/verum"
src = "examples/http/main.vrm"


def memory(pid):
    rss = subprocess.check_output(["ps", "-o", "rss=", "-p", str(pid)], text=True)
    print(f"RSS {rss.strip()} KiB")
    if sys.platform == "darwin" and os.getenv("VERUM_MEASURE_HEAP"):
        report = subprocess.check_output(["heap", str(pid)], text=True, stderr=subprocess.STDOUT)
        print("\n".join(line for line in report.splitlines() if "nodes malloced" in line))


def exercise(command, measure):
    print(command, flush=True)
    with tempfile.TemporaryFile() as log:
        p = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=log)
        try:
            assert select.select([p.stdout], [], [], 15)[0], "startup timeout"
            addr = p.stdout.readline().decode().strip()
            assert addr.startswith("127.0.0.1:"), addr
            port = int(addr.split(":")[1])

            def request(verb, path, expected, data=None):
                conn = http.client.HTTPConnection("127.0.0.1", port, timeout=8)
                try:
                    conn.request(verb, path, data, {"x-client": "test", "Content-Type": "application/json"})
                    r = conn.getresponse()
                    payload = r.read()
                    assert r.status == expected, (r.status, expected, payload)
                    if expected != 413:
                        assert r.getheader("x-service") == "verum"
                    assert r.getheader("content-type") == "application/json"
                    return json.loads(payload)
                finally:
                    conn.close()

            health = subprocess.check_output(["curl", "-fsS", "--noproxy", "*", "--max-time", "8",
                                              "http://" + addr + "/health"])
            assert json.loads(health) == {"ok": True}
            assert request("GET", "/users/7?view=full", 200) == {"id": "7", "client": "test", "view": "full"}
            for verb, path, status in [("POST", "/users", 201), ("PUT", "/users/7", 200), ("PATCH", "/users/7", 200)]:
                for age in [0, 120]:
                    assert request(verb, path, status, json.dumps({"age": age})) == {"age": age}
            for age in [-1, 121, 1.5, True, "1", None]:
                request("POST", "/users", 422, json.dumps({"age": age}))
            for raw in ["{", "{}", "[]"]:
                request("POST", "/users", 400, raw)
            request("POST", "/users", 413, "x" * 65537)
            request("DELETE", "/users/7", 200)
            request("GET", "/none", 404)
            if measure:
                memory(p.pid)
                with socket.create_connection(("127.0.0.1", port), timeout=8) as sock:
                    sock.sendall(b"GET /health HTTP/1.1\r\nHost: ")
                    assert sock.recv(1) == b""

            def client(i):
                assert request("GET", f"/users/{i}", 200)["id"] == str(i)

            with concurrent.futures.ThreadPoolExecutor(16) as pool:
                list(pool.map(client, range(128)))
            if measure:
                memory(p.pid)
            assert request("POST", "/shutdown", 200) == {"stopping": True}
            assert p.wait(timeout=8) == 0
            log.seek(0)
            events = [json.loads(line) for line in log]
            assert events[-1]["path"] == "/shutdown"
            assert {200, 201, 400, 404, 413, 422} <= {e["status"] for e in events}
            print(len(events), "logged responses, 128 concurrent workload requests, shutdown OK")
        finally:
            if p.poll() is None:
                p.kill()
                p.wait()


if __name__ == "__main__":
    exercise([cli, "run", src], False)
    for mode in ["debug", "release"]:
        dest = "target/http-" + mode
        flags = ["--release"] if mode == "release" else []
        subprocess.run([cli, "build", *flags, src, "-o", dest], check=True)
        exercise([dest], mode == "release")
