# rmpp-sh — 给 reMarkable Paper Pro 的 SSH + rsync 工具

[English](README.md) | **简体中文**

**不用再想平板现在在哪个地址，直接连。** `rmpp-sh` 会自动挑选传输方式——先走
USB 线，再用上次的 Wi-Fi 地址，都没有才扫描本地网络——然后带上你保存的密码，
交给你一个真正的 ssh 会话。`rmpp-sh --push` 用同一条 ssh 传输跑 rsync，适合
大文件、可断点续传的上传。

工具名和可执行文件名都是 `rmpp-sh`。

没有守护进程、没有配置文件、不用管理密钥：它只是系统 OpenSSH 客户端的一层薄
包装，所以作业控制、Ctrl-C、全屏程序的表现和原生 `ssh` 完全一样。

### USB、Wi-Fi 与 LAN —— 三种进入方式

| 名称 | 实际含义 |
|---|---|
| **USB** | 平板 USB 以太网网卡上的固定地址 `10.11.99.1`，永远最先尝试。 |
| **Wi-Fi** | 平板在你 WLAN 上的地址（一旦已知）：`--through=wifi` 直接用它（必要时先经 USB 打开 SSH-over-Wi-Fi）。**不扫描**。 |
| **LAN 扫描** | 探测**这台电脑**所接入的本地 IPv4 网段。它不是“Wi-Fi 无线电”本身：通常就是平板所在的同一个 Wi-Fi 网络，但有线以太网网段同样会扫——看的是网络，不管由什么承载。 |

`--through=usb|wifi|auto` 用于挑选传输方式：写在命令行任意位置都行，默认
`auto`（即上面的顺序）；配合 `--scan` 时，它把探测范围收窄到 USB 或 LAN。
`--host=HOST` 是它的替代品：跳过探测、直接使用给定地址，所以两者不能同时
出现。

---

## 安装

需要 Rust（仓库锁定了稳定版工具链）以及 PATH 里的 OpenSSH；`--push` 还需要
`rsync`。

```sh
cargo install --path crates/rmpp-sh   # 从克隆下来的 rmpp-toolkit 根目录安装
# 或者
cargo install --git git@github.com:qqiwei/rmpp-toolkit.git rmpp-sh
```

然后：

```sh
rmpp-sh                          # 自动：USB → 缓存 Wi-Fi → LAN 扫描
rmpp-sh --sh='uname -a'          # 自动选主机并执行一条命令
rmpp-sh --sh='history -c 2>/dev/null; : > ~/.bash_history'
rmpp-sh --through=usb            # 强制 USB（10.11.99.1）
rmpp-sh --through=wifi           # 强制 Wi-Fi；必要时经 USB 打开 SSH-over-Wi-Fi
rmpp-sh --through=wifi --sh='uname -a'
rmpp-sh --host=192.0.2.2       # 指定地址（会被记为 Wi-Fi 主机）
rmpp-sh --wifi=on                # 经 USB 打开 SSH-over-Wi-Fi 通道
rmpp-sh --wifi=off               # 再关掉
```

一切都是选项：没有子命令，也没有位置参数。`--host` 指定平板，`--sh` 执行
一条远端命令，`--push` 传文件，`--scan` 探测网络；每次运行只能选其中一种
动作。

### 密码

**密码不会进仓库，也不会进 argv。** 它是平板自己的 SSH 密码，在设备上位于
**设置 → 帮助 → 版权和许可**（Settings → Help → Copyrights and licenses），
USB 和 Wi-Fi 共用。所有走 ssh 的通道都用它：交互会话、`--sh`、`--push`，以及
只走 USB 的 `--wifi` 开关。解析顺序：

1. `$SSH_RM_PASS`
2. `$SSH_RM_PASS_FILE`（默认 `~/.config/rmpp/ssh.pass`，应为 0600——如果其
   他用户可读，工具会警告）
3. ssh 自己的提示

密码通过 askpass 助手交给 ssh（`SSH_ASKPASS_REQUIRE=force`，需要 OpenSSH ≥
8.4），这个助手每次运行都会以 0700 重写，所以 `rmpp-sh` 从不自己解析或代理
会话。

如果平板被刷过机，它的 SSH 主机密钥会变——用 `ssh-keygen -R <host>` 清掉旧
的。USB（`10.11.99.1`）和 Wi-Fi 地址在 `known_hosts` 里是两条记录，但用户名和
密码是同一套。

---

## 自动发现

`rmpp-sh` 先试 USB（`10.11.99.1`），再试上次的 Wi-Fi 地址，两者都失败才跑
LAN 扫描——探测这台电脑所处的本地网络。Paper Pro 的 SSH 服务会在正式横幅之
前发一行安全启动状态（`unlocked`）——这是它独有的指纹；设备上**没有 mDNS**
（avahi 没有运行）。

