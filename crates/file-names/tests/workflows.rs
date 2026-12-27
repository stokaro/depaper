//! The texts of workflows. `data/workflows.jsonl` has what the webhooks of a running
//! paperless-ngx v3.6.3 sent for these templates, or `null` if nothing came. Its first word
//! is the document, see `documents`.

use depaper_file_names::{
    CustomField, CustomValue, DocumentPlaceholders, Error, Placeholders, Runner,
};
use jiff::civil::date;

fn runner() -> Runner {
    Runner::new(env!("CARGO_BIN_EXE_depaper-file-names").into())
}

const INDIA: i32 = 5 * 3600 + 30 * 60;

fn text(text: &str) -> String {
    text.into()
}

/// A changed document with everything, one with nothing, one at the start of its import, and
/// one that is new.
fn documents() -> [(&'static str, Placeholders); 4] {
    let field = |name: &str, kind: &str, value| CustomField {
        name: name.into(),
        kind: kind.into(),
        value,
    };
    let words = |words: &str| Some(CustomValue::Text(words.into()));
    let full = Placeholders {
        correspondent: text("Äcme / Söhne: A"),
        document_type: text("Bill <1>"),
        owner_username: text("ada"),
        added: date(2026, 12, 27).at(5, 59, 6, 85_624_000),
        added_offset: INDIA,
        created: Some(date(2026, 3, 9)),
        original_filename: text("Scan of 9.March"),
        filename: text("Rent & more - part- 1"),
        custom_fields: vec![
            field("Text", "string", words("A/1:2")),
            field("Invoice No", "monetary", words("EUR12.50")),
            field("Due", "date", Some(CustomValue::Date(date(2026, 4, 5)))),
            field("Flag", "boolean", Some(CustomValue::Boolean(true))),
            field("Count", "integer", Some(CustomValue::Integer(7))),
            field("Ratio", "float", Some(CustomValue::Float(1.5))),
            field("Link", "url", words("https://example.org/a?b=c")),
            field("Choice", "select", words("Paid / open")),
            field(
                "Others",
                "documentlink",
                Some(CustomValue::Documents(vec![3])),
            ),
            field("Story", "longtext", words("line 1\nline 2")),
            field("Empty", "string", None),
            field("A/B: c", "string", words("odd")),
        ],
        document: Some(DocumentPlaceholders {
            title: text("Rent & more / part: 1"),
            url: text("https://docs.example.test/documents/1/"),
            id: text("1"),
        }),
    };
    let bare = Placeholders {
        correspondent: String::new(),
        document_type: String::new(),
        owner_username: String::new(),
        added: date(2026, 12, 27).at(5, 59, 17, 206_403_000),
        original_filename: text("empty"),
        filename: text("Second"),
        custom_fields: Vec::new(),
        document: Some(DocumentPlaceholders {
            title: text("Second"),
            url: text("https://docs.example.test/documents/2/"),
            id: text("2"),
        }),
        ..full.clone()
    };
    let start = Placeholders {
        added: date(2026, 12, 27).at(6, 49, 5, 16_741_000),
        created: None,
        original_filename: text("My scan.v2"),
        filename: text("My scan.v2"),
        document: Some(DocumentPlaceholders::default()),
        ..bare.clone()
    };
    let new = Placeholders {
        correspondent: text("Äcme / Söhne: A"),
        owner_username: text("admin"),
        added: date(2026, 12, 27).at(6, 53, 17, 215_590_000),
        created: Some(date(2020, 2, 3)),
        filename: String::new(),
        document: Some(DocumentPlaceholders {
            title: text("Given title"),
            url: text("https://docs.example.test/documents/11/"),
            id: text("11"),
        }),
        ..start.clone()
    };
    [
        ("full", full),
        ("bare", bare),
        ("start", start),
        ("new", new),
    ]
}

fn full() -> Placeholders {
    documents()[0].1.clone()
}

#[test]
fn templates_give_the_text_of_the_reference() {
    let documents = documents();
    let mut runner = runner();
    let (mut wrong, mut count) = (Vec::new(), 0);
    for line in include_str!("data/workflows.jsonl").lines() {
        let (name, template, wanted): (String, String, Option<String>) =
            serde_json::from_str(line).unwrap();
        let (_, document) = documents.iter().find(|(known, _)| *known == name).unwrap();
        let given = runner.text(&template, document);
        assert!(!matches!(given, Err(Error::Process(_))), "{given:?}");
        if given.as_ref().ok() != wanted.as_ref() {
            wrong.push(format!(
                "{name}: {template}\n  wanted {wanted:?}\n  given  {given:?}"
            ));
        }
        count += 1;
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(count > 200, "{count}");
}

/// `data/titles.jsonl` says which titles the reference takes when somebody saves a workflow.
#[test]
fn a_title_with_a_mistake_is_found_before_it_is_used() {
    let mut runner = runner();
    for line in include_str!("data/titles.jsonl").lines() {
        let (template, is_good): (String, bool) = serde_json::from_str(line).unwrap();
        let given = runner.check_text(&template);
        assert_eq!(given.is_ok(), is_good, "{template}: {given:?}");
    }
    for (template, reason) in [
        ("{{ unknown }}", "'unknown' is unknown"),
        ("{% if false %}{{ title }}{% endif %}", "'title' is unknown"),
        ("{% macro m() %}{{ asn }}{% endmacro %}", "'asn' is unknown"),
        ("{{ doc_id | nofilter }}", "'nofilter' is unknown"),
        (
            "{% if doc_id is nothing %}{% endif %}",
            "'nothing' is unknown",
        ),
        (
            "{% filter replace('a', nobody) %}x{% endfilter %}",
            "'nobody' is unknown",
        ),
        (
            "{% filter replace('a', nobody()) %}x{% endfilter %}",
            "'nobody' is unknown",
        ),
        (
            "{% set t | replace('a', nobody) %}x{% endset %}",
            "'nobody' is unknown",
        ),
        ("{% set x = x %}{{ x }}", "'x' is unknown"),
        ("{% set a, b = b, 2 %}", "'b' is unknown"),
        ("{% set ns.x = 1 %}", "'ns' is unknown"),
        ("{% for i in loop %}{% endfor %}", "'loop' is unknown"),
        ("{% for i in [1] %}{% endfor %}{{ i }}", "'i' is unknown"),
        ("{% with a = 1 %}{% endwith %}{{ a }}", "'a' is unknown"),
        (
            "{% macro m(n) %}{% set s = 1 %}{% endmacro %}{{ m(1) }}{{ n }}",
            "'n' is unknown",
        ),
        (
            "{% macro m() %}{{ kwargs }}{% endmacro %}",
            "'kwargs' is unknown",
        ),
        (
            "{% macro m() %}{{ x }}{% set x = 1 %}{% endmacro %}",
            "'x' is unknown",
        ),
        ("{{ m() }}{% macro m() %}{% endmacro %}", "'m' is unknown"),
        ("{{ caller() }}", "'caller' is unknown"),
        ("{{ correspondent", "unexpected end"),
        // Depaper refuses this at once, because it never works.
        ("{% include 'a' %}", "cannot use another one"),
        (&"x".repeat(20_000), "too long"),
    ] {
        let error = runner.check_text(template).unwrap_err().to_string();
        assert!(error.contains(reason), "{template:.40}: {error}");
    }
    for good in [
        "{% for f in custom_fields.items() %}{{ loop.index }}{{ f }}{% endfor %}",
        "{% set a = namespace(b=1) %}{% macro m(x) %}{{ x }}{{ a.b }}{% endmacro %}{{ m(doc_id) }}",
        "{% with n = 1 %}{{ n if n is defined }}{% endwith %}",
        "{% macro m() %}[{{ caller() }}]{% endmacro %}{% call m() %}{{ doc_id }}{% endcall %}",
        "{% set t %}{{ doc_id }}{% endset %}{% filter upper %}{{ t }}{% endfilter %}",
        "{% for a, b in [(1, 2)] if a is odd %}{{ a }}{{ b }}{% else %}{{ doc_id }}{% endfor %}",
        "{% block b %}{{ doc_id }}{% endblock %}",
        "{% set w = 'b' %}{% filter replace('a', w) %}a{{ doc_id }}{% endfilter %}",
        "{% for a in [1] %}{% for b in [2] %}{{ loop.index }}{{ a - b }}{% endfor %}{% endfor %}",
        "{% macro m(n) %}{{ n }}{% if n %}{{ m(n - 1) }}{% endif %}{% endmacro %}{{ m(2) }}",
        "{% macro m() %}{{ m2() }}{% endmacro %}{% macro m2() %}x{% endmacro %}{{ m() }}",
        "{% macro m() %}{% if doc_id %}{{ x }}{% endif %}{% endmacro %}{% set x = 1 %}{{ m() }}",
        "{% for a in [1] %}{% macro m() %}{{ x }}{% endmacro %}{% set x = a %}{{ m() }}{% endfor %}",
        "{% for a in [[1], []] recursive %}{{ loop(a) if a is iterable }}{% endfor %}",
        "{% if doc_id %}{% set x = 1 %}{% else %}{% set x = 2 %}{% endif %}{{ x }}",
    ] {
        runner.check_text(good).unwrap();
        runner.text(good, &full()).unwrap();
    }
}

/// A title of a document can look like a template, and everybody who may upload a file can
/// write one.
#[test]
fn a_value_is_never_a_template() {
    let trap = "{{ correspondent }}{% for a in range(9) %}x{% endfor %}{# #}";
    let mut document = full();
    document.custom_fields[0].value = Some(CustomValue::Text("{{ doc_id }}".into()));
    let facts = document.document.as_mut().unwrap();
    facts.title = trap.into();
    let given = runner().text("{{ doc_title }}|{{ doc_title | upper }}", &document);
    assert_eq!(given.unwrap(), format!("{trap}|{}", trap.to_uppercase()));
    let given = runner().text("{{ custom_fields.Text.value }}", &document);
    assert_eq!(given.unwrap(), "{{ doc_id }}");
    // The sign for something missing in the names of files is only a text here.
    document.correspondent = "-none-".into();
    let template =
        "{{ correspondent }} {{ correspondent == '-none-' }} {% if correspondent %}yes{% endif %}";
    assert_eq!(
        runner().text(template, &document).unwrap(),
        "-none- True yes"
    );
}

#[test]
fn a_title_at_the_start_of_an_import_knows_less() {
    let mut document = documents()[2].1.clone();
    document.document = None;
    for name in ["created", "created_time", "doc_title", "doc_url", "doc_id"] {
        let error = runner().text(&format!("{{{{ {name} }}}}"), &document);
        let error = error.unwrap_err().to_string();
        assert!(error.contains(&format!("'{name}' is unknown")), "{error}");
    }
}

#[test]
fn the_time_of_the_import_has_its_offset() {
    for (offset, nanoseconds, wanted) in [
        (0, 0, "2026-12-27T05:59:06+00:00"),
        (-3 * 3600 - 1800, 1_000, "2026-12-27T05:59:06.000001-03:30"),
        (1172, 0, "2026-12-27T05:59:06+00:19:32"),
    ] {
        let document = Placeholders {
            added: date(2026, 12, 27).at(5, 59, 6, nanoseconds),
            added_offset: offset,
            ..full()
        };
        assert_eq!(runner().text("{{ added }}", &document).unwrap(), wanted);
    }
}

/// A template sees the values above, and nothing of the server.
#[test]
fn a_template_reaches_nothing_else() {
    let document = full();
    for template in [
        "{% include '/etc/passwd' %}",
        "{% import 'os' as os %}",
        "{% extends 'base.html' %}",
        "{{ settings.SECRET_KEY }}",
        "{{ self }}",
        "{{ config }}",
        "{{ doc_id.__class__ }}",
        "{{ range.__globals__ }}",
        "{{ custom_fields.delete() }}",
    ] {
        let given = runner().text(template, &document);
        assert!(
            matches!(given, Err(Error::Template(_))),
            "{template}: {given:?}"
        );
    }
}

/// `limits.rs` has many more of them for the names of files, and the limits are the same.
#[test]
fn a_template_of_a_workflow_has_limits_too() {
    let document = full();
    let mut runner = runner();
    for template in [
        "{% for a in range(10**6) %}{% for b in range(10**6) %}{{ b }}{% endfor %}{% endfor %}",
        "{{ 'a' * 10**9 }}",
    ] {
        let error = runner.text(template, &document).unwrap_err();
        assert!(
            matches!(&error, Error::Template(failure) if failure.is_too_much()),
            "{error}"
        );
    }
    let error = runner.text("{{ 'a' * 70000 }}", &document).unwrap_err();
    assert!(
        error.to_string().contains("the text is too long"),
        "{error}"
    );
    assert_eq!(runner.text("{{ doc_id }}", &document).unwrap(), "1");
}
