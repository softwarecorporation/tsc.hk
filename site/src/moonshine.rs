//! Site-scoped Rust port of Moonshine 0.4.1's HTTP transport contract.
//!
//! Application routes are native Axum services, not a proxy to Bun. This ports
//! the site's used subset: static containment/MIME/security, method dispatch,
//! canonical redirects, not-found handling, and HEAD finalization. It does not
//! claim to implement Moonshine's unused JS loaders or client signal kernel.
//! See MOONSHINE.md for upstream provenance and the retained ISC notice.

#[cfg(not(target_arch = "wasm32"))]
use std::{path::PathBuf, sync::Arc};

use axum::{
    body::{Body, HttpBody},
    extract::Request,
    http::{header, HeaderValue, Method, StatusCode},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    Router,
};

#[cfg(not(target_arch = "wasm32"))]
pub fn create_request_handler(application: Router, public_dir: PathBuf) -> Router {
    let root = Arc::new(public_dir);
    application
        .fallback(move |request: Request| static_response(request, root))
        .layer(middleware::from_fn(finalize))
}

#[cfg(target_arch = "wasm32")]
pub fn create_request_handler(application: Router, assets: worker::Fetcher) -> Router {
    application
        .fallback(move |request: Request| {
            let assets = assets.clone();
            worker::send::SendFuture::new(async move {
                if request.method() != Method::GET && request.method() != Method::HEAD {
                    return (
                        StatusCode::METHOD_NOT_ALLOWED,
                        [(header::ALLOW, "GET, HEAD")],
                    )
                        .into_response();
                }
                let mime = content_type(request.uri().path().rsplit('.').next().unwrap_or(""));
                let (parts, _) = request.into_parts();
                let request = axum::http::Request::from_parts(parts, worker::Body::empty());
                match assets.fetch_request(request).await {
                    Ok(mut response) => {
                        response
                            .headers_mut()
                            .entry(header::CONTENT_TYPE)
                            .or_insert(HeaderValue::from_static(mime));
                        response.map(Body::new)
                    }
                    Err(_) => StatusCode::BAD_GATEWAY.into_response(),
                }
            })
        })
        .layer(middleware::from_fn(finalize))
}

pub fn not_found() -> Response {
    (
        StatusCode::NOT_FOUND,
        [(header::HeaderName::from_static("x-robots-tag"), "noindex")],
        Html(include_str!("../../public/404.html")),
    )
        .into_response()
}

async fn finalize(mut request: Request, next: Next) -> Response {
    let is_head = request.method() == Method::HEAD;
    let is_read = is_head || request.method() == Method::GET;
    let destination = if is_read {
        match request.uri().path() {
            "/index.html" => Some("/"),
            "/telekinesis" | "/telekinesis/index.html" => Some("/telekinesis/"),
            _ => None,
        }
    } else {
        None
    };
    let mut response = if let Some(destination) = destination {
        let location = match request.uri().query() {
            Some(query) => format!("{destination}?{query}"),
            None => destination.to_owned(),
        };
        (
            StatusCode::PERMANENT_REDIRECT,
            [(header::LOCATION, location)],
        )
            .into_response()
    } else {
        // Render GET so HEAD keeps its representation headers before discarding the body.
        if is_head {
            *request.method_mut() = Method::GET;
        }
        next.run(request).await
    };
    if response.status() == StatusCode::NOT_FOUND {
        response = not_found();
    }
    for (name, value) in [
        ("server", "moonshine-rust"),
        ("x-content-type-options", "nosniff"),
        ("x-frame-options", "DENY"),
        ("referrer-policy", "no-referrer"),
    ] {
        response
            .headers_mut()
            .entry(name)
            .or_insert(HeaderValue::from_static(value));
    }
    if is_head {
        #[cfg(target_arch = "wasm32")]
        if !response.headers().contains_key(header::CONTENT_LENGTH) {
            // Assets streams have no byte-length hint. Read only HEAD responses to preserve GET's length.
            let body = std::mem::replace(response.body_mut(), Body::empty());
            if let Ok(bytes) = axum::body::to_bytes(body, usize::MAX).await {
                response
                    .headers_mut()
                    .insert(header::CONTENT_LENGTH, HeaderValue::from(bytes.len()));
            }
        }
        if !response.headers().contains_key(header::CONTENT_LENGTH) {
            if let Some(length) = response.body().size_hint().exact() {
                response
                    .headers_mut()
                    .insert(header::CONTENT_LENGTH, HeaderValue::from(length));
            }
        }
        *response.body_mut() = Body::empty();
    }
    response
}

#[cfg(not(target_arch = "wasm32"))]
async fn static_response(request: Request, root: Arc<PathBuf>) -> Response {
    if request.method() != Method::GET && request.method() != Method::HEAD {
        return (
            StatusCode::METHOD_NOT_ALLOWED,
            [(header::ALLOW, "GET, HEAD")],
        )
            .into_response();
    }
    let mut candidate = root.as_ref().clone();
    let mut count = 0;
    for segment in request
        .uri()
        .path()
        .split('/')
        .filter(|part| !part.is_empty())
    {
        let mut bytes = segment.bytes();
        while let Some(byte) = bytes.next() {
            if byte == b'%'
                && !(bytes.next().is_some_and(|byte| byte.is_ascii_hexdigit())
                    && bytes.next().is_some_and(|byte| byte.is_ascii_hexdigit()))
            {
                return not_found();
            }
        }
        let Ok(segment) = percent_encoding::percent_decode_str(segment).decode_utf8() else {
            return not_found();
        };
        if segment == "."
            || segment == ".."
            || segment.contains(['\0', '/', '\\'])
            || (segment.starts_with('.') && segment != ".well-known")
        {
            return not_found();
        }
        candidate.push(segment.as_ref());
        count += 1;
    }
    if count == 0 {
        return not_found();
    }
    let Ok(real) = tokio::fs::canonicalize(&candidate).await else {
        return not_found();
    };
    if !real.starts_with(root.as_ref()) {
        return not_found();
    }
    let Ok(metadata) = tokio::fs::metadata(&real).await else {
        return not_found();
    };
    if !metadata.is_file() {
        return not_found();
    }
    let Ok(bytes) = tokio::fs::read(&real).await else {
        return not_found();
    };
    (
        [(
            header::CONTENT_TYPE,
            content_type(
                candidate
                    .extension()
                    .and_then(|value| value.to_str())
                    .unwrap_or(""),
            ),
        )],
        bytes,
    )
        .into_response()
}

fn content_type(extension: &str) -> &'static str {
    match extension.to_ascii_lowercase().as_str() {
        "css" => "text/css; charset=utf-8",
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" | "map" => "application/json; charset=utf-8",
        "txt" | "md" | "vert" | "frag" | "glsl" => "text/plain; charset=utf-8",
        "xml" => "application/xml; charset=utf-8",
        "wasm" => "application/wasm",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "ico" => "image/x-icon",
        "webp" => "image/webp",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}
