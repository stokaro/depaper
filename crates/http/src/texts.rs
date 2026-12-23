//! The texts of the pages that the server writes, and the choice of their
//! language. The catalogs are in `locales/`. Errors of the API are not in them,
//! because clients read the status and the names of the fields.

use std::sync::LazyLock;

use axum::http::HeaderMap;
use axum::http::header::ACCEPT_LANGUAGE;
use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource};
use unic_langid::{CharacterDirection, LanguageIdentifier};

/// Each language with its catalog. English is the first one, and the others get
/// their missing texts from it.
const CATALOGS: [(&str, &str); 2] = [
    ("en", include_str!("../locales/en.ftl")),
    ("de", include_str!("../locales/de.ftl")),
];

static LANGUAGES: LazyLock<Vec<Language>> = LazyLock::new(|| {
    let catalogs = CATALOGS.iter();
    let languages = catalogs.map(|(code, texts)| Language::new(code, texts));
    languages.collect()
});

/// Names the texts of the catalog. A text with placeholders has their values.
macro_rules! texts {
    ($($id:literal => $text:ident $({ $($value:ident: $kind:ty),+ })?,)+) => {
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub(crate) enum Text {
            $($text $({ $($value: $kind),+ })?,)+
        }

        impl Text {
            fn id(&self) -> &'static str {
                match self {
                    $(Self::$text { .. } => $id,)+
                }
            }

            fn values(&self) -> FluentArgs<'_> {
                let mut values = FluentArgs::new();
                match self {
                    $(Self::$text $({ $($value),+ })? => {
                        $($(values.set(stringify!($value), $value.clone());)+)?
                    })+
                }
                values
            }
        }

        /// The key of each text, with its placeholders.
        #[cfg(test)]
        const TEXTS: &[(&str, &[&str])] = &[
            $(($id, &[$($(stringify!($value)),+)?]),)+
        ];
    };
}

texts! {
    "sign-in" => SignIn,
    "sign-in-lead" => SignInLead,
    "user-name" => UserName,
    "password" => Password,
    "name-missing" => NameMissing,
    "password-missing" => PasswordMissing,
    "wrong-password" => WrongPassword,
    "too-many-attempts" => TooManyAttempts { minutes: u64 },
    "signed-out" => SignedOut,
    "share-link-missing" => ShareLinkMissing,
    "share-link-expired" => ShareLinkExpired,
    "sign-in-over" => SignInOver,
    "no-account-yet" => NoAccountYet,
    "passwords-off" => PasswordsOff,
    "enter-code" => EnterCode,
    "code-lead" => CodeLead { name: String },
    "code" => Code,
    "code-hint" => CodeHint,
    "continue" => Continue,
    "cancel" => Cancel,
    "code-missing" => CodeMissing,
    "wrong-code" => WrongCode,
    "cookie-missing" => CookieMissing,
    "unknown-origin" => UnknownOrigin,
    "to-sign-in" => ToSignIn,
    "other-account" => OtherAccount,
    "inactive" => Inactive,
    "inactive-reason" => InactiveReason,
    "sign-up" => SignUp,
    "sign-up-closed" => SignUpClosed,
    "new-password" => NewPassword,
    "new-password-closed" => NewPasswordClosed,
    "other-service" => OtherService,
    "other-service-off" => OtherServiceOff,
    "other-service-canceled" => OtherServiceCanceled,
    "other-service-failed" => OtherServiceFailed,
    "problem" => Problem,
    "server-busy" => ServerBusy,
    "server-broken" => ServerBroken,
    "form-not-readable" => FormNotReadable,
}

/// A language of the pages.
pub(crate) struct Language {
    /// The code for the attribute `lang` and the header `Content-Language`.
    pub code: &'static str,
    /// The value of the attribute `dir`.
    pub direction: &'static str,
    /// Its own texts, and then the English ones.
    bundles: Vec<FluentBundle<FluentResource>>,
}

