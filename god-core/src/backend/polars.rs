//! A plan as polars, for reading rather than for running.
//!
//! Nothing executes this. It exists so that someone can ask what a sentence
//! would be in a language they already know, and get an answer they recognize
//! immediately:
//!
//! ```text
//! sales then keep where [region] is "West" then take 10
//!
//! (sales
//!     .filter(pl.col("region") == "West")
//!     .head(10))
//! ```
//!
//! **polars is the closest of the printing targets to the grammar itself**, and
//! the rendering is short because of it. A verb is a method, a column is
//! `pl.col`, and the two reshaping verbs are one call each. Where the other
//! targets need a paragraph, this one needs a line, and that is worth seeing
//! next to them.
//!
//! Two places the fit is not exact, and both are recorded where they happen:
//! `add_rows` is a function over two frames rather than a method on one, and a
//! name pattern with more than one piece has to be taken apart after the
//! unpivot rather than during it.
//!
//! The chain is wrapped in parentheses so the printed text is something a reader
//! can paste. A leading `.` on a continuation line is not a statement in Python
//! the way `|>` is an operator in R, so the parentheses are doing real work
//! rather than decorating.

use super::Backend;
use crate::check::Schema;
use crate::plan::*;

pub struct Polars;

impl Backend for Polars {
    fn name(&self) -> &'static str {
        "polars"
    }

    fn render(&self, plan: &Plan, entering: &[Schema]) -> String {
        let mut calls: Vec<String> = Vec::new();
        let numbered = super::Numbered::new(plan, entering);

        for (i, step) in plan.steps.iter().enumerate() {
            super::writing(plan, entering, Some(i));
            match step {
                // A filtering join is a `how=` on the join here rather than a
                // condition inside the filter, which is the reason the grammar
                // only lets `matching` stand as the whole question.
                Step::Keep { condition, .. } => match filtering_join(condition) {
                    Some((other, by, negated)) => calls.push(format!(
                        "join({}, {}, how=\"{}\")",
                        other.text,
                        join_on(by),
                        if negated { "anti" } else { "semi" }
                    )),
                    None => calls.push(format!("filter({})", expr(condition))),
                },

                Step::Pick { names, all_but, .. } => {
                    let listed = list(names);
                    if *all_but {
                        calls.push(format!("drop({listed})"));
                    } else {
                        calls.push(format!("select({listed})"));
                    }
                }

                Step::Add { values, by, .. } => {
                    let args: Vec<String> = values
                        .iter()
                        .map(|v| {
                            let value = receiver(&v.value);
                            // `over` is how a value is worked out within a group
                            // and handed back to every row, which is exactly what
                            // `by` means on `add`.
                            let scoped = if by.is_empty() {
                                value
                            } else {
                                format!("{value}.over({})", list(by))
                            };
                            format!("{scoped}.alias({})", text(&v.name.text))
                        })
                        .collect();
                    calls.push(format!("with_columns({})", args.join(", ")));
                    // **A window moves no row in polars**, so a sort still in
                    // force is not said again (2026-12-22): `sort` breaks ties
                    // as it likes unless told to keep them, and a second one
                    // may break them another way. After a step that settled an
                    // order of its own, a `join` or an `add_rows`, the query
                    // sorts the rows again, and so does this.
                    //
                    // **Only where its columns are still there** (2026-12-06),
                    // as the query says it: after `pick` took the sort's column
                    // away, `rank(...) by` was followed by a sort on it, and
                    // polars stopped with `ColumnNotFoundError`.
                    if values.iter().any(|v| v.value.windows()) && super::order_in_force(plan, entering, i).is_none() {
                        let names = entering[i].names();
                        if let Some(keys) = last_sort(plan, i).filter(|keys| keys.iter().all(|k| names.contains(&k.column.text))) {
                            calls.push(sort_by(keys, last_missing_first(plan, i)));
                        }
                    }
                }

                Step::Summarize { values, by, .. } => {
                    let args: Vec<String> = values
                        .iter()
                        .map(|v| format!("{}.alias({})", expr(&v.value), text(&v.name.text)))
                        .collect();
                    if by.is_empty() {
                        // No groups means one group, and `select` over an
                        // aggregate is how polars says that. `group_by` with an
                        // empty list is not a sentence it has.
                        calls.push(format!("select({})", args.join(", ")));
                    } else {
                        calls.push(format!("group_by({}).agg({})", list(by), args.join(", ")));
                        // Grouping promises nothing about the order the groups
                        // come back in, so they are ordered by the columns that
                        // define them.
                        calls.push(ordered(by));
                    }
                }

                Step::Sort { keys, missing_first, .. } => {
                    calls.push(sort_by(keys, *missing_first));
                }

                Step::Take { count, by, last, ties, .. } if *ties => {
                    // The same mechanism, in polars' spelling. `method="min"`
                    // is the ranking that shares a place among ties, which is
                    // the whole of what makes this keep them.
                    let sorted = last_sort(plan, i)
                        .expect("ties are only reached after a sort");
                    // Several keys are not one column to rank, so the rows are
                    // counted where they stand: [`super::level_on`].
                    if sorted.len() > 1 {
                        let place = format!("pl.int_range(pl.len()){}", if *last { ".reverse()" } else { "" });
                        let within = if by.is_empty() { place.clone() } else { format!("{place}.over({})", list(by)) };
                        calls.push(format!("filter({within} - {place}.over({}) < {count})", list(&super::level_on(by, sorted))));
                        if !numbered.settles(i) {
                            calls.push(restored(sorted, last_missing_first(plan, i), by, &entering[i]));
                        }
                        continue;
                    }
                    let first = &sorted[0];
                    let descending = first.descending != *last;
                    // **A missing key is ranked where the sort put it.** polars
                    // leaves it unranked, which no cut keeps, so the holes are
                    // given the place after every value, or the first places
                    // when they come first.
                    let column = format!("pl.col({})", text(&first.column.text));
                    let plain = format!(
                        "{column}.rank(method=\"min\", descending={})",
                        if descending { "True" } else { "False" }
                    );
                    let ranked = if last_missing_first(plan, i) != *last {
                        format!("({plain} + {column}.null_count()).fill_null(1)")
                    } else {
                        format!("{plain}.fill_null({column}.count() + 1)")
                    };
                    let scoped = if by.is_empty() {
                        ranked
                    } else {
                        format!("{ranked}.over({})", list(by))
                    };
                    calls.push(format!("filter({scoped} <= {count})"));
                    if !numbered.settles(i) {
                        calls.push(restored(sorted, last_missing_first(plan, i), by, &entering[i]));
                    }
                }

                // **Where a step before or after reads the order too, the rows
                // stay in the one it read** (2026-12-22). `group_by` hands its
                // groups back in any order, and sorting them again by every
                // column gave rows tied on the sort's keys a second order, so
                // the rows are counted in their group and kept where they are.
                Step::Take { count, by, last, .. } if numbered.settles(i) => {
                    let end = if *last { "tail" } else { "head" };
                    calls.push(if by.is_empty() {
                        format!("{end}({count})")
                    } else {
                        format!(
                            "filter(pl.int_range(pl.len()){}.over({}) < {count})",
                            if *last { ".reverse()" } else { "" },
                            list(by)
                        )
                    });
                }

                Step::Take { count, by, last, .. } => {
                    let end = if *last { "tail" } else { "head" };
                    if by.is_empty() {
                        calls.push(format!("{end}({count})"));
                        // The far end is restated with the query's tiebreak,
                        // so rows tied at it come back the same way round.
                        if *last {
                            if let Some(keys) = last_sort(plan, i) {
                                calls.push(restored(keys, last_missing_first(plan, i), by, &entering[i]));
                            }
                        }
                    } else {
                        calls.push(format!("group_by({}).{end}({count})", list(by)));
                        // Taking the first rows of each group regroups them, so
                        // the order the sort established has to survive it.
                        if let Some(keys) = last_sort(plan, i) {
                            calls.push(restored(keys, last_missing_first(plan, i), by, &entering[i]));
                        }
                    }
                }

                Step::Join { other, by, unmatched, .. } => {
                    let how = match unmatched {
                        Unmatched::This => "left",
                        Unmatched::None => "inner",
                        Unmatched::Both => "full",
                    };
                    // **`coalesce=True` is what makes a differing pair come back
                    // under this table's name.** Without it polars hands back
                    // `id` beside `customer_id` on every join kind, not only
                    // the full one.
                    //
                    // **A full join needs it even when the names agree**, and
                    // went without until 2026-10-01: polars does not coalesce a
                    // full join's key by default, so a row only the other table
                    // had arrived with its key missing and the value parked in
                    // `product_right`, which the next `pick` threw away.
                    let coalesce = if by.iter().all(JoinKey::is_same) && how != "full" {
                        String::new()
                    } else {
                        ", coalesce=True".to_string()
                    };
                    calls.push(format!(
                        "join({}, {}, how=\"{how}\"{coalesce})",
                        other.text,
                        join_on(by)
                    ));
                }

                // **The one verb that is a function over two frames rather than a
                // method on one.** `pl.concat([a, b])` is what a polars reader
                // writes with both frames in hand; `vstack` is the same thing as
                // a method, and it is what keeps this printable as one chain.
                Step::AddRows { other, .. } => calls.push(format!("vstack({})", other.text)),

                // The same mechanism pandas needs, in polars' spelling, and the
                // same reason: no library here has a word for it.
                //
                // `coalesce=True` is the entry that decides whether this is
                // right. A full join leaves polars holding two of each key —
                // the left's and the right's, one of them null on every row
                // that matched only one side — and without coalescing, the
                // grid's values would sit in a second column called
                // `region_right` while `region` stayed missing.
                Step::AddCombinations { names, by, .. } => {
                    let held: Vec<String> = by.iter().map(|n| n.text.clone()).collect();
                    let mut grid = String::new();
                    for (k, n) in names.iter().enumerate() {
                        let mut wanted = held.clone();
                        wanted.push(n.text.clone());
                        let distinct = format!(
                            "d.select({}).drop_nulls().unique()",
                            strings(&wanted)
                        );
                        if k == 0 {
                            grid = distinct;
                        } else if held.is_empty() {
                            grid = format!("{grid}.join({distinct}, how=\"cross\")");
                        } else {
                            grid = format!(
                                "{grid}.join({distinct}, on={}, how=\"inner\")",
                                strings(&held)
                            );
                        }
                    }
                    let keys: Vec<String> =
                        held.iter().cloned().chain(names.iter().map(|n| n.text.clone())).collect();
                    calls.push(format!(
                        "pipe(lambda d: d.join({grid}, on={}, how=\"full\", coalesce=True))",
                        strings(&keys)
                    ));
                }

                // Dropping repeats says nothing about the order the rest should
                // be in, and an answer that reorders itself between runs is not
                // predictable. Its groups are the distinct rows, so ordering by
                // every column is the same rule `summarize` follows.
                Step::DropDuplicates { .. } => {
                    calls.push("unique()".to_string());
                    let all: Vec<String> =
                        entering[i].columns.iter().map(|(c, _)| c.clone()).collect();
                    calls.push(format!("sort({}, nulls_last=True)", strings(&all)));
                }

                Step::Rename { values, .. } => {
                    let pairs: Vec<String> = values
                        .iter()
                        .map(|v| match &v.value {
                            Expr::Column(from) => {
                                format!("{}: {}", text(&from.text), text(&v.name.text))
                            }
                            other => format!("{}: {}", expr(other), text(&v.name.text)),
                        })
                        .collect();
                    calls.push(format!("rename({{{}}})", pairs.join(", ")));
                }

                Step::DropMissing { names, .. } => {
                    if names.is_empty() {
                        calls.push("drop_nulls()".to_string());
                    } else {
                        calls.push(format!("drop_nulls({})", list(names)));
                    }
                }

                Step::FillMissing { values, .. } => {
                    let filled: Vec<String> = values
                        .iter()
                        .map(|v| {
                            // `fill_null(None)` is polars' "say a value or a
                            // strategy", and refused (round 13); a hole filled
                            // with a hole is the column as it was.
                            let filler = match &v.value {
                                Expr::Missing { .. } => "pl.lit(None)".to_string(),
                                other => expr(other),
                            };
                            format!("pl.col({}).fill_null({filler})", text(&v.name.text))
                        })
                        .collect();
                    calls.push(format!("with_columns({})", filled.join(", ")));
                }

                Step::Lengthen { resolved, .. } => {
                    let Some(shape) = resolved else { continue };
                    calls.extend(lengthen(shape));
                    calls.push(format!("sort({}, nulls_last=True)", strings(&lengthen_order(shape))));
                }

                Step::Widen { name: pattern, value, by, missing, giving, .. } => {
                    // **A name made of more than one column's values is worked
                    // out into a column first**, its own text and all, as the
                    // query writes it, and pivoted on from there (2026-12-06).
                    // Pivoted on `week` itself, `"wk{week}"` named its columns
                    // `1` and `2`, or `1.0` and `2.0` for a week held as a
                    // float, so `giving [wk1, wk2]` selected columns nothing
                    // had made; and pivoted on a name in parts, polars names a
                    // column `{"a",1}`.
                    let built = super::widen_name(pattern, false).map(|named| {
                        let taken: Vec<String> = entering[i].columns.iter().map(|(c, _)| c.clone()).collect();
                        let column = super::name_column(&taken);
                        calls.push(format!("with_columns({}.alias({}))", receiver(&named), text(&column)));
                        column
                    });
                    // **Without `giving`, the columns come in the order of the
                    // values they are named from** (2026-12-06), which is the
                    // query's rule: a number as a number, so `wk1, wk2, wk10`,
                    // and a name in parts by its first part, then the next.
                    // `sort_columns=True` sorts the names, and a name worked
                    // out as text sorts as text, `wk1, wk10, wk2`. So the rows
                    // are sorted by the parts first, and `pivot` keeps the
                    // order it meets the names in; the rows are sorted again
                    // after it, so this one moves no row of the answer.
                    //
                    // **A value that reads the rows in order keeps its cell's
                    // order through it.** Every row of one cell holds the same
                    // parts, so a sort that keeps ties as they stood leaves
                    // `first` reading the row the earlier `sort` put first,
                    // and polars keeps ties only when asked.
                    let by_parts_order = built.is_some() && giving.is_empty();
                    if by_parts_order {
                        let parts: Vec<String> = pattern.named_parts().iter().map(|p| p.to_string()).collect();
                        let kept = if super::reads_order(value) { ", maintain_order=True" } else { "" };
                        calls.push(format!("sort({}{kept})", strings(&parts)));
                    }
                    let named: Vec<&str> = match &built {
                        Some(column) => vec![column.as_str()],
                        None => pattern.named_parts(),
                    };
                    let pieces: Vec<String> = named.iter().map(|p| text(p)).collect();
                    let mut args = vec![format!("on={}", pieces[0])];
                    // **A computed cell is worked out first**, one row per
                    // cell, and `pivot` is handed the column that makes:
                    // `values` takes a column's name, and `value total([revenue]
                    // - [cost])` had been written there whole.
                    let mut counted_into: Option<Vec<String>> = None;
                    if super::computed_cell(value) {
                        let index = super::cell_index(&named, by, value, entering.get(i));
                        let mut grouped: Vec<String> = index.clone();
                        grouped.extend(named.iter().map(|p| p.to_string()));
                        let held = super::cell_column(&grouped);
                        // A cell that is not an aggregate is one row's value,
                        // which the query refuses to choose between.
                        let cell = match value {
                            Expr::Call { name: fname, .. } if crate::vocabulary::is_aggregate(fname) => expr(value),
                            _ => format!("{}.first()", receiver(value)),
                        };
                        calls.push(format!(
                            "group_by({}, maintain_order=True).agg({cell}.alias({}))",
                            strings(&grouped),
                            text(&held)
                        ));
                        if !index.is_empty() {
                            args.push(format!("index={}", strings(&index)));
                        }
                        args.push(format!("values={}", text(&held)));
                        // **A count of a pair with no rows is 0**, as the
                        // query writes it (round 13): `pivot` leaves a pair it
                        // never met missing.
                        if matches!(value, Expr::Call { name, .. } if name == "unique_count" || name == "row_count") {
                            counted_into = Some(index.clone());
                        }
                    } else if !by.is_empty() {
                        args.push(format!("index={}", list(by)));
                    }
                    // An aggregate in `value` is what answers "two rows want one
                    // cell", and over here that is a separate argument naming the
                    // function rather than an expression wrapping the column.
                    match aggregate_of(value) {
                        _ if super::computed_cell(value) => {}
                        // **`row_count()` names no column and `pivot` must be
                        // given one**, so it counts the first name column's
                        // rows, which every row in a cell has.
                        _ if matches!(value, Expr::Call { name, .. } if name == "row_count") => {
                            args.push(format!("values={}", pieces[0]));
                            args.push("aggregate_function=\"len\"".to_string());
                        }
                        // **`join_rows` keeps the reader's separator**, over the
                        // cell's values the way `summarize` writes it over a
                        // group's. Written as `values` alone, the whole call
                        // went where a column name belongs.
                        _ if matches!(value, Expr::Call { name, .. } if name == "join_rows") => {
                            let Expr::Call { args: given, .. } = value else { unreachable!() };
                            args.push(format!("values={}", column_text(&given[0])));
                            let sorted = if super::in_own_order() { ".sort()" } else { "" };
                            args.push(format!(
                                "aggregate_function=pl.when(pl.element().count() > 0).then(pl.element().drop_nulls(){sorted}.str.join({}))",
                                expr(&given[1])
                            ));
                        }
                        _ if matches!(value, Expr::Call { name, .. } if name == "percentile") => {
                            let Expr::Call { args: given, .. } = value else { unreachable!() };
                            args.push(format!("values={}", column_text(&given[0])));
                            args.push(format!("aggregate_function=pl.element().quantile({}, \"linear\")", super::out_of_one(given.get(1))));
                        }
                        // A cell of nothing but holes totals to missing, and a
                        // distinct count skips them, as in `summarize`. Both
                        // need an expression over the cell's values, which
                        // `pivot` takes as `pl.element()`.
                        Some(("sum", inner)) => {
                            args.push(format!("values={}", column_text(&inner)));
                            args.push("aggregate_function=pl.when(pl.element().count() > 0).then(pl.element().sum())".to_string());
                        }
                        Some(("n_unique", inner)) => {
                            args.push(format!("values={}", column_text(&inner)));
                            args.push("aggregate_function=pl.element().drop_nulls().n_unique()".to_string());
                        }
                        // **`pivot` takes eight names for its function, and
                        // `std` is not one of them**: polars refuses it with
                        // `invalid input for aggregate_function`. The cell is
                        // the expression `summarize` writes, over its values.
                        Some(("std", inner)) => {
                            args.push(format!("values={}", column_text(&inner)));
                            args.push("aggregate_function=pl.element().std()".to_string());
                        }
                        Some((word, inner)) => {
                            args.push(format!("values={}", column_text(&inner)));
                            args.push(format!("aggregate_function=\"{word}\""));
                        }
                        None => args.push(format!("values={}", column_text(value))),
                    }
                    // **Without `giving`, the new columns come in the order the
                    // query gives them, which is sorted**; `pivot` keeps the
                    // order it first meets them in unless told. A name worked
                    // out of its parts was put in order above instead.
                    if giving.is_empty() && !by_parts_order {
                        args.push("sort_columns=True".to_string());
                    }
                    calls.push(format!("pivot({})", args.join(", ")));
                    if let Some(index) = counted_into {
                        calls.push(format!("with_columns(pl.exclude({}).fill_null(0))", strings(&index)));
                    }
                    // **`missing` fills the new columns and nothing else**
                    // (2026-12-06): `fill_null` on the whole frame filled a
                    // `by` column's hole too, wherever the filler was text and
                    // so was the column. `missing` always has `giving`, so the
                    // new columns are known.
                    if let Some(filler) = missing {
                        let made: Vec<String> = giving.iter().map(|n| n.text.clone()).collect();
                        calls.push(format!("with_columns(pl.col({}).fill_null({}))", strings(&made), expr(filler)));
                    }
                    if !by.is_empty() {
                        calls.push(ordered(by));
                    }
                    // **And then the column order `giving` sets.** The query writes the
                    // grouping columns and then the listed ones in that order;
                    // this one met them sorted, or in the order the data held
                    // them, so the printed answer agreed with the query only
                    // when the data happened to fall in `giving`'s order.
                    if !giving.is_empty() {
                        let order: Vec<Name> = by.iter().chain(giving.iter()).cloned().collect();
                        calls.push(format!("select({})", list(&order)));
                    }
                }
            }
        }

        super::writing(plan, entering, None);
        if calls.is_empty() {
            return plan.source.clone();
        }
        format!(
            "({}\n    .{})",
            plan.source,
            calls.join("\n    .")
        )
    }
}

