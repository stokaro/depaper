//! The system kills a process when the memory of the computer is full. This test
//! has a file of its own, because it writes a program and starts it. If another
//! test starts a process at that moment, the program is still open there, and
//! Linux refuses to start it.

mod common;

use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

use depaper_file_names::Runner;

#[test]
fn a_killed_process_gets_one_more_try() {
    let folder = tempfile::tempdir().unwrap();
    // Adds a line for each start, and kills itself as often as the file says.
    let program = |kills: u32| -> PathBuf {
        let path = folder.path().join(format!("killed-{kills}"));
        let real = env!("CARGO_BIN_EXE_depaper-file-names");
        let script = format!(
            "#!/bin/sh\necho start >> \"$0.starts\"\n\
             if [ \"$(wc -l < \"$0.starts\")\" -le {kills} ]; then kill -9 $$; fi\n\
             exec '{real}' \"$@\"\n"
        );
        fs::write(&path, script).unwrap();
        fs::set_permissions(&path, Permissions::from_mode(0o755)).unwrap();
        path
    };
    let starts = |program: &PathBuf| {
        let starts = fs::read_to_string(program.with_extension("starts")).unwrap();
        starts.lines().count()
    };
    let document = common::document();
    let name = |program: &PathBuf| {
        let mut runner = Runner::new(program.clone());
        runner.name("{{ created_year }}", &document, false)
    };

    let usual = common::runner().name("{{ created_year }}", &document, false);
    let once = program(1);
    assert_eq!(name(&once).unwrap(), usual.unwrap());
    assert_eq!(starts(&once), 2);

    let always = program(1000);
    let error = name(&always).unwrap_err().to_string();
    assert!(error.contains("memory was probably full"), "{error}");
    assert_eq!(starts(&always), 2);
}
