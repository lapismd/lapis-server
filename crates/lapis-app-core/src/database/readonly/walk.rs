use std::collections::HashSet;

use turso_parser::ast::{
    Expr, FromClause, FunctionTail, GroupBy, Indexed, JoinConstraint, OneSelect, QualifiedName,
    ResultColumn, Select, SelectTable, SortedColumn,
};

use super::guard::{FUNCTIONS, MAX_SOURCES, VIEWS};

type Checked = Result<(), String>;

/// Walks a parsed query and refuses anything outside the allow-lists.
pub(super) struct Walker<'a> {
    allowed_params: &'a HashSet<String>,
    used_params: HashSet<String>,
    /// Common table expressions visible at the current point, lower case.
    visible: Vec<String>,
}

impl<'a> Walker<'a> {
    pub(super) fn new(allowed_params: &'a HashSet<String>) -> Self {
        Self {
            allowed_params,
            used_params: HashSet::new(),
            visible: Vec::new(),
        }
    }

    pub(super) fn into_used_params(self) -> HashSet<String> {
        self.used_params
    }

    pub(super) fn select(&mut self, select: &Select) -> Checked {
        let scope = self.visible.len();
        if let Some(with) = &select.with {
            if with.recursive {
                return Err("recursive queries are not allowed".into());
            }
            for cte in &with.ctes {
                // A CTE sees only the ones declared before it, so a self
                // reference cannot reach a base table of the same name.
                self.select(&cte.select)?;
                self.visible.push(cte.tbl_name.as_str().to_lowercase());
            }
        }
        self.one(&select.body.select)?;
        for compound in &select.body.compounds {
            self.one(&compound.select)?;
        }
        self.sorted(&select.order_by)?;
        if let Some(limit) = &select.limit {
            self.expr(&limit.expr)?;
            if let Some(offset) = &limit.offset {
                self.expr(offset)?;
            }
        }
        self.visible.truncate(scope);
        Ok(())
    }

    fn one(&mut self, one: &OneSelect) -> Checked {
        match one {
            OneSelect::Values(rows) => rows.iter().flatten().try_for_each(|e| self.expr(e)),
            OneSelect::Select {
                columns,
                from,
                where_clause,
                group_by,
                window_clause,
                ..
            } => {
                if !window_clause.is_empty() {
                    return Err("window functions are not allowed".into());
                }
                for column in columns {
                    if let ResultColumn::Expr(expr, _) = column {
                        self.expr(expr)?;
                    }
                }
                if let Some(from) = from {
                    self.from(from)?;
                }
                if let Some(expr) = where_clause {
                    self.expr(expr)?;
                }
                if let Some(GroupBy { exprs, having }) = group_by {
                    exprs.iter().try_for_each(|e| self.expr(e))?;
                    if let Some(having) = having {
                        self.expr(having)?;
                    }
                }
                Ok(())
            }
        }
    }

    fn from(&mut self, from: &FromClause) -> Checked {
        if from.joins.len() + 1 > MAX_SOURCES {
            return Err(format!(
                "a query may join at most {MAX_SOURCES} tables or views"
            ));
        }
        self.table(&from.select)?;
        for join in &from.joins {
            self.table(&join.table)?;
            if let Some(JoinConstraint::On(expr)) = &join.constraint {
                self.expr(expr)?;
            }
        }
        Ok(())
    }

    fn table(&mut self, table: &SelectTable) -> Checked {
        match table {
            SelectTable::Table(name, _, indexed) => {
                if indexed
                    .as_ref()
                    .is_some_and(|i| matches!(i, Indexed::IndexedBy(_) | Indexed::NotIndexed))
                {
                    return Err("index hints are not allowed".into());
                }
                self.relation(name)
            }
            SelectTable::TableCall(name, _, _) => Err(format!(
                "table function `{}` is not allowed",
                name.name.as_str()
            )),
            SelectTable::Select(select, _) => self.select(select),
            SelectTable::Sub(from, _) => self.from(from),
        }
    }

