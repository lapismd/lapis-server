#![cfg(unix)]
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use lapis_app_core::services::{Client, Runtime, WorkflowStorage};
use lapis_app_protocol::ErrorCode;
use lapis_app_protocol::workflows::*;
use uuid::Uuid;

struct Fixture {
    vault: tempfile::TempDir,
    storage: tempfile::TempDir,
    id: Uuid,
}

impl Fixture {
    fn new() -> Self {
        let vault = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(vault.path().join(".lapis/workflows")).unwrap();
        Self {
            vault,
            storage: tempfile::tempdir().unwrap(),
            id: Uuid::new_v4(),
        }
    }

    fn write(&self, file: &str, text: &str) {
        std::fs::write(self.vault.path().join(".lapis/workflows").join(file), text).unwrap();
    }

    fn workflow(&self, file: &str, name: &str, run: &str) {
        self.write(
            file,
            &format!("name: {name}\non: [manual]\nactions:\n  - id: a\n    run: {run}\n"),
        );
    }

    fn storage(&self) -> WorkflowStorage {
        WorkflowStorage::new(self.storage.path()).unwrap()
    }

    fn client(&self, runtime: &Runtime) -> Client {
        runtime
            .admit(self.id, self.vault.path())
            .unwrap()
            .attach()
            .unwrap()
    }

    fn path(&self, name: &str) -> PathBuf {
        self.vault.path().join(name)
    }
}

fn call(client: &Client, command: WorkflowCommand) -> WorkflowValue {
    client.workflows(command).expect("workflow call succeeds")
}

fn list(client: &Client) -> Vec<WorkflowSummary> {
    match call(client, WorkflowCommand::List {}) {
        WorkflowValue::Workflows { workflows } => workflows,
        other => panic!("{other:?}"),
    }
}

fn summary(client: &Client, name: &str) -> WorkflowSummary {
    list(client)
        .into_iter()
        .find(|w| w.name == name)
        .expect("listed")
}

fn approve(client: &Client, name: &str) {
    let fingerprint = summary(client, name).fingerprint.expect("valid");
    call(
        client,
        WorkflowCommand::Approve {
            workflow: name.into(),
            fingerprint,
        },
    );
}

fn start(client: &Client, name: &str) -> String {
    match call(
        client,
        WorkflowCommand::Run {
            workflow: name.into(),
        },
    ) {
        WorkflowValue::Started { run_id } => run_id,
        other => panic!("{other:?}"),
    }
}

fn runs(client: &Client) -> Vec<WorkflowRun> {
    match call(client, WorkflowCommand::Runs { workflow: None }) {
        WorkflowValue::Runs { runs } => runs,
        other => panic!("{other:?}"),
    }
}

fn status(client: &Client, id: &str) -> WorkflowRunStatus {
    runs(client)
        .into_iter()
        .find(|r| r.id == id)
        .expect("run listed")
        .status
}

fn wait<F: FnMut() -> bool>(what: &str, mut done: F) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(25));
    }
}

fn wait_status(client: &Client, id: &str, wanted: WorkflowRunStatus) {
    wait(&format!("{wanted:?}"), || status(client, id) == wanted);
}

fn page(client: &Client, id: &str, after: u64, limit: u32) -> WorkflowEvidencePage {
    match call(
        client,
        WorkflowCommand::Evidence {
            run_id: id.into(),
            after,
            limit,
        },
    ) {
        WorkflowValue::Evidence { page } => page,
        other => panic!("{other:?}"),
    }
}

fn alive(pid: &str) -> bool {
    std::process::Command::new("kill")
        .args(["-0", pid])
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap()
        .success()
}

fn pid_of(path: &Path) -> String {
    wait("pid file", || {
        std::fs::read_to_string(path).is_ok_and(|t| !t.trim().is_empty())
    });
    std::fs::read_to_string(path).unwrap().trim().to_string()
}

#[test]
fn lists_valid_and_broken_definitions_without_one_hiding_the_other() {
    let f = Fixture::new();
    f.workflow("good.yml", "Good", "echo hi");
    f.write(
        "broken.yml",
        "name: Broken\non: [manual]\nactions:\n  - id: a\n    run: ls\n  - id: a\n    run: ls\n",
    );
    f.write("notes.txt", "ignored");
    let client = f.client(&Runtime::default().with_workflows(f.storage()));
    let all = list(&client);
    assert_eq!(all.len(), 2);
    let good = summary(&client, "Good");
    assert_eq!(
        (good.triggers.clone(), good.actions, good.approved),
        (vec!["manual".to_string()], 1, false)
    );
    assert!(good.fingerprint.is_some() && good.problem.is_none());
    let broken = summary(&client, "broken.yml");
    assert!(broken.fingerprint.is_none() && !broken.enabled);
    assert!(broken.problem.unwrap().contains("duplicate action id"));
}

#[test]
fn a_runtime_without_workflow_storage_refuses_everything_and_spawns_nothing() {
    let f = Fixture::new();
    f.workflow("w.yml", "W", "touch ran");
    let client = f.client(&Runtime::default());
    for command in [
        WorkflowCommand::List {},
        WorkflowCommand::Run {
            workflow: "W".into(),
        },
        WorkflowCommand::Approve {
            workflow: "W".into(),
            fingerprint: "x".into(),
        },
    ] {
        assert_eq!(
            client.workflows(command).unwrap_err().code(),
            ErrorCode::Unsupported
        );
    }
    assert!(!f.path("ran").exists());
}

