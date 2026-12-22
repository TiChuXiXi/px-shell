use super::*;
use std::ops::Range;
use unicode_width::UnicodeWidthChar;
use view::{BORDER, DIM, TEXT, base};

#[derive(Default)]
pub struct Editor {
    pub values: [String; 11],
    pub active: Option<usize>,
    cursor: usize,
    anchor: usize,
    marked: String,
    mark_epoch: u64,
    bounds: [Bounds<Pixels>; 11],
    scroll: [(usize, usize); 11],
}
impl Editor {
    pub fn marked(&self) -> &str {
        if self.mark_epoch == native::ime_epoch() {
            &self.marked
        } else {
            ""
        }
    }
    pub fn clear_stale_mark(&mut self) -> bool {
        if !self.marked.is_empty() && self.marked().is_empty() {
            self.marked.zeroize();
            return true;
        }
        false
    }
    pub fn set(&mut self, i: usize, value: String) {
        self.values[i] = value;
        self.scroll[i] = (0, 0)
    }
    pub fn focus(&mut self, i: usize) {
        self.active = Some(i);
        self.marked.clear();
        self.move_to(self.values[i].len(), false)
    }
    pub fn move_to(&mut self, n: usize, select: bool) {
        self.cursor = n;
        if !select {
            self.anchor = n
        }
    }
    pub fn blur(&mut self) {
        self.active = None;
        self.marked.clear()
    }
    pub fn clear_form(&mut self) {
        self.blur();
        for i in 0..8 {
            self.values[i].zeroize();
            self.scroll[i] = (0, 0)
        }
    }
    fn range(&self) -> Range<usize> {
        self.cursor.min(self.anchor)..self.cursor.max(self.anchor)
    }
    fn replace(&mut self, s: &str, multi: bool) {
        let Some(i) = self.active else { return };
        let range = self.range();
        let start = range.start;
        let s = if multi {
            s.replace("\r\n", "\n").replace('\r', "\n")
        } else {
            s.replace(['\n', '\r', '\t'], " ")
        };
        if self.values[i].len() - range.len() + s.len() > if multi { 262144 } else { 16384 } {
            return;
        }
        self.values[i].replace_range(range, &s);
        self.move_to(start + s.len(), false)
    }
    fn pos(&self, i: usize, p: Point<Pixels>) -> usize {
        let p = p - self.bounds[i].origin;
        let (left, first) = self.scroll[i];
        let line = (f32::from(p.y) / 21.) as usize + first;
        let col = ((f32::from(p.x) + 4.) / 8.) as usize + left;
        let mut start = 0;
        for (n, row) in self.values[i].split('\n').enumerate() {
            if n == line {
                let mut width = 0;
                for (idx, c) in row.char_indices() {
                    width += cw(c, i == PASS);
                    if width > col {
                        return start + idx;
                    }
                }
                return start + row.len();
            }
            start += row.len() + 1;
        }
        self.values[i].len()
    }
    fn nav(&mut self, k: &str, shift: bool) -> bool {
        let i = self.active.unwrap();
        let s = &self.values[i];
        let p = self.cursor;
        let left = || s[..p].char_indices().next_back().map_or(0, |x| x.0);
        let right = || s[p..].chars().next().map_or(p, |c| p + c.len_utf8());
        let start = s[..p].rfind('\n').map_or(0, |idx| idx + 1);
        let end = s[p..].find('\n').map_or(s.len(), |idx| idx + p);
        let pos = match k {
            "left" => {
                if !shift && !self.range().is_empty() {
                    self.range().start
                } else {
                    left()
                }
            }
            "right" => {
                if !shift && !self.range().is_empty() {
                    self.range().end
                } else {
                    right()
                }
            }
            "home" => start,
            "end" => end,
            "up" | "down" => {
                let count = s[start..p].chars().count();
                let from = if k == "up" {
                    s[..start.saturating_sub(1)]
                        .rfind('\n')
                        .map_or(0, |idx| idx + 1)
                } else {
                    (end + 1).min(s.len())
                };
                from + s[from..]
                    .split('\n')
                    .next()
                    .unwrap()
                    .chars()
                    .take(count)
                    .map(char::len_utf8)
                    .sum::<usize>()
            }
            "backspace" | "delete" => {
                if self.range().is_empty() {
                    self.anchor = if k == "backspace" { left() } else { right() }
                }
                self.replace("", true);
                return true;
            }
            _ => return false,
        };
        self.move_to(pos, shift);
        true
    }
    fn paint(
        &mut self,
        i: usize,
        b: Bounds<Pixels>,
        hint: &str,
        accent: u32,
        w: &mut Window,
        cx: &mut App,
    ) {
        self.bounds[i] = b;
        let active = self.active == Some(i);
        let cols = (f32::from(b.size.width) / 8.).max(3.) as usize;
        let rows = (f32::from(b.size.height) / 21.).max(1.) as usize;
        let s = &self.values[i];
        let mut row = 0;
        let mut col = 0;
        let (mut left, mut first) = self.scroll[i];
        if active {
            row = s[..self.cursor].matches('\n').count();
            col = s[..self.cursor]
                .rsplit('\n')
                .next()
                .unwrap()
                .chars()
                .map(|c| cw(c, i == PASS))
                .sum();
            first = first.min(row).max((row + 1).saturating_sub(rows));
            left = left.min(col).max((col + 2).saturating_sub(cols));
            self.scroll[i] = (left, first)
        }
        let pos = |x: usize, y: usize| {
            b.origin
                + point(
                    px((x as f32 - left as f32) * 8.),
                    px((y as f32 - first as f32) * 21.),
                )
        };
        if s.is_empty() && (!active || self.marked().is_empty()) {
            terminal::draw_text(hint.to_owned(), b.origin, (14., 21.), DIM, false, w, cx)
        }
        let mut offset = 0;
        for (line, row_text) in s.split('\n').enumerate().take(first + rows) {
            if line >= first {
                let mut x = 0;
                for (j, c) in row_text.char_indices() {
                    let n = cw(c, i == PASS);
                    if x >= left + cols {
                        break;
                    }
                    if x >= left {
                        let p = pos(x, line);
                        if active && self.range().contains(&(offset + j)) {
                            w.paint_quad(fill(
                                Bounds::new(p, size(px(n as f32 * 8.), px(21.))),
                                rgb(0x46487b),
                            ))
                        }
                        let c = if i == PASS { '*' } else { c };
                        if !c.is_control() && c != ' ' {
                            terminal::draw_text(c.to_string(), p, (14., 21.), TEXT, false, w, cx)
                        }
                    }
                    x += n;
                }
            }
            offset += row_text.len() + 1;
        }
        if active {
            let p = pos(col, row);
            w.paint_quad(fill(Bounds::new(p, size(px(2.), px(20.))), rgb(accent)));
            if !self.marked().is_empty() && i != PASS {
                terminal::draw_text(
                    self.marked().to_string(),
                    p,
                    (14., 21.),
                    accent,
                    false,
                    w,
                    cx,
                )
            }
        }
    }
}
fn cw(c: char, mask: bool) -> usize {
    if mask {
        1
    } else if c == '\t' {
        4
    } else {
        c.width().unwrap_or(0)
    }
}

