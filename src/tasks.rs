//! Persistent task states with checkpoints, cancellation, and
//! crash resume.
//!
//! After every verified step an atomic checkpoint (temp file +
//! fsync + rename) records progress, so a crash at step 7 resumes
//! at step 7 instead of step 1. Cancellation is persisted too: a
//! cancelled task stays cancelled across restarts.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::{Error, Result};
use crate::json::{parse, stringify, Value};

// ============================ SETTINGS ============================
pub const DEFAULT_FILE: &str = ".agentic/tasks.json";
pub const MAX_TASKS: usize = 100;
// ==================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Pending,
    Running,
    Cancelled,
    Failed,
    Done,
}

impl Status {
    pub fn as_str(&self) -> &'static str {
        match self {
            Status::Pending => "pending",
            Status::Running => "running",
            Status::Cancelled => "cancelled",
            Status::Failed => "failed",
            Status::Done => "done",
        }
    }
    pub fn from_persisted(text: &str) -> Status {
        match text {
            "running" => Status::Running,
            "cancelled" => Status::Cancelled,
            "failed" => Status::Failed,
            "done" => Status::Done,
            _ => Status::Pending,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Task {
    pub id: String,
    pub goal: String,
    /// Next step to run (0-based count of verified steps).
    pub verified_steps: usize,
    pub total_steps: usize,
    pub status: Status,
    pub updated: u64,
}

pub struct Tasks {
    path: PathBuf,
}

impl Tasks {
    pub fn new(path: &Path) -> Tasks {
        Tasks {
            path: path.to_path_buf(),
        }
    }

    pub fn create(&self, id: &str, goal: &str, total_steps: usize) -> Result<Task> {
        if id.is_empty() || goal.trim().is_empty() || total_steps == 0 {
            return Err(Error::Invalid("task id/goal/total required".into()));
        }
        let mut tasks = self.load()?;
        if tasks.iter().any(|t| t.id == id) {
            return Err(Error::Invalid(format!("task already exists: {id}")));
        }
        if tasks.len() >= MAX_TASKS {
            return Err(Error::Blocked("task limit reached".into()));
        }
        let task = Task {
            id: id.to_string(),
            goal: goal.to_string(),
            verified_steps: 0,
            total_steps,
            status: Status::Pending,
            updated: now_secs(),
        };
        tasks.push(task.clone());
        self.save(&tasks)?;
        Ok(task)
    }

    /// Load a task for (re)start. Running tasks resume where the
    /// last checkpoint left them; cancelled/done stay terminal.
    pub fn resume(&self, id: &str) -> Result<Task> {
        let mut tasks = self.load()?;
        let task = find_mut(&mut tasks, id)?;
        match task.status {
            Status::Cancelled | Status::Done => {
                return Err(Error::Blocked(format!(
                    "task {id} is {} and cannot resume",
                    task.status.as_str()
                )))
            }
            _ => task.status = Status::Running,
        }
        task.updated = now_secs();
        let resumed = task.clone();
        self.save(&tasks)?;
        Ok(resumed)
    }

    /// Atomic checkpoint after one verified step.
    pub fn checkpoint(&self, id: &str) -> Result<Task> {
        let mut tasks = self.load()?;
        let task = find_mut(&mut tasks, id)?;
        if task.status == Status::Cancelled {
            return Err(Error::Denied(format!("task {id} is cancelled")));
        }
        if task.verified_steps < task.total_steps {
            task.verified_steps += 1;
        }
        task.status = if task.verified_steps >= task.total_steps {
            Status::Done
        } else {
            Status::Running
        };
        task.updated = now_secs();
        let saved = task.clone();
        self.save(&tasks)?;
        Ok(saved)
    }

    pub fn cancel(&self, id: &str) -> Result<Task> {
        self.set_status(id, Status::Cancelled)
    }

    pub fn fail(&self, id: &str) -> Result<Task> {
        self.set_status(id, Status::Failed)
    }

    fn set_status(&self, id: &str, status: Status) -> Result<Task> {
        let mut tasks = self.load()?;
        let task = find_mut(&mut tasks, id)?;
        task.status = status;
        task.updated = now_secs();
        let saved = task.clone();
        self.save(&tasks)?;
        Ok(saved)
    }

    pub fn get(&self, id: &str) -> Result<Task> {
        self.load()?
            .into_iter()
            .find(|t| t.id == id)
            .ok_or_else(|| Error::Blocked(format!("unknown task: {id}")))
    }

    pub fn load(&self) -> Result<Vec<Task>> {
        let text = match std::fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.into()),
        };
        let value = parse(&text)?;
        let items = match value {
            Value::Array(items) => items,
            _ => return Err(Error::Invalid("tasks file is not an array".into())),
        };
        Ok(items.iter().filter_map(task_from_json).collect())
    }

    /// Atomic save: temp file in the same directory, fsync, rename.
    fn save(&self, tasks: &[Task]) -> Result<()> {
        let value = Value::Array(tasks.iter().map(task_to_json).collect());
        let text = stringify(&value)?;
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = self.path.with_extension("json.tmp");
        {
            let mut file = std::fs::File::create(&tmp)?;
            file.write_all(text.as_bytes())?;
            file.sync_all()?;
        }
        std::fs::rename(&tmp, &self.path)?;
        Ok(())
    }
}

