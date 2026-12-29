# Phase 19 · Reference applications

## Objectives and implementation

Five applications live under [examples](../../examples).

- [Calculator](../../examples/calculator/main.vrm) reads two operands and an
  operator from standard input. It rejects invalid and out-of-range inputs
  and division by zero.
- [Banking](../../examples/banking/main.vrm) verifies bounded debits and
  credits and a conservation lemma under explicit nonnegative balance and
  amount assumptions. The example proves 14 obligations and prints 65 55.
- [PostgreSQL REST API](../../examples/postgres_api/main.vrm) validates JSON,
  implements create, read, update and delete, and uses explicit transactions
  for writes. It logs structured events. SQL values use quoted psql variables.
- [Scheduler](../../examples/scheduler/main.vrm) starts two file jobs at a
  time, retries a failed primary against a replica, suppresses duplicate IDs
  and records attempt history. Workers are concurrent I/O jobs on the scoped
  executor. History and idempotency are local to the process.
- [Streaming service](../../examples/streaming/main.vrm) reads physical CSV
  lines, handles quoted fields, emits JSON records and aggregates accepted
  counts. It rejects malformed records.

[ADR 0020](../decisions/0020-reference-io.md) describes the input and database
operations. PostgreSQL access uses a local psql process per query. The API
binds to loopback and has no authentication. Never supply untrusted SQL.
The SQL adapter uses environment-based PostgreSQL connection settings.
The scheduler does not provide a durable queue or exactly-once execution.

## Reproduce

Install PostgreSQL server tools and psql on PATH. Run as a non-root user.

```sh
cargo build --workspace --locked
./scripts/check-reference-apps.py
./scripts/check-reference-apps.py --profile debug
./scripts/check-reference-apps.py --profile release
```

The check creates a temporary PostgreSQL cluster on a private Unix socket,
starts the API on loopback, exercises CRUD and stops the cluster. It checks
an injection-shaped name, invalid JSON values, missing records and a
transaction rollback. It also checks calculator errors, banking verification,
scheduler retries and duplicate suppression, and CSV transformations.

## Results

Interpreter, native O0 and native O2 checks passed. The bank printed
65 55. The scheduler reported one retry and one duplicate. Streaming accepted
three records, rejected one and produced a total of 22.

The applications exposed the absence of persistent database connections,
durable scheduling, general multiline CSV parsing and a native concurrent
user-function worker pool. These remain future work. External effects and
database correctness are outside the verifier's source-level claims.

## Next

The [release assurance review](../verification/RELEASE_ASSURANCE.md) defines
the stable scope and remaining trust gaps.

The final release gate passed all three profiles against PostgreSQL 14 on macOS ARM64. The full workspace passed 180 Rust tests in each Cargo profile, six language-server subprocess tests and two Node tests.
