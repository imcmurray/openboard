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
use std::sync::{Arc, Mutex, RwLock};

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
use crate::devices::DeviceType;
use crate::people::{Level, People, checked_name};
use crate::team::{Person, Role, Team};

#[derive(Clone)]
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

/// Who is on the team now: the team file with renames laid over it.
struct Roster {
    members: HashMap<String, Member>,
    /// In the team file's order.
    team: Vec<Teammate>,
}

#[derive(Clone)]
pub struct Server {
    roster: Arc<RwLock<Roster>>,
    /// The team file's people, as read, for keying renames by token.
    listed: Arc<Vec<Person>>,
    /// Renames and levels. Held for a whole change, so two never interleave.
    people: Arc<Mutex<People>>,
    web_directory: PathBuf,
    /// Device name prefixes and their types, from the server's settings.
    device_types: Arc<Vec<DeviceType>>,
}

impl Server {
    /// The device types `/api/me` hands to the web app. None unless set.
    pub fn with_device_types(self, types: Vec<DeviceType>) -> Self {
        Self { device_types: Arc::new(types), ..self }
    }

    /// Opens one connection to the store at `store_path` per person. Renames and levels are
    /// refused; see [`Server::open_with_people`].
    pub fn open(team: &Team, store_path: &str, web_directory: &Path) -> Result<Self, String> {
        Self::open_with_people(team, People::none(), store_path, web_directory)
    }

    /// Like `open`, with the names and levels from the Organization page laid over the team
    /// file, and kept in `people` when an admin changes them.
    pub fn open_with_people(
        team: &Team,
        names: People,
        store_path: &str,
        web_directory: &Path,
    ) -> Result<Self, String> {
        let mut members = HashMap::new();
        let mut shown: Vec<Teammate> = Vec::new();
        for person in team.people() {
            let name = names.name_of(person);
            if shown.iter().any(|other| other.name.to_lowercase() == name.to_lowercase()) {
                return Err(format!("The name '{name}' is used twice once the people file is applied."));
            }
            let store = ProjectStore::open(store_path.to_string())
                .map_err(|error| format!("Can't open the store at {store_path}: {error}"))?;
            store.set_actor(name.clone());
            members.insert(person.token.clone(), Member { name: name.clone(), role: person.role, store });
            shown.push(Teammate { name, role: person.role });
        }
        Ok(Self {
            roster: Arc::new(RwLock::new(Roster { members, team: shown })),
            listed: Arc::new(team.people().to_vec()),
            people: Arc::new(Mutex::new(names)),
            web_directory: web_directory.to_path_buf(),
            device_types: Arc::default(),
        })
    }

    fn lock_people(&self) -> std::sync::MutexGuard<'_, People> {
        self.people.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// What someone sees: an admin everything, others their level.
    fn level_of(&self, name: &str, role: Role) -> Level {
        if role == Role::Admin { Level::Everyday } else { self.lock_people().level_of(name) }
    }

    /// Sets a member's level (`{"name", "level"}`), kept in the people file. They see it the next
    /// time they open the page.
    fn set_level(&self, arguments: &Value) -> Response {
        let invalid = |message: &str| error(StatusCode::UNPROCESSABLE_ENTITY, "invalid_input", message);
        let Some(name) = arguments.get("name").and_then(Value::as_str) else {
            return error(StatusCode::BAD_REQUEST, "bad_call", "set_person_level needs 'name'.");
        };
        let Some(level) = arguments.get("level").and_then(|level| serde_json::from_value::<Level>(level.clone()).ok())
        else {
            return invalid("A level is 'basics' or 'everyday'.");
        };
        let role = self.roster().team.iter().find(|teammate| teammate.name == name).map(|teammate| teammate.role);
        match role {
            None => return invalid(&format!("'{name}' is not on the team.")),
            Some(Role::Admin) => return invalid("Admins always see everything."),
            Some(Role::Member) => {}
        }
        let mut people = self.lock_people();
        let before = people.level_of(name);
        people.set_level(name, level);
        if let Err(message) = people.save() {
            people.set_level(name, before);
            return error(StatusCode::INTERNAL_SERVER_ERROR, "storage", &message);
        }
        Json(json!({ "ok": { "name": name, "level": level } })).into_response()
    }

