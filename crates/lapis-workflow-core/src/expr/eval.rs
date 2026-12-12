use std::time::Instant;

use serde_json::Value;

use super::parse::{Node, Op, Segment};
use super::{ErrorKind, ExprError, Limits, Scope, type_name};

/// Remaining step and time allowance for one evaluation.
pub struct Budget {
    steps_left: u32,
    started: Instant,
    limits: Limits,
}

impl Budget {
    pub fn new(limits: &Limits) -> Self {
        Self {
            steps_left: limits.max_steps,
            started: Instant::now(),
            limits: *limits,
        }
    }

    fn tick(&mut self) -> Result<(), ExprError> {
        if self.steps_left == 0 {
            return Err(limit("step budget exceeded"));
        }
        self.steps_left -= 1;
        if self.started.elapsed() >= self.limits.max_time {
            return Err(limit("time budget exceeded"));
        }
        Ok(())
    }
}

fn limit(message: &str) -> ExprError {
    ExprError::new(ErrorKind::Limit, message)
}

fn fail(message: impl Into<String>) -> ExprError {
    ExprError::new(ErrorKind::Eval, message)
}

pub(super) fn eval(node: &Node, scope: &Scope, budget: &mut Budget) -> Result<Value, ExprError> {
    budget.tick()?;
    match node {
        Node::Literal(value) => Ok(value.clone()),
        Node::List(items) => items
            .iter()
            .map(|item| eval(item, scope, budget))
            .collect::<Result<Vec<_>, _>>()
            .map(Value::Array),
        Node::Path(root, segments) => path(root, segments, scope, budget),
        Node::Not(inner) => match eval(inner, scope, budget)? {
            Value::Bool(value) => Ok(Value::Bool(!value)),
            other => Err(fail(format!(
                "`!` needs a boolean, got {}",
                type_name(&other)
            ))),
        },
        Node::Binary(op @ (Op::And | Op::Or), left, right) => {
            logic(*op, left, right, scope, budget)
        }
        Node::Binary(op, left, right) => {
            let (left, right) = (eval(left, scope, budget)?, eval(right, scope, budget)?);
            compare(*op, &left, &right)
        }
        Node::Call(name, args) => {
            let values = args
                .iter()
                .map(|arg| eval(arg, scope, budget))
                .collect::<Result<Vec<_>, _>>()?;
            call(name, &values)
        }
    }
}

fn path(
    root: &str,
    segments: &[Segment],
    scope: &Scope,
    budget: &mut Budget,
) -> Result<Value, ExprError> {
    let mut current = match root {
        "event" => &scope.event,
        "vault" => &scope.vault,
        "run" => &scope.run,
        "steps" => &scope.steps,
        other => return Err(fail(format!("unknown identifier `{other}`"))),
    };
    for segment in segments {
        let next = match segment {
            Segment::Key(key) => current.get(key.as_str()),
            Segment::Index(index) => match eval(index, scope, budget)? {
                Value::String(key) => current.get(key.as_str()),
                Value::Number(n) => n
                    .as_f64()
                    .filter(|f| *f >= 0.0 && f.fract() == 0.0)
                    .and_then(|f| current.get(f as usize)),
                other => return Err(fail(format!("cannot index with {}", type_name(&other)))),
            },
        };
        match next {
            Some(value) => current = value,
            None => return Ok(Value::Null),
        }
    }
    Ok(current.clone())
}

fn boolean(value: Value, op: &str) -> Result<bool, ExprError> {
    match value {
        Value::Bool(value) => Ok(value),
        other => Err(fail(format!(
            "`{op}` needs a boolean, got {}",
            type_name(&other)
        ))),
    }
}

fn logic(
    op: Op,
    left: &Node,
    right: &Node,
    scope: &Scope,
    budget: &mut Budget,
) -> Result<Value, ExprError> {
    let and = op == Op::And;
    let name = if and { "&&" } else { "||" };
    let first = boolean(eval(left, scope, budget)?, name)?;
    if first != and {
        return Ok(Value::Bool(first));
    }
    boolean(eval(right, scope, budget)?, name).map(Value::Bool)
}

fn same(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        _ => left == right,
    }
}

fn compare(op: Op, left: &Value, right: &Value) -> Result<Value, ExprError> {
    let result = match op {
        Op::Eq => same(left, right),
        Op::Ne => !same(left, right),
        Op::In => member(left, right)?,
        _ => return order(op, left, right).map(Value::Bool),
    };
    Ok(Value::Bool(result))
}

fn order(op: Op, left: &Value, right: &Value) -> Result<bool, ExprError> {
    let ordering = match (left, right) {
        (Value::Null, _) | (_, Value::Null) => return Ok(false),
        (Value::Number(a), Value::Number(b)) => a.as_f64().partial_cmp(&b.as_f64()),
        (Value::String(a), Value::String(b)) => Some(a.cmp(b)),
        _ => {
            return Err(fail(format!(
                "cannot order {} and {}",
                type_name(left),
                type_name(right)
            )));
        }
    };
    let Some(ordering) = ordering else {
        return Ok(false);
    };
    Ok(match op {
        Op::Lt => ordering.is_lt(),
        Op::Le => ordering.is_le(),
        Op::Gt => ordering.is_gt(),
        _ => ordering.is_ge(),
    })
}

fn member(needle: &Value, haystack: &Value) -> Result<bool, ExprError> {
    match (needle, haystack) {
        (_, Value::Array(items)) => Ok(items.iter().any(|item| same(item, needle))),
        (Value::String(key), Value::Object(map)) => Ok(map.contains_key(key)),
        (Value::String(text), Value::String(whole)) => Ok(whole.contains(text.as_str())),
        (_, Value::Null) => Ok(false),
        _ => Err(fail(format!(
            "`in` cannot search {} for {}",
            type_name(haystack),
            type_name(needle)
        ))),
    }
}

fn call(name: &str, args: &[Value]) -> Result<Value, ExprError> {
    let result = match name {
        "exists" => !args[0].is_null(),
        "contains" => member(&args[1], &args[0])?,
        "startsWith" | "endsWith" => match (&args[0], &args[1]) {
            (Value::String(whole), Value::String(part)) => {
                if name == "startsWith" {
                    whole.starts_with(part.as_str())
                } else {
                    whole.ends_with(part.as_str())
                }
            }
            (Value::Null, _) => false,
            (a, b) => {
                return Err(fail(format!(
                    "`{name}` needs strings, got {} and {}",
                    type_name(a),
                    type_name(b)
                )));
            }
        },
        other => return Err(fail(format!("unknown function `{other}`"))),
    };
    Ok(Value::Bool(result))
}
