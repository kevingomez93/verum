# 0017 Replayable integer certificates

Certify a closed straight-line MIR fragment first. Store a derivation of machine arithmetic and intended output alongside source text. Reject unsupported operations. Reconstruct the fragment from checked source, validate every step in a small SMT-independent kernel and compare the adjacent executable byte for byte to a fresh private link. This avoids trusting a producer-supplied digest or a solver verdict. It requires a reproducible local toolchain. The certificate concerns MIR execution and binds a binary without proving LLVM, the linker or hardware.

Initial same-source builds on Darwin differed because linker debug records included process-specific staging paths. Suppress those records using the Darwin linker -S option. Keep the default executable permission and atomic publication rules. Do not mask differences during verification.

Accepted 2026-12-28. The [Phase 15 report](../phases/phase-15.md) records replay, tampering and erasure tests. Reproducibility is restricted to identical host toolchains.
