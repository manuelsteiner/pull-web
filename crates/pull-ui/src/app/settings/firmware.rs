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
    ui::{ask, back, guard, icon, notices, pull, seen, user_error},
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
            (s, if pull_service::now() - t < 86400 { "dot green" } else { "dot grey" })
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
        <main id="main" class="cols-page">
            <a class="back" href="/settings">icon(name: "back") "Settings"</a>
            <div class="page-head"><h1>"Firmware"</h1></div>
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            <p class="secondary lead">"This server is the update host for the hub and the ShotStopper. Releases are signed on your computer with tools/ota-release.sh; here they're checked against the device's release key and served. The signing key never comes here."</p>

            <div class="page-cols"><div class="col-a">
            for f in &list {
                <section class="card fw">
                    <div class="section-head">
                        <h2>icon(name: if f.channel == "shotstopper" { "scale" } else { "hub" }) (&f.title)</h2>
                        <code class="path">"/" (&f.channel) "/"</code>
                    </div>
                    if let Some((c, r)) = fw.serving(&f.channel) {
                        <div class="fw-now">
                            <div class="ver"><span class="n">(&r.version)</span></div>
                            <div class="secondary">(size_label(r.size)) " · uploaded " crate::dates::when(d: crate::dates::Dated::on(&tz, r.uploaded_at).lower()) if let Some(t) = c.set_at { " · serving since " crate::dates::when(d: crate::dates::Dated::on(&tz, t).lower()) }</div>
                            <div class="secondary"><span class=(fetch_line(c).1)></span> (fetch_line(c).0)</div>
                            if let Some(n) = &r.notes { <p class="notes">(n)</p> }
                        </div>
                        if f.channel.starts_with("hub/") && r.build > stable_build {
                            <div class="fw-actions">
                                <form method="post" action="/settings/firmware/serve">
                                    ask(q: format!("Release {} to stable?", r.version), detail: "Every hub on stable installs it the next time it sleeps.", ok: "Release", kind: "main")
                                    <input type="hidden" name="channel" value="hub">
                                    <input type="hidden" name="release" value=(&r.id)>
                                    <button class="pill small main" type="submit">icon(name: "check") "Release to stable"</button>
                                </form>
                            </div>
                        }
                        // The usual order: the main action first, the one that
                        // takes something away last. Stopping keeps the release
                        // (Stored versions serves it again), so it stays neutral.
                        <div class="button-row">
                            <details class="add" data-sheet=(format!("Upload to /{}/", f.channel))>
                                <summary class="pill small">icon(name: "upload") "Upload newer"</summary>
                                upload_zone(channel: f.channel.clone())
                            </details>
                            <form method="post" action="/settings/firmware/stop">
                                ask(q: format!("Stop serving /{}/?", f.channel), detail: "Devices there find no update until you upload one.", ok: "Stop serving", kind: "main")
                                <input type="hidden" name="channel" value=(&f.channel)>
                                <button class="pill small" type="submit">icon(name: "stop") "Stop serving"</button>
                            </form>
                        </div>
                    } else {
                        <p class="secondary">"Nothing yet. " (&f.who)</p>
                        upload_zone(channel: f.channel.clone())
                    }
                    // What deletes: its own row, last.
                    <div class="button-row">
                    if let (Some((_, cur)), true) = (fw.serving(&f.channel), fw.older_than_served(&f.channel).len() >= 2) {
                        <form method="post" action="/settings/firmware/clear-older">
                            ask(
                                q: format!("Delete {} older versions?", fw.older_than_served(&f.channel).len()),
                                detail: format!("Deletes {}. {} stays served; versions another channel serves stay too. This can't be undone here.",
                                    fw.older_than_served(&f.channel).iter().map(|r| r.version.clone()).collect::<Vec<_>>().join(", "), cur.version),
                                ok: "Delete older versions", kind: "danger")
                            <input type="hidden" name="channel" value=(&f.channel)>
                            <button class="pill small danger" type="submit">icon(name: "trash") "Clear older versions"</button>
                        </form>
                    }
                    if f.channel.starts_with("hub/") {
                        <form method="post" action="/settings/firmware/delete-channel">
                            ask(q: format!("Delete the channel {}?", f.title), detail: format!("Boards pointed at /{}/ find no update until it exists again.", f.channel), ok: "Delete channel", kind: "danger")
                            <input type="hidden" name="channel" value=(&f.channel)>
                            <button class="pill small danger" type="submit">icon(name: "trash") "Delete channel"</button>
                        </form>
                    }
                    </div>
                </section>
            }

            <details class="add new-item" data-sheet="New hub channel">
                <summary class="pill">icon(name: "plus") "New hub channel"</summary>
                <p class="secondary">"A folder of its own for some boards, such as dev or beta. Point a board at it with its update host set to " <code>(&host) "/hub/<name>"</code> "; hubs with just the host stay on stable."</p>
                <form class="form inline-form" method="post" action="/settings/firmware/add-channel">
                    <div class="field">
                        <label for="ch-name">"Name"</label>
                        <input id="ch-name" name="name" required="" maxlength="24" placeholder="beta" autocapitalize="off" autocomplete="off" spellcheck="false">
                        <span class="help">"Lowercase letters, digits and dashes."</span>
                    </div>
                    <div class="actions"><button class="pill main" type="submit">icon(name: "plus") "Add channel"</button></div>
                </form>
            </details>
            </div><div class="col-b">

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
                    <div class="section-head"><h2>"Stored versions"</h2></div>
                    for (product, title) in [("hub", "Hub"), ("shotstopper", "ShotStopper")] {
                    if releases.iter().any(|r| r.product == product) {
                    <span class="label">(title)</span>
                    <ul class="list releases">
                        for r in releases.iter().filter(|r| r.product == product) {
                            <li>
                                <div class="what">
                                    <span>(&r.version)</span>
                                    <span class="secondary">
                                        (size_label(r.size)) " · uploaded " crate::dates::when(d: crate::dates::Dated::on(&tz, r.uploaded_at).lower())
                                        for ch in fw.served_by(&r.id) { " · " <span class="served">"/" (ch) "/"</span> }
                                    </span>
                                </div>
                                <div class="release-actions">
                                    for ch in serve_choices.get(&r.id).cloned().unwrap_or_default() {
                                        <form method="post" action="/settings/firmware/serve">
                                            ask(q: format!("Serve {} from /{}/?", r.version, ch), detail: "Devices there install it at their next check.", ok: "Serve", kind: "main")
                                            <input type="hidden" name="channel" value=(&ch)>
                                            <input type="hidden" name="release" value=(&r.id)>
                                            <button class="pill small" type="submit">icon(name: "check") "Serve from /" (&ch) "/"</button>
                                        </form>
                                    }
                                    if fw.served_by(&r.id).is_empty() {
                                        <form method="post" action="/settings/firmware/delete">
                                            ask(q: format!("Delete {} {}?", r.product, r.version), detail: "The file is removed from the server for good.", ok: "Delete", kind: "danger")
                                            <input type="hidden" name="release" value=(&r.id)>
                                            <button class="icon-btn small danger" type="submit" aria-label="Delete">icon(name: "trash")</button>
                                        </form>
                                    }
                                </div>
                            </li>
                        }
                    </ul>
                    }
                    }
                    <p class="help">"A channel can only move to a newer version: a hub never installs an older version than it runs, so pointing a channel back would roll nothing back. To go back, publish the old code again as a new version."</p>
                </section>
            }

            <section class="card">
                <div class="section-head"><h2>icon(name: "key") "Setup"</h2></div>
                <details class="fold" open=(fw.channels.is_empty())>
                    <summary>icon(name: "down") "Pointing the devices here"</summary>
                    <dl class="setup-list">
                    <dt>"Hub: setup page, Update host"</dt><dd><code>(&host)</code></dd>
                    for c in fw.named() {
                        <dt>"A board on " (c.channel.trim_start_matches("hub/")) ": the same, with its folder"</dt><dd><code>(&host) "/" (&c.channel)</code></dd>
                    }
                    <dt>"ShotStopper: secrets.h, then build and flash once"</dt><dd><code>"#define UPDATE_HOST \"" (&bare_host) "\""</code></dd>
                </dl>
                <p class="secondary">"Both try HTTPS first (the ShotStopper trusts only Let's Encrypt) and fall back to plain HTTP, so this works on the home network as it is. The signature, not the connection, makes an image trusted."</p>
                </details>
                <details class="fold">
                    <summary>icon(name: "down") "From a script"</summary>
                    <p class="secondary">"Scripts such as tools/ota-release.sh use an API key with firmware:upload (and firmware:serve to release a version). Make one under " <a href="/settings">"Settings → API keys"</a> "."</p>
                <dl class="setup-list">
                    <dt>"Upload, and serve from the dev channel (leave ?channel= out to only store it)"</dt>
                    <dd><code>"curl -H \"Authorization: Bearer $PULL_FIRMWARE_KEY\" -F manifest=@manifest.json -F image=@hub-0.1.34.bin \"" (&host) "/api/v1/firmware?channel=hub/dev\""</code></dd>
                    <dt>"Release a stored version to every hub (the API names it by its build number: 0.1.36 is 1036)"</dt>
                    <dd><code>"curl -H \"Authorization: Bearer $PULL_FIRMWARE_KEY\" -H 'Content-Type: application/json' -d '{\"channel\":\"hub\",\"build\":1036}' " (&host) "/api/v1/firmware/serve"</code></dd>
                </dl>
                </details>
            </section>
            </div></div>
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
        Ok(r) => Ok(back(HERE, "saved", &format!("/{channel}/ now serves {}", r.version))),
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
        Ok(r) => Ok(back(HERE, "saved", &format!("/{}/ now serves {}", f.channel, r.version))),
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

#[route(POST "./clear-older")]
pub async fn clear_older(cx: &Cx, Form(f): Form<ChannelForm>) -> Result<SeeOther> {
    guard(cx).await?;
    match pull(cx).clear_older(&f.channel).await {
        Ok((gone, kept)) => Ok(back(HERE, "saved", &format!("Deleted {} older version{}; {} stays", gone.len(), if gone.len() == 1 { "" } else { "s" }, kept.version))),
        Err(e) => Ok(back(HERE, "error", &user_error(e)?)),
    }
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
