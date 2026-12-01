//! Command-line grammar for `rmpp-web`.
//!
//! The web interface has three distinct operations, so unlike `rmpp-sh` this
//! tool uses verbs. Global options may appear anywhere; options that belong
//! to one verb are rejected by the others before anything touches the
//! network.

use std::path::PathBuf;

pub const DEFAULT_HOST: &str = "http://10.11.99.1";

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Format {
    Pdf,
    Rmdoc,
}

impl Format {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "pdf" => Ok(Self::Pdf),
            "rmdoc" => Ok(Self::Rmdoc),
            other => Err(format!(
                "unknown --format {other:?} (expected pdf or rmdoc)"
            )),
        }
    }

    pub fn endpoint(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Rmdoc => "rmdoc",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Rmdoc => "rmdoc",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    List {
        folder: Option<String>,
        json: bool,
        recursive: bool,
    },
    Upload {
        folder: Option<String>,
        files: Vec<PathBuf>,
    },
    Download {
        id: String,
        format: Format,
        output: Option<PathBuf>,
    },
    Help,
    Version,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Cli {
    pub host: String,
    pub command: Command,
}

pub fn parse(args: &[String]) -> Result<Cli, String> {
    let mut host: Option<String> = None;
    let mut folder: Option<String> = None;
    let mut json = false;
    let mut recursive = false;
    let mut format: Option<Format> = None;
    let mut output: Option<PathBuf> = None;
    let mut help = false;
    let mut version = false;
    let mut positional: Vec<String> = Vec::new();
    let mut only_positional = false;

    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        if only_positional {
            positional.push(arg.to_owned());
            i += 1;
            continue;
        }
        if arg == "--" {
            only_positional = true;
            i += 1;
            continue;
        }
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
            "--host" => {
                host = Some(inline_or_next(args, &mut i, inline, "--host")?.to_owned());
            }
            "--folder" => {
                let value = inline_or_next(args, &mut i, inline, "--folder")?;
                folder = Some(guid(value, "--folder")?);
            }
            "--json" => {
                no_value(arg, inline)?;
                json = true;
            }
            "--recursive" => {
                no_value(arg, inline)?;
                recursive = true;
            }
            "--format" => {
                let value = inline_or_next(args, &mut i, inline, "--format")?;
                format = Some(Format::parse(value)?);
            }
            "-o" | "--output" => {
                let value = inline_or_next(args, &mut i, inline, flag)?;
                output = Some(PathBuf::from(value));
            }
            flag if flag.starts_with('-') && flag.len() > 1 => {
                return Err(format!("unknown flag {arg:?}"));
            }
            _ => positional.push(arg.to_owned()),
        }
        i += 1;
    }

    let host = host.unwrap_or_else(|| DEFAULT_HOST.to_owned());
    if host.trim().is_empty() {
        return Err("--host must not be empty".to_owned());
    }

    if help {
        return Ok(Cli {
            host,
            command: Command::Help,
        });
    }
    if version {
        return Ok(Cli {
            host,
            command: Command::Version,
        });
    }

    let name = positional
        .first()
        .ok_or_else(|| "missing command: list, upload or download".to_owned())?
        .clone();
    let rest = &positional[1..];

    let command = match name.as_str() {
        "list" => {
            reject_args(rest, "list")?;
            if let Some(format) = format {
                return Err(format!(
                    "--format {} is only valid for download",
                    format.endpoint()
                ));
            }
            if output.is_some() {
                return Err("--output is only valid for download".to_owned());
            }
            Command::List {
                folder,
                json,
                recursive,
            }
        }
        "upload" => {
            if rest.is_empty() {
                return Err("upload needs at least one file: rmpp-web upload FILE...".to_owned());
            }
            if json || recursive {
                return Err("--json and --recursive are only valid for list".to_owned());
            }
            if format.is_some() {
                return Err("--format is only valid for download".to_owned());
            }
            if output.is_some() {
                return Err("--output is only valid for download".to_owned());
            }
            Command::Upload {
                folder,
                files: rest.iter().map(PathBuf::from).collect(),
            }
        }
        "download" => {
            if rest.len() != 1 {
                return Err(
                    "download needs exactly one document ID: rmpp-web download GUID".to_owned(),
                );
            }
            if folder.is_some() {
                return Err("--folder is only valid for list and upload".to_owned());
            }
            if json || recursive {
                return Err("--json and --recursive are only valid for list".to_owned());
            }
            Command::Download {
                id: guid(&rest[0], "document ID")?,
                format: format.unwrap_or(Format::Pdf),
                output,
            }
        }
        other => {
            return Err(format!(
                "unknown command {other:?} (expected list, upload or download)"
            ))
        }
    };

    Ok(Cli { host, command })
}

