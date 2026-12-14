use crate::remote::{Control, Tx};
use gpui::*;
use vt100::Color;

pub const MONO: &str = "Consolas";
pub const INK: u32 = 0x101322;
type Pos = (u16, u16);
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
    pub selection: Option<(Pos, Pos)>,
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
            parser: vt100::Parser::new_with_callbacks(26, 96, 5000, Reply(Some(tx.clone()))),
            tx,
            area: Bounds::default(),
            selection: None,
            cw: 9.,
            lh: 22.,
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
                self.selection = Some(((y, 0), (y, cols - 1)));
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
    pub fn scroll(&mut self, delta: i32) {
        self.selection = None;
        let y = self.parser.screen().scrollback();
        self.parser
            .screen_mut()
            .set_scrollback(y.saturating_add_signed(delta as isize));
    }
    pub fn select(&mut self, p: Point<Pixels>, drag: bool) {
        let (rows, cols) = self.parser.screen().size();
        let p = p - self.area.origin;
        let q = (
            ((f32::from(p.y) / self.lh) as u16).min(rows - 1),
            ((f32::from(p.x) / self.cw) as u16).min(cols - 1),
        );
        if drag {
            if let Some(s) = &mut self.selection {
                s.1 = q;
            }
        } else {
            self.selection = Some((q, q))
        }
    }
    pub fn selected(&self) -> Option<String> {
        let (p, q) = self.selection?;
        if p == q {
            return None;
        }
        let ((a, b), (c, d)) = (p.min(q), p.max(q));
        Some(self.parser.screen().contents_between(a, b, c, d + 1))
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
        let at = |y: u16, x: u16| b.origin + point(px(x as f32 * self.cw), px(y as f32 * self.lh));
        for y in 0..rows {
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
                    if self
                        .selection
                        .is_some_and(|(a, b)| a != b && a.min(b) <= p && p <= a.max(b))
                    {
                        bg = 0x48467b
                    }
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
                    if c.is_wide() && x != start {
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
                        break;
                    }
                }
                let origin = at(y, start);
                let width = px((x - start) as f32 * self.cw);
                if bg != INK {
                    w.paint_quad(fill(Bounds::new(origin, size(width, px(self.lh))), rgb(bg)))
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
