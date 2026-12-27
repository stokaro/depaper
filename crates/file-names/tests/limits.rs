//! Templates that ask for too much. Each one must end soon, and without much
//! memory: a user writes the template, and the server is there for all users.
//! They run in a child process, as in the server. Most of them use up their
//! steps, and a few reach the limits of the process.

mod common;

use std::time::{Duration, Instant};

use common::runner;
use depaper_file_names::{Error, Runner, text};

/// Far more than a template needs, because the computers of the tests are
/// slow. Without the limits, these templates run for years.
const SOON: Duration = Duration::from_secs(60);

fn name(template: &str) -> Result<String, Error> {
    runner().name(template, &common::document(), false)
}

fn fails(template: &str, reason: &str) {
    let start = Instant::now();
    let error = name(template).unwrap_err();
    assert!(!matches!(error, Error::Process(_)), "{error}");
    let error = error.to_string();
    let shown: String = template.chars().take(200).collect();
    assert!(error.contains(reason), "{shown}: {error}");
    assert!(start.elapsed() < SOON, "{shown}: {:?}", start.elapsed());
}

const TOO_MUCH: &str = "too much time or memory";

#[test]
fn a_large_number_costs_before_the_memory_is_there() {
    for template in [
        "{{ 'a' * 10**9 }}",
        "{{ ([1] * 10**9)|length }}",
        "{{ range(10**9)|length }}",
        "{{ range(-9223372036854775807, 9223372036854775807)|list }}",
        "{{ '%1000000000d' % 1 }}",
        "{{ '%*d' % (10**9, 1) }}",
        "{{ '%.1000000000f' % 1 }}",
        "{{ '%.1000000000d' % 1 }}",
        "{{ '{:1000000000}'.format(1) }}",
        "{{ '{:{w}}'.format('a', w=10**9) }}",
        "{{ '{:.1000000000f}'.format(1) }}",
        "{{ '{:01000000000,}'.format(1) }}",
        "{{ 'a'.center(10**9) }}",
        "{{ 'a'|center(10**9) }}",
        "{{ 'a'.ljust(10**9) }}",
        "{{ 'a'.rjust(10**9) }}",
        "{{ 'a'.zfill(10**9) }}",
        "{{ 'a\\tb'.expandtabs(10**9) }}",
        "{{ 'a'|indent(10**9) }}",
        "{{ {'a': 1}|tojson(10**9) }}",
        "{{ [1]|batch(10**9, 0) }}",
        "{{ [1]|slice(10**9) }}",
        "{{ created|datetime('%1000000000Y') }}",
        "{{ document.created.strftime('%1000000000A') }}",
    ] {
        fails(template, TOO_MUCH);
    }
}

#[test]
fn small_steps_add_up() {
    let grown = "{% set ns = namespace(x='aaaaaaaaaa', l=[1], d={'a': 1}, t=(1, 1)) %}\
        {% for i in range(60) %}";
    for template in [
        "{% for i in range(10**5) %}{% for j in range(10**5) %}{% endfor %}{% endfor %}",
        "{% for i in range(10**5) %}{% set x = 'a' * 10000 %}{% endfor %}",
        "{% for i in range(10**5) %}{{ i in range(1000) }}{% endfor %}",
        "{{ ('a' * 10**6)|replace('a', 'b' * 1000) }}",
        "{{ ('a' * 10**6)|replace('', 'b' * 1000) }}",
        "{{ ('a' * 10**6).join(['x'] * 1000) }}",
        "{{ (['a' * 10**6] * 1000)|join }}",
        "{{ ('{0}' * 100000).format('a' * 1000) }}",
        "{{ created|datetime('%c' * 10**6) }}",
        "{{ range(10**5)|unique }}",
        "{{ ('x' * 10**7)|wordwrap(1) }}",
        "{{ ('x' * 10**7)|list }}",
        "{{ ('x,' * 10**6).split(',') }}",
        &format!("{grown}{{% set ns.x = ns.x ~ ns.x %}}{{% endfor %}}"),
        &format!("{grown}{{% set ns.x = ns.x + ns.x %}}{{% endfor %}}"),
        &format!("{grown}{{% set ns.l = ns.l + ns.l %}}{{% endfor %}}"),
    ] {
        fails(template, TOO_MUCH);
    }
    // A list that holds itself twice, sixty times, is small and has a text
    // without an end.
    for template in ["[ns.l, ns.l]", "(ns.l, ns.l)", "{'a': ns.l, 'b': ns.l}"] {
        fails(
            &format!("{grown}{{% set ns.l = {template} %}}{{% endfor %}}"),
            TOO_MUCH,
        );
    }
    for template in [
        "l",
        "l == l",
        "l|tojson",
        "[l, l]|sort",
        "[l, l]|unique",
        "{l: 1}",
        "'%s' % (l,)",
        "'{}'.format(l)",
        "l ~ ''",
        "loop.changed(l)",
    ] {
        let mut source = "{% macro m(l, n) %}{% if n %}{{ m((l, l), n - 1) }}{% else %}\
            {% for x in [1] %}{{ "
            .to_owned();
        source += template;
        source += " }}{% endfor %}{% endif %}{% endmacro %}{{ m((1, 1), 20) }}";
        assert!(name(&source).is_err(), "{template}");
    }
}

