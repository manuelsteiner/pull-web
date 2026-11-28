//! Firmware: pull-web as the update host for the hub and the ShotStopper.
//! Upload what `tools/ota-release.sh` wrote (the `.bin` and its signed
//! `manifest.json`), see what each folder serves and whether devices
//! check, add named hub channels (`/hub/<name>/`) for boards set to them,
//! and release a channel's build to stable.

use pull_service::FirmwareOverview;
use topcoat::{
    Result,
    context::Cx,
    router::{
        content::{Form, multipart::Multipart},
        error::SeeOther,
        page, query_params, route,
    },
    view::{View, view},
};

use crate::{
    app::Msg,
    app::settings::TokenQuery,
    ui::{back, date_label, guard, icon, notices, pull, seen, stash_token, take_token, token_card, user_error},
};

const HERE: &str = "/settings/firmware";

/// A folder on the page: channel, title, who fetches it.
struct Folder {
    channel: String,
    title: String,
    who: String,
}

/// Stable hub first, the named hub channels, then the ShotStopper.
fn folders(fw: &FirmwareOverview, host: &str) -> Vec<Folder> {
    let mut v = vec![Folder { channel: "hub".into(), title: "Hub · stable".into(), who: format!("Every hub whose update host is {host}.") }];
    for c in fw.named() {
        let name = c.channel.trim_start_matches("hub/");
        v.push(Folder { channel: c.channel.clone(), title: format!("Hub · {name}"), who: format!("Boards whose update host is {host}/hub/{name}.") });
    }
    v.push(Folder { channel: "shotstopper".into(), title: "ShotStopper".into(), who: "The ShotStopper checks at power-on, if its compiled-in update host is this server.".into() });
    v
}

fn size_label(bytes: i64) -> String {
    format!("{:.1} MB", bytes as f64 / 1_048_576.0)
}

