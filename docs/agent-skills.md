# Agent skills

A skill is a short set of instructions that an agent loads when a task needs it. [AGENTS.md](../AGENTS.md) has the rules for every task and a table that says which skill applies.

## Layout

- `.agents/skills/<name>/SKILL.md` is the canonical text. Codex reads skills from there.
- `.claude/skills/<name>/SKILL.md` is a generated entry point for Claude Code. It points to the canonical text.

All names start with `depaper-`, so that they do not collide with personal skills.

The catalog has three groups:

| Group | Skills |
| --- | --- |
| Independence | `depaper-provenance`, `depaper-spec` |
| Domain | `depaper-contracts`, `depaper-document-safety`, `depaper-design-ux` |
| Process | `depaper-rust`, `depaper-tdd`, `depaper-debug`, `depaper-verify`, `depaper-review` |

`depaper-spec` is the only skill for the reader role. Every other skill can be used without access to the paperless-ngx source.

## Change a skill

1. Edit the canonical `SKILL.md`. The front matter has two lines: `name`, equal to the directory, and `description`, in double quotes on one line. The description says when to use the skill and when not to.
2. Keep the body short. Aim for 250 to 500 words; the check refuses more than 1,000. Move details to a reference file beside the skill.
3. Do not describe the current state of the product in a skill. The state changes, and copies of it drift apart. Link the document that owns it.
4. State a rule in one skill and link it from the others.
5. For a new skill, add a row to the table in `AGENTS.md`.
6. Run `cargo xtask skills-sync` and commit the generated files with the change.
7. Try a substantial change with a fresh agent on a realistic task. Do not tell it what you expect.

`cargo xtask skills` checks the names, the front matter, the length, the local links, the table in `AGENTS.md` and the generated entry points. It checks the form, not the quality of the instructions.

## Not included yet

- A skill for CI failures. There is only one small workflow, and `depaper-verify` has the rule for using CI results.
- The nine Rust reference chapters from Apollo that ArcForge and hiewbie carry. `depaper-rust` keeps the rules that matter here, without 100 KB of third-party text.
- Guidance for desktop and mobile applications, which are a later target. `depaper-design-ux` has the rules that keep the way open.

## Provenance

The structure follows [ArcForge](https://github.com/stokaro/arcforge) at commit `522544d` and [hiewbie](https://github.com/stokaro/hiewbie) at commit `222e6ae`. Both are Stokaro projects, and the parts used here are under MIT. From ArcForge come the canonical files with generated entry points, the checker in `xtask`, and the first version of the process skills. From hiewbie comes the practice of recording observations of a reference and each intentional difference from it.

Some process skills go back to third-party texts through those projects. They are shortened and rewritten for Depaper, and they are not releases of the original projects.

| Skill | Original source | License |
| --- | --- | --- |
| `depaper-debug` | [obra/superpowers](https://github.com/obra/superpowers) at `22f0b463e7a5e579904dd6211a520321035526f7`, `systematic-debugging` | [MIT, Jesse Vincent](../licenses/superpowers-MIT.txt) |
| `depaper-verify` | the same, `verification-before-completion` | the same |
| `depaper-tdd` | the same, `test-driven-development` | the same |
| `depaper-review` | the same, `requesting-code-review` | the same |
| `depaper-rust` | [apollographql/skills](https://github.com/apollographql/skills) at `8d0129fdc96a1b80d999a6682e48fc11e137dc09`, `rust-best-practices` | [MIT, Apollo Graph, Inc.](../licenses/apollo-MIT.txt) |

`depaper-provenance`, `depaper-spec`, `depaper-contracts`, `depaper-document-safety` and `depaper-design-ux` are written for Depaper. Nothing in the skills comes from paperless-ngx.
