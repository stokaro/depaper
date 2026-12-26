//! Colors that depend on the values of cells.
//!
//! LibreOffice writes them in a part of its own. Older files and other programs
//! have them only in the styles of cells.

use craft_odf::style::Map;
use craft_odf::units;
use craft_xml::El;
use gridcraft_core::{CellRef, MAX_COLS, MAX_ROWS, RangeRef};
use gridcraft_model::{CfOperator, CfRule, CfValueKind, Color, CondFormat, Style};

use crate::address;
use crate::looks::Looks;

/// One GridCraft rule for each condition. False if one of them is not known here.
pub fn read(element: &El, looks: &Looks, found: &mut Vec<CondFormat>) -> bool {
    let target = element.attr("calcext:target-range-address");
    let ranges = address::ranges(target.unwrap_or_default());
    if ranges.is_empty() {
        return false;
    }
    let mut is_known = true;
    for part in element.elements() {
        let shift = shift(part.attr("calcext:base-cell-address"), &ranges);
        let rule = match part.name.as_str() {
            "calcext:condition" => {
                let style = part.attr("calcext:apply-style-name");
                let style = looks.change(style.unwrap_or_default());
                condition(part.attr("calcext:value").unwrap_or_default(), style, shift)
            }
            "calcext:date-is" => {
                let style = part.attr("calcext:style").unwrap_or_default();
                period(part.attr("calcext:date").unwrap_or_default()).map(|period| {
                    CfRule::TimePeriod {
                        period: period.to_owned(),
                        style: Box::new(looks.change(style)),
                    }
                })
            }
            "calcext:color-scale" => scale(part),
            "calcext:data-bar" => bar(part),
            "calcext:icon-set" => icons(part),
            _ => None,
        };
        is_known &= rule.is_some();
        found.extend(rule.map(|rule| CondFormat {
            ranges: ranges.clone(),
            rule,
            priority: found.len() as u32 + 1,
            // The first condition that is true decides.
            stop_if_true: true,
        }));
    }
    is_known
}

/// The rules in the style of cells, for the ranges that have this style.
pub fn of_style(
    maps: &[Map],
    ranges: &[RangeRef],
    looks: &Looks,
    found: &mut Vec<CondFormat>,
) -> bool {
    let mut is_known = true;
    for map in maps {
        let shift = shift(map.base_cell.as_deref(), ranges);
        let rule = condition(&map.condition, looks.change(&map.apply), shift);
        is_known &= rule.is_some();
        found.extend(rule.map(|rule| CondFormat {
            ranges: ranges.to_vec(),
            rule,
            priority: found.len() as u32 + 1,
            stop_if_true: true,
        }));
    }
    is_known
}

/// A condition names other cells as its base cell sees them. GridCraft takes the
/// first row and the first column of all ranges for it. This is the way between
/// the two, in rows and columns.
fn shift(base: Option<&str>, ranges: &[RangeRef]) -> (i64, i64) {
    let base = base.and_then(address::range).map(|(_, base)| base.start);
    let first = RangeRef::top_left(ranges);
    let (Some(base), Some(first)) = (base, first) else {
        return (0, 0);
    };
    (
        i64::from(first.row) - i64::from(base.row),
        i64::from(first.col) - i64::from(base.col),
    )
}

