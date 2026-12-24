//! Text compared exactly, over a database that would not.
//!
//! **SQL Server calls `West` and `west` one value, and `west` with a space after
//! it a third spelling of the same.** DuckDB reaches a table there through an
//! extension, and hands the server every comparison it can. So one sentence had
//! two answers: over 200,000 rows `[region] is "west"` kept 71,724 where 31,856
//! hold it, and `unique_count([region])` said 3 beside a `summarize ... by
//! [region]` that listed 5 (2026-12-24). In this grammar two texts are one value
//! when they are the same text, wherever the table is.
//!
//! **A binding says that a database is like this, and everything else is here.**
//! It says so with `--exact-text`, about the tables and not about a column,
//! because a text the sentence makes itself is compared there too: `when(...)`
//! over a number is a `CASE` the server is glad to work out.
//!
//! The query then reads each text in a way no database can be handed, so what
//! follows is DuckDB's own work. Two things keep that from being slow.
//! A sentence that compares no text is written as it always was, and a total over
//! a large table is still worked out there. And where the first steps ask for a
//! written text, `[region] is "west"`, the server is asked the same thing first.
//! Its answer holds every row that is exactly `west` and a few that are not, so
//! only those rows travel.

use std::cell::RefCell;

use super::type_of;
use crate::check::{Schema, Tables, Type};
use crate::plan::{Compare, Expr, JoinKey, Logic, Name, Plan, Step};

thread_local! {
    /// The table at the head and every other, while [`comparing_exactly`] runs.
    /// A slot for the reason the backends' others are: the writer is reached
    /// through a trait that every printer shares, and one of them reads this.
    static TABLES: RefCell<Option<(Schema, Tables)>> = const { RefCell::new(None) };

    /// What each table is called in the query being written, once the query has
    /// read it exactly.
    static READ: RefCell<Option<Vec<(String, String)>>> = const { RefCell::new(None) };
}

/// Run `work` with the query it writes comparing text exactly, whatever the
/// database that holds the tables would do.
pub fn comparing_exactly<T>(head: &Schema, others: &Tables, work: impl FnOnce() -> T) -> T {
    let was = TABLES.replace(Some((head.clone(), others.clone())));
    let done = work();
    TABLES.set(was);
    done
}

/// Say what the tables are called in the query being written, or `None` when it
/// is done.
pub(crate) fn reading(tables: Option<Vec<(String, String)>>) {
    READ.set(tables);
}

pub(crate) fn is_reading() -> bool {
    READ.with_borrow(Option::is_some)
}

pub(crate) fn read_as(table: &str) -> Option<String> {
    READ.with_borrow(|read| read.as_ref()?.iter().find(|(name, _)| name == table).map(|(_, now)| now.clone()))
}

/// Whether a step reads the head table a second time: joined to itself, asked
/// of itself, or added to itself.
pub(crate) fn reads_again(plan: &Plan) -> bool {
    plan.steps.iter().any(|step| match step {
        Step::Join { other, .. } | Step::AddRows { other, .. } => other.text == plan.source,
        Step::Keep { condition, .. } => {
            let mut found = false;
            condition.walk(&mut |e| found |= matches!(e, Expr::Matching { other, .. } if other.text == plan.source));
            found
        }
        _ => false,
    })
}

/// Every table the pipeline reads with its text columns, the head first. `None`
/// outside [`comparing_exactly`], and for a sentence that compares no text.
pub(crate) fn text_columns(plan: &Plan, entering: &[Schema]) -> Option<Vec<(String, Vec<String>)>> {
    TABLES.with_borrow(|held| {
        let (head, others) = held.as_ref()?;
        if !plan.steps.iter().zip(entering).any(|(step, schema)| compares_text(step, schema)) {
            return None;
        }
        let text = |schema: &Schema| {
            schema.columns.iter().filter(|(_, kind)| *kind == Type::Text).map(|(name, _)| name.clone()).collect()
        };
        Some(
            plan.tables()
                .into_iter()
                .enumerate()
                .map(|(k, name)| {
                    // A table that joins itself is described once, as the head.
                    let schema = if k == 0 { Some(head) } else { others.get(&name) };
                    let columns = schema.map(text).unwrap_or_default();
                    (name, columns)
                })
                .collect(),
        )
    })
}

