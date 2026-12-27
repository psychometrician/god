//! A plan as dplyr, for reading rather than for running.
//!
//! Nothing executes this. It exists so that someone can ask what a sentence
//! would be in a language they already know, and get an answer they recognize
//! immediately:
//!
//! ```text
//! sales then keep where [region] is "West" then take 10
//!
//! sales |>
//!   filter(region == "West") |>
//!   head(10)
//! ```
//!
//! **This is what keeps a small grammar from becoming one more thing to learn.**
//!
//! One shape does not line up one-to-one: `keep where matching(...)` is a
//! condition in the grammar and a verb in dplyr, so it prints as `semi_join`
//! rather than as a `filter`. The sentence means the same thing; only the
//! spelling moves.
//! Any closed vocabulary covers most of what people do and never all of it, so
//! the question is not whether someone reaches the edge but what happens when
//! they do. Being handed the equivalent in the tool they already use turns the
//! edge into a doorway.
//!
//! A column is written bare here, the way dplyr writes it. Where a name could
//! not be written bare in R it is wrapped in backticks, which is R's own answer
//! and not the grammar's.

use super::Backend;
use crate::check::Schema;
use crate::plan::*;

pub struct Dplyr;

impl Backend for Dplyr {
    fn name(&self) -> &'static str {
        "dplyr"
    }

    // dplyr needs no help telling a new column from a rewritten one: `mutate`
    // covers both, exactly as `add` does.
    fn render(&self, plan: &Plan, entering: &[Schema]) -> String {
        let mut lines = vec![plan.source.clone()];
        let numbered = super::Numbered::new(plan, entering);

        for (i, step) in plan.steps.iter().enumerate() {
            super::writing(plan, entering, Some(i));
            let call = match step {
                // A filtering join is a whole verb in dplyr rather than a
                // condition inside `filter`, which is the reason the grammar
                // only lets `matching` stand as the whole question.
                Step::Keep { condition, .. } => match filtering_join(condition) {
                    Some((other, by, negated)) => {
                        format!(
                            "{}({}, by = join_by({}), na_matches = \"never\")",
                            if negated { "anti_join" } else { "semi_join" },
                            other.text,
                            join_by(by)
                        )
                    }
                    None => format!("filter({})", expr(condition)),
                },

                Step::Pick { names, all_but, .. } => {
                    let listed: Vec<String> = names.iter().map(|n| name(&n.text)).collect();
                    if *all_but {
                        format!("select(!c({}))", listed.join(", "))
                    } else {
                        format!("select({})", listed.join(", "))
                    }
                }

                Step::Add { values, by, .. } => {
                    // **A value that remakes a column a later one reads is
                    // held under a name of its own until the rest are worked
                    // out** (2026-12-06). `mutate` works its values out in
                    // turn, so `add [region] as upper([product]), [product] as
                    // [region]` handed `product` the new names where every
                    // value of one `add` reads the table as it arrives. `.by`
                    // is not at risk: dplyr settles the groups before the first
                    // value.
                    let remade = super::remade_then_read(values, &entering[i], &[]);
                    let mut taken: Vec<String> = entering[i].names();
                    taken.extend(values.iter().map(|v| v.name.text.clone()));
                    let mut held: Vec<(String, String)> = Vec::new();
                    let mut args: Vec<String> = values
                        .iter()
                        .enumerate()
                        .map(|(k, v)| {
                            let mut called = v.name.text.clone();
                            if remade.contains(&k) {
                                called = super::fresh(&format!(".{called}"), &taken);
                                taken.push(called.clone());
                                held.push((v.name.text.clone(), called.clone()));
                            }
                            format!("{} = {}", name(&called), expr(&v.value))
                        })
                        .collect();
                    if !by.is_empty() {
                        args.push(format!(".by = {}", columns(by)));
                    }
                    let mut call = format!("mutate({})", args.join(", "));
                    if !held.is_empty() {
                        let put: Vec<String> = held
                            .iter()
                            .map(|(to, from)| format!("{} = {}, {} = NULL", name(to), name(from), name(from)))
                            .collect();
                        call.push_str(&format!(" |>\n  mutate({})", put.join(", ")));
                    }
                    call
                }

                Step::Summarize { values, by, .. } => {
                    let mut args: Vec<String> = values
                        .iter()
                        .map(|v| format!("{} = {}", name(&v.name.text), expr(&v.value)))
                        .collect();
                    if !by.is_empty() {
                        args.push(format!(".by = {}", columns(by)));
                    }
                    format!("summarise({})", args.join(", "))
                }

                Step::Sort { keys, missing_first, .. } => {
                    // **dplyr already puts a missing value last, in both
                    // directions, and there is no argument to say otherwise** —
                    // `arrange` has no `na_position`. So the default needs
                    // nothing written and the other way is spelled with a key
                    // in front: `!is.na(x)` is FALSE where the value is absent,
                    // and FALSE sorts before TRUE. Measured against dplyr
                    // rather than read: `arrange(!is.na(x), x)` returns the
                    // absent rows first, ascending and descending alike.
                    let mut ordered: Vec<String> = Vec::new();
                    for k in keys {
                        if *missing_first {
                            ordered.push(format!("!is.na({})", name(&k.column.text)));
                        }
                        ordered.push(if k.descending {
                            format!("desc({})", name(&k.column.text))
                        } else {
                            name(&k.column.text)
                        });
                    }
                    format!("arrange({})", ordered.join(", "))
                }

                Step::AddRows { other, .. } => format!("bind_rows({})", other.text),

                // **The one place tidyr is shorter than the grammar**, and it
                // is worth showing for that reason alone: `complete` is one
                // call and this verb is one word, so the reading aid here is
                // the name rather than the shape.
                //
                // `by` is where they part. tidyr has no argument for it and
                // reads the grouping off the frame, so a grouped completion is
                // three calls with a state change in the middle — set the
                // grouping, complete, put it back. That `ungroup` is not
                // decoration: a frame left grouped changes what every later
                // verb does, which is the class of bug the grammar's `by =`
                // exists to make impossible.
                // **Each column's present values, named rather than left to
                // `complete`**, because `complete(region)` crosses `NA` as if it
                // were a region. A missing value is not a category, so it makes
                // no combinations; the rows that hold one are kept as they are,
                // which `complete` does with its own values too.
                Step::AddCombinations { names, by, .. } => {
                    let crossed: Vec<String> = names
                        .iter()
                        .map(|n| {
                            let column = name(&n.text);
                            format!("{column} = unique({column}[!is.na({column})])")
                        })
                        .collect();
                    let mut complete = format!("complete({})", crossed.join(", "));
                    if !by.is_empty() {
                        let groups: Vec<String> = by.iter().map(|n| name(&n.text)).collect();
                        complete = format!("group_by({}) |>\n  {complete} |>\n  ungroup()", groups.join(", "));
                    }
                    let keys: Vec<Name> = by.iter().chain(names).cloned().collect();
                    let held = entering[i].names();
                    if super::keys_moved(plan, i, &keys, &held) {
                        let order: Vec<String> = held.iter().map(|n| name(n)).collect();
                        complete = format!("{complete} |>\n  select({})", order.join(", "));
                    }
                    complete
                }

                Step::DropDuplicates { .. } => "distinct()".to_string(),

                Step::Rename { values, .. } => {
                    let pairs: Vec<String> = values
                        .iter()
                        .map(|v| match &v.value {
                            Expr::Column(from) => format!("{} = {}", name(&v.name.text), name(&from.text)),
                            other => format!("{} = {}", name(&v.name.text), expr(other)),
                        })
                        .collect();
                    format!("rename({})", pairs.join(", "))
                }

                Step::DropMissing { names, .. } => {
                    if names.is_empty() {
                        "drop_na()".to_string()
                    } else {
                        let listed: Vec<String> =
                            names.iter().map(|n| n.text.clone()).collect();
                        format!("drop_na({})", listed.join(", "))
                    }
                }

                Step::FillMissing { values, .. } => {
                    let pairs: Vec<String> = values
                        .iter()
                        .map(|v| {
                            format!(
                                "{} = coalesce({}, {})",
                                name(&v.name.text),
                                name(&v.name.text),
                                expr(&v.value)
                            )
                        })
                        .collect();
                    format!("mutate({})", pairs.join(", "))
                }

                // **The two reshaping verbs are where this backend earns its
                // keep as a reading aid.** One clause here becomes a small
                // family of coupled arguments over there, and seeing the two
                // side by side is the clearest statement of what the grammar
                // bought. Where a pattern has more than one separator, tidyr's
                // own answer is a regex, so that is what gets written.
                Step::Lengthen { names, all_but, name: pattern, value, resolved, .. } => {
                    let listed: Vec<String> = names.iter().map(|n| name(&n.text)).collect();
                    let cols = if *all_but {
                        format!("!c({})", listed.join(", "))
                    } else {
                        format!("c({})", listed.join(", "))
                    };
                    let mut args = vec![format!("cols = {cols}")];

                    let pieces: Vec<String> = pattern
                        .parts
                        .iter()
                        .map(|p| match p {
                            PatternPart::Named(n) => text(n),
                            PatternPart::Value => text(".value"),
                        })
                        .collect();
                    if pieces.len() == 1 {
                        args.push(format!("names_to = {}", pieces[0]));
                    } else {
                        args.push(format!("names_to = c({})", pieces.join(", ")));
                        let between = &pattern.literals[1..pattern.literals.len() - 1];
                        if between.iter().all(|s| s == &between[0]) {
                            args.push(format!("names_sep = {}", text(&between[0])));
                        } else {
                            args.push(format!(
                                "names_pattern = {}",
                                text(&regex_for(pattern))
                            ));
                        }
                    }
                    // `.value` names the value columns from the data, so there
                    // is nothing left for `values_to` to say.
                    if !pattern.has_value() {
                        let held = value
                            .as_ref()
                            .map(|v| v.text.clone())
                            .or_else(|| {
                                resolved.as_ref().and_then(|r| r.value_columns.first().cloned())
                            })
                            .unwrap_or_else(|| "value".into());
                        args.push(format!("values_to = {}", text(&held)));
                    }
                    format!("pivot_longer({})", args.join(", "))
                }

                Step::Widen { name: pattern, value, by, missing, giving, .. } => {
                    let mut args = Vec::new();
                    if !by.is_empty() {
                        args.push(format!("id_cols = {}", columns(by)));
                    }
                    let pieces: Vec<String> = pattern
                        .named_parts()
                        .into_iter()
                        .map(name)
                        .collect();
                    args.push(if pieces.len() == 1 {
                        format!("names_from = {}", pieces[0])
                    } else {
                        format!("names_from = c({})", pieces.join(", "))
                    });
                    // **A name's own text is kept round its columns**
                    // (2026-12-06): `"wk{week}"` was written as `names_from =
                    // week` alone and named its columns `1` and `2`, and a name
                    // in parts kept only the text between them, so `"x{a}_{b}"`
                    // lost its `x`. `names_sep` says the pattern only where
                    // nothing stands outside the parts.
                    //
                    // **A number names its column whole, by `to_text`'s rule**
                    // (2026-12-06): tidyr writes a name with R's own
                    // `as.character`, which writes 100000 as `1e+05`, where
                    // the query names it `wk100000`. So a part holding a
                    // number is written out in the glue, and `names_from`
                    // still hands tidyr the number, which `names_sort` sorts
                    // as one.
                    let ends = &pattern.literals[..];
                    let outside = !ends[0].is_empty() || !ends[ends.len() - 1].is_empty();
                    let between = &pattern.literals[1..pattern.literals.len() - 1];
                    // **A truth is written out the same way** (2026-12-06):
                    // tidyr named its columns `TRUE` and `FALSE`, where the
                    // query writes `true` and `false`.
                    let numbered = pattern.named_parts().iter().any(|p| holds_number(p) || holds_truth(p));
                    if numbered {
                        args.push(format!("names_glue = {}", text(&glue_for(pattern))));
                    } else if pieces.len() > 1 && !outside && between.iter().all(|s| s == &between[0]) {
                        args.push(format!("names_sep = {}", text(&between[0])));
                    } else if pieces.len() > 1 || outside {
                        args.push(format!("names_glue = {}", text(&glue_for(pattern))));
                    }
                    // An aggregate in `value` is what answers "two rows want one
                    // cell", and over here that is a separate argument holding a
                    // separate function.
                    //
                    // **`values_fn` is the word's own spelling, as a function of
                    // the cell's values.** A bare `mean` or `sum` there answers
                    // NA for a cell holding one hole, where every aggregate the
                    // grammar has skips it.
                    //
                    // **`row_count()` names no column and `pivot_wider` must be
                    // given one**, so it counts the rows of the first name
                    // column, which every row in a cell has. And the cell
                    // stands in for the first argument only: `join_rows` keeps
                    // the reader's separator, which a cell written as
                    // `values_from` alone had dropped.
                    //
                    // **A computed cell is worked out first**, with `summarise`,
                    // one row per cell, and `pivot_wider` is handed the column
                    // that makes: `values_from` takes a column's name, and
                    // `value total([revenue] - [cost])` had been written there
                    // whole.
                    let named = pattern.named_parts();
                    let computed = super::computed_cell(value);
                    let mut first = None;
                    if computed {
                        let index = super::cell_index(&named, by, value, entering.get(i));
                        let mut grouped: Vec<String> = index.clone();
                        grouped.extend(named.iter().map(|p| p.to_string()));
                        let held = super::cell_column(&grouped);
                        // A cell that is not an aggregate is one row's value,
                        // which the query refuses to choose between.
                        let cell = match value {
                            Expr::Call { name: fname, .. } if crate::vocabulary::is_aggregate(fname) => expr(value),
                            _ => format!("first({})", expr(value)),
                        };
                        let by_text = if grouped.len() == 1 {
                            name(&grouped[0])
                        } else {
                            format!("c({})", grouped.iter().map(|c| name(c)).collect::<Vec<_>>().join(", "))
                        };
                        first = Some(format!("summarise({} = {cell}, .by = {by_text})", name(&held)));
                        args.push(format!("values_from = {}", name(&held)));
                    } else {
                        match aggregate_of(value) {
                            Some(("row_count", _)) => {
                                args.push(format!("values_from = {}", pieces[0]));
                                args.push("values_fn = length".to_string());
                            }
                            Some((fname, given)) => {
                                let mut with = given.clone();
                                with[0] = Expr::Column(Name {
                                    text: "x".to_string(),
                                    span: crate::plan::Span::new(0, 0),
                                });
                                // The cell's values are `x`, which the step's
                                // columns do not name, so a truth's kind is
                                // read from the column the cell holds.
                                let body = match fname {
                                    "smallest" | "largest" => extreme(fname, "x", given.first()),
                                    _ => call(fname, &with),
                                };
                                args.push(format!("values_from = {}", expr(&given[0])));
                                args.push(format!("values_fn = \\(x) {body}"));
                            }
                            None => args.push(format!("values_from = {}", expr(value))),
                        }
                    }
                    // A count of nothing is 0, which is what the query answers
                    // for a combination the table never had, so a count fills
                    // its empty cells with that rather than with `missing`,
                    // which the query never needs it for.
                    let counts = matches!(value, Expr::Call { name: fname, .. } if fname == "unique_count" || fname == "row_count");
                    if counts {
                        args.push("values_fill = 0".to_string());
                    }
                    // **`missing` fills every empty cell of the new columns,
                    // after the pivot** (2026-12-06). `values_fill` fills only a
                    // cell no row reached, so a cell whose rows held nothing,
                    // a total of holes or a `first` that met one, stayed `NA`
                    // where the query writes the filler. The new columns are
                    // the ones `giving` lists, which `missing` always has, so
                    // nothing else on the row is touched.
                    let filled = missing.as_ref().filter(|_| !counts).map(|filler| {
                        let listed: Vec<String> = giving.iter().map(|n| name(&n.text)).collect();
                        let listed = if listed.len() == 1 { listed[0].clone() } else { format!("c({})", listed.join(", ")) };
                        format!("mutate(across({listed}, \\(x) coalesce(x, {})))", expr(filler))
                    });
                    // **Without `giving`, the new columns come in the order
                    // the query gives them, which is sorted**; `pivot_wider`
                    // keeps the order it first meets them in.
                    if giving.is_empty() {
                        args.push("names_sort = TRUE".to_string());
                    }
                    let mut wide = format!("pivot_wider({})", args.join(", "));
                    if let Some(first) = first {
                        wide = format!("{first} |>\n  {wide}");
                    }
                    if let Some(filled) = filled {
                        wide = format!("{wide} |>\n  {filled}");
                    }
                    // **And then the column order `giving` sets.** The query writes the
                    // grouping columns and then the listed ones in that order;
                    // this one met them sorted, or in the order the data held
                    // them, so the printed answer agreed with the query only
                    // when the data happened to fall in `giving`'s order.
                    if giving.is_empty() {
                        wide
                    } else {
                        let order: Vec<String> =
                            by.iter().chain(giving.iter()).map(|n| name(&n.text)).collect();
                        format!("{wide} |>\n  select({})", order.join(", "))
                    }
                }

                Step::Join { other, by, unmatched, .. } => {
                    let verb = match unmatched {
                        Unmatched::This => "left_join",
                        Unmatched::None => "inner_join",
                        Unmatched::Both => "full_join",
                    };
                    // **`na_matches = "never"`, because dplyr's default joins a
                    // missing key to a missing key** and every engine the
                    // sentence runs on does not: a missing value equals
                    // nothing, itself included. The filtering joins above say
                    // the same.
                    format!(
                        "{verb}({}, by = join_by({}), na_matches = \"never\")",
                        other.text,
                        join_by(by)
                    )
                }
                // dplyr names both ends, so this is the one target where the
                // grammar's pair maps onto a pair rather than onto a mechanism.
                // Several keys may run in two directions, which one `slice_min`
                // cannot say of text, so the rows are counted where they stand:
                // [`super::level_on`].
                Step::Take { count, by, last, ties, .. } if *ties && last_sort(plan, i).is_some_and(|keys| keys.len() > 1) => {
                    let sorted = last_sort(plan, i).expect("ties are only reached after a sort");
                    let place = name(&super::fresh("place", &entering[i].names()));
                    let within = if by.is_empty() { String::new() } else { format!(", .by = {}", columns(by)) };
                    let counted = if *last { "rev(row_number())" } else { "row_number()" };
                    let taken = format!(
                        "mutate({place} = {counted}{within}) |>\n  mutate({place} = min({place}), .by = {}) |>\n  filter({place} <= {count}) |>\n  select(-{place})",
                        columns(&super::level_on(by, sorted))
                    );
                    if numbered.settles(i) {
                        taken
                    } else {
                        format!("{taken} |>\n  {}", restored(sorted, holes_sorted_first(plan, i), by, &entering[i]))
                    }
                }

                Step::Take { count, by, last, ties, .. } if *ties => {
                    // **dplyr is the one target with a word for this**, which
                    // is why the rendering changes shape rather than gaining a
                    // clause: `slice_min`/`slice_max` take `with_ties`, and
                    // `slice_head` does not have it at all. Which of the two is
                    // right follows from the sort's own direction, since "the
                    // first three with ties" is "the three smallest" when the
                    // sort ascends and "the three largest" when it descends.
                    let sorted = last_sort(plan, i)
                        .expect("ties are only reached after a sort");
                    let first = &sorted[0];
                    let descending = first.descending != *last;
                    let verb = if descending { "slice_max" } else { "slice_min" };
                    // **Where the sort put the holes at the end being taken**,
                    // `missing first`, or `take_last` reading back to them, they
                    // are ordered by a flag first: `slice_min` and `slice_max`
                    // both leave a missing value for last, which no cut reaches.
                    let column = name(&first.column.text);
                    let holes_first = plan.steps[..i]
                        .iter()
                        .rev()
                        .find_map(|step| match step {
                            Step::Sort { missing_first, .. } => Some(*missing_first),
                            _ => None,
                        })
                        .unwrap_or(false)
                        != *last;
                    let order = if !holes_first {
                        column
                    } else if descending {
                        format!("tibble(is.na({column}), {column})")
                    } else {
                        format!("tibble(!is.na({column}), {column})")
                    };
                    let mut args = vec![
                        format!("order_by = {order}"),
                        format!("n = {count}"),
                        "with_ties = TRUE".to_string(),
                    ];
                    if !by.is_empty() {
                        args.push(format!("by = {}", columns(by)));
                    }
                    // Where a step before or after reads the order too, the
                    // rows go back to the places they had (2026-12-22): said
                    // again by every column, rows tied on the sort's keys took
                    // a second order.
                    if numbered.settles(i) {
                        let place = name(&super::fresh("place", &entering[i].names()));
                        format!(
                            "mutate({place} = row_number()) |>\n  {verb}({}) |>\n  arrange({place}) |>\n  select(-{place})",
                            args.join(", ")
                        )
                    } else {
                    // `slice_max` hands its rows back largest first, whatever
                    // the sort said, so the order is said again.
                    format!(
                        "{verb}({}) |>\n  {}",
                        args.join(", "),
                        restored(sorted, holes_sorted_first(plan, i), by, &entering[i])
                    )
                    }
                }

                // **`slice_head` hands a table back group by group, and
                // `filter` leaves every row where it is**, which is what a
                // step before or after that reads the order too needs
                // (2026-12-22). `head` and `tail` move nothing.
                Step::Take { count, by, last, .. } if numbered.settles(i) => {
                    let groups: Vec<String> = by.iter().map(|n| name(&n.text)).collect();
                    match (by.is_empty(), *last) {
                        (true, true) => format!("tail({count})"),
                        (true, false) => format!("head({count})"),
                        (false, true) => format!("filter(row_number() > n() - {count}, .by = c({}))", groups.join(", ")),
                        (false, false) => format!("filter(row_number() <= {count}, .by = c({}))", groups.join(", ")),
                    }
                }

                Step::Take { count, by, last, .. } => {
                    let end = if *last { "tail" } else { "head" };
                    if by.is_empty() {
                        // The far end is restated with the query's tiebreak,
                        // so rows tied at it come back the same way round.
                        match last_sort(plan, i).filter(|_| *last) {
                            Some(keys) => format!(
                                "{end}({count}) |>\n  {}",
                                restored(keys, holes_sorted_first(plan, i), by, &entering[i])
                            ),
                            None => format!("{end}({count})"),
                        }
                    } else {
                        let groups: Vec<String> =
                            by.iter().map(|n| name(&n.text)).collect();
                        let slice = format!("slice_{end}(n = {count}, by = c({}))", groups.join(", "));
                        match last_sort(plan, i) {
                            Some(keys) => format!(
                                "{slice} |>\n  {}",
                                restored(keys, holes_sorted_first(plan, i), by, &entering[i])
                            ),
                            None => slice,
                        }
                    }
                }
            };
            // **The order the query settles, said again.** After a grouped
            // `summarize`, `drop_duplicates`, `lengthen` and a `widen` with a
            // `by`, the query sorts by the columns that identify a row, so the
            // same sentence comes back in the same order everywhere. dplyr
            // keeps the order the rows arrived in instead, so `.by` hands the
            // groups back in the order each was first seen: a `take` after it
            // took a different group from the query's. pandas and polars
            // already restate it. Left out where a `sort` follows at once,
            // because that `sort` is the order then.
            let settled: Vec<String> = match step {
                Step::Summarize { by, .. } | Step::Widen { by, .. } => {
                    by.iter().map(|n| name(&n.text)).collect()
                }
                Step::DropDuplicates { .. } => entering
                    .get(i)
                    .map(|s| s.columns.iter().map(|(c, _)| name(c)).collect())
                    .unwrap_or_default(),
                Step::Lengthen { resolved: Some(shape), .. } => shape
                    .keep
                    .iter()
                    .chain(shape.name_columns.iter())
                    .chain(shape.value_columns.iter())
                    .map(|c| name(c))
                    .collect(),
                _ => Vec::new(),
            };
            let sorted_next = matches!(plan.steps.get(i + 1), Some(Step::Sort { .. }));
            let call = if settled.is_empty() || sorted_next {
                call
            } else {
                format!("{call} |>\n  arrange({})", settled.join(", "))
            };
            lines.push(format!("  {call}"));
        }

        super::writing(plan, entering, None);
        lines.join(" |>\n")
    }
}

