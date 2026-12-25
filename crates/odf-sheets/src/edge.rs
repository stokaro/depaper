//! How far the pages of a sheet go. LibreOffice also prints cells without a value
//! that have lines, for example the empty rows of a form. But programs like to give
//! a million rows the same lines, and then it stops behind the last value.

use std::collections::BTreeSet;

/// LibreOffice prints no more empty cells below each other that look the same.
const MOST_ROWS: u32 = 83;
/// The same for columns.
const MOST_COLUMNS: u32 = 29;
/// Parts of a sheet that this looks at. Behind it, only values count.
const MOST_PARTS: usize = 4_000_000;

/// Empty cells that look the same.
#[derive(Clone, Copy, Debug)]
pub struct Part {
    /// The first and the last one.
    pub rows: (u32, u32),
    pub columns: (u32, u32),
    /// The same number for the same ground and lines.
    pub look: usize,
    pub has_lines: bool,
}

/// Rows of one column that look the same.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Run {
    rows: (u32, u32),
    /// Nothing for cells without a ground and without lines.
    look: Option<usize>,
    has_lines: bool,
}

/// The last row and the last column on the pages. `values` has the last row with a
/// value for each column. The parts come in the order of the file.
pub fn end(parts: &[Part], values: &[Option<u32>]) -> Option<(u32, u32)> {
    let row = values.iter().flatten().max().copied();
    let column = values.iter().rposition(Option::is_some);
    let end = row.zip(column).map(|(row, column)| (row, column as u32));
    with_lines(parts, values, end).or(end)
}

fn with_lines(
    parts: &[Part],
    values: &[Option<u32>],
    end: Option<(u32, u32)>,
) -> Option<(u32, u32)> {
    if !parts.iter().any(|part| part.has_lines) {
        return None;
    }
    // All columns between two starts have the same parts.
    let mut starts: BTreeSet<u32> = (0..=values.len() as u32).collect();
    let sides = parts.iter().map(|part| part.columns);
    starts.extend(sides.flat_map(|(first, last)| [first, last + 1]));
    let starts: Vec<u32> = starts.into_iter().collect();
    let mut inside = vec![Vec::new(); starts.len()];
    let mut count = 0;
    for part in parts {
        let first = starts.partition_point(|start| *start < part.columns.0);
        let last = starts.partition_point(|start| *start <= part.columns.1);
        count += last - first;
        if count > MOST_PARTS {
            return None;
        }
        for column in &mut inside[first..last] {
            column.push(part);
        }
    }

    let (mut row, mut column) = end.unwrap_or_default();
    let mut is_there = end.is_some();
    // The columns behind the last value that look the same as the one before.
    let mut same = 0;
    let mut before: Vec<Run> = Vec::new();
    for (at, inside) in inside.iter().enumerate() {
        let first = starts[at];
        let Some(next) = starts.get(at + 1) else {
            break;
        };
        let value = values.get(first as usize).copied().flatten();
        let runs = runs(inside, value.map_or(0, |row| row + 1));
        let last = last_line(&runs);
        if end.is_none_or(|(_, column)| first > column) {
            same = if at > 0 && runs == before { same } else { 0 } + next - first;
            if same > MOST_COLUMNS {
                break;
            }
            // Lines beside the first row are no form, but often a rest.
            let Some(last) = last.filter(|last| *last > 0 || end.is_none()) else {
                before = runs;
                continue;
            };
            (row, column) = (row.max(last), column.max(next - 1));
            is_there = true;
        } else if let Some(last) = last {
            row = row.max(last);
        }
        before = runs;
    }
    is_there.then_some((row, column))
}

/// The empty cells of a column from this row on, with the ones between the parts.
fn runs(parts: &[&Part], start: u32) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    let mut add = |run: Run| match runs.last_mut() {
        Some(last) if last.look == run.look => last.rows.1 = run.rows.1,
        _ => runs.push(run),
    };
    let mut next = start;
    for part in parts.iter().filter(|part| part.rows.1 >= start) {
        let first = part.rows.0.max(start);
        if first > next {
            add(Run {
                rows: (next, first - 1),
                look: None,
                has_lines: false,
            });
        }
        add(Run {
            rows: (first, part.rows.1),
            look: Some(part.look),
            has_lines: part.has_lines,
        });
        next = part.rows.1 + 1;
    }
    runs
}

fn last_line(runs: &[Run]) -> Option<u32> {
    let short = |run: &&Run| run.rows.1 - run.rows.0 < MOST_ROWS;
    let runs = runs.iter().take_while(short);
    let lines = runs.filter(|run| run.has_lines);
    lines.last().map(|run| run.rows.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(rows: (u32, u32), columns: (u32, u32), look: usize) -> Part {
        Part {
            rows,
            columns,
            look,
            has_lines: true,
        }
    }

    /// One value in the first cell.
    const FIRST: &[Option<u32>] = &[Some(0)];

    #[test]
    fn a_form_keeps_its_empty_rows_and_columns() {
        assert_eq!(end(&[part((1, 83), (0, 0), 1)], FIRST), Some((83, 0)));
        assert_eq!(end(&[part((1, 20), (0, 28), 1)], FIRST), Some((20, 28)));
        assert_eq!(end(&[part((0, 9), (1, 29), 1)], FIRST), Some((9, 29)));
        let next = part((1, 5), (20, 40), 2);
        let both = [part((1, 5), (1, 19), 1), next];
        assert_eq!(end(&both, FIRST), Some((5, 40)));
        assert_eq!(end(&[part((0, 9), (2, 4), 1)], &[]), Some((9, 4)));
    }

    #[test]
    fn a_sheet_ends_before_many_cells_that_look_the_same() {
        assert_eq!(end(&[part((1, 84), (0, 0), 1)], FIRST), Some((0, 0)));
        assert_eq!(end(&[part((0, 9), (1, 30), 1)], FIRST), Some((0, 0)));
        // Two styles with the same look are one run.
        let two = [part((1, 60), (0, 0), 1), part((61, 120), (0, 0), 1)];
        assert_eq!(end(&two, FIRST), Some((0, 0)));
        let behind = [part((1, 10), (0, 0), 1), part((11, 1_048_575), (0, 0), 2)];
        assert_eq!(end(&behind, FIRST), Some((10, 0)));
        // The last row of the sheet, behind a million rows without anything.
        let far = [part((1_048_575, 1_048_575), (0, 0), 1)];
        assert_eq!(end(&far, FIRST), Some((0, 0)));
    }

    #[test]
    fn a_ground_alone_and_lines_beside_one_row_do_not_count() {
        let ground = Part {
            has_lines: false,
            ..part((1, 5), (0, 3), 1)
        };
        assert_eq!(end(&[ground], FIRST), Some((0, 0)));
        assert_eq!(end(&[part((0, 0), (1, 5), 1)], FIRST), Some((0, 0)));
        assert_eq!(end(&[], &[]), None);
    }
}
