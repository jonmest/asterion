//! Answers a request with a file of the folder that `asterion dev` serves (PKG-22).

use std::path::{Path, PathBuf};
use std::str;

use crate::build::dev::request::{self, Request};
use crate::build::page;
use crate::disk;

/// What to do with a request.
pub(crate) enum Answer {
    /// Send this response, and close the connection.
    Response(Vec<u8>),
    /// Keep the connection open for the events of the builds.
    Events,
    /// Pass the request on to the server of `--api` or the service of the app, as there is no file for it.
    Forward,
}

/// Whether requests that no file answers go to the server of `--api` or the service of the app.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Api {
    Given,
    None,
}

/// The files that are served.
pub(crate) struct Folder {
    /// The folder, as a full path.
    pub(crate) root: PathBuf,
    /// The names in it that are served, for the page of an app (PKG-30), or `None` for all.
    pub(crate) only: Option<Vec<String>>,
}

impl Folder {
    /// Whether the file with the path of these parts is one to serve.
    fn has(&self, parts: &[String]) -> bool {
        match (&self.only, parts.first()) {
            (Some(only), Some(first)) => only.contains(first),
            (None, _) | (_, None) => true,
        }
    }
}

/// What answers `request`, with the files of `folder`.
pub(crate) fn answer(request: &Request, folder: &Folder, api: Api) -> Answer {
    let path = request.target.split(['?', '#']).next().unwrap_or_default();
    let is_read = matches!(request.method.as_str(), "GET" | "HEAD");
    if path == page::EVENTS && is_read {
        return Answer::Events;
    }
    let Some(parts) = parts(path) else {
        return Answer::Response(status(
            "403 Forbidden",
            "this path is outside of the folder",
        ));
    };
    if !is_read {
        return match api {
            Api::Given => Answer::Forward,
            Api::None => Answer::Response(status(
                "405 Method Not Allowed",
                "this server only sends files, so only `GET` and `HEAD` work",
            )),
        };
    }
    let root = &folder.root;
    let mut file = parts
        .iter()
        .fold(root.clone(), |file, part| file.join(part));
    if api == Api::None && is_address_of_page(request, &parts, &file) {
        return first_page(root, &request.method);
    }
    if !folder.has(&parts) {
        return missing(path, api);
    }
    if disk::is_folder(&file) {
        if !path.ends_with('/') {
            return Answer::Response(moved(&format!("{path}/")));
        }
        if path == "/" {
            return first_page(root, &request.method);
        }
        file.push("index.html");
    }
    match read(&file, root) {
        Found::File(content) => Answer::Response(file_response(&file, content, &request.method)),
        Found::Outside => {
            Answer::Response(status("403 Forbidden", "this file is outside the folder"))
        }
        Found::Missing => missing(path, api),
    }
}

/// Whether a person opened an address that is no file, as `/notes/3` of a page with that route: a
/// browser that opens a page asks for HTML. A name with a point is a file that is missing.
fn is_address_of_page(request: &Request, parts: &[String], file: &Path) -> bool {
    let is_name = parts.last().is_some_and(|last| !last.contains('.'));
    let is_hidden = parts.iter().any(|part| part.starts_with('.'));
    is_name
        && !is_hidden
        && !file.exists()
        && request::header(&request.headers, "accept")
            .is_some_and(|accept| accept.contains("text/html"))
}

/// What answers `/` and every address of the page that is no file: `index.html`, or the page that the
/// build makes for a package without one (PKG-21).
fn first_page(root: &Path, method: &str) -> Answer {
    let own = root.join("index.html");
    match read(&own, root) {
        Found::File(content) => return Answer::Response(file_response(&own, content, method)),
        Found::Outside => {
            return Answer::Response(status("403 Forbidden", "this file is outside the folder"));
        }
        Found::Missing => {}
    }
    let made = root.join("dist/index.html");
    match read(&made, root) {
        Found::File(content) => {
            let page = page::index_at_root(&String::from_utf8_lossy(&content));
            Answer::Response(file_response(&made, page.into_bytes(), method))
        }
        Found::Outside | Found::Missing => missing("/", Api::None),
    }
}

/// What answers a request for `path`, which no file does.
fn missing(path: &str, api: Api) -> Answer {
    if api == Api::Given {
        return Answer::Forward;
    }
    let page = page::not_found(path).into_bytes();
    Answer::Response(response(
        "404 Not Found",
        "text/html; charset=utf-8",
        "",
        &page,
    ))
}

