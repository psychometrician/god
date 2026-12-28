//! A plan as PySpark, for reading rather than for running.
//!
//! Nothing executes this. It exists so that someone can ask what a sentence
//! would be in a language they already know, and get an answer they recognize
//! immediately:
//!
//! ```text
//! sales then keep where [region] is "West" then take 10
//!
//! (sales
//!     .filter(F.col("region") == "West")
//!     .limit(10))
//! ```
//!
//! **This is the backend a notebook reader is most likely to want**, because the
//! cluster they are on already has the frame in hand and a query string is one
//! more thing to hand somewhere. It is the same escape hatch every printing
//! backend is, pointed at the place a large table actually lives.
//!
//! `F` is `pyspark.sql.functions` and `Window` is `pyspark.sql.Window`, which is
//! what nearly every notebook already calls them. The imports are not written
//! out, for the same reason the dplyr rendering does not write `library(dplyr)`:
//! the reader is being shown a sentence, not a script.
//!
//! **Three shapes do not line up one-to-one.** A filtering join is a `how=` here
//! rather than a condition. The first rows of each group need a numbered window
//! and a filter, because Spark has no grouped head. And a window has to carry
//! both the step's grouping and the expression's own ordering into one `Window`,
//! where the grammar states them in two places.

use super::Backend;
use crate::check::Schema;
use crate::plan::*;

/// The column a grouped `take` counts with, and drops again, and the one a
/// `join_rows` after a `sort` reads each row's place from. **Made fresh against
/// the step's columns** (2026-12-06), so a table's own `__place` is never
/// overwritten by it.
const RANK: &str = "__place";

pub struct PySpark;

/// **How a value holding `join_rows` collapses a group in order** (2026-12-06):
/// each row's place in the sort is numbered first, and the group's values are
/// collected beside their places, sorted by them, and joined. Each `first` and
/// `last` beside it is worked out as a window and read back with `F.max`.
///
/// A window over the sort, which is how the whole value was written before,
/// handed every row the group's whole text: 83 seconds over 160,000 rows. A
/// numbered row and one sort of each group is the same answer in one pass, and
/// keeps `descending` and `missing first`, which the window that numbers the
/// rows says, where `F.listagg` takes no order at all.
struct InOrder {
    place: String,
    parked: Vec<(*const Expr, String)>,
}

/// What a window is worked out over: the grouping it partitions by, and the
/// ordering it falls back to when the expression does not carry its own.
#[derive(Default, Clone)]
struct Over<'a> {
    partition: &'a [Name],
    order: Option<&'a [SortKey]>,
    /// Where the `sort` those keys came from put its missing values, carried in
    /// beside them. **PySpark writes a window's order explicitly**, unlike the
    /// three targets whose windows read the frame's own row order, so this is
    /// one of the two places that could disagree with the sort standing above
    /// it — and did.
    missing_first: bool,
    /// Whether this expression stands in an `add`, where an aggregate spans
    /// its group and every row keeps the answer. Spark spells that
    /// `.over(Window.partitionBy(...))`, and with no `by` the window is the
    /// whole frame, `Window.partitionBy()` with nothing inside. Without the
    /// flag an aggregate in `withColumn` is an analysis error, and one with a
    /// `by` was silently ignoring the grouping.
    windowed: bool,
    /// Where groups collapse in the order a `sort` gave the rows.
    collapse: Option<&'a InOrder>,
}

