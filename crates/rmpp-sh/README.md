# rmpp-sh — SSH + rsync for the reMarkable Paper Pro

**English** | [简体中文](README.zh-CN.md)

**Connect to the tablet without thinking about where it is.** `rmpp-sh` picks
the transport — the USB cable first, the last known Wi-Fi address next, and
only then a scan of the local network — attaches your stored password, and
hands you a real ssh session. `rmpp-sh --push` runs rsync over that same
transport for large, resumable uploads.

The tool and the executable are `rmpp-sh`.

No daemon, no config file, no keys to manage: it is a thin wrapper around the
system OpenSSH client, so job control, Ctrl-C and full-screen programs behave
exactly like plain `ssh`.

### USB, Wi-Fi and LAN — the three ways in

| name | what it actually is |
|---|---|
| **USB** | the tablet's fixed `10.11.99.1` address on its USB ethernet gadget. Always tried first. |
| **Wi-Fi** | the tablet's address on your WLAN, once known: `--through=wifi` uses it (enabling SSH over Wi-Fi through USB if needed). No scanning. |
| **LAN scan** | a probe of the local IPv4 networks *this computer* is attached to. It is not "the Wi-Fi radio": normally that is the same Wi-Fi network the tablet is on, but a wired Ethernet subnet counts too — the scan looks at the network, whatever carries it. |

`--through=usb|wifi|auto` picks the transport; it works anywhere on the
command line and defaults to `auto` (the order above). With `--scan` it
narrows the probe to USB or the LAN. `--host=HOST` is the alternative: it
skips probing and uses the address you give, so the two cannot be combined.

---

## Install

Requires Rust (the repo pins the stable toolchain) and OpenSSH on your PATH;
`--push` additionally needs `rsync`.

```sh
cargo install --path crates/rmpp-sh   # from a clone of rmpp-toolkit
# or
cargo install --git git@github.com:qqiwei/rmpp-toolkit.git rmpp-sh
```

Then:

```sh
rmpp-sh                          # automatic: USB first, cached Wi-Fi, then LAN scan
rmpp-sh --sh='uname -a'          # pick a host automatically and run a command
rmpp-sh --sh='history -c 2>/dev/null; : > ~/.bash_history'
rmpp-sh --through=usb            # force USB (10.11.99.1)
rmpp-sh --through=wifi           # force Wi-Fi; enable SSH over it via USB if needed
rmpp-sh --through=wifi --sh='uname -a'
rmpp-sh --host=192.0.2.2       # explicit address (remembered as the Wi-Fi host)
rmpp-sh --wifi=on                # turn SSH over Wi-Fi on via USB
rmpp-sh --wifi=off               # and off again
```

Everything is an option: there are no positional arguments and no subcommands.
`--host` names the tablet, `--sh` runs one remote command, `--push` transfers,
`--scan` probes; only one of those actions can be selected per run.

### Password

**Passwords never go into the repository or into argv.** It is the tablet's
own SSH password, shown on the device under **Settings → Help → Copyrights
and licenses** — the same over USB and Wi-Fi. Every channel that speaks ssh
uses it: a session, `--sh`, `--push`, and the USB-only `--wifi` switch.
Resolution order:

1. `$SSH_RM_PASS`
2. `$SSH_RM_PASS_FILE` (default `~/.config/rmpp/ssh.pass`, should be 0600 —
   the tool warns if the file is readable by other users)
3. ssh's own prompt

The password is handed to ssh through an askpass helper
(`SSH_ASKPASS_REQUIRE=force`, OpenSSH ≥ 8.4) that is rewritten 0700 on every
run, so `rmpp-sh` never parses or proxies the session itself.

If the tablet was reflashed, its SSH host key changes — clear the old one
with `ssh-keygen -R <host>`. USB (`10.11.99.1`) and the Wi-Fi address are
separate `known_hosts` entries, but the user and password are the same.

---

## Automatic discovery

`rmpp-sh` tries USB (`10.11.99.1`) first, then the last known Wi-Fi address,
and only if both fail runs the LAN scan — probing the local networks of this
computer. The Paper Pro's SSH service sends a one-line secure-boot status
(`unlocked`) before the official banner — a unique fingerprint — and there is
**no mDNS** on the device (avahi is not running).

