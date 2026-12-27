# File processors during migration

For [#204](https://github.com/stokaro/depaper/issues/204) we choose option 1 for phase 1. Keep the built-in processors. An installed Python parser depends on the original application's internal modules. Starting Python would neither provide these modules nor isolate the parser from the archive.

The container warns when it finds startup scripts. They still run for other setup tasks. Depaper never imports Python packages as parsers. See [migration](../migration.md#custom-file-processors) for existing documents.

If installations need more formats later, consider an administrator-configured external program with a versioned protocol, a private work folder, a copy of the input and resource limits. A separate service could share that protocol. Neither is available today.
