//! Thin wrapper around the tablet's USB web interface.
//!
//! The interface is plain HTTP on `10.11.99.1:80`.  Like `rmpp-sh` wrapping
//! `ssh`/`rsync`, this module wraps the system `curl`: streaming multipart
//! uploads, downloads and HTTP plumbing stay out of the binary, and a bug in
//! our request framing cannot corrupt a book.
//!
//! Endpoints used (see <https://remarkable.guide/tech/usb-web-interface.html>):
//!
//! * `GET /documents/` and `GET /documents/{guid}` — listings.  Listing a
//!   folder also makes it the destination of the next upload, which is why
//!   every upload lists its target immediately before `POST /upload`.
//! * `POST /upload` — multipart document import (PDF/EPUB).
//! * `GET /download/{guid}/pdf` and `/rmdoc` — exports.

use crate::cli::Format;
use serde_json::Value;
use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::thread::sleep;
use std::time::{Duration, Instant};

/// How long to wait for a freshly uploaded document to appear in the listing.
/// EPUBs are converted on the device, so this is not instant.
const APPEAR_TIMEOUT: Duration = Duration::from_secs(60);
const APPEAR_INTERVAL: Duration = Duration::from_millis(500);

#[derive(Debug)]
pub struct Client {
    base: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub file_type: Option<String>,
}

impl Document {
    pub fn is_folder(&self) -> bool {
        self.kind == "CollectionType"
    }
}

pub struct Uploaded {
    /// The ID the device assigned, when it showed up in the listing in time.
    pub id: Option<String>,
}

impl Client {
    pub fn new(host: &str) -> Result<Self, String> {
        let host = host.trim();
        if host.is_empty() {
            return Err("--host must not be empty".to_owned());
        }
        let base = if host.starts_with("http://") || host.starts_with("https://") {
            host.to_owned()
        } else {
            format!("http://{host}")
        };
        if base.chars().any(char::is_whitespace) {
            return Err(format!("--host must not contain whitespace: {host:?}"));
        }
        let base = base.trim_end_matches('/').to_owned();
        let authority = base.split_once("://").map(|(_, rest)| rest).unwrap_or("");
        if authority.is_empty() || authority.starts_with('/') {
            return Err(format!("--host has no host name: {host:?}"));
        }
        Ok(Self { base })
    }

    /// Raw listing, so `--json` can print exactly what the device sent.
    pub fn list_raw(&self, folder: Option<&str>) -> Result<Vec<u8>, String> {
        let path = folder_path(folder);
        let (status, body) = self.get(&path)?;
        if status != 200 {
            return Err(with_snippet(
                format!("cannot list {path}: HTTP {status}"),
                &body,
            ));
        }
        Ok(body)
    }

    /// Every document below `folder`, folders included, as one JSON array.
    /// Each item gets a synthetic `Path` field (folder names joined with `/`,
    /// empty at the root), because the device's own `Parent` field is empty in
    /// recursive listings.  This is what tools use to mirror a local tree.
    pub fn list_raw_all(&self, folder: Option<&str>) -> Result<Vec<u8>, String> {
        let mut all = Vec::new();
        let mut seen = HashSet::new();
        self.collect_raw(folder, &mut all, &mut seen, &[])?;
        serde_json::to_vec(&all).map_err(|err| format!("cannot encode the document list: {err}"))
    }

