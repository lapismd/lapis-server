use lapis_app_protocol::beancount::*;
use serde_json::{Value, json};
use uuid::Uuid;

fn request() -> BeancountServiceRequest {
    BeancountServiceRequest {
        api_version: BEANCOUNT_API_MAJOR,
        request_id: Uuid::new_v4(),
        ledger_path: "finance/household.beancount".into(),
        method: BeancountMethod::Post,
        route: "/ingestion/sync".into(),
        query: vec![],
        body: Some(json!({"sourceId": "lunchflow"})),
    }
}

#[test]
fn service_requests_round_trip_without_caller_authority_or_credentials() {
    let input = request();
    assert_eq!(input.validate(), Ok(()));
    let value = serde_json::to_value(&input).unwrap();
    assert_eq!(value["method"], "POST");
    assert!(value.get("vault_id").is_none());
    assert!(value.get("plugin_id").is_none());
    assert!(value.get("credential").is_none());
    assert_eq!(
        serde_json::from_value::<BeancountServiceRequest>(value).unwrap(),
        input
    );
}

#[test]
fn requests_reject_foreign_paths_routes_versions_and_oversized_bodies() {
    for path in [
        "/finance/main.beancount",
        "../main.beancount",
        ".lapis/main.beancount",
        "finance/main.md",
    ] {
        let mut input = request();
        input.ledger_path = path.into();
        assert_eq!(
            input.validate(),
            Err(BeancountValidationError::InvalidLedgerPath)
        );
    }
    for route in [
        "/projects/other/ingestion",
        "/ingestion/../other",
        "/rules?all=1",
    ] {
        let mut input = request();
        input.route = route.into();
        assert_eq!(
            input.validate(),
            Err(BeancountValidationError::InvalidRoute)
        );
    }
    let mut input = request();
    input.api_version += 1;
    assert_eq!(
        input.validate(),
        Err(BeancountValidationError::UnsupportedVersion)
    );
    let mut input = request();
    input.body = Some(Value::String("x".repeat(MAX_BEANCOUNT_BODY_BYTES + 1)));
    assert_eq!(
        input.validate(),
        Err(BeancountValidationError::BodyTooLarge)
    );
}

#[test]
fn replies_bound_json_text_binary_and_status() {
    let id = Uuid::new_v4();
    for body in [
        BeancountBody::Empty {},
        BeancountBody::Json {
            value: json!({"configured": true}),
        },
        BeancountBody::Text {
            media_type: "application/x-ndjson".into(),
            text: "{\"status\":\"completed\"}\n".into(),
        },
        BeancountBody::Binary {
            media_type: "image/png".into(),
            bytes: vec![0, 1, 2],
        },
    ] {
        assert_eq!(
            BeancountServiceReply {
                request_id: id,
                status: 200,
                body
            }
            .validate(),
            Ok(())
        );
    }
    assert_eq!(
        BeancountServiceReply {
            request_id: id,
            status: 99,
            body: BeancountBody::Empty {},
        }
        .validate(),
        Err(BeancountValidationError::InvalidReply)
    );
}