The scan covers only the **/24** of each local IPv4 subnet (never /16; a /28
stays a /28), connects only to TCP/22, reads three lines, and sends no
username, password, or key. Each host gets 1.5 s to answer, because Wi-Fi
power saving makes the first connection slow.

The LAN part is delegated to the sibling `lan-scan` binary when it is on
`PATH` (override with `$LAN_SCAN`): one shared scanner for every toolkit, so
the /24 sweep and its port policy live in one place. Only its passive evidence
(the pre-banner gate and the `SSH-` banner) is consumed; the built-in probe
remains the fallback, so `rmpp-sh` still works on its own. Trust is unchanged:
a lan-scan result is just as untrusted as a built-in scan result.

To let a plain `lan-scan` name the tablet for you, install the rule that ships
with this repo:

```sh
lan-scan rules install tools/lan-scan-rmpp.conf
lan-scan --profile rmpp          # or just `lan-scan`: rules.d is read by default
```

The rule is data only (ports plus evidence), never code, and `rmpp-sh` does not
require it; `rmpp-sh --scan` asks lan-scan for the evidence directly.

A host found by the scan is **not trusted automatically**: the `unlocked`
banner proves nothing, so the first time `rmpp-sh` would use the stored
password against it, it asks for confirmation. Confirming caches the address
in `~/.cache/rmpp/wifi_host`, so later runs are automatic. For scripts,
`SSH_RM_TRUST_LAN=1` skips the question, and a non-interactive run without it
refuses a scan-discovered host instead of handing it the password.

You can also probe the network on its own — read-only, banner only:

```console
$ rmpp-sh --scan
10.11.99.1       unlocked   SSH-2.0-dropbear_2025.89
192.0.2.42     unlocked   SSH-2.0-dropbear_2025.89
```

`rmpp-sh --scan=all` additionally lists plain dropbear hosts (rM1/rM2, other
Linux boxes) instead of only Paper Pros; bare `--scan` is the `rmpp` scope.

`--through=wifi` is not just a filter: if the Wi-Fi address is unreachable, it
connects over USB, enables SSH over Wi-Fi, reads the current `wlan0` address,
caches it and retries over Wi-Fi. That **writes** to the tablet, which is why
the read-only path (`--push --dry-run`) refuses to enable it and asks for
`--through=usb` instead.

### Turning SSH over Wi-Fi on and off

```sh
rmpp-sh --wifi=on     # channel on; prints the wlan0 address
rmpp-sh --wifi=off    # channel off
```

Both go through the **USB cable** — the one channel that is always there — so
plug the tablet in first. This is the same switch the device's own helper
uses: `on` writes `/data/internal/rm_enable_ssh_wifi_marker` and restarts
`dropbear-wlan.socket` (through `rm-ssh-over-wlan on` when present), waits
briefly for a `wlan0` address and remembers it for `--through=wifi`; `off`
removes the marker, stops the socket and reports whether it really stopped.
The Wi-Fi **radio** is left alone: the tablet must already be on a network,
and turning the radio on or off stays with the tablet's own UI. They take no
`--host`, `--sh`, `--push` or `--scan`.

> **Can't connect?** The device sets `autosleep=mem` and suspends entirely
> when idle (the Wi-Fi radio turns off) — press the power button once. Wi-Fi
> power saving also makes the first connection 1–2 seconds slow; a single
> retry usually fixes it. `nc -z` prints nothing on success by design.

---

## `--push` — rsync over the same ssh transport

```sh
rmpp-sh --push ./chromium-engine/ /home/root/chromium-engine/          # resumable
rmpp-sh --push ./app/ /home/root/xovi/exthome/appload/foo/ --delete    # mirror
rmpp-sh --push ./engine/ /home/root/chromium-engine/ --dry-run         # preview
```

rsync is not a separate transport layer — it speaks its protocol over ssh, so
USB-first ordering, cached Wi-Fi, LAN discovery and the askpass helper all
apply. The flags:

| flag | effect |
|---|---|
| `--delete` | mirror deletions on the tablet |
| `--dry-run` | rsync's own preview; resolution stays read-only (SSH over Wi-Fi is not enabled) |