/// "Checked 2 h ago · downloaded 1 d ago", or that no device has asked.
fn fetch_line(c: &pull_service::FirmwareChannel) -> (String, &'static str) {
    let ago = |t: i64| seen(Some(t)).0.trim_start_matches("seen ").to_owned();
    match c.manifest_fetched_at {
        None => ("No device has checked yet".into(), "dot amber"),
        Some(t) => {
            let mut s = format!("A device checked {}", ago(t));
            if let Some(d) = c.image_fetched_at {
                s.push_str(&format!(" · downloaded {}", ago(d)));
            }
            (s, if pull_service::now() - t < 86400 { "dot green" } else { "dot" })
        }
    }
}

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let p = pull(cx);
    let msg = query_params::<Msg>(cx)?.clone();
    let tz = p.local_tz().await;
    let fw: FirmwareOverview = p.firmware().await?;
    let host = p.base_url(topcoat::router::request::headers(cx).get("host").and_then(|v| v.to_str().ok()));
    let bare_host = host.split("://").nth(1).unwrap_or(&host).to_owned();
    let hubs = p.hubs().await?;
    // A channel's build newer than what every hub gets can be released.
    let stable_build = fw.serving("hub").map(|(_, r)| r.build).unwrap_or(0);
    let releases = fw.releases.clone();
    let keys = p.store().firmware_keys().await?;
    let new_key = query_params::<TokenQuery>(cx)?.clone().token.and_then(|k| take_token(&k));
    // For each release, the channels of its product it could be served from:
    // only where it is newer than what the channel serves.
    let serve_choices: std::collections::HashMap<String, Vec<String>> = releases
        .iter()
        .map(|r| {
            let mut chs: Vec<String> = if r.product == "hub" { std::iter::once("hub".to_owned()).chain(fw.named().iter().map(|c| c.channel.clone())).collect() } else { vec!["shotstopper".to_owned()] };
            chs.retain(|ch| !fw.served_by(&r.id).contains(&ch.as_str()) && fw.serving(ch).is_none_or(|(_, cur)| cur.build < r.build));
            (r.id.clone(), chs)
        })
        .collect();
    let list = folders(&fw, &host);
    Ok(view! {
        <main id="main" class="narrow">
            <a class="back" href="/settings">icon(name: "back") "Settings"</a>
            <div class="page-head"><h1>"Firmware"</h1></div>
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            if let Some((label, t)) = &new_key {
                token_card(label: label.clone(), token: t.clone(), hint: "Shown once. Keep it in your git-ignored files; it can upload and serve firmware, nothing else.")
            }
            <p class="secondary lead">"This server is the update host for the hub and the ShotStopper. Releases are signed on your computer with tools/ota-release.sh; here they're checked against the device's release key and served. The signing key never comes here."</p>

            for f in &list {
                <section class="card fw">
                    <div class="section-head">
                        <h2>icon(name: if f.channel == "shotstopper" { "scale" } else { "hub" }) (&f.title)</h2>
                        <code class="path">"/" (&f.channel) "/"</code>
                    </div>
                    if let Some((c, r)) = fw.serving(&f.channel) {
                        <div class="fw-now">
                            <div class="ver"><span class="n">(&r.version)</span><span class="secondary">"build " (r.build)</span></div>
                            <div class="secondary">(size_label(r.size)) " · uploaded " (date_label(&tz, r.uploaded_at)) if let Some(t) = c.set_at { " · serving since " (date_label(&tz, t)) }</div>
                            <div class="secondary"><span class=(fetch_line(c).1)></span> (fetch_line(c).0)</div>
                            if let Some(n) = &r.notes { <p class="notes">(n)</p> }
                        </div>
                        <div class="fw-actions">
                            if f.channel.starts_with("hub/") && r.build > stable_build {
                                <form method="post" action="/settings/firmware/serve" data-confirm=(format!("Release {} to every hub on stable? They install it the next time they sleep.", r.version))>
                                    <input type="hidden" name="channel" value="hub">
                                    <input type="hidden" name="release" value=(&r.id)>
                                    <button class="pill small main" type="submit">icon(name: "check") "Release to stable"</button>
                                </form>
                            }
                            <form method="post" action="/settings/firmware/stop" data-confirm=(format!("Stop serving /{}/? Devices find no update there until you upload one.", f.channel))>
                                <input type="hidden" name="channel" value=(&f.channel)>
                                <button class="pill small" type="submit">"Stop serving"</button>
                            </form>
                        </div>
                        <details class="add">
                            <summary class="pill small">icon(name: "plus") "Upload a newer build"</summary>
                            upload_zone(channel: f.channel.clone())
                        </details>
                    } else {
                        <p class="secondary">"Nothing yet. " (&f.who)</p>
                        upload_zone(channel: f.channel.clone())
                    }
                    if f.channel.starts_with("hub/") {
                        <form method="post" action="/settings/firmware/delete-channel" class="signout" data-confirm=(format!("Delete the channel {}? Boards pointed at /{}/ find no update until it exists again.", f.title, f.channel))>
                            <input type="hidden" name="channel" value=(&f.channel)>
                            <button class="pill small danger" type="submit">icon(name: "trash") "Delete channel"</button>
                        </form>
                    }
                </section>
            }

            <section class="card">
                <div class="section-head"><h2>icon(name: "plus") "New hub channel"</h2></div>
                <p class="secondary">"A folder of its own for some boards, such as dev or beta. Point a board at it with its update host set to " <code>(&host) "/hub/<name>"</code> "; hubs with just the host stay on stable."</p>
                <form class="form inline-form" method="post" action="/settings/firmware/add-channel">
                    <div class="field">
                        <label for="ch-name">"Name"</label>
                        <input id="ch-name" name="name" required="" maxlength="24" placeholder="beta" autocapitalize="off" autocomplete="off" spellcheck="false">
                        <span class="help">"Lowercase letters, digits and dashes."</span>
                    </div>
                    <div class="actions"><button class="pill main" type="submit">"Add channel"</button></div>
                </form>
            </section>

            if !hubs.is_empty() {
                <section class="card">
                    <div class="section-head"><h2>"Your hubs"</h2></div>
                    <ul class="list">
                        for h in &hubs {
                            <li>
                                <a href=(format!("/settings/hubs/{}", h.id))>
                                    <span class="what"><span>(&h.name)</span>
                                        <span class="secondary">"Runs " (h.version.clone().unwrap_or_else(|| "an unknown version".into())) " · " (seen(h.last_seen_at).0)</span>
                                    </span>
                                    icon(name: "next")
                                </a>
                            </li>
                        }
                    </ul>
                </section>
            }

            if !releases.is_empty() {
                <section class="card">
                    <div class="section-head"><h2>"Uploaded"</h2></div>
                    <ul class="list releases">
                        for r in &releases {
                            <li>
                                <div class="what">
                                    <span>(if r.product == "hub" { "Hub" } else { "ShotStopper" }) " " (&r.version)</span>
                                    <span class="secondary">
                                        "build " (r.build) " · " (size_label(r.size)) " · " (date_label(&tz, r.uploaded_at))
                                        for ch in fw.served_by(&r.id) { " · " <span class="served">"/" (ch) "/"</span> }
                                    </span>
                                </div>
                                <div class="release-actions">
                                    for ch in serve_choices.get(&r.id).cloned().unwrap_or_default() {
                                        <form method="post" action="/settings/firmware/serve" data-confirm=(format!("Serve {} from /{}/? Devices there install it at their next check.", r.version, ch))>
                                            <input type="hidden" name="channel" value=(&ch)>
                                            <input type="hidden" name="release" value=(&r.id)>
                                            <button class="pill small" type="submit">"Serve from /" (&ch) "/"</button>
                                        </form>
                                    }
                                    if fw.served_by(&r.id).is_empty() {
                                        <form method="post" action="/settings/firmware/delete" data-confirm=(format!("Delete {} {}?", r.product, r.version))>
                                            <input type="hidden" name="release" value=(&r.id)>
                                            <button class="icon-btn small" type="submit" aria-label="Delete">icon(name: "trash")</button>
                                        </form>
                                    }
                                </div>
                            </li>
                        }
                    </ul>
                    <p class="help">"A channel can only move to a higher build: a hub never installs a build lower than its own, so pointing a channel back at an older build would roll nothing back. To go back, publish the old code again as a new, higher build."</p>
                </section>
            }

            <section class="card">
                <div class="section-head"><h2>icon(name: "key") "Upload keys"</h2></div>
                <p class="secondary">"For uploading releases from a script, such as tools/ota-release.sh. A key can store and serve signed firmware and nothing else."</p>
                if !keys.is_empty() {
                    <ul class="list releases">
                        for k in &keys {
                            <li>
                                <div class="what"><span>(&k.name)</span>
                                    <span class="secondary">"Made " (date_label(&tz, k.created_at)) " · " (k.last_used_at.map(|t| format!("used {}", seen(Some(t)).0.trim_start_matches("seen "))).unwrap_or_else(|| "not used yet".into()))</span></div>
                                <form method="post" action="/settings/firmware/key-revoke" data-confirm=(format!("Revoke the key {}? Scripts using it stop working.", k.name))>
                                    <input type="hidden" name="release" value=(&k.id)>
                                    <button class="icon-btn small" type="submit" aria-label="Revoke">icon(name: "trash")</button>
                                </form>
                            </li>
                        }
                    </ul>
                }
                <details class="add">
                    <summary class="pill small">icon(name: "plus") "Make a key"</summary>
                    <form class="form" method="post" action="/settings/firmware/key-add">
                        <div class="field"><label for="key-name">"Name"</label><input id="key-name" name="name" required="" maxlength="60" placeholder="ota-release.sh on the laptop"></div>
                        <div class="actions"><button class="pill main" type="submit">"Make key"</button></div>
                    </form>
                </details>
                <dl class="setup-list">
                    <dt>"Upload, and serve from the dev channel (leave ?channel= out to only store it)"</dt>
                    <dd><code>"curl -H \"Authorization: Bearer $PULL_FIRMWARE_KEY\" -F manifest=@manifest.json -F image=@hub-0.1.34.bin \"" (&host) "/api/v1/firmware?channel=hub/dev\""</code></dd>
                    <dt>"Release a stored build to every hub"</dt>
                    <dd><code>"curl -H \"Authorization: Bearer $PULL_FIRMWARE_KEY\" -H 'Content-Type: application/json' -d '{\"channel\":\"hub\",\"build\":35}' " (&host) "/api/v1/firmware/serve"</code></dd>
                </dl>
            </section>

            <section class="card">
                <div class="section-head"><h2>"Pointing the devices here"</h2></div>
                <dl class="setup-list">
                    <dt>"Hub: setup page, Update host"</dt><dd><code>(&host)</code></dd>
                    for c in fw.named() {
                        <dt>"A board on " (c.channel.trim_start_matches("hub/")) ": the same, with its folder"</dt><dd><code>(&host) "/" (&c.channel)</code></dd>
                    }
                    <dt>"ShotStopper: secrets.h, then build and flash once"</dt><dd><code>"#define UPDATE_HOST \"" (&bare_host) "\""</code></dd>
                </dl>
                <p class="secondary">"Both try HTTPS first (the ShotStopper trusts only Let's Encrypt) and fall back to plain HTTP, so this works on the home network as it is. The signature, not the connection, makes an image trusted."</p>
            </section>
        </main>
    })
}

