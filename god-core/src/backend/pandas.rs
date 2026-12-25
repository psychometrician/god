//! A plan as pandas, for reading rather than for running.
//!
//! Nothing executes this. It exists so that someone can ask what a sentence
//! would be in a language they already know, and get an answer they recognize
//! immediately:
//!
//! ```text
//! sales then keep where [region] is "West" then take 10
//!
//! (sales
//!     .loc[lambda d: (d["region"] == "West")]
//!     .head(10))
//! ```
//!
//! **This is the longest of the printing backends and that is the honest
//! answer**, not a failure to find a shorter one. pandas has no single way to
//! chain, so the idiom that does chain is `.loc[lambda d: ...]`, `.assign` and
//! `.pipe`, and every column reference inside one of those has to name the frame
//! again. Where the grammar says `[revenue]` once, pandas says `d["revenue"]`
//! every time. Seeing that side by side is the reason someone asked.
//!
//! `np` is numpy, which pandas already requires, and it is reached for in one
//! place: a conditional with more than two arms is `np.select`, which is what
//! pandas users write because pandas has nothing of its own that reads better.
//!
//! **Two shapes genuinely do not chain and are written with `.pipe`.** Stacking
//! rows is `pd.concat`, a function over two frames rather than a method on one,
//! and asking whether a row has a partner needs the other frame in hand.

use super::Backend;
use crate::check::Schema;
use crate::plan::*;

pub struct Pandas;

/// The grouping a value is worked out within, when a step carries one.
#[derive(Default, Clone, Copy)]
struct Over<'a> {
    partition: &'a [Name],
    /// How a group's answer is held where the value is written.
    answers: Answers,
}

/// **How a group's answer is held**, which decides what can be asked of it.
///
/// pandas answers an aggregate as one Python value, and a Python value has
/// none of a column's methods: `d["cost"].max().fillna(0)` and
/// `d["revenue"].sum(min_count=1).map(...)` could not run, and a missing text
/// came back a number. So a value that asks anything of a group's answer but
/// arithmetic holds every aggregate in it as a column: one row long where the
/// seat answers one value, as `summarize` and a `widen` cell do, and as long
/// as the table where it answers every row, as `add` does. A value that is
/// aggregates and arithmetic alone is written as it always was.
#[derive(Default, Clone, Copy, PartialEq)]
enum Answers {
    #[default]
    AsValues,
    OneRow,
    EveryRow,
}

/// Each row's place in the table, as numpy's array.
const ROW_NUMBERS: &str = "np.arange(1, len(d) + 1)";

/// The seat of a `summarize` value or a `widen` cell asking a group's answer.
const ONE_ROW: Over<'static> = Over { partition: &[], answers: Answers::OneRow };

/// Whether a value is aggregates, written values and arithmetic alone, and
/// in an `add` the row's own columns, which pandas reads as they are.
///
/// **A division by a group's answer asks more of it than arithmetic**
/// (2026-12-21): whether it is 0, which one Python value has no method for.
fn arithmetic_of_answers(e: &Expr, columns: bool) -> bool {
    match e {
        Expr::Call { name, .. } => crate::vocabulary::is_aggregate(name),
        Expr::Arithmetic { op: Arith::Divide, right, .. }
            if matches!(super::divisor(right), super::Divisor::Read) && right.aggregates() =>
        {
            false
        }
        Expr::Arithmetic { left, right, .. } => {
            arithmetic_of_answers(left, columns) && arithmetic_of_answers(right, columns)
        }
        Expr::Column(_) => columns,
        _ => super::constant(e),
    }
}

/// The column a pick reads, where its answer must keep the column's kind:
/// `last([ordered_on])` hands back text, and a missing one made a column of
/// its own came back a number. A number needs nothing, which is why a pick
/// of one is written as it was.
fn picked<'a>(fname: &str, args: &'a [Expr]) -> Option<&'a str> {
    match args.first() {
        Some(e @ Expr::Column(n))
            if matches!(fname, "first" | "last" | "smallest" | "largest" | "join_rows")
                && !super::holds_number(e) =>
        {
            Some(&n.text)
        }
        _ => None,
    }
}

/// A group's answer held as a column, `rows` long, keeping a pick's kind.
fn held(value: &str, picks: Option<&str>, rows: Answers) -> String {
    let kind = picks.map(|c| format!(", dtype=d[{}].dtype", text(c))).unwrap_or_default();
    held_as(value, &kind, rows)
}

fn held_as(value: &str, kind: &str, rows: Answers) -> String {
    match rows {
        Answers::OneRow => format!("pd.Series([{value}]{kind})"),
        _ => format!("pd.Series({value}, index=d.index{kind})"),
    }
}