    fn collect_raw(
        &self,
        folder: Option<&str>,
        all: &mut Vec<Value>,
        seen: &mut HashSet<String>,
        path: &[String],
    ) -> Result<(), String> {
        let request_path = folder_path(folder);
        let body = self.list_raw(folder)?;
        let value: Value = serde_json::from_slice(&body)
            .map_err(|err| format!("invalid document list from {request_path}: {err}"))?;
        let array = value.as_array().ok_or_else(|| {
            format!("invalid document list from {request_path}: expected an array")
        })?;

        let mut children: Vec<(String, Vec<String>)> = Vec::new();
        for item in array {
            let name = item_name(item);
            let is_folder = item.get("Type").and_then(Value::as_str) == Some("CollectionType");
            let mut item_path = path.to_vec();
            if is_folder && !name.is_empty() {
                item_path.push(name);
            }
            let mut copy = item.clone();
            if let Some(object) = copy.as_object_mut() {
                object.insert("Path".to_owned(), Value::String(item_path.join("/")));
            }
            all.push(copy);
            if is_folder {
                if let Some(id) = item.get("ID").and_then(Value::as_str) {
                    if seen.insert(id.to_owned()) {
                        children.push((id.to_owned(), item_path));
                    }
                }
            }
        }
        for (id, child_path) in children {
            self.collect_raw(Some(&id), all, seen, &child_path)?;
        }
        Ok(())
    }

    pub fn list(&self, folder: Option<&str>) -> Result<Vec<Document>, String> {
        let path = folder_path(folder);
        let body = self.list_raw(folder)?;
        let value: Value = serde_json::from_slice(&body)
            .map_err(|err| format!("invalid document list from {path}: {err}"))?;
        let array = value
            .as_array()
            .ok_or_else(|| format!("invalid document list from {path}: expected an array"))?;
        Ok(array.iter().filter_map(document).collect())
    }

    /// Upload one file.  `folder` selects a collection by listing it first.
    pub fn upload(&self, file: &Path, folder: Option<&str>) -> Result<Uploaded, String> {
        let metadata =
            fs::metadata(file).map_err(|err| format!("cannot read {}: {err}", file.display()))?;
        if !metadata.is_file() {
            return Err(format!("{} is not a regular file", file.display()));
        }
        let mime = mime_for(file)?;

        // This listing is both the "before" snapshot and the target selector:
        // the web interface uploads into the last folder it listed.
        let before: HashSet<String> = self.list(folder)?.into_iter().map(|doc| doc.id).collect();

        let mut form = OsString::from("file=@");
        form.push(file.as_os_str());
        form.push(format!(";type={mime}"));

        let out = curl(vec![
            OsString::from("--header"),
            OsString::from("Expect:"),
            OsString::from("--form"),
            form,
            OsString::from("--write-out"),
            OsString::from("\n%{http_code}"),
            OsString::from(self.url("/upload")),
        ])?;
        let (status, body) = split_status(&String::from_utf8_lossy(&out.stdout))?;
        if status != 201 {
            return Err(upload_error(status, &body));
        }

        Ok(Uploaded {
            id: self.poll_new(folder, &before)?,
        })
    }

