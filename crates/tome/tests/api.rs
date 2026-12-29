//! API integration tests against a temp jj repo built from tests/fixtures/graph.

mod common;

use std::path::Path;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use tower::ServiceExt;

fn app(dir: &Path) -> axum::Router {
    app_on(dir, 24)
}

/// The app with "today" pinned to 2026-12-`day`.
fn app_on(dir: &Path, day: u32) -> axum::Router {
    let mut state = tome::AppState::open(dir).unwrap();
    state.today_override = chrono::NaiveDate::from_ymd_opt(2026, 12, day);
    tome::router(Arc::new(state))
}

async fn get_json(app: &axum::Router, uri: &str) -> serde_json::Value {
    let (status, body) = get(app.clone(), uri).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "{uri}: {}",
        String::from_utf8_lossy(&body)
    );
    serde_json::from_slice(&body).unwrap()
}

async fn put(
    app: &axum::Router,
    uri: &str,
    body: serde_json::Value,
) -> (StatusCode, serde_json::Value) {
    let resp = app
        .clone()
        .oneshot(
            Request::put(uri)
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = resp.status();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null),
    )
}

/// Saves `content` for page `name` on top of `base`; expects 200.
async fn save(
    app: &axum::Router,
    name: &str,
    content: &str,
    base: &serde_json::Value,
) -> serde_json::Value {
    let (status, body) = put(
        app,
        &format!("/api/pages/{name}"),
        serde_json::json!({ "content": content, "base_version": base }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body
}

async fn get(app: axum::Router, uri: &str) -> (StatusCode, Vec<u8>) {
    let resp = app
        .oneshot(Request::get(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = resp.status();
    (
        status,
        resp.into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
}

#[tokio::test]
async fn health() {
    let dir = common::fixture_repo();
    let (status, body) = get(app(dir.path()), "/api/health").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, br#"{"status":"ok"}"#);
}

#[tokio::test]
async fn lists_pages() {
    let dir = common::fixture_repo();
    let (status, body) = get(app(dir.path()), "/api/pages").await;
    assert_eq!(status, StatusCode::OK);
    let pages: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let titles: Vec<&str> = pages
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["title"].as_str().unwrap())
        .collect();
    assert_eq!(
        titles,
        [
            "Books/Fiction",
            "Build a treehouse",
            "Fix bike",
            "Paint the fence",
            "Plan trip",
            "Project Alpha",
            "Q&A",
            "Renew passport",
            "Tax return",
            "Write report",
            "2026/12/11",
            "2026/12/20",
            "2026/12/24"
        ]
    );
}

#[tokio::test]
async fn unknown_api_route_is_404() {
    let dir = common::fixture_repo();
    let (status, _) = get(app(dir.path()), "/api/nope").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn views_a_page_with_backlinks() {
    let dir = common::fixture_repo();
    let (status, body) = get(app(dir.path()), "/api/pages/project%20alpha").await;
    assert_eq!(status, StatusCode::OK);
    let page: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(page["title"], "Project Alpha");
    assert_eq!(page["path"], "pages/Project Alpha.md");
    assert_eq!(page["aliases"], serde_json::json!(["Alpha"]));
    assert!(page["content"].as_str().unwrap().contains("- Goals"));
    let sources: Vec<&str> = page["backlinks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["title"].as_str().unwrap())
        .collect();
    assert_eq!(sources, ["2026/12/24", "2026/12/20"]);
}

#[tokio::test]
async fn namespaced_and_journal_names_in_the_path() {
    let dir = common::fixture_repo();
    let (status, body) = get(app(dir.path()), "/api/pages/Books%2FFiction").await;
    assert_eq!(status, StatusCode::OK);
    let page: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(page["title"], "Books/Fiction");

    // A raw slash works too (wildcard route).
    let (_, body) = get(app(dir.path()), "/api/pages/2026/12/20").await;
    let page: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(page["kind"], "journal");
    assert_eq!(page["backlinks"][0]["title"], "Books/Fiction");
}

#[tokio::test]
async fn missing_page_has_backlinks_but_no_file() {
    let dir = common::fixture_repo();
    let (status, body) = get(app(dir.path()), "/api/pages/Deep%20Work").await;
    assert_eq!(status, StatusCode::OK);
    let page: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(page["path"], serde_json::Value::Null);
    assert_eq!(page["content"], "");
    assert_eq!(page["backlinks"][0]["title"], "2026/12/24");
}

#[tokio::test]
async fn file_read_errors_become_500_json() {
    let dir = common::fixture_repo();
    let app = app(dir.path());
    std::fs::remove_file(dir.path().join("pages/Q%26A.md")).unwrap();
    let (status, body) = get(app, "/api/pages/Q%26A").await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert!(
        body["error"]
            .as_str()
            .unwrap()
            .starts_with("failed to read pages/Q%26A.md")
    );
}

#[tokio::test]
async fn lists_names_that_open_a_task() {
    let dir = common::fixture_repo();
    let (status, body) = get(app(dir.path()), "/api/task-names").await;
    assert_eq!(status, StatusCode::OK);
    let names: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        names,
        serde_json::json!({
            "build a treehouse": "spark",
            "buy gifts": "task",
            "fix bike": "task",
            "paint the fence": "task",
            "plan trip": "task",
            "presents": "task",
            "renew passport": "task",
            "tax return": "task",
            "write report": "task",
        })
    );
}

#[tokio::test]
async fn lists_names_without_a_page() {
    let dir = common::fixture_repo();
    let app = app(dir.path());
    let names = get_json(&app, "/api/unwritten").await;
    let expected = serde_json::json!(["Bob", "City Hall", "Deep Work", "project", "reading"]);
    assert_eq!(names, expected);

    // Follows edits: a new name, and one that gets its page.
    for (page, content) in [("Notes", "- About #[[Big Idea]]\n"), ("Bob", "- Hi\n")] {
        let url = format!("/api/pages/{page}");
        let version = get_json(&app, &url).await["version"].clone();
        save(&app, page, content, &version).await;
    }
    let names = get_json(&app, "/api/unwritten").await;
    let expected = serde_json::json!(["Big Idea", "City Hall", "Deep Work", "project", "reading"]);
    assert_eq!(names, expected);
}

#[tokio::test]
async fn lists_open_tasks_split_by_attention() {
    let dir = common::fixture_repo();
    let (status, body) = get(app(dir.path()), "/api/tasks").await;
    assert_eq!(status, StatusCode::OK);
    let tasks: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let titles = |key: &str| -> Vec<String> {
        tasks[key]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["title"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(
        titles("attention"),
        ["Renew passport", "Fix bike", "Tax return"]
    );
    assert_eq!(titles("waiting"), ["Write report", "Plan trip"]);
    assert_eq!(titles("blocked"), ["Paint the fence"]);
    assert_eq!(titles("sparks"), ["Build a treehouse"]);
    // The treehouse waits for the fence, which waits for Bob.
    assert_eq!(tasks["blocked"][0]["blocks"], 1);
    assert_eq!(tasks["sparks"][0]["blocks"], 0);
    assert_eq!(
        tasks["blocked"][0]["task"]["blocker"],
        "[[Bob]] still has the ladder"
    );
    assert_eq!(
        tasks["attention"][0]["task"]["reasons"],
        serde_json::json!(["deadline_passed"])
    );
    assert_eq!(tasks["waiting"][0]["task"]["days_left"], 0);
}

#[tokio::test]
async fn lists_the_most_recent_open_todos() {
    let dir = common::fixture_repo();
    let app = app(dir.path());
    let before = get_json(&app, "/api/todos?limit=100").await;
    let total = before["total"].as_u64().unwrap();
    let journal = before["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["title"] == "2026/12/24")
        .unwrap();
    assert_eq!(journal["blocks"].as_array().unwrap().len(), 2);
    assert!(!before.to_string().contains("DONE"));

    // A later journal comes first. What's nested says where it is.
    let version = get_json(&app, "/api/today").await["version"].clone();
    let content = "- Trip\n\t- TODO pack\n- DONE book\n- LATER read\n";
    save(&app, "2099%2F01%2F01", content, &version).await;
    let list = get_json(&app, "/api/todos?limit=1").await;
    assert_eq!(list["total"], total + 2);
    assert_eq!(list["groups"].as_array().unwrap().len(), 1);
    let blocks = &list["groups"][0]["blocks"];
    assert_eq!(list["groups"][0]["title"], "2099/01/01");
    assert_eq!(blocks.as_array().unwrap().len(), 1);
    assert_eq!(blocks[0]["text"], "TODO pack");
    assert_eq!(blocks[0]["breadcrumbs"], serde_json::json!(["Trip"]));

    // Pages have a date too, from their last edit.
    save(&app, "Errands", "- TODO shop\n", &version).await;
    let list = get_json(&app, "/api/todos?limit=100").await;
    assert_eq!(list["groups"][0]["title"], "2099/01/01");
    assert!(list.to_string().contains("TODO shop"));

    let (status, _) = get(app, "/api/todos").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn done_task_page_opens_from_done_dir() {
    let dir = common::fixture_repo();
    let (status, body) = get(app(dir.path()), "/api/pages/Buy%20gifts").await;
    assert_eq!(status, StatusCode::OK);
    let page: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(page["path"], "done/Buy gifts.md");
    assert_eq!(page["task"]["state"], "done");
}

#[test]
fn real_clock_is_used_without_override() {
    let dir = common::fixture_repo();
    let state = tome::AppState::open(dir.path()).unwrap();
    assert_eq!(state.today(), chrono::Local::now().date_naive());
}

#[tokio::test]
async fn pages_carry_the_version_they_were_read_at() {
    let dir = common::fixture_repo();
    let page = get_json(&app(dir.path()), "/api/pages/Q%26A").await;
    let version = page["version"].as_str().unwrap();
    assert_eq!(version.len(), 40);
    assert!(version.chars().all(|c| c.is_ascii_hexdigit()));
}

#[tokio::test]
async fn saves_an_unchanged_file_as_is_and_updates_the_index() {
    let dir = common::fixture_repo();
    let app = app(dir.path());
    let page = get_json(&app, "/api/pages/Project%20Alpha").await;
    let content = page["content"]
        .as_str()
        .unwrap()
        .replace("- Goals", "- Goals, see [[Deep Work]]");

    let result = save(&app, "Project%20Alpha", &content, &page["version"]).await;
    assert_eq!(result["content"], content.as_str());
    assert_eq!(result["path"], "pages/Project Alpha.md");
    assert_eq!(result["merged"], false);
    assert_eq!(result["conflict"], false);
    assert_ne!(result["version"], page["version"]);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("pages/Project Alpha.md")).unwrap(),
        content
    );

    // Backlinks reflect the write right away.
    let deep = get_json(&app, "/api/pages/Deep%20Work").await;
    let sources: Vec<_> = deep["backlinks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["title"].clone())
        .collect();
    assert!(sources.contains(&"Project Alpha".into()), "{sources:?}");
    assert_eq!(deep["version"], result["version"]);

    // A second save on top of the first one's version is again a plain write.
    let again = save(&app, "Project%20Alpha", "- replaced\n", &result["version"]).await;
    assert_eq!(again["merged"], false);
}

#[tokio::test]
async fn stale_edits_are_merged_with_changes_made_since() {
    let dir = common::fixture_repo();
    let app = app(dir.path());
    let page = get_json(&app, "/api/pages/2026%2F12%2F24").await;
    let original = page["content"].as_str().unwrap().to_owned();

    // Someone else (another device, or an editor) appends a block.
    let file = dir.path().join("journals/2026_12_24.md");
    std::fs::write(&file, format!("{original}- added elsewhere\n")).unwrap();

    // Our edit, based on the old version, changes the first block.
    let ours = original.replace("- Morning notes", "- Morning notes, edited");
    let result = save(&app, "2026%2F12%2F24", &ours, &page["version"]).await;
    assert_eq!(result["merged"], true);
    assert_eq!(result["conflict"], false);
    let merged = format!("{ours}- added elsewhere\n");
    assert_eq!(result["content"], merged.as_str());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), merged);
}

#[tokio::test]
async fn overlapping_stale_edits_leave_conflict_markers() {
    let dir = common::fixture_repo();
    let app = app(dir.path());
    let page = get_json(&app, "/api/pages/Q%26A").await;
    let file = dir.path().join("pages/Q%26A.md");
    let original = page["content"].as_str().unwrap().to_owned();
    std::fs::write(&file, original.replace("# Questions", "# Their questions")).unwrap();

    let ours = original.replace("# Questions", "# My questions");
    let result = save(&app, "Q%26A", &ours, &page["version"]).await;
    assert_eq!(result["merged"], true);
    assert_eq!(result["conflict"], true);
    let content = result["content"].as_str().unwrap();
    assert!(
        content.starts_with(
            "<<<<<<< your edit\n# My questions\n=======\n# Their questions\n>>>>>>> saved version\n"
        ),
        "{content}"
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), content);
}

#[tokio::test]
async fn stale_edits_of_the_same_spot_are_all_kept() {
    let dir = common::fixture_repo();
    let app = app(dir.path());
    let page = get_json(&app, "/api/pages/2026%2F12%2F24").await;
    let original = page["content"].as_str().unwrap();
    let add = async |text: &str| {
        let ours = format!("{original}- {text}\n");
        save(&app, "2026%2F12%2F24", &ours, &page["version"]).await
    };
    add("from the phone").await;
    let result = add("from the laptop").await;
    assert_eq!(result["merged"], true);
    assert_eq!(result["conflict"], false);
    let both = format!("{original}- from the phone\n- from the laptop\n");
    assert_eq!(result["content"], both);

    // The same words: both versions, and it says so.
    let edit = async |text: &str| {
        let ours = both.replace("from the phone", text);
        save(&app, "2026%2F12%2F24", &ours, &result["version"]).await
    };
    edit("from the train").await;
    let result = edit("from the bus").await;
    assert_eq!(result["conflict"], true);
    let content = result["content"].as_str().unwrap();
    assert!(
        content.ends_with("- from the train\n- from the bus\n- from the laptop\n"),
        "{content}"
    );
}

#[tokio::test]
async fn an_edit_can_start_from_text_that_was_never_a_file() {
    let dir = common::fixture_repo();
    let app = app(dir.path());
    let page = get_json(&app, "/api/pages/Q%26A").await;
    let file = dir.path().join("pages/Q%26A.md");
    std::fs::write(&file, "- mine\n- elsewhere\n").unwrap();
    // The client has sent "- mine", and doesn't show the merged file yet.
    let body = serde_json::json!({
        "content": "- mine, longer\n",
        "base_version": page["version"],
        "base_content": "- mine\n",
    });
    let (status, result) = put(&app, "/api/pages/Q%26A", body).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(result["content"], "- mine, longer\n- elsewhere\n");
    assert_eq!(result["conflict"], false);
}

#[tokio::test]
async fn editing_a_missing_page_creates_its_file() {
    let dir = common::fixture_repo();
    let app = app(dir.path());
    let page = get_json(&app, "/api/pages/Deep%20Work").await;
    assert_eq!(page["path"], serde_json::Value::Null);

    // Visiting and leaving it empty doesn't create a file.
    let empty = save(&app, "Deep%20Work", "  \n", &page["version"]).await;
    assert_eq!(empty["path"], serde_json::Value::Null);
    assert!(!dir.path().join("pages/Deep Work.md").exists());

    let result = save(
        &app,
        "Deep%20Work",
        "- focus on [[Books/Fiction]]\n",
        &page["version"],
    )
    .await;
    assert_eq!(result["path"], "pages/Deep Work.md");
    assert_eq!(result["merged"], false);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("pages/Deep Work.md")).unwrap(),
        "- focus on [[Books/Fiction]]\n"
    );
    let pages = get_json(&app, "/api/pages").await;
    assert!(
        pages
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["title"] == "Deep Work")
    );
    let books = get_json(&app, "/api/pages/Books%2FFiction").await;
    assert!(
        books["backlinks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|g| g["title"] == "Deep Work")
    );
}

#[tokio::test]
async fn todays_journal_is_created_on_first_write() {
    let dir = common::fixture_repo();
    let existing = get_json(&app(dir.path()), "/api/journals/today").await;
    assert_eq!(existing["title"], "2026/12/24");
    assert_eq!(existing["path"], "journals/2026_12_24.md");

    let app = app_on(dir.path(), 25);
    let today = get_json(&app, "/api/journals/today").await;
    assert_eq!(today["title"], "2026/12/25");
    assert_eq!(today["kind"], "journal");
    assert_eq!(today["journal_date"], "2026-12-25");
    assert_eq!(today["path"], serde_json::Value::Null);

    let result = save(&app, "2026/12/25", "- merry\n", &today["version"]).await;
    assert_eq!(result["path"], "journals/2026_12_25.md");
    let page = get_json(&app, "/api/journals/today").await;
    assert_eq!(page["content"], "- merry\n");
    assert_eq!(page["path"], "journals/2026_12_25.md");
}

#[tokio::test]
async fn saves_return_the_task_banner_for_the_new_content() {
    let dir = common::fixture_repo();
    let app = app(dir.path());
    let page = get_json(&app, "/api/pages/Plan%20trip").await;
    assert_eq!(page["task"]["state"], "waiting");

    // Dropping the next step makes the task need attention.
    let content = page["content"]
        .as_str()
        .unwrap()
        .replace("next:: Wait for [[Bob]] to confirm dates\n", "");
    let result = save(&app, "Plan%20trip", &content, &page["version"]).await;
    assert_eq!(result["task"]["state"], "attention");
    assert_eq!(
        result["task"]["reasons"],
        serde_json::json!(["no_next_step"])
    );
    assert_eq!(result["task"]["days_left"], 17);
    let tasks = get_json(&app, "/api/tasks").await;
    assert!(
        tasks["attention"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["title"] == "Plan trip")
    );

    // No longer a task.
    let page = get_json(&app, "/api/pages/Plan%20trip").await;
    let result = save(&app, "Plan%20trip", "- just notes\n", &page["version"]).await;
    assert_eq!(result["task"], serde_json::Value::Null);
}

#[tokio::test]
async fn journal_day_colors_and_today() {
    let dir = common::fixture_repo();
    let app = app(dir.path());
    let today = get_json(&app, "/api/today").await;
    assert_eq!(today["date"], "2026-12-24");
    // For offline use: the version now, and journal titles from yesterday to a month ahead.
    assert_eq!(today["version"].as_str().unwrap().len(), 40);
    let journals = today["journals"].as_array().unwrap();
    assert_eq!(journals.len(), 33);
    assert_eq!(
        journals[0],
        serde_json::json!({"date": "2026-12-23", "title": "2026/12/23"})
    );
    assert_eq!(
        journals[32],
        serde_json::json!({"date": "2027-01-24", "title": "2027/01/24"})
    );
    assert!(today["timezone"].is_null() || today["timezone"].is_string());

    let pages = get_json(&app, "/api/pages").await;
    let color = |title: &str| {
        pages
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["title"] == title)
            .unwrap()["color"]
            .clone()
    };
    assert_eq!(color("2026/12/11"), "#d97706");
    assert_eq!(color("2026/12/20"), serde_json::Value::Null);

    // Saves return the new color, and the page list follows.
    let page = get_json(&app, "/api/pages/2026%2F12%2F20").await;
    assert_eq!(page["color"], serde_json::Value::Null);
    let content = format!("color:: teal\n\n{}", page["content"].as_str().unwrap());
    let result = save(&app, "2026%2F12%2F20", &content, &page["version"]).await;
    assert_eq!(result["color"], "teal");
    let page = get_json(&app, "/api/pages/2026%2F12%2F20").await;
    assert_eq!(page["color"], "teal");
    let result = save(
        &app,
        "Q%26A",
        "color:: teal\n",
        &get_json(&app, "/api/pages/Q%26A").await["version"],
    )
    .await;
    assert_eq!(result["color"], serde_json::Value::Null);
}

#[tokio::test]
async fn pages_list_their_last_edit_and_latest_journal_mention() {
    let dir = common::fixture_repo();
    let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
    std::fs::File::options()
        .write(true)
        .open(dir.path().join("pages/Q%26A.md"))
        .unwrap()
        .set_modified(old)
        .unwrap();
    let app = app(dir.path());
    let pages = get_json(&app, "/api/pages").await;
    let find = |pages: &serde_json::Value, title: &str| {
        pages
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["title"] == title)
            .unwrap()
            .clone()
    };
    // Mentioned (via its alias Alpha) in the 24th's journal.
    assert_eq!(find(&pages, "Project Alpha")["mentioned"], "2026-12-24");
    assert_eq!(find(&pages, "Q&A")["mentioned"], serde_json::Value::Null);
    assert_eq!(find(&pages, "Q&A")["edited"], 1_000_000_000);

    // A save makes it the latest edit.
    let page = get_json(&app, "/api/pages/Q%26A").await;
    save(&app, "Q%26A", "- changed\n", &page["version"]).await;
    let pages = get_json(&app, "/api/pages").await;
    assert!(find(&pages, "Q&A")["edited"].as_i64().unwrap() > 1_000_000_000);
}

#[tokio::test]
async fn done_pages_are_edited_in_place_and_stay_unindexed() {
    let dir = common::fixture_repo();
    let app = app(dir.path());
    let page = get_json(&app, "/api/pages/Buy%20gifts").await;
    let content = format!("{}- one more\n", page["content"].as_str().unwrap());
    let result = save(&app, "Buy%20gifts", &content, &page["version"]).await;
    assert_eq!(result["path"], "done/Buy gifts.md");
    assert_eq!(result["task"]["state"], "done");
    let pages = get_json(&app, "/api/pages").await;
    assert!(
        !pages
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["title"] == "Buy gifts")
    );
}

