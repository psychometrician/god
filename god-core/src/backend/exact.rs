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
//!
//! **MySQL has the same rule, and gives some values back as another kind
//! besides.** DuckDB's extension marks every text a sentence writes as exact,
//! which settles `is` and `is in` there, and then takes a column marked so for one
//! of bytes. So `add [size] as when([id] > 3, "big", otherwise "small")` answered
//! `b'big'`, and so did a column the database itself stores as exact. And MySQL
//! has no truths, so `add [large] as [id] > 3` answered 1 and 0 (2026-12-24).
//! Both happen where MySQL is handed the whole query, and DuckDB hands it a whole
//! query or none, so the last `SELECT` reads each such column of the answer in
//! the same way ([`keeping_kinds`]). An answer of numbers is still worked out
//! there, where the sentence asks for no more than [`theirs`].

use std::cell::{Cell, RefCell};

use super::type_of;
use crate::check::{Schema, Tables, Type};
use crate::plan::{Arith, Compare, Expr, JoinKey, Logic, Name, Plan, Step};

thread_local! {
    /// The table at the head and every other, while [`comparing_exactly`] runs.
    /// A slot for the reason the backends' others are: the writer is reached
    /// through a trait that every printer shares, and one of them reads this.
    static TABLES: RefCell<Option<(Schema, Tables)>> = const { RefCell::new(None) };

    /// What each table is called in the query being written, once the query has
    /// read it exactly.
    static READ: RefCell<Option<Vec<(String, String)>>> = const { RefCell::new(None) };

    /// Whether that reading was for its text.
    static EXACT: Cell<bool> = const { Cell::new(false) };

    /// Whether the database may give a value back as another kind, while
    /// [`keeping_kinds`] runs.
    static KINDS: Cell<bool> = const { Cell::new(false) };

    /// The table the pipeline answers with, while its query is written.
    static ANSWER: RefCell<Option<Schema>> = const { RefCell::new(None) };
}

/// Run `work` with the query it writes answering in the kinds the sentence has,
/// text as text and a truth as a truth, whatever the database would give back.
pub fn keeping_kinds<T>(work: impl FnOnce() -> T) -> T {
    let was = KINDS.replace(true);
    let done = work();
    KINDS.set(was);
    done
}

/// Run `work`, which writes the query, knowing the table it answers with.
pub(crate) fn answering<T>(answer: &Schema, work: impl FnOnce() -> T) -> T {
    let was = ANSWER.replace(Some(answer.clone()));
    let done = work();
    ANSWER.set(was);
    done
}

/// The names of the columns the sentence answers with, in their order.
pub(crate) fn answer_names() -> Vec<String> {
    ANSWER.with_borrow(|answer| answer.iter().flat_map(Schema::names).collect())
}

/// The columns of the answer that could come back as another kind, which is none
/// outside [`keeping_kinds`]. A `widen` that names its columns from the data is a pivot,
/// which no database is handed.
pub(crate) fn answered(plan: &Plan) -> Vec<String> {
    if !KINDS.get() || matches!(plan.steps.last(), Some(Step::Widen { giving, .. }) if giving.is_empty()) {
        return Vec::new();
    }
    ANSWER.with_borrow(|answer| {
        let columns = || answer.iter().flat_map(|schema| &schema.columns);
        let other: Vec<String> = columns()
            .filter(|(_, kind)| *kind == Type::Truth || may_be_text(*kind))
            .map(|(name, _)| name.clone())
            .collect();
        if !other.is_empty() || (plan.steps.iter().all(theirs) && !super::wide::is_writing()) {
            return other;
        }
        // Numbers and dates, and not the database's to work out, as no wide query
        // is ([`super::wide`]). One column read so is enough to keep the query here.
        columns().take(1).map(|(name, _)| name.clone()).collect()
    })
}

/// Whether a database that has kinds of its own may work a step out.
///
/// **What it may do is listed, and not what it may not.** MySQL turned `to_text`
/// of a truth into `1`, and stopped at `100 - year([at])`, because a number it
/// calls unsigned has nothing below nought (2026-12-24). A sentence left out of
/// the list costs time. One left in by mistake costs an answer.
fn theirs(step: &Step) -> bool {
    let plain = |e: &Expr| {
        let mut all = true;
        e.walk(&mut |x| {
            all &= match x {
                Expr::Arithmetic { op, .. } => *op != Arith::Subtract,
                Expr::Call { name, .. } => {
                    matches!(name.as_str(), "total" | "average" | "row_count" | "unique_count" | "smallest" | "largest")
                }
                Expr::Column(_) | Expr::Whole { .. } | Expr::Decimal { .. } | Expr::Missing { .. } => true,
                Expr::Compare { .. } | Expr::Logic { .. } | Expr::Not { .. } => true,
                Expr::In { .. } | Expr::IsMissing { .. } => true,
                _ => false,
            }
        });
        all
    };
    match step {
        Step::Keep { condition, .. } => plain(condition),
        Step::Add { values, .. } | Step::Summarize { values, .. } | Step::FillMissing { values, .. } => {
            values.iter().all(|v| plain(&v.value))
        }
        _ => true,
    }
}

/// A kind the grammar has no opinion about counts as text here, because it may
/// hold some, and the cost of being wrong is time rather than an answer.
fn may_be_text(kind: Type) -> bool {
    matches!(kind, Type::Text | Type::Unknown | Type::Empty(_))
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
///
/// `exactly` is whether they were read so that text is compared here. A wide
/// query reads them under other names too ([`super::wide`]), and leaves the text.
pub(crate) fn reading(tables: Option<Vec<(String, String)>>, exactly: bool) {
    READ.set(tables);
    EXACT.set(exactly);
}

pub(crate) fn is_reading() -> bool {
    EXACT.get()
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
fn compares_text(step: &Step, schema: &Schema) -> bool {
    let column = |name: &Name| schema.held(&name.text).map_or(true, may_be_text);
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
/// that is exactly `west` is `west` to any database, so `is` and `is in` qualify.
/// `is not`, `<` and `starts with` do not: a server that calls `West` and `west` one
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
