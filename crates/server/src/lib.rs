//! The Cloudflare Worker. It handles `/api/*` and `/oauth/*`; everything else
//! is a static asset that never reaches it.

use serde_json::json;
use worker::{Context, Env, Method, Request, Response, Result, event};

#[event(fetch)]
async fn fetch(req: Request, _env: Env, _ctx: Context) -> Result<Response> {
    match (req.method(), req.path().as_str()) {
        (Method::Get, "/api/health") => Response::from_json(&json!({ "status": "ok" })),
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
