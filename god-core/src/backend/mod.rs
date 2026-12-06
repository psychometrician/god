//! Turning a checked plan into something else.
//!
//! **Every backend produces text, and that is the whole interface.** What
//! differs is who reads it. An *executing* backend writes a query for an engine
//! to run, and the answers come back. A *printing* backend writes the same
//! pipeline in a language someone already knows, and a person reads it.
//!
//! The printing backends are not documentation and they are not a nicety. A
//! small grammar covers most of what people do and never all of it, so anyone
//! who adopts one needs a way out the day they hit the edge. Being able to ask
//! *"what would this be in dplyr?"* means learning this grammar makes the tools
//! you already use easier rather than becoming one more thing to keep in your
//! head. The escape hatch is the point rather than an admission.
//!
//! They cost almost nothing, too, which is the argument for having several: once
//! the plan exists, a backend is a walk over it.

use std::cell::RefCell;

use crate::check::{type_of, Schema, Type};
use crate::diagnostic::Diagnostic;
use crate::plan::{Expr, Name, Pattern, Plan, Span};

thread_local! {
    /// The columns the step being written receives, kept for the one function
    /// whose spelling depends on what its argument holds: `to_text` of a
    /// number. Each backend sets it at the top of each step and clears it when
    /// it is done, so nothing outside one `render` call can see it.
    ///
    /// **A slot rather than a parameter, and that is a measured trade.** The
    /// only other way to reach a call's argument with its type is to thread a
    /// schema through every expression writer, which is some forty call sites
    /// per backend for one function, and every one of them a place to pass the
    /// wrong schema. It is shared because all five writers ask the same
    /// question, and two copies of it would be two answers.
    static ENTERING: RefCell<Option<Schema>> = const { RefCell::new(None) };
}

/// Say which columns the step being written receives, or `None` when done.
pub(crate) fn entering(schema: Option<&Schema>) {
    ENTERING.with(|slot| *slot.borrow_mut() = schema.cloned());
}

/// Whether a value holds a number, read against the step being written.
pub(crate) fn holds_number(e: &Expr) -> bool {
    holds(e, Type::Number)
}

/// Whether a value holds a truth, read against the step being written: dplyr's
/// `min` of one is a number.
pub(crate) fn holds_truth(e: &Expr) -> bool {
    holds(e, Type::Truth)
}

/// Whether a value holds text, read against the step being written: `to_date`
/// reads text by a rule of its own, and a date it is handed is already one.
pub(crate) fn holds_text(e: &Expr) -> bool {
    holds(e, Type::Text)
}

/// Whether a value holds a date, with a time of day or without.
pub(crate) fn holds_date(e: &Expr) -> bool {
    holds(e, Type::Date) || holds(e, Type::Timestamp)
}

fn holds(e: &Expr, kind: Type) -> bool {
    ENTERING.with(|slot| {
        slot.borrow()
            .as_ref()
            .is_some_and(|schema| type_of(e, schema).is_ok_and(|t| t == kind))
    })
}

/// Whether a `widen` cell is a value a pivot cannot be handed as one column
/// and one function: anything but a column, `row_count()`, or an aggregate of
/// a column.
///
/// **dplyr, pandas and polars each pivot one named column**, so `value
/// total([revenue] - [cost])` was written with the arithmetic where a column's
/// name belongs, and none of the three could run it. Such a cell is worked out
/// first, one row per cell, and the pivot is handed that: the order a reader of
/// any of the three would write it in.
pub(crate) fn computed_cell(value: &Expr) -> bool {
    match value {
        Expr::Column(_) => false,
        Expr::Call { name, args, .. } if crate::vocabulary::is_aggregate(name) => {
            !(name == "row_count" || matches!(args.first(), Some(Expr::Column(_))))
        }
        _ => true,
    }
}

/// The columns a computed cell's rows go together by: the reader's `by`, or,
/// without one, every column the step receives but the names and what the
/// value reads, which is the query's rule.
pub(crate) fn cell_index(pieces: &[&str], by: &[crate::plan::Name], value: &Expr, entering: Option<&Schema>) -> Vec<String> {
    if !by.is_empty() {
        return by.iter().map(|n| n.text.clone()).collect();
    }
    let mut read: Vec<String> = Vec::new();
    value.walk(&mut |e| {
        if let Expr::Column(n) = e {
            read.push(n.text.clone());
        }
    });
    entering
        .map(|schema| {
            schema
                .columns
                .iter()
                .map(|(c, _)| c.clone())
                .filter(|c| !pieces.contains(&c.as_str()) && !read.contains(c))
                .collect()
        })
        .unwrap_or_default()
}

/// A name for a computed cell's column that none of `taken` has: `value`,
/// which is the word the sentence fills its cells with.
pub(crate) fn cell_column(taken: &[String]) -> String {
    let mut held = "value".to_string();
    let mut n = 1;
    while taken.contains(&held) {
        held = format!("value_{n}");
        n += 1;
    }
    held
}

