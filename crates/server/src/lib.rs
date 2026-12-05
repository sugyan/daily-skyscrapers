//! The Cloudflare Worker: the API under `/api/*` and, from Phase 1, Bluesky
//! login under `/oauth/*`. Once wrangler.toml serves web/dist as static assets
//! (docs/design.md, section 3), no other path reaches it.

use serde_json::json;
use worker::{Context, Env, Request, Response, Result, event};

#[event(fetch)]
async fn fetch(req: Request, _env: Env, _ctx: Context) -> Result<Response> {
    // worker 0.9's `Request::method` maps methods it doesn't know (PROPFIND,
    // PURGE, ...) to `Method::Get`, so match on the method string itself.
    let method = req.inner().method();
    match req.path().as_str() {
        // The runtime drops the body of a response to HEAD.
        "/api/health" => match method.as_str() {
            "GET" | "HEAD" => Response::from_json(&json!({ "status": "ok" })),
            _ => method_not_allowed("GET, HEAD"),
        },
        _ => error(404, "not_found", "No such endpoint"),
    }
}

/// An error response in the API's shape: `{ "error": { "code", "message" } }`.
fn error(status: u16, code: &str, message: &str) -> Result<Response> {
    Ok(
        Response::from_json(&json!({ "error": { "code": code, "message": message } }))?
            .with_status(status),
    )
}

/// A 405 for a known path, with the `Allow` header that HTTP requires.
fn method_not_allowed(allow: &str) -> Result<Response> {
    let mut res = error(405, "method_not_allowed", "Method not allowed")?;
    res.headers_mut().set("Allow", allow)?;
    Ok(res)
}
