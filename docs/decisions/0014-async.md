# 0014 Structured asynchronous operations

Phase 12 starts with direct await of user functions, and scheduled timer, channel and file futures on Tokio's current-thread runtime. Direct awaits keep the caller frame and shadow roots live until the nested computation completes. Runtime tasks own copied text and integers only. No Verum code, GC handle or borrowed pointer crosses into a Tokio job. A scope cancels outstanding children on return. Suspending arbitrary user functions as detached jobs would require a new root model. Keep that outside this first implementation.

Accepted 2026-12-28. ABI v1 enters and leaves a job scope per async frame. File workers only handle owned paths and buffers. The one-mutator invariant survives each await. An independent user coroutine would need its own root frame and liveness protocol. See the [scope and stress tests](../phases/phase-12.md).
