//! `/settings/pair?code=…`: the QR code a phone scans to pair. The code is
//! single use and lasts five minutes; the page says when the phone has it.

use qrcode::{QrCode, render::svg};
use topcoat::{
    Result,
    context::Cx,
    router::{content::Json, page, query_params, route},
    view::{Unescaped, View, view},
};

use crate::ui::{base_url, guard, icon, pull};

#[query_params(error = bad_request)]
#[derive(Clone)]
pub struct PairQuery {
    pub code: Option<String>,
}

/// The QR code as inline SVG, drawn in the text colour.
fn qr_svg(data: &str) -> String {
    QrCode::new(data.as_bytes())
        .map(|c| c.render::<svg::Color<'_>>().min_dimensions(220, 220).quiet_zone(false).dark_color(svg::Color("currentColor")).light_color(svg::Color("transparent")).build())
        .unwrap_or_default()
}

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let code = query_params::<PairQuery>(cx)?.clone().code.unwrap_or_default();
    let base = base_url(cx);
    let link = format!("pull://pair?host={}&code={}", urlencoding::encode(&base), urlencoding::encode(&code));
    let svg = qr_svg(&link);
    let used = pull(cx).pairing_code_used(&code).await.unwrap_or(false);
    Ok(view! {
        <main id="main" class="narrow">
            <div class="page-head">
                <a class="icon-btn" href="/settings" aria-label="Back to Settings">icon(name: "back")</a>
                <h1>"Pair a device"</h1>
            </div>
            <section class="card pair" data-pair=(&code)>
                if used {
                    <p class="notice green" role="status">icon(name: "check") "Paired. The phone is listed in Settings."</p>
                } else {
                    <p class="secondary">"In the PULL app, choose Pair with server and scan this code. It works once, for five minutes."</p>
                    <div class="qr" role="img" aria-label="QR code for pairing">(Unescaped::new_unchecked(svg))</div>
                    <div class="pair-code">
                        <span class="secondary">"Or type"</span>
                        <span class="code">(&code)</span>
                        <span class="secondary">"at " (&base)</span>
                    </div>
                    <p class="notice green" role="status" hidden="">icon(name: "check") "Paired. The phone is listed in Settings."</p>
                }
                <div class="actions"><a class="pill small" href="/settings">icon(name: "check") "Done"</a></div>
            </section>
        </main>
    })
}

#[route(POST "./status")]
pub async fn status(cx: &Cx, Json(q): Json<serde_json::Value>) -> Result<Json<serde_json::Value>> {
    guard(cx).await?;
    let code = q.get("code").and_then(|c| c.as_str()).unwrap_or_default();
    Ok(Json(serde_json::json!({ "used": pull(cx).pairing_code_used(code).await.unwrap_or(false) })))
}
