//! 🧭 Routes:
//!
//! - `GET /healthz` answers `ok`, for Docker's health check.
//! - `GET /u/<token>/` is the person's page; `/u/<token>` sends them there.
//! - `GET /u/<token>/api/me` names them: `{"ok": {"name": "Ada", "role": "admin"}}`.
//! - `GET /u/<token>/api/team` lists everyone's name and role (never their tokens), for assigning work.
//! - `POST /u/<token>/api/call/<method>` runs a store method with the JSON body as its arguments and
//!   answers as the core's bridge does (`{"ok": …}` or `{"error": {"kind", "message"}}`).
//! - `GET /assets/…` serves the web app's files, which hold no secrets.
//!
//! Answers are gzipped for browsers that accept it: the WebAssembly app goes from about 600 KB to 260 KB.
//!
//! Each person has their own store connection with their name as its actor, so History shows who made
//! each change. The core takes the file's write lock at the start of every write, so the
//! connections never undo each other.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::Json;
use axum::Router;
use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use openboard_core::ProjectStore;
use openboard_core::ffi;
use serde_json::{Value, json};
use tower_http::compression::CompressionLayer;
use tower_http::services::ServeDir;
use tower_http::set_header::SetResponseHeaderLayer;

use crate::access;
use crate::team::{Role, Team};

struct Member {
    name: String,
    role: Role,
    store: Arc<ProjectStore>,
}

/// Someone on the team as others see them: no token.
#[derive(Clone, serde::Serialize)]
struct Teammate {
    name: String,
    role: Role,
}

#[derive(Clone)]
pub struct Server {
    members: Arc<HashMap<String, Member>>,
    /// In the team file's order.
    team: Arc<Vec<Teammate>>,
    web_directory: PathBuf,
}

impl Server {
    /// Opens one connection to the store at `store_path` per person.
    pub fn open(team: &Team, store_path: &str, web_directory: &Path) -> Result<Self, String> {
        let mut members = HashMap::new();
        for person in team.people() {
            let store = ProjectStore::open(store_path.to_string())
                .map_err(|error| format!("Can't open the store at {store_path}: {error}"))?;
            store.set_actor(person.name.clone());
            members.insert(person.token.clone(), Member { name: person.name.clone(), role: person.role, store });
        }
        let team =
            team.people().iter().map(|person| Teammate { name: person.name.clone(), role: person.role }).collect();
        Ok(Self { members: Arc::new(members), team: Arc::new(team), web_directory: web_directory.to_path_buf() })
    }

    /// An assignee is someone on the team, or nobody (an empty name). The store accepts any short
    /// name, so the server keeps assignments to the people who can open the board.
    fn check_assignee(&self, arguments: &Value) -> Result<(), Response> {
        let Some(assignee) = arguments.get("assignee").and_then(Value::as_str) else { return Ok(()) };
        self.check_on_team(assignee)
    }

    /// The lead and members of `set_project_people` must all be on the team.
    fn check_project_people(&self, arguments: &Value) -> Result<(), Response> {
        let lead = arguments.get("lead").and_then(Value::as_str).into_iter();
        let members =
            arguments.get("members").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str);
        lead.chain(members).try_for_each(|name| self.check_on_team(name))
    }

    fn check_on_team(&self, name: &str) -> Result<(), Response> {
        let name = name.trim();
        if name.is_empty() || self.team.iter().any(|teammate| teammate.name == name) {
            return Ok(());
        }
        let names: Vec<&str> = self.team.iter().map(|teammate| teammate.name.as_str()).collect();
        Err(error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_input",
            &format!("'{name}' is not on the team. Pick one of: {}.", names.join(", ")),
        ))
    }

    fn member(&self, token: &str) -> Result<&Member, Response> {
        self.members.get(token).ok_or_else(|| error(StatusCode::NOT_FOUND, "not_found", "This link is not valid."))
    }
}