`--delete` makes the tablet match the local tree — files that no longer exist
locally are deleted there. `--dry-run` prints rsync's plan without writing
anything.

`--through` and `--host` apply here exactly as they do for a session.

The defaults are `-a --no-owner --no-group --partial --human-readable
--progress --stats`: the tablet's files are root-owned, so uid/gid are not
recreated from your host account; `--partial` resumes after a dropped Wi-Fi
link; re-runs only send deltas. The tablet ships rsync 3.4.1. A trailing
slash means "contents of", as in rsync itself. Exit code 24 ("some files
vanished during transfer") is treated as success.

---

## Usage

```
rmpp-sh [OPTIONS]
```

The full list, identical to `--help`:

| option | effect |
|---|---|
| `--sh=COMMAND` | run COMMAND on the tablet and exit |
| `--push LOCAL REMOTE` | rsync; `--delete` mirrors, `--dry-run` previews |
| `--through=usb\|wifi\|auto` | probe a transport: usb, wifi, or auto (default) |
| `--host=HOST` | skip probing and use HOST (remembered) |
| `--scan=rmpp\|all` | probe hosts (rmpp default; all = every dropbear) |
| `--wifi=on\|off` | turn SSH over Wi-Fi on/off through USB |
| `--version` | print the version |
| `--help` | print this text |

Options may appear in any order, and value options accept both `--opt=value`
and `--opt value`. Actions are mutually exclusive: pick at most one of `--sh`,
`--push`, `--scan`, `--wifi=on|off`. `--through` probes for the tablet and
`--host` skips probing — use one of them. `--delete`/`--dry-run` modify
`--push`, and `--scan=rmpp|all` chooses which hosts it lists (`rmpp` is the
default). `--version` and `--help` exit immediately.

## Environment

Everything is a command-line option except these three, which exist for
scripts and secrets (the tablet only has `root` on port 22, so there is
nothing to configure there):

| variable | meaning |
|---|---|
| `SSH_RM_PASS` | password for the askpass helper |
| `SSH_RM_PASS_FILE` | password file (default `~/.config/rmpp/ssh.pass`) |
| `SSH_RM_TRUST_LAN=1` | trust LAN-scanned hosts without asking |
| `LAN_SCAN` | path to the `lan-scan` binary (default: `lan-scan` on `PATH`) |

## State and cache

Everything `rmpp-sh` writes lives under these paths:

- `~/.config/rmpp/ssh.pass` — the stored password (0600 recommended)
- `~/.cache/rmpp/wifi_host` — the confirmed Wi-Fi address
- `~/.cache/rmpp/askpass` — the generated askpass helper (rewritten every run,
  directory 0700)

Delete `~/.cache/rmpp/wifi_host` to forget the remembered host.

---

## Development

```sh
make check        # fmt + clippy -D warnings + tests
make test
cargo run -- --scan=all
```

The code is deliberately small and tested: `src/cli.rs` (the option grammar —
no subcommands, no positionals), `src/ssh.rs` (host resolution, password and
askpass, exec), `src/find.rs` (the built-in LAN probe and its fingerprint
logic), `src/lan_scan.rs` (the optional lan-scan JSONL adapter),
`src/push.rs` (the rsync invocation), plus end-to-end tests in `tests/cli.rs`
that run the real binary.

CI (`.github/workflows/ci.yml`) runs fmt, clippy and the tests on every push.
Build output is kept outside the repository via a local, gitignored
`.cargo/config.toml` (machine-specific target directory).

## Design principles

1. **Read-only by default.** Discovery only connects and reads a banner; it
   never authenticates. Anything that writes to the tablet (`--wifi=on`, or
   the `--through=wifi` fallback) is refused on read-only paths.
2. **Trust is explicit.** A scan result gets a password only after a human
   confirms it once — or an explicit `SSH_RM_TRUST_LAN=1`.
3. **ssh keeps the TTY.** We resolve, prepare and `exec`; we never proxy the
   session, so behavior matches plain OpenSSH.
4. **No secrets in argv or the repository.** The password travels through an
   env var and a 0700 askpass helper, nowhere else.

## License

MIT; see [LICENSE](../../LICENSE).