/// A pattern as tidyr's `names_pattern`, which is a regex.
///
/// **Only reached where the separators differ**, since `names_sep` covers the
/// rest. It is worth seeing: the moment a name has two different separators in
/// it, tidyr's answer stops being readable, and this is the backend that shows
/// the reader what they are not having to write (§14.1).
fn regex_for(pattern: &Pattern) -> String {
    let escape = |s: &str| {
        s.chars()
            .map(|c| {
                if "\\^$.|?*+()[]{}".contains(c) {
                    format!("\\{c}")
                } else {
                    c.to_string()
                }
            })
            .collect::<String>()
    };
    let mut out = format!("^{}", escape(&pattern.literals[0]));
    for i in 0..pattern.parts.len() {
        out.push_str("(.+)");
        out.push_str(&escape(&pattern.literals[i + 1]));
    }
    out.push('$');
    out
}

/// A pattern as tidyr's `names_glue`, which spells pieces the same way.
fn glue_for(pattern: &Pattern) -> String {
    // Each part as R names it, so a column that is not a bare R name is
    // backticked inside its braces, which is where glue reads R code. A
    // literal cannot hold a brace: the pattern refuses one.
    //
    // **A part holding a number is written whole, by `to_text`'s rule**
    // (2026-12-06), where glue alone writes 100000 as `1e+05`. It is base R's
    // `ifelse` and not dplyr's `if_else`, because glue reads the braces in
    // tidyr's own scope, where `if_else` is not found unless dplyr is attached;
    // and its text is in single quotes, because the braces sit inside a string
    // in double ones.
    //
    // **`sprintf` is handed a double** (2026-12-06), as `to_text` is: bit64's
    // whole numbers wrote every name as `wk0`, and tidyr stopped on names that
    // were not unique. **A truth is written `true` or `false`** the same day,
    // as the query names its columns, where glue wrote R's `TRUE`.
    let mut out = String::new();
    for (i, part) in pattern.named_parts().iter().enumerate() {
        out.push_str(&pattern.literals[i]);
        let n = name(part);
        if holds_number(part) {
            out.push_str(&format!(
                "{{ifelse({n} == floor({n}) & abs({n}) < 1e15, sprintf('%.0f', as.double({n})), as.character({n}))}}"
            ));
        } else if holds_truth(part) {
            out.push_str(&format!("{{ifelse({n}, 'true', 'false')}}"));
        } else {
            out.push_str(&format!("{{{n}}}"));
        }
    }
    out.push_str(pattern.literals.last().map(String::as_str).unwrap_or(""));
    out
}

