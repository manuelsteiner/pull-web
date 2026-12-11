//! Account: who you are and how you sign in (password, passkeys, single
//! sign-on), where you're signed in, and signing out. The app's own
//! settings (hubs, phones, notifications) live in Settings.

use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{content::Form, error::SeeOther, page, query_params, route},
    view::{View, view},
};

use crate::{
    app::Msg,
    ui::{ask, back, browser_label, guard, icon, method_label, notices, password_input, pull, session_hash, user_error},
};

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let p = pull(cx);
    let msg = query_params::<Msg>(cx)?.clone();
    let user = p.owner_name().await?;
    let initial = user.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "?".into());
    let tz = p.local_tz().await;
    let base = crate::ui::base_url(cx);
    let passkeys_possible = p.passkeys_possible(&base);
    let passkeys = p.passkeys().await?;
    let oidc = p.oidc_config().await?;
    let identities = p.oidc_identities().await?;
    let callback_url = format!("{base}/oidc/callback");
    let here = session_hash(cx).await?.unwrap_or_default();
    let sessions = p.sessions().await?;
    let this = sessions.iter().find(|s| s.token_hash == here).cloned();
    let others = sessions.iter().filter(|s| s.token_hash != here).count();
    Ok(view! {
        <main id="main" class="cols-page">
            <div class="page-head"><h1>"Account"</h1></div>
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            <div class="page-cols"><div class="col-a">

            <section class="card profile">
                <span class="avatar big" aria-hidden="true">(&initial)</span>
                <div class="who">
                    <span class="name">(&user)</span>
                    <span class="secondary">
                        if let Some(s) = &this { "Signed in with " (method_label(&s.method).to_lowercase()) " · " crate::dates::when(d: crate::dates::Dated::on(&tz, s.created_at)) } else { "Owner" }
                    </span>
                </div>
            </section>

            <h2 class="group">"Sign-in"</h2>
            <section class="card">
                <div class="section-head"><h2>icon(name: "lock") "Password"</h2></div>
                <details class="add">
                    <summary class="pill small">icon(name: "lock") "Change password"</summary>
                    <form class="form" method="post" action="/account/password">
                        <input type="text" name="username" autocomplete="username" value=(&user) hidden="">
                        <div class="field">
                            <label for="current">"Current password"</label>
                            password_input(id: "current", name: "current", autocomplete: "current-password", min: None)
                        </div>
                        <div class="field">
                            <label for="new_password">"New password"</label>
                            password_input(id: "new_password", name: "new_password", autocomplete: "new-password", min: Some(8))
                            <span class="help">"At least 8 characters. Other browsers are signed out."</span>
                        </div>
                        <div class="actions"><button class="pill main" type="submit">icon(name: "lock") "Change password"</button></div>
                    </form>
                </details>
            </section>

            <section class="card">
                <div class="section-head"><h2>icon(name: "key") "Passkeys"</h2></div>
                if passkeys.is_empty() {
                    <p class="secondary">"Sign in with Face ID, Touch ID or a security key instead of typing the password."</p>
                }
                <ul class="list">
                    for k in &passkeys {
                        <li class="row">
                            <span class="what"><span>(&k.name)</span>
                                <span class="secondary">"Added " crate::dates::when(d: crate::dates::Dated::on(&tz, k.created_at).lower())
                                    if let Some(u) = k.last_used_at { " · used " crate::dates::when(d: crate::dates::Dated::on(&tz, u).lower()) }
                                </span>
                            </span>
                            <form method="post" action="/passkeys/delete">
                                ask(q: format!("Remove the passkey {}?", k.name), detail: "You can't sign in with it any more. Keep another way in: your password or another passkey.", ok: "Remove passkey", kind: "danger")
                                <input type="hidden" name="id" value=(&k.id)>
                                <button class="icon-btn danger" type="submit" aria-label=(format!("Remove {}", k.name))>icon(name: "trash")</button>
                            </form>
                        </li>
                    }
                </ul>
                if passkeys_possible {
                    <details class="add">
                        <summary class="pill small">icon(name: "plus") "Add a passkey"</summary>
                        <form class="form" data-passkey-add="">
                            <div class="field">
                                <label for="passkey-name">"Name"</label>
                                <input id="passkey-name" name="name" required="" maxlength="60" placeholder="iPhone">
                            </div>
                            <p class="notice amber" role="alert" hidden=""></p>
                            <div class="actions"><button class="pill main" type="submit">icon(name: "key") "Create passkey"</button></div>
                        </form>
                    </details>
                } else {
                    <p class="help">"Passkeys work on the server's HTTPS address (or localhost), not on a LAN IP."</p>
                }
            </section>

            <section class="card">
                <div class="section-head"><h2>icon(name: "link") "Single sign-on"</h2></div>
                if let Some(o) = &oidc {
                    <div class="rows">
                        <div class="r"><span class="l">"Provider"</span><span>(&o.label)</span></div>
                        <div class="r"><span class="l">"Issuer"</span><span class="wrap">(&o.issuer)</span></div>
                    </div>
                    <ul class="list">
                        for i in &identities {
                            <li class="row">
                                <span class="what"><span>(&i.name)</span>
                                    <span class="secondary">"Linked " crate::dates::when(d: crate::dates::Dated::on(&tz, i.created_at).lower())
                                        if let Some(u) = i.last_used_at { " · used " crate::dates::when(d: crate::dates::Dated::on(&tz, u).lower()) }
                                    </span>
                                </span>
                                <form method="post" action="/oidc/unlink">
                                    ask(q: format!("Unlink {}?", i.name), detail: "Signing in with this account stops working until you link it again.", ok: "Unlink", kind: "danger")
                                    <input type="hidden" name="issuer" value=(&i.issuer)>
                                    <input type="hidden" name="subject" value=(&i.subject)>
                                    <button class="icon-btn danger" type="submit" aria-label=(format!("Unlink {}", i.name))>icon(name: "trash")</button>
                                </form>
                            </li>
                        }
                    </ul>
                    <div class="actions">
                        <a class="pill small" href="/oidc/start?link=1">icon(name: "link") "Link a " (&o.label) " account"</a>
                        <form method="post" action="/oidc/remove">
                            ask(q: "Remove single sign-on?", detail: "Every linked account is unlinked, and its sign-in button goes away.", ok: "Remove single sign-on", kind: "danger")
                            <button class="pill small danger" type="submit">icon(name: "trash") "Remove"</button>
                        </form>
                    </div>
                } else {
                    <p class="secondary">"Sign in through Pocket ID or another OpenID Connect provider."</p>
                }
                <details class="add">
                    <summary class="pill small">icon(name: if oidc.is_some() { "edit" } else { "plus" }) (if oidc.is_some() { "Change provider" } else { "Set up a provider" })</summary>
                    <form class="form" method="post" action="/oidc/save">
                        <p class="help">"At the provider, add a client with this callback URL:"</p>
                        <div class="token" id="oidc-callback">(&callback_url)</div>
                        <div class="field">
                            <label for="oidc-label">"Name"</label>
                            <input id="oidc-label" name="label" maxlength="40" value=(oidc.as_ref().map(|o| o.label.clone()).unwrap_or_else(|| "Pocket ID".into()))>
                        </div>
                        <div class="field">
                            <label for="oidc-issuer">"Issuer URL"</label>
                            <input id="oidc-issuer" name="issuer" type="url" required="" placeholder="https://id.example.org" value=(oidc.as_ref().map(|o| o.issuer.clone()).unwrap_or_default())>
                        </div>
                        <div class="field">
                            <label for="oidc-client">"Client ID"</label>
                            <input id="oidc-client" name="client_id" required="" autocomplete="off" value=(oidc.as_ref().map(|o| o.client_id.clone()).unwrap_or_default())>
                        </div>
                        <div class="field">
                            <label for="client_secret">"Client secret"</label>
                            password_input(id: "client_secret", name: "client_secret", autocomplete: "off", min: None)
                            <span class="help">(if oidc.as_ref().is_some_and(|o| o.client_secret.is_some()) { "Leave empty to keep the saved secret." } else { "Empty for a public client (PKCE)." })</span>
                        </div>
                        <div class="actions"><button class="pill main" type="submit">icon(name: "check") "Save"</button></div>
                    </form>
                </details>
            </section>

            </div><div class="col-b">
            <h2 class="group">"Where you're signed in"</h2>
            <section class="card">
                <ul class="list">
                    for s in &sessions {
                        <li class="row">
                            icon(name: if s.user_agent.contains("Mobile") { "phone" } else { "monitor" })
                            <span class="what"><span>(browser_label(&s.user_agent))
                                    if s.token_hash == here { <span class="chip">"This browser"</span> }
                                </span>
                                <span class="secondary">(method_label(&s.method)) " · since " crate::dates::when(d: crate::dates::Dated::on(&tz, s.created_at).lower())</span>
                            </span>
                        </li>
                    }
                </ul>
                if others > 0 {
                    <form method="post" action="/account/sign-out-others" class="signout">
                        ask(q: "Sign out every other browser?", detail: "They have to sign in again. This browser stays signed in.", ok: "Sign out the others", kind: "danger")
                        <button class="pill small danger" type="submit">icon(name: "signout") "Sign out the other " (others) (if others == 1 { " browser" } else { " browsers" })</button>
                    </form>
                }
                <p class="help card-foot">"Phones and assistants have their own tokens, in Settings."</p>
            </section>

            <form method="post" action="/logout" class="signout-big">
                <button class="pill wide" type="submit">icon(name: "signout") "Sign out"</button>
            </form>
            </div></div>
        </main>
    })
}

#[derive(Deserialize)]
pub struct PasswordForm {
    current: String,
    new_password: String,
}

#[route(POST "./password")]
pub async fn change_password(cx: &Cx, Form(f): Form<PasswordForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let keep = session_hash(cx).await?.unwrap_or_default();
    match pull(cx).change_password(&f.current, &f.new_password, &keep).await {
        Ok(()) => Ok(back("/account", "saved", "Password changed")),
        Err(pull_service::Error::Unauthorized) => Ok(back("/account", "error", "The current password is wrong.")),
        Err(e) => Ok(back("/account", "error", &user_error(e)?)),
    }
}

#[route(POST "./sign-out-others")]
pub async fn sign_out_others(cx: &Cx) -> Result<SeeOther> {
    guard(cx).await?;
    let keep = session_hash(cx).await?.unwrap_or_default();
    pull(cx).end_other_sessions(&keep).await?;
    Ok(back("/account", "saved", "Other browsers signed out"))
}
