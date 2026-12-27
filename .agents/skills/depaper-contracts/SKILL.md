---
name: depaper-contracts
description: "Observe paperless-ngx from outside and match its external contracts in Depaper: REST API paths, fields, status codes, pagination, file formats and configuration names. Use when implementing, testing or reviewing anything that an existing client, script or archive depends on."
---

# Match a contract from the outside

Follow [provenance](../depaper-provenance/SKILL.md). Everything here works without the source.

## Decide whether it is a contract

Ask what would break if Depaper did it differently. If an existing client, a user's script or the import of a paperless-ngx export would, it is a contract, and Depaper matches it exactly. Otherwise it is Depaper's own design. The database schema, the internal structure and the wording of messages are not contracts.

## Collect evidence

1. Start with the published documentation and the API schema that a running instance serves.
2. Ask the pinned release with the comparison suite. [docs/comparison.md](../../../docs/comparison.md) explains how to write a case and record the answer. The suite starts the container with synthetic documents and throwaway accounts, and it removes error traces, which contain lines of source code. When you ask the container in another way, do not look at its logs, at the field `traceback` of a task, at the field `error` of a record in `/api/processed_mail/`, or at the body of an answer with status 500.
3. Check how public clients use the call, from their documentation and traffic. A client's source has its own license, so check it before you open it.
4. Remove the containers and volumes you created.

The recorded case is the result: it has the version, the request and the answer. Read it before you commit it. It must not contain texts of the reference beyond names, types and short values. What a case cannot show, and what is still unknown, goes into the issue. Do not store screenshots of the reference in this repository.

Keep three kinds of statement apart: documented, observed and assumed. An assumption is a question to answer, not a basis for code.

## Implement and test

- Match names, types, null handling, status codes, ordering, pagination, filters and date formats. A client depends on small things.
- Test through HTTP or the real file, against the recorded answers: `cargo xtask compare`. A test that calls the handler directly does not prove a contract.
- Cover the failure cases that clients see: missing permission, unknown identifier, invalid field, empty result.
- Answer an unsupported call with an explicit error. Do not return an invented success.

## Record differences

Do not copy a defect only to be identical. Record each intentional difference in `comparison/differences.yaml` with the case, the field, both values, the issue with the decision, and the reason. The report and the migration guide use this list. A difference that can break a client needs the owner's decision first.

Report a contract as matched only with the version it was compared with and the check that shows it.
