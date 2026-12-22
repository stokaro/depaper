---
name: depaper-review
description: "Review a coherent Depaper change or pull request for correctness, document safety, contract fidelity, independence from paperless-ngx and agreement with its task. Use when a change is ready or a review is requested; do not start a review for every small iteration."
---

# Review a coherent change

Fix the boundary first: the base and head commits, or the working tree with its untracked files. Read [AGENTS.md](../../../AGENTS.md), the task and the affected documents before the diff.

## Look for

1. **Independence.** The change is explained by its task and by open material. Stop at text, names or structure that nobody could derive from them, and ask where they come from. A reviewer in the implementer role does not open the source to compare. A reader may compare, and reports only the place and the kind of similarity, without quoting.
2. **Correctness.** Wrong results, lost updates, races, unhandled failures, unbounded work.
3. **Document safety**, by [its rules](../depaper-document-safety/SKILL.md), wherever files, permissions or untrusted input are involved.
4. **Contracts**, compared with the recorded observation and not with memory.
5. **Tests** that would fail without the change.
6. **Truth.** Documentation and interface do not claim what is not built.

Keep style preferences apart from defects.

## Write findings

Each finding names the place, the conditions, the consequence, the evidence and a severity that the consequence justifies. Mark a suspicion as a suspicion. Check a finding against the code, and reproduce it where that is practical, before you report it.

## Work with findings

Fix valid findings, and answer wrong ones with evidence. Review the correction, not the whole change again. A new full pass needs a new risk. If you coordinate the work, ask for one independent review of a substantial change, and give the reviewer the task, the diff and the check results without your conclusion. If nobody independent is available, call it a self-review.

A review is not permission to merge or publish.

[Source and adaptation notes](../../../docs/agent-skills.md#provenance)
