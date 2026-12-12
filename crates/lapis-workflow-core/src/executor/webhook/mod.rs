//! The `webhook` executor (SRV-WFL-017).
//!
//! One request to an operator-allowlisted host. Redirects are never followed,
//! non-public addresses are refused after DNS resolution, the recorded
//! response is capped and named secrets are masked in everything recorded.

mod net;
mod request;

use async_trait::async_trait;
use reqwest::redirect::Policy;

use super::{ActionContext, Executor, Outcome, Redactor};
use crate::run::Stream;
use request::Request;

/// Operator policy; the default refuses every host.
#[derive(Debug, Clone)]
pub struct WebhookConfig {
    /// Exact hosts or `*.suffix` entries. Empty refuses everything.
    pub allowed_hosts: Vec<String>,
    /// Permits loopback, private and link-local destinations.
    pub allow_private: bool,
    /// Response bytes kept as evidence.
    pub max_response_bytes: usize,
}

impl Default for WebhookConfig {
    fn default() -> Self {
        Self {
            allowed_hosts: Vec::new(),
            allow_private: false,
            max_response_bytes: 8 * 1024,
        }
    }
}

pub struct WebhookExecutor {
    config: WebhookConfig,
}

impl WebhookExecutor {
    pub fn new(config: WebhookConfig) -> Self {
        Self { config }
    }
}

fn failed(ctx: &ActionContext<'_>, message: impl AsRef<str>) -> Outcome {
    Outcome::Failed {
        message: Redactor::redact(ctx.secrets, message.as_ref()),
        exit_code: None,
    }
}

/// Reads at most `cap` bytes; the rest is dropped and flagged.
async fn read_body(
    mut response: reqwest::Response,
    cap: usize,
) -> Result<(Vec<u8>, bool), reqwest::Error> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        let room = cap.saturating_sub(body.len());
        if chunk.len() > room {
            body.extend_from_slice(&chunk[..room]);
            return Ok((body, true));
        }
        body.extend_from_slice(&chunk);
    }
    Ok((body, false))
}

impl WebhookExecutor {
    async fn send(&self, ctx: &ActionContext<'_>, request: Request) -> Outcome {
        let addrs = match net::resolve(&request.url, self.config.allow_private).await {
            Ok(addrs) => addrs,
            Err(message) => return failed(ctx, message),
        };
        let mut client = reqwest::Client::builder()
            .redirect(Policy::none())
            .no_proxy()
            .user_agent("lapis-workflow");
        if let Some(domain) = request.url.domain() {
            client = client.resolve_to_addrs(domain, &addrs);
        }
        let Ok(client) = client.build() else {
            return failed(ctx, "could not build the HTTP client");
        };
        let mut builder = client.request(request.method.clone(), request.url.clone());
        for (name, value) in &request.headers {
            builder = builder.header(name, value);
        }
        if request.json_body && !request.headers.iter().any(|(n, _)| n == "content-type") {
            builder = builder.header("content-type", "application/json");
        }
        if let Some(body) = &request.body {
            builder = builder.body(body.clone());
        }
        let target = format!(
            "{} {}{}",
            request.method,
            request.url.host_str().unwrap_or(""),
            request.url.path()
        );
        let line = Redactor::redact(ctx.secrets, &format!("{target}\n"));
        ctx.sink.log(Stream::Stdout, line);
        let exchange = async {
            let response = builder.send().await?;
            let status = response.status().as_u16();
            let (body, truncated) = read_body(response, self.config.max_response_bytes).await?;
            Ok::<_, reqwest::Error>((status, body, truncated))
        };
        let result = tokio::select! {
            result = tokio::time::timeout(ctx.action.timeout(), exchange) => result,
            () = ctx.cancel.cancelled() => return Outcome::Cancelled,
        };
        let (status, body, truncated) = match result {
            Err(_) => return Outcome::TimedOut,
            Ok(Err(error)) => return failed(ctx, format!("request failed: {error}")),
            Ok(Ok(parts)) => parts,
        };
        let mut text = format!("-> {status}\n{}", String::from_utf8_lossy(&body));
        if truncated {
            text.push_str("\n[response truncated]");
        }
        text.push('\n');
        ctx.sink
            .log(Stream::Stdout, Redactor::redact(ctx.secrets, &text));
        let good = if request.expect.is_empty() {
            (200..300).contains(&status)
        } else {
            request.expect.contains(&status)
        };
        if good {
            Outcome::Succeeded
        } else {
            failed(ctx, format!("unexpected status {status}"))
        }
    }
}

#[async_trait]
impl Executor for WebhookExecutor {
    async fn execute(&self, ctx: &ActionContext<'_>) -> Outcome {
        let request = match request::read(ctx) {
            Ok(request) => request,
            Err(message) => return failed(ctx, message),
        };
        let Some(host) = request.url.host() else {
            return failed(ctx, "the URL has no host");
        };
        if !net::allowed(&self.config.allowed_hosts, &host) {
            return failed(ctx, "the host is not on the operator's allowlist");
        }
        self.send(ctx, request).await
    }
}
