//! Task pages: pages with `type:: task` or `type:: spark`, and optionally a
//! `next::` step, a `blocker::` and a `deadline::` (YYYY-MM-DD). Done tasks
//! live in `done/` and aren't indexed.
//!
//! A task is *blocked* when it has a blocker, and *waiting* when it has a next
//! step and a deadline. Otherwise it needs attention. A spark is an *idea*: it
//! needs none of these. Whatever the kind, a deadline that has passed (today
//! still counts) or can't be read needs attention.

use chrono::NaiveDate;
use serde::Serialize;
use ts_rs::TS;

use crate::parse::Property;

/// What `type::` says the page is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TaskKind {
    #[default]
    Task,
    /// An idea to come back to some day. Nothing about it is required.
    Spark,
}

impl TaskKind {
    fn from_type(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "task" => Some(Self::Task),
            "spark" => Some(Self::Spark),
            _ => None,
        }
    }
}

/// The task-related properties of a page.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Task {
    pub kind: TaskKind,
    pub next: Option<String>,
    pub blocker: Option<String>,
    pub deadline: Option<String>,
}

/// Property keys that make up a task (shown in the banner, not as properties).
pub const TASK_KEYS: [&str; 4] = ["type", "next", "blocker", "deadline"];

impl Task {
    /// Reads a task from page properties, if the page is one
    /// (`type:: task` or `type:: spark`).
    pub fn from_properties(props: &[Property]) -> Option<Self> {
        let get = |key: &str| {
            props
                .iter()
                .find(|p| p.0.eq_ignore_ascii_case(key))
                .map(|p| p.1.trim())
                .filter(|v| !v.is_empty())
                .map(str::to_owned)
        };
        Some(Self {
            kind: TaskKind::from_type(&get("type")?)?,
            next: get("next"),
            blocker: get("blocker"),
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

        // Only a task that nothing blocks must have a next step and a deadline.
        let required = self.kind == TaskKind::Task && self.blocker.is_none();
        let mut reasons = Vec::new();
        if !done {
            if required && self.next.is_none() {
                reasons.push(AttentionReason::NoNextStep);
            }
            match (parsed, days_left) {
                (None, _) if required => reasons.push(AttentionReason::NoDeadline),
                (Some(None), _) => reasons.push(AttentionReason::InvalidDeadline),
                (_, Some(days)) if days < 0 => reasons.push(AttentionReason::DeadlinePassed),
                _ => {}
            }
        }
        let state = if done {
            TaskState::Done
        } else if !reasons.is_empty() {
            TaskState::Attention
        } else if self.kind == TaskKind::Spark {
            TaskState::Idea
        } else if self.blocker.is_some() {
            TaskState::Blocked
        } else {
            TaskState::Waiting
        };
        TaskInfo {
            kind: self.kind,
            state,
            next: self.next.clone(),
            blocker: self.blocker.clone(),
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
    /// A task with a blocker.
    Blocked,
    /// A spark.
    Idea,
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
    pub kind: TaskKind,
    pub state: TaskState,
    /// What needs to happen next (raw Markdown).
    pub next: Option<String>,
    /// What stands in the way (raw Markdown).
    pub blocker: Option<String>,
    /// The deadline as written.
    pub deadline: Option<String>,
    /// Days from the server's today to the deadline (negative: overdue).
    #[ts(type = "number | null")]
    pub days_left: Option<i64>,
    /// Why it needs attention (empty in every other state).
    pub reasons: Vec<AttentionReason>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct TaskSummary {
    pub title: String,
    pub task: TaskInfo,
}

/// Open tasks and sparks, split by state for the tasks page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct TaskList {
    // Each: most overdue first, then by deadline, then undated by title.
    pub attention: Vec<TaskSummary>,
    pub waiting: Vec<TaskSummary>,
    pub blocked: Vec<TaskSummary>,
    pub sparks: Vec<TaskSummary>,
}

impl TaskList {
    pub fn new(tasks: impl IntoIterator<Item = TaskSummary>) -> Self {
        let mut tasks: Vec<_> = tasks.into_iter().collect();
        tasks.sort_by_key(|t| {
            (
                t.task.days_left.is_none(),
                t.task.days_left,
                t.title.to_lowercase(),
            )
        });
        let mut list = Self {
            attention: Vec::new(),
            waiting: Vec::new(),
            blocked: Vec::new(),
            sparks: Vec::new(),
        };
        for t in tasks {
            match t.task.state {
                TaskState::Attention => list.attention.push(t),
                TaskState::Waiting => list.waiting.push(t),
                TaskState::Blocked => list.blocked.push(t),
                TaskState::Idea => list.sparks.push(t),
                TaskState::Done => {}
            }
        }
        list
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
    fn only_type_task_and_spark_pages_are_tasks() {
        assert!(Task::from_properties(&props(&[("Type", "Task")])).is_some());
        let spark = Task::from_properties(&props(&[("type", "Spark")])).unwrap();
        assert_eq!(spark.kind, TaskKind::Spark);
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
    fn a_blocker_replaces_the_next_step_and_the_deadline() {
        let t = info(&[("type", "task"), ("blocker", "[[Bob]] is away")]);
        assert_eq!((t.state, t.reasons.len()), (TaskState::Blocked, 0));
        assert_eq!(t.blocker.as_deref(), Some("[[Bob]] is away"));

        // It can have both all the same.
        let t = info(&[
            ("type", "task"),
            ("blocker", "Bob"),
            ("next", "call"),
            ("deadline", "2026-12-24"),
        ]);
        assert_eq!((t.state, t.days_left), (TaskState::Blocked, Some(0)));
        assert_eq!(t.next.as_deref(), Some("call"));

        // An empty one doesn't count.
        let t = info(&[("type", "task"), ("blocker", " ")]);
        assert_eq!(t.reasons, [NoNextStep, NoDeadline]);
    }

    #[test]
    fn sparks_require_nothing() {
        let t = info(&[("type", "spark")]);
        assert_eq!((t.kind, t.state), (TaskKind::Spark, TaskState::Idea));
        assert!(t.reasons.is_empty());

        let t = info(&[
            ("type", "spark"),
            ("blocker", "money"),
            ("next", "dream"),
            ("deadline", "2027-01-01"),
        ]);
        assert_eq!((t.state, t.days_left), (TaskState::Idea, Some(8)));
        assert_eq!(
            (t.blocker.as_deref(), t.next.as_deref()),
            (Some("money"), Some("dream"))
        );
    }

    #[test]
    fn a_bad_deadline_needs_attention_even_if_none_is_required() {
        for page in [("type", "spark"), ("blocker", "Bob")] {
            for (deadline, reason) in [("2026-12-23", DeadlinePassed), ("soon", InvalidDeadline)] {
                let mut pairs = vec![page, ("deadline", deadline)];
                if page.0 != "type" {
                    pairs.push(("type", "task"));
                }
                let t = info(&pairs);
                assert_eq!((t.state, t.reasons), (TaskState::Attention, vec![reason]));
            }
        }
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
            summary("stuck", &[("type", "task"), ("blocker", "x")], false),
            summary(
                "stuck until",
                &[
                    ("type", "task"),
                    ("blocker", "x"),
                    ("deadline", "2027-01-01"),
                ],
                false,
            ),
            summary("Idea B", &[("type", "spark")], false),
            summary("idea a", &[("type", "spark")], false),
            summary("tried it", &[("type", "spark")], true),
            summary(
                "late idea",
                &[("type", "spark"), ("deadline", "2026-12-22")],
                false,
            ),
        ]);
        let titles = |v: &[TaskSummary]| v.iter().map(|t| t.title.clone()).collect::<Vec<_>>();
        assert_eq!(
            titles(&list.attention),
            ["very late", "late", "late idea", "undated"]
        );
        assert_eq!(titles(&list.waiting), ["soon", "later"]);
        assert_eq!(titles(&list.blocked), ["stuck until", "stuck"]);
        assert_eq!(titles(&list.sparks), ["idea a", "Idea B"]);
    }
}
