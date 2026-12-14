use super::*;
use view::*;
const FIND: usize = 1;
const ROW: f32 = 23.;

#[derive(Default)]
pub struct Reader {
    pub running: bool,
    query: String,
    hits: Vec<preview::Found>,
    status: String,
    next: Option<u64>,
    selected: Option<u64>,
    jump: bool,
    scroll: UniformListScrollHandle,
    result_scroll: UniformListScrollHandle,
    pub dragging: Option<(bool, f32)>,
}

impl Reader {
    pub fn new_page(&mut self) {
        self.selected = None;
        self.scroll = UniformListScrollHandle::new();
        self.dragging = None;
        self.jump = false;
    }
    pub fn receive(&mut self, result: Result<preview::Batch, String>) {
        match result {
            Err(e) => {
                self.running = false;
                self.status = e
            }
            Ok(batch) => {
                self.hits.extend(batch.hits);
                self.next = batch.next;
                self.running = !batch.done;
                self.status = if self.running {
                    format!(
                        "已搜索 {}%   ·   {} 处",
                        remote::percent(batch.read, batch.total),
                        self.hits.len()
                    )
                } else if self.hits.is_empty() {
                    "未找到匹配内容".into()
                } else if self.next.is_some() {
                    format!("本批 {} 处", self.hits.len())
                } else {
                    format!("找到 {} 处", self.hits.len())
                }
            }
        }
    }
    fn handle(&self, results: bool) -> ScrollHandle {
        let handle = if results {
            &self.result_scroll
        } else {
            &self.scroll
        };
        handle.0.borrow().base_handle.clone()
    }
    pub fn drag(&self, y: Pixels) {
        if let Some((results, grab)) = self.dragging {
            let handle = self.handle(results);
            let (height, thumb, _, max) = geometry(&handle);
            let at = (f32::from(y - handle.bounds().top()) - grab) / (height - thumb).max(1.);
            handle.set_offset(point(px(0.), px(-max * at.clamp(0., 1.))));
        }
    }
}

