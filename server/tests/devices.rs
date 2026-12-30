//! Device names over HTTP, and the device type setting.

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use openboard_server::app::{Server, router};
use openboard_server::devices::{DeviceType, settings_from};
use openboard_server::team::Team;
use serde_json::{Value, json};
use tempfile::TempDir;
use tower::ServiceExt;

const ADMIN_TOKEN: &str = "admin-token-0123456789abcdefghijklmnop";
const MEMBER_TOKEN: &str = "member-token-0123456789abcdefghijklmno";
const SETTING: &str = " acme-lt- = Laptop , ACME-PC-=Desktop,ACME-SR-=Server, ";

struct Fixture {
    app: Router,
    _directory: TempDir,
}

fn fixture_with(types: Vec<DeviceType>) -> Fixture {
    let directory = TempDir::new().unwrap();
    let web = directory.path().join("web");
    std::fs::create_dir(&web).unwrap();
    std::fs::write(web.join("index.html"), "<title>OpenBoard</title>").unwrap();
    let team = Team::from_json(
        &json!({ "people": [
            { "name": "Ada", "token": ADMIN_TOKEN, "role": "admin" },
            { "name": "Grace", "token": MEMBER_TOKEN, "role": "member" },
        ] })
        .to_string(),
    )
    .unwrap();
    let store = directory.path().join("OpenBoard.sqlite");
    let server = Server::open(&team, store.to_str().unwrap(), &web).unwrap().with_device_types(types);
    Fixture { app: router(server), _directory: directory }
}