impl Backend for PySpark {
    fn name(&self) -> &'static str {
        "pyspark"
    }

    fn render(&self, plan: &Plan, entering: &[Schema]) -> String {
        let mut calls: Vec<String> = Vec::new();
        let numbered_sorts = super::Numbered::new(plan, entering);

        for (i, step) in plan.steps.iter().enumerate() {
            super::writing(plan, entering, Some(i));
            // The order the rows are in. **A sort whose columns are gone
            // orders nothing**, as the query says it: a window carrying its
            // keys would ask Spark for a column the frame no longer has.
            //
            // Where the order is read more than once, the rows are numbered
            // once and the number is its last key, as in the query, so rows
            // that tie stand one way round for every window.
            //
            // **An id made where each row is, not a count of the rows**: Spark
            // numbers rows in order only over a window, which hands a whole
            // table to one machine. It is different for every row, which is
            // all that settling a tie asks of it.
            let made = numbered_sorts
                .made(i)
                .map(|place| format!("withColumn({}, F.monotonically_increasing_id())", text(place)));
            let in_force = numbered_sorts.order(plan, entering, i);
            let sorted = in_force.as_ref().map(|(keys, missing_first)| (keys.as_slice(), *missing_first));
            let settles = numbered_sorts.settles(i);
            // The columns of god's own that a later step reads, and those this
            // step is the last to read. One it takes away is held first.
            let kept = numbered_sorts.kept(i);
            let mut carried = numbered_sorts.carried(i);
            carried.extend(kept.iter().map(|(_, held)| *held));
            let dropped = numbered_sorts.dropped(i);
            let left_out = (!dropped.is_empty())
                .then(|| format!("drop({})", dropped.iter().map(|held| text(held)).collect::<Vec<_>>().join(", ")));
            calls.extend(kept.iter().map(|(column, held)| format!("withColumn({}, F.col({}))", text(held), col(column))));
            match step {
                Step::Keep { condition, .. } => {
                    match filtering_join(condition) {
                        Some((other, by, negated)) => {
                            let keys: Vec<Name> = by.iter().map(|k| k.this.clone()).collect();
                            calls.push(format!(
                                "join({}{}, on={}, how=\"{}\")",
                                frame_of(&other.text),
                                renames(by),
                                list(&keys),
                                if negated { "anti" } else { "semi" }
                            ));
                            calls.extend(in_their_places(plan, i, &keys, &entering[i].names(), &carried));
                        }
                        // A written truth is a column for Spark, where a bare
                        // `True` is refused (round 13).
                        None => calls.push(format!("filter({})", as_value_column(condition, Over::default()))),
                    }
                    calls.extend(made);
                    // A join moves the rows, so the order is said again, as the
                    // query does.
                    if super::asks_a_table(condition) {
                        calls.extend(numbered_sorts.standing(plan, entering, i).map(|(keys, absent)| sort_by(&keys, absent)));
                    }
                    calls.extend(left_out);
                }

                // `drop` takes a name as it stands and `select` reads it,
                // so only the second fences a dot: `drop("`a.b`")` quietly
                // dropped nothing.
                Step::Pick { names, all_but, .. } => {
                    let (verb, listed): (&str, Vec<String>) = if *all_but {
                        ("drop", names.iter().map(|n| text(&n.text)).collect())
                    } else {
                        ("select", names.iter().map(|n| n.text.as_str()).chain(carried.iter().copied()).map(col).collect())
                    };
                    calls.push(format!("{verb}({})", listed.join(", ")));
                }

                // One `withColumn` per value, which is what a Spark reader
                // writes and what a chain of them already looks like.
                Step::Add { values, by, .. } => {
                    let again = values.iter().any(|v| v.value.windows() || v.value.aggregates());
                    // **A key this step remakes is held as it was** (2026-12-22),
                    // for the sort said again below: `orderBy` after the step
                    // read the new values, and the rows came back in their order.
                    let (mut closing, absent) = numbered_sorts.standing(plan, entering, i).unwrap_or_default();
                    // One a later step reads too is held already.
                    let mut finished: Vec<String> = Vec::new();
                    if again {
                        let mut taken = entering[i].names();
                        taken.extend(values.iter().map(|v| v.name.text.clone()));
                        taken.extend(carried.iter().chain(&dropped).map(|held| held.to_string()));
                        for key in closing.iter_mut().filter(|k| values.iter().any(|v| v.name.text == k.column.text)) {
                            if let Some((_, held)) = kept.iter().find(|(column, _)| *column == key.column.text) {
                                key.column.text = held.to_string();
                                continue;
                            }
                            let held = super::fresh(&format!("__{}", key.column.text), &taken);
                            calls.push(format!("withColumn({}, F.col({}))", text(&held), col(&key.column.text)));
                            taken.push(held.clone());
                            finished.push(text(&held));
                            key.column.text = held;
                        }
                    }
                    let over = Over {
                        partition: by,
                        order: sorted.map(|(keys, _)| keys),
                        missing_first: sorted.is_some_and(|(_, m)| m),
                        windowed: true,
                        collapse: None,
                    };
                    // **Where a value remakes a column a later one reads, the
                    // values are handed over together** (2026-12-06):
                    // `withColumns` works each of them out from the frame as it
                    // arrives, which is the query's rule, where a chain of
                    // `withColumn` handed the later value the earlier one's
                    // answer, and a window grouped or ordered by the remade
                    // column read it too.
                    let mut also: Vec<String> = by.iter().map(|n| n.text.clone()).collect();
                    also.extend(sorted.iter().flat_map(|(keys, _)| keys.iter().map(|k| k.column.text.clone())));
                    if super::remade_then_read(values, &entering[i], &also).is_empty() {
                        for v in values {
                            calls.push(format!(
                                "withColumn({}, {})",
                                text(&v.name.text),
                                as_value_column(&v.value, over.clone())
                            ));
                        }
                    } else {
                        let pairs: Vec<String> = values
                            .iter()
                            .map(|v| format!("{}: {}", text(&v.name.text), as_value_column(&v.value, over.clone())))
                            .collect();
                        calls.push(format!("withColumns({{{}}})", pairs.join(", ")));
                    }
                    // An aggregate here is a window too, and reorders the rows
                    // the same way, so the sort is said again after either.
                    if again && !closing.is_empty() {
                        calls.push(sort_by(&closing, absent));
                    }
                    finished.extend(dropped.iter().map(|held| text(held)));
                    if !finished.is_empty() {
                        calls.push(format!("drop({})", finished.join(", ")));
                    }
                }

                Step::Summarize { values, by, .. } => {
                    // **A value that reads the rows in order is worked out as a
                    // window first, and the groups collapsed after**
                    // (2026-12-06), the shape the query has. `orderBy(...)
                    // .groupBy(...).agg(F.first(...))` reads each group in the
                    // order its partial answers come back from the shuffle,
                    // which on a cluster is not the sort's: at 200,000 rows on
                    // three executors, `first` after `sort [k]` was wrong in six
                    // groups of seven. A window carries the sort's keys inside
                    // it, so each row holds its group's answer, and `F.max`
                    // hands on what every row of the group holds alike.
                    //
                    // **A value holding `join_rows` collapses in order
                    // instead** (2026-12-06), as the query's does: a window
                    // handed every row its group's whole text. Each row's place
                    // is numbered once, and `first` and `last` beside it are
                    // parked one by one.
                    let mut parked: Vec<Option<String>> = vec![None; values.len()];
                    let mut in_order: Option<InOrder> = None;
                    if let Some((keys, missing_first)) = sorted {
                        let over = Over {
                            partition: by,
                            order: Some(keys),
                            missing_first,
                            windowed: true,
                            collapse: None,
                        };
                        let mut taken: Vec<String> = entering[i].names();
                        taken.extend(dropped.iter().map(|held| held.to_string()));
                        let joining: Vec<&Expr> =
                            values.iter().map(|v| &v.value).filter(|v| super::joins_rows(v)).collect();
                        // In its own order (2026-12-08), `join_rows` sorts its
                        // values and follows no sort a settled step left.
                        if !joining.is_empty() && !super::in_own_order() {
                            in_order = Some(numbered(&mut calls, &mut taken, &over, &joining));
                        }
                        for (k, v) in values.iter().enumerate() {
                            if !super::reads_order(&v.value) || super::joins_rows(&v.value) {
                                continue;
                            }
                            // Under the value's own name where the table has
                            // no such column, so nothing another value reads
                            // is written over.
                            let mut held = v.name.text.clone();
                            while taken.iter().any(|t| t.to_lowercase() == held.to_lowercase()) {
                                held = format!("__{held}");
                            }
                            taken.push(held.clone());
                            calls.push(format!(
                                "withColumn({}, {})",
                                text(&held),
                                as_value_column(&v.value, over.clone())
                            ));
                            parked[k] = Some(held);
                        }
                    }
                    let args: Vec<String> = values
                        .iter()
                        .zip(&parked)
                        .map(|(v, parked)| {
                            // **`~` binds looser than a method**, so `~(...)
                            // .alias("x")` names the column inside the `not`,
                            // and Spark called the answer `(NOT ...)`.
                            let value = match (parked, &in_order) {
                                (Some(held), _) => format!("F.max({})", col(held)),
                                (None, Some(in_order)) if super::joins_rows(&v.value) => {
                                    expr_over(&v.value, Over { collapse: Some(in_order), ..Over::default() })
                                }
                                _ => expr(&v.value),
                            };
                            let value = if value.starts_with('~') { format!("({value})") } else { value };
                            format!("{value}.alias({})", text(&v.name.text))
                        })
                        .collect();
                    if by.is_empty() {
                        calls.push(format!("agg({})", args.join(", ")));
                    } else {
                        let groups: Vec<String> = by.iter().map(|n| col(&n.text)).collect();
                        calls.push(format!(
                            "groupBy({}).agg({})",
                            groups.join(", "),
                            args.join(", ")
                        ));
                        // Grouping promises nothing about the order the groups
                        // come back in, so they are ordered by what defines them.
                        calls.push(ordered(by));
                    }
                }

                Step::Sort { keys, missing_first, .. } => {
                    let mut keys = keys.clone();
                    keys.extend(numbered_sorts.made(i).map(super::place_key));
                    calls.extend(made);
                    calls.push(sort_by(&keys, *missing_first))
                }

                Step::Take { count, by, last, ties, .. } if *ties => {
                    let rank = super::fresh(RANK, &entering[i].names());
                    // Spark already needs a numbered window for a grouped
                    // `take`, so this is that machinery with `rank` in place of
                    // `row_number` — which is the one-word difference between
                    // breaking ties arbitrarily and keeping them.
                    let (sorted, absent) = sorted.expect("ties are only reached after a sort");
                    // Level on the reader's own keys, which no two rows are once
                    // the number is among them.
                    let level = &sorted[..sorted.len() - usize::from(settles)];
                    let counted = if *last { flipped(level) } else { level.to_vec() };
                    // Counting from the far end moves the absent rows with
                    // everything else, which is what `flipped` does to the keys.
                    let counted_absent = if *last { !absent } else { absent };
                    calls.push(format!(
                        "withColumn({}, F.rank().over({}))",
                        text(&rank),
                        window(
                            &Over {
                                partition: by,
                                order: Some(&counted),
                                missing_first: counted_absent,
                                windowed: false,
                                collapse: None,
                            },
                            &[]
                        )
                    ));
                    calls.push(format!("filter(F.col({}) <= {count})", col(&rank)));
                    calls.push(format!("drop({})", text(&rank)));
                    calls.push(restored(sorted, absent, by, &entering[i], settles));
                    calls.extend(left_out);
                }

                Step::Take { count, by, last, .. } => {
                    if by.is_empty() {
                        if *last {
                            // **Spark's `tail` returns rows to the driver rather
                            // than a frame**, so it cannot stand in a chain. The
                            // sort is walked backwards, the first rows are taken
                            // from that end, and the caller's order is restored.
                            let (keys, absent) = sorted.expect("take_last is only reached after a sort");
                            calls.push(sort_by(&flipped(keys), !absent));
                            calls.push(format!("limit({count})"));
                            // Restored with the query's tiebreak, so rows tied
                            // at the far end come back the same way round.
                            calls.push(restored(keys, absent, by, &entering[i], settles));
                        } else {
                        calls.push(format!("limit({count})"));
                        }
                    } else {
                        // **Spark has no grouped head**, so the rows are numbered
                        // within each group and the numbering is filtered. The
                        // sort before it says what "first" means, and the order
                        // has to be restated after the filter because a filter
                        // promises nothing about it.
                        let (keys, absent) = sorted.unwrap_or((&[], false));
                        let rank = super::fresh(RANK, &entering[i].names());
                        // Numbering from the far end is the same window counting
                        // the other way, absent rows included.
                        let counted = if *last { flipped(keys) } else { keys.to_vec() };
                        let counted_absent = if *last { !absent } else { absent };
                        calls.push(format!(
                            "withColumn({}, F.row_number().over({}))",
                            text(&rank),
                            window(
                                &Over {
                                    partition: by,
                                    order: Some(&counted),
                                    missing_first: counted_absent,
                                    windowed: false,
                                    collapse: None,
                                },
                                &[],
                            )
                        ));
                        calls.push(format!("filter(F.col({}) <= {count})", col(&rank)));
                        calls.push(format!("drop({})", text(&rank)));
                        if !keys.is_empty() {
                            calls.push(restored(keys, absent, by, &entering[i], settles));
                        }
                    }
                    calls.extend(left_out);
                }

                Step::Join { other, by, unmatched, .. } => {
                    let how = match unmatched {
                        Unmatched::This => "left",
                        Unmatched::None => "inner",
                        Unmatched::Both => "outer",
                    };
                    // **A differing pair is renamed rather than joined on a
                    // condition**, and that is the whole reason this backend
                    // reads the way it does. `on=` as a *condition* is what
                    // PySpark reaches for, and it gives up the two things the
                    // list form provides for free: Spark stops coalescing the
                    // key on a full join, and both columns come back, one of
                    // them ambiguous to refer to afterwards. Renaming the other
                    // table's column first keeps the list form, so every join
                    // kind behaves as the same-named case already does.
                    calls.push(format!(
                        "join({}{}, on={}, how=\"{how}\")",
                        frame_of(&other.text),
                        renames(by),
                        list(&by.iter().map(|k| k.this.clone()).collect::<Vec<_>>())
                    ));
                    let after = entering.get(i + 1).map_or_else(super::exact::answer_names, Schema::names);
                    let keys: Vec<Name> = by.iter().map(|k| k.this.clone()).collect();
                    calls.extend(in_their_places(plan, i, &keys, &after, &carried));
                }

                // By name rather than by position, which is the one that means
                // what the sentence said. The checker has already refused a pair
                // of tables whose columns differ.
                Step::AddRows { other, .. } => {
                    calls.push(format!("unionByName({})", frame_of(&other.text)))
                }

                // The same mechanism the other two need. Spark's `full` join
                // coalesces the keys for itself when `on` is a list of names
                // rather than a condition, so this needs no `coalesce=`: the
                // list is the spelling that says the two sides mean one column.
                Step::AddCombinations { names, by, .. } => {
                    let held: Vec<String> = by.iter().map(|n| n.text.clone()).collect();
                    let mut grid = String::new();
                    for (k, n) in names.iter().enumerate() {
                        let mut wanted = held.clone();
                        wanted.push(n.text.clone());
                        let read: Vec<String> = wanted.iter().map(|c| col(c)).collect();
                        let distinct = format!("d.select({}).dropna().distinct()", read.join(", "));
                        if k == 0 {
                            grid = distinct;
                        } else if held.is_empty() {
                            grid = format!("{grid}.crossJoin({distinct})");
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
                        "transform(lambda d: d.join({grid}, on={}, how=\"full\"))",
                        strings(&keys)
                    ));
                    let keys: Vec<Name> = by.iter().chain(names).cloned().collect();
                    calls.extend(in_their_places(plan, i, &keys, &entering[i].names(), &carried));
                }

                Step::DropDuplicates { .. } => {
                    calls.push("dropDuplicates()".to_string());
                    // Missing last, as `ordered` says it, for Spark's default puts
                    // it first.
                    let all: Vec<String> = entering[i]
                        .columns
                        .iter()
                        .map(|(c, _)| format!("F.col({}).asc_nulls_last()", col(c)))
                        .collect();
                    calls.push(format!("orderBy({})", all.join(", ")));
                }

                Step::Rename { values, .. } => {
                    for v in values {
                        match &v.value {
                            Expr::Column(from) => calls.push(format!(
                                "withColumnRenamed({}, {})",
                                text(&from.text),
                                text(&v.name.text)
                            )),
                            other => calls.push(format!(
                                "withColumn({}, {})",
                                text(&v.name.text),
                                expr(other)
                            )),
                        }
                    }
                }

                Step::DropMissing { names, .. } => {
                    // **`dropna()` asks every column, god's own among them**, and
                    // a column kept for its order may be missing where the
                    // reader's are not.
                    if names.is_empty() && carried.is_empty() {
                        calls.push("dropna()".to_string());
                    } else {
                        let asked = if names.is_empty() { entering[i].names() } else { names.iter().map(|n| n.text.clone()).collect() };
                        let read: Vec<String> = asked.iter().map(|n| col(n)).collect();
                        calls.push(format!("dropna(subset=[{}])", read.join(", ")));
                    }
                    calls.extend(made);
                }

                Step::FillMissing { values, .. } => {
                    for v in values {
                        // A filler worked out from written values is one too,
                        // and Spark wants a column: `-1`, read `0 - 1`, was a
                        // Python integer (round 14).
                        calls.push(format!(
                            "withColumn({}, F.coalesce(F.col({}), {}))",
                            text(&v.name.text),
                            col(&v.name.text),
                            as_value_column(&v.value, Over::default())
                        ));
                    }
                }

                Step::Lengthen { resolved, .. } => {
                    let Some(shape) = resolved else { continue };
                    calls.extend(lengthen(shape));
                    // Missing last, as `ordered` says it, for Spark's default puts
                    // it first.
                    let keys: Vec<String> = lengthen_order(shape)
                        .iter()
                        .map(|c| format!("F.col({}).asc_nulls_last()", col(c)))
                        .collect();
                    calls.push(format!("orderBy({})", keys.join(", ")));
                }

                Step::Widen { name: pattern, value, by, missing, giving, .. } => {
                    let groups: Vec<String> = by.iter().map(|n| col(&n.text)).collect();
                    let mut taken: Vec<String> =
                        entering[i].columns.iter().map(|(c, _)| c.clone()).collect();
                    // **Spark pivots on one column, so a name made of more
                    // than one column's values is worked out into a column
                    // first**, its own text and all, as the query writes it.
                    // `F.concat_ws("_", ...)` stood here for a name in parts,
                    // whatever the pattern put between them, and a lone column
                    // in `"wk{week}"` was pivoted on as it stood, so `giving
                    // [wk1, wk2]` listed values `week` never held.
                    let built = super::widen_name(pattern, false).map(|named| {
                        let column = super::name_column(&taken);
                        calls.push(format!(
                            "withColumn({}, {})",
                            text(&column),
                            as_value_column(&named, Over::default())
                        ));
                        taken.push(column.clone());
                        column
                    });
                    let pieces: Vec<&str> = match &built {
                        Some(column) => vec![column.as_str()],
                        None => pattern.named_parts(),
                    };
                    let on = col(pieces[0]);
                    let made: Vec<String> = giving.iter().map(|n| text(&n.text)).collect();
                    // **A value that reads the rows in order is worked out per
                    // cell as a window, with the sort's keys inside it**
                    // (2026-12-06), for the reason `summarize` gives: a pivot's
                    // `F.first` read each cell in the order the shuffle handed
                    // it over. Every row of a cell then holds the cell's
                    // answer, and the pivot hands it on with `F.max`.
                    //
                    // **A value holding `join_rows` collapses each cell in order
                    // instead** (2026-12-06), as `summarize` does: each row's
                    // place in its cell is numbered, and the pivot joins each
                    // cell's values in that order.
                    let sorted = sorted
                        .filter(|_| super::reads_order(value) && !(super::joins_rows(value) && super::in_own_order()));
                    let cell: Vec<Name> = by
                        .iter()
                        .cloned()
                        .chain(pattern.named_parts().iter().map(|c| Name {
                            text: c.to_string(),
                            span: Span::new(0, 0),
                        }))
                        .collect();
                    let mut collapse: Option<InOrder> = None;
                    let in_order = sorted.and_then(|(keys, missing_first)| {
                        let over = Over { partition: &cell, order: Some(keys), missing_first, windowed: true, collapse: None };
                        if super::joins_rows(value) {
                            collapse = Some(numbered(&mut calls, &mut taken, &over, &[value]));
                            return None;
                        }
                        let held = super::cell_column(&taken);
                        calls.push(format!("withColumn({}, {})", text(&held), as_value_column(value, over)));
                        Some(format!("F.max({})", col(&held)))
                    });
                    // **A value worked out per cell is grouped just before the
                    // pivot, and is held here until then** (2026-12-06): where
                    // the columns are put in order below, the grouping goes
                    // inside the same `transform`, because its frame still
                    // holds the parts the names are ordered by, and the
                    // grouping's does not.
                    let mut per_cell: Option<String> = None;
                    // **`join_rows` and `row_count()` are spelled as in
                    // `summarize`**, and neither is wrapped: a pivot's `agg`
                    // takes an aggregate, and `F.first` around one is an
                    // aggregate inside an aggregate, which Spark refuses. Each
                    // had fallen to that wrapper, `join_rows` with its
                    // separator inside it.
                    let aggregate = match (aggregate_of(value), value) {
                        _ if in_order.is_some() => in_order.unwrap_or_default(),
                        _ if collapse.is_some() => expr_over(value, Over { collapse: collapse.as_ref(), ..Over::default() }),
                        // **A written value is in `F.lit` here too** (round
                        // 16): `F.sum(2)` was refused, "should be Column or
                        // str, got int", and `F.first("x")` read a column
                        // called `x`, where `summarize` wrote `F.lit` already.
                        (Some((word, inner)), _) if super::constant(&inner) => {
                            format!("F.{word}({})", as_value_column(&inner, Over::default()))
                        }
                        (Some((word, inner)), _) => format!("F.{word}({})", column_text(&inner)),
                        (None, Expr::Call { name: fname, args, .. })
                            if matches!(fname.as_str(), "join_rows" | "row_count" | "percentile") =>
                        {
                            call(fname, args, Over::default())
                        }
                        // **A value worked out round a group's answer is
                        // worked out per cell first, then pivoted.** `F.first`
                        // around it was an aggregate inside an aggregate, which
                        // Spark refuses, and handed to the pivot whole it was
                        // asked of no rows where a name had none, so `when(...,
                        // otherwise "low")` answered `"low"` where the cell is
                        // missing.
                        (None, _) if value.aggregates() => {
                            let mut taken: Vec<String> = by.iter().map(|n| n.text.clone()).collect();
                            taken.extend(pieces.iter().map(|p| p.to_string()));
                            let held = super::cell_column(&taken);
                            let keys: Vec<String> = taken.iter().map(|t| col(t)).collect();
                            let worked = expr(value);
                            let worked = if worked.starts_with('~') { format!("({worked})") } else { worked };
                            per_cell = Some(format!(
                                "groupBy({}).agg({worked}.alias({}))",
                                keys.join(", "),
                                text(&held)
                            ));
                            format!("F.first({})", col(&held))
                        }
                        // **A written value is the cell's value, in `F.lit`**
                        // (round 13): `F.first(1)` and `F.first(True)` were
                        // refused, and `F.first("x")` read a column called `x`.
                        (None, _) if super::constant(value) => format!("F.first({})", as_value_column(value, Over::default())),
                        (None, _) => format!("F.first({})", column_text(value)),
                    };
                    // **Without `giving`, the columns come in the order of the
                    // values they are named from** (2026-12-06), which is the
                    // query's rule: a number as a number, so `wk1, wk2, wk10`,
                    // and a name in parts by its first part, then the next.
                    // Left to find its own values, `pivot` sorts the names, and
                    // a name worked out as text sorts as text, `wk1, wk10,
                    // wk2`. So the names are listed for it, each once, in the
                    // order of its parts' smallest values, as the query lists
                    // them. That needs the rows the name was worked out of, so
                    // it is asked inside a `transform`, of the frame `d` that
                    // still holds them, before a computed cell groups them away.
                    let by_parts_order = built.is_some() && made.is_empty();
                    if by_parts_order {
                        let parts = pattern.named_parts();
                        let least: Vec<String> = parts
                            .iter()
                            .map(|p| format!("F.min({}).alias({})", col(p), text(p)))
                            .collect();
                        let sorted_by: Vec<String> = parts.iter().map(|p| col(p)).collect();
                        let cells = per_cell.map(|c| format!("{c}.")).unwrap_or_default();
                        calls.push(format!(
                            "transform(lambda d: d.{cells}groupBy({}).pivot({on}, [r[0] for r in d.groupBy({on}).agg({}).orderBy({}).collect()]).agg({aggregate}))",
                            groups.join(", "),
                            least.join(", "),
                            sorted_by.join(", ")
                        ));
                    } else {
                        let mut pivot = format!("pivot({on}");
                        if !made.is_empty() {
                            pivot.push_str(&format!(", [{}]", made.join(", ")));
                        }
                        pivot.push(')');
                        if let Some(cell) = per_cell {
                            calls.push(cell);
                        }
                        calls.push(format!(
                            "groupBy({}).{pivot}.agg({aggregate})",
                            groups.join(", ")
                        ));
                    }
                    // **A count of nothing is 0**, which is what the query's
                    // `count(DISTINCT ...)` answers for a combination the table
                    // never had, and Spark's pivot leaves that cell null.
                    let counts = aggregate.starts_with("F.countDistinct(")
                        || matches!(value, Expr::Call { name, .. } if name == "row_count");
                    // **Each name in the fill goes in backticks** (2026-12-06):
                    // `na.fill`'s `subset` reads a dot as a field inside a
                    // column, so a count named `wk2.5` was Spark's
                    // `UNRESOLVED_COLUMN`. The pivot's own list is values, and
                    // keeps them bare.
                    if counts && !made.is_empty() {
                        let fenced: Vec<String> =
                            giving.iter().map(|n| text(&format!("`{}`", n.text.replace('`', "``")))).collect();
                        calls.push(format!("na.fill(0, subset=[{}])", fenced.join(", ")));
                    } else if counts {
                        // Without `giving` the columns are the data's, so the
                        // frame is asked for them, and every one but the rows'
                        // own is a count.
                        calls.push(format!(
                            "transform(lambda d: d.na.fill(0, subset=[\"`\" + c.replace(\"`\", \"``\") + \"`\" for c in d.columns if c not in [{}]]))",
                            by.iter().map(|n| text(&n.text)).collect::<Vec<_>>().join(", ")
                        ));
                    }
                    // **`missing` fills the new columns and nothing else**
                    // (2026-12-06): `na.fill` with no `subset` filled a `by`
                    // column's hole too, wherever the filler was text and so
                    // was the column. `missing` always has `giving`, and each
                    // name is fenced, as the counts' are.
                    if let Some(filler) = missing {
                        let fenced: Vec<String> =
                            giving.iter().map(|n| text(&format!("`{}`", n.text.replace('`', "``")))).collect();
                        calls.push(format!("na.fill({}, subset=[{}])", expr(filler), fenced.join(", ")));
                    }
                    if !by.is_empty() {
                        calls.push(ordered(by));
                    }
                }
            }
        }

        super::writing(plan, entering, None);
        let head = frame_of(&plan.source);
        if calls.is_empty() {
            return head;
        }
        format!("({head}\n    .{})", calls.join("\n    ."))
    }
}

