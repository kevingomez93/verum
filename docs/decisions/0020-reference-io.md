# 0020 Reference application I/O

Accepted 2026-12-28.

## Context

The reference applications need physical input lines, CSV fields and PostgreSQL
transactions. The language has scalar strings and a two-string runtime ABI.

## Decision

Add stdin_line, csv_field and pg_query as standard runtime operations.
The PostgreSQL operation runs the local psql executable without a shell.
The caller supplies a trusted SQL script and a JSON array of at most four
string parameters. Use psql's quoted literal syntax for values. The example
wraps writes in transactions and validates JSON before issuing them.

CSV parsing handles quotes, doubled quotes and commas within a physical line.
End of input and invalid records use the existing last_ok and last_error
convention. No database or input operation is proof of an external property.

## Alternatives and consequences

A persistent libpq connection would improve throughput and provide a richer
transaction interface. It would introduce a native dependency and connection
lifetime management. The process adapter keeps deployment explicit and
works with the existing runtime ABI. It is intended for local reference use.
It trusts psql, PostgreSQL, the environment and the SQL script. Parameters
can be visible in the process argument list. Never interpolate untrusted
values into SQL or allow untrusted psql commands.

The [Phase 19 checks](../phases/phase-19.md) exercise a real isolated server,
including an injection-shaped value and a rolled-back transaction.
