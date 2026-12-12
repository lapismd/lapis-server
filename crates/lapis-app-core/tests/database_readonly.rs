//! SRV-WFL-020: the curated metadata views and the read-only query path.
use std::time::Duration;

use lapis_app_core::database::Database;
use lapis_app_core::database::readonly::{MAX_ROWS, SqlParam, SqlQuery};
use lapis_app_protocol::ErrorCode;
use serde_json::{Value, json};
use uuid::Uuid;

mod indexed_support;
use indexed_support::record;

async fn open() -> (tempfile::TempDir, Database) {
    let profile = tempfile::tempdir().unwrap();
    let db = Database::open(profile.path(), Uuid::new_v4())
        .await
        .unwrap();
    (profile, db)
}

async fn rows(db: &Database, sql: &str, params: Vec<(&str, SqlParam)>) -> Vec<Vec<Value>> {
    let params = params
        .into_iter()
        .map(|(n, v)| (n.to_string(), v))
        .collect();
    db.query_readonly(SqlQuery::new(sql, params))
        .await
        .unwrap()
        .rows
}

async fn rejected(db: &Database, sql: &str) -> String {
    let error = db
        .query_readonly(SqlQuery::new(sql, vec![]))
        .await
        .expect_err(&format!("`{sql}` must be rejected"));
    assert_eq!(error.code(), ErrorCode::InvalidRequest, "{sql}");
    error.to_string()
}

#[tokio::test]
async fn the_views_expose_notes_properties_tags_and_links() {
    let (_profile, db) = open().await;
    db.upsert_indexed_metadata(record("notes/deep/a.md", 3))
        .await
        .unwrap();
    db.upsert_indexed_metadata(record("root.md", 5))
        .await
        .unwrap();
    let notes = rows(
        &db,
        "SELECT path, name, folder, extension, ctime, mtime, size FROM notes ORDER BY path",
        vec![],
    )
    .await;
    assert_eq!(
        notes,
        vec![
            vec![
                json!("notes/deep/a.md"),
                json!("a"),
                json!("notes/deep"),
                json!("md"),
                json!(3),
                json!(3),
                json!(12)
            ],
            vec![
                json!("root.md"),
                json!("root"),
                json!(""),
                json!("md"),
                json!(5),
                json!(5),
                json!(12)
            ],
        ]
    );
    let props = rows(&db, "SELECT name, type, text, number, boolean, date FROM note_properties WHERE path = :path AND name IN ('score', 'due') ORDER BY name", vec![("path", SqlParam::Text("root.md".into()))]).await;
    assert_eq!(
        props,
        vec![
            vec![
                json!("due"),
                json!("date"),
                Value::Null,
                Value::Null,
                Value::Null,
                json!("2026-10-24")
            ],
            vec![
                json!("score"),
                json!("number"),
                Value::Null,
                json!(5.0),
                Value::Null,
                Value::Null
            ],
        ]
    );
    let tags = rows(
        &db,
        "SELECT tag FROM note_tags WHERE path = 'root.md' ORDER BY tag",
        vec![],
    )
    .await;
    assert_eq!(tags, vec![vec![json!("work")], vec![json!("work/notes")]]);
    let links = rows(
        &db,
        "SELECT target, resolved_path, kind FROM note_links WHERE path = 'root.md'",
        vec![],
    )
    .await;
    assert_eq!(
        links,
        vec![vec![json!("target"), json!("target.md"), json!("link")]]
    );
    db.close().await.unwrap();
}

#[tokio::test]
async fn deleted_and_non_markdown_files_leave_the_notes_view() {
    let (_profile, db) = open().await;
    db.upsert_indexed_metadata(record("a.md", 1)).await.unwrap();
    db.upsert_indexed_metadata(record("b.md", 2)).await.unwrap();
    let mut canvas = record("c.canvas", 3);
    canvas.file.extension = ".canvas".into();
    db.upsert_indexed_metadata(canvas).await.unwrap();
    assert_eq!(
        rows(&db, "SELECT path FROM notes ORDER BY path", vec![])
            .await
            .len(),
        2
    );
    db.delete_indexed_file("a.md").await.unwrap();
    assert_eq!(
        rows(&db, "SELECT path FROM notes", vec![]).await,
        vec![vec![json!("b.md")]]
    );
    assert!(
        rows(
            &db,
            "SELECT path FROM note_tags WHERE path = 'a.md'",
            vec![]
        )
        .await
        .is_empty()
    );
    db.close().await.unwrap();
}

