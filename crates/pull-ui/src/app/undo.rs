//! `POST /undo`: put back what a delete removed (the toast's "Undo").

use serde::Deserialize;
use topcoat::{Result, context::Cx, router::{content::Form, error::SeeOther, route}};

use crate::ui::{back, guard, pull, user_error};

#[derive(Deserialize)]
pub struct UndoForm {
    id: String,
    #[serde(default)]
    back: String,
}

/// A path on this site only.
fn local(p: &str) -> &str {
    if p.starts_with('/') && !p.starts_with("//") && !p.contains('\\') { p } else { "/" }
}

#[route(POST)]
pub async fn undo(cx: &Cx, Form(f): Form<UndoForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let here = local(&f.back).to_owned();
    Ok(match pull(cx).undo(&f.id).await {
        Ok(t) => {
            let to = match (t.kind.as_str(), t.entity.as_deref(), t.entity_id.as_deref()) {
                ("shot", _, Some(id)) => format!("/brews/{id}"),
                (_, Some("bean"), Some(id)) => format!("/beans/{id}"),
                _ => here,
            };
            let msg = if t.kind == "rest_windows" { "Resting windows put back".to_string() } else { format!("{} put back", t.label) };
            back(&to, "saved", &msg)
        }
        Err(pull_service::Error::NotFound) => back(&here, "error", "Too late to undo that."),
        Err(e) => back(&here, "error", &user_error(e)?),
    })
}
