//! Installation composition for host-run plugin OAuth. It fails closed: without
//! the control database, the operator master key and a provider client, no
//! OAuth route is admitted and renderers are not offered the capability.

use crate::control::{Control, PluginOAuthStore};
use lapis_app_core::plugin_oauth::{PluginOAuth, Provider, ReqwestHttp, derive_key, parse_plugins};
use std::{io, path::Path, sync::Arc};
use zeroize::Zeroizing;

pub const GOOGLE_CLIENT_ID_ENV: &str = "LAPIS_SERVER_GOOGLE_OAUTH_CLIENT_ID";
pub const GOOGLE_CLIENT_SECRET_ENV: &str = "LAPIS_SERVER_GOOGLE_OAUTH_CLIENT_SECRET";
pub const GOOGLE_CLIENT_SECRET_FILE_ENV: &str = "LAPIS_SERVER_GOOGLE_OAUTH_CLIENT_SECRET_FILE";
pub const PLUGINS_ENV: &str = "LAPIS_SERVER_OAUTH_PLUGINS";
pub const CALLBACK_PATH: &str = "/plugin-oauth/callback";

/// Read Google client settings. `Ok(None)` means the provider is not configured.
pub fn google_from_environment(
    lookup: impl Fn(&str) -> Option<String>,
) -> io::Result<Option<Provider>> {
    let Some(client_id) = lookup(GOOGLE_CLIENT_ID_ENV)
        .map(|id| id.trim().to_owned())
        .filter(|id| !id.is_empty())
    else {
        return Ok(None);
    };
    let secret = match (
        lookup(GOOGLE_CLIENT_SECRET_ENV),
        lookup(GOOGLE_CLIENT_SECRET_FILE_ENV),
    ) {
        (Some(_), Some(_)) => {
            return Err(io::Error::other(format!(
                "Set only one of {GOOGLE_CLIENT_SECRET_ENV} or {GOOGLE_CLIENT_SECRET_FILE_ENV}"
            )));
        }
        (Some(secret), None) => Zeroizing::new(secret),
        (None, Some(path)) => {
            let path = Path::new(&path);
            if !path.is_absolute() {
                return Err(io::Error::other(format!(
                    "{GOOGLE_CLIENT_SECRET_FILE_ENV} must be absolute"
                )));
            }
            Zeroizing::new(std::fs::read_to_string(path)?)
        }
        (None, None) => {
            return Err(io::Error::other(format!(
                "{GOOGLE_CLIENT_ID_ENV} requires {GOOGLE_CLIENT_SECRET_FILE_ENV} or {GOOGLE_CLIENT_SECRET_ENV}"
            )));
        }
    };
    let secret = Zeroizing::new(secret.trim().to_owned());
    if secret.is_empty() {
        return Err(io::Error::other("The Google OAuth client secret is empty"));
    }
    let plugins = parse_plugins(&lookup(PLUGINS_ENV).unwrap_or_else(|| "contacts".into()))
        .ok_or_else(|| io::Error::other(format!("Invalid {PLUGINS_ENV}")))?;
    if plugins.is_empty() {
        return Ok(None);
    }
    Ok(Some(Provider::google(client_id, secret, plugins)))
}

/// Compose the service, or `None` when any required input is missing.
pub fn compose(
    providers: Vec<Provider>,
    control: Option<Arc<Control>>,
    master_key: Option<&[u8; 32]>,
    origin: &str,
) -> io::Result<Option<Arc<PluginOAuth>>> {
    let (Some(control), Some(master_key)) = (control, master_key) else {
        return Ok(None);
    };
    if providers.is_empty() {
        return Ok(None);
    }
    Ok(Some(Arc::new(PluginOAuth::new(
        providers,
        format!("{}{CALLBACK_PATH}", origin.trim_end_matches('/')),
        Arc::new(ReqwestHttp::new()?),
        Arc::new(PluginOAuthStore(control)),
        &derive_key(master_key),
    ))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn lookup(values: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let values: HashMap<String, String> = values
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        move |key| values.get(key).cloned()
    }

    #[test]
    fn google_settings_fail_closed() {
        assert!(google_from_environment(lookup(&[])).unwrap().is_none());
        assert!(google_from_environment(lookup(&[(GOOGLE_CLIENT_ID_ENV, "id")])).is_err());
        assert!(
            google_from_environment(lookup(&[
                (GOOGLE_CLIENT_ID_ENV, "id"),
                (GOOGLE_CLIENT_SECRET_ENV, "s"),
                (GOOGLE_CLIENT_SECRET_FILE_ENV, "/s"),
            ]))
            .is_err()
        );
        let google = google_from_environment(lookup(&[
            (GOOGLE_CLIENT_ID_ENV, "id"),
            (GOOGLE_CLIENT_SECRET_ENV, "secret"),
        ]))
        .unwrap()
        .unwrap();
        assert_eq!(google.plugins, vec!["contacts".to_owned()]);
        assert!(
            google_from_environment(lookup(&[
                (GOOGLE_CLIENT_ID_ENV, "id"),
                (GOOGLE_CLIENT_SECRET_ENV, "secret"),
                (PLUGINS_ENV, ""),
            ]))
            .unwrap()
            .is_none()
        );
        assert!(
            google_from_environment(lookup(&[
                (GOOGLE_CLIENT_ID_ENV, "id"),
                (GOOGLE_CLIENT_SECRET_ENV, "secret"),
                (PLUGINS_ENV, "Bad Id"),
            ]))
            .is_err()
        );
    }

    #[tokio::test]
    async fn missing_key_or_control_leaves_oauth_unavailable() {
        let google = || {
            google_from_environment(lookup(&[
                (GOOGLE_CLIENT_ID_ENV, "id"),
                (GOOGLE_CLIENT_SECRET_ENV, "secret"),
            ]))
            .unwrap()
            .unwrap()
        };
        assert!(
            compose(vec![google()], None, Some(&[1; 32]), "https://a")
                .unwrap()
                .is_none()
        );
        let profile = tempfile::tempdir().unwrap();
        let control = Arc::new(Control::open(profile.path()).await.unwrap());
        assert!(
            compose(vec![google()], Some(control.clone()), None, "https://a")
                .unwrap()
                .is_none()
        );
        assert!(
            compose(
                Vec::new(),
                Some(control.clone()),
                Some(&[1; 32]),
                "https://a"
            )
            .unwrap()
            .is_none()
        );
        let oauth = compose(
            vec![google()],
            Some(control.clone()),
            Some(&[1; 32]),
            "https://a",
        )
        .unwrap()
        .unwrap();
        assert_eq!(oauth.redirect_uri(), "https://a/plugin-oauth/callback");
        control.close().await.unwrap();
    }
}
