# 启动、SSH 建连与终端响应

2026-12-22 在同一台 Windows 10 22H2 x64 主机上测试，CPU 为 Intel Core i5-12600KF。使用 PX Shell 0.5.0 的 release 构建、FinalShell 4.2.4.2（自带 Java 17.0.7）和 [PuTTY 0.85 x64](https://www.chiark.greenend.org.uk/~sgtatham/putty/releases/0.85.html)。所有连接均指向本机演示服务。

这台机器上，PX Shell 主窗口出现比 FinalShell 早约 4.42 秒。PuTTY 的配置窗口最早出现。三个客户端建连的中位数都在 0.86 到 0.94 秒之间，PX Shell 和 FinalShell 相差约 7 毫秒，小于各自多次测量的波动。单凭这组数据无法判断哪一个在真实公网环境中登录更快。

## 实测结果

![同一台 Windows 电脑上的性能对比](benchmark.png)

在仓库根目录执行 `python scripts/bench_report.py`，打开生成的 `dist/PX-Shell-benchmarks.html`，可以切换中位数、最短、最长和 P95，并逐项展开原始记录。报告在本机离线运行。

单位为毫秒。每项取中位数，数值越小，用时越短。

| 客户端 | 启动 | SSH 建连 | SSH 请求往返 | 终端响应 |
| --- | ---: | ---: | ---: | ---: |
| PX Shell 0.5.0 | 374.96 | 869.46 | 1.857 | 1.455 |
| FinalShell 4.2.4.2 | 4799.19 | 876.78 | 0.704 | 0.877 |
| PuTTY 0.85 | 104.44 | 929.35 | 1.279 | 2.126 |
| Xshell | 未测 | 未测 | 未测 | 未测 |

| 客户端 | 启动范围 | 建连范围 | SSH 请求 P95 | 终端响应 P95 |
| --- | ---: | ---: | ---: | ---: |
| PX Shell | 342–391 | 863–931 | 4.137 | 2.813 |
| FinalShell | 4768–4938 | 862–925 | 1.744 | 3.088 |
| PuTTY | 85–117 | 885–958 | 3.690 | 4.801 |

本机没有可用的 Xshell 实例，未代用户申请[厂商试用或许可](https://www.xshell.com/en/xshell-download/)。复测时可用同一脚本加入已获许可的版本。没有根据其他产品或网上的数字推测结果。

### 如何计时

- **启动**　从调用 Windows 启动进程开始，到大于等于 300 × 200 的目标主窗口可见并响应 WM_NULL。每 5 毫秒轮询一次。每次完整退出后重新启动，系统文件缓存保留。FinalShell 从启动器开始，计入 JVM 加载。PuTTY 测的是配置窗口。该指标不代表全部控件绘制完成。
- **SSH 建连**　服务端从接受 TCP 连接计时，到该连接上第一个交互式 PTY shell 就绪。包含密钥交换、密码认证和终端请求。客户端已保存测试登录方式并核对主机指纹，不计用户输入、DNS 和启动时间。
- **SSH 请求往返**　在已建立的连接上由服务端发起 `keepalive@openssh.com` 全局请求，计时至客户端回复。成功或拒绝均为一次有效应答，提前断开的连接剔除。
- **终端响应**　服务端每次发送一行固定长度的文本和光标位置查询 `ESC[6n`，记录至收到有效位置回复。包含传输、终端解析和应答，不测屏幕刷新、人工输入或远端命令执行。
- 每个程序预热后测 7 次启动、7 次独立连接。每次连接分别发出 21 次 SSH 请求和 21 次终端查询，间隔 25 毫秒。各去掉每组首个请求后，两项各有 140 个样本。P95 取升序第 133 个值。原始数据按轮次排列，见 [benchmarks.json](benchmarks.json)。

系统调度、协议协商、后台监控和服务端实现都会影响结果。未模拟公网丢包、企业跳板机或 Windows 11，结果仅供这套环境下对照。

## 复测

在仓库根目录打开 PowerShell。启动测量只探测符合路径、标题和尺寸条件的窗口，不会替你退出程序。每次记录结果后完整退出再测。

```powershell
cargo build --locked --release
python scripts/bench_start.py target/release/px-shell.exe --title "PX Shell"
# 下列路径请换成本机测试副本的位置
python scripts/bench_start.py D:/Lab/FinalShell/finalshell.exe --window-exe D:/Lab/FinalShell/jre/bin/java.exe --title "FinalShell"
python scripts/bench_start.py D:/Lab/putty.exe --title "PuTTY Configuration"
python scripts/bench_start.py D:/Lab/Xshell/Xshell.exe --title "Xshell"
```

用独立的测试目录启动回环服务。脚本使用 AsyncSSH 2.24.2 的全局请求接口，需 Python 3.11 或更高版本。

```powershell
python -m pip install asyncssh==2.24.2
$env:PX_BENCH = "$PWD\.work\bench"
python scripts/bench_server.py
```

用独立的本地测试配置连接 `pilot@127.0.0.1:22479`，测试口令为 `loopback-test`。首次连接先核对脚本打印的指纹。该服务仅监听回环地址，不执行输入的命令，也不提供 SFTP。首轮确认指纹和输入口令的时间不计入结果。

每次连接完成会向 `$env:PX_BENCH\sessions.jsonl` 追加一行。每个客户端分开记录，保留两组回复都恰好 20 条的完整样本，标记对应程序和版本。结束后按 Ctrl+C 关闭服务。请勿把测试目录中的私钥纳入版本控制。
