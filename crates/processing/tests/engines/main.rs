//! Tests with the real engines. They need the programs that
//! `tools/install-engine-packages.sh` installs, so `cargo test` leaves them out.
//! Run them with `cargo xtask check --engines`, and those for office files with
//! `cargo xtask check --office`.

mod access;
mod archive;
mod common;
mod corpus;
mod damage;
mod files;
mod fonts;
mod hostile;
mod limits;
#[cfg(feature = "office")]
mod office;
mod pictures;
mod properties;
mod scans;
mod text;
mod word;
