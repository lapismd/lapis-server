use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use uuid::Uuid;

/// Renderer commands. The renderer never receives or supplies a token.
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PluginOAuthCommand {
    Start {
        plugin: String,
        provider: String,
        scopes: Vec<String>,
    },
    Attempt {
        plugin: String,
        attempt: Uuid,
    },
    List {
        plugin: String,
    },
    Fetch {
        plugin: String,
        connection: Uuid,
        url: String,
        #[serde(default)]
        method: Option<String>,
        #[serde(default)]
        headers: BTreeMap<String, String>,
        #[serde(default)]
        body: Option<String>,
    },
    Disconnect {
        plugin: String,
        connection: Uuid,
    },
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct OAuthAccount {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
}

/// A linked account as the renderer sees it: no token material.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct ConnectionSummary {
    pub id: Uuid,
    pub provider: String,
    pub account: OAuthAccount,
    pub scopes: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<i64>,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AttemptState {
    Pending,
    Connected,
    Failed,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PluginOAuthReply {
    Started {
        attempt: Uuid,
        url: String,
    },
    Attempt {
        status: AttemptState,
        #[serde(skip_serializing_if = "Option::is_none")]
        connection: Option<ConnectionSummary>,
        #[serde(skip_serializing_if = "Option::is_none")]
        message: Option<String>,
    },
    Connections {
        connections: Vec<ConnectionSummary>,
    },
    Response {
        status: u16,
        headers: BTreeMap<String, String>,
        body: String,
    },
    Done,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct ProviderSummary {
    pub id: String,
    pub scopes: Vec<String>,
}

/// What the renderer may offer: admitted plugins and their providers.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Availability {
    pub plugins: Vec<String>,
    pub providers: Vec<ProviderSummary>,
}
