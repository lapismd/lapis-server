mod common;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use common::{Collect, definition};
use lapis_workflow_core::executor::{
    ActionContext, CancelToken, Executor, Outcome, WebhookConfig, WebhookExecutor,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const SECRET: &str = "s3cr3t-token-value";

/// A tiny HTTP server answering every request with `response(request_text)`.
struct Server {
    port: u16,
    requests: Arc<Mutex<Vec<String>>>,
}

async fn serve(response: fn(&str) -> String) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let requests = Arc::new(Mutex::new(Vec::new()));
    let seen = requests.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                return;
            };
            let seen = seen.clone();
            tokio::spawn(async move {
                let mut buffer = vec![0u8; 16 * 1024];
                let mut used = 0;
                loop {
                    let n = socket.read(&mut buffer[used..]).await.unwrap_or(0);
                    used += n;
                    let text = String::from_utf8_lossy(&buffer[..used]).to_string();
                    if n == 0 || text.contains("\r\n\r\n") && body_complete(&text) {
                        seen.lock().unwrap().push(text.clone());
                        let reply = response(&text);
                        let _ = socket.write_all(reply.as_bytes()).await;
                        let _ = socket.shutdown().await;
                        return;
                    }
                }
            });
        }
    });
    Server { port, requests }
}

fn body_complete(request: &str) -> bool {
    let (head, body) = request.split_once("\r\n\r\n").unwrap();
    let length = head
        .lines()
        .find_map(|l| {
            l.to_ascii_lowercase()
                .strip_prefix("content-length:")
                .map(|v| v.trim().parse::<usize>().unwrap())
        })
        .unwrap_or(0);
    body.len() >= length
}