/// **Each row's place in the sort, numbered within its group, for values that
/// collapse in order**, and each `first` and `last` among them worked out as a
/// window over the same group and parked under a name of its own.
fn numbered(calls: &mut Vec<String>, taken: &mut Vec<String>, over: &Over, values: &[&Expr]) -> InOrder {
    let place = super::fresh(RANK, taken);
    taken.push(place.clone());
    calls.push(format!(
        "withColumn({}, F.row_number().over({}))",
        text(&place),
        window(&Over { windowed: false, ..over.clone() }, &[])
    ));
    let mut parked = Vec::new();
    for value in values {
        value.walk(&mut |e| {
            if let Expr::Call { name, .. } = e {
                if name == "first" || name == "last" {
                    let held = super::fresh(&format!("__{name}"), taken);
                    taken.push(held.clone());
                    calls.push(format!("withColumn({}, {})", text(&held), as_value_column(e, over.clone())));
                    parked.push((e as *const Expr, held));
                }
            }
        });
    }
    InOrder { place, parked }
}

/// The frame a table's name means, at the head of a pipeline or as the other
/// table in `join`, `add_rows` and `matching`.
///
/// **A name in parts is a table in a catalog, and Spark is the one target that
/// has one.** `main.sales.orders` is not a variable a notebook holds; it is
/// something the session looks up, so it is written the way the session is
/// asked. A plain name is a plain name, which is the frame already in hand.
/// The other table used to be written bare, so a dotted one printed as
/// `shop.products`, which is a `NameError` when the code runs.
fn frame_of(source: &str) -> String {
    if source.contains('.') {
        format!("spark.table({})", text(source))
    } else {
        source.to_string()
    }
}