    /// Download one document to `output`.  Returns the number of bytes written.
    pub fn download(&self, id: &str, format: Format, output: &Path) -> Result<u64, String> {
        if output.is_dir() {
            return Err(format!("{} is a directory", output.display()));
        }
        if let Some(parent) = output.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|err| format!("cannot create {}: {err}", parent.display()))?;
            }
        }

        let part = part_path(output)?;
        let url = self.url(&format!("/download/{id}/{}", format.endpoint()));
        let out = curl(vec![
            OsString::from("--output"),
            part.as_os_str().to_owned(),
            OsString::from("--write-out"),
            OsString::from("%{http_code}"),
            OsString::from(url),
        ])?;
        let status: u16 = String::from_utf8_lossy(&out.stdout)
            .trim()
            .parse()
            .map_err(|_| "curl did not report an HTTP status".to_owned())?;

        if status != 200 {
            let body = fs::read(&part).unwrap_or_default();
            let _ = fs::remove_file(&part);
            let hint = match (status, format) {
                (404, Format::Pdf) => {
                    " (document not found, or it has no PDF export — try --format rmdoc)"
                }
                (404, Format::Rmdoc) => " (document not found)",
                _ => "",
            };
            return Err(with_snippet(
                format!("download failed: HTTP {status}{hint}"),
                &body,
            ));
        }

        if output.exists() {
            fs::remove_file(output)
                .map_err(|err| format!("cannot replace {}: {err}", output.display()))?;
        }
        fs::rename(&part, output)
            .map_err(|err| format!("cannot move the download into place: {err}"))?;
        Ok(fs::metadata(output).map(|meta| meta.len()).unwrap_or(0))
    }

    fn poll_new(
        &self,
        folder: Option<&str>,
        before: &HashSet<String>,
    ) -> Result<Option<String>, String> {
        let started = Instant::now();
        let mut last_error = None;
        while started.elapsed() < APPEAR_TIMEOUT {
            match self.list(folder) {
                Ok(documents) => {
                    let fresh: Vec<&Document> = documents
                        .iter()
                        .filter(|doc| !before.contains(&doc.id))
                        .collect();
                    if !fresh.is_empty() {
                        if fresh.len() > 1 {
                            eprintln!(
                                "rmpp-web: warning: {} new documents appeared after the upload; \
                                 using the first ({})",
                                fresh.len(),
                                fresh[0].id
                            );
                        }
                        return Ok(Some(fresh[0].id.clone()));
                    }
                }
                Err(err) => last_error = Some(err),
            }
            sleep(APPEAR_INTERVAL);
        }
        if let Some(err) = last_error {
            eprintln!("rmpp-web: warning: could not confirm the upload: {err}");
        }
        Ok(None)
    }

    fn get(&self, path: &str) -> Result<(u16, Vec<u8>), String> {
        let out = curl(vec![
            OsString::from("--header"),
            OsString::from("Accept: application/json"),
            OsString::from("--write-out"),
            OsString::from("\n%{http_code}"),
            OsString::from(self.url(path)),
        ])?;
        split_status(&String::from_utf8_lossy(&out.stdout))
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base, path)
    }
}

fn folder_path(folder: Option<&str>) -> String {
    match folder {
        Some(id) => format!("/documents/{id}"),
        None => "/documents/".to_owned(),
    }
}

fn item_name(value: &Value) -> String {
    value
        .get("VisibleName")
        .or_else(|| value.get("VissibleName"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned()
}

fn document(value: &Value) -> Option<Document> {
    let id = value.get("ID")?.as_str()?.to_owned();
    let name = value
        .get("VisibleName")
        .or_else(|| value.get("VissibleName"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let kind = value
        .get("Type")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let file_type = value
        .get("fileType")
        .and_then(Value::as_str)
        .map(str::to_owned);
    Some(Document {
        id,
        name,
        kind,
        file_type,
    })
}

fn mime_for(file: &Path) -> Result<&'static str, String> {
    let extension = file
        .extension()
        .and_then(OsStr::to_str)
        .map(str::to_ascii_lowercase);
    match extension.as_deref() {
        Some("pdf") => Ok("application/pdf"),
        Some("epub") => Ok("application/epub+zip"),
        Some(other) => Err(format!(
            "cannot upload {}: only .pdf and .epub are supported by the web interface (got .{other})",
            file.display()
        )),
        None => Err(format!(
            "cannot upload {}: the file has no extension (expected .pdf or .epub)",
            file.display()
        )),
    }
}

fn part_path(output: &Path) -> Result<PathBuf, String> {
    let name = output
        .file_name()
        .ok_or_else(|| format!("{} has no file name", output.display()))?
        .to_string_lossy();
    Ok(output.with_file_name(format!(".{name}.part-{}", std::process::id())))
}

fn curl(args: Vec<OsString>) -> Result<Output, String> {
    let mut command = Command::new("curl");
    command
        .arg("--silent")
        .arg("--show-error")
        .arg("--connect-timeout")
        .arg("5")
        .args(args);
    let out = command.output().map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            "curl is required for HTTP transfers; install curl and retry".to_owned()
        } else {
            format!("cannot run curl: {err}")
        }
    })?;
    if !out.status.success() {
        return Err(curl_error(&String::from_utf8_lossy(&out.stderr)));
    }
    Ok(out)
}