impl Desk {
    fn terminal_active(&self) -> Option<usize> {
        self.active
            .filter(|&i| self.tabs[i].board.pane == Pane::Terminal)
    }
    fn insert(&mut self, s: &str) {
        if self.picking || s.is_empty() {
            return;
        }
        if self.edit.active.is_some() {
            self.edit
                .replace(s, matches!(self.dialog, Some(Dialog::Edit(_))))
        } else if self.dialog.is_none()
            && let Some(i) = self.terminal_active()
        {
            self.tabs[i].term.input(s.as_bytes().to_vec())
        }
    }
    pub fn paste(&mut self, cx: &mut Cx) {
        if let Some(s) = cx.read_from_clipboard().and_then(|v| v.text()) {
            if self.edit.active.is_some() {
                self.insert(&s)
            } else if self.dialog.is_none()
                && let Some(i) = self.terminal_active()
            {
                if s.contains(['\r', '\n']) {
                    self.open(Dialog::Paste(s))
                } else {
                    self.tabs[i].term.paste(&s)
                }
            }
        }
    }
    pub fn keys(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Cx) {
        if self.picking {
            cx.stop_propagation();
            return;
        }
        let key = &e.keystroke;
        let k = key.key.as_str();
        let m = key.modifiers;
        let ctrl = m.control && !m.alt;
        let multi = matches!(self.dialog, Some(Dialog::Edit(_)));
        cx.notify();
        if k == "escape" && self.dialog.is_some() {
            self.cancel()
        } else if matches!(self.dialog, Some(Dialog::Preview(..))) && ctrl && k == "f" {
            self.edit.focus(1);
            self.edit.anchor = 0;
        } else if matches!(self.dialog, Some(Dialog::Preview(..)))
            && self.edit.active == Some(1)
            && k == "enter"
        {
            self.find_file(false)
        } else if matches!(k, "pageup" | "pagedown")
            && let Some(Dialog::Preview(path, index)) = &self.dialog
            && let Some(p) = &self.preview
        {
            let next = if k == "pageup" {
                index.saturating_sub(1)
            } else {
                (index + 1).min(preview::count(p.total) - 1)
            };
            if next != *index {
                self.preview_page(path.clone(), next)
            }
        } else if self.dialog.is_none()
            && k == "escape"
            && self.edit.active.is_none()
            && let Some(i) = self.active
            && self.tabs[i].board.pane != Pane::Terminal
        {
            self.pane(i, Pane::Terminal)
        } else if self.dialog.is_none()
            && ctrl
            && k == "f"
            && self
                .active
                .is_some_and(|i| self.tabs[i].board.pane == Pane::Processes)
        {
            self.edit.focus(PROCESS_FILTER);
            self.edit.anchor = 0;
        } else if self.dialog.is_none()
            && ctrl
            && m.shift
            && k == "f"
            && self.terminal_active().is_some()
        {
            self.open(Dialog::Find);
            self.edit.focus(0)
        } else if self.dialog.is_none() && ctrl && k == "n" {
            self.new_host()
        } else if self.dialog.is_none() && ctrl && k == "k" {
            self.page(Page::All);
            self.edit.focus(SEARCH)
        } else if self.dialog.is_none() && ctrl && k == "tab" && !self.tabs.is_empty() {
            let n = self.tabs.len();
            self.switch(Some(
                self.active
                    .map_or(0, |i| (i + if m.shift { n - 1 } else { 1 }) % n),
            ))
        } else if self.dialog.is_none()
            && ctrl
            && m.shift
            && k == "w"
            && let Some(i) = self.active
        {
            self.request_close(i)
        } else if ctrl && k == "v" && (m.shift || self.edit.active.is_some()) {
            self.paste(cx)
        } else if ctrl && k == "s" && multi {
            self.submit(w, cx)
        } else if k == "enter" && self.dialog.is_some() && !multi {
            if !matches!(
                self.dialog,
                Some(
                    Dialog::Trust(..)
                        | Dialog::Delete(_)
                        | Dialog::DropGroup(_)
                        | Dialog::ChooseGroup(_)
                        | Dialog::DropSnippet(_)
                        | Dialog::Quit
                        | Dialog::Remove(..)
                        | Dialog::Grant(_)
                        | Dialog::Forget(_)
                        | Dialog::Batch
                        | Dialog::Paste(_)
                )
            ) {
                self.submit(w, cx)
            }
        } else if let Some(i) = self.edit.active {
            match k {
                "escape" => self.edit.blur(),
                "a" if ctrl => {
                    self.edit.anchor = 0;
                    self.edit.cursor = self.edit.values[i].len()
                }
                "c" | "x" if ctrl => {
                    if i != PASS && !self.edit.range().is_empty() {
                        cx.write_to_clipboard(ClipboardItem::new_string(
                            self.edit.values[i][self.edit.range()].into(),
                        ));
                        if k == "x" {
                            self.insert("")
                        }
                    }
                }
                "enter" if multi => self.insert("\n"),
                "enter" if i == SEARCH && self.page != Page::Agent => self.quick(),
                "enter" if i == BAR => self.run_bar(),
                "tab" if multi => self.insert("    "),
                "tab" if i == BAR => self.complete(),
                "tab" => {
                    let order: &[usize] = match self.dialog {
                        Some(Dialog::Host(_)) if self.protocol == Protocol::Rdp => {
                            &[NAME, ADDR, PORT, GROUP, NOTE]
                        }
                        Some(Dialog::Host(_)) if self.key_mode => {
                            &[NAME, ADDR, PORT, USER, KEY, PASS, GROUP, NOTE]
                        }
                        Some(Dialog::Host(_)) => &[NAME, ADDR, PORT, USER, PASS, GROUP, NOTE],
                        Some(Dialog::Snippet(_)) => &[0, 1],
                        _ => &[i],
                    };
                    let n = order.len();
                    let at = order.iter().position(|v| *v == i).unwrap_or(0);
                    self.edit
                        .focus(order[(at + if m.shift { n - 1 } else { 1 }) % n])
                }
                "up" | "down" if i == BAR => {
                    let history = &self.tabs[self.active.unwrap()].history;
                    self.history_at = if k == "up" {
                        (self.history_at + 1).min(history.len())
                    } else {
                        self.history_at.saturating_sub(1)
                    };
                    self.edit.set(
                        BAR,
                        history
                            .get(history.len() - self.history_at)
                            .cloned()
                            .unwrap_or_default(),
                    );
                    self.edit.focus(BAR)
                }
                _ if ctrl => return,
                _ => {
                    if !self.edit.nav(k, m.shift) {
                        return;
                    }
                }
            }
        } else if self.dialog.is_none()
            && let Some(i) = self.terminal_active()
        {
            let term = &mut self.tabs[i].term;
            if ctrl && k == "c" && (m.shift || term.selected_rows().is_some()) {
                if let Some(s) = term.selected() {
                    cx.write_to_clipboard(ClipboardItem::new_string(s));
                    term.clear_selection()
                }
            } else if m.shift && k == "insert" {
                self.paste(cx)
            } else if m.shift && ["pageup", "pagedown"].contains(&k) {
                term.scroll(if k == "pageup" { 20 } else { -20 })
            } else if let Some(data) =
                terminal::key_bytes(key, term.parser.screen().application_cursor())
            {
                term.input(data)
            } else {
                return;
            }
        } else {
            return;
        }
        cx.stop_propagation()
    }
    pub fn field(&self, i: usize, hint: &'static str, cx: &Cx) -> Stateful<Div> {
        let entity = cx.entity();
        let accent = self.accent();
        base()
            .id(("field", i))
            .flex_1()
            .min_w_0()
            .h(px(38.))
            .px(px(10.))
            .flex()
            .items_center()
            .cursor_text()
            .bg(rgb(0x111527))
            .border_1()
            .border_color(rgb(if self.edit.active == Some(i) {
                accent
            } else {
                BORDER
            }))
            .overflow_hidden()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |d, e: &MouseDownEvent, _, cx| {
                    let n = d.edit.pos(i, e.position);
                    if d.edit.active != Some(i) {
                        d.edit.focus(i)
                    }
                    d.edit.move_to(n, e.modifiers.shift);
                    if e.click_count >= 2 {
                        d.edit.anchor = 0;
                        d.edit.cursor = d.edit.values[i].len()
                    }
                    cx.stop_propagation();
                    cx.notify()
                }),
            )
            .on_mouse_move(cx.listener(move |d, e: &MouseMoveEvent, _, cx| {
                if e.dragging() && d.edit.active == Some(i) {
                    let n = d.edit.pos(i, e.position);
                    d.edit.move_to(n, true);
                    cx.notify()
                }
            }))
            .child(
                canvas(
                    |_, _, _| (),
                    move |b, _, w, cx| {
                        entity.update(cx, |d, cx| d.edit.paint(i, b, hint, accent, w, cx));
                    },
                )
                .w_full()
                .h(px(if matches!(self.dialog, Some(Dialog::Edit(_))) {
                    336.
                } else {
                    21.
                })),
            )
    }
    fn insertion_point(&self) -> Option<Point<Pixels>> {
        if let Some(i) = self.edit.active {
            let v = &self.edit.values[i][..self.edit.cursor];
            let x = v
                .rsplit('\n')
                .next()?
                .chars()
                .map(|c| cw(c, i == PASS))
                .sum::<usize>();
            let (left, first) = self.edit.scroll[i];
            return Some(
                self.edit.bounds[i].origin
                    + point(
                        px(x.saturating_sub(left) as f32 * 8.),
                        px(v.matches('\n').count().saturating_sub(first) as f32 * 21.),
                    ),
            );
        }
        if self.dialog.is_some() {
            return None;
        }
        self.terminal_active().map(|i| self.tabs[i].term.caret())
    }
    pub fn input_handler(&self, cx: &Cx) -> impl IntoElement + use<> {
        let entity = cx.entity();
        let focus = self.focus.clone();
        canvas(
            |_, _, _| (),
            move |b, _, w, cx| {
                let d = entity.read(cx);
                native::caret(w, d.insertion_point());
                if d.edit.active.is_none() && (d.dialog.is_some() || d.terminal_active().is_none())
                {
                    return;
                }
                let target = if let Some(i) = d.edit.active {
                    d.edit.bounds[i]
                } else if let Some(i) = d.active {
                    d.tabs[i].term.area
                } else {
                    b
                };
                w.handle_input(&focus, ElementInputHandler::new(target, entity), cx)
            },
        )
        .absolute()
        .size_full()
    }
}
impl EntityInputHandler for Desk {
    fn text_for_range(
        &mut self,
        _: Range<usize>,
        _: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Cx,
    ) -> Option<String> {
        Some(self.edit.marked().to_string())
    }
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Cx,
    ) -> Option<UTF16Selection> {
        let n = self.edit.marked().encode_utf16().count();
        Some(UTF16Selection {
            range: n..n,
            reversed: false,
        })
    }
    fn marked_text_range(&self, _: &mut Window, _: &mut Cx) -> Option<Range<usize>> {
        (!self.edit.marked().is_empty()).then(|| 0..self.edit.marked().encode_utf16().count())
    }
    fn unmark_text(&mut self, _: &mut Window, cx: &mut Cx) {
        self.edit.marked.clear();
        cx.notify()
    }
    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Cx,
    ) {
        self.edit.marked.clear();
        self.insert(text);
        cx.notify()
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Cx,
    ) {
        self.edit.mark_epoch = native::ime_epoch();
        self.edit.marked = text.into();
        cx.notify()
    }
    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        mut b: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Cx,
    ) -> Option<Bounds<Pixels>> {
        b.origin = self.insertion_point()?;
        b.size = size(px(1.), px(21.));
        Some(b)
    }
    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Cx,
    ) -> Option<usize> {
        Some(0)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[::core::prelude::v1::test]
    fn unicode_edit() {
        let mut e = Editor::default();
        e.focus(0);
        e.replace("甲🌟乙", false);
        e.nav("left", false);
        e.nav("backspace", false);
        assert_eq!(e.values[0], "甲乙");
        e.nav("left", true);
        e.replace("丙", false);
        assert_eq!(e.values[0], "丙乙");
    }
}
