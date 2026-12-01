//! End-to-end tests for `rmpp-web` against a mock USB web interface.
//!
//! The mock is a tiny HTTP/1.1 server on 127.0.0.1 so the real binary, the
//! real curl invocation, the multipart body and the download-to-file path are
//! all exercised.  It is deliberately not a general HTTP server: it reads one
//! request per connection, replies with `Connection: close`, and records what
//! the tool sent.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Debug)]
struct Request {
    method: String,
    path: String,
    body: Vec<u8>,
}

struct Mock {
    port: u16,
    requests: Arc<Mutex<Vec<Request>>>,
}

impl Mock {
    fn start<F>(handler: F) -> Mock
    where
        F: Fn(&Request, usize) -> (u16, String, Vec<u8>) + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind a mock port");
        let port = listener.local_addr().expect("mock address").port();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&requests);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = match stream {
                    Ok(stream) => stream,
                    Err(_) => continue,
                };
                let request = match read_request(&mut stream) {
                    Some(request) => request,
                    None => continue,
                };
                let index = {
                    let mut log = log.lock().expect("mock request log");
                    log.push(request.clone());
                    log.len() - 1
                };
                let (status, content_type, body) = handler(&request, index);
                if write_response(&mut stream, status, &content_type, &body).is_err() {
                    break;
                }
            }
        });
        Mock { port, requests }
    }

    fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    fn requests(&self) -> Vec<Request> {
        self.requests.lock().expect("mock request log").clone()
    }
}

fn read_request(stream: &mut TcpStream) -> Option<Request> {
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    let mut request_line = String::new();
    reader.read_line(&mut request_line).ok()?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next()?.to_owned();
    let path = parts.next()?.to_owned();

    let mut content_length = 0usize;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).ok()? == 0 {
            return None;
        }
        if line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                content_length = value.trim().parse().ok()?;
            }
            assert!(
                !name.eq_ignore_ascii_case("transfer-encoding"),
                "the tool must send a Content-Length body, got: {line:?}"
            );
        }
    }

    let mut body = vec![0u8; content_length];
    if content_length > 0 {
        reader.read_exact(&mut body).ok()?;
    }
    Some(Request { method, path, body })
}

