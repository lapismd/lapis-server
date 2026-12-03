use super::Fixture;
use serde_json::{Value, json};

#[test]
fn admitted_configuration_replacement_is_version_guarded_and_does_not_use_custody() {
    let fixture = Fixture::new(true);
    let project = fixture.project();
    let page = || {
        fixture
            .call(
                "snapshot.page",
                json!({"project":project,"collection":"connections"}),
            )
            .unwrap()
    };
    let old = page();
    let connection = json!({"id":"bank-one","accounts":[],"config":{},"presentation":{"kind":"lunchflow","name":"Bank","attributes":{"rules":[]}}});
    let replace = |connections: Value, version: &Value| {
        fixture.call(
            "connections.replace",
            json!({"project":project,"connections":connections,"expected":version}),
        )
    };
    assert_eq!(
        replace(json!([connection]), &old["version"]).unwrap(),
        json!({"configured":true})
    );
    let configured = page();
    assert_eq!(
        configured["items"][0]["value"]["presentation"]["name"],
        "Bank"
    );
    assert!(replace(json!([]), &old["version"]).is_err());
    assert_eq!(page(), configured);
    let mut unsupported = connection;
    unsupported["presentation"]["kind"] = json!("monzo");
    assert!(replace(json!([unsupported]), &configured["version"]).is_err());
    assert_eq!(page(), configured);
    replace(json!([]), &configured["version"]).unwrap();
    assert_eq!(page()["total"], 0);
    assert!(fixture.scopes.lock().unwrap().is_empty());
}