async fn mark_done(app: &axum::Router, name: &str) -> (StatusCode, serde_json::Value) {
    put(app, &format!("/api/done/{name}"), serde_json::Value::Null).await
}

#[tokio::test]
async fn marking_a_task_done_moves_it_and_keeps_its_links() {
    let dir = common::fixture_repo();
    let app = app(dir.path());
    let v = get_json(&app, "/api/pages/Plan%20trip").await["version"].clone();
    let content = "alias:: Holiday\ntype:: task\n\n- one\n- two\n- three\n";
    let v = save(&app, "Plan%20trip", content, &v).await["version"].clone();
    let v = save(&app, "Notes", "- [[Plan trip]]\n- [[Holiday]]\n", &v).await["version"].clone();

    // By alias, too.
    let (status, page) = mark_done(&app, "Holiday").await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page["path"], "done/Plan trip.md");
    assert_eq!(page["task"]["state"], "done");
    assert_eq!(page["content"], content);
    assert_eq!(page["backlinks"][0]["blocks"].as_array().unwrap().len(), 2);
    assert!(!dir.path().join("pages/Plan trip.md").exists());
    let moved = dir.path().join("done/Plan trip.md");
    assert_eq!(std::fs::read_to_string(&moved).unwrap(), content);

    // Without a restart: links open it, and it's off the lists.
    let by_alias = get_json(&app, "/api/pages/holiday").await;
    assert_eq!(by_alias["title"], "Plan trip");
    let tasks = get_json(&app, "/api/tasks").await.to_string();
    assert!(!tasks.contains("Plan trip"));
    let pages = get_json(&app, "/api/pages").await.to_string();
    assert!(!pages.contains("Plan trip"));
    let names = get_json(&app, "/api/task-names").await.to_string();
    assert!(names.contains("plan trip") && names.contains("holiday"));

    // Repeating it changes nothing.
    assert_eq!(mark_done(&app, "Plan%20trip").await.1["path"], page["path"]);

    // A device that had it open from before: its edits still merge.
    let first = save(&app, "Plan%20trip", &content.replace("one", "one!"), &v).await;
    assert_eq!(first["merged"], false);
    let second = save(&app, "Plan%20trip", &content.replace("three", "three!"), &v).await;
    assert_eq!(second["conflict"], false);
    assert_eq!(second["path"], "done/Plan trip.md");
    let merged = content.replace("one", "one!").replace("three", "three!");
    assert_eq!(std::fs::read_to_string(&moved).unwrap(), merged);
}

