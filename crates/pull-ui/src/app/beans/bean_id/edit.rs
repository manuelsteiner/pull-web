//! Edit a bag: details, cutout, photos, delete.

use topcoat::{
    Result,
    context::Cx,
    router::{content::Form, error::SeeOther, page, query_params, route},
    view::{View, view},
};

use super::{bean_id, edit_path, hub_preview, view_path};
use crate::{
    app::{Msg, beans::BeanForm},
    ui::{ask, back, file_url, guard, icon, notices, pull, tenths, user_error},
};

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let p = pull(cx);
    let id = bean_id(cx)?.clone();
    let b = match p.bean(&id).await {
        Ok(b) => b,
        Err(pull_service::Error::NotFound) => return Err(topcoat::router::error::not_found().into()),
        Err(e) => return Err(e.into()),
    };
    let images = p.images(&id).await?;
    let photos: Vec<pull_store::Image> = images.iter().filter(|i| i.role == "photo").cloned().collect();
    let cutout: Option<pull_store::Image> = images.iter().find(|i| i.role == "cutout").cloned();
    let roasters = p.roasters().await?;
    let windows = p.rest_windows().await?;
    let msg = query_params::<Msg>(cx)?.clone();
    let r = b.row.clone();
    let tag = if b.shots + b.brews == 0 { "New bag" } else { "" };
    // Shots and filter brews: a bag with either stays in the history.
    let shots = b.shots + b.brews;
    Ok(view! {
        <main id="main">
            <a class="back" href=(view_path(&id))>icon(name: "back") (&r.name)</a>
            <div class="page-head"><h1>"Edit bag"</h1></div>
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            <div class="editor">
                <div>
                    <form class="card form" method="post" action=(edit_path(&id))>
                        <div class="field">
                            <label for="name">"Name"</label>
                            <input id="name" name="name" required="" maxlength="80" value=(&r.name) data-preview="name">
                            <span class="help">"What's on the bag, without the roaster."</span>
                        </div>
                        <div class="field">
                            <label for="roaster">"Roaster"</label>
                            <input id="roaster" name="roaster" list="roasters" maxlength="80" value=(b.roaster_name.clone().unwrap_or_default())>
                            <datalist id="roasters">
                                for ro in &roasters { <option value=(&ro.name)></option> }
                            </datalist>
                        </div>
                        crate::app::beans::aromatics_field(value: r.aromatics.clone())
                        crate::app::beans::origin_fields(row: Some(r.clone()))
                        <div class="field-row">
                            <div class="field">
                                <label for="dose_g">"Dose"</label>
                                <div class="with-unit"><input id="dose_g" name="dose_g" inputmode="decimal" value=(r.dose_dg.map(tenths).unwrap_or_default())><span class="u">"g in"</span></div>
                            </div>
                            <div class="field">
                                <label for="target_g">"Target"</label>
                                <div class="with-unit"><input id="target_g" name="target_g" inputmode="numeric" required="" value=(r.target_g) data-preview="target"><span class="u">"g out"</span></div>
                            </div>
                        </div>
                        <div class="field-row">
                            <div class="field">
                                <label for="roast_date">"Roasted"</label>
                                crate::dates::date_input(id: "roast_date", name: "roast_date", value: r.roast_date.clone(), unset: "Unknown")
                            </div>
                            <div class="field">
                                <label for="bag_g">"Bag size"</label>
                                <div class="with-unit"><input id="bag_g" name="bag_g" inputmode="numeric" value=(r.bag_g.map(|v| v.to_string()).unwrap_or_default())><span class="u">"g"</span></div>
                            </div>
                        </div>
                        crate::app::beans::roast_field(current: r.roast_level.clone(), hint: if r.roast_level.is_none() { pull_domain::roast::suggest_level(&format!("{} {} {}", r.name, r.origin_line(), r.note)) } else { None }, own: r.rest_from.zip(r.rest_to), windows: windows.clone())
                        crate::app::beans::roast_type_field(current: r.roasting_type.clone(), decaf: r.decaffeinated)
                        crate::app::beans::freeze_field(frozen_on: r.frozen_on.clone(), thawed_on: r.thawed_on.clone())
                        <div class="field">
                            <label for="url">"Shop page"</label>
                            <input id="url" name="url" type="url" value=(r.url.clone().unwrap_or_default())>
                        </div>
                        crate::app::beans::price_field(price_ct: r.price_ct, cup_score_d: r.cup_score_d)
                        crate::ui::rating_input(rating: r.rating.unwrap_or(0))
                        <div class="field">
                            <label for="note">"Note"</label>
                            <textarea id="note" name="note" maxlength="2000">(&r.note)</textarea>
                        </div>
                        <div class="actions sticky-save">
                            <button class="pill main" type="submit">icon(name: "check") "Save"</button>
                            <a class="pill" href=(view_path(&id))>icon(name: "close") "Cancel"</a>
                            if shots == 0 {
                                <button class="pill danger push-end" type="submit" formaction=(format!("/beans/{id}/delete")) formnovalidate="">icon(name: "trash") "Delete"</button>
                            } else {
                                <button class="pill push-end" type="submit" name="archived" value="1" formaction=(format!("/beans/{id}/archive")) formnovalidate="" title="A bag with shots or brews stays in the history: finishing hides it from the list and the hub">icon(name: "archive") "Finish"</button>
                            }
                        </div>
                    </form>
                </div>
                <div>
                    <section class="card">
                        <div class="section-head"><h2>"Cutout"</h2></div>
                        <p class="secondary">"The bag on a transparent background, shown on the hub's ready screen."</p>
                        if let Some(c) = &cutout {
                            <div class="cutout-current">
                                <form method="post" enctype="multipart/form-data" action=(format!("/beans/{id}/cutout")) class="upload">
                                    <label class="img-pick" title="Replace the cutout: click, or drop a PNG or WebP with transparency">
                                        <input type="file" name="file" accept="image/png,image/webp" aria-label="Replace the cutout">
                                        <span class="box"><img src=(file_url(&c.id, &c.sha256, "hub")) alt=(format!("{} bag cutout", r.name))></span>
                                        <span class="pic-edit">icon(name: "edit")</span>
                                    </label>
                                    <noscript><button class="pill small" type="submit">icon(name: "upload") "Upload"</button></noscript>
                                </form>
                                <div class="secondary">
                                    <span class="up-note" role="status">(c.width) " × " (c.height) " px"</span>
                                    if c.transparent == 0 {
                                        <p class="dim">"No transparent background: it will show as a rectangle."</p>
                                    }
                                    <form method="post" action=(format!("/beans/{id}/image"))>
                                        ask(q: "Remove the cutout?", detail: "This can't be undone.", ok: "Remove", kind: "danger")
                                        <input type="hidden" name="image_id" value=(&c.id)>
                                        <input type="hidden" name="action" value="delete">
                                        <button class="pill small danger" type="submit">icon(name: "trash") "Remove"</button>
                                    </form>
                                </div>
                            </div>
                        } else {
                            <form method="post" enctype="multipart/form-data" action=(format!("/beans/{id}/cutout")) class="upload">
                                <label class="drop-zone">
                                    <input type="file" name="file" accept="image/png,image/webp">
                                    icon(name: "photo")
                                    <span>"Drop the cutout here or " <b>"choose a file"</b></span>
                                    <span class="help">"PNG or WebP with transparency."</span>
                                </label>
                                <noscript><button class="pill small" type="submit">icon(name: "upload") "Upload"</button></noscript>
                            </form>
                        }
                        hub_preview(name: r.name.clone(), origin: r.origin_line(), target_g: r.target_g, tag: tag, cutout: cutout.clone())
                    </section>
                    <section class="card">
                        <div class="section-head"><h2>"Photos"</h2></div>
                        if !photos.is_empty() {
                            <div class="photo-grid">
                                for (i, ph) in photos.iter().enumerate() {
                                    <figure class="ph">
                                        if i == 0 && photos.len() > 1 {
                                            <details class="pic-pick cover-pick">
                                                <summary aria-label="Cover photo: change" title="Change cover">
                                                    <span class="img">
                                                        <img src=(file_url(&ph.id, &ph.sha256, "thumb")) alt="">
                                                        <span class="badge">"Cover"</span>
                                                    </span>
                                                    <span class="pic-edit">icon(name: "edit")</span>
                                                </summary>
                                                <form class="pic-pop" method="post" action=(format!("/beans/{id}/image"))>
                                                    <input type="hidden" name="action" value="cover">
                                                    <div class="pic-grid" role="group" aria-label="Cover photo">
                                                        for (n, o) in photos.iter().enumerate() {
                                                            <button class="pic-tile" type="submit" name="image_id" value=(&o.id) aria-pressed=(if n == 0 { "true" } else { "false" }) aria-label=(if n == 0 { "Photo 1, the cover".to_owned() } else { format!("Make photo {} the cover", n + 1) })>
                                                                <img src=(file_url(&o.id, &o.sha256, "thumb")) alt="" loading="lazy">
                                                            </button>
                                                        }
                                                    </div>
                                                </form>
                                            </details>
                                        } else {
                                            <div class="img">
                                                <img src=(file_url(&ph.id, &ph.sha256, "thumb")) alt=(format!("Photo {} of {}", i + 1, photos.len())) loading="lazy">
                                                if i == 0 { <span class="badge">"Cover"</span> }
                                            </div>
                                        }
                                        <form class="ops" method="post" action=(format!("/beans/{id}/image"))>
                                            ask(q: if i == 0 { "Delete the cover photo?".to_owned() } else { format!("Delete photo {}?", i + 1) }, detail: if i == 0 && photos.len() > 1 { "The next photo becomes the cover. This can't be undone." } else { "This can't be undone." }, ok: "Delete", kind: "danger")
                                            <input type="hidden" name="image_id" value=(&ph.id)>
                                            <input type="hidden" name="action" value="delete">
                                            <button class="icon-btn small danger" type="submit" aria-label=(format!("Delete photo {}", i + 1)) title="Delete">icon(name: "trash")</button>
                                        </form>
                                    </figure>
                                }
                            </div>
                        }
                        if photos.len() < 10 {
                            <form method="post" enctype="multipart/form-data" action=(format!("/beans/{id}/photos")) class="upload">
                                <label class="drop-zone">
                                    <input type="file" name="file" accept="image/jpeg,image/png,image/webp" multiple="">
                                    icon(name: "photo")
                                    <span>"Drop photos here or " <b>"choose files"</b></span>
                                    <span class="help">"JPEG, PNG or WebP, up to 10 MB each. The first is the cover."</span>
                                </label>
                                <noscript><button class="pill small" type="submit">icon(name: "upload") "Upload"</button></noscript>
                            </form>
                        }
                    </section>
                </div>
            </div>
        </main>
    })
}

#[route(POST)]
pub async fn save(cx: &Cx, Form(f): Form<BeanForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let id = bean_id(cx)?.clone();
    let input = match f.input() {
        Ok(i) => i,
        Err(e) => return Ok(back(&edit_path(&id), "error", &e)),
    };
    match pull(cx).update_bean(&id, &input, None).await {
        Ok(_) => Ok(back(&view_path(&id), "saved", "Saved")),
        Err(e) => Ok(back(&edit_path(&id), "error", &user_error(e)?)),
    }
}
