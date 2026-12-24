//! Makes the form of a catalog for the program. The build script uses this
//! file, and the crate has it only for its tests.

use fluent_syntax::ast::{Comment, Entry};
use fluent_syntax::parser::parse;
use fluent_syntax::serializer::serialize;

/// The start of a line in the comment above a translation, with the former
/// English text behind it. A tool writes it when an English text gets another
/// meaning. The text is English again until somebody has looked at the
/// translation and has removed the line.
const OLD: &str = "OLD:";

/// Checks a catalog, and returns it without the comments and without the old
/// translations. The error has a line for each problem.
pub fn prepare(name: &str, source: &str, is_source: bool) -> Result<String, String> {
    let mut catalog = parse(source).map_err(|(_, errors)| {
        let problems = errors.iter().map(|error| {
            let before = source.get(..error.pos.start).unwrap_or(source);
            let line = before.matches('\n').count() + 1;
            format!("{name}:{line}: this is not correct Fluent: {}", error.kind)
        });
        problems.collect::<Vec<_>>().join("\n")
    })?;
    let mut problems = Vec::new();
    catalog.body.retain_mut(|entry| match entry {
        Entry::Message(message) => {
            let is_old = message
                .comment
                .take()
                .is_some_and(|comment| is_mark(&comment));
            if is_old && is_source {
                let id = message.id.name;
                problems.push(format!("{name}: {id} is the source and cannot be old"));
            }
            !is_old
        }
        Entry::Comment(comment)
        | Entry::GroupComment(comment)
        | Entry::ResourceComment(comment) => {
            if is_mark(comment) {
                let text = comment.content.join(" ");
                problems.push(format!(
                    "{name}: no message directly follows the line \"{text}\""
                ));
            }
            false
        }
        Entry::Term(_) | Entry::Junk { .. } => true,
    });
    match problems.is_empty() {
        true => Ok(serialize(&catalog)),
        false => Err(problems.join("\n")),
    }
}

fn is_mark(comment: &Comment<&str>) -> bool {
    let mut lines = comment.content.iter();
    lines.any(|line| line.trim_start().starts_with(OLD))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_translation_is_left_out() {
        let source = "\
## Labels

# For the translator.
one = Eins
# On a button.
# OLD: The former text
# in two lines
two = Zwei
three =
    { $count ->
        [one] { $count } Datei
       *[other] { $count } Dateien
    }
";
        let texts = prepare("de.ftl", source, false).unwrap();
        assert!(!texts.contains("Zwei") && !texts.contains('#'), "{texts}");
        let expected = "\
one = Eins
three =
    { $count ->
        [one] { $count } Datei
       *[other] { $count } Dateien
    }
";
        assert_eq!(parse(&*texts), parse(expected));
    }

    #[test]
    fn a_wrong_catalog_has_the_line_of_the_problem() {
        let problem = prepare("de.ftl", "one = Eins\ntwo Zwei\n", false).unwrap_err();
        assert!(
            problem.starts_with("de.ftl:2: this is not correct"),
            "{problem}"
        );
        // The mark has no effect with an empty line below it.
        let problem = prepare("de.ftl", "# OLD: One\n\none = Eins\n", false).unwrap_err();
        assert!(problem.contains("OLD: One"), "{problem}");
        let problem = prepare("en.ftl", "# OLD: One\none = One\n", true).unwrap_err();
        assert!(problem.starts_with("en.ftl: one "), "{problem}");
    }
}
