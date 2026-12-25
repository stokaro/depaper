//! Formulas. They stand on the page as one line, for example `a^2+b^2=c^2`.

use craft_math::mathml;

/// Nothing if the part is not a formula, or an empty one.
pub fn line(content: &[u8]) -> Option<String> {
    let root = crate::xml::read(content).root?;
    if root.name.rsplit(':').next() != Some("math") {
        return None;
    }
    let math = mathml::parse(std::str::from_utf8(content).ok()?)?;
    mathml::read(&math).map(|(line, _)| line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fraction_keeps_its_line() {
        let math = |inside: &str| {
            let math = "http://www.w3.org/1998/Math/MathML";
            line(
                format!(r#"<math xmlns="{math}"><semantics>{inside}</semantics></math>"#)
                    .as_bytes(),
            )
        };
        let half = math("<mrow><mfrac><mi>a</mi><mi>b</mi></mfrac></mrow>");
        assert_eq!(half.as_deref(), Some("a/b"));
        assert_eq!(math(""), None);
        assert_eq!(line(b"<office:document-content/>"), None);
    }
}
