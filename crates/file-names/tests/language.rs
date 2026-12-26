//! The language against Jinja2 3.1.6 with Python 3.14, which wrote the texts
//! in `data/language.jsonl`. Each line has a template and its text, or `null`
//! if the template fails. The variables are those of `common::document`.

mod common;

use depaper_file_names::text;
use jiff::civil;

#[test]
fn templates_give_the_text_of_jinja() {
    let document = common::document();
    let mut wrong = Vec::new();
    for line in include_str!("data/language.jsonl").lines() {
        let (template, wanted): (String, Option<String>) = serde_json::from_str(line).unwrap();
        let given = text(&template, &document);
        if given.as_ref().ok() != wanted.as_ref() {
            wrong.push(format!(
                "{template}\n  wanted {wanted:?}\n  given  {given:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The first 536 lines are answers of paperless-ngx v3.6.3 from outside. The
/// others are those of Babel 2.18.0, for the names outside a date and for many
/// more locales and patterns.
#[test]
fn dates_have_the_text_of_each_language() {
    let document = common::document();
    let mut wrong = Vec::new();
    for line in include_str!("data/dates.jsonl").lines() {
        let [locale, kind, date, pattern]: [String; 4];
        let wanted: Option<String>;
        ([locale, kind, date, pattern], wanted) = {
            let parts: Vec<Option<String>> = serde_json::from_str(line).unwrap();
            let [locale, kind, date, pattern, wanted] = <[_; 5]>::try_from(parts).unwrap();
            ([locale, kind, date, pattern].map(Option::unwrap), wanted)
        };
        let quoted = |text: &str| format!("\"{}\"", text.replace('"', "\\\""));
        let value = match kind.as_str() {
            "d" => {
                let mut parts = date.split('-').map(|part| part.parse::<u16>().unwrap());
                let [year, month, day] = std::array::from_fn(|_| parts.next().unwrap());
                format!("document.created.replace({year}, {month}, {day})")
            }
            _ => quoted(&date),
        };
        let (pattern, locale) = (quoted(&pattern), quoted(&locale));
        let template = format!("{{{{ {value}|localize_date({pattern}, {locale}) }}}}");
        let given = text(&template, &document);
        if given.as_ref().ok() != wanted.as_ref() {
            wrong.push(format!(
                "{template}\n  wanted {wanted:?}\n  given  {given:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The file came at 23:30 UTC. The record of the document always has this time.
#[test]
fn the_day_of_an_import_depends_on_the_time_zone() {
    let mut document = common::document();
    let template = "{{ added }} {{ added_month_name }} {{ added_day }} {{ document.added }}";
    let time = "2024-05-31 23:30:05.123456+00:00";
    let given = text(template, &document).unwrap();
    assert_eq!(given, format!("2024-05-31 May 31 {time}"));
    document.added_on = civil::date(2024, 6, 1);
    let given = text(template, &document).unwrap();
    assert_eq!(given, format!("2024-06-01 June 01 {time}"));
}

#[test]
fn a_failure_names_the_variable_and_the_place() {
    let document = common::document();
    let reason = |template: &str| text(template, &document).unwrap_err().to_string();
    assert_eq!(
        reason("{{ title }}/{{ nosuch }}"),
        "'nosuch' is unknown at character 16"
    );
    assert_eq!(
        reason("{{ nosuch|upper }}"),
        "'nosuch' is unknown at character 11"
    );
    assert_eq!(
        reason("{{ nosuch ~ 1 }}"),
        "'nosuch' is unknown at character 4"
    );
    let field = reason("{{ custom_fields['No'].value }}");
    assert_eq!(field, "'['No'].value' is unknown at character 17");
    let field = reason("{{ custom_fields['No'] }}");
    assert_eq!(field, "'custom_fields['No']' is unknown at character 4");
}

#[test]
fn a_template_sees_only_its_values() {
    let document = common::document();
    for template in [
        "{% include '/etc/passwd' %}",
        "{% extends 'x' %}",
        "{% import 'x' as y %}",
        "{% from 'x' import y %}",
        "{{ title.__class__ }}",
        "{{ title['__class__'] }}",
        "{{ title|attr('__class__') }}",
        "{{ '{0.__class__}'.format(title) }}",
        "{{ document.delete() }}",
        "{{ document.correspondent.save() }}",
        "{{ custom_fields.update({'a': 1}) }}",
        "{{ lipsum() }}",
        "{{ [1, 2]|random }}",
    ] {
        assert!(text(template, &document).is_err(), "{template}");
    }
}

/// A template can change a list, but only for itself.
#[test]
fn a_changed_list_is_gone_after_the_template() {
    let document = common::document();
    let template = "{{ tag_name_list.pop() }}{{ document.tags.clear() }}{{ custom_fields.clear() }}\
        {{ tag_name_list }}{{ document.tags }}{{ custom_fields }}{{ tag_list }}";
    for _ in 0..2 {
        let text = text(template, &document).unwrap();
        assert_eq!(text, "zetaNoneNone['Alpha'][]{}Alpha,zeta");
    }
}

#[test]
fn an_example_shows_a_mistake_in_a_template() {
    let mut runner = common::runner();
    for template in [
        "{{ created_year }}/{{ correspondent }}/{{ title }}",
        "{% if asn %}{{ asn }}{% endif %}/{{ document.tags[0].name }}",
        "{{ custom_fields | get_cf_value('Amount') }}/{{ title }}",
        "{{ document.content[:4] }}",
        "{{ custom_fields['Amount'].value * 2 + 1 }}/{{ title }}",
        "{% if custom_fields['No'] %}a{% endif %}",
        "{{ custom_fields.Due.value.year }}..{{ title }}",
    ] {
        let tried = runner.try_out(template);
        assert!(tried.is_ok(), "{template}: {tried:?}");
    }
    for (template, problem) in [
        ("{{ title", "expected"),
        ("{{ nope }}/{{ title }}", "'nope' is unknown"),
        ("{% if custom_fields %}", "expected"),
        ("../{{ title }}", "leaves the folder"),
        ("{{ '' }}", "empty"),
        (
            "../../{{ custom_fields|get_cf_value('X','d') }}",
            "leaves the folder",
        ),
        (
            "../{{ custom_fields['A field'].value }}",
            "leaves the folder",
        ),
        ("../{{ custom_fields.Amount.value }}", "leaves the folder"),
        (
            "{% if not custom_fields %}../a{% endif %}",
            "leaves the folder",
        ),
    ] {
        let tried = runner.try_out(template);
        let message = tried.expect_err(template).to_string();
        assert!(message.contains(problem), "{template}: {message}");
    }
}

/// The values of a user can have the text of the placeholder.
#[test]
fn a_title_with_the_text_of_the_placeholder_keeps_it() {
    let mut document = common::document();
    document.title = "a -none- b".into();
    document.correspondent = None;
    let template = "{{ title }}/{{ document.title }}/{{ correspondent }}";
    for (removes_missing, wanted) in [
        (false, "a -none- b/a -none- b/none"),
        (true, "a -none- b/a -none- b"),
    ] {
        let name = common::runner().name(template, &document, removes_missing);
        assert_eq!(name.unwrap(), wanted);
    }
}

#[test]
fn the_middle_of_a_comparison_runs_once() {
    let document = common::document();
    let template = "{% set c = cycler(1, 9) %}{{ 0 < c.next() < 5 }} {{ c.current }}";
    assert_eq!(text(template, &document).unwrap(), "True 9");
    let template = "{% set l = [1, 2, 3] %}{{ 9 < l.pop() < nope }} {{ l }}";
    assert_eq!(text(template, &document).unwrap(), "False [1, 2]");
    let template = "{% set l = [1, 2, 3] %}{{ 1 < l.pop() <= l.pop() + 1 > l.pop() }} {{ l }}";
    assert_eq!(text(template, &document).unwrap(), "True []");
}

/// The numbers of a database can be infinite, and JSON has no form for them.
#[test]
fn a_document_reaches_the_process_as_it_is() {
    let mut document = common::document();
    let template =
        "{{ custom_fields.F.value }} {{ custom_fields.F.type }} {{ document.added }} {{ added }}";
    for number in [f64::INFINITY, f64::NAN, 0.1 + 0.2, -1e-300, 1e22] {
        document.custom_fields = vec![depaper_file_names::CustomField {
            name: "F".into(),
            kind: "float".into(),
            value: Some(depaper_file_names::CustomValue::Float(number)),
        }];
        let here = text(template, &document).unwrap();
        let there = common::runner().name(template, &document, false).unwrap();
        assert_eq!(here, there);
    }
}