/// `lengthen` as one `unpivot`, plus whatever taking the name apart needs.
///
/// **One piece is one call and the rest is arithmetic on text.** polars unpivots
/// into exactly one name column, so a pattern with two pieces has to be split
/// afterward and a `{value}` pattern has to be pivoted back. That is not a
/// failing of polars; it is the same work tidyr hides behind `names_sep` and
/// `names_pattern`, made visible. Seeing the difference is the reason a reader
/// asked.
fn lengthen(shape: &Lengthened) -> Vec<String> {
    let mut calls = Vec::new();

    // Every column that gets stacked, in the order the table had them, with no
    // repeats: one block per output row group, and a `{value}` pattern reads
    // several sources into one block.
    let mut stacked: Vec<String> = Vec::new();
    for row in &shape.rows {
        for source in &row.sources {
            if !stacked.contains(source) {
                stacked.push(source.clone());
            }
        }
    }

    let simple = shape.name_columns.len() == 1 && shape.value_columns.len() == 1;
    // A name column to split, when the pattern has more than one piece. It is
    // dropped again below, so its name only has to survive two calls, and it
    // is one no column of the step has.
    let (holding, held, piece) = super::lengthen_names(shape);

    let mut args = Vec::new();
    if !shape.keep.is_empty() {
        args.push(format!("index={}", strings(&shape.keep)));
    }
    args.push(format!("on={}", strings(&stacked)));
    args.push(format!("variable_name={}", text(&holding)));
    args.push(format!("value_name={}", text(&held)));
    calls.push(format!("unpivot({})", args.join(", ")));

    if simple {
        return calls;
    }

    // The pieces of the name, in order. A `{value}` piece says which value
    // column the rest of the row belongs to, so it is split out under a name of
    // its own and then read back as column headings.
    let mut pieces: Vec<String> = shape.name_columns.clone();
    if shape.value_columns.len() > 1 {
        pieces.push(piece.clone());
    }
    let separator = separator_of(&stacked, &pieces);
    let splits: Vec<String> = pieces
        .iter()
        .enumerate()
        .map(|(i, piece)| {
            format!(
                "pl.col({}).str.split({}).list.get({i}).alias({})",
                text(&holding),
                text(&separator),
                text(piece)
            )
        })
        .collect();
    calls.push(format!("with_columns({})", splits.join(", ")));
    calls.push(format!("drop({})", text(&holding)));

    if shape.value_columns.len() > 1 {
        let mut index = shape.keep.clone();
        index.extend(shape.name_columns.iter().cloned());
        calls.push(format!(
            "pivot(on={}, index={}, values={})",
            text(&piece),
            strings(&index),
            text(&held)
        ));
    }
    calls
}

