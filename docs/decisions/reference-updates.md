# When to change the reference

For [#60](https://github.com/stokaro/depaper/issues/60) we choose option A. Keep paperless-ngx v3.6.3 (2026-12-21, commit `53e5bf00b0c128b4b97abf112851c0448d22293c`) throughout phase 1. This gives tasks and tests one target while the basic features are under construction. Neither a release nor a calendar date moves it automatically. The [version clients see](reported-version.md) has its own rules.

The owner chooses a candidate after phase 1. For each move:

1. A [reader](../../AGENTS.md#independence-comes-first) compares the releases and records the differences as issues with observable examples. Only a reader may inspect the original source. Implementers use those issues and public contracts.
2. Run the same contract cases against both images. Record the new answers and explain differences. Update the [comparison image](../../comparison/compose.yaml) (currently `ghcr.io/paperless-ngx/paperless-ngx:3.6.3`), this record and the [README](../../README.md#compatibility) together when the owner accepts the move.
3. Before merging, rehearse a fresh installation and an upgrade. Follow [the database checks](reference-versions.md#how-the-list-grows) to update the accepted databases, fixtures and migration guide. A change to the API target alone cannot make an unfamiliar database safe to adopt.

A reader watches the [public security advisories](https://github.com/paperless-ngx/paperless-ngx/security/advisories) even during the freeze. Review every notice on publication. If the behavior could affect Depaper, notify the maintainers privately and open a private task immediately. Implementers check and fix Depaper independently, without waiting for the next reference version.