#[test]
fn a_template_is_not_deep() {
    fails(
        "{% macro m() %}{{ m() }}{% endmacro %}{{ m() }}",
        "recursion",
    );
    fails(
        &format!("{{{{ {}1{} }}}}", "(".repeat(5000), ")".repeat(5000)),
        "recursion",
    );
    fails(
        &format!("{{{{ {}1{} }}}}", "[".repeat(5000), "]".repeat(5000)),
        "recursion",
    );
    // The parser has no limit for these, and the stack must be large enough.
    let long = [
        format!("{{{{ {}1 }}}}", "not ".repeat(4000)),
        format!("{{{{ {}1 }}}}", "-".repeat(16000)),
        format!("{{{{ 1{} }}}}", "+1".repeat(8000)),
        format!("{{{{ 1{} }}}}", "|abs".repeat(4000)),
        format!("{{{{ title{} }}}}", ".a".repeat(8000)),
        format!("{{{{ 1{} }}}}", " if 1 else 1".repeat(1300)),
        format!("{{{{ title{} }}}}", "[0]".repeat(5000)),
        format!("{{{{ 1{} }}}}", " and 1".repeat(2600)),
        format!("{{{{ 1{} }}}}", "<2".repeat(8000)),
    ];
    let mut runner = runner();
    for template in &long {
        // Some have a text and some fail, but the process lives.
        let result = runner.name(template, &common::document(), false);
        let error = result.map_or_else(|error| error.to_string(), |_| String::new());
        assert!(!error.contains(TOO_MUCH), "{template}: {error}");
        let _ = runner.try_out(template);
    }
    for value in ["[ns.x]", "cycler(ns.x)", "joiner(ns.x)"] {
        let deep = "{% set ns = namespace(x=[]) %}{% for i in range(20000) %}{% set ns.x = ";
        let deep = format!("{deep}{value} %}}{{% endfor %}}");
        fails(&deep, "too many lists inside each other");
    }
    // Each new list goes into the last one, so no step sees how deep it is.
    let deep = "{% set all = [] %}{% set ns = namespace(last=all) %}\
        {% for i in range(20000) %}{% set new = [] %}{% set _ = ns.last.append(new) %}\
        {% set ns.last = new %}{% endfor %}";
    assert_eq!(name(&format!("{deep}x")).unwrap(), "x");
    fails(
        &format!("{deep}{{{{ all }}}}"),
        "too many lists inside each other",
    );
}

#[test]
fn a_namespace_is_never_inside_itself() {
    for value in [
        "ns",
        "[ns]",
        "{'a': ns}",
        "cycler(ns)",
        "joiner(ns)",
        "namespace(a=ns)",
    ] {
        let template = format!("{{% set ns = namespace() %}}{{% set ns.x = {value} %}}");
        fails(&template, "a namespace or a loop cannot be inside");
    }
    let template = "{% set ns = namespace() %}{% for x in [ns] %}{% set ns.x = loop %}{% endfor %}";
    fails(template, "a namespace or a loop cannot be inside");
}

/// A value that holds itself would stay in the memory after the template.
#[test]
fn a_list_is_never_inside_itself() {
    for change in [
        "l.append(l)",
        "l.append([l])",
        "l.append((1, l))",
        "l.append({'a': l})",
        "l.append(cycler(l))",
        "l.append(joiner(l))",
        "l.extend([l])",
        "l.insert(0, l)",
        "l[0].append(l)",
        "l[1].setdefault('b', l)",
        "l[1].setdefault('b', l[1])",
    ] {
        let template = format!("{{% set l = [[], {{'a': 1}}] %}}{{{{ {change} }}}}");
        fails(&template, "cannot be inside itself");
    }
    let template = "{% set l = [] %}{% for x in [1] %}{{ l.append(loop) }}{% endfor %}";
    fails(template, "a namespace or a loop cannot be inside");
}

#[test]
fn a_change_of_a_list_costs_too() {
    for template in [
        "{% set l = [1] %}{% for x in l %}{{ l.append(x) }}{% endfor %}",
        "{% set l = [1] %}{% for i in range(60) %}{{ l.extend(l) }}{% endfor %}",
        "{% set l = range(10**5)|list %}{% for i in range(10**5) %}{{ l.insert(0, 1) }}{% endfor %}",
        "{% set l = range(10**5)|list %}{% for i in range(10**5) %}{{ l.pop(0) }}{% endfor %}",
        "{% set l = range(10**5)|list %}{% for i in range(10**5) %}{{ l.reverse() }}{% endfor %}",
        "{% set l = range(10**5)|list %}{% for i in range(10**5) %}{{ l.sort() }}{% endfor %}",
        "{% set l = range(10**5)|list %}{% for i in range(10**5) %}{{ l.remove(99999 - i) }}{% endfor %}",
        "{% set d = {} %}{% for i in range(10**5) %}{{ d.setdefault(i, i) }}{% endfor %}",
    ] {
        fails(template, TOO_MUCH);
    }
}

