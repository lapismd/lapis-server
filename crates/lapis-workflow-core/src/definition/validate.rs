use std::collections::BTreeSet;

use crate::expr::Expr;
use crate::template::{Template, validate_json};

use super::parse::{ParseError, invalid, line_of};
use super::{
    Action, Definition, NoteTrigger, PluginTrigger, QueryKind, QueryMode, QueryTrigger,
    ScheduleTrigger, Trigger, UsesValidators,
};

/// A metadata query carries exactly one of a filter group or SQL.
fn validate_query(query: &QueryTrigger) -> Result<(), String> {
    if query.kind == QueryKind::Metadata {
        match (&query.filters, &query.sql) {
            (Some(_), Some(_)) => {
                return Err("a `metadata` query takes `filters` or `sql`, not both".into());
            }
            (None, None) => return Err("a `metadata` query needs `filters` or `sql`".into()),
            (Some(filters), None) if !is_filter_group(filters) => {
                return Err("`filters` must be an `and`, `or` or `not` group".into());
            }
            (None, Some(sql)) if sql.trim().is_empty() => {
                return Err("`sql` must not be empty".into());
            }
            _ => {}
        }
    } else if query.filters.is_some() || query.sql.is_some() {
        return Err("`filters` and `sql` belong to a `metadata` query".into());
    }
    if query.mode == QueryMode::Threshold && query.threshold.is_none() {
        return Err("a `threshold` query needs `threshold`".into());
    }
    Ok(())
}

fn validate_note(note: &NoteTrigger) -> Result<(), String> {
    let Some(matches) = &note.matches else {
        return Ok(());
    };
    match (&matches.filters, &matches.sql) {
        (Some(_), Some(_)) => Err("`matches` takes `filters` or `sql`, not both".into()),
        (None, None) => Err("`matches` needs `filters` or `sql`".into()),
        (Some(filters), None) if !is_filter_group(filters) => {
            Err("`matches.filters` must be an `and`, `or` or `not` group".into())
        }
        (None, Some(sql)) if sql.trim().is_empty() => Err("`matches.sql` must not be empty".into()),
        _ => Ok(()),
    }
}

fn validate_schedule(schedule: &ScheduleTrigger) -> Result<(), String> {
    if schedule.cron.is_some() == schedule.every.is_some() {
        return Err("a `schedule` trigger needs exactly one of `cron` or `every`".into());
    }
    if let Some(cron) = &schedule.cron {
        crate::schedule::Cron::parse(cron).map_err(|error| error.to_string())?;
    }
    if let Some(zone) = &schedule.timezone
        && zone.parse::<chrono_tz::Tz>().is_err()
    {
        return Err(format!("`timezone` `{zone}` is not an IANA zone name"));
    }
    Ok(())
}

/// A plugin trigger names a registered id and may filter on `event`.
fn validate_plugin(plugin: &PluginTrigger) -> Result<(), String> {
    let id = &plugin.trigger;
    let shaped = id.split_once('.').is_some_and(|(namespace, name)| {
        [namespace, name].iter().all(|part| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        })
    });
    if !shaped {
        return Err(format!(
            "`trigger` `{id}` must be a plugin trigger id such as `comments.added`"
        ));
    }
    if let Some(condition) = &plugin.condition {
        Expr::parse(condition)
            .map_err(|error| format!("`where` condition `{condition}`: {error}"))?;
    }
    Ok(())
}

fn is_filter_group(value: &serde_json::Value) -> bool {
    let Some(map) = value.as_object() else {
        return false;
    };
    map.len() == 1
        && ["and", "or", "not"]
            .iter()
            .any(|key| map.get(*key).is_some_and(serde_json::Value::is_array))
}

pub(super) fn validate(
    definition: &Definition,
    source: &str,
    validators: &UsesValidators,
) -> Result<(), ParseError> {
    if definition.name.trim().is_empty() {
        return Err(invalid(
            "`name` must not be empty",
            line_of(source, "name:", 0),
        ));
    }
    if definition.on.is_empty() {
        return Err(invalid(
            "`on` must list at least one trigger",
            line_of(source, "on:", 0),
        ));
    }
    if definition.actions.is_empty() {
        return Err(invalid(
            "`actions` must list at least one action",
            line_of(source, "actions:", 0),
        ));
    }
    for trigger in &definition.on {
        let (result, needle) = match trigger {
            Trigger::Schedule(schedule) => (validate_schedule(schedule), "schedule"),
            Trigger::Note(note) => (validate_note(note), "note"),
            Trigger::Query(query) => (validate_query(query), "query"),
            Trigger::Plugin(plugin) => (validate_plugin(plugin), "plugin"),
            Trigger::Manual => continue,
        };
        result.map_err(|message| invalid(message, line_of(source, needle, 0)))?;
    }
    for condition in &definition.when {
        Expr::parse(condition).map_err(|error| {
            invalid(
                format!("`when` condition `{condition}`: {error}"),
                line_of(source, condition, 0),
            )
        })?;
    }
    validate_actions(definition, source, validators)
}

/// Template text in `run`, `env`, `cwd` and `with` must parse.
fn validate_templates(action: &Action) -> Result<(), String> {
    let texts = action
        .run
        .iter()
        .chain(action.cwd.iter())
        .chain(action.env.values());
    for text in texts {
        Template::parse(text).map_err(|error| format!("template `{text}`: {error}"))?;
    }
    for value in action.with.values() {
        validate_json(value).map_err(|error| format!("template in `with`: {error}"))?;
    }
    if let Some(plugin) = &action.plugin_action {
        if !plugin.action.contains('.') || plugin.action.trim().is_empty() {
            return Err(format!(
                "`plugin-action.action` `{}` must be a plugin action id",
                plugin.action
            ));
        }
        for value in plugin.input.values() {
            validate_json(value).map_err(|error| format!("template in `input`: {error}"))?;
        }
    }
    Ok(())
}

fn validate_actions(
    definition: &Definition,
    source: &str,
    validators: &UsesValidators,
) -> Result<(), ParseError> {
    let mut seen = BTreeSet::new();
    for action in &definition.actions {
        let needle = format!("id: {}", action.id);
        if action.id.trim().is_empty() {
            return Err(invalid(
                "an action `id` must not be empty",
                line_of(source, "id:", 0),
            ));
        }
        if !seen.insert(action.id.as_str()) {
            return Err(invalid(
                format!("duplicate action id `{}`", action.id),
                line_of(source, &needle, 1),
            ));
        }
        let line = line_of(source, &needle, 0);
        let kinds = [
            action.run.is_some(),
            action.uses.is_some(),
            action.plugin_action.is_some(),
        ];
        if kinds.iter().filter(|set| **set).count() != 1 {
            return Err(invalid(
                format!(
                    "action `{}` needs exactly one of `run` or `uses` (or a `plugin-action`)",
                    action.id
                ),
                line,
            ));
        }
        validate_templates(action)
            .map_err(|message| invalid(format!("action `{}`: {message}", action.id), line))?;
        match &action.uses {
            Some(kind) => validators
                .validate(kind, &action.with)
                .map_err(|message| invalid(format!("action `{}`: {message}", action.id), line))?,
            None if !action.with.is_empty() && action.plugin_action.is_none() => {
                return Err(invalid(
                    format!("action `{}`: `with` belongs to a `uses` action", action.id),
                    line,
                ));
            }
            None if action.plugin_action.is_some() && !action.with.is_empty() => {
                return Err(invalid(
                    format!(
                        "action `{}`: a `plugin-action` takes `input`, not `with`",
                        action.id
                    ),
                    line,
                ));
            }
            None => {}
        }
    }
    Ok(())
}