/// Takes both files at once: they sit next to each other in the release
/// script's output folder.
#[topcoat::view::component]
async fn upload_zone(cx: &Cx, channel: String) -> Result<impl View> {
    Ok(view! {
        <form method="post" enctype="multipart/form-data" action="/settings/firmware/upload" class="upload">
            <input type="hidden" name="channel" value=(&channel)>
            <label class="drop-zone">
                <input type="file" name="file" accept=".bin,.json,application/json,application/octet-stream" multiple="">
                icon(name: "plus")
                <span>"Drop manifest.json and the .bin here or " <b>"choose both"</b></span>
                <span class="help">(if channel == "shotstopper" { "From build-out/ota/shotstopper/." } else { "From firmware/target/ota/hub/." }) " Checked before anything is served."</span>
            </label>
        </form>
    })
}

#[route(POST "./upload")]
pub async fn upload(cx: &Cx, mut mp: Multipart) -> Result<SeeOther> {
    guard(cx).await?;
    let mut channel = String::new();
    let (mut manifest, mut image): (Option<Vec<u8>>, Option<Vec<u8>>) = (None, None);
    while let Some(field) = mp.next_field().await? {
        match field.name() {
            Some("channel") => channel = field.text().await?,
            Some("file") => {
                let name = field.file_name().unwrap_or("").to_ascii_lowercase();
                let data = field.bytes().await?.to_vec();
                if data.is_empty() {
                    continue;
                }
                if name.ends_with(".json") { manifest = Some(data) } else { image = Some(data) }
            }
            _ => {}
        }
    }
    let (Some(manifest), Some(image)) = (manifest, image) else {
        return Ok(back(HERE, "error", "Choose both files: manifest.json and the .bin it names."));
    };
    match pull(cx).upload_firmware(&channel, &manifest, image).await {
        Ok(r) => Ok(back(HERE, "saved", &format!("/{channel}/ now serves {} (build {})", r.version, r.build))),
        Err(e) => Ok(back(HERE, "error", &user_error(e)?)),
    }
}

