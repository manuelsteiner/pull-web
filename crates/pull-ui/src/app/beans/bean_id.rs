//! One bag: edit, photos, cutout with the hub preview, rebuy, archive, delete.

use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{
        content::{Form, multipart::Multipart},
        error::{SeeOther, see_other},
        href, module_param, page, query_params, route,
    },
    view::{View, view},
};

use super::BeanForm;
use crate::{
    app::Msg,
    ui::{back, bag_meta, file_url, guard, notices, pull, tenths, user_error},
};

module_param!(pub bean_id: String else bad_request);

fn here(cx: &Cx) -> Result<String> {
    Ok(href!(page, bean_id: bean_id(cx)?.clone()).resolve(cx))
}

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
    let tz = p.local_tz().await;
    let images = p.images(&id).await?;
    let photos: Vec<pull_store::Image> = images.iter().filter(|i| i.role == "photo").cloned().collect();
    let cutout: Option<pull_store::Image> = images.iter().find(|i| i.role == "cutout").cloned();
    let roasters = p.roasters().await?;
    let msg = query_params::<Msg>(cx)?.clone();
    let r = b.row.clone();
    let meta = bag_meta(&tz, &b);
    let tag = if b.shots == 0 { "New bag" } else { "" };
    Ok(view! {
        <main id="main">
            <a class="back" href="/">"‹ Beans"</a>
            <div class="page-head">
                <h1>(&r.name)</h1>
                if r.archived_at.is_some() { <span class="tag">"Archived"</span> }
                <span class="grow"></span>
                <a class="pill small" href=(format!("/shots?bean={}", r.id))>"Shots (" (b.shots) ")"</a>
                <form class="inline" method="post" action=(href!(rebuy, bean_id: id.clone()))>
                    <button class="pill small" type="submit" title="A new bag of the same coffee, roasted today">"New bag"</button>
                </form>
                if r.archived_at.is_none() {
                    <form class="inline" method="post" action=(href!(archive, bean_id: id.clone()))>
                        <input type="hidden" name="archived" value="1">
                        <button class="pill small" type="submit" title="Take it off the hub">"Finish bag"</button>
                    </form>
                } else {
                    <form class="inline" method="post" action=(href!(archive, bean_id: id.clone()))>
                        <input type="hidden" name="archived" value="0">
                        <button class="pill small" type="submit">"Back on the hub"</button>
                    </form>
                }
            </div>
            if !meta.is_empty() { <p class="secondary" style="margin:-16px 0 20px">(&meta)</p> }
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            <div class="editor">
                <div>
                    <form class="card form" method="post" action=(href!(save, bean_id: id.clone()))>
                        <h2>"Bag"</h2>
                        <div class="field">
                            <label for="name">"Name"</label>
                            <input id="name" name="name" required="" maxlength="80" value=(&r.name) data-preview="name">
                        </div>
                        <div class="field">
                            <label for="origin">"Origin line"</label>
                            <input id="origin" name="origin" maxlength="120" value=(&r.origin) data-preview="origin">
                            <span class="help">"The hub's second line. About 26 characters fit."</span>
                        </div>
                        <div class="field">
                            <label for="roaster">"Roaster"</label>
                            <input id="roaster" name="roaster" list="roasters" maxlength="80" value=(b.roaster_name.clone().unwrap_or_default())>
                            <datalist id="roasters">
                                for ro in &roasters { <option value=(&ro.name)></option> }
                            </datalist>
                        </div>
                        <div class="field-row">
                            <div class="field">
                                <label for="target_g">"Target"</label>
                                <div class="with-unit"><input id="target_g" name="target_g" inputmode="numeric" required="" value=(r.target_g) data-preview="target"><span class="u">"g out"</span></div>
                            </div>
                            <div class="field">
                                <label for="dose_g">"Dose"</label>
                                <div class="with-unit"><input id="dose_g" name="dose_g" inputmode="decimal" value=(r.dose_dg.map(tenths).unwrap_or_default())><span class="u">"g in"</span></div>
                            </div>
                        </div>
                        <div class="field-row">
                            <div class="field">
                                <label for="roast_date">"Roasted"</label>
                                <input id="roast_date" name="roast_date" type="date" value=(r.roast_date.clone().unwrap_or_default())>
                            </div>
                            <div class="field">
                                <label for="bag_g">"Bag size"</label>
                                <div class="with-unit"><input id="bag_g" name="bag_g" inputmode="numeric" value=(r.bag_g.map(|v| v.to_string()).unwrap_or_default())><span class="u">"g"</span></div>
                            </div>
                        </div>
                        <div class="field">
                            <label for="url">"Shop page"</label>
                            <input id="url" name="url" type="url" value=(r.url.clone().unwrap_or_default())>
                        </div>
                        <div class="field">
                            <label for="note">"Note"</label>
                            <textarea id="note" name="note" maxlength="2000">(&r.note)</textarea>
                        </div>
                        <div class="actions"><button class="pill main" type="submit">"Save"</button></div>
                    </form>
                </div>
                <div>
                    <div class="card">
                        <h2>"On the hub"</h2>
                        <div class="hub-previews" id="hub-previews">
                            for theme in ["dark", "light"] {
                                <div class="hub-preview">
                                    <div class=(if theme == "light" { "hub-screen light" } else { "hub-screen" })>
                                        <div class="col">
                                            <div class="htag">(tag)</div>
                                            <div class="hname" data-preview-out="name">(&r.name)</div>
                                            <div class="horigin" data-preview-out="origin">(&r.origin)</div>
                                            <div class=(if cutout.is_some() { "slot has-bag" } else { "slot" })>
                                                if let Some(c) = &cutout {
                                                    <img src=(file_url(&c.id, &c.sha256, "hub")) alt="" width=(c.width.min(132) / 2)>
                                                }
                                                <span class="grams"><span class="n" data-preview-out="target">(r.target_g)</span><span class="unit">"g"</span></span>
                                            </div>
                                        </div>
                                        <div class="hhint">"Move paddle or hold to start"</div>
                                    </div>
                                    <span class="tag">(if theme == "light" { "Light" } else { "Dark" })</span>
                                </div>
                            }
                        </div>
                        if cutout.is_some() {
                            <div class="actions" style="margin-top:14px"><button class="pill small" type="button" id="play">"Play"</button>
                            <span class="help dim">"The bag, then the target: what the hub shows when this bean comes up."</span></div>
                        }
                    </div>
                    <div class="card">
                        <h2>"Cutout"</h2>
                        if let Some(c) = &cutout {
                            <div class="cutout-current">
                                <div class="box"><img src=(file_url(&c.id, &c.sha256, "hub")) alt=(format!("{} bag cutout", r.name))></div>
                                <div class="secondary">
                                    (c.width) " × " (c.height) " px"
                                    if c.transparent == 0 {
                                        <p class="dim">"No transparent background: the hub will show a rectangle."</p>
                                    }
                                    <form method="post" action=(href!(image, bean_id: id.clone()))>
                                        <input type="hidden" name="image_id" value=(&c.id)>
                                        <input type="hidden" name="action" value="delete">
                                        <button class="pill small" type="submit" style="margin-top:10px">"Remove"</button>
                                    </form>
                                </div>
                            </div>
                        }
                        <form method="post" enctype="multipart/form-data" action=(href!(cutout_upload, bean_id: id.clone())) class="upload">
                            <label class="drop-zone">
                                <input type="file" name="file" accept="image/png,image/webp">
                                <span>"Drop the bag cutout here or " <b>"choose a file"</b></span>
                                <span class="help">"PNG or WebP with a transparent background."</span>
                            </label>
                            <noscript><button class="pill small" type="submit">"Upload"</button></noscript>
                        </form>
                    </div>
                    <div class="card">
                        <h2>"Photos"</h2>
                        if !photos.is_empty() {
                            <div class="tiles">
                                for (i, ph) in photos.iter().enumerate() {
                                    <div class="tile">
                                        <a href=(file_url(&ph.id, &ph.sha256, "large")) target="_blank" rel="noopener">
                                            <img src=(file_url(&ph.id, &ph.sha256, "thumb")) alt=(format!("{}, photo {} of {}", r.name, i + 1, photos.len())) loading="lazy">
                                        </a>
                                        if i == 0 { <span class="tag">"Cover"</span> }
                                        <form class="ops" method="post" action=(href!(image, bean_id: id.clone()))>
                                            <input type="hidden" name="image_id" value=(&ph.id)>
                                            if i > 0 { <button type="submit" name="action" value="cover">"Cover"</button> }
                                            <button type="submit" name="action" value="delete" aria-label="Delete photo">"✕"</button>
                                        </form>
                                    </div>
                                }
                            </div>
                        }
                        if photos.len() < 10 {
                            <form method="post" enctype="multipart/form-data" action=(href!(photos_upload, bean_id: id.clone())) class="upload">
                                <label class="drop-zone">
                                    <input type="file" name="file" accept="image/jpeg,image/png,image/webp" multiple="">
                                    <span>"Drop photos here or " <b>"choose files"</b></span>
                                    <span class="help">"JPEG, PNG or WebP, up to 10 MB each. The first is the cover."</span>
                                </label>
                                <noscript><button class="pill small" type="submit">"Upload"</button></noscript>
                            </form>
                        }
                    </div>
                    if b.shots == 0 {
                        <div class="card">
                            <h2>"Delete"</h2>
                            <p class="secondary">"A bag without shots can be deleted. Bags with shots are finished instead, so no history disappears."</p>
                            <form method="post" action=(href!(delete, bean_id: id.clone())) data-confirm=(format!("Delete {}?", r.name))>
                                <button class="pill small" type="submit">"Delete bag"</button>
                            </form>
                        </div>
                    }
                </div>
            </div>
        </main>
    })
}

