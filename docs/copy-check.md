# Check for copies

Depaper follows the contracts of paperless-ngx in an independent code base, and no text or code from there may enter this repository. [AGENTS.md](../AGENTS.md#independence-comes-first) has the rules. Before each release, somebody in the reader role compares the two.

The reader has the source of the reference and the tool for the comparison in a private folder. Nobody who writes code for Depaper opens it. The report names only places in Depaper and the reason, and never quotes the reference.

1. The reader compares the commit that will be released with the version of the reference that Depaper follows, and with older ones: the last version of each earlier series, paperless-ng and paperless. The check covers code, styles, pictures, texts, translations, documentation, example files and test data.
2. Names and texts that the contract needs are no copies, for example names of fields, settings and commands.
3. For a real match, an implementer writes the place again from open material, without having seen the source. Then the check starts again with the new commit.

Append one row for each check, also for one that found something. Use the UTC date, the tag with its `v`, the whole name of the checked commit, the version of the reference, and `No copies` or the number of copies. Keep the table at the end of this page. `cargo xtask release-check <tag>` reads the last row for its tag. After the checked commit, only this page, the results in [accessibility.md](accessibility.md#check-by-a-person) and the notes of the release may change.

The check cannot prove that no copy exists. It does not find a translation, a text with other words, or a port to another language with other names and values. It does not read the Git history, issues and pull requests. So the [rule for the two roles](../AGENTS.md#independence-comes-first) is what protects the project, and this check is a second look.

`v0.0.0` in the table stands for the time before the first release. The first check on 2027-01-01 compared with 3.6.3, 2.20.15, 2.0.0 and 1.17.4, with paperless-ng 1.5.0, with paperless 2.7.0, and with the wiki of paperless-ngx. It found no copied code, style or picture. Nine short places were too close to a text of the reference: test data, three messages and one sentence of the documentation. They were written again in [#1137](https://github.com/stokaro/depaper/pull/1137), and the second check found nothing.

## Results

| Date | Version | Commit | Compared with | Result |
| --- | --- | --- | --- | --- |
| 2027-01-01 | v0.0.0 | 2a24be8cca37cf6de91fe6a2a3812bfed867aada | 3.6.3 and older | 9 copies |
| 2027-01-01 | v0.0.0 | ee779b640b83104acce8a34f5833773795f004b7 | 3.6.3 and older | No copies |
| 2027-01-01 | v0.0.0 | 355b8287bc369367ffce419d3b298910fcc2bc3b | 3.6.3 and older | No copies |