impl Backend for Pandas {
    fn name(&self) -> &'static str {
        "pandas"
    }

    /// A grouped aggregate of an expression, `add ... total([a] * [b]) by`.
    ///
    /// pandas reaches a group's answer through one named column, so an
    /// aggregate built from arithmetic under a `by` has no one-line spelling
    /// here. Saying so beats rendering `transform` on something that is not a
    /// column, and the repair is one step: make the expression a column of its
    /// own, then aggregate that column by the group.
    fn refuses(&self, plan: &Plan) -> Option<crate::diagnostic::Diagnostic> {
        for step in &plan.steps {
            if let Step::Add { values, by, span, .. } = step {
                if by.is_empty() {
                    continue;
                }
                for v in values {
                    let mut bad = false;
                    v.value.walk(&mut |e| {
                        if let Expr::Call { name, args, .. } = e {
                            if crate::vocabulary::is_aggregate(name)
                                && name != "row_count"
                                && !matches!(args.first(), Some(Expr::Column(_)))
                            {
                                bad = true;
                            }
                        }
                    });
                    if bad {
                        return Some(crate::diagnostic::Diagnostic::illegal(
                            "pandas reaches a group's answer through one named column, \
                             so it cannot spell a grouped aggregate of an expression. \
                             Make the expression a column in its own `add`, then \
                             aggregate that column `by` the group",
                            *span,
                        ));
                    }
                }
            }
        }
        None
    }

    fn render(&self, plan: &Plan, entering: &[Schema]) -> String {
        let mut calls: Vec<String> = Vec::new();
        let numbered = super::Numbered::new(plan, entering);

        for (i, step) in plan.steps.iter().enumerate() {
            super::writing(plan, entering, Some(i));
            match step {
                Step::Keep { condition, .. } => match filtering_join(condition) {
                    Some((other, by, negated)) => {
                        // A filtering join has no verb here, so it is spelled as
                        // what it does: keep the rows whose key is, or is not,
                        // one of the keys over there. The two sides are named
                        // separately, which costs nothing here — `isin` was
                        // always reading one column against another and never
                        // needed them to share a word.
                        let mine = by.first().map(|k| k.this.text.clone()).unwrap_or_default();
                        let theirs =
                            by.first().map(|k| k.other.text.clone()).unwrap_or_default();
                        // `dropna()` on their side, because `isin` finds a
                        // missing value among missing values, and a missing key
                        // matches nothing. A row here whose key is missing is
                        // then matched by nothing, so the anti form keeps it,
                        // which is what `NOT EXISTS` does.
                        calls.push(format!(
                            "loc[lambda d: {}d[{}].isin({}[{}].dropna())]",
                            if negated { "~" } else { "" },
                            text(&mine),
                            other.text,
                            text(&theirs)
                        ));
                    }
                    // **A written truth is made a column of the rows'**:
                    // `.loc[lambda d: True]` is read as a label, and pandas
                    // raised `KeyError` (round 13).
                    None if super::constant(condition) || super::reads_no_row(condition) => calls.push(format!(
                        "loc[lambda d: pd.Series({}, index=d.index)]",
                        test(condition, Over::default())
                    )),
                    None => calls.push(format!(
                        "loc[lambda d: {}]",
                        test(condition, Over::default())
                    )),
                },

                Step::Pick { names, all_but, .. } => {
                    let listed = list(names);
                    if *all_but {
                        calls.push(format!("drop(columns={listed})"));
                    } else {
                        calls.push(format!("loc[:, {listed}]"));
                    }
                }

                Step::Add { values, by, .. } => {
                    let args: Vec<(&str, String)> = values
                        .iter()
                        .map(|v| {
                            let value = &v.value;
                            let written = match value {
                                Expr::Window { kind: Window::RowNumber, .. } if by.is_empty() => {
                                    format!("lambda d: {ROW_NUMBERS}")
                                }
                                // A whole table's pick keeps its column's kind
                                // when it is handed to every row.
                                Expr::Call { name: fname, args, .. }
                                    if by.is_empty() && picked(fname, args).is_some() =>
                                {
                                    format!(
                                        "lambda d: {}",
                                        held(&inner(value, Over::default()), picked(fname, args), Answers::EveryRow)
                                    )
                                }
                                _ if by.is_empty()
                                    && value.aggregates()
                                    && !arithmetic_of_answers(value, true) =>
                                {
                                    expr_over(value, Over { partition: by, answers: Answers::EveryRow })
                                }
                                _ => expr_over(value, Over { partition: by, ..Over::default() }),
                            };
                            (v.name.text.as_str(), written)
                        })
                        .collect();
                    // **Where a value remakes a column a later one reads, every
                    // value is worked out from the frame as it arrives**
                    // (2026-12-06). `assign` works its values out in turn, so
                    // `add [region] as lower([region]), [f] as total([t]) by
                    // [region]` grouped the total by the lowered names. Each
                    // value is then worked out from `d` before any is assigned,
                    // which is the query's rule; anywhere else the plain form
                    // reads the same.
                    let by_names: Vec<String> = by.iter().map(|n| n.text.clone()).collect();
                    if super::remade_then_read(values, &entering[i], &by_names).is_empty() {
                        let written: Vec<String> = args.iter().map(|(name, value)| assignment(name, value)).collect();
                        calls.push(format!("assign({})", written.join(", ")));
                    } else {
                        let written: Vec<String> = args
                            .iter()
                            .map(|(name, value)| assignment(name, value.strip_prefix("lambda d: ").unwrap_or(value)))
                            .collect();
                        calls.push(format!("pipe(lambda d: d.assign({}))", written.join(", ")));
                    }
                }

                Step::Summarize { values, by, .. } => {
                    let named: Vec<String> = values
                        .iter()
                        .map(|v| {
                            let (column, how) = aggregation(&v.value, by);
                            assignment(
                                &v.name.text,
                                &format!("({}, {})", text(&column), how),
                            )
                        })
                        .collect();
                    if by.is_empty() {
                        // **No grouping is the awkward one here, not the easy
                        // one.** Named aggregation needs a column to hang each
                        // answer on, and `row_count` names none, so a summarize
                        // with no `by` is built as the one row it is. It also
                        // takes any expression, which named aggregation cannot.
                        calls.push(format!("pipe(lambda d: pd.DataFrame({{{}}}))", pairs(values)));
                    } else if !values.iter().all(|v| named_aggregation(&v.value)) {
                        // **Named aggregation hands each function one column**,
                        // so a value it cannot be handed that way is worked out
                        // over each group's rows, the way the one row above is.
                        // `total([revenue] - [cost])` and `total([revenue]) /
                        // row_count()` had each been aggregated over the group
                        // column instead, and answered `EastEastEast` and `East`
                        // without a word.
                        let keys: Vec<String> = by.iter().map(|n| n.text.clone()).collect();
                        let read: Vec<&Expr> = values.iter().map(|v| &v.value).collect();
                        let (handed, include) = handed(&keys, &read);
                        calls.push(format!(
                            "groupby({}, dropna=False){handed}.apply(lambda d: pd.Series({{{}}}){include})",
                            list(by),
                            scalars(values)
                        ));
                        calls.push("reset_index()".to_string());
                        // **Each answer keeps the query's kind** (round 14): a
                        // column where no group had a value came back
                        // Python's objects, read as text.
                        if let Some(kinds) = kinds_of(values) {
                            calls.push(kinds);
                        }
                        calls.push(sorted(by));
                    } else {
                        calls.push(format!(
                            "groupby({}, as_index=False, dropna=False).agg({})",
                            list(by),
                            named.join(", ")
                        ));
                        // Grouping already sorts by the group columns here, and
                        // saying so keeps the answer the same as every other
                        // target's rather than resting on a default.
                        calls.push(sorted(by));
                    }
                }

                // **Rows that tie on one key stay as they came** (2026-12-22),
                // which is what pandas does with several keys, and dplyr and
                // polars with any number. Its default for one is a quicksort,
                // which moves tied rows from about 17 of them.
                Step::Sort { keys, missing_first, .. } => {
                    let sorted = sort_by(keys, *missing_first);
                    calls.push(match sorted.strip_suffix(')') {
                        Some(open) if keys.len() == 1 => format!("{open}, kind=\"stable\")"),
                        _ => sorted,
                    })
                }

                Step::Take { count, by, last, ties, .. } if *ties => {
                    // **No `with_ties` anywhere in pandas**, so this renders the
                    // mechanism the way SQL does: rank, keep, drop. `method`
                    // matters — "min" is the ranking that gives tied rows the
                    // same place and skips the next, which is what makes
                    // `rank <= n` keep everything level with the cut.
                    let sorted = last_sort(plan, i)
                        .expect("ties are only reached after a sort");
                    // Several keys are not one column to rank, so the rows are
                    // counted where they stand: [`super::level_on`].
                    if sorted.len() > 1 {
                        let end = if *last { "ascending=False" } else { "" };
                        let counted = |of: &[Name]| format!("d.groupby({}, dropna=False).cumcount({end})", list(of));
                        let within = if by.is_empty() {
                            format!("np.arange(len(d)){}", if *last { "[::-1]" } else { "" })
                        } else {
                            counted(by)
                        };
                        calls.push(format!("loc[lambda d: {within} - {} < {count}]", counted(&super::level_on(by, sorted))));
                        if !numbered.settles(i) {
                            calls.push(restored(sorted, last_missing_first(plan, i), by, &entering[i]));
                        }
                        continue;
                    }
                    let first = &sorted[0];
                    let ascend = if first.descending != *last { "False" } else { "True" };
                    let grouped = if by.is_empty() {
                        format!("d[{}]", text(&first.column.text))
                    } else {
                        format!(
                            "d.{}[{}]",
                            grouped(by),
                            text(&first.column.text)
                        )
                    };
                    // **A missing key is ranked where the sort put it**, last
                    // unless it said otherwise, and at the other end when the
                    // take reads from the far end. pandas' default leaves it
                    // unranked, which no cut keeps.
                    let at = if last_missing_first(plan, i) != *last { "top" } else { "bottom" };
                    calls.push(format!(
                        "loc[lambda d: {grouped}.rank(method=\"min\", ascending={ascend}, na_option=\"{at}\") <= {count}]"
                    ));
                    if !numbered.settles(i) {
                        calls.push(restored(sorted, last_missing_first(plan, i), by, &entering[i]));
                    }
                }

                Step::Take { count, by, last, .. } => {
                    let end = if *last { "tail" } else { "head" };
                    // **pandas takes rows without moving them**, so where a
                    // step before or after reads the order too, they stay in
                    // the one it read (2026-12-22). Sorting them again by
                    // every column gave rows tied on the sort's keys a second
                    // order.
                    let again = last_sort(plan, i).filter(|_| !numbered.settles(i));
                    if by.is_empty() {
                        calls.push(format!("{end}({count})"));
                        // The far end is restated with the query's tiebreak,
                        // so rows tied at it come back the same way round.
                        if *last {
                            if let Some(keys) = again {
                                calls.push(restored(keys, last_missing_first(plan, i), by, &entering[i]));
                            }
                        }
                    } else {
                        calls.push(format!(
                            "groupby({}, as_index=False, dropna=False).{end}({count})",
                            list(by)
                        ));
                        if let Some(keys) = again {
                            calls.push(restored(keys, last_missing_first(plan, i), by, &entering[i]));
                        }
                    }
                }

                Step::Join { other, by, unmatched, .. } => {
                    let how = match unmatched {
                        Unmatched::This => "left",
                        Unmatched::None => "inner",
                        Unmatched::Both => "outer",
                    };
                    // **`merge` joins a missing key to a missing key**, and a
                    // missing value equals nothing on every engine the sentence
                    // runs on. So the other table comes in without the rows
                    // whose key is missing, and a full join hands those back
                    // afterwards, unmatched, the way the query does.
                    let theirs: Vec<Name> = by.iter().map(|k| k.other.clone()).collect();
                    let partner = format!("{}.dropna(subset={})", other.text, list(&theirs));
                    // **`on=` and `left_on=`/`right_on=` cannot be mixed**, so
                    // one differing key puts every key into the long form. That
                    // is pandas' rule rather than a choice made here.
                    let merged = if by.iter().all(JoinKey::is_same) {
                        let keys: Vec<Name> = by.iter().map(|k| k.this.clone()).collect();
                        format!("merge({partner}, on={}, how=\"{how}\")", list(&keys))
                    } else {
                        let mine: Vec<Name> = by.iter().map(|k| k.this.clone()).collect();
                        format!(
                            "merge({partner}, left_on={}, right_on={}, how=\"{how}\")",
                            list(&mine),
                            list(&theirs)
                        )
                    };
                    if *unmatched == Unmatched::Both {
                        let set_aside = if theirs.len() == 1 {
                            format!("{0}[{0}[{1}].isna()]", other.text, text(&theirs[0].text))
                        } else {
                            format!("{0}[{0}[{1}].isna().any(axis=1)]", other.text, list(&theirs))
                        };
                        calls.push(format!(
                            "pipe(lambda d: pd.concat([d.{merged}, {set_aside}], ignore_index=True))"
                        ));
                    } else {
                        calls.push(merged);
                    }
                    if !by.iter().all(JoinKey::is_same) {
                        // **pandas keeps both key columns here and coalesces
                        // neither**, which is the difference from `on=` and the
                        // place this rendering would go quietly wrong. An outer
                        // join's other-side-only rows carry the key under the
                        // other table's name alone, so it is filled across
                        // before the column is dropped — the same answer the SQL
                        // backend gets from `COALESCE`.
                        if *unmatched == Unmatched::Both {
                            let filled: Vec<String> = by
                                .iter()
                                .filter(|k| !k.is_same())
                                .map(|k| {
                                    format!(
                                        "{}=lambda d: d[{}].fillna(d[{}])",
                                        k.this.text,
                                        text(&k.this.text),
                                        text(&k.other.text)
                                    )
                                })
                                .collect();
                            calls.push(format!("assign({})", filled.join(", ")));
                        }
                        let dropped: Vec<Name> = by
                            .iter()
                            .filter(|k| !k.is_same())
                            .map(|k| k.other.clone())
                            .collect();
                        calls.push(format!("drop(columns={})", list(&dropped)));
                    }
                }

                // **`pd.concat` is a function over two frames rather than a
                // method on one**, so this is the one verb that has to step out
                // of the chain and back into it. `.pipe` is how pandas does that.
                Step::AddRows { other, .. } => calls.push(format!(
                    "pipe(lambda d: pd.concat([d, {}], ignore_index=True))",
                    other.text
                )),

                // **pandas has no word for this, so the rendering is the
                // mechanism**: build the grid of combinations, then merge it
                // back with `how="outer"` so the rows that were not there
                // arrive with everything else missing.
                //
                // `MultiIndex.from_product` is the shorter spelling and is
                // wrong here in a way that only shows up on real data: it needs
                // the key columns to be unique, and reindexing onto it drops or
                // raises when they are not. A grid built by merging holds
                // whatever the table holds.
                Step::AddCombinations { names, by, .. } => {
                    let held: Vec<String> = by.iter().map(|n| n.text.clone()).collect();
                    let mut grid = String::new();
                    for (k, n) in names.iter().enumerate() {
                        let mut wanted = held.clone();
                        wanted.push(n.text.clone());
                        let distinct = format!(
                            "d[{}].dropna().drop_duplicates()",
                            strings(&wanted)
                        );
                        if k == 0 {
                            grid = distinct;
                        } else if held.is_empty() {
                            grid = format!("{grid}.merge({distinct}, how=\"cross\")");
                        } else {
                            grid = format!(
                                "{grid}.merge({distinct}, on={}, how=\"inner\")",
                                strings(&held)
                            );
                        }
                    }
                    let keys: Vec<String> =
                        held.iter().cloned().chain(names.iter().map(|n| n.text.clone())).collect();
                    calls.push(format!(
                        "pipe(lambda d: d.merge({grid}, on={}, how=\"outer\"))",
                        strings(&keys)
                    ));
                }

                Step::DropDuplicates { .. } => {
                    calls.push("drop_duplicates()".to_string());
                    let all: Vec<String> =
                        entering[i].columns.iter().map(|(c, _)| c.clone()).collect();
                    calls.push(format!("sort_values({})", strings(&all)));
                }

                Step::Rename { values, .. } => {
                    let renamed: Vec<String> = values
                        .iter()
                        .map(|v| match &v.value {
                            Expr::Column(from) => {
                                format!("{}: {}", text(&from.text), text(&v.name.text))
                            }
                            other => format!("{}: {}", expr(other), text(&v.name.text)),
                        })
                        .collect();
                    calls.push(format!("rename(columns={{{}}})", renamed.join(", ")));
                }

                Step::DropMissing { names, .. } => {
                    if names.is_empty() {
                        calls.push("dropna()".to_string());
                    } else {
                        calls.push(format!("dropna(subset={})", list(names)));
                    }
                }

                // **A filler read from the rows goes through `where`** (round
                // 17). pandas 3.1 warns that `fillna` will refuse a filler of
                // another kind of array: `d["cost"].fillna(np.floor(d["revenue"])
                // .astype("Int64"))`, a float column filled from a whole one,
                // said a future pandas will raise. `where` keeps what is there
                // and takes the rest from the filler, the same answer, with no
                // word; a written value keeps `fillna`, which takes one gladly.
                Step::FillMissing { values, .. } => {
                    let filled: Vec<String> = values
                        .iter()
                        .map(|v| {
                            let column = text(&v.name.text);
                            let room = room_for(&v.value);
                            let body = if super::reads_no_row(&v.value) {
                                format!("lambda d: d[{column}]{room}.fillna({})", value(&v.value))
                            } else {
                                format!("lambda d: d[{column}]{room}.where(d[{column}].notna(), {})", value(&v.value))
                            };
                            assignment(&v.name.text, &body)
                        })
                        .collect();
                    calls.push(format!("assign({})", filled.join(", ")));
                }

                Step::Lengthen { resolved, .. } => {
                    let Some(shape) = resolved else { continue };
                    calls.extend(lengthen(shape));
                    calls.push(format!("sort_values({})", strings(&lengthen_order(shape))));
                }

                Step::Widen { name: pattern, value, by, missing, giving, .. } => {
                    // **A name made of more than one column's values is worked
                    // out into a column first**, its own text and all, as the
                    // query writes it, and unstacked from there (2026-12-06).
                    // Unstacked on `week` itself, `"wk{week}"` named its
                    // columns by the numbers `1` and `2`, or `1.0` and `2.0`
                    // where a hole made the week a float, so `giving [wk1,
                    // wk2]` asked for columns nothing had made; and a name in
                    // parts unstacked into two levels of columns, which
                    // `rename_axis` refused, so it did not run at all.
                    let built = super::widen_name(pattern, true).map(|named| {
                        let taken: Vec<String> = entering[i].columns.iter().map(|(c, _)| c.clone()).collect();
                        let column = super::name_column(&taken);
                        calls.push(format!("assign({})", assignment(&column, &expr_over(&named, Over::default()))));
                        column
                    });
                    // **Without `giving`, the columns come in the order of the
                    // values they are named from** (2026-12-06), which is the
                    // query's rule: a number as a number, so `wk1, wk2, wk10`,
                    // and a name in parts by its first part, then the next.
                    // `unstack` sorts the names it is handed, and a name worked
                    // out as text sorts as text, `wk1, wk10, wk2`. So the name
                    // becomes a category whose order is the names' order once
                    // the rows are sorted by their parts, and `unstack` keeps
                    // a category's order. `observed=True` is pandas 3's default
                    // and is written out for pandas 2, which answers the same
                    // table without it but warns, on every run, that its own
                    // default is deprecated (measured on 2.3.3).
                    let by_parts_order = built.is_some() && giving.is_empty();
                    if let Some(column) = built.as_ref().filter(|_| by_parts_order) {
                        let parts: Vec<String> = pattern.named_parts().iter().map(|p| p.to_string()).collect();
                        let held = text(column);
                        calls.push(format!(
                            "assign({})",
                            assignment(
                                column,
                                &format!("lambda d: pd.Categorical(d[{held}], categories=d.sort_values({})[{held}].unique())", strings(&parts))
                            )
                        ));
                    }
                    let observed = if by_parts_order { ", observed=True" } else { "" };
                    let pieces: Vec<&str> = match &built {
                        Some(column) => vec![column.as_str()],
                        None => pattern.named_parts(),
                    };
                    let columns = text(pieces[0]);
                    // **A cell is reduced by the function `summarize` reduces a
                    // group with**, so a word means one thing in both seats.
                    // This arm had a list of its own, which spelled `first` as
                    // pandas' `"first"`, which skips a hole where the word
                    // reads the row, and had no `join_rows` or `row_count` at
                    // all. `row_count` names no column, so it counts the first
                    // name column's, which every row in a cell has.
                    let counted = Name {
                        text: pieces[0].to_string(),
                        span: crate::plan::Span::new(0, 0),
                    };
                    let mut keys: Vec<String> = by.iter().map(|n| n.text.clone()).collect();
                    keys.extend(pieces.iter().map(|p| p.to_string()));
                    // **A computed cell is worked out over each cell's rows**,
                    // the way `summarize` works out such a value over a group:
                    // `[...]` takes a column's name, and `value total([revenue]
                    // - [cost])` had been written there whole.
                    let computed = super::computed_cell(value);
                    let (held, how) = match value {
                        _ if computed => (String::new(), String::new()),
                        // A total keeps the method spelling below, which says
                        // what the lambda does in fewer words.
                        Expr::Call { name: fname, args, .. } if fname == "total" => {
                            (column_text(&args[0]), "sum".to_string())
                        }
                        Expr::Call { name: fname, .. } if crate::vocabulary::is_aggregate(fname) => {
                            let (column, how) = aggregation(value, std::slice::from_ref(&counted));
                            (text(&column), how)
                        }
                        _ => (column_text(value), text("first")),
                    };
                    // **Grouped and unstacked rather than `pivot_table`, because
                    // a missing key is a group.** `pivot_table` drops a row whose
                    // `by` is missing, and its `dropna=False` does worse with two
                    // keys: it builds every combination of them, rows the table
                    // never had. A `groupby` that keeps the missing key, then the
                    // names turned into columns, is the same table the query
                    // makes.
                    if computed {
                        // A cell that is not an aggregate is one row's value,
                        // which the query refuses to choose between.
                        //
                        // **A value that reads no row is the cell's value as
                        // it stands** (round 13): taken out of the rows with
                        // `.iloc[0]` it was `True.iloc[0]` and `1.iloc[0]`,
                        // which no Python runs, and a function of written
                        // values gives text, which has no `.iloc` either.
                        let cell = if super::constant(value) {
                            inner(value, Over::default())
                        } else if super::reads_no_row(value) {
                            format!("pd.Series({}).iloc[0]", inner(value, ONE_ROW))
                        } else if value.aggregates() {
                            one_answer(value)
                        } else {
                            format!("{}.iloc[0]", inner(value, Over::default()))
                        };
                        // **And the cells keep the query's kind** (round 13):
                        // where every cell had no value, `apply` handed back
                        // Python's objects, which read as text.
                        let kind = if super::holds_number(value) {
                            ".astype(\"Float64\")"
                        } else if super::holds_truth(value) {
                            ".astype(\"boolean\")"
                        } else if super::holds_text(value) {
                            ".astype(\"string\")"
                        } else {
                            ""
                        };
                        let (handed, include) = handed(&keys, &[value]);
                        calls.push(format!(
                            "groupby({}, dropna=False{observed}){handed}.apply(lambda d: {cell}{include}){kind}",
                            strings(&keys)
                        ));
                    } else {
                        // A total of no values is missing, as in `summarize`.
                        let reduce = if how == "sum" {
                            "sum(min_count=1)".to_string()
                        } else {
                            format!("agg({how})")
                        };
                        calls.push(format!(
                            "groupby({}, dropna=False{observed})[{held}].{reduce}",
                            strings(&keys)
                        ));
                    }
                    // A count of nothing is 0, which is what the query answers
                    // for a combination the table never had.
                    let counts = matches!(value, Expr::Call { name: fname, .. } if fname == "unique_count" || fname == "row_count");
                    if counts {
                        calls.push(format!("unstack({columns}, fill_value=0)"));
                    } else {
                        calls.push(format!("unstack({columns})"));
                    }
                    if let Some(filler) = missing {
                        calls.push(format!("fillna({})", value_of(filler)));
                    }
                    // The grouping is in the index and the column axis has a
                    // name, and neither is a column a later step could name.
                    // Both are put back.
                    calls.push("reset_index()".to_string());
                    calls.push("rename_axis(columns=None)".to_string());
                    // **And then the column order `giving` sets.** The query writes the
                    // grouping columns and then the listed ones in that order;
                    // this one met them sorted, or in the order the data held
                    // them, so the printed answer agreed with the query only
                    // when the data happened to fall in `giving`'s order.
                    if !giving.is_empty() {
                        let order: Vec<Name> = by.iter().chain(giving.iter()).cloned().collect();
                        calls.push(format!("loc[:, {}]", list(&order)));
                    }
                }
            }
        }

        super::writing(plan, entering, None);
        if calls.is_empty() {
            return plan.source.clone();
        }
        format!("({}\n    .{})", plan.source, calls.join("\n    ."))
    }
}

