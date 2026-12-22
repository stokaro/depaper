# Client versions

What do existing clients do with the version that a server reports? This trial belongs to the [decision about the reported version](../../docs/decisions/reported-version.md).

`fake_server.py` answers like the start of the REST API and reports the version that it is given. `run.sh` connects four clients to it, once for each form of the version, and prints what they show. The clients are pinned and run in containers without access to the internet:

| Client | Version | License |
| --- | --- | --- |
| [pypaperless](https://pypi.org/project/pypaperless/), Python library | 6.0.4 | MIT |
| [paperless-ngx-mcp](https://www.npmjs.com/package/paperless-ngx-mcp), MCP server | 3.6.1 | ISC |
| [paperless-cli](https://crates.io/crates/paperless-cli), command line | 2.1.4 | MIT |
| [Home Assistant](https://www.home-assistant.io/integrations/paperless_ngx/), its integration | 2026.12 | Apache-2.0 |

```sh
DOCKER_CONTEXT=<context> ./run.sh
```

Nothing of a client is stored in this repository. The trial is not part of the product and does not run in CI.
