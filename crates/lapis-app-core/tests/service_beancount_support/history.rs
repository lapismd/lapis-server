use super::Fixture;
use serde_json::json;

#[test]
fn admitted_source_batches_page_truthful_run_data_and_bound_observations() {
    let mut fixture = Fixture::new(true);
    fixture.configure("bank-one");
    fixture.credential();
    let reply = fixture
        .call(
            "source.sync",
            json!({"project":fixture.project(),"source":"bank-one"}),
        )
        .unwrap();
    let page = fixture
        .call(
            "snapshot.page",
            json!({"project":fixture.project(),"collection":"batches"}),
        )
        .unwrap();
    assert_eq!(page["items"][0]["id"], reply["batchId"]);
    let runs = fixture
        .call(
            "snapshot.page",
            json!({"project":fixture.project(),"collection":"operations"}),
        )
        .unwrap();
    assert_eq!(runs["items"][0]["value"]["recordsAvailable"], true);
    assert!(runs["items"][0]["value"].get("transactions").is_none());
    let run = &runs["items"][0]["id"];
    let read = || {
        fixture.call(
            "run.page",
            json!({"project":fixture.project(),"run":run,"limit":1}),
        )
    };
    let records = read().unwrap();
    assert_eq!(records["total"], 1);
    assert_eq!(
        records["items"][0]["value"]["import_id"],
        "bank-one:one:tx-one"
    );
    assert!(
        fixture
            .call(
                "run.page",
                json!({"project":fixture.project(),"run":"foreign"})
            )
            .is_err()
    );
    fixture.reopen();
    let cold = fixture
        .call(
            "run.page",
            json!({"project":fixture.project(),"run":run,"limit":1}),
        )
        .unwrap();
    assert_eq!(cold, records);
}

#[test]
fn retiring_the_observer_during_the_first_account_does_not_abandon_the_native_batch() {
    use lapis_app_protocol::plugin_services::PluginServiceCommand;
    use std::{
        sync::{Arc, Mutex, mpsc},
        time::Duration,
    };
    let (started_tx, started_rx) = mpsc::channel();
    let (finish_tx, finish_rx) = mpsc::channel();
    let finish_rx = Mutex::new(finish_rx);
    let fixture = Fixture::with_hook(
        true,
        Arc::new(move || {
            started_tx.send(()).unwrap();
            finish_rx
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(20))
                .unwrap();
        }),
    );
    fixture.credential();
    fixture.call("connection.configure",json!({"project":fixture.project(),"connection":{"id":"bank-one","accounts":[{"id":"one","sourceAccount":"Assets:One","defaultCurrency":"GBP"},{"id":"two","sourceAccount":"Assets:Two","defaultCurrency":"GBP"}],"config":{}}})).unwrap();
    std::thread::scope(|scope| {
        let pending = scope.spawn(|| {
            fixture.call(
                "source.sync",
                json!({"project":fixture.project(),"source":"bank-one"}),
            )
        });
        started_rx.recv_timeout(Duration::from_secs(20)).unwrap();
        fixture
            .client
            .plugin_services(
                PluginServiceCommand::Close {
                    lease: fixture.lease,
                },
                &fixture.registry,
            )
            .unwrap();
        finish_tx.send(()).unwrap();
        started_rx.recv_timeout(Duration::from_secs(20)).unwrap();
        finish_tx.send(()).unwrap();
        assert!(pending.join().unwrap().is_err());
    });
    let state = fixture.records();
    assert_eq!(state["value"]["batches"][0]["status"], "completed");
    assert_eq!(state["value"]["operations"].as_array().unwrap().len(), 2);
    assert_eq!(state["value"]["transactions"].as_object().unwrap().len(), 2);
}