#[tokio::test]
async fn refuses_to_mark_done_what_it_cannot() {
    let dir = common::fixture_repo();
    let write = |path: &str, content: &str| std::fs::write(dir.path().join(path), content).unwrap();
    write("pages/Buy gifts.md", "type:: task\n");
    write("pages/Clash.md", "type:: task\n");
    write("pages/Aliased.md", "alias:: clash\n");
    write("journals/2026_12_01.md", "type:: task\n");
    let app = app(dir.path());
    for (name, why) in [
        ("Q%26A", "Q&A isn't a task"),
        ("Nowhere", "Nowhere isn't a task"),
        ("2026/12/01", "2026/12/01 is a journal"),
        (
            "Buy%20gifts",
            "the page Buy gifts already goes by that name",
        ),
        ("Clash", "the page Aliased already goes by that name"),
    ] {
        let (status, body) = mark_done(&app, name).await;
        assert_eq!(status, StatusCode::CONFLICT, "{name}");
        assert_eq!(body["error"], why);
    }
    assert!(dir.path().join("pages/Buy gifts.md").exists());

    // The move itself fails: the task stays open.
    std::fs::rename(dir.path().join("done"), dir.path().join("old")).unwrap();
    write("done", "a file, not a dir");
    let (status, body) = mark_done(&app, "Plan%20trip").await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(
        body["error"],
        "moving pages/Plan trip.md to done/Plan trip.md"
    );
    let page = get_json(&app, "/api/pages/Plan%20trip").await;
    assert_eq!(page["task"]["state"], "waiting");
}

