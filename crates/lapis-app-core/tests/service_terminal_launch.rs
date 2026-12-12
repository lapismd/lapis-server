use lapis_app_core::services::{Runtime, ShellCommand, TerminalLaunchError};
use lapis_app_protocol::terminal::{TerminalCommand as C, TerminalValue};
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
use uuid::Uuid;

fn create(client: &lapis_app_core::services::Client) -> lapis_app_core::services::Result<Uuid> {
    match client.terminal(C::Create {
        cwd: None,
        cols: 80,
        rows: 24,
    })? {
        TerminalValue::Created { session_id } => Ok(session_id),
        _ => panic!("missing terminal"),
    }
}

fn output(client: &lapis_app_core::services::Client, id: Uuid) -> String {
    let deadline = Instant::now() + Duration::from_secs(8);
    let (mut cursor, mut bytes) = (0, vec![]);
    loop {
        let read = client
            .terminal_output(id, cursor, Duration::from_millis(100))
            .unwrap();
        cursor = read.cursor;
        bytes.extend(read.bytes);
        if !read.running {
            return String::from_utf8_lossy(&bytes).into_owned();
        }
        assert!(Instant::now() < deadline, "shell did not finish");
    }
}

#[test]
fn the_launch_factory_is_resolved_for_every_create() {
    let dir = tempfile::tempdir().unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = calls.clone();
    let runtime = Runtime::default().with_terminal_launch(move |root, _| {
        assert!(root.is_absolute());
        let call = seen.fetch_add(1, Ordering::SeqCst) + 1;
        let mut shell = ShellCommand::login_interactive(Path::new("/bin/sh"));
        shell.args = ["-c", "printf 'LAUNCH:%s\\n' \"$CALL\""]
            .map(Into::into)
            .into();
        shell.env.push(("CALL".into(), call.to_string().into()));
        Ok(shell)
    });
    let client = runtime
        .admit(Uuid::new_v4(), dir.path())
        .unwrap()
        .attach()
        .unwrap();
    let first = create(&client).unwrap();
    let second = create(&client).unwrap();
    assert!(output(&client, first).contains("LAUNCH:1\r\n"));
    assert!(output(&client, second).contains("LAUNCH:2\r\n"));
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[test]
fn a_refused_launch_fails_that_create_without_starting_a_shell() {
    let dir = tempfile::tempdir().unwrap();
    let refuse = Arc::new(AtomicUsize::new(1));
    let state = refuse.clone();
    let runtime = Runtime::default().with_terminal_launch(move |_, _| {
        if state.load(Ordering::SeqCst) == 1 {
            return Err(TerminalLaunchError::new("Terminal shell is not executable"));
        }
        let mut shell = ShellCommand::login_interactive(Path::new("/bin/sh"));
        shell.args = ["-c", "exit 0"].map(Into::into).into();
        Ok(shell)
    });
    let client = runtime
        .admit(Uuid::new_v4(), dir.path())
        .unwrap()
        .attach()
        .unwrap();
    let error = create(&client).unwrap_err();
    assert_eq!(error.to_string(), "Terminal shell is not executable");
    refuse.store(0, Ordering::SeqCst);
    assert!(create(&client).is_ok());
}
