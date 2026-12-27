# Working on Depaper

Depaper is a self-hosted document archive in Rust. It follows the external contracts of paperless-ngx in an independent code base under the MIT License. The project is at its start: the server imports, returns, changes and finds documents, but most pages of the web interface are only planned. [README.md](README.md) has the goal and the scope.

These rules apply to people and to coding agents.

## Independence comes first

paperless-ngx is GPL-3.0. Depaper must not become a derivative work, so no code, text or markup from it enters this repository, and a port or a paraphrase counts as a copy.

**Nobody both reads the paperless-ngx source and writes Depaper code.** There are two roles:

| Role | Opens the source | Writes tasks | Writes Depaper code |
| --- | --- | --- | --- |
| Reader | yes | yes | never |
| Implementer | never | yes, from open material | yes |

An agent whose context holds the source in any form is a reader, and stays one. That includes a fork, a resumed session and a summary. Start an implementer with a fresh context and give it the task.

Everyone may use the published documentation, a running instance seen from outside, screenshots, issue descriptions and design documents.

The source is closed to implementers in every form: repository files, diffs, code quoted in issues, files inside the container image, and the markup, styles and scripts that a browser shows in its developer tools. An implementer who sees it by accident stops and hands the task over.

Load [depaper-provenance](.agents/skills/depaper-provenance/SKILL.md) before any work that involves paperless-ngx.

## Where work happens

Work in a linked git worktree on a task-named branch, started from `origin/main`:

```sh
git fetch origin
git worktree add .claude/worktrees/<task> -b <branch> origin/main
```

`.codex/worktrees/<task>` is the equivalent location for Codex. Look at `git status --short` before you edit. Never remove another agent's worktree or overwrite its changes.

## Boundaries

- The first target is the server with its web interface. Desktop and mobile applications are a later target. Do not build for them yet, and do not make a choice that blocks them.
- The web interface, and later every other application, is a client of one HTTP API. Rules, permissions and validation live on the server. [docs/api-resources.md](docs/api-resources.md) shows how to add a path that keeps the common rules.
- The web interface is TypeScript with React in `web/`. [web/README.md](web/README.md) has its rules, [docs/accessibility.md](docs/accessibility.md) those for keyboards and screen readers, and the [decision record](docs/decisions/web-stack.md) has the reasons.
- A stored original is never changed and never lost. [depaper-document-safety](.agents/skills/depaper-document-safety/SKILL.md) has the rules.
- Keep planned, partial and built apart, in documentation, in the API and in the interface.
- `docs/decisions/` has the decisions about the [architecture](docs/decisions/server-architecture.md), the [database](docs/decisions/database.md), the [takeover of an existing database](docs/decisions/takeover.md), the [versions that it accepts](docs/decisions/reference-versions.md), the [reported version](docs/decisions/reported-version.md), the [form of passwords](docs/decisions/passwords.md), the [stored secrets](docs/decisions/stored-secrets.md), the [exports](docs/decisions/exports.md), the [templates for file names](docs/decisions/file-names.md), the [engines for OCR and PDF files](docs/decisions/document-engines.md), the [office files](docs/decisions/office-files.md) and the [translations](docs/decisions/translations.md). Follow them. Another choice needs a changed record and the owner's approval.
- Database migrations use [Ptah](https://github.com/stokaro/ptah), and no other migration tool. [docs/database-changes.md](docs/database-changes.md) has the steps.
- Everything that reads or writes archives uses [ArcForge](https://github.com/stokaro/arcforge), through its crate `arcforge-sdk`, and no other archive library. The [record about office files](docs/decisions/office-files.md) has the only exception.
- Pictures are read with [Uturis](https://github.com/stokaro/uturis), through its crate `uturis-picture`. Code that reads or draws a document for a viewer, and that another program could use too, belongs there and not here: ArcForge uses the same crates. The rules about paperless-ngx hold there as they do here. What Depaper does with a picture stays here, see the [record about the engines](docs/decisions/document-engines.md#picture-files).
- Tests use the invented documents of [`crates/test-documents`](crates/test-documents/README.md). No real document enters this repository.
- Implement the smallest complete change. Do not add speculative frameworks or unrelated cleanup.

## Load only the skills that apply

| Task | Skill |
| --- | --- |
| Anything that looks at paperless-ngx, or adds a dependency | [depaper-provenance](.agents/skills/depaper-provenance/SKILL.md) |
| Study the source and write tasks, in the reader role only | [depaper-spec](.agents/skills/depaper-spec/SKILL.md) |
| REST API, file formats and names that other programs depend on | [depaper-contracts](.agents/skills/depaper-contracts/SKILL.md) |
| Import, storage, file processing, deletion, permissions, share links | [depaper-document-safety](.agents/skills/depaper-document-safety/SKILL.md) |
| Interface appearance, interaction and accessibility | [depaper-design-ux](.agents/skills/depaper-design-ux/SKILL.md) |
| Nontrivial Rust design or review | [depaper-rust](.agents/skills/depaper-rust/SKILL.md) |
| A change of observable behavior | [depaper-tdd](.agents/skills/depaper-tdd/SKILL.md) |
| A failure with an unclear cause | [depaper-debug](.agents/skills/depaper-debug/SKILL.md) |
| Claims about a finished change, and pull requests with code | [depaper-verify](.agents/skills/depaper-verify/SKILL.md) |
| Review of a coherent change | [depaper-review](.agents/skills/depaper-review/SKILL.md) |

Do not preload the catalog. Edit the canonical files under `.agents/skills`, then run `cargo xtask skills-sync`. [docs/agent-skills.md](docs/agent-skills.md) explains the maintenance and records where the texts come from.

## Checks and pull requests

`cargo xtask check` runs formatting, the skill checks, Clippy and the tests. Run it before a pull request that changes code or skills. `cargo xtask check --databases` adds the tests for PostgreSQL and MariaDB, and needs the servers of `dev/compose.yaml`. CI runs all of them, and checks the licenses of dependencies with `deny.toml`. Report failed and skipped checks as they are.

Use the [pull request template](.github/pull_request_template.md) and keep its headings. Begin with the problem in plain words. Read the complete diff before you publish, and update the description when the scope changes. The template asks where the change comes from. Answer that truthfully, or do not open the pull request.

### Before and after diagram

Each pull request has a small Mermaid diagram under `Expected outcome` that shows the same scenario before and after the change. For internal or documentation changes, show the contributor's workflow.

## Writing

Use plain American English in code, comments, documentation, issues and pull requests. Write short sentences with concrete nouns, for readers whose first language is not English. Say what is true now, and mark plans as plans.
