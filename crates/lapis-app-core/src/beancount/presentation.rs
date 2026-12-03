use lapis_app_protocol::plugin_services::valid_service_value;
use serde_json::Value;

/// Presentation is data, never executable configuration or credential custody.
pub(super) fn valid(value: &Value, accounts: &[super::BankAccount]) -> bool {
    let Some(fields) = value.as_object() else {
        return false;
    };
    if !valid_service_value(value)
        || fields.get("kind").and_then(Value::as_str) != Some("lunchflow")
        || !fields
            .get("name")
            .and_then(Value::as_str)
            .is_some_and(|s| super::sync_model::text(s, 256))
    {
        return false;
    }
    fields.iter().all(|(key, value)| match key.as_str() {
        "kind" | "name" => true,
        "attributes" => attributes(value, false),
        "accounts" => value.as_object().is_some_and(|entries| {
            entries.len() <= accounts.len()
                && entries.iter().all(|(id, data)| {
                    accounts.iter().any(|account| account.id == *id) && attributes(data, true)
                })
        }),
        _ => false,
    })
}

fn attributes(value: &Value, account: bool) -> bool {
    value.as_object().is_some_and(|fields| {
        fields.iter().all(|(key, value)| match key.as_str() {
            "name" | "merchantId" | "destinationPath" | "setup" => value
                .as_str()
                .is_some_and(|s| s.len() <= 4096 && !s.contains('\0')),
            "reconciliationPriority" => value.as_i64().is_some(),
            "allowedAccountRoots" => value.as_array().is_some_and(|items| {
                items.len() <= 128
                    && items
                        .iter()
                        .all(|s| s.as_str().is_some_and(|s| super::sync_model::text(s, 256)))
            }),
            "rules" | "providerCategoryMappings" => value
                .as_array()
                .is_some_and(|items| items.len() <= 1000 && items.iter().all(rule_data)),
            "enabled" if account => value.is_boolean(),
            _ => false,
        })
    })
}

// Rule algorithms remain plugin-owned. Keep their JSON inert and bounded, while
// excluding fields that could accidentally carry a provider credential/endpoint.
fn rule_data(value: &Value) -> bool {
    match value {
        Value::Array(items) => items.iter().all(rule_data),
        Value::Object(fields) => fields.iter().all(|(key, value)| {
            let lower = key.to_ascii_lowercase();
            ![
                "secret",
                "apikey",
                "api_key",
                "token",
                "password",
                "credential",
                "endpoint",
                "baseurl",
                "authorization",
            ]
            .iter()
            .any(|part| lower.contains(part))
                && rule_data(value)
        }),
        _ => true,
    }
}