/// `lengthen` as Spark's own `unpivot`, plus whatever taking the name apart needs.
fn lengthen(shape: &Lengthened) -> Vec<String> {
    let mut calls = Vec::new();

    let mut stacked: Vec<String> = Vec::new();
    for row in &shape.rows {
        for source in &row.sources {
            if !stacked.contains(source) {
                stacked.push(source.clone());
            }
        }
    }

    let simple = shape.name_columns.len() == 1 && shape.value_columns.len() == 1;
    let (holding, held, piece) = super::lengthen_names(shape);

    calls.push(format!(
        "unpivot(ids=[{}], values=[{}], variableColumnName={}, valueColumnName={})",
        shape.keep.iter().map(|c| col(c)).collect::<Vec<_>>().join(", "),
        stacked.iter().map(|c| col(c)).collect::<Vec<_>>().join(", "),
        text(&holding),
        text(&held)
    ));

    if simple {
        return calls;
    }

    let mut pieces: Vec<String> = shape.name_columns.clone();
    if shape.value_columns.len() > 1 {
        pieces.push(piece.clone());
    }
    let separator = separator_of(&stacked, &pieces);
    for (i, piece) in pieces.iter().enumerate() {
        // Spark counts the pieces from 1, which is the same way the grammar
        // does, so this index needs no adjustment.
        //
        // **The separator and the place are each in `F.lit`** (2026-12-06):
        // `F.split_part` takes three columns, so a bare `"_"` was read as a
        // column's name and a bare `1` was refused, "should be Column or str,
        // got int", and every `lengthen` with a name in parts stopped there.
        calls.push(format!(
            "withColumn({}, F.split_part(F.col({}), F.lit({}), F.lit({})))",
            text(piece),
            col(&holding),
            text(&separator),
            i + 1
        ));
    }
    calls.push(format!("drop({})", text(&holding)));

    if shape.value_columns.len() > 1 {
        let mut index = shape.keep.clone();
        index.extend(shape.name_columns.iter().cloned());
        let groups: Vec<String> = index.iter().map(|n| col(n)).collect();
        let made: Vec<String> = shape.value_columns.iter().map(|v| text(v)).collect();
        calls.push(format!(
            "groupBy({}).pivot({}, [{}]).agg(F.first({}))",
            groups.join(", "),
            col(&piece),
            made.join(", "),
            col(&held)
        ));
    }
    calls
}

