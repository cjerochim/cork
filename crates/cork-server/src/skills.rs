//! The built-in agent skills over HTTP (HANDOFF 22): `/llms.txt` and
//! `/skills/<name>`. Host-checked like the board page, and open without a
//! token: they hold the same text as the public repo, and no board data.

use axum::body::Body;
use axum::extract::Path;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};

fn text(body: String) -> Response {
    let mut r = Response::new(Body::from(body));
    let h = r.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/markdown; charset=utf-8"),
    );
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    r
}

/// The index, with links on the address the caller used (the guard has
/// already checked that `Host` is one this daemon serves).
pub async fn llms_txt(headers: HeaderMap) -> Response {
    let host = headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("localhost");
    text(cork_core::skills::llms_txt(&format!("http://{host}")))
}

/// `/skills/lead` or `/skills/lead.md`.
pub async fn skill(Path(name): Path<String>) -> Response {
    let name = name.strip_suffix(".md").unwrap_or(&name);
    match cork_core::skills::get(name) {
        Some(s) => text(s.text.to_string()),
        None => (
            StatusCode::NOT_FOUND,
            format!(
                "no skill `{name}`; Cork has {}\n",
                cork_core::skills::names()
            ),
        )
            .into_response(),
    }
}
