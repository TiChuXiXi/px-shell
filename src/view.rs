use super::*;
use std::cell::Cell;
use terminal::MONO;
pub const BG: u32 = 0x131628;
pub const PANEL: u32 = 0x1c2036;
pub const LIFT: u32 = 0x252b46;
pub const HOVER: u32 = 0x313857;
pub const BORDER: u32 = 0x373f60;
pub const DIM: u32 = 0x8b96b7;
pub const SUB: u32 = 0xb8c3e0;
pub const TEXT: u32 = 0xeef1ff;
pub const MINT: u32 = 0x71ebcb;
pub const GOLD: u32 = 0xffc47c;
pub const RED: u32 = 0xff8899;
pub const LILAC: u32 = 0xb4a3ff;
pub const DEEP: u32 = 0x0e1120;
pub const SIDE: f32 = 226.;

pub fn images() -> HashMap<&'static str, Arc<RenderImage>> {
    let mut images = HashMap::new();
    macro_rules! load {($($name:literal),*)=>{$({
        let mut rgba=::image::load_from_memory(include_bytes!(concat!("../assets/",$name,".png"))).unwrap().into_rgba8();
        for pixel in rgba.chunks_exact_mut(4){pixel.swap(0,2)}
        images.insert($name,Arc::new(RenderImage::new(vec![::image::Frame::new(rgba)])));
    })*}}
    load!(
        "sky0", "sky1", "sky2", "cat", "word", "camp", "chest", "home", "star", "cmd", "server",
        "folder", "gear", "key", "plus", "find", "edit", "book", "clock", "link", "upload", "down",
        "file", "pulse"
    );
    images
}
pub fn base() -> Div {
    div().rounded(px(4.))
}
pub fn row() -> Div {
    div().flex().items_center()
}
pub fn col() -> Div {
    div().flex().flex_col()
}
pub fn space() -> Div {
    div().flex_1().min_w_0()
}
pub fn panel() -> Div {
    col()
        .rounded(px(6.))
        .border_1()
        .border_color(rgb(BORDER))
        .bg(rgb(PANEL))
        .overflow_hidden()
}
pub fn label(s: impl Into<SharedString>, color: u32, sz: f32) -> Div {
    div()
        .text_color(rgb(color))
        .text_size(px(sz))
        .line_height(px(sz + 7.))
        .whitespace_nowrap()
        .child(s.into())
}
pub fn mono(s: impl Into<SharedString>, color: u32, sz: f32) -> Div {
    label(s, color, sz).font_family(MONO)
}
pub fn title(t: impl Into<SharedString>) -> Div {
    label(t, TEXT, 16.).font_weight(FontWeight::SEMIBOLD)
}
pub fn dot(c: u32) -> Div {
    div().size(px(7.)).flex_shrink_0().bg(rgb(c))
}
pub fn sep() -> Div {
    div().h(px(1.)).w_full().flex_shrink_0().bg(rgb(BORDER))
}
thread_local! {static NEXT_ID:Cell<usize>=const{Cell::new(0)};}
type Click = Stateful<Div>;
pub fn hit(cx: &Cx, f: impl Fn(&mut Desk, &mut Window, &mut Cx) + 'static) -> Click {
    let id = NEXT_ID.with(|n| n.replace(n.get() + 1));
    row()
        .id(("hit", id))
        .cursor_pointer()
        .rounded(px(4.))
        .flex_shrink_0()
        .hover(|v| v.bg(rgb(HOVER)))
        .active(|v| v.bg(rgb(0x414964)))
        .on_click(cx.listener(move |d, _, w, cx| {
            cx.stop_propagation();
            f(d, w, cx);
            cx.notify()
        }))
}
pub fn btn(
    text: impl Into<SharedString>,
    color: u32,
    cx: &Cx,
    f: impl Fn(&mut Desk, &mut Window, &mut Cx) + 'static,
) -> Click {
    hit(cx, f)
        .h(px(32.))
        .px(px(11.))
        .justify_center()
        .gap(px(7.))
        .bg(rgb(LIFT))
        .border_1()
        .border_color(rgb(BORDER))
        .child(label(text, color, 13.).font_weight(FontWeight::MEDIUM))
}
pub fn primary(
    text: impl Into<SharedString>,
    a: u32,
    cx: &Cx,
    f: impl Fn(&mut Desk, &mut Window, &mut Cx) + 'static,
) -> Click {
    hit(cx, f)
        .h(px(38.))
        .px(px(17.))
        .justify_center()
        .bg(rgb(a))
        .border_b(px(3.))
        .border_color(rgb(0x327889))
        .hover(|s| s.bg(rgb(0xacf6de)))
        .active(|s| s.bg(rgb(0x64c5ba)).border_b_0())
        .child(label(text, 0x112936, 14.).font_weight(FontWeight::BOLD))
}
pub fn text_btn(
    text: impl Into<SharedString>,
    color: u32,
    cx: &Cx,
    f: impl Fn(&mut Desk, &mut Window, &mut Cx) + 'static,
) -> Click {
    hit(cx, f)
        .px(px(8.))
        .h(px(28.))
        .justify_center()
        .child(label(text, color, 13.))
}
fn age(time: u64) -> String {
    let s = now().saturating_sub(time);
    if time == 0 {
        "未连接".into()
    } else if s < 60 {
        "刚刚".into()
    } else if s < 3600 {
        format!("{} 分钟前", s / 60)
    } else if s < 86400 {
        format!("{} 小时前", s / 3600)
    } else {
        format!("{} 天前", s / 86400)
    }
}
impl Desk {
    pub fn icon(&self, name: &str, k: f32) -> Img {
        img(self.images[name].clone()).size(px(k)).flex_shrink_0()
    }
    fn header(&self, w: &Window, cx: &Cx) -> Div {
        let a = self.accent();
        let mut bar = row()
            .h(px(48.))
            .w_full()
            .bg(rgb(DEEP))
            .border_b_1()
            .border_color(rgb(BORDER))
            .flex_shrink_0()
            .child(
                row()
                    .relative()
                    .child(native::caption(0, self.dialog.is_none() && !self.picking))
                    .w(px(SIDE))
                    .h_full()
                    .pl(px(17.))
                    .gap(px(9.))
                    .flex_shrink_0()
                    .child(self.icon("cat", 32.))
                    .child(self.icon("word", 0.).w(px(113.)).h(px(25.))),
            )
            .child(
                hit(cx, |d, _, _| d.page(Page::All))
                    .h_full()
                    .gap(px(9.))
                    .px(px(16.))
                    .rounded_none()
                    .when(self.active.is_none(), |s| {
                        s.bg(rgb(PANEL)).border_b_2().border_color(rgb(a))
                    })
                    .child(self.icon("home", 16.))
                    .child(label("连接管理", TEXT, 14.)),
            );
        let count = (((f32::from(w.viewport_size().width) - 622.) / 142.) as usize).max(1);
        let first = self.tab_first.min(self.tabs.len().saturating_sub(count));
        if self.tabs.len() > count {
            bar = bar.child(text_btn("‹", SUB, cx, |d, _, _| {
                d.tab_first = d.tab_first.saturating_sub(1)
            }))
        }
        for (i, t) in self.tabs.iter().enumerate().skip(first).take(count) {
            bar = bar.child(
                row()
                    .h_full()
                    .w(px(141.))
                    .border_r_1()
                    .border_color(rgb(PANEL))
                    .pr(px(5.))
                    .when(self.active == Some(i), |s| {
                        s.bg(rgb(PANEL)).border_b_2().border_color(rgb(a))
                    })
                    .child(
                        hit(cx, move |d, _, _| d.switch(Some(i)))
                            .h_full()
                            .flex_1()
                            .min_w_0()
                            .pl(px(10.))
                            .gap(px(8.))
                            .child(dot(if t.online {
                                MINT
                            } else if t.error.is_empty() {
                                GOLD
                            } else {
                                RED
                            }))
                            .child(label(t.title.clone(), TEXT, 13.).truncate().flex_1()),
                    )
                    .child(text_btn("×", DIM, cx, move |d, _, _| d.request_close(i))),
            );
        }
        if self.tabs.len() > count {
            bar = bar.child(text_btn("›", SUB, cx, move |d, _, _| {
                d.tab_first = (d.tab_first + 1).min(d.tabs.len().saturating_sub(count))
            }))
        }
        bar.child(
            hit(cx, |d, _, _| d.new_host())
                .size(px(33.))
                .justify_center()
                .child(self.icon("plus", 14.)),
        )
        .child(
            space()
                .h_full()
                .relative()
                .child(native::caption(1, self.dialog.is_none() && !self.picking)),
        )
        .child(
            hit(cx, |_, w, _| w.minimize_window())
                .w(px(45.))
                .h_full()
                .justify_center()
                .child(label("─", SUB, 15.)),
        )
        .child(
            hit(cx, |_, w, _| native::toggle_maximize(w))
                .w(px(45.))
                .h_full()
                .justify_center()
                .child(if w.is_maximized() {
                    div()
                        .relative()
                        .size(px(13.))
                        .child(
                            div()
                                .absolute()
                                .right_0()
                                .top_0()
                                .size(px(10.))
                                .border_1()
                                .border_color(rgb(SUB)),
                        )
                        .child(
                            div()
                                .absolute()
                                .left_0()
                                .bottom_0()
                                .bg(rgb(DEEP))
                                .size(px(10.))
                                .border_1()
                                .border_color(rgb(SUB)),
                        )
                } else {
                    div().size(px(12.)).border_1().border_color(rgb(SUB))
                }),
        )
        .child(
            hit(cx, |d, w, _| {
                if d.tabs.iter().any(|x| x.online) {
                    d.open(Dialog::Quit)
                } else {
                    w.remove_window()
                }
            })
            .w(px(45.))
            .h_full()
            .justify_center()
            .hover(|v| v.bg(rgb(0xa23751)))
            .child(label("×", TEXT, 21.)),
        )
    }
    fn nav(&self, icon: &str, name: &str, page: Page, n: Option<usize>, cx: &Cx) -> Click {
        let a = self.accent();
        let active = self.page == page && self.group.is_empty();
        hit(cx, move |d, _, _| d.page(page))
            .w_full()
            .h(px(41.))
            .gap(px(13.))
            .px(px(12.))
            .when(active, |s| {
                s.bg(rgb(0x303955)).border_l(px(3.)).border_color(rgb(a))
            })
            .child(self.icon(icon, 17.))
            .child(label(name.to_string(), if active { a } else { TEXT }, 14.))
            .child(space())
            .when_some(n, |s, n| {
                s.child(mono(n.to_string(), if active { a } else { DIM }, 14.))
            })
    }
    fn sidebar(&self, cx: &Cx) -> Div {
        let a = self.accent();
        let hosts = &self.book.hosts;
        let groups = self.book.group_counts();
        let mut list = col()
            .id("groups")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .gap(px(2.));
        for (name, n) in groups {
            let key = name.clone();
            let edit = name.clone();
            let mut item = row()
                .w_full()
                .h(px(36.))
                .flex_shrink_0()
                .when(self.group == name, |v| v.bg(rgb(HOVER)))
                .child(
                    hit(cx, move |d, _, _| {
                        if d.group == key {
                            d.page(Page::All)
                        } else {
                            d.page(Page::All);
                            d.group = key.clone()
                        }
                    })
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .px(px(10.))
                    .gap(px(8.))
                    .child(self.icon("folder", 15.))
                    .child(label(name.clone(), SUB, 14.).truncate().flex_1())
                    .child(mono(n.to_string(), DIM, 12.)),
                );
            if name != "默认" {
                item = item.child(text_btn("···", SUB, cx, move |d, _, _| {
                    d.open(Dialog::Group(Some(edit.clone())));
                    d.edit.set(0, edit.clone());
                    d.edit.focus(0)
                }));
            }
            list = list.child(item);
        }
        col()
            .w(px(SIDE))
            .flex_shrink_0()
            .h_full()
            .bg(rgb(PANEL))
            .border_r_1()
            .border_color(rgb(BORDER))
            .child(
                col()
                    .px(px(13.))
                    .pt(px(20.))
                    .gap(px(4.))
                    .child(
                        primary("＋   新建连接", a, cx, |d, _, _| d.new_host())
                            .h(px(42.))
                            .mb(px(11.)),
                    )
                    .child(self.nav("server", "全部主机", Page::All, Some(hosts.len()), cx))
                    .child(self.nav(
                        "star",
                        "我的收藏",
                        Page::Stars,
                        Some(hosts.iter().filter(|h| h.favorite).count()),
                        cx,
                    ))
                    .child(self.nav(
                        "clock",
                        "最近连接",
                        Page::Recent,
                        Some(hosts.iter().filter(|h| h.last > 0).count()),
                        cx,
                    ))
                    .child(self.nav(
                        "book",
                        "快捷命令",
                        Page::Snips,
                        Some(self.book.snippets.len()),
                        cx,
                    ))
                    .child(div().my(px(10.)).child(sep()))
                    .child(
                        row()
                            .h(px(30.))
                            .px(px(12.))
                            .justify_between()
                            .child(label("主机分组", DIM, 12.))
                            .child(text_btn("＋ 新建", a, cx, |d, _, _| {
                                d.open(Dialog::Group(None));
                                d.edit.focus(0)
                            })),
                    ),
            )
            .child(col().px(px(13.)).flex_1().min_h(px(38.)).child(list))
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(111.))
                    .min_h_0()
                    .overflow_hidden()
                    .child(
                        self.icon("camp", 0.)
                            .size_full()
                            .object_fit(ObjectFit::Cover),
                    )
                    .when(self.book.motion, |s| {
                        s.child(pixel::scene(self.frame, self.book.theme, true))
                    }),
            )
            .child(
                col()
                    .px(px(13.))
                    .py(px(9.))
                    .gap(px(2.))
                    .bg(rgb(0x111527))
                    .child(
                        hit(cx, |d, _, _| d.launch(None))
                            .px(px(12.))
                            .h(px(38.))
                            .gap(px(12.))
                            .child(self.icon("cmd", 17.))
                            .child(label("本地终端", SUB, 14.))
                            .child(space())
                            .child(mono("PS", DIM, 12.)),
                    )
                    .child(self.nav("link", "Agent 接入", Page::Agent, None, cx))
                    .child(self.nav("gear", "偏好设置", Page::Settings, None, cx)),
            )
    }
    fn banner(&self, h: f32, cx: &Cx) -> Div {
        let theme = self.book.theme;
        div()
            .relative()
            .w_full()
            .h(px(h))
            .flex_shrink_0()
            .overflow_hidden()
            .rounded(px(6.))
            .border_1()
            .border_color(rgb(0x62547f))
            .child(
                self.icon(["sky0", "sky1", "sky2"][theme], 0.)
                    .object_fit(ObjectFit::Cover)
                    .size_full()
                    .absolute(),
            )
            .when(self.book.motion, |s| {
                s.child(pixel::scene(self.frame, theme, false))
            })
            .child(
                self.icon("word", 0.)
                    .absolute()
                    .top(px(h * 0.23))
                    .left(px(34.))
                    .w(px(h * 1.55))
                    .h(px(h * 0.334)),
            )
            .child(
                row()
                    .absolute()
                    .bottom(px(19.))
                    .left(px(36.))
                    .gap(px(10.))
                    .px(px(11.))
                    .py(px(5.))
                    .bg(rgba(0x161831dc))
                    .rounded(px(3.))
                    .child(dot(self.accent()))
                    .child(mono("SSH  /  SFTP  /  RDP", TEXT, 13.))
                    .child(label("远程工作台", TEXT, 13.)),
            )
            .child(
                hit(cx, move |d, _, _| d.theme(theme + 1))
                    .absolute()
                    .right(px(14.))
                    .bottom(px(14.))
                    .gap(px(9.))
                    .px(px(10.))
                    .h(px(29.))
                    .bg(rgba(0x141630e0))
                    .child(label(
                        ["夕照驿站", "晴空海屿", "月下星港"][theme],
                        TEXT,
                        12.,
                    ))
                    .child(label("›", GOLD, 18.)),
            )
    }
    fn host_line(&self, h: &Host, cx: &Cx) -> Div {
        let a = self.accent();
        let id = h.id;
        let connected = self
            .tabs
            .iter()
            .any(|t| t.online && t.host.as_ref().is_some_and(|x| x.id == id));
        let mut line = row()
            .w_full()
            .h(px(67.))
            .flex_shrink_0()
            .px(px(13.))
            .border_b_1()
            .border_color(rgb(0x2b3150))
            .gap(px(10.));
        line = line
            .child(
                hit(cx, move |d, _, _| {
                    if let Some(x) = d.book.hosts.iter_mut().find(|x| x.id == id) {
                        x.favorite = !x.favorite;
                        d.save()
                    }
                })
                .size(px(29.))
                .justify_center()
                .child(
                    self.icon("star", 16.)
                        .opacity(if h.favorite { 1. } else { 0.24 }),
                ),
            )
            .child(
                row()
                    .id(("host", id as usize))
                    .cursor_pointer()
                    .rounded(px(4.))
                    .when(self.selected_host == Some(id), |r| r.bg(rgb(0x343e60)))
                    .hover(|r| r.bg(rgb(HOVER)))
                    .on_click(cx.listener(move |d, e: &ClickEvent, _, cx| {
                        let open = e.click_count() == 2 && d.selected_host == Some(id);
                        d.selected_host = Some(id);
                        d.edit.blur();
                        if open {
                            d.connect(id)
                        }
                        cx.stop_propagation();
                        cx.notify()
                    }))
                    .flex_1()
                    .min_w_0()
                    .h(px(55.))
                    .gap(px(11.))
                    .px(px(7.))
                    .child(self.icon("server", 20.))
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .child(
                                row()
                                    .gap(px(8.))
                                    .when(h.protocol == Protocol::Rdp, |s| {
                                        s.child(mono("RDP", GOLD, 12.).px(px(5.)).bg(rgb(BG)))
                                    })
                                    .child(title(h.name.clone()).truncate())
                                    .when(connected, |s| s.child(dot(MINT))),
                            )
                            .child(mono(h.target(), SUB, 13.).truncate()),
                    )
                    .child(
                        col()
                            .w(relative(0.29))
                            .min_w_0()
                            .child(label(h.group.clone(), GOLD, 13.).truncate())
                            .child(
                                label(
                                    if h.note.is_empty() {
                                        if h.protocol == Protocol::Rdp {
                                            "Windows 远程桌面".into()
                                        } else if h.key.is_empty() {
                                            "密码登录".into()
                                        } else {
                                            "私钥登录".into()
                                        }
                                    } else {
                                        h.note.clone()
                                    },
                                    DIM,
                                    12.,
                                )
                                .truncate(),
                            ),
                    )
                    .child(
                        label(
                            if connected {
                                "已连接".into()
                            } else {
                                age(h.last)
                            },
                            if connected { MINT } else { DIM },
                            13.,
                        )
                        .w(px(79.)),
                    ),
            )
            .child(text_btn("移组", LILAC, cx, move |d, _, _| {
                d.open(Dialog::MoveHost(id));
                d.edit.focus(0)
            }))
            .child(text_btn("编辑", SUB, cx, move |d, _, _| {
                if let Some(h) = d.host(id) {
                    d.form(h)
                }
            }))
            .child(btn("连接  ›", a, cx, move |d, _, _| d.connect(id)));
        line
    }
    fn library(&self, w: &Window, cx: &Cx) -> Div {
        let a = self.accent();
        let hits = self.visible_indices();
        let count = hits.len();
        let heading = if !self.group.is_empty() {
            self.group.clone()
        } else {
            match self.page {
                Page::Stars => "我的收藏",
                Page::Recent => "最近连接",
                _ => "全部主机",
            }
            .into()
        };
        let empty = self.book.hosts.is_empty();
        let mut body = col().size_full().p(px(22.)).gap(px(16.)).min_w_0();
        if self.page == Page::All && self.group.is_empty() {
            body = body.child(self.banner(
                pixel::banner_height(
                    f32::from(w.viewport_size().width),
                    f32::from(w.viewport_size().height),
                ),
                cx,
            ))
        }
        let mut list = col().min_h_0().flex_1();
        if hits.is_empty() {
            list = list
                .justify_center()
                .items_center()
                .gap(px(8.))
                .child(self.icon("chest", 0.).w(px(100.)).h(px(70.)))
                .child(title(if empty {
                    "添加第一台服务器"
                } else {
                    if !self.group.is_empty() && self.edit.values[SEARCH].is_empty() {
                        "分组里还没有主机"
                    } else {
                        "没有匹配的主机"
                    }
                }))
                .child(label(
                    if empty {
                        "单击选中主机，双击或按右侧「连接」打开会话。"
                    } else {
                        if !self.group.is_empty() && self.edit.values[SEARCH].is_empty() {
                            "在这里新建连接，或从全部主机中选择「移组」。"
                        } else {
                            "试试其他名称、地址或分组。"
                        }
                    },
                    DIM,
                    13.,
                ))
                .child(
                    row()
                        .gap(px(12.))
                        .pt(px(6.))
                        .child(btn("新建连接", a, cx, |d, _, _| d.new_host()))
                        .child(btn("从 FinalShell 导入", GOLD, cx, |d, w, cx| {
                            d.import(true, w, cx)
                        })),
                );
        }
        if count > 0 {
            list = list.child(
                uniform_list(
                    "hosts",
                    count,
                    cx.processor(move |d, range: std::ops::Range<usize>, _, cx| {
                        range
                            .map(|ix| d.host_line(&d.book.hosts[hits[ix]], cx))
                            .collect::<Vec<_>>()
                    }),
                )
                .size_full(),
            )
        }
        body.child(
            row()
                .gap(px(12.))
                .flex_shrink_0()
                .child(self.icon("find", 17.))
                .child(
                    self.field(
                        SEARCH,
                        "搜索主机，或输入 user@host:port、rdp://host    Ctrl+K",
                        cx,
                    )
                    .h(px(42.)),
                )
                .child(primary("快速连接   ↵", a, cx, |d, _, _| d.quick()).h(px(42.))),
        )
        .child(
            panel()
                .min_h_0()
                .flex_1()
                .child(
                    row()
                        .h(px(54.))
                        .flex_shrink_0()
                        .px(px(18.))
                        .gap(px(10.))
                        .child(self.icon("folder", 18.))
                        .child(title(heading).truncate())
                        .child(mono(format!("{count:02}"), DIM, 15.))
                        .when(
                            count > 0 && f32::from(w.viewport_size().width) > 1090.,
                            |s| s.child(label("单击选中 · 双击连接", DIM, 12.)),
                        )
                        .child(space())
                        .child(text_btn("批量连接", SUB, cx, |d, _, _| {
                            d.batch.clear();
                            d.open(Dialog::Batch)
                        }))
                        .child(btn("导入主机", SUB, cx, |d, _, _| {
                            d.open(Dialog::Import)
                        })),
                )
                .child(sep())
                .child(list),
        )
    }
    pub fn snippet_form(&mut self, n: Option<usize>) {
        self.open(Dialog::Snippet(n));
        if let Some(i) = n {
            let (name, s) = self.book.snippets[i].clone();
            self.edit.set(0, name);
            self.edit.set(1, s)
        }
        self.edit.focus(0)
    }
    fn snippets(&self, cx: &Cx) -> Div {
        let mut list = col().id("cmds").flex_1().min_h_0().overflow_y_scroll();
        for (i, (name, cmd)) in self.book.snippets.iter().enumerate() {
            list = list.child(
                row()
                    .h(px(70.))
                    .flex_shrink_0()
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .px(px(16.))
                    .gap(px(8.))
                    .child(self.icon("cmd", 18.))
                    .child(
                        col()
                            .pl(px(6.))
                            .min_w_0()
                            .flex_1()
                            .child(title(name.clone()))
                            .child(mono(cmd.clone(), SUB, 14.).truncate()),
                    )
                    .child(text_btn("编辑", SUB, cx, move |d, _, _| {
                        d.snippet_form(Some(i))
                    }))
                    .child(text_btn("删除", RED, cx, move |d, _, _| {
                        d.open(Dialog::DropSnippet(i))
                    }))
                    .child(btn("复制", MINT, cx, move |d, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(
                            d.book.snippets[i].1.clone(),
                        ));
                        d.say("已复制命令")
                    })),
            )
        }
        col()
            .p(px(24.))
            .size_full()
            .gap(px(16.))
            .child(
                row()
                    .gap(px(10.))
                    .child(self.icon("book", 20.))
                    .child(title("快捷命令"))
                    .child(space())
                    .child(primary("＋ 新建命令", self.accent(), cx, |d, _, _| {
                        d.snippet_form(None)
                    })),
            )
            .child(label(
                "在会话底部选择命令后可以先修改，再按回车执行。",
                SUB,
                14.,
            ))
            .child(panel().min_h_0().flex_1().child(list))
    }
    fn settings(&self, cx: &Cx) -> Div {
        let a = self.accent();
        let mut themes = row().gap(px(14.));
        for (i, n) in ["夕照驿站", "晴空海屿", "月下星港"].iter().enumerate() {
            themes = themes.child(
                hit(cx, move |d, _, _| d.theme(i))
                    .flex_1()
                    .flex_col()
                    .gap(px(10.))
                    .p(px(10.))
                    .bg(rgb(PANEL))
                    .border_1()
                    .border_color(rgb(if i == self.book.theme { a } else { BORDER }))
                    .child(
                        self.icon(&format!("sky{i}"), 0.)
                            .w_full()
                            .h(px(70.))
                            .object_fit(ObjectFit::Fill),
                    )
                    .child(label(*n, TEXT, 14.)),
            )
        }
        let mut keys = col().gap(px(10.));
        if self.book.trusted.is_empty() {
            keys = keys.child(label("确认过的服务器指纹会显示在这里。", DIM, 13.))
        }
        for (addr, key) in &self.book.trusted {
            let endpoint = addr.clone();
            keys = keys.child(
                row()
                    .gap(px(8.))
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .child(mono(addr.clone(), TEXT, 14.))
                            .child(mono(key.clone(), SUB, 13.).truncate()),
                    )
                    .child(text_btn("移除信任", RED, cx, move |d, _, _| {
                        d.open(Dialog::Forget(endpoint.clone()))
                    })),
            )
        }
        col().size_full().p(px(25.)).child(col().id("prefs").overflow_y_scroll().gap(px(17.))
            .child(title("偏好设置")).child(themes)
            .child(panel().flex_shrink_0().p(px(18.)).gap(px(12.))
                .child(row().gap(px(12.)).child(title("终端字号")).child(space())
                    .child(btn("−",SUB,cx,|d,_,_|d.font(-1))).child(mono(format!("{} px",self.book.font),a,15.)).child(btn("＋",SUB,cx,|d,_,_|d.font(1))))
                .child(sep()).child(row().child(title("像素场景与会话动效")).child(space()).child(btn(if self.book.motion{"已开启"}else{"已关闭"},a,cx,|d,_,_|{d.book.motion = !d.book.motion;d.save()})))
                .child(sep()).child(row().child(title("新会话自动采集 Linux 性能数据")).child(space()).child(btn(if self.book.monitor{"已开启"}else{"已关闭"},a,cx,|d,_,_|{d.book.monitor = !d.book.monitor;d.save()}))))
            .child(self.updates(cx))
            .child(title("信任的主机")).child(keys).child(sep()).child(title("键盘快捷键"))
            .child(label("Ctrl+N 新建连接    Ctrl+K 搜索    Ctrl+Tab 切换会话    Ctrl+Shift+W 关闭会话",SUB,14.))
            .child(label("Ctrl+Shift+C / V 复制与粘贴    Ctrl+Shift+F 查找    Ctrl+S 保存远程文本    Esc 返回终端",SUB,14.))
            .child(label(format!("配置目录   {}",store::folder().display()),DIM,13.)))
    }
    pub fn font(&mut self, delta: i8) {
        self.book.font = self.book.font.saturating_add_signed(delta).clamp(12, 24);
        self.save()
    }
}
impl Render for Desk {
    fn render(&mut self, w: &mut Window, cx: &mut Cx) -> impl IntoElement {
        NEXT_ID.with(|v| v.set(0));
        let a = self.accent();
        let overlay = self.dialog.clone().map(|d| match d {
            Dialog::Preview(path, index) => self.reader_window(path, index, w, cx),
            _ => self.modal(d, cx),
        });
        let main = if let Some(i) = self.active {
            self.session(i, w, cx)
        } else {
            let body = match self.page {
                Page::Snips => self.snippets(cx),
                Page::Agent => self.agent_page(cx),
                Page::Settings => self.settings(cx),
                _ => self.library(w, cx),
            };
            row()
                .size_full()
                .child(self.sidebar(cx))
                .child(div().flex_1().min_w_0().h_full().child(body))
        };
        let status = if let Some(i) = self.active {
            let t = &self.tabs[i];
            let (r, c) = t.term.parser.screen().size();
            format!(
                "{}   ·   {} × {}   ·   UTF-8",
                if t.host.is_some() { "SSH2" } else { "ConPTY" },
                c,
                r
            )
        } else {
            "Ctrl+N   新建连接       Ctrl+K   搜索主机".into()
        };
        col()
            .size_full()
            .relative()
            .overflow_hidden()
            .font_family("Microsoft YaHei UI")
            .text_color(rgb(TEXT))
            .text_size(px(14.))
            .bg(rgb(BG))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::keys))
            .on_mouse_move(cx.listener(|d, e: &MouseMoveEvent, w, cx| {
                if let Some(bottom) = d.drag_height
                    && e.dragging()
                {
                    d.file_height = (bottom - f32::from(e.position.y))
                        .clamp(130., (f32::from(w.viewport_size().height) - 330.).max(150.));
                    cx.notify()
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|d, _, _, _| d.drag_height = None),
            )
            .child(self.header(w, cx))
            .child(div().flex_1().min_h_0().child(main))
            .child(
                row()
                    .h(px(30.))
                    .px(px(17.))
                    .gap(px(10.))
                    .flex_shrink_0()
                    .bg(rgb(DEEP))
                    .border_t_1()
                    .border_color(rgb(BORDER))
                    .child(dot(a))
                    .child(label(
                        format!(
                            "{} 个在线会话",
                            self.tabs.iter().filter(|t| t.online).count()
                        ),
                        a,
                        12.,
                    ))
                    .child(space())
                    .when_some(
                        self.active
                            .filter(|&i| self.tabs[i].board.pane == Pane::Terminal)
                            .and_then(|i| self.tabs[i].term.selected_rows()),
                        |s, rows| {
                            s.child(label(
                                format!("已选 {rows} 行   ·   Ctrl+Shift+C 复制"),
                                a,
                                12.,
                            ))
                        },
                    )
                    .child(label(status, DIM, 12.))
                    .child(mono(
                        concat!("  PX SHELL  v", env!("CARGO_PKG_VERSION")),
                        SUB,
                        12.,
                    )),
            )
            .when_some(overlay, |s, d| s.child(d))
            .when(!self.toast.is_empty(), |s| {
                s.child(
                    base()
                        .absolute()
                        .right(px(24.))
                        .bottom(px(42.))
                        .bg(rgb(HOVER))
                        .border_l(px(3.))
                        .border_color(rgb(a))
                        .px(px(18.))
                        .py(px(12.))
                        .max_w(px(640.))
                        .child(self.toast.clone()),
                )
            })
            .when(self.picking, |s| {
                s.child(div().absolute().inset_0().occlude().bg(rgba(0x080a1966)))
            })
            .child(self.input_handler(cx))
    }
}
