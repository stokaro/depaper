//! The languages of the catalogs, and the choice of one of them for a reader.

use std::sync::{Arc, LazyLock};

use fluent_bundle::FluentResource;
use fluent_bundle::concurrent::FluentBundle;
use unic_langid::{CharacterDirection, LanguageIdentifier};

use crate::Text;

/// Each language with its catalog, as the build script has found them. English
/// is the first one, and the others get their missing texts from it.
const CATALOGS: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/catalogs.rs"));

static LANGUAGES: LazyLock<Languages> = LazyLock::new(|| Languages::new(CATALOGS));

type Bundle = FluentBundle<Arc<FluentResource>>;

/// A language that the server can write.
pub struct Language {
    /// The code for the attribute `lang` and the header `Content-Language`.
    pub code: &'static str,
    /// The value of the attribute `dir`.
    pub direction: &'static str,
    /// Its own texts, and then the English ones. Invisible characters around
    /// each value keep the order of the words when a value runs in the other
    /// direction.
    isolating: Vec<Bundle>,
    /// The same without these characters.
    plain: Vec<Bundle>,
}

impl Language {
    fn new(code: &'static str, texts: &[Arc<FluentResource>]) -> Self {
        let bundles = |is_isolating| {
            let bundles = texts.iter().map(|texts| {
                let mut bundle = FluentBundle::new_concurrent(vec![identifier(code)]);
                bundle.set_use_isolating(is_isolating);
                let _ = bundle.add_resource(Arc::clone(texts));
                bundle
            });
            bundles.collect()
        };
        let direction = match identifier(code).character_direction() {
            CharacterDirection::RTL => "rtl",
            CharacterDirection::LTR | CharacterDirection::TTB => "ltr",
        };
        Self {
            code,
            direction,
            isolating: bundles(true),
            plain: bundles(false),
        }
    }

    /// The best language for a client: the one that the user has chosen, then
    /// those of the browser in the order of their weights, then English.
    /// `accepted` has the values of the header `Accept-Language`.
    pub fn choose<'a>(
        chosen: Option<&'a str>,
        accepted: impl IntoIterator<Item = &'a str>,
    ) -> &'static Self {
        LANGUAGES.choose(chosen, accepted)
    }

    pub fn english() -> &'static Self {
        &LANGUAGES.0[0]
    }

    /// The text for a page. It is no markup.
    pub fn text(&self, text: &Text) -> String {
        write(&self.isolating, text)
    }

    /// The text for a client that is no page.
    pub fn plain_text(&self, text: &Text) -> String {
        write(&self.plain, text)
    }
}

fn write(bundles: &[Bundle], text: &Text) -> String {
    let inner = |inner: &Text| write(bundles, inner);
    let values = text.values(&inner);
    for bundle in bundles {
        let message = bundle.get_message(text.id());
        if let Some(pattern) = message.and_then(|message| message.value()) {
            let mut problems = Vec::new();
            let result = bundle.format_pattern(pattern, Some(&values), &mut problems);
            if problems.is_empty() {
                return result.into_owned();
            }
        }
    }
    text.id().into()
}

/// The first one is English.
struct Languages(Vec<Language>);

