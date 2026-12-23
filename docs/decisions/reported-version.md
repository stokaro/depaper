# The version number and the releases that Depaper reports

Issue: [#30](https://github.com/stokaro/depaper/issues/30). Date: 2026-12-22.

Approval: the owner asked on 2026-12-22 to resolve the P0 backlog, and the record follows the recommendation of the issue.

## Decision

Depaper reports the version of the reference whose contract it follows, now `3.6.3`. This is option A of the issue. Its own version stands next to it under a new name.

| Place | Reported version | Own version |
| --- | --- | --- |
| Header of answers to requests with a valid credential | `X-Version: 3.6.3` | `X-Depaper-Version: 0.1.0` |
| `GET /api/ui_settings/`, in `settings` | `version` | `depaper_version` |
| `GET /api/status/` | `pngx_version` | `depaper_version` |
| `GET /api/release_notes/` | `version` | `depaper_version` |

The number `0.1.0` stands for the version of the running Depaper, without a leading `v`. `X-Depaper-Version` follows the rule of `X-Version`: an answer to a request without a valid credential does not have it. A value that a client stores under `depaper_version` in its preferences does not change the answer, the same as for `version`.

The name `pngx_version` stays, because it is a field name of the contract. `X-Api-Version` is not part of this decision.

The web interface will show the name and the version of Depaper, and will say which version of the contract it follows. This is planned with [#221](https://github.com/stokaro/depaper/issues/221).

### Releases

The update check looks at the releases of Depaper on the release page of its repository, and compares them with Depaper's own version. The reported version plays no part in it.

- `version` in `GET /api/remote_version/` is the name of the newest release of Depaper, for example `v0.2.0`. `update_available` is true if it is newer than the own version.
- `releases` in `GET /api/release_notes/` are releases of Depaper. The parameters `until` and `since` are versions of Depaper, and `until` is the own version if it is missing.
- As long as Depaper has no release, the answers are the same as without a connection to the release page: `0.0.0`, no update, no notes.

### When the reported number changes

It changes only in a pull request that moves Depaper to the contract of a newer reference. That pull request shows with the contract tests (#17) that the contract of the new version is met, and the release notes of Depaper name the new number. A release of Depaper alone never changes it, and there is no setting for it.

## Test with existing clients

[trials/client-versions](../../trials/client-versions/README.md) connects four clients to a small server that reports each form of the version. The newest release in the answer was `v0.2.0`. Run on 2026-12-22 in containers on arm64.

| Client | A: `3.6.3` | B: `0.1.0` | C: `3.6.3+depaper.0.1.0` |
| --- | --- | --- | --- |
| pypaperless 6.0.4 | connects | connects | connects |
| paperless-ngx-mcp 3.6.1 | connects | connects | connects |
| paperless-cli 2.1.4 | connects, shows `3.6.3` | connects, shows `0.1.0` | connects, shows the whole text |
| Home Assistant 2026.12.3 | connects, 13 sensors | connects, 13 sensors | connects, 13 sensors |
| Update notice in Home Assistant | never | works | never |

**None of the four clients refused a form or left out a function.** The issue expected that clients refuse a server with a low number. The test does not confirm this, so the measured reason for option A is weaker than the issue assumed. Home Assistant names version 2.19 as the oldest that it supports in its documentation, but its setup does not check the number.

**Phone apps were not tested.** No phone and no emulator was available. The issue names phone apps as the main reason for A, so this question stays open.

## Reasons

- A is the only form that is safe for a client that does check the number, and there is no evidence yet that no such client exists.
- C has no advantage in the test. It can break a client that expects three numbers, and the update notice does not work either.
- The way back is open. Changing from A to B later is a small change. In the other direction, a client that checks the number would first fail for real users.

## Known limits

- **Home Assistant does not announce updates of Depaper.** It compares the reported version with the newest release by itself. `3.6.3` is higher than `0.2.0`, so it shows no update. A release name such as `v3.6.3+depaper.0.2.0` was tested and does not help. The web interface of Depaper is not affected.
- A client shows its user the number `3.6.3`, some with the name Paperless-ngx. A wrong error report can reach the authors of the reference. The own version in the header and in the status makes the difference visible to those who look, and later the one in the interface too (#221).

## What would change this decision

A test of the known phone apps with `0.1.0`. If they connect and offer the same functions as with `3.6.3`, nothing speaks for A any more. Depaper then changes to option B, and the update notice of Home Assistant works. If one of them refuses `0.1.0` or hides a function, A is confirmed.
