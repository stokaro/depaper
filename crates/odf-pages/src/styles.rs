//! The styles of a file, and the values that a chain of them has.

use std::collections::HashMap;

use craft_xml::El;

/// More styles based on each other are a mistake, or a circle.
const LONGEST_CHAIN: usize = 64;

/// The styles that one of the two parts of a file can use. The pages in
/// `content.xml` and the master pages in `styles.xml` have automatic styles of
/// their own, often with the same names.
#[derive(Default)]
pub struct Styles<'a> {
    styles: HashMap<(&'a str, &'a str), &'a El>,
    defaults: HashMap<&'a str, &'a El>,
    /// Lists, gradients, pictures, dashes, the ends of lines and others, by the
    /// name of the element and their own.
    others: HashMap<(&'a str, &'a str), &'a El>,
    fonts: HashMap<&'a str, &'a str>,
}

impl<'a> Styles<'a> {
    /// `common` is `styles.xml`, and `own` the part that uses the styles.
    pub fn new(common: Option<&'a El>, own: Option<&'a El>) -> Self {
        let mut styles = Self::default();
        let shared = common.and_then(|part| part.child("office:styles"));
        let automatic = own.and_then(|part| part.child("office:automatic-styles"));
        for part in [common, own].into_iter().flatten() {
            if let Some(fonts) = part.child("office:font-face-decls") {
                for font in fonts.children("style:font-face") {
                    if let (Some(name), Some(family)) =
                        (font.attr("style:name"), font.attr("svg:font-family"))
                    {
                        styles.fonts.insert(name, family);
                    }
                }
            }
        }
        // The page layouts are automatic styles of `styles.xml`.
        let layouts = common.and_then(|part| part.child("office:automatic-styles"));
        let layouts = layouts.into_iter().flat_map(El::elements);
        let layouts = layouts.filter(|style| style.name == "style:page-layout");
        let shared = shared.into_iter().flat_map(El::elements);
        let automatic = automatic.into_iter().flat_map(El::elements);
        for style in shared.chain(layouts).chain(automatic) {
            styles.add(style);
        }
        styles
    }

    fn add(&mut self, style: &'a El) {
        let name = style.attr("style:name").or(style.attr("draw:name"));
        let name = name
            .or(style.attr("table:name"))
            .or(style.attr("text:name"));
        // LibreOffice writes the name of a template for tables like this.
        let is_template = style.name == "table:table-template";
        let name = name.or(style.attr("text:style-name").filter(|_| is_template));
        let family = style.attr("style:family").unwrap_or_default();
        match (style.name.as_str(), name) {
            ("style:default-style", _) => {
                self.defaults.insert(family, style);
            }
            ("style:style", Some(name)) => {
                self.styles.insert((family, name), style);
            }
            (element, Some(name)) => {
                self.others.insert((element, name), style);
            }
            _ => {}
        }
    }

    /// A gradient, a list style and so on.
    pub fn other(&self, element: &str, name: &str) -> Option<&'a El> {
        self.others.get(&(element, name)).copied()
    }

    /// The family of a font that the file has a name for.
    pub fn font(&self, name: &str) -> Option<&'a str> {
        self.fonts.get(name).copied()
    }

    pub fn default_style(&self, family: &str) -> Option<&'a El> {
        self.defaults.get(family).copied()
    }

    /// The style and the ones that it is based on, the most general one first.
    pub fn chain(&self, family: &str, name: &str) -> Vec<&'a El> {
        let mut chain: Vec<&'a El> = Vec::new();
        let mut next = self.styles.get(&(family, name)).copied();
        while let Some(style) = next {
            if chain.len() == LONGEST_CHAIN || chain.iter().any(|known| std::ptr::eq(*known, style))
            {
                break;
            }
            chain.push(style);
            let parent = style.attr("style:parent-style-name");
            next = parent.and_then(|parent| {
                let same = self.styles.get(&(family, parent));
                // The style of a drawn object can be based on one for slides.
                let other = if family == "presentation" {
                    "graphic"
                } else {
                    "presentation"
                };
                let other = matches!(family, "presentation" | "graphic").then_some(other);
                same.or_else(|| self.styles.get(&(other?, parent))).copied()
            });
        }
        chain.reverse();
        chain
    }
}