/// Whether a value reads the rows in the order they are in: `first`, `last` and
/// `join_rows`, anywhere inside it.
pub(crate) fn reads_order(value: &Expr) -> bool {
    let mut found = false;
    value.walk(&mut |e| {
        if let Expr::Call { name, .. } = e {
            found |= matches!(name.as_str(), "first" | "last" | "join_rows");
        }
    });
    found
}

/// **What a `widen`'s column names are worked out by, where they are more than
/// one text column's values** (2026-12-06): the pattern's own text round each
/// part, and a number written whole by `to_text`'s rule, which is how the query
/// writes them. `None` where a text column alone names the columns, which every
/// printer pivots on as it stands.
///
/// pandas, polars and PySpark each pivot on one column's values, so `widen name
/// "wk{week}"` was pivoted on `week` and named its columns `1` and `2`: the `wk`
/// was dropped, `giving [wk1, wk2]` then asked for columns nothing had made, and
/// a week stored as a double named them `1.0`. Worked out into a column of its
/// own first, the pivot is handed exactly the names the query makes.
pub(crate) fn widen_name(pattern: &Pattern) -> Option<Expr> {
    let zero = Span::new(0, 0);
    let column = |c: &str| Expr::Column(Name { text: c.to_string(), span: zero });
    let parts = pattern.named_parts();
    let alone = parts.len() == 1 && pattern.literals.iter().all(|l| l.is_empty());
    if alone && !holds_number(&column(parts[0])) {
        return None;
    }
    let mut pieces = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        if !pattern.literals[i].is_empty() {
            pieces.push(Expr::Text { value: pattern.literals[i].clone(), span: zero });
        }
        let read = column(part);
        pieces.push(if holds_text(&read) {
            read
        } else {
            Expr::Call { name: "to_text".to_string(), args: vec![read], span: zero }
        });
    }
    if let Some(tail) = pattern.literals.last().filter(|t| !t.is_empty()) {
        pieces.push(Expr::Text { value: tail.clone(), span: zero });
    }
    Some(if pieces.len() == 1 {
        pieces.remove(0)
    } else {
        Expr::Call { name: "join_text".to_string(), args: pieces, span: zero }
    })
}

/// A name for the column `widen_name` is worked out into, that none of `taken`
/// has: `name`, which is the word the sentence names the columns with.
pub(crate) fn name_column(taken: &[String]) -> String {
    let mut held = "name".to_string();
    let mut n = 1;
    while taken.contains(&held) {
        held = format!("name_{n}");
        n += 1;
    }
    held
}

/// **`round_to`'s arithmetic, written the same for every target**: halves go
/// away from zero, as DuckDB's own `round` does, where R and Python round a
/// half to the even neighbour and Spark the decimal it prints. `x` is the
/// value as the target writes it, and `sign`, `floor` and `abs` its names for
/// the three. How many places is written out, so its power of ten is too, and
/// a negative count divides by it rather than multiplying by a fraction no
/// double holds exactly. `+ 0` makes the -0 of a small negative 0.
pub(crate) fn round_to(x: &str, places: &Expr, sign: &str, floor: &str, abs: &str) -> String {
    let p = places.written_whole().unwrap_or(0);
    let scale = 10_i64.pow(p.unsigned_abs() as u32);
    if p >= 0 {
        format!("({sign}({x}) * {floor}({abs}({x}) * {scale} + 0.5) / {scale} + 0)")
    } else {
        format!("({sign}({x}) * {floor}({abs}({x}) / {scale} + 0.5) * {scale} + 0)")
    }
}

/// Whether a value reads no row at all: written values, and functions and
/// operators over them alone. A group's answer or a place along the rows does
/// read them, though it names no column.
pub(crate) fn reads_no_row(e: &Expr) -> bool {
    let mut reads = false;
    e.walk(&mut |x| {
        reads |= matches!(x, Expr::Column(_) | Expr::Window { .. } | Expr::Rolling { .. })
            || matches!(x, Expr::Call { name, .. } if crate::vocabulary::is_aggregate(name) || crate::vocabulary::is_window(name));
    });
    !reads
}

/// Whether a set's member is a value as written: text, a number, a truth, or
/// a date written as its text. Anything else a set holds is worked out from
/// written values, since the checker refuses a member that reads a row.
pub(crate) fn written_member(v: &Expr) -> bool {
    match v {
        Expr::Text { .. } | Expr::Whole { .. } | Expr::Decimal { .. } | Expr::Truth { .. } => true,
        Expr::Call { name, args, .. } => name == "to_date" && matches!(args.as_slice(), [Expr::Text { .. }]),
        _ => false,
    }
}