/// `lengthen` as `melt`, plus whatever taking the name apart needs.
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
        "melt(id_vars={}, value_vars={}, var_name={}, value_name={})",
        strings(&shape.keep),
        strings(&stacked),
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
        calls.push(format!(
            "assign({})",
            assignment(
                piece,
                &format!(
                    "lambda d: d[{}].str.split({}).str[{i}]",
                    text(&holding),
                    text(&separator)
                )
            )
        ));
    }
    calls.push(format!("drop(columns=[{}])", text(&holding)));

    if shape.value_columns.len() > 1 {
        let mut index = shape.keep.clone();
        index.extend(shape.name_columns.iter().cloned());
        // `groupby` and `unstack` for the reason `widen` gives: `pivot_table`
        // drops a row whose kept column is missing.
        index.push(piece.clone());
        calls.push(format!(
            "groupby({}, dropna=False)[{}].first()",
            strings(&index),
            text(&held)
        ));
        calls.push(format!("unstack({})", text(&piece)));
        calls.push("reset_index()".to_string());
        calls.push("rename_axis(columns=None)".to_string());
    }
    calls
}

fn lengthen_order(shape: &Lengthened) -> Vec<String> {
    shape
        .keep
        .iter()
        .chain(shape.name_columns.iter())
        .chain(shape.value_columns.iter())
        .cloned()
        .collect()
}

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

/// The column and the function behind a `summarize` value, as named aggregation
/// wants them.
///
/// **pandas asks for the two halves separately**, where the grammar writes one
/// expression, so they come apart here. `row_count` names no column at all, so
/// it is counted over one of the grouping columns, which is always present and
/// never missing.
fn aggregation(value: &Expr, by: &[Name]) -> (String, String) {
    let fallback = by.first().map(|n| n.text.clone()).unwrap_or_default();
    let Expr::Call { name: fname, args, .. } = value else {
        return (fallback, text("first"));
    };
    let column = match args.first() {
        Some(Expr::Column(n)) => n.text.clone(),
        _ => fallback,
    };
    // **The one aggregate here that is a callable rather than a method name.**
    // pandas has no `str.join` among the named aggregations, so this is the
    // lambda a pandas user would write, and `dropna` is what makes it skip the
    // absent values the way the grammar's word says.
    //
    // **And it answers missing when there is nothing to join**, as the query
    // does: `str.join` of nothing is an empty text, which is a value.
    if fname == "join_rows" {
        let separator = args.get(1).map(value_of).unwrap_or_else(|| text(""));
        // With no sort, the values in their own order.
        let values = if super::in_own_order() { "sorted(s.dropna())" } else { "s.dropna()" };
        return (
            column,
            format!("lambda s: {separator}.join({values}) if s.notna().any() else None"),
        );
    }
    // **Three named aggregations are callables, and each says what a word
    // says that pandas' own name does not.** `"sum"` totals nothing to 0, and
    // a total of no values is missing, so `min_count=1` asks for one.
    // `"first"` and `"last"` skip a missing value, and the grammar's words
    // read the row, whatever it holds, the way every other target does.
    // A percentile is a callable because it is told how far up to look.
    let call = match fname.as_str() {
        "total" => Some("lambda s: s.sum(min_count=1)".to_string()),
        "first" => Some("lambda s: s.iloc[0]".to_string()),
        "last" => Some("lambda s: s.iloc[-1]".to_string()),
        "percentile" => Some(format!("lambda s: s.quantile({})", super::out_of_one(args.get(1)))),
        _ => None,
    };
    if let Some(call) = call {
        return (column, call);
    }
    let how = match fname.as_str() {
        "total" => "sum",
        "average" => "mean",
        "median" => "median",
        "smallest" => "min",
        "largest" => "max",
        "standard_deviation" => "std",
        "first" => "first",
        "last" => "last",
        "unique_count" => "nunique",
        "row_count" => "size",
        _ => "first",
    };
    (column, text(how))
}