    fn roster(&self) -> std::sync::RwLockReadGuard<'_, Roster> {
        self.roster.read().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Renames someone on the team everywhere: the board's data (through `store`, the admin's
    /// connection), the names file, and the running server, so their link keeps working under the
    /// new name. Answers `{"name", "assigned"}`.
    async fn rename(&self, store: Arc<ProjectStore>, arguments: &Value) -> Response {
        let invalid = |message: &str| error(StatusCode::UNPROCESSABLE_ENTITY, "invalid_input", message);
        let Some(old) = arguments.get("name").and_then(Value::as_str).map(str::to_string) else {
            return error(StatusCode::BAD_REQUEST, "bad_call", "rename_person needs 'name'.");
        };
        let Some(wanted) = arguments.get("new_name").and_then(Value::as_str) else {
            return error(StatusCode::BAD_REQUEST, "bad_call", "rename_person needs 'new_name'.");
        };
        let new = match checked_name(wanted) {
            Ok(new) => new,
            Err(message) => return invalid(&message),
        };
        let server = self.clone();
        let answer = tokio::task::spawn_blocking(move || {
            let mut names = server.lock_people();
            let token = {
                let roster = server.roster();
                let Some((token, _)) = roster.members.iter().find(|(_, member)| member.name == old) else {
                    return Err(invalid(&format!("'{old}' is not on the team.")));
                };
                let taken = roster
                    .members
                    .iter()
                    .any(|(other, member)| other != token && member.name.to_lowercase() == new.to_lowercase());
                if taken {
                    return Err(invalid(&format!("'{new}' is already someone's name on the team.")));
                }
                token.clone()
            };
            let person = server.listed.iter().find(|person| person.token == token).cloned();
            let Some(person) = person else { return Err(invalid(&format!("'{old}' is not on the team."))) };
            let renamed = ffi::call(&store, "rename_person", &json!({ "name": old, "new_name": new }));
            if renamed.get("error").is_some() {
                return Err((status_for(&renamed), Json(renamed)).into_response());
            }
            let before = names.name_of(&person);
            names.rename(&person, &new);
            if let Err(message) = names.save() {
                // Put the board back as it was, so data and names agree.
                names.rename(&person, &before);
                ffi::call(&store, "rename_person", &json!({ "name": new, "new_name": old }));
                return Err(error(StatusCode::INTERNAL_SERVER_ERROR, "storage", &message));
            }
            let mut roster = server.roster.write().unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(member) = roster.members.get_mut(&token) {
                member.name = new.clone();
                member.store.set_actor(new.clone());
            }
            if let Some(teammate) = roster.team.iter_mut().find(|teammate| teammate.name == old) {
                teammate.name = new.clone();
            }
            Ok(json!({ "ok": { "name": new, "assigned": renamed["ok"] } }))
        })
        .await;
        match answer {
            Ok(Ok(answer)) => Json(answer).into_response(),
            Ok(Err(response)) => response,
            Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "panic", "The rename stopped halfway."),
        }
    }

    /// An assignee is someone on the team, or nobody (an empty name). The store accepts any short
    /// name, so the server keeps assignments to the people who can open the board.
    fn check_assignee(&self, arguments: &Value) -> Result<(), Response> {
        let Some(assignee) = arguments.get("assignee").and_then(Value::as_str) else { return Ok(()) };
        self.check_on_team(assignee)
    }

    /// Undoing an assignee change puts back a name, which must still be on the team.
    fn check_revert(&self, store: &ProjectStore, arguments: &Value) -> Result<(), Response> {
        let (Some(task_id), Some(seq)) =
            (arguments.get("task_id").and_then(Value::as_str), arguments.get("seq").and_then(Value::as_i64))
        else {
            return Ok(());
        };
        let Ok(history) = store.task_history(task_id.to_string()) else { return Ok(()) };
        match history.into_iter().find(|change| change.seq == seq) {
            Some(change) if change.field == "assignee" => self.check_on_team(&change.old_value),
            _ => Ok(()),
        }
    }

    /// The lead and members of `set_project_people` must all be on the team.
    fn check_project_people(&self, arguments: &Value) -> Result<(), Response> {
        let lead = arguments.get("lead").and_then(Value::as_str).into_iter();
        let members =
            arguments.get("members").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str);
        lead.chain(members).try_for_each(|name| self.check_on_team(name))
    }

    /// A reminder is for someone on the team: a name that is missing, empty or not on it is refused.
    fn check_reminder_person(&self, arguments: &Value) -> Result<(), Response> {
        let person = arguments.get("person").and_then(Value::as_str).unwrap_or("").trim();
        if person.is_empty() {
            return Err(error(StatusCode::UNPROCESSABLE_ENTITY, "invalid_input", "Choose who the reminder is for."));
        }
        self.check_on_team(person)
    }

    fn check_on_team(&self, name: &str) -> Result<(), Response> {
        let name = name.trim();
        let roster = self.roster();
        if name.is_empty() || roster.team.iter().any(|teammate| teammate.name == name) {
            return Ok(());
        }
        let names: Vec<&str> = roster.team.iter().map(|teammate| teammate.name.as_str()).collect();
        Err(error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_input",
            &format!("'{name}' is not on the team. Pick one of: {}.", names.join(", ")),
        ))
    }

    fn member(&self, token: &str) -> Result<Member, Response> {
        self.roster()
            .members
            .get(token)
            .cloned()
            .ok_or_else(|| error(StatusCode::NOT_FOUND, "not_found", "This link is not valid."))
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
        Ok(member) => {
            let level = server.level_of(&member.name, member.role);
            let mut shown = json!({ "name": member.name, "role": member.role, "level": level });
            if !server.device_types.is_empty() {
                shown["device_types"] = json!(*server.device_types);
            }
            Json(json!({ "ok": shown })).into_response()
        }
        Err(response) => response,
    }
}