fn find_mut<'a>(tasks: &'a mut [Task], id: &str) -> Result<&'a mut Task> {
    tasks
        .iter_mut()
        .find(|t| t.id == id)
        .ok_or_else(|| Error::Blocked(format!("unknown task: {id}")))
}

fn task_to_json(task: &Task) -> Value {
    Value::Object(vec![
        ("id".into(), Value::String(task.id.clone())),
        ("goal".into(), Value::String(task.goal.clone())),
        (
            "verified_steps".into(),
            Value::Number(task.verified_steps as f64),
        ),
        ("total_steps".into(), Value::Number(task.total_steps as f64)),
        ("status".into(), Value::String(task.status.as_str().into())),
        ("updated".into(), Value::Number(task.updated as f64)),
    ])
}

fn task_from_json(value: &Value) -> Option<Task> {
    let number = |key: &str| match value.get(key) {
        Some(Value::Number(n)) => *n as usize,
        _ => 0,
    };
    Some(Task {
        id: value.get("id")?.as_str()?.to_string(),
        goal: value.get("goal")?.as_str()?.to_string(),
        verified_steps: number("verified_steps"),
        total_steps: number("total_steps"),
        status: Status::from_persisted(value.get("status")?.as_str()?),
        updated: number("updated") as u64,
    })
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_tasks(tag: &str) -> (Tasks, PathBuf) {
        let dir = std::env::temp_dir().join(format!("agentic-tasks-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("tasks.json");
        (Tasks::new(&path), path)
    }

    #[test]
    fn crash_at_step_7_resumes_at_step_7() {
        let (tasks, path) = temp_tasks("crash");
        let _ = tasks.create("build", "ship it", 10);
        let _ = tasks.resume("build");
        for _ in 0..7 {
            let _ = tasks.checkpoint("build");
        }
        // Simulated crash: drop all in-memory state, reload from disk.
        drop(tasks);
        let restarted = Tasks::new(&path);
        let resumed = restarted.resume("build").unwrap_or(Task {
            id: String::new(),
            goal: String::new(),
            verified_steps: 0,
            total_steps: 0,
            status: Status::Failed,
            updated: 0,
        });
        assert_eq!(resumed.verified_steps, 7);
        assert_eq!(resumed.status, Status::Running);
        for _ in 0..3 {
            let _ = restarted.checkpoint("build");
        }
        assert_eq!(
            restarted.get("build").map(|t| t.status).ok(),
            Some(Status::Done)
        );
        assert!(restarted.resume("build").is_err());
    }

    #[test]
    fn cancellation_is_persistent() {
        let (tasks, path) = temp_tasks("cancel");
        let _ = tasks.create("job", "do things", 5);
        let _ = tasks.cancel("job");
        drop(tasks);
        let restarted = Tasks::new(&path);
        assert!(restarted.resume("job").is_err());
        assert!(restarted.checkpoint("job").is_err());
        assert_eq!(
            restarted.get("job").map(|t| t.status).ok(),
            Some(Status::Cancelled)
        );
    }
}
