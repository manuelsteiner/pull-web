//! Weight curves: the hub uploads them with `PATCH /hub/shots/{id}` (or on
//! the POST); a bad curve is ignored, never the shot.

use pull_domain::curve::{self, ALGO};
use pull_store::CurveRow;
use serde_json::{Map, Value};

use crate::{Event, Pull, Result};

impl Pull {
    /// Store `samples` / `samples_total` from a hub body on the shot.
    /// `None`: the body had no `samples`; `Some(true)`: ignored (logged).
    pub async fn attach_curve(&self, shot_id: &str, body: &Map<String, Value>) -> Result<Option<bool>> {
        let shot = self.shot(shot_id).await?;
        match curve::parse(body.get("samples"), body.get("samples_total"), shot.duration_ds) {
            Ok(None) => Ok(None),
            Ok(Some(c)) => {
                let d = curve::derive(&c.samples, shot.duration_ds, shot.pre_brew());
                self.store().put_curve(shot_id, &c, ALGO, &d).await?;
                self.emit(Event::ShotChanged(shot_id.to_owned()));
                Ok(Some(false))
            }
            Err(why) => {
                tracing::warn!("shot {shot_id}: curve ignored: {why}");
                Ok(Some(true))
            }
        }
    }

    pub async fn curve(&self, shot_id: &str) -> Result<Option<CurveRow>> {
        Ok(self.store().curve(shot_id).await?)
    }

    /// Derive again what an older algorithm stored (at startup).
    pub async fn refresh_curves(&self) -> Result<usize> {
        let stale = self.store().stale_curves(ALGO).await?;
        for c in &stale {
            let (stop, pre) = self.store().brew(&c.shot_id).await.map(|b| (b.duration_ds, b.pre_brew())).unwrap_or((0, None));
            self.store().set_curve_derived(&c.shot_id, ALGO, &curve::derive(&c.points(), stop, pre)).await?;
        }
        Ok(stale.len())
    }
}
