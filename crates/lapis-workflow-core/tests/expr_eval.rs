use std::time::Duration;

use lapis_workflow_core::expr::{ErrorKind, Expr, Limits, Scope, evaluate_condition};
use serde_json::json;

fn scope() -> Scope {
    Scope {
        event: json!({
            "kind": "note",
            "path": "Inbox/Plan.md",
            "tags": ["todo", "work"],
            "count": 3,
            "meta": { "status": "open", "owner": null },
        }),
        vault: json!({ "name": "main" }),
        run: json!({ "id": "r1" }),
        steps: json!({ "get": { "output": { "version": "v1", "n": 2 } } }),
    }
}

fn check(source: &str) -> bool {
    evaluate_condition(source, &scope(), &Limits::default())
        .unwrap_or_else(|e| panic!("{source}: {e}"))
}

fn error_kind(source: &str) -> ErrorKind {
    match evaluate_condition(source, &scope(), &Limits::default()) {
        Err(error) => error.kind,
        Ok(value) => panic!("{source} evaluated to {value}"),
    }
}

#[test]
fn comparisons_and_literals() {
    assert!(check("event.count == 3"));
    assert!(check("event.count >= 3 && event.count < 4"));
    assert!(check("event.path != 'x'"));
    assert!(check("event.meta.status == \"open\""));
    assert!(check("event.count > -1.5"));
    assert!(check("event.meta.owner == null"));
    assert!(check("vault.name == 'main' && run.id == 'r1'"));
}

#[test]
fn boolean_operators_short_circuit_and_group() {
    assert!(check("true || event.count"));
    assert!(!check("false && event.count"));
    assert!(check("!(event.count == 4) && (false || true)"));
    assert!(check("!false"));
}

#[test]
fn in_contains_starts_ends_and_exists() {
    assert!(check("'todo' in event.tags"));
    assert!(check("event.kind in ['note', 'task']"));
    assert!(check("'status' in event.meta"));
    assert!(check("contains(event.tags, 'work')"));
    assert!(check("event.path.startsWith('Inbox/')"));
    assert!(check("endsWith(event.path, '.md')"));
    assert!(check("event.path.contains('Plan')"));
    assert!(check("exists(event.meta.status)"));
    assert!(!check("exists(event.meta.owner)"));
    assert!(!check("exists(event.missing.deeper)"));
    assert!(check("event.tags[0] == 'todo'"));
    assert!(!check("event.missing.startsWith('x')"));
}

#[test]
fn missing_values_never_order_but_equal_null() {
    assert!(!check("event.missing > 1"));
    assert!(check("event.missing == null"));
}

#[test]
fn unknown_identifiers_and_functions_are_errors_not_false() {
    assert_eq!(error_kind("env.HOME == 'x'"), ErrorKind::Syntax);
    assert_eq!(error_kind("secrets.token == 'x'"), ErrorKind::Syntax);
    assert_eq!(
        error_kind("readFile('/etc/passwd') == 'x'"),
        ErrorKind::Syntax
    );
    assert_eq!(error_kind("event.path.toUpper() == 'x'"), ErrorKind::Syntax);
    assert!(Expr::parse("event.count ==").is_err());
    assert!(Expr::parse("event.count == 1 )").is_err());
    assert!(Expr::parse("'open").is_err());
}

#[test]
fn type_mismatches_are_evaluation_errors() {
    assert_eq!(error_kind("event.path"), ErrorKind::Eval);
    assert_eq!(error_kind("event.path < 3"), ErrorKind::Eval);
    assert_eq!(error_kind("event.count && true"), ErrorKind::Eval);
}

#[test]
fn step_budget_is_enforced() {
    let limits = Limits {
        max_steps: 5,
        ..Limits::default()
    };
    let error = evaluate_condition("1 in [1, 2, 3, 4, 5, 6, 7, 8]", &scope(), &limits).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Limit);
    assert!(error.message.contains("step"));
}

#[test]
fn time_budget_is_enforced() {
    let limits = Limits {
        max_time: Duration::ZERO,
        ..Limits::default()
    };
    let error = evaluate_condition("true", &scope(), &limits).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Limit);
    assert!(error.message.contains("time"));
}

#[test]
fn oversized_or_deeply_nested_sources_are_rejected_at_parse() {
    assert!(Expr::parse(&"a".repeat(5000)).is_err());
    let nested = format!("{}true{}", "(".repeat(200), ")".repeat(200));
    assert!(Expr::parse(&nested).is_err());
}

#[test]
fn steps_is_a_readable_root_and_an_unrun_step_is_null() {
    assert!(check("steps.get.output.version == 'v1'"));
    assert!(check("steps.get.output.n == 2"));
    assert!(!check("exists(steps.later.output)"));
    assert!(matches!(
        Expr::parse("nope.x"),
        Err(error) if error.kind == ErrorKind::Syntax
    ));
}
