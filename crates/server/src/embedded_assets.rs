//! Phone bundle embedded into the release binary (PLAN 7.1).
//!
//! `rust-embed` glues the contents of `phone/dist/` into the compiled
//! exe so the released app is a single-file drop without an external
//! `phone/dist` directory. Debug builds (no `debug-embed` feature)
//! read from disk on every request, so `trunk serve --watch` still
//! iterates live; release builds bake the bytes in.
//!
//! The fallback in `http::router` calls into here for any path that
//! matched no route. Manifest +
//! icon handlers also read through this module so they get the same
//! debug-vs-release behavior automatically.

use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use rust_embed::RustEmbed;

/// Embedded snapshot of `phone/dist/` at compile time. The path is
/// relative to *this crate's* manifest (`crates/server/Cargo.toml`),
/// not the workspace root, so it walks up two levels to the `phone`
/// crate.
///
/// `RustEmbed` re-runs each build in release mode (the macro emits
/// the file list at compile time); the workspace's `phone` build
/// pipeline (`trunk build --release` per the README) needs to run
/// before `cargo build --release` for the embedded files to reflect
/// any phone-side changes. CI wires that order in `.github/workflows/`.
#[derive(RustEmbed)]
#[folder = "../../phone/dist"]
pub struct PhoneBundle;

/// Look up an embedded path. Returns the bytes + a guessed
/// content-type. `None` for paths not in the bundle. The lookup is
/// case-sensitive — the bundle ships lowercase paths.
pub fn lookup(path: &str) -> Option<(Vec<u8>, &'static str)> {
    // A debug build reads the folder off the disk, where the embedding crate
    // follows a symlink out of it.
    if !is_bundle_key(path) {
        return None;
    }
    let asset = PhoneBundle::get(path)?;
    let content_type = guess_content_type(path);
    Some((asset.data.into_owned(), content_type))
}

/// Whether a path from a URL names something inside the bundle's folder: no
/// climbing out, and none of what makes a Windows path start somewhere else.
fn is_bundle_key(path: &str) -> bool {
    !path.contains(['\\', ':']) && path.split('/').all(|part| part != "..")
}

