---
name: depaper-spec
description: "Study the paperless-ngx source in the reader role and write implementation tasks for Depaper in your own words. Use only in a separate context that will never write Depaper code. Implementers must not load this skill to look at the source."
---

# Write a task from the source

Read [provenance](../depaper-provenance/SKILL.md) first. After this work your context belongs to the reader role for good.

1. **Fix the version.** Study one released version, and record its tag and commit in the task. Keep the checkout outside this repository.
2. **Look from outside first.** If the documentation or a running instance answers the question, use that and cite it. Read the source only for what cannot be observed: conditions, limits, order of effects, failure cases.
3. **Understand, then close the file.** Write from your understanding, not next to the open source. Describe what a user or a client sees, and why it matters to them.
4. **Fill in the task**, with these headings:
   - *Result*: what works when the task is done.
   - *Behavior*: rules, conditions and failure cases, in plain sentences.
   - *Contract*: exact names, types, formats and status codes that other programs depend on.
   - *Acceptance checks*: input and expected result, checkable from outside.
   - *Evidence*: links to open material, and "confirmed in the source of version X" for the rest.
   - *Open questions*: what you could not establish.
5. **Check for leaks**, then publish.

## What a task must not contain

- Code, configuration or templates from the source, or pseudocode that follows its structure.
- Internal names: modules, classes, functions, variables, database tables.
- Messages, help texts, comments and documentation sentences, quoted or reworded.
- Paths or links to source files. They invite the implementer to open them.
- Design advice taken from the source. Say what must hold, and leave the how to the implementer.

An internal constant belongs in a task only when its effect is visible from outside. State the effect.

## Leak check

Read the task as an implementer would. Then search the checkout for its distinctive names and for any run of five or more words that looks borrowed. Remove each match that is not a contract name, a common phrase or a cited public fact. Record that the check was done.

Answer an implementer's question in the issue, under the same rules. A report to a coordinating agent follows them too, because that agent may start implementers from its own context.

Create or change issues only within the authorization you have.