/// A `summarize` with no grouping, as the single row it produces.
///
/// Each answer is a scalar, so it is put in a list of one, which is how a
/// one-row frame is built.
fn pairs(values: &[Named]) -> String {
    let written: Vec<String> = values
        .iter()
        .map(|v| {
            let value = &v.value;
            let column = match value {
                Expr::Call { name: fname, args, .. } if picked(fname, args).is_some() => {
                    held(&inner(value, Over::default()), picked(fname, args), Answers::OneRow)
                }
                _ if arithmetic_of_answers(value, false) => format!("[{}]", inner(value, Over::default())),
                _ if selects(value) => format!("pd.Series({})", inner(value, ONE_ROW)),
                _ => inner(value, ONE_ROW),
            };
            format!("{}: {column}", text(&v.name.text))
        })
        .collect();
    written.join(", ")
}

/// One group's answer as the one value it is, where it asks a group's
/// answer more than arithmetic: worked out as a one-row column, then taken
/// out of it.
fn one_answer(value: &Expr) -> String {
    if arithmetic_of_answers(value, false) {
        inner(value, Over::default())
    } else if selects(value) {
        format!("pd.Series({}).iloc[0]", inner(value, ONE_ROW))
    } else {
        format!("({}).iloc[0]", inner(value, ONE_ROW))
    }
}

/// `np.select`'s array made a column. The rows are the frame's, `d`, the
/// group's own in an `apply`; where a group's answers are held one row long,
/// the array is one row long too, and takes no index.
fn selected(select: String, over: Over) -> String {
    if over.answers == Answers::OneRow {
        format!("pd.Series({select})")
    } else {
        format!("pd.Series({select}, index=d.index)")
    }
}

/// Whether a value holds a `when` or a `look_up`, which pandas spells with
/// `np.select`: an array, which has no `.iloc` until it is made a column.
/// Anything else asked of a one-row column is a column already.
fn selects(value: &Expr) -> bool {
    let mut found = false;
    value.walk(&mut |e| {
        if matches!(e, Expr::When { .. } | Expr::Lookup { .. }) {
            found = true;
        }
    });
    found
}

/// `astype` for the answers whose kind the query settles, keyed by name.
fn kinds_of(values: &[Named]) -> Option<String> {
    let typed: Vec<String> = values
        .iter()
        .filter_map(|v| {
            let kind = if super::holds_number(&v.value) {
                "Float64"
            } else if super::holds_truth(&v.value) {
                "boolean"
            } else if super::holds_text(&v.value) {
                "string"
            } else {
                return None;
            };
            Some(format!("{}: \"{kind}\"", text(&v.name.text)))
        })
        .collect();
    (!typed.is_empty()).then(|| format!("astype({{{}}})", typed.join(", ")))
}

/// The same answers for one group, each the scalar it is.
fn scalars(values: &[Named]) -> String {
    let written: Vec<String> = values
        .iter()
        .map(|v| format!("{}: {}", text(&v.name.text), one_answer(&v.value)))
        .collect();
    written.join(", ")
}

/// **How a grouped `apply` is handed its rows.** pandas asks that the
/// grouping columns be left out, and a value that reads one, `first([region])`
/// by `[region]` or a cell reading its own name, was a `KeyError`. So such a
/// value is handed the columns it reads, named, which pandas 2 and 3 both
/// take without a warning; any other keeps `include_groups=False`.
fn handed(keys: &[String], values: &[&Expr]) -> (String, &'static str) {
    let mut read: Vec<String> = Vec::new();
    for value in values {
        value.walk(&mut |e| {
            if let Expr::Column(n) = e {
                if !read.contains(&n.text) {
                    read.push(n.text.clone());
                }
            }
        });
    }
    if read.iter().any(|c| keys.contains(c)) {
        (format!("[{}]", strings(&read)), "")
    } else {
        (String::new(), ", include_groups=False")
    }
}

/// Whether named aggregation can say a group's answer: one aggregate of one
/// column, or `row_count()`, which counts the group's rows.
fn named_aggregation(value: &Expr) -> bool {
    matches!(value, Expr::Call { name, args, .. }
        if crate::vocabulary::is_aggregate(name)
            && (name == "row_count" || matches!(args.first(), Some(Expr::Column(_)))))
}

/// A keyword argument, spelled the way the name allows.
///
/// `assign(margin=...)` is what a pandas reader writes, and it is only available
/// where the name is a Python identifier. A column called `total revenue` needs
/// the dictionary form, so the name decides the spelling rather than a rule
/// applied everywhere.
fn assignment(name: &str, value: &str) -> String {
    if identifier(name) {
        format!("{name}={value}")
    } else {
        format!("**{{{}: {value}}}", text(name))
    }
}

fn identifier(name: &str) -> bool {
    !name.is_empty()
        && name.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_alphanumeric() || c == '_')
}

fn column_text(e: &Expr) -> String {
    match e {
        Expr::Column(n) => text(&n.text),
        other => expr(other),
    }
}

/// A literal as a plain Python value, for an argument that is not an expression.
fn value_of(e: &Expr) -> String {
    match e {
        Expr::Text { value, .. } => text(value),
        Expr::Whole { value, .. } => value.to_string(),
        Expr::Decimal { value, .. } => decimal(*value),
        Expr::Truth { value, .. } => if *value { "True" } else { "False" }.to_string(),
        Expr::Missing { .. } => "None".to_string(),
        other => expr(other),
    }
}

fn value(e: &Expr) -> String {
    value_of(e)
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

/// A grouping that keeps the rows whose key is missing.
///
/// **pandas drops them by default and nobody else does.** DuckDB, Spark, dplyr
/// and polars all answer a missing key as a group of its own, so `groupby`
/// alone printed an answer one group short, with nothing said.
fn grouped(by: &[Name]) -> String {
    format!("groupby({}, dropna=False)", list(by))
}

fn sorted(names: &[Name]) -> String {
    format!("sort_values({})", list(names))
}

fn sort_by(keys: &[SortKey], missing_first: bool) -> String {
    let columns: Vec<String> = keys.iter().map(|k| text(&k.column.text)).collect();
    let mut args = vec![format!("[{}]", columns.join(", "))];
    if keys.iter().any(|k| k.descending) {
        let flags: Vec<String> = keys
            .iter()
            .map(|k| if k.descending { "False" } else { "True" }.to_string())
            .collect();
        args.push(format!("ascending=[{}]", flags.join(", ")));
    }
    // pandas already puts a missing value last, in both directions, so the
    // default needs nothing written. `na_position` takes one value for the
    // whole call rather than one per column — which is why the grammar's clause
    // is a trailing one.
    if missing_first {
        args.push("na_position=\"first\"".to_string());
    }
    format!("sort_values({})", args.join(", "))
}

/// **The order the query hands a grouped or tied `take` back in**: the
/// sort's keys, then the groups, then every other column, ascending with a
/// missing value last. The query has broken ties that way since finding 11 was
/// fixed, so two rows tied on the sort's keys come back the same way round
/// everywhere; restating the keys alone left them in this library's order, and
/// on a table with holes, where a missing key ties with a missing key, that
/// differed. Found 2026-10-01, when the parity harness began comparing order.
///
/// pandas takes one `na_position` for the whole call, so where the sort put
/// its holes first the other columns' holes go first too, the one place this
/// can differ, and only between rows that already tie on every key.
fn restored(keys: &[SortKey], missing_first: bool, by: &[Name], entering: &Schema) -> String {
    sort_by(&tiebroken(keys, by, entering), missing_first)
}

/// The sort's keys, then the groups, then every other column, ascending.
fn tiebroken(keys: &[SortKey], by: &[Name], entering: &Schema) -> Vec<SortKey> {
    let mut all = keys.to_vec();
    let named = |c: &str| Name { text: c.to_string(), span: crate::plan::Span::new(0, 0) };
    let mut rest: Vec<String> = by.iter().map(|n| n.text.clone()).collect();
    for (c, _) in &entering.columns {
        if !rest.contains(c) {
            rest.push(c.clone());
        }
    }
    for c in rest {
        if !all.iter().any(|k| k.column.text == c) {
            all.push(SortKey { column: named(&c), descending: false });
        }
    }
    all
}

/// Where that same `sort` put its missing values, which a restatement carries.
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

fn last_sort(plan: &Plan, before: usize) -> Option<&[SortKey]> {
    plan.steps[..before].iter().rev().find_map(|step| match step {
        Step::Sort { keys, .. } => Some(keys.as_slice()),
        _ => None,
    })
}

fn list(names: &[Name]) -> String {
    let quoted: Vec<String> = names.iter().map(|n| text(&n.text)).collect();
    format!("[{}]", quoted.join(", "))
}

fn strings(names: &[String]) -> String {
    let quoted: Vec<String> = names.iter().map(|n| text(n)).collect();
    format!("[{}]", quoted.join(", "))
}

fn text(v: &str) -> String {
    format!("\"{}\"", v.replace('\\', "\\\\").replace('"', "\\\""))
}

fn decimal(v: f64) -> String {
    let s = format!("{v}");
    if s.contains('.') || s.contains('e') {
        s
    } else {
        format!("{s}.0")
    }
}

/// A value, wrapped in the lambda `assign` and `loc` both want.
fn expr_over(e: &Expr, over: Over) -> String {
    format!("lambda d: {}", inner(e, over))
}

fn expr(e: &Expr) -> String {
    inner(e, Over::default())
}

/// A column, reached through the frame the lambda was handed.
fn column(name: &str, over: Over) -> String {
    if over.partition.is_empty() {
        format!("d[{}]", text(name))
    } else {
        format!("d.{}[{}]", grouped(over.partition), text(name))
    }
}

/// A value something is asked of, with a written one made a column of it:
/// `"abc".str.len()` and `pd.to_datetime("2024-01-01").dt.normalize()` were
/// printed for `characters("abc")` and `to_date("2024-01-01")`, and a piece of
/// text or a single date has neither accessor.
fn receiver(e: &Expr, over: Over) -> String {
    if super::constant(e) {
        held(&inner(e, Over::default()), None, over.answers)
    } else {
        whole(inner(e, over))
    }
}

/// A divisor, missing where it is 0.
fn divided_by(e: &Expr, over: Over) -> String {
    match super::divisor(e) {
        super::Divisor::Safe => inner(e, over),
        super::Divisor::Nought => "np.nan".to_string(),
        super::Divisor::Read => format!("{}.replace(0, np.nan)", receiver(e, over)),
    }
}

/// A value a method is about to be called on, `~` held in parentheses.
///
/// **A method binds tighter than `~`** (2026-12-21), so `(not [ok]) is
/// missing` was printed `~d["ok"].isna()`, which asks whether the truth is
/// *there*, and `largest(not [ok])` was `~d["ok"].max()`, the opposite end.
fn whole(written: String) -> String {
    if written.starts_with('~') {
        format!("({written})")
    } else {
        written
    }
}

/// A truth `&`, `|` or `~` is about to be asked of, able to hold a hole.
///
/// **A yes-or-no column with a hole is a column of Python's own `True` and
/// `None`** (2026-12-21), as `read_csv` makes one, and those three operators
/// do not know a hole there: `[ok] and [x] > 0` answered no where it is not
/// known, and `not [ok]` would not run. pandas' nullable kind reasons about a
/// hole as the query does. A comparison is that kind already, or holds none.
fn reasoned(e: &Expr, over: Over) -> String {
    let written = inner(e, over);
    let stored = matches!(e, Expr::Column(_) | Expr::When { .. } | Expr::Lookup { .. })
        || matches!(e, Expr::Call { name, .. } if name != "between");
    if stored && can_be_missing(e) {
        format!("{}.astype(\"boolean\")", whole(written))
    } else {
        written
    }
}

/// What `np.select` is handed for `missing`, in the kind the other answers are.
///
/// **`None` beside numbers makes a column of Python's objects** (2026-12-21),
/// which `np.floor`, `cumsum` and `abs` refuse, so a `when` with no
/// `otherwise` could be printed and the next step's arithmetic on it would not
/// run. Beside dates it was worse: the dates came back as the numbers they are
/// stored as, 1767312000000000000 for the second of January.
fn hole(answer: &Expr) -> &'static str {
    if super::holds_number(answer) {
        "np.nan"
    } else if super::holds_date(answer) {
        "np.datetime64(\"NaT\")"
    } else {
        "None"
    }
}