/// **A set holding a value worked out from written ones is asked member by
/// member** (round 16): the query's `IN` is `is` asked of each member with the
/// answers joined by `or`, and that is what this writes for a printer whose
/// own word for a set takes values. pandas' `isin` and polars' `is_in` were
/// handed `to_number("100")` as an expression inside their list, a column of
/// the rows, and answered no for the row of 100 or would not run.
pub(crate) fn in_as_is(left: &Expr, set: &[Expr], span: crate::plan::Span) -> Expr {
    use crate::plan::{Compare, Logic};
    set.iter()
        .map(|m| Expr::Compare { op: Compare::Is, left: Box::new(left.clone()), right: Box::new(m.clone()), span })
        .reduce(|a, b| Expr::Logic { op: Logic::Or, left: Box::new(a), right: Box::new(b), span })
        .unwrap_or(Expr::Truth { value: false, span })
}

/// Whether a value reads nothing at all: a written value, or arithmetic,
/// comparison and logic over written values alone.
///
/// **polars and PySpark build a column from an expression, and a written value
/// is not one there.** `add [g] as 1` was printed `.with_columns(1.alias("g"))`
/// and `.withColumn("g", 1)`, which neither library can run, and `upper("x")`
/// was `"x".str.to_uppercase()`. A value like this is put in the library's own
/// wrapper where it stands as a column or as the thing a method is called on.
pub(crate) fn constant(e: &Expr) -> bool {
    match e {
        Expr::Text { .. }
        | Expr::Whole { .. }
        | Expr::Decimal { .. }
        | Expr::Truth { .. }
        | Expr::Missing { .. } => true,
        Expr::Arithmetic { left, right, .. }
        | Expr::Compare { left, right, .. }
        | Expr::Logic { left, right, .. } => constant(left) && constant(right),
        Expr::Not { inner, .. } => constant(inner),
        _ => false,
    }
}

pub mod dplyr;
pub mod god;
pub mod pandas;
pub mod polars;
pub mod pyspark;
pub mod sql;

pub trait Backend {
    /// The word a caller writes to ask for this one.
    fn name(&self) -> &'static str;

    /// What this backend cannot write, and why.
    ///
    /// **Almost every backend refuses nothing, which is why this has an answer
    /// by default.** A sentence the grammar accepts is a sentence every target
    /// should be able to express, and where one cannot, §3.1 has already
    /// settled what to do: refuse, and name what to write instead. A quiet
    /// difference between engines is the one outcome the whole design is
    /// against, because it is the one nobody notices.
    ///
    /// It runs after the checker and before anything is rendered, so a refusal
    /// here reads exactly like a refusal from the gate.
    fn refuses(&self, _plan: &Plan) -> Option<Diagnostic> {
        None
    }

    /// `entering` holds the columns each step is handed, which a backend needs
    /// when the grammar says one thing and the target spells it two ways. Most
    /// backends ignore it.
    fn render(&self, plan: &Plan, entering: &[Schema]) -> String;
}

/// Every backend the grammar has.
pub fn all() -> Vec<Box<dyn Backend>> {
    vec![
        Box::new(sql::Sql),
        Box::new(sql::SparkSql),
        Box::new(dplyr::Dplyr),
        Box::new(pandas::Pandas),
        Box::new(polars::Polars),
        Box::new(pyspark::PySpark),
        Box::new(god::God),
    ]
}

pub fn find(name: &str) -> Option<Box<dyn Backend>> {
    all().into_iter().find(|b| b.name() == name)
}

pub fn names() -> Vec<&'static str> {
    all().iter().map(|b| b.name()).collect()
}

/// How far `previous` or `following` was told to look, as a target writes it.
///
/// **Every one of the five spells the offset as a plain trailing number** —
/// `lag(x, 12)`, `shift(12)`, `F.lag(x, 12)` — so what differs between them is
/// the punctuation around it and not the thing itself. It lives here rather
/// than five times over because a default that drifts between backends is the
/// quiet disagreement §3.1 exists to refuse.
///
/// Empty when nobody asked, so the common sentence keeps rendering as the short
/// call it already did. The checker has already refused anything but a whole
/// number of at least one, so this never has to decide what a bad one means.
pub fn step(args: &[Expr]) -> String {
    match args.get(1) {
        Some(Expr::Whole { value, .. }) => format!(", {value}"),
        _ => String::new(),
    }
}

/// The same, for a target that writes the offset on its own: `.shift(12)`.
///
/// `sign` is what a backward step looks like there — polars and pandas both
/// walk the other way on a negative — so `following` passes `-`.
pub fn step_alone(args: &[Expr], sign: &str) -> String {
    match args.get(1) {
        Some(Expr::Whole { value, .. }) => format!("{sign}{value}"),
        _ => format!("{sign}1"),
    }
}
