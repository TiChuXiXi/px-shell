use super::*;
use view::*;

impl Desk {
    // IFileDialog runs a nested Windows message loop. Never enter it while GPUI
    // holds the App borrow in a click listener. Only the result returns to the UI.
    pub fn pick<T: Send + 'static>(
        &mut self,
        w: &Window,
        cx: &mut Cx,
        choose: impl FnOnce(rfd::FileDialog) -> anyhow::Result<Option<T>> + Send + 'static,
        apply: impl FnOnce(&mut Desk, T) + 'static,
    ) {
        if self.picking {
            return;
        }
        self.picking = true;
        let dialog = rfd::FileDialog::new().set_parent(&native::DialogParent(w));
        let job = tokio::task::spawn_blocking(move || choose(dialog));
        cx.spawn(async move |weak, cx| {
            let result = job.await.map_err(anyhow::Error::from).and_then(|x| x);
            let _ = weak.update(cx, |d, cx| {
                d.picking = false;
                match result {
                    Ok(Some(v)) => apply(d, v),
                    Ok(None) => {}
                    Err(e) => d.say(format!("文件操作失败 · {e}")),
                }
                d.ask_trust();
                cx.notify()
            });
        })
        .detach();
    }
    pub fn import(&mut self, from_final: bool, w: &Window, cx: &mut Cx) {
        self.pick(
            w,
            cx,
            move |dialog| {
                let path = if from_final {
                    dialog
                        .set_title("选择 FinalShell 的 conn 目录")
                        .pick_folder()
                } else {
                    dialog.set_title("选择 OpenSSH config 文件").pick_file()
                };
                path.as_deref().map(Book::read_import).transpose()
            },
            |d, hosts| {
                let n = d.book.merge(hosts);
                if d.dialog == Some(Dialog::Import) {
                    d.dismiss()
                }
                d.page(Page::All);
                d.say(format!("已导入 {n} 台主机，跳过重复地址和无效记录"));
                if n > 0 {
                    d.save()
                }
            },
        )
    }
    pub fn preview_page(&mut self, path: String, index: u64) {
        let Some(i) = self.active else { return };
        if !self.tabs[i].online {
            self.say("会话已断开，请重新连接");
            return;
        }
        self.open(Dialog::Preview(path.clone(), index));
        self.edit.set(0, (index + 1).to_string());
        self.tabs[i].op(Op::Preview(path, index))
    }
    pub fn submit(&mut self, w: &mut Window, _: &mut Cx) {
        let Some(action) = self.dialog.clone() else {
            return;
        };
        let value = self.edit.values[0].trim().to_string();
        let mut op = None;
        match action {
            Dialog::Find => {
                if !self.tabs[self.active.unwrap()].term.find(&value) {
                    self.warning = "没有找到匹配的输出".into();
                    return;
                }
            }
            Dialog::Activity => return,
            Dialog::Preview(path, _) => {
                let Some(page) = &self.preview else { return };
                let pages = preview::count(page.total);
                match value.parse::<u64>() {
                    Ok(n) if (1..=pages).contains(&n) => self.preview_page(path, n - 1),
                    _ => self.warning = format!("页码范围为 1–{pages}"),
                }
                return;
            }
            Dialog::Host(_) => {
                if let Err(e) = self.submit_host(true) {
                    self.warning = e.to_string()
                }
                return;
            }
            Dialog::Trust(..) => {
                self.trust_key(true);
                return;
            }
            Dialog::Delete(id) => {
                self.book.hosts.retain(|x| x.id != id);
                self.save()
            }
            Dialog::Close(i) => self.close(i),
            Dialog::Quit => {
                w.remove_window();
                return;
            }
            Dialog::Forget(endpoint) => {
                self.book.trusted.remove(&endpoint);
                self.save()
            }
            Dialog::Snippet(index) => {
                let s = self.edit.values[1].trim().to_owned();
                if value.is_empty() || s.is_empty() {
                    self.warning = "请填写名称与命令".into();
                    return;
                }
                if let Some(i) = index {
                    self.book.snippets[i] = (value, s)
                } else {
                    self.book.snippets.push((value, s))
                }
                self.save()
            }
            Dialog::DropSnippet(i) => {
                self.book.snippets.remove(i);
                self.save()
            }
            Dialog::Batch => {
                if self.batch.is_empty() {
                    self.warning = "请勾选要连接的主机".into();
                    return;
                }
                let ids: Vec<_> = self.batch.iter().map(|x| *x as u64).collect();
                self.dismiss();
                for id in ids {
                    self.connect(id);
                    if self.dialog.is_some() {
                        break;
                    }
                }
                return;
            }
            Dialog::Paste(s) => {
                if let Some(i) = self.active {
                    self.tabs[i].term.paste(&s)
                }
            }
            Dialog::Path => {
                if value.is_empty() {
                    self.warning = "请填写路径".into();
                    return;
                }
                op = Some(Op::List(value))
            }
            Dialog::NewDir | Dialog::Rename(_) => {
                if !remote::valid_name(&value) {
                    self.warning = "请输入单个有效名称".into();
                    return;
                }
                let target = remote::join(&self.tabs[self.active.unwrap()].path, &value);
                op = Some(if let Dialog::Rename(old) = action {
                    Op::Rename(old, target)
                } else {
                    Op::Mkdir(target)
                })
            }
            Dialog::Remove(path, dir) => op = Some(Op::Remove(path, dir)),
            Dialog::Edit(path) => {
                let data = self.edit.values[0].clone();
                let data = if self.original.contains("\r\n") {
                    data.replace('\n', "\r\n")
                } else {
                    data
                };
                op = Some(Op::Write(path, self.original.clone(), data));
            }
            Dialog::Import | Dialog::PickSnippet => return,
        }
        if let Some(op) = op
            && let Some(i) = self.active
        {
            self.tabs[i].op(op)
        }
        self.dismiss()
    }
    fn form_row(&self, name: &str, index: usize, hint: &'static str, cx: &Cx) -> Div {
        row()
            .gap(px(12.))
            .child(label(name.to_owned(), SUB, 14.).w(px(76.)))
            .child(self.field(index, hint, cx))
    }
    pub fn modal(&self, action: Dialog, cx: &Cx) -> Div {
        let a = self.accent();
        let mut width = 502.;
        let mut ok = "确认";
        let mut danger = false;
        let mut content = col().gap(px(if matches!(action, Dialog::Host(..)) {
            8.
        } else {
            12.
        }));
        let mut footer = row().gap(px(9.));
        let mut headline = "确认操作".to_string();
        match action {
            Dialog::Activity => {
                headline = "SFTP 操作记录".into();
                width = 620.;
                ok = "";
                let tab = &self.tabs[self.active.unwrap()];
                content = content.child(label(
                    "仅保留当前会话最近 100 条操作与结果，最新记录在上方。",
                    SUB,
                    13.,
                ));
                let mut list = col()
                    .id("activity")
                    .max_h(px(318.))
                    .overflow_y_scroll()
                    .gap(px(8.));
                if tab.activity.is_empty() {
                    list = list.child(label("暂无记录", DIM, 14.))
                }
                for msg in &tab.activity {
                    list = list.child(
                        div()
                            .text_color(rgb(if msg.starts_with("操作完成") {
                                MINT
                            } else if msg.contains("失败") {
                                RED
                            } else {
                                TEXT
                            }))
                            .child(msg.clone()),
                    )
                }
                content = content.child(list)
            }
            Dialog::Find => {
                headline = "查找终端输出".into();
                ok = "定位";
                content =
                    content.child(row().child(self.field(0, "在回滚区定位最近一次匹配的行", cx)))
            }
            Dialog::Host(id) => {
                width = 570.;
                headline = if id == 0 {
                    "新建连接"
                } else if self.protocol == Protocol::Rdp {
                    "编辑 Windows 远程桌面"
                } else {
                    "编辑 SSH 连接"
                }
                .into();
                ok = "保存并连接";
                let rdp = self.protocol == Protocol::Rdp;
                if id == 0 {
                    content = content.child(
                        row()
                            .gap(px(10.))
                            .child(label("连接类型", SUB, 14.).w(px(78.)))
                            .child(btn(
                                "SSH 终端",
                                if rdp { SUB } else { a },
                                cx,
                                |d, _, _| d.choose_protocol(Protocol::Ssh),
                            ))
                            .child(btn(
                                "RDP  Windows 远程桌面",
                                if rdp { GOLD } else { SUB },
                                cx,
                                |d, _, _| d.choose_protocol(Protocol::Rdp),
                            )),
                    );
                }
                content = content
                    .child(self.form_row("连接名称", NAME, "可选，默认使用主机地址", cx))
                    .child(
                        row()
                            .gap(px(12.))
                            .child(label("主机", SUB, 14.).w(px(76.)))
                            .child(self.field(ADDR, "域名、IPv4 或 IPv6", cx))
                            .child(label("端口", SUB, 13.))
                            .child(div().w(px(76.)).flex().child(self.field(
                                PORT,
                                if rdp { "3389" } else { "22" },
                                cx,
                            ))),
                    );
                if rdp {
                    content = content
                        .child(
                            row()
                                .gap(px(12.))
                                .child(label("显示模式", SUB, 14.).w(px(76.)))
                                .child(btn(
                                    "系统默认",
                                    if self.fullscreen { SUB } else { a },
                                    cx,
                                    |d, _, _| d.fullscreen = false,
                                ))
                                .child(btn(
                                    "全屏",
                                    if self.fullscreen { a } else { SUB },
                                    cx,
                                    |d, _, _| d.fullscreen = true,
                                )),
                        )
                        .child(
                            label(
                                "在系统远程桌面窗口中打开，登录与凭据保存由 Windows 管理。",
                                SUB,
                                13.,
                            )
                            .ml(px(88.)),
                        );
                } else {
                    content = content
                        .child(self.form_row("用户名", USER, "登录账号", cx))
                        .child(
                            row()
                                .gap(px(12.))
                                .child(label("认证方式", SUB, 14.).w(px(76.)))
                                .child(btn(
                                    "密码",
                                    if self.key_mode { SUB } else { a },
                                    cx,
                                    |d, _, _| {
                                        if d.key_mode {
                                            d.key_mode = false;
                                            d.edit.values[PASS].zeroize();
                                            d.edit.focus(PASS)
                                        }
                                    },
                                ))
                                .child(btn(
                                    "SSH 私钥",
                                    if self.key_mode { a } else { SUB },
                                    cx,
                                    |d, _, _| {
                                        if !d.key_mode {
                                            d.key_mode = true;
                                            d.edit.values[PASS].zeroize();
                                            d.edit.focus(KEY)
                                        }
                                    },
                                )),
                        );
                    if self.key_mode {
                        content = content.child(
                            row()
                                .gap(px(12.))
                                .child(label("私钥文件", SUB, 14.).w(px(76.)))
                                .child(self.field(KEY, "OpenSSH / PEM 文件路径", cx))
                                .child(btn("浏览", a, cx, |d, w, cx| {
                                    d.pick(
                                        w,
                                        cx,
                                        |dialog| Ok(dialog.pick_file()),
                                        |d, path| {
                                            d.edit.set(KEY, path.display().to_string());
                                            d.edit.focus(PASS)
                                        },
                                    );
                                })),
                        )
                    }
                    content = content
                        .child(
                            self.form_row(
                                if self.key_mode {
                                    "私钥口令"
                                } else {
                                    "密码"
                                },
                                PASS,
                                if self.remember
                                    && self
                                        .book
                                        .hosts
                                        .iter()
                                        .any(|h| h.id == id && !h.secret.is_empty())
                                {
                                    "已保存，留空保留原凭据"
                                } else if self.key_mode {
                                    "未加密的私钥可留空"
                                } else {
                                    "登录密码"
                                },
                                cx,
                            ),
                        )
                        .child(
                            hit(cx, |d, _, _| d.remember = !d.remember)
                                .ml(px(86.))
                                .gap(px(8.))
                                .h(px(23.))
                                .child(label(if self.remember { "☑" } else { "☐" }, a, 17.))
                                .child(label("记住凭据，用当前 Windows 账户加密", SUB, 13.)),
                        );
                }
                content = content
                    .child(self.form_row("分组", GROUP, "例如 生产环境", cx))
                    .child(self.form_row("备注", NOTE, "用途或标签", cx));
                if id > 0 {
                    footer = footer
                        .child(text_btn("删除主机", RED, cx, move |d, _, _| {
                            d.open(Dialog::Delete(id))
                        }))
                        .child(text_btn("另存副本", a, cx, move |d, _, _| {
                            if let Some(mut h) = d.host(id) {
                                h.id = 0;
                                h.secret.clear();
                                h.name.push_str(" 副本");
                                d.form(h);
                                d.edit.focus(ADDR)
                            }
                        }))
                }
                footer = footer
                    .child(space())
                    .child(btn("仅保存", SUB, cx, |d, _, _| {
                        if let Err(e) = d.submit_host(false) {
                            d.warning = e.to_string()
                        }
                    }))
            }
            Dialog::Trust(id, fp) => {
                width = 572.;
                headline = "首次连接 · 核对主机指纹".into();
                ok = "信任并连接";
                let name = self
                    .tabs
                    .iter()
                    .find(|t| t.id == id)
                    .and_then(|t| t.host.as_ref())
                    .map(|h| h.target())
                    .unwrap_or_default();
                content=content.child(mono(name,GOLD,16.)).child(mono(fp,a,15.).bg(rgb(DEEP)).p(px(12.)))
                    .child("请向服务器管理员核对上方 SHA-256 指纹。确认后才会发送登录凭据，并将此指纹保存在本机。")
            }
            Dialog::Snippet(i) => {
                width = 580.;
                headline = if i.is_some() {
                    "编辑快捷命令"
                } else {
                    "新建快捷命令"
                }
                .into();
                ok = "保存";
                content = content
                    .child(self.form_row("命令名称", 0, "例如 查看日志", cx))
                    .child(self.form_row("命令", 1, "单行命令", cx))
                    .child(label("命令以明文保存，请勿包含密钥或密码。", GOLD, 13.))
            }
            Dialog::Import => {
                headline = "迁移主机".into();
                ok = "";
                content=content.child("导入名称、主机、端口、用户名等连接资料，已存在的相同目标会跳过。密码和密钥内容不迁移。")
                    .child(btn("选择 FinalShell 的 conn 目录",a,cx,|d,w,cx|d.import(true,w,cx)).h(px(44.)))
                    .child(btn("选择 OpenSSH 的 config 文件",a,cx,|d,w,cx|d.import(false,w,cx)).h(px(44.)))
            }
            Dialog::Batch => {
                headline = "批量连接".into();
                ok = "连接所选";
                content =
                    content.child("选择已记住凭据或已配置私钥的服务器，每台主机会打开独立标签。");
                let mut list = col().id("batch").max_h(px(284.)).overflow_y_scroll();
                let mut n = 0;
                for h in self
                    .visible()
                    .iter()
                    .filter(|h| !h.secret.is_empty() || !h.key.is_empty())
                {
                    let id = h.id as usize;
                    n += 1;
                    list = list.child(
                        hit(cx, move |d, _, _| {
                            if !d.batch.remove(&id) {
                                d.batch.insert(id);
                            }
                        })
                        .gap(px(10.))
                        .h(px(42.))
                        .child(label(
                            if self.batch.contains(&id) {
                                "☑"
                            } else {
                                "☐"
                            },
                            a,
                            18.,
                        ))
                        .child(title(h.name.clone()))
                        .child(mono(h.target(), SUB, 13.).truncate()),
                    )
                }
                if n == 0 {
                    content = content.child(label("当前列表没有符合条件的主机", GOLD, 14.));
                    ok = ""
                }
                content = content.child(list)
            }
            Dialog::PickSnippet => {
                width = 620.;
                ok = "";
                headline = "填入命令".into();
                let mut list = col().id("snippet-pick").max_h(px(328.)).overflow_y_scroll();
                let history = &self.tabs[self.active.unwrap()].history;
                for (name, cmd) in self
                    .book
                    .snippets
                    .iter()
                    .map(|(n, s)| (n.as_str(), s))
                    .chain(history.iter().rev().map(|s| ("本次历史", s)))
                {
                    let cmd = cmd.clone();
                    let other = cmd.clone();
                    list = list.child(
                        hit(cx, move |d, _, _| {
                            d.dismiss();
                            d.edit.set(BAR, other.clone());
                            d.edit.focus(BAR)
                        })
                        .h(px(39.))
                        .gap(px(14.))
                        .child(label(name.to_owned(), a, 13.).w(px(112.)).truncate())
                        .child(mono(cmd, TEXT, 14.).truncate().flex_1()),
                    )
                }
                content = content.child(list)
            }
            Dialog::Path => {
                headline = "跳转到远程目录".into();
                ok = "打开";
                content = content.child(row().child(self.field(0, "绝对路径", cx)))
            }
            Dialog::NewDir | Dialog::Rename(_) => {
                headline = if action == Dialog::NewDir {
                    "新建目录"
                } else {
                    "重命名"
                }
                .into();
                content = content.child(row().child(self.field(0, "名称", cx)))
            }
            Dialog::Preview(path, index) => {
                width = 864.;
                headline = "远程文本预览  ·  只读".into();
                ok = "";
                let i = self.active.unwrap();
                let download = path.clone();
                content = content.child(
                    row()
                        .gap(px(8.))
                        .child(mono(path.clone(), GOLD, 14.).flex_1().truncate())
                        .child(btn("下载原文件", a, cx, move |d, w, cx| {
                            d.download(i, download.clone(), w, cx)
                        })),
                );
                if let Some(p) = &self.preview {
                    let pages = preview::count(p.total);
                    let n = p.rows.len();
                    let lines = uniform_list(
                        ("preview", index as usize),
                        n,
                        cx.processor(|d, range: std::ops::Range<usize>, _, _| {
                            let Some(p) = &d.preview else { return vec![] };
                            range
                                .map(|j| row().h(px(21.)).child(mono(p.rows[j].clone(), TEXT, 14.)))
                                .collect::<Vec<_>>()
                        }),
                    )
                    .size_full();
                    content = content
                        .child(
                            div()
                                .h(px(306.))
                                .bg(rgb(DEEP))
                                .p(px(7.))
                                .overflow_hidden()
                                .child(lines),
                        )
                        .child(
                            row()
                                .gap(px(8.))
                                .child(mono(
                                    format!(
                                        "UTF-8   {}   ·   第 {} / {} 页",
                                        remote::human(p.total),
                                        index + 1,
                                        pages
                                    ),
                                    SUB,
                                    14.,
                                ))
                                .child(space())
                                .child(label(
                                    "每页 64 KiB  ·  滚轮浏览  ·  PgUp / PgDn 翻页",
                                    DIM,
                                    13.,
                                )),
                        );
                    for (label, to) in [
                        ("首页", 0),
                        ("上一页", index.saturating_sub(1)),
                        ("下一页", (index + 1).min(pages - 1)),
                        ("末页", pages - 1),
                    ] {
                        let p = path.clone();
                        footer = footer.child(btn(
                            label,
                            if to == index { DIM } else { a },
                            cx,
                            move |d, _, _| {
                                if to != index {
                                    d.preview_page(p.clone(), to)
                                }
                            },
                        ))
                    }
                    footer = footer
                        .child(
                            div()
                                .flex()
                                .w(px(78.))
                                .child(self.field(0, "页码", cx).h(px(32.))),
                        )
                        .child(btn("跳转", GOLD, cx, Self::submit))
                        .child(btn("复制本页", SUB, cx, |d, _, cx| {
                            if let Some(p) = &d.preview {
                                cx.write_to_clipboard(ClipboardItem::new_string(p.text.clone()));
                                d.say("已复制本页原文")
                            }
                        }));
                } else if self.warning.is_empty() {
                    content = content
                        .child(
                            row()
                                .h(px(306.))
                                .bg(rgb(DEEP))
                                .justify_center()
                                .child(label("正在读取远端页面…", SUB, 14.)),
                        )
                        .child(mono(format!("第 {} 页", index + 1), DIM, 14.))
                }
            }
            Dialog::Edit(path) => {
                width = 820.;
                headline = "远程文本编辑".into();
                ok = "保存到服务器";
                content = content
                    .child(mono(path, GOLD, 14.).truncate())
                    .child(row().child(self.field(0, "UTF-8", cx).h(px(350.))))
                    .child(label(
                        "Ctrl+S 保存    ↑ ↓ 移动    Ctrl+A 全选    仅支持 UTF-8 小文件",
                        DIM,
                        13.,
                    ))
            }
            Dialog::Remove(path, dir) => {
                danger = true;
                headline = if dir {
                    "删除空目录"
                } else {
                    "删除远程文件"
                }
                .into();
                ok = "确认删除";
                content = content
                    .child("此操作无法撤销，请确认目标路径。")
                    .child(mono(path, GOLD, 14.))
            }
            Dialog::Paste(s) => {
                headline = "粘贴多行内容".into();
                ok = "确认粘贴";
                content = content
                    .child("多行内容可能立即执行，请检查后再粘贴。")
                    .child(
                        div()
                            .id("preview")
                            .overflow_y_scroll()
                            .max_h(px(250.))
                            .p(px(12.))
                            .bg(rgb(DEEP))
                            .font_family(terminal::MONO)
                            .child(s),
                    )
            }
            Dialog::Close(i) => {
                headline = "关闭会话".into();
                ok = "断开";
                danger = true;
                content = content.child(format!(
                    "将断开「{}」。进行中的传输也会中断。",
                    self.tabs[i].title
                ))
            }
            Dialog::Quit => {
                headline = "退出 PX Shell".into();
                ok = "退出";
                danger = true;
                content = content.child("所有会话都会断开，进行中的传输也会中断。")
            }
            Dialog::Forget(addr) => {
                danger = true;
                ok = "移除";
                content = content.child(format!(
                    "移除 {addr} 的本地信任记录？下次登录需重新核对指纹。"
                ))
            }
            Dialog::Delete(id) => {
                danger = true;
                ok = "删除";
                content = content.child(format!(
                    "从主机簿删除「{}」和保存的凭据？",
                    self.host(id).unwrap_or_default().name
                ))
            }
            Dialog::DropSnippet(_) => {
                danger = true;
                ok = "删除";
                content = content.child("确定要删除这条快捷命令吗？")
            }
        }
        if !matches!(self.dialog, Some(Dialog::Host(_))) {
            footer = footer.child(space())
        }
        footer = footer.child(btn(
            if matches!(self.dialog, Some(Dialog::Preview(..))) {
                "关闭"
            } else {
                "取消"
            },
            SUB,
            cx,
            |d, _, _| d.cancel(),
        ));
        if !ok.is_empty() {
            footer = footer.child(primary(ok, if danger { RED } else { a }, cx, Self::submit))
        }
        div()
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x080a19ba))
            .child(
                panel()
                    .w(px(width))
                    .shadow_xl()
                    .border_color(rgb(0x656c98))
                    .child(
                        row()
                            .h(px(54.))
                            .px(px(20.))
                            .gap(px(10.))
                            .bg(rgb(LIFT))
                            .child(self.icon("cat", 26.))
                            .child(title(headline))
                            .child(space())
                            .child(text_btn("×", TEXT, cx, |d, _, _| d.cancel())),
                    )
                    .child(content.p(px(22.)).text_color(rgb(SUB)).line_height(px(23.)))
                    .when(!self.warning.is_empty(), |s| {
                        s.child(
                            label(self.warning.clone(), RED, 13.)
                                .px(px(22.))
                                .pb(px(10.)),
                        )
                    })
                    .child(sep())
                    .child(footer.px(px(21.)).py(px(15.))),
            )
    }
}
