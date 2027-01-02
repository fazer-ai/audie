//! The order a person reads the lines in. Text in columns goes down one column and then the next,
//! and a table goes row by row.

use audie_platform::picture::Line;

/// Between two columns there is at least this, in heights of a line.
const GUTTER: f64 = 1.0;
/// The lines of a column of text are longer than this, in letters. The cells of a table are short.
const COLUMN: usize = 14;
/// More space than this, in heights of a line, starts something else below the columns.
const BELOW: f64 = 1.2;

pub(crate) fn in_order(mut lines: Vec<Line>) -> Vec<Line> {
    lines.sort_by(|a, b| a.top.total_cmp(&b.top));
    let mut ordered = Vec::new();
    while let Some(first) = lines.first() {
        if let Some((columns, after)) = columns(&lines) {
            for column in columns {
                ordered.extend(in_order(column));
            }
            lines = after;
            continue;
        }
        let is_in_row = |line: &Line| line == first || is_beside(first, line);
        let (mut row, after) = lines.iter().cloned().partition::<Vec<_>, _>(is_in_row);
        row.sort_by(|a, b| a.left.total_cmp(&b.left));
        ordered.extend(row);
        lines = after;
    }
    ordered
}

fn is_beside(a: &Line, b: &Line) -> bool {
    let shared = (a.top + a.height).min(b.top + b.height) - a.top.max(b.top);
    shared > a.height.min(b.height) / 2.0
}

/// The columns that start at the first of `lines`, which come from top to bottom, and the lines
/// after them. The lines of two columns need not be side by side.
fn columns(lines: &[Line]) -> Option<(Vec<Vec<Line>>, Vec<Line>)> {
    let mut parts: Vec<(f64, f64)> = Vec::new();
    let mut count = 0;
    let mut bottom = f64::MAX;
    for line in lines {
        let with_line = with(&parts, line);
        let is_alone = with_line.len() > 1 && {
            let part = |line: &Line| with_line.iter().position(|part| line.left <= part.1);
            let mut beside = lines.iter().filter(|other| is_beside(line, other));
            beside.all(|other| part(other) == part(line))
        };
        let ends_columns = parts.len() > 1 && with_line.len() < 2;
        if ends_columns || (is_alone && line.top - bottom > line.height * BELOW) {
            break;
        }
        // Lines above the columns are not of them.
        if count > 0 && with_line.len() < 2 {
            return None;
        }
        parts = with_line;
        count += 1;
        bottom = if count == 1 { f64::MIN } else { bottom };
        bottom = bottom.max(line.top + line.height);
    }
    let (inside, after) = lines.split_at_checked(count)?;
    let columns: Vec<Vec<Line>> = parts
        .iter()
        .map(|part| {
            let is_inside = |line: &&Line| line.left >= part.0 && line.left <= part.1;
            inside.iter().filter(is_inside).cloned().collect()
        })
        .collect();
    let is_columns = columns.len() > 1 && columns.iter().all(|column| is_text(column));
    is_columns.then(|| (columns, after.to_vec()))
}

/// What the lines cover from left to right, with one more line.
fn with(parts: &[(f64, f64)], line: &Line) -> Vec<(f64, f64)> {
    let mut whole = (line.left, line.left + line.width);
    let mut others = Vec::new();
    for &part in parts {
        let space = (part.0 - whole.1).max(whole.0 - part.1);
        if space < line.height * GUTTER {
            whole = (whole.0.min(part.0), whole.1.max(part.1));
        } else {
            others.push(part);
        }
    }
    others.push(whole);
    others.sort_by(|a, b| a.0.total_cmp(&b.0));
    others
}

fn is_text(column: &[Line]) -> bool {
    let mut letters: Vec<usize> = column
        .iter()
        .map(|line| line.text.expose().chars().count())
        .collect();
    letters.sort_unstable();
    column.len() > 1 && letters.get(letters.len() / 2).is_some_and(|&n| n > COLUMN)
}

#[cfg(test)]
mod tests {
    use audie_user_text::UserText;

    use super::*;

    fn read(lines: &[(f64, f64, f64, &str)]) -> Vec<String> {
        let lines = lines.iter().map(|&(left, top, width, text)| Line {
            text: UserText::new(text),
            left,
            top,
            width,
            height: 20.0,
            words: Vec::new(),
        });
        let ordered = in_order(lines.collect());
        ordered
            .into_iter()
            .map(|line| line.text.into_exposed())
            .collect()
    }

    #[test]
    fn columns_are_read_one_after_the_other() {
        let read = read(&[
            (0.0, 0.0, 900.0, "Um parágrafo que ocupa a página"),
            (500.0, 61.0, 400.0, "Na segunda coluna o texto"),
            (0.0, 60.0, 400.0, "Na primeira coluna o texto"),
            (0.0, 90.0, 400.0, "fala sobre o começo e"),
            (500.0, 92.0, 400.0, "conta como tudo mudou"),
            (0.0, 120.0, 90.0, "termina."),
            (0.0, 200.0, 300.0, "Uma nota no fim da página"),
        ]);
        assert_eq!(
            read,
            [
                "Um parágrafo que ocupa a página",
                "Na primeira coluna o texto",
                "fala sobre o começo e",
                "termina.",
                "Na segunda coluna o texto",
                "conta como tudo mudou",
                "Uma nota no fim da página",
            ]
        );
    }

    #[test]
    fn three_columns_are_read_too() {
        let read = read(&[
            (0.0, 0.0, 200.0, "primeira coluna, um"),
            (300.0, 0.0, 200.0, "segunda coluna, um"),
            (600.0, 0.0, 200.0, "terceira coluna, um"),
            (0.0, 30.0, 200.0, "primeira coluna, dois"),
            (300.0, 30.0, 200.0, "segunda coluna, dois"),
            (600.0, 30.0, 200.0, "terceira coluna, dois"),
        ]);
        assert_eq!(
            read,
            [
                "primeira coluna, um",
                "primeira coluna, dois",
                "segunda coluna, um",
                "segunda coluna, dois",
                "terceira coluna, um",
                "terceira coluna, dois",
            ]
        );
    }

    #[test]
    fn columns_with_lines_at_other_heights_are_read_too() {
        let read = read(&[
            (0.0, 0.0, 200.0, "primeira coluna, um"),
            (300.0, 14.0, 200.0, "segunda coluna, um"),
            (0.0, 28.0, 200.0, "primeira coluna, dois"),
            (300.0, 42.0, 200.0, "segunda coluna, dois"),
        ]);
        assert_eq!(
            read,
            [
                "primeira coluna, um",
                "primeira coluna, dois",
                "segunda coluna, um",
                "segunda coluna, dois",
            ]
        );
    }

    #[test]
    fn a_table_is_read_row_by_row() {
        let read = read(&[
            (300.0, 1.0, 100.0, "4 lugares"),
            (0.0, 0.0, 100.0, "Mesa"),
            (0.0, 30.0, 100.0, "Cadeira"),
            (300.0, 30.0, 100.0, "Madeira"),
        ]);
        assert_eq!(read, ["Mesa", "4 lugares", "Cadeira", "Madeira"]);
    }

    #[test]
    fn words_apart_in_one_line_stay_together() {
        let read = read(&[
            (200.0, 2.0, 190.0, "de manhã bem cedo"),
            (0.0, 0.0, 190.0, "A reunião começa"),
        ]);
        assert_eq!(read, ["A reunião começa", "de manhã bem cedo"]);
    }
}