async fn reopen(app: &axum::Router, name: &str) -> (StatusCode, serde_json::Value) {
    put(app, &format!("/api/open/{name}"), serde_json::Value::Null).await
}

#[tokio::test]
async fn reopening_a_task_undoes_marking_it_done() {
    let dir = common::fixture_repo();
    let app = app(dir.path());
    let before = get_json(&app, "/api/tasks").await;
    let content = std::fs::read_to_string(dir.path().join("pages/Plan trip.md")).unwrap();
    let done = mark_done(&app, "Plan%20trip").await.1;

    let (status, page) = reopen(&app, "Plan%20trip").await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page["path"], "pages/Plan trip.md");
    assert_eq!(page["task"]["state"], "waiting");
    assert_eq!(page["content"], content);
    assert!(!dir.path().join("done/Plan trip.md").exists());
    assert_eq!(get_json(&app, "/api/tasks").await, before);
    // Repeating it changes nothing.
    assert_eq!(reopen(&app, "Plan%20trip").await.1["path"], page["path"]);

    // Edits from when it was done still merge.
    let v = &done["version"];
    let first = save(&app, "Plan%20trip", &format!("{content}- new\n"), v).await;
    assert_eq!(first["merged"], false);
    let other = content.replace("type:: task", "type:: Task");
    let second = save(&app, "Plan%20trip", &other, v).await;
    assert_eq!(
        (&second["merged"], &second["conflict"]),
        (&true.into(), &false.into())
    );
    assert_eq!(second["content"], format!("{other}- new\n"));

    // By alias; its links stay.
    let (_, gifts) = reopen(&app, "Presents").await;
    assert_eq!(gifts["path"], "pages/Buy gifts.md");
    assert_eq!(gifts["task"]["state"], "attention");
    assert_eq!(gifts["backlinks"][0]["title"], "2026/12/20");
}

