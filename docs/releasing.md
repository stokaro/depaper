# Publish a release

This page is for maintainers. One tag starts a release, and one approval publishes it. CI builds every file from the tag. Nothing comes from a private computer.

**No release is published yet.** The first one needs the steps under [Before the first release](#before-the-first-release).

## Version numbers

Depaper uses [semantic versioning](https://semver.org). The version is in `Cargo.toml`, and the tag is the same with a `v` before it. While the first number is zero, a new second number can break something, and the notes say what.

| Name of the image | What it leads to |
| --- | --- |
| `0.3.1` | this version. It never changes. |
| `0.3` | the newest `0.3.x`, so only repairs |
| `1` | the newest `1.x`. There is no name `0`, because each `0.x` may break something. |
| `latest` | the newest stable release |
| `edge` | the newest state of `main` that passed CI. It can break, and there may be no way back to an older version. |
| `0.3.1-amd64`, `0.3.1-arm64` | the two parts of `0.3.1`, for the registry |

A repair for an older series does not move `latest`. Make it on a branch with the name of the series, for example `release/0.3`, which begins at the last tag of the series. CI runs there as on `main`. A version such as `0.4.0-rc.1` gets only its full name.

## Prepare a release

1. Start the workflow **Comparison with the reference** on `main` by hand and wait for a green run. It also tests an update from the previous release with SQLite, PostgreSQL and MariaDB.
2. Look for news about the parts that [no scanner knows](image.md#update-a-component), above all PDFium.
3. In a pull request, set the new version in `Cargo.toml`, write [the notes](#write-the-notes), and add a link to them in the [list of releases](releases/README.md). Merge it.
4. Start the workflow **Release** by hand on this commit. This is a [rehearsal](#try-the-workflow), and its images stay for 30 days.
5. Let somebody in the reader role [check this commit for copies](copy-check.md), and let a person go through the interface [with a screen reader](accessibility.md#check-by-a-person), with an image of the rehearsal.
6. Record both results in the tables of these two pages, in one pull request that changes nothing else. Merge it, and wait until CI has passed for it on `main`.
7. Run `cargo xtask release-check v0.3.1` on `main`. It names everything that is still missing.

Both checks are about one commit. If another file changes after it, the release check fails, and steps 4 to 6 start again.

## Publish it

```sh
git fetch origin
git tag -a v0.3.1 -m "Depaper v0.3.1" origin/main
git push origin v0.3.1
```

The workflow **Release** then does this:

1. It repeats the release check, asks whether CI has passed for this commit, and looks for known weaknesses in the Rust packages.
2. It builds the image for both platforms without a cache. It stops for a [serious known weakness](#known-weaknesses) in any part of the image.
3. It runs the tests of the image and of the Linux package, and the update from the previous release.
4. It collects the files in the artifact `release`.
5. It waits. Look at the run and at these files, then approve the job **publish**.
6. It looks again for weaknesses that became known in the meantime. Then it sends the image, signs it and the checksums, checks both signatures, publishes the files with the notes, and moves `latest` and the names of the series.

If the last job fails, use **Re-run failed jobs**. Until the release is public, the job repeats every step. Afterward it only gives the image its other names. Do not use **Re-run all jobs** after the image was sent: a second build has other bytes, and the job refuses to replace a version. Then the repair needs a new number.

Releases run one after the other. A second tag waits until the first run has ended, also while that run waits for its approval. GitHub keeps only one waiting run, so do not push three tags at once.

The workflow **Site of the guide** waits for an approval of its own. Approve it after the release is public. If it came too early, it fails, and **Re-run failed jobs** repeats it. It leaves the site alone if a newer version is public, and for a version such as `0.4.0-rc.1`.

The release has these files:

| File | Contents |
| --- | --- |
| `depaper-linux-amd64.zip`, `depaper-linux-arm64.zip` | [installations without containers](linux.md) |
| `depaper-amd64.spdx.json`, `depaper-arm64.spdx.json` | all software in the image with versions, licenses and sources, for programs |
| `software-amd64.txt`, `software-arm64.txt` | the same for people, with the license of each file |
| `depaper-guide.zip` | this guide, to read offline |
| `SHA256SUMS`, `SHA256SUMS.sigstore.json` | the checksums of the other files, and their signature |

The license texts are in the image and in the Linux packages. No part is under a license that asks for a copy of its source. For the parts under the MPL-2.0, `versions.txt` and `ptah/modules.txt` say where the source is.

## Write the notes

The notes are in `docs/releases/<tag>.md`. They are for people who run a server, so leave out what they cannot notice. The file begins like this, and no part may be empty:

```markdown
# Depaper v0.3.1

## What changed

## What to do

## Known problems
```

- **What changed** begins with what can break. If the release follows a newer version of paperless-ngx, name it.
- **What to do** has the steps of an update. If a normal update is enough, say so.
- **Known problems** has what an administrator should know before the update, and "None." if there is nothing.

Use whole addresses for links, because GitHub shows the text on another page. The release check refuses a part that is empty, has only a comment, or still has the word TODO, TBD or FIXME.

## Known weaknesses

`tools/known-weaknesses.sh` compares the list of software in the image with public databases. A weakness with the severity "high" or "critical" stops a release. A finding without a severity stands in the list and stops nothing, so read the list. A job does the same each week for the newest image of `main` and for the newest release. To look at an image yourself:

```sh
image/sbom.sh "$context" depaper:test target/depaper.spdx.json
tools/known-weaknesses.sh target/depaper.spdx.json
```

Usually a new version of the part is the answer. If there is none, and nobody can use the weakness in Depaper, add it to [`image/accepted-weaknesses.yaml`](../image/accepted-weaknesses.yaml) with the reason. An entry counts for one version of one part.

Before it looks at the image, the script looks at seven old parts with serious weaknesses. If it does not find one of them, it fails, because then it would miss others too. [Update a component](image.md#update-a-component) names the parts that the databases do not know.

## Try the workflow

Start the workflow **Release** by hand on any branch. It builds and tests everything and keeps the files for 30 days, and it ends before the last job. So nothing gets out, and nobody has to record a check.

To try the last job too, use a tag. A tag such as `v0.3.1-test.1` runs the whole workflow without a check by a person. The version in `Cargo.toml` must be `0.3.1-test.1`. After the approval, the image `0.3.1-test.1` is public, but no other name moves, and the release stays a draft that only maintainers see. Remove the image, the draft and the tag afterward.

`image/test/publish.sh <context>` tests the script that sends the image, with a registry on your computer.

## Before the first release

These steps change settings of the repository on GitHub, and only the owner decides about them.

1. Add the environment `release` with at least one required reviewer, and allow only tags that match `v*`. Without a reviewer the workflow stops at its first job.
2. Add a ruleset for tags that match `v*`, so that only maintainers can create them, and nobody can move or delete one. This matters as much as the first step: GitHub takes the workflow from the tagged commit, so a tag on a commit with another workflow would not ask for an approval.
3. After the first run, make the package `depaper` public. GitHub creates it as a private one.

4. For the guide as a site, turn on GitHub Pages with the source "GitHub Actions". Then set the variable `PUBLISH_SITE` of the repository to `true`. The environment `release` must have its reviewer before that.

`edge` is off. To publish each new state of `main`, set the variable `PUBLISH_EDGE` of the repository to `true`. This is the approval for all later commits: after it, each commit of `main` that passes CI becomes `edge`, and nobody is asked again.