/// The aggregate wrapping a single column, where there is one.
///
/// `value average([answer])` is one clause here and two arguments there, so the
/// two halves have to come apart again to be written out.
fn aggregate_of(value: &Expr) -> Option<(&str, Vec<Expr>)> {
    match value {
        Expr::Call { name: fname, args, .. } if crate::vocabulary::is_aggregate(fname) => {
            Some((fname.as_str(), args.clone()))
        }
        _ => None,
    }
}

/// Whether the step being written receives `column` holding numbers.
fn holds_number(column: &str) -> bool {
    super::holds_number(&Expr::Column(Name { text: column.to_string(), span: Span::new(0, 0) }))
}

/// Whether the step being written receives `column` holding truths.
fn holds_truth(column: &str) -> bool {
    super::holds_truth(&Expr::Column(Name { text: column.to_string(), span: Span::new(0, 0) }))
}

/// A column, bare where R allows it and in backticks where it does not.
fn name(text: &str) -> String {
    let bare = !text.is_empty()
        && text.chars().next().is_some_and(|c| c.is_alphabetic())
        && text.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.');
    if bare {
        text.to_string()
    } else {
        format!("`{}`", text.replace('`', "\\`"))
    }
}

fn columns(names: &[Name]) -> String {
    if names.len() == 1 {
        name(&names[0].text)
    } else {
        format!(
            "c({})",
            names.iter().map(|n| name(&n.text)).collect::<Vec<_>>().join(", ")
        )
    }
}

