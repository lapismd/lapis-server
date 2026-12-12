//! SRV-WFL-022: classification, baseline, hidden paths and debounce.
use lapis_app_protocol::database::changes::{ChangeDomain, ChangeSet};
use lapis_workflow_core::definition::NoteEvent;

use super::super::dispatch::classify::{Baseline, Change, is_note};
use super::Harness;

const LOG: &str = "${{ event.event }} ${{ event.path }}";
const ANY: &str = "note: { debounce: 500ms }";

#[tokio::test(flavor = "multi_thread")]
async fn existing_notes_raise_nothing_and_new_ones_do() {
    let mut h = Harness::new().await;
    h.put("old.md", "# old\n").await;
    h.restart().await;
    h.logging("w", ANY, LOG);
    h.advance(600).await;
    h.stays_at("w", 0).await;
    h.put("fresh.md", "# fresh\n").await;
    h.advance(600).await;
    h.wait_runs("w", 1).await;
    assert_eq!(h.log(), ["create fresh.md"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn create_modify_rename_and_delete_are_classified() {
    let h = Harness::new().await;
    h.ready().await;
    h.logging("w", ANY, LOG);
    h.put("a.md", "one\n").await;
    h.advance(600).await;
    h.wait_runs("w", 1).await;
    h.put("a.md", "two\n").await;
    h.advance(600).await;
    h.wait_runs("w", 2).await;
    h.rename("a.md", "b.md").await;
    h.advance(600).await;
    h.wait_runs("w", 3).await;
    h.remove("b.md").await;
    h.advance(600).await;
    h.wait_runs("w", 4).await;
    assert_eq!(
        h.log(),
        ["create a.md", "modify a.md", "rename b.md", "delete b.md"]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn event_kinds_and_path_globs_narrow_a_trigger() {
    let h = Harness::new().await;
    h.ready().await;
    h.logging(
        "w",
        "note: { events: [create], paths: [\"Inbox/**\"], debounce: 500ms }",
        LOG,
    );
    h.put("Inbox/a.md", "x\n").await;
    h.put("Other/b.md", "x\n").await;
    h.advance(600).await;
    h.wait_runs("w", 1).await;
    h.put("Inbox/a.md", "changed\n").await;
    h.advance(600).await;
    h.stays_at("w", 1).await;
    assert_eq!(h.log(), ["create Inbox/a.md"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn hidden_folders_and_other_file_types_are_skipped() {
    let h = Harness::new().await;
    h.ready().await;
    h.logging("w", ANY, LOG);
    h.put(".lapis/internal.md", "x\n").await;
    h.put("notes/.cache/x.md", "x\n").await;
    h.put(".hidden.md", "x\n").await;
    h.advance(600).await;
    h.stays_at("w", 0).await;
    h.put("visible.md", "x\n").await;
    h.advance(600).await;
    h.wait_runs("w", 1).await;
    assert_eq!(h.log(), ["create visible.md"]);
    assert!(
        is_note("a/b.MD") && !is_note("a/.b/c.md") && !is_note("a.txt") && !is_note(".lapis/x.md")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn changes_inside_the_debounce_window_start_one_run() {
    let h = Harness::new().await;
    h.ready().await;
    h.logging("w", "note: { debounce: 5s }", LOG);
    h.put("a.md", "1\n").await;
    h.put("a.md", "2\n").await;
    h.advance(2000).await;
    h.put("a.md", "3\n").await;
    h.advance(2000).await;
    h.stays_at("w", 0).await;
    h.advance(4000).await;
    h.wait_runs("w", 1).await;
    h.stays_at("w", 1).await;
    assert_eq!(h.log(), ["create a.md"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_note_created_and_deleted_inside_one_window_raises_nothing() {
    let h = Harness::new().await;
    h.ready().await;
    h.logging("w", ANY, LOG);
    h.put("blip.md", "x\n").await;
    h.remove("blip.md").await;
    h.advance(600).await;
    h.stays_at("w", 0).await;
}

fn reset() -> ChangeSet {
    ChangeSet {
        revision: 1,
        domains: vec![ChangeDomain::Metadata],
        paths: Vec::new(),
        renamed: None,
        reset: Some(true),
        committed_at: 0,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_reset_and_a_manifest_resync_find_the_same_changes() {
    let h = Harness::new().await;
    h.put("kept.md", "1\n").await;
    h.put("edited.md", "1\n").await;
    h.put("gone.md", "1\n").await;
    let mut by_reset = Baseline::load(&h.db).await.unwrap();
    let mut by_resync = Baseline::load(&h.db).await.unwrap();
    h.put("edited.md", "2\n").await;
    h.put("new.md", "1\n").await;
    h.remove("gone.md").await;
    let pairs = |changes: Vec<Change>| -> Vec<(NoteEvent, String)> {
        changes.into_iter().map(|c| (c.event, c.path)).collect()
    };
    let expected = vec![
        (NoteEvent::Modify, "edited.md".to_string()),
        (NoteEvent::Delete, "gone.md".to_string()),
        (NoteEvent::Create, "new.md".to_string()),
    ];
    assert_eq!(
        pairs(by_reset.apply(&h.db, &reset()).await.unwrap()),
        expected
    );
    assert_eq!(pairs(by_resync.resync(&h.db).await.unwrap()), expected);
    assert!(by_reset.resync(&h.db).await.unwrap().is_empty());
}