    fn relation(&mut self, name: &QualifiedName) -> Checked {
        if name.db_name.is_some() {
            return Err("schema-qualified names are not allowed".into());
        }
        let lower = name.name.as_str().to_lowercase();
        if !VIEWS.contains(&lower.as_str()) && !self.visible.contains(&lower) {
            return Err(format!(
                "`{}` is not available; query notes, note_properties, note_tags or note_links",
                name.name.as_str()
            ));
        }
        Ok(())
    }

    fn sorted(&mut self, columns: &[SortedColumn]) -> Checked {
        columns.iter().try_for_each(|c| self.expr(&c.expr))
    }

    fn tail(&mut self, tail: &FunctionTail) -> Checked {
        if tail.over_clause.is_some() {
            return Err("window functions are not allowed".into());
        }
        match &tail.filter_clause {
            Some(filter) => self.expr(filter),
            None => Ok(()),
        }
    }

    fn function(&self, name: &str) -> Checked {
        if FUNCTIONS.contains(&name.to_lowercase().as_str()) {
            Ok(())
        } else {
            Err(format!("function `{name}` is not allowed"))
        }
    }

    fn expr(&mut self, expr: &Expr) -> Checked {
        match expr {
            Expr::Between {
                lhs, start, end, ..
            } => {
                self.expr(lhs)?;
                self.expr(start)?;
                self.expr(end)
            }
            Expr::Binary(left, _, right) => {
                self.expr(left)?;
                self.expr(right)
            }
            Expr::Case {
                base,
                when_then_pairs,
                else_expr,
            } => {
                if let Some(base) = base {
                    self.expr(base)?;
                }
                for (when, then) in when_then_pairs {
                    self.expr(when)?;
                    self.expr(then)?;
                }
                else_expr.as_ref().map_or(Ok(()), |e| self.expr(e))
            }
            Expr::Cast { expr, .. }
            | Expr::Collate(expr, _)
            | Expr::IsNull(expr)
            | Expr::NotNull(expr)
            | Expr::Unary(_, expr) => self.expr(expr),
            Expr::Exists(select) | Expr::Subquery(select) => self.select(select),
            Expr::FunctionCall {
                name,
                args,
                order_by,
                within_group,
                filter_over,
                ..
            } => {
                self.function(name.as_str())?;
                args.iter().try_for_each(|e| self.expr(e))?;
                self.sorted(order_by)?;
                self.sorted(within_group)?;
                self.tail(filter_over)
            }
            Expr::FunctionCallStar { name, filter_over } => {
                self.function(name.as_str())?;
                self.tail(filter_over)
            }
            Expr::InList { lhs, rhs, .. } => {
                self.expr(lhs)?;
                rhs.iter().try_for_each(|e| self.expr(e))
            }
            Expr::InSelect { lhs, rhs, .. } => {
                self.expr(lhs)?;
                self.select(rhs)
            }
            Expr::InTable { lhs, rhs, args, .. } => {
                if !args.is_empty() {
                    return Err("table functions are not allowed".into());
                }
                self.expr(lhs)?;
                self.relation(rhs)
            }
            Expr::Like {
                lhs, rhs, escape, ..
            } => {
                self.expr(lhs)?;
                self.expr(rhs)?;
                escape.as_ref().map_or(Ok(()), |e| self.expr(e))
            }
            Expr::Parenthesized(items) => items.iter().try_for_each(|e| self.expr(e)),
            Expr::Variable(variable) => self.variable(variable.name.as_deref()),
            Expr::Literal(_) | Expr::Id(_) | Expr::Name(_) | Expr::Qualified(_, _) => Ok(()),
            Expr::DoublyQualified(..) => Err("schema-qualified names are not allowed".into()),
            Expr::Raise(..) => Err("RAISE is not allowed".into()),
            _ => Err("this expression form is not allowed".into()),
        }
    }

    fn variable(&mut self, name: Option<&str>) -> Checked {
        let named = name
            .and_then(|name| name.strip_prefix(':'))
            .filter(|name| self.allowed_params.contains(*name));
        match named {
            Some(name) => {
                self.used_params.insert(name.to_string());
                Ok(())
            }
            None => Err(format!(
                "only the named parameters {} can be used",
                self.allowed_params
                    .iter()
                    .map(|name| format!(":{name}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
        }
    }
}
