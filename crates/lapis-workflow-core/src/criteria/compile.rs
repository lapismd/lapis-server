use serde_json::{Map, Value};

use super::column::{Column, resolve};
use super::value::{Operand, instant, like_escape, operand};
use super::{Compiled, CriteriaError, Param, error};

const MAX_DEPTH: usize = 6;
const MAX_CONDITIONS: usize = 64;

/// Compiles a filter group; bare strings (formulas) are rejected.
pub fn compile(filters: &Value) -> Result<Compiled, CriteriaError> {
    let mut builder = Builder::default();
    let condition = builder.group(filters, 0)?;
    Ok(Compiled {
        sql: format!("SELECT n.path AS path FROM notes n WHERE {condition}"),
        params: builder.params,
    })
}

#[derive(Default)]
struct Builder {
    params: Vec<(String, Param)>,
    conditions: usize,
}

impl Builder {
    fn bind(&mut self, value: Param) -> String {
        let name = format!("p{}", self.params.len());
        self.params.push((name.clone(), value));
        format!(":{name}")
    }

    fn group(&mut self, value: &Value, depth: usize) -> Result<String, CriteriaError> {
        if depth >= MAX_DEPTH {
            return error(format!("filters nest deeper than {MAX_DEPTH} groups"));
        }
        let Some(map) = value.as_object().filter(|map| map.len() == 1) else {
            return error("a filter group is an object with one of `and`, `or` or `not`");
        };
        let (key, items) = map.iter().next().unwrap_or_else(|| unreachable!());
        let Some(items) = items.as_array().filter(|items| !items.is_empty()) else {
            return error(format!("`{key}` must list at least one filter"));
        };
        let mut parts = Vec::with_capacity(items.len());
        for item in items {
            parts.push(match item {
                Value::String(formula) => {
                    return error(format!(
                        "`{formula}` is a formula; workflows accept {{column, op, value}} rows only"
                    ));
                }
                Value::Object(map) if map.contains_key("column") => self.row(map)?,
                other => self.group(other, depth + 1)?,
            });
        }
        Ok(match key.as_str() {
            "and" => format!("({})", parts.join(" AND ")),
            "or" => format!("({})", parts.join(" OR ")),
            _ => format!("NOT ({})", parts.join(" OR ")),
        })
    }

    fn row(&mut self, map: &Map<String, Value>) -> Result<String, CriteriaError> {
        self.conditions += 1;
        if self.conditions > MAX_CONDITIONS {
            return error(format!(
                "filters hold more than {MAX_CONDITIONS} conditions"
            ));
        }
        if let Some(extra) = map
            .keys()
            .find(|key| !["column", "op", "value"].contains(&key.as_str()))
        {
            return error(format!("unknown filter key `{extra}`"));
        }
        let column = resolve(
            map.get("column")
                .and_then(Value::as_str)
                .unwrap_or_default(),
        )?;
        let Some(op) = map.get("op").and_then(Value::as_str) else {
            return error("a filter row needs an `op`");
        };
        let value = map.get("value");
        match op {
            "=" | "!=" | "<" | "<=" | ">" | ">=" => self.compare(&column, op, value),
            "contains" | "startsWith" | "endsWith" => self.pattern(&column, op, value),
            "isEmpty" => Ok(self.empty(&column)),
            "!isEmpty" => Ok(format!("NOT {}", self.empty(&column))),
            "hasTag" | "!hasTag" => negate(op, self.has_tag(value)),
            "inFolder" | "!inFolder" => negate(op, self.in_folder(value)),
            "hasLink" | "!hasLink" => negate(op, self.has_link(value)),
            "hasProperty" | "!hasProperty" => negate(op, self.has_property(&column, value)),
            other => error(format!("unsupported filter operator `{other}`")),
        }
    }

    fn property(&mut self, name: &str, condition: &str) -> String {
        let name = self.bind(Param::Text(name.to_string()));
        format!(
            "EXISTS (SELECT 1 FROM note_properties p WHERE p.path = n.path AND p.name = {name}{condition})"
        )
    }

    fn compare(
        &mut self,
        column: &Column,
        op: &str,
        value: Option<&Value>,
    ) -> Result<String, CriteriaError> {
        let Some(value) = value else {
            return error(format!("`{op}` needs a `value`"));
        };
        let sql_op = if op == "!=" { "<>" } else { op };
        match column {
            Column::File(name) => {
                let bound = if column.is_time() {
                    self.bind(Param::Real(instant(value)?))
                } else if column.is_number() {
                    let Some(number) = value.as_f64() else {
                        return error(format!("`file.{name}` compares with a number"));
                    };
                    self.bind(Param::Real(number))
                } else {
                    let Some(text) = value.as_str() else {
                        return error(format!("`file.{name}` compares with a string"));
                    };
                    let text = if *name == "extension" {
                        text.trim_start_matches('.').to_lowercase()
                    } else {
                        text.to_string()
                    };
                    self.bind(Param::Text(text))
                };
                Ok(format!("n.{name} {sql_op} {bound}"))
            }
            Column::Property(name) => {
                let (field, param) = match operand(value)? {
                    Operand::Number(number) => ("number", Param::Real(number)),
                    Operand::Boolean(flag) => ("boolean", Param::Integer(i64::from(flag))),
                    Operand::Date(text) => ("date", Param::Text(text)),
                    Operand::Text(text) => ("text", Param::Text(text)),
                };
                let bound = self.bind(param);
                if op == "!=" {
                    let inner = self.property(name, &format!(" AND p.{field} = {bound}"));
                    return Ok(format!("NOT {inner}"));
                }
                Ok(self.property(name, &format!(" AND p.{field} {sql_op} {bound}")))
            }
            Column::Tags | Column::Links => {
                error("use hasTag or hasLink on `file.tags` and `file.links`")
            }
        }
    }