/// The order a `lengthen` has to restate.
fn lengthen_order(shape: &Lengthened) -> Vec<String> {
    shape
        .keep
        .iter()
        .chain(shape.name_columns.iter())
        .chain(shape.value_columns.iter())
        .cloned()
        .collect()
}

/// The text between the pieces of a stacked column's name.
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

/// A `Window`, built from the grouping and whichever ordering applies.
fn window(over: &Over, key: &[SortKey]) -> String {
    let mut out = String::from("Window");
    if !over.partition.is_empty() {
        let groups: Vec<String> = over.partition.iter().map(|n| col(&n.text)).collect();
        out.push_str(&format!(".partitionBy({})", groups.join(", ")));
    }
    // The expression's own key wins where it has one: `rank` says what it ranks
    // by. Where it does not, the order is the one the rows already have, which
    // the checker has guaranteed by refusing the sentence without a `sort`.
    // **The expression's own key takes the pinned default, not the sort's
    // clause.** `rank` says what it ranks by, and that is a different column
    // from the one the sort named, so the sort's placement has nothing to say
    // about it. Where the window rides on the sort instead, it frames the way
    // the sort framed.
    let (ordering, missing_first) = if key.is_empty() {
        (over.order.unwrap_or_default(), over.missing_first)
    } else {
        (key, false)
    };
    if !ordering.is_empty() {
        let written: Vec<String> =
            ordering.iter().map(|k| sort_key(k, missing_first)).collect();
        out.push_str(&format!(".orderBy({})", written.join(", ")));
    }
    out
}

/// One key of a window's order, placement and all.
///
/// **Spark's default is the one that disagrees**, first ascending and last
/// descending, so a bare `F.col(x)` inside a `Window.orderBy` framed the window
/// one way while the `.orderBy` on the frame above it framed the rows another.
/// The four `asc_nulls_*`/`desc_nulls_*` methods say it, and `sort_by` writes
/// the same four for the frame's own sort.
fn sort_key(k: &SortKey, missing_first: bool) -> String {
    format!(
        "F.col({}).{}_nulls_{}()",
        col(&k.column.text),
        if k.descending { "desc" } else { "asc" },
        if missing_first { "first" } else { "last" }
    )
}

/// The order the query gives what it groups, by the columns that define it.
///
/// **Missing last, said out loud**, because Spark's ascending default puts it
/// first, and the query and every other printer put it last. A bare
/// `orderBy("region")` handed back the missing group first. Found 2026-10-01,
/// when the parity harness began comparing order on a fixture with holes.
fn ordered(names: &[Name]) -> String {
    let written: Vec<String> = names
        .iter()
        .map(|n| format!("F.col({}).asc_nulls_last()", col(&n.text)))
        .collect();
    format!("orderBy({})", written.join(", "))
}

/// **The order the query hands a grouped or tied `take` back in**: the
/// sort's keys, then the groups, then every other column, ascending with a
/// missing value last. The query has broken ties that way since finding 11 was
/// fixed, so two rows tied on the sort's keys come back the same way round
/// everywhere; restating the keys alone left them in this library's order, and
/// on a table with holes, where a missing key ties with a missing key, that
/// differed. Found 2026-10-01, when the parity harness began comparing order.
///
/// Rows the `sort` numbered go back by their number, the last of `keys`, as
/// every other step reads them.
fn restored(keys: &[SortKey], missing_first: bool, by: &[Name], entering: &Schema, numbered: bool) -> String {
    if numbered {
        return sort_by(keys, missing_first);
    }
    let mut written: Vec<String> = keys.iter().map(|k| sort_key(k, missing_first)).collect();
    let mut rest: Vec<String> = by.iter().map(|n| n.text.clone()).collect();
    for (c, _) in &entering.columns {
        if !rest.contains(c) {
            rest.push(c.clone());
        }
    }
    for c in rest {
        if !keys.iter().any(|k| k.column.text == c) {
            written.push(format!("F.col({}).asc_nulls_last()", col(&c)));
        }
    }
    format!("orderBy({})", written.join(", "))
}

/// The same keys, read from the other end.
///
/// `take_last` is `take` over a reversed order, so every target that has no word
/// for the far end spells it by flipping the sort. Written once here rather than
/// inline at each use.
fn flipped(keys: &[SortKey]) -> Vec<SortKey> {
    keys.iter()
        .map(|k| SortKey { descending: !k.descending, ..k.clone() })
        .collect()
}

fn sort_by(keys: &[SortKey], missing_first: bool) -> String {
    // **PySpark's own default is the one that disagrees**: ascending puts a
    // missing value first and descending puts it last, so the same column read
    // both ways moves the absent rows from one end to the other. Both ends are
    // therefore written out, and the four `asc_nulls_*`/`desc_nulls_*` methods
    // are what say it.
    let written: Vec<String> = keys
        .iter()
        .map(|k| {
            format!(
                "F.col({}).{}_nulls_{}()",
                col(&k.column.text),
                if k.descending { "desc" } else { "asc" },
                if missing_first { "first" } else { "last" }
            )
        })
        .collect();
    format!("orderBy({})", written.join(", "))
}

fn aggregate_of(value: &Expr) -> Option<(&'static str, Expr)> {
    let Expr::Call { name: fname, args, .. } = value else {
        return None;
    };
    if args.len() != 1 {
        return None;
    }
    let word = match fname.as_str() {
        "total" => "sum",
        "average" => "avg",
        "median" => "median",
        "smallest" => "min",
        "largest" => "max",
        "standard_deviation" => "stddev",
        "first" => "first",
        "last" => "last",
        "unique_count" => "countDistinct",
        _ => return None,
    };
    Some((word, args[0].clone()))
}

fn column_text(e: &Expr) -> String {
    match e {
        Expr::Column(n) => col(&n.text),
        other => expr(other),
    }
}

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

/// What the other table has to be renamed to before the join, so that every key
/// is one word on both sides.
///
/// Empty where the two tables already agree, which is every join written before
/// 2026-08-16 and most of them since.
/// The columns put back where they stand `after` a join on names, which puts its keys first, with
/// god's own behind them. A `keep` over another table has had it since 2026-10-28. A `join` and an
/// `add_combinations` got it on 2026-12-27, when a sentence first ended in one with its key further in.
fn in_their_places(plan: &Plan, at: usize, keys: &[Name], after: &[String], carried: &[&str]) -> Option<String> {
    super::keys_moved(plan, at, keys, after).then(|| {
        let order: Vec<String> = after.iter().map(String::as_str).chain(carried.iter().copied()).map(col).collect();
        format!("select({})", order.join(", "))
    })
}

fn renames(keys: &[JoinKey]) -> String {
    keys.iter()
        .filter(|k| !k.is_same())
        .map(|k| {
            format!(
                ".withColumnRenamed({}, {})",
                text(&k.other.text),
                text(&k.this.text)
            )
        })
        .collect::<Vec<_>>()
        .join("")
}

fn strings(names: &[String]) -> String {
    let quoted: Vec<String> = names.iter().map(|n| text(n)).collect();
    format!("[{}]", quoted.join(", "))
}