/// Styles on top of each other. The last one that has a value wins.
#[derive(Clone, Default)]
pub struct Layers<'a>(Vec<&'a El>);

impl<'a> Layers<'a> {
    pub fn extend(&mut self, styles: impl IntoIterator<Item = &'a El>) {
        self.0.extend(styles);
    }

    /// Puts other styles on top.
    pub fn join(&mut self, other: &Self) {
        self.0.extend(&other.0);
    }

    pub fn styles(&self) -> impl DoubleEndedIterator<Item = &'a El> + '_ {
        self.0.iter().copied()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Only the styles above the first ones.
    pub fn above(&self, count: usize) -> Self {
        Self(self.0.get(count..).unwrap_or_default().to_vec())
    }

    /// The elements with the properties of a group, for example
    /// `style:graphic-properties`, the most general one first.
    pub fn groups(&self, group: &'static str) -> impl DoubleEndedIterator<Item = &'a El> + '_ {
        // LibreOffice has a prefix of its own for these in the style of a cell.
        let is_graphic = group == "style:graphic-properties";
        let other = is_graphic.then_some("loext:graphic-properties");
        self.0
            .iter()
            .filter_map(move |style| style.child(group).or_else(|| style.child(other?)))
    }

    pub fn get(&self, group: &'static str, name: &str) -> Option<&'a str> {
        self.groups(group).rev().find_map(|group| group.attr(name))
    }

    /// The value for one side. A style can have it for all sides together, and
    /// that is newer than the one for a side in a style below.
    pub fn side(&self, group: &'static str, name: &str, side: &str) -> Option<&'a str> {
        let own = format!("{name}-{side}");
        self.groups(group)
            .rev()
            .find_map(|group| group.attr(&own).or_else(|| group.attr(name)))
    }

    pub fn graphic(&self, name: &str) -> Option<&'a str> {
        self.get("style:graphic-properties", name)
    }

    /// The list that a style for outlines has inside.
    pub fn list(&self) -> Option<&'a El> {
        let groups = self.groups("style:graphic-properties").rev();
        groups
            .into_iter()
            .find_map(|group| group.child("text:list-style"))
    }

    /// The name of the list style that a style for paragraphs names.
    pub fn list_name(&self) -> Option<&'a str> {
        let mut styles = self.0.iter().rev();
        styles.find_map(|style| style.attr("style:list-style-name"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml::parse;

    fn part(styles: &str) -> El {
        parse(format!("<x><office:styles>{styles}</office:styles></x>").as_bytes()).unwrap()
    }

    #[test]
    fn a_style_has_the_values_of_the_ones_below() {
        let part = part(
            r#"<style:style style:name="a" style:family="graphic">
                <style:graphic-properties draw:fill="none" fo:padding-left="1cm"/></style:style>
               <style:style style:name="b" style:family="graphic" style:parent-style-name="a">
                <style:graphic-properties fo:padding="2cm"/></style:style>"#,
        );
        let styles = Styles::new(Some(&part), None);
        let mut layers = Layers::default();
        layers.extend(styles.chain("graphic", "b"));
        assert_eq!(layers.graphic("draw:fill"), Some("none"));
        let group = "style:graphic-properties";
        assert_eq!(layers.side(group, "fo:padding", "left"), Some("2cm"));
    }

    #[test]
    fn a_template_of_libreoffice_has_a_name() {
        let part =
            part(r#"<table:table-template text:style-name="t"/><draw:hatch text:style-name="h"/>"#);
        let styles = Styles::new(Some(&part), None);
        assert!(styles.other("table:table-template", "t").is_some());
        assert!(styles.other("draw:hatch", "h").is_none());
    }

    #[test]
    fn a_circle_of_styles_has_an_end() {
        let part = part(
            r#"<style:style style:name="a" style:family="text" style:parent-style-name="b"/>
               <style:style style:name="b" style:family="text" style:parent-style-name="a"/>"#,
        );
        let styles = Styles::new(Some(&part), None);
        assert_eq!(styles.chain("text", "a").len(), 2);
    }
}
