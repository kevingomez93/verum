#!/usr/bin/env python3
"""Run reproducible local benchmarks. Results are observations, never assertions of speed."""
import argparse
import concurrent.futures
import http.client
import json
import os
import pathlib
import platform
import select
import shutil
import subprocess
import tempfile
import time

ROOT = pathlib.Path(__file__).resolve().parents[1]
TARGET = ROOT / "target/phase18"
CLI = ROOT / "target/release/verum"


def command(args, **kwargs):
    return subprocess.run([str(x) for x in args], check=True, text=True,
                          capture_output=True, **kwargs).stdout.strip()


def measured(args, env=None):
    with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
        start = time.perf_counter_ns()
        p = subprocess.Popen([str(x) for x in args], stdout=out, stderr=err, env=env)
        _, status, usage = os.wait4(p.pid, 0)
        p.returncode = os.waitstatus_to_exitcode(status)
        elapsed = time.perf_counter_ns() - start
        out.seek(0)
        err.seek(0)
        stdout, stderr = out.read().decode(), err.read().decode()
        if p.returncode:
            raise RuntimeError(f"{args}: {stderr}")
        rss = usage.ru_maxrss if platform.system() == "Darwin" else usage.ru_maxrss * 1024
        return stdout.strip(), {"wall_ns": elapsed, "cpu_ns": int((usage.ru_utime + usage.ru_stime)*1e9),
                                "peak_rss_bytes": rss}


def version(args):
    try:
        p = subprocess.run(args, text=True, capture_output=True, check=True)
        return (p.stdout + p.stderr).splitlines()[0]
    except (OSError, subprocess.CalledProcessError, IndexError):
        return "unavailable"


