//! One API key or connector: what it may do, when it was used, revoke.

use topcoat::{
    Result,
    context::Cx,
    router::{error::SeeOther, module_param, page, route},
    view::{View, view},
};

use crate::ui::{ask, back, guard, icon, pull, seen};

module_param!(pub key_id: String else bad_request);

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let p = pull(cx);
    let id = key_id(cx)?.clone();
    let tz = p.local_tz().await;
    // A key, or a connector's sign-in.
    let (name, kind, scopes, made, used, expires) = match p.store().api_key(&id).await {
        Ok(k) => (k.name, "API key", k.scopes, k.created_at, k.last_used_at, k.expires_at),
        Err(_) => match p.store().connectors().await?.into_iter().find(|c| c.id == id) {
            Some(c) => (c.client, "Connector", pull_domain::scopes::normalize(c.scopes.as_deref().unwrap_or("")), c.created_at, c.last_seen_at, None),
            None => return Err(topcoat::router::error::not_found().into()),
        },
    };
    let connector = kind == "Connector";
    Ok(view! {
        <main id="main" class="narrow">
            <a class="back" href="/settings">icon(name: "back") "Settings"</a>
            <div class="page-head"><h1>(&name)</h1></div>
            <section class="card">
                <div class="section-head"><h2>icon(name: "key") (if connector { "Connector" } else { "Key" })</h2></div>
                <div class="rows">
                <div class="r"><span class="l">"Kind"</span><span>(kind)</span></div>
                <div class="r"><span class="l">"Made"</span><span>crate::dates::when(d: crate::dates::Dated::on(&tz, made))</span></div>
                <div class="r"><span class="l">"Last used"</span><span>(used.map(|t| seen(Some(t)).0.trim_start_matches("seen ").to_owned()).unwrap_or_else(|| "Never".into()))</span></div>
                <div class="r"><span class="l">"Expires"</span><span>match expires { None => { "Never" } Some(e) if e <= pull_service::now() => { "Expired " crate::dates::when(d: crate::dates::Dated::on(&tz, e).lower()) } Some(e) => { crate::dates::when(d: crate::dates::Dated::on(&tz, e)) } }</span></div>
                </div>
                <div class="button-row">
                    <form method="post" action=(format!("/settings/keys/{id}/revoke"))>
                        ask(q: format!("Revoke {name}?"), detail: "Whatever uses it stops working at once.", ok: "Revoke", kind: "danger")
                    <button class="pill small danger" type="submit">icon(name: "trash") "Revoke"</button>
                </form>
                </div>
            </section>
            <section class="card">
                <div class="section-head"><h2>"It may"</h2></div>
                <ul class="scope-list">
                    for (s, what, _) in pull_domain::scopes::SCOPES {
                        if pull_domain::scopes::has(&scopes, s) {
                            <li><span>(what)</span> <code class="dim">(s)</code></li>
                        }
                    }
                </ul>
                if scopes.is_empty() { <p class="secondary">"Nothing."</p> }
                <p class="help">(if connector { "To change what it may do, revoke it and connect it again: the sign-in asks." } else { "To change what it may do, make a new key and revoke this one." }) " It never sees the BLE token or the La Marzocco login."</p>
            </section>
        </main>
    })
}

#[route(POST "./revoke")]
pub async fn revoke(cx: &Cx) -> Result<SeeOther> {
    guard(cx).await?;
    let id = key_id(cx)?.clone();
    let p = pull(cx);
    if p.store().api_key(&id).await.is_ok() {
        p.store().revoke_api_key(&id).await?;
    } else {
        // A connector: its device, and every token with it.
        p.revoke_device(&id).await?;
    }
    Ok(back("/settings", "saved", "Revoked"))
}
