//! The no-JS confirm step. A form that must ask first carries hidden
//! `_confirm` fields (`pull_ui::ui::ask`); with JS the page asks in a dialog
//! and adds `confirm=yes`. A post that arrives without it gets this page
//! instead: the question, and a button that posts the same fields again with
//! `confirm=yes`.

use axum::{
    body::Body,
    extract::Request,
    http::{Method, header},
    middleware::Next,
    response::{Html, IntoResponse, Response},
};

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

/// A path on this site taken from the Referer, else the home page.
fn back_from(req_host: Option<&str>, referer: Option<&str>) -> String {
    let Some(r) = referer else { return "/".into() };
    let rest = r.strip_prefix("http://").or_else(|| r.strip_prefix("https://"));
    match (rest, req_host) {
        (Some(rest), Some(host)) if rest.starts_with(host) => {
            let p = &rest[host.len()..];
            if p.starts_with('/') && !p.starts_with("//") { p.to_owned() } else { "/".into() }
        }
        _ => "/".into(),
    }
}

pub async fn step(req: Request, next: Next) -> Response {
    let form = req.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).is_some_and(|v| v.starts_with("application/x-www-form-urlencoded"));
    if req.method() != Method::POST || !form {
        return next.run(req).await;
    }
    let (parts, body) = req.into_parts();
    let Ok(bytes) = axum::body::to_bytes(body, 1 << 20).await else {
        return (axum::http::StatusCode::PAYLOAD_TOO_LARGE, "Too large").into_response();
    };
    let pairs: Vec<(String, String)> = form_urlencoded::parse(&bytes).into_owned().collect();
    let get = |k: &str| pairs.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    let (Some(q), false) = (get("_confirm"), get("confirm") == Some("yes")) else {
        return next.run(Request::from_parts(parts, Body::from(bytes))).await;
    };
    let detail = get("_confirm_detail").unwrap_or_default();
    let ok = get("_confirm_ok").filter(|s| !s.is_empty()).unwrap_or("Confirm");
    let kind = if get("_confirm_kind") == Some("main") { "main" } else { "danger" };
    let action = parts.uri.path_and_query().map(|p| p.as_str()).unwrap_or("/");
    let host = parts.headers.get(header::HOST).and_then(|v| v.to_str().ok());
    let back = back_from(host, parts.headers.get(header::REFERER).and_then(|v| v.to_str().ok()));
    let hidden: String = pairs
        .iter()
        .filter(|(k, _)| k != "confirm")
        .map(|(k, v)| format!(r#"<input type="hidden" name="{}" value="{}">"#, esc(k), esc(v)))
        .collect();
    Html(format!(
        r#"<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover"><meta name="color-scheme" content="dark light"><title>PULL</title><link rel="stylesheet" href="{css}"><script src="{theme}"></script></head>
<body class="bare"><main id="main" class="confirm-page"><section class="card confirm-card" role="alertdialog" aria-labelledby="cq" aria-describedby="cd"><h1 id="cq">{q}</h1><p id="cd" class="secondary">{detail}</p>
<form method="post" action="{action}">{hidden}<input type="hidden" name="confirm" value="yes"><div class="actions"><button class="pill {kind}" type="submit" autofocus>{ok_icon}{ok}</button><a class="pill" href="{back}">{close_icon}Cancel</a></div></form></section></main></body></html>"#,
        css = pull_ui::app::css_url(),
        theme = pull_ui::app::theme_url(),
        q = esc(q),
        detail = esc(detail),
        action = esc(action),
        ok = esc(ok),
        ok_icon = svg(if kind == "danger" { "trash" } else { "check" }),
        close_icon = svg("close"),
        back = esc(&back),
    ))
    .into_response()
}

#[cfg(test)]
mod tests {
    #[test]
    fn back_stays_on_this_site() {
        assert_eq!(super::back_from(Some("pull.example"), Some("https://pull.example/settings/hubs/x")), "/settings/hubs/x");
        assert_eq!(super::back_from(Some("pull.example"), Some("https://evil.example/x")), "/");
        assert_eq!(super::back_from(Some("pull.example"), Some("https://pull.example//evil.example")), "/");
        assert_eq!(super::back_from(Some("pull.example"), None), "/");
    }
}

/// One of the UI's line icons, as the pages draw it.
fn svg(name: &str) -> String {
    format!(r#"<svg class="icon" viewBox="0 0 24 24" aria-hidden="true">{}</svg>"#, pull_ui::ui::icon_paths(name))
}