fn geometry(h: &ScrollHandle) -> (f32, f32, f32, f32) {
    let height = f32::from(h.bounds().size.height).max(1.);
    let max = f32::from(h.max_offset().height).max(0.);
    let thumb = (height * height / (height + max)).max(26.).min(height);
    let top = (-f32::from(h.offset().y) / max.max(1.)).clamp(0., 1.) * (height - thumb);
    (height, thumb, top, max)
}
impl Desk {
    pub fn stop_search(&mut self) {
        if self.reader.running
            && let Some(i) = self.active
        {
            self.tabs[i].send(Control::File(Op::Search(None)));
        }
        self.search_id = self.search_id.wrapping_add(1);
        self.reader.running = false;
        self.reader.status = format!("已停止 · {} 处", self.reader.hits.len());
    }
    pub fn find_file(&mut self, more: bool) {
        let (Some(i), Some(Dialog::Preview(path, _))) = (self.active, self.dialog.clone()) else {
            return;
        };
        if !self.tabs[i].online {
            self.warning = "会话已断开".into();
            return;
        }
        let q = if more {
            self.reader.query.clone()
        } else {
            self.edit.values[FIND].clone()
        };
        if q.is_empty() || q.len() > 4096 {
            self.warning = "请输入 1–4096 字节的搜索内容".into();
            self.edit.focus(FIND);
            return;
        }
        let start = if more {
            self.reader.next.unwrap_or_default()
        } else {
            0
        };
        self.stop_search();
        self.warning.clear();
        self.reader = Reader {
            running: true,
            query: q.clone(),
            status: "正在搜索全文…".into(),
            scroll: self.reader.scroll.clone(),
            ..Default::default()
        };
        self.tabs[i].send(Control::File(Op::Search(Some(preview::Search {
            id: self.search_id,
            path,
            query: q,
            start,
        }))));
    }
    fn jump_match(&mut self, offset: u64) {
        let Some(Dialog::Preview(path, index)) = self.dialog.clone() else {
            return;
        };
        let to = offset / preview::PAGE_SIZE;
        if to != index || self.preview.is_none() {
            self.preview_page(path, to)
        }
        self.reader.selected = Some(offset);
        self.reader.jump = true;
    }
    fn scrollbar(&self, results: bool, cx: &Cx) -> Stateful<Div> {
        let handle = self.reader.handle(results);
        let a = self.accent();
        div()
            .id(("reader-track", results as usize))
            .w(px(13.))
            .h_full()
            .flex_shrink_0()
            .bg(rgb(BG))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(HOVER)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |d, e: &MouseDownEvent, _, cx| {
                    let h = d.reader.handle(results);
                    let (_, thumb, top, _) = geometry(&h);
                    let y = f32::from(e.position.y - h.bounds().top());
                    let delta = if (top..top + thumb).contains(&y) {
                        y - top
                    } else {
                        thumb / 2.
                    };
                    d.reader.dragging = Some((results, delta));
                    d.reader.drag(e.position.y);
                    cx.stop_propagation();
                    cx.notify()
                }),
            )
            .child(
                canvas(
                    |_, _, _| (),
                    move |b, _, w, _| {
                        let (_, thumb, top, max) = geometry(&handle);
                        w.paint_quad(fill(
                            Bounds::new(b.origin + point(px(2.), px(top)), size(px(9.), px(thumb))),
                            rgb(if max > 0. { a } else { BORDER }),
                        ));
                    },
                )
                .size_full(),
            )
    }
    fn result_list(&self, cx: &Cx) -> Div {
        let r = &self.reader;
        let mut body = col()
            .h_full()
            .w(px(268.))
            .flex_shrink_0()
            .bg(rgb(PANEL))
            .border_l_1()
            .border_color(rgb(BORDER))
            .child(
                row()
                    .h(px(42.))
                    .flex_shrink_0()
                    .px(px(10.))
                    .gap(px(6.))
                    .child(label(r.status.clone(), GOLD, 13.).truncate().flex_1())
                    .when(r.next.is_some(), |s| {
                        s.child(text_btn("下一批", MINT, cx, |d, _, _| d.find_file(true)))
                    })
                    .child(text_btn("×", SUB, cx, |d, _, _| {
                        d.stop_search();
                        d.reader = Reader {
                            scroll: d.reader.scroll.clone(),
                            ..Default::default()
                        };
                    })),
            )
            .child(sep());
        if !r.hits.is_empty() {
            let entries = uniform_list(
                "match-results",
                r.hits.len(),
                cx.processor(|d, range: std::ops::Range<usize>, _, cx| {
                    range
                        .map(|j| {
                            let result = &d.reader.hits[j];
                            let offset = result.offset;
                            let page = offset / preview::PAGE_SIZE + 1;
                            hit(cx, move |d, _, _| d.jump_match(offset))
                                .id(("match", j))
                                .w_full()
                                .h(px(59.))
                                .px(px(10.))
                                .border_b_1()
                                .border_color(rgb(BORDER))
                                .when(d.reader.selected == Some(offset), |s| s.bg(rgb(HOVER)))
                                .child(
                                    col()
                                        .min_w_0()
                                        .w_full()
                                        .child(mono(
                                            format!("#{:03}    第 {page} 页    ›", j + 1),
                                            d.accent(),
                                            12.,
                                        ))
                                        .child(mono(result.excerpt.clone(), TEXT, 13.).truncate()),
                                )
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(r.result_scroll.clone())
            .flex_1()
            .min_w_0()
            .h_full();
            body = body.child(
                row()
                    .min_h_0()
                    .flex_1()
                    .child(entries)
                    .child(self.scrollbar(true, cx)),
            );
        } else {
            body = body.child(
                div()
                    .p(px(16.))
                    .text_color(rgb(SUB))
                    .child(r.status.clone()),
            )
        }
        body
    }
    pub fn reader_window(&mut self, path: String, index: u64, w: &Window, cx: &Cx) -> Div {
        let a = self.accent();
        let active = self.active.unwrap();
        let view = w.viewport_size();
        let width = (f32::from(view.width) - 56.).min(1600.);
        let height = (f32::from(view.height) - 64.).min(1080.);
        let with_results = !self.reader.query.is_empty();
        let cols = ((width - 62. - if with_results { 268. } else { 0. }) / 8.5).max(18.) as usize;
        let mut body = row().flex_1().min_h_0().bg(rgb(DEEP));
        let mut footer = row().gap(px(7.)).px(px(15.)).h(px(60.)).flex_shrink_0();
        if let Some(p) = &mut self.preview {
            let changed = p.columns != cols;
            let old_top = if changed {
                let i = (-f32::from(self.reader.handle(false).offset().y) / ROW) as usize;
                p.rows.get(i).map(|r| r.offset)
            } else {
                None
            };
            p.layout(cols);
            if self.reader.jump {
                if let Some(offset) = self.reader.selected {
                    self.reader
                        .scroll
                        .scroll_to_item_strict(p.row_at(offset), ScrollStrategy::Center);
                }
                self.reader.jump = false;
            } else if let Some(offset) = old_top {
                self.reader
                    .scroll
                    .scroll_to_item_strict(p.row_at(offset), ScrollStrategy::Top);
            }
            let n = p.rows.len();
            let pages = preview::count(p.total);
            let total = p.total;
            let selected = self.reader.selected.map(|offset| p.row_at(offset));
            let lines = uniform_list(
                ("preview", index as usize),
                n,
                cx.processor(move |d, range: std::ops::Range<usize>, _, _| {
                    let Some(p) = &d.preview else { return vec![] };
                    range
                        .map(|j| {
                            let line = &p.rows[j].text;
                            let query = &d.reader.query;
                            let highlights = if query.is_empty() {
                                vec![]
                            } else {
                                line.match_indices(query)
                                    .map(|(at, s)| {
                                        (
                                            at..at + s.len(),
                                            HighlightStyle {
                                                background_color: Some(rgb(0xffcb71).into()),
                                                color: Some(rgb(DEEP).into()),
                                                ..Default::default()
                                            },
                                        )
                                    })
                                    .collect::<Vec<_>>()
                            };
                            row()
                                .w_full()
                                .h(px(ROW))
                                .px(px(14.))
                                .overflow_hidden()
                                .when(selected == Some(j), |s| {
                                    s.bg(rgb(0x394365)).border_l(px(3.)).border_color(rgb(GOLD))
                                })
                                .font_family(terminal::MONO)
                                .text_color(rgb(TEXT))
                                .text_size(px(15.))
                                .line_height(px(ROW))
                                .whitespace_nowrap()
                                .child(StyledText::new(line.clone()).with_highlights(highlights))
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(self.reader.scroll.clone())
            .h_full()
            .flex_1()
            .min_w_0();
            body = body.child(lines).child(self.scrollbar(false, cx));
            for (name, to) in [
                ("首页", 0),
                ("上一页", index.saturating_sub(1)),
                ("下一页", (index + 1).min(pages - 1)),
                ("末页", pages - 1),
            ] {
                let target = path.clone();
                footer = footer.child(btn(
                    name,
                    if to == index { DIM } else { a },
                    cx,
                    move |d, _, _| {
                        if to != index {
                            d.preview_page(target.clone(), to)
                        }
                    },
                ))
            }
            footer = footer
                .child(
                    div()
                        .flex()
                        .w(px(76.))
                        .child(self.field(0, "页码", cx).h(px(32.))),
                )
                .child(btn("跳转", GOLD, cx, Self::submit))
                .child(mono(format!("{} / {pages} 页", index + 1), SUB, 13.))
                .child(space())
                .child(mono(
                    format!("UTF-8  ·  {}", remote::human(total)),
                    DIM,
                    13.,
                ))
                .child(btn("复制本页", SUB, cx, |d, _, cx| {
                    if let Some(p) = &d.preview {
                        cx.write_to_clipboard(ClipboardItem::new_string(p.text.clone()));
                        d.say("已复制本页原文")
                    }
                }));
        } else {
            body = body.child(
                label(
                    if self.warning.is_empty() {
                        "正在读取远程文本…"
                    } else {
                        "当前页不可用"
                    },
                    DIM,
                    14.,
                )
                .flex_1()
                .p(px(20.)),
            );
            footer = footer.child(space())
        }
        if with_results {
            body = body.child(self.result_list(cx))
        }
        let download = path.clone();
        div()
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x080a19d8))
            .on_mouse_move(cx.listener(|d, e: &MouseMoveEvent, _, cx| {
                if d.reader.dragging.is_some() {
                    if e.dragging() {
                        d.reader.drag(e.position.y);
                        cx.notify()
                    } else {
                        d.reader.dragging = None
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|d, _, _, _| d.reader.dragging = None),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|d, _, _, _| d.reader.dragging = None),
            )
            .child(
                panel()
                    .w(px(width))
                    .h(px(height))
                    .shadow_xl()
                    .child(
                        row()
                            .h(px(52.))
                            .px(px(17.))
                            .gap(px(10.))
                            .flex_shrink_0()
                            .bg(rgb(LIFT))
                            .child(self.icon("file", 19.))
                            .child(title("远程文本  ·  只读"))
                            .child(mono(path, GOLD, 14.).truncate().flex_1())
                            .child(btn("下载原文件", a, cx, move |d, w, cx| {
                                d.download(active, download.clone(), w, cx)
                            }))
                            .child(text_btn("×", TEXT, cx, |d, _, _| d.cancel())),
                    )
                    .child(
                        row()
                            .h(px(56.))
                            .px(px(16.))
                            .flex_shrink_0()
                            .gap(px(10.))
                            .child(self.icon("find", 17.))
                            .child(
                                self.field(FIND, "全文搜索，区分大小写    Ctrl+F", cx)
                                    .h(px(34.)),
                            )
                            .child(
                                primary("搜索全文", a, cx, |d, _, _| d.find_file(false)).h(px(34.)),
                            )
                            .when(self.reader.running, |s| {
                                s.child(btn("停止", RED, cx, |d, _, _| d.stop_search()))
                            })
                            .when(width > 1000., |s| {
                                s.child(label("PgUp / PgDn 翻页", DIM, 12.))
                            }),
                    )
                    .child(sep())
                    .child(body)
                    .child(sep())
                    .when(!self.warning.is_empty(), |s| {
                        s.child(label(self.warning.clone(), RED, 13.).truncate().mx(px(16.)))
                    })
                    .child(footer.child(btn("关闭", SUB, cx, |d, _, _| d.cancel()))),
            )
    }
}
