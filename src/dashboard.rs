use super::*;
use remote::{Process, human};
use view::*;

#[derive(Default, Clone, Copy, PartialEq)]
pub enum Pane {
    #[default]
    Terminal,
    Performance,
    Processes,
}
#[derive(Default, Clone, Copy, PartialEq)]
enum Sort {
    Pid,
    #[default]
    Cpu,
    Mem,
    Rss,
}
#[derive(Default)]
pub struct Board {
    pub pane: Pane,
    pub filter: String,
    pub paused: bool,
    rows: Vec<Process>,
    error: String,
    sort: Sort,
    ascending: bool,
    window: usize,
    updated: Option<Instant>,
}
impl Board {
    pub fn receive(&mut self, list: Result<Vec<Process>, String>) {
        match list {
            Ok(rows) => {
                self.rows = rows;
                self.sort_rows();
                self.error.clear();
                self.updated = Some(Instant::now());
            }
            Err(e) => self.error = e,
        }
    }
    fn order(&mut self, key: Sort) {
        self.ascending = if self.sort == key {
            !self.ascending
        } else {
            key == Sort::Pid
        };
        self.sort = key;
        self.sort_rows();
    }
    fn sort_rows(&mut self) {
        self.rows.sort_unstable_by(|a, b| {
            let cmp = match self.sort {
                Sort::Pid => a.pid.cmp(&b.pid),
                Sort::Cpu => a.cpu.total_cmp(&b.cpu),
                Sort::Mem => a.mem.total_cmp(&b.mem).then(a.rss.cmp(&b.rss)),
                Sort::Rss => a.rss.cmp(&b.rss),
            };
            (if self.ascending { cmp } else { cmp.reverse() }).then(a.pid.cmp(&b.pid))
        })
    }
    fn filtered(&self, query: &str) -> Vec<usize> {
        let q = query.trim().to_lowercase();
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                q.is_empty()
                    || p.name.to_lowercase().contains(&q)
                    || p.user.to_lowercase().contains(&q)
                    || p.pid.to_string().contains(&q)
            })
            .map(|(i, _)| i)
            .collect()
    }
}