/// The parts of `path` after decoding, or `None` if one is `..` or `.`, or could lead elsewhere.
/// The hidden ones are kept, and are not found.
fn parts(path: &str) -> Option<Vec<String>> {
    let decoded = decode(path)?;
    let mut parts = Vec::new();
    let named = decoded.split('/').filter(|part| !part.is_empty());
    for part in named {
        let is_odd = part.contains(['\\', '\0', ':']);
        if part == "." || part == ".." || is_odd {
            return None;
        }
        parts.push(part.to_owned());
    }
    Some(parts)
}

/// `path` with each `%` and two hexadecimal digits replaced by that byte. `None` if it is not
/// UTF-8 then, or a `%` is not followed by two digits.
fn decode(path: &str) -> Option<String> {
    let mut bytes = Vec::new();
    let mut rest = path.as_bytes();
    while let Some((&byte, after)) = rest.split_first() {
        if byte == b'%' {
            let digits = str::from_utf8(after.get(..2)?).ok()?;
            bytes.push(u8::from_str_radix(digits, 16).ok()?);
            rest = after.get(2..)?;
        } else {
            bytes.push(byte);
            rest = after;
        }
    }
    String::from_utf8(bytes).ok()
}

/// What is at a path.
enum Found {
    File(Vec<u8>),
    /// A link leads out of the folder.
    Outside,
    /// There is no file, or it is hidden.
    Missing,
}

/// The file at `file`, if it is inside `root` without the links, and not hidden.
fn read(file: &Path, root: &Path) -> Found {
    let Ok(full) = disk::full_path(file) else {
        return Found::Missing;
    };
    let Ok(inside) = full.strip_prefix(root) else {
        return Found::Outside;
    };
    let is_hidden = inside
        .iter()
        .any(|part| part.as_encoded_bytes().starts_with(b"."));
    // What is no file, such as a named pipe, can take forever to read.
    if is_hidden || !disk::is_file(&full) {
        return Found::Missing;
    }
    match disk::read(&full) {
        Ok(content) => Found::File(content),
        Err(_) => Found::Missing,
    }
}

/// The response with a file. A page gets the script of `asterion dev`.
fn file_response(file: &Path, content: Vec<u8>, method: &str) -> Vec<u8> {
    let extension = file.extension().and_then(|extension| extension.to_str());
    let kind = kind(&extension.unwrap_or_default().to_ascii_lowercase());
    let content = if kind.starts_with("text/html") {
        page::with_script(&String::from_utf8_lossy(&content)).into_bytes()
    } else {
        content
    };
    let mut response = response("200 OK", kind, "", &content);
    if method == "HEAD" {
        response.truncate(response.len().saturating_sub(content.len()));
    }
    response
}

/// The type of a file with the extension `extension`, in small letters.
fn kind(extension: &str) -> &'static str {
    match extension {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "txt" | "ast" => "text/plain; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "wasm" => "application/wasm",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

/// A response that sends the browser to `to`.
fn moved(to: &str) -> Vec<u8> {
    response(
        "302 Found",
        "text/plain; charset=utf-8",
        &format!("location: {to}\r\n"),
        b"",
    )
}

/// A response with a status and a short text that says why.
pub(crate) fn status(status: &str, why: &str) -> Vec<u8> {
    let body = format!("{why}\n");
    response(status, "text/plain; charset=utf-8", "", body.as_bytes())
}

/// A whole response, which the browser does not keep. `more` are more lines of headers.
fn response(status: &str, kind: &str, more: &str, body: &[u8]) -> Vec<u8> {
    let length = body.len();
    let head = format!(
        "HTTP/1.1 {status}\r\ncontent-type: {kind}\r\ncontent-length: {length}\r\n\
         cache-control: no-store\r\nconnection: close\r\n{more}\r\n"
    );
    let mut response = head.into_bytes();
    response.extend_from_slice(body);
    response
}

#[cfg(test)]
mod tests {
    use super::parts;

    // [PKG-22]
    #[test]
    fn a_path_that_leaves_the_folder_has_no_parts() {
        assert_eq!(
            parts("/dist/main.js"),
            Some(vec!["dist".to_owned(), "main.js".to_owned()])
        );
        assert_eq!(parts("/a%20b"), Some(vec!["a b".to_owned()]));
        assert_eq!(parts("/"), Some(Vec::new()));
        for path in ["/../x", "/a/%2e%2e/x", "/a/./b", "/a%5c..", "/c:", "/%zz"] {
            assert_eq!(parts(path), None, "{path}");
        }
    }
}