impl Languages {
    fn new(catalogs: &[(&'static str, &str)]) -> Self {
        let mut english = None;
        let languages = catalogs.iter().map(|(code, texts)| {
            // The build script has checked the catalogs.
            let (Ok(texts) | Err((texts, _))) = FluentResource::try_new((*texts).into());
            let texts = Arc::new(texts);
            match &english {
                Some(english) => Language::new(code, &[texts, Arc::clone(english)]),
                None => Language::new(code, &[Arc::clone(english.insert(texts))]),
            }
        });
        Self(languages.collect())
    }

    fn choose<'a>(
        &self,
        chosen: Option<&'a str>,
        accepted: impl IntoIterator<Item = &'a str>,
    ) -> &Language {
        let accepted = by_weight(accepted);
        let mut wanted = chosen.into_iter().chain(accepted);
        wanted
            .find_map(|code| self.find(code))
            .unwrap_or(&self.0[0])
    }

    /// The language for a code such as `de-AT`: with the region first, then
    /// without it.
    fn find(&self, code: &str) -> Option<&Language> {
        let code = catalog_of(&code.to_ascii_lowercase());
        let mut codes = std::iter::successors(Some(&*code), |code| Some(code.rsplit_once('-')?.0));
        codes.find_map(|code| {
            let mut languages = self.0.iter();
            languages.find(|language| language.code.eq_ignore_ascii_case(code))
        })
    }
}

/// The code of the catalog that serves a code in lower case. It differs only
/// for a language with two written forms and for one with several codes.
fn catalog_of(code: &str) -> String {
    let mut parts = code.split('-');
    let language = parts.next().unwrap_or_default();
    let has = |names: &[&str]| parts.clone().any(|part| names.contains(&part));
    let catalog = match language {
        "nb" | "nn" => "no",
        "pt" if has(&["pt"]) => "pt-pt",
        "pt" => "pt-br",
        "zh" if has(&["hans"]) => "zh-cn",
        "zh" if has(&["hant", "tw", "hk", "mo"]) => "zh-tw",
        "zh" => "zh-cn",
        _ => code,
    };
    catalog.into()
}

fn identifier(code: &str) -> LanguageIdentifier {
    code.parse().unwrap_or_default()
}

/// No browser has more languages. Every request can have this header, so a long
/// one must not cost much.
const MOST_ACCEPTED: usize = 100;

/// The languages of the browser, the best one first. A language with the weight
/// 0 or without a correct weight does not count.
fn by_weight<'a>(accepted: impl IntoIterator<Item = &'a str>) -> impl Iterator<Item = &'a str> {
    let entries = accepted.into_iter().flat_map(|value| value.split(','));
    let mut entries: Vec<(&str, f32)> = entries
        .take(MOST_ACCEPTED)
        .filter_map(|entry| {
            let (code, weight) = entry.split_once(';').unwrap_or((entry, "q=1"));
            let weight = weight.trim().strip_prefix("q=")?.trim().parse().ok()?;
            (weight > 0.0 && weight <= 1.0).then_some((code.trim(), weight))
        })
        .collect();
    // Two languages with the same weight stay in their order.
    entries.sort_by(|(_, one), (_, other)| other.total_cmp(one));
    entries.into_iter().map(|(code, _)| code)
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use fluent_syntax::ast::{
        CallArguments, Entry, Expression, InlineExpression, Pattern, PatternElement,
    };

    use super::*;
    use crate::text::TEXTS;

    type Placeholders = BTreeSet<String>;

    fn of_pattern(pattern: &Pattern<&str>, found: &mut Placeholders) {
        for element in &pattern.elements {
            if let PatternElement::Placeable { expression } = element {
                of_expression(expression, found);
            }
        }
    }

    fn of_expression(expression: &Expression<&str>, found: &mut Placeholders) {
        match expression {
            Expression::Inline(expression) => of_inline(expression, found),
            Expression::Select { selector, variants } => {
                of_inline(selector, found);
                for variant in variants {
                    of_pattern(&variant.value, found);
                }
            }
        }
    }

    fn of_inline(expression: &InlineExpression<&str>, found: &mut Placeholders) {
        match expression {
            InlineExpression::VariableReference { id } => {
                found.insert(id.name.into());
            }
            InlineExpression::Placeable { expression } => of_expression(expression, found),
            InlineExpression::FunctionReference { arguments, .. } => {
                let CallArguments { positional, .. } = arguments;
                positional.iter().for_each(|one| of_inline(one, found));
            }
            _ => {}
        }
    }

    /// The keys of a catalog, each one with its placeholders.
    fn read(texts: &str) -> BTreeMap<String, Placeholders> {
        let catalog = fluent_syntax::parser::parse(texts);
        let catalog = catalog.unwrap_or_else(|(_, errors)| panic!("not correct: {errors:?}"));
        let mut found = BTreeMap::new();
        for entry in &catalog.body {
            let Entry::Message(message) = entry else {
                panic!("the program needs only messages: {entry:?}");
            };
            assert!(message.attributes.is_empty(), "{}", message.id.name);
            let mut placeholders = Placeholders::new();
            of_pattern(message.value.as_ref().unwrap(), &mut placeholders);
            let old = found.insert(message.id.name.to_owned(), placeholders);
            assert_eq!(old, None, "{} is there twice", message.id.name);
        }
        found
    }

    #[test]
    fn the_catalogs_have_the_texts_of_the_code() {
        let known = TEXTS.iter().map(|(id, placeholders)| {
            let placeholders = placeholders.iter().map(ToString::to_string);
            ((*id).to_owned(), placeholders.collect::<Placeholders>())
        });
        let known: BTreeMap<_, _> = known.collect();
        assert_eq!(known.len(), TEXTS.len(), "a key is there twice");
        for (code, texts) in CATALOGS {
            let catalog = read(texts);
            for (id, placeholders) in &catalog {
                assert_eq!(known.get(id), Some(placeholders), "{code}: {id}");
            }
            if *code == "en" {
                assert_eq!(catalog, known);
            }
        }
    }

    /// A file with a name that no code leads to would have no effect.
    #[test]
    fn a_code_leads_to_each_catalog() {
        for (code, _) in CATALOGS {
            let found = LANGUAGES.find(code).map(|language| language.code);
            assert_eq!(found, Some(*code));
        }
        assert_eq!(CATALOGS[0].0, "en");
    }

    fn with_german(texts: &str) -> Languages {
        Languages::new(&[CATALOGS[0], ("de", texts)])
    }

    #[test]
    fn a_missing_text_is_english() {
        let languages = with_german("sign-in = Anmelden\ncode-lead = { $unknown }");
        let german = languages.find("de").unwrap();
        assert_eq!(german.text(&Text::SignIn), "Anmelden");
        assert_eq!(german.text(&Text::Password), "Password");
        // A text that cannot be complete is missing too.
        let name = "Anna".to_owned();
        let lead = german.text(&Text::CodeLead { name });
        assert!(
            lead.contains("Anna") && lead.contains("You sign in"),
            "{lead}"
        );
    }

    #[test]
    fn a_number_chooses_the_form_of_the_word() {
        for (code, one, other) in [("en", "minute.", "minutes."), ("de", "Minute ", "Minuten ")] {
            let language = LANGUAGES.find(code).unwrap();
            let text = |minutes| language.text(&Text::TooManyAttempts { minutes });
            assert!(text(1).contains(one), "{}", text(1));
            assert!(
                text(5).contains(other) && text(5).contains('5'),
                "{}",
                text(5)
            );
        }
    }

    #[test]
    fn a_large_number_is_exact() {
        let largest = u64::MAX;
        let text = Text::FileTooLarge { bytes: largest }.to_string();
        assert!(text.contains(" 18446744073709551615 bytes"), "{text}");
        let (first, last) = (i64::MIN, i64::MAX);
        let text = Text::NumberOutOfRange { first, last }.to_string();
        assert!(text.contains("-9223372036854775808"), "{text}");
        assert!(text.contains("9223372036854775807"), "{text}");
    }

    #[test]
    fn only_a_page_gets_invisible_characters() {
        let english = Language::english();
        let text = Text::CodeLead { name: "a".into() };
        assert!(english.text(&text).contains("\u{2068}a\u{2069}"));
        assert!(english.plain_text(&text).contains("as a. "));
        assert_eq!(english.plain_text(&text), text.to_string());
    }

    #[test]
    fn some_languages_run_from_right_to_left() {
        for (code, direction) in [("de", "ltr"), ("ar", "rtl"), ("fa", "rtl")] {
            assert_eq!(Language::new(code, &[]).direction, direction);
        }
    }

    #[test]
    fn a_code_finds_its_catalog() {
        const ALL: [&str; 9] = [
            "en", "ar", "de", "no", "pt-BR", "pt-PT", "sr", "zh-CN", "zh-TW",
        ];
        let languages = Languages::new(&ALL.map(|code| (code, "")));
        for (wanted, expected) in [
            // The codes that the settings of the web interface can have.
            ("en-us", Some("en")),
            ("en-gb", Some("en")),
            ("ar-ar", Some("ar")),
            ("de-de", Some("de")),
            ("no-no", Some("no")),
            ("pt-br", Some("pt-BR")),
            ("pt-pt", Some("pt-PT")),
            ("sr-cs", Some("sr")),
            ("zh-cn", Some("zh-CN")),
            ("zh-tw", Some("zh-TW")),
            // The codes of browsers.
            ("de", Some("de")),
            ("de-AT", Some("de")),
            ("DE-Latn-AT-1996", Some("de")),
            ("no", Some("no")),
            ("nb", Some("no")),
            ("nb-NO", Some("no")),
            ("nn-NO", Some("no")),
            ("pt", Some("pt-BR")),
            ("pt-AO", Some("pt-BR")),
            ("pt-PT", Some("pt-PT")),
            ("zh", Some("zh-CN")),
            ("zh-SG", Some("zh-CN")),
            ("zh-Hans", Some("zh-CN")),
            ("zh-Hans-HK", Some("zh-CN")),
            ("zh-Hant", Some("zh-TW")),
            ("zh-Hant-HK", Some("zh-TW")),
            ("zh-TW", Some("zh-TW")),
            ("zh-HK", Some("zh-TW")),
            ("xx-yy", None),
            ("den", None),
            ("d", None),
            ("-de", None),
            ("", None),
        ] {
            let found = languages.find(wanted).map(|language| language.code);
            assert_eq!(found, expected, "{wanted}");
        }
        let choose = |chosen, accepted: &str| languages.choose(chosen, [accepted]).code;
        assert_eq!(choose(Some("xx"), "yy, nb;q=0.5, de;q=0.4"), "no");
        assert_eq!(choose(Some("zh-tw"), "de"), "zh-TW");
        assert_eq!(choose(None, "xx"), "en");
    }
}
