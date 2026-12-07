use zeroize::Zeroizing;

/// One confidential OAuth 2.0 authorization-code provider. Hosts build it from
/// installation configuration; its secret never reaches a renderer.
pub struct Provider {
    pub id: String,
    pub client_id: String,
    pub client_secret: Zeroizing<String>,
    pub authorize_url: String,
    pub token_url: String,
    pub revoke_url: Option<String>,
    /// Returns `{ sub, email? }` for the signed-in account.
    pub userinfo_url: String,
    /// Host-owned scopes added to consent so the account can be identified.
    pub identity_scopes: Vec<String>,
    /// Scopes plugins may request.
    pub scopes: Vec<String>,
    /// Origins authenticated requests may reach, such as `https://people.googleapis.com`.
    pub origins: Vec<String>,
    /// Plugin ids admitted to this provider.
    pub plugins: Vec<String>,
    pub authorize_params: Vec<(String, String)>,
}

impl Provider {
    /// Google People access for the admitted plugins, using a "Web application"
    /// client whose redirect URI is the host's callback.
    pub fn google(
        client_id: String,
        client_secret: Zeroizing<String>,
        plugins: Vec<String>,
    ) -> Self {
        Self {
            id: "google".into(),
            client_id,
            client_secret,
            authorize_url: "https://accounts.google.com/o/oauth2/v2/auth".into(),
            token_url: "https://oauth2.googleapis.com/token".into(),
            revoke_url: Some("https://oauth2.googleapis.com/revoke".into()),
            userinfo_url: "https://openidconnect.googleapis.com/v1/userinfo".into(),
            identity_scopes: vec!["openid".into(), "email".into()],
            scopes: vec![
                "https://www.googleapis.com/auth/contacts.readonly".into(),
                "https://www.googleapis.com/auth/contacts".into(),
            ],
            origins: vec!["https://people.googleapis.com".into()],
            plugins,
            authorize_params: vec![
                ("access_type".into(), "offline".into()),
                ("prompt".into(), "consent".into()),
            ],
        }
    }

    pub(super) fn admits(&self, plugin: &str) -> bool {
        self.plugins.iter().any(|id| id == plugin)
    }
}

/// Plugin and provider identifiers share the lowercase manifest id alphabet.
pub(super) fn valid_id(id: &str) -> bool {
    let mut bytes = id.bytes();
    id.len() <= 128
        && bytes
            .next()
            .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Parse the installation allow-list, such as `contacts,tasks`.
pub fn parse_plugins(input: &str) -> Option<Vec<String>> {
    let mut plugins = Vec::new();
    for id in input.split(',').map(str::trim).filter(|id| !id.is_empty()) {
        if !valid_id(id) || plugins.len() >= 64 {
            return None;
        }
        if !plugins.iter().any(|known| known == id) {
            plugins.push(id.to_owned());
        }
    }
    Some(plugins)
}
