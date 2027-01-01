//! Writes a migration for each database system from a changed schema file.

use std::collections::BTreeSet;
use std::fs;
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::Result;

/// Ptah writes MariaDB statements that work once. A migration of Depaper must
/// also work when a part of it took effect before a crash.
const REPEATABLE: [(&str, &str); 9] = [
    ("CREATE TABLE `", "CREATE TABLE IF NOT EXISTS `"),
    ("CREATE INDEX `", "CREATE INDEX IF NOT EXISTS `"),
    (
        "CREATE UNIQUE INDEX `",
        "CREATE UNIQUE INDEX IF NOT EXISTS `",
    ),
    ("DROP TABLE `", "DROP TABLE IF EXISTS `"),
    ("DROP INDEX `", "DROP INDEX IF EXISTS `"),
    ("ADD COLUMN `", "ADD COLUMN IF NOT EXISTS `"),
    ("DROP COLUMN `", "DROP COLUMN IF EXISTS `"),
    ("DROP FOREIGN KEY `", "DROP FOREIGN KEY IF EXISTS `"),
    ("` FOREIGN KEY (", "` FOREIGN KEY IF NOT EXISTS ("),
];

/// `layout` holds schema.yaml and one directory for each system.
pub fn write(root: &Path, name: &str, layout: &Path) -> Result<()> {
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    {
        return Err("a migration name has only lowercase letters, digits and underscores".into());
    }
    // Without this check a missing server leaves the systems with different
    // migrations.
    for server in [crate::postgres_server(), crate::mariadb_server()] {
        TcpStream::connect(&server).map_err(|error| {
            format!("no database server at {server}: {error}; start dev/compose.yaml")
        })?;
    }
    let ptah = crate::install_ptah(root)?;
    let work = root.join("target/migration");
    if work.exists() {
        fs::remove_dir_all(&work)?;
    }
    fs::create_dir_all(&work)?;

    // Ptah empties these databases. The servers in dev/compose.yaml have them
    // for this purpose.
    let systems = [
        (
            "sqlite",
            format!("sqlite:file:{}", work.join("replay.sqlite3").display()),
        ),
        (
            "postgres",
            format!(
                "postgres://postgres:depaper@{}/depaper_replay",
                crate::postgres_server()
            ),
        ),
        (
            "mariadb",
            format!(
                "mariadb://root:depaper@{}/depaper_replay",
                crate::mariadb_server()
            ),
        ),
    ];
    let mut version = 1;
    let mut written = false;
    for (system, _) in &systems {
        for file in sql_files(&layout.join(system))? {
            let digits: String = file_name(&file)
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            version = version.max(digits.parse::<u64>()? + 1);
        }
    }
    for (system, url) in &systems {
        let directory = layout.join(system);
        // Ptah compares the types of a rendered schema correctly. With the
        // YAML file it ignores the types that are set for one system only.
        let schema = work.join(format!("{system}.sql"));
        let rendered = Command::new(&ptah)
            .args(["schema", "render", "--dialect", system, "--schema-file"])
            .arg(layout.join("schema.yaml"))
            .stderr(Stdio::inherit())
            .output()?;
        if !rendered.status.success() {
            return Err(format!("Ptah cannot read the schema for {system}").into());
        }
        fs::write(&schema, rendered.stdout)?;

        let before = sql_files(&directory)?;
        run(Command::new(&ptah)
            .args([
                "migrations",
                "generate",
                "--replay",
                "--name",
                name,
                "--schema-file",
            ])
            .arg(&schema)
            .arg("--migrations-dir")
            .arg(&directory)
            .env("PTAH_DEV_URL", url))?;
        for file in sql_files(&directory)?.difference(&before) {
            let direction = if file_name(file).ends_with(".up.sql") {
                "up"
            } else {
                "down"
            };
            let sql = finish(&fs::read_to_string(file)?, system);
            fs::write(
                directory.join(format!("{version:010}_{name}.{direction}.sql")),
                sql,
            )?;
            fs::remove_file(file)?;
            written = true;
        }
        run(Command::new(&ptah)
            .args(["migrations", "hash", "--migrations-dir"])
            .arg(&directory))?;
    }
    println!(
        "{}",
        if written {
            "Read the new files, then run `cargo xtask check --databases`."
        } else {
            "The migrations already lead to this schema."
        }
    );
    Ok(())
}

/// Removes the head with the date and the time limits, and the schema name.
/// Large archives need more time than the default limits give, and Depaper's
/// tables are in the default schema of the connection.
fn finish(sql: &str, system: &str) -> String {
    let mut lines = sql
        .lines()
        .skip_while(|line| line.is_empty() || line.starts_with("--"));
    let mut sql = lines.by_ref().collect::<Vec<_>>().join("\n") + "\n";
    if system == "postgres" {
        sql = sql.replace("\"public\".", "");
    }
    if system == "mariadb" {
        for (once, repeatable) in REPEATABLE {
            sql = sql.replace(once, repeatable);
        }
        // A later statement of the same migration can remove the table.
        sql = sql
            .split_inclusive('\n')
            .map(|line| match line.strip_prefix("ALTER TABLE `") {
                Some(rest) if rest.contains("` DROP ") => format!("ALTER TABLE IF EXISTS `{rest}"),
                _ => line.to_owned(),
            })
            .collect();
    }
    sql
}

fn run(command: &mut Command) -> Result<()> {
    let status = command.status()?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("Ptah failed: {status}").into())
    }
}

fn sql_files(directory: &Path) -> Result<BTreeSet<PathBuf>> {
    fs::create_dir_all(directory)?;
    let files = fs::read_dir(directory)?
        .map(|entry| Ok(entry?.path()))
        .collect::<Result<Vec<_>>>()?;
    Ok(files
        .into_iter()
        .filter(|file| file_name(file).ends_with(".sql"))
        .collect())
}

fn file_name(file: &Path) -> &str {
    file.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::finish;

    #[test]
    fn statements_for_mariadb_can_run_twice() {
        let sql = "-- head\n\n\
                   ALTER TABLE `a` DROP FOREIGN KEY `fk`;\n\
                   ALTER TABLE `b` DROP COLUMN `c`;\n\
                   ALTER TABLE `b` ADD COLUMN `d` BIGINT;\n\
                   DROP TABLE `a`;\n";
        let expected = "ALTER TABLE IF EXISTS `a` DROP FOREIGN KEY IF EXISTS `fk`;\n\
                        ALTER TABLE IF EXISTS `b` DROP COLUMN IF EXISTS `c`;\n\
                        ALTER TABLE `b` ADD COLUMN IF NOT EXISTS `d` BIGINT;\n\
                        DROP TABLE IF EXISTS `a`;\n";
        assert_eq!(finish(sql, "mariadb"), expected);
    }
}