const BLUE: u32 = 0x78c6ff;
fn plot(data: Vec<(u64, u64)>, window: usize, color: u32, network: bool) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, w, _| {
            let width = f32::from(bounds.size.width);
            let height = f32::from(bounds.size.height);
            let mut rect = |x: f32, y: f32, dx: f32, dy: f32, c: u32| {
                w.paint_quad(fill(
                    Bounds::new(bounds.origin + point(px(x), px(y)), size(px(dx), px(dy))),
                    rgb(c),
                ))
            };
            for i in 0..=4 {
                rect(
                    0.,
                    ((height - 1.) * i as f32 / 4.).floor(),
                    width,
                    1.,
                    BORDER,
                );
            }
            let peak = if network {
                data.iter()
                    .map(|(a, b)| (*a).max(*b))
                    .max()
                    .unwrap_or(0)
                    .max(1024)
            } else {
                100
            };
            let step = width / window as f32;
            let tint = match color {
                MINT => 0x234244,
                LILAC => 0x373458,
                GOLD => 0x473a35,
                _ => 0x243e5a,
            };
            for (n, (a, b)) in data.iter().enumerate() {
                let x = ((window - data.len() + n) as f32 * step).floor();
                let h = |v: u64| ((height - 4.) * (v as f32 / peak as f32).min(1.)).round() + 3.;
                let bar = if network { step * 0.46 } else { step - 2. };
                for (j, (v, c, shade)) in [(*a, color, tint), (*b, GOLD, 0x473a35)]
                    .into_iter()
                    .take(if network { 2 } else { 1 })
                    .enumerate()
                {
                    let left = x + step * 0.5 * j as f32;
                    rect(left, height - h(v), bar, h(v), shade);
                    rect(left, height - h(v), bar, 3., c);
                }
            }
        },
    )
    .size_full()
}
#[derive(Clone, Copy)]
enum Metric {
    Cpu,
    Memory,
    Disk,
    Network,
}
fn tile(t: &Tab, metric: Metric, window: usize) -> Div {
    let s = &t.stats;
    let data: Vec<_> = t
        .samples
        .iter()
        .skip(t.samples.len().saturating_sub(window))
        .map(|p| match metric {
            Metric::Cpu => (p.cpu, 0),
            Metric::Memory => (p.mem, 0),
            Metric::Disk => (p.disk, 0),
            Metric::Network => (p.down, p.up),
        })
        .collect();
    let net = matches!(metric, Metric::Network);
    let (name, value, detail, color) = match metric {
        Metric::Cpu => (
            "CPU 使用率",
            format!("{}%", s.cpu),
            format!("平均负载   {}", s.load),
            MINT,
        ),
        Metric::Memory => (
            "内存占用",
            format!("{}%", s.mem),
            format!("{} / {}", human(s.mem_used), human(s.total_mb << 20)),
            LILAC,
        ),
        Metric::Disk => (
            "根分区   /",
            format!("{}%", s.disk),
            format!("{} / {}", human(s.disk_used), human(s.disk_total)),
            GOLD,
        ),
        Metric::Network => (
            "网络吞吐",
            format!("↓ {}/s", human(s.down)),
            format!("↑ {}/s", human(s.up)),
            BLUE,
        ),
    };
    let peak = data.iter().map(|(a, b)| (*a).max(*b)).max().unwrap_or(0);
    let top = if net {
        format!("{}/s", human(peak.max(1024)))
    } else {
        "100%".into()
    };
    let peak = if net {
        format!("{}/s", human(peak))
    } else {
        format!("{peak}%")
    };
    let ready = !data.is_empty();
    let count = data.len();
    panel()
        .flex_1()
        .min_w_0()
        .h_full()
        .p(px(16.))
        .gap(px(8.))
        .child(
            row()
                .gap(px(9.))
                .child(dot(color))
                .child(title(name))
                .child(space())
                .when(ready, |r| {
                    r.child(mono(detail, if net { GOLD } else { SUB }, 14.))
                }),
        )
        .child(
            row()
                .child(
                    mono(if ready { value } else { "--".into() }, color, 25.)
                        .font_weight(FontWeight::BOLD),
                )
                .child(space())
                .when(ready, |r| r.child(label(format!("峰值  {peak}"), SUB, 13.))),
        )
        .child(
            row()
                .min_h_0()
                .flex_1()
                .gap(px(8.))
                .child(
                    col()
                        .justify_between()
                        .h_full()
                        .child(mono(top, DIM, 11.))
                        .child(mono("0", DIM, 11.)),
                )
                .child(
                    div()
                        .min_h_0()
                        .flex_1()
                        .h_full()
                        .overflow_hidden()
                        .child(plot(data, window, color, net)),
                ),
        )
        .child(
            row()
                .justify_between()
                .child(label(format!("最近 {count} 次采样"), DIM, 12.))
                .child(label("最新", SUB, 12.)),
        )
}

