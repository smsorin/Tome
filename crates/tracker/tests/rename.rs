//! Renaming pages, on real jj repos.

mod common;

use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use axum::body::Body;
use axum::http::Request;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use tracker::AppState;

struct Notes {
    dir: tempfile::TempDir,
    app: axum::Router,
}

impl Notes {
    /// The fixture graph with these files added.
    fn new(files: &[(&str, &str)]) -> Self {
        let dir = common::fixture_repo();
        for (path, text) in files {
            std::fs::write(dir.path().join(path), text).unwrap();
        }
        let mut state = AppState::open(dir.path()).unwrap();
        state.today_override = chrono::NaiveDate::from_ymd_opt(2026, 12, 24);
        let app = tracker::router(Arc::new(state));
        Self { dir, app }
    }

    fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.dir.path().join(path)).unwrap()
    }

    fn exists(&self, path: &str) -> bool {
        self.dir.path().join(path).exists()
    }

    async fn send(&self, request: Request<Body>) -> (u16, Value) {
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        let body = response.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice(&body).unwrap())
    }

    async fn get(&self, title: &str) -> Value {
        let uri = format!("/api/pages/{}", title.replace(' ', "%20"));
        let request = Request::get(uri).body(Body::empty()).unwrap();
        self.send(request).await.1
    }

    async fn put(&self, uri: &str, body: Value) -> (u16, Value) {
        let request = Request::put(uri.replace(' ', "%20"))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()));
        self.send(request.unwrap()).await
    }

    async fn rename(&self, old: &str, new: &str) -> (u16, Value) {
        let uri = format!("/api/rename/{old}");
        self.put(&uri, json!({ "title": new })).await
    }

    fn log(&self) -> String {
        jj(
            self.dir.path(),
            &[
                "log",
                "--no-graph",
                "-r",
                "::@- ~ root()",
                "-T",
                "description.first_line() ++ '\n'",
            ],
        )
    }
}

