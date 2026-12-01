# rmpp-toolkit

[English](README.md) | **简体中文**

reMarkable Paper Pro 的三个工具，放在同一个仓库里：

| 工具 | 类型 | 作用 |
| --- | --- | --- |
| [`rmpp-sh`](crates/rmpp-sh/README.zh-CN.md) | Rust 可执行文件 | SSH + rsync：USB 优先、缓存 Wi-Fi、局域网扫描，自动处理密码 |
| [`rmpp-web`](crates/rmpp-web/README.zh-CN.md) | Rust 可执行文件 | USB 网页接口：列出文档、上传 PDF/EPUB、下载 PDF 或 rmdoc |
| [`rmpp-cn`](docs/rmpp-cn.md) | Python 命令行工具 | 中文支持：按平板已装字体生成 fontconfig 规则、推送并重启界面 |

`rmpp-cn` 的主机发现、远程命令和文件推送都交给 `rmpp-sh`，所以两个工具放在
一起维护。`rmpp-web` 走的是平板自带的 USB 网页接口：不需要 SSH 和密码，只做
列出/上传/下载。`rmpp-sh` 的局域网发现可选地复用同级的 [`lan-scan`](../lan-scan)；
`tools/lan-scan-rmpp.conf` 让裸 `lan-scan` 也能认出平板（纯数据，不含代码）。

## 文档与文件夹：为什么用两条通道

平板的 xochitl 对象库是扁平的。文档和文件夹是同一类对象：
`<uuid>.metadata` 里 `type` 为 `DocumentType` 或 `CollectionType`，再有
`.content`/`.local`；层级靠 `parent` GUID 表示，磁盘上并没有真正的嵌套目录。

USB 网页接口只暴露了对象库的一部分能力：

| 操作 | 对象 | HTTP 端点 | 工具 |
| --- | --- | --- | --- |
| 列根目录/文件夹 | 两者 | `GET /documents/…` | `rmpp-web` |
| 上传文档 | `DocumentType` | `POST /upload` | `rmpp-web` |
| 下载 PDF/rmdoc | `DocumentType` | `GET /download/…` | `rmpp-web` |
| 创建文件夹 | `CollectionType` | **无** | `rmpp-sh`（通过 SSH 跑脚本） |
| 移动/改名/删除 | 两者 | **无** | — |

网页接口没有 `mkdir`，而 `POST /upload` 只能把文档导入到**已存在的**
collection（按“最后列出的文件夹”规则）。这个不对称决定了通常的分工：

- **文件**走 `rmpp-web upload`：由设备自己的导入器生成 `.content`、page ID、
  缩略图和 EPUB 转换。用 SSH 自己重写这套东西会强依赖固件版本，风险很高。
- **文件夹**没有 HTTP 端点。它的对象很小——`type: CollectionType`、一个
  `parent`、空的 `.content`/`.local`——所以工具可以直接写文件，重启一次
  xochitl 让它重新索引，再让 `rmpp-web` 上传到新的 GUID。`rmpp-sh` 不是
  “文件夹 API”，它只是执行这段脚本的传输层（`--push` 再 `--sh`）。
- 只有这种绕过 xochitl 的写入才需要停/启；网页上传由 xochitl 自己处理，
  不需要重启。

所以目录树本质上是 `parent` 关系图，不是真实的嵌套文件系统。如果未来固件
增加了创建文件夹的端点，这一小段 SSH 就可以去掉。`rmpp-books` 这类同步工具
正是按这个分工实现的：文件走 `rmpp-web`，建目录走 `rmpp-sh`。

## 安装

需要 Rust、OpenSSH、Python 3（仅标准库）、`rsync`、`curl`；平板需要开启 SSH
（给 `rmpp-sh`/`rmpp-cn`）和“设置 → 存储 → USB 网页接口”（给 `rmpp-web`）。

```sh
git clone git@github.com:qqiwei/rmpp-toolkit.git
cd rmpp-toolkit

# SSH + rsync 工具（把 `rmpp-sh` 装进 PATH）
cargo install --path crates/rmpp-sh

# USB 网页接口工具（列出、上传、下载）
cargo install --path crates/rmpp-web

# 中文支持
./rmpp-cn install
```

`rmpp-cn` 需要时会自动找平板：运行 `rmpp-sh --scan`，优先使用 USB
（`10.11.99.1`）。也可以用 `-H 192.0.2.2` 跳过发现，或者在 `rmpp-sh` 不在
`PATH` 上时用 `--rmpp-sh /path/to/rmpp-sh` 指定。

## 仓库结构

```
rmpp-toolkit/
  crates/rmpp-sh/   Rust crate：rmpp-sh（src/、tests/、Makefile）
  crates/rmpp-web/  Rust crate：rmpp-web（src/、tests/、Makefile）
  rmpp_cn/          rmpp-cn 的 Python 包
  rmpp-cn           启动器（把仓库根目录加入 sys.path）
  tools/            中文流程用到的 fcprobe 辅助工具
  docs/rmpp-cn.md   rmpp-cn 指南
  fonts.conf.in     rmpp-cn 渲染用的 fontconfig 模板
```

## 开发

```sh
make -C crates/rmpp-sh check    # fmt + clippy -D warnings + cargo test
make -C crates/rmpp-web check   # 同上，针对 USB 网页接口工具

python3 -m py_compile rmpp_cn/*.py
./rmpp-cn --help
```

两个 Rust 工具都有端到端测试（`crates/*/tests/cli.rs`；`rmpp-web` 会起一个本地
mock 网页接口）。CI 在每次 push 时跑 workspace 级 Rust 检查和 Python 语法检查。

## 许可证

MIT，见 [LICENSE](LICENSE)。