def percentile(values, p):
    return sorted(values)[max(0, (len(values)*p + 99)//100 - 1)]


def http_bench(command_args, artifact, requests, concurrency):
    with tempfile.TemporaryFile() as log:
        start = time.perf_counter_ns()
        p = subprocess.Popen([str(x) for x in command_args], stdout=subprocess.PIPE, stderr=log)
        try:
            if not select.select([p.stdout], [], [], 20)[0]:
                raise RuntimeError("HTTP startup timeout")
            addr = p.stdout.readline().decode().strip()
            startup = time.perf_counter_ns() - start
            host, port = addr.rsplit(":", 1)
            if host != "127.0.0.1":
                raise RuntimeError(f"unexpected address {addr}")
            def request():
                before = time.perf_counter_ns()
                c = http.client.HTTPConnection(host, int(port), timeout=10)
                try:
                    c.request("GET", "/health")
                    r = c.getresponse()
                    body = r.read()
                    return time.perf_counter_ns()-before, r.status == 200 and json.loads(body)["ok"]
                except (OSError, ValueError, http.client.HTTPException):
                    return time.perf_counter_ns()-before, False
                finally:
                    c.close()
            begin = time.perf_counter_ns()
            with concurrent.futures.ThreadPoolExecutor(max_workers=concurrency) as pool:
                results = list(pool.map(lambda _: request(), range(requests)))
            duration = time.perf_counter_ns()-begin
            c = http.client.HTTPConnection(host, int(port), timeout=10)
            c.request("POST", "/shutdown")
            c.getresponse().read()
            c.close()
            _, status, usage = os.wait4(p.pid, 0)
            p.returncode = os.waitstatus_to_exitcode(status)
            if p.returncode: raise RuntimeError("HTTP server failed")
            lifetime = time.perf_counter_ns()-start
            lat = [n for n, _ in results]
            cpu_ns = int((usage.ru_utime+usage.ru_stime)*1e9)
            return {"requests":requests, "concurrency":concurrency, "requests_per_second":requests*1e9/duration,
                    "error_rate":sum(not ok for _, ok in results)/requests, "startup_ns":startup,
                    "p50_ns":percentile(lat,50), "p95_ns":percentile(lat,95), "p99_ns":percentile(lat,99),
                    "cpu_utilization_percent":cpu_ns/lifetime*100, "artifact_bytes":artifact.stat().st_size,
                    "peak_rss_bytes":usage.ru_maxrss if platform.system()=="Darwin" else usage.ru_maxrss*1024}
        finally:
            if p.returncode is None:
                p.kill()
                p.wait()
            p.stdout.close()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--rounds", type=int, default=3)
    ap.add_argument("--samples", type=int, default=3)
    ap.add_argument("--requests", type=int, default=200)
    ap.add_argument("--concurrency", type=int, default=8)
    ap.add_argument("--output", type=pathlib.Path, default=ROOT / "benchmarks/results/local.json")
    args = ap.parse_args()
    if not 1 <= args.rounds <= 1000 or min(args.samples,args.requests,args.concurrency) < 1:
        ap.error("positive counts required, rounds at most 1000")
    TARGET.mkdir(parents=True, exist_ok=True)
    build_env = dict(os.environ, CARGO_NET_OFFLINE="true", GOTOOLCHAIN="local", GOPROXY="off")
    subprocess.run(["cargo","build","--release","--locked","-p","verum-cli"], cwd=ROOT, env=build_env, check=True)
    stages = command(["cargo","run","--release","--locked","-q","-p","verum-cli","--example","phase18"],
                     cwd=ROOT, env=build_env)
    subprocess.run(["cargo","build","--release","--locked","-q","-p","verum-runtime","--example","gc_bench"], cwd=ROOT, env=build_env, check=True)
    # Re-run the binary directly so RSS excludes Cargo and compilation.
    gc, gc_usage = measured([ROOT/"target/release/examples/gc_bench"])
    src = ROOT / "benchmarks/runtime"
    command([CLI,"build","--release",src/"main.vrm","-o",TARGET/"verum-work"])
    command(["rustc","-O",src/"main.rs","-o",TARGET/"rust-work"])
    go_env = dict(build_env, CGO_ENABLED="0")
    if platform.system() == "Darwin" and platform.machine() == "arm64": go_env["GOARCH"] = "arm64"
    command(["go","build","-trimpath","-o",TARGET/"go-work",src/"main.go"], env=go_env)
    command(["javac","-d",TARGET,src/"Main.java"])
    command(["c++","-O3","-std=c++17",src/"main.cpp","-o",TARGET/"cpp-work"])
    env = dict(os.environ, BENCH_ROUNDS=str(args.rounds), BENCH_N="10000", BENCH_FIB="20", BENCH_SEED="8")
    programs = {"verum":[TARGET/"verum-work"],"rust":[TARGET/"rust-work"],"go":[TARGET/"go-work"],
                "java":["java","-cp",TARGET,"Main"],"cpp":[TARGET/"cpp-work"]}
    runtime = {}
    expected = str(50002017 * args.rounds)
    for name, cmd in programs.items():
        samples = []
        for _ in range(args.samples):
            out, usage = measured(cmd, env)
            if out != expected: raise RuntimeError(f"{name}: {out} != {expected}")
            samples.append(usage)
        runtime[name] = samples
    command([CLI,"build","--release",ROOT/"examples/http/main.vrm","-o",TARGET/"http"])
    command(["rustc","-O",src/"http.rs","-o",TARGET/"http-rust"])
    command(["go","build","-trimpath","-o",TARGET/"http-go",src/"http.go"], env=go_env)
    command(["javac","-d",TARGET,src/"HttpBench.java"])
    command(["c++","-O3","-std=c++17",src/"http.cpp","-o",TARGET/"http-cpp"])
    http_programs = {"verum":([TARGET/"http"],TARGET/"http"),
        "rust":([TARGET/"http-rust"],TARGET/"http-rust"),
        "go":([TARGET/"http-go"],TARGET/"http-go"),
        "java":(["java","-cp",TARGET,"HttpBench"],TARGET/"HttpBench.class"),
        "cpp":([TARGET/"http-cpp"],TARGET/"http-cpp")}
    http = {name:http_bench(cmd, artifact, args.requests, args.concurrency)
            for name,(cmd,artifact) in http_programs.items()}
    with tempfile.TemporaryDirectory() as td:
        app = pathlib.Path(td)/"packages"
        shutil.copytree(ROOT/"examples/packages", app, ignore=shutil.ignore_patterns("target"))
        incremental = []
        for _ in range(2):
            start = time.perf_counter_ns()
            result = command([CLI,"build"], cwd=app/"app")
            incremental.append({"wall_ns":time.perf_counter_ns()-start,"result":result.splitlines()[-1].split()[0]})
        if incremental[1]["result"] != "Cached": raise RuntimeError("expected cache hit")
        source = app/"app/main.vrm"
        source.write_text(source.read_text().replace("double(21)", "double(22)"))
        start = time.perf_counter_ns()
        result = command([CLI,"build"], cwd=app/"app")
        incremental.append({"wall_ns":time.perf_counter_ns()-start,"result":result.splitlines()[-1].split()[0]})
        if incremental[2]["result"] != "Built": raise RuntimeError("expected rebuild")
    gc_data = json.loads(gc)
    gc_data["allocations_per_second"] = gc_data["allocations"]*1e9/gc_data["elapsed_ns"]
    report = {"environment":{"platform":platform.platform(),"machine":platform.machine(),
              "cpu":version(["sysctl","-n","machdep.cpu.brand_string"]) if platform.system()=="Darwin" else platform.processor(),
              "rust":version(["rustc","--version"]),"go":version(["go","version"]),
              "java":version(["java","-version"]),"cpp":version(["c++","--version"]),
              "verum":version([str(CLI),"--version"]),"z3":version(["z3","-version"])},
              "configuration":{"rounds":args.rounds,"samples":args.samples,"n":10000,"fib":20,"seed":8,
              "flags":"Verum native O2, rustc -O, go build -trimpath CGO_ENABLED=0, javac default / JVM default, C++ -O3",
              "runtime_timing":"fresh process including startup, no JVM warmup"},
              "compiler":[json.loads(line) for line in stages.splitlines()],
              "incremental":incremental,"runtime":runtime,"gc":dict(gc_data, **gc_usage),"http":http}
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(report, indent=2)+"\n")
    print(args.output)


if __name__ == "__main__":
    main()