fn curl_error(stderr: &str) -> String {
    let text = stderr.trim();
    let unreachable = [
        "Couldn't connect",
        "Failed to connect",
        "Connection refused",
    ]
    .iter()
    .any(|needle| text.contains(needle));
    let hint = if unreachable {
        " — is the USB cable connected and Settings > Storage > USB web interface on?"
    } else {
        ""
    };
    if text.is_empty() {
        format!("curl failed{hint}")
    } else {
        format!("{text}{hint}")
    }
}

fn split_status(text: &str) -> Result<(u16, Vec<u8>), String> {
    let (body, status) = text
        .rsplit_once('\n')
        .ok_or_else(|| "curl did not report an HTTP status".to_owned())?;
    let status = status
        .trim()
        .parse::<u16>()
        .map_err(|_| format!("curl reported an invalid HTTP status: {status:?}"))?;
    Ok((status, body.as_bytes().to_vec()))
}

fn upload_error(status: u16, body: &[u8]) -> String {
    let text = body_text(body);
    let lower = text.to_ascii_lowercase();
    if status == 400 && lower.contains("unsupported file type") {
        return format!(
            "the tablet rejected the file as an unsupported type: {text}\n\
             hint: a PDF/EPUB must be valid. For EPUB, `mimetype` must be the first \
             entry, stored uncompressed, followed by META-INF/container.xml."
        );
    }
    with_snippet(format!("upload failed: HTTP {status}"), body)
}

fn with_snippet(prefix: String, body: &[u8]) -> String {
    let text = body_text(body);
    if text.is_empty() {
        prefix
    } else {
        format!("{prefix}: {text}")
    }
}

fn body_text(body: &[u8]) -> String {
    let text = String::from_utf8_lossy(body);
    let trimmed = text.trim();
    if trimmed.chars().count() > 300 {
        let head: String = trimmed.chars().take(300).collect();
        format!("{head}…")
    } else {
        trimmed.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_is_normalized_and_defaults_to_http() {
        assert_eq!(Client::new("10.11.99.1").unwrap().base, "http://10.11.99.1");
        assert_eq!(
            Client::new("http://10.11.99.1/").unwrap().base,
            "http://10.11.99.1"
        );
        assert_eq!(
            Client::new("https://tablet:8443").unwrap().base,
            "https://tablet:8443"
        );
        assert!(Client::new("   ").is_err());
        assert!(Client::new("http://").is_err());
    }

    #[test]
    fn only_pdf_and_epub_are_uploaded() {
        assert_eq!(mime_for(Path::new("a.PDF")).unwrap(), "application/pdf");
        assert_eq!(
            mime_for(Path::new("b.EPUB")).unwrap(),
            "application/epub+zip"
        );
        assert!(mime_for(Path::new("c.txt")).is_err());
        assert!(mime_for(Path::new("no-extension")).is_err());
    }

    #[test]
    fn status_and_body_are_split_at_the_last_line() {
        let (status, body) = split_status("{\n  \"a\": 1\n}\n201").unwrap();
        assert_eq!(status, 201);
        assert_eq!(body, b"{\n  \"a\": 1\n}");
        assert!(split_status("no newline").is_err());
    }

    #[test]
    fn folder_paths_match_the_documented_endpoints() {
        assert_eq!(folder_path(None), "/documents/");
        assert_eq!(folder_path(Some("abc")), "/documents/abc");
    }

    #[test]
    fn documents_prefer_the_current_spelling_but_accept_the_typo() {
        let doc = document(&serde_json::json!({
            "ID": "id-1",
            "VisibleName": "中文书名",
            "Type": "DocumentType",
            "fileType": "pdf"
        }))
        .unwrap();
        assert_eq!(doc.name, "中文书名");
        assert_eq!(doc.file_type.as_deref(), Some("pdf"));

        let doc = document(&serde_json::json!({
            "ID": "id-2",
            "VissibleName": "Old spelling",
            "Type": "CollectionType"
        }))
        .unwrap();
        assert_eq!(doc.name, "Old spelling");
        assert!(doc.is_folder());
    }
}
