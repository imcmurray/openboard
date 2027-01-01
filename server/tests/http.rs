use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use openboard_server::app::{Server, router};
use openboard_server::people::People;
use openboard_server::team::Team;
use serde_json::{Value, json};
use tempfile::TempDir;
use tower::ServiceExt;

const ADMIN_TOKEN: &str = "admin-token-0123456789abcdefghijklmnop";
const MEMBER_TOKEN: &str = "member-token-0123456789abcdefghijklmno";

struct Fixture {
    app: Router,
    _directory: TempDir,
}

fn fixture() -> Fixture {
    fixture_with(false)
}

/// With `people`, the server keeps names and levels in `people.json` beside the store.
fn fixture_with(people: bool) -> Fixture {
    let directory = TempDir::new().unwrap();
    let web = directory.path().join("web");
    std::fs::create_dir(&web).unwrap();
    std::fs::write(web.join("index.html"), "<title>OpenBoard</title>").unwrap();
    std::fs::write(web.join("app.js"), "console.log('board')").unwrap();
    std::fs::write(web.join("app.wasm"), vec![0_u8; 4096]).unwrap();
    let team = Team::from_json(
        &json!({ "people": [
            { "name": "Ada", "token": ADMIN_TOKEN, "role": "admin" },
            { "name": "Grace", "token": MEMBER_TOKEN, "role": "member" },
        ] })
        .to_string(),
    )
    .unwrap();
    let store = directory.path().join("OpenBoard.sqlite");
    let server = if people {
        let people = People::load(&directory.path().join("people.json")).unwrap();
        Server::open_with_people(&team, people, store.to_str().unwrap(), &web).unwrap()
    } else {
        Server::open(&team, store.to_str().unwrap(), &web).unwrap()
    };
    Fixture { app: router(server), _directory: directory }
}

async fn send(app: &Router, request: Request<Body>) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let body = response.into_body().collect().await.unwrap().to_bytes().to_vec();
    (status, headers, body)
}

async fn get(app: &Router, uri: &str) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    send(app, Request::get(uri).body(Body::empty()).unwrap()).await
}

