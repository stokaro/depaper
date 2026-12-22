---
name: depaper-provenance
description: "Keep Depaper independent of paperless-ngx: find out which role you have, what you may open and what may enter the repository. Use before any work that looks at paperless-ngx, implements behavior modeled on it, adds a dependency, or reviews such a change."
---

# Keep Depaper independent

paperless-ngx is GPL-3.0 and Depaper is MIT. Depaper must never become a derivative work. When speed or fidelity conflicts with this skill, this skill wins.

## Find out your role

- **Reader**: the paperless-ngx source is or was in your context, in any form. That includes a fork of a reader, a resumed session, a summary, a memory note or a report that carries source.
- **Implementer**: it never was.

A reader writes tasks and never writes Depaper code. The role lasts as long as the context does. If you are not sure, you are a reader. Nobody has both roles, and an implementer does not become a reader halfway through a change.

## What each role may open

| Material | Implementer | Reader |
| --- | --- | --- |
| Published documentation and API reference | yes | yes |
| A running instance seen from outside: screens, API traffic, exported files, command output | yes | yes |
| Screenshots, issue descriptions, design documents | yes | yes |
| Repository files, commit and pull request diffs, code quoted in issues | no | yes |
| Files inside the container image, bundled scripts, page markup and stylesheets in developer tools | no | yes |

Documentation is open wherever you meet it, a mirror or a search summary included. Read it on the documentation site all the same: in the repository, the source is one click away.

Open to read does not mean free to copy. The text of the documentation and the interface belongs to its authors too.

## What may enter the repository

1. Ideas, behavior, workflows and the general look and feel, described and built by us.
2. Exact contract names and formats that another program depends on. See [contracts](../depaper-contracts/SKILL.md).
3. Nothing else. A port to Rust, a paraphrased text, a redrawn icon and a translated message are copies.

Do not reproduce the source from memory either. If you know how paperless-ngx does something internally, drop that knowledge and design from the contract and the task.

## Working rules

- Keep a checkout of paperless-ngx outside this repository, and out of any search index or memory store that implementers use.
- Run the reference as a container and look at it from outside. Do not open a shell in it as an implementer.
- Do not search code hosting sites for paperless-ngx code as an implementer. Search the published documentation.
- A dependency linked into Depaper needs a license that allows MIT distribution. Ask the owner before adding a copyleft library, or a copyleft program that Depaper would ship or start.

## If closed material reaches an implementer

Stop writing. Say what was seen and which files you had changed since. Another agent, without that context, takes over from the task. Do not try to fix the code yourself.
