# rmpp-web — reMarkable Paper Pro 的 USB 网页接口客户端

[English](README.md) | **简体中文**

`rmpp-web` 直接使用平板内置的 USB 网页接口：`http://10.11.99.1:80` 上的普通
HTTP。它可以列文档、上传 PDF/EPUB，以及把一篇文档导出成 PDF 或原始的
`.rmdoc` 笔记本归档。

它和 [`rmpp-sh`](../rmpp-sh/README.zh-CN.md) 刻意分开：`rmpp-sh` 走 SSH/rsync、
需要平板密码；`rmpp-web` 走无认证的 HTTP 接口，只需要一根 USB 线。

## 依赖

- 平板上打开 **USB 网页接口**：设置 → 存储 → USB 网页接口。
- USB 线（不装额外 mod 时，这个接口不暴露在 Wi-Fi 上）。
- `PATH` 上有 `curl`：传输交给它，和 `rmpp-sh` 把 SSH 交给 `ssh` 是同一个思路。
- 编译需要 Rust 1.100+。

## 安装

```sh
cargo install --path crates/rmpp-web    # 在仓库根目录
# 或者
cargo install --git git@github.com:qqiwei/rmpp-toolkit.git rmpp-web
```

## 用法

```sh
rmpp-web list                        # 根目录
rmpp-web list --recursive            # 递归进文件夹
rmpp-web list --json                 # 原始 JSON，给脚本用
rmpp-web list --recursive --json     # 一个平铺的 JSON 数组（每项带合成的 `Path`）
rmpp-web list --folder <guid>        # 只看某个文件夹

rmpp-web upload ~/books/*.pdf        # 一个或多个 .pdf/.epub
rmpp-web upload --folder <guid> book.epub

rmpp-web download <guid>             # 写成 <guid>.pdf
rmpp-web download <guid> --format rmdoc -o notes.rmdoc
rmpp-web --host http://192.0.2.50 list
```

`--host` 默认 `http://10.11.99.1`；可以给主机名或完整 URL（配合网页接口走
Wi-Fi 的 mod 时有用）。

## 网页接口能做什么、不能做什么

| 操作 | 端点 | 支持 |
| --- | --- | --- |
| 列根目录 / 某个文件夹 | `GET /documents/`、`GET /documents/{guid}` | 是（递归 JSON 会平铺） |
| 上传 PDF/EPUB | `POST /upload` | 是，平铺 |
| 导出为 PDF | `GET /download/{guid}/pdf` | 是 |
| 下载原始笔记本 | `GET /download/{guid}/rmdoc` | 是，固件 ≥ 3.9 |
| 建文件夹/改名/移动/删除 | — | **否** |

几个实际影响：

- **上传落在“最后列出的那个文件夹”里，不是一棵树。** 所以
  `upload --folder GUID` 会先列该文件夹，再 `POST /upload`；不带 `--folder`
  时先列根目录，文档就留在顶层。这个工具不会建文件夹——需要目录树时用
  `rmpp-sh` 直接操作 xochitl 存储。
- **EPUB 由设备转换。** 收到 `201` 后工具会轮询目标目录最多 60 秒，并打印新
  文档 ID。阅读体验是设备的固定版式 EPUB 渲染，不是可重排阅读器。
- **EPUB 容器要严格合规。** 如果 `mimetype` 不是第一个条目（且未压缩），或
  带 ZIP64 extra field，设备会报 `Unsupported file type: zip`；工具会给出
  原因和修法，文件本身需要重新打包。
- **PDF 下载是“导出”。** 纯笔记本可能没有 PDF 页而返回 404；改用
  `--format rmdoc`，那是原始归档（zip、页面数据等一整套）。
- **没有认证。** 这个接口是给 USB 线用的；不要暴露在不可信网络上。

## 退出码

| 代码 | 含义 |
| --- | --- |
| 0 | 成功 |
| 1 | 传输或设备错误 |
| 2 | 命令行用法错误 |

## 实现

`src/cli.rs` 是命令语法；`src/http.rs` 是薄薄的 `curl` 封装，也是唯一知道端点
布局的地方；`src/main.rs` 负责输出。上传由 curl 流式完成（`-F`），80 MB 的
教材不会整体进内存；下载先写到同目录的 `.part-*` 文件，HTTP 200 之后才改名，
所以失败的传输不会覆盖已有的好文件。

`tests/cli.rs` 在 `127.0.0.1` 起一个小 HTTP 服务，用真实二进制跑：multipart
请求体、先列目录再上传的顺序、轮询、以及失败下载不留下文件，都有断言。

```sh
make check        # fmt + clippy -D warnings + cargo test
```

## 开发

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -p rmpp-web
```

## 许可证

MIT，见 [LICENSE](../../LICENSE)。与 reMarkable 官方无关。
