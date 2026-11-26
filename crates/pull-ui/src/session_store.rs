//! The session cookie. Topcoat's default store always sets `Secure` and the
//! `__Host-` prefix, which browsers refuse over plain HTTP. Behind the TLS
//! proxy that is what we want; for testing on the LAN over HTTP it can be
//! turned off (`--insecure-cookies`).

use std::time::Duration;

use topcoat::{
    context::Cx,
    cookie::{Cookie, Cookies, SameSite, cookies},
    session::{Token, TokenStore, TokenStoreFuture},
};

pub struct PullCookieStore {
    pub secure: bool,
}

const NAME: &str = "pull_session";

impl PullCookieStore {
    fn jar(&self, cx: &Cx) -> impl Cookies {
        let jar = cookies(cx).override_same_site(SameSite::Lax).override_http_only(true).override_path("/");
        jar.override_secure(self.secure)
    }
}

impl TokenStore for PullCookieStore {
    fn read<'a>(&'a self, cx: &'a Cx) -> TokenStoreFuture<'a, Option<Token>> {
        Box::pin(async move {
            let Some(c) = cookies(cx).get(NAME) else { return Ok(None) };
            Ok(Token::decode(c.value_trimmed()).ok())
        })
    }

    fn write<'a>(&'a self, cx: &'a Cx, token: Token, max_age: Duration) -> TokenStoreFuture<'a, ()> {
        Box::pin(async move {
            let max_age = topcoat::cookie::time::Duration::try_from(max_age)?;
            self.jar(cx).override_max_age(max_age).add(Cookie::new(NAME, token.encode()));
            Ok(())
        })
    }

    fn delete<'a>(&'a self, cx: &'a Cx) -> TokenStoreFuture<'a, ()> {
        Box::pin(async move {
            self.jar(cx).remove(Cookie::new(NAME, ""));
            Ok(())
        })
    }
}