/// Whether a step asks if two texts are the same, or which comes first.
///
/// A kind the grammar has no opinion about counts as text here, because it may
/// hold some, and the cost of being wrong is time rather than an answer.
fn compares_text(step: &Step, schema: &Schema) -> bool {
    let may_be_text = |kind: Type| matches!(kind, Type::Text | Type::Unknown | Type::Empty(_));
    let column = |name: &Name| schema.held(&name.text).is_none_or(may_be_text);
    let any = || schema.columns.iter().any(|(_, kind)| may_be_text(*kind));
    let keys = |by: &[JoinKey]| by.iter().any(|key| column(&key.this));
    let text = |e: &Expr| type_of(e, schema).map_or(true, may_be_text);
    let asked = |e: &Expr| {
        let mut found = false;
        e.walk(&mut |x| {
            found |= match x {
                Expr::Compare { left, right, .. } => text(left) && text(right),
                Expr::In { left, .. } => text(left),
                Expr::Lookup { subject, .. } => text(subject),
                Expr::TextTest { .. } => true,
                Expr::Matching { by, .. } => keys(by),
                Expr::Window { key: Some(key), .. } => column(&key.column),
                Expr::Call { name, args, .. } => {
                    matches!(name.as_str(), "unique_count" | "smallest" | "largest") && args.iter().any(text)
                }
                Expr::AcrossRow { agg, parts, .. } => {
                    matches!(agg.as_str(), "smallest" | "largest") && parts.iter().any(text)
                }
                _ => false,
            }
        });
        found
    };
    match step {
        Step::Keep { condition, .. } => asked(condition),
        Step::Add { values, by, .. } | Step::Summarize { values, by, .. } => {
            by.iter().any(column) || values.iter().any(|v| asked(&v.value))
        }
        Step::FillMissing { values, .. } => values.iter().any(|v| asked(&v.value)),
        Step::Sort { keys, .. } => keys.iter().any(|key| column(&key.column)),
        Step::Take { by, .. } => by.iter().any(column),
        Step::AddCombinations { names, by, .. } => names.iter().chain(by).any(column),
        Step::Join { by, .. } => keys(by),
        // These read whole rows, or settle an order by every column.
        Step::DropDuplicates { .. } | Step::Lengthen { .. } | Step::Widen { .. } => any(),
        Step::Pick { .. } | Step::Rename { .. } | Step::DropMissing { .. } | Step::AddRows { .. } => false,
    }
}

/// What the first steps ask of the head table's text, written for the server to
/// answer first, or nothing where they ask it nothing it can narrow by.
///
/// **Only a question whose looser answer holds the exact one is asked.** A row
/// that is exactly `west` is `west` to any database, so `is` and `in` qualify.
/// `is not`, `<` and `starts` do not: a server that calls `West` and `west` one
/// value leaves out a row that `is not "west"` has to keep.
pub(crate) fn narrowed(plan: &Plan, text: &[String], written: impl Fn(&Expr) -> String) -> Vec<String> {
    let mut asked = Vec::new();
    for step in &plan.steps {
        match step {
            Step::Keep { condition, .. } => asked.extend(narrowing(condition, text, &written)),
            // Neither changes what a column of the table holds.
            Step::Pick { .. } | Step::Sort { .. } => {}
            _ => break,
        }
    }
    asked
}

fn narrowing(e: &Expr, text: &[String], written: &impl Fn(&Expr) -> String) -> Option<String> {
    let held = |e: &Expr| matches!(e, Expr::Column(name) if text.contains(&name.text));
    let said = |e: &Expr| matches!(e, Expr::Text { .. });
    match e {
        Expr::Compare { op: Compare::Is, left, right, .. }
            if (held(left) && said(right)) || (said(left) && held(right)) =>
        {
            Some(written(e))
        }
        Expr::In { left, set, negated: false, .. } if held(left) && set.iter().all(said) => Some(written(e)),
        Expr::Logic { op, left, right, .. } => {
            match (op, narrowing(left, text, written), narrowing(right, text, written)) {
                (Logic::And, Some(a), Some(b)) => Some(format!("({a} AND {b})")),
                (Logic::And, a, b) => a.or(b),
                (Logic::Or, Some(a), Some(b)) => Some(format!("({a} OR {b})")),
                (Logic::Or, ..) => None,
            }
        }
        _ => None,
    }
}