impl Language {
    fn new(code: &'static str, texts: &str) -> Self {
        let (english, english_texts) = CATALOGS[0];
        let mut bundles = vec![bundle(code, texts)];
        if code != english {
            bundles.push(bundle(english, english_texts));
        }
        let direction = match identifier(code).character_direction() {
            CharacterDirection::RTL => "rtl",
            CharacterDirection::LTR | CharacterDirection::TTB => "ltr",
        };
        Self {
            code,
            direction,
            bundles,
        }
    }

    /// The best language for a browser: the one that the user has chosen, then
    /// those of the browser in the order of their weights, then English.
    pub fn choose(chosen: Option<&str>, headers: &HeaderMap) -> &'static Self {
        let accepted = accepted(headers);
        let mut wanted = chosen.into_iter().chain(accepted);
        wanted.find_map(find).unwrap_or(&LANGUAGES[0])
    }

    /// The text in this language. It is no markup.
    pub fn text(&self, text: &Text) -> String {
        let values = text.values();
        for bundle in &self.bundles {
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
}

/// The catalogs are a part of the program, and a test reads them without the
/// mistakes that this function goes over.
fn bundle(code: &str, texts: &str) -> FluentBundle<FluentResource> {
    let mut bundle = FluentBundle::new_concurrent(vec![identifier(code)]);
    let (Ok(texts) | Err((texts, _))) = FluentResource::try_new(texts.into());
    let _ = bundle.add_resource(texts);
    bundle
}

fn identifier(code: &str) -> LanguageIdentifier {
    code.parse().unwrap_or_default()
}

/// The languages of the browser, the best one first. A language with the weight
/// 0 or without a correct weight does not count.
fn accepted(headers: &HeaderMap) -> impl Iterator<Item = &str> {
    let values = headers.get_all(ACCEPT_LANGUAGE).iter();
    let entries = values.flat_map(|value| value.to_str().unwrap_or_default().split(','));
    let mut entries: Vec<(&str, f32)> = entries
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

/// The language for a code such as `de-AT`: with the region first, then without
/// it.
fn find(code: &str) -> Option<&'static Language> {
    let mut codes = std::iter::successors(Some(code), |code| Some(code.rsplit_once('-')?.0));
    codes.find_map(|code| {
        let mut languages = LANGUAGES.iter();
        languages.find(|language| language.code.eq_ignore_ascii_case(code))
    })
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use fluent_syntax::ast::{
        CallArguments, Entry, Expression, InlineExpression, Pattern, PatternElement,
    };

    use super::*;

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
                assert!(!matches!(entry, Entry::Junk { .. } | Entry::Term(_)));
                continue;
            };
            assert!(message.attributes.is_empty(), "{}", message.id.name);
            let mut placeholders = Placeholders::new();
            of_pattern(message.value.as_ref().unwrap(), &mut placeholders);
            let old = found.insert(message.id.name.to_owned(), placeholders);
            assert_eq!(old, None, "{} is there twice", message.id.name);
        }
        found
    }

    /// The compiler finds a text that is in the list and that no page uses.
    #[test]
    fn the_catalogs_have_the_texts_of_the_pages() {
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
            if code == "en" {
                assert_eq!(catalog, known);
            }
        }
    }

    #[test]
    fn a_missing_text_is_english() {
        let texts = "sign-in = Anmelden\ncode-lead = { $unknown }";
        let language = Language::new("de", texts);
        assert_eq!(language.text(&Text::SignIn), "Anmelden");
        assert_eq!(language.text(&Text::Password), "Password");
        // A text that cannot be complete is missing too.
        let name = "Anna".to_owned();
        let lead = language.text(&Text::CodeLead { name });
        assert!(
            lead.contains("Anna") && lead.contains("You sign in"),
            "{lead}"
        );
    }

    #[test]
    fn a_number_chooses_the_form_of_the_word() {
        for (code, one, other) in [("en", "minute.", "minutes."), ("de", "Minute ", "Minuten ")] {
            let language = find(code).unwrap();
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
    fn some_languages_run_from_right_to_left() {
        for (code, direction) in [("de", "ltr"), ("ar", "rtl"), ("fa", "rtl")] {
            assert_eq!(Language::new(code, "").direction, direction);
        }
    }
}
