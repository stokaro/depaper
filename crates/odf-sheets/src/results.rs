//! Formulas whose result is missing in the file.

/// What the formula of a cell without a value can tell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Missing {
    /// It gives a number or a truth value, and a program writes both.
    Surely,
    /// It can also give an empty text. LibreOffice writes that in the same way.
    Maybe,
}

/// These never give a text.
const NUMBERS: [&str; 58] = [
    "ABS",
    "AND",
    "AVERAGE",
    "AVERAGEA",
    "AVERAGEIF",
    "AVERAGEIFS",
    "CEILING",
    "COLUMN",
    "COLUMNS",
    "COUNT",
    "COUNTA",
    "COUNTBLANK",
    "COUNTIF",
    "COUNTIFS",
    "DATE",
    "DAY",
    "DAYS",
    "EXP",
    "FALSE",
    "FLOOR",
    "HOUR",
    "INT",
    "ISBLANK",
    "ISERROR",
    "ISNUMBER",
    "LEN",
    "LN",
    "LOG",
    "LOG10",
    "MATCH",
    "MAX",
    "MEDIAN",
    "MIN",
    "MINUTE",
    "MOD",
    "MONTH",
    "NOT",
    "NOW",
    "OR",
    "PI",
    "POWER",
    "PRODUCT",
    "RAND",
    "RANK",
    "ROUND",
    "ROUNDDOWN",
    "ROUNDUP",
    "ROW",
    "ROWS",
    "SQRT",
    "STDEV",
    "SUBTOTAL",
    "SUM",
    "SUMIF",
    "SUMIFS",
    "SUMPRODUCT",
    "TODAY",
    "TRUE",
];

/// Only the outermost level counts: `1+LEFT([.A1];1)` is a number.
pub fn missing(formula: &str) -> Missing {
    let (_, text) = formula.split_once('=').unwrap_or(("", formula));
    // A plus sign before a text changes nothing.
    let text = text.trim_start_matches([' ', '=', '+']).trim_end();
    let (mut depth, mut open) = (0_usize, None);
    let (mut is_joined, mut is_calculated, mut is_compared) = (false, false, false);
    let mut letters = text.char_indices();
    while let Some((at, letter)) = letters.next() {
        match letter {
            '"' | '\'' => {
                letters.by_ref().find(|(_, next)| *next == letter);
            }
            // The name of a sheet can have any sign in it.
            '[' => {
                let mut is_name = false;
                letters.by_ref().find(|(_, next)| {
                    is_name ^= *next == '\'';
                    *next == ']' && !is_name
                });
            }
            '(' | '{' => {
                if depth == 0 && open.is_none() {
                    open = Some(at);
                }
                depth += 1;
            }
            ')' | '}' => depth = depth.saturating_sub(1),
            _ if depth > 0 => {}
            '&' => is_joined = true,
            '=' | '<' | '>' => is_compared = true,
            '+' | '-' | '*' | '/' | '^' | '%' => is_calculated = true,
            _ => {}
        }
    }
    // A comparison comes last, and the sign that joins texts before it.
    let name = open.map_or("", |open| text[..open].trim());
    let is_number = || NUMBERS.iter().any(|it| it.eq_ignore_ascii_case(name));
    if is_compared || !is_joined && (is_calculated || is_number()) {
        Missing::Surely
    } else {
        Missing::Maybe
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_calculation_never_gives_an_empty_text() {
        for sure in [
            "of:=1+1",
            "of:=(1+GDR)^-[.D1]",
            "of:=SUM([.C1:.C2])",
            "of:=sum ([.C1:.C2])",
            "oooc:=-[.A1]",
            "=[.A1]%",
            "of:=[.A1]=\"\"",
            "of:=[.A1]&\"\"=\"x\"",
            "of:=LEN(\"a&b\")",
            "of:=1+LEFT(\"\";1)",
            "msoxl:=TRUE()",
        ] {
            assert_eq!(missing(sure), Missing::Surely, "{sure}");
        }
        for unsure in [
            "",
            "of:=[.A1]",
            "of:=+[.A1]",
            "of:=['a-b]+c'.A1]",
            "of:=IF(1;\"\";\"x\")",
            "of:=IF([.A1]=1;[.A1]*2;\"\")",
            "of:=[.A1]+1&\"\"",
            "of:=\"a-b\"",
            "of:=TRIM([.B16])",
            "of:=SUMMARY([.B16])",
            "of:=(((",
            "of:=[",
        ] {
            assert_eq!(missing(unsure), Missing::Maybe, "{unsure}");
        }
    }
}