fn inner(e: &Expr, over: Over) -> String {
    let go = |x: &Expr| inner(x, over);
    // Most of an expression is worked out row by row and never asks about a
    // group, so the grouping only reaches the places that do: the windows.
    // How a group's answer is held goes everywhere, as it must.
    let plain = Over { partition: &[], answers: over.answers };
    let flat = |x: &Expr| inner(x, plain);
    match e {
        Expr::Column(n) => format!("d[{}]", text(&n.text)),
        Expr::Text { value, .. } => text(value),
        Expr::Whole { value, .. } => value.to_string(),
        Expr::Decimal { value, .. } => decimal(*value),
        Expr::Truth { value, .. } => if *value { "True" } else { "False" }.to_string(),
        Expr::Missing { .. } => "None".to_string(),

        Expr::Arithmetic { op: Arith::Divide, left, right, .. } => {
            // A group's answer over a divisor held as a column can stay the
            // one value it is, which is how a reader would write it.
            let held = over.answers != Answers::AsValues && right.aggregates();
            let above = if held && arithmetic_of_answers(left, false) {
                inner(left, Over { answers: Answers::AsValues, ..over })
            } else {
                go(left)
            };
            format!("({above} / {})", divided_by(right, over))
        }
        Expr::Arithmetic { op, left, right, .. } => {
            format!("({} {} {})", go(left), op, go(right))
        }
        // **A comparison kept as a value answers missing where a part of it is
        // missing**, which is what the query does and what numpy's booleans
        // cannot hold: `>` answers False over a hole and `!=` answers True. So
        // each one is made a nullable boolean and masked where it does not
        // know. pandas' nullable `&`, `|` and `~` then reason about the unknown
        // the way SQL does, so a compound needs nothing more. A condition that
        // only keeps rows is written by `test` below and needs none of this.
        Expr::Compare { op, left, right, .. } => {
            unknowable(compared(*op, &go(left), &go(right)), &[left, right], over)
        }
        // pandas overloads the bitwise operators, so the parentheses are not
        // style: `&` binds tighter than `==` in Python and the expression means
        // something else without them.
        Expr::Logic { op, left, right, .. } => {
            let symbol = match op {
                Logic::And => "&",
                Logic::Or => "|",
            };
            format!("({} {symbol} {})", reasoned(left, over), reasoned(right, over))
        }
        // **`not` of a written truth is Python's `not`** (round 16): `~True`
        // is `-2`, Python's bitwise not of a whole number, so `not yes` was
        // `-2` on every row. A column's `~` is pandas' own `not`.
        Expr::Not { inner: i, .. } if super::constant(i) => format!("(not {})", go(i)),
        Expr::Not { inner: i, .. } => format!("~{}", reasoned(i, over)),
        // A member worked out from written values is asked one by one, as the
        // query's `IN` is (round 16): `isin` takes values, and the member was
        // a column of the rows inside its list.
        Expr::In { left, set, negated, span } if !set.iter().all(super::written_member) => {
            let asked = go(&super::in_as_is(left, set, *span));
            if *negated {
                format!("~{asked}")
            } else {
                asked
            }
        }
        Expr::In { left, set, negated, .. } => {
            let values: Vec<String> = set.iter().map(member).collect();
            let test = unknowable(
                format!("{}.isin([{}])", receiver(left, over), values.join(", ")),
                &[left],
                over,
            );
            if *negated {
                format!("~{test}")
            } else {
                test
            }
        }
        Expr::IsMissing { inner: i, negated, .. } => {
            if *negated {
                format!("{}.notna()", receiver(i, over))
            } else {
                format!("{}.isna()", receiver(i, over))
            }
        }
        // Unreachable in a checked plan: `matching` may only stand as a whole
        // `keep` condition, and the step above renders that case.
        Expr::Matching { other, .. } => format!("# matching({})", other.text),
        // **A quantified condition never reaches a backend**, because the
        // checker expands it into ordinary conditions before anything renders
        // (§13.11's move, for a question). It is written out in the grammar's
        // own words rather than panicking, so that the drawing of a sentence
        // that did *not* check still has something to show.
        Expr::Quantified { every, .. } => {
            format!("# {} of the matched columns", if *every { "every" } else { "any" })
        }

        Expr::Window { kind, key, .. } => match (kind, key) {
            // `"min"` is competition ranking, which is what a person means by
            // rank. pandas defaults to averaging the tied places, which is not it.
            (Window::Rank, Some(k)) => {
                let ascending = if k.descending { ", ascending=False" } else { "" };
                // pandas ranks a nullable column in whole numbers with no
                // sign, so `rank([revenue]) - 100` was 18446744073709551616.
                let width = if super::reckoned() { ".astype(\"Float64\")" } else { "" };
                format!(
                    "{}.rank(method=\"min\"{ascending}){width}",
                    column(&k.column.text, over)
                )
            }
            (Window::Rank, None) => "d.rank(method=\"min\")".to_string(),
            // Counting from 1, the way every other place in this grammar does.
            //
            // **And starting again in each group** (2026-12-21): the grouping
            // was dropped, so `add [n] as row_number() by [region]` numbered
            // the whole table and said nothing.
            (Window::RowNumber, _) if !over.partition.is_empty() => {
                format!("(d.{}.cumcount() + 1)", grouped(over.partition))
            }
            // A column rather than numpy's array, which has no `.isin`,
            // `.isna` or `.fillna` for whatever reads the number. A step that
            // adds the number alone writes the array, as `add` does below.
            (Window::RowNumber, _) => format!("pd.Series({ROW_NUMBERS}, index=d.index)"),
        },
        Expr::TextTest { op, left, value: v, .. } if !matches!(v.as_ref(), Expr::Text { .. }) => {
            text_test_by_row(*op, &receiver(left, over), &receiver(v, over), over)
        }
        Expr::TextTest { op, left, value: v, .. } => {
            unknowable(text_test(*op, &receiver(left, over), &flat(v)), &[left, v], over)
        }
        Expr::ColumnValue { .. } => "value".to_string(),
        Expr::ColumnKind { .. } => "kind".to_string(),
        // **pandas has nothing of its own that reads better than this.** Nested
        // `where` calls invert the order the arms were written in, so `np.select`
        // is what pandas users reach for, and it keeps first-match-wins.
        Expr::When { arms, otherwise, .. } => {
            // An arm takes the rows its question is true for, and an unknown
            // answer falls through to the next one, as `CASE WHEN` does.
            let tests: Vec<String> = arms.iter().map(|(t, _)| arm(t, over)).collect();
            // **An answer keeps the group it is asked in** (2026-12-08, found
            // by a review): `add [j] as when([k] > 1, total([k]), otherwise 0)
            // by [g]` handed every row the whole table's total, where each
            // arm's aggregate is its group's, as it is outside a `when`.
            let answer = |v: &Expr| if matches!(v, Expr::Missing { .. }) { hole(e).to_string() } else { go(v) };
            let values: Vec<String> = arms.iter().map(|(_, v)| answer(v)).collect();
            let default = otherwise.as_ref().map(|f| answer(f)).unwrap_or_else(|| hole(e).to_string());
            // **A column, not an array** (round 15): `np.select` hands back
            // numpy's array, which `fillna` refused, and which has no
            // `.iloc`, `.isna` or `.sum(min_count=)`, so a `when` in a cell,
            // a `keep` or a `fill_missing` would not run.
            selected(
                format!("np.select([{}], [{}], default={default})", tests.join(", "), values.join(", ")),
                over,
            )
        }
        Expr::ColumnName { .. } => "name".to_string(),
        Expr::Call { name: fname, args, .. } if fname == "between" => {
            let parts: Vec<&Expr> = args.iter().collect();
            if parts[1..].iter().all(|b| !can_be_missing(b)) {
                unknowable(call(fname, args, over), &parts[..1], over)
            } else {
                // A bound that can be missing leaves the answer known whenever
                // the other comparison is false, so this one is written as the
                // two comparisons it is, and the nullable `&` decides.
                format!(
                    "({} & {})",
                    unknowable(compared(Compare::GreaterOrEqual, &go(&args[0]), &go(&args[1])), &[&args[0], &args[1]], over),
                    unknowable(compared(Compare::LessOrEqual, &go(&args[0]), &go(&args[2])), &[&args[0], &args[2]], over)
                )
            }
        }
        Expr::Call { name: fname, args, .. } => call(fname, args, over),

        // `np.select`, the same spelling the conditional gets. pandas' own
        // lookup is `.map`, and it sends every unpaired value missing — which
        // would silently erase the `otherwise` the sentence wrote — so the
        // faithful rendering is the one that carries the fallback.
        Expr::Lookup { subject, pairs, otherwise, .. } => {
            let tests: Vec<String> = pairs
                .iter()
                .map(|(from, _)| {
                    let asked = format!("({} == {})", go(subject), flat(from));
                    if can_be_missing(subject) && !super::reads_no_row(subject) {
                        known(asked)
                    } else {
                        asked
                    }
                })
                .collect();
            // **The `otherwise` keeps the group it is asked in** (2026-12-21),
            // as a `when`'s does: `otherwise largest([cost])` under a `by`
            // handed every row the whole table's.
            let answer = |v: &Expr| if matches!(v, Expr::Missing { .. }) { hole(e).to_string() } else { go(v) };
            let values: Vec<String> = pairs.iter().map(|(_, to)| answer(to)).collect();
            selected(
                format!("np.select([{}], [{}], default={})", tests.join(", "), values.join(", "), answer(otherwise)),
                over,
            )
        }

        // **`.rolling(n)` counts present values toward its floor**, and its
        // floor defaults to the window size, so pandas' own default is the
        // grammar's rule already: missing until the window holds n values, a
        // hole in a full window included. The grouped form goes through
        // `transform` because `.rolling` on a grouped column hands back a
        // two-level index that `assign` cannot line up.
        // Columns read as they are are chosen in one list. Anything computed
        // from them is a column each, put side by side.
        Expr::AcrossRow { agg, parts, .. } => {
            let names: Vec<String> = parts.iter().filter_map(|p| if let Expr::Column(c) = p { Some(text(&c.text)) } else { None }).collect();
            let table = if names.len() == parts.len() {
                format!("d[[{}]]", names.join(", "))
            } else {
                let parts: Vec<String> = parts.iter().map(flat).collect();
                format!("pd.concat([{}], axis=1)", parts.join(", "))
            };
            match agg.as_str() {
                "average" => format!("{table}.mean(axis=1)"),
                "largest" => format!("{table}.max(axis=1)"),
                "smallest" => format!("{table}.min(axis=1)"),
                _ => format!("{table}.sum(axis=1, min_count=1)"),
            }
        }
        Expr::Rolling { agg, args, count, .. } => {
            let method = match agg.as_str() {
                "total" => "sum",
                "average" => "mean",
                "median" => "median",
                "percentile" => "quantile",
                "smallest" => "min",
                "largest" => "max",
                "standard_deviation" => "std",
                other => unreachable!("`{other}` reached the pandas backend inside `rolling`"),
            };
            let n = match count.as_ref() {
                Expr::Whole { value, .. } => *value,
                _ => unreachable!("the checker admits only a written whole number"),
            };
            let told = if agg == "percentile" { super::out_of_one(args.get(1)) } else { String::new() };
            match args.first() {
                Some(Expr::Column(c)) if !over.partition.is_empty() => format!(
                    "d.{}[{}].transform(lambda s: s.rolling({n}).{method}({told}))",
                    grouped(over.partition),
                    text(&c.text)
                ),
                Some(Expr::Column(c)) => {
                    format!("d[{}].rolling({n}).{method}({told})", text(&c.text))
                }
                _ => unreachable!("the checker admits only a plain column"),
            }
        }
    }
}

