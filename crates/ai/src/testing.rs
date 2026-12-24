//! A local HTTP server standing in for a provider, so tests never leave the
//! machine but still cover the real requests.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use axum::Json;
use axum::http::{HeaderMap, StatusCode, Uri};
use serde_json::Value;

pub struct Request {
    pub path: String,
    pub headers: HeaderMap,
    pub body: Value,
}

pub struct FakeApi {
    pub url: String,
    requests: Arc<Mutex<VecDeque<Request>>>,
}

impl FakeApi {
    /// Answers one request.
    pub async fn start(status: u16, body: Value) -> Self {
        Self::start_with(vec![(status, body)]).await
    }

    /// Answers one request with each reply, in order.
    pub async fn start_with(replies: Vec<(u16, Value)>) -> Self {
        let replies = Arc::new(Mutex::new(VecDeque::from(replies)));
        let requests = Arc::new(Mutex::new(VecDeque::new()));
        let recorded = requests.clone();
        let app = axum::Router::new().fallback(
            async move |uri: Uri, headers: HeaderMap, Json(body): Json<Value>| {
                recorded.lock().unwrap().push_back(Request {
                    path: uri.path().to_owned(),
                    headers,
                    body,
                });
                let (status, body) = replies.lock().unwrap().pop_front().expect("a reply");
                let status = StatusCode::from_u16(status).unwrap();
                (
                    status,
                    [("retry-after", "7"), ("location", "/elsewhere")],
                    Json(body),
                )
            },
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        Self { url, requests }
    }

    /// The oldest request not looked at yet.
    pub fn request(&self) -> Request {
        self.requests
            .lock()
            .unwrap()
            .pop_front()
            .expect("a request")
    }
}
