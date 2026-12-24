//! Finds the parts of an own script that may not work in this image. Its `bash`
//! and its tools are not those of Debian, see docs/image.md. This looks at single
//! lines and does not understand the script, so it finds only what is easy to see.

/// What is different, and whether a line has it. The text goes to the log, and
/// nothing of the line does, because a script can have a password in it.
type Form = (&'static str, fn(&str) -> bool);

const FORMS: [Form; 5] = [
    (
        "`exec` with `>( )` never ends in this bash, and then the server does not start",
        |line| {
            line.split_once("exec ")
                .is_some_and(|(_, rest)| rest.contains(">("))
        },
    ),
    (
        "this bash leaves EPOCHSECONDS, EPOCHREALTIME, SRANDOM, GROUPS, HOSTTYPE, MACHTYPE and \
         some names with BASH empty",
        |line| {
            line.split('$').skip(1).any(|rest| {
                let name = rest.strip_prefix('{').unwrap_or(rest);
                let end = name.find(|c: char| !c.is_ascii_alphanumeric() && c != '_');
                EMPTY.contains(&&name[..end.unwrap_or(name.len())])
            })
        },
    ),
    (r"`sed` does not know \U, \L, \u and \b here", |line| {
        has_word(line, &["sed"])
            && [r"\U", r"\L", r"\u", r"\b"]
                .iter()
                .any(|c| line.contains(c))
    }),
    ("`apt-get` and `apt` install nothing here", |line| {
        has_word(without_message(line), &["apt-get", "apt"])
    }),
    (
        "`pip` is not here, and on Debian it needs the package python3-pip",
        |line| has_word(without_message(line), &["pip", "pip3"]),
    ),
];

const EMPTY: [&str; 9] = [
    "BASH",
    "BASH_COMMAND",
    "BASH_SUBSHELL",
    "EPOCHREALTIME",
    "EPOCHSECONDS",
    "GROUPS",
    "HOSTTYPE",
    "MACHTYPE",
    "SRANDOM",
];

/// The differences in the script, each with the numbers of its lines.
pub fn find(script: &str) -> Vec<(&'static str, Vec<usize>)> {
    let with_lines = |(what, is_in): Form| {
        let lines = (1..).zip(script.lines().map(without_comment));
        let found = lines.filter(|(_, line)| is_in(line));
        (what, found.map(|(number, _)| number).collect())
    };
    let found = FORMS.into_iter().map(with_lines);
    found
        .filter(|(_, lines): &(_, Vec<_>)| !lines.is_empty())
        .collect()
}

fn without_comment(line: &str) -> &str {
    let line = line.trim_start();
    let end = if line.starts_with('#') {
        Some(0)
    } else {
        line.find(" #")
    };
    &line[..end.unwrap_or(line.len())]
}

/// Without the text that `echo` or `printf` prints at the beginning of the line.
fn without_message(line: &str) -> &str {
    match line.split_whitespace().next() {
        Some("echo" | "printf") => &line[line.find([';', '&', '|']).unwrap_or(line.len())..],
        _ => line,
    }
}

/// Also finds a program with its folder, such as `/usr/bin/apt-get`.
fn has_word(line: &str, words: &[&str]) -> bool {
    line.split(|c: char| !c.is_ascii_alphanumeric() && !"-_./".contains(c))
        .filter_map(|word| word.rsplit('/').next())
        .any(|word| words.contains(&word))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first words of what is found, with the lines.
    fn found(script: &str) -> Vec<(&'static str, Vec<usize>)> {
        let short = |what: &'static str| what.split(' ').next().unwrap();
        find(script)
            .into_iter()
            .map(|(what, lines)| (short(what), lines))
            .collect()
    }

    #[test]
    fn differences_have_their_lines() {
        let script = "#!/bin/bash\n\
            exec > >(tee /tmp/log) 2>&1\n\
            apt-get update && apt-get install --yes ghostscript\n\
            if ! command -v pip3; then\n\
            \t/usr/bin/apt install python3-pip\n\
            fi\n\
            echo \"$EPOCHSECONDS\" | sed 's/\\b1/2/'\n";
        let expected = [
            ("`exec`", vec![2]),
            ("this", vec![7]),
            ("`sed`", vec![7]),
            ("`apt-get`", vec![3, 5]),
            ("`pip`", vec![4]),
        ];
        assert_eq!(found(script), expected);
    }

    #[test]
    fn each_form_is_found() {
        for (line, what) in [
            ("exec 2> >(logger)", "`exec`"),
            ("set -e; exec &> >(tee -a \"$log\")", "`exec`"),
            ("start=${EPOCHREALTIME/./}", "this"),
            ("(( $BASH_SUBSHELL > 0 ))", "this"),
            ("sed -E 's/(.*)/\\U\\1/' list", "`sed`"),
            (
                "DEBIAN_FRONTEND=noninteractive apt-get -y install x",
                "`apt-get`",
            ),
            ("echo \"installing\" && apt install x", "`apt-get`"),
            ("python3 -m pip install x", "`pip`"),
        ] {
            assert_eq!(found(line), [(what, vec![1])], "{line}");
        }
    }

    #[test]
    fn usual_lines_have_no_differences() {
        for line in [
            "exec >/tmp/log 2>&1",
            "exec gosu paperless ./run",
            "diff <(ls a) <(ls b)",
            "ls | tee >(wc -l)",
            "cd \"$(dirname \"${BASH_SOURCE[0]}\")\"",
            "echo \"$BASH_VERSION $RANDOM\"",
            "sed 's/a/b/' file",
            "# apt-get install x",
            "ls # not with apt",
            "echo \"no apt-get needed\"",
            "cp apt.conf /etc/apt/apt.conf.d/",
            "",
        ] {
            assert_eq!(found(line), [], "{line}");
        }
    }
}
