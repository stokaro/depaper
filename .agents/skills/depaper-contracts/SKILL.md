---
name: depaper-contracts
description: "Observe paperless-ngx from outside and match its external contracts in Depaper: REST API paths, fields, status codes, pagination, file formats and configuration names. Use when implementing, testing or reviewing anything that an existing client, script or archive depends on."
---

# Match a contract from the outside

Follow [provenance](../depaper-provenance/SKILL.md). Everything here works without the source.

## Decide whether it is a contract

Ask what would break if Depaper did it differently. If an existing client, a user's script or an exported archive would, it is a contract, and Depaper matches it exactly. Otherwise it is Depaper's own design. The database schema, the internal structure and the wording of messages are not contracts.

## Collect evidence

1. Start with the published documentation and the API schema that a running instance serves.
2. Run a pinned release in an isolated container, with synthetic documents and throwaway accounts. Send the request, change one thing at a time, and look at the result from outside.
3. Check how public clients use the call, from their documentation and traffic. A client's source has its own license, so check it before you open it.
4. Remove the containers and volumes you created.

Record the result in `docs/reference/<area>.md`: the version, the request, the shape of the response, how it was observed, and what is still unknown. Write names, types and status codes. Do not store the reference's message texts or screenshots in this repository.

Keep three kinds of statement apart: documented, observed and assumed. An assumption is a question to answer, not a basis for code.

## Implement and test

- Match names, types, null handling, status codes, ordering, pagination, filters and date formats. A client depends on small things.
- Test through HTTP or the real file, against the recorded observation. A test that calls the handler directly does not prove a contract.
- Cover the failure cases that clients see: missing permission, unknown identifier, invalid field, empty result.
- Answer an unsupported call with an explicit error. Do not return an invented success.

## Record differences

Do not copy a defect only to be identical. Record each intentional difference in `docs/reference/differences.md` with a stable ID, the version, the observed behavior, Depaper's behavior, the reason and who is affected. A difference that can break a client needs the owner's decision first.

Report a contract as matched only with the version it was compared with and the check that shows it.
