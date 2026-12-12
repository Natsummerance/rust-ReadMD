//! Convert Paddle's OTSL to editable Markdown rather than displaying cell tokens.
//! One owner per grid position. Only complete rectangular spans are representable.
use super::invalid;

#[derive(Default)]
struct Cell {
    text: String,
    row: usize,
    col: usize,
    right: usize,
    bottom: usize,
    slots: usize,
}

fn escape_content(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\n' => out.push_str("<br>"),
            '\r' => (),
            '|' | '\\' | '*' | '_' | '[' | ']' | '{' | '}' | '`' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}

pub(super) fn markdown(mut s: &str) -> Result<String, String> {
    const TAGS: [&str; 6] = ["<fcel>", "<ecel>", "<lcel>", "<ucel>", "<xcel>", "<nl>"];
    let mut grid: Vec<Vec<usize>> = Vec::new();
    let mut line: Vec<usize> = Vec::new();
    let mut cells: Vec<Cell> = Vec::new();
    let mut count = 0;
    while !s.is_empty() {
        let tag = TAGS
            .iter()
            .find(|t| s.starts_with(**t))
            .ok_or_else(invalid)?;
        s = &s[tag.len()..];
        let next = s
            .match_indices('<')
            .find(|(i, _)| TAGS.iter().any(|t| s[*i..].starts_with(t)))
            .map_or(s.len(), |(i, _)| i);
        let text = s[..next].trim();
        s = &s[next..];
        if *tag != "<fcel>" && !text.is_empty() {
            return Err(invalid());
        }
        let (row, col) = (grid.len(), line.len());
        if *tag == "<nl>" {
            if col == 0 || grid.first().is_some_and(|r| r.len() != col) {
                return Err(invalid());
            }
            grid.push(std::mem::take(&mut line));
            continue;
        }
        if col >= 512 || row >= 8192 || count >= 65536 {
            return Err(invalid());
        }
        count += 1;
        let above = || {
            grid.last()
                .and_then(|row| row.get(col))
                .copied()
                .ok_or_else(invalid)
        };
        let left = || line.last().copied().ok_or_else(invalid);
        let owner = match *tag {
            "<fcel>" | "<ecel>" => {
                cells.push(Cell {
                    row,
                    col,
                    text: escape_content(text),
                    ..Cell::default()
                });
                cells.len() - 1
            }
            "<lcel>" => left()?,
            "<ucel>" => above()?,
            "<xcel>" if left()? == above()? => left()?,
            _ => return Err(invalid()),
        };
        let cell = &mut cells[owner];
        if (*tag == "<lcel>" && row != cell.row) || (*tag == "<ucel>" && col != cell.col) {
            return Err(invalid());
        }
        cell.slots += 1;
        cell.right = cell.right.max(col);
        cell.bottom = row;
        line.push(owner);
    }
    if !line.is_empty() {
        if grid.first().is_some_and(|r| r.len() != line.len()) {
            return Err(invalid());
        }
        grid.push(line);
    }
    if grid.is_empty() || cells.iter().all(|c| c.text.is_empty()) {
        return Ok(String::new());
    }
    let cols = grid[0].len();
    // Markdown's header cannot extend into the body. If the first row has a
    // vertical span, give the entire original grid a separate, blank header.
    let offset = usize::from(cells.iter().any(|c| c.row == 0 && c.bottom > 0));
    let mut rows = vec![vec![String::new(); cols]; grid.len() + offset];
    for cell in cells {
        let (h, w) = (1 + cell.bottom - cell.row, 1 + cell.right - cell.col);
        if h * w != cell.slots || h > 32 || w > 16 {
            return Err(invalid());
        }
        let mut value = cell.text;
        if h > 1 || w > 1 {
            let mut attrs = Vec::new();
            if h > 1 {
                attrs.push(format!("rowspan={h}"));
            }
            if w > 1 {
                attrs.push(format!("colspan={w}"));
            }
            value.push_str(&format!(" {{{}}}", attrs.join(" ")));
        }
        rows[cell.row + offset][cell.col] = value;
    }
    Ok(crate::ocr::matrix_to_md_table(&rows))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn literals_and_rectangular_merges() {
        assert_eq!(
            markdown("<fcel>A<fcel>B<nl><fcel>a|b<ecel><nl>").unwrap(),
            "| A | B |\n| --- | --- |\n| a\\|b |  |"
        );
        assert_eq!(
            markdown("<fcel>A<lcel><nl><fcel>B<lcel><nl><ucel><xcel><nl>").unwrap(),
            "| A {colspan=2} |  |\n| --- | --- |\n| B {rowspan=2 colspan=2} |  |\n|  |  |"
        );
        assert!(markdown("<fcel>X<nl><ucel><nl>")
            .unwrap()
            .starts_with("|  |\n| --- |\n| X {rowspan=2} |"));
        assert!(!markdown("<fcel><img src=x><nl>").unwrap().contains("<img"));
        assert_eq!(markdown("<ecel><nl>").unwrap(), "");
    }
    #[test]
    fn malformed_spans_never_become_successful_rows() {
        for s in [
            "<lcel><nl>",
            "<ucel>",
            "<fcel>A<nl><fcel>B<ecel>",
            "<fcel>A<lcel><nl><ucel><ecel>",
            "<fcel>A<ecel><nl><ucel><xcel>",
            "<fcel>A<lcel>lost<nl>",
            "plain text",
        ] {
            assert!(markdown(s).is_err(), "{s}");
        }
    }
}
