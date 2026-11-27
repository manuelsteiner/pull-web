//! Firmware: pull-web as the update host for the hub and the ShotStopper.
//! Upload what `tools/ota-release.sh` wrote (the `.bin` and its signed
//! `manifest.json`), see what each folder serves and whether devices
//! check, and release a test build to every hub.

use pull_service::{FirmwareOverview, Release};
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
    ui::{back, date_label, guard, icon, notices, pull, seen, user_error},
};

const HERE: &str = "/settings/firmware";

/// Folder, title, who fetches it.
const FOLDERS: [(&str, &str, &str); 3] = [
    ("hub", "Hub", "Every hub whose update host is this server."),
    ("hub/dev", "Hub test builds", "A test board whose update host ends in /hub/dev."),
    ("shotstopper", "ShotStopper", "The ShotStopper checks at power-on, if its compiled-in update host is this server."),
];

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
    // A test build newer than what every hub gets can be released.
    let promotable: Option<Release> = match (fw.serving("hub/dev"), fw.serving("hub")) {
        (Some((_, dev)), Some((_, rel))) if dev.build > rel.build => Some(dev.clone()),
        (Some((_, dev)), None) => Some(dev.clone()),
        _ => None,
    };
    let releases = fw.releases.clone();
    Ok(view! {
        <main id="main" class="narrow">
            <a class="back" href="/settings">icon(name: "back") "Settings"</a>
            <div class="page-head"><h1>"Firmware"</h1></div>
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            <p class="secondary lead">"This server is the update host for the hub and the ShotStopper. Releases are signed on your computer with tools/ota-release.sh; here they're checked against the device's release key and served. The signing key never comes here."</p>

            for (ch, title, who) in FOLDERS {
                <section class="card fw">
                    <div class="section-head">
                        <h2>icon(name: if ch == "shotstopper" { "scale" } else { "hub" }) (title)</h2>
                        <code class="path">"/" (ch) "/"</code>
                    </div>
                    if let Some((c, r)) = fw.serving(ch) {
                        <div class="fw-now">
                            <div class="ver"><span class="n">(&r.version)</span><span class="secondary">"build " (r.build)</span></div>
                            <div class="secondary">(size_label(r.size)) " · uploaded " (date_label(&tz, r.uploaded_at)) " · serving since " (date_label(&tz, c.set_at))</div>
                            <div class="secondary"><span class=(fetch_line(c).1)></span> (fetch_line(c).0)</div>
                            if let Some(n) = &r.notes { <p class="notes">(n)</p> }
                        </div>
                        <div class="fw-actions">
                            if let Some(d) = promotable.as_ref().filter(|d| ch == "hub/dev" && d.id == r.id) {
                                <form method="post" action="/settings/firmware/serve" data-confirm=(format!("Release {} to every hub? They install it the next time they sleep.", d.version))>
                                    <input type="hidden" name="channel" value="hub">
                                    <input type="hidden" name="release" value=(&d.id)>
                                    <button class="pill small main" type="submit">icon(name: "check") "Release to every hub"</button>
                                </form>
                            }
                            <form method="post" action="/settings/firmware/stop" data-confirm=(format!("Stop serving /{ch}/? Devices find no update there until you upload one."))>
                                <input type="hidden" name="channel" value=(ch)>
                                <button class="pill small" type="submit">"Stop serving"</button>
                            </form>
                        </div>
                        <details class="add">
                            <summary class="pill small">icon(name: "plus") "Upload a newer build"</summary>
                            upload_zone(channel: ch)
                        </details>
                    } else {
                        <p class="secondary">"Nothing yet. " (who)</p>
                        upload_zone(channel: ch)
                    }
                </section>
            }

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
                                if fw.served_by(&r.id).is_empty() {
                                    <form method="post" action="/settings/firmware/delete" data-confirm=(format!("Delete {} {}?", r.product, r.version))>
                                        <input type="hidden" name="release" value=(&r.id)>
                                        <button class="icon-btn" type="submit" aria-label="Delete">icon(name: "trash")</button>
                                    </form>
                                }
                            </li>
                        }
                    </ul>
                </section>
            }

            <section class="card">
                <div class="section-head"><h2>"Pointing the devices here"</h2></div>
                <dl class="setup-list">
                    <dt>"Hub: setup page, Update host"</dt><dd><code>(&host)</code></dd>
                    <dt>"Test board: the same, with its folder"</dt><dd><code>(&host) "/hub/dev"</code></dd>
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
async fn upload_zone(cx: &Cx, channel: &'static str) -> Result<impl View> {
    Ok(view! {
        <form method="post" enctype="multipart/form-data" action="/settings/firmware/upload" class="upload">
            <input type="hidden" name="channel" value=(channel)>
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
