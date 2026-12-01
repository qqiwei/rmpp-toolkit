//! Command-line grammar.
//!
//! Every capability is a `--option`; there are no positional arguments and
//! no subcommands, so the host goes to `--host`, remote commands to `--sh`,
//! large transfers to `--push`, network probing to `--scan`. `--help` is the
//! complete grammar.
//!
//! Options that take a value accept both `--opt=value` and `--opt value`.

use crate::ssh::{self, Mode, WifiAction};
use std::path::PathBuf;

#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    /// Interactive session, or one remote command via `--sh`.
    Ssh {
        sh: Option<String>,
    },
    Push {
        source: PathBuf,
        destination: String,
        delete: bool,
        dry_run: bool,
    },
    Scan {
        all: bool,
    },
    /// `--wifi=on|off`: a device action over the USB cable.
    Wifi(WifiAction),
    Help,
    Version,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Cli {
    /// `--through`; `auto` (USB, cached Wi-Fi, LAN scan) when not given.
    pub mode: Mode,
    /// `--host`; probing is used when it is absent.
    pub host: Option<String>,
    pub action: Action,
}

pub fn parse(args: &[String]) -> Result<Cli, String> {
    let mut mode: Option<Mode> = None;
    let mut host = None;
    let mut sh = None;
    let mut push = None;
    // `--scan[=rmpp|all]`; `Some(true)` means `all`.
    let mut scan: Option<bool> = None;
    let mut wifi = None;
    let mut delete = false;
    let mut dry_run = false;
    let mut help = false;
    let mut version = false;

    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        // `--opt=value` and `--opt` share one branch each.
        let (flag, inline) = match arg.split_once('=') {
            Some((flag, value)) => (flag, Some(value)),
            None => (arg, None),
        };

        match flag {
            "--help" => {
                no_value(arg, inline)?;
                help = true;
            }
            "--version" => {
                no_value(arg, inline)?;
                version = true;
            }
            "--through" => {
                let value = inline_or_next(args, &mut i, inline, "--through")?;
                mode = Some(ssh::parse_through(value)?);
            }
            "--host" => {
                let value = inline_or_next(args, &mut i, inline, "--host")?;
                host = Some(value.to_owned());
            }
            "--sh" => {
                let value = inline_or_next(args, &mut i, inline, "--sh")?;
                sh = Some(value.to_owned());
            }
            "--wifi" => {
                let value = match inline {
                    Some(value) => value,
                    None => {
                        i += 1;
                        args.get(i).map(String::as_str).ok_or_else(|| {
                            "--wifi needs on or off (the transport flag is --through=wifi)"
                                .to_owned()
                        })?
                    }
                };
                wifi = Some(ssh::parse_wifi_action(value)?);
            }
            "--push" => {
                if inline.is_some() {
                    return Err(push_usage());
                }
                let source = args.get(i + 1).ok_or_else(push_usage)?;
                let destination = args.get(i + 2).ok_or_else(push_usage)?;
                if source.starts_with("--") || destination.starts_with("--") {
                    return Err(push_usage());
                }
                push = Some((PathBuf::from(source), destination.clone()));
                i += 2;
            }
            "--scan" => {
                // `--scan`, `--scan=rmpp`, `--scan=all`, and the spaced
                // `--scan all` all work; `rmpp` is the default.
                let value = match inline {
                    Some(value) => Some(value),
                    None => match args.get(i + 1) {
                        Some(next) if !next.starts_with('-') => {
                            i += 1;
                            Some(args[i].as_str())
                        }
                        _ => None,
                    },
                };
                scan = Some(match value {
                    None | Some("rmpp") => false,
                    Some("all") => true,
                    Some(other) => {
                        return Err(format!(
                            "unknown --scan value {other:?} (expected rmpp or all)"
                        ))
                    }
                });
            }
            "--all" => return Err("--all became a --scan value: use --scan=all".to_owned()),
            "--delete" => {
                no_value(arg, inline)?;
                delete = true;
            }
            "--dry-run" => {
                no_value(arg, inline)?;
                dry_run = true;
            }
            "--usb" => return Err("--usb was replaced by --through=usb".to_owned()),
            flag if flag.starts_with('-') => return Err(format!("unknown flag {arg:?}")),
            // Everything is an option: a bare word is almost always an old
            // positional host/command, so point at the replacement.
            _ => {
                return Err(format!(
                    "{arg:?} is not an option; use --host for a host, --sh for a \
                     remote command (there are no positional arguments)"
                ))
            }
        }
        i += 1;
    }

    if help {
        return Ok(Cli {
            mode: mode.unwrap_or(Mode::Auto),
            host,
            action: Action::Help,
        });
    }
    if version {
        return Ok(Cli {
            mode: mode.unwrap_or(Mode::Auto),
            host,
            action: Action::Version,
        });
    }

    // Both answer "where is the tablet?": --through probes, --host does not.
    if mode.is_some() && host.is_some() {
        return Err(
            "--through and --host are alternatives: --through probes, --host uses a \
             known address. Keep one."
                .to_owned(),
        );
    }

    let actions = [sh.is_some(), push.is_some(), scan.is_some(), wifi.is_some()];
    if actions.iter().filter(|given| **given).count() > 1 {
        return Err("choose one action: --sh, --push, --scan or --wifi=on|off".to_owned());
    }

    if let Some(action) = wifi {
        if host.is_some() {
            return Err("--wifi=on|off always uses the USB cable; drop --host".to_owned());
        }
        if delete || dry_run {
            return Err("--delete and --dry-run only apply to --push".to_owned());
        }
        if mode.is_some() {
            return Err("--wifi=on|off always uses the USB cable; drop --through".to_owned());
        }
        return Ok(Cli {
            mode: Mode::Auto,
            host: None,
            action: Action::Wifi(action),
        });
    }

    let mode = mode.unwrap_or(Mode::Auto);

    if let Some(all) = scan {
        if host.is_some() {
            return Err("--scan probes the network itself; drop --host".to_owned());
        }
        if delete || dry_run {
            return Err("--delete and --dry-run only apply to --push".to_owned());
        }
        return Ok(Cli {
            mode,
            host: None,
            action: Action::Scan { all },
        });
    }

    if let Some((source, destination)) = push {
        return Ok(Cli {
            mode,
            host,
            action: Action::Push {
                source,
                destination,
                delete,
                dry_run,
            },
        });
    }

    if delete || dry_run {
        return Err("--delete and --dry-run only apply to --push".to_owned());
    }
    Ok(Cli {
        mode,
        host,
        action: Action::Ssh { sh },
    })
}