fn jj(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("jj").args(args).current_dir(dir).output();
    let out = out.unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

#[tokio::test]
async fn changes_the_file_and_all_references() {
    let notes = Notes::new(&[
        ("pages/Zoo.md", "alias:: Menagerie\n\n- About the [[zoo]]\n"),
        ("pages/Zoo___Apes.md", "- x\n"),
        ("done/Zoo___Trip.md", "type:: task\n\n- To the #Zoo.\n"),
        (
            "pages/Notes.md",
            "tags:: zoo, x\n\n- #zoo, [[Zoo/Apes]] [[Menagerie]] `#zoo`\n",
        ),
        (
            "journals/2026_12_01.md",
            "- Went to #Zoo/Apes and [[Zoo/Ghost]]\n",
        ),
        ("pages/Zookeeper.md", "- #Zookeeper\n"),
    ]);
    let (status, page) = notes.rename("menagerie", " Animal park ").await;
    assert_eq!(status, 200, "{page}");
    assert_eq!(page["title"], "Animal park");
    assert_eq!(page["path"], "pages/Animal park.md");
    assert_eq!(page["backlinks"].as_array().unwrap().len(), 1, "{page}");

    let text = "alias:: Menagerie\n\n- About the [[Animal park]]\n";
    assert_eq!(notes.read("pages/Animal park.md"), text);
    assert_eq!(notes.read("pages/Animal park___Apes.md"), "- x\n");
    let text = "type:: task\n\n- To the [[Animal park]].\n";
    assert_eq!(notes.read("done/Animal park___Trip.md"), text);
    let text =
        "tags:: Animal park, x\n\n- [[Animal park]], [[Animal park/Apes]] [[Menagerie]] `#zoo`\n";
    assert_eq!(notes.read("pages/Notes.md"), text);
    let text = "- Went to [[Animal park/Apes]] and [[Animal park/Ghost]]\n";
    assert_eq!(notes.read("journals/2026_12_01.md"), text);
    assert_eq!(notes.read("pages/Zookeeper.md"), "- #Zookeeper\n");
    assert!(!notes.exists("pages/Zoo.md") && !notes.exists("done/Zoo___Trip.md"));

    // In a commit of its own, after one with everything from before.
    let log = "tracker: rename Zoo to Animal park\ntracker: changes made elsewhere\n";
    assert_eq!(notes.log(), log);
    assert_eq!(jj(notes.dir.path(), &["diff", "--summary"]), "");

    let old = notes.get("Zoo").await;
    assert_eq!(
        (&old["path"], &old["renamed_to"]),
        (&Value::Null, &json!("Animal park"))
    );
    assert_eq!(notes.get("Animal park").await.get("renamed_to"), None);
    let below = notes.get("zoo/apes").await;
    assert_eq!(below["renamed_to"], "Animal park/Apes");
}

#[tokio::test]
async fn an_edit_from_before_goes_to_the_new_page() {
    let notes = Notes::new(&[("pages/Zoo.md", "- one\n- two\n")]);
    let before = notes.get("Zoo").await["version"].clone();
    assert_eq!(notes.rename("Zoo", "Park").await.0, 200);
    assert_eq!(notes.rename("Park", "Animal park").await.0, 200);
    let after = notes.get("Zoo").await["version"].clone();

    let edit = json!({ "content": "- one\n- two!\n", "base_version": before });
    let (status, saved) = notes.put("/api/pages/zoo", edit).await;
    assert_eq!(status, 200, "{saved}");
    assert_eq!(saved["path"], "pages/Animal park.md");
    assert_eq!(saved["renamed_to"], "Animal park");
    assert_eq!(saved["merged"], false);
    assert_eq!(notes.read("pages/Animal park.md"), "- one\n- two!\n");
    assert!(!notes.exists("pages/Zoo.md"));

    let edit = json!({ "content": "x", "base_version": "deadbeef" });
    assert_eq!(notes.put("/api/pages/Zoo", edit).await.0, 409);

    // Written after the rename: a page of its own.
    let edit = json!({ "content": "- new\n", "base_version": after });
    let (_, saved) = notes.put("/api/pages/Zoo", edit).await;
    assert_eq!(saved["path"], "pages/Zoo.md");
    assert_eq!(saved.get("renamed_to"), None);
    assert_eq!(notes.get("Zoo").await.get("renamed_to"), None);
}

#[tokio::test]
async fn refuses_what_would_mix_up_pages() {
    let notes = Notes::new(&[
        ("pages/Zoo.md", "- x [[Zoo]]\n"),
        ("pages/Zoo___Apes.md", "- x\n"),
        ("pages/Park___Apes.md", "alias:: Monkeys\n\n- y\n"),
    ]);
    for (old, new, why) in [
        ("Zoo", "plan TRIP", "already a page called Plan trip"),
        ("Zoo", "monkeys", "the page Park/Apes already goes by"),
        ("Zoo", "Buy gifts", "already a page called Buy gifts"),
        ("Zoo", "Park", "already a page called Park/Apes"),
        ("Zoo", "Zoo/Apes", "already a page called Zoo/Apes"),
        ("Zoo", " ", "the title is empty"),
        ("Zoo", "a]]", "[["),
        ("Zoo", "2026/12/01", "is the name of a journal"),
        ("2026%2F12%2F24", "Christmas Eve", "named after its day"),
    ] {
        let (status, body) = notes.rename(old, new).await;
        assert_eq!(status, 409, "{new}: {body}");
        let error = body["error"].as_str().unwrap();
        assert!(error.contains(why), "{new}: {error}");
    }
    assert_eq!(notes.read("pages/Zoo.md"), "- x [[Zoo]]\n");
    assert_eq!(notes.log(), "");

    // The same title is fine, and so are other letters.
    assert_eq!(notes.rename("zoo", "Zoo").await.0, 200);
    assert_eq!(notes.log(), "");
    let (status, page) = notes.rename("Zoo", "ZOO").await;
    assert_eq!((status, &page["title"]), (200, &json!("ZOO")));
    assert_eq!(notes.read("pages/ZOO.md"), "- x [[ZOO]]\n");
    assert!(notes.exists("pages/ZOO___Apes.md"));
}

#[tokio::test]
async fn names_without_a_page_and_journals_below_a_page() {
    let notes = Notes::new(&[
        ("pages/2026.md", "- [[Nobody]]\n"),
        ("journals/2026_12_01.md", "- [[2026/12/20]] #2026\n"),
    ]);
    // A name that's only mentioned.
    let (status, page) = notes.rename("Nobody", "Anna").await;
    assert_eq!((status, &page["path"]), (200, &Value::Null));
    assert_eq!(notes.read("pages/2026.md"), "- [[Anna]]\n");
    // Not the days of the year.
    assert_eq!(notes.rename("2026", "That year").await.0, 200);
    let text = "- [[2026/12/20]] [[That year]]\n";
    assert_eq!(notes.read("journals/2026_12_01.md"), text);
}

#[tokio::test]
async fn a_failure_leaves_everything_as_it_was() {
    let files = [("pages/Zoo.md", "- x\n"), ("pages/A.md", "- #Zoo\n")];
    let notes = Notes::new(&files);
    // The list of renamed pages can't be written.
    let list = notes.dir.path().join(".jj/tracker/renamed.json");
    std::fs::create_dir_all(&list).unwrap();
    let (status, body) = notes.rename("Zoo", "Park").await;
    assert_eq!(status, 500, "{body}");
    for (path, text) in files {
        assert_eq!(notes.read(path), text);
    }
    assert!(!notes.exists("pages/Park.md"));

    // Something that isn't a page is in the way.
    std::fs::remove_dir(&list).unwrap();
    std::fs::create_dir(notes.dir.path().join("pages/Park.md")).unwrap();
    let (status, _) = notes.rename("Zoo", "Park").await;
    assert_eq!(status, 500);
    assert_eq!(notes.read("pages/A.md"), "- #Zoo\n");
}
