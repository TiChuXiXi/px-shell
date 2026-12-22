<div align="center">

<img src="assets/word.png" alt="PX Shell" width="322">

# PX Shell · 像素远程终端

**一个主机簿管理 SSH 和 Windows 远程桌面。双击主机连接，终端、文件和监控随标签切换。**

[Windows x64 安装版](https://github.com/TiChuXiXi/px-shell/releases/download/v0.5.0/PX-Shell-v0.5.0-Windows-x64-Setup.exe)　·　[便携 ZIP](https://github.com/TiChuXiXi/px-shell/releases/download/v0.5.0/PX-Shell-v0.5.0-Windows-x64.zip)　·　[播放 34 秒宣传片](docs/px-shell.mp4)　·　[使用指南](docs/QUICKSTART.md)

[![PX Shell 宣传片动态预览，点击播放带音乐的高清版](docs/preview.gif)](https://github.com/TiChuXiXi/px-shell/blob/main/docs/px-shell.mp4)

**[带音乐的高清 MP4](https://github.com/TiChuXiXi/px-shell/releases/download/v0.1.0/px-shell.mp4)**　·　1600 × 1000　·　30 fps　·　原创像素画与配乐

</div>

PX Shell 是为 Windows 10 和 Windows 11 x64 设计的 Rust + GPUI 桌面应用。打开应用先看到主机簿。把生产环境、开发机和个人服务器按项目分组，常用的加星。要查一台服务器，按 `Ctrl+K`，输入名称、地址、用户名或备注即可。

项目署名按仓库作者指定

**由 Codex 中的 GPT6.3Astra 全权实现。**

## 第一次使用

1. 在 [Releases](https://github.com/TiChuXiXi/px-shell/releases) 下载 `Setup.exe`，在「选择安装位置」页输入路径或浏览文件夹。默认创建桌面快捷方式，也可以从开始菜单打开。覆盖更新时会沿用上次的勾选状态。也可以解压便携 ZIP，直接运行 `px-shell.exe`。安装版与便携版默认使用同一份主机簿。
2. 点击「新建连接」，选择「SSH 终端」，或在搜索框输入 `dev@example.org:2222`。选择密码或私钥，填写组名和备注。
3. 通过可信渠道核对首次连接显示的 SHA-256 主机指纹，再点击「信任并连接」。选中「记住凭据」后，下次可双击主机登录。单击只选中主机，也可以点右侧的「连接」。

**连接 Windows**　选择「RDP Windows 远程桌面」，或按 `Ctrl+K` 输入 `rdp://office.example.org:3389`。可保存地址、端口、分组、备注和显示模式。连接时在独立的 [Windows 远程桌面窗口](https://learn.microsoft.com/zh-cn/windows-server/administration/windows-commands/mstsc) 中登录，凭据由 Windows 管理。最近使用记录按启动时间更新。

**从 FinalShell 搬过来**　点击「导入主机」，选择原来的 `conn` 目录。程序会递归查找 `*_connect_config.json`，读取支持的 SSH 主机资料，以子目录分组，跳过相同登录目标。原密码、私钥内容与信任记录不会迁移。也可以选择 OpenSSH 的 `config` 文件导入简单的单主机条目。导入后请复核账号和地址。

**整理主机**　点击侧栏「＋ 新建」创建分组。点组名筛选，再点同一组返回全部主机。组名旁的「···」可以改名或删除分组，删除后主机会移回「默认」。在主机行点「移组」即可选择已有分组或输入新组名。

![连接管理、检索和分组](docs/hosts.png)

拖动左上角标志或标签栏空白区域可移动窗口，双击可最大化或还原。首页按原始比例显示，宽屏下可能裁切边缘。飞艇、瀑布、落花、营地和会话动效可在「偏好设置」中统一关闭。

## 日常管理

| 工作区 | 可以做什么 |
| --- | --- |
| 连接管理 | 分组、收藏、最近使用、复制配置、批量打开、会话切换、断线后手动重连 |
| 终端 | SSH 交互式 PTY、ANSI 颜色、中文输入、5,000 行回滚、定位最近匹配行、跨屏拖选与复制、多行粘贴确认 |
| 远程文件 | SFTP 目录浏览、拖入上传、多文件选择、下载、改名、新建目录、删除、最大 1 GiB 的 UTF-8 文本分页预览与全文搜索、小文件编辑、操作记录 |
| 主机监控 | Linux CPU、内存、根分区、负载、运行时间、收发速率与进程，约每 3 秒采样。一级目录按需统计 |
| 快捷命令 | 自定义命令、当前会话输入框历史、前缀补全、填入后修改再发送 |
| Agent 接入 | 通过 MCP 按主机授权，复用已保存的 SSH 登录方式，查询系统状态和进程 |
| 本地工具 | 独立的 Windows PowerShell / ConPTY 标签，终端字号调整，三套像素场景和动效开关 |

![真实客户端连接本机 SSH 测试服务，显示终端、监控和 SFTP](docs/terminal.png)

SSH 通信通过 `russh` 和 `russh-sftp` 在进程内完成。终端、SFTP 和 Linux 指标采集分别使用同一 SSH 连接中的独立通道。可以收起文件区、调整高度或单独关闭监控。SSH 登录无需安装本地 OpenSSH 客户端。

宣传片展示首版界面。演示和截图使用实际客户端，连接的是仓库内的 [回环测试服务](scripts/fixture.py)。服务器名称、终端响应和监控指标是演示数据。新安装时主机簿为空。

### 查看性能和进程

SSH 会话顶部可以切换「命令行」「性能趋势」和「进程列表」。切换视图保持会话连接，按 Esc 返回命令行。性能页显示 CPU、内存、根分区与网络收发的最近 12、24 或 48 次采样。

![性能趋势与网络收发](docs/performance.png)

进程页显示远端 `ps -e` 可见的全部进程。点击 PID、CPU、内存或常驻内存列名切换排序方向，按 `Ctrl+F` 搜索进程名、用户或 PID。可暂停刷新，离开页面后停止定时拉取完整列表。CPU 采用 Linux procps 的进程平均占用，多核可能超过 100%。单次进程列表上限为 8 MiB。

![进程列表与资源排序](docs/processes.png)

### 跨屏选择终端输出

按住鼠标左键拖选，转动滚轮可向上或向下扩展选区。松开左键后，可以用滚轮或 `Shift+PgUp` / `Shift+PgDn` 浏览其他位置。底部状态栏显示已选行数，即使选区已滚出视野，按 `Ctrl+Shift+C` 也能复制完整选区。此功能适用于 SSH 和本地终端。回滚历史最多保留 5,000 行，选区起点被新输出挤出历史时，选区会清除。

### 在远程日志中搜索

SFTP 默认显示隐藏文件。选中文件，点击「预览」并按 `Ctrl+F` 搜索全文。点击右侧匹配项可以跳到对应页并高亮结果。正文和结果列表都支持滚轮及拖动滚动条。搜索采用区分大小写的纯文本匹配，通过 SFTP 分块读取，需要传输扫描范围内的文件内容。每批至多显示 1,000 条，点「下一批」继续，随时可以停止。

![从远程日志的搜索结果跳转到第 63 页](docs/search.png)

<details>
<summary>查看 1 GiB 日志分页预览截图</summary>

![通过 SFTP 跳转到 1 GiB 测试日志的第 8193 页](docs/large-text.png)

</details>

## 快捷键

| 按键 | 操作 |
| --- | --- |
| `Ctrl+N` / `Ctrl+K` | 新建连接 / 搜索主机 |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | 下一个 / 上一个会话 |
| `Ctrl+Shift+W` | 关闭会话 |
| `Ctrl+Shift+C` / `Ctrl+Shift+V` | 复制终端选区 / 粘贴 |
| `Ctrl+Shift+F` | 查找当前终端输出和回滚内容 |
| `↑` `↓` / `Tab` / `Esc` | 命令框历史 / 前缀补全 / 回到终端 |
| `Ctrl+S` | 提交远程文本修改 |
| `Ctrl+F` | 在只读阅读器中聚焦全文搜索，回车开始 |
| `PgUp` / `PgDn` | 只读预览中读取上一页 / 下一页 |

## 用 Agent 查询已保存的主机

在「Agent 接入」里为已确认指纹的 SSH 主机点「允许访问」，复制 Codex 或 JSON 配置。客户端重启后，可以让 Agent “列出已授权的测试机，再看看星港网关的内存用量和 CPU 占用最高的进程”。

![Agent 接入与主机授权](docs/agent.png)

每台主机默认关闭。MCP 通过本机标准输入输出工作，没有网络监听端口。Agent 只获得授权主机的名称、分组、编号和只读查询结果。密码、私钥路径和主机备注不会通过工具返回。详见[接入步骤与工具列表](docs/QUICKSTART.md#agent-接入)。

## 性能实测

在同一台 Windows 10 电脑连接本机 SSH 服务，各测 7 次启动与建连。表中为中位数，单位为毫秒。

| 应用 | 主窗口可响应 | SSH 建连 | 终端响应 |
| --- | ---: | ---: | ---: |
| PX Shell 0.5.0 | 374.96 | 869.46 | 1.455 |
| FinalShell 4.2.4.2 | 4799.19 | 876.78 | 0.877 |
| PuTTY 0.85 | 104.44 | 929.35 | 2.126 |

PuTTY 测的是配置窗口。终端响应用光标位置查询计时，每个客户端共 140 个样本。Xshell 暂无本机实测数据。查看[测量方法、波动范围和复测脚本](docs/BENCHMARKS.md)或[原始数据](docs/benchmarks.json)。

## 安装、更新与卸载

默认安装位置是 `%LOCALAPPDATA%\Programs\PX Shell`。可以改为当前用户有写入权限的独立目录。覆盖更新时会沿用上次的位置，也能改选目录。更换位置会更新快捷方式并移除旧目录的程序文件，主机簿与偏好保持不变。在「偏好设置」手动检查 GitHub 正式版，下载后和启动前均核对 SHA-256。关闭所有会话后选择「退出并安装」。便携版也可以通过此入口转为安装版，继续便携使用可直接下载新版 ZIP。

在 Windows 设置的应用列表中卸载。默认保留主机簿，若勾选清除，便携版共用的默认主机簿也会删除。外部私钥、已下载的远程文件和 `PX_SHELL_HOME` 自定义目录会保留。可在「偏好设置」清理更新安装包。

## 数据与适用范围

- 配置位于 `%APPDATA%\PX Shell\book.json`。密码和私钥口令默认不保存。选择记住后使用当前 Windows 用户的 DPAPI 加密。主机信息、密钥路径、备注、快捷命令和指纹是明文。请勿在备注、快捷命令中放置口令。
- 首次登录前核对主机指纹，指纹变化时客户端阻止认证。只有在管理员确认换钥后，才应在「偏好设置」移除旧记录。PX Shell 使用自己的指纹表。
- 监控依赖远端允许 SSH exec，以及 Linux 的 `/proc`、`ps`、`awk`、`df` 等工具。点击「目录占用」后用 `du -kx -d 1 /` 按大小列出根分区的一级目录，百分比以根分区总容量为分母。统计使用当前用户权限，不跨挂载分区。结果可能因权限或超时而不完整，可手动刷新。
- 选择 SFTP 文件后点「预览」，可按页读取最大 1 GiB 的 UTF-8 文本。每页约 64 KiB，可跳页、直达末页和复制本页。超过上限的文件请下载。双击小文本进入编辑，大文本进入只读预览。
- 上传和下载均不覆盖已有文件。下载完成并核对大小后才会生成目标文件。远程编辑限 128 KiB 以内的 UTF-8 文本。保存前会比对原文，写入期间断网仍可能留下不完整文件，重要文件请先备份。
- 本版聚焦 [FinalShell 功能清单](https://www.hostbuf.com/t/988.html) 中的 SSH 日常管理流程。暂不支持内嵌 RDP 会话、跳板机、隧道转发、云同步、断点续传、交互式多因素认证或全部终端控制序列。SFTP 的「终端进入」会把目录切换命令填到命令框，供确认后执行。
- 面向 Windows 10 22H2 / Windows 11 x64，需支持 Direct3D 11 的图形环境。已在 Windows 10 22H2 实机验证。Windows 11 尚未独立实测。本版二进制未签名，发布页提供 SHA-256 校验清单。

## 构建与验证

安装 Rust stable MSVC、Visual Studio 2022 的 C++ 桌面开发工具和 Windows SDK。若 SDK 位于自定义目录，可在 PowerShell 指定 `fxc.exe` 的路径。

```powershell
$kits = Get-ItemPropertyValue 'HKLM:\SOFTWARE\Microsoft\Windows Kits\Installed Roots' -Name KitsRoot10
$env:GPUI_FXC_PATH = (Get-ChildItem (Join-Path $kits 'bin\*\x64\fxc.exe') | Sort-Object FullName -Descending | Select-Object -First 1).FullName
cargo build --locked --release
cargo test --locked --release
cargo clippy --locked --release --all-targets -- -D warnings
```

运行 `.\scripts\release.ps1` 可生成安装程序、ZIP、依赖声明和校验值。打包需要 Python 3 和 NSIS 3.13。将 `makensis.exe` 加入 PATH 或设置 `$env:PX_MAKENSIS` 为其完整路径。资源已签入仓库，重新绘制可安装 Pillow 后运行 `python scripts/pixels.py`。

### 本机回环测试

用两个 PowerShell 窗口在仓库根目录运行。测试服务仅监听 `127.0.0.1:22471`，使用临时生成的 Ed25519 密钥、隔离的 SFTP 根目录和固定测试响应，不执行输入的 shell 命令。

```powershell
# 窗口一
python -m pip install asyncssh
$env:PX_FIXTURE = "$PWD\.work\fixture"
python scripts/fixture.py
```

```powershell
# 窗口二，沿用上面的构建环境
$env:PX_FIXTURE = "$PWD\.work\fixture"
cargo test --release --locked -- --include-ignored
```

回环测试覆盖 MCP 握手、权限隔离、连接复用与撤销，指纹核对与变更拦截、密码和私钥登录、PTY 数据、监控解析、进程列表、SFTP 上传下载逐字节比对（含 150 MiB 下载）、1 GiB 文件首中末页、末页关键词搜索、跨块匹配、超限处理、重名保护、远程编辑冲突检测及清理。大文件测试建议预留 2 GiB 可用磁盘空间。结束后在窗口一按 `Ctrl+C` 停止测试服务。
