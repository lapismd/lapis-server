use lapis_app_core::beancount::{BankModuleProvider, BankProvider};
use lapis_plugin_jobs::JobHost;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
struct Host(AtomicUsize);
impl JobHost for Host {
    fn invoke(&self, _: &str, _: Value) -> Result<Value, String> {
        self.0.fetch_add(1, Ordering::Relaxed);
        Ok(json!({"status":200,"body":"{}","headers":{}}))
    }
    fn cancelled(&self) -> bool {
        false
    }
}
fn provider(source: &str, host: Arc<Host>) -> BankModuleProvider {
    BankModuleProvider::new(
        source.into(),
        Sha256::digest(source).into(),
        Arc::new(move |source| {
            assert_eq!(source, "bank-one");
            Ok(host.clone())
        }),
    )
    .unwrap()
}
#[test]
fn native_module_identity_mismatch_fails_before_any_broker_is_created() {
    let source = "export function run(){return {}}";
    assert!(
        BankModuleProvider::new(source.into(), [0; 32], Arc::new(|_| panic!("No broker"))).is_err()
    );
}
#[test]
fn module_network_is_bound_to_the_selected_account_and_opaque_slot() {
    let host = Arc::new(Host(AtomicUsize::new(0)));
    let request = json!({"action":"sync","sourceId":"bank-one","accountId":"one/two"});
    for url in [
        "https://www.lunchflow.app/api/v1/accounts/other/transactions",
        "https://evil.test/api/v1/accounts/one%2Ftwo/transactions",
        "https://www.lunchflow.app/api/v1/accounts/one%2Ftwo/transactions?token=raw",
    ] {
        let module = format!(
            "export function run(ctx){{return ctx.network.request({{url:{},method:'GET',credential:'api-key',headers:{{accept:'application/json'}}}})}}",
            serde_json::to_string(url).unwrap()
        );
        assert!(provider(&module, host.clone()).execute(&request).is_err());
    }
    assert_eq!(host.0.load(Ordering::Relaxed), 0);
    let module = "export function run(ctx){return ctx.network.request({url:'https://www.lunchflow.app/api/v1/accounts/one%2Ftwo/transactions?start_date=2026-11-23&include_pending=true',method:'GET',credential:'api-key',headers:{accept:'application/json'}})}";
    assert_eq!(
        provider(module, host.clone()).execute(&request).unwrap()["status"],
        200
    );
    assert_eq!(host.0.load(Ordering::Relaxed), 1);
}
#[test]
fn module_cannot_use_state_or_credentials_through_the_native_provider_port() {
    let host = Arc::new(Host(AtomicUsize::new(0)));
    let request = json!({"action":"discover","sourceId":"bank-one"});
    assert!(
        provider(
            "export function run(ctx){return ctx.state.load()}",
            host.clone()
        )
        .execute(&request)
        .is_err()
    );
    assert_eq!(host.0.load(Ordering::Relaxed), 0);
}