fn text(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

/// A value an operator stands round, with a guard held in parentheses.
///
/// **R binds every operator after an `if … else` to its `else`** (round 13):
/// `total([revenue]) > 200` printed as `if (…) … else sum(…) > 200` compared
/// only where there was a total, so where a group had nothing the answer was
/// the bare hole, a number where god answers a truth, and a `when`, a `not`
/// or an `in` round it would not run. A function's argument ends at its `,`,
/// so it needs none.
fn operand(e: &Expr) -> String {
    let written = expr(e);
    // **`not` of a `not` is held apart too** (2026-12-21): `!!x` is not R's
    // `!` twice inside a dplyr verb but rlang's own mark for a value from
    // outside the table, so `keep where not (not [ok])` was "object 'ok' not
    // found".
    if written.starts_with("if (") || written.starts_with('!') {
        format!("({written})")
    } else {
        written
    }
}

fn expr(e: &Expr) -> String {
    match e {
        Expr::Column(n) => name(&n.text),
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
        Expr::Truth { value, .. } => if *value { "TRUE" } else { "FALSE" }.to_string(),
        Expr::Missing { .. } => "NA".to_string(),

        Expr::Arithmetic { op: Arith::Divide, left, right, .. } => {
            format!("({} / {})", operand(left), divided_by(right))
        }
        Expr::Arithmetic { op, left, right, .. } => {
            format!("({} {} {})", operand(left), op, operand(right))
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
            format!("({} {symbol} {})", operand(left), operand(right))
        }
        Expr::Logic { op, left, right, .. } => {
            let symbol = match op {
                Logic::And => "&",
                Logic::Or => "|",
            };
            format!("({} {symbol} {})", operand(left), operand(right))
        }
        Expr::Not { inner, .. } => format!("!{}", operand(inner)),
        // **`%in%` answers FALSE for a missing value**, where every engine the
        // sentence runs on answers that it does not know: `NOT IN` keeps no
        // hole, and a membership kept as a value is missing there. So the hole
        // is said out loud, and `!` then reasons about it the way SQL does.
        Expr::In { left, set, negated, .. } => {
            let values: Vec<String> = set.iter().map(expr).collect();
            let test = format!(
                "if_else(is.na({0}), NA, {0} %in% c({1}))",
                operand(left),
                values.join(", ")
            );
            if *negated {
                format!("!{test}")
            } else {
                test
            }
        }
        Expr::IsMissing { inner, negated, .. } => {
            let test = format!("is.na({})", expr(inner));
            if *negated {
                format!("!{test}")
            } else {
                test
            }
        }
        // Unreachable in a checked plan: `matching` may only stand as a whole
        // `keep` condition, and the step above renders that case as the verb
        // dplyr actually has.
        Expr::Matching { other, .. } => format!("semi_join({})", other.text),
        // **A quantified condition never reaches a backend**, because the
        // checker expands it into ordinary conditions before anything renders
        // (§13.11's move, for a question). It is written out in the grammar's
        // own words rather than panicking, so that the drawing of a sentence
        // that did *not* check still has something to show.
        Expr::Quantified { every, .. } => {
            format!("# {} of the matched columns", if *every { "every" } else { "any" })
        }

        // dplyr calls competition ranking `min_rank`, which names the
        // implementation rather than the idea. `desc()` is its own word for a
        // reversed ordering, and is the same one `arrange` takes.
        Expr::Window { kind, key, .. } => match (kind, key) {
            (Window::Rank, Some(k)) if k.descending => {
                format!("min_rank(desc({}))", name(&k.column.text))
            }
            (Window::Rank, Some(k)) => format!("min_rank({})", name(&k.column.text)),
            (Window::Rank, None) => "min_rank()".to_string(),
            (Window::RowNumber, _) => "row_number()".to_string(),
        },
        // base R, so the printed pipeline needs nothing installed beyond dplyr
        // itself. `fixed = TRUE` because the value is text a person typed, not
        // a regular expression.
        Expr::TextTest { op, left, value, .. } => match op {
            TextOp::Starts => format!("startsWith({}, {})", expr(left), expr(value)),
            TextOp::Ends => format!("endsWith({}, {})", expr(left), expr(value)),
            // `str_detect` rather than `grepl`, which answers FALSE for a
            // missing value, so `!grepl(...)` kept every hole. `startsWith` and
            // `endsWith` already answer NA, like the query.
            TextOp::Contains => format!(
                "stringr::str_detect({}, stringr::fixed({}))",
                expr(left),
                expr(value)
            ),
        },
        Expr::ColumnValue { .. } => "value".to_string(),
        Expr::ColumnKind { .. } => "kind".to_string(),
        // dplyr spells the arms with a formula, which is the shape god could
        // not borrow: `~` has no Python equivalent, and a form only one host can
        // write is not a form. This is what it looks like over there.
        //
        // **A question that is one value, beside an answer read from the row,
        // is spread to the rows first** (round 17). dplyr 1.2.0 deprecated
        // `case_when()` with a size-1 left side and a longer right side, and
        // warns in the reader's session: `when(total([revenue]) > 1000,
        // [revenue], otherwise 0)` and corpus 160's `when(no, …)` both met
        // it. `rep_len(…, n())` is the question once a row, in a group or the
        // whole table, which is what the query asks; where every answer is
        // one value too, `case_when` is one value and is left alone, so a
        // `summarize` keeps one row.
        Expr::When { arms, otherwise, .. } => {
            let answers_read_a_row = arms.iter().map(|(_, value)| value).chain(otherwise.as_deref()).any(|v| !one_value(v));
            let mut parts: Vec<String> = arms
                .iter()
                .map(|(test, value)| {
                    if answers_read_a_row && one_value(test) {
                        format!("rep_len({}, n()) ~ {}", expr(test), operand(value))
                    } else {
                        format!("{} ~ {}", operand(test), operand(value))
                    }
                })
                .collect();
            if let Some(fallback) = otherwise {
                parts.push(format!(".default = {}", expr(fallback)));
            }
            format!("case_when({})", parts.join(", "))
        }
        Expr::ColumnName { .. } => "name".to_string(),
        Expr::Call { name: fname, args, .. } => call(fname, args),

        // dplyr 1.2.0's own lookup — it deprecated `case_match` in this
        // word's favour the same release, and a printing backend does not
        // hand a reader a deprecation warning. `from` and `to` are parallel
        // vectors, which is dplyr's idiom to spell even though the grammar
        // refused the shape for its own sentence; `default` is the
        // `otherwise`, always written because the sentence always carries
        // one.
        Expr::Lookup { subject, pairs, otherwise, .. } => {
            let froms: Vec<String> = pairs.iter().map(|(from, _)| expr(from)).collect();
            let tos: Vec<String> = pairs.iter().map(|(_, to)| expr(to)).collect();
            format!(
                "recode_values({}, from = c({}), to = c({}), default = {})",
                expr(subject),
                froms.join(", "),
                tos.join(", "),
                expr(otherwise)
            )
        }

        // base R reads across a row by itself, and its sum of no values is 0,
        // so a row with none is asked about first. `pmax` answers `NA` there.
        Expr::AcrossRow { agg, parts, .. } => {
            let parts = parts.iter().map(expr).collect::<Vec<_>>().join(", ");
            match agg.as_str() {
                "average" => format!("rowMeans(cbind({parts}), na.rm = TRUE)"),
                "largest" => format!("pmax({parts}, na.rm = TRUE)"),
                "smallest" => format!("pmin({parts}, na.rm = TRUE)"),
                _ => format!("if_else(is.na(coalesce({parts})), NA, rowSums(cbind({parts}), na.rm = TRUE))"),
            }
        }

        // **slider, which is the tidyverse's own rolling.** Base R has no
        // readable spelling for a moving window — `stats::filter` reads as
        // nothing and handles one aggregate — and this backend already writes
        // `vctrs::` and `stringr::` by name for the same reason: recognized
        // beats minimal. `.complete = TRUE` is the full-window rule the
        // grammar names — `NA` until the window holds n rows — and the plain
        // R function inside (no `na.rm`) is what makes a missing value in a
        // full window answer missing, the way every engine here answers it.
        Expr::Rolling { agg, args, count, .. } => {
            // `quantile` stops at a hole where the others answer one.
            let percentile = format!("~ if (anyNA(.x)) NA else quantile(.x, {}, names = FALSE)", super::out_of_one(args.get(1)));
            let rfun = match agg.as_str() {
                "percentile" => percentile.as_str(),
                "total" => "sum",
                "average" => "mean",
                "median" => "median",
                "smallest" => "min",
                "largest" => "max",
                "standard_deviation" => "sd",
                other => unreachable!("`{other}` reached the dplyr backend inside `rolling`"),
            };
            let n = match count.as_ref() {
                Expr::Whole { value, .. } => *value,
                _ => unreachable!("the checker admits only a written whole number"),
            };
            format!(
                "slider::slide_dbl({}, {rfun}, .before = {}, .complete = TRUE)",
                expr(&args[0]),
                n - 1
            )
        }
    }
}

/// The inside of dplyr's `join_by()`, for a join or for a filtering one.
///
/// **This is the one target where the grammar's `is` maps onto a word rather
/// than onto a mechanism.** `join_by` already spells both shapes — a bare name
/// where both tables agree, `customer_id == id` where they do not — and it
/// writes the sides in the order god writes them, so the pair goes across
/// unchanged.
/// **The order the query hands a grouped or tied `take` back in**: the
/// sort's keys, then the groups, then every other column, ascending with a
/// missing value last. The query has broken ties that way since finding 11 was
/// fixed, so two rows tied on the sort's keys come back the same way round
/// everywhere; restating the keys alone left them in this library's order, and
/// on a table with holes, where a missing key ties with a missing key, that
/// differed. Found 2026-10-01, when the parity harness began comparing order.
fn restored(keys: &[SortKey], missing_first: bool, by: &[Name], entering: &Schema) -> String {
    let mut written: Vec<String> = Vec::new();
    for k in keys {
        let column = name(&k.column.text);
        if missing_first {
            written.push(format!("!is.na({column})"));
        }
        written.push(if k.descending { format!("desc({column})") } else { column });
    }
    let mut rest: Vec<String> = by.iter().map(|n| n.text.clone()).collect();
    for (c, _) in &entering.columns {
        if !rest.contains(c) {
            rest.push(c.clone());
        }
    }
    for c in rest {
        if !keys.iter().any(|k| k.column.text == c) {
            written.push(name(&c));
        }
    }
    format!("arrange({})", written.join(", "))
}

/// Where the most recent `sort` before this step put its missing values.
fn holes_sorted_first(plan: &Plan, before: usize) -> bool {
    plan.steps[..before]
        .iter()
        .rev()
        .find_map(|step| match step {
            Step::Sort { missing_first, .. } => Some(*missing_first),
            _ => None,
        })
        .unwrap_or(false)
}

/// The keys of the most recent `sort` before this step, which is what "first"
/// and "tied" both mean here.
fn last_sort(plan: &Plan, before: usize) -> Option<&[SortKey]> {
    plan.steps[..before].iter().rev().find_map(|step| match step {
        Step::Sort { keys, .. } => Some(keys.as_slice()),
        _ => None,
    })
}

fn join_by(keys: &[JoinKey]) -> String {
    keys.iter()
        .map(|k| {
            if k.is_same() {
                name(&k.this.text)
            } else {
                format!("{} == {}", name(&k.this.text), name(&k.other.text))
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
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

/// A divisor, missing where it is 0: `na_if` is dplyr's own word for that.
fn divided_by(e: &Expr) -> String {
    match super::divisor(e) {
        super::Divisor::Safe => operand(e),
        super::Divisor::Nought => "NA_real_".to_string(),
        super::Divisor::Read => format!("na_if({}, 0)", expr(e)),
    }
}

/// `smallest` and `largest`, asked only where there is a value.
///
/// **A truth's are `all` and `any`**, because R's `min` and `max` of one are
/// the numbers 0 and 1: `smallest([b])` came back `1` and `0` where the query
/// answers `true` and `false`.
///
/// **A text's are the ends of a sort by bytes** (2026-12-21), because R's
/// `min` and `max` compare text by the reader's locale: `largest` of `none` and
/// `Widget` is `none` in the query and in every other library, and was `Widget`
/// here. `sort` drops the holes, and `first` or `last` of nothing is missing.
fn extreme(fname: &str, x: &str, of: Option<&Expr>) -> String {
    if of.is_some_and(super::holds_text) {
        let end = if fname == "smallest" { "first" } else { "last" };
        return format!("{end}(sort({x}, method = \"radix\"))");
    }
    let f = match (fname, of.is_some_and(super::holds_truth)) {
        ("smallest", false) => "min",
        ("smallest", true) => "all",
        (_, false) => "max",
        (_, true) => "any",
    };
    format!("if (all(is.na({x}))) {x}[NA_integer_] else {f}({x}, na.rm = TRUE)")
}

/// How dplyr spells each of the grammar's functions.
///
/// The aggregations take `na.rm = TRUE`, which is a decision rather than a
/// convenience: the grammar's `total` is the total of the values that are there,
/// and R's `sum` of a vector holding one missing value is missing. Writing it out
/// here keeps the printed code doing what the sentence said.
/// **A written subject is one value per row where a later place reads a
/// row** (round 16). `split_text("West-Widget", [region], [n])` looped once,
/// over `seq_along` of one value, and `mutate` copied the first row's answer
/// to every row; dplyr's own `between` takes its ends at the subject's size,
/// and `between(150, cost, u)` could not recycle `left` to size 1. Where every
/// place is written, the one value is the answer for every row already.
fn subject_per_row(args: &[Expr]) -> String {
    let subject = args.first().map(expr).unwrap_or_default();
    if args.first().is_some_and(super::reads_no_row) && !args.iter().all(super::reads_no_row) {
        format!("rep_len({subject}, n())")
    } else {
        subject
    }
}


/// Whether a value is one for the whole table or group: it reads no row
/// outside a group's answer, and no place along the rows.
fn one_value(e: &Expr) -> bool {
    let mut along = false;
    e.walk(&mut |x| {
        along |= matches!(x, Expr::Window { .. } | Expr::Rolling { .. } | Expr::ColumnValue { .. } | Expr::ColumnName { .. } | Expr::ColumnKind { .. })
            || matches!(x, Expr::Call { name, .. } if crate::vocabulary::is_window(name));
    });
    !along && crate::check::read_from_one_row(e).is_none()
}
fn call(fname: &str, args: &[Expr]) -> String {
    // **An aggregate of a value that reads no row is worked out over the
    // rows** (2026-11-13). The query's `sum(2)`
    // adds 2 for every row of the group, and R's `sum(2)` is 2, so `total(2)`
    // was 2 a group where god answered 6 and 8, and `standard_deviation(2)`
    // missing where it answered 0, without a word. The value is made one per
    // row first, as a column is.
    let per_row = crate::vocabulary::is_aggregate(fname) && args.first().is_some_and(super::reads_no_row);
    let arg = |i: usize| match args.get(i) {
        Some(a) if i == 0 && per_row => format!("rep({}, n())", expr(a)),
        Some(a) => expr(a),
        None => String::new(),
    };
    match fname {
        // **Three answer something for nothing, and the grammar answers
        // missing.** R's `sum` of no values is 0, and its `min` and `max` are
        // `Inf` and `-Inf` with a warning, so each is asked only where there
        // is a value. `mean` of nothing is `NaN`, which R already treats as
        // missing; `median` and `sd` answer `NA` on their own.
        //
        // **The missing answer is the column's own kind**, `x[NA_integer_]`.
        // A bare `NA` is R's logical one, so a total over no rows came back a
        // column of truths where the query's is a number, and a date's
        // `smallest` would have been one too.
        // `operand` holds the guard in parentheses wherever an operator
        // stands round it.
        "total" => format!("if (all(is.na({0}))) {0}[NA_integer_] else sum({0}, na.rm = TRUE)", arg(0)),
        "average" => format!("mean({}, na.rm = TRUE)", arg(0)),
        "median" => format!("median({}, na.rm = TRUE)", arg(0)),
        "percentile" => format!("quantile({}, {}, na.rm = TRUE, names = FALSE)", arg(0), super::out_of_one(args.get(1))),
        "smallest" | "largest" => extreme(fname, &arg(0), args.first()),
        // R's own `sd` is the sample deviation, which is what the grammar's
        // word means — measured against all five engines rather than assumed.
        "standard_deviation" => format!("sd({}, na.rm = TRUE)", arg(0)),
        "first" => format!("first({})", arg(0)),
        "last" => format!("last({})", arg(0)),
        // `n_distinct` counts `NA` as one more value unless told otherwise.
        "unique_count" => format!("n_distinct({}, na.rm = TRUE)", arg(0)),
        "row_count" => "n()".to_string(),
        // dplyr borrowed SQL's word for this one, so the translation is the
        // term of art in both directions.
        "first_present" => format!(
            "coalesce({})",
            args.iter().map(expr).collect::<Vec<_>>().join(", ")
        ),
        // **`str_c` rather than `paste0`, and the difference is the whole
        // rule.** `paste0("a", NA)` is the four characters `aNA`, because
        // base R stringifies the missing value; `str_c` returns NA. The grammar
        // says missing anywhere makes the answer missing, so the spelling that
        // says so is the one printed.
        "join_text" => format!(
            "stringr::str_c({})",
            args.iter().map(expr).collect::<Vec<_>>().join(", ")
        ),
        // **`paste` here where `join_text` refused it, and the subsetting is
        // what makes that safe.** Base R stringifies a missing value, so a bare
        // `paste(x, collapse = ", ")` writes the characters `NA` into the middle
        // of the answer — measured, not assumed. This aggregate skips absent
        // values the way every other aggregate does, and `x[!is.na(x)]` is how
        // R says that. `str_c(collapse = )` would propagate instead, which is
        // the other word's rule and not this one's.
        // Nothing to join answers missing, as `total` does: `paste` of no
        // values is an empty text, which is a value. The missing answer is
        // text, as the joined one is.
        // **With no sort, the values in their own order**, which `sort`
        // gives with the holes dropped. `method = "radix"` compares text byte
        // by byte as the query does; R's default follows the locale, and put
        // `a` before `B`.
        "join_rows" if super::in_own_order() => format!(
            "if (all(is.na({0}))) NA_character_ else paste(sort({0}, method = \"radix\"), collapse = {1})",
            arg(0),
            arg(1)
        ),
        "join_rows" => format!(
            "if (all(is.na({0}))) NA_character_ else paste({0}[!is.na({0})], collapse = {1})",
            arg(0),
            arg(1)
        ),
        // lubridate is named explicitly rather than assumed to be attached,
        // because `year` and `month` are not in base R and a reader copying this
        // line needs to know where they come from.
        "year" => format!("lubridate::year({})", arg(0)),
        "month" => format!("lubridate::month({})", arg(0)),
        "day" => format!("lubridate::day({})", arg(0)),
        "hour" => format!("lubridate::hour({})", arg(0)),
        // Monday is 1 here too, which is what `week_start = 1` says.
        "weekday" => format!("lubridate::wday({}, week_start = 1)", arg(0)),
        // `cumsum` down a sorted column is the running total; `lag` and `lead`
        // keep dplyr's own names, which is what a reader over there recognizes
        // even though the grammar refuses those two words for being jargon.
        // **`cumsum` carries a missing value to every row after it**, and the
        // grammar's hole answers missing on its own row and adds nothing to
        // the rest, which is what pandas' and polars' own running sums do.
        "running_total" => format!(
            "if_else(is.na({0}), NA, cumsum(coalesce({0}, 0)))",
            arg(0)
        ),
        // R's `%%` is already floored, which is the convention the grammar
        // names, so this passes straight through.
        "remainder" => format!("({} %% {})", arg(0), divided_by(&args[1])),
        // The everyday arithmetic shelf (2026-11-14). `round_to` is the
        // shared arithmetic, since R's `round` takes a half to the even
        // neighbour. A square root and a logarithm of what has none are
        // missing, and `abs` inside keeps R from warning about the rows
        // `if_else` throws away.
        "round_to" => super::round_to(&arg(0), &args[1], "sign", "floor", "abs"),
        "absolute" => format!("abs({})", arg(0)),
        // **The guard's operand is held in parentheses** (round 18): a
        // group's `total` prints as `if (…) … else sum(…)`, and R reads
        // `if (…) … else sum(…) > 0` with the comparison inside the `else`, so
        // a group with no value at all handed `if_else` an integer `NA` and
        // the program stopped where god answers missing.
        "square_root" => format!("if_else({x} >= 0, sqrt(abs({x})), NA_real_)", x = operand(&args[0])),
        "power" => {
            let under = super::divides(&args[1]);
            if args[1].written_number().is_some_and(|n| n.fract() == 0.0) {
                let of = if under { format!("na_if({}, 0)", arg(0)) } else { format!("({})", arg(0)) };
                format!("{of}^({})", arg(1))
            } else {
                let test = if under { ">" } else { ">=" };
                format!("if_else({x} {test} 0, abs({x})^({n}), NA_real_)", x = operand(&args[0]), n = arg(1))
            }
        }
        "log" => {
            let safe = format!("if_else({x} > 0, {x}, NA_real_)", x = operand(&args[0]));
            match args.get(1).and_then(Expr::written_number) {
                None => format!("log({safe})"),
                Some(b) if b == 10.0 => format!("log10({safe})"),
                Some(b) if b == 2.0 => format!("log2({safe})"),
                Some(_) => format!("log({safe}, {})", arg(1)),
            }
        }
        "days_between" => format!("as.numeric(difftime({}, {}, units = \"days\"))", arg(1), arg(0)),
        "days_after" => format!("({} + floor({}))", arg(0), arg(1)),
        "first_characters" => format!("stringr::str_sub({}, 1, {})", arg(0), arg(1)),
        // `str_sub(x, -0)` is the whole text, so none is asked as none.
        "last_characters" => match args[1].written_whole() {
            Some(0) => format!("stringr::str_sub({}, 1, 0)", arg(0)),
            Some(n) => format!("stringr::str_sub({}, -{n})", arg(0)),
            None => unreachable!("the checker admits only a written whole number"),
        },
        "characters_from" => {
            let start = args[1].written_whole().unwrap_or(1);
            match args.get(2).and_then(Expr::written_whole) {
                Some(count) => format!("stringr::str_sub({}, {start}, {})", arg(0), start + count - 1),
                None => format!("stringr::str_sub({}, {start})", arg(0)),
            }
        }
        "digits_of" => format!(
            "as.numeric(stringr::str_extract(gsub(\",\", \"\", {}, fixed = TRUE), \"[0-9]+([.][0-9]+)?\"))",
            arg(0)
        ),
        // **`vctrs::vec_fill_missing` rather than an idiom.** The base-R
        // spellings for this are all tricks — indexing by a `cummax` of
        // positions, or a `cumsum` of non-missing — and every one of them is
        // unreadable at a glance, which is the thing a printing backend exists
        // to avoid. vctrs is a tidyverse package a dplyr reader already has,
        // and this backend already writes `lubridate::` for the same reason.
        "latest" => format!("vctrs::vec_fill_missing({}, direction = \"down\")", arg(0)),
        "previous" => format!("lag({}{})", arg(0), super::step(args)),
        "following" => format!("lead({}{})", arg(0), super::step(args)),
        "to_number" => format!("as.numeric({})", arg(0)),
        // `as.integer` after the rounding, so the answer prints as a whole
        // number rather than as `7` with a decimal point. The rounding is what
        // decided the value; the cast only settles how it is stored.
        "round_below" => format!("as.integer(floor({}))", arg(0)),
        "round_above" => format!("as.integer(ceiling({}))", arg(0)),
        // **A whole number is written whole**, which is the query's rule, and
        // R's own `as.character` writes 100000 as `1e+05`. `sprintf` writes
        // the digits; anything else is left to `as.character`, which gives a
        // decimal fifteen significant digits where the query gives the
        // shortest that reads back exactly.
        //
        // **`sprintf` is handed a double** (2026-12-06): a DBI connection
        // asked for `bigint = "integer64"` hands back bit64's whole numbers,
        // which are doubles' bits under another class, and `sprintf` read
        // every one of them as 0.
        "to_text" if args.first().is_some_and(super::holds_number) => format!(
            "if_else({0} == floor({0}) & abs({0}) < 1e15, sprintf(\"%.0f\", as.double({0})), as.character({0}))",
            operand(&args[0])
        ),
        // **A truth is written `true` or `false`, as the query writes it**:
        // R's own `as.character` writes `TRUE` (round 13). `if_else` keeps a
        // hole a hole.
        "to_text" if args.first().is_some_and(super::holds_truth) => {
            format!("if_else({}, \"true\", \"false\")", arg(0))
        }
        "to_text" if args.first().is_some_and(super::holds_moment) => format!("format({}, \"%Y-%m-%d %H:%M:%S\")", arg(0)),
        "to_text" => format!("as.character({})", arg(0)),
        // **lubridate's names are the ones an R reader knows for a date
        // written another way round**, and `truncated = 3` lets each value stop
        // at the day or the minute. They read AM and PM, and a `Z`.
        "to_date" | "to_datetime" if args.first().is_some_and(super::holds_text) && (fname == "to_datetime" || args.len() > 1) => {
            let word = match super::date_order(args) {
                None => "ymd_hms",
                Some(super::DateOrder::MonthFirst) => "mdy_hms",
                Some(super::DateOrder::DayFirst) => "dmy_hms",
            };
            let read = format!("lubridate::{word}({}, truncated = 3)", arg(0));
            if fname == "to_date" { format!("as.Date({read})") } else { read }
        }
        "to_datetime" => format!("as.POSIXct({}, tz = \"UTC\")", arg(0)),
        "to_date" => format!("as.Date({})", arg(0)),
        "trim" => format!("trimws({})", arg(0)),
        "characters" => format!("nchar({})", arg(0)),
        // `fixed = TRUE` because the grammar's word looks for text rather than a
        // pattern, and `gsub` would read it as a regular expression otherwise.
        //
        // **A column where a written value usually stands is read row by
        // row** (round 13): `gsub` takes one pattern and one replacement, so
        // handed a column it used the first row's for every row, without a
        // word. stringr's is vectorised over all three.
        "replace_text" if matches!(args.get(1), Some(Expr::Text { .. })) && matches!(args.get(2), Some(Expr::Text { .. })) => {
            format!("gsub({}, {}, {}, fixed = TRUE)", arg(1), arg(2), arg(0))
        }
        // **A hole for the replacement is a hole for the answer**, as in
        // the query (round 14): stringr kept the text where the pattern was
        // not found, so a row with no region answered `Gadget`.
        // **A replacement that reads no row is asked once** (round 15):
        // `if_else` could not recycle the one-row question `is.na(as.character(
        // NA))` to the column's seven, so `to_text(missing)` there would not
        // run at all.
        "replace_text" if args.get(2).is_some_and(|r| !matches!(r, Expr::Text { .. }) && super::reads_no_row(r)) => format!(
            "if (is.na({r})) NA_character_ else stringr::str_replace_all({}, stringr::fixed({}), {r})",
            arg(0),
            arg(1),
            r = arg(2)
        ),
        "replace_text" if !matches!(args.get(2), Some(Expr::Text { .. })) => format!(
            "if_else(is.na({r}), NA_character_, stringr::str_replace_all({}, stringr::fixed({}), {r}))",
            arg(0),
            arg(1),
            r = arg(2)
        ),
        "replace_text" => format!("stringr::str_replace_all({}, stringr::fixed({}), {})", arg(0), arg(1), arg(2)),
        // stringr rather than base, because base R's answer is a list you then
        // have to index, and this backend exists to be recognized rather than to
        // be minimal.
        //
        // **A piece read from a column is asked row by row** (round 13):
        // `str_split_i` takes one piece for every row and refused a column of
        // them. A hole for a piece is a hole for the answer, as in the query,
        // and so is piece 0; the piece is floored, as the query floors it.
        "split_text" if matches!(args.get(2), Some(Expr::Whole { .. })) => {
            format!("stringr::str_split_i({}, stringr::fixed({}), {})", arg(0), arg(1), arg(2))
        }
        "split_text" => format!(
            "vapply(seq_along({x}), function(k) {{ i <- floor(rep_len({i}, length({x}))[k]); if (is.na(i) || i == 0) NA_character_ else stringr::str_split_i({x}[k], stringr::fixed(rep_len({sep}, length({x}))[k]), i) }}, character(1))",
            x = subject_per_row(args),
            sep = arg(1),
            i = arg(2)
        ),
        "between" => format!("between({}, {}, {})", subject_per_row(args), arg(1), arg(2)),
        "lower" => format!("tolower({})", arg(0)),
        "upper" => format!("toupper({})", arg(0)),
        other => unreachable!("`{other}` reached the dplyr backend without a spelling"),
    }
}
