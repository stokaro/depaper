//! The older form of a template, with single braces: `{title}`.

use std::borrow::Cow;

/// Writes `{title}` as `{{ title }}`. A text with spaces, as in `{ title }`,
/// is no name and stays.
#[must_use]
pub fn modern(template: &str) -> Cow<'_, str> {
    let mut result = String::new();
    // Everything before this place is in the result.
    let mut done = 0;
    let mut place = 0;
    while let Some(found) = template[place..].find('{') {
        let start = place + found;
        let name = &template[start + 1..];
        let end = name.find(|c: char| c != '_' && !c.is_alphanumeric());
        let after = end.map_or("", |end| &name[end..]);
        let is_single = !template[..start].ends_with('{') && !after.starts_with("}}");
        place = start + 1;
        if let Some(end) = end.filter(|_| is_single && after.starts_with('}')) {
            result += &template[done..start];
            result += "{{ ";
            result += &name[..end];
            result += " }}";
            done = start + end + 2;
            place = done;
        }
    }
    if done == 0 {
        return template.into();
    }
    result += &template[done..];
    result.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Observed with paperless-ngx v3.6.3, which gives the new form back after
    /// a storage path is saved.
    #[test]
    fn single_braces_become_double_ones() {
        for (old, new) in [
            ("{title}/{correspondent}", "{{ title }}/{{ correspondent }}"),
            ("{{title}}/{asn}", "{{title}}/{{ asn }}"),
            ("{title}{{ title }}", "{{ title }}{{ title }}"),
            ("{{ title}}{title}}{title}", "{{ title}}{title}}{{ title }}"),
            (
                "{% if title %}{title}{% endif %}",
                "{% if title %}{{ title }}{% endif %}",
            ),
            (
                "{%- if title -%}{asn}{%- endif -%}",
                "{%- if title -%}{{ asn }}{%- endif -%}",
            ),
            ("%{title}%#{title}", "%{{ title }}%#{{ title }}"),
            ("{title}\n/x", "{{ title }}\n/x"),
            ("{title}{", "{{ title }}{"),
            (
                "{{ '{0}-{}'.format(1) }}",
                "{{ '{{ 0 }}-{{  }}'.format(1) }}",
            ),
            ("{{ \"{title}\" }}", "{{ \"{{ title }}\" }}"),
        ] {
            assert_eq!(modern(old), new);
        }
        for same in [
            "",
            "{ title }",
            "{ title}",
            "{title }",
            "{\ntitle}",
            "{title}}",
            "x{title}}y",
            "{title!r}",
            "{title:>5}",
            "{title[0]}",
            "{document.title}",
            "{created-year}",
            "{{ title }}",
            "{{title}}",
            "{%if title%}x{%endif%}",
            "{#title#}",
            "{{ '{:03}'.format(7) }}",
            "{{ {'a': 1}['a'] }}",
        ] {
            assert_eq!(modern(same), same);
        }
    }
}
