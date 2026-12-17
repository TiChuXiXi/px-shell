use crate::remote::{Control, Tx};
use gpui::*;
use vt100::Color;

pub const MONO: &str = "Consolas";
pub const INK: u32 = 0x101322;
const HISTORY: usize = 5000;
// Row zero is the top of the live screen. Older rows have negative indices,
// independent of the viewport, so both endpoints may be off screen.
type Pos = (i32, u16);

#[derive(Clone, Copy)]
struct Selection {
    anchor: Pos,
    head: Pos,
    drag_position: Option<Point<Pixels>>,
}

impl Selection {
    fn range(self) -> Option<(Pos, Pos)> {
        (self.anchor != self.head).then(|| (self.anchor.min(self.head), self.anchor.max(self.head)))
    }
}

pub struct Reply(Option<Tx>);
impl vt100::Callbacks for Reply {
    fn unhandled_csi(
        &mut self,
        s: &mut vt100::Screen,
        _: Option<u8>,
        _: Option<u8>,
        p: &[&[u16]],
        c: char,
    ) {
        if let Some(tx) = &self.0 {
            let (y, x) = s.cursor_position();
            let bytes = match (c, p.first().and_then(|v| v.first()).copied()) {
                ('n', Some(6)) => format!("\x1b[{};{}R", y + 1, x + 1),
                ('n', Some(5)) => "\x1b[0n".into(),
                ('c', _) => "\x1b[?1;2c".into(),
                _ => return,
            };
            let _ = tx.send(Control::Input(bytes.into_bytes()));
        }
    }
}
pub struct Terminal {
    pub parser: vt100::Parser<Reply>,
    pub area: Bounds<Pixels>,
    selection: Option<Selection>,
    pub tx: Tx,
    cw: f32,
    lh: f32,
}
pub fn draw_text(
    s: String,
    pos: Point<Pixels>,
    (size, height): (f32, f32),
    fg: u32,
    bold: bool,
    w: &mut Window,
    cx: &mut App,
) {
    let f = font(MONO);
    let run = TextRun {
        len: s.len(),
        font: if bold { f.bold() } else { f },
        color: rgb(fg).into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let fixed = s.is_ascii().then(|| px(width(size)));
    let line = w
        .text_system()
        .shape_line(s.into(), px(size), &[run], fixed);
    let _ = line.paint(pos, px(height), w, cx);
}
fn separate_cell(c: &vt100::Cell) -> bool {
    c.is_wide() || !c.contents().is_ascii() || c.contents().len() > 1
}
fn width(font: f32) -> f32 {
    (font * 0.55).round()
}
fn ansi(color: Color, default: u32, bright: bool) -> u32 {
    let table = [
        0x363b56, 0xff7687, 0x71e6ad, 0xfbc97c, 0x83acff, 0xd99af5, 0x67dbe6, 0xdce0ef, 0x828eac,
        0xff9c97, 0xa4f5bd, 0xffdd9e, 0x9dc5ff, 0xf3b5ff, 0x9ff8ec, 0xffffff,
    ];
    match color {
        Color::Default => default,
        Color::Rgb(r, g, b) => ((r as u32) << 16) | ((g as u32) << 8) | b as u32,
        Color::Idx(i @ 0..=15) => table[i as usize + if i < 8 && bright { 8 } else { 0 }],
        Color::Idx(i @ 16..=231) => {
            let n = i - 16;
            let c = |k: u8| if k == 0 { 0 } else { 55 + 40 * k as u32 };
            c(n / 36) << 16 | c((n / 6) % 6) << 8 | c(n % 6)
        }
        Color::Idx(i) => (8 + (i as u32 - 232) * 10) * 0x010101,
    }
}
impl Terminal {
    pub fn new(tx: Tx) -> Self {
        Self {
            parser: vt100::Parser::new_with_callbacks(26, 96, HISTORY, Reply(Some(tx.clone()))),
            tx,
            area: Bounds::default(),
            selection: None,
            cw: 9.,
            lh: 22.,
        }
    }
    pub fn output(&mut self, bytes: &[u8]) {
        let Some(selection) = &mut self.selection else {
            self.parser.process(bytes);
            return;
        };
        let s = self.parser.screen_mut();
        let alternate = s.alternate_screen();
        let saved = s.scrollback();
        // vt100 advances a nonzero scrollback offset for every row pushed
        // into history, even once the history ring is full. Use its first
        // row as a temporary marker while parsing this output batch.
        s.set_scrollback(1);
        let marker = s.scrollback();
        self.parser.process(bytes);
        let s = self.parser.screen_mut();
        if alternate != s.alternate_screen() || (marker != 0 && s.scrollback() == 0) {
            self.selection = None;
            return;
        }
        if marker == 0 {
            // History was empty, so every row now in it is new.
            s.set_scrollback(usize::MAX);
        }
        let offset = s.scrollback();
        let pushed = offset - marker;
        s.set_scrollback(if saved == 0 { 0 } else { saved + pushed });
        selection.anchor.0 -= pushed as i32;
        selection.head.0 -= pushed as i32;
        // A saturated marker cannot distinguish a full history's worth of
        // output from a larger burst. Never copy unrelated replacement rows.
        if offset == HISTORY || selection.anchor.0.min(selection.head.0) < -(HISTORY as i32) {
            self.selection = None;
        }
    }
    pub fn input(&mut self, bytes: Vec<u8>) {
        self.selection = None;
        self.parser.screen_mut().set_scrollback(0);
        let _ = self.tx.send(Control::Input(bytes));
    }
    pub fn paste(&mut self, text: &str) {
        let safe: String = text
            .chars()
            .filter(|c| !c.is_control() || matches!(c, '\r' | '\t' | '\n'))
            .collect();
        let safe = safe.replace("\r\n", "\n");
        let data = if self.parser.screen().bracketed_paste() {
            format!("\x1b[200~{safe}\x1b[201~")
        } else {
            safe.replace('\n', "\r")
        };
        self.input(data.into_bytes());
    }
    pub fn find(&mut self, needle: &str) -> bool {
        if needle.is_empty() {
            return false;
        }
        let s = self.parser.screen_mut();
        let (rows, cols) = s.size();
        let saved = s.scrollback();
        s.set_scrollback(usize::MAX);
        let max = s.scrollback();
        let needle = needle.to_lowercase();
        let mut offset = 0;
        loop {
            s.set_scrollback(offset);
            let found = s
                .rows(0, cols)
                .enumerate()
                .filter(|(_, line)| line.to_lowercase().contains(&needle))
                .last()
                .map(|(n, _)| n as u16);
            if let Some(y) = found {
                let row = i32::from(y) - s.scrollback() as i32;
                self.selection = Some(Selection {
                    anchor: (row, 0),
                    head: (row, cols - 1),
                    drag_position: None,
                });
                return true;
            }
            if offset == max {
                break;
            }
            offset = (offset + rows as usize).min(max);
        }
        s.set_scrollback(saved);
        false
    }
    pub fn wheel(&mut self, delta: i32) {
        if self.parser.screen().alternate_screen() {
            // Full-screen programs have no local history. Don't send a
            // navigation key under an active selection and replace its text.
            if self.selection.is_none() {
                self.input(if delta > 0 { b"\x1b[A" } else { b"\x1b[B" }.to_vec());
            }
        } else {
            self.scroll(delta);
        }
    }
    pub fn scroll(&mut self, delta: i32) {
        let s = self.parser.screen_mut();
        s.set_scrollback(s.scrollback().saturating_add_signed(delta as isize));
        // Even with a stationary pointer the cell under it may have
        // changed, including which half of a wide character it covers.
        if let Some(position) = self.selection.and_then(|sel| sel.drag_position) {
            self.select(position, true);
        }
    }
    pub fn select(&mut self, position: Point<Pixels>, drag: bool) {
        let s = self.parser.screen();
        let (rows, cols) = s.size();
        let p = position - self.area.origin;
        let y = ((f32::from(p.y) / self.lh) as u16).min(rows - 1);
        let mut x = ((f32::from(p.x) / self.cw) as u16).min(cols - 1);
        if x > 0 && s.cell(y, x).is_some_and(|cell| cell.is_wide_continuation()) {
            x -= 1;
        }
        let pos = (i32::from(y) - s.scrollback() as i32, x);
        if !drag {
            self.selection = Some(Selection {
                anchor: pos,
                head: pos,
                drag_position: Some(position),
            });
        } else if let Some(sel) = &mut self.selection
            && sel.drag_position.is_some()
        {
            sel.head = pos;
            sel.drag_position = Some(position);
        }
    }
    pub fn finish_selection(&mut self) {
        if let Some(sel) = &mut self.selection {
            sel.drag_position = None;
            if sel.anchor == sel.head {
                self.selection = None;
            }
        }
    }
    pub fn clear_selection(&mut self) {
        self.selection = None;
    }
    pub fn selected_rows(&self) -> Option<u32> {
        let ((first, _), (last, _)) = self.selection?.range()?;
        Some(last.abs_diff(first) + 1)
    }
    pub fn selected(&mut self) -> Option<String> {
        let ((mut start, mut left), (end, right)) = self.selection?.range()?;
        let s = self.parser.screen_mut();
        let (rows, cols) = s.size();
        let saved = s.scrollback();
        let mut text = String::new();
        // contents_between only sees one viewport. Read successive windows
        // and join soft-wrapped rows without inserting extra line breaks.
        loop {
            let top = start.min(0);
            s.set_scrollback((-top) as usize);
            let last = end.min(top + i32::from(rows) - 1);
            let y = (last - top) as u16;
            let stop = if last == end { right + 1 } else { cols };
            text.push_str(&s.contents_between((start - top) as u16, left, y, stop));
            if last == end {
                break;
            }
            if !s.row_wrapped(y) {
                text.push('\n');
            }
            start = last + 1;
            left = 0;
        }
        s.set_scrollback(saved);
        Some(text)
    }
    fn resize(&mut self, rows: u16, cols: u16) {
        self.selection = None;
        let screen = self.parser.screen();
        let (cursor, _) = screen.cursor_position();
        // vt100 shrinks from below. Preserve the active prompt when a pane opens.
        if !screen.alternate_screen() && cursor >= rows {
            let n = cursor - rows + 1;
            self.parser
                .process(format!("\x1b[{n}S\x1b[{n}A").as_bytes());
        }
        self.parser.screen_mut().set_size(rows, cols);
        let _ = self.tx.send(Control::Size(cols, rows));
    }
    pub fn caret(&self) -> Point<Pixels> {
        let (y, x) = self.parser.screen().cursor_position();
        self.area.origin + point(px(x as f32 * self.cw), px(y as f32 * self.lh))
    }
    pub fn paint(
        &mut self,
        b: Bounds<Pixels>,
        font: f32,
        accent: u32,
        w: &mut Window,
        cx: &mut App,
    ) {
        self.area = b;
        self.cw = width(font);
        self.lh = (font * 1.36).round();
        let cols = ((f32::from(b.size.width) / self.cw) as u16).clamp(2, 500);
        let rows = ((f32::from(b.size.height) / self.lh) as u16).clamp(2, 250);
        if self.parser.screen().size() != (rows, cols) {
            self.resize(rows, cols);
        }
        let s = self.parser.screen();
        let cursor = s.cursor_position();
        let selected = self.selection.and_then(Selection::range);
        let offset = s.scrollback() as i32;
        let at = |y: u16, x: u16| b.origin + point(px(x as f32 * self.cw), px(y as f32 * self.lh));
        for y in 0..rows {
            let row = i32::from(y) - offset;
            // Selection is a background overlay only. Never change shaping
            // boundaries when it starts or ends inside a text run.
            let highlight = selected.and_then(|((r1, c1), (r2, c2))| {
                if !(r1..=r2).contains(&row) {
                    return None;
                }
                let left = if r1 == row { c1 } else { 0 };
                let end = if r2 == row {
                    c2 + if s.cell(y, c2).is_some_and(|c| c.is_wide()) {
                        2
                    } else {
                        1
                    }
                } else {
                    cols
                };
                Some(left..end)
            });
            let mut x = 0;
            while x < cols {
                let style = |x: u16| {
                    let Some(c) = s.cell(y, x) else {
                        return (0xe2e6fa, INK, false, false);
                    };
                    let mut fg = ansi(c.fgcolor(), 0xe2e6fa, c.bold());
                    let mut bg = ansi(c.bgcolor(), INK, false);
                    if c.inverse() {
                        std::mem::swap(&mut fg, &mut bg)
                    }
                    let p = (y, x);
                    if cursor == p && !s.hide_cursor() && s.scrollback() == 0 {
                        bg = accent;
                        fg = INK
                    }
                    (fg, bg, c.bold(), c.underline())
                };
                let (fg, bg, bold, underline) = style(x);
                let start = x;
                let mut text = String::new();
                while x < cols && style(x) == (fg, bg, bold, underline) {
                    let Some(c) = s.cell(y, x) else {
                        x = cols;
                        break;
                    };
                    // Keep fallback glyphs and combining sequences in their
                    // own terminal cell so they cannot shift following ASCII.
                    let separate = separate_cell(c);
                    if separate && x != start {
                        break;
                    }
                    if !c.is_wide_continuation() {
                        if c.has_contents() {
                            text.push_str(c.contents())
                        } else {
                            text.push(' ')
                        }
                    }
                    x += 1;
                    if c.is_wide() {
                        x = (x + 1).min(cols);
                    }
                    if separate {
                        break;
                    }
                }
                let origin = at(y, start);
                let width = px((x - start) as f32 * self.cw);
                if bg != INK {
                    w.paint_quad(fill(Bounds::new(origin, size(width, px(self.lh))), rgb(bg)))
                }
                if let Some(span) = &highlight {
                    let left = span.start.max(start);
                    let right = span.end.min(x);
                    if left < right && !(cursor == (y, start) && !s.hide_cursor() && offset == 0) {
                        w.paint_quad(fill(
                            Bounds::new(
                                at(y, left),
                                size(px((right - left) as f32 * self.cw), px(self.lh)),
                            ),
                            rgb(0x48467b),
                        ));
                    }
                }
                if underline {
                    w.paint_quad(fill(
                        Bounds::new(
                            origin + point(px(0.), px(self.lh - 2.)),
                            size(width, px(1.)),
                        ),
                        rgb(fg),
                    ))
                }
                if !text.trim().is_empty() {
                    let text = text
                        .replace('╭', "┌")
                        .replace('╮', "┐")
                        .replace('╰', "└")
                        .replace('╯', "┘");
                    draw_text(text, origin, (font, self.lh), fg, bold, w, cx)
                }
            }
        }
    }
}
pub fn key_bytes(key: &Keystroke, app: bool) -> Option<Vec<u8>> {
    let k = key.key.as_str();
    let m = key.modifiers;
    if m.control && k.len() == 1 {
        let b = k.as_bytes()[0].to_ascii_uppercase();
        if (64..=95).contains(&b) {
            return Some(vec![b - 64]);
        }
    }
    let s = match k {
        "enter" => "\r",
        "backspace" => "\x7f",
        "escape" => "\x1b",
        "tab" if m.shift => "\x1b[Z",
        "tab" => "\t",
        "delete" => "\x1b[3~",
        "insert" => "\x1b[2~",
        "pageup" => "\x1b[5~",
        "pagedown" => "\x1b[6~",
        "f1" => "\x1bOP",
        "f2" => "\x1bOQ",
        "f3" => "\x1bOR",
        "f4" => "\x1bOS",
        "f5" => "\x1b[15~",
        "f6" => "\x1b[17~",
        "f7" => "\x1b[18~",
        "f8" => "\x1b[19~",
        "f9" => "\x1b[20~",
        "f10" => "\x1b[21~",
        "f11" => "\x1b[23~",
        "f12" => "\x1b[24~",
        "left" | "right" | "up" | "down" | "home" | "end" => {
            let suffix = match k {
                "up" => "A",
                "down" => "B",
                "left" => "D",
                "right" => "C",
                "home" => "H",
                _ => "F",
            };
            let prefix = if m.control {
                "[1;5"
            } else if m.shift {
                "[1;2"
            } else if app {
                "O"
            } else {
                "["
            };
            return Some(format!("\x1b{prefix}{suffix}").into_bytes());
        }
        _ if m.alt && k.len() == 1 => return Some(format!("\x1b{k}").into_bytes()),
        _ => return None,
    };
    Some(s.as_bytes().to_vec())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn numbered(rows: u16, lines: u16) -> Terminal {
        let (tx, _) = tokio::sync::mpsc::unbounded_channel();
        let mut t = Terminal::new(tx);
        t.resize(rows, 12);
        let text = (0..lines)
            .map(|n| format!("line {n:04}"))
            .collect::<Vec<_>>()
            .join("\r\n");
        t.parser.process(text.as_bytes());
        t
    }

    fn cell(y: u16, x: u16) -> Point<Pixels> {
        point(px(x as f32 * 9. + 1.), px(y as f32 * 22. + 1.))
    }

    #[::core::prelude::v1::test]
    fn scroll_keeps_selection_offscreen() {
        let mut t = numbered(4, 32);
        t.select(cell(1, 5), false);
        t.select(cell(2, 3), true);
        t.finish_selection();
        assert_eq!(t.selected().as_deref(), Some("0029\nline"));
        for offset in [20, 28, 3, 0] {
            t.scroll(offset - t.parser.screen().scrollback() as i32);
            assert_eq!(t.selected().as_deref(), Some("0029\nline"));
            assert_eq!(t.selected_rows(), Some(2));
            assert_eq!(t.parser.screen().scrollback(), offset as usize);
        }
        assert!(t.find("0013"));
        t.scroll(-5001);
        assert_eq!(t.selected().as_deref(), Some("line 0013"));
    }

    #[::core::prelude::v1::test]
    fn drag_across_viewports_in_both_directions() {
        let mut t = numbered(3, 13);
        let expected = (0..13)
            .map(|n| format!("line {n:04}"))
            .collect::<Vec<_>>()
            .join("\n");
        t.select(cell(2, 8), false);
        t.wheel(500);
        t.wheel(1);
        t.select(cell(0, 0), true);
        t.finish_selection();
        assert_eq!(t.selected().as_deref(), Some(expected.as_str()));
        assert_eq!(t.parser.screen().scrollback(), 10);
        t.select(cell(0, 0), false);
        t.select(cell(2, 8), true);
        // Wheel alone, no pointer movement, extends to the new bottom row.
        t.wheel(-500);
        t.finish_selection();
        assert_eq!(t.selected().as_deref(), Some(expected.as_str()));
        assert_eq!(t.parser.screen().scrollback(), 0);
        t.scroll(5);
        t.select(cell(0, 4), true); // a drag that began elsewhere
        assert_eq!(t.selected().as_deref(), Some(expected.as_str()));
        t.select(cell(0, 4), false);
        t.finish_selection();
        t.scroll(-5);
        assert_eq!(t.selected_rows(), None);
    }

    #[::core::prelude::v1::test]
    fn copy_preserves_wide_cells_blank_lines_and_soft_wraps() {
        let mut t = numbered(2, 0);
        let text = "天空旅人\r\n\r\nabcdefghijklmnopqrstuvwx123456\r\n终点";
        t.output(text.as_bytes());
        t.scroll(50);
        t.select(cell(0, 1), false); // second half of 天
        t.scroll(-50);
        t.select(cell(1, 3), true);
        t.finish_selection();
        t.scroll(1);
        assert_eq!(t.selected(), Some(text.replace("\r\n", "\n")));
        assert_eq!(t.parser.screen().scrollback(), 1);
    }

    #[::core::prelude::v1::test]
    fn incoming_output_tracks_rows_until_history_eviction() {
        let mut t = numbered(3, 3);
        t.select(cell(0, 5), false);
        t.select(cell(1, 8), true);
        t.finish_selection();
        t.output(b"\r\nnext");
        assert_eq!(t.selected().as_deref(), Some("0000\nline 0001"));
        assert_eq!(t.parser.screen().scrollback(), 0);
        t.scroll(1);
        t.output(b"\r\nnext");
        assert_eq!(t.parser.screen().scrollback(), 2);
        assert_eq!(t.selected().as_deref(), Some("0000\nline 0001"));
        let mut t = numbered(3, HISTORY as u16 + 3);
        t.scroll(5000);
        t.select(cell(1, 0), false);
        t.select(cell(1, 8), true);
        t.finish_selection();
        t.output(b"\r\nnext");
        assert_eq!(t.selected().as_deref(), Some("line 0001"));
        t.output(b"\r\nnext");
        assert_eq!(t.selected_rows(), None);
        assert_eq!(t.parser.screen().scrollback(), HISTORY);
    }

    #[::core::prelude::v1::test]
    fn wheel_drag_uses_the_cell_now_under_the_pointer() {
        let mut t = numbered(2, 0);
        t.output("天空\r\nabc\r\ndef".as_bytes());
        t.select(cell(1, 2), false);
        t.select(cell(0, 1), true);
        t.wheel(1);
        assert_eq!(t.selected().as_deref(), Some("天空\nabc\ndef"));
        t.wheel(-1);
        assert_eq!(t.selected().as_deref(), Some("bc\ndef"));
    }

    #[::core::prelude::v1::test]
    fn alternate_screen_wheel_respects_active_selection() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mut t = Terminal::new(tx);
        t.output(b"\x1b[?1049hhello");
        t.select(cell(0, 0), false);
        t.select(cell(0, 4), true);
        t.finish_selection();
        t.wheel(3);
        assert_eq!(t.selected().as_deref(), Some("hello"));
        assert!(rx.try_recv().is_err());
        t.clear_selection();
        t.wheel(-3);
        assert!(matches!(rx.try_recv(), Ok(Control::Input(bytes)) if bytes == b"\x1b[B"));
        t.select(cell(0, 0), false);
        t.select(cell(0, 4), true);
        t.output(b"\x1b[?1049l");
        assert_eq!(t.selected_rows(), None);
    }

    #[::core::prelude::v1::test]
    fn mixed_width_runs_are_independent_of_highlight() {
        let (tx, _) = tokio::sync::mpsc::unbounded_channel();
        let mut t = Terminal::new(tx);
        t.output("系统  Ubuntu 26.04.1 LTS · 7.0.0-48-generic".as_bytes());
        let isolated = |term: &Terminal| {
            (0..48)
                .filter(|&x| separate_cell(term.parser.screen().cell(0, x).unwrap()))
                .collect::<Vec<_>>()
        };
        let before = isolated(&t);
        let dot = before
            .iter()
            .copied()
            .find(|x| t.parser.screen().cell(0, *x).unwrap().contents() == "·")
            .unwrap();
        assert_eq!(dot, 25);
        assert!(!before.contains(&(dot + 2)));
        t.select(cell(0, 6), false);
        t.select(cell(0, 40), true);
        t.finish_selection();
        assert_eq!(isolated(&t), before);
        assert_eq!(
            t.selected().as_deref(),
            Some("Ubuntu 26.04.1 LTS · 7.0.0-48-gener")
        );
    }
    #[::core::prelude::v1::test]
    fn screen() {
        let (tx, _) = tokio::sync::mpsc::unbounded_channel();
        let mut term = Terminal::new(tx);
        term.parser.process("✦ 终端\r\n\u{1b}[31mRED".as_bytes());
        assert_eq!(
            term.parser.screen().cell(1, 0).unwrap().fgcolor(),
            Color::Idx(1)
        );
        assert!(term.parser.screen().contents().contains("终端"));
        assert_eq!(ansi(Color::Idx(231), 0, false), 0xffffff);
        term.parser.process(&b"\r\nmore".repeat(85));
        assert!(term.find("red"));
        assert!(term.selected().unwrap().contains("RED"));
        assert!(!term.find("does not exist"));
        term.scroll(-5000);
        term.parser.process(b"\r\npilot@sky-station:~$ ");
        term.resize(7, 150);
        assert!(
            term.parser
                .screen()
                .contents()
                .contains("pilot@sky-station:~$")
        );
        assert_eq!(term.parser.screen().cursor_position().0, 6);
    }
}