async fn team(State(server): State<Server>, UrlPath(token): UrlPath<String>) -> Response {
    match server.member(&token) {
        // Levels are for admins, who set them.
        Ok(member) => {
            let team: Vec<Value> = server
                .roster()
                .team
                .clone()
                .into_iter()
                .map(|teammate| {
                    let mut shown = json!({ "name": teammate.name, "role": teammate.role });
                    if member.role == Role::Admin {
                        shown["level"] = json!(server.level_of(&teammate.name, teammate.role));
                    }
                    shown
                })
                .collect();
            Json(json!({ "ok": team })).into_response()
        }
        Err(response) => response,
    }
}

async fn call(
    State(server): State<Server>,
    UrlPath((token, method)): UrlPath<(String, String)>,
    Json(mut arguments): Json<Value>,
) -> Response {
    let member = match server.member(&token) {
        Ok(member) => member,
        Err(response) => return response,
    };
    if !access::allows(member.role, &method) {
        return error(StatusCode::FORBIDDEN, "forbidden", &format!("Only an admin can use '{method}'."));
    }
    // Only an admin may delete another person's note; whatever the client sent is replaced.
    if method == "delete_reminder_note"
        && let Some(object) = arguments.as_object_mut()
    {
        object.insert("any_author".into(), json!(member.role == Role::Admin));
    }
    let checked = match method.as_str() {
        "set_task_assignee" => server.check_assignee(&arguments),
        "set_project_people" => server.check_project_people(&arguments),
        "set_reminder" => server.check_reminder_person(&arguments),
        "revert_change" => server.check_revert(&member.store, &arguments),
        _ => Ok(()),
    };
    if let Err(response) = checked {
        return response;
    }
    if method == "rename_person" {
        return server.rename(Arc::clone(&member.store), &arguments).await;
    }
    if method == "set_person_level" {
        return server.set_level(&arguments);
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
