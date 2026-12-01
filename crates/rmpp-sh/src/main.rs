//! `rmpp-sh` — SSH + rsync companion for the reMarkable Paper Pro.
//!
//! A thin wrapper around the system OpenSSH client: it picks a host (USB
//! first, cached Wi-Fi next, LAN scan last), prepares an askpass helper and
//! then *execs* ssh, so the session keeps a real TTY. `--push` runs rsync
//! over that same transport, so USB-first ordering, the Wi-Fi cache, LAN
//! discovery and the stored password all apply to it too.

mod cli;
mod find;
mod lan_scan;
mod push;
mod ssh;

use cli::Action;
use ssh::{Mode, WifiAction};
use std::env;
use std::process::ExitCode;

const USAGE: &str = "\
rmpp-sh — SSH + rsync companion for the reMarkable Paper Pro

USAGE:
    rmpp-sh [OPTIONS]

OPTIONS:
    --sh=COMMAND              run COMMAND on the tablet and exit
    --push LOCAL REMOTE       rsync; --delete mirrors, --dry-run previews
    --through=usb|wifi|auto   probe a transport: usb, wifi, or auto (default)
    --host=HOST               skip probing and use HOST (remembered)
    --scan=rmpp|all           probe hosts (rmpp default; all = every dropbear)
    --wifi=on|off             turn SSH over Wi-Fi on/off through USB
    --version                 print the version
    --help                    print this text

    One action at a time: --sh, --push, --scan or --wifi. With none, rmpp-sh
    opens an interactive session. --through probes (auto = USB, then the last
    Wi-Fi address, then a LAN scan); --host skips probing. Use one or the
    other, not both.

PASSWORD:
    The tablet's SSH password, shown under Settings -> Help -> Copyrights
    and licenses. It is the same over USB and Wi-Fi, and is used for a
    session, --sh, --push, and the USB-only --wifi switch. Sources:
    $SSH_RM_PASS, then $SSH_RM_PASS_FILE (~/.config/rmpp/ssh.pass, 0600),
    then ssh's normal prompt. Never stored in argv.

ENVIRONMENT:
    SSH_RM_PASS         password for the askpass helper
    SSH_RM_TRUST_LAN    1 = trust LAN-scanned hosts without asking
    SSH_RM_PASS_FILE    password file (default ~/.config/rmpp/ssh.pass)

EXAMPLES:
    rmpp-sh
    rmpp-sh --sh='uname -a'
    rmpp-sh --sh='history -c 2>/dev/null; : > ~/.bash_history'
    rmpp-sh --sh='rm-ssh-over-wlan on'
";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match run(&args) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("rmpp-sh: {err}");
            eprintln!("try `rmpp-sh --help`");
            ExitCode::from(2)
        }
    }
}

fn run(args: &[String]) -> Result<ExitCode, String> {
    let cli = cli::parse(args)?;
    let mode = cli.mode;
    let host = cli.host.clone();
    Ok(match cli.action {
        Action::Help => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        Action::Version => {
            println!("rmpp-sh {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Action::Wifi(action) => cmd_wifi(action),
        Action::Scan { all } => cmd_scan(all, mode),
        Action::Push {
            source,
            destination,
            delete,
            dry_run,
        } => cmd_push(mode, host, source, destination, delete, dry_run),
        Action::Ssh { sh } => cmd_ssh(mode, host, sh),
    })
}

// ---------------------------------------------------------------------------
// ssh (the default action)
// ---------------------------------------------------------------------------

fn cmd_ssh(mode: Mode, host: Option<String>, sh: Option<String>) -> ExitCode {
    match ssh::run(mode, host, sh) {
        Ok(code) => ExitCode::from(code.clamp(0, 255) as u8),
        Err(err) => {
            // Connection/auth failures are not usage errors; don't point at
            // `rmpp-sh --help` for them.
            eprintln!("rmpp-sh: {err}");
            ExitCode::FAILURE
        }
    }
}

// ---------------------------------------------------------------------------
// --wifi
// ---------------------------------------------------------------------------

fn cmd_wifi(action: WifiAction) -> ExitCode {
    match ssh::wifi_action(action) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("rmpp-sh: {err}");
            ExitCode::FAILURE
        }
    }
}

// ---------------------------------------------------------------------------
// --scan
// ---------------------------------------------------------------------------

fn cmd_scan(all: bool, mode: Mode) -> ExitCode {
    let (usb, lan, what) = scan_scope(mode);

    eprintln!("rmpp-sh --scan: probing {what} on port 22…");
    let found = find::discover_scoped(
        std::time::Duration::from_millis(1500),
        std::time::Duration::from_millis(1000),
        usb,
        lan,
    );

    let mut shown = 0;
    for probe in &found {
        if !all && !probe.is_paper_pro() {
            continue;
        }
        shown += 1;
        println!(
            "{:<15}  {:<10}  {}",
            probe.addr,
            probe.gate.as_deref().unwrap_or("-"),
            probe.banner.as_deref().unwrap_or("-"),
        );
    }

    if shown == 0 {
        if all {
            eprintln!("rmpp-sh --scan: no SSH host answered on {what}.");
        } else {
            eprintln!(
                "rmpp-sh --scan: no Paper Pro found on {what} (try --scan=all for every dropbear host)."
            );
        }
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

/// Which sources a scan covers: `(usb, lan, description)`.
fn scan_scope(mode: Mode) -> (bool, bool, &'static str) {
    match mode {
        Mode::Usb => (true, false, "USB (10.11.99.1)"),
        Mode::Wifi => (false, true, "the local networks"),
        Mode::Auto => (true, true, "USB and the local networks"),
    }
}

// ---------------------------------------------------------------------------
// --push
// ---------------------------------------------------------------------------

fn cmd_push(
    mode: Mode,
    host: Option<String>,
    source: std::path::PathBuf,
    destination: String,
    delete: bool,
    dry_run: bool,
) -> ExitCode {
    match push::run(mode, host, source, destination, delete, dry_run) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("rmpp-sh --push: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_scope_follows_the_transport() {
        let (usb, lan, _) = scan_scope(Mode::Usb);
        assert!(usb && !lan);

        let (usb, lan, _) = scan_scope(Mode::Wifi);
        assert!(!usb && lan);

        let (usb, lan, _) = scan_scope(Mode::Auto);
        assert!(usb && lan);
    }
}
