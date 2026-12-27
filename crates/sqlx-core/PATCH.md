# SQLx core 0.9.1

This is the source of the [sqlx-core 0.9.1 crates.io release](https://crates.io/crates/sqlx-core/0.9.1), at upstream commit `30f4eae0793ecaafbf6808623c84ff57e8001222`. SQLx is available under the MIT or Apache 2.0 license. Both license texts are included here.

Depaper patches the Rustls socket's write readiness for [issue #346](https://github.com/stokaro/depaper/issues/346). Remove this directory and the workspace patch when a release includes the fix.

Failures to load native certificates are logged without the details returned by the certificate loader.
