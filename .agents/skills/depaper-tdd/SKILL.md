---
name: depaper-tdd
description: "Develop or repair Depaper behavior through focused regression tests when an API contract, a preservation guarantee, a permission rule or other observable behavior changes. Use for features, fixes and behavior-sensitive refactoring; do not require it for prose, formatting or changes without executable behavior."
---

# Develop behavior with focused tests

Choose one observable behavior, and describe the defect that would make its test fail.

1. **Specify.** Give the test a name that states the behavior, and use the smallest input. Derive the expected result from the task or a recorded observation, not from the code you are about to write.
2. **See it fail.** Run the test against the missing or faulty behavior and read the failure. A compile error, a missing tool or a broken fixture does not show the defect. If the implementation already exists, keep it, and compare with a known baseline in another worktree when that helps. If you did not see a failing run, say so.
3. **Implement.** Make the smallest complete change at the boundary that owns the behavior. Run the test again and read the result.
4. **Refactor.** Improve the structure only as far as the change needs.
5. **Widen.** Add the edge cases that the task names, then follow [verification](../depaper-verify/SKILL.md).

## Choose the level

- An API contract is tested through HTTP, a command through its process, an import through a real file in a temporary directory.
- A permission rule is tested with a user who has access and one who does not.
- A query is tested against the real database engine. A string comparison of SQL proves little.
- Mock only what cannot run in a test, such as a remote mail server, and know what the mock hides.

Wait for a condition, never for a fixed time. Tests must run in parallel and in any order, and leave nothing behind. Fixtures are synthetic or freely redistributable, and never come from paperless-ngx.

[Source and adaptation notes](../../../docs/agent-skills.md#provenance)