#[route(POST "./save")]
pub async fn save(cx: &Cx, Form(f): Form<BeanForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let here = here(cx)?;
    let input = match f.input() {
        Ok(i) => i,
        Err(e) => return Ok(back(&here, "error", &e)),
    };
    match pull(cx).update_bean(bean_id(cx)?, &input, None).await {
        Ok(_) => Ok(back(&here, "saved", "Saved")),
        Err(e) => Ok(back(&here, "error", &user_error(e)?)),
    }
}

#[derive(Deserialize)]
pub struct ArchiveForm {
    archived: String,
}

#[route(POST "./archive")]
pub async fn archive(cx: &Cx, Form(f): Form<ArchiveForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let on = f.archived == "1";
    pull(cx).archive_bean(bean_id(cx)?, on, None).await?;
    Ok(back(&here(cx)?, "saved", if on { "Finished: it's off the hub" } else { "Back on the hub" }))
}

#[route(POST "./rebuy")]
pub async fn rebuy(cx: &Cx) -> Result<SeeOther> {
    guard(cx).await?;
    let p = pull(cx);
    let tz = p.local_tz().await;
    let (y, m, d) = pull_domain::rules::civil_from_days(tz.day(pull_service::now()));
    let b = p.rebuy_bean(bean_id(cx)?, Some(format!("{y:04}-{m:02}-{d:02}")), None).await?;
    Ok(see_other(format!("{}?saved=New+bag%2C+roast+date+set+to+today", href!(page, bean_id: b.row.id).resolve(cx))))
}

