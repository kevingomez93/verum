# 0021 Stable release scope

Accepted 2026-12-28.

## Context

The v1.0.0 milestone requires a stable documented language and explicit
review of verification guarantees. The compiler has an executable test
suite and restricted formal models, with remaining implementation trust gaps.

## Decision

Freeze the documented language and CLI surface for the 1.x series. Changes
that break documented behavior require a major version. Keep the VProof
format experimental and the runtime ABI private. Publish the [assurance
review](../verification/RELEASE_ASSURANCE.md) with each release.

Version numbers do not establish compiler correctness. A verified program
has only the conditional source-level guarantees described in the specification
and trust inventory. Require the existing fail-closed verification gates and
all release checks before producing a stable package.

## Alternatives and consequences

Waiting for a fully verified compiler and runtime would support stronger
claims. Those proofs remain open. The stable surface is therefore limited
to the implemented, documented features and supported hosts. Experimental
certificates and internal interfaces may change.
