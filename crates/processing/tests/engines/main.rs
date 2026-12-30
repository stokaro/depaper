//! Tests with the real engines. They need the programs that
//! `tools/install-engine-packages.sh` installs, so `cargo test` leaves them out.
//! Run them with `cargo xtask check --engines`.

mod access;
mod archive;
mod barcodes;
mod common;
mod corpus;
mod damage;
mod embedded;
mod files;
mod fonts;
mod hostile;
mod limits;
mod mail;
mod office;
mod page_edits;
mod pages;
mod pictures;
mod properties;
mod scans;
mod slides;
mod table_photos;
mod tables;
mod text;
#[path = "../../../child/tests/common/threads.rs"]
#[cfg(target_os = "linux")]
mod threads;
mod tiff_files;
mod word;
mod zones;