/// The conditions of LibreOffice, for example `between(1,2)` and `>5`.
fn condition(text: &str, style: Style, shift: (i64, i64)) -> Option<CfRule> {
    let style = Box::new(style);
    let formula = |text: &str| formula(text, shift);
    let text = text.trim();
    let text = text.strip_prefix("of:").unwrap_or(text);
    // The older form.
    let text = text.strip_prefix("cell-content()").unwrap_or(text);
    let (name, inner) = match text.split_once('(') {
        Some((name, rest)) if !name.contains(['=', '<', '>', '"']) => {
            (name.trim(), rest.strip_suffix(')')?)
        }
        _ => (text, ""),
    };
    let text_of = |inner: &str| {
        let inner = inner.trim().strip_prefix('"')?.strip_suffix('"')?;
        Some(inner.replace("\"\"", "\""))
    };
    let rank = || inner.trim().parse().ok();
    let top = |bottom, percent, rank| CfRule::Top10 {
        bottom,
        percent,
        rank,
        style: style.clone(),
    };
    let average = |below, equal| CfRule::AboveAverage {
        below,
        equal,
        std_dev: 0,
        style: style.clone(),
    };
    Some(match name {
        "formula-is" | "is-true-formula" => CfRule::Expression {
            formula: formula(inner)?,
            style,
        },
        "between" | "not-between" | "cell-content-is-between" | "cell-content-is-not-between" => {
            let (first, second) = split(inner)?;
            CfRule::CellIs {
                op: if name.contains("not") {
                    CfOperator::NotBetween
                } else {
                    CfOperator::Between
                },
                a: formula(first)?,
                b: Some(formula(second)?),
                style,
            }
        }
        "duplicate" => CfRule::Duplicate { style },
        "unique" => CfRule::Unique { style },
        "top-elements" => top(false, false, rank()?),
        "bottom-elements" => top(true, false, rank()?),
        "top-percent" => top(false, true, rank()?),
        "bottom-percent" => top(true, true, rank()?),
        "above-average" => average(false, false),
        "below-average" => average(true, false),
        "above-equal-average" => average(false, true),
        "below-equal-average" => average(true, true),
        "is-error" => CfRule::Errors { style },
        "is-no-error" => CfRule::NoErrors { style },
        "begins-with" => CfRule::BeginsWith {
            text: text_of(inner)?,
            style,
        },
        "ends-with" => CfRule::EndsWith {
            text: text_of(inner)?,
            style,
        },
        "contains-text" => CfRule::ContainsText {
            text: text_of(inner)?,
            style,
        },
        "not-contains-text" => CfRule::NotContainsText {
            text: text_of(inner)?,
            style,
        },
        _ => {
            const SIGNS: [(&str, CfOperator); 6] = [
                ("!=", CfOperator::NotEqual),
                ("<=", CfOperator::LessOrEqual),
                (">=", CfOperator::GreaterOrEqual),
                ("=", CfOperator::Equal),
                ("<", CfOperator::Less),
                (">", CfOperator::Greater),
            ];
            let mut signs = SIGNS.into_iter();
            let (op, value) = signs.find_map(|(sign, op)| Some((op, text.strip_prefix(sign)?)))?;
            CfRule::CellIs {
                op,
                a: formula(value)?,
                b: None,
                style,
            }
        }
    })
}

/// Two values with a comma or a semicolon between them.
fn split(text: &str) -> Option<(&str, &str)> {
    let (mut depth, mut is_text) = (0_i32, false);
    for (at, letter) in text.char_indices() {
        match letter {
            '"' => is_text = !is_text,
            '(' | '[' | '{' if !is_text => depth += 1,
            ')' | ']' | '}' if !is_text => depth -= 1,
            ',' | ';' if !is_text && depth == 0 => {
                return Some((&text[..at], &text[at + 1..]));
            }
            _ => {}
        }
    }
    None
}

/// `of:=SUM([.$A1:.B2];1)` as `SUM($A1:B2,1)`. Nothing if a cell of another
/// sheet or of another file is in it.
fn formula(text: &str, shift: (i64, i64)) -> Option<String> {
    let text = text.trim();
    let text = text.strip_prefix("of:").unwrap_or(text);
    let text = text.strip_prefix('=').unwrap_or(text);
    let mut done = String::new();
    let mut rest = text;
    let mut is_text = false;
    while let Some(letter) = rest.chars().next() {
        let next = &rest[letter.len_utf8()..];
        match letter {
            '"' => {
                is_text = !is_text;
                done.push(letter);
            }
            '[' if !is_text => {
                let (inner, after) = next.split_once(']')?;
                let mut parts = inner.split(':');
                let place = |text: &str| shifted(text.strip_prefix('.')?, shift);
                done += &place(parts.next()?)?;
                if let Some(end) = parts.next() {
                    done.push(':');
                    done += &place(end)?;
                }
                rest = after;
                continue;
            }
            ';' if !is_text => done.push(','),
            // Rows of a list, and a cell of another sheet.
            '|' | '\'' if !is_text => return None,
            _ => done.push(letter),
        }
        rest = next;
    }
    (!is_text && !done.is_empty()).then_some(done)
}

/// `$A1`, as another cell sees it. Nothing if it is no cell, or behind the sides
/// of the sheet.
fn shifted(text: &str, (rows, columns): (i64, i64)) -> Option<String> {
    let place = CellRef::parse(&text.replace('$', "")).filter(CellRef::is_valid)?;
    let has_column = text.starts_with('$');
    let has_row = text.get(1..)?.contains('$');
    let moved = |at: u32, by: i64, is_fixed: bool, most: u32| {
        let at = i64::from(at) + if is_fixed { 0 } else { by };
        u32::try_from(at).ok().filter(|at| *at < most)
    };
    let place = CellRef::new(
        moved(place.row, rows, has_row, MAX_ROWS)?,
        moved(place.col, columns, has_column, MAX_COLS)?,
    );
    let name = place.a1();
    let digits = name.find(|letter: char| letter.is_ascii_digit())?;
    let sign = |is_fixed: bool| if is_fixed { "$" } else { "" };
    Some(format!(
        "{}{}{}{}",
        sign(has_column),
        &name[..digits],
        sign(has_row),
        &name[digits..]
    ))
}

fn period(name: &str) -> Option<&'static str> {
    Some(match name {
        "today" => "today",
        "yesterday" => "yesterday",
        "tomorrow" => "tomorrow",
        "last-7-days" => "last7Days",
        "this-week" => "thisWeek",
        "last-week" => "lastWeek",
        "next-week" => "nextWeek",
        "this-month" => "thisMonth",
        "last-month" => "lastMonth",
        "next-month" => "nextMonth",
        _ => return None,
    })
}