/// A comparison as numpy answers it: False over a hole, except `!=`.
fn compared(op: Compare, left: &str, right: &str) -> String {
    let symbol = match op {
        Compare::Is => "==",
        Compare::IsNot => "!=",
        Compare::Less => "<",
        Compare::LessOrEqual => "<=",
        Compare::Greater => ">",
        Compare::GreaterOrEqual => ">=",
    };
    format!("({left} {symbol} {right})")
}

/// A text test, False over a hole. `na=False` says so rather than leaving it
/// to the column's type: an object column answers NaN there, which `loc`
/// refuses.
fn text_test(op: TextOp, left: &str, value: &str) -> String {
    match op {
        TextOp::Starts => format!("{left}.str.startswith({value}, na=False)"),
        TextOp::Ends => format!("{left}.str.endswith({value}, na=False)"),
        TextOp::Contains => format!("{left}.str.contains({value}, regex=False, na=False)"),
    }
}

/// **A text test whose value is not written out is asked row by row**
/// (round 15): `.str.startswith`, `.endswith` and `.contains` take one value,
/// and refused a column, "expected a string or tuple, not Series", so
/// `[product] starts with [region]` and `starts to_text(missing)` would not run.
/// A hole on either side is a hole for the answer, as in the query.
///
/// **Where a group's answers are held one row long, the frame is one row
/// long** (round 16), as `selected`'s is: given the group's rows for its
/// index, two one-row columns met only at the label the table's first row
/// has, and every other group answered missing.
fn text_test_by_row(op: TextOp, left: &str, value: &str, over: Over) -> String {
    let asked = match op {
        TextOp::Starts => "t.x.startswith(t.p)",
        TextOp::Ends => "t.x.endswith(t.p)",
        TextOp::Contains => "(t.p in t.x)",
    };
    let index = if over.answers == Answers::OneRow { "" } else { ", index=d.index" };
    format!(
        "pd.DataFrame({{\"x\": {left}, \"p\": {value}}}{index}).apply(lambda t: {asked} if t.notna().all() else pd.NA, axis=1).astype(\"boolean\")"
    )
}

/// What a column being filled needs first, by what fills it.
///
/// **A column of whole numbers with a hole takes no fraction** (2026-12-21):
/// `Int64`, which `god_table` hands back, stopped with "cannot safely cast".
/// Whether a column or a sum holds a fraction is not known here, so any number
/// but a whole one written out is given room for one.
fn room_for(filler: &Expr) -> &'static str {
    if super::holds_number(filler) && filler.written_whole().is_none() {
        ".astype(\"Float64\")"
    } else {
        ""
    }
}

/// Whether a value can be missing, which a written one cannot.
fn can_be_missing(e: &Expr) -> bool {
    // **Worked out from written values alone it holds no hole either**, and
    // asked `.isna()` it was a float asked for a method: `between` of `-2.5`,
    // read `0 - 2.5`, would not run (round 13).
    if super::constant(e) {
        let mut missing = false;
        e.walk(&mut |x| missing |= matches!(x, Expr::Missing { .. }));
        return missing;
    }
    // A row always has a place, and whether a value is missing is always known.
    !matches!(e, Expr::Window { kind: Window::RowNumber, .. } | Expr::IsMissing { .. })
}


/// A value in an `in`'s set, as the one value it is.
///
/// **A written date is a date, not a column of one** (round 13):
/// `to_date("2026-01-02")` inside the set was wrapped as a column of the
/// rows, so `isin` was handed a whole Series as one member and found nothing,
/// and a West whose first date was that day was told `false`.
fn member(v: &Expr) -> String {
    match v {
        Expr::Call { name, args, .. }
            if matches!(name.as_str(), "to_date" | "to_datetime") && matches!(args.as_slice(), [Expr::Text { .. }]) =>
        {
            format!("pd.Timestamp({})", inner(&args[0], Over::default()))
        }
        _ => inner(v, Over::default()),
    }
}

/// A test kept as a value: a nullable boolean, missing wherever one of its
/// parts is. Nothing changes where every part is written out.
fn unknowable(test: String, parts: &[&Expr], over: Over) -> String {
    let holes: Vec<String> = parts
        .iter()
        .filter(|p| can_be_missing(p))
        .map(|p| format!("{}.isna()", whole(inner(p, over))))
        .collect();
    if holes.is_empty() {
        test
    } else {
        format!("{test}.astype(\"boolean\").mask({})", holes.join(" | "))
    }
}

/// `!=`, made to answer False over a hole the way every other comparison does.
fn differs(left: &Expr, right: &Expr, over: Over) -> String {
    let mut parts = vec![compared(Compare::IsNot, &inner(left, over), &inner(right, over))];
    for side in [left, right] {
        if can_be_missing(side) {
            parts.push(format!("{}.notna()", whole(inner(side, over))));
        }
    }
    format!("({})", parts.join(" & "))
}

/// A condition, as the rows it keeps.
///
/// **A row is kept where the condition is true, and an unknown answer is not
/// true.** numpy's booleans have no unknown, so pandas answers False for a
/// comparison over a hole, which keeps nothing, and that much agrees with the
/// query. It goes wrong in exactly two places: `!=` answers True over a hole,
/// and `~` turns every False, the unknown ones included, into True. So `not`
/// is pushed inward to the comparisons, where it becomes their opposite
/// (`<` for `>=`, `|` for `&`), and the two that would keep a hole say they
/// do not, with `.notna()`. What is printed is the filter a careful pandas user
/// writes by hand.
fn test(e: &Expr, over: Over) -> String {
    match e {
        Expr::Compare { op: Compare::IsNot, left, right, .. } => differs(left, right, over),
        Expr::Compare { op, left, right, .. } => {
            compared(*op, &inner(left, over), &inner(right, over))
        }
        Expr::Logic { op, left, right, .. } => {
            let symbol = match op {
                Logic::And => "&",
                Logic::Or => "|",
            };
            format!("({} {symbol} {})", test(left, over), test(right, over))
        }
        Expr::Not { inner: i, .. } => refuted(i, over),
        Expr::In { left, set, negated, span } if !set.iter().all(super::written_member) => {
            let asked = super::in_as_is(left, set, *span);
            if *negated {
                refuted(&asked, over)
            } else {
                test(&asked, over)
            }
        }
        Expr::In { left, set, negated, .. } => {
            let values: Vec<String> = set.iter().map(member).collect();
            let found = format!("{}.isin([{}])", receiver(left, over), values.join(", "));
            if *negated {
                known_not(found, left, over)
            } else {
                found
            }
        }
        Expr::TextTest { op, left, value, .. } if !matches!(value.as_ref(), Expr::Text { .. }) => format!(
            "{}.fillna(False).astype(bool)",
            text_test_by_row(*op, &receiver(left, over), &receiver(value, over), over)
        ),
        Expr::TextTest { op, left, value, .. } => {
            text_test(*op, &receiver(left, over), &inner(value, Over::default()))
        }
        Expr::Call { name, args, .. } if name == "between" => call(name, args, over),
        // **A truth that can be missing chooses no row where it is**, as
        // `WHERE` and `CASE WHEN` read a hole, and numpy is handed plain
        // booleans: `np.select` refused a column holding `NA` (round 13), and
        // `.loc` refuses one too.
        other if can_be_missing(other) => format!("{}.fillna(False).astype(bool)", whole(inner(other, over))),
        other => inner(other, over),
    }
}

/// A condition as `np.select` takes one, with no hole in it.
///
/// **A comparison answers `NA` over a hole where a column is of one of
/// pandas' nullable kinds**, which `.loc` reads as no and `np.select` refuses:
/// "should be boolean ndarray". A truth an earlier step kept is one, a number
/// `round_below` made is another, and so is any whole number with a hole in a
/// table `god_table` or `collect` hands back. The printer knows a column holds
/// a number and not how pandas stores it, so every comparison that can meet a
/// hole says the hole is a no, which is what `CASE WHEN` makes of it.
///
/// `.fillna(False)` is enough from pandas 2.2 on, which the printed `apply`
/// asks for already with `include_groups`. A truth on its own is closed in
/// `test`, with `astype(bool)` as well, because a column of Python's own
/// `True` and `None` stays a column of objects without it.
fn arm(e: &Expr, over: Over) -> String {
    let asked = test(e, over);
    if !super::reads_no_row(e) && leaves_a_hole(e, false) {
        known(asked)
    } else {
        asked
    }
}