#[route(POST "./delete")]
pub async fn delete(cx: &Cx) -> Result<SeeOther> {
    guard(cx).await?;
    match pull(cx).delete_bean(bean_id(cx)?, None).await {
        Ok(()) => Ok(see_other("/?saved=Deleted")),
        Err(e) => Ok(back(&here(cx)?, "error", &user_error(e)?)),
    }
}

#[derive(Deserialize)]
pub struct ImageForm {
    image_id: String,
    action: String,
}

#[route(POST "./image")]
pub async fn image(cx: &Cx, Form(f): Form<ImageForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let p = pull(cx);
    let img = p.image(&f.image_id).await?;
    if &img.bean_id != bean_id(cx)? {
        return Err(topcoat::router::error::not_found().into());
    }
    match f.action.as_str() {
        "cover" => p.make_cover(&f.image_id).await?,
        "delete" => p.delete_image(&f.image_id).await?,
        _ => {}
    }
    Ok(see_other(here(cx)?))
}

async fn upload(cx: &Cx, mut mp: Multipart, cutout: bool) -> Result<SeeOther> {
    guard(cx).await?;
    let id = bean_id(cx)?.clone();
    let here = here(cx)?;
    let mut n = 0;
    let mut errors = Vec::new();
    while let Some(field) = mp.next_field().await? {
        if field.name() != Some("file") {
            continue;
        }
        let name = field.file_name().unwrap_or("file").to_owned();
        let data = field.bytes().await?;
        if data.is_empty() {
            continue;
        }
        match pull(cx).add_image(&id, data.to_vec(), cutout).await {
            Ok(_) => n += 1,
            Err(e) => errors.push(format!("{name}: {}", user_error(e)?)),
        }
        if cutout {
            break;
        }
    }
    if !errors.is_empty() {
        return Ok(back(&here, "error", &errors.join(" ")));
    }
    Ok(match (cutout, n) {
        (_, 0) => see_other(here),
        (true, _) => back(&here, "saved", "Cutout saved"),
        (false, 1) => back(&here, "saved", "Photo added"),
        (false, n) => back(&here, "saved", &format!("{n} photos added")),
    })
}

#[route(POST "./photos")]
pub async fn photos_upload(cx: &Cx, mp: Multipart) -> Result<SeeOther> {
    upload(cx, mp, false).await
}

#[route(POST "./cutout")]
pub async fn cutout_upload(cx: &Cx, mp: Multipart) -> Result<SeeOther> {
    upload(cx, mp, true).await
}
