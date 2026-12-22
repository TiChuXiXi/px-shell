use super::*;
use serde_json::json;
use view::*;

fn client_config(codex: bool) -> anyhow::Result<String> {
    let exe = std::env::current_exe()?;
    let home = std::env::var_os("PX_SHELL_HOME")
        .map(std::path::absolute)
        .transpose()?;
    if codex {
        let mut text = format!(
            "[mcp_servers.px_shell]\ncommand = {}\nargs = [\"--mcp\"]\n",
            json!(exe)
        );
        if let Some(dir) = home {
            text.push_str(&format!(
                "\n[mcp_servers.px_shell.env]\nPX_SHELL_HOME = {}\n",
                json!(dir)
            ));
        }
        return Ok(text);
    }
    let mut entry = json!({"command":exe,"args":["--mcp"]});
    if let Some(dir) = home {
        entry["env"] = json!({"PX_SHELL_HOME":dir});
    }
    Ok(serde_json::to_string_pretty(
        &json!({"mcpServers":{"px_shell":entry}}),
    )?)
}

impl Desk {
    fn copy_config(&mut self, codex: bool, cx: &mut Cx) {
        match client_config(codex) {
            Ok(text) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                self.say(if codex {
                    "已复制 TOML 配置，合并到 Codex 的 config.toml 后重启客户端"
                } else {
                    "已复制 JSON 配置，合并到客户端的 mcpServers 后重启客户端"
                });
            }
            Err(_) => self.say("无法获取程序路径"),
        }
    }
    pub fn set_agent(&mut self, id: u64, allow: bool) {
        if self.read_only {
            self.say("当前主机簿只读，无法更改授权");
            return;
        }
        let Some(i) = self.book.hosts.iter().position(|h| h.id == id) else {
            return;
        };
        if allow && !self.book.hosts[i].agent_ready(&self.book) {
            self.say("请先保存登录方式并确认指纹");
            return;
        }
        let old = std::mem::replace(&mut self.book.hosts[i].agent, allow);
        if self.book.save().is_err() {
            self.book.hosts[i].agent = old;
            self.say("授权未保存，请检查主机簿写入权限");
        } else {
            self.say(if allow {
                "已允许 Agent 只读访问"
            } else {
                "已撤销授权，MCP 将关闭该主机连接"
            });
        }
    }
    pub fn agent_page(&self, cx: &Cx) -> Div {
        let a = self.accent();
        let allowed = self
            .book
            .hosts
            .iter()
            .filter(|h| h.agent && h.agent_ready(&self.book))
            .count();
        let mut list = col()
            .id("agent-hosts")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll();
        let q = self.edit.values[SEARCH].trim().to_lowercase();
        let mut count = 0;
        for h in self.book.hosts.iter().filter(|h| {
            h.protocol == Protocol::Ssh
                && (q.is_empty()
                    || [&h.name, &h.group, &h.address]
                        .iter()
                        .any(|s| s.to_lowercase().contains(&q)))
        }) {
            let id = h.id;
            let trusted = self.book.trusted.contains_key(&h.endpoint());
            let ready = h.agent_ready(&self.book);
            let granted = h.agent && ready;
            let (hint, color) = if granted {
                ("已授权", a)
            } else if h.key.is_empty() && h.secret.is_empty() {
                ("未保存登录方式", GOLD)
            } else if !trusted {
                ("待确认指纹", GOLD)
            } else {
                ("未授权", SUB)
            };
            let action = if granted {
                btn("撤销授权", RED, cx, move |d, _, _| {
                    d.set_agent(id, false)
                })
            } else if ready {
                btn("允许访问", a, cx, move |d, _, _| {
                    d.open(Dialog::Grant(id))
                })
            } else {
                btn("连接配置", SUB, cx, move |d, _, _| {
                    if let Some(host) = d.host(id) {
                        d.form(host)
                    }
                })
            };
            count += 1;
            list = list.child(
                row()
                    .w_full()
                    .h(px(71.))
                    .flex_shrink_0()
                    .px(px(16.))
                    .gap(px(14.))
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .child(self.icon("server", 20.))
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(4.))
                            .child(label(h.name.clone(), TEXT, 15.).truncate())
                            .child(
                                mono(format!("{}   /   {}", h.group, h.target()), DIM, 13.)
                                    .truncate(),
                            ),
                    )
                    .child(dot(color))
                    .child(label(hint, color, 13.).w(px(107.)))
                    .child(action),
            );
        }
        if count == 0 {
            list = list.child(
                col()
                    .items_center()
                    .gap(px(14.))
                    .pt(px(28.))
                    .child(self.icon("chest", 42.))
                    .child(label(
                        if q.is_empty() {
                            "先保存一个 SSH 连接，再为 Agent 授权"
                        } else {
                            "未找到匹配的 SSH 主机"
                        },
                        SUB,
                        14.,
                    ))
                    .when(q.is_empty(), |v| {
                        v.child(btn("新建连接", a, cx, |d, _, _| d.new_host()))
                    }),
            );
        }
        col().size_full().p(px(22.)).gap(px(16.))
            .child(row().gap(px(12.)).child(self.icon("link",21.)).child(title("Agent 接入"))
                .child(space()).child(mono("MCP  /  STDIO", LILAC,13.)))
            .child(panel().flex_shrink_0().p(px(18.)).gap(px(11.))
                .child(row().gap(px(15.)).child(self.icon("cat",42.))
                    .child(col().gap(px(4.)).child(title("让 Agent 复用已保存的 SSH 连接"))
                        .child(label("逐台授权，只读查询系统负载、内存、磁盘与进程。密码和私钥留在本机。",SUB,13.))))
                .child(sep())
                .child(row().gap(px(10.)).child(btn("复制 Codex 配置",a,cx,|d,_,cx|d.copy_config(true,cx)))
                    .child(btn("复制 JSON 配置",TEXT,cx,|d,_,cx|d.copy_config(false,cx)))
                    .child(label("合并到 MCP 客户端的配置，再重启客户端。",DIM,13.).flex_1().truncate())))
            .child(row().gap(px(12.)).child(title("主机授权")).child(label(format!("{allowed} 台已授权"),a,13.))
                .child(space()).child(row().w(px(282.)).child(self.field(SEARCH,"搜索主机、地址或分组",cx))))
            .child(panel().flex_1().min_h_0().child(list))
            .child(label("仅限本机标准输入输出连接。撤销授权会断开 Agent 连接，保留桌面会话。",DIM,13.))
    }
}