fn text(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

/// A column's name where Spark reads it rather than takes it as it stands:
/// `F.col`, a function handed a name, `select`, `groupBy`, `orderBy`, a
/// window's `partitionBy`, `pivot`, `unpivot`'s columns and `dropna`'s.
///
/// **Spark reads a dot there as a field inside a column** (2026-12-06), so a
/// column called `a.b` was `UNRESOLVED_COLUMN` wherever it was named, `F.max("a.b")`
/// as much as `F.col("a.b")`. Such a name is fenced in backticks, a backtick
/// in it doubled, and any other name is written exactly as before. Where Spark
/// takes a name as it stands, `withColumn`, `alias`, `drop`,
/// `withColumnRenamed` and a join's `on`, it stays bare: fenced there, `drop`
/// quietly dropped nothing and `on` could not find the column. Measured on
/// pyspark 4.3.0.
fn col(name: &str) -> String {
    if name.contains('.') || name.contains('`') {
        text(&format!("`{}`", name.replace('`', "``")))
    } else {
        text(name)
    }
}

/// A value in a position that wants a `Column` rather than a plain Python value.
///
/// **Most of Spark's functions take a `Column` and raise on anything else**, so
/// `F.coalesce(F.col("cost"), 0)` does not quietly do the wrong thing: it stops
/// and says the argument should have been a column. That is the friendlier half
/// of this class of mistake. The unfriendly half is the one polars has, where a
/// bare string is read as a column name and the answer is wrong rather than
/// absent, so both are written out rather than trusted to a rule of thumb about
/// which functions are forgiving.
///
/// The column methods are the forgiving ones: `between`, `isin`, `startswith`
/// and `when` all take plain values, and wrapping those would only add noise.
fn as_column(e: &Expr) -> String {
    match e {
        Expr::Column(_) => expr(e),
        Expr::Text { .. }
        | Expr::Whole { .. }
        | Expr::Decimal { .. }
        | Expr::Truth { .. }
        | Expr::Missing { .. } => format!("F.lit({})", expr(e)),
        other => expr(other),
    }
}

/// A value where Spark wants a column, with a written one put in `F.lit`:
/// `.withColumn("g", 1)` is refused, `should be Column, got int`.
fn as_value_column(e: &Expr, over: Over) -> String {
    if super::constant(e) {
        format!("F.lit({})", expr_over(e, over))
    } else {
        expr_over(e, over)
    }
}

/// A divisor, missing where it is 0. Spark stops at one that is.
fn divided_by(e: &Expr, over: Over) -> String {
    match super::divisor(e) {
        super::Divisor::Safe => expr_over(e, over),
        super::Divisor::Nought => "F.lit(None)".to_string(),
        super::Divisor::Read => format!("F.nullif({}, F.lit(0))", as_value_column(e, over)),
    }
}

/// A column a method is about to be called on, `~` held in parentheses: a
/// method binds tighter, so `(not [ok]) is missing` was printed
/// `~F.col("ok").isNull()`, which asks whether the truth is *there*.
fn whole(written: String) -> String {
    if written.starts_with('~') {
        format!("({written})")
    } else {
        written
    }
}

fn expr(e: &Expr) -> String {
    expr_over(e, Over::default())
}

fn expr_over(e: &Expr, over: Over) -> String {
    let go = |inner: &Expr| expr_over(inner, over.clone());
    match e {
        Expr::Column(n) => format!("F.col({})", col(&n.text)),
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

        Expr::Arithmetic { op: Arith::Divide, left, right, .. } => match super::divisor(right) {
            super::Divisor::Nought if super::constant(left) => "None".to_string(),
            _ => format!("({} / {})", go(left), divided_by(right, over.clone())),
        },
        Expr::Arithmetic { op, left, right, .. } => {
            format!("({} {} {})", go(left), op, go(right))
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
            format!("({} {symbol} {})", go(left), go(right))
        }
        // Spark overloads the bitwise operators, so the parentheses are not
        // style: `&` binds tighter than `==` in Python and the expression means
        // something else without them.
        Expr::Logic { op, left, right, .. } => {
            let symbol = match op {
                Logic::And => "&",
                Logic::Or => "|",
            };
            format!("({} {symbol} {})", go(left), go(right))
        }
        // **`not` of a written truth is Python's `not`** (round 16): `~True`
        // is `-2`, Python's bitwise not of a whole number, so `not yes` was
        // `F.lit(-2)`. Anything read from a row is a column, and `~` is
        // Spark's own `not` of one.
        Expr::Not { inner, .. } if super::constant(inner) => format!("(not {})", go(inner)),
        Expr::Not { inner, .. } => format!("~{}", go(inner)),
        Expr::In { left, set, negated, .. } => {
            let values: Vec<String> = set.iter().map(|v| go(v)).collect();
            let test = format!("{}.isin({})", as_value_column(left, over.clone()), values.join(", "));
            if *negated {
                format!("~{test}")
            } else {
                test
            }
        }
        Expr::IsMissing { inner, negated, .. } => {
            let held = whole(as_value_column(inner, over.clone()));
            if *negated {
                format!("{held}.isNotNull()")
            } else {
                format!("{held}.isNull()")
            }
        }
        // Unreachable in a checked plan: `matching` may only stand as a whole
        // `keep` condition, and the step above renders that case as the join
        // Spark actually has.
        Expr::Matching { other, .. } => format!("# matching({})", other.text),
        // **A quantified condition never reaches a backend**, because the
        // checker expands it into ordinary conditions before anything renders
        // (§13.11's move, for a question). It is written out in the grammar's
        // own words rather than panicking, so that the drawing of a sentence
        // that did *not* check still has something to show.
        Expr::Quantified { every, .. } => {
            format!("# {} of the matched columns", if *every { "every" } else { "any" })
        }

        // Spark's `rank` is competition ranking already: ties share a place and
        // the next one skips. `dense_rank` is the other one, and is not what a
        // person means by rank.
        Expr::Window { kind, key, .. } => {
            let word = match kind {
                Window::Rank => "F.rank()",
                Window::RowNumber => "F.row_number()",
            };
            let own: Vec<SortKey> = key.iter().cloned().collect();
            let windowed = format!("{word}.over({})", window(&over, &own));
            // A row with no value has no place, as in the query: `F.when`
            // with no `otherwise` is null for the holes.
            match (kind, key) {
                (Window::Rank, Some(k)) => format!(
                    "F.when(F.col({}).isNotNull(), {windowed})",
                    col(&k.column.text)
                ),
                _ => windowed,
            }
        }
        Expr::TextTest { op, left, value, .. } => {
            let held = as_value_column(left, over.clone());
            match op {
                TextOp::Starts => format!("{held}.startswith({})", go(value)),
                TextOp::Ends => format!("{held}.endswith({})", go(value)),
                TextOp::Contains => format!("{held}.contains({})", go(value)),
            }
        }
        Expr::ColumnValue { .. } => "value".to_string(),
        Expr::ColumnKind { .. } => "kind".to_string(),
        Expr::When { arms, otherwise, .. } => {
            let mut out = String::new();
            // **A question written out is a column too** (round 16):
            // `F.when((1 > 2), …)` handed Spark Python's own truth, "should be
            // Column, got bool".
            for (test, value) in arms {
                out.push_str(&format!(
                    "{}when({}, {})",
                    if out.is_empty() { "F." } else { "." },
                    as_value_column(test, over.clone()),
                    go(value)
                ));
            }
            match otherwise {
                Some(fallback) => format!("{out}.otherwise({})", go(fallback)),
                None => out,
            }
        }
        Expr::ColumnName { .. } => "name".to_string(),
        // A `first` or `last` worked out already, read back from its window.
        Expr::Call { name: fname, args, .. } => match over.collapse.and_then(|c| c.parked.iter().find(|(at, _)| std::ptr::eq(*at, e))) {
            Some((_, held)) => format!("F.max({})", col(held)),
            None => call(fname, args, over),
        },

        // The conditional's own chain, one `when` per pair, and the
        // `otherwise` is always written because the sentence always has one.
        Expr::Lookup { subject, pairs, otherwise, .. } => {
            let subj = go(subject);
            let mut out = String::new();
            for (from, to) in pairs {
                out.push_str(&format!(
                    "{}when(({subj} == {}), {})",
                    if out.is_empty() { "F." } else { "." },
                    go(from),
                    go(to)
                ));
            }
            format!("{out}.otherwise({})", go(otherwise))
        }

        // **The guard is written with `F.when` and no `otherwise`**, which is
        // how PySpark says "and missing everywhere else" — the full-window
        // rule. `F.median` refuses a frame on a live Spark session while
        // `F.percentile` takes the same frame and answers the same middle, so
        // the median goes through the second, exactly as the SQL dialect does.
        // `F.greatest` and `F.least` pass over a hole, and take two or more.
        Expr::AcrossRow { agg, parts, span, .. } => match (agg.as_str(), parts.as_slice()) {
            ("largest" | "smallest", [_, _, ..]) => {
                let parts: Vec<String> = parts.iter().map(|p| as_value_column(p, over.clone())).collect();
                let word = if agg == "largest" { "greatest" } else { "least" };
                format!("F.{word}({})", parts.join(", "))
            }
            _ => expr_over(&super::across_the_row(agg, parts, *span), over),
        },
        Expr::Rolling { agg, args, count, .. } => {
            let value = expr_over(&args[0], over.clone());
            let n = match count.as_ref() {
                Expr::Whole { value, .. } => *value,
                _ => unreachable!("the checker admits only a written whole number"),
            };
            let spec = format!(
                "{}.rowsBetween(-{}, Window.currentRow)",
                window(&over, &[]),
                n - 1
            );
            let asked = match agg.as_str() {
                "total" => format!("F.sum({value})"),
                "average" => format!("F.avg({value})"),
                "median" => format!("F.percentile({value}, 0.5)"),
                "percentile" => format!("F.percentile({value}, {})", super::out_of_one(args.get(1))),
                "smallest" => format!("F.min({value})"),
                "largest" => format!("F.max({value})"),
                "standard_deviation" => format!("F.stddev({value})"),
                other => unreachable!("`{other}` reached the PySpark backend inside `rolling`"),
            };
            format!("F.when(F.count({value}).over({spec}) == {n}, {asked}.over({spec}))")
        }
    }
}

/// How PySpark spells each of the grammar's functions.
fn call(fname: &str, args: &[Expr], over: Over) -> String {
    // **A group's rows joined in the sort's order**: collected beside the place
    // each row was numbered with, sorted by it, and joined. `collect_list`
    // keeps a row whose value is missing, as a pair with a hole in it, and
    // `array_join` skips the hole, which is this word's rule.
    if let (Some(in_order), "join_rows", false) = (over.collapse, fname, over.windowed) {
        let plain = Over { collapse: None, ..over.clone() };
        let value = args.first().map(|a| as_value_column(a, plain.clone())).unwrap_or_default();
        let separator = args.get(1).map(|a| expr_over(a, plain)).unwrap_or_default();
        return format!(
            "F.when(F.count({value}) > 0, F.array_join(F.sort_array(F.collect_list(F.struct({}, {value}.alias(\"value\")))).getField(\"value\"), {separator}))",
            col(&in_order.place)
        );
    }
    // An aggregate standing in an `add` is a window: the plain spelling below
    // is rendered first, then given the window its position demands. No
    // `orderBy` goes in it, because an ordered window would turn `sum` into a
    // running total, which is a different word in this grammar.
    if over.windowed && crate::vocabulary::is_aggregate(fname) {
        let mut spec = if over.partition.is_empty() {
            "Window.partitionBy()".to_string()
        } else {
            let groups: Vec<String> = over.partition.iter().map(|n| col(&n.text)).collect();
            format!("Window.partitionBy({})", groups.join(", "))
        };
        // **Except the three that read the rows in order**: `first`, `last`
        // and `join_rows` are asked over the sort above them, across the whole
        // group, as the query does. Without the frame an ordered window would
        // make `last` the current row.
        if matches!(fname, "first" | "last" | "join_rows") {
            if let Some(keys) = over.order.filter(|k| !k.is_empty()) {
                let written: Vec<String> =
                    keys.iter().map(|k| sort_key(k, over.missing_first)).collect();
                spec.push_str(&format!(
                    ".orderBy({}).rowsBetween(Window.unboundedPreceding, Window.unboundedFollowing)",
                    written.join(", ")
                ));
            }
        }
        // `join_rows` is two aggregates inside a function, and each takes the
        // window itself: `F.array_join(...).over(...)` is refused, because
        // `array_join` is not one.
        if fname == "join_rows" {
            let plain = Over { windowed: false, ..over.clone() };
            let arg = |i: usize| args.get(i).map(|a| expr_over(a, plain.clone())).unwrap_or_default();
            // With no sort, the values in their own order: the array is
            // sorted before it is joined.
            let collected = if super::in_own_order() {
                format!("F.array_sort(F.collect_list({}).over({spec}))", arg(0))
            } else {
                format!("F.collect_list({}).over({spec})", arg(0))
            };
            return format!(
                "F.when(F.count({0}).over({spec}) > 0, F.array_join({collected}, {1}))",
                arg(0),
                arg(1)
            );
        }
        // Spark refuses a distinct count over a window, and the set it can
        // collect over one has the same size, which is what the query asks.
        if fname == "unique_count" {
            let plain = Over { windowed: false, ..over.clone() };
            // A written value in `F.lit`, as every other aggregate's: the
            // set of `2` was refused (round 16).
            let arg = args.first().map(|a| as_value_column(a, plain)).unwrap_or_default();
            return format!("F.size(F.collect_set({arg}).over({spec}))");
        }
        let plain = call(fname, args, Over { windowed: false, ..over.clone() });
        return format!("{plain}.over({spec})");
    }
    // The first argument is the column a function reads or the thing a method
    // is called on, and a written value is neither until it is `F.lit`:
    // `F.upper("x")` reads a column called `x`.
    let arg = |i: usize| {
        args.get(i)
            .map(|a| if i == 0 { whole(as_value_column(a, over.clone())) } else { expr_over(a, over.clone()) })
            .unwrap_or_default()
    };
    match fname {
        // Spark has no `string_agg`: the group is collected into an array and
        // the array is joined. `collect_list` already drops the absent values,
        // which is this word's rule. An empty array joins to an empty text,
        // and the query answers missing when there is nothing to join, so the
        // join is asked for only where `count` finds a value.
        "join_rows" if super::in_own_order() => format!(
            "F.when(F.count({0}) > 0, F.array_join(F.array_sort(F.collect_list({0})), {1}))",
            arg(0),
            arg(1)
        ),
        "join_rows" => format!(
            "F.when(F.count({0}) > 0, F.array_join(F.collect_list({0}), {1}))",
            arg(0),
            arg(1)
        ),
        // Spark skips the absent value in an aggregate, which is what the
        // grammar's `total` means, so none of these needs an argument saying so.
        "total" => format!("F.sum({})", arg(0)),
        "average" => format!("F.avg({})", arg(0)),
        "median" => format!("F.median({})", arg(0)),
        "percentile" => format!("F.percentile({}, {})", arg(0), super::out_of_one(args.get(1))),
        "smallest" => format!("F.min({})", arg(0)),
        "largest" => format!("F.max({})", arg(0)),
        // `F.stddev` is an alias for `stddev_samp` in Spark's own words, which
        // is the sample deviation the grammar's word names.
        "standard_deviation" => format!("F.stddev({})", arg(0)),
        "first" => format!("F.first({})", arg(0)),
        "last" => format!("F.last({})", arg(0)),
        "unique_count" => format!("F.countDistinct({})", arg(0)),
        // **`F.lit(1)` and not `"*"`, and Spark settled it, not taste.** A
        // `groupBy().agg` takes `F.count("*")`, and a pivot's `agg` refuses the
        // `*` (`INVALID_USAGE_OF_STAR_OR_REGEX`), so a `widen` cell of
        // `row_count()`, written the way `summarize` writes it, could not run.
        // A count of a value every row has is the same count in every seat.
        "row_count" => "F.count(F.lit(1))".to_string(),
        // Each argument keeps the place it is written in, so a group's answer
        // in one keeps the window an `add` gives it: `F.coalesce(F.max(...),
        // F.lit(0))` beside every row is an aggregate with no `groupBy`.
        "first_present" => format!(
            "F.coalesce({})",
            args.iter().map(|a| as_value_column(a, over.clone())).collect::<Vec<_>>().join(", ")
        ),
        // `F.concat` returns null when any argument is, which is the rule.
        // `concat_ws` is the one that skips them, and it is not wanted here.
        "join_text" => format!(
            "F.concat({})",
            args.iter().map(|a| as_value_column(a, over.clone())).collect::<Vec<_>>().join(", ")
        ),
        "year" => format!("F.year({})", arg(0)),
        "month" => format!("F.month({})", arg(0)),
        "day" => format!("F.dayofmonth({})", arg(0)),
        "hour" => format!("F.hour({})", arg(0)),
        // **Spark's `dayofweek` starts on Sunday and the grammar starts on
        // Monday**, which is the difference that answers 4 where the grammar
        // says 5. `weekday` is the one that counts from Monday, at 0, so it is
        // shifted by one rather than swapped for the other function.
        "weekday" => format!("(F.weekday({}) + 1)", arg(0)),
        // **The frame is written out.** A running sum with an ordering and no
        // frame ties rows sharing a sort key together and gives them all the
        // same total, which looks right on any fixture with distinct keys.
        //
        // A row whose value is missing has no running total, as in the query.
        "running_total" => format!(
            "F.when({0}.isNotNull(), F.sum({0}).over({1}.rowsBetween(Window.unboundedPreceding, Window.currentRow)))",
            arg(0),
            window(&over, &[])
        ),
        // **The floored remainder, as the SQL is written, and not `pmod`.**
        // Spark's `%` truncates, so -7 % 2 is -1 there. `pmod` mends only a
        // negative remainder, so with a negative divisor it kept the
        // dividend's sign: `pmod(100, -7)` printed 2 where the grammar, R,
        // pandas and polars answer -5 (2026-12-04, the first corpus sentence
        // to divide by a negative number). The wrap takes the divisor's sign
        // either way. The first argument is always a column here, a number
        // being `F.lit`, so the operators are Spark's.
        "remainder" => {
            format!("(((({a}) % ({b})) + ({b})) % ({b}))", a = arg(0), b = divided_by(&args[1], over.clone()))
        }
        // The everyday arithmetic shelf (2026-11-14). `round_to` is the
        // shared arithmetic, since `F.round` rounds the decimal Spark prints.
        "round_to" => super::round_to(&arg(0), &args[1], "F.signum", "F.floor", "F.abs"),
        "absolute" => format!("F.abs({})", arg(0)),
        "square_root" => format!("F.when({x} >= 0, F.sqrt({x}))", x = arg(0)),
        "power" => {
            let under = super::divides(&args[1]);
            if args[1].written_number().is_some_and(|n| n.fract() == 0.0) {
                let of = if under { format!("F.nullif({}, F.lit(0))", arg(0)) } else { arg(0) };
                format!("F.pow({of}, {})", expr_over(&args[1], over.clone()))
            } else {
                let test = if under { ">" } else { ">=" };
                format!("F.when({x} {test} 0, F.pow({x}, {n}))", x = arg(0), n = expr_over(&args[1], over.clone()))
            }
        }
        "log" => {
            let x = arg(0);
            let of = match args.get(1).and_then(Expr::written_number) {
                None => format!("F.log({x})"),
                Some(b) if b == 10.0 => format!("F.log10({x})"),
                Some(b) if b == 2.0 => format!("F.log2({x})"),
                // **The base is written as a double** (round 18): Py4J hands
                // a whole `3` to Spark as an `Integer`, and Spark has only
                // `log(Double, Column)`, so `F.log(3, …)` would not run.
                Some(b) => format!("F.log({b:?}, {x})"),
            };
            format!("F.when({x} > 0, {of})")
        }
        "days_between" => format!("F.datediff({}, {})", as_value_column(&args[1], over.clone()), arg(0)),
        "days_after" => {
            let days = if args[1].written_whole().is_some() {
                expr_over(&args[1], over.clone())
            } else {
                format!("F.floor({}).cast(\"int\")", as_value_column(&args[1], over.clone()))
            };
            format!("F.date_add({}, {days})", arg(0))
        }
        "first_characters" => format!("F.substring({}, 1, {})", arg(0), expr_over(&args[1], over.clone())),
        "last_characters" => match args[1].written_whole() {
            Some(0) => format!("F.substring({}, 1, 0)", arg(0)),
            Some(n) => format!("F.substring({}, -{n}, {n})", arg(0)),
            None => unreachable!("the checker admits only a written whole number"),
        },
        "characters_from" => {
            let start = args[1].written_whole().unwrap_or(1);
            let count = args.get(2).and_then(Expr::written_whole).unwrap_or(i32::MAX as i64);
            format!("F.substring({}, {start}, {count})", arg(0))
        }
        "digits_of" => format!(
            "F.nullif(F.regexp_extract(F.regexp_replace({}, \",\", \"\"), \"[0-9]+([.][0-9]+)?\", 0), F.lit(\"\")).cast(\"double\")",
            arg(0)
        ),
        // **The frame is written out for the same reason `running_total`'s is,
        // and it matters more here.** `F.last` over an ordering with no frame
        // takes Spark's default `RANGE ... CURRENT ROW`, which groups every row
        // sharing a sort key — so on a tie a hole would be filled from a row
        // beside it rather than from the last one above it. Naming the frame is
        // what makes this fill downward and only downward.
        "latest" => format!(
            "F.last({}, ignorenulls=True).over({}.rowsBetween(Window.unboundedPreceding, Window.currentRow))",
            arg(0),
            window(&over, &[])
        ),
        "previous" => {
            format!("F.lag({}{}).over({})", arg(0), super::step(args), window(&over, &[]))
        }
        "following" => {
            format!("F.lead({}{}).over({})", arg(0), super::step(args), window(&over, &[]))
        }
        "to_number" => format!("{}.cast(\"double\")", arg(0)),
        "round_below" => format!("F.floor({})", arg(0)),
        "round_above" => format!("F.ceil({})", arg(0)),
        // **A whole number is written whole, however it is stored**, which is
        // the query's rule, written the way the query writes it.
        "to_text" if args.first().is_some_and(super::holds_number) => format!(
            "F.when(({0} == F.floor({0})) & (F.abs({0}) < 1e15), {0}.cast(\"bigint\").cast(\"string\")).otherwise({0}.cast(\"string\"))",
            arg(0)
        ),
        "to_text" => format!("{}.cast(\"string\")", arg(0)),
        // Spark reads a date written year first, so one the other way round is
        // put year first. A time with AM or PM has a format of its own.
        "to_date" | "to_datetime" if args.first().is_some_and(super::holds_text) && (fname == "to_datetime" || args.len() > 1) => {
            let order = match super::date_order(args) {
                None => None,
                Some(super::DateOrder::MonthFirst) => Some("$3-$1-$2"),
                Some(super::DateOrder::DayFirst) => Some("$3-$2-$1"),
            };
            let rest = if fname == "to_date" { ".*$" } else { "" };
            let x = match order {
                None => arg(0),
                Some(order) => format!("F.regexp_replace({}, r\"^\\s*(\\d+)\\D(\\d+)\\D(\\d{{4}}){rest}\", \"{order}\")", arg(0)),
            };
            if fname == "to_date" {
                format!("{x}.cast(\"date\")")
            } else {
                format!("F.coalesce(F.try_to_timestamp({x}, F.lit(\"y-M-d h:m[:s] a\")), {x}.cast(\"timestamp_ntz\"))")
            }
        }
        "to_datetime" => format!("{}.cast(\"timestamp\")", arg(0)),
        "to_date" => format!("{}.cast(\"date\")", arg(0)),
        // `F.trim` takes off spaces alone.
        "trim" => format!("F.btrim({}, F.lit(\" \\t\\r\\n\"))", arg(0)),
        "characters" => format!("F.length({})", arg(0)),
        // `replace` rather than `regexp_replace`, because the grammar's word
        // looks for text a person typed rather than a pattern.
        "replace_text" => format!(
            "F.replace({}, {}, {})",
            arg(0),
            args.get(1).map(as_column).unwrap_or_default(),
            args.get(2).map(as_column).unwrap_or_default()
        ),
        // Spark counts the pieces from 1, the same way the grammar does.
        //
        // **Past the last piece the answer is missing, as the query's is**
        // (ruled 2026-11-10, round 13), where `split_part` answers empty text;
        // the pieces are counted as the query counts them. A piece read from
        // a column is a whole number however it is stored.
        "split_text" => {
            let x = arg(0);
            let sep = args.get(1).map(as_column).unwrap_or_default();
            // A written piece is a column for Spark, `missing` included:
            // `F.floor(None)` would not run (round 14).
            let piece = match args.get(2) {
                Some(e @ Expr::Whole { .. }) => as_column(e),
                Some(e) => format!("F.floor({}).cast(\"int\")", as_value_column(e, Over::default())),
                None => String::new(),
            };
            format!(
                "F.when(({piece} != 0) & (F.abs({piece}) <= (F.length({x}) - F.length(F.replace({x}, {sep}, F.lit(\"\")))) / F.nullif(F.length({sep}), F.lit(0)) + 1), F.split_part({x}, {sep}, {piece}))"
            )
        }
        "between" => format!("{}.between({}, {})", arg(0), arg(1), arg(2)),
        "lower" => format!("F.lower({})", arg(0)),
        "upper" => format!("F.upper({})", arg(0)),
        other => unreachable!("`{other}` reached the PySpark backend without a spelling"),
    }
}
