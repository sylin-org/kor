use super::{HEIGHT, INK, MARGIN, RenderError, RgbaImage, SPAN, fill};

// Each row of this display alphabet has five cells, most significant first.
fn glyph(c: char) -> Option<[u8; 7]> {
    Some(match c.to_ascii_uppercase() {
        'A' => [14, 17, 17, 31, 17, 17, 17],
        'B' => [30, 17, 17, 30, 17, 17, 30],
        'C' => [15, 16, 16, 16, 16, 16, 15],
        'D' => [28, 18, 17, 17, 17, 18, 28],
        'E' => [31, 16, 16, 30, 16, 16, 31],
        'F' => [31, 16, 16, 30, 16, 16, 16],
        'G' => [15, 16, 16, 23, 17, 17, 15],
        'H' => [17, 17, 17, 31, 17, 17, 17],
        'I' => [14, 4, 4, 4, 4, 4, 14],
        'J' => [7, 2, 2, 2, 2, 18, 12],
        'K' => [17, 18, 20, 24, 20, 18, 17],
        'L' => [16, 16, 16, 16, 16, 16, 31],
        'M' => [17, 27, 21, 21, 17, 17, 17],
        'N' => [17, 25, 25, 21, 19, 19, 17],
        'O' => [14, 17, 17, 17, 17, 17, 14],
        'P' => [30, 17, 17, 30, 16, 16, 16],
        'Q' => [14, 17, 17, 17, 21, 18, 13],
        'R' => [30, 17, 17, 30, 20, 18, 17],
        'S' => [15, 16, 16, 14, 1, 1, 30],
        'T' => [31, 4, 4, 4, 4, 4, 4],
        'U' => [17, 17, 17, 17, 17, 17, 14],
        'V' => [17, 17, 17, 17, 10, 10, 4],
        'W' => [17, 17, 17, 21, 21, 27, 17],
        'X' => [17, 17, 10, 4, 10, 17, 17],
        'Y' => [17, 17, 10, 4, 4, 4, 4],
        'Z' => [31, 1, 2, 4, 8, 16, 31],
        '0' => [14, 17, 19, 21, 25, 17, 14],
        '1' => [4, 12, 20, 4, 4, 4, 31],
        '2' => [30, 1, 1, 14, 16, 16, 31],
        '3' => [30, 1, 1, 14, 1, 1, 30],
        '4' => [2, 6, 10, 18, 31, 2, 2],
        '5' => [31, 16, 16, 30, 1, 1, 30],
        '6' => [14, 16, 16, 30, 17, 17, 14],
        '7' => [31, 1, 2, 4, 8, 8, 8],
        '8' => [14, 17, 17, 14, 17, 17, 14],
        '9' => [14, 17, 17, 15, 1, 1, 14],
        ' ' => [0; 7],
        '.' => [0, 0, 0, 0, 0, 12, 12],
        ',' => [0, 0, 0, 0, 6, 4, 8],
        '!' => [4, 4, 4, 4, 4, 0, 4],
        '?' => [14, 17, 1, 2, 4, 0, 4],
        ':' => [0, 4, 4, 0, 4, 4, 0],
        '\'' => [4, 4, 8, 0, 0, 0, 0],
        '-' => [0, 0, 0, 31, 0, 0, 0],
        '+' => [0, 4, 4, 31, 4, 4, 0],
        '/' => [1, 1, 2, 4, 8, 16, 16],
        '&' => [12, 18, 20, 8, 21, 18, 13],
        _ => return None,
    })
}

const COLUMNS: usize = 20;

pub(super) fn lines(title: &str) -> Result<Vec<&str>, RenderError> {
    let title = title.trim_matches(' ');
    if title.is_empty() {
        return Err(RenderError::EmptyTitle);
    }
    if let Some(c) = title.chars().find(|&c| glyph(c).is_none()) {
        return Err(RenderError::Unsupported(c));
    }
    if title.len() <= COLUMNS {
        return Ok(vec![title]);
    }
    // Balance at a word boundary. Never drop a letter or split a word.
    title
        .match_indices(' ')
        .map(|(i, _)| (&title[..i], &title[i + 1..]))
        .filter(|(left, right)| left.len().max(right.len()) <= COLUMNS)
        .min_by_key(|(left, right)| left.len().abs_diff(right.len()))
        .map(|(left, right)| vec![left.trim_end(), right.trim_start()])
        .ok_or(RenderError::TitleTooLong)
}

pub(super) fn draw(page: &mut RgbaImage, lines: &[&str]) -> u32 {
    let columns = lines.iter().map(|s| s.len()).max().unwrap() as u32;
    let cells = lines.len() as u32 * 9 - 2;
    let scale = (SPAN / (columns * 6 - 1)).min(224 / cells);
    let top = HEIGHT - MARGIN - cells * scale;
    for (line, text) in lines.iter().enumerate() {
        for (index, c) in text.chars().enumerate() {
            let x = MARGIN + index as u32 * 6 * scale;
            let y = top + line as u32 * 9 * scale;
            for (row, mask) in glyph(c).unwrap().into_iter().enumerate() {
                for col in 0..5 {
                    if mask & (16 >> col) != 0 {
                        fill(
                            page,
                            x + col * scale,
                            y + row as u32 * scale,
                            scale,
                            scale,
                            INK,
                        );
                    }
                }
            }
        }
    }
    top
}