/// The order a `lengthen` has to restate.
///
/// Stacking columns into rows is one more step that decides the order for
/// itself, so the answer is ordered by what it produced: the columns that were
/// kept, then the names, then the values.
fn lengthen_order(shape: &Lengthened) -> Vec<String> {
    shape
        .keep
        .iter()
        .chain(shape.name_columns.iter())
        .chain(shape.value_columns.iter())
        .cloned()
        .collect()
}

/// `sort` over a list of columns, all ascending, missing last.
///
/// **polars is the target whose default disagrees here.** `sort` with nothing
/// said puts the absent rows first, so god's own determinism orderings — the
/// ones added after a `group_by`, a `unique`, a `lengthen` or a `widen`,
/// because those promise nothing about row order — came back the other way up
/// from every other target. Measured through god: `summarize [n] as
/// row_count() by [g]` over a `g` with one hole answered `east, west, missing`
/// on DuckDB and `missing, east, west` in the printed polars.
fn ordered(names: &[Name]) -> String {
    format!("sort({}, nulls_last=True)", list(names))
}

/// `sort` over keys that may carry a direction.
fn sort_by(keys: &[SortKey], missing_first: bool) -> String {
    let columns: Vec<String> = keys.iter().map(|k| text(&k.column.text)).collect();
    let mut args = vec![format!("[{}]", columns.join(", "))];
    if keys.iter().any(|k| k.descending) {
        let flags: Vec<String> = keys
            .iter()
            .map(|k| if k.descending { "True" } else { "False" }.to_string())
            .collect();
        args.push(format!("descending=[{}]", flags.join(", ")));
    }
    // **Always written here, because polars is the backend that disagrees.**
    // Its `sort` puts a missing value *first* by default, in both directions,
    // where every other target the grammar writes puts it last. So the default
    // is the case that needs saying, and leaving it off is the bug this
    // argument was added to fix.
    args.push(format!("nulls_last={}", if missing_first { "False" } else { "True" }));
    format!("sort({})", args.join(", "))
}