扫描范围只覆盖每个本地 IPv4 子网的 **/24**（绝不会是 /16；/28 保持 /28），
只连接 TCP/22，最多读三行，不发送任何用户名、密码或密钥。每台主机有 1.5 秒
响应时间，因为 Wi-Fi 省电会让首次连接变慢。

LAN 部分在 `PATH` 上找到 `lan-scan` 时交给它（可用 `$LAN_SCAN` 指定路径）：
同一套工具共用一个扫描器，/24 扫描和端口策略只维护一处。只消费它的被动证据
（pre-banner 的 gate 行和 `SSH-` 横幅）；内置探测仍作为兜底，所以单独使用
`rmpp-sh` 也能工作。信任策略不变：lan-scan 的结果和内置扫描的结果一样不可信。

想让不带参数的 `lan-scan` 直接认出平板，可以安装本仓库附带的规则：

```sh
lan-scan rules install tools/lan-scan-rmpp.conf
lan-scan --profile rmpp          # 或者直接 lan-scan，默认会读取 rules.d
```

规则只是数据（端口 + 证据），不是代码；`rmpp-sh` 不依赖它——`rmpp-sh --scan`
直接向 lan-scan 要证据。

扫描发现的主机**不会被自动信任**：`unlocked` 横幅证明不了什么，所以第一次要
用保存的密码连它时，`rmpp-sh` 会先问一次。确认后地址会缓存到
`~/.cache/rmpp/wifi_host`，之后自动完成。脚本场景可以用 `SSH_RM_TRUST_LAN=1`
跳过询问；非交互运行若没有它，会直接拒绝扫描发现的主机，而不是把密码交出
去。

也可以单独探测网络——只读，只读横幅：

```console
$ rmpp-sh --scan
10.11.99.1       unlocked   SSH-2.0-dropbear_2025.89
192.0.2.42     unlocked   SSH-2.0-dropbear_2025.89
```

`rmpp-sh --scan=all` 还会列出普通 dropbear 主机（rM1/rM2、其他 Linux 机
器），而不只是 Paper Pro；只写 `--scan` 等价于 `--scan=rmpp`。

`--through=wifi` 不只是过滤器：如果 Wi-Fi 地址不可达，它会经 USB 连接平板，
打开 SSH-over-Wi-Fi 通道、读取当前 `wlan0` 地址并缓存，然后改用 Wi-Fi 重试。
这个操作会**写入**平板，所以只读路径（`--push --dry-run`）拒绝打开通道，会
要求改用 `--through=usb`。

### 打开和关闭 SSH-over-Wi-Fi

```sh
rmpp-sh --wifi=on     # 打开通道，并打印 wlan0 地址
rmpp-sh --wifi=off    # 关闭通道
```

两个命令都走 **USB 线**——这是唯一始终存在的通道——所以先把平板插上。它打开
/关闭的是设备自带的 SSH-over-WLAN 通道，和固件助手 `rm-ssh-over-wlan` 一样：
`on` 写入 `/data/internal/rm_enable_ssh_wifi_marker` 并重启
`dropbear-wlan.socket`（有 `rm-ssh-over-wlan` 时直接调用 `on`），短暂等待
`wlan0` 地址并记下来供 `--through=wifi` 使用；`off` 删除 marker、停止 socket
并报告是否真的停了。Wi-Fi **射频**不受影响：平板需要本来就已连上网络，射频
开关仍然交给平板自己的 UI。两者都不接受 `--host`/`--sh`/`--push`/`--scan`。

> **连不上？** 设备设置了 `autosleep=mem`，空闲时会整体挂起（Wi-Fi 射频随之
> 关闭）——按一下电源键。Wi-Fi 省电也会让首次连接慢 1–2 秒，通常重试一次就
> 好。`nc -z` 成功时本来就不输出任何内容。

---

## `--push` —— 在同一条 ssh 传输上跑 rsync

```sh
rmpp-sh --push ./chromium-engine/ /home/root/chromium-engine/          # 可续传
rmpp-sh --push ./app/ /home/root/xovi/exthome/appload/foo/ --delete    # 镜像
rmpp-sh --push ./engine/ /home/root/chromium-engine/ --dry-run         # 预览
```

rsync 不是独立的传输层——它把 rsync 协议跑在 ssh 之上，所以 USB 优先、缓存
Wi-Fi、LAN 发现和 askpass 助手全部照旧生效。参数：