pub fn router(server: Server) -> Router {
    let assets = ServeDir::new(&server.web_directory);
    let personal = Router::new()
        .route("/u/{token}", get(redirect_to_page))
        .route("/u/{token}/", get(page))
        .route("/u/{token}/api/me", get(me))
        .route("/u/{token}/api/team", get(team))
        .route("/u/{token}/api/call/{method}", post(call))
        .layer(SetResponseHeaderLayer::overriding(header::CACHE_CONTROL, HeaderValue::from_static("no-store")));
    Router::new()
        .route("/healthz", get(|| async { "ok" }))
        .merge(personal)
        .nest_service("/assets", assets)
        .layer(SetResponseHeaderLayer::overriding(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer")))
        .layer(SetResponseHeaderLayer::overriding(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff")))
        .layer(CompressionLayer::new())
        .with_state(server)
}

/// What a browser shows for a link that isn't (or is no longer) on the team: a page a person can
/// read, where the API answers JSON. It names no token and links nowhere.
const INVALID_LINK_PAGE: &str = r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="color-scheme" content="light dark">
<title>OpenBoard: link not valid</title>
<style>
  body { margin: 0; min-height: 100vh; display: grid; place-items: center; font: 15px/1.5 system-ui, sans-serif; }
  main { max-width: 26rem; padding: 2rem; }
  h1 { font-size: 1.25rem; margin: 0 0 .5rem; }
  p { margin: .5rem 0; opacity: .8; }
</style>
</head>
<body>
<main>
<h1>This link is not valid</h1>
<p>OpenBoard doesn't know this personal link. Check that you copied all of it.</p>
<p>If it's complete, it may have been replaced with a new one. Ask an OpenBoard admin for your current link.</p>
</main>
</body>
</html>
"#;

fn invalid_link_page() -> Response {
    (StatusCode::NOT_FOUND, Html(INVALID_LINK_PAGE)).into_response()
}

async fn redirect_to_page(State(server): State<Server>, UrlPath(token): UrlPath<String>) -> Response {
    match server.member(&token) {
        Ok(_) => Redirect::permanent(&format!("/u/{token}/")).into_response(),
        Err(_) => invalid_link_page(),
    }
}

async fn page(State(server): State<Server>, UrlPath(token): UrlPath<String>) -> Response {
    if server.member(&token).is_err() {
        return invalid_link_page();
    }
    let index = server.web_directory.join("index.html");
    match tokio::fs::read_to_string(&index).await {
        Ok(html) => Html(html).into_response(),
        Err(failure) => {
            eprintln!("Can't read {}: {failure}", index.display());
            error(StatusCode::INTERNAL_SERVER_ERROR, "storage", "The web app is missing from the server.")
        }
    }
}

async fn me(State(server): State<Server>, UrlPath(token): UrlPath<String>) -> Response {
    match server.member(&token) {
        Ok(member) => Json(json!({ "ok": { "name": member.name, "role": member.role } })).into_response(),
        Err(response) => response,
    }
}

async fn team(State(server): State<Server>, UrlPath(token): UrlPath<String>) -> Response {
    match server.member(&token) {
        Ok(_) => Json(json!({ "ok": *server.team })).into_response(),
        Err(response) => response,
    }
}

async fn call(
    State(server): State<Server>,
    UrlPath((token, method)): UrlPath<(String, String)>,
    Json(arguments): Json<Value>,
) -> Response {
    let member = match server.member(&token) {
        Ok(member) => member,
        Err(response) => return response,
    };
    if !access::allows(member.role, &method) {
        return error(StatusCode::FORBIDDEN, "forbidden", &format!("Only an admin can use '{method}'."));
    }
    let checked = match method.as_str() {
        "set_task_assignee" => server.check_assignee(&arguments),
        "set_project_people" => server.check_project_people(&arguments),
        _ => Ok(()),
    };
    if let Err(response) = checked {
        return response;
    }
    let store = Arc::clone(&member.store);
    let name = member.name.clone();
    let answer = tokio::task::spawn_blocking({
        let method = method.clone();
        move || ffi::call(&store, &method, &arguments)
    })
    .await
    .unwrap_or_else(|_| json!({ "error": { "kind": "panic", "message": "The store panicked." } }));
    let status = status_for(&answer);
    if status.is_server_error() {
        eprintln!("{name} called {method}: {answer}");
    }
    (status, Json(answer)).into_response()
}

fn status_for(answer: &Value) -> StatusCode {
    match answer.pointer("/error/kind").and_then(Value::as_str) {
        None => StatusCode::OK,
        Some("bad_call") => StatusCode::BAD_REQUEST,
        Some("not_found") => StatusCode::NOT_FOUND,
        Some("invalid_input" | "import") => StatusCode::UNPROCESSABLE_ENTITY,
        Some(_) => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

fn error(status: StatusCode, kind: &str, message: &str) -> Response {
    (status, Json(json!({ "error": { "kind": kind, "message": message } }))).into_response()
}