fn http(status: &str, extra: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\n{extra}content-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn open() -> WebhookConfig {
    WebhookConfig {
        allowed_hosts: vec!["127.0.0.1".into()],
        allow_private: true,
        ..WebhookConfig::default()
    }
}

async fn run(config: WebhookConfig, with: &str) -> (Outcome, String) {
    let def = definition(&format!(
        "  - id: hook\n    uses: webhook\n    with: {with}\n"
    ));
    let dir = tempfile::tempdir().unwrap();
    let (sink, env, cancel) = (Collect::default(), BTreeMap::new(), CancelToken::default());
    let secrets = vec![SECRET.to_string()];
    let ctx = ActionContext {
        action: &def.actions[0],
        vault_root: dir.path(),
        secrets: &secrets,
        env: &env,
        cancel: &cancel,
        sink: &sink,
    };
    let outcome = WebhookExecutor::new(config).execute(&ctx).await;
    (outcome, sink.text())
}

fn url(server: &Server, path: &str) -> String {
    format!("http://127.0.0.1:{}{path}", server.port)
}

#[tokio::test]
async fn sends_one_request_with_method_headers_and_body() {
    let server = serve(|_| http("200 OK", "", "done")).await;
    let with = format!(
        "{{ url: \"{}\", method: put, headers: {{ x-token: \"{SECRET}\" }}, body: \"hello\" }}",
        url(&server, "/hook?a=1")
    );
    let (outcome, evidence) = run(open(), &with).await;
    assert_eq!(outcome, Outcome::Succeeded);
    assert!(evidence.contains("-> 200") && evidence.contains("done"));
    let requests = server.requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    let sent = requests[0].to_ascii_lowercase();
    assert!(sent.starts_with("put /hook?a=1 "), "{sent}");
    assert!(sent.contains(&format!("x-token: {SECRET}")) && sent.ends_with("hello"));
}

#[tokio::test]
async fn a_secret_never_reaches_evidence_even_when_the_server_echoes_it() {
    let server = serve(|request| {
        let token = request
            .split("x-token: ")
            .nth(1)
            .and_then(|r| r.lines().next())
            .unwrap_or("");
        http(
            "500 Internal Server Error",
            "",
            &format!("bad token {token}"),
        )
    })
    .await;
    let with = format!(
        "{{ url: \"{}?key={SECRET}\", headers: {{ X-Token: \"{SECRET}\" }} }}",
        url(&server, "/x")
    );
    let (outcome, evidence) = run(open(), &with).await;
    let Outcome::Failed { message, .. } = outcome else {
        panic!("expected failure")
    };
    assert!(evidence.contains("bad token ***"), "{evidence}");
    assert!(!evidence.contains(SECRET) && !message.contains(SECRET));
}

#[tokio::test]
async fn non_success_fails_unless_expected() {
    let server = serve(|_| http("404 Not Found", "", "")).await;
    let base = url(&server, "/missing");
    let (outcome, _) = run(open(), &format!("{{ url: \"{base}\" }}")).await;
    assert!(matches!(outcome, Outcome::Failed { message, .. } if message.contains("404")));
    let (outcome, _) = run(
        open(),
        &format!("{{ url: \"{base}\", expect: [404, 410] }}"),
    )
    .await;
    assert_eq!(outcome, Outcome::Succeeded);
    let (outcome, _) = run(open(), &format!("{{ url: \"{base}\", expect: 200 }}")).await;
    assert!(matches!(outcome, Outcome::Failed { .. }));
}

#[tokio::test]
async fn a_redirect_is_the_result_and_is_never_followed() {
    let server = serve(|_| {
        http(
            "302 Found",
            "location: http://127.0.0.1:1/elsewhere\r\n",
            "",
        )
    })
    .await;
    let base = url(&server, "/r");
    let (outcome, _) = run(open(), &format!("{{ url: \"{base}\" }}")).await;
    assert!(matches!(outcome, Outcome::Failed { message, .. } if message.contains("302")));
    let (outcome, _) = run(open(), &format!("{{ url: \"{base}\", expect: 302 }}")).await;
    assert_eq!(outcome, Outcome::Succeeded);
    assert_eq!(server.requests.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn a_host_off_the_allowlist_fails_before_connecting() {
    let server = serve(|_| http("200 OK", "", "")).await;
    let with = format!("{{ url: \"{}\" }}", url(&server, "/"));
    for hosts in [
        vec![],
        vec!["example.com".to_string()],
        vec!["*.0.0.1".to_string()],
    ] {
        let config = WebhookConfig {
            allowed_hosts: hosts,
            allow_private: true,
            ..WebhookConfig::default()
        };
        let (outcome, _) = run(config, &with).await;
        assert!(
            matches!(outcome, Outcome::Failed { message, .. } if message.contains("allowlist"))
        );
    }
    assert!(server.requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn private_addresses_are_refused_after_resolution_unless_allowed() {
    let server = serve(|_| http("200 OK", "", "")).await;
    let strict = WebhookConfig {
        allowed_hosts: vec!["127.0.0.1".into(), "localhost".into()],
        allow_private: false,
        ..WebhookConfig::default()
    };
    for host in ["127.0.0.1", "localhost"] {
        let with = format!("{{ url: \"http://{host}:{}/\" }}", server.port);
        let (outcome, _) = run(strict.clone(), &with).await;
        let Outcome::Failed { message, .. } = outcome else {
            panic!("{host} must be refused")
        };
        assert!(message.contains("non-public"), "{host}: {message}");
    }
    assert!(server.requests.lock().unwrap().is_empty());
    for blocked in [
        "http://[::1]/",
        "http://169.254.169.254/",
        "http://10.0.0.5/",
        "http://0.0.0.0/",
    ] {
        let config = WebhookConfig {
            allowed_hosts: vec![
                "::1".into(),
                "169.254.169.254".into(),
                "10.0.0.5".into(),
                "0.0.0.0".into(),
            ],
            ..WebhookConfig::default()
        };
        let (outcome, _) = run(config, &format!("{{ url: \"{blocked}\" }}")).await;
        assert!(
            matches!(outcome, Outcome::Failed { message, .. } if message.contains("non-public")),
            "{blocked}"
        );
    }
}

#[tokio::test]
async fn the_recorded_response_is_capped() {
    let server = serve(|_| http("200 OK", "", &"x".repeat(20_000))).await;
    let with = format!("{{ url: \"{}\" }}", url(&server, "/big"));
    let (outcome, evidence) = run(open(), &with).await;
    assert_eq!(outcome, Outcome::Succeeded);
    assert!(evidence.contains("[response truncated]"));
    assert!(evidence.len() < 9 * 1024, "{}", evidence.len());
}

#[tokio::test]
async fn credentials_in_the_url_and_other_schemes_are_refused() {
    for bad in [
        "http://user:pw@127.0.0.1/",
        "ftp://127.0.0.1/",
        "file:///etc/passwd",
    ] {
        let (outcome, _) = run(open(), &format!("{{ url: \"{bad}\" }}")).await;
        assert!(matches!(outcome, Outcome::Failed { .. }), "{bad}");
    }
}