| 参数 | 作用 |
|---|---|
| `--delete` | 在平板上镜像删除（多出来的文件会被删掉） |
| `--dry-run` | rsync 自己的预览；地址解析保持只读（不会打开 SSH-over-Wi-Fi） |

`--delete` 会让平板与本地目录完全一致——本地已经删掉的文件在平板上也会被删。
`--dry-run` 只打印 rsync 打算做什么，不写入任何东西。

`--through` 和 `--host` 在这里的用法和登录时完全一样。

默认参数是 `-a --no-owner --no-group --partial --human-readable --progress
--stats`：平板上的文件属于 root，所以不会按你本机的账号重建 uid/gid；
`--partial` 让 Wi-Fi 断开后可以续传；重复运行只传增量。平板自带 rsync
3.4.1。结尾的斜杠表示“目录内容”，和 rsync 本身一致。退出码 24（“传输中有
文件消失”）视为成功。

---

## 用法

```
rmpp-sh [OPTIONS]
```

完整列表，和 `--help` 一致：

| 选项 | 作用 |
|---|---|
| `--sh=COMMAND` | 在平板上执行 COMMAND 后退出 |
| `--push LOCAL REMOTE` | rsync；`--delete` 镜像删除，`--dry-run` 预览 |
| `--through=usb\|wifi\|auto` | 探测传输方式：usb、wifi 或 auto（默认） |
| `--host=HOST` | 跳过探测，直接使用 HOST（会记住） |
| `--scan=rmpp\|all` | 探测主机（默认 rmpp；all = 所有 dropbear） |
| `--wifi=on\|off` | 经 USB 打开/关闭 SSH-over-Wi-Fi |
| `--version` | 打印版本 |
| `--help` | 打印帮助 |

选项可以按任意顺序给出，取值选项同时接受 `--opt=value` 和 `--opt value`。
动作互斥：`--sh`、`--push`、`--scan`、`--wifi=on|off` 一次只能选一个。
`--through` 负责探测、`--host` 跳过探测——二选一。`--delete`/`--dry-run`
修饰 `--push`，`--scan=rmpp|all` 决定列出哪些主机（默认 `rmpp`）。`--version`
和 `--help` 会立即退出。

## 环境变量

除这三个留给脚本和密码的变量外，其余都是命令行选项（平板只有 `root`、端口
固定 22，所以没有用户/端口之类的开关）：

| 变量 | 含义 |
|---|---|
| `SSH_RM_PASS` | 供 askpass 助手使用的密码 |
| `SSH_RM_PASS_FILE` | 密码文件（默认 `~/.config/rmpp/ssh.pass`） |
| `SSH_RM_TRUST_LAN=1` | 信任 LAN 扫描到的主机，不再询问 |

## 状态与缓存

`rmpp-sh` 写入的内容都在这些路径下：

- `~/.config/rmpp/ssh.pass` —— 保存的密码（建议 0600）
- `~/.cache/rmpp/wifi_host` —— 确认过的 Wi-Fi 地址
- `~/.cache/rmpp/askpass` —— 生成的 askpass 助手（每次运行重写，目录 0700）

删除 `~/.cache/rmpp/wifi_host` 即可忘记记住的主机。

---

## 开发

```sh
make check        # fmt + clippy -D warnings + 测试
make test
cargo run -- --scan=all
```

代码刻意保持小而可测：`src/cli.rs`（选项语法——没有子命令、没有位置参数）、
`src/ssh.rs`（主机解析、密码/askpass、exec）、`src/find.rs`（内置 LAN 探测与
指纹逻辑）、`src/lan_scan.rs`（可选的 lan-scan JSONL 适配）、`src/push.rs`
（rsync 调用），外加 `tests/cli.rs` 里跑真实二进制的
端到端测试。

CI（`.github/workflows/ci.yml`）在每次 push 时跑 fmt、clippy 和测试。构建产物
通过本地、被 gitignore 的 `.cargo/config.toml` 放在仓库之外（用于指定
机器相关的构建目录）。

## 设计原则

1. **默认只读。** 发现流程只连接并读取横幅，从不认证。任何会写入平板的操作
   （`--wifi=on`，或 `--through=wifi` 的回退）在只读路径上都会被拒绝。
2. **信任必须显式。** 扫描结果只有在人确认一次之后才能拿到密码——或者显式
   设置 `SSH_RM_TRUST_LAN=1`。
3. **TTY 交给 ssh。** 我们只做解析、准备和 `exec`，从不代理会话，所以行为和
   原生 OpenSSH 一致。
4. **argv 和仓库里没有秘密。** 密码只通过环境变量和 0700 的 askpass 助手传
   递，别无他处。

## 许可证

MIT，见 [LICENSE](../../LICENSE)。