fn reject_args(rest: &[String], command: &str) -> Result<(), String> {
    match rest.first() {
        Some(extra) => Err(format!("{command} does not take {extra:?}")),
        None => Ok(()),
    }
}

fn guid(value: &str, what: &str) -> Result<String, String> {
    if value.is_empty()
        || value.len() > 64
        || !value.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        return Err(format!(
            "{what} must be a document ID (letters, digits and '-'), got {value:?}"
        ));
    }
    Ok(value.to_owned())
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

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_args(items: &[&str]) -> Result<Cli, String> {
        let args: Vec<String> = items.iter().map(|s| (*s).to_owned()).collect();
        super::parse(&args)
    }

    #[test]
    fn list_is_the_simple_case() {
        let cli = parse_args(&["list"]).unwrap();
        assert_eq!(cli.host, DEFAULT_HOST);
        assert_eq!(
            cli.command,
            Command::List {
                folder: None,
                json: false,
                recursive: false
            }
        );
    }

    #[test]
    fn global_host_works_before_or_after_the_verb() {
        let before = parse_args(&["--host", "10.11.99.1", "list"]).unwrap();
        let after = parse_args(&["list", "--host=10.11.99.1"]).unwrap();
        assert_eq!(before.host, "10.11.99.1");
        assert_eq!(after.host, "10.11.99.1");
    }

    #[test]
    fn upload_takes_several_files_and_an_optional_folder() {
        let cli = parse_args(&[
            "upload",
            "--folder",
            "0f386ed6-709b-4375-90e4-521e1857ec96",
            "a.pdf",
            "b.epub",
        ])
        .unwrap();
        match cli.command {
            Command::Upload { folder, files } => {
                assert_eq!(
                    folder.as_deref(),
                    Some("0f386ed6-709b-4375-90e4-521e1857ec96")
                );
                assert_eq!(files, vec![PathBuf::from("a.pdf"), PathBuf::from("b.epub")]);
            }
            other => panic!("expected upload, got {other:?}"),
        }
    }

    #[test]
    fn upload_requires_a_file() {
        let err = parse_args(&["upload"]).unwrap_err();
        assert!(err.contains("at least one file"), "{err}");
    }

    #[test]
    fn download_defaults_to_pdf_and_accepts_rmdoc() {
        let cli = parse_args(&["download", "abc-123"]).unwrap();
        assert_eq!(
            cli.command,
            Command::Download {
                id: "abc-123".to_owned(),
                format: Format::Pdf,
                output: None
            }
        );

        let cli =
            parse_args(&["download", "abc-123", "--format", "rmdoc", "-o", "x.rmdoc"]).unwrap();
        assert_eq!(
            cli.command,
            Command::Download {
                id: "abc-123".to_owned(),
                format: Format::Rmdoc,
                output: Some(PathBuf::from("x.rmdoc"))
            }
        );
    }

    #[test]
    fn download_rejects_a_missing_or_extra_id() {
        assert!(parse_args(&["download"]).is_err());
        assert!(parse_args(&["download", "one", "two"]).is_err());
    }

    #[test]
    fn verb_specific_flags_are_rejected() {
        assert!(parse_args(&["list", "--format", "pdf"]).is_err());
        assert!(parse_args(&["list", "-o", "x"]).is_err());
        assert!(parse_args(&["upload", "--json", "a.pdf"]).is_err());
        assert!(parse_args(&["upload", "--format", "pdf", "a.pdf"]).is_err());
        assert!(parse_args(&["download", "abc", "--recursive"]).is_err());
        assert!(parse_args(&["download", "abc", "--folder", "abc"]).is_err());
    }

    #[test]
    fn a_bad_guid_is_rejected_before_the_network() {
        let err = parse_args(&["download", "a/b"]).unwrap_err();
        assert!(err.contains("document ID"), "{err}");
        assert!(parse_args(&["list", "--folder", "x y"]).is_err());
    }

    #[test]
    fn double_dash_allows_a_file_that_starts_with_a_dash() {
        let cli = parse_args(&["upload", "--", "-book.pdf"]).unwrap();
        match cli.command {
            Command::Upload { files, .. } => assert_eq!(files, vec![PathBuf::from("-book.pdf")]),
            other => panic!("expected upload, got {other:?}"),
        }
    }

    #[test]
    fn unknown_flags_and_commands_are_reported() {
        assert!(parse_args(&["--nope", "list"]).is_err());
        assert!(parse_args(&["destroy"]).is_err());
    }

    #[test]
    fn help_and_version_short_circuit_the_verb() {
        assert_eq!(parse_args(&["--help"]).unwrap().command, Command::Help);
        assert_eq!(
            parse_args(&["download", "--help"]).unwrap().command,
            Command::Help
        );
        assert_eq!(
            parse_args(&["--version"]).unwrap().command,
            Command::Version
        );
    }
}
