//! SRV-WFL-044: syntax errors report the byte offset where the source went wrong.
use lapis_workflow_core::expr::{ErrorKind, Expr, Limits, Scope, evaluate_condition};

fn offset(source: &str) -> Option<usize> {
    let error = Expr::parse(source).expect_err(source);
    assert_eq!(error.kind, ErrorKind::Syntax, "{source}");
    error.offset
}

#[test]
fn each_syntax_error_points_at_the_offending_token() {
    assert_eq!(offset("event.count >"), Some(13));
    assert_eq!(offset("event.count == )"), Some(15));
    assert_eq!(offset("event.count ?? 1"), Some(12));
    assert_eq!(offset("true && foo"), Some(8));
    assert_eq!(offset("event.x.(1)"), Some(8));
    assert_eq!(offset("contains(event.x)"), Some(0));
    assert_eq!(offset("'open"), Some(0));
    assert_eq!(offset("(1 == 1"), Some(7));
    assert_eq!(offset("true true"), Some(5));
    assert_eq!(offset("1 == -x"), Some(6));
}

#[test]
fn offsets_count_bytes_not_characters() {
    assert_eq!(offset("é == 1"), Some(0));
    assert_eq!(offset("'é' == )"), Some(8));
}

#[test]
fn an_oversize_source_reports_the_limit_as_its_offset() {
    let source = "a".repeat(4097);
    assert_eq!(offset(&source), Some(4096));
}

#[test]
fn evaluation_errors_carry_no_offset() {
    let error = evaluate_condition("event.count", &Scope::default(), &Limits::default())
        .expect_err("a null is not a boolean");
    assert_eq!(error.kind, ErrorKind::Eval);
    assert_eq!(error.offset, None);
}