async fn call(app: &Router, token: &str, method: &str, arguments: Value) -> (StatusCode, Value) {
    let request = Request::post(format!("/u/{token}/api/call/{method}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(arguments.to_string()))
        .unwrap();
    let (status, _, body) = send(app, request).await;
    (status, serde_json::from_slice(&body).unwrap())
}

async fn first_lane(app: &Router, project_id: &str) -> String {
    let (_, lanes) = call(app, ADMIN_TOKEN, "lanes", json!({ "project_id": project_id })).await;
    lanes["ok"].as_array().unwrap().iter().find(|lane| lane["status"] == "todo").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string()
}

async fn project(app: &Router) -> String {
    let (status, created) = call(app, ADMIN_TOKEN, "create_project", json!({ "name": "Help Desk" })).await;
    assert_eq!(status, StatusCode::OK);
    created["ok"]["id"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn should_answer_health_check_without_a_token() {
    let fixture = fixture();

    let (status, _, body) = get(&fixture.app, "/healthz").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, b"ok");
}

#[tokio::test]
async fn should_name_the_person_behind_a_token() {
    let fixture = fixture();

    let (status, _, body) = get(&fixture.app, &format!("/u/{MEMBER_TOKEN}/api/me")).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap(),
        json!({ "ok": { "name": "Grace", "role": "member", "level": "basics" } })
    );
}

#[tokio::test]
async fn should_answer_not_found_for_an_unknown_token() {
    let fixture = fixture();
    let unknown = "unknown-token-0123456789abcdefghijklmn";

    let (me_status, _, _) = get(&fixture.app, &format!("/u/{unknown}/api/me")).await;
    let (page_status, page_headers, page) = get(&fixture.app, &format!("/u/{unknown}/")).await;
    let (bare_status, _, bare) = get(&fixture.app, &format!("/u/{unknown}")).await;
    let (call_status, answer) = call(&fixture.app, unknown, "projects", json!({ "include_archived": false })).await;

    assert_eq!(me_status, StatusCode::NOT_FOUND);
    assert_eq!(page_status, StatusCode::NOT_FOUND);
    assert_eq!(bare_status, StatusCode::NOT_FOUND);
    assert_eq!(call_status, StatusCode::NOT_FOUND);
    // A browser gets a page a person can read; the API keeps its JSON.
    assert!(page_headers[header::CONTENT_TYPE].to_str().unwrap().starts_with("text/html"));
    let page = String::from_utf8(page).unwrap();
    assert!(page.contains("This link is not valid") && !page.contains(unknown));
    assert_eq!(String::from_utf8(bare).unwrap(), page);
    assert_eq!(answer, json!({ "error": { "kind": "not_found", "message": "This link is not valid." } }));
}

#[tokio::test]
async fn should_give_members_and_admins_the_same_team_tasks() {
    let fixture = fixture();
    let project_id = project(&fixture.app).await;
    let lane = first_lane(&fixture.app, &project_id).await;
    let arguments = json!({ "lane_id": lane, "title": "Ship", "at_top": false });
    call(&fixture.app, ADMIN_TOKEN, "create_task", arguments).await;
    let since = json!({ "done_since": 0 });

    let (member_status, member) = call(&fixture.app, MEMBER_TOKEN, "team_tasks", since.clone()).await;
    let (admin_status, admin) = call(&fixture.app, ADMIN_TOKEN, "team_tasks", since.clone()).await;
    let (unknown_status, _) = call(&fixture.app, "unknown-token-0123456789abcdefghijklmn", "team_tasks", since).await;

    assert_eq!((member_status, admin_status), (StatusCode::OK, StatusCode::OK));
    assert_eq!(member["ok"].as_array().unwrap().len(), 1);
    assert_eq!(member, admin);
    assert_eq!(unknown_status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn should_narrow_team_tasks_to_the_period_and_leave_out_archived_items() {
    let fixture = fixture();
    let project_id = project(&fixture.app).await;
    let lane = first_lane(&fixture.app, &project_id).await;
    let arguments = json!({ "lane_id": lane, "title": "Ship", "at_top": false });
    let (_, created) = call(&fixture.app, ADMIN_TOKEN, "create_task", arguments).await;
    let id = created["ok"]["id"].clone();
    call(&fixture.app, ADMIN_TOKEN, "set_task_status", json!({ "id": id, "status": "done" })).await;

    let (_, within) = call(&fixture.app, MEMBER_TOKEN, "team_tasks", json!({ "done_since": 0 })).await;
    let (_, later) = call(&fixture.app, MEMBER_TOKEN, "team_tasks", json!({ "done_since": i64::MAX })).await;
    call(&fixture.app, ADMIN_TOKEN, "archive_task", json!({ "id": id })).await;
    let (_, archived) = call(&fixture.app, MEMBER_TOKEN, "team_tasks", json!({ "done_since": 0 })).await;

    assert_eq!(within["ok"].as_array().unwrap().len(), 1);
    assert_eq!(later["ok"], json!([]));
    assert_eq!(archived["ok"], json!([]));
}

#[tokio::test]
async fn should_serve_the_page_for_a_known_token_without_leaking_it_as_a_referrer() {
    let fixture = fixture();

    let (status, headers, body) = get(&fixture.app, &format!("/u/{MEMBER_TOKEN}/")).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, b"<title>OpenBoard</title>");
    assert_eq!(headers[header::REFERRER_POLICY], "no-referrer");
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
}

#[tokio::test]
async fn should_serve_static_assets_outside_the_personal_path() {
    let fixture = fixture();

    let (status, _, body) = get(&fixture.app, "/assets/app.js").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, b"console.log('board')");
}

#[tokio::test]
async fn should_record_the_member_as_the_actor_of_their_changes() {
    let fixture = fixture();
    let project_id = project(&fixture.app).await;
    let lane_id = first_lane(&fixture.app, &project_id).await;

    let (status, created) = call(
        &fixture.app,
        MEMBER_TOKEN,
        "create_task",
        json!({ "lane_id": lane_id, "title": "Reset printer", "at_top": false }),
    )
    .await;
    let task_id = created["ok"]["id"].as_str().unwrap();
    let (_, history) = call(&fixture.app, ADMIN_TOKEN, "task_history", json!({ "task_id": task_id })).await;

    assert_eq!(status, StatusCode::OK);
    let actors: Vec<&str> =
        history["ok"].as_array().unwrap().iter().map(|change| change["actor"].as_str().unwrap()).collect();
    assert_eq!(actors, vec!["Grace"]);
}

#[tokio::test]
async fn should_keep_each_person_as_the_actor_when_both_edit() {
    let fixture = fixture();
    let project_id = project(&fixture.app).await;
    let lane_id = first_lane(&fixture.app, &project_id).await;
    let (_, created) = call(
        &fixture.app,
        MEMBER_TOKEN,
        "create_task",
        json!({ "lane_id": lane_id, "title": "Reset printer", "at_top": false }),
    )
    .await;
    let mut task = created["ok"].clone();
    task["title"] = json!("Reset the second floor printer");

    let (status, _) = call(&fixture.app, ADMIN_TOKEN, "update_task", json!({ "task": task })).await;
    let (_, history) = call(&fixture.app, MEMBER_TOKEN, "task_history", json!({ "task_id": task["id"] })).await;

    assert_eq!(status, StatusCode::OK);
    let changes: Vec<(&str, &str)> = history["ok"]
        .as_array()
        .unwrap()
        .iter()
        .map(|change| (change["field"].as_str().unwrap(), change["actor"].as_str().unwrap()))
        .collect();
    assert_eq!(changes, vec![("title", "Ada"), ("created", "Grace")]);
}

#[tokio::test]
async fn should_refuse_a_member_a_method_reserved_for_admins() {
    let fixture = fixture();
    let project_id = project(&fixture.app).await;

    let (status, answer) = call(&fixture.app, MEMBER_TOKEN, "delete_project", json!({ "id": project_id })).await;
    let (_, projects) = call(&fixture.app, ADMIN_TOKEN, "projects", json!({ "include_archived": false })).await;

    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(
        answer,
        json!({ "error": { "kind": "forbidden", "message": "Only an admin can use 'delete_project'." } })
    );
    assert_eq!(projects["ok"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn should_let_an_admin_use_a_method_reserved_for_admins() {
    let fixture = fixture();
    let project_id = project(&fixture.app).await;

    let (status, _) = call(&fixture.app, ADMIN_TOKEN, "delete_project", json!({ "id": project_id })).await;
    let (_, projects) = call(&fixture.app, ADMIN_TOKEN, "projects", json!({ "include_archived": false })).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(projects["ok"], json!([]));
}

#[tokio::test]
async fn should_answer_bad_request_for_an_unknown_method() {
    let fixture = fixture();

    let (status, answer) = call(&fixture.app, ADMIN_TOKEN, "drop_everything", json!({})).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        answer,
        json!({ "error": { "kind": "bad_call", "message": "Unknown store method 'drop_everything'." } })
    );
}

#[tokio::test]
async fn should_answer_unprocessable_for_input_the_store_refuses() {
    let fixture = fixture();

    let (status, answer) = call(&fixture.app, ADMIN_TOKEN, "create_project", json!({ "name": "  " })).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(answer["error"]["kind"], "invalid_input");
}

#[tokio::test]
async fn should_answer_not_found_for_a_missing_task() {
    let fixture = fixture();

    let (status, answer) = call(&fixture.app, ADMIN_TOKEN, "archive_task", json!({ "id": "missing" })).await;

    assert_eq!(status, StatusCode::NOT_FOUND, "{answer}");
    assert_eq!(answer["error"]["kind"], "not_found");
}

#[tokio::test]
async fn should_answer_bad_request_for_a_body_that_is_not_json() {
    let fixture = fixture();
    let request = Request::post(format!("/u/{ADMIN_TOKEN}/api/call/projects"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from("{not json"))
        .unwrap();

    let (status, _, _) = send(&fixture.app, request).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn should_compress_large_assets_for_browsers_that_accept_gzip() {
    let fixture = fixture();
    let request = Request::get("/assets/app.wasm").header(header::ACCEPT_ENCODING, "gzip").body(Body::empty()).unwrap();

    let (status, headers, body) = send(&fixture.app, request).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_ENCODING], "gzip");
    assert!(body.len() < 4096, "{} bytes", body.len());
}

#[tokio::test]
async fn should_list_the_team_by_name_and_role_without_tokens() {
    let fixture = fixture();

    let (status, _, body) = get(&fixture.app, &format!("/u/{MEMBER_TOKEN}/api/team")).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap(),
        json!({ "ok": [{ "name": "Ada", "role": "admin" }, { "name": "Grace", "role": "member" }] })
    );
}

async fn todo_task(app: &Router) -> Value {
    let project_id = project(app).await;
    let lane_id = first_lane(app, &project_id).await;
    let (_, created) =
        call(app, ADMIN_TOKEN, "create_task", json!({ "lane_id": lane_id, "title": "Reset printer", "at_top": false }))
            .await;
    created["ok"].clone()
}

#[tokio::test]
async fn should_let_a_member_read_task_activity() {
    let fixture = fixture();
    let task = todo_task(&fixture.app).await;

    let (status, answer) =
        call(&fixture.app, MEMBER_TOKEN, "task_activity", json!({ "project_id": task["project_id"] })).await;

    assert_eq!(status, StatusCode::OK, "{answer}");
    assert!(answer["ok"][task["id"].as_str().unwrap()].is_number(), "{answer}");
}

#[tokio::test]
async fn should_let_a_member_assign_a_teammate() {
    let fixture = fixture();
    let task = todo_task(&fixture.app).await;

    let (status, assigned) =
        call(&fixture.app, MEMBER_TOKEN, "set_task_assignee", json!({ "id": task["id"], "assignee": "Ada" })).await;
    let (_, history) = call(&fixture.app, MEMBER_TOKEN, "task_history", json!({ "task_id": task["id"] })).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(assigned["ok"]["assignee"], "Ada");
    assert_eq!(history["ok"][0]["field"], "assignee");
    assert_eq!(history["ok"][0]["actor"], "Grace");
}

#[tokio::test]
async fn should_let_a_member_unassign_a_task() {
    let fixture = fixture();
    let task = todo_task(&fixture.app).await;
    call(&fixture.app, MEMBER_TOKEN, "set_task_assignee", json!({ "id": task["id"], "assignee": "Grace" })).await;

    let (status, cleared) =
        call(&fixture.app, MEMBER_TOKEN, "set_task_assignee", json!({ "id": task["id"], "assignee": "" })).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(cleared["ok"]["assignee"], "");
}

#[tokio::test]
async fn should_refuse_an_assignee_who_is_not_on_the_team() {
    let fixture = fixture();
    let task = todo_task(&fixture.app).await;

    let (status, answer) =
        call(&fixture.app, ADMIN_TOKEN, "set_task_assignee", json!({ "id": task["id"], "assignee": "Bob" })).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        answer,
        json!({ "error": { "kind": "invalid_input", "message": "'Bob' is not on the team. Pick one of: Ada, Grace." } })
    );
}

#[tokio::test]
async fn should_refuse_an_assignee_that_is_not_text() {
    let fixture = fixture();
    let task = todo_task(&fixture.app).await;

    let (status, answer) =
        call(&fixture.app, ADMIN_TOKEN, "set_task_assignee", json!({ "id": task["id"], "assignee": 7 })).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(answer["error"]["kind"], "bad_call");
}

#[tokio::test]
async fn should_let_an_admin_set_project_people_from_the_team_only() {
    let fixture = fixture();
    let task = todo_task(&fixture.app).await;
    let project = task["project_id"].clone();

    let (status, people) = call(
        &fixture.app,
        ADMIN_TOKEN,
        "set_project_people",
        json!({ "project_id": project, "lead": "Ada", "members": ["Grace"] }),
    )
    .await;
    let (_, listed) = call(&fixture.app, MEMBER_TOKEN, "project_people", json!({})).await;
    let (refused, answer) = call(
        &fixture.app,
        ADMIN_TOKEN,
        "set_project_people",
        json!({ "project_id": project, "lead": "Ada", "members": ["Bob"] }),
    )
    .await;
    let (forbidden, _) = call(
        &fixture.app,
        MEMBER_TOKEN,
        "set_project_people",
        json!({ "project_id": project, "lead": "Grace", "members": [] }),
    )
    .await;

    assert_eq!(status, StatusCode::OK, "{people}");
    assert_eq!(listed["ok"], people["ok"]);
    assert_eq!(refused, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(answer["error"]["message"], "'Bob' is not on the team. Pick one of: Ada, Grace.");
    assert_eq!(forbidden, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn should_let_an_admin_rename_someone_everywhere_and_keep_their_link() {
    let fixture = fixture_with(true);
    let task = todo_task(&fixture.app).await;
    call(&fixture.app, MEMBER_TOKEN, "set_task_assignee", json!({ "id": task["id"], "assignee": "Grace" })).await;

    let (status, answer) =
        call(&fixture.app, ADMIN_TOKEN, "rename_person", json!({ "name": "Grace", "new_name": " Grace Hopper " }))
            .await;
    let (_, _, me) = get(&fixture.app, &format!("/u/{MEMBER_TOKEN}/api/me")).await;
    let (_, team) = (0, get(&fixture.app, &format!("/u/{ADMIN_TOKEN}/api/team")).await.2);
    call(&fixture.app, MEMBER_TOKEN, "set_task_assignee", json!({ "id": task["id"], "assignee": "" })).await;
    let (_, tasks) = call(&fixture.app, ADMIN_TOKEN, "tasks", json!({ "project_id": task["project_id"] })).await;
    let (_, history) = call(&fixture.app, ADMIN_TOKEN, "task_history", json!({ "task_id": task["id"] })).await;

    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["ok"], json!({ "name": "Grace Hopper", "assigned": 1 }));
    assert_eq!(serde_json::from_slice::<Value>(&me).unwrap()["ok"]["name"], "Grace Hopper");
    assert!(String::from_utf8(team).unwrap().contains("Grace Hopper"));
    assert_eq!(tasks["ok"][0]["assignee"], "");
    // Newest first: her unassigning, made after the rename, then her assigning herself, renamed.
    let changes = history["ok"].as_array().unwrap();
    assert_eq!(
        (changes[0]["actor"].clone(), changes[0]["old_value"].clone()),
        (json!("Grace Hopper"), json!("Grace Hopper"))
    );
    assert_eq!(
        (changes[1]["actor"].clone(), changes[1]["new_value"].clone()),
        (json!("Grace Hopper"), json!("Grace Hopper"))
    );
    let names = std::fs::read_to_string(fixture._directory.path().join("people.json")).unwrap();
    assert!(names.contains("Grace Hopper") && !names.contains(MEMBER_TOKEN), "{names}");
}

#[tokio::test]
async fn should_refuse_a_rename_from_a_member_or_onto_someone_else() {
    let fixture = fixture_with(true);

    let (forbidden, _) =
        call(&fixture.app, MEMBER_TOKEN, "rename_person", json!({ "name": "Grace", "new_name": "G" })).await;
    let (taken, answer) =
        call(&fixture.app, ADMIN_TOKEN, "rename_person", json!({ "name": "Grace", "new_name": "ada" })).await;
    let (unknown, _) =
        call(&fixture.app, ADMIN_TOKEN, "rename_person", json!({ "name": "Bob", "new_name": "Rob" })).await;
    let (quoted, _) =
        call(&fixture.app, ADMIN_TOKEN, "rename_person", json!({ "name": "Grace", "new_name": "G \"H\"" })).await;

    assert_eq!(forbidden, StatusCode::FORBIDDEN);
    assert_eq!(taken, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(answer["error"]["message"], "'ada' is already someone's name on the team.");
    assert_eq!(unknown, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(quoted, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn should_refuse_a_rename_without_a_people_file() {
    let fixture = fixture();

    let (status, answer) =
        call(&fixture.app, ADMIN_TOKEN, "rename_person", json!({ "name": "Grace", "new_name": "G" })).await;
    let (_, _, me) = get(&fixture.app, &format!("/u/{MEMBER_TOKEN}/api/me")).await;

    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{answer}");
    assert_eq!(serde_json::from_slice::<Value>(&me).unwrap()["ok"]["name"], "Grace");
}

#[tokio::test]
async fn should_let_an_admin_set_a_members_level_and_show_it_on_their_next_visit() {
    let fixture = fixture_with(true);
    let me = |token: &'static str| {
        let app = fixture.app.clone();
        async move { serde_json::from_slice::<Value>(&get(&app, &format!("/u/{token}/api/me")).await.2).unwrap() }
    };
    assert_eq!(me(MEMBER_TOKEN).await["ok"]["level"], "basics");
    assert_eq!(me(ADMIN_TOKEN).await["ok"]["level"], "everyday");

    let (status, answer) =
        call(&fixture.app, ADMIN_TOKEN, "set_person_level", json!({ "name": "Grace", "level": "everyday" })).await;
    let (forbidden, _) =
        call(&fixture.app, MEMBER_TOKEN, "set_person_level", json!({ "name": "Grace", "level": "basics" })).await;
    let (admin, refused) =
        call(&fixture.app, ADMIN_TOKEN, "set_person_level", json!({ "name": "Ada", "level": "basics" })).await;
    let (unknown, _) =
        call(&fixture.app, ADMIN_TOKEN, "set_person_level", json!({ "name": "Grace", "level": "expert" })).await;
    call(&fixture.app, ADMIN_TOKEN, "rename_person", json!({ "name": "Grace", "new_name": "Grace Hopper" })).await;
    let team_for = |token: &'static str| {
        let app = fixture.app.clone();
        async move { serde_json::from_slice::<Value>(&get(&app, &format!("/u/{token}/api/team")).await.2).unwrap() }
    };

    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(forbidden, StatusCode::FORBIDDEN);
    assert_eq!(
        (admin, refused["error"]["message"].clone()),
        (StatusCode::UNPROCESSABLE_ENTITY, json!("Admins always see everything."))
    );
    assert_eq!(unknown, StatusCode::UNPROCESSABLE_ENTITY);
    // The rename carried the level along.
    assert_eq!(me(MEMBER_TOKEN).await["ok"]["level"], "everyday");
    assert_eq!(team_for(ADMIN_TOKEN).await["ok"][1]["level"], "everyday");
    assert!(team_for(MEMBER_TOKEN).await["ok"][1].get("level").is_none());
    let file = std::fs::read_to_string(fixture._directory.path().join("people.json")).unwrap();
    assert!(file.contains("{ \"name\": \"Grace Hopper\", \"level\": \"everyday\" }"), "{file}");
}

#[tokio::test]
async fn should_let_a_member_undo_a_change_but_not_back_to_someone_off_the_team() {
    let fixture = fixture();
    let task = todo_task(&fixture.app).await;
    call(&fixture.app, MEMBER_TOKEN, "set_task_assignee", json!({ "id": task["id"], "assignee": "Grace" })).await;
    let (_, history) = call(&fixture.app, MEMBER_TOKEN, "task_history", json!({ "task_id": task["id"] })).await;
    let seq = history["ok"][0]["seq"].clone();

    let (status, answer) =
        call(&fixture.app, MEMBER_TOKEN, "revert_change", json!({ "task_id": task["id"], "seq": seq })).await;

    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["ok"]["assignee"], "");
}

#[tokio::test]
async fn should_let_a_member_link_items_and_see_what_is_blocked() {
    let fixture = fixture();
    let first = todo_task(&fixture.app).await;
    let (_, second) = call(
        &fixture.app,
        ADMIN_TOKEN,
        "create_task",
        json!({ "lane_id": first["lane_id"], "title": "Order toner", "at_top": false }),
    )
    .await;
    let second = second["ok"].clone();

    let (status, link) = call(
        &fixture.app,
        MEMBER_TOKEN,
        "create_item_link",
        json!({ "source_item": first["id"], "kind": "blocks", "target_item": second["id"] }),
    )
    .await;
    let (_, blocked) =
        call(&fixture.app, MEMBER_TOKEN, "blocked_task_ids", json!({ "project_id": first["project_id"] })).await;

    assert_eq!(status, StatusCode::OK, "{link}");
    assert_eq!(blocked["ok"], json!([second["id"]]));
}

#[tokio::test]
async fn should_let_a_member_set_snooze_dismiss_and_clear_a_reminder_but_not_fire_them() {
    let fixture = fixture();
    let task = todo_task(&fixture.app).await;
    let set = json!({
        "task_id": task["id"], "remind_on": "2020-01-31", "person": "Grace", "note": "Renew",
        "action": "remind", "repeat_months": 0
    });

    let (status, reminder) = call(&fixture.app, MEMBER_TOKEN, "set_reminder", set).await;
    let (listed, all) = call(&fixture.app, MEMBER_TOKEN, "reminders", json!({})).await;
    let (forbidden, _) =
        call(&fixture.app, MEMBER_TOKEN, "fire_reminders", json!({ "today": "2020-03-01", "dry_run": false })).await;
    let (admin, fired) =
        call(&fixture.app, ADMIN_TOKEN, "fire_reminders", json!({ "today": "2020-03-01", "dry_run": false })).await;
    let (snoozed, _) =
        call(&fixture.app, MEMBER_TOKEN, "snooze_reminder", json!({ "task_id": task["id"], "until": "2020-03-08" }))
            .await;
    let (fired_again, _) =
        call(&fixture.app, ADMIN_TOKEN, "fire_reminders", json!({ "today": "2020-03-08", "dry_run": false })).await;
    let (dismissed, _) = call(&fixture.app, MEMBER_TOKEN, "dismiss_reminder", json!({ "task_id": task["id"] })).await;
    let (cleared, _) = call(&fixture.app, MEMBER_TOKEN, "clear_reminder", json!({ "task_id": task["id"] })).await;

    assert_eq!(status, StatusCode::OK, "{reminder}");
    assert_eq!((listed, all["ok"].as_array().unwrap().len()), (StatusCode::OK, 1));
    assert_eq!(forbidden, StatusCode::FORBIDDEN);
    assert_eq!((admin, fired["ok"].as_array().unwrap().len()), (StatusCode::OK, 1));
    assert_eq!([snoozed, fired_again, dismissed, cleared], [StatusCode::OK; 4]);
}

async fn task_with_reminder(fixture: &Fixture) -> Value {
    let task = todo_task(&fixture.app).await;
    let set = json!({
        "task_id": task["id"], "remind_on": "2030-01-31", "person": "Grace", "note": "",
        "action": "remind", "repeat_months": 0
    });
    let (status, answer) = call(&fixture.app, MEMBER_TOKEN, "set_reminder", set).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    task
}

#[tokio::test]
async fn should_let_a_member_add_and_delete_their_own_reminder_note() {
    let fixture = fixture();
    let task = task_with_reminder(&fixture).await;

    let (added, note) =
        call(&fixture.app, MEMBER_TOKEN, "add_reminder_note", json!({ "task_id": task["id"], "body": " Called " }))
            .await;
    let (deleted, _) =
        call(&fixture.app, MEMBER_TOKEN, "delete_reminder_note", json!({ "id": note["ok"]["id"] })).await;

    assert_eq!(added, StatusCode::OK, "{note}");
    assert_eq!((note["ok"]["author"].clone(), note["ok"]["body"].clone()), (json!("Grace"), json!("Called")));
    assert_eq!(deleted, StatusCode::OK);
}

#[tokio::test]
async fn should_not_let_a_member_delete_an_admins_reminder_note_whatever_the_client_says() {
    let fixture = fixture();
    let task = task_with_reminder(&fixture).await;
    let (_, note) =
        call(&fixture.app, ADMIN_TOKEN, "add_reminder_note", json!({ "task_id": task["id"], "body": "Mine" })).await;

    let (status, answer) =
        call(&fixture.app, MEMBER_TOKEN, "delete_reminder_note", json!({ "id": note["ok"]["id"], "any_author": true }))
            .await;
    let (_, all) = call(&fixture.app, MEMBER_TOKEN, "reminders", json!({})).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
    assert_eq!(answer["error"]["kind"], "invalid_input");
    assert_eq!(all["ok"][0]["notes"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn should_let_an_admin_delete_a_members_reminder_note_whatever_the_client_says() {
    let fixture = fixture();
    let task = task_with_reminder(&fixture).await;
    let (_, note) =
        call(&fixture.app, MEMBER_TOKEN, "add_reminder_note", json!({ "task_id": task["id"], "body": "Theirs" })).await;

    let (status, answer) =
        call(&fixture.app, ADMIN_TOKEN, "delete_reminder_note", json!({ "id": note["ok"]["id"], "any_author": false }))
            .await;
    let (_, all) = call(&fixture.app, ADMIN_TOKEN, "reminders", json!({})).await;

    assert_eq!(status, StatusCode::OK, "{answer}");
    assert!(all["ok"][0]["notes"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn should_carry_every_note_to_the_new_item_when_a_repeating_copy_fires_among_others() {
    let fixture = fixture();
    let first = todo_task(&fixture.app).await;
    let lane = first_lane(&fixture.app, first["project_id"].as_str().unwrap()).await;
    let (_, created) = call(
        &fixture.app,
        ADMIN_TOKEN,
        "create_task",
        json!({ "lane_id": lane, "title": "Renew cert", "at_top": false }),
    )
    .await;
    let second = created["ok"].clone();
    // Two copy reminders that repeat and are due in the same call; the earlier one fires first.
    for (task, on) in [(&first, "2020-01-15"), (&second, "2020-01-31")] {
        let set = json!({
            "task_id": task["id"], "remind_on": on, "person": "Grace", "note": "",
            "action": "copy", "repeat_months": 12
        });
        let (status, answer) = call(&fixture.app, MEMBER_TOKEN, "set_reminder", set).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
    }
    for (token, body) in [(MEMBER_TOKEN, "One"), (ADMIN_TOKEN, "Two")] {
        let arguments = json!({ "task_id": second["id"], "body": body });
        let (status, answer) = call(&fixture.app, token, "add_reminder_note", arguments).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
    }
    let (_, before) = call(&fixture.app, ADMIN_TOKEN, "reminders", json!({})).await;
    let notes_before = before["ok"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["task_id"] == second["id"])
        .map(|r| r["notes"].clone())
        .unwrap();
    assert_eq!(notes_before.as_array().unwrap().len(), 2);

    let (status, fired) =
        call(&fixture.app, ADMIN_TOKEN, "fire_reminders", json!({ "today": "2020-03-01", "dry_run": false })).await;
    assert_eq!(status, StatusCode::OK, "{fired}");
    let entries = fired["ok"].as_array().unwrap();
    assert_eq!(entries.len(), 2, "{fired}");
    let mine = entries.iter().find(|entry| entry["task_id"] == second["id"]).unwrap();
    let new_id = mine["new_task_id"].clone();
    assert!(new_id.is_string(), "{fired}");

    let (_, after) = call(&fixture.app, ADMIN_TOKEN, "reminders", json!({})).await;
    let all = after["ok"].as_array().unwrap();
    let moved = all.iter().find(|r| r["task_id"] == new_id).expect("the copy has the reminder");
    assert_eq!(moved["notes"], notes_before);
    assert!(all.iter().all(|r| r["task_id"] != second["id"]), "the old item has no reminder");
}

#[tokio::test]
async fn should_refuse_a_multi_line_or_overlong_reminder_note() {
    let fixture = fixture();
    let task = task_with_reminder(&fixture).await;

    for body in ["one\ntwo".to_string(), "x".repeat(501)] {
        let (status, answer) =
            call(&fixture.app, MEMBER_TOKEN, "add_reminder_note", json!({ "task_id": task["id"], "body": body })).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
    }
}

#[tokio::test]
async fn should_refuse_a_reminder_for_someone_who_is_not_on_the_team() {
    let fixture = fixture();
    let task = todo_task(&fixture.app).await;
    let reminder = |person: Value, remind_on: &str| {
        json!({
            "task_id": task["id"], "remind_on": remind_on, "person": person, "note": "",
            "action": "remind", "repeat_months": 0
        })
    };

    let (status, answer) = call(&fixture.app, MEMBER_TOKEN, "set_reminder", reminder(json!("Bob"), "2027-12-01")).await;
    let (empty, _) = call(&fixture.app, MEMBER_TOKEN, "set_reminder", reminder(json!(""), "2027-12-01")).await;
    let (bad_date, _) = call(&fixture.app, MEMBER_TOKEN, "set_reminder", reminder(json!("Ada"), "2020-02-30")).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(answer["error"]["kind"], "invalid_input");
    assert!(answer["error"]["message"].as_str().unwrap().contains("Ada, Grace"), "{answer}");
    assert_eq!((empty, bad_date), (StatusCode::UNPROCESSABLE_ENTITY, StatusCode::UNPROCESSABLE_ENTITY));
}