/// A limit of a scale, of bars or of small pictures.
fn limit(entry: &El) -> Option<CfValueKind> {
    let value = entry.attr("calcext:value").unwrap_or_default();
    let number = || value.trim().parse().ok().filter(|it: &f64| it.is_finite());
    Some(match entry.attr("calcext:type")? {
        "minimum" | "auto-minimum" => CfValueKind::Min,
        "maximum" | "auto-maximum" => CfValueKind::Max,
        "number" => CfValueKind::Number(number()?),
        "percent" => CfValueKind::Percent(number()?),
        "percentile" => CfValueKind::Percentile(number()?),
        "formula" => CfValueKind::Formula(formula(value, (0, 0))?),
        _ => return None,
    })
}

fn color(element: &El, name: &str) -> Option<Color> {
    element.attr(name).and_then(units::rgb).map(Color::Rgb)
}

fn scale(element: &El) -> Option<CfRule> {
    let entries = element.children("calcext:color-scale-entry");
    let stops = entries.map(|entry| Some((limit(entry)?, color(entry, "calcext:color")?)));
    let stops: Vec<_> = stops.collect::<Option<_>>()?;
    matches!(stops.len(), 2 | 3).then_some(CfRule::ColorScale { stops })
}

fn bar(element: &El) -> Option<CfRule> {
    let entries = element.elements();
    let mut entries = entries.filter(|it| {
        matches!(
            it.name.as_str(),
            "calcext:formatting-entry" | "calcext:data-bar-entry"
        )
    });
    Some(CfRule::DataBar {
        min: limit(entries.next()?)?,
        max: limit(entries.next()?)?,
        color: color(element, "calcext:positive-color")?,
        gradient: element.attr("calcext:gradient") != Some("false"),
        show_value: element.attr("calcext:show-value") != Some("false"),
    })
}

fn icons(element: &El) -> Option<CfRule> {
    let entries = element.elements().map(limit);
    Some(CfRule::IconSet {
        set: element.attr("calcext:icon-set-type")?.to_owned(),
        thresholds: entries.collect::<Option<_>>()?,
        reverse: false,
        show_value: element.attr("calcext:show-value") != Some("false"),
    })
}

/// Whether the result depends on other cells than the one that it colors.
pub fn reads_others(rule: &CfRule) -> bool {
    let has_place = |formula: &&String| {
        let mut letters = formula.chars().peekable();
        while let Some(letter) = letters.next() {
            if letter.is_ascii_alphabetic()
                && letters
                    .peek()
                    .is_some_and(|it| it.is_ascii_digit() || *it == '$')
            {
                return true;
            }
        }
        false
    };
    rule.formulas().iter().any(has_place)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_formula_has_the_form_of_the_other_program() {
        let read = |text: &str| formula(text, (0, 0)).unwrap_or_default();
        assert_eq!(read("of:=SUM([.$A1:.B2];1)"), "SUM($A1:B2,1)");
        assert_eq!(read("[.A1]=\"a;b[c]\""), "A1=\"a;b[c]\"");
        assert_eq!(read("5"), "5");
        assert_eq!(read("[$Other.A1]>1"), "");
        assert_eq!(read("[.A1"), "");
        assert_eq!(read(""), "");
        // Two rows down and one column to the right.
        let moved = formula("[.A1]+[.$A1]+[.A$1]+[.$A$1:.B2]", (2, 1));
        assert_eq!(moved.as_deref(), Some("B3+$A3+B$1+$A$1:C4"));
        assert_eq!(formula("[.A1]", (-1, 0)), None);
    }

    #[test]
    fn conditions_become_rules() {
        let read = |text: &str| condition(text, Style::default(), (0, 0));
        let is = |text: &str| match read(text) {
            Some(CfRule::CellIs { op, a, b, .. }) => Some((op, a, b)),
            _ => None,
        };
        let one = Some((CfOperator::GreaterOrEqual, "5".to_owned(), None));
        assert_eq!(is(">=5"), one);
        assert_eq!(is("cell-content()>=5"), one);
        let two = Some((CfOperator::Between, "1".into(), Some("MAX(2,3)".into())));
        assert_eq!(is("between(1,MAX(2;3))"), two);
        assert_eq!(is("cell-content-is-between(1,MAX(2;3))"), two);
        assert!(matches!(
            read("contains-text(\"a\"\"b\")"),
            Some(CfRule::ContainsText { text, .. }) if text == "a\"b"
        ));
        assert!(matches!(
            read("top-percent(10)"),
            Some(CfRule::Top10 {
                bottom: false,
                percent: true,
                rank: 10,
                ..
            })
        ));
        assert!(read("something-new(1)").is_none());
        assert!(read("").is_none());
    }
}
