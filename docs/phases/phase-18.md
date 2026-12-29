# Phase 18 · Performance engineering

## Objectives and design

Measure compiler stages, incremental builds, runtime workloads, garbage
collection and HTTP. Compare the same runtime checksum and HTTP health
response across Verum, Rust, Go, Java and C++.

The [benchmark runner](../../scripts/bench-phase18.py) builds local sources,
checks the runtime checksum for every sample and records raw observations.
The [macOS ARM64 results](../../benchmarks/results/macos-arm64.json) include
hardware, tool versions, flags, workload parameters and individual samples.

## Reproduce

From a non-root macOS or Unix shell with the compiler toolchain, Z3, Go,
Rust, a JDK and C++ installed

```sh
./scripts/bench-phase18.py --rounds 3 --samples 3 --requests 200 --concurrency 8 --output target/phase18-results.json
```

The compiler example times lexing, parsing, type checking, Z3 verification
and LLVM O2 object emission in process. Source construction is excluded.
The recorded byte count permits throughput calculation. Package builds measure
a cold build, an unchanged cache hit and a changed-source rebuild. The cache
saves linking and still runs frontend checking, verification and code generation.
There is no incremental parser or type checker.

Runtime samples start fresh processes and include startup. The workload
combines recursive Fibonacci, integer summation, an eight-element bubble
sort, concatenation and JSON scalar processing. Each implementation must
produce the same checksum. Java and C++ handle the fixed ASCII JSON string
and integer directly, so these are not general JSON library comparisons.
The Go tool may itself run under translation on Apple Silicon. Its output is
built for ARM64 with CGO disabled. JVM warmup is not separated.

The GC example allocates 100 objects per batch with ten rooted survivors.
It times explicit collections and records nearest-rank pause percentiles,
peak live cell bytes, process peak RSS and the ratio of survivors to objects
present before collection. Allocation throughput includes collection time.
The heap byte count excludes allocator and root metadata.

HTTP requests use fresh loopback connections, a fixed health response and
serial application handling. The Rust and C++ servers use minimal HTTP
handling, Go and Java use their standard HTTP servers, and Verum uses Hyper.
Client scheduling and transport overhead affect the observations. CPU is
process CPU divided by lifetime wall time, so it includes startup and shutdown.
RSS is the OS process high-water mark. Java artifact size is the class file
and excludes the JVM. Other artifact sizes are executable sizes.

## Results and limits

The runner checks outputs and HTTP responses. Raw timings are committed
as observations from one host. Cold execution, OS security checks, runtime
warmup, background load and sample size affect results. No performance
superiority claim follows from these measurements.

Phase 19 uses the existing language and runtime boundaries to build reference
applications. Larger sustained workloads and a true incremental frontend
remain future work.

## Recorded run

Apple M2 Pro, macOS ARM64, Verum 1.0.0. Three fresh-process runtime samples and 200 HTTP requests at concurrency eight per implementation. Values below are observations from the committed run.

| Implementation | Runtime median ms | HTTP requests/s | HTTP p99 ms |
| --- | ---: | ---: | ---: |
| verum | 3.84 | 4551 | 5.29 |
| rust | 4.31 | 5386 | 5.16 |
| go | 3.44 | 5391 | 2.65 |
| java | 42.75 | 1877 | 38.09 |
| cpp | 3.74 | 5390 | 3.70 |

The GC workload recorded 100000 allocations and 1000 collections. Its p50, p95 and p99 pauses were 2583, 2667 and 2750 ns, with a maximum of 58125 ns. The peak live cell count occupied 3520 bytes. The observed survival ratio was 0.091.

The package build sequence recorded cold, cached and changed-source builds. All five runtime checksums and HTTP responses matched. Raw data includes startup, CPU, RSS and artifact sizes.