/// An unknown answer said to be a no.
fn known(asked: String) -> String {
    format!("{asked}.fillna(False)")
}

/// Whether `test` writes a comparison that can answer `NA`: every one but
/// `is not`, which `differs` already closes with `.notna()`.
fn leaves_a_hole(e: &Expr, negated: bool) -> bool {
    match e {
        Expr::Compare { op, left, right, .. } => {
            let closed = if negated { Compare::Is } else { Compare::IsNot };
            *op != closed && (can_be_missing(left) || can_be_missing(right))
        }
        Expr::Logic { left, right, .. } => leaves_a_hole(left, negated) || leaves_a_hole(right, negated),
        Expr::Not { inner, .. } => leaves_a_hole(inner, !negated),
        Expr::Call { name, args, .. } if name == "between" => args.iter().any(can_be_missing),
        _ => false,
    }
}

/// A condition, as the rows where it is false: `test` of its opposite.
fn refuted(e: &Expr, over: Over) -> String {
    match e {
        Expr::Compare { op, left, right, .. } => {
            let opposite = match op {
                Compare::Is => return differs(left, right, over),
                Compare::IsNot => Compare::Is,
                Compare::Less => Compare::GreaterOrEqual,
                Compare::LessOrEqual => Compare::Greater,
                Compare::Greater => Compare::LessOrEqual,
                Compare::GreaterOrEqual => Compare::Less,
            };
            compared(opposite, &inner(left, over), &inner(right, over))
        }
        Expr::Logic { op, left, right, .. } => {
            let symbol = match op {
                Logic::And => "|",
                Logic::Or => "&",
            };
            format!("({} {symbol} {})", refuted(left, over), refuted(right, over))
        }
        Expr::Not { inner: i, .. } => test(i, over),
        Expr::In { left, set, negated, span } if !set.iter().all(super::written_member) => {
            let asked = super::in_as_is(left, set, *span);
            if *negated {
                test(&asked, over)
            } else {
                refuted(&asked, over)
            }
        }
        Expr::In { left, set, negated, .. } => {
            let values: Vec<String> = set.iter().map(member).collect();
            let found = format!("{}.isin([{}])", receiver(left, over), values.join(", "));
            if *negated {
                found
            } else {
                known_not(found, left, over)
            }
        }
        Expr::IsMissing { inner: i, negated, .. } => {
            let method = if *negated { "isna" } else { "notna" };
            format!("{}.{method}()", whole(inner(i, over)))
        }
        Expr::TextTest { op, left, value, .. } if !matches!(value.as_ref(), Expr::Text { .. }) => format!(
            "(~{}).fillna(False).astype(bool)",
            text_test_by_row(*op, &receiver(left, over), &receiver(value, over), over)
        ),
        Expr::TextTest { op, left, value, .. } => {
            known_not(text_test(*op, &receiver(left, over), &inner(value, Over::default())), left, over)
        }
        Expr::Call { name, args, .. } if name == "between" => format!(
            "({} | {})",
            compared(Compare::Less, &inner(&args[0], over), &inner(&args[1], over)),
            compared(Compare::Greater, &inner(&args[0], over), &inner(&args[2], over))
        ),
        Expr::Truth { value, .. } => if *value { "False" } else { "True" }.to_string(),
        // **A truth that can be missing is refuted where it is known to be
        // no** (round 16). `~` of `test`, which fills a hole with False
        // before it turns it, kept every row whose truth was missing:
        // `keep where not [b]` kept the two rows with no revenue, where the
        // query keeps neither.
        other if can_be_missing(other) => format!("{}.eq(False).fillna(False).astype(bool)", whole(inner(other, over))),
        other => format!("~{}", test(other, over)),
    }
}

/// A test turned around, missing where its subject is: `~` alone turns a
/// False that stood for a hole into True. A subject written out holds no hole,
/// and has no `.notna()` to ask: `"Widget".notna()` would not run (round 16).
fn known_not(found: String, subject: &Expr, over: Over) -> String {
    if can_be_missing(subject) {
        format!("(~{found} & {}.notna())", whole(inner(subject, over)))
    } else {
        format!("~{found}")
    }
}

/// How pandas spells each of the grammar's functions, and a group's answer
/// held as the seat it stands in holds one.
fn call(fname: &str, args: &[Expr], over: Over) -> String {
    let written = spelled(fname, args, over);
    if over.answers != Answers::AsValues
        && over.partition.is_empty()
        && crate::vocabulary::is_aggregate(fname)
    {
        // **A number held as a column says it is one** (2026-12-21). A
        // nullable column answers `pd.NA` for a group, or a whole table, with
        // nothing to answer, and one `NA` makes a column of objects, which
        // numpy's `floor` and `log` refuse: "must be real number, not
        // NAType". Two answers are never missing, and need nothing.
        if !matches!(fname, "row_count" | "unique_count")
            && (matches!(fname, "total" | "average" | "median" | "percentile" | "standard_deviation")
                || (fname != "join_rows" && args.first().is_some_and(super::holds_number)))
        {
            return held_as(&written, ", dtype=\"Float64\"", over.answers);
        }
        return held(&written, picked(fname, args), over.answers);
    }
    written
}