#[derive(serde::Deserialize)]
pub struct ServeForm {
    channel: String,
    release: String,
}

#[route(POST "./serve")]
pub async fn serve(cx: &Cx, Form(f): Form<ServeForm>) -> Result<SeeOther> {
    guard(cx).await?;
    match pull(cx).serve_release(&f.channel, &f.release).await {
        Ok(r) => Ok(back(HERE, "saved", &format!("/{}/ now serves {} (build {})", f.channel, r.version, r.build))),
        Err(e) => Ok(back(HERE, "error", &user_error(e)?)),
    }
}

#[derive(serde::Deserialize)]
pub struct ChannelForm {
    channel: String,
}

#[route(POST "./stop")]
pub async fn stop(cx: &Cx, Form(f): Form<ChannelForm>) -> Result<SeeOther> {
    guard(cx).await?;
    pull(cx).stop_channel(&f.channel).await?;
    Ok(back(HERE, "saved", &format!("/{}/ serves nothing now", f.channel)))
}

#[derive(serde::Deserialize)]
pub struct NameForm {
    #[serde(default)]
    name: String,
}

#[route(POST "./add-channel")]
pub async fn add_channel(cx: &Cx, Form(f): Form<NameForm>) -> Result<SeeOther> {
    guard(cx).await?;
    match pull(cx).create_channel(&f.name).await {
        Ok(c) => Ok(back(HERE, "saved", &format!("Channel added: point a board at /{c}"))),
        Err(e) => Ok(back(HERE, "error", &user_error(e)?)),
    }
}

#[route(POST "./delete-channel")]
pub async fn delete_channel(cx: &Cx, Form(f): Form<ChannelForm>) -> Result<SeeOther> {
    guard(cx).await?;
    match pull(cx).delete_channel(&f.channel).await {
        Ok(()) => Ok(back(HERE, "saved", "Channel deleted")),
        Err(e) => Ok(back(HERE, "error", &user_error(e)?)),
    }
}

#[route(POST "./key-add")]
pub async fn key_add(cx: &Cx, Form(f): Form<NameForm>) -> Result<SeeOther> {
    guard(cx).await?;
    Ok(match pull(cx).store().create_firmware_key(&f.name).await {
        Ok((k, token)) => topcoat::router::error::see_other(format!("{HERE}?token={}", stash_token(&k.name, token))),
        Err(e) => back(HERE, "error", &user_error(pull_service::Error::from(e))?),
    })
}

#[route(POST "./key-revoke")]
pub async fn key_revoke(cx: &Cx, Form(f): Form<ReleaseForm>) -> Result<SeeOther> {
    guard(cx).await?;
    pull(cx).store().revoke_firmware_key(&f.release).await?;
    Ok(back(HERE, "saved", "Key revoked"))
}

#[derive(serde::Deserialize)]
pub struct ReleaseForm {
    release: String,
}

#[route(POST "./delete")]
pub async fn delete(cx: &Cx, Form(f): Form<ReleaseForm>) -> Result<SeeOther> {
    guard(cx).await?;
    match pull(cx).delete_release(&f.release).await {
        Ok(()) => Ok(back(HERE, "saved", "Deleted")),
        Err(e) => Ok(back(HERE, "error", &user_error(e)?)),
    }
}
