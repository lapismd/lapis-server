//! SRV-WFL-028 to SRV-WFL-031 against a real vault, engine and sidecar files.
use std::time::Duration;

use lapis_app_protocol::workflows::*;
use lapis_plugin_services::markdown::content_hash;
use lapis_workflow_core::run::OwnWrite;
use serde_json::{Value, json};

use super::Harness;

pub(super) fn comments(plugin: &str, id: &str) -> Value {
    json!({
        "plugin_id": plugin, "id": id, "title": "Comment added",
        "source": { "glob": ".lapis/comments/*.json" },
        "rule": { "kind": "array-item-added", "path": "comments[]", "key": "id" },
        "payload": {
            "notePath": { "from": "$doc.notePath", "type": "string" },
            "commentId": { "from": "$item.id", "type": "string" },
            "text": { "from": "$item.text", "type": "string" }
        }
    })
}

pub(super) fn resolved() -> Value {
    json!({
        "plugin_id": "lapis-comments", "id": "comments.resolved", "title": "Comment resolved",
        "source": { "glob": ".lapis/comments/*.json" },
        "rule": { "kind": "field-changed", "path": "comments[]", "key": "id",
                  "field": "resolved", "to": true },
        "payload": { "commentId": { "from": "$item.id", "type": "string" } }
    })
}

pub(super) fn doc(items: &[(&str, &str)]) -> String {
    let comments: Vec<Value> = items
        .iter()
        .map(|(id, text)| json!({ "id": id, "text": text, "resolved": false }))
        .collect();
    json!({ "notePath": "Inbox/a.md", "comments": comments }).to_string()
}

pub(super) fn removed() -> Value {
    json!({
        "plugin_id": "lapis-comments", "id": "comments.removed", "title": "Comment removed",
        "source": { "glob": ".lapis/comments/*.json" },
        "rule": { "kind": "array-item-removed", "path": "comments[]", "key": "id" },
        "payload": {
            "commentId": { "from": "$item.id", "type": "string" },
            "notePath": { "from": "$doc.notePath", "type": "string" }
        }
    })
}

pub(super) const LOG_REMOVED: &str = "  - id: log\n    run: \"echo ${{ event.payload.commentId }} ${{ event.payload.notePath }} >> events.log\"\n";
pub(super) const LOG: &str =
    "  - id: log\n    run: \"echo ${{ event.payload.commentId }} >> events.log\"\n";

impl Harness {
    pub(super) fn register(&self, triggers: Vec<Value>) {
        let triggers = triggers
            .into_iter()
            .map(|value| serde_json::from_value(value).expect("wire declaration"))
            .collect();
        let WorkflowValue::Done {} =
            self.call(WorkflowCommand::RegisterPluginTriggers { triggers })
        else {
            panic!("done")
        };
    }

    pub(super) fn registered(&self) -> Vec<String> {
        let WorkflowValue::PluginTriggers { triggers } =
            self.call(WorkflowCommand::PluginTriggers {})
        else {
            panic!("plugin_triggers")
        };
        triggers.into_iter().map(|trigger| trigger.id).collect()
    }

    pub(super) fn sidecar(&self, path: &str, text: &str) {
        let full = self.vault_dir.path().join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, text).unwrap();
    }

    pub(super) fn summary(&self, name: &str) -> WorkflowSummary {
        let WorkflowValue::Workflows { workflows } = self.call(WorkflowCommand::List {}) else {
            panic!("workflows")
        };
        let file = format!("{name}.yml");
        workflows
            .into_iter()
            .find(|w| w.name == name || w.name == file)
            .unwrap()
    }

    /// Lets the observer scan a few times, enough to settle any change.
    pub(super) async fn observe(&self) {
        tokio::time::sleep(Duration::from_millis(600)).await;
    }

    pub(super) fn plugin_errors(&self) -> Vec<String> {
        let slot = self.vault.workflows.lock().unwrap();
        let errors = slot.as_ref().unwrap().core.plugin_errors();
        errors
            .iter()
            .map(|(_, _, message)| message.clone())
            .collect()
    }

    pub(super) fn core_own_writes(&self, path: &str, text: &str, write: OwnWrite) {
        let slot = self.vault.workflows.lock().unwrap();
        slot.as_ref()
            .unwrap()
            .core
            .own_writes
            .record(path, content_hash(text), write);
    }
}

