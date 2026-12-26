//! Edits are committed by themselves (V1), in real jj repos.

mod common;

use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use tracker::{AppState, SaveRequest, commits};

fn jj(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("jj").args(args).current_dir(dir).output();
    let out = out.unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "jj {args:?}: {stderr}");
    String::from_utf8(out.stdout).unwrap()
}

/// Descriptions of the commits up to @, the newest first, with bookmarks.
fn log(dir: &Path) -> String {
    let template = r#"local_bookmarks ++ "|" ++ description.first_line() ++ "\n""#;
    let args = ["log", "--no-graph", "-r", "::@ ~ root()", "-T", template];
    jj(dir, &args)
}

fn save(state: &AppState, name: &str, content: &str) -> String {
    let base_version = state.page_data(name).unwrap().version;
    let request = SaveRequest {
        content: content.into(),
        base_version,
        base_content: None,
    };
    state
        .save(name, &request)
        .unwrap_or_else(|_| panic!("saving {name}"))
        .version
}

#[tokio::test]
async fn commits_everything_after_a_pause() {
    let dir = common::fixture_repo();
    let mut state = AppState::open(dir.path()).unwrap();
    state.commits.idle = Duration::from_millis(200);
    let state = Arc::new(state);
    let task = tokio::spawn(commits::run(state.clone()));

    // Changes from elsewhere don't start a commit, but go along.
    std::fs::write(dir.path().join("pages/Elsewhere.md"), "- x\n").unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(log(dir.path()), "|\n");

    save(&state, "Zoo", "- one\n");
    let old = save(&state, "2026/12/24", "- two\n");
    state
        .mark_done("Plan trip")
        .unwrap_or_else(|_| panic!("not moved"));
    for _ in 0..200 {
        if log(dir.path()).contains("main|") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let message = "tracker: done/Plan trip.md, journals/2026_12_24.md, pages/Zoo.md";
    assert_eq!(log(dir.path()), format!("|\nmain|{message}\n"));
    assert_eq!(jj(dir.path(), &["diff", "--summary"]), "");
    let files = jj(dir.path(), &["file", "list", "-r", "main"]);
    assert!(files.contains("pages/Elsewhere.md"), "{files}");

    // An edit from before the commit still merges, and starts the next one.
    std::fs::write(
        dir.path().join("journals/2026_12_24.md"),
        "- two\n- three\n",
    )
    .unwrap();
    let edit = SaveRequest {
        content: "- two!\n".into(),
        base_version: old,
        base_content: None,
    };
    let result = state
        .save("2026/12/24", &edit)
        .unwrap_or_else(|_| panic!("not saved"));
    assert_eq!(result.content, "- two!\n- three\n");
    task.abort();
    state.commit_edits();
    let expected = format!("|\nmain|tracker: journals/2026_12_24.md\n|{message}\n");
    assert_eq!(log(dir.path()), expected);

    // Nothing was edited since.
    state.commit_edits();
    assert_eq!(log(dir.path()), expected);
}

#[test]
fn keeps_what_the_user_did_with_jj() {
    let dir = common::fixture_repo();
    let state = AppState::open(dir.path()).unwrap();
    // The user's own description of the working copy stays.
    jj(dir.path(), &["describe", "-m", "My notes\n\nLonger."]);
    save(&state, "Zoo", "- one\n");
    state.commit_edits();
    assert_eq!(log(dir.path()), "|\nmain|My notes\n");
    let text = jj(
        dir.path(),
        &["log", "--no-graph", "-r", "main", "-T", "description"],
    );
    assert_eq!(text, "My notes\n\nLonger.\n\ntracker: pages/Zoo.md\n");

    // Committed by hand already.
    save(&state, "Zoo", "- two\n");
    jj(dir.path(), &["commit", "-m", "By hand"]);
    state.commit_edits();
    assert_eq!(log(dir.path()), "|\n|By hand\nmain|My notes\n");

    // `main` isn't moved sideways.
    jj(dir.path(), &["new", "main", "-m", "Other"]);
    jj(dir.path(), &["bookmark", "set", "main", "-r", "@"]);
    jj(dir.path(), &["new", "description(substring:'By hand')"]);
    save(&state, "Zoo", "- three\n");
    state.commit_edits();
    assert_eq!(
        log(dir.path()),
        "|\n|tracker: pages/Zoo.md\n|By hand\n|My notes\n"
    );
}

#[test]
fn tries_again_after_a_failure() {
    let dir = common::fixture_repo();
    let state = AppState::open(dir.path()).unwrap();
    save(&state, "Zoo", "- one\n");
    let (jj_dir, away) = (dir.path().join(".jj"), dir.path().join(".away"));
    std::fs::rename(&jj_dir, &away).unwrap();
    state.commit_edits();
    std::fs::rename(&away, &jj_dir).unwrap();
    assert_eq!(log(dir.path()), "|\n");
    state.commit_edits();
    assert_eq!(log(dir.path()), "|\nmain|tracker: pages/Zoo.md\n");
}
