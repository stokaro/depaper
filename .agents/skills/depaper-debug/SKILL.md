---
name: depaper-debug
description: "Find the cause of a Depaper failure: a failing or flaky test, a crash, wrong behavior, a stuck import, a slow query or a broken build. Use when the cause is not clear after a first look or a fix did not hold; skip obvious mistakes and failures that are already understood."
---

# Find the cause before the fix

1. **Capture.** Record the expected and the observed behavior, the exact reproduction, the input, the platform, the toolchain and the revision with its uncommitted changes. Read the whole diagnostic. Separate a product failure from a missing prerequisite.
2. **Reproduce.** Make the case as small as it can be. If you cannot reproduce it, say so, and keep observations apart from guesses.
3. **Locate.** Follow the wrong value or state back to the first place where it is wrong. Compare with a path that works. In a pipeline such as an import, check each step's stored result before you suspect the next step.
4. **Test one hypothesis.** Write down the cause you suspect and what would prove it wrong. Run the cheapest experiment that decides. Change one thing at a time, and remove temporary diagnostics afterward. Never print secrets or document text.
5. **Reassess after two failures.** Two wrong hypotheses mean that an assumption is wrong. Check the reproduction and the boundary again. Do not stack speculative patches.
6. **Fix the cause.** Add a regression that fails for the original reason, then correct the place that owns the behavior. Leave unrelated code alone. A retry, a longer timeout or a weaker assertion is not a fix unless the cause justifies it.
7. **Verify** the changed path as [verification](../depaper-verify/SKILL.md) describes.

If Depaper behaves differently from the reference, find out first whether that is a recorded difference. See [contracts](../depaper-contracts/SKILL.md). An implementer does not look for the answer in the paperless-ngx source.

Report the cause, the fix, the reproduction before and after, and what remains uncertain. Distinguish a diagnosis from reading code and a failure that you reproduced.

[Source and adaptation notes](../../../docs/agent-skills.md#provenance)