/// Map a filename extension to a Content-Type the browser will
/// accept. `text/plain` is the safe fallback for anything we don't
/// recognise; the iOS PWA flow specifically needs the WASM, JS, and
/// `webmanifest` types right or the bundle won't load.
pub fn guess_content_type(path: &str) -> &'static str {
    let lower = path.to_ascii_lowercase();
    match () {
        _ if lower.ends_with(".html") => "text/html; charset=utf-8",
        _ if lower.ends_with(".js") => "application/javascript",
        _ if lower.ends_with(".wasm") => "application/wasm",
        _ if lower.ends_with(".css") => "text/css; charset=utf-8",
        _ if lower.ends_with(".webmanifest") => "application/manifest+json",
        _ if lower.ends_with(".json") => "application/json",
        _ if lower.ends_with(".svg") => "image/svg+xml",
        _ if lower.ends_with(".png") => "image/png",
        _ if lower.ends_with(".jpg") || lower.ends_with(".jpeg") => "image/jpeg",
        _ if lower.ends_with(".woff2") => "font/woff2",
        _ if lower.ends_with(".woff") => "font/woff",
        _ if lower.ends_with(".ico") => "image/x-icon",
        _ if lower.ends_with(".txt") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// Axum response: serve `path` from the embedded bundle, with the
/// matching Content-Type header. Returns a 404 if the path isn't in
/// the bundle. Used by the SPA fallback service AND by the per-asset
/// handlers (icons, manifest) to keep their debug/release behavior
/// uniform.
pub fn serve(path: &str) -> Response {
    match lookup(path) {
        Some((bytes, ct)) => {
            let mut resp: Response = (StatusCode::OK, bytes).into_response();
            if let Ok(value) = HeaderValue::from_str(ct) {
                resp.headers_mut().insert(header::CONTENT_TYPE, value);
            }
            resp
        }
        None => (StatusCode::NOT_FOUND, "asset not found").into_response(),
    }
}

/// The page's manifest link as `phone/index.html` writes it.
pub(crate) const MANIFEST_LINK: &str = r#"<link rel="manifest" href="/manifest.webmanifest">"#;

/// The page with `token` in its manifest link, which is what a paired browser
/// is sent. A page without the link goes out as it is: a home-screen icon made
/// from it would not pair itself.
fn with_manifest_token(page: Vec<u8>, token: &str) -> Vec<u8> {
    let page = match String::from_utf8(page) {
        Ok(page) => page,
        Err(e) => return e.into_bytes(),
    };
    if !page.contains(MANIFEST_LINK) {
        tracing::warn!("the page has no manifest link to put the token in");
    }
    let linked = format!(r#"<link rel="manifest" href="/manifest.webmanifest?t={token}">"#);
    page.replacen(MANIFEST_LINK, &linked, 1).into_bytes()
}

/// What a path outside the routes gets: the bytes of the page, or a file of the
/// bundle as it is. The page is `index.html`, asked for as `/`, by name or by
/// any path the bundle lacks, which the phone's own router then renders. A
/// `token` goes into its manifest link. `Err` is ready to send.
///
/// The one way to the page, in every build: what differs between a debug and a
/// release build is only where [`lookup`] gets the bytes, below the rewrite
/// (OpenSpec BC.31).
// The error is the reply itself, sent at once.
#[allow(clippy::result_large_err)]
pub fn page_or_asset(path: &str, token: Option<&str>) -> Result<Vec<u8>, Response> {
    let trimmed = path.trim_start_matches('/');
    if !trimmed.is_empty() && trimmed != "index.html" && lookup(trimmed).is_some() {
        return Err(serve(trimmed));
    }
    match lookup("index.html") {
        Some((bytes, _)) => Ok(match token {
            Some(token) => with_manifest_token(bytes, token),
            None => bytes,
        }),
        None => Err((StatusCode::NOT_FOUND, "phone bundle not embedded").into_response()),
    }
}

/// The page as sent. Never stored: iOS Safari (a home-screen app above all)
/// holds on to `index.html` and would miss a new bundle.
pub fn page_response(bytes: Vec<u8>) -> Response {
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        bytes,
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A release build serves the embedded copy and a debug build the one on
    /// disk, and no test runs a release build. So the difference has to stay
    /// inside the embedding crate: one read of the bundle, one way to the page
    /// with the rewrite in it, and no code here that asks which build it is.
    #[test]
    fn a_release_and_a_debug_build_rewrite_the_page_in_one_function() {
        let code = |source: &'static str| {
            let code = source.split("#[cfg(test)]").next().expect("a first part");
            code.lines()
                .filter(|line| !line.trim_start().starts_with("//"))
                .collect::<Vec<_>>()
                .join("\n")
        };
        let here = code(include_str!("embedded_assets.rs"));
        for which_build in ["cfg(", "cfg!(", "cfg_attr("] {
            assert!(!here.contains(which_build), "{which_build}");
        }
        assert_eq!(here.matches("PhoneBundle::get(").count(), 1);
        assert_eq!(here.matches("lookup(\"index.html\")").count(), 1);
        assert_eq!(
            here.matches("with_manifest_token(").count(),
            2,
            "its own and one call"
        );

        let routes = include_str!("http.rs");
        assert_eq!(routes.matches("page_or_asset(").count(), 1);
        assert_eq!(routes.matches("PhoneBundle").count(), 0);
        assert_eq!(routes.matches("lookup(\"index.html\")").count(), 0);
    }

    #[test]
    fn a_bundle_key_stays_in_the_folder() {
        for key in [
            "..",
            "../x",
            "a/../x",
            "a/..",
            "a\\..\\x",
            "C:/x",
            "\\\\host\\x",
        ] {
            assert!(!is_bundle_key(key), "{key}");
        }
        for key in ["index.html", "icons/icon-180.png", "a..b.js"] {
            assert!(is_bundle_key(key), "{key}");
        }
    }
}
