//! Keeps the latest log lines in memory for the settings page (D-058). They
//! also go to stderr, and are gone after a restart.

use std::collections::VecDeque;
use std::fmt::Write;
use std::sync::Mutex;

use serde::Serialize;
use tracing::field::{Field, Visit};
use tracing::{Event, Subscriber};
use tracing_subscriber::Layer;
use tracing_subscriber::layer::Context;
use ts_rs::TS;

/// How many lines are kept.
const MAX_LINES: usize = 1000;

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct LogLine {
    /// Goes up with each line, also over restarts, so that a client can ask
    /// for those after the last one it has.
    #[ts(type = "number")]
    pub id: i64,
    /// Unix time in seconds.
    #[ts(type = "number")]
    pub time: i64,
    /// `ERROR`, `WARN`, `INFO`, `DEBUG` or `TRACE`.
    pub level: String,
    pub text: String,
}

#[derive(Default)]
pub struct Logs(Mutex<VecDeque<LogLine>>);

/// Logging is set up once per process, so its lines are kept once as well.
pub static LOGS: Logs = Logs(Mutex::new(VecDeque::new()));

impl Logs {
    pub fn add(&self, level: &str, text: String) {
        let now = chrono::Utc::now();
        let mut lines = self.0.lock().expect("log lock poisoned");
        let last = lines.back().map_or(0, |line| line.id);
        lines.push_back(LogLine {
            id: now.timestamp_millis().max(last + 1),
            time: now.timestamp(),
            level: level.to_owned(),
            text,
        });
        if lines.len() > MAX_LINES {
            lines.pop_front();
        }
    }

    /// The lines after the one with the id `after`, oldest first.
    pub fn after(&self, after: i64) -> Vec<LogLine> {
        let lines = self.0.lock().expect("log lock poisoned");
        lines.iter().filter(|l| l.id > after).cloned().collect()
    }
}

/// Puts everything that's logged into [`Logs`].
pub struct Recorder(pub &'static Logs);

impl<S: Subscriber> Layer<S> for Recorder {
    fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
        let mut text = Text::default();
        event.record(&mut text);
        let text = text.message + &text.fields;
        self.0.add(event.metadata().level().as_str(), text);
    }
}

/// `message field=value field=value`
#[derive(Default)]
struct Text {
    message: String,
    fields: String,
}

impl Visit for Text {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        let result = match field.name() {
            "message" => write!(self.message, "{value:?}"),
            name => write!(self.fields, " {name}={value:?}"),
        };
        result.expect("writing to a string");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tracing_subscriber::layer::SubscriberExt;

    #[test]
    fn records_messages_with_their_fields() {
        static TEST: Logs = Logs(Mutex::new(VecDeque::new()));
        let subscriber = tracing_subscriber::registry().with(Recorder(&TEST));
        tracing::subscriber::with_default(subscriber, || {
            tracing::info!(path = "pages/A.md", merged = true, "saved");
            tracing::warn!("trouble: {}", "x");
        });
        let lines = TEST.after(0);
        let texts: Vec<_> = lines.iter().map(|l| (&*l.level, &*l.text)).collect();
        assert_eq!(
            texts,
            [
                ("INFO", r#"saved path="pages/A.md" merged=true"#),
                ("WARN", "trouble: x")
            ]
        );
        assert_eq!(TEST.after(lines[0].id), lines[1..]);
        assert_eq!(TEST.after(lines[1].id), []);
    }

    #[test]
    fn keeps_only_the_latest() {
        let logs = Logs::default();
        for i in 0..MAX_LINES + 5 {
            logs.add("INFO", i.to_string());
        }
        let lines = logs.after(0);
        assert_eq!(lines.len(), MAX_LINES);
        assert_eq!(lines[0].text, "5");
        assert!(lines.is_sorted_by(|a, b| a.id < b.id));
    }
}