impl Desk {
    pub fn pane(&mut self, i: usize, pane: Pane) {
        self.edit.blur();
        let t = &mut self.tabs[i];
        if t.board.pane == pane {
            return;
        }
        let performance = t.board.pane == Pane::Performance;
        t.board.pane = pane;
        t.term.finish_selection();
        if !t.show_monitor && performance != (pane == Pane::Performance) {
            t.send(Control::Monitor(pane == Pane::Performance));
        }
        t.send(Control::Processes(
            pane == Pane::Processes && !t.board.paused,
        ));
    }
    pub fn pane_tabs(&self, i: usize, cx: &Cx) -> Div {
        let mut tabs = row()
            .p(px(2.))
            .gap(px(3.))
            .rounded(px(5.))
            .bg(rgb(DEEP))
            .flex_shrink_0();
        for (pane, name) in [
            (Pane::Terminal, "命令行"),
            (Pane::Performance, "性能趋势"),
            (Pane::Processes, "进程列表"),
        ] {
            let on = self.tabs[i].board.pane == pane;
            tabs = tabs.child(
                hit(cx, move |d, _, _| d.pane(i, pane))
                    .h(px(28.))
                    .px(px(11.))
                    .when(on, |v| {
                        v.bg(rgb(0x303953))
                            .border_b_2()
                            .border_color(rgb(self.accent()))
                    })
                    .child(label(name, if on { self.accent() } else { SUB }, 13.)),
            );
        }
        tabs
    }
    pub fn dashboard(&self, i: usize, cx: &Cx) -> Div {
        let t = &self.tabs[i];
        if t.board.pane == Pane::Processes {
            return self.processes(i, cx);
        }
        let window = [48, 24, 12][t.board.window];
        let mut head = row()
            .gap(px(12.))
            .child(self.icon("pulse", 21.))
            .child(label("性能趋势", TEXT, 20.).font_weight(FontWeight::BOLD))
            .child(label(
                if !t.monitor_error.is_empty() {
                    t.monitor_error.clone()
                } else if t.samples.is_empty() {
                    "等待采样…".into()
                } else {
                    format!(
                        "每 3 秒采样   ·   耗时 {} ms   ·   已运行 {} 天 {} 小时",
                        t.stats.ms,
                        t.stats.uptime / 86400,
                        t.stats.uptime / 3600 % 24
                    )
                },
                if t.monitor_error.is_empty() { SUB } else { RED },
                13.,
            ))
            .child(space());
        for (k, n) in [48, 24, 12].into_iter().enumerate().rev() {
            head = head.child(btn(
                format!("{n} 次"),
                if window == n { self.accent() } else { DIM },
                cx,
                move |d, _, _| d.tabs[i].board.window = k,
            ));
        }
        let mut body = col().p(px(22.)).gap(px(16.)).flex_1().min_h_0().child(head);
        for (l, r) in [
            (Metric::Cpu, Metric::Memory),
            (Metric::Disk, Metric::Network),
        ] {
            body = body.child(
                row()
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .gap(px(16.))
                    .child(tile(t, l, window))
                    .child(tile(t, r, window)),
            )
        }
        body.child(
            row()
                .gap(px(8.))
                .child(label("按 Esc 返回命令行", DIM, 13.))
                .child(space())
                .child(dot(BLUE))
                .child(label("接收", SUB, 12.))
                .child(dot(GOLD))
                .child(label("发送", SUB, 12.)),
        )
    }

