#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalColor {
    Default,
    Black,
    Red,
    Green,
    Yellow,
    Blue,
    Magenta,
    Cyan,
    White,
    BrightBlack,
    BrightRed,
    BrightGreen,
    BrightYellow,
    BrightBlue,
    BrightMagenta,
    BrightCyan,
    BrightWhite,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalSpan {
    pub text: String,
    pub fg: TerminalColor,
    pub bg: TerminalColor,
    pub bold: bool,
    pub inverse: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalScreenSnapshot {
    pub cols: u16,
    pub rows: u16,
    pub cursor_row: u16,
    pub cursor_col: u16,
    pub cursor_visible: bool,
    pub alive: bool,
    pub revision: u64,
    pub lines: Vec<Vec<TerminalSpan>>,
}

impl TerminalScreenSnapshot {
    pub fn plain_text(&self) -> String {
        self.lines
            .iter()
            .map(|spans| spans.iter().map(|s| s.text.as_str()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

pub struct TerminalScreenBuffer {
    parser: vt100::Parser,
    revision: u64,
}

impl std::fmt::Debug for TerminalScreenBuffer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TerminalScreenBuffer")
            .field("revision", &self.revision)
            .finish_non_exhaustive()
    }
}

impl TerminalScreenBuffer {
    pub fn new(cols: u16, rows: u16) -> Self {
        let cols = cols.max(20);
        let rows = rows.max(4);
        Self {
            parser: vt100::Parser::new(rows, cols, 2000),
            revision: 1,
        }
    }

    pub fn process(&mut self, bytes: &[u8]) {
        if !bytes.is_empty() {
            self.parser.process(bytes);
            self.revision = self.revision.saturating_add(1);
        }
    }

    pub fn resize(&mut self, cols: u16, rows: u16) {
        let cols = cols.max(20);
        let rows = rows.max(4);
        let (cur_rows, cur_cols) = self.parser.screen().size();
        if cur_cols != cols || cur_rows != rows {
            self.parser.set_size(rows, cols);
            self.revision = self.revision.saturating_add(1);
        }
    }

    pub fn bump_revision(&mut self) {
        self.revision = self.revision.saturating_add(1);
    }

    pub fn snapshot(&self, alive: bool) -> TerminalScreenSnapshot {
        let screen = self.parser.screen();
        let (rows, cols) = screen.size();
        let (cursor_row, cursor_col) = screen.cursor_position();
        let cursor_visible = !screen.hide_cursor();

        let mut lines = Vec::with_capacity(usize::from(rows));
        for row_idx in 0..rows {
            let mut last_col = 0_u16;
            for col_idx in 0..cols {
                if let Some(cell) = screen.cell(row_idx, col_idx) {
                    let has_text = !cell.contents().is_empty() && cell.contents() != " ";
                    let has_bg = cell.bgcolor() != vt100::Color::Default || cell.inverse();
                    if has_text || has_bg {
                        last_col = col_idx.saturating_add(1);
                    }
                }
            }
            if cursor_visible && row_idx == cursor_row {
                last_col = last_col.max(cursor_col.saturating_add(1)).min(cols);
            }

            let mut spans: Vec<TerminalSpan> = Vec::new();
            for col_idx in 0..last_col {
                let Some(cell) = screen.cell(row_idx, col_idx) else {
                    continue;
                };
                if cell.is_wide_continuation() {
                    continue;
                }
                let contents = cell.contents();
                let ch = if contents.is_empty() {
                    " "
                } else {
                    contents.as_str()
                };
                let fg = map_vt100_color(cell.fgcolor());
                let bg = map_vt100_color(cell.bgcolor());
                let bold = cell.bold();
                let inverse = cell.inverse();

                if let Some(last) = spans.last_mut()
                    && last.fg == fg
                    && last.bg == bg
                    && last.bold == bold
                    && last.inverse == inverse
                {
                    last.text.push_str(ch);
                } else {
                    spans.push(TerminalSpan {
                        text: ch.to_string(),
                        fg,
                        bg,
                        bold,
                        inverse,
                    });
                }
            }
            lines.push(spans);
        }

        // Trim trailing completely blank lines below the cursor so compact views look clean.
        while lines.len() > 1 {
            let last_idx = lines.len().saturating_sub(1);
            if u16::try_from(last_idx).is_ok_and(|idx| idx > cursor_row)
                && lines.last().is_some_and(Vec::is_empty)
            {
                lines.pop();
            } else {
                break;
            }
        }

        TerminalScreenSnapshot {
            cols,
            rows,
            cursor_row,
            cursor_col,
            cursor_visible,
            alive,
            revision: self.revision,
            lines,
        }
    }
}

fn map_vt100_color(color: vt100::Color) -> TerminalColor {
    match color {
        vt100::Color::Default => TerminalColor::Default,
        vt100::Color::Idx(idx) => match idx {
            0 => TerminalColor::Black,
            1 => TerminalColor::Red,
            2 => TerminalColor::Green,
            3 => TerminalColor::Yellow,
            4 => TerminalColor::Blue,
            5 => TerminalColor::Magenta,
            6 => TerminalColor::Cyan,
            7 => TerminalColor::White,
            8 => TerminalColor::BrightBlack,
            9 => TerminalColor::BrightRed,
            10 => TerminalColor::BrightGreen,
            11 => TerminalColor::BrightYellow,
            12 => TerminalColor::BrightBlue,
            13 => TerminalColor::BrightMagenta,
            14 => TerminalColor::BrightCyan,
            15 => TerminalColor::BrightWhite,
            16..=231 => {
                let c = idx - 16;
                let r = (c / 36) * 51;
                let g = ((c / 6) % 6) * 51;
                let b = (c % 6) * 51;
                bucket_rgb(r, g, b)
            }
            232..=255 => {
                let v = (idx - 232) * 10 + 8;
                if v < 64 {
                    TerminalColor::Black
                } else if v < 140 {
                    TerminalColor::BrightBlack
                } else if v < 210 {
                    TerminalColor::White
                } else {
                    TerminalColor::BrightWhite
                }
            }
        },
        vt100::Color::Rgb(r, g, b) => bucket_rgb(r, g, b),
    }
}

fn bucket_rgb(r: u8, g: u8, b: u8) -> TerminalColor {
    let bright = r > 180 || g > 180 || b > 180;
    let hi_r = r >= 120;
    let hi_g = g >= 120;
    let hi_b = b >= 120;
    match (hi_r, hi_g, hi_b, bright) {
        (false, false, false, _) => TerminalColor::BrightBlack,
        (true, false, false, false) => TerminalColor::Red,
        (true, false, false, true) => TerminalColor::BrightRed,
        (false, true, false, false) => TerminalColor::Green,
        (false, true, false, true) => TerminalColor::BrightGreen,
        (true, true, false, false) => TerminalColor::Yellow,
        (true, true, false, true) => TerminalColor::BrightYellow,
        (false, false, true, false) => TerminalColor::Blue,
        (false, false, true, true) => TerminalColor::BrightBlue,
        (true, false, true, false) => TerminalColor::Magenta,
        (true, false, true, true) => TerminalColor::BrightMagenta,
        (false, true, true, false) => TerminalColor::Cyan,
        (false, true, true, true) => TerminalColor::BrightCyan,
        (true, true, true, false) => TerminalColor::White,
        (true, true, true, true) => TerminalColor::BrightWhite,
    }
}