/// **The order the query hands a grouped or tied `take` back in**: the
/// sort's keys, then the groups, then every other column, ascending with a
/// missing value last. The query has broken ties that way since finding 11 was
/// fixed, so two rows tied on the sort's keys come back the same way round
/// everywhere; restating the keys alone left them in this library's order, and
/// on a table with holes, where a missing key ties with a missing key, that
/// differed. Found 2026-10-01, when the parity harness began comparing order.
fn restored(keys: &[SortKey], missing_first: bool, by: &[Name], entering: &Schema) -> String {
    let mut columns: Vec<String> = keys.iter().map(|k| text(&k.column.text)).collect();
    let mut down: Vec<&str> = keys.iter().map(|k| if k.descending { "True" } else { "False" }).collect();
    let mut last: Vec<&str> = keys.iter().map(|_| if missing_first { "False" } else { "True" }).collect();
    let mut rest: Vec<String> = by.iter().map(|n| n.text.clone()).collect();
    for (c, _) in &entering.columns {
        if !rest.contains(c) {
            rest.push(c.clone());
        }
    }
    for c in rest {
        if !keys.iter().any(|k| k.column.text == c) {
            columns.push(text(&c));
            down.push("False");
            last.push("True");
        }
    }
    format!(
        "sort([{}], descending=[{}], nulls_last=[{}])",
        columns.join(", "),
        down.join(", "),
        last.join(", ")
    )
}

/// Where that same `sort` put its missing values, which a restatement has to
/// carry as well. Restating the keys and dropping the placement would reorder
/// the rows the sort had deliberately placed.
fn last_missing_first(plan: &Plan, before: usize) -> bool {
    plan.steps[..before]
        .iter()
        .rev()
        .find_map(|step| match step {
            Step::Sort { missing_first, .. } => Some(*missing_first),
            _ => None,
        })
        .unwrap_or(false)
}

/// The most recent `sort` before a step, whose order a later step has to restate.
fn last_sort(plan: &Plan, before: usize) -> Option<&[SortKey]> {
    plan.steps[..before].iter().rev().find_map(|step| match step {
        Step::Sort { keys, .. } => Some(keys.as_slice()),
        _ => None,
    })
}

/// The text between the pieces of a stacked column's name.
///
/// The checker has already matched every stacked column against the pattern, so
/// the separator is whatever sits between the pieces in a name that matched.
/// Reading it back off the data rather than off the pattern keeps this honest
/// when the pattern's literals are empty.
fn separator_of(stacked: &[String], pieces: &[String]) -> String {
    for candidate in ["_", ".", "-", " "] {
        if stacked
            .iter()
            .all(|s| s.matches(candidate).count() + 1 == pieces.len())
        {
            return candidate.to_string();
        }
    }
    "_".to_string()
}

/// The aggregate wrapping a single column, as polars' own word for it.
///
/// `value average([answer])` is one clause here and two arguments there, so the
/// two halves have to come apart again to be written out.
fn aggregate_of(value: &Expr) -> Option<(&'static str, Expr)> {
    let Expr::Call { name: fname, args, .. } = value else {
        return None;
    };
    if args.len() != 1 {
        return None;
    }
    let word = match fname.as_str() {
        "total" => "sum",
        "average" => "mean",
        "median" => "median",
        "smallest" => "min",
        "largest" => "max",
        "standard_deviation" => "std",
        "first" => "first",
        "last" => "last",
        // Not `"len"`, which counts the cell's rows, a value seen twice twice.
        "unique_count" => "n_unique",
        _ => return None,
    };
    Some((word, args[0].clone()))
}

