use reqwest::Method;
use reqwest::header::{HeaderName, HeaderValue};
use serde_json::Value;
use url::Url;

use super::super::ActionContext;

/// A validated `with` map.
pub(super) struct Request {
    pub url: Url,
    pub method: Method,
    pub headers: Vec<(HeaderName, HeaderValue)>,
    pub body: Option<String>,
    pub json_body: bool,
    pub expect: Vec<u16>,
}

fn string<'a>(ctx: &'a ActionContext<'_>, key: &str) -> Option<&'a str> {
    ctx.action.with.get(key).and_then(Value::as_str)
}

pub(super) fn read(ctx: &ActionContext<'_>) -> Result<Request, String> {
    let url = string(ctx, "url").ok_or("`webhook` needs a string `with.url`")?;
    let url = Url::parse(url).map_err(|error| format!("invalid URL: {error}"))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("only http and https URLs are allowed".into());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("a URL must not carry credentials; use a header".into());
    }
    let method = string(ctx, "method").unwrap_or("POST").to_ascii_uppercase();
    let method =
        Method::from_bytes(method.as_bytes()).map_err(|_| format!("invalid method `{method}`"))?;
    let mut headers = Vec::new();
    if let Some(map) = ctx.action.with.get("headers").and_then(Value::as_object) {
        for (name, value) in map {
            let text = value.as_str().ok_or("header values must be strings")?;
            headers.push((
                HeaderName::from_bytes(name.as_bytes())
                    .map_err(|_| format!("invalid header name `{name}`"))?,
                HeaderValue::from_str(text)
                    .map_err(|_| format!("invalid value for header `{name}`"))?,
            ));
        }
    }
    let (body, json_body) = match ctx.action.with.get("body") {
        None | Some(Value::Null) => (None, false),
        Some(Value::String(text)) => (Some(text.clone()), false),
        Some(other) => (Some(other.to_string()), true),
    };
    let expect = match ctx.action.with.get("expect") {
        None => Vec::new(),
        Some(Value::Array(items)) => items.iter().filter_map(status).collect(),
        Some(one) => status(one).into_iter().collect(),
    };
    Ok(Request {
        url,
        method,
        headers,
        body,
        json_body,
        expect,
    })
}

fn status(value: &Value) -> Option<u16> {
    value.as_u64().and_then(|n| u16::try_from(n).ok())
}
