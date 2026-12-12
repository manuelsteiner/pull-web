//! Made-up sample data, to have something to look at.

use pull_service::Pull;
use pull_store::{BeanInput, BrewEdit};

fn bag_png(rgb: [u8; 3], w: u32, h: u32) -> Vec<u8> {
    // A simple bag shape (rounded body, folded top) on a transparent background.
    let mut img = image::RgbaImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let fx = x as f32 / w as f32;
            let fy = y as f32 / h as f32;
            let inside_body = fx > 0.12 && fx < 0.88 && fy > 0.14 && fy < 0.96;
            let corner = {
                let r = 0.08;
                let cx = fx.clamp(0.12 + r, 0.88 - r);
                let cy = fy.clamp(0.14 + r, 0.96 - r);
                ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt() <= r
            };
            let fold = fx > 0.18 && fx < 0.82 && fy > 0.04 && fy < 0.16;
            let label = fx > 0.26 && fx < 0.74 && fy > 0.42 && fy < 0.68;
            if (inside_body && corner) || fold {
                let shade = if fold { 0.8 } else { 1.0 - 0.15 * fx };
                let c = if label { [242, 238, 231] } else { [(rgb[0] as f32 * shade) as u8, (rgb[1] as f32 * shade) as u8, (rgb[2] as f32 * shade) as u8] };
                img.put_pixel(x, y, image::Rgba([c[0], c[1], c[2], 255]));
            }
        }
    }
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img).write_to(&mut out, image::ImageFormat::Png).expect("png");
    out.into_inner()
}

pub async fn run(pull: &Pull) -> anyhow::Result<()> {
    let e = |e: pull_service::Error| anyhow::anyhow!("{e}");
    let hub = match pull.hubs().await.map_err(e)?.into_iter().next() {
        Some(h) => h.id,
        None => {
            let (d, token) = pull.create_hub("kitchen", 3600, "CET-1CEST,M3.5.0,M10.5.0/3").await.map_err(e)?;
            println!("hub {} \"kitchen\" token: {token}", d.id);
            d.id
        }
    };
    let now = pull_service::now();
    let kitchen = pull.store().device(&hub).await.map_err(|x| e(x.into()))?;
    // An earlier, finished bag of the first coffee, to compare with.
    let old = pull
        .create_bean(
            &BeanInput {
                name: Some("Hartume".into()),
                origin: Some("Ethiopia, natural".into()),
                roaster: Some("Example Roasters".into()),
                target_g: Some(40),
                dose_dg: Some(Some(180)),
                roast_date: Some(Some("2026-10-06".into())),
                bag_g: Some(Some(250)),
                ..Default::default()
            },
            None,
        )
        .await
        .map_err(e)?;
    for k in 0..6i64 {
        let id = pull_domain::new_id();
        let at = now - (32 - k * 2) * 86400;
        let shot = pull_service::HubShot::parse(
            &kitchen,
            &serde_json::json!({ "id": id, "started_at": at, "duration_ds": 300 - k * 6, "yield_dg": 398 + k, "target_g": 40, "bean_id": old.row.id, "stopped_by": "stopper" }),
        )
        .map_err(e)?;
        pull.hub_create_shot(shot).await.map_err(e)?;
        let grind = format!("2.{}", 8 - k.min(4));
        pull.edit_shot(&id, &BrewEdit { grind: Some(grind), rating: Some(Some([3, 3, 4, 4, 4, 3][k as usize])), ..Default::default() }, None).await.map_err(e)?;
    }
    pull.archive_bean(&old.row.id, true, None).await.map_err(e)?;

    let bags = [
        ("Hartume", "Ethiopia, natural", "Example Roasters", 40, 180, "2026-11-10", 250, [178, 92, 60]),
        ("Kigeyo", "Rwanda, washed", "Example Roasters", 38, 185, "2026-11-12", 250, [72, 104, 126]),
        ("Santa Bárbara", "Colombia, washed", "Little Drum", 34, 170, "2026-11-03", 500, [120, 130, 86]),
    ];
    for (i, (name, origin, roaster, target, dose, roasted, bag, rgb)) in bags.into_iter().enumerate() {
        let b = pull
            .create_bean(
                &BeanInput {
                    name: Some(name.into()),
                    country: origin.split_once(", ").map(|o| o.0.to_owned()),
                    processing: origin.split_once(", ").map(|o| o.1.to_owned()),
                    roaster: Some(roaster.into()),
                    target_g: Some(target),
                    dose_dg: Some(Some(dose)),
                    roast_date: Some(Some(roasted.into())),
                    bag_g: Some(Some(bag)),
                    url: Some(Some(format!("https://example.com/{}", name.to_lowercase().replace(' ', "-")))),
                    note: Some(String::new()),
                    aromatics: Some(["Peach, Jasmine, Honey", "Red Apple, Caramel", "Milk Chocolate, Hazelnut"][i % 3].into()),
                    roast_level: Some(Some(["light", "medium", "dark"][i % 3].into())),
                    rest_window: None,
                    freeze: None,
                    roasting_type: Some(Some(["filter", "omni", "espresso"][i % 3].into())),
                    rating: Some(Some([4, 5, 3][i % 3])),
                    price_ct: Some(Some([1490, 1290, 2190][i % 3])),
                    ..Default::default()
                },
                None,
            )
            .await
            .map_err(e)?;
        if i < 2 {
            pull.add_image(&b.row.id, bag_png(rgb, 300, 420), true).await.map_err(e)?;
        }
        // A few shots over the last days, as the hub would have saved them.
        for k in 0..(8 - 2 * i as i64) {
            let id = pull_domain::new_id();
            let at = now - (k * 86400 + 3600 * (i as i64 + 1) + 600);
            let shot = pull_service::HubShot::parse(
                &kitchen,
                &serde_json::json!({ "id": id, "started_at": at, "duration_ds": 262 + (k % 4) * 9 + i as i64 * 7, "yield_dg": target * 10 + k * 3 - 2,
                                      "target_g": target, "bean_id": b.row.id, "stopped_by": "stopper" }),
            )
            .map_err(e)?;
            pull.hub_create_shot(shot).await.map_err(e)?;
            let grind = format!("2.{}", 4 + i as i64 - (k % 4).min(2));
            let rating = [4, 3, 5, 4][(k % 4) as usize];
            pull.edit_shot(&id, &BrewEdit { grind: Some(grind), rating: Some(Some(rating)), ..Default::default() }, None).await.map_err(e)?;
        }
    }
    println!("added 4 made-up bags with shots (one finished)");
    Ok(())
}