fn write_response(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        201 => "Created",
        400 => "Bad Request",
        404 => "Not Found",
        _ => "Status",
    };
    write!(
        stream,
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body)?;
    stream.flush()
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rmpp-web"))
        .args(args)
        .output()
        .expect("the rmpp-web binary must run")
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn doc(id: &str, name: &str, kind: &str) -> String {
    format!(r#"{{"ID":"{id}","VisibleName":"{name}","Type":"{kind}"}}"#)
}

fn docs(items: &[String]) -> Vec<u8> {
    format!("[{}]", items.join(",")).into_bytes()
}

fn temp_file(name: &str, contents: &[u8]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "rmpp-web-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&dir).expect("create the test directory");
    let path = dir.join(name);
    fs::write(&path, contents).expect("write the test file");
    path
}

#[test]
fn list_prints_the_root_documents() {
    let mock = Mock::start(|request, _| {
        assert_eq!(request.method, "GET");
        assert_eq!(request.path, "/documents/");
        (
            200,
            "application/json".to_owned(),
            docs(&[
                doc("id-1", "Go further", "DocumentType"),
                doc("id-2", "中文书名", "DocumentType"),
            ]),
        )
    });

    let out = run(&["--host", &mock.url(), "list"]);
    assert!(out.status.success(), "stderr: {}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("id-1"), "{text}");
    assert!(text.contains("Go further"), "{text}");
    assert!(text.contains("中文书名"), "{text}");
}

#[test]
fn list_json_is_the_device_payload() {
    let mock = Mock::start(|_, _| {
        (
            200,
            "application/json".to_owned(),
            br#"[{"ID":"id-1","VisibleName":"A","Type":"DocumentType"}]"#.to_vec(),
        )
    });

    let out = run(&["--host", &mock.url(), "list", "--json"]);
    assert!(out.status.success(), "stderr: {}", stderr(&out));
    assert_eq!(
        stdout(&out).trim(),
        r#"[{"ID":"id-1","VisibleName":"A","Type":"DocumentType"}]"#
    );
}

#[test]
fn list_recursive_descends_into_collections() {
    let mock = Mock::start(|request, _| match request.path.as_str() {
        "/documents/" => (
            200,
            "application/json".to_owned(),
            docs(&[doc("folder-1", "Books", "CollectionType")]),
        ),
        "/documents/folder-1" => (
            200,
            "application/json".to_owned(),
            docs(&[doc("id-2", "Inside", "DocumentType")]),
        ),
        other => panic!("unexpected path {other}"),
    });

    let out = run(&["--host", &mock.url(), "list", "--recursive"]);
    assert!(out.status.success(), "stderr: {}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("Books/"), "{text}");
    assert!(text.contains("Inside"), "{text}");
}

#[test]
fn list_json_recursive_is_one_flat_array() {
    let mock = Mock::start(|request, _| match request.path.as_str() {
        "/documents/" => (
            200,
            "application/json".to_owned(),
            docs(&[doc("folder-1", "Books", "CollectionType")]),
        ),
        "/documents/folder-1" => (
            200,
            "application/json".to_owned(),
            docs(&[doc("id-2", "Inside", "DocumentType")]),
        ),
        other => panic!("unexpected path {other}"),
    });

    let out = run(&["--host", &mock.url(), "list", "--recursive", "--json"]);
    assert!(out.status.success(), "stderr: {}", stderr(&out));
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).expect("valid JSON");
    let items = value.as_array().expect("an array");
    assert_eq!(items.len(), 2, "{value}");
    assert_eq!(items[0]["ID"], "folder-1");
    assert_eq!(items[0]["Path"], "Books");
    assert_eq!(items[1]["ID"], "id-2");
    assert_eq!(items[1]["Path"], "Books");
}

#[test]
fn upload_lists_the_target_first_then_posts_a_multipart_body() {
    let payload = b"%PDF-1.4\nrmpp-web test\n";
    let file = temp_file("book.pdf", payload);
    let list_calls = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&list_calls);

    let mock =
        Mock::start(
            move |request, _| match (request.method.as_str(), request.path.as_str()) {
                ("GET", "/documents/folder-1") => {
                    let call = counter.fetch_add(1, Ordering::SeqCst);
                    let items = if call == 0 {
                        vec![doc("old", "Old", "DocumentType")]
                    } else {
                        vec![
                            doc("old", "Old", "DocumentType"),
                            doc("new", "book", "DocumentType"),
                        ]
                    };
                    (200, "application/json".to_owned(), docs(&items))
                }
                ("POST", "/upload") => (
                    201,
                    "application/json".to_owned(),
                    br#"{"status":"Upload successful"}"#.to_vec(),
                ),
                (method, path) => panic!("unexpected request {method} {path}"),
            },
        );

    let out = run(&[
        "--host",
        &mock.url(),
        "upload",
        "--folder",
        "folder-1",
        file.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr: {}", stderr(&out));
    assert!(stdout(&out).contains("-> new"), "{}", stdout(&out));

    let requests = mock.requests();
    let seen: Vec<(&str, &str)> = requests
        .iter()
        .map(|request| (request.method.as_str(), request.path.as_str()))
        .collect();
    assert_eq!(
        seen,
        vec![
            ("GET", "/documents/folder-1"),
            ("POST", "/upload"),
            ("GET", "/documents/folder-1"),
        ]
    );

    let body = String::from_utf8_lossy(&requests[1].body);
    assert!(body.contains("name=\"file\""), "{body}");
    assert!(body.contains("filename=\"book.pdf\""), "{body}");
    assert!(body.contains("Content-Type: application/pdf"), "{body}");
    assert!(body.contains("%PDF-1.4"), "{body}");

    let _ = fs::remove_file(file);
}

#[test]
fn upload_without_a_folder_lists_the_root() {
    let file = temp_file("book.epub", b"PK\x03\x04fake epub");
    let list_calls = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&list_calls);
    let mock =
        Mock::start(
            move |request, _| match (request.method.as_str(), request.path.as_str()) {
                ("GET", "/documents/") => {
                    let call = counter.fetch_add(1, Ordering::SeqCst);
                    let items = if call == 0 {
                        vec![]
                    } else {
                        vec![doc("fresh", "book", "DocumentType")]
                    };
                    (200, "application/json".to_owned(), docs(&items))
                }
                ("POST", "/upload") => (201, "application/json".to_owned(), b"{}".to_vec()),
                (method, path) => panic!("unexpected request {method} {path}"),
            },
        );

    let out = run(&["--host", &mock.url(), "upload", file.to_str().unwrap()]);
    assert!(out.status.success(), "stderr: {}", stderr(&out));
    assert!(stdout(&out).contains("fresh"), "{}", stdout(&out));
    let requests = mock.requests();
    assert_eq!(requests[0].path, "/documents/");
    assert_eq!(requests[1].path, "/upload");
    assert!(
        String::from_utf8_lossy(&requests[1].body).contains("application/epub+zip"),
        "the EPUB must be tagged as application/epub+zip"
    );
    let _ = fs::remove_file(file);
}

#[test]
fn upload_rejects_a_non_document_without_touching_the_network() {
    let file = temp_file("notes.txt", b"hello");
    let mock = Mock::start(|_, _| panic!("no request expected"));
    let out = run(&["--host", &mock.url(), "upload", file.to_str().unwrap()]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("only .pdf and .epub"),
        "{}",
        stderr(&out)
    );
    assert!(mock.requests().is_empty());
    let _ = fs::remove_file(file);
}

#[test]
fn download_writes_the_pdf() {
    let mock = Mock::start(|request, _| {
        assert_eq!(request.method, "GET");
        assert_eq!(request.path, "/download/id-1/pdf");
        (
            200,
            "application/pdf".to_owned(),
            b"%PDF-1.4 downloaded".to_vec(),
        )
    });
    let output = temp_file("download.pdf", b"");
    let _ = fs::remove_file(&output);
    let out = run(&[
        "--host",
        &mock.url(),
        "download",
        "id-1",
        "-o",
        output.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr: {}", stderr(&out));
    assert_eq!(fs::read(&output).unwrap(), b"%PDF-1.4 downloaded");
    assert!(stdout(&out).contains("downloaded"));
    let _ = fs::remove_file(output);
}

#[test]
fn download_rmdoc_uses_the_archive_endpoint() {
    let mock = Mock::start(|request, _| {
        assert_eq!(request.path, "/download/id-1/rmdoc");
        (
            200,
            "application/zip".to_owned(),
            b"PK\x03\x04archive".to_vec(),
        )
    });
    let output = temp_file("download.rmdoc", b"");
    let _ = fs::remove_file(&output);
    let out = run(&[
        "--host",
        &mock.url(),
        "download",
        "id-1",
        "--format",
        "rmdoc",
        "-o",
        output.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr: {}", stderr(&out));
    assert_eq!(fs::read(&output).unwrap(), b"PK\x03\x04archive");
    let _ = fs::remove_file(output);
}

#[test]
fn a_failed_download_leaves_no_output_file() {
    let mock = Mock::start(|_, _| (404, "text/plain".to_owned(), b"not found".to_vec()));
    let output = temp_file("missing.pdf", b"");
    let _ = fs::remove_file(&output);
    let out = run(&[
        "--host",
        &mock.url(),
        "download",
        "missing",
        "-o",
        output.to_str().unwrap(),
    ]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("HTTP 404"), "{}", stderr(&out));
    assert!(stderr(&out).contains("rmdoc"), "{}", stderr(&out));
    assert!(
        !output.exists(),
        "a failed download must not leave a partial file"
    );
}

#[test]
fn help_and_version_describe_the_binary() {
    let out = run(&["--help"]);
    assert!(out.status.success());
    let text = stdout(&out);
    for needle in ["list", "upload", "download", "--format pdf|rmdoc", "--host"] {
        assert!(text.contains(needle), "missing {needle:?} in:\n{text}");
    }

    let out = run(&["--version"]);
    assert!(out.status.success());
    assert!(stdout(&out).contains(env!("CARGO_PKG_VERSION")));
}

#[test]
fn missing_command_is_a_usage_error() {
    let out = run(&[]);
    assert!(!out.status.success());
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr(&out).contains("missing command"));
}