pub(super) async fn comment_workflow(h: &Harness, trigger: &str) {
    h.write_workflow("w", &format!("plugin: {trigger}"), LOG);
    h.approve("w");
    h.ready().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn registration_replaces_the_set_and_unknown_triggers_are_definition_problems() {
    let h = Harness::new().await;
    h.ready().await;
    h.write_workflow("w", "plugin: { trigger: comments.added }", LOG);
    let problem = h.summary("w").problem.expect("unknown until registered");
    assert!(
        problem.contains("unknown plugin trigger `comments.added`"),
        "{problem}"
    );
    assert!(
        h.summary("w").fingerprint.is_none(),
        "an invalid workflow cannot be approved"
    );
    h.register(vec![
        comments("lapis-comments", "comments.added"),
        resolved(),
    ]);
    assert_eq!(h.registered(), ["comments.added", "comments.resolved"]);
    assert_eq!(h.summary("w").problem, None);
    assert_eq!(h.summary("w").triggers, ["plugin"]);
    // A registration replaces the previous set; disabling a plugin removes its triggers.
    h.register(vec![resolved()]);
    assert_eq!(h.registered(), ["comments.resolved"]);
    assert!(h.summary("w").problem.is_some());
    h.register(vec![]);
    assert!(h.registered().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_registration_survives_a_restart() {
    let mut h = Harness::new().await;
    h.register(vec![comments("lapis-comments", "comments.added")]);
    h.restart().await;
    assert_eq!(h.registered(), ["comments.added"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn existing_content_raises_nothing_and_a_new_item_runs_once_with_a_typed_payload() {
    let h = Harness::new().await;
    h.sidecar(".lapis/comments/n1.json", &doc(&[("c1", "first")]));
    h.register(vec![comments("lapis-comments", "comments.added")]);
    comment_workflow(&h, "{ trigger: comments.added }").await;
    h.observe().await;
    h.stays_at("w", 0).await;
    h.sidecar(
        ".lapis/comments/n1.json",
        &doc(&[("c1", "first"), ("c2", "second")]),
    );
    h.wait_runs("w", 1).await;
    h.stays_at("w", 1).await;
    assert_eq!(h.log(), ["c2"]);
    let run = &h.runs("w")[0];
    assert_eq!(run.trigger, "plugin");
    assert_eq!(h.runs("w")[0].status, WorkflowRunStatus::Completed);
    assert!(h.plugin_errors().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restart_reseeds_silently_and_does_not_replay_or_miss_later_changes() {
    let mut h = Harness::new().await;
    h.register(vec![comments("lapis-comments", "comments.added")]);
    comment_workflow(&h, "{ trigger: comments.added }").await;
    h.sidecar(".lapis/comments/n1.json", &doc(&[("c1", "a")]));
    h.wait_runs("w", 1).await;
    // Run history is in memory, so a restart starts empty; nothing is replayed.
    h.restart().await;
    h.observe().await;
    h.stays_at("w", 0).await;
    h.sidecar(".lapis/comments/n1.json", &doc(&[("c1", "a"), ("c2", "b")]));
    h.wait_runs("w", 1).await;
    h.stays_at("w", 1).await;
    // Content on disk at the next start is existing content, not a change.
    h.restart().await;
    h.observe().await;
    h.stays_at("w", 0).await;
    assert_eq!(h.log(), ["c1", "c2"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn field_changed_fires_for_the_filtered_transition_only() {
    let h = Harness::new().await;
    h.register(vec![resolved()]);
    h.write_workflow("w", "plugin: { trigger: comments.resolved }", LOG);
    h.approve("w");
    h.ready().await;
    h.sidecar(".lapis/comments/n1.json", &doc(&[("c1", "a"), ("c2", "b")]));
    h.observe().await;
    let mut value: Value = serde_json::from_str(&h.disk(".lapis/comments/n1.json")).unwrap();
    value["comments"][0]["text"] = json!("edited");
    h.sidecar(".lapis/comments/n1.json", &value.to_string());
    h.observe().await;
    h.stays_at("w", 0).await;
    value["comments"][1]["resolved"] = json!(true);
    h.sidecar(".lapis/comments/n1.json", &value.to_string());
    h.wait_runs("w", 1).await;
    value["comments"][1]["resolved"] = json!(false);
    h.sidecar(".lapis/comments/n1.json", &value.to_string());
    h.stays_at("w", 1).await;
    assert_eq!(h.log(), ["c2"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn unparseable_json_records_an_error_keeps_the_baseline_and_never_replays_old_items() {
    let h = Harness::new().await;
    h.sidecar(".lapis/comments/n1.json", &doc(&[("c1", "a")]));
    h.register(vec![comments("lapis-comments", "comments.added")]);
    comment_workflow(&h, "{ trigger: comments.added }").await;
    h.sidecar(".lapis/comments/n1.json", "{ \"comments\": [ {");
    h.observe().await;
    h.stays_at("w", 1).await;
    let skipped = &h.runs("w")[0];
    assert_eq!(skipped.status, WorkflowRunStatus::Skipped);
    assert!(
        h.evidence(skipped).contains("invalid JSON"),
        "{}",
        h.evidence(skipped)
    );
    assert_eq!(
        h.plugin_errors().len(),
        1,
        "recorded once, not on every scan"
    );
    // Repaired with one new item: c1 is still baseline, so only c2 fires.
    h.sidecar(".lapis/comments/n1.json", &doc(&[("c1", "a"), ("c2", "b")]));
    h.wait_runs("w", 2).await;
    h.stays_at("w", 2).await;
    assert_eq!(h.log(), ["c2"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_renamed_sidecar_raises_nothing_a_deleted_one_removes_each_item_and_a_new_one_adds_each()
{
    let h = Harness::new().await;
    h.sidecar(".lapis/comments/n1.json", &doc(&[("c1", "a"), ("c2", "b")]));
    h.register(vec![
        comments("lapis-comments", "comments.added"),
        removed(),
    ]);
    h.write_workflow("added", "plugin: { trigger: comments.added }", LOG);
    h.write_workflow("gone", "plugin: { trigger: comments.removed }", LOG_REMOVED);
    h.approve("added");
    h.approve("gone");
    h.ready().await;
    // Identical content under a new name is a move.
    std::fs::rename(
        h.vault_dir.path().join(".lapis/comments/n1.json"),
        h.vault_dir.path().join(".lapis/comments/n2.json"),
    )
    .unwrap();
    h.observe().await;
    h.stays_at("added", 0).await;
    h.stays_at("gone", 0).await;
    // Deleting the file removes every prior item, read from the previous document.
    std::fs::remove_file(h.vault_dir.path().join(".lapis/comments/n2.json")).unwrap();
    h.wait_runs("gone", 2).await;
    h.stays_at("gone", 2).await;
    let mut log = h.log();
    log.sort();
    assert_eq!(log, ["c1 Inbox/a.md", "c2 Inbox/a.md"]);
    h.stays_at("added", 0).await;
    // A file created later has no baseline, so every item in it is new.
    h.sidecar(".lapis/comments/n3.json", &doc(&[("c8", "y"), ("c9", "z")]));
    h.wait_runs("added", 2).await;
    h.stays_at("gone", 2).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn removing_an_item_reads_item_and_doc_from_the_previous_document() {
    let h = Harness::new().await;
    h.sidecar(".lapis/comments/n1.json", &doc(&[("c1", "a"), ("c2", "b")]));
    h.register(vec![removed()]);
    h.write_workflow("gone", "plugin: { trigger: comments.removed }", LOG_REMOVED);
    h.approve("gone");
    h.ready().await;
    h.sidecar(
        ".lapis/comments/n1.json",
        &json!({"notePath":"changed","comments":[{"id":"c2"}]}).to_string(),
    );
    h.wait_runs("gone", 1).await;
    h.stays_at("gone", 1).await;
    assert_eq!(h.log(), ["c1 Inbox/a.md"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_omitted_resolved_field_reads_as_absent_and_to_true_alone_matches() {
    let h = Harness::new().await;
    let plain = |id: &str, done: Option<bool>| match done {
        Some(done) => json!({"id": id, "resolved": done}),
        None => json!({"id": id}),
    };
    let write = |items: Vec<Value>| {
        h.sidecar(
            ".lapis/comments/n1.json",
            &json!({"version":1,"path":"a.md","comments":items}).to_string(),
        );
    };
    write(vec![
        plain("c1", None),
        plain("c2", None),
        plain("c3", Some(false)),
    ]);
    h.register(vec![resolved()]);
    h.write_workflow("w", "plugin: { trigger: comments.resolved }", LOG);
    h.approve("w");
    h.ready().await;
    write(vec![
        plain("c1", Some(true)),
        plain("c2", Some(false)),
        plain("c3", Some(true)),
    ]);
    h.wait_runs("w", 2).await;
    h.stays_at("w", 2).await;
    let mut log = h.log();
    log.sort();
    assert_eq!(log, ["c1", "c3"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn where_filters_occurrences_and_records_why_it_declined() {
    let h = Harness::new().await;
    h.register(vec![comments("lapis-comments", "comments.added")]);
    comment_workflow(
        &h,
        "{ trigger: comments.added, where: \"event.payload.text == 'urgent'\" }",
    )
    .await;
    h.sidecar(".lapis/comments/n1.json", &doc(&[("c1", "later")]));
    h.wait_runs("w", 1).await;
    assert_eq!(h.runs("w")[0].status, WorkflowRunStatus::Skipped);
    assert!(h.evidence(&h.runs("w")[0]).contains("condition not met"));
    h.sidecar(
        ".lapis/comments/n1.json",
        &doc(&[("c1", "later"), ("c2", "urgent")]),
    );
    h.wait_runs("w", 2).await;
    assert_eq!(h.log(), ["c2"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_duplicate_id_is_refused_for_both_plugins_and_reported_on_the_workflow() {
    let h = Harness::new().await;
    h.register(vec![
        comments("lapis-comments", "comments.added"),
        comments("comments", "comments.added"),
        resolved(),
    ]);
    assert_eq!(h.registered(), ["comments.resolved"]);
    h.write_workflow("w", "plugin: { trigger: comments.added }", LOG);
    let problem = h.summary("w").problem.expect("refused");
    assert!(
        problem.contains("`lapis-comments`") && problem.contains("`comments`"),
        "{problem}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_hidden_or_foreign_glob_is_refused_at_registration() {
    let h = Harness::new().await;
    let mut git = comments("lapis-comments", "comments.added");
    git["source"]["glob"] = json!(".git/*.json");
    let mut foreign = resolved();
    foreign["source"]["glob"] = json!(".lapis/other/*.json");
    h.register(vec![git, foreign]);
    assert!(h.registered().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wildcard_glob_does_not_watch_hidden_folders() {
    let h = Harness::new().await;
    let mut any = comments("lapis-comments", "comments.added");
    any["source"]["glob"] = json!("**/*.json");
    h.register(vec![any]);
    comment_workflow(&h, "{ trigger: comments.added }").await;
    h.sidecar(".git/hooks/x.json", &doc(&[("c1", "a")]));
    h.sidecar(".lapis/app.json", &doc(&[("c1", "a")]));
    h.sidecar(".lapis/other/x.json", &doc(&[("c1", "a")]));
    h.observe().await;
    h.sidecar("data/deep/x.json", &doc(&[("c7", "visible")]));
    h.wait_runs("w", 1).await;
    h.stays_at("w", 1).await;
    assert_eq!(h.log(), ["c7"]);
}
