---
name: depaper-verify
description: "Verify a Depaper change before you report it as done or prepare a pull request. Match each claim to a command result, a source revision and a platform. Use valid evidence again instead of repeating unchanged checks."
---

# Match claims to evidence

A command proves only what it runs. A build does not prove behavior, a unit test does not prove an API contract, and a started server does not prove the interface.

1. **List the claims** you are going to make, and what each of them needs.
2. **Record the state**: the revision, uncommitted changes, the platform and the versions of external programs that took part.
3. **Check during work** with the affected package or the named regression.
4. **Check the final state** with `cargo xtask check` before a pull request with code. Read the whole result and the exit status. For a change of the API, run `cargo xtask compare` too, and add the cases that pass now to the list with `--accept`. For documentation and skills, check the content, the links and `cargo xtask skills`.
5. **Exercise the real path** for a change that users or clients see: a request to the running server, a file through the import, a flow in the browser.
6. **Use CI results only for the exact head commit.** Pending, skipped, canceled and missing checks are not passed checks.

A result stays valid while its inputs are unchanged. A new message or an edited description does not invalidate it. A change to the code does, for the checks that it affects.

When you filter output, keep the full log and the exit status of the original command. A filter that succeeds does not make a failed command pass.

## Independence

State in the pull request that the author did not have access to the paperless-ngx source, and name the task and the open material that the change is based on. If you cannot state this, do not open the pull request. See [provenance](../depaper-provenance/SKILL.md).

## Report

Keep passed, failed, blocked and not run apart, with the commands and the revision. Name what you did not check. Do not report a publication, a merge or a green CI run that you did not see.

[Source and adaptation notes](../../../docs/agent-skills.md#provenance)