#[tokio::test]
async fn named_parameters_bind_values_and_joins_across_the_views_work() {
    let (_profile, db) = open().await;
    for (path, score) in [("x/a.md", 1), ("x/b.md", 2), ("y/c.md", 3)] {
        db.upsert_indexed_metadata(record(path, score))
            .await
            .unwrap();
    }
    let found = rows(
        &db,
        "WITH hot AS (SELECT path FROM note_properties WHERE name = 'score' AND number >= 2) \
         SELECT n.path FROM notes n JOIN hot ON hot.path = n.path \
         WHERE n.folder = :folder AND EXISTS (SELECT 1 FROM note_tags t WHERE t.path = n.path AND t.tag = 'work') \
         ORDER BY n.path LIMIT 10",
        vec![("folder", SqlParam::Text("x".into()))],
    )
    .await;
    assert_eq!(found, vec![vec![json!("x/b.md")]]);
    // A hostile value is data, never SQL.
    let none = rows(
        &db,
        "SELECT path FROM notes WHERE name = :name",
        vec![("name", SqlParam::Text("a' OR '1'='1".into()))],
    )
    .await;
    assert!(none.is_empty());
    db.close().await.unwrap();
}

#[tokio::test]
async fn statements_that_are_not_one_select_over_the_views_are_rejected() {
    let (_profile, db) = open().await;
    db.upsert_indexed_metadata(record("a.md", 1)).await.unwrap();
    for sql in [
        "",
        "   ",
        "SELEC path FROM notes",
        "INSERT INTO notes(path) VALUES ('x')",
        "UPDATE files SET deleted = 1",
        "DELETE FROM files",
        "DROP TABLE files",
        "DROP VIEW notes",
        "CREATE TABLE x(a)",
        "ALTER TABLE files ADD COLUMN x",
        "ATTACH DATABASE 'x.db' AS other",
        "DETACH DATABASE other",
        "PRAGMA table_info(files)",
        "PRAGMA query_only = 0",
        "VACUUM",
        "BEGIN",
        "EXPLAIN SELECT path FROM notes",
        "EXPLAIN QUERY PLAN SELECT path FROM notes",
        "SELECT path FROM notes; SELECT path FROM notes",
        "SELECT path FROM notes; DROP TABLE files",
        "WITH x AS (SELECT 1) INSERT INTO files SELECT * FROM x",
    ] {
        rejected(&db, sql).await;
    }
    assert!(
        rows(&db, "SELECT path FROM notes", vec![]).await.len() == 1,
        "nothing was written"
    );
    db.close().await.unwrap();
}

#[tokio::test]
async fn only_the_four_views_functions_and_named_parameters_are_reachable() {
    let (_profile, db) = open().await;
    db.upsert_indexed_metadata(record("a.md", 1)).await.unwrap();
    for (sql, needle) in [
        ("SELECT path FROM files", "files"),
        ("SELECT name FROM sqlite_master", "sqlite_master"),
        (
            "SELECT * FROM metadata_property_values",
            "metadata_property_values",
        ),
        ("SELECT * FROM app_meta", "app_meta"),
        ("SELECT * FROM main.notes", "schema-qualified"),
        ("SELECT * FROM temp.notes", "schema-qualified"),
        (
            "SELECT path FROM notes WHERE path IN (SELECT path FROM files)",
            "files",
        ),
        ("SELECT (SELECT count(*) FROM tags) FROM notes", "tags"),
        (
            "SELECT * FROM notes UNION SELECT path, 1, 2, 3, 4, 5, 6 FROM files",
            "files",
        ),
        (
            "WITH files AS (SELECT * FROM files) SELECT * FROM files",
            "files",
        ),
        (
            "WITH RECURSIVE r(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM r) SELECT n FROM r",
            "recursive",
        ),
        ("SELECT * FROM json_each('[1]')", "table function"),
        ("SELECT * FROM generate_series(1, 10)", "table function"),
        ("SELECT * FROM notes INDEXED BY x", "index hints"),
        ("SELECT randomblob(100000000) FROM notes", "randomblob"),
        ("SELECT load_extension('x') FROM notes", "load_extension"),
        (
            "SELECT printf('%.*c', 1000000000, 'x') FROM notes",
            "printf",
        ),
        ("SELECT zeroblob(1000000000) FROM notes", "zeroblob"),
        ("SELECT random() FROM notes", "random"),
        ("SELECT sqlite_version()", "sqlite_version"),
        ("SELECT row_number() OVER () FROM notes", "row_number"),
        (
            "SELECT count(*) FILTER (WHERE 1) OVER () FROM notes",
            "window",
        ),
        ("SELECT path FROM notes WHERE path = ?", "named parameters"),
        ("SELECT path FROM notes WHERE path = ?1", "named parameters"),
        (
            "SELECT path FROM notes WHERE path = @path",
            "named parameters",
        ),
        (
            "SELECT path FROM notes WHERE path = $path",
            "named parameters",
        ),
        (
            "SELECT path FROM notes WHERE path = :other",
            "named parameters",
        ),
        (
            "SELECT a.path FROM notes a, notes b, notes c, notes d, notes e",
            "join at most 4",
        ),
    ] {
        let message = rejected(&db, sql).await;
        assert!(message.contains(needle), "`{sql}` -> {message}");
    }
    db.close().await.unwrap();
}

