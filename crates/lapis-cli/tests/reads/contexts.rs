use super::*;
use std::{os::unix::fs::PermissionsExt, path::Path, process::Output};

fn command(config: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_lapis"));
    command
        .env("XDG_CONFIG_HOME", config)
        .env("HOME", config)
        .kill_on_drop(true);
    command
}

async fn cli(config: &Path, args: &[&str]) -> Output {
    tokio::time::timeout(Duration::from_secs(5), command(config).args(args).output())
        .await
        .unwrap()
        .unwrap()
}

fn rejects(output: Output, code: i32, message: &str) {
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains(message),
        "{output:?}"
    );
}

fn success(output: Output) -> Vec<u8> {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

fn private_file(path: &Path, data: impl AsRef<[u8]>) {
    fs::write(path, data).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
}

async fn save(config: &Path, name: &str, host: &Fixture) {
    let token_path = config.join(format!("{name}.token"));
    private_file(&token_path, &host.token);
    success(
        cli(
            config,
            &[
                "context",
                "set",
                name,
                "--target",
                &host.base,
                "--vault",
                &host.vault.to_string(),
                "--token-file",
                token_path.to_str().unwrap(),
            ],
        )
        .await,
    );
}

#[tokio::test]
async fn switching_contexts_selects_the_saved_host_and_vault() {
    let config = tempfile::tempdir().unwrap();
    let config = config.path();
    let personal = Fixture::start().await;
    let work = Fixture::start().await;
    let work_text = "# Work 🪨\r\nno final newline";
    fs::write(work.root.path().join("note.md"), work_text).unwrap();
    save(config, "personal", &personal).await;
    save(config, "work", &work).await;
    let read = ["note", "read", "--path", "note.md"];

    success(cli(config, &["context", "use", "personal"]).await);
    assert_eq!(
        success(cli(config, &read).await),
        "# Exact 🪨\r\nno final newline".as_bytes()
    );
    assert_eq!(
        success(
            cli(
                config,
                &["--context", "work", "note", "read", "--path", "note.md"]
            )
            .await
        ),
        work_text.as_bytes()
    );
    assert_eq!(
        success(cli(config, &read).await),
        "# Exact 🪨\r\nno final newline".as_bytes()
    );
    success(cli(config, &["context", "use", "work"]).await);
    assert_eq!(success(cli(config, &read).await), work_text.as_bytes());
}

#[tokio::test]
async fn active_context_routes_plugin_writes_and_mcp_to_the_selected_host() {
    use rmcp::{
        ClientLifecycleMode, ClientServiceExt, model::CallToolRequestParams,
        transport::async_rw::AsyncRwTransport,
    };

    let config = tempfile::tempdir().unwrap();
    let config = config.path();
    let personal = Fixture::start_with_services(true).await;
    let work = Fixture::start_with_services(true).await;
    save(config, "personal", &personal).await;
    save(config, "work", &work).await;
    success(cli(config, &["context", "use", "work"]).await);

    success(
        cli(
            config,
            &[
                "notes",
                "create",
                "--path",
                "created.md",
                "--text",
                "through work",
            ],
        )
        .await,
    );
    assert!(!personal.root.path().join("created.md").exists());
    assert_eq!(
        fs::read(work.root.path().join("created.md")).unwrap(),
        b"through work"
    );

    let output = cli(
        config,
        &[
            "notes",
            "create",
            "--path",
            "explicit.md",
            "--text",
            "test",
            "--vault",
            &personal.vault.to_string(),
        ],
    )
    .await;
    rejects(output, 6, "Vault is not admitted");
    assert!(!work.root.path().join("explicit.md").exists());

    let mut child = command(config)
        .args(["mcp", "serve", "--stdio"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        let transport =
            AsyncRwTransport::new_client(child.stdout.take().unwrap(), child.stdin.take().unwrap());
        let client =
            ().serve_with_lifecycle(transport, ClientLifecycleMode::Initialize)
                .await
                .unwrap();
        let args = serde_json::json!({"vault_id":work.vault, "path":"created.md"});
        let reply = client
            .call_tool(
                CallToolRequestParams::new("read_note")
                    .with_arguments(args.as_object().unwrap().clone()),
            )
            .await
            .unwrap();
        assert_eq!(
            reply.structured_content.unwrap()["outcome"]["value"]["text"],
            "through work"
        );
        client.cancel().await.unwrap();
        let output = child.wait_with_output().await.unwrap();
        assert!(
            output.status.success() && output.stderr.is_empty(),
            "{output:?}"
        );
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn plugin_help_describes_only_the_selected_vault() {
    let config = tempfile::tempdir().unwrap();
    let config = config.path();
    let work = Fixture::start_with_services(true).await;
    save(config, "work", &work).await;
    success(cli(config, &["context", "use", "work"]).await);

    let help = success(cli(config, &["notes", "create", "--help"]).await);
    assert!(String::from_utf8_lossy(&help).contains("--path"));
    assert!(!String::from_utf8_lossy(&help).contains("Offline command reference"));

    let absent = Uuid::new_v4().to_string();
    for args in [
        vec!["notes", "create", "--vault", &absent, "--help"],
        vec!["help", "notes", "create", "--vault", &absent],
    ] {
        rejects(cli(config, &args).await, 6, "Vault is not admitted");
    }
}

#[tokio::test]
async fn explicit_flags_override_defaults_without_carrying_credentials_across_hosts() {
    let config = tempfile::tempdir().unwrap();
    let config = config.path();
    let personal = Fixture::start().await;
    let work = Fixture::start().await;
    save(config, "personal", &personal).await;
    save(config, "work", &work).await;
    success(cli(config, &["context", "use", "personal"]).await);
    let work_file = config.join("work.token");
    let work_file = work_file.to_str().unwrap();
    rejects(
        cli(config, &["--target", &work.base, "capabilities"]).await,
        2,
        "credential source",
    );
    rejects(
        cli(
            config,
            &[
                "--target",
                &work.base,
                "--token-file",
                work_file,
                "note",
                "read",
                "--path",
                "note.md",
            ],
        )
        .await,
        2,
        "Supply --vault",
    );
    rejects(
        cli(
            config,
            &[
                "--context",
                "personal",
                "note",
                "read",
                "--path",
                "note.md",
                "--target",
                &work.base,
            ],
        )
        .await,
        2,
        "Use either --context or --target",
    );

    rejects(
        cli(config, &["--token-file", work_file, "capabilities"]).await,
        3,
        "credential",
    );
    let output = cli(
        config,
        &[
            "note",
            "read",
            "--vault",
            &work.vault.to_string(),
            "--path",
            "note.md",
        ],
    )
    .await;
    rejects(output, 6, "Content access is not permitted");
    assert_eq!(
        success(cli(config, &["note", "read", "--path", "note.md"]).await),
        "# Exact 🪨\r\nno final newline".as_bytes()
    );
    personal.grants.revoke(personal.grant).unwrap();
    rejects(cli(config, &["capabilities"]).await, 3, "credential");
}

#[tokio::test]
async fn context_management_persists_private_state_and_recovers_the_desktop_default() {
    let temp = tempfile::tempdir().unwrap();
    let config = temp.path();
    let desktop = Fixture::start().await;
    let port_state = config.join(".local/state/lapis");
    fs::create_dir_all(&port_state).unwrap();
    let file = config.join("desktop.token");
    private_file(&file, &desktop.token);
    private_file(
        &port_state.join("desktop.json"),
        serde_json::to_vec(&serde_json::json!({
            "version":1,"origin":desktop.base,"token_file":file
        }))
        .unwrap(),
    );

    let desktop_id = desktop.vault.to_string();
    let local_args = [
        "context",
        "set",
        "local",
        "--target",
        "desktop",
        "--vault",
        &desktop_id,
    ];
    let other_args = [
        "context",
        "set",
        "other",
        "--target",
        "https://notes.example",
    ];
    let (local, other) = tokio::join!(cli(config, &local_args), cli(config, &other_args));
    success(local);
    success(other);
    success(cli(config, &["context", "use", "local"]).await);
    let list = success(cli(config, &["context", "list", "--json"]).await);
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&list).unwrap(),
        serde_json::json!([
            {"name":"local","target":"desktop","vault":desktop.vault,"active":true,"has_token_file":false},
            {"name":"other","target":"https://notes.example","vault":null,"active":false,"has_token_file":false}
        ])
    );
    let store = config.join("lapis/contexts.json");
    assert_eq!(
        fs::metadata(&store).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert!(!fs::read_to_string(store).unwrap().contains(&desktop.token));
    assert_eq!(
        success(cli(config, &["note", "read", "--path", "note.md"]).await),
        "# Exact 🪨\r\nno final newline".as_bytes()
    );
    rejects(
        cli(config, &["context", "remove", "local"]).await,
        2,
        "active",
    );
    success(cli(config, &["context", "clear"]).await);
    success(cli(config, &["capabilities"]).await);
    assert_eq!(
        success(cli(config, &["context", "show", "--json"]).await),
        b"null\n"
    );
    rejects(cli(config, &["note", "list"]).await, 2, "Supply --vault");
    success(cli(config, &["context", "remove", "local"]).await);
    rejects(
        cli(config, &["--context", "local", "capabilities"]).await,
        2,
        "Unknown CLI context",
    );
}

#[tokio::test]
async fn unusable_context_state_preserves_explicit_targets_and_offline_commands() {
    let temp = tempfile::tempdir().unwrap();
    let config = temp.path();
    let host = Fixture::start().await;
    save(config, "work", &host).await;
    let file = config.join("lapis/contexts.json");
    private_file(&file, "{broken");
    rejects(
        cli(config, &["capabilities"]).await,
        2,
        "Invalid CLI contexts file",
    );
    let output = cli(config, &["mcp", "serve", "--stdio"]).await;
    assert!(output.stdout.is_empty());
    rejects(output, 2, "Invalid CLI contexts file");
    rejects(
        cli(config, &["context", "clear"]).await,
        2,
        "Invalid CLI contexts file",
    );
    assert_eq!(fs::read(&file).unwrap(), b"{broken");
    success(cli(config, &["notes", "create", "--help"]).await);
    assert!(success(cli(config, &["cli", "status"]).await).starts_with(b"Not installed"));

    let file_token = config.join("work.token");
    success(
        cli(
            config,
            &[
                "--target",
                &host.base,
                "--token-file",
                file_token.to_str().unwrap(),
                "capabilities",
            ],
        )
        .await,
    );
    fs::remove_file(&file).unwrap();
    std::os::unix::fs::symlink(&file_token, &file).unwrap();
    rejects(
        cli(config, &["context", "list"]).await,
        7,
        "configuration directory and permissions",
    );
    assert_eq!(fs::read_to_string(&file_token).unwrap(), host.token);
}
