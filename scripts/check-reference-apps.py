#!/usr/bin/env python3
"""Run all reference applications, including CRUD against an isolated PostgreSQL."""
import http.client
import json
import os
import pathlib
import select
import shutil
import socket
import subprocess
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[1]
CLI = ROOT / "target/debug/verum"
BINARIES = {}


def program(app):
    return [BINARIES[app]] if app in BINARIES else [CLI, "run", ROOT / f"examples/{app}/main.vrm"]


def run(app, data="", env=None):
    p = subprocess.run(program(app), input=data,
                       text=True, capture_output=True, check=True, env=env)
    return p.stdout.strip()


def main():
    assert run("calculator", "6\n*\n7\n") == "42"
    assert run("calculator", "1\n/\n0\n") == "division by zero"
    assert run("calculator", "bad\n") == "invalid first operand"
    subprocess.run([CLI, "verify", ROOT/"examples/banking/main.vrm"], check=True)
    assert run("banking") == "65 55"
    scheduler = run("scheduler")
    assert "retry 2 1" in scheduler and "completed 2 2" in scheduler and "duplicate 2" in scheduler
    output = subprocess.run(program("streaming"),
        input=(ROOT/"examples/streaming/input.csv").read_text(), capture_output=True, text=True, check=True)
    records = [json.loads(line) for line in output.stdout.splitlines()]
    assert records[-1] == {"accepted":3,"rejected":1,"total":22}
    assert records[1]["name"] == "bob, jr"
    if not all(shutil.which(t) for t in ("initdb","pg_ctl","psql")):
        raise RuntimeError("PostgreSQL server tools and psql are required")
    with tempfile.TemporaryDirectory(prefix="vpg-", dir="/tmp") as tmp:
        base = pathlib.Path(tmp)
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            port = sock.getsockname()[1]
        env = dict(os.environ, PGHOST=tmp, PGPORT=str(port), PGUSER=os.environ.get("USER","postgres"),
                   PGDATABASE="postgres")
        data = base/"data"
        subprocess.run(["initdb","-D",data,"-A","trust","--no-locale","-E","UTF8"],
                       check=True, stdout=subprocess.DEVNULL, env=env)
        subprocess.run(["pg_ctl","-D",data,"-l",base/"postgres.log","-o",
                        f"-F -k {tmp} -h '' -p {port}","-w","start"], check=True,
                       stdout=subprocess.DEVNULL, env=env)
        try:
            with tempfile.TemporaryFile() as log:
                server = subprocess.Popen(program("postgres_api"),
                    stdout=subprocess.PIPE, stderr=log, env=env)
                try:
                    if not select.select([server.stdout], [], [], 20)[0]:
                        raise RuntimeError("API startup timeout")
                    address = server.stdout.readline().decode().strip()
                    if not address.startswith("127.0.0.1:"):
                        raise RuntimeError(f"API startup failed: {address}")
                    host, port = address.rsplit(":", 1)
                    def request(method, path, body=None):
                        c = http.client.HTTPConnection(host, int(port), timeout=15)
                        try:
                            c.request(method, path, json.dumps(body) if body is not None else None,
                                      {"Content-Type":"application/json"})
                            r = c.getresponse()
                            return r.status, json.loads(r.read())
                        finally:
                            c.close()
                    assert request("POST","/items",{"name":12})[0] == 422
                    name = "O'Reilly'); DROP TABLE verum_items; --"
                    status, item = request("POST","/items",{"name":name})
                    assert status == 201 and item["name"] == name, (status,item)
                    path = "/items/" + str(item["id"])
                    assert request("GET",path) == (200,item)
                    assert request("GET","/items")[1] == [item]
                    status, updated = request("PUT",path,{"name":"updated"})
                    assert status == 200 and updated["name"] == "updated"
                    assert request("DELETE",path)[0] == 200
                    assert request("GET",path)[0] == 404
                    assert request("POST","/shutdown")[0] == 200
                    assert server.wait(timeout=10) == 0
                finally:
                    if server.poll() is None:
                        server.kill()
                        server.wait()
                    server.stdout.close()
            # A failing transaction must roll back the preceding insert.
            source = base/"rollback.vrm"
            source.write_text('fn main() { pg_query("BEGIN; INSERT INTO verum_items(name) VALUES (\'rollback\'); SELECT 1/0; COMMIT;", "[]"); println(last_ok()); }')
            result = subprocess.run([CLI,"run",source], env=env, check=True, capture_output=True, text=True)
            assert result.stdout.strip() == "false"
            count = subprocess.check_output(["psql","-X","-qAt","-c","SELECT count(*) FROM verum_items"],
                                            env=env, text=True).strip()
            assert count == "0"
        finally:
            subprocess.run(["pg_ctl","-D",data,"-m","fast","-w","stop"], check=True,
                           stdout=subprocess.DEVNULL, env=env)
    print("Calculator, banking, scheduler, streaming, PostgreSQL CRUD and rollback passed.")


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser()
    parser.add_argument("--profile", choices=["interpreter", "debug", "release"], default="interpreter")
    args = parser.parse_args()
    os.chdir(ROOT)
    with tempfile.TemporaryDirectory(prefix="verum-apps-") as tmp:
        if args.profile != "interpreter":
            for app in ("calculator", "banking", "scheduler", "streaming", "postgres_api"):
                output = pathlib.Path(tmp)/app
                cmd = [CLI, "build"]
                if args.profile == "release": cmd.append("--release")
                subprocess.run(cmd + [ROOT/f"examples/{app}/main.vrm", "-o", output], check=True)
                BINARIES[app] = output
        main()