    fn pattern(
        &mut self,
        column: &Column,
        op: &str,
        value: Option<&Value>,
    ) -> Result<String, CriteriaError> {
        let Some(text) = value.and_then(Value::as_str) else {
            return error(format!("`{op}` needs a string `value`"));
        };
        let escaped = like_escape(text);
        let pattern = match op {
            "contains" => format!("%{escaped}%"),
            "startsWith" => format!("{escaped}%"),
            _ => format!("%{escaped}"),
        };
        match column {
            Column::File(name) if !column.is_number() => {
                let bound = self.bind(Param::Text(pattern));
                Ok(format!("n.{name} LIKE {bound} ESCAPE '\\'"))
            }
            Column::Property(name) => {
                let bound = self.bind(Param::Text(pattern));
                Ok(self.property(name, &format!(" AND p.text LIKE {bound} ESCAPE '\\'")))
            }
            _ => error(format!("`{op}` applies to text columns")),
        }
    }

    fn empty(&mut self, column: &Column) -> String {
        match column {
            Column::File(name) => format!("(n.{name} IS NULL OR n.{name} = '')"),
            Column::Tags => "NOT EXISTS (SELECT 1 FROM note_tags t WHERE t.path = n.path)".into(),
            Column::Links => "NOT EXISTS (SELECT 1 FROM note_links l WHERE l.path = n.path)".into(),
            Column::Property(name) => {
                let inner = self.property(
                    name,
                    " AND (p.number IS NOT NULL OR p.boolean IS NOT NULL OR p.date IS NOT NULL OR COALESCE(p.text, '') <> '')",
                );
                format!("(NOT {inner})")
            }
        }
    }

    fn strings(value: Option<&Value>, what: &str) -> Result<Vec<String>, CriteriaError> {
        match value {
            Some(Value::String(text)) => Ok(vec![text.clone()]),
            Some(Value::Array(items)) if !items.is_empty() => items
                .iter()
                .map(|item| {
                    item.as_str()
                        .map(str::to_string)
                        .map_or_else(|| error(format!("{what} values must be strings")), Ok)
                })
                .collect(),
            _ => error(format!("{what} needs a string `value`")),
        }
    }

    fn has_tag(&mut self, value: Option<&Value>) -> Result<String, CriteriaError> {
        let mut any = Vec::new();
        for tag in Self::strings(value, "hasTag")? {
            let bound = self.bind(Param::Text(
                tag.trim().trim_start_matches('#').to_lowercase(),
            ));
            any.push(format!(
                "EXISTS (SELECT 1 FROM note_tags t WHERE t.path = n.path AND t.tag = {bound})"
            ));
        }
        Ok(format!("({})", any.join(" OR ")))
    }

    fn in_folder(&mut self, value: Option<&Value>) -> Result<String, CriteriaError> {
        let mut any = Vec::new();
        for folder in Self::strings(value, "inFolder")? {
            let folder = folder.trim().trim_matches('/').to_string();
            let exact = self.bind(Param::Text(folder.clone()));
            let below = self.bind(Param::Text(format!("{}/%", like_escape(&folder))));
            any.push(format!(
                "(n.folder = {exact} OR n.folder LIKE {below} ESCAPE '\\')"
            ));
        }
        Ok(format!("({})", any.join(" OR ")))
    }

    fn has_link(&mut self, value: Option<&Value>) -> Result<String, CriteriaError> {
        let mut any = Vec::new();
        for target in Self::strings(value, "hasLink")? {
            let clean = target
                .trim()
                .trim_start_matches("[[")
                .trim_end_matches("]]");
            let exact = self.bind(Param::Text(clean.to_string()));
            let lower = self.bind(Param::Text(clean.to_lowercase()));
            any.push(format!(
                "EXISTS (SELECT 1 FROM note_links l WHERE l.path = n.path AND (l.resolved_path = {exact} OR l.target = {lower}))"
            ));
        }
        Ok(format!("({})", any.join(" OR ")))
    }

    fn has_property(
        &mut self,
        column: &Column,
        value: Option<&Value>,
    ) -> Result<String, CriteriaError> {
        let name = match (value, column) {
            (Some(Value::String(name)), _) => name.trim().to_lowercase(),
            (None, Column::Property(name)) => name.clone(),
            _ => return error("hasProperty needs a property name"),
        };
        Ok(self.property(&name, ""))
    }
}

fn negate(op: &str, positive: Result<String, CriteriaError>) -> Result<String, CriteriaError> {
    let positive = positive?;
    Ok(if op.starts_with('!') {
        format!("NOT {positive}")
    } else {
        positive
    })
}