fn no_value(arg: &str, inline: Option<&str>) -> Result<(), String> {
    match inline {
        Some(_) => Err(format!("{arg:?} does not take a value")),
        None => Ok(()),
    }
}

fn inline_or_next<'a>(
    args: &'a [String],
    i: &mut usize,
    inline: Option<&'a str>,
    flag: &str,
) -> Result<&'a str, String> {
    match inline {
        Some(value) => Ok(value),
        None => {
            *i += 1;
            args.get(*i)
                .map(String::as_str)
                .ok_or_else(|| format!("{flag} needs a value"))
        }
    }
}

fn push_usage() -> String {
    "--push takes a local path and a remote directory: --push <local> <remote>".to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    fn parse(items: &[&str]) -> Result<Cli, String> {
        super::parse(&args(items))
    }

    fn ssh_cli(items: &[&str]) -> Cli {
        let cli = parse(items).unwrap();
        assert!(
            matches!(cli.action, Action::Ssh { .. }),
            "expected ssh, got {:?}",
            cli.action
        );
        cli
    }

    fn sh(items: &[&str]) -> Option<String> {
        match ssh_cli(items).action {
            Action::Ssh { sh } => sh,
            _ => unreachable!(),
        }
    }

    #[test]
    fn no_arguments_is_an_interactive_session() {
        let cli = ssh_cli(&[]);
        assert_eq!(cli.mode, Mode::Auto);
        assert!(cli.host.is_none());
        assert_eq!(sh(&[]), None);
    }

    #[test]
    fn through_accepts_both_spellings_and_defaults_to_auto() {
        assert_eq!(ssh_cli(&["--through=usb"]).mode, Mode::Usb);
        assert_eq!(ssh_cli(&["--through", "wifi"]).mode, Mode::Wifi);
        assert_eq!(ssh_cli(&["--through=auto"]).mode, Mode::Auto);
        assert!(parse(&["--through=lan"]).is_err());
        assert!(parse(&["--through"]).is_err());
    }

    #[test]
    fn host_and_sh_are_explicit_options() {
        let cli = ssh_cli(&["--host", "192.0.2.2", "--sh", "uname -a"]);
        assert_eq!(cli.host.as_deref(), Some("192.0.2.2"));
        assert_eq!(
            sh(&["--host=192.0.2.2", "--sh=uname -a"]).as_deref(),
            Some("uname -a")
        );
    }

    #[test]
    fn a_bare_word_is_not_a_positional_argument() {
        for word in ["192.0.2.2", "uname -a", "push", "scan", "help"] {
            let err = parse(&[word]).unwrap_err();
            assert!(err.contains("not an option"), "{word}: {err}");
        }
    }

    #[test]
    fn push_takes_two_values_and_its_modifiers() {
        let cli = parse(&[
            "--push",
            "./app/",
            "/home/root/app/",
            "--delete",
            "--dry-run",
        ])
        .unwrap();
        assert_eq!(
            cli.action,
            Action::Push {
                source: PathBuf::from("./app/"),
                destination: "/home/root/app/".to_owned(),
                delete: true,
                dry_run: true,
            }
        );
    }

    #[test]
    fn push_needs_both_values() {
        let err = parse(&["--push", "./app/"]).unwrap_err();
        assert!(err.contains("--push <local> <remote>"), "{err}");
        assert!(parse(&["--push"]).is_err());
        assert!(parse(&["--push=./a", "/b"]).is_err());
        assert!(parse(&["--push", "--delete", "/b"]).is_err());
    }

    #[test]
    fn scan_is_a_value_with_rmpp_as_default() {
        assert_eq!(
            parse(&["--scan"]).unwrap().action,
            Action::Scan { all: false }
        );
        assert_eq!(
            parse(&["--scan=rmpp"]).unwrap().action,
            Action::Scan { all: false }
        );
        assert_eq!(
            parse(&["--scan=all"]).unwrap().action,
            Action::Scan { all: true }
        );
        // The spaced form works too.
        assert_eq!(
            parse(&["--scan", "all"]).unwrap().action,
            Action::Scan { all: true }
        );
        assert_eq!(
            parse(&["--through=usb", "--scan=all"]).unwrap().action,
            Action::Scan { all: true }
        );

        let err = parse(&["--scan=maybe"]).unwrap_err();
        assert!(err.contains("rmpp or all"), "{err}");
    }

    #[test]
    fn wifi_switch_is_parsed_and_validated() {
        assert_eq!(
            parse(&["--wifi=on"]).unwrap().action,
            Action::Wifi(WifiAction::On)
        );
        assert_eq!(
            parse(&["--wifi", "off"]).unwrap().action,
            Action::Wifi(WifiAction::Off)
        );
        assert!(parse(&["--wifi=maybe"]).is_err());
        assert!(parse(&["--wifi"]).is_err());
        // The switch is USB-only: no transport probing, no host.
        assert!(parse(&["--wifi=on", "--through=usb"]).is_err());
        assert!(parse(&["--wifi=on", "--through=wifi"]).is_err());
        assert!(parse(&["--wifi=on", "--host", "192.0.2.2"]).is_err());
    }

    #[test]
    fn through_and_host_are_alternatives() {
        let err = parse(&["--through=usb", "--host", "10.11.99.1"]).unwrap_err();
        assert!(err.contains("alternatives"), "{err}");

        let err = parse(&["--host=10.11.99.1", "--through=wifi"]).unwrap_err();
        assert!(err.contains("--through"), "{err}");

        // Either one alone is fine.
        assert_eq!(
            parse(&["--host=10.11.99.1"]).unwrap().host.as_deref(),
            Some("10.11.99.1")
        );
        assert_eq!(parse(&["--through=usb"]).unwrap().mode, Mode::Usb);
    }

    #[test]
    fn actions_are_mutually_exclusive() {
        for items in [
            vec!["--sh", "uname", "--scan"],
            vec!["--push", "./a", "/b", "--scan"],
            vec!["--wifi=on", "--sh", "uname"],
            vec!["--wifi=on", "--scan"],
        ] {
            let err = parse(&items).unwrap_err();
            assert!(err.contains("choose one action"), "{items:?}: {err}");
        }
    }

    #[test]
    fn modifiers_only_apply_to_their_action() {
        assert!(parse(&["--delete"]).is_err());
        assert!(parse(&["--dry-run", "--sh", "uname"]).is_err());
        assert!(parse(&["--host", "10.11.99.1", "--scan"]).is_err());
        assert!(parse(&["--scan", "--delete"]).is_err());
    }

    #[test]
    fn flags_without_values_reject_values() {
        assert!(parse(&["--scan=1"]).is_err());
        assert!(parse(&["--delete=yes", "--push", "./a", "/b"]).is_err());
    }

    #[test]
    fn help_and_version_win() {
        assert_eq!(parse(&["--help", "--scan"]).unwrap().action, Action::Help);
        assert_eq!(parse(&["--version"]).unwrap().action, Action::Version);
        assert_eq!(parse(&["--through=usb", "--help"]).unwrap().mode, Mode::Usb);
    }

    #[test]
    fn legacy_and_unknown_flags_are_reported() {
        let err = parse(&["--usb"]).unwrap_err();
        assert!(err.contains("--through=usb"), "{err}");

        let err = parse(&["--all"]).unwrap_err();
        assert!(err.contains("--scan=all"), "{err}");

        let err = parse(&["--bogus"]).unwrap_err();
        assert!(err.contains("unknown flag"), "{err}");
    }

    #[test]
    fn a_remote_command_is_one_argument() {
        // `--sh` keeps the command as typed, so the remote shell sees it
        // whole; nothing is re-split locally.
        assert_eq!(sh(&["--sh", "echo hi"]).as_deref(), Some("echo hi"));
        assert_eq!(
            sh(&["--sh", "history -c 2>/dev/null; : > ~/.bash_history"]).as_deref(),
            Some("history -c 2>/dev/null; : > ~/.bash_history")
        );
    }
}