#[tokio::test]
async fn refuses_to_reopen_what_it_cannot() {
    let dir = common::fixture_repo();
    let write = |path: &str, content: &str| std::fs::write(dir.path().join(path), content).unwrap();
    write("done/Clash.md", "alias:: Hidden\ntype:: task\n");
    write("pages/Other.md", "alias:: Clash\n");
    write("done/Plain.md", "- x\n");
    let app = app(dir.path());
    // Added by hand, after the pages were indexed.
    write("pages/Buy gifts.md", "- by hand\n");
    for (name, why) in [
        ("Plain", "Plain isn't a task"),
        ("Nowhere", "Nowhere isn't a task"),
        ("Hidden", "the page Other already goes by that name"),
        ("Buy%20gifts", "pages/Buy gifts.md already exists"),
    ] {
        let (status, body) = reopen(&app, name).await;
        assert_eq!(status, StatusCode::CONFLICT, "{name}");
        assert_eq!(body["error"], why);
    }
    let kept = std::fs::read_to_string(dir.path().join("pages/Buy gifts.md")).unwrap();
    assert_eq!(kept, "- by hand\n");
}

#[tokio::test]
async fn unknown_base_versions_are_rejected() {
    let dir = common::fixture_repo();
    let app = app(dir.path());
    let (status, body) = put(
        &app,
        "/api/pages/Q%26A",
        serde_json::json!({ "content": "x", "base_version": "0123456789abcdef0123456789abcdef01234567" }),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(
        body["error"]
            .as_str()
            .unwrap()
            .contains("unknown base version")
    );

    let (status, _) = put(
        &app,
        "/api/pages/Q%26A",
        serde_json::json!({ "content": "x" }),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn save_failures_are_500s() {
    let dir = common::fixture_repo();
    let app = app(dir.path());
    let version = get_json(&app, "/api/pages/Q%26A").await["version"].clone();
    let body = |content: &str| serde_json::json!({ "content": content, "base_version": version });

    // The page's file can't be read (it's a directory).
    std::fs::create_dir(dir.path().join("pages/Weird.md")).unwrap();
    let (status, err) = put(&app, "/api/pages/Weird", body("- x")).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(
        err["error"]
            .as_str()
            .unwrap()
            .starts_with("reading pages/Weird.md"),
        "{err}"
    );

    // The file can't be written.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let pages = dir.path().join("pages");
        std::fs::set_permissions(&pages, std::fs::Permissions::from_mode(0o555)).unwrap();
        let (status, err) = put(&app, "/api/pages/Brand%20new", body("- x")).await;
        std::fs::set_permissions(&pages, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert!(
            err["error"]
                .as_str()
                .unwrap()
                .starts_with("writing pages/Brand new.md"),
            "{err}"
        );
    }

    // jj itself fails.
    std::fs::remove_dir_all(dir.path().join(".jj")).unwrap();
    let (status, _) = put(&app, "/api/pages/Q%26A", body("- x")).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    let (status, _) = get(app.clone(), "/api/pages/Q%26A").await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    let (status, _) = get(app.clone(), "/api/journals/today").await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn done_dir_errors_fail_saves() {
    let dir = common::fixture_repo();
    let app = app(dir.path());
    let version = get_json(&app, "/api/pages/Q%26A").await["version"].clone();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let done = dir.path().join("done");
        std::fs::set_permissions(&done, std::fs::Permissions::from_mode(0o000)).unwrap();
        let (status, _) = put(
            &app,
            "/api/pages/Nowhere",
            serde_json::json!({ "content": "- x", "base_version": version }),
        )
        .await;
        std::fs::set_permissions(&done, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    }
}

/// The app with device approval on (`--approve-devices`).
fn guarded_app(dir: &Path) -> axum::Router {
    let mut state = tome::AppState::open(dir).unwrap();
    state.devices = Some(tome::devices::Devices::open(dir).unwrap());
    tome::router(Arc::new(state))
}

/// GETs `uri` with optional cookie and extra headers; returns status, the
/// device cookie set, and the JSON body (`Null` if not JSON).
async fn device_get(
    app: &axum::Router,
    uri: &str,
    cookie: Option<&str>,
    headers: &[(&str, &str)],
    peer: Option<std::net::SocketAddr>,
) -> (StatusCode, Option<String>, serde_json::Value) {
    let mut req = Request::get(uri);
    if let Some(c) = cookie {
        req = req.header("cookie", c);
    }
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    let mut req = req.body(Body::empty()).unwrap();
    if let Some(peer) = peer {
        req.extensions_mut()
            .insert(axum::extract::ConnectInfo(peer));
    }
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let set_cookie = resp
        .headers()
        .get("set-cookie")
        .map(|v| v.to_str().unwrap().to_owned());
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let json = serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null);
    (status, set_cookie, json)
}

/// Asks for a device token (`POST /api/device`), like the app does; returns
/// the status and the cookie set.
async fn ask_token(
    app: &axum::Router,
    cookie: Option<&str>,
    headers: &[(&str, &str)],
) -> (StatusCode, Option<String>) {
    let mut req = Request::post("/api/device").header("content-type", "application/json");
    if let Some(c) = cookie {
        req = req.header("cookie", c);
    }
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    let resp = app
        .clone()
        .oneshot(req.body(Body::from("{}")).unwrap())
        .await
        .unwrap();
    let set_cookie = resp.headers().get("set-cookie");
    (
        resp.status(),
        set_cookie.map(|v| v.to_str().unwrap().to_owned()),
    )
}

/// The cookie (`tracker_device=<token>`) of a new device.
async fn new_device(app: &axum::Router) -> String {
    cookie_pair(&ask_token(app, None, &[]).await.1.unwrap())
}

/// `tracker_device=<token>` from a Set-Cookie value.
fn cookie_pair(set_cookie: &str) -> String {
    set_cookie.split(';').next().unwrap().to_owned()
}

#[tokio::test]
async fn unapproved_devices_get_a_code_and_no_data() {
    let dir = common::fixture_repo();
    let app = guarded_app(dir.path());

    let (status, set_cookie) = ask_token(&app, None, &[]).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let set_cookie = set_cookie.unwrap();
    assert!(
        set_cookie.ends_with("; Path=/; Max-Age=34560000; HttpOnly; SameSite=Lax"),
        "{set_cookie}"
    );
    let cookie = cookie_pair(&set_cookie);
    assert_eq!(cookie.len(), "tracker_device=".len() + 64, "{cookie}");

    let (status, _, body) = device_get(&app, "/api/pages", Some(&cookie), &[], None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"], "device not allowed");
    let code = body["code"].as_str().unwrap().to_owned();
    assert_eq!(code.len(), 6);

    // The same device keeps its code; every protected route is closed.
    for uri in [
        "/api/pages",
        "/api/pages/Project%20Alpha",
        "/api/today",
        "/api/tasks",
        "/api/journals/today",
    ] {
        let (status, again, body) = device_get(&app, uri, Some(&cookie), &[], None).await;
        assert_eq!(
            (status, body["code"].as_str()),
            (StatusCode::FORBIDDEN, Some(code.as_str())),
            "{uri}"
        );
        assert_eq!(cookie_pair(&again.unwrap()), cookie);
    }
    // Health stays open, so the app can tell the server is up.
    let (status, set_cookie, _) = device_get(&app, "/api/health", None, &[], None).await;
    assert_eq!((status, set_cookie), (StatusCode::OK, None));
}

#[tokio::test]
async fn approved_devices_get_through_until_revoked() {
    let dir = common::fixture_repo();
    let app = guarded_app(dir.path());
    let cookie = new_device(&app).await;
    let (_, _, body) = device_get(&app, "/api/pages", Some(&cookie), &[], None).await;
    let code = body["code"].as_str().unwrap();

    let root = dir.path().canonicalize().unwrap();
    tome::devices::allow(&root, code, "Phone", chrono::Utc::now().timestamp()).unwrap();
    let (status, renewed, body) = device_get(&app, "/api/pages", Some(&cookie), &[], None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.as_array().is_some_and(|p| !p.is_empty()));
    assert_eq!(cookie_pair(&renewed.unwrap()), cookie);

    // Other cookies alongside, or a second Cookie header, are fine.
    let both = format!("theme=dark; {cookie}; x=1");
    let (status, ..) = device_get(&app, "/api/tasks", Some(&both), &[], None).await;
    assert_eq!(status, StatusCode::OK);

    tome::devices::revoke(&root, "Phone").unwrap();
    let (status, ..) = device_get(&app, "/api/pages", Some(&cookie), &[], None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn malformed_cookies_count_as_none() {
    let dir = common::fixture_repo();
    let app = guarded_app(dir.path());
    for bad in [
        "tracker_device=",
        "tracker_device=abc",
        "tracker_device",
        "other=1",
    ] {
        let (status, ..) = device_get(&app, "/api/pages", Some(bad), &[], None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{bad}");
        let fresh = cookie_pair(&ask_token(&app, Some(bad), &[]).await.1.unwrap());
        assert_ne!(fresh, bad);
        assert_eq!(fresh.len(), "tracker_device=".len() + 64);
    }
}

#[tokio::test]
async fn records_where_a_waiting_device_is_and_marks_https_cookies_secure() {
    let dir = common::fixture_repo();
    let app = guarded_app(dir.path());
    let root = dir.path().canonicalize().unwrap();
    let peer = "192.168.1.37:5555".parse().unwrap();

    let phone = new_device(&app).await;
    let agent = [("user-agent", "Phone browser")];
    let (_, renewed, _) = device_get(&app, "/api/pages", Some(&phone), &agent, Some(peer)).await;
    assert!(!renewed.unwrap().contains("Secure"));
    let proxied = [
        ("x-forwarded-for", "10.8.0.5, 127.0.0.1"),
        ("x-forwarded-proto", "https"),
    ];
    let set_cookie = ask_token(&app, None, &proxied).await.1.unwrap();
    assert!(set_cookie.ends_with("; Secure"));
    let other = cookie_pair(&set_cookie);
    let (_, renewed, _) = device_get(&app, "/api/pages", Some(&other), &proxied, Some(peer)).await;
    assert!(renewed.unwrap().ends_with("; Secure"));

    let mut out = Vec::new();
    tome::devices::list(&root, chrono::Utc::now().timestamp(), &mut out).unwrap();
    let out = String::from_utf8(out).unwrap();
    assert!(out.contains("  192.168.1.37  Phone browser"), "{out}");
    assert!(out.contains("  10.8.0.5  "), "{out}");
}

#[tokio::test]
async fn device_state_errors_are_500s() {
    let dir = common::fixture_repo();
    let app = guarded_app(dir.path());
    let state = dir.path().join(".jj/tome");
    std::fs::write(state.join("devices.json"), "not json").unwrap();
    let cookie = new_device(&app).await;
    let (status, _, body) = device_get(&app, "/api/pages", Some(&cookie), &[], None).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(
        body["error"].as_str().unwrap().contains("devices.json"),
        "{body}"
    );
}

/// Browsers sometimes leave the cookie out. Answering with a new token would
/// replace the approved one for good.
#[tokio::test]
async fn a_request_without_the_cookie_gets_no_new_token() {
    let dir = common::fixture_repo();
    let app = guarded_app(dir.path());
    let html = [("accept", "text/html")];
    for uri in ["/", "/today", "/manifest.webmanifest"] {
        let (_, set_cookie, _) = device_get(&app, uri, None, &html, None).await;
        assert_eq!(set_cookie, None, "{uri}");
    }
    let (status, set_cookie, body) = device_get(&app, "/api/pages", None, &[], None).await;
    assert_eq!((status, set_cookie), (StatusCode::UNAUTHORIZED, None));
    assert_eq!(body, serde_json::json!({ "error": "no device token" }));
    // Nothing waits for approval, as nothing could be approved.
    let pending = std::fs::read_to_string(dir.path().join(".jj/tome/pending.json")).unwrap();
    assert_eq!(pending.trim(), "[]");
}

#[tokio::test]
async fn a_token_is_only_handed_out_to_the_app_and_if_there_is_none() {
    let dir = common::fixture_repo();
    let app = guarded_app(dir.path());
    let cookie = new_device(&app).await;
    let again = ask_token(&app, Some(&cookie), &[]).await;
    assert_eq!(again, (StatusCode::NO_CONTENT, None));

    // A form on another site can post here, without the cookie, but not JSON.
    let form = Request::post("/api/device")
        .header("content-type", "application/x-www-form-urlencoded")
        .body(Body::from("a=b"))
        .unwrap();
    let resp = app.clone().oneshot(form).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert!(resp.headers().get("set-cookie").is_none());

    // Without approval on, there are no tokens.
    let open = ask_token(&app_on(dir.path(), 24), None, &[]).await;
    assert_eq!(open, (StatusCode::NO_CONTENT, None));
}

async fn search(app: &axum::Router, query: &str) -> serde_json::Value {
    get_json(app, &format!("/api/search?q={query}")).await
}

fn titles(results: &serde_json::Value) -> Vec<&str> {
    let pages = results["pages"].as_array().unwrap().iter();
    pages.map(|p| p["title"].as_str().unwrap()).collect()
}

#[tokio::test]
async fn search_finds_lines_in_pages_journals_and_done_tasks() {
    let dir = common::fixture_repo();
    let pages = dir.path().join("pages");
    std::fs::write(
        pages.join("Zoë.md"),
        "- first ÉCLAIR\r\n- none\n\t- an éclair: a.c\n- éclair\n- éclair\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("done/Old.md"), "- Éclair\n").unwrap();
    std::fs::write(dir.path().join("journals/2026_12_01.md"), "- éclair\n").unwrap();
    // Not pages.
    std::fs::write(dir.path().join("logseq/x.md"), "- éclair\n").unwrap();
    std::fs::write(pages.join("x.txt"), "éclair\n").unwrap();
    std::fs::create_dir(pages.join("sub")).unwrap();
    std::fs::write(pages.join("sub/x.md"), "- éclair\n").unwrap();
    let app = app(dir.path());

    let found = search(&app, "%20%C3%A9clair%0A").await;
    assert_eq!(titles(&found), ["Zoë", "2026/12/01", "Old"]);
    assert_eq!(found["more"], false);
    // The first three lines, raw.
    assert_eq!(
        found["pages"][0]["lines"],
        serde_json::json!([
            { "line": 1, "text": "- first ÉCLAIR" },
            { "line": 3, "text": "\t- an éclair: a.c" },
            { "line": 4, "text": "- éclair" },
        ])
    );

    // Not a pattern, and never an option.
    assert_eq!(titles(&search(&app, "a.c").await), ["Zoë"]);
    assert!(titles(&search(&app, "%C3%A9.lair").await).is_empty());
    assert!(titles(&search(&app, "--version").await).is_empty());
    assert!(titles(&search(&app, "%20").await).is_empty());
}

#[tokio::test]
async fn search_stops_after_ten_pages() {
    let dir = common::fixture_repo();
    for i in 0..10 {
        let file = dir.path().join(format!("pages/N{i}.md"));
        std::fs::write(file, "- needle\n- needle\n").unwrap();
    }
    let app = app(dir.path());
    let found = search(&app, "needle").await;
    assert_eq!((titles(&found).len(), &found["more"]), (10, &false.into()));
    std::fs::write(dir.path().join("journals/2026_12_01.md"), "- needle\n").unwrap();
    let found = search(&app, "needle").await;
    assert_eq!((titles(&found).len(), &found["more"]), (10, &true.into()));
}

#[tokio::test]
async fn search_without_readable_notes() {
    use std::os::unix::fs::PermissionsExt;
    let dir = common::fixture_repo();
    let app = app(dir.path());
    let only = dir.path().join("pages/Secret.md");
    std::fs::write(&only, "- needle\n").unwrap();
    std::fs::set_permissions(&only, PermissionsExt::from_mode(0o000)).unwrap();
    let (status, _) = get(app.clone(), "/api/search?q=needle").await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    // What can be read is still found.
    assert!(!titles(&search(&app, "Bob").await).is_empty());

    for sub in ["pages", "journals", "done"] {
        std::fs::remove_dir_all(dir.path().join(sub)).unwrap();
    }
    assert!(titles(&search(&app, "needle").await).is_empty());
}
