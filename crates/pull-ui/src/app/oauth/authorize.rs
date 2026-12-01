//! `/oauth/authorize`: an assistant (Claude, say) asks to use PULL. Signed
//! in, the owner sees who asks and allows or cancels; the browser then goes
//! back to the assistant with a code (or `access_denied`).

use pull_service::{AuthorizeError, AuthorizeRequest};
use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{content::Form, error::{SeeOther, see_other}, href, page, query_params, request::headers, route},
    view::{View, view},
};

use crate::{app::login::signin_head, ui::{guard, icon, pull}};

#[query_params(error = bad_request)]
#[derive(Clone, Default)]
pub struct AuthorizeQuery {
    pub response_type: Option<String>,
    pub client_id: Option<String>,
    pub redirect_uri: Option<String>,
    pub code_challenge: Option<String>,
    pub code_challenge_method: Option<String>,
    pub state: Option<String>,
    pub scope: Option<String>,
    pub resource: Option<String>,
}

impl AuthorizeQuery {
    fn request(&self) -> AuthorizeRequest {
        AuthorizeRequest {
            response_type: self.response_type.clone(),
            client_id: self.client_id.clone(),
            redirect_uri: self.redirect_uri.clone(),
            code_challenge: self.code_challenge.clone(),
            code_challenge_method: self.code_challenge_method.clone(),
            state: self.state.clone(),
            scope: self.scope.clone(),
            resource: self.resource.clone(),
        }
    }

    /// The request again as hidden fields, for the Allow / Cancel form.
    fn fields(&self) -> Vec<(&'static str, String)> {
        [
            ("response_type", &self.response_type),
            ("client_id", &self.client_id),
            ("redirect_uri", &self.redirect_uri),
            ("code_challenge", &self.code_challenge),
            ("code_challenge_method", &self.code_challenge_method),
            ("state", &self.state),
            ("scope", &self.scope),
            ("resource", &self.resource),
        ]
        .into_iter()
        .filter_map(|(k, v)| v.clone().map(|v| (k, v)))
        .collect()
    }
}

/// This server's base URL and `/mcp` resource, as the client sees them.
fn urls(cx: &Cx) -> (String, String) {
    let host = headers(cx).get("host").and_then(|v| v.to_str().ok());
    let base = pull(cx).base_url(host);
    let resource = format!("{base}/mcp");
    (base, resource)
}

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let q = query_params::<AuthorizeQuery>(cx)?.clone();
    let (base, resource) = urls(cx);
    let checked = pull(cx).oauth_check(&q.request(), &resource, &base).await;
    let (problem, client, host, asked) = match checked {
        Err(AuthorizeError::Redirect(url)) => return Err(see_other(url).into()),
        Err(AuthorizeError::Page(m)) => (Some(m), String::new(), String::new(), String::new()),
        Ok(a) => (None, a.client.name.clone(), a.return_host(), a.scope.clone()),
    };
    let fields = q.fields();
    Ok(view! {
        <main id="main">
            <div class="signin consent">
                signin_head()
                if let Some(m) = &problem {
                    <div class="form">
                        <h1>"Can't connect"</h1>
                        <p class="notice amber" role="alert">(m)</p>
                        <a class="pill" href="/">icon(name: "back") "Back to PULL"</a>
                    </div>
                } else {
                    <form class="form" method="post" action=(href!(decide))>
                        <h1><span class="who">(&client)</span>" wants to use PULL"</h1>
                        <p class="secondary">"It may:"</p>
                        <fieldset class="scopes">
                            <legend class="visually-hidden">"What it may do"</legend>
                            for (name, what, _) in pull_domain::scopes::SCOPES {
                                <label class="check"><input type="checkbox" name=(format!("grant:{name}")) value="1" checked=(pull_domain::scopes::has(&asked, name))><span>(what) " " <code class="dim">(name)</code></span></label>
                            }
                        </fieldset>
                        <p class="secondary">"It never sees the BLE token or the La Marzocco login. You can change or revoke it any time under Settings → API keys. You'll return to " <strong>(&host)</strong> "."</p>
                        for (k, v) in &fields {
                            <input type="hidden" name=(*k) value=(v)>
                        }
                        <div class="actions">
                            <button class="pill" type="submit" name="decision" value="deny">icon(name: "close") "Cancel"</button>
                            <button class="pill main" type="submit" name="decision" value="allow">icon(name: "check") "Allow"</button>
                        </div>
                    </form>
                }
            </div>
        </main>
    })
}

#[derive(Deserialize)]
pub struct Decision {
    decision: String,
    #[serde(flatten)]
    q: AuthorizeQuery,
    /// The ticked `grant:<scope>` boxes (and the rest of the form).
    #[serde(flatten)]
    rest: std::collections::HashMap<String, String>,
}

#[route(POST)]
pub async fn decide(cx: &Cx, Form(d): Form<Decision>) -> Result<SeeOther> {
    guard(cx).await?;
    let (base, resource) = urls(cx);
    let p = pull(cx);
    let a = match p.oauth_check(&d.q.request(), &resource, &base).await {
        Ok(a) => a,
        Err(AuthorizeError::Redirect(url)) => return Ok(see_other(url)),
        Err(AuthorizeError::Page(m)) => return Ok(crate::ui::back("/", "error", &m)),
    };
    if d.decision != "allow" {
        return Ok(see_other(p.oauth_deny(&a, &base)));
    }
    let scope: Vec<&str> = d.rest.keys().filter_map(|k| k.strip_prefix("grant:")).collect();
    match p.oauth_approve(&a, &resource, &base, &scope.join(" ")).await {
        Ok(url) => Ok(see_other(url)),
        Err(pull_service::Error::Invalid(m)) => Ok(crate::ui::back(&format!("/oauth/authorize?{}", d.q.fields().iter().map(|(k, v)| format!("{k}={}", urlencoding::encode(v))).collect::<Vec<_>>().join("&")), "error", &m)),
        Err(e) => Err(e.into()),
    }
}