#[test]
fn approval_gates_execution_and_a_changed_command_withdraws_it() {
    let f = Fixture::new();
    f.workflow("w.yml", "W", "echo hello; touch ran");
    let client = f.client(&Runtime::default().with_workflows(f.storage()));

    let skipped = start(&client, "W");
    wait_status(&client, &skipped, WorkflowRunStatus::Skipped);
    assert!(!f.path("ran").exists());

    let stale = WorkflowCommand::Approve {
        workflow: "W".into(),
        fingerprint: "stale".into(),
    };
    assert_eq!(
        client.workflows(stale).unwrap_err().code(),
        ErrorCode::Conflict
    );

    approve(&client, "W");
    assert!(summary(&client, "W").approved);
    let id = start(&client, "W");
    wait_status(&client, &id, WorkflowRunStatus::Completed);
    assert!(f.path("ran").exists());

    // Evidence pages resume from the cursor and deliver each row once.
    let mut cursor = 0;
    let mut sequences = Vec::new();
    let mut text = String::new();
    loop {
        let next = page(&client, &id, cursor, 2);
        for row in &next.evidence {
            sequences.push(row.sequence);
            if let WorkflowEvidenceData::Log { text: t, .. } = &row.data {
                text.push_str(t);
            }
        }
        assert!(next.evidence.len() <= 2);
        cursor = next.next_cursor;
        if next.finished {
            break;
        }
        assert!(!next.evidence.is_empty(), "stalled before finishing");
    }
    assert!(sequences.windows(2).all(|w| w[1] == w[0] + 1) && sequences[0] == 1);
    assert!(text.contains("hello"));
    assert!(page(&client, &id, cursor, 10).evidence.is_empty());

    f.workflow("w.yml", "W", "echo changed; touch ran2");
    assert!(!summary(&client, "W").approved);
    let refused = start(&client, "W");
    wait_status(&client, &refused, WorkflowRunStatus::Skipped);
    assert!(!f.path("ran2").exists());

    approve(&client, "W");
    call(
        &client,
        WorkflowCommand::Revoke {
            workflow: "W".into(),
        },
    );
    assert!(!summary(&client, "W").approved);
}

#[test]
fn approvals_survive_a_restart_of_the_runtime() {
    let f = Fixture::new();
    f.workflow("w.yml", "W", "echo ok");
    let first = f.client(&Runtime::default().with_workflows(f.storage()));
    approve(&first, "W");
    let second = f.client(&Runtime::default().with_workflows(f.storage()));
    assert!(summary(&second, "W").approved);
    assert!(
        !f.vault
            .path()
            .join(".lapis/workflows")
            .read_dir()
            .unwrap()
            .any(|e| { e.unwrap().file_name().to_string_lossy().contains("approv") }),
        "approvals must stay outside the vault"
    );
}

#[test]
fn runs_outlive_their_client_and_closing_the_vault_cancels_them() {
    let f = Fixture::new();
    f.workflow("w.yml", "Slow", "echo $$ > pid; sleep 300");
    let runtime = Runtime::default().with_workflows(f.storage());
    let vault = runtime.admit(f.id, f.vault.path()).unwrap();
    let client = vault.attach().unwrap();
    approve(&client, "Slow");
    let id = start(&client, "Slow");
    let pid = pid_of(&f.path("pid"));
    wait_status(&client, &id, WorkflowRunStatus::Running);

    client.detach().unwrap();
    let other = vault.attach().unwrap();
    assert_eq!(status(&other, &id), WorkflowRunStatus::Running);
    assert!(alive(&pid));

    runtime.close_vault(f.id).unwrap();
    wait("the run's process to end", || !alive(&pid));
}

#[test]
fn concurrency_and_history_are_bounded_and_cancel_is_visible() {
    let f = Fixture::new();
    f.workflow("slow.yml", "Slow", "sleep 300");
    f.workflow("quick.yml", "Quick", "true");
    let client = f.client(&Runtime::default().with_workflows(f.storage().with_limits(2, 1)));
    approve(&client, "Slow");
    approve(&client, "Quick");

    let slow = start(&client, "Slow");
    wait_status(&client, &slow, WorkflowRunStatus::Running);
    let busy = client.workflows(WorkflowCommand::Run {
        workflow: "Quick".into(),
    });
    assert_eq!(busy.unwrap_err().code(), ErrorCode::Busy);

    call(
        &client,
        WorkflowCommand::Cancel {
            run_id: slow.clone(),
        },
    );
    wait_status(&client, &slow, WorkflowRunStatus::Cancelled);
    assert_eq!(
        client
            .workflows(WorkflowCommand::Cancel {
                run_id: "missing".into()
            })
            .unwrap_err()
            .code(),
        ErrorCode::NotFound
    );

    for _ in 0..3 {
        let id = start(&client, "Quick");
        wait_status(&client, &id, WorkflowRunStatus::Completed);
    }
    assert!(runs(&client).len() <= 2, "history must stay within the cap");
}
