//! Which text columns a query uses only to tell rows apart and to put them in order.
//!
//! `summarize ... by [region]` and `sort [region]` ask of two regions whether they are alike and
//! which comes first, and never what the letters are. So a host that holds the table may give each
//! row the number of its region instead, with the regions numbered in the order of their letters,
//! and every step means what it meant. The numbers come back where the answer has the column, and
//! the host knows what each stands for.
//!
//! **Numbers of one width are what a sort is fast on.** A million groups went into the order of a
//! text column and a number in 64 ms, and in 23 by its numbers (DuckDB 2.0.1, 2026-12-26).
//!
//! What a column is used for is a fact about the sentence, so it is worked out here. Whether it
//! pays to number a column is the host's to say, who knows how long that takes it.

use std::collections::HashSet;

use crate::backend::{order_is_read, reads_order};
use crate::carried::{followed, Origin};
use crate::check::{Checked, Schema, Tables, Type};
use crate::plan::{Expr, Step};

/// A text column whose letters the query never reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    pub origin: Origin,
    /// Whether every row is put in order by it, by a `sort` or inside a window, and not only a
    /// group or the few rows of a `take`.
    pub rows: bool,
    /// The columns of its table that make a group together with it. Where those have many values
    /// there are many groups to put in order.
    pub beside: Vec<String>,
}

/// The text columns of the tables a sentence reads that it uses as keys and in no other way.
pub(crate) fn keys(checked: &Checked, input: &Schema, others: &Tables) -> Vec<Key> {
    let plan = &checked.plan;
    let (mut read, mut rows) = (HashSet::<Origin>::new(), HashSet::<Origin>::new());
    // The columns each `summarize` and `drop_duplicates` makes its groups of.
    let mut groups: Vec<Vec<Origin>> = Vec::new();
    let of_table = |table: &str, column: &str| Origin { table: table.to_string(), column: column.to_string() };

    followed(checked, input, |i, held| {
        let from = |name: &str| held.iter().find(|(n, _)| n == name).map(|(_, from)| from.clone()).unwrap_or_default();
        // What the letters of are read, by an expression and by a question asked of another table.
        let letters = |value: &Expr, read: &mut HashSet<Origin>, rows: &mut HashSet<Origin>| {
            let mut counted: Option<*const Expr> = None;
            value.walk(&mut |e| match e {
                // How many different values there are is a question about which are alike.
                Expr::Call { name, args, .. } if name == "unique_count" => {
                    counted = args.first().filter(|a| matches!(a, Expr::Column(_))).map(|a| a as *const Expr);
                }
                Expr::Column(name) if counted != Some(e as *const Expr) => read.extend(from(&name.text)),
                Expr::Window { key: Some(key), .. } => rows.extend(from(&key.column.text)),
                Expr::Matching { other, by, .. } => {
                    for key in by {
                        read.extend(from(&key.this.text));
                        read.insert(of_table(&other.text, &key.other.text));
                    }
                }
                // A rule about columns by their names, which the checker writes out.
                Expr::Quantified { .. } => read.extend(held.iter().flat_map(|(_, from)| from.iter().cloned())),
                _ => {}
            });
        };
        match &plan.steps[i] {
            Step::Pick { .. } | Step::Rename { .. } | Step::DropMissing { .. } | Step::Take { .. } => {}
            Step::DropDuplicates { .. } => groups.push(held.iter().flat_map(|(_, from)| from.iter().cloned()).collect()),
            Step::Keep { condition, .. } => letters(condition, &mut read, &mut rows),
            Step::Add { values, by, .. } => {
                // `add [area] as [region]` is the column again, under a second name.
                for v in values.iter().filter(|v| !matches!(v.value, Expr::Column(_))) {
                    letters(&v.value, &mut read, &mut rows);
                }
                if values.iter().any(|v| v.value.windows() || reads_order(&v.value)) {
                    rows.extend(by.iter().flat_map(|b| from(&b.text)));
                }
            }
            Step::Summarize { values, by, .. } => {
                values.iter().for_each(|v| letters(&v.value, &mut read, &mut rows));
                groups.push(by.iter().flat_map(|b| from(&b.text)).collect());
            }
            Step::Sort { keys, .. } => {
                // Of rows that a `take` follows the engine puts only the first few in order.
                let few = matches!(plan.steps.get(i + 1), Some(Step::Take { .. }));
                if !few && order_is_read(plan, &checked.entering, i) {
                    rows.extend(keys.iter().flat_map(|k| from(&k.column.text)));
                }
            }
            Step::FillMissing { values, .. } => {
                for v in values {
                    read.extend(from(&v.name.text));
                    letters(&v.value, &mut read, &mut rows);
                }
            }
            // The two tables may number the same text differently.
            Step::Join { other, by, .. } => {
                for key in by {
                    read.extend(from(&key.this.text));
                    read.insert(of_table(&other.text, &key.other.text));
                }
            }
            // What these make holds the values of several columns, or takes its columns' names from
            // the values.
            Step::AddRows { other, .. } => {
                read.extend(held.iter().flat_map(|(_, from)| from.iter().cloned()));
                let theirs = if other.text == plan.source { Some(input) } else { others.get(&other.text) };
                read.extend(theirs.into_iter().flat_map(|s| s.names()).map(|column| of_table(&other.text, &column)));
            }
            Step::Lengthen { .. } | Step::AddCombinations { .. } => read.extend(held.iter().flat_map(|(_, from)| from.iter().cloned())),
            Step::Widen { name, value, by, missing, .. } => {
                for part in name.named_parts() {
                    read.extend(from(part));
                }
                for v in [Some(value), missing.as_ref()].into_iter().flatten() {
                    letters(v, &mut read, &mut rows);
                }
                read.extend(held.iter().filter(|(n, _)| !by.iter().any(|b| b.text == *n)).flat_map(|(_, from)| from.iter().cloned()));
            }
        }
    });

    let described = |table: &String| if *table == plan.source { Some(input) } else { others.get(table) };
    plan.tables()
        .iter()
        .filter_map(|table| Some((table, described(table)?)))
        .flat_map(|(table, schema)| schema.columns.iter().filter(|(_, kind)| *kind == Type::Text).map(|(column, _)| of_table(table, column)))
        .filter(|origin| !read.contains(origin))
        .map(|origin| {
            // The first, which later ones make groups of the groups of.
            let group = groups.iter().find(|group| group.contains(&origin)).into_iter().flatten();
            let beside = group.filter(|o| o.table == origin.table && o.column != origin.column).map(|o| o.column.clone()).collect();
            Key { rows: rows.contains(&origin), beside, origin }
        })
        .collect()
}
