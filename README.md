# rmpp-toolkit

**English** | [简体中文](README.zh-CN.md)

Tools for the reMarkable Paper Pro, kept in one repository:

| Tool | Kind | What it does |
| --- | --- | --- |
| [`rmpp-sh`](crates/rmpp-sh/README.md) | Rust binary | SSH + rsync with USB-first, cached Wi-Fi and LAN discovery, automatic password handling |
| [`rmpp-web`](crates/rmpp-web/README.md) | Rust binary | USB web interface: list documents, upload PDF/EPUB, download PDF or rmdoc |
| [`rmpp-cn`](docs/rmpp-cn.md) | Python CLI | Chinese font support: renders a fontconfig rule from the tablet's installed fonts, pushes it, restarts the UI |

`rmpp-cn` uses `rmpp-sh` for discovery, remote commands and file pushes, so the
two are designed to live together. `rmpp-web` speaks the device's own USB HTTP
interface instead: no SSH, no password, upload/list/download only. `rmpp-sh` optionally shares LAN discovery
with the sibling [`lan-scan`](../lan-scan) utility; `tools/lan-scan-rmpp.conf`
teaches a plain `lan-scan` to name the tablet (data only, no code).

## Documents vs folders: why two transports

The tablet's xochitl store is flat. A document and a folder are the same kind
of object: `<uuid>.metadata` with `type: DocumentType` or `CollectionType`,
plus `.content`/`.local`; hierarchy is a `parent` GUID, not a nested directory
on disk.

The USB web interface exposes only part of that object store:

| Operation | Object | HTTP endpoint | Tool |
| --- | --- | --- | --- |
| list root/folder | both | `GET /documents/…` | `rmpp-web` |
| upload a document | `DocumentType` | `POST /upload` | `rmpp-web` |
| download PDF/rmdoc | `DocumentType` | `GET /download/…` | `rmpp-web` |
| create a folder | `CollectionType` | **none** | `rmpp-sh` (script over SSH) |
| move / rename / delete | both | **none** | — |

There is no `mkdir` endpoint, and `POST /upload` can only import a document
into an **existing** collection (it uses the “last listed folder” rule). That
asymmetry explains the usual split:

- **Files** go through `rmpp-web upload`: the device's own importer creates the
  `.content`, page IDs, thumbnails and EPUB conversion. Reimplementing that
  over SSH would be firmware-specific and easy to break.
- **Folders** have no HTTP endpoint. Their object is small — `type:
  CollectionType`, a `parent`, empty `.content`/`.local` — so a tool can write
  it directly, restart xochitl once to reindex, and let `rmpp-web` upload into
  the new GUID. `rmpp-sh` is not a folder API; it is the transport for a script
  that does the write (`--push` then `--sh`).
- The stop/start is only needed for that out-of-band write. A web upload is
  handled by xochitl itself, so it needs no restart.

The directory tree is therefore a `parent` graph, not a real nested filesystem.
If a future firmware adds a create-folder endpoint, the SSH step can disappear.
Tools such as `rmpp-books` rely on this split: files through `rmpp-web`, folder
creation through `rmpp-sh`.

## Install

Requires Rust, OpenSSH, Python 3 (standard library only), `rsync`, `curl`, and
an `fzf`-free terminal; the tablet needs SSH for `rmpp-sh`/`rmpp-cn` and
Settings → Storage → USB web interface for `rmpp-web`.

```sh
git clone git@github.com:qqiwei/rmpp-toolkit.git
cd rmpp-toolkit

# SSH + rsync helper (puts `rmpp-sh` on PATH)
cargo install --path crates/rmpp-sh

# USB web interface client (list, upload, download)
cargo install --path crates/rmpp-web

# Chinese font support
./rmpp-cn install
```

`rmpp-cn` prompts for the tablet address when needed: it runs `rmpp-sh --scan`
and prefers USB (`10.11.99.1`). Use `-H 192.0.2.2` to skip discovery, or
`--rmpp-sh /path/to/rmpp-sh` when the binary is not on `PATH`.

## Repository layout

```
rmpp-toolkit/
  crates/rmpp-sh/   Rust crate: rmpp-sh (src/, tests/, Makefile)
  crates/rmpp-web/  Rust crate: rmpp-web (src/, tests/, Makefile)
  rmpp_cn/          Python package for rmpp-cn
  rmpp-cn           launcher (adds the repository root to sys.path)
  tools/            fcprobe helper, lan-scan rule for the Paper Pro
  docs/rmpp-cn.md   rmpp-cn guide (Chinese)
  fonts.conf.in     fontconfig template rendered by rmpp-cn
```

## Development

```sh
make -C crates/rmpp-sh check    # fmt + clippy -D warnings + cargo test
make -C crates/rmpp-web check   # same, for the USB web interface client

python3 -m py_compile rmpp_cn/*.py
./rmpp-cn --help
```

Both Rust tools have end-to-end test suites (`crates/*/tests/cli.rs`; `rmpp-web`
spins up a local mock of the web interface). CI runs workspace-wide Rust checks
and a Python syntax check on every push.

## License

MIT — see [LICENSE](LICENSE).