async fn send(app: &Router, request: Request<Body>) -> (StatusCode, Value) {
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

async fn me(app: &Router, token: &str) -> Value {
    let (status, answer) = send(app, Request::get(format!("/u/{token}/api/me")).body(Body::empty()).unwrap()).await;
    assert_eq!(status, StatusCode::OK);
    answer["ok"].clone()
}

async fn call(app: &Router, token: &str, method: &str, arguments: Value) -> (StatusCode, Value) {
    let request = Request::post(format!("/u/{token}/api/call/{method}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(arguments.to_string()))
        .unwrap();
    send(app, request).await
}

async fn ok(app: &Router, token: &str, method: &str, arguments: Value) -> Value {
    let (status, answer) = call(app, token, method, arguments).await;
    assert_eq!(status, StatusCode::OK, "{method}: {answer}");
    answer["ok"].clone()
}

/// A project and one task per title, each with `device`.
async fn project_with(app: &Router, name: &str, titles: &[&str], device: &str) -> (Value, Vec<Value>) {
    let project = ok(app, ADMIN_TOKEN, "create_project", json!({ "name": name })).await;
    let lanes = ok(app, ADMIN_TOKEN, "lanes", json!({ "project_id": project["id"] })).await;
    let lane = lanes.as_array().unwrap().iter().find(|lane| lane["status"] == "todo").unwrap()["id"].clone();
    let mut tasks = Vec::new();
    for title in titles {
        let task =
            ok(app, MEMBER_TOKEN, "create_task", json!({ "lane_id": lane, "title": title, "at_top": false })).await;
        assert_eq!(task["device"], "");
        let task = ok(app, MEMBER_TOKEN, "set_task_device", json!({ "id": task["id"], "device": device })).await;
        tasks.push(task);
    }
    (project, tasks)
}

// Criterion 10.
#[tokio::test]
async fn a_member_sees_only_what_is_on_the_boards() {
    let fixture = fixture_with(Vec::new());
    let app = &fixture.app;
    let (_, shown) = project_with(app, "Help Desk", &["one", "two", "three"], "acme-lt-042").await;
    let (old, _) = project_with(app, "Old Office", &["hidden"], "ACME-LT-042").await;
    ok(app, MEMBER_TOKEN, "set_task_device", json!({ "id": shown[2]["id"], "device": "ACME-PC-9" })).await;
    ok(app, MEMBER_TOKEN, "archive_task", json!({ "id": shown[2]["id"] })).await;
    let (status, answer) =
        call(app, ADMIN_TOKEN, "set_project_archived", json!({ "id": old["id"], "archived": true })).await;
    assert_eq!(status, StatusCode::OK, "{answer}");

    let listed = ok(app, MEMBER_TOKEN, "device_tasks", json!({ "device": "acme-lt-042" })).await;
    let rows = listed["tasks"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(listed["open"].as_u64().unwrap() + listed["done"].as_u64().unwrap(), rows.len() as u64);

    let mut visible = Vec::new();
    let projects = ok(app, MEMBER_TOKEN, "projects", json!({ "include_archived": false })).await;
    for project in projects.as_array().unwrap() {
        let tasks = ok(app, MEMBER_TOKEN, "tasks", json!({ "project_id": project["id"] })).await;
        visible.extend(tasks.as_array().unwrap().iter().map(|task| task["id"].clone()));
    }
    assert!(rows.iter().all(|row| visible.contains(&row["id"])), "{rows:?}");

    let archived = ok(app, MEMBER_TOKEN, "device_tasks", json!({ "device": "ACME-PC-9" })).await;
    assert_eq!(archived, json!({ "device": "ACME-PC-9", "open": 0, "done": 0, "tasks": [] }));
    assert_eq!(ok(app, MEMBER_TOKEN, "device_names", json!({})).await, json!(["ACME-LT-042"]));
}

#[tokio::test]
async fn an_unknown_token_is_not_found_for_all_three() {
    let fixture = fixture_with(Vec::new());
    let unknown = "unknown-token-0123456789abcdefghijklmn";
    for (method, arguments) in [
        ("set_task_device", json!({ "id": "x", "device": "ACME-1" })),
        ("device_tasks", json!({ "device": "ACME-1" })),
        ("device_names", json!({})),
    ] {
        let (status, answer) = call(&fixture.app, unknown, method, arguments).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method}: {answer}");
    }
}

#[tokio::test]
async fn a_bad_name_is_unprocessable_with_the_message() {
    let fixture = fixture_with(Vec::new());
    let app = &fixture.app;
    let (_, tasks) = project_with(app, "Help Desk", &["one"], "ACME-1").await;
    for (name, expected) in [
        ("ACME LT", "A device name can use only letters (A to Z), digits and hyphens.".to_string()),
        (&"a".repeat(64), "A device name is at most 63 characters.".to_string()),
    ] {
        let (status, answer) =
            call(app, MEMBER_TOKEN, "set_task_device", json!({ "id": tasks[0]["id"], "device": name })).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
        assert!(answer["error"]["message"].as_str().unwrap().contains(&expected), "{answer}");
    }
    let (status, answer) = call(app, MEMBER_TOKEN, "device_tasks", json!({ "device": " " })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
}

// Several devices: criterion 16, item 22.
#[tokio::test]
async fn members_and_admins_add_and_remove_devices() {
    let fixture = fixture_with(Vec::new());
    let app = &fixture.app;
    let (_, tasks) = project_with(app, "Help Desk", &["one"], "ACME-1").await;
    let id = tasks[0]["id"].clone();
    for (token, name) in [(MEMBER_TOKEN, "ACME-M"), (ADMIN_TOKEN, "ACME-A")] {
        let saved = ok(app, token, "add_task_devices", json!({ "id": id, "devices": [name.to_lowercase()] })).await;
        assert_eq!(saved["devices"], json!(["ACME-1", name]));
        assert_eq!(saved["device"], "ACME-1");
        assert_eq!(ok(app, token, "device_names", json!({})).await, json!(["ACME-1", name]));
        let listed = ok(app, token, "device_tasks", json!({ "device": name })).await;
        assert_eq!(listed["tasks"][0]["devices"], json!(["ACME-1", name]));
        let saved = ok(app, token, "remove_task_device", json!({ "id": id, "device": name })).await;
        assert_eq!(saved["devices"], json!(["ACME-1"]));
    }
}

#[tokio::test]
async fn an_unknown_token_is_not_found_for_adding_and_removing() {
    let fixture = fixture_with(Vec::new());
    let unknown = "unknown-token-0123456789abcdefghijklmn";
    for (method, arguments) in [
        ("add_task_devices", json!({ "id": "x", "devices": ["ACME-1"] })),
        ("remove_task_device", json!({ "id": "x", "device": "ACME-1" })),
    ] {
        let (status, answer) = call(&fixture.app, unknown, method, arguments).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method}: {answer}");
    }
}

#[tokio::test]
async fn a_bad_name_or_too_many_is_unprocessable_and_changes_nothing() {
    let fixture = fixture_with(Vec::new());
    let app = &fixture.app;
    let (project, tasks) = project_with(app, "Help Desk", &["one"], "ACME-1").await;
    let id = tasks[0]["id"].clone();
    let many: Vec<String> = (2..=51).map(|n| format!("ACME-{n}")).collect();
    for (method, arguments, expected) in [
        ("add_task_devices", json!({ "id": id, "devices": ["ACME-2", "ACME_BAD"] }), "ACME_BAD"),
        ("add_task_devices", json!({ "id": id, "devices": many }), "An item can have at most 50 devices."),
        ("remove_task_device", json!({ "id": id, "device": "ACME_BAD" }), "letters (A to Z)"),
    ] {
        let (status, answer) = call(app, MEMBER_TOKEN, method, arguments).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{method}: {answer}");
        assert!(answer["error"]["message"].as_str().unwrap().contains(expected), "{answer}");
    }
    let listed = ok(app, MEMBER_TOKEN, "tasks", json!({ "project_id": project["id"] })).await;
    assert_eq!(listed[0]["devices"], json!(["ACME-1"]));
}

// Criterion 17.
#[tokio::test]
async fn a_save_without_the_devices_key_keeps_every_device() {
    let fixture = fixture_with(Vec::new());
    let app = &fixture.app;
    let (project, tasks) = project_with(app, "Help Desk", &["one"], "ACME-1").await;
    let id = tasks[0]["id"].clone();
    let mut item = ok(app, MEMBER_TOKEN, "add_task_devices", json!({ "id": id, "devices": ["ACME-2"] })).await;
    item.as_object_mut().unwrap().remove("devices");
    item["title"] = json!("renamed");
    let saved = ok(app, MEMBER_TOKEN, "update_task", json!({ "task": item })).await;
    assert_eq!(saved["title"], "renamed");
    assert_eq!(saved["devices"], json!(["ACME-1", "ACME-2"]));
    item.as_object_mut().unwrap().remove("device");
    ok(app, MEMBER_TOKEN, "update_task", json!({ "task": item })).await;
    let listed = ok(app, MEMBER_TOKEN, "tasks", json!({ "project_id": project["id"] })).await;
    assert_eq!(listed[0]["devices"], json!(["ACME-1", "ACME-2"]));
}

// Criterion 14.
#[tokio::test]
async fn me_has_no_device_types_without_the_setting() {
    let fixture = fixture_with(settings_from(None).unwrap());
    for token in [ADMIN_TOKEN, MEMBER_TOKEN] {
        assert!(me(&fixture.app, token).await.get("device_types").is_none());
    }
}

#[tokio::test]
async fn me_lists_the_device_types_for_members_and_admins() {
    let fixture = fixture_with(settings_from(Some(SETTING)).unwrap());
    for token in [ADMIN_TOKEN, MEMBER_TOKEN] {
        assert_eq!(
            me(&fixture.app, token).await["device_types"],
            json!([
                { "prefix": "ACME-LT-", "label": "Laptop" },
                { "prefix": "ACME-PC-", "label": "Desktop" },
                { "prefix": "ACME-SR-", "label": "Server" },
            ])
        );
    }
}

// Criterion 13, items 18 and 19.
#[test]
fn several_prefixes_may_share_a_label_and_empty_entries_are_skipped() {
    let types = settings_from(Some(",ACME-LT-=Laptop,, ACME-NB-=Laptop ,")).unwrap();
    let read: Vec<_> = types.iter().map(|t| (t.prefix.as_str(), t.label.as_str())).collect();
    assert_eq!(read, [("ACME-LT-", "Laptop"), ("ACME-NB-", "Laptop")]);
    assert!(settings_from(Some(&format!("ACME-={}", "x".repeat(40)))).is_ok());
}

#[test]
fn the_server_refuses_to_start_on_a_bad_setting_and_names_it() {
    let directory = TempDir::new().unwrap();
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_openboard-server"))
        .env_clear()
        .env("OPENBOARD_STORE", directory.path().join("store.sqlite"))
        .env("OPENBOARD_TEAM", directory.path().join("missing-team.json"))
        .env("OPENBOARD_LISTEN", "127.0.0.1:0")
        .env("OPENBOARD_DEVICE_TYPES", "ACME-LT-=Laptop,ACME_PC=Desktop")
        .output()
        .unwrap();
    assert!(!output.status.success());
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(message.contains("OPENBOARD_DEVICE_TYPES") && message.contains("ACME_PC=Desktop"), "{message}");
}
