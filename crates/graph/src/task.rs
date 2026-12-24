//! Task pages: pages with `type:: task`, an optional `next::` step and a
//! `deadline::` (YYYY-MM-DD). Done tasks live in `done/` and aren't indexed.
//!
//! A task is *waiting* when it has a next step and a deadline that hasn't
//! passed (a deadline of today still counts). Otherwise it needs attention.

use chrono::NaiveDate;
use serde::Serialize;
use ts_rs::TS;

use crate::parse::Property;

/// The task-related properties of a page.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Task {
    pub next: Option<String>,
    pub deadline: Option<String>,
}

/// Property keys that make up a task (shown in the banner, not as properties).
pub const TASK_KEYS: [&str; 3] = ["type", "next", "deadline"];

impl Task {
    /// Reads a task from page properties, if the page is one (`type:: task`).
    pub fn from_properties(props: &[Property]) -> Option<Self> {
        let get = |key: &str| {
            props
                .iter()
                .find(|p| p.0.eq_ignore_ascii_case(key))
                .map(|p| p.1.trim())
                .filter(|v| !v.is_empty())
                .map(str::to_owned)
        };
        get("type")
            .is_some_and(|t| t.eq_ignore_ascii_case("task"))
            .then(|| Self {
                next: get("next"),
                deadline: get("deadline"),
            })
    }

    /// The task's state as of `today` (the server's date).
    pub fn info(&self, today: NaiveDate, done: bool) -> TaskInfo {
        let parsed = self
            .deadline
            .as_deref()
            .map(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok());
        let days_left = parsed.flatten().map(|d| (d - today).num_days());

        let mut reasons = Vec::new();
        if !done {
            if self.next.is_none() {
                reasons.push(AttentionReason::NoNextStep);
            }
            match (parsed, days_left) {
                (None, _) => reasons.push(AttentionReason::NoDeadline),
                (Some(None), _) => reasons.push(AttentionReason::InvalidDeadline),
                (_, Some(days)) if days < 0 => reasons.push(AttentionReason::DeadlinePassed),
                _ => {}
            }
        }
        let state = match (done, reasons.is_empty()) {
            (true, _) => TaskState::Done,
            (false, true) => TaskState::Waiting,
            (false, false) => TaskState::Attention,
        };
        TaskInfo {
            state,
            next: self.next.clone(),
            deadline: self.deadline.clone(),
            days_left,
            reasons,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TaskState {
    Attention,
    Waiting,
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum AttentionReason {
    NoNextStep,
    NoDeadline,
    InvalidDeadline,
    DeadlinePassed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct TaskInfo {
    pub state: TaskState,
    /// What needs to happen next (raw Markdown).
    pub next: Option<String>,
    /// The deadline as written.
    pub deadline: Option<String>,
    /// Days from the server's today to the deadline (negative: overdue).
    #[ts(type = "number | null")]
    pub days_left: Option<i64>,
    /// Why it needs attention (empty when waiting or done).
    pub reasons: Vec<AttentionReason>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct TaskSummary {
    pub title: String,
    pub task: TaskInfo,
}

/// Open tasks, split for the tasks page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct TaskList {
    /// Overdue first (most overdue first), then by deadline, then undated.
    pub attention: Vec<TaskSummary>,
    /// Soonest deadline first.
    pub waiting: Vec<TaskSummary>,
}

impl TaskList {
    pub fn new(tasks: impl IntoIterator<Item = TaskSummary>) -> Self {
        let (mut attention, mut waiting): (Vec<_>, Vec<_>) = tasks
            .into_iter()
            .filter(|t| t.task.state != TaskState::Done)
            .partition(|t| t.task.state == TaskState::Attention);
        let key = |t: &TaskSummary| {
            (
                t.task.days_left.is_none(),
                t.task.days_left,
                t.title.to_lowercase(),
            )
        };
        attention.sort_by_key(key);
        waiting.sort_by_key(key);
        Self { attention, waiting }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use AttentionReason::*;

    fn props(pairs: &[(&str, &str)]) -> Vec<Property> {
        pairs
            .iter()
            .map(|(k, v)| Property((*k).into(), (*v).into()))
            .collect()
    }

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 24).unwrap()
    }

    fn info(pairs: &[(&str, &str)]) -> TaskInfo {
        Task::from_properties(&props(pairs))
            .unwrap()
            .info(today(), false)
    }

    #[test]
    fn only_type_task_pages_are_tasks() {
        assert!(Task::from_properties(&props(&[("Type", "Task")])).is_some());
        assert!(Task::from_properties(&props(&[("type", "project")])).is_none());
        assert!(Task::from_properties(&props(&[("next", "x")])).is_none());
        assert_eq!(
            Task::from_properties(&props(&[
                ("type", "task"),
                ("next", "  "),
                ("deadline", "")
            ])),
            Some(Task::default())
        );
    }

    #[test]
    fn waiting_needs_next_step_and_future_or_today_deadline() {
        let t = info(&[
            ("type", "task"),
            ("next", "call"),
            ("deadline", "2026-12-31"),
        ]);
        assert_eq!(
            (t.state, t.days_left, t.reasons.len()),
            (TaskState::Waiting, Some(7), 0)
        );
        let t = info(&[
            ("type", "task"),
            ("next", "call"),
            ("deadline", "2026-12-24"),
        ]);
        assert_eq!((t.state, t.days_left), (TaskState::Waiting, Some(0)));
    }

    #[test]
    fn attention_reasons() {
        let t = info(&[("type", "task")]);
        assert_eq!(t.state, TaskState::Attention);
        assert_eq!(t.reasons, [NoNextStep, NoDeadline]);

        let t = info(&[("type", "task"), ("next", "x"), ("deadline", "2026-12-20")]);
        assert_eq!((t.reasons, t.days_left), (vec![DeadlinePassed], Some(-4)));

        let t = info(&[("type", "task"), ("next", "x"), ("deadline", "next week")]);
        assert_eq!((t.reasons, t.days_left), (vec![InvalidDeadline], None));
        assert_eq!(t.deadline.as_deref(), Some("next week"));
    }

    #[test]
    fn done_tasks_have_no_reasons() {
        let t = Task::default().info(today(), true);
        assert_eq!((t.state, t.reasons.len()), (TaskState::Done, 0));
    }

    #[test]
    fn task_list_split_and_sorted() {
        let summary = |title: &str, pairs: &[(&str, &str)], done: bool| TaskSummary {
            title: title.into(),
            task: Task::from_properties(&props(pairs))
                .unwrap()
                .info(today(), done),
        };
        let list = TaskList::new([
            summary("undated", &[("type", "task"), ("next", "x")], false),
            summary(
                "very late",
                &[("type", "task"), ("deadline", "2026-12-01")],
                false,
            ),
            summary(
                "late",
                &[("type", "task"), ("next", "x"), ("deadline", "2026-12-20")],
                false,
            ),
            summary(
                "later",
                &[("type", "task"), ("next", "x"), ("deadline", "2027-02-01")],
                false,
            ),
            summary(
                "soon",
                &[("type", "task"), ("next", "x"), ("deadline", "2026-12-25")],
                false,
            ),
            summary("finished", &[("type", "task")], true),
        ]);
        let titles = |v: &[TaskSummary]| v.iter().map(|t| t.title.clone()).collect::<Vec<_>>();
        assert_eq!(titles(&list.attention), ["very late", "late", "undated"]);
        assert_eq!(titles(&list.waiting), ["soon", "later"]);
    }
}