#[test]
fn the_source_and_the_text_have_a_limit() {
    fails(&"a".repeat(20_000), "the template is too long");
    fails("{{ 'a' * 100000 }}", "the text is too long");
    assert!(runner().try_out(&"a".repeat(20_000)).is_err());
    let title = "{{ title }}".repeat(500);
    assert!(text(&title, &common::document()).is_ok());
}

#[test]
fn numbers_have_128_bits() {
    let largest = "{{ 2 ** 126 + (2 ** 126 - 1) }}";
    assert_eq!(name(largest).unwrap(), i128::MAX.to_string());
    for template in [
        "{{ 2 ** 127 }}",
        "{{ 2 ** (10**9) }}",
        "{{ 9 ** 9 ** 9 }}",
        "{{ 10**20 * 10**20 }}",
        "{{ -(-(2 ** 126) - 2 ** 126) }}",
        "{{ (-(2 ** 126) - 2 ** 126) // -1 }}",
        "{{ (-(2 ** 126) - 2 ** 126)|abs }}",
        "{{ 1e300|int }}",
        "{{ '%d' % 1e300 }}",
        "{{ (2 ** 126 + (2 ** 126 - 1))|round(-38) }}",
    ] {
        fails(template, "too large");
    }
}

/// Each part of a comparison counts once, however deep it is.
#[test]
fn a_long_comparison_is_a_small_template() {
    let mut deep = "1".to_owned();
    for _ in 0..60 {
        deep = format!("(0 <= {deep} <= 1)");
    }
    assert_eq!(name(&format!("{{{{ {deep} }}}}")).unwrap(), "True");
}

/// Work that one call can hide: the arguments, long keys, and many characters.
#[test]
fn one_call_pays_for_all_that_it_gets() {
    for template in [
        "{% set t = ('a' * 10**6,) * 3000 %}{% for i in range(10**5) %}{{ 'b'.startswith(t) }}{% endfor %}",
        "{% set c = ('ab' * 10**5) %}{% for i in range(10**5) %}{{ c.strip(c) }}{% endfor %}",
        "{% set k = 'k' * 10**6 %}{% for i in range(10**5) %}{% set d = {k: i} %}{{ d[k] }}{% endfor %}",
        "{% set l = [{'a': 'x' * 10**6}] * 10**4 %}\
         {% for i in range(10**4) %}{{ (l|sort(attribute='a'))|length }}{% endfor %}",
        "{% set x = 'x' * 10**6 %}{% for i in range(10**5) %}{{ '{0!s:.1}'.format(x) }}{% endfor %}",
    ] {
        fails(template, TOO_MUCH);
    }
}

/// The steps do not see how much memory this needs, or how long it takes. So
/// the system ends the process, and the runner goes on with the next template.
#[test]
fn a_process_that_needs_too_much_ends_only_its_template() {
    let (mut runner, mut document) = (runner(), common::document());
    document.title = "Letter".into();
    let slow = "{{ range(10**5)|unique }}";
    // Only the Linux child has a memory limit. Elsewhere exercise the time limit alone.
    #[cfg(target_os = "linux")]
    let large = "{% set x = 'a' * 10**6 %}{% set y = 'b' * 10**6 %}{{ x|replace('a', y) }}";
    #[cfg(target_os = "linux")]
    let templates = [large, slow, large];
    #[cfg(not(target_os = "linux"))]
    let templates = [slow];
    for template in templates {
        assert_eq!(
            runner.name("{{ title }}", &document, false).unwrap(),
            "Letter"
        );
        let start = Instant::now();
        let result = runner.name(template, &document, false);
        println!("{result:?} after {:?}", start.elapsed());
        #[cfg(not(target_os = "linux"))]
        assert!(result.unwrap_err().to_string().contains(TOO_MUCH));
        assert!(start.elapsed() < SOON);
    }
    #[cfg(target_os = "linux")]
    {
        let error = runner
            .name(large, &document, false)
            .unwrap_err()
            .to_string();
        assert!(error.contains("its limit of 256 MB of memory"), "{error}");
    }
    assert_eq!(
        runner.name("{{ title }}", &document, false).unwrap(),
        "Letter"
    );
}

#[test]
fn a_long_text_of_a_document_has_its_place() {
    let mut document = common::document();
    document.content = Some("\u{1}ü \n".repeat(2_000_000));
    let mut runner = runner();
    let first = runner.name("{{ document.content[1:2] }}", &document, false);
    assert_eq!(first.unwrap(), "ü");
    document.content = None;
    let without = runner.name("{{ document.content }}", &document, false);
    let error = without.unwrap_err().to_string();
    assert!(error.contains("text of the document is missing"), "{error}");
}

#[test]
fn a_program_that_does_not_run_is_not_the_fault_of_a_template() {
    let mut runner = Runner::new("/nowhere/depaper".into());
    let result = runner.name("{{ title }}", &common::document(), false);
    assert!(matches!(result, Err(Error::Process(_))), "{result:?}");
}
