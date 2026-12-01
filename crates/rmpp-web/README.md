# rmpp-web — USB web interface client for the Paper Pro

**English** | [简体中文](README.zh-CN.md)

`rmpp-web` talks to the tablet's built-in USB web interface: plain HTTP on
`http://10.11.99.1:80`. It lists documents, uploads PDF/EPUB files, and
downloads a document as PDF or as the raw `.rmdoc` notebook archive.

It is deliberately separate from [`rmpp-sh`](../rmpp-sh/README.md): `rmpp-sh`
is SSH/rsync and needs the tablet password; this tool uses the unauthenticated
HTTP interface and needs only the USB cable.

## Requirements

- **USB web interface enabled** on the tablet: Settings → Storage → USB web
  interface.
- The USB cable (the interface is not exposed over Wi-Fi unless you install a
  separate mod).
- `curl` on `PATH` — transfers are delegated to it, the same way `rmpp-sh`
  delegates SSH to `ssh`.
- Rust 1.100+ to build.

## Install

```sh
cargo install --path crates/rmpp-web    # from the repository root
# or
cargo install --git git@github.com:qqiwei/rmpp-toolkit.git rmpp-web
```

## Usage

```sh
rmpp-web list                        # root folder
rmpp-web list --recursive            # descend into collections
rmpp-web list --json                 # raw JSON, for scripts
rmpp-web list --recursive --json     # one flat JSON array; each item has a synthetic `Path`
rmpp-web list --folder <guid>        # one collection

rmpp-web upload ~/books/*.pdf        # one or more .pdf/.epub
rmpp-web upload --folder <guid> book.epub

rmpp-web download <guid>             # writes <guid>.pdf
rmpp-web download <guid> --format rmdoc -o notes.rmdoc
rmpp-web --host http://192.0.2.50 list
```

`--host` defaults to `http://10.11.99.1`; pass a host or a full URL (useful
with a web-interface-over-Wi-Fi mod).

## What the web interface can and cannot do

| Operation | Endpoint | Supported |
| --- | --- | --- |
| list root / one folder | `GET /documents/`, `GET /documents/{guid}` | yes (recursive JSON is flattened) |
| upload PDF/EPUB | `POST /upload` | yes, flat |
| download a document as PDF | `GET /download/{guid}/pdf` | yes (export) |
| download the raw notebook | `GET /download/{guid}/rmdoc` | yes, firmware ≥ 3.9 |
| create/rename/move/delete | — | **no** |

Consequences worth knowing:

- **Uploads land in one folder, not a tree.** The HTTP API uploads into "the
  last folder that was listed". `rmpp-web upload --folder GUID` therefore
  lists that collection immediately before `POST /upload`; without `--folder`
  it lists the root, so the document stays at the top level. No folder is
  created by this tool — use `rmpp-sh` and the xochitl store if you need a
  tree.
- **EPUB is converted on the device.** After a `201`, `rmpp-web` polls the
  target listing for up to 60 seconds and prints the new document ID. The
  reading experience is the device's fixed-layout EPUB rendering, not a
  reflowable reader.
- **Strict EPUB containers.** A ZIP whose `mimetype` is not the first entry
  (stored, uncompressed) or has a ZIP64 extra field is rejected by the tablet
  as `Unsupported file type: zip`. `rmpp-web` reports the reason and the fix;
  the file itself has to be repacked.
- **PDF download is an export.** A notebook without PDF pages may return 404;
  use `--format rmdoc`, which is the raw archive (zips, page data, the lot).
- **No authentication.** The interface is meant for the USB cable. Do not
  expose it on an untrusted network.

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | success |
| 1 | transfer or device error |
| 2 | bad command line |

## How it works

`src/cli.rs` is the grammar; `src/http.rs` is the thin `curl` wrapper and the
only place that knows the endpoint layout; `src/main.rs` formats the output.
Uploads are streamed by curl (`-F`), so an 80 MB textbook never sits in
memory; downloads are written to a sibling `.part-*` file and renamed only
after a 200, so a failed transfer cannot replace a good file.

The integration tests in `tests/cli.rs` start a small HTTP server on
`127.0.0.1` and run the real binary against it: multipart bodies, the
list-before-upload order, polling, and partial downloads are all asserted.

```sh
make check        # fmt + clippy -D warnings + cargo test
```

## Development

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -p rmpp-web
```

## License

MIT — see [LICENSE](../../LICENSE). Not affiliated with reMarkable.
