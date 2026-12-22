---
name: depaper-rust
description: "Implement or review nontrivial Rust in Depaper: ownership, APIs, errors, async and blocking work, unsafe boundaries, or measured performance changes. Use for Rust design and refactoring; skip prose edits, simple renames and other languages."
---

# Apply Rust to the actual boundary

Read [AGENTS.md](../../../AGENTS.md), the changed code, its callers and its tests. Keep the pinned toolchain and the existing error and API conventions. State the invariant or the observed problem before you choose an abstraction.

1. **Ownership.** Borrow when ownership is not needed. Justify a clone or shared ownership by a lifetime, a background task or the API.
2. **Errors.** Return expected failures as typed errors with context. Keep apart what the user can fix, what an operator must fix and what is a bug. An internal error must not reach an API client as text.
3. **External values.** Validate counts, sizes, offsets and identifiers before you allocate, index or query. Use checked arithmetic. Do not panic on input.
4. **Async and blocking work.** OCR, PDF processing, hashing and large file access do not run on an async executor thread. Bound every queue and every set of parallel jobs. Decide what cancellation leaves behind. Do not hold a lock across an await without a reason.
5. **Abstraction.** Add a generic, a trait object or a type state for a real boundary or a real invalid state. One implementation rarely needs a trait. Count build time as a cost.
6. **Unsafe.** Avoid it. Where it is necessary, isolate it in a small module and document its preconditions.
7. **Performance.** Measure a representative release build first. Look at memory with large documents and at latency with a large archive, not only at throughput.
8. **Dependencies.** Check the license, the maintenance and the size of what a crate brings in. [Provenance](../depaper-provenance/SKILL.md) has the license rule.

Style rules from guides, such as a size limit for `Copy` types or a ban on `unwrap` in tests, are advice. Repository rules and measurements come first.

Add regression coverage for changed behavior, then follow [verification](../depaper-verify/SKILL.md). Compilation does not prove behavior.

[Source and adaptation notes](../../../docs/agent-skills.md#provenance)
