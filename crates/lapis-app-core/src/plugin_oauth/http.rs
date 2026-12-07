use super::upstream;
use lapis_app_protocol::ServiceError;
use std::time::Duration;

/// Upper bound for a provider response forwarded to a plugin.
pub const MAX_RESPONSE_BYTES: usize = 8 * 1024 * 1024;

pub struct HttpRequest {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
}

pub struct HttpResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// Outbound HTTP for token, identity, revocation and fenced plugin requests.
/// Implementations must not follow redirects, so a bearer never leaves its origin.
#[async_trait::async_trait]
pub trait OAuthHttp: Send + Sync {
    async fn send(&self, request: HttpRequest) -> Result<HttpResponse, ServiceError>;
}

pub struct ReqwestHttp(reqwest::Client);

impl ReqwestHttp {
    pub fn new() -> std::io::Result<Self> {
        reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .https_only(true)
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .build()
            .map(Self)
            .map_err(std::io::Error::other)
    }
}

#[async_trait::async_trait]
impl OAuthHttp for ReqwestHttp {
    async fn send(&self, request: HttpRequest) -> Result<HttpResponse, ServiceError> {
        let method = reqwest::Method::from_bytes(request.method.as_bytes())
            .map_err(|_| upstream("Invalid OAuth request method"))?;
        let mut builder = self.0.request(method, &request.url);
        for (name, value) in &request.headers {
            builder = builder.header(name, value);
        }
        if let Some(body) = request.body {
            builder = builder.body(body);
        }
        let mut response = builder
            .send()
            .await
            .map_err(|_| upstream("The OAuth provider could not be reached"))?;
        let status = response.status().as_u16();
        let headers = response
            .headers()
            .iter()
            .filter_map(|(name, value)| {
                Some((name.as_str().to_owned(), value.to_str().ok()?.to_owned()))
            })
            .collect();
        let mut body = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| upstream("The OAuth provider response was interrupted"))?
        {
            if body.len() + chunk.len() > MAX_RESPONSE_BYTES {
                return Err(upstream("The OAuth provider response exceeds the limit"));
            }
            body.extend_from_slice(&chunk);
        }
        Ok(HttpResponse {
            status,
            headers,
            body,
        })
    }
}
