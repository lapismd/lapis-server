#![allow(dead_code)]
use std::sync::Mutex;

use lapis_workflow_core::definition::{Definition, UsesValidators, parse_definition_with};
use lapis_workflow_core::executor::EvidenceSink;
use lapis_workflow_core::run::Stream;

#[derive(Default)]
pub struct Collect(pub Mutex<Vec<(Stream, String)>>);

impl EvidenceSink for Collect {
    fn log(&self, stream: Stream, text: String) {
        self.0.lock().unwrap().push((stream, text));
    }
}

impl Collect {
    pub fn text(&self) -> String {
        self.0
            .lock()
            .unwrap()
            .iter()
            .map(|(_, t)| t.as_str())
            .collect()
    }
}

pub fn definition(actions_yaml: &str) -> Definition {
    let mut validators = UsesValidators::default();
    validators.register("remote", |_| Ok(()));
    let source = format!("name: t\non: [manual]\nactions:\n{actions_yaml}");
    parse_definition_with(&source, &validators).unwrap()
}