fn spelled(fname: &str, args: &[Expr], over: Over) -> String {
    // A grouped aggregate in `add` reaches its column through `groupby` and
    // hands the answer back with `transform`. The plain method beside other
    // columns would total the whole table and say nothing about it, which is
    // the silent wrong answer this whole project refuses to ship. `row_count`
    // names no column, so it borrows the first grouping key and counts with
    // `size`; an aggregate of an *expression* under a `by` has no one-line
    // pandas spelling and `refuses` has already turned it away.
    if !over.partition.is_empty() && crate::vocabulary::is_aggregate(fname) {
        let word = match fname {
            "total" => "sum",
            "average" => "mean",
            "median" => "median",
            "smallest" => "min",
            "largest" => "max",
            "standard_deviation" => "std",
            "first" => "first",
            "last" => "last",
            "unique_count" => "nunique",
            "row_count" => "size",
            // No method of pandas' joins a group's text, so `how` below spells
            // it as the lambda `summarize` uses.
            "join_rows" | "percentile" => "",
            _ => unreachable!("every aggregate has a transform word"),
        };
        let groups = grouped(over.partition);
        let column = match (fname, args.first()) {
            ("row_count", _) => text(&over.partition[0].text),
            (_, Some(Expr::Column(n))) => text(&n.text),
            _ => unreachable!("refused before rendering"),
        };
        // The same four corrections the named aggregations make.
        let how = match fname {
            "total" => format!("{}, min_count=1", text(word)),
            "first" => "lambda s: s.iloc[0]".to_string(),
            "last" => "lambda s: s.iloc[-1]".to_string(),
            "percentile" => format!("\"quantile\", {}", super::out_of_one(args.get(1))),
            "join_rows" => format!(
                "lambda s: {}.join({}) if s.notna().any() else None",
                inner(&args[1], Over::default()),
                if super::in_own_order() { "sorted(s.dropna())" } else { "s.dropna()" }
            ),
            _ => text(word),
        };
        // **A pick of a truth stays a truth** (round 14): where a group had
        // no value, `transform` handed back Python's objects, and `~` of a
        // Python truth is a number, so `not first([b])` answered -1 and -2.
        let truth = matches!(fname, "first" | "last" | "smallest" | "largest")
            && args.first().is_some_and(super::holds_truth);
        // **And a row that is picked keeps its column's kind** (2026-12-21).
        // The lambda hands back a column of objects, and a nullable column's
        // `pd.NA` in one stopped `[revenue] is first([revenue])`: "boolean
        // value of NA is ambiguous". `transform("first", skipna=False)` keeps
        // it unasked, and pandas before 2.2.1 will not run that.
        let kind = if truth {
            ".astype(\"boolean\")".to_string()
        } else if matches!(fname, "first" | "last") {
            format!(".astype(d[{column}].dtype)")
        } else {
            String::new()
        };
        return format!("d.{groups}[{column}].transform({how}){kind}");
    }
    // **A function of one value hands its grouping on to what it holds**, so
    // the group's answer in `round_below(average([cost]))` under a `by` is the
    // group's. Read plain it was the whole table's average, printed beside a
    // query that answered each region's. An aggregate's or a window's own
    // argument is read plain, as it always was.
    let plain = if crate::vocabulary::is_aggregate(fname) || crate::vocabulary::is_window(fname) {
        Over::default()
    } else {
        over
    };
    // The first argument is what nearly every method is called on.
    let arg = |i: usize| args.get(i).map(|a| if i == 0 { receiver(a, plain) } else { inner(a, plain) }).unwrap_or_default();
    // A window is worked out within the grouping, where there is one, and the
    // grouped form has to reach the column through `groupby` rather than take a
    // method on it.
    let windowed = |method: &str| match args.first() {
        Some(Expr::Column(n)) => format!("{}.{method}", column(&n.text, over)),
        // **A worked-out value keeps the group it is asked in** (2026-12-21):
        // it is a column of no frame's, so the grouping is handed to it as the
        // columns themselves. The grouping was dropped, and `previous([revenue]
        // - [cost]) by [region]` read the row above whatever region it was in.
        _ if !over.partition.is_empty() => {
            let keys: Vec<String> = over.partition.iter().map(|n| format!("d[{}]", text(&n.text))).collect();
            format!("{}.groupby([{}], dropna=False).{method}", arg(0), keys.join(", "))
        }
        _ => format!("{}.{method}", arg(0)),
    };
    match fname {
        // pandas skips the absent value in an aggregate, which is what the
        // grammar's `total` means. `min_count=1` is the other half: a total of
        // no values is missing, and pandas' own answer is 0.
        "total" => format!("{}.sum(min_count=1)", arg(0)),
        "average" => format!("{}.mean()", arg(0)),
        "median" => format!("{}.median()", arg(0)),
        "percentile" => format!("{}.quantile({})", arg(0), super::out_of_one(args.get(1))),
        "smallest" => format!("{}.min()", arg(0)),
        "largest" => format!("{}.max()", arg(0)),
        // `.std()` is the sample deviation — `ddof=1` is pandas' own default,
        // which is the definition the grammar's word names.
        "standard_deviation" => format!("{}.std()", arg(0)),
        "first" => format!("{}.iloc[0]", arg(0)),
        "last" => format!("{}.iloc[-1]", arg(0)),
        "unique_count" => format!("{}.nunique()", arg(0)),
        "row_count" => "len(d)".to_string(),
        "first_present" => {
            let rest: Vec<String> = args[1..].iter().map(|a| inner(a, plain)).collect();
            let room = args[1..].iter().map(room_for).find(|r| !r.is_empty()).unwrap_or("");
            format!("{}{room}.fillna({})", arg(0), rest.join(").fillna("))
        }
        // **Plain `+`, which is what a pandas reader would write**, and it
        // propagates the missing value the way the grammar says: adding to a
        // NaN gives a NaN. `str.cat` is the other spelling and its default is
        // the opposite, dropping the row's missing part and joining the rest.
        "join_text" => format!(
            "({})",
            args.iter().map(|a| inner(a, plain)).collect::<Vec<_>>().join(" + ")
        ),
        // The same idea off a group: the column's absent values dropped, the
        // rest run together.
        "join_rows" if super::in_own_order() => format!(
            "({}.join(sorted({1}.dropna())) if {1}.notna().any() else None)",
            inner(&args[1], plain),
            arg(0)
        ),
        "join_rows" => format!(
            "({}.join({1}.dropna()) if {1}.notna().any() else None)",
            inner(&args[1], plain),
            arg(0)
        ),
        "year" => format!("{}.dt.year", arg(0)),
        "month" => format!("{}.dt.month", arg(0)),
        "day" => format!("{}.dt.day", arg(0)),
        "hour" => format!("{}.dt.hour", arg(0)),
        // **pandas counts Monday as 0 and the grammar counts it as 1**, so this
        // is shifted rather than passed through. `day_of_week` is already the
        // ISO order; only the origin differs. It was `dayofweek`, the older
        // spelling, which pandas warns is removed in pandas 4.
        "weekday" => format!("({}.dt.day_of_week + 1)", arg(0)),
        "running_total" => windowed("cumsum()"),
        // Python's `%` is floored, which is the convention the grammar names.
        "remainder" => format!("({} % {})", arg(0), divided_by(&args[1], over)),
        // The everyday arithmetic shelf (2026-11-14). A square root and a
        // logarithm of what has none are missing, kept out with `where`,
        // whose question is filled first so a nullable column's hole is no.
        "round_to" => super::round_to(&arg(0), &args[1], "np.sign", "np.floor", "np.abs"),
        "absolute" => format!("{}.abs()", arg(0)),
        "square_root" => format!("np.sqrt({x}.where(({x} >= 0).fillna(False)))", x = arg(0)),
        // **A negative whole power is written as a double** (round 18):
        // numpy refuses to raise a column of whole numbers to a negative
        // whole power, where the query's `power` answers a fraction.
        "power" => {
            let under = super::divides(&args[1]);
            if let Some(n) = args[1].written_number().filter(|n| n.fract() == 0.0 && under) {
                format!("({}.replace(0, np.nan) ** {n:?})", arg(0))
            } else if args[1].written_number().is_some_and(|n| n.fract() == 0.0) {
                format!("({} ** {})", arg(0), arg(1))
            } else {
                let test = if under { ">" } else { ">=" };
                format!("({x}.where(({x} {test} 0).fillna(False)) ** {n})", x = arg(0), n = arg(1))
            }
        }
        "log" => {
            let safe = format!("{x}.where(({x} > 0).fillna(False))", x = arg(0));
            match args.get(1).and_then(Expr::written_number) {
                None => format!("np.log({safe})"),
                Some(b) if b == 10.0 => format!("np.log10({safe})"),
                Some(b) if b == 2.0 => format!("np.log2({safe})"),
                Some(_) => format!("(np.log({safe}) / np.log({}))", arg(1)),
            }
        }
        "days_between" => format!("({} - {}).dt.days", inner(&args[1], plain), arg(0)),
        "days_after" => format!("({} + pd.to_timedelta(np.floor({}), unit=\"D\"))", arg(0), arg(1)),
        "first_characters" => format!("{}.str[:{}]", arg(0), arg(1)),
        // `[-0:]` is the whole text, so none is asked as none.
        "last_characters" => match args[1].written_whole() {
            Some(0) => format!("{}.str[:0]", arg(0)),
            Some(n) => format!("{}.str[-{n}:]", arg(0)),
            None => unreachable!("the checker admits only a written whole number"),
        },
        "characters_from" => {
            let from = args[1].written_whole().unwrap_or(1) - 1;
            match args.get(2).and_then(Expr::written_whole) {
                Some(count) => format!("{}.str[{from}:{}]", arg(0), from + count),
                None => format!("{}.str[{from}:]", arg(0)),
            }
        }
        "digits_of" => format!(
            "pd.to_numeric({}.str.replace(\",\", \"\", regex=False).str.extract(\"([0-9]+(?:[.][0-9]+)?)\", expand=False))",
            arg(0)
        ),
        "latest" => windowed("ffill()"),
        "previous" => windowed(&format!("shift({})", super::step_alone(args, ""))),
        "following" => windowed(&format!("shift({})", super::step_alone(args, "-"))),
        // **A truth is 1 and 0, as the query counts it** (round 13):
        // `pd.to_numeric` leaves a column of truths a column of truths.
        "to_number" if args.first().is_some_and(super::holds_truth) => format!("{}.astype(\"Float64\")", arg(0)),
        "to_number" => format!("pd.to_numeric({})", arg(0)),
        // **`np.trunc` first, and it fixes two things at once.** A bare
        // `.astype("Int64")` *raises* on a value with a fractional part in
        // pandas 3 — "cannot safely cast" — so this rendering did not merely
        // disagree with the others, it would not run. And truncation toward
        // zero is the convention the grammar names, which DuckDB needed
        // `trunc()` to reach as well. Missing values survive as missing.
        // `np.floor` before the cast for the same reason R needs it, and the
        // cast is not optional: a bare `.astype("Int64")` raises on a value
        // with a fractional part in pandas 3, so the rounding has to happen
        // first whatever else is true.
        "round_below" => format!("np.floor({}).astype(\"Int64\")", arg(0)),
        "round_above" => format!("np.ceil({}).astype(\"Int64\")", arg(0)),
        // **A whole number is written whole, however it is stored**, which is
        // the query's rule: a column with a hole in it is a float column in
        // pandas, and `astype` writes its 100 as `100.0`. Past 1e15 a float
        // stops holding whole numbers exactly, so it is written as it is.
        // `map` over a group with no number in it answers a column of numbers,
        // which text will not join to, so the kind is said.
        "to_text" if args.first().is_some_and(super::holds_number) => format!(
            "{}.map(lambda v: str(int(v)) if float(v).is_integer() and abs(v) < 1e15 else str(v), na_action=\"ignore\").astype(\"string\")",
            arg(0)
        ),
        // A truth is written `true` or `false`, as the query writes it, where
        // `astype` writes Python's `True` (round 13).
        "to_text" if args.first().is_some_and(super::holds_truth) => format!(
            "{}.map({{True: \"true\", False: \"false\"}}).astype(\"string\")",
            arg(0)
        ),
        "to_text" if args.first().is_some_and(super::holds_moment) => {
            format!("{}.dt.strftime(\"%Y-%m-%d %H:%M:%S\").astype(\"string\")", arg(0))
        }
        "to_text" => format!("{}.astype(\"string\")", arg(0)),
        // **`format="mixed"` and `.dt.normalize()` are both corrections, and both
        // were found by running this against the engine rather than reading it.**
        //
        // `normalize` is the one that matters: a bare `pd.to_datetime` keeps the
        // time, and every other target — DuckDB, Spark, dplyr, PySpark — throws
        // it away, because `to_date` converts into a *date* and a date has no
        // hour in it. Keeping it made one sentence answer 14 on the printed
        // pandas and 0 on the engine that ran it.
        //
        // `format="mixed"` is the second: a column holding both
        // `2026-01-02 14:30:00` and `2026-03-15` is one DuckDB parses without
        // complaint and a bare `pd.to_datetime` *raises* on, so the printed code
        // did not merely disagree, it stopped.
        //
        // `dayfirst` is how pandas is told a day comes first; a month first is
        // how it reads `01/02/2026` unasked. **`utc=True` and then no zone**,
        // because one `Z` in a column of times makes pandas' column carry a
        // zone, which it will not compare with a column that has none.
        "to_date" | "to_datetime" => {
            let order = if super::date_order(args) == Some(super::DateOrder::DayFirst) { ", dayfirst=True" } else { "" };
            if fname == "to_date" {
                format!("pd.to_datetime({}, format=\"mixed\"{order}).dt.normalize()", arg(0))
            } else {
                format!("pd.to_datetime({}, format=\"mixed\"{order}, utc=True).dt.tz_localize(None)", arg(0))
            }
        }
        "trim" => format!("{}.str.strip()", arg(0)),
        "characters" => format!("{}.str.len()", arg(0)),
        // `regex=False` because the grammar's word looks for text a person
        // typed rather than a pattern.
        //
        // **A column where pandas takes one value is read row by row**
        // (round 13): `.str.replace` takes one pattern and one replacement,
        // and refused a column of either. A hole anywhere in a row is a hole
        // in its answer, as in the query.
        "replace_text" if matches!(args.get(1), Some(Expr::Text { .. })) && matches!(args.get(2), Some(Expr::Text { .. })) => {
            format!("{}.str.replace({}, {}, regex=False)", arg(0), arg(1), arg(2))
        }
        "replace_text" => format!(
            "pd.DataFrame({{\"x\": {}, \"p\": {}, \"r\": {}}}, index=d.index).apply(lambda t: t.x.replace(t.p, t.r) if t.notna().all() else pd.NA, axis=1).astype(\"string\")",
            arg(0),
            arg(1),
            arg(2)
        ),
        // The grammar counts the pieces from 1 and pandas indexes from 0, so the
        // difference is written here rather than left to the reader.
        "split_text" if matches!(args.get(1), Some(Expr::Text { .. })) && matches!(args.get(2), Some(Expr::Whole { .. })) => {
            let piece = match args.get(2) {
                Some(Expr::Whole { value, .. }) => (value - 1).to_string(),
                _ => unreachable!("matched above"),
            };
            // Text, as the query's missing is, where every row is past its
            // last piece and pandas would make the column a number (round 14).
            format!("{}.str.split({}).str[{piece}].astype(\"string\")", arg(0), arg(1))
        }
        // The same row by row, for a separator or a piece read from a column:
        // `.str[...]` takes one place and `.str.split` one separator. Counted
        // from 1, and from the end where it is negative, as the query counts.
        "split_text" => format!(
            "pd.DataFrame({{\"x\": {}, \"s\": {}, \"i\": {}}}, index=d.index).apply(lambda t: (lambda p, k: p[k - 1] if 1 <= k <= len(p) else p[k] if -len(p) <= k <= -1 else pd.NA)(t.x.split(t.s), int(np.floor(t.i))) if t.notna().all() else pd.NA, axis=1).astype(\"string\")",
            arg(0),
            arg(1),
            arg(2)
        ),
        "between" => format!("{}.between({}, {})", arg(0), arg(1), arg(2)),
        "lower" => format!("{}.str.lower()", arg(0)),
        "upper" => format!("{}.str.upper()", arg(0)),
        other => unreachable!("`{other}` reached the pandas backend without a spelling"),
    }
}
