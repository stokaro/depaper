# Check for copies

Depaper follows the contracts of paperless-ngx in an independent code base, and no text or code from there may enter this repository. [AGENTS.md](../AGENTS.md#independence-comes-first) has the rules. Before each release, somebody in the reader role compares the two.

The reader has the source of the reference and the tool for the comparison in a private folder. Nobody who writes code for Depaper opens it. The report names only places in Depaper and the reason, and never quotes the reference.

1. The reader compares the commit that will be released with the version of the reference that Depaper follows.
2. Names and texts that the contract needs are no copies, for example names of fields, settings and commands.
3. For a real match, an implementer writes the place again from open material, without having seen the source. Then the check starts again with the new commit.

Append one row for each check, also for one that found something. Use the UTC date, the tag with its `v`, the whole name of the checked commit, the version of the reference, and `No copies` or the number of copies. Keep the table at the end of this page. `cargo xtask release-check <tag>` reads the last row for its tag. After the checked commit, only this page, the results in [accessibility.md](accessibility.md#check-by-a-person) and the notes of the release may change.

## Results

| Date | Version | Commit | Compared with | Result |
| --- | --- | --- | --- | --- |
