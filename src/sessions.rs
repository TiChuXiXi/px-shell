use super::*;
use remote::{human, join, quote};
use view::*;

fn meter(
    name: &str,
    value: u64,
    color: u32,
    samples: impl Iterator<Item = u64>,
    ready: bool,
) -> Div {
    let values: Vec<_> = samples.collect();
    let mut chart = row().items_end().gap(px(2.)).h(px(33.)).w_full();
    for i in 0..32 {
        let v = values.len().checked_sub(32 - i).map(|idx| values[idx]);
        chart = chart.child(
            div()
                .flex_1()
                .h(px(v.map_or(2., |n| (n as f32 * 0.32).max(3.))))
                .bg(rgb(if v.is_some() { color } else { BORDER })),
        )
    }
    col()
        .gap(px(6.))
        .child(
            row()
                .justify_between()
                .child(label(name.to_owned(), SUB, 13.))
                .child(
                    mono(
                        if ready {
                            format!("{value}%")
                        } else {
                            "--".into()
                        },
                        color,
                        16.,
                    )
                    .font_weight(FontWeight::BOLD),
                ),
        )
        .child(chart)
}
fn current(t: &Tab) -> Option<&remote::Entry> {
    t.selected.and_then(|i| t.files.get(i))
}
impl Desk {
    fn monitor(&self, i: usize, cx: &Cx) -> Div {
        let t = &self.tabs[i];
        let s = &t.stats;
        let ready = t.online && t.monitor_error.is_empty() && !t.samples.is_empty();
        let mut inner = col()
            .id("monitor")
            .overflow_y_scroll()
            .gap(px(16.))
            .px(px(16.))
            .py(px(17.))
            .child(
                row()
                    .gap(px(9.))
                    .child(self.icon("pulse", 18.))
                    .child(title("主机监控"))
                    .child(space())
                    .child(dot(if ready { MINT } else { DIM })),
            )
            .child(sep());
        if ready {
            inner = inner
                .child(
                    row()
                        .justify_between()
                        .child(label("运行时间", SUB, 13.))
                        .child(mono(
                            format!(
                                "{}d {}h {}m",
                                s.uptime / 86400,
                                s.uptime / 3600 % 24,
                                s.uptime / 60 % 60
                            ),
                            TEXT,
                            13.,
                        )),
                )
                .child(
                    row()
                        .justify_between()
                        .child(label("平均负载", SUB, 13.))
                        .child(mono(s.load.clone(), TEXT, 13.)),
                )
        } else {
            inner = inner.child(label(
                if t.monitor_error.is_empty() {
                    "等待采样…".into()
                } else {
                    t.monitor_error.clone()
                },
                GOLD,
                12.,
            ))
        }
        inner = inner
            .child(meter(
                "CPU",
                s.cpu,
                MINT,
                t.samples.iter().map(|s| s.cpu),
                ready,
            ))
            .child(meter(
                &if ready {
                    format!("内存   ·   {:.1} GB", s.total_mb as f32 / 1024.)
                } else {
                    "内存".into()
                },
                s.mem,
                LILAC,
                t.samples.iter().map(|s| s.mem),
                ready,
            ))
            .child(meter(
                "磁盘   /",
                s.disk,
                GOLD,
                t.samples.iter().map(|s| s.disk),
                ready,
            ))
            .child(sep());
        if ready {
            inner = inner
                .child(self.disk_panel(i, cx))
                .child(sep())
                .child(
                    row()
                        .justify_between()
                        .child(label("↓ 接收", MINT, 13.))
                        .child(mono(format!("{}/s", human(s.down)), MINT, 14.)),
                )
                .child(
                    row()
                        .justify_between()
                        .child(label("↑ 发送", GOLD, 13.))
                        .child(mono(format!("{}/s", human(s.up)), GOLD, 14.)),
                )
                .child(
                    row()
                        .justify_between()
                        .child(label("采样耗时", DIM, 12.))
                        .child(mono(format!("{} ms", s.ms), SUB, 13.)),
                )
                .child(sep())
                .child(row().justify_between().child(title("进程")).child(mono(
                    "CPU%   MEM%",
                    DIM,
                    12.,
                )));
            let mut procs = col().gap(px(6.));
            for p in &s.processes {
                let v: Vec<_> = p.split_whitespace().collect();
                if v.len() >= 3 {
                    let len = v.len();
                    procs = procs.child(
                        row()
                            .child(mono(v[..len - 2].join(" "), TEXT, 13.).flex_1().truncate())
                            .child(mono(
                                format!("{:>5}  {:>5}", v[len - 2], v[len - 1]),
                                SUB,
                                13.,
                            )),
                    )
                }
            }
            inner = inner.child(procs);
        }
        col()
            .w(px(SIDE))
            .flex_shrink_0()
            .h_full()
            .bg(rgb(PANEL))
            .border_r_1()
            .border_color(rgb(BORDER))
            .child(inner)
    }
    fn disk_panel(&self, i: usize, cx: &Cx) -> Div {
        let tab = &self.tabs[i];
        let total = tab.stats.disk_total;
        let a = self.accent();
        let mut panel = col()
            .gap(px(7.))
            .flex_shrink_0()
            .child(
                row()
                    .justify_between()
                    .child(label("已用 / 总量", SUB, 12.))
                    .child(mono(
                        format!("{} / {}", human(tab.stats.disk_used), human(total)),
                        TEXT,
                        12.,
                    )),
            )
            .child(
                row()
                    .justify_between()
                    .child(text_btn(
                        if tab.disk_open {
                            "▾ 目录占用"
                        } else {
                            "▸ 目录占用"
                        },
                        a,
                        cx,
                        move |d, _, _| {
                            let t = &mut d.tabs[i];
                            t.disk_open = !t.disk_open;
                            if t.disk_open && !t.scanning && t.disk_usage.is_none() {
                                t.scanning = true;
                                t.send(Control::DiskUsage)
                            }
                        },
                    ))
                    .when(tab.disk_open && !tab.scanning, |s| {
                        s.child(text_btn("刷新", GOLD, cx, move |d, _, _| {
                            let t = &mut d.tabs[i];
                            t.scanning = true;
                            t.send(Control::DiskUsage)
                        }))
                    }),
            );
        if tab.disk_open {
            if tab.scanning {
                panel = panel.child(label("正在统计根目录…", GOLD, 12.))
            }
            match &tab.disk_usage {
                Some(Ok(u)) => {
                    panel = panel.child(label("根分区一级目录 · 占总容量", DIM, 12.));
                    if u.partial {
                        panel = panel.child(label("部分目录不可读或扫描超时", GOLD, 12.))
                    }
                    let rows = uniform_list(
                        ("disk", tab.id),
                        u.directories.len(),
                        cx.processor(move |d, r: std::ops::Range<usize>, _, _| {
                            let Some(Ok(data)) = &d.tabs[i].disk_usage else {
                                return vec![];
                            };
                            r.map(|j| {
                                let (name, used) = &data.directories[j];
                                let ratio = remote::percent(*used, total);
                                col()
                                    .w_full()
                                    .h(px(33.))
                                    .child(
                                        row()
                                            .gap(px(4.))
                                            .child(
                                                mono(name.clone(), TEXT, 12.).truncate().flex_1(),
                                            )
                                            .child(mono(human(*used), SUB, 12.))
                                            .child(mono(
                                                if *used > 0 && ratio == 0 {
                                                    "<1%".into()
                                                } else {
                                                    format!("{ratio}%")
                                                },
                                                GOLD,
                                                12.,
                                            )),
                                    )
                                    .child(
                                        div().bg(rgb(BORDER)).h(px(3.)).w_full().child(
                                            div()
                                                .h_full()
                                                .w(relative(
                                                    (*used as f32 / total.max(1) as f32)
                                                        .clamp(0., 1.),
                                                ))
                                                .bg(rgb(a)),
                                        ),
                                    )
                            })
                            .collect::<Vec<_>>()
                        }),
                    )
                    .w_full()
                    .h(px((u.directories.len().min(6) * 33) as f32));
                    panel = panel.child(rows)
                }
                Some(Err(e)) => {
                    panel = panel.child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(GOLD))
                            .child(e.clone()),
                    )
                }
                _ => {}
            }
        }
        panel
    }
    fn file_action(&mut self, i: usize, which: &str, w: &Window, cx: &mut Cx) {
        let t = &mut self.tabs[i];
        let Some(e) = current(t) else { return };
        let path = join(&t.path, &e.name);
        let name = e.name.clone();
        let dir = e.dir;
        match which {
            "open" if dir => t.op(Op::List(path)),
            "open" if e.size <= preview::EDIT_LIMIT => t.op(Op::Read(path)),
            "preview" | "open" => self.preview_page(path, 0),
            "copy" => {
                cx.write_to_clipboard(ClipboardItem::new_string(path));
                self.say("已复制远程路径")
            }
            "rename" => {
                self.open(Dialog::Rename(path));
                self.edit.set(0, name);
                self.edit.focus(0)
            }
            "remove" => self.open(Dialog::Remove(path, dir)),
            "download" if !dir => self.download(i, path, w, cx),
            _ => {}
        }
    }
    pub fn download(&mut self, i: usize, path: String, w: &Window, cx: &mut Cx) {
        let id = self.tabs[i].id;
        let name = path
            .rsplit('/')
            .next()
            .unwrap_or("download")
            .replace([':', '*', '?', '"', '<', '>', '|'], "_");
        self.pick(
            w,
            cx,
            move |dialog| {
                Ok(dialog
                    .set_title("下载为新文件")
                    .set_file_name(&name)
                    .save_file())
            },
            move |d, local| {
                if let Some(tab) = d.tabs.iter_mut().find(|t| t.id == id && t.online) {
                    tab.op(Op::Download(path, local))
                } else {
                    d.say("原会话已断开，下载已取消")
                }
            },
        )
    }
    fn files(&self, i: usize, w: &Window, cx: &Cx) -> Div {
        let a = self.accent();
        let t = &self.tabs[i];
        let mut tools = row()
            .gap(px(6.))
            .px(px(11.))
            .h(px(41.))
            .flex_shrink_0()
            .bg(rgb(LIFT))
            .child(self.icon("folder", 17.))
            .child(mono("SFTP", GOLD, 14.))
            .child(text_btn("主目录", SUB, cx, move |d, _, _| {
                d.tabs[i].op(Op::List(".".into()))
            }))
            .child(text_btn("↑", TEXT, cx, move |d, _, _| {
                let t = &mut d.tabs[i];
                t.op(Op::List(join(&t.path, "..")))
            }))
            .child(
                hit(cx, move |d, _, _| {
                    let path = d.tabs[i].path.clone();
                    d.open(Dialog::Path);
                    d.edit.set(0, path);
                    d.edit.focus(0)
                })
                .bg(rgb(BG))
                .flex_1()
                .min_w_0()
                .h(px(27.))
                .px(px(10.))
                .child(mono(t.path.clone(), TEXT, 14.).truncate()),
            )
            .child(text_btn("刷新", SUB, cx, move |d, _, _| {
                let t = &mut d.tabs[i];
                t.op(Op::List(t.path.clone()))
            }))
            .child(text_btn(
                if t.show_hidden {
                    "☑ 显示隐藏文件"
                } else {
                    "☐ 显示隐藏文件"
                },
                SUB,
                cx,
                move |d, _, _| {
                    d.tabs[i].show_hidden = !d.tabs[i].show_hidden;
                    d.tabs[i].selected = None
                },
            ))
            .child(text_btn("＋ 目录", SUB, cx, |d, _, _| {
                d.open(Dialog::NewDir);
                d.edit.focus(0)
            }))
            .child(text_btn("↑ 上传", a, cx, move |d, w, cx| {
                let id = d.tabs[i].id;
                let path = d.tabs[i].path.clone();
                d.pick(
                    w,
                    cx,
                    |dialog| Ok(dialog.pick_files()),
                    move |d, files| {
                        if let Some(i) = d
                            .tabs
                            .iter()
                            .position(|t| t.id == id && t.online && t.path == path)
                        {
                            d.upload(i, &files)
                        } else {
                            d.say("会话或目录已变化，上传已取消")
                        }
                    },
                );
            }));
        if f32::from(w.viewport_size().width) > 1140. {
            tools = tools.child(text_btn("终端进入", GOLD, cx, move |d, _, _| {
                let path = &d.tabs[i].path;
                if path.contains(char::is_control) {
                    d.say("路径中包含控制字符");
                    return;
                }
                d.edit.set(BAR, format!("cd -- {}", quote(path)));
                d.edit.focus(BAR)
            }))
        }
        let visible: Vec<usize> = t
            .files
            .iter()
            .enumerate()
            .filter_map(|(j, e)| (t.show_hidden || !e.name.starts_with('.')).then_some(j))
            .collect();
        let n = visible.len();
        let mut list = col().min_h_0().flex_1();
        if n > 0 {
            list = list.child(
                uniform_list(
                    SharedString::from(format!("sftp-{}-{}", t.id, t.path)),
                    n,
                    cx.processor(move |d, range: std::ops::Range<usize>, _, cx| {
                        let t = &d.tabs[i];
                        range
                            .map(|ix| {
                                let j = visible[ix];
                                let e = &t.files[j];
                                hit(cx, move |d, _, _| d.tabs[i].selected = Some(j))
                                    .id(("file", j))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |d, e: &MouseDownEvent, w, cx| {
                                            if e.click_count == 2 {
                                                d.tabs[i].selected = Some(j);
                                                d.file_action(i, "open", w, cx);
                                                cx.notify()
                                            }
                                        }),
                                    )
                                    .w_full()
                                    .h(px(30.))
                                    .px(px(16.))
                                    .gap(px(12.))
                                    .rounded_none()
                                    .when(t.selected == Some(j), |s| s.bg(rgb(0x384364)))
                                    .child(d.icon(if e.dir { "folder" } else { "file" }, 14.))
                                    .child(
                                        mono(e.name.clone(), if e.dir { GOLD } else { TEXT }, 14.)
                                            .truncate()
                                            .flex_1(),
                                    )
                                    .child(
                                        mono(
                                            if e.dir { "<DIR>".into() } else { human(e.size) },
                                            SUB,
                                            13.,
                                        )
                                        .w(px(100.)),
                                    )
                                    .child(mono(format!("{:04o}", e.mode), DIM, 13.).w(px(70.)))
                            })
                            .collect::<Vec<_>>()
                    }),
                )
                .size_full(),
            )
        }
        if n == 0 {
            list = list.child(label("暂无可见文件", DIM, 13.).p(px(16.)))
        }
        let mut status = row()
            .px(px(12.))
            .gap(px(6.))
            .h(px(34.))
            .flex_shrink_0()
            .border_t_1()
            .border_color(rgb(BORDER))
            .child(label(format!("{n} 项"), DIM, 12.))
            .child(text_btn("操作记录", LILAC, cx, |d, _, _| {
                d.open(Dialog::Activity)
            }))
            .child(label(t.file_status.clone(), a, 12.).flex_1().truncate());
        if let Some(e) = current(t) {
            for (k, label, color) in [
                ("open", if e.dir { "打开" } else { "编辑" }, a),
                ("preview", "预览", GOLD),
                ("download", "下载", a),
                ("copy", "复制路径", SUB),
                ("rename", "重命名", SUB),
                ("remove", "删除", RED),
            ] {
                if (matches!(k, "download" | "preview") && e.dir)
                    || (k == "open" && !e.dir && e.size > preview::EDIT_LIMIT)
                {
                    continue;
                }
                status = status.child(text_btn(label, color, cx, move |d, w, cx| {
                    d.file_action(i, k, w, cx)
                }))
            }
        } else {
            status = status.child(label(
                "双击打开目录或文本文件    ·    可拖入文件上传",
                DIM,
                12.,
            ))
        }
        let h = self
            .file_height
            .min((f32::from(w.viewport_size().height) - 330.).max(150.));
        col()
            .bg(rgb(PANEL))
            .h(px(h))
            .flex_shrink_0()
            .on_drop(cx.listener(move |d, paths: &ExternalPaths, _, cx| {
                d.upload(i, paths.paths());
                cx.notify()
            }))
            .child(
                div()
                    .h(px(5.))
                    .flex_shrink_0()
                    .bg(rgb(BORDER))
                    .cursor(CursorStyle::ResizeUpDown)
                    .hover(|s| s.bg(rgb(a)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |d, e: &MouseDownEvent, _, _| {
                            d.drag_height = Some(f32::from(e.position.y) + h)
                        }),
                    ),
            )
            .child(tools)
            .child(list)
            .child(status)
    }
    fn upload(&mut self, i: usize, files: &[std::path::PathBuf]) {
        for local in files {
            if !local.is_file() {
                self.say("仅支持上传普通文件");
                continue;
            }
            if let Some(name) = local.file_name().and_then(|s| s.to_str())
                && remote::valid_name(name)
            {
                let t = &mut self.tabs[i];
                t.op(Op::Upload(local.clone(), join(&t.path, name)))
            }
        }
    }
    fn command(&self, i: usize, cx: &Cx) -> Div {
        let q = &self.edit.values[BAR];
        let suggest = if self.edit.active == Some(BAR) && !q.is_empty() {
            self.tabs[i]
                .history
                .iter()
                .rev()
                .chain(self.book.snippets.iter().map(|s| &s.1))
                .find(|s| s.starts_with(q) && *s != q)
        } else {
            None
        };
        col()
            .flex_shrink_0()
            .bg(rgb(BG))
            .border_t_1()
            .border_color(rgb(BORDER))
            .when_some(suggest, |s, v| {
                s.child(
                    mono(format!("Tab  →  {v}"), self.accent(), 13.)
                        .px(px(18.))
                        .pt(px(4.))
                        .truncate(),
                )
            })
            .child(
                row()
                    .gap(px(10.))
                    .px(px(12.))
                    .h(px(53.))
                    .child(self.icon("cmd", 17.))
                    .child(self.field(BAR, "输入命令    ↑ ↓ 历史    Tab 补全    Esc 返回终端", cx))
                    .child(btn("快捷命令", LILAC, cx, |d, _, _| {
                        d.open(Dialog::PickSnippet)
                    }))
                    .child(primary("发送 ↵", self.accent(), cx, |d, _, _| d.run_bar()).h(px(34.))),
            )
    }
    pub fn session(&self, i: usize, w: &Window, cx: &Cx) -> Div {
        let t = &self.tabs[i];
        let a = self.accent();
        let entity = cx.entity();
        let font = self.book.font as f32;
        let mut header = row()
            .h(px(43.))
            .bg(rgb(PANEL))
            .px(px(14.))
            .gap(px(6.))
            .flex_shrink_0()
            .border_b_1()
            .border_color(rgb(BORDER))
            .child(dot(if t.online {
                MINT
            } else if t.error.is_empty() {
                GOLD
            } else {
                RED
            }))
            .child(
                mono(
                    t.host
                        .as_ref()
                        .map(|h| h.target())
                        .unwrap_or_else(|| "Windows PowerShell".into()),
                    TEXT,
                    14.,
                )
                .truncate()
                .min_w_0()
                .w(px(
                    (f32::from(w.viewport_size().width) - 714.).clamp(154., 192.)
                ))
                .flex_shrink_0(),
            )
            .when(t.host.is_some(), |s| s.child(self.pane_tabs(i, cx)))
            .child(space())
            .when(
                self.book.motion && t.online && f32::from(w.viewport_size().width) > 1100.,
                |s| s.child(pixel::signal(self.frame, a)),
            );
        if t.board.pane != Pane::Terminal && t.error.is_empty() {
            return col().size_full().child(header).child(self.dashboard(i, cx));
        }
        header = header
            .child(text_btn("A−", SUB, cx, |d, _, _| d.font(-1)))
            .child(text_btn("A＋", SUB, cx, |d, _, _| d.font(1)))
            .child(text_btn("查找", SUB, cx, |d, _, _| {
                d.open(Dialog::Find);
                d.edit.focus(0)
            }))
            .child(text_btn("复制", SUB, cx, move |d, _, cx| {
                let t = &mut d.tabs[i].term;
                let s = t.selected().unwrap_or_else(|| t.parser.screen().contents());
                cx.write_to_clipboard(ClipboardItem::new_string(s));
                d.say("已复制终端内容")
            }))
            .child(text_btn("粘贴", SUB, cx, |d, _, cx| {
                d.edit.blur();
                d.paste(cx)
            }));
        if let Some(host) = &t.host {
            let id = host.id;
            header = header
                .child(btn(
                    "侧栏",
                    if t.show_monitor { a } else { DIM },
                    cx,
                    move |d, _, _| {
                        let t = &mut d.tabs[i];
                        t.show_monitor = !t.show_monitor;
                        t.send(Control::Monitor(t.show_monitor))
                    },
                ))
                .child(btn(
                    "文件",
                    if t.show_files { GOLD } else { DIM },
                    cx,
                    move |d, _, _| d.tabs[i].show_files = !d.tabs[i].show_files,
                ))
                .child(text_btn("＋ 会话", a, cx, move |d, _, _| d.connect(id)))
        }
        let mut main = col().flex_1().min_w_0().h_full().bg(rgb(terminal::INK));
        if !t.error.is_empty() {
            let id = t.host.as_ref().map(|h| h.id);
            main = main.child(
                row()
                    .p(px(11.))
                    .gap(px(8.))
                    .bg(rgb(0x422a41))
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(rgb(RED))
                            .flex_1()
                            .child(t.error.clone()),
                    )
                    .child(btn("重新连接", TEXT, cx, move |d, _, _| {
                        d.close(i);
                        if let Some(id) = id {
                            d.connect(id)
                        } else {
                            d.launch(None)
                        }
                    }))
                    .when_some(id, |s, id| {
                        s.child(btn("编辑", TEXT, cx, move |d, _, _| {
                            if let Some(h) = d.host(id) {
                                d.form(h)
                            }
                        }))
                    }),
            )
        } else if !t.online {
            main = main.child(label("正在建立会话…", GOLD, 14.).p(px(12.)))
        }
        let terminal = div()
            .relative()
            .min_h_0()
            .flex_1()
            .p(px(12.))
            .overflow_hidden()
            .cursor_text()
            .on_scroll_wheel(cx.listener(move |d, e: &ScrollWheelEvent, _, cx| {
                let delta = match e.delta {
                    ScrollDelta::Lines(p) => p.y,
                    ScrollDelta::Pixels(p) => f32::from(p.y) / 18.,
                };
                if delta == 0. {
                    return;
                }
                d.tabs[i]
                    .term
                    .wheel((delta.abs().max(1.) * delta.signum()) as i32);
                cx.notify()
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |d, e: &MouseDownEvent, _, cx| {
                    d.edit.blur();
                    d.tabs[i].term.select(e.position, false);
                    cx.notify()
                }),
            )
            .on_mouse_move(cx.listener(move |d, e: &MouseMoveEvent, _, cx| {
                if e.dragging() && d.drag_height.is_none() {
                    d.tabs[i].term.select(e.position, true);
                    cx.notify()
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |d, _, _, _| d.tabs[i].term.finish_selection()),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(move |d, _, _, _| d.tabs[i].term.finish_selection()),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |d, _, _, cx| {
                    if let Some(s) = d.tabs[i].term.selected() {
                        cx.write_to_clipboard(ClipboardItem::new_string(s));
                        d.tabs[i].term.clear_selection()
                    } else {
                        d.edit.blur();
                        d.paste(cx)
                    }
                    cx.notify()
                }),
            )
            .child(
                canvas(
                    |_, _, _| (),
                    move |b, _, w, cx| {
                        entity.update(cx, |d, cx| {
                            if let Some(t) = d.tabs.get_mut(i) {
                                t.term.paint(b, font, a, w, cx);
                                if d.edit.active.is_none()
                                    && d.dialog.is_none()
                                    && !d.edit.marked().is_empty()
                                {
                                    terminal::draw_text(
                                        d.edit.marked().into(),
                                        t.term.caret(),
                                        (font, (font * 1.36).round()),
                                        a,
                                        false,
                                        w,
                                        cx,
                                    )
                                }
                            }
                        })
                    },
                )
                .size_full(),
            )
            .when(t.term.parser.screen().scrollback() > 0, |s| {
                s.child(
                    btn("回到底部 ↓", a, cx, move |d, _, _| {
                        d.tabs[i].term.scroll(i32::MIN)
                    })
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .absolute()
                    .right(px(18.))
                    .bottom(px(12.)),
                )
            });
        main = main.child(terminal).child(self.command(i, cx));
        if t.show_files {
            main = main.child(self.files(i, w, cx))
        }
        col().size_full().child(header).child(
            row()
                .flex_1()
                .min_h_0()
                .w_full()
                .when(t.show_monitor, |s| s.child(self.monitor(i, cx)))
                .child(main),
        )
    }
}
