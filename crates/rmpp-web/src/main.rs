//! `rmpp-web` — the reMarkable Paper Pro USB web interface, from the shell.
//!
//! The device runs a small HTTP server on `10.11.99.1:80` when "USB web
//! interface" is enabled.  It can list documents, import PDF/EPUB, and export
//! a document as PDF or as a raw `.rmdoc` notebook archive.  This tool exposes
//! those three operations without a GUI, and without reimplementing the
//! protocol: transfers go through the system `curl`.

mod cli;
mod http;

use cli::{Command, Format};
use http::{Client, Document};
use std::collections::HashSet;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "\
rmpp-web — USB web interface client for the reMarkable Paper Pro

USAGE:
    rmpp-web [--host URL] <COMMAND>

COMMANDS:
    list       list a folder (root by default)
    upload     upload PDF/EPUB files
    download   download one document as PDF or rmdoc

GLOBAL OPTIONS:
    --host URL        web interface base (default http://10.11.99.1)
    --help            print this text
    --version         print the version

LIST:
    --folder GUID     list this collection instead of the root
    --json            print the raw JSON array
    --recursive       descend into collections (human output only)

UPLOAD:
    --folder GUID     put the upload in this collection
    FILE...           one or more .pdf or .epub files

DOWNLOAD:
    --format pdf|rmdoc   export format (default pdf; rmdoc is the raw notebook)
    -o, --output PATH    destination (default <guid>.<ext>)
    GUID                 document ID from `rmpp-web list`

The interface listens only on the USB cable, has no authentication, and must
be switched on under Settings > Storage > USB web interface.
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cli = match cli::parse(&args) {
        Ok(cli) => cli,
        Err(err) => {
            eprintln!("rmpp-web: {err}");
            eprintln!("try `rmpp-web --help`");
            return ExitCode::from(2);
        }
    };
    match execute(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("rmpp-web: {err}");
            ExitCode::FAILURE
        }
    }
}

fn execute(cli: cli::Cli) -> Result<(), String> {
    match cli.command {
        Command::Help => {
            print_usage()?;
            Ok(())
        }
        Command::Version => {
            say(format_args!("rmpp-web {}", env!("CARGO_PKG_VERSION")));
            Ok(())
        }
        Command::List {
            folder,
            json,
            recursive,
        } => {
            let client = Client::new(&cli.host)?;
            if json {
                let body = if recursive {
                    client.list_raw_all(folder.as_deref())?
                } else {
                    client.list_raw(folder.as_deref())?
                };
                write_stdout(&body)?;
                if !body.ends_with(b"\n") {
                    write_stdout(b"\n")?;
                }
                return Ok(());
            }
            let documents = client.list(folder.as_deref())?;
            if documents.is_empty() {
                say(format_args!("(empty)"));
                return Ok(());
            }
            let mut seen = HashSet::new();
            print_documents(&client, &documents, recursive, 0, &mut seen)
        }
        Command::Upload { folder, files } => {
            let client = Client::new(&cli.host)?;
            for file in files {
                say(format_args!("uploading {} …", file.display()));
                let uploaded = client.upload(&file, folder.as_deref())?;
                match uploaded.id {
                    Some(id) => say(format_args!("uploaded {} -> {id}", file.display())),
                    None => say(format_args!(
                        "uploaded {} (not in the listing yet; run `rmpp-web list`)",
                        file.display()
                    )),
                }
            }
            Ok(())
        }
        Command::Download { id, format, output } => {
            let client = Client::new(&cli.host)?;
            let output = output.unwrap_or_else(|| default_output(&id, format));
            let bytes = client.download(&id, format, &output)?;
            say(format_args!(
                "downloaded {} ({bytes} bytes, {})",
                output.display(),
                format.endpoint()
            ));
            Ok(())
        }
    }
}

fn print_documents(
    client: &Client,
    documents: &[Document],
    recursive: bool,
    depth: usize,
    seen: &mut HashSet<String>,
) -> Result<(), String> {
    for document in documents {
        let indent = "  ".repeat(depth);
        let slash = if document.is_folder() { "/" } else { "" };
        say(format_args!(
            "{:<36}  {:<16}  {}{}{}",
            document.id, document.kind, indent, document.name, slash
        ));
        if recursive && document.is_folder() && seen.insert(document.id.clone()) {
            let children = client.list(Some(&document.id))?;
            print_documents(client, &children, recursive, depth + 1, seen)?;
        }
    }
    Ok(())
}

fn default_output(id: &str, format: Format) -> PathBuf {
    PathBuf::from(format!("{id}.{}", format.extension()))
}

/// Print one line, treating a closed pipe (`rmpp-web list | head`) as success.
fn say(arguments: std::fmt::Arguments<'_>) {
    let mut stdout = std::io::stdout().lock();
    if let Err(err) = writeln!(stdout, "{arguments}") {
        if err.kind() == std::io::ErrorKind::BrokenPipe {
            std::process::exit(0);
        }
        eprintln!("rmpp-web: cannot write to stdout: {err}");
        std::process::exit(1);
    }
}

fn write_stdout(bytes: &[u8]) -> Result<(), String> {
    let mut stdout = std::io::stdout().lock();
    match stdout.write_all(bytes) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        Err(err) => Err(format!("cannot write to stdout: {err}")),
    }
}

fn print_usage() -> Result<(), String> {
    let mut stdout = std::io::stdout().lock();
    match stdout.write_all(USAGE.as_bytes()) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        Err(err) => Err(format!("cannot write to stdout: {err}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_output_uses_the_format_extension() {
        assert_eq!(default_output("abc", Format::Pdf), PathBuf::from("abc.pdf"));
        assert_eq!(
            default_output("abc", Format::Rmdoc),
            PathBuf::from("abc.rmdoc")
        );
    }
}