/// The bare name of a column, for an argument that wants a name and not an
/// expression. `pivot` takes its `values` that way.
fn column_text(e: &Expr) -> String {
    match e {
        Expr::Column(n) => text(&n.text),
        other => expr(other),
    }
}

/// The table and key of a `keep` that is really a filtering join, and whether it
/// is the anti one.
fn filtering_join(condition: &Expr) -> Option<(&Name, &[JoinKey], bool)> {
    match condition {
        Expr::Matching { other, by, .. } => Some((other, by, false)),
        Expr::Not { inner, .. } => match inner.as_ref() {
            Expr::Matching { other, by, .. } => Some((other, by, true)),
            _ => None,
        },
        _ => None,
    }
}

fn list(names: &[Name]) -> String {
    let quoted: Vec<String> = names.iter().map(|n| text(&n.text)).collect();
    format!("[{}]", quoted.join(", "))
}

/// How a join names its keys: `on=` where both tables agree, and the two-sided
/// pair where they do not.
///
/// polars refuses to mix them, so one differing key puts every key into the
/// long form — the same rule pandas has, arrived at independently.
fn join_on(keys: &[JoinKey]) -> String {
    if keys.iter().all(JoinKey::is_same) {
        let mine: Vec<Name> = keys.iter().map(|k| k.this.clone()).collect();
        return format!("on={}", list(&mine));
    }
    let mine: Vec<Name> = keys.iter().map(|k| k.this.clone()).collect();
    let theirs: Vec<Name> = keys.iter().map(|k| k.other.clone()).collect();
    format!("left_on={}, right_on={}", list(&mine), list(&theirs))
}

fn strings(names: &[String]) -> String {
    let quoted: Vec<String> = names.iter().map(|n| text(n)).collect();
    format!("[{}]", quoted.join(", "))
}

