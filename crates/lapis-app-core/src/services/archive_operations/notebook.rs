use super::{Client, SOURCE_LIMIT, Source, failure, unavailable};
use lapis_app_protocol::{
    content::{ContentError, ContentErrorCode},
    database::call::{DatabaseCall, DatabaseMethod, DatabaseValue},
};
use lapis_plugin_services::markdown::read_frontmatter;
use serde_json::{Value, json};
use uuid::Uuid;

pub(super) fn source(client: &Client, input: &Value) -> Result<Value, ContentError> {
    let cell = input["cell_id"]
        .as_str()
        .filter(|id| !id.is_empty())
        .ok_or_else(|| {
            failure(
                ContentErrorCode::InvalidRequest,
                "A notebook cell is required",
            )
        })?;
    let mut source = Source::Text.read(client, input)?;
    let path = source["path"].as_str().ok_or_else(unavailable)?;
    let text = source["text"].as_str().ok_or_else(unavailable)?;
    let frontmatter = read_frontmatter(text).map_err(|_| unavailable())?;
    let notebook = frontmatter
        .get("notebook")
        .filter(|value| value.is_object());
    if notebook.is_none() && !path.to_ascii_lowercase().ends_with(".notebook.md") {
        return Err(failure(
            ContentErrorCode::InvalidRequest,
            "Expected a saved notebook",
        ));
    }

    let id = notebook
        .and_then(|value| value["id"].as_str())
        .filter(|id| id.len() == 36)
        .and_then(|id| Uuid::parse_str(id).ok());
    let runtime = tokio::runtime::Handle::try_current().map_err(|_| unavailable())?;
    let saved = |method, key| {
        runtime
            .block_on(client.call_database(DatabaseCall {
                method,
                args: vec![DatabaseValue::Value { value: json!(key) }],
            }))
            .map_err(|_| unavailable())
    };
    let captures = if let Some(id) = id {
        saved(
            DatabaseMethod::GetMeta,
            format!("plugin:lapis-notebook:state:v1:{id}"),
        )?
    } else {
        DatabaseValue::Undefined {}
    };
    let captures = match captures {
        DatabaseValue::Undefined {} => saved(DatabaseMethod::GetNotebookState, path.to_owned())?,
        value => value,
    };
    let DatabaseValue::Value { value } = captures else {
        return Ok(source);
    };

    // A copied notebook id must never disclose the original notebook's output.
    if value["cleared"] == true || value["sourcePath"] != path {
        return Ok(source);
    }
    let Some(cells) = value["cells"].as_object() else {
        return Ok(source);
    };
    let Some(selected) = cells.get(cell) else {
        return Ok(source);
    };
    let mtime_matches = {
        let state = client.vault.lock().map_err(|_| unavailable())?;
        state.require_client(client.id).map_err(|_| unavailable())?;
        state
            .root
            .stat(path)
            .map_err(|_| unavailable())?
            .is_some_and(|stat| stat.mtime > 0.0 && value["mtime"].as_f64() == Some(stat.mtime))
    };
    if Source::Text.read(client, input)?["version"] != source["version"] {
        return Err(failure(
            ContentErrorCode::Conflict,
            "Saved notebook changed during inspection",
        ));
    }
    let hashes: serde_json::Map<String, Value> = cells
        .iter()
        .filter_map(|(id, state)| {
            state["sourceHash"]
                .as_str()
                .map(|hash| (id.clone(), json!(hash)))
        })
        .collect();
    source["saved"] = json!({
        "updated_at": value["updatedAt"],
        "mtime_matches": mtime_matches,
        "source_hashes": hashes,
        "state": selected["state"],
        "outputs": selected["outputs"],
    });
    if source.to_string().len() > SOURCE_LIMIT {
        return Err(failure(
            ContentErrorCode::TooLarge,
            "Saved notebook output exceeds the operation limit",
        ));
    }
    Ok(source)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        embedding::host::NativeEmbeddingHost,
        services::{DatabaseStorage, Runtime},
    };
    use std::fs;

    #[tokio::test]
    async fn cell_output_is_scoped_to_the_saved_notebook_path_and_cell() {
        let root = tempfile::tempdir().unwrap();
        let profile = tempfile::tempdir().unwrap();
        let runtime = Runtime::with_database(
            DatabaseStorage::new(profile.path(), NativeEmbeddingHost::default()).unwrap(),
        );
        let vault = runtime.admit(Uuid::new_v4(), root.path()).unwrap();
        let id = Uuid::new_v4();
        let text = format!("---\nnotebook:\n  id: {id}\n---\n");
        for path in ["Analysis.notebook.md", "Copy.notebook.md"] {
            fs::write(root.path().join(path), &text).unwrap();
        }
        let mtime = vault
            .lock()
            .unwrap()
            .root
            .stat("Analysis.notebook.md")
            .unwrap()
            .unwrap()
            .mtime;
        let client = vault.attach().unwrap();
        let key = format!("plugin:lapis-notebook:state:v1:{id}");
        client.call_database(DatabaseCall {
            method: DatabaseMethod::SetMeta,
            args: vec![
                DatabaseValue::Value { value: json!(key) },
                DatabaseValue::Value { value: json!({
                    "sourcePath": "Analysis.notebook.md",
                    "mtime": mtime,
                    "updatedAt": 123,
                    "cells": {
                        "first": {"sourceHash":"abcd","state":"completed","outputs":[{"kind":"text","value":"result"}],"inputValues":{"token":"private"}},
                        "second": {"sourceHash":"ef01","state":"completed","outputs":[{"kind":"text","value":"other output"}]}
                    }
                }) },
            ],
        }).await.unwrap();
        let observed = tokio::task::spawn_blocking(move || {
            let input = |path| json!({"path":path,"cell_id":"first"});
            let original = source(&client, &input("Analysis.notebook.md")).unwrap();
            let copy = source(&client, &input("Copy.notebook.md")).unwrap();
            (original, copy)
        })
        .await
        .unwrap();
        assert_eq!(
            observed.0["saved"],
            json!({
                "updated_at":123,"mtime_matches":true,"source_hashes":{"first":"abcd","second":"ef01"},
                "state":"completed","outputs":[{"kind":"text","value":"result"}]
            })
        );
        assert!(observed.1.get("saved").is_none());
    }
}