#[tokio::test]
async fn parameters_must_be_supplied_and_used() {
    let (_profile, db) = open().await;
    let unused = SqlQuery::new(
        "SELECT path FROM notes",
        vec![("path".into(), SqlParam::Text("a".into()))],
    );
    assert_eq!(
        db.query_readonly(unused).await.unwrap_err().code(),
        ErrorCode::InvalidRequest
    );
    let unbound = SqlQuery::new("SELECT path FROM notes WHERE path = :path", vec![]);
    assert_eq!(
        db.query_readonly(unbound).await.unwrap_err().code(),
        ErrorCode::InvalidRequest
    );
    let long = SqlQuery::new(
        format!("SELECT path FROM notes WHERE path = '{}'", "a".repeat(9000)),
        vec![],
    );
    assert_eq!(
        db.query_readonly(long).await.unwrap_err().code(),
        ErrorCode::InvalidRequest
    );
    Database::check_readonly_sql("SELECT path FROM notes WHERE path = :path", &["path"]).unwrap();
    assert!(Database::check_readonly_sql("DELETE FROM files", &[]).is_err());
    db.close().await.unwrap();
}

#[tokio::test]
async fn results_are_capped_by_rows_and_by_bytes() {
    let (_profile, db) = open().await;
    for i in 0..(MAX_ROWS + 20) {
        db.upsert_indexed_metadata(record(&format!("n/{i:04}.md"), i as i64))
            .await
            .unwrap();
    }
    let all = db
        .query_readonly(SqlQuery::new(
            "SELECT path FROM notes ORDER BY path",
            vec![],
        ))
        .await
        .unwrap();
    assert_eq!((all.rows.len(), all.truncated), (MAX_ROWS, true));
    let mut few = SqlQuery::new("SELECT path FROM notes ORDER BY path", vec![]);
    few.max_rows = 3;
    let few = db.query_readonly(few).await.unwrap();
    assert_eq!(
        (few.rows.len(), few.truncated, few.columns),
        (3, true, vec!["path".to_string()])
    );
    let exact = db
        .query_readonly(SqlQuery::new(
            "SELECT path FROM notes WHERE path < 'n/0005'",
            vec![],
        ))
        .await
        .unwrap();
    assert_eq!((exact.rows.len(), exact.truncated), (5, false));
    // 520 rows of ~8 KiB each exceed the 1 MiB byte cap well before the row cap.
    let padded = db
        .query_readonly(SqlQuery::new("SELECT replace(path, '/', '') || replace(path, '/', '') || substr('x', 1) || (SELECT group_concat(path) || group_concat(path) FROM notes) FROM notes", vec![]))
        .await
        .unwrap();
    assert!(
        padded.truncated && padded.rows.len() < MAX_ROWS,
        "{} rows",
        padded.rows.len()
    );
    db.close().await.unwrap();
}

#[tokio::test]
async fn a_slow_query_returns_at_its_deadline_and_never_blocks_the_database_worker() {
    let (_profile, db) = open().await;
    for i in 0..30 {
        db.upsert_indexed_metadata(record(&format!("n/{i:03}.md"), i))
            .await
            .unwrap();
    }
    let mut slow = SqlQuery::new(
        "SELECT a.path FROM notes a, notes b, notes c, note_tags d WHERE a.path || b.path || c.path = 'never'",
        vec![],
    );
    slow.timeout = Duration::from_millis(30);
    let started = std::time::Instant::now();
    let error = db.query_readonly(slow).await.unwrap_err();
    assert_eq!(error.code(), ErrorCode::Busy);
    assert!(error.to_string().contains("time limit"), "{error}");
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "returned at the deadline"
    );
    // The runaway statement cannot be interrupted, so it may briefly hold the
    // connection; the worker itself is free and recovers once it finishes.
    let mut recovered = false;
    for _ in 0..200 {
        if matches!(db.get_indexed_file("n/001.md").await, Ok(Some(_))) {
            recovered = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(
        recovered,
        "the database serves again after the straggler ends"
    );
    // Closing waits for the straggler's snapshot instead of failing busy.
    db.close().await.unwrap();
}

#[tokio::test]
async fn a_closed_database_refuses_queries() {
    let (_profile, db) = open().await;
    db.upsert_indexed_metadata(record("a.md", 1)).await.unwrap();
    db.close().await.unwrap();
    let error = db
        .query_readonly(SqlQuery::new("SELECT path FROM notes", vec![]))
        .await
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::Closed);
}