fn text(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

/// A value standing where polars would otherwise read it as a column name.
///
/// **`then("big")` is the column called `big`, not the word.** polars resolves a
/// bare string to a column wherever an expression is expected, so a rendering
/// that looks exactly right returns the wrong thing, or fails naming a column
/// nobody wrote. It is the same shape as a wrongly quoted identifier on Spark:
/// the text reads correctly and means something else, and only running it says
/// so. A number cannot be a column name, so only text needs the wrapper.
fn literal(e: &Expr) -> String {
    match e {
        Expr::Text { value, .. } => format!("pl.lit({})", text(value)),
        other => expr(other),
    }
}

/// A value something is asked of, with a written one made an expression:
/// `1.alias("g")` is a `SyntaxError` and `"x".str.to_uppercase()` an
/// `AttributeError`, where `pl.lit(1)` and `pl.lit("x")` are expressions.
fn receiver(e: &Expr) -> String {
    if super::constant(e) {
        format!("pl.lit({})", expr(e))
    } else {
        whole(expr(e))
    }
}

/// A divisor, missing where it is 0, and nothing where it is 0 as written.
fn divided_by(e: &Expr) -> Option<String> {
    match super::divisor(e) {
        super::Divisor::Safe => Some(expr(e)),
        super::Divisor::Nought => None,
        super::Divisor::Read => Some(format!("{}.replace(0, None)", receiver(e))),
    }
}

/// A value a method is about to be called on, `~` held in parentheses: a
/// method binds tighter, so `(not [ok]) is missing` was printed
/// `~pl.col("ok").is_null()`, which asks whether the truth is *there*.
fn whole(written: String) -> String {
    if written.starts_with('~') {
        format!("({written})")
    } else {
        written
    }
}

/// A small whole number polars makes, widened where arithmetic will meet it.
///
/// **polars keeps a count in 32 bits with no sign, and a month, a day and an
/// hour in 8** (2026-12-21), and arithmetic past the end wraps round and says
/// nothing: `hour([at]) * 60` was -4 at five in the afternoon, and `[n] -
/// previous([n])` over a falling `row_count()` was 4294967295. A pipeline that
/// only counts, or only takes a month, is written as a polars reader writes it.
fn counted(written: String) -> String {
    if super::reckoned() {
        format!("{written}.cast(pl.Int64)")
    } else {
        written
    }
}

fn expr(e: &Expr) -> String {
    match e {
        Expr::Column(n) => format!("pl.col({})", text(&n.text)),
        Expr::Text { value, .. } => text(value),
        Expr::Whole { value, .. } => value.to_string(),
        Expr::Decimal { value, .. } => {
            let s = format!("{value}");
            if s.contains('.') || s.contains('e') {
                s
            } else {
                format!("{s}.0")
            }
        }
        Expr::Truth { value, .. } => if *value { "True" } else { "False" }.to_string(),
        Expr::Missing { .. } => "None".to_string(),

        Expr::Arithmetic { op: Arith::Divide, left, right, .. } => match divided_by(right) {
            Some(by) => format!("({} / {by})", expr(left)),
            None if super::constant(left) => "None".to_string(),
            None => format!("({} / pl.lit(None))", expr(left)),
        },
        Expr::Arithmetic { op, left, right, .. } => {
            format!("({} {} {})", expr(left), op, expr(right))
        }
        Expr::Compare { op, left, right, .. } => {
            let symbol = match op {
                Compare::Is => "==",
                Compare::IsNot => "!=",
                Compare::Less => "<",
                Compare::LessOrEqual => "<=",
                Compare::Greater => ">",
                Compare::GreaterOrEqual => ">=",
            };
            format!("({} {symbol} {})", expr(left), expr(right))
        }
        // polars overloads the bitwise operators, so the parentheses are not
        // style: `&` binds tighter than `==` in Python and the expression means
        // something else without them.
        Expr::Logic { op, left, right, .. } => {
            let symbol = match op {
                Logic::And => "&",
                Logic::Or => "|",
            };
            format!("({} {symbol} {})", expr(left), expr(right))
        }
        // **`not` of a written truth is Python's `not`** (round 16): `~True`
        // is `-2`, Python's bitwise not of a whole number, so `not yes` was
        // `pl.lit(-2)`. Anything read from a row is an expression, and `~` is
        // polars' own `not` of one.
        Expr::Not { inner, .. } if super::constant(inner) => format!("(not {})", expr(inner)),
        Expr::Not { inner, .. } => format!("~{}", expr(inner)),
        // A member worked out from written values is asked one by one, as the
        // query's `IN` is, because `is_in` takes values and an expression in
        // its list was "nested object types" (round 16).
        Expr::In { left, set, negated, span } if !set.iter().all(super::written_member) => {
            let asked = expr(&super::in_as_is(left, set, *span));
            if *negated {
                format!("~{asked}")
            } else {
                asked
            }
        }
        Expr::In { left, set, negated, .. } => {
            let values: Vec<String> = set.iter().map(expr).collect();
            let written_as = |v: &Expr, word: &str| matches!(v, Expr::Call { name, args, .. } if name == word && matches!(args.as_slice(), [Expr::Text { .. }]));
            let word = if set.iter().any(|v| written_as(v, "to_datetime")) { "to_datetime(time_unit=\"us\")" } else { "to_date()" };
            let written_date = |v: &Expr| written_as(v, "to_date") || written_as(v, "to_datetime");
            // **The set is a Series of the left side's own kind** (round 13):
            // `is_in` refused Float64 values in a list of whole numbers, which
            // is what `average(...) in {100, 500}` asks, and a list of written
            // dates was a list of expressions, "nested object types".
            // Held as one list literal, so a group's answer asked of it is one
            // truth rather than a list of them.
            let test = if !set.is_empty() && set.iter().all(|v| matches!(v, Expr::Whole { .. } | Expr::Decimal { .. })) {
                format!(
                    "{}.cast(pl.Float64).is_in(pl.lit(pl.Series([{}], dtype=pl.Float64)).implode())",
                    receiver(left),
                    values.join(", ")
                )
            } else if !set.is_empty() && set.iter().all(written_date) {
                let days: Vec<String> = set
                    .iter()
                    .map(|v| match v {
                        Expr::Call { args, .. } => expr(&args[0]),
                        _ => unreachable!("every member is a written date"),
                    })
                    .collect();
                format!("{}.is_in(pl.lit(pl.Series([{}]).str.{word}).implode())", receiver(left), days.join(", "))
            } else {
                format!("{}.is_in([{}])", receiver(left), values.join(", "))
            };
            if *negated {
                format!("~{test}")
            } else {
                test
            }
        }
        Expr::IsMissing { inner, negated, .. } => {
            if *negated {
                format!("{}.is_not_null()", receiver(inner))
            } else {
                format!("{}.is_null()", receiver(inner))
            }
        }
        // Unreachable in a checked plan: `matching` may only stand as a whole
        // `keep` condition, and the step above renders that case as the join
        // polars actually has.
        Expr::Matching { other, .. } => format!("# matching({})", other.text),
        // **A quantified condition never reaches a backend**, because the
        // checker expands it into ordinary conditions before anything renders
        // (§13.11's move, for a question). It is written out in the grammar's
        // own words rather than panicking, so that the drawing of a sentence
        // that did *not* check still has something to show.
        Expr::Quantified { every, .. } => {
            format!("# {} of the matched columns", if *every { "every" } else { "any" })
        }

        // `"min"` is competition ranking, which is what a person means by rank:
        // ties share a place and the next one skips. polars defaults to the
        // average of the tied places, which is not it.
        Expr::Window { kind, key, .. } => match (kind, key) {
            (Window::Rank, Some(k)) if k.descending => {
                counted(format!("pl.col({}).rank(\"min\", descending=True)", text(&k.column.text)))
            }
            (Window::Rank, Some(k)) => {
                counted(format!("pl.col({}).rank(\"min\")", text(&k.column.text)))
            }
            (Window::Rank, None) => "pl.first().rank(\"min\")".to_string(),
            // Counting from 1, the way every other place in this grammar does.
            (Window::RowNumber, _) => "pl.int_range(1, pl.len() + 1)".to_string(),
        },
        // `literal=True` because the grammar's word looks for text a person
        // typed, and `contains` reads a regular expression otherwise.
        Expr::TextTest { op, left, value, .. } => match op {
            TextOp::Starts => format!("{}.str.starts_with({})", receiver(left), expr(value)),
            TextOp::Ends => format!("{}.str.ends_with({})", receiver(left), expr(value)),
            TextOp::Contains => {
                format!("{}.str.contains({}, literal=True)", receiver(left), expr(value))
            }
        },
        Expr::ColumnValue { .. } => "value".to_string(),
        Expr::ColumnKind { .. } => "kind".to_string(),
        // polars spells the arms as a chain, which is the shape closest to the
        // grammar's own: each test carries the value it gives, in order, and the
        // first match wins.
        Expr::When { arms, otherwise, .. } => {
            // Only the first arm is reached through the module. The rest are
            // methods on the chain, and writing `pl.when` again produces
            // `.pl.when`, which is not a thing.
            let mut out = String::new();
            for (test, value) in arms {
                out.push_str(&format!(
                    "{}when({}).then({})",
                    if out.is_empty() { "pl." } else { "." },
                    expr(test),
                    literal(value)
                ));
            }
            match otherwise {
                Some(fallback) => format!("{out}.otherwise({})", literal(fallback)),
                None => out,
            }
        }
        Expr::ColumnName { .. } => "name".to_string(),
        Expr::Call { name: fname, args, .. } => call(fname, args),

        // polars' own strict lookup: the dict is the pairs and `default=` is
        // the `otherwise`, which the sentence always carries. Its loose
        // sibling `replace` is the same sentence with `otherwise` naming the
        // column, so one spelling serves the whole word. The dict holds plain
        // Python values; only the default needs `pl.lit`, because a bare
        // string in that seat is read as a column name.
        Expr::Lookup { subject, pairs, otherwise, .. } => {
            let entries: Vec<String> = pairs
                .iter()
                .map(|(from, to)| format!("{}: {}", expr(from), expr(to)))
                .collect();
            format!(
                "{}.replace_strict({{{}}}, default={})",
                receiver(subject),
                entries.join(", "),
                literal(otherwise)
            )
        }

        // **`min_samples` defaults to the window size and counts present
        // values**, so polars' own default is the grammar's rule: missing
        // until the window holds n values, a hole in a full window included.
        // The step's `.over(...)` wraps the whole value where a `by` is
        // present, so the grouped form needs nothing said here.
        // polars' own words across a row pass over a hole, and its sum of none
        // is 0, so a row with no value is asked about first.
        Expr::AcrossRow { agg, parts, .. } => {
            let read = |how: &str| parts.iter().map(|p| format!("{}{how}", receiver(p))).collect::<Vec<_>>().join(", ");
            let parts = read("");
            match agg.as_str() {
                "average" => format!("pl.mean_horizontal({parts})"),
                "largest" => format!("pl.max_horizontal({parts})"),
                "smallest" => format!("pl.min_horizontal({parts})"),
                _ => format!("pl.when(pl.any_horizontal({})).then(pl.sum_horizontal({parts}))", read(".is_not_null()")),
            }
        }
        Expr::Rolling { agg, args, count, .. } if agg == "percentile" => format!(
            "{}.rolling_quantile({}, \"linear\", window_size={})",
            expr(&args[0]),
            super::out_of_one(args.get(1)),
            count.written_whole().unwrap_or_default()
        ),
        Expr::Rolling { agg, args, count, .. } => {
            let method = match agg.as_str() {
                "total" => "rolling_sum",
                "average" => "rolling_mean",
                "median" => "rolling_median",
                "smallest" => "rolling_min",
                "largest" => "rolling_max",
                "standard_deviation" => "rolling_std",
                other => unreachable!("`{other}` reached the polars backend inside `rolling`"),
            };
            let n = match count.as_ref() {
                Expr::Whole { value, .. } => *value,
                _ => unreachable!("the checker admits only a written whole number"),
            };
            format!("{}.{method}({n})", expr(&args[0]))
        }
    }
}

/// How polars spells each of the grammar's functions.
///
/// **Nearly every one is a method on the expression rather than a call around
/// it**, which is the one structural difference from the dplyr rendering and the
/// reason this reads as a chain throughout.
fn call(fname: &str, args: &[Expr]) -> String {
    // **An aggregate of a value that reads no row is worked out over the
    // rows** (ruled by the author 2026-11-13, round 16): `pl.lit(2).sum()` is
    // 2, where the query adds 2 for every row of the group, and its `std()`
    // of one value is missing where the query's is 0. `pl.repeat` makes the
    // value one per row of the frame or the group, in every seat.
    let per_row = crate::vocabulary::is_aggregate(fname) && args.first().is_some_and(super::reads_no_row);
    // The first argument is what nearly every method is called on.
    let arg = |i: usize| {
        args.get(i)
            .map(|a| match i {
                0 if per_row => format!("pl.repeat({}, pl.len())", receiver(a)),
                0 => receiver(a),
                _ => expr(a),
            })
            .unwrap_or_default()
    };
    match fname {
        // polars skips the absent value in an aggregate, which is what the
        // grammar's `total` means. Its total of no values is 0, though, and the
        // grammar's is missing, so the sum is asked for only where there is
        // something to count.
        "total" => format!("pl.when({0}.count() > 0).then({0}.sum())", arg(0)),
        "average" => format!("{}.mean()", arg(0)),
        "median" => format!("{}.median()", arg(0)),
        "percentile" => format!("{}.quantile({}, \"linear\")", arg(0), super::out_of_one(args.get(1))),
        "smallest" => format!("{}.min()", arg(0)),
        "largest" => format!("{}.max()", arg(0)),
        // `.std()` defaults to `ddof=1`, the sample deviation, which is the
        // definition the grammar's word names.
        "standard_deviation" => format!("{}.std()", arg(0)),
        // `drop_nulls` is written out rather than relied on: `str.join` already
        // skips a null, but saying so keeps this word's rule visible beside the
        // one `join_text` follows, which is the opposite.
        //
        // **`expr` and not `literal` here, which is the exact reverse of
        // `join_text` two arms down, and it was caught by running it.**
        // `concat_str` reads a bare piece of text in its list as a *column
        // name*, so a separator there has to be wrapped in `pl.lit`.
        // `str.join` takes its separator as a plain Python string and rejects
        // an expression outright — `'Expr' object is not an instance of 'str'`.
        // Two functions in one library, opposite requirements, and neither
        // fails until it runs.
        //
        // **Asked only where there is something to join**, for the reason
        // `total` is: `str.join` of nothing is an empty text, and the query
        // answers missing.
        // With no sort, the values in their own order.
        "join_rows" => format!(
            "pl.when({0}.count() > 0).then({0}.drop_nulls(){2}.str.join({1}))",
            arg(0),
            expr(&args[1]),
            if super::in_own_order() { ".sort()" } else { "" }
        ),
        "first" => format!("{}.first()", arg(0)),
        "last" => format!("{}.last()", arg(0)),
        // `n_unique` counts a missing value as one more, and a count of
        // distinct values skips it on every engine the sentence runs on.
        "unique_count" => counted(format!("{}.drop_nulls().n_unique()", arg(0))),
        "row_count" => counted("pl.len()".to_string()),
        // **`literal`, for the reason `join_text` below gives**: `pl.coalesce`
        // reads a bare piece of text in its list as a column name, so
        // `first_present([product], "none")` looked for a column called
        // `none`. Found 2026-10-01 by a probe sentence; nothing in the corpus
        // ended on a text fallback.
        "first_present" => format!(
            "pl.coalesce([{}])",
            args.iter().map(literal).collect::<Vec<_>>().join(", ")
        ),
        // `concat_str` leaves nulls alone by default, which is the rule the
        // grammar settled on, so nothing has to be said to get it.
        //
        // **`literal` rather than `expr`, and this was caught by running it.**
        // A separator is the commonest argument here and it is nearly always a
        // bare piece of text, which polars reads inside this list as a *column
        // name*: the printed line looked perfect and failed saying it could not
        // find a column called `" "`.
        "join_text" => format!(
            "pl.concat_str([{}])",
            args.iter().map(literal).collect::<Vec<_>>().join(", ")
        ),
        "year" => format!("{}.dt.year()", arg(0)),
        "month" => counted(format!("{}.dt.month()", arg(0))),
        "day" => counted(format!("{}.dt.day()", arg(0))),
        "hour" => counted(format!("{}.dt.hour()", arg(0))),
        // Monday is 1 here already, which is the numbering the grammar names.
        "weekday" => counted(format!("{}.dt.weekday()", arg(0))),
        "running_total" => format!("{}.cum_sum()", arg(0)),
        // polars keeps the sign convention the grammar refused the words for:
        // one row back is a positive shift, one row forward is a negative one.
        // Measured rather than assumed: polars answers 1 for -7 % 2, the same
        // as R and Python, so no correction is needed here.
        "remainder" => {
            format!("({} % {})", arg(0), divided_by(&args[1]).unwrap_or_else(|| "pl.lit(None)".to_string()))
        }
        // The everyday arithmetic shelf (2026-11-14), `round_to` as the
        // same arithmetic every target writes, in polars' methods.
        "round_to" => {
            let p = args[1].written_whole().unwrap_or(0);
            let scale = 10_i64.pow(p.unsigned_abs() as u32);
            let x = arg(0);
            if p >= 0 {
                format!("({x}.sign() * ({x}.abs() * {scale} + 0.5).floor() / {scale} + 0)")
            } else {
                format!("({x}.sign() * ({x}.abs() / {scale} + 0.5).floor() * {scale} + 0)")
            }
        }
        "absolute" => format!("{}.abs()", arg(0)),
        "square_root" => format!("pl.when({x} >= 0).then({x}.sqrt())", x = arg(0)),
        // **A negative whole power is written as a double** (round 18):
        // polars refuses to raise a column of whole numbers to a negative
        // whole power, where the query's `power` answers a fraction.
        "power" => {
            let under = super::divides(&args[1]);
            if let Some(n) = args[1].written_number().filter(|n| n.fract() == 0.0 && under) {
                format!("{}.replace(0, None).pow({n:?})", arg(0))
            } else if args[1].written_number().is_some_and(|n| n.fract() == 0.0) {
                format!("{}.pow({})", arg(0), expr(&args[1]))
            } else {
                let test = if under { ">" } else { ">=" };
                format!("pl.when({x} {test} 0).then({x}.pow({n}))", x = arg(0), n = expr(&args[1]))
            }
        }
        "log" => {
            let x = arg(0);
            let of = match args.get(1).and_then(Expr::written_number) {
                None => format!("{x}.log()"),
                Some(b) if b == 10.0 => format!("{x}.log10()"),
                Some(_) => format!("{x}.log({})", expr(&args[1])),
            };
            format!("pl.when({x} > 0).then({of})")
        }
        "days_between" => format!("({} - {}).dt.total_days()", expr(&args[1]), arg(0)),
        "days_after" => {
            let days = if args[1].written_whole().is_some() {
                expr(&args[1])
            } else {
                format!("{}.floor().cast(pl.Int64)", receiver(&args[1]))
            };
            format!("({} + pl.duration(days={days}))", arg(0))
        }
        "first_characters" => format!("{}.str.head({})", arg(0), expr(&args[1])),
        "last_characters" => format!("{}.str.tail({})", arg(0), expr(&args[1])),
        "characters_from" => {
            let from = args[1].written_whole().unwrap_or(1) - 1;
            match args.get(2) {
                Some(count) => format!("{}.str.slice({from}, {})", arg(0), expr(count)),
                None => format!("{}.str.slice({from})", arg(0)),
            }
        }
        "digits_of" => format!(
            "{}.str.replace_all(\",\", \"\", literal=True).str.extract(\"([0-9]+(?:[.][0-9]+)?)\", 1).cast(pl.Float64)",
            arg(0)
        ),
        "latest" => format!("{}.forward_fill()", arg(0)),
        "previous" => format!("{}.shift({})", arg(0), super::step_alone(args, "")),
        "following" => format!("{}.shift({})", arg(0), super::step_alone(args, "-")),
        "to_number" => format!("{}.cast(pl.Float64)", arg(0)),
        "round_below" => format!("{}.floor().cast(pl.Int64)", arg(0)),
        "round_above" => format!("{}.ceil().cast(pl.Int64)", arg(0)),
        // **A whole number is written whole, however it is stored**, which is
        // the query's rule: a float column's 100 casts to `100.0`. `% 1`
        // rather than `floor`, which polars refuses on an integer column, and
        // the cast is not strict, because both arms are worked out for every
        // row and a float past the bound is written as it is.
        "to_text" if args.first().is_some_and(super::holds_number) => format!(
            "pl.when(({0} % 1 == 0) & ({0}.abs() < 1e15)).then({0}.cast(pl.Int64, strict=False).cast(pl.String)).otherwise({0}.cast(pl.String))",
            arg(0)
        ),
        "to_text" if args.first().is_some_and(super::holds_moment) => format!("{}.dt.to_string(\"%Y-%m-%d %H:%M:%S%.f\")", arg(0)),
        "to_text" => format!("{}.cast(pl.String)", arg(0)),
        // **Parsed as a timestamp and then taken down to a date, and it needs
        // both halves.** `str.to_date` alone cannot parse `2026-01-02 14:30:00`
        // at all — it fails on the whole column — which is why this stopped
        // being a cast. But stopping at `to_datetime` kept the time, and every
        // other target drops it: `to_date` converts into a *date*, and a date
        // has no hour in it.
        //
        // **This line read `str.to_datetime` alone until 2026-08-19, under a
        // comment saying "DuckDB reads `to_date` as a timestamp, so `hour` has
        // an answer there".** DuckDB does not: `CAST('2026-01-02 14:30:00' AS
        // DATE)` is the DATE `2026-01-02` and `hour` of it is 0, measured three
        // ways. The defect that comment describes was real and the direction
        // was backwards, so the fix made printed polars answer 14 where the
        // engine answered 0.
        // A date is already one, and `.str` of it is refused (round 13).
        "to_date" if args.first().is_some_and(super::holds_date) => format!("{}.cast(pl.Date)", arg(0)),
        // **A hole is cast, not parsed** (round 15): `pl.lit(None).str` was
        // refused, "expected `String`, got `null`", so the one conversion that
        // writes a date's hole would not run, nor anything built on it.
        "to_date" if matches!(args.first(), Some(Expr::Missing { .. })) => format!("{}.cast(pl.Date)", arg(0)),
        "to_datetime" if !args.first().is_some_and(super::holds_text) => format!("{}.cast(pl.Datetime(\"us\"))", arg(0)),
        // **polars reads a format, and guesses only at a date written year
        // first**, so a date the other way round is put year first.
        "to_date" | "to_datetime" if args.len() > 1 => {
            let order = match super::date_order(args) {
                Some(super::DateOrder::DayFirst) => "${3}-${2}-${1}",
                _ => "${3}-${1}-${2}",
            };
            if fname == "to_date" {
                format!("{}.str.replace(r\"^\\s*(\\d+)\\D(\\d+)\\D(\\d{{4}}).*$\", \"{order}\").str.to_date(\"%Y-%m-%d\")", arg(0))
            } else {
                // Each way of writing the time has a format of its own, and a
                // text is read by the one that fits it.
                format!(
                    "pl.coalesce([{}.str.replace(r\"^\\s*(\\d+)\\D(\\d+)\\D(\\d{{4}})\", \"{order}\").str.to_datetime(f, time_unit=\"us\", strict=False) for f in (\"%Y-%m-%d\", \"%Y-%m-%d %H:%M\", \"%Y-%m-%d %H:%M:%S%.f\", \"%Y-%m-%d %I:%M %p\", \"%Y-%m-%d %I:%M:%S %p\")])",
                    arg(0)
                )
            }
        }
        "to_datetime" => format!("{}.str.to_datetime(time_unit=\"us\").dt.replace_time_zone(None)", arg(0)),
        "to_date" => format!("{}.str.to_datetime(time_unit=\"us\").dt.date()", arg(0)),
        "trim" => format!("{}.str.strip_chars()", arg(0)),
        "characters" => counted(format!("{}.str.len_chars()", arg(0))),
        // `literal=True` for the same reason `contains` needs it: the value is
        // text rather than a pattern.
        //
        // **A column where polars takes one value is read row by row**
        // (round 13): `replace_all` refused a column for its pattern, "dynamic
        // pattern length", and with a column for the replacement it kept the
        // text where a hole makes the query's answer missing.
        "replace_text" if matches!(args.get(1), Some(Expr::Text { .. })) && matches!(args.get(2), Some(Expr::Text { .. })) => {
            format!("{}.str.replace_all({}, {}, literal=True)", arg(0), arg(1), arg(2))
        }
        "replace_text" => format!(
            "pl.struct(x={}, p={}, r={}).map_elements(lambda t: None if None in (t[\"x\"], t[\"p\"], t[\"r\"]) else t[\"x\"].replace(t[\"p\"], t[\"r\"]), return_dtype=pl.String)",
            receiver(&args[0]),
            literal(&args[1]),
            literal(&args[2])
        ),
        // The grammar counts the pieces from 1 and polars indexes from 0, so the
        // difference is written here rather than left to the reader.
        //
        // **Past the last piece the answer is missing, as the query's is**
        // (round 13): `list.get` refused the index, "out of bounds". A piece
        // read from a column is counted from 1 and from the end as the query
        // counts it, and polars indexes from 0.
        "split_text" => {
            let piece = match args.get(2) {
                Some(Expr::Whole { value, .. }) if *value > 0 => (value - 1).to_string(),
                _ => format!(
                    "pl.when({k} > 0).then({k} - 1).when({k} < 0).then({k}).cast(pl.Int64)",
                    // A written piece is an expression, `missing` included:
                    // `None.cast(...)` would not run (round 14).
                    k = format!("{}.cast(pl.Float64).floor()", receiver(&args[2]))
                ),
            };
            // **A hole split by a column is a column of holes first** (round
            // 16): polars broadcast `pl.lit("West-Widget")` against
            // `pl.col("region")`, and not a hole of text, "Series a, length 1
            // doesn't match the DataFrame height of 7". `pl.repeat` holds it
            // one per row, in every seat.
            let mut hole = false;
            args[0].walk(&mut |x| hole |= matches!(x, Expr::Missing { .. }));
            let subject = if hole && super::reads_no_row(&args[0]) {
                format!("pl.repeat({}, pl.len())", arg(0))
            } else {
                arg(0)
            };
            format!("{subject}.str.split({}).list.get({piece}, null_on_oob=True)", arg(1))
        }
        // Written text is a value here, where polars reads it as a column's
        // name: `is_between("2026-01-04", "Gizmo")` looked for a column called
        // `2026-01-04` (round 13).
        "between" => format!("{}.is_between({}, {})", arg(0), literal(&args[1]), literal(&args[2])),
        "lower" => format!("{}.str.to_lowercase()", arg(0)),
        "upper" => format!("{}.str.to_uppercase()", arg(0)),
        other => unreachable!("`{other}` reached the polars backend without a spelling"),
    }
}