    fn processes(&self, i: usize, cx: &Cx) -> Div {
        let b = &self.tabs[i].board;
        let visible = b.filtered(&self.edit.values[PROCESS_FILTER]);
        let count = visible.len();
        let a = self.accent();
        let mut body = col().p(px(20.)).gap(px(14.)).flex_1().min_h_0().child(
            row()
                .gap(px(12.))
                .child(self.icon("server", 21.))
                .child(label("进程列表", TEXT, 20.).font_weight(FontWeight::BOLD))
                .child(mono(format!("{count} / {}", b.rows.len()), a, 14.))
                .child(space())
                .child(div().w(px(300.)).flex().child(self.field(
                    PROCESS_FILTER,
                    "搜索名称、用户或 PID    Ctrl+F",
                    cx,
                )))
                .child(btn(
                    if b.paused {
                        "继续刷新"
                    } else {
                        "暂停刷新"
                    },
                    if b.paused { GOLD } else { a },
                    cx,
                    move |d, _, _| {
                        let t = &mut d.tabs[i];
                        t.board.paused = !t.board.paused;
                        t.send(Control::Processes(!t.board.paused));
                    },
                )),
        );
        let sort = |name: &'static str, key: Sort, width: f32| {
            let active = b.sort == key;
            let arrow = if !active {
                "↕"
            } else if b.ascending {
                "↑"
            } else {
                "↓"
            };
            text_btn(
                format!("{name} {arrow}"),
                if active { a } else { SUB },
                cx,
                move |d, _, _| d.tabs[i].board.order(key),
            )
            .w(px(width))
        };
        let head = row()
            .gap(px(8.))
            .bg(rgb(LIFT))
            .h(px(39.))
            .px(px(12.))
            .flex_shrink_0()
            .child(sort("PID", Sort::Pid, 84.))
            .child(label("进程名", SUB, 13.).flex_1())
            .child(label("用户", SUB, 13.).w(px(122.)))
            .child(label("状态", SUB, 13.).w(px(60.)))
            .child(sort("CPU %", Sort::Cpu, 106.))
            .child(sort("内存 %", Sort::Mem, 106.))
            .child(sort("常驻内存", Sort::Rss, 120.))
            .child(label("运行时长", SUB, 13.).w(px(114.)));
        let mut table = panel().flex_1().min_h_0().child(head);
        if count == 0 {
            let msg = if !b.error.is_empty() {
                b.error.as_str()
            } else if b.updated.is_some() {
                "没有匹配的进程"
            } else if b.paused {
                "刷新已暂停"
            } else {
                "正在读取进程…"
            };
            table = table.child(row().flex_1().justify_center().child(label(
                msg.to_owned(),
                SUB,
                15.,
            )));
        } else {
            let id = SharedString::from(format!(
                "proc-{}-{:?}-{}-{}",
                self.tabs[i].id, b.sort as u8, b.ascending, self.edit.values[PROCESS_FILTER]
            ));
            let list = uniform_list(
                id,
                count,
                cx.processor(move |d, r: std::ops::Range<usize>, _, _| {
                    let data = &d.tabs[i].board.rows;
                    r.filter_map(|n| {
                        let p = data.get(*visible.get(n)?)?;
                        let percent = |v: f64, c| {
                            mono(format!("{v:.1}%"), if v > 0. { c } else { DIM }, 14.)
                                .w(px(106.))
                                .text_center()
                        };
                        Some(
                            row()
                                .gap(px(8.))
                                .w_full()
                                .h(px(36.))
                                .px(px(12.))
                                .bg(rgb(if n % 2 == 0 { PANEL } else { 0x191e33 }))
                                .hover(|v| v.bg(rgb(HOVER)))
                                .child(mono(p.pid.to_string(), DIM, 14.).w(px(84.)).text_center())
                                .child(mono(p.name.clone(), TEXT, 14.).truncate().flex_1())
                                .child(mono(p.user.clone(), SUB, 14.).w(px(122.)).truncate())
                                .child(
                                    mono(
                                        p.state.clone(),
                                        if p.state.starts_with('R') { MINT } else { SUB },
                                        14.,
                                    )
                                    .w(px(60.))
                                    .truncate(),
                                )
                                .child(percent(p.cpu, MINT))
                                .child(percent(p.mem, LILAC))
                                .child(mono(human(p.rss), TEXT, 14.).w(px(120.)).text_center())
                                .child(mono(p.elapsed.clone(), SUB, 14.).w(px(114.)).truncate()),
                        )
                    })
                    .collect::<Vec<_>>()
                }),
            )
            .size_full();
            table = table.child(div().flex_1().min_h_0().child(list));
        }
        body = body.child(table);
        let note = if b.paused {
            "已暂停".into()
        } else if !b.error.is_empty() {
            b.error.clone()
        } else {
            format!(
                "每 3 秒刷新   ·   {} 秒前更新",
                b.updated.map_or(0, |x| x.elapsed().as_secs())
            )
        };
        body.child(
            row()
                .child(
                    label(note, if b.error.is_empty() { SUB } else { RED }, 13.)
                        .flex_1()
                        .truncate(),
                )
                .child(label(
                    "点击列名切换排序    ·    CPU 为 ps 统计的进程平均占用，可超过 100%",
                    DIM,
                    12.,
                )),
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[::core::prelude::v1::test]
    fn processes_sort_numerically_and_filter() {
        let mut b = Board::default();
        b.receive(Ok([(30, 9.9, 9.), (11, 121., 1.), (2, 8., 8.)]
            .map(|(pid, cpu, mem)| Process {
                pid,
                cpu,
                mem,
                user: "Sky".into(),
                name: format!("job {pid}"),
                state: "R".into(),
                rss: pid as u64,
                elapsed: "00:05".into(),
            })
            .into()));
        assert_eq!(b.rows[0].pid, 11);
        b.order(Sort::Mem);
        assert_eq!(b.rows[0].pid, 30);
        b.order(Sort::Mem);
        assert_eq!(b.rows[0].pid, 11);
        b.order(Sort::Pid);
        assert_eq!(b.rows[0].pid, 2);
        assert_eq!(b.filtered("sKy").len(), 3);
        assert_eq!(b.filtered("job 11"), vec![1]);
    }
}
