//! Whether a pipeline means anything, decided before anything runs.
//!
//! **This is the gate, and everything that can refuse lives here.** A question
//! about whether a request is legal is a question about legality, and it belongs
//! upstream of execution. Answered anywhere downstream it cannot be fatal: the
//! work has already started, so the only thing left is to warn and carry on, and
//! a warning followed by a wrong answer is worse than no check at all.
//!
//! The checker walks the whole plan before a backend is handed anything, which
//! is what lets it report a bad column at step two rather than failing at step
//! seven after the work of the first six. It does that by **threading the schema
//! forward**: each step is checked against the columns that reach it, and each
//! step says what columns leave it. `pick` narrows, `add` extends,
//! `summarize` replaces the whole thing with the grouping columns and the values
//! it made.

use std::cell::RefCell;

use crate::backend::god::step_written;
use crate::diagnostic::{list, list_columns, nearest, Diagnostic};
use crate::plan::*;
use crate::vocabulary;

/// What the grammar needs to know about a column. Deliberately coarse: the
/// distinctions it draws are the ones that change whether a sentence is legal,
/// and nothing finer, because a type system is the host's job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Type {
    Number,
    Text,
    Truth,
    Date,
    /// A date that carries a time of day, which a plain date does not.
    ///
    /// **The two are one kind to a reader and two to the checker, and that
    /// split is the whole point of this variant.** `kind` reports both as
    /// `"date"`, so `pick where kind is "date"` picks a column of either —
    /// which is what somebody asking for the date columns means. Every
    /// comparison, sort and join treats them as one, through `agrees_with`.
    ///
    /// One word tells them apart, and it is the word that proves they are not
    /// the same thing: `hour`. A year, a month, a day and a weekday are parts
    /// of the calendar and every date has them; an hour is not, and a plain
    /// date has none. Before this variant existed the bindings collapsed both
    /// into `Date`, so `hour` of a plain date was accepted and answered nought
    /// on DuckDB while printed polars refused the operation outright — one
    /// sentence, two answers, which is the disagreement this grammar exists to
    /// end.
    Timestamp,
    /// A type the grammar has no opinion about, which passes every test rather
    /// than failing them. Refusing what it cannot classify would refuse working
    /// pipelines over columns the grammar simply has not met.
    Unknown,
    /// A column in which every value is missing, with the kind its host files
    /// it under (2026-12-22).
    ///
    /// **R calls such a column logical and pandas calls it `object` or
    /// `float64`, and none of the three is a kind anybody chose**: it is what
    /// a file reader writes down for a column it found nothing in. So a
    /// `notes` column left empty for a month could not be put under last
    /// month's, or added to, and the refusal spoke of a kind the reader had
    /// never given it. Nothing in it can disagree with anything, so it passes
    /// every test, as [`Unknown`](Type::Unknown) does.
    ///
    /// **`kind` still answers with the host's word.** Which columns `pick
    /// where kind is "number"` takes must not turn on whether a month's file
    /// happened to be empty, so the kind is kept for that one question.
    Empty(Held),
}

/// The kind a host files an empty column under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Held {
    Number,
    Text,
    Truth,
}

impl Type {
    /// How this kind is written in a sentence, which is the same spelling
    /// `--columns` takes. `Unknown` has none: a column the grammar has no
    /// opinion about cannot be selected by an opinion.
    pub fn word(self) -> &'static str {
        match self {
            Type::Number => "number",
            Type::Text => "text",
            Type::Truth => "truth",
            // **Both answer to `"date"`, deliberately.** This is the spelling
            // `kind is "..."` compares against, and a person asking which
            // columns hold dates means both.
            Type::Date | Type::Timestamp => "date",
            Type::Empty(Held::Number) => "number",
            Type::Empty(Held::Text) => "text",
            Type::Empty(Held::Truth) => "truth",
            Type::Unknown => "",
        }
    }

    /// Every kind a column can be said to hold, for the message when someone
    /// names one that is not on the list.
    pub fn words() -> Vec<&'static str> {
        vec!["text", "number", "truth", "date"]
    }

    pub fn name(self) -> &'static str {
        match self {
            Type::Number => "a number",
            Type::Text => "text",
            Type::Truth => "yes or no",
            Type::Date => "a date",
            Type::Timestamp => "a date and a time",
            Type::Unknown | Type::Empty(_) => "a value",
        }
    }

    fn agrees_with(self, other: Type) -> bool {
        let open = |t: Type| matches!(t, Type::Unknown | Type::Empty(_));
        if open(self) || open(other) || self == other {
            return true;
        }
        // **A date and a date-with-a-time agree everywhere except `hour`.**
        // They compare, they sort, they join, and a reader thinks of them as
        // one kind. Splitting them here would refuse working pipelines to buy
        // nothing: the one place the difference is real is checked on its own,
        // below, where `hour` asks for a time and will not take a date.
        matches!(
            (self, other),
            (Type::Date, Type::Timestamp) | (Type::Timestamp, Type::Date)
        )
    }
}

/// The columns a table has, in order, with what each one holds.
#[derive(Debug, Clone, PartialEq)]
pub struct Schema {
    pub columns: Vec<(String, Type)>,
}

impl Schema {
    pub fn new(columns: impl IntoIterator<Item = (impl Into<String>, Type)>) -> Self {
        Schema { columns: columns.into_iter().map(|(n, t)| (n.into(), t)).collect() }
    }

    pub fn names(&self) -> Vec<String> {
        self.columns.iter().map(|(n, _)| n.clone()).collect()
    }

    /// What a value read from this column is, for a rule to test. An empty
    /// column is nothing in particular, so it is [`Type::Unknown`] here.
    pub fn get(&self, name: &str) -> Option<Type> {
        self.held(name).map(|kind| if matches!(kind, Type::Empty(_)) { Type::Unknown } else { kind })
    }

    /// The column's kind as it was described, for a step that hands the column
    /// on whole. An empty column is still an empty column after a `pick`.
    pub fn held(&self, name: &str) -> Option<Type> {
        self.columns.iter().find(|(n, _)| n == name).map(|(_, t)| *t)
    }

    fn set(&mut self, name: &str, kind: Type) {
        if let Some(slot) = self.columns.iter_mut().find(|(n, _)| n == name) {
            slot.1 = kind;
        } else {
            self.columns.push((name.to_string(), kind));
        }
    }
}

/// The result of checking: the columns the pipeline produces, and anything the
/// grammar chose that the caller did not say.
#[derive(Clone)]
pub struct Checked {
    /// The plan a backend should render, which is not always the plan that was
    /// parsed.
    ///
    /// `join` may work its key out from the names two tables share, and a
    /// backend cannot: it is handed a plan and never sees a schema for the other
    /// table. So the checker writes what it settled on back into the plan, and
    /// **what gets rendered is exactly what was approved.** It also means
    /// `show --as god` prints the assumption as a visible clause rather than
    /// leaving the reader to guess what matched.
    pub plan: Plan,
    /// What the pipeline ends with.
    pub schema: Schema,
    /// What each step is handed, in order, so a backend can write correct code.
    ///
    /// This is not bookkeeping for its own sake. `add` covers making a column and
    /// remaking one, because to the person writing it those are one act — but SQL
    /// spells them differently and has to be told which it is. **The grammar
    /// keeps one word and the backend does the work**, which is the trade this
    /// design makes everywhere: irregularity belongs to whoever is closest to the
    /// engine, never to the person writing the sentence.
    pub entering: Vec<Schema>,
    pub assumptions: Vec<Diagnostic>,
}

/// The other tables a pipeline names, besides the one at its head.
///
/// Only `join` reaches for these, and it is the first verb that names a second
/// table at all. They are carried separately from the head table rather than in
/// one map including it, because the head is not optional and these are: a
/// pipeline with no join needs none of this, and should not have to say so.
#[derive(Debug, Clone, Default)]
pub struct Tables {
    pub tables: Vec<(String, Schema)>,
}

impl Tables {
    pub fn new(tables: impl IntoIterator<Item = (impl Into<String>, Schema)>) -> Self {
        Tables { tables: tables.into_iter().map(|(n, s)| (n.into(), s)).collect() }
    }

    pub fn empty() -> Self {
        Tables { tables: Vec::new() }
    }

    pub fn get(&self, name: &str) -> Option<&Schema> {
        self.tables.iter().find(|(n, _)| n == name).map(|(_, s)| s)
    }

    pub fn names(&self) -> Vec<String> {
        self.tables.iter().map(|(n, _)| n.clone()).collect()
    }
}

pub fn check(plan: &Plan, input: &Schema) -> Result<Checked, Diagnostic> {
    check_tables(plan, input, &Tables::empty())
}

/// Check a pipeline that may name more than one table.
pub fn check_tables(
    plan: &Plan,
    input: &Schema,
    others: &Tables,
) -> Result<Checked, Diagnostic> {
    // The pipeline's own head table is a described table too. `sales then
    // add_rows sales` used to be refused as "no other table was described",
    // which told a caller who had just described `sales` to describe it. The
    // head joins the list under its own name — appended last, so an explicit
    // description of the same name still wins the lookup.
    let mut others = others.clone();
    others.tables.push((plan.source.clone(), input.clone()));
    let others = &others;

    if let Some((first, second)) = case_twins(&input.names()) {
        return Err(Diagnostic::illegal(
            format!(
                "the table `{}` has `[{}]` and `[{}]`, names that differ only in case. {CASE_BLIND}, so the query would take the two for one. Rename one before the table is passed in",
                plan.source,
                crate::parse::piece(&first),
                crate::parse::piece(&second)
            ),
            plan.source_span,
        ));
    }

    let mut resolved = plan.clone();
    let mut schema = input.clone();
    let mut entering = Vec::with_capacity(plan.steps.len());
    let mut assumptions = Vec::new();

    // Whether the rows are in an order anybody asked for. `sort` settles it;
    // anything that reshapes or regroups the table unsettles it again. A grouped
    // `take` needs to know, and so does `row_number`, and both need it badly:
    // "the first row of each group" means nothing until something has said first
    // by what, and neither does "which row is this".
    let mut ordered = false;
    // The columns the last `sort` ordered by, and, once a step has taken one
    // of them away or written over it, which step did and which column it was.
    let mut sort_keys: Vec<String> = Vec::new();
    let mut lost: Option<(&'static str, String)> = None;
    // The last `sort` as it was written, and where it stands. A refusal for a
    // sort that says nothing inside a group mends that `sort`, so it is the
    // step such a refusal points at.
    let mut sorted: Option<(usize, Step)> = None;
    // The columns a `summarize` grouped by, while the table still holds one
    // row for each of their combinations. A group made of those columns, or
    // of more, holds one row, and its first row needs no order.
    let mut one_row_per: Option<Vec<String>> = None;
    // Whether the rows are in the order a `join` matched them, which is the
    // engine's and nobody else's. Only a step that sets an order of its own
    // undoes it; a `keep` or a `pick` after a join carries the join's order on.
    let mut matched = false;
    // Whether that `join` came after a `sort`. **`join_rows` follows a sort and
    // nothing else** (2026-12-08): with none, it joins the values in their own
    // order, which no join can change, so it is asked to sort after a join only
    // when a sort before the join meant an order the join then lost.
    let mut matched_sorted = false;

    let last = plan.steps.len().saturating_sub(1);
    for (at, step) in resolved.steps.iter_mut().enumerate() {
        entering.push(schema.clone());
        // **The one step whose output columns come from the data.** Every other
        // step maps a known schema to a known schema, and the checker's contract
        // is that it can say what each one produces. So a `widen` that does not
        // say what it makes is allowed to be the answer and not allowed to be
        // the middle of one — which keeps the contract at one mode rather than
        // leaking an unknown schema through every step after it.
        if let Step::Widen { name, giving, span, .. } = step {
            if giving.is_empty() && at != last {
                return Err(Diagnostic::illegal(
                    format!("the columns `widen` makes come from the data, so the grammar cannot know their names until the query runs, and a step after it would be naming columns nothing has checked. {}. Or let the `widen` be the last step", say_giving(name)),
                    *span,
                ));
            }
        }
        // **The step is checked once, first, and the rules about order come
        // after** (2026-12-06). Those rules used to run before the check, on
        // the step as written, and so they could not see what the check
        // works out: the columns an `add where` or a `summarize where`
        // reaches, and the `by` a `widen` is given when it says none. A sort by
        // `[ordered_on]` before `widen name [product], value first([revenue])`
        // was taken to order the cells, when `[ordered_on]` was one of the
        // columns that made them, and `running_total(value)` across the
        // columns was handed to the engine with no sort at all. The step as
        // the reader wrote it is kept, for the examples that hand it back.
        //
        // **A misspelled column is told before the want of an order.** A
        // reader told to sort pasted the sort back and met the typo then.
        // This used to be a second check of the step, on a copy, and only
        // where nothing was sorted, so a typo behind a sort by the group's own
        // column was hidden; one check answers both, at half the cost.
        let reader = step.clone();
        let outcome = match reading(step, |s| check_step(s, &schema, others, &mut assumptions)) {
            Err(d) if d.message.starts_with("there is no column called") => return Err(d),
            outcome => outcome,
        };
        // **Any other refusal of the step's own waits behind these three**,
        // which ask for an order the step cannot do without, so that a
        // `rolling` of a computed value is told both of its fixes at once.
        if let Step::Take { by, last, ties, span, .. } = &reader {
            // **A tie is a tie in some ordering**, so with nothing sorted there
            // is nothing to be tied on and the word would mean nothing at all.
            // This is the sharpest of the three sort demands here: the other two
            // would give a defensible answer without one, and this would give
            // none.
            // Each example is the reader's own step with a sort before it. The
            // column to sort on is the one thing the step cannot say.
            let span = *span;
            let (when, by_what) = order_by_inside(&schema, &order_groups(&reader));
            let gone = gone_note(&lost);
            if *ties && !ordered {
                return Err(Diagnostic::illegal(
                    format!("`with ties` keeps the rows level with the last one taken, and nothing has said what they would be level *on*. Sort before it{by_what}: `then sort {when} descending then {}`{gone}", said(&reader)),
                    span,
                ));
            }
            // **`take_last` is named as itself** (2026-12-06): grouped, it
            // was told that `take ... by` gives the first rows of each group.
            if !by.is_empty() && !ordered && *last {
                return Err(Diagnostic::illegal(
                    format!("`take_last ... by` gives the last rows of each group, and nothing has said what order the rows are in, so there is no last. Sort before it{by_what}: `then sort {when} then {}`{gone}", said(&reader)),
                    span,
                ));
            }
            if !by.is_empty() && !ordered {
                return Err(Diagnostic::illegal(
                    format!("`take ... by` gives the first rows of each group, and nothing has said what order the rows are in, so there is no first. Sort before it{by_what}: `then sort {when} descending then {}`{gone}", said(&reader)),
                    span,
                ));
            }
            // **`take_last` needs an order even ungrouped, where `take` does
            // not, and the asymmetry is the honest one.** "The first three
            // rows" of an unsorted table is at least the three the pipeline
            // reached first. "The last three" is a claim about an end, and a
            // table has no end until something says which way it runs.
            if *last && by.is_empty() && !ordered {
                return Err(Diagnostic::illegal(
                    format!("`take_last` gives the rows at the far end, and nothing has said which end that is. Sort before it{by_what}: `then sort {when} then {}`. For the rows a pipeline reaches first, `take` needs no sort{gone}", said(&reader)),
                    span,
                ));
            }
        }
        // **`row_number` is the one window that is not told what to order by**,
        // so it can only mean the order the rows are already in, and a table has
        // none until a `sort` gives it one. `rank` carries its own key and is
        // never in this position, which is the difference between the two.
        if !ordered {
            if let Some((word, span)) = window_needing_order(&reader) {
                // A `rolling` of a computed value is refused next, so the
                // sorted step makes the value a column too: followed, the
                // sort alone was refused again.
                let shown = match computed_rolling(&reader) {
                    Some((at, value)) => {
                        let mut step = reader.clone();
                        replace_in_step(&mut step, at, &made("v"));
                        format!(
                            "add [v] as {} then {}",
                            written(&typed_holes(&value, Some(Type::Number), &schema)),
                            said(&typed_step(&step, &schema))
                        )
                    }
                    None => said(&typed_step(&reader, &schema)),
                };
                let (when, by_what) = order_by_inside(&schema, &order_groups(&reader));
                // `rank` is `row_number`'s neighbour, the place that carries
                // its own order; beside `running_total` or `latest` it named
                // a word that answers another question.
                let neighbour = if word.starts_with("row_number") {
                    format!(". `rank({when} descending)` is the one that says what it goes by, so it needs no sort")
                } else {
                    String::new()
                };
                let gone = gone_note(&lost);
                return Err(Diagnostic::illegal(
                    format!("`{word}` reads the rows in the order they are in, and nothing has said what that order is. Sort before it{by_what}: `then sort {when} then {shown}`{neighbour}{gone}"),
                    span,
                ));
            }
        }
        if matched {
            if let Some((word, span)) = reads_rows_in_order(&reader, matched_sorted) {
                let reads = match word {
                    "take" => "`take` gives the rows the pipeline reached first",
                    "first(...)" => "`first` reads the rows in the order they are in",
                    "last(...)" => "`last` reads the rows in the order they are in",
                    _ => "`join_rows` after a `sort` joins the values in the order the rows are in",
                };
                let (when, by_what) = order_by_inside(&schema, &order_groups(&reader));
                let instead = format!("`then sort {when} then {}`", said(&reader));
                return Err(Diagnostic::illegal(
                    format!("{reads}, and a `join` hands its rows back in the order the engine matched them, which is not the same on every engine, or in R and in Python. Sort after the join{by_what}, so the order is one you chose: {instead}"),
                    span,
                ));
            }
        }
        let next = outcome?;
        // The rules below read the step as the check left it, with every
        // column it reaches and every group it makes, and hand back the step
        // as it was written.
        let shown = as_written(&reader, step);
        let groups = order_groups(step);
        // **A group of one row has a first row without a sort** (2026-12-06):
        // `summarize ... by [region, product] then widen name [product], value
        // first([r]) by [region]` was told to sort, by a `[when]` its table
        // did not have, though each cell held one row.
        let single = one_row_per.as_ref().is_some_and(|held| held.iter().all(|c| groups.contains(c)));
        // **A sort by the group's own columns orders nothing inside a group**
        // (2026-12-06): every row of a group holds the same `[region]`, so
        // `sort [region] then take 1 by [region]` was accepted and took
        // whichever row the engine met first. A group of one row needs no
        // order inside it, so a table a `summarize` left one row to a group
        // is not asked for one.
        if ordered && !single && !groups.is_empty() && !sort_keys.is_empty() && sort_keys.iter().all(|k| groups.contains(k)) {
            let asks = match step {
                Step::Take { by, last: true, .. } if !by.is_empty() => Some("take_last ... by"),
                Step::Take { by, .. } if !by.is_empty() => Some("take ... by"),
                Step::Add { by, .. } if !by.is_empty() => window_needing_order(step).map(|(word, _)| word),
                _ => None,
            }
            .or_else(|| first_or_last_by_group(step).map(|(word, _)| word))
            // **`join_rows` too** (2026-12-08, found by a review): `sort
            // [region] then add [j] as join_rows([t], ",") by [region]` was
            // accepted and joined each group in whatever order the engine met
            // its rows, a different text on every run of a large table.
            .or_else(|| read_in_lost_order(step).filter(|(word, _)| *word == "join_rows").map(|(word, _)| word));
            if let (Some(word), Some((sort_at, sort))) = (asks, &sorted) {
                return Err(sorted_by_the_groups(word, &reader, step, &groups, &sort_keys, sort, &entering[*sort_at], &schema));
            }
        }
        // After a join, the message above says why there is no order.
        // **`first` and `last` of each group ask what `take 1 by` asks**, and
        // took no sort while it took one (2026-12-05). Each group's first row
        // means nothing until something has said first by what: a group's
        // rows reach an aggregate or a window in an order SQL does not
        // promise, which Spark and a parallel scan both show. Ungrouped, they
        // read the rows the pipeline reached, as an ungrouped `take` does.
        // **Checked after the step itself** (2026-12-06), so a misspelled
        // column or a wrong kind of value in the same step is told first: told
        // to sort, a reader pasted the sort back and met the typo then.
        if !ordered && !single {
            if let Some((word, span)) = first_or_last_by_group(step) {
                // **The column to sort by is one that differs inside a
                // group** (2026-12-06), or the sort the example adds orders
                // nothing inside one. A `widen` that said no `by` makes its
                // cells of every column it does not read, so the date it is
                // told to sort by comes out of the `by` it is shown.
                let (when, by_what, shown) = match (&reader, &*step) {
                    (Step::Widen { by: said_by, .. }, Step::Widen { by: given, .. }) if said_by.is_empty() && given.len() > 1 => {
                        let from = Schema { columns: schema.columns.iter().filter(|(n, _)| given.iter().any(|b| &b.text == n)).cloned().collect() };
                        match order_column(&from) {
                            Some(column) => {
                                let mut narrowed = shown.clone();
                                if let Step::Widen { by, .. } = &mut narrowed {
                                    by.retain(|b| b.text != column);
                                }
                                (format!("[{}]", crate::parse::piece(&column)), "", narrowed)
                            }
                            None => {
                                let (when, by_what) = order_by_inside(&schema, &groups);
                                (when, by_what, shown.clone())
                            }
                        }
                    }
                    _ => {
                        let (when, by_what) = order_by_inside(&schema, &groups);
                        (when, by_what, shown.clone())
                    }
                };
                let gone = gone_note(&lost);
                let (gives, none) = match (word, matches!(step, Step::Widen { .. })) {
                    ("first", false) => ("gives each group the value in its first row", "first"),
                    ("first", true) => ("fills each cell from the first of the rows that want it", "first"),
                    (_, false) => ("gives each group the value in its last row", "last"),
                    (_, true) => ("fills each cell from the last of the rows that want it", "last"),
                };
                return Err(Diagnostic::illegal(
                    format!("`{word}` {gives}, and nothing has said what order the rows are in, so there is no {none}. Sort before it{by_what}: `then sort {when} then {}`{gone}", said(&shown)),
                    span,
                ));
            }
        }
        // **An order the reader asked for and a later step lost is refused
        // wherever the rows are read in it** (2026-12-06). With no `sort`
        // anywhere, an ungrouped `first` reads the first row the pipeline
        // reached, and `join_rows` joins the values in their own order
        // (2026-12-08), and both are allowed.
        // After a `sort` they mean the sorted order, and once a `pick`, a
        // `rename`, an overwriting `add` or `fill_missing`, or an
        // `add_combinations` has lost it, the query has nothing left to keep
        // it by: `sort [k] then pick [region, revenue] then summarize [f] as
        // first([revenue])` answered from the middle of the table on DuckDB
        // with four threads, and a `join_rows` after the same `pick` was out of
        // order in every group.
        if !ordered && !single && lost.is_some() {
            if let Some((word, span)) = read_in_lost_order(step) {
                let reads = match word {
                    "first" => "`first` reads the rows in the order they are in",
                    "last" => "`last` reads the rows in the order they are in",
                    _ => "`join_rows` after a `sort` joins the values in the order the rows are in",
                };
                let (when, by_what) = order_by_inside(&schema, &groups);
                let gone = gone_note(&lost);
                return Err(Diagnostic::illegal(
                    format!("{reads}, and nothing has said what that order is. Sort before it{by_what}: `then sort {when} then {}`{gone}", said(&shown)),
                    span,
                ));
            }
        }
        schema = next;
        if let Some((first, second)) = case_twins(&schema.names()) {
            return Err(case_twins_made(step, &first, &second, entering.last().expect("pushed above")));
        }
        matched = match step {
            Step::Join { .. } => true,
            Step::Sort { .. }
            | Step::Summarize { .. }
            | Step::DropDuplicates { .. }
            | Step::Lengthen { .. }
            | Step::Widen { .. } => false,
            _ => matched,
        };
        let was_ordered = ordered;
        // **A second join keeps what the first came after** (2026-12-08,
        // found by a review): `sort [k] then join o then join p` lost the
        // first join's `matched_sorted` at the second, where `ordered` was
        // already false, and a `join_rows` after it was accepted and read in
        // the order Spark matched the rows.
        matched_sorted = match step {
            Step::Join { .. } => was_ordered || matched_sorted,
            _ if matched => matched_sorted,
            _ => false,
        };
        ordered = match step {
            Step::Sort { .. } => true,
            // These impose an order of their own, or destroy the one there was.
            Step::Summarize { .. }
            | Step::Join { .. }
            | Step::AddRows { .. }
            // **`add_combinations` hands its new rows on beside the old ones
            // in an order of its own** (2026-12-06), and every engine and
            // library settles that order differently: a `take 1 by` after
            // it answered three ways from DuckDB, pandas and polars.
            | Step::AddCombinations { .. }
            | Step::DropDuplicates { .. }
            // Reshaping settles an order of its own, the way `summarize` does,
            // and it is not the one anybody asked for. So whatever a `sort`
            // established before it no longer describes these rows.
            | Step::Lengthen { .. }
            | Step::Widen { .. } => false,
            _ => ordered,
        };
        // **A `pick` or a `rename` can take the sort's own column away**, and
        // then the order it set is gone with it: the engine has nothing left to
        // order a window by. Each step that needed it was handed DuckDB's
        // binder error instead (2026-12-06, found by a review).
        //
        // **So can an `add` or a `fill_missing` that writes over it**
        // (2026-12-06). A step after it that reads the order reads it again
        // from the column, and the column now holds other values: `sort
        // [revenue] descending then add [revenue] as [revenue] * -1 then take
        // 1 by [region]` took each region's smallest in DuckDB, which orders
        // by the new values, and its largest in pandas, which keeps the rows
        // where the sort left them.
        match step {
            Step::Sort { keys, .. } => {
                sort_keys = keys.iter().map(|k| k.column.text.clone()).collect();
                lost = None;
                sorted = Some((at, reader));
            }
            _ if ordered => {
                let names = schema.names();
                let written_over: Vec<&str> = match step {
                    Step::Add { values, .. } | Step::FillMissing { values, .. } => {
                        values.iter().map(|v| v.name.text.as_str()).collect()
                    }
                    _ => Vec::new(),
                };
                if let Some(key) = sort_keys.iter().find(|k| !names.contains(k)) {
                    ordered = false;
                    let verb = match step {
                        Step::Rename { .. } => "rename",
                        _ => "pick",
                    };
                    lost = Some((verb, key.clone()));
                } else if let Some(key) = sort_keys.iter().find(|k| written_over.contains(&k.as_str())) {
                    ordered = false;
                    let verb = match step {
                        Step::FillMissing { .. } => "fill_missing",
                        _ => "add",
                    };
                    lost = Some((verb, key.clone()));
                }
            }
            // A step that sets its own order says nothing about a lost one,
            // except `add_combinations`, which a reader takes to hand every
            // row on as it was, and which does, but not where it was.
            Step::Summarize { .. }
            | Step::Join { .. }
            | Step::AddRows { .. }
            | Step::AddCombinations { .. }
            | Step::DropDuplicates { .. }
            | Step::Lengthen { .. }
            | Step::Widen { .. } => {
                lost = match (&*step, sort_keys.first()) {
                    (Step::AddCombinations { .. }, Some(key)) if was_ordered => Some(("add_combinations", key.clone())),
                    _ => None,
                };
                sort_keys.clear();
                sorted = None;
            }
            _ => {}
        }
        one_row_per = match step {
            Step::Summarize { by, .. } => Some(by.iter().map(|b| b.text.clone()).collect()),
            Step::Keep { .. }
            | Step::Sort { .. }
            | Step::Take { .. }
            | Step::DropMissing { .. }
            | Step::DropDuplicates { .. } => one_row_per,
            // These change no row, so the table stays one row for each
            // combination while every one of its columns is there unchanged.
            Step::Pick { .. } | Step::Rename { .. } | Step::Add { .. } | Step::FillMissing { .. } => {
                let names = schema.names();
                let rewritten = match step {
                    Step::Rename { values, .. } | Step::Add { values, .. } | Step::FillMissing { values, .. } => {
                        values.iter().map(|v| v.name.text.clone()).collect()
                    }
                    _ => Vec::new(),
                };
                one_row_per.filter(|held| held.iter().all(|c| names.contains(c) && !rewritten.contains(c)))
            }
            _ => None,
        };
    }

    Ok(Checked { plan: resolved, schema, entering, assumptions })
}

/// Why two names that differ only in case cannot both be columns.
const CASE_BLIND: &str = "DuckDB and Spark read a name without regard to case";

/// The first two names that differ only in case, in the order they come.
///
/// **The grammar's names are exact and the engines' are not.** `[Revenue]`
/// beside `[revenue]` was two columns to the checker and one to DuckDB, which
/// took the first of them wherever either was named: `add [Revenue] as
/// [revenue] * 2 then pick [Revenue]` answered with the original column and
/// said nothing. Refusing the pair is the one rule both engines and every
/// printed language can keep.
///
/// **One pass, because it runs on every table and after every step.** It
/// compared each name with every later one when it was written, and a
/// 60,000-column table that had answered in 0.02 s stopped answering inside a
/// minute.
fn case_twins(names: &[String]) -> Option<(String, String)> {
    let mut seen = std::collections::HashMap::with_capacity(names.len());
    for name in names {
        if let Some(first) = seen.insert(name.to_lowercase(), name) {
            return Some((first.clone(), name.clone()));
        }
    }
    None
}

/// The refusal for a step that left two names differing only in case, said
/// as the fix that step can take.
fn case_twins_made(step: &Step, first: &str, second: &str, before: &Schema) -> Diagnostic {
    let had = |n: &str| before.get(n).is_some();
    let (first_piece, second_piece) = (crate::parse::piece(first), crate::parse::piece(second));
    let message = match step {
        Step::Join { other, .. } if !had(first) && !had(second) => format!(
            "`{}` has `[{first_piece}]` and `[{second_piece}]`, names that differ only in case. {CASE_BLIND}, so the query would take the two for one. Rename one before `{}` is passed in",
            other.text, other.text
        ),
        Step::Join { other, .. } => {
            let (mine, theirs) = if had(first) { (first_piece, second_piece) } else { (second_piece, first_piece) };
            format!(
                "this table's `[{mine}]` and `[{theirs}]` in `{}` differ only in case. {CASE_BLIND}, so the joined table would hold two columns of one name. Rename this table's before the join: `then rename [your_{mine}] as [{mine}] then {}`",
                other.text,
                said(step)
            )
        }
        // **The same name, not two cases of one** (2026-12-06): a value named
        // like a `by` column was told the two differ only in case.
        //
        // **Every value named like a `by` column is given a name of its own,
        // and each name is new to the whole step** (2026-12-06). Only the
        // first was renamed, so the example, pasted, was refused again for
        // the next; and `total_revenue` was offered beside a value the reader
        // had already called that.
        Step::Summarize { by, values, .. } if first == second && by.iter().any(|b| b.text == first) => {
            let mut taken: Vec<String> = by.iter().chain(values.iter().map(|v| &v.name)).map(|n| n.text.to_lowercase()).collect();
            let mut mended = step.clone();
            if let Step::Summarize { values: vs, by, .. } = &mut mended {
                for v in vs.iter_mut().filter(|v| by.iter().any(|b| b.text == v.name.text)) {
                    let stem = match &v.value {
                        Expr::Call { name, args, .. } => match args.as_slice() {
                            [Expr::Column(c)] => format!("{name}_{}", c.text),
                            _ => format!("{name}_{}", v.name.text),
                        },
                        _ => format!("{}_value", v.name.text),
                    };
                    let fresh = std::iter::once(stem.clone())
                        .chain((2..).map(|n| format!("{stem}_{n}")))
                        .find(|candidate| !taken.contains(&candidate.to_lowercase()))
                        .expect("the numbers run on");
                    taken.push(fresh.to_lowercase());
                    v.name.text = fresh;
                }
            }
            format!(
                "`[{first_piece}]` is a `by` column, which the answer keeps, so a value in the same `summarize` cannot take its name. Give the value a name of its own: `{}`",
                said(&mended)
            )
        }
        _ if !had(first) && !had(second) => format!(
            "`[{first_piece}]` and `[{second_piece}]` differ only in case. {CASE_BLIND}, so a table cannot hold both. Give one of them a name of its own"
        ),
        _ => {
            let (old, new) = if had(first) { (first_piece, second_piece) } else { (second_piece, first_piece) };
            let replace = if matches!(step, Step::Add { .. }) {
                format!(", or call it `{old}` to replace that column")
            } else {
                String::new()
            };
            format!(
                // **The name being made is named as a name** (2026-12-08,
                // found by a review): Python was told to give `col.Revenue`
                // a name of its own, which is how it reads a column, not
                // how it makes one.
                "`[{new}]` differs from `[{old}]` only in case. {CASE_BLIND}, so a table cannot hold both. Give the new column a name of its own{replace}"
            )
        }
    };
    Diagnostic::illegal(message, step.span())
}

/// Turn `add where name starts with "q" as value * 2` into one value per column.
///
/// The matched columns keep their names, because `add` already means make or
/// replace, and a `name "{name}_share"` gives each answer another. `summarize`
/// keeps them for the same reason: the answer for `q1` is called `q1`, which is
/// what a reader expects and what dplyr's `across` does without a template.
///
/// **A column in `by` is not one of them** (2026-12-22). It says which rows go
/// together, and `summarize where kind is "text" as unique_count(value) by
/// [region]` was refused for making `region` twice, when nobody asking it wants
/// the regions counted inside each region.
///
/// Answers what the reader wrote for each value a rule made, in the order of the
/// step's values, for a refusal that has to be said in their words.
fn expand_across(step: &mut Step, schema: &Schema) -> Result<Vec<Option<Expr>>, Diagnostic> {
    let verb = step.verb();
    let (values, by, across, span) = match step {
        Step::Add { values, by, across, span } | Step::Summarize { values, by, across, span } => (values, by, across, *span),
        _ => return Ok(Vec::new()),
    };
    if across.is_empty() {
        return Ok(vec![None; values.len()]);
    }
    let rules = std::mem::take(across);
    let named = std::mem::take(values);
    let mut made: Vec<Option<Expr>> = Vec::new();
    for at in 0..=named.len() {
        for rule in rules.iter().filter(|r| r.at == at) {
            let mut chosen = columns_matching(&rule.selector, schema)?;
            if chosen.is_empty() {
                return Err(Diagnostic::illegal(
                    format!(
                        "no column's name matches that, so this would make nothing. The table has: {}",
                        list_columns(&schema.names())
                    ),
                    span,
                ));
            }
            chosen.retain(|c| !by.iter().any(|b| &b.text == c));
            if chosen.is_empty() {
                return Err(Diagnostic::illegal(
                    format!(
                        "every column this reaches is in `by`, which says which rows go together, so there is nothing left to compute. The table has: {}",
                        list_columns(&schema.names())
                    ),
                    rule.selector.span(),
                ));
            }
            for column in chosen {
                let from = Name { text: column, span };
                let name = match &rule.name {
                    Some(template) => Name { text: template.of(&from.text), span: template.span },
                    None => from.clone(),
                };
                if values.iter().any(|v| v.name.text == name.text) {
                    return Err(Diagnostic::illegal(
                        format!(
                            "`[{}]` is made twice in one step, so one of the two would be thrown away. A rule can name what it makes, with `{{name}}` for the column's own name: `{verb} where {} as {} name \"{{name}}_{}\"`",
                            crate::parse::piece(&name.text),
                            written(&rule.selector),
                            written(&rule.value),
                            match &rule.value {
                                Expr::Call { name, .. } => name.as_str(),
                                _ => "new",
                            }
                        ),
                        rule.selector.span().to(rule.value.span()),
                    ));
                }
                let value = substitute_value(&rule.value, &from);
                values.push(Named { name, value });
                made.push(Some(rule.value.clone()));
            }
        }
        if let Some(value) = named.get(at) {
            values.push(value.clone());
            made.push(None);
        }
    }
    Ok(made)
}

/// Give every `total(where name starts with "q")` in a step the columns it reads.
///
/// The columns in `by` are passed over, as they are by a rule that makes many
/// values, and for the same reason.
fn reach_across_rows(step: &mut Step, schema: &Schema) -> Result<(), Diagnostic> {
    let (values, by): (Vec<&mut Expr>, &[Name]) = match step {
        Step::Keep { condition, .. } => (vec![condition], &[]),
        Step::Add { values, by, .. } | Step::Summarize { values, by, .. } => {
            (values.iter_mut().map(|v| &mut v.value).collect(), by)
        }
        Step::FillMissing { values, .. } => (values.iter_mut().map(|v| &mut v.value).collect(), &[]),
        Step::Widen { value, .. } => (vec![value], &[]),
        _ => return Ok(()),
    };
    values.into_iter().try_for_each(|value| reach_across(value, by, schema))
}

fn reach_across(e: &mut Expr, by: &[Name], schema: &Schema) -> Result<(), Diagnostic> {
    if let Expr::AcrossRow { agg, selector, value, parts, span } = e {
        if !matches!(agg.as_str(), "total" | "average" | "largest" | "smallest") {
            let more = if matches!(agg.as_str(), "row_count" | "unique_count") {
                format!(". To count the columns with no value in each row: `total(where {} as when(value is missing, 1, otherwise 0))`", written(selector))
            } else {
                String::new()
            };
            return Err(Diagnostic::illegal(
                format!("`{agg}` does not read across a row. The words that do are `total`, `average`, `largest` and `smallest`: `average(where {})`{more}", written(selector)),
                *span,
            ));
        }
        let mut chosen = columns_matching(selector, schema)?;
        if chosen.is_empty() {
            return Err(Diagnostic::illegal(
                format!("no column's name matches that, so there is nothing to read across. The table has: {}", list_columns(&schema.names())),
                selector.span(),
            ));
        }
        chosen.retain(|c| !by.iter().any(|b| &b.text == c));
        if chosen.is_empty() {
            return Err(Diagnostic::illegal(
                "every column this reaches is in `by`, which says which rows go together, so there is nothing left to read across",
                selector.span(),
            ));
        }
        if let Some(value) = value.as_deref() {
            let mut asked = false;
            value.walk(&mut |e| asked |= matches!(e, Expr::ColumnValue { .. }));
            if !asked {
                return Err(Diagnostic::illegal(
                    format!("what follows `as` is read from each column, with `value` standing for it: `{agg}(where {} as value * 2)`", written(selector)),
                    value.span(),
                ));
            }
            if value.aggregates() || value.windows() {
                return Err(Diagnostic::illegal(
                    format!("`{agg}(where ...)` reads one row, and `{}` reads many. Make it a column for each in a step before, and read across those", written(value)),
                    value.span(),
                ));
            }
        }
        *parts = chosen
            .into_iter()
            .map(|text| {
                let column = Name { text, span: selector.span() };
                match value.as_deref() {
                    Some(value) => substitute_value(value, &column),
                    None => Expr::Column(column),
                }
            })
            .collect();
    }
    e.children_mut().into_iter().try_for_each(|inner| reach_across(inner, by, schema))
}

/// The order a date's text is written in, as `to_date` and `to_datetime` are
/// told it: two phrases, and nothing for year first.
///
/// **A pattern is what the other libraries take here**, `"%m/%d/%Y"`, and it
/// says the same thing by its first letter, so it is told the phrase.
fn date_order_asked(word: &str, of: &Expr, order: &Expr, span: Span) -> Result<(), Diagnostic> {
    let said = match order {
        Expr::Text { value, .. } => value.trim().to_lowercase(),
        _ => String::new(),
    };
    if matches!(order, Expr::Text { value, .. } if value == "month first" || value == "day first") {
        return Ok(());
    }
    let of = written(of);
    let first = said.trim_start_matches(['%', '-']).chars().next();
    let example = match first {
        Some('y') => format!("Year first is how it reads a date without being told: `{word}({of})`"),
        Some('m' | 'b') => format!("Write `{word}({of}, \"month first\")`"),
        Some('d' | 'e') => format!("Write `{word}({of}, \"day first\")`"),
        _ => format!("Write `{word}({of}, \"month first\")` or `{word}({of}, \"day first\")`"),
    };
    Err(Diagnostic::illegal(
        format!("the second thing `{word}` takes is which part of the date is written first, in words. {example}"),
        span,
    ))
}

/// Which value `percentile` is asked for: a number written out, from 0 to 100.
fn percentile_asked(share: &Expr, of: &str) -> Result<f64, Diagnostic> {
    match share.written_number() {
        Some(n) if (0.0..=100.0).contains(&n) => Ok(n),
        Some(_) => Err(Diagnostic::illegal(
            format!("`percentile` counts from 0, the smallest value, to 100, the largest: `percentile({of}, 90)`"),
            caret_of(share),
        )),
        None => Err(Diagnostic::illegal(
            format!("the second thing `percentile` takes is how far up the values to look, a number written out from 0 to 100: `percentile({of}, 90)`"),
            caret_of(share),
        )),
    }
}

/// **`percentile([wait], 0.9)` is the ninetieth asked for out of 1**, as the
/// other libraries' `quantile` counts. It is a sentence of god's too, and
/// answers a value close to the smallest, so it runs with a note.
fn percentiles_out_of_one(step: &Step, assumptions: &mut Vec<Diagnostic>) {
    let mut look = |e: &Expr| {
        e.walk(&mut |e| {
            let (args, share) = match e {
                Expr::Call { name, args, .. } if name == "percentile" => (args, args.get(1)),
                Expr::Rolling { agg, args, .. } if agg == "percentile" => (args, args.get(1)),
                _ => return,
            };
            let Some(share) = share else { return };
            if let Some(n) = share.written_number().filter(|n| *n > 0.0 && *n < 1.0) {
                assumptions.push(Diagnostic::assumption(
                    format!(
                        "`percentile` counts to 100, so {n} is close to the smallest value. For {} in a hundred: `percentile({}, {})`",
                        (n * 1e6).round() / 1e4,
                        written(&args[0]),
                        (n * 1e6).round() / 1e4
                    ),
                    caret_of(share),
                ));
            }
        })
    };
    match step {
        Step::Add { values, .. } | Step::Summarize { values, .. } | Step::FillMissing { values, .. } => {
            values.iter().for_each(|v| look(&v.value))
        }
        Step::Widen { value, .. } => look(value),
        Step::Keep { condition, .. } => look(condition),
        _ => {}
    }
}

/// What `total(where …)` answers, each of its columns being the kind the word
/// can read. The word reads one kind, so a question that reaches two is told
/// which column stands out.
fn across_kind(agg: &str, selector: &Expr, parts: &[Expr], schema: &Schema) -> Result<Type, Diagnostic> {
    let kinds = parts.iter().map(|p| check_expr(p, schema)).collect::<Result<Vec<_>, _>>()?;
    let numbers = matches!(agg, "total" | "average");
    let known = kinds.iter().copied().find(|k| *k != Type::Unknown);
    let wanted = if numbers { Type::Number } else { known.unwrap_or(Type::Unknown) };
    let odd = kinds.iter().position(|k| !k.agrees_with(wanted) || (!numbers && *k == Type::Truth));
    let Some(odd) = odd else { return Ok(wanted) };
    let (part, kind) = (written(&parts[odd]), kinds[odd].name());
    Err(Diagnostic::illegal(
        if numbers && kinds.iter().all(|k| !k.agrees_with(wanted)) {
            format!("`{agg}` works on numbers, and none of the columns this reaches holds any: `{part}` is {kind}")
        } else if numbers {
            format!(
                "`{agg}` works on numbers, and `{part}`, one of the columns this reaches, is {kind}. Ask for the numbers alone: `{agg}(where {} and kind is \"number\")`",
                match selector {
                    Expr::Logic { op: Logic::Or, .. } => format!("({})", written(selector)),
                    _ => written(selector),
                }
            )
        } else if kinds[odd] == Type::Truth {
            format!("`{agg}` puts values in order, and `{part}` is {kind}, which has none")
        } else {
            format!("`{agg}` compares the columns of each row, so they all hold one kind of thing, and `{}` is {} where `{part}` is {kind}", written(&parts[0]), kinds[0].name())
        },
        selector.span(),
    ))
}

/// Turn `rename where name starts with "q" as join_text("old_", name)` into one new
/// name for each column.
///
/// **The new name is worked out here**, where every column's name is known and
/// no row has been read, so a backend is handed the renames it always was. A
/// name the rule leaves as it was is not a rename, and a rule that changes none
/// hands the table on, because a script that lower-cases the names of whatever
/// it is given is right on a table whose names are lower case already.
fn expand_renaming(step: &mut Step, schema: &Schema) -> Result<(), Diagnostic> {
    let Step::Rename { values, rule, span } = step else { return Ok(()) };
    let span = *span;
    let Some(rule) = rule.take() else { return Ok(()) };
    let chosen = match &rule.selector {
        Some(question) => columns_matching(question, schema)?,
        None => schema.names(),
    };
    if chosen.is_empty() {
        return Err(Diagnostic::illegal(
            format!("no column's name matches that, so this would rename nothing. The table has: {}", list_columns(&schema.names())),
            span,
        ));
    }
    for old in chosen {
        let new = new_name(&rule.value, &old)?;
        if new.is_empty() {
            return Err(Diagnostic::illegal(
                format!("this would leave `[{}]` with no name at all", crate::parse::piece(&old)),
                caret_of(&rule.value),
            ));
        }
        if new == old {
            continue;
        }
        if let Some(twin) = values.iter().find(|v| v.name.text == new) {
            let Expr::Column(first) = &twin.value else { continue };
            return Err(Diagnostic::illegal(
                format!(
                    "`[{}]` and `[{}]` would both be called `{new}`, and two columns cannot share one name",
                    crate::parse::piece(&first.text),
                    crate::parse::piece(&old)
                ),
                caret_of(&rule.value),
            ));
        }
        if schema.get(&new).is_some() {
            return Err(Diagnostic::illegal(
                format!(
                    "`[{}]` would be called `{new}`, and the table already has a column of that name",
                    crate::parse::piece(&old)
                ),
                caret_of(&rule.value),
            ));
        }
        values.push(Named { name: Name { text: new, span }, value: Expr::Column(Name { text: old, span }) });
    }
    if values.is_empty() {
        let names = schema.names().into_iter().map(|text| Name { text, span }).collect();
        *step = Step::Pick { names, all_but: false, condition: None, parts: Vec::new(), span };
    }
    Ok(())
}

/// A new name from an old one, `name` in the rule being the old.
///
/// Only the words that make text from text, because that is what a name is, and
/// each answers as the query's own word does.
fn new_name(rule: &Expr, old: &str) -> Result<String, Diagnostic> {
    let words = "`lower`, `upper`, `trim`, `join_text`, `replace_text`, `first_characters`, `last_characters`, `characters_from` and `split_text`";
    // The check of the same words below has already refused any other count.
    let whole = |e: &Expr| match e {
        Expr::Whole { value, .. } => usize::try_from(*value).unwrap_or(0),
        _ => 0,
    };
    Ok(match rule {
        Expr::Text { value, .. } => value.clone(),
        Expr::ColumnName { .. } => old.to_string(),
        Expr::Call { name, args, span } => {
            let wants = match name.as_str() {
                "lower" | "upper" | "trim" => 1..=1,
                "join_text" => 2..=usize::MAX,
                "replace_text" | "split_text" => 3..=3,
                "first_characters" | "last_characters" => 2..=2,
                "characters_from" => 2..=3,
                _ => {
                    return Err(Diagnostic::illegal(
                        format!("a new name is made from the old one, `name`, by the words that work on text: {words}. `{name}` is not one of them"),
                        *span,
                    ))
                }
            };
            // The same words said wrong are told as they are anywhere else.
            check_expr(&replaced_names(rule), &Schema { columns: Vec::new() }).map_err(|mut d| {
                d.message = d.message.replace("\"name\"", "name");
                d
            })?;
            if !wants.contains(&args.len()) {
                return Err(Diagnostic::illegal(format!("`{name}` takes another number of values than the {} written", args.len()), *span));
            }
            let text = |i: usize| new_name(&args[i], old);
            match name.as_str() {
                "lower" => text(0)?.to_lowercase(),
                "upper" => text(0)?.to_uppercase(),
                "trim" => text(0)?.trim_matches(' ').to_string(),
                "join_text" => (0..args.len()).map(text).collect::<Result<Vec<_>, _>>()?.concat(),
                "replace_text" => {
                    let look_for = text(1)?;
                    if look_for.is_empty() { text(0)? } else { text(0)?.replace(&look_for, &text(2)?) }
                }
                "first_characters" => text(0)?.chars().take(whole(&args[1])).collect(),
                "last_characters" => {
                    let letters: Vec<char> = text(0)?.chars().collect();
                    letters[letters.len().saturating_sub(whole(&args[1]))..].iter().collect()
                }
                "characters_from" => {
                    let kept = text(0)?.chars().skip(whole(&args[1]).saturating_sub(1)).collect::<String>();
                    match args.get(2) {
                        Some(count) => kept.chars().take(whole(count)).collect(),
                        None => kept,
                    }
                }
                _ => {
                    let (from, cut) = (text(0)?, text(1)?);
                    match from.split(cut.as_str()).nth(whole(&args[2]).saturating_sub(1)).filter(|_| !cut.is_empty()) {
                        Some(piece) => piece.to_string(),
                        None => {
                            return Err(Diagnostic::illegal(
                                format!("`{old}` has no piece {} when it is cut on `{cut}`, so this would leave the column with no name", written(&args[2])),
                                *span,
                            ))
                        }
                    }
                }
            }
        }
        // A bracket reads the rows, and a rename reads none.
        Expr::Column(column) => {
            return Err(Diagnostic::illegal(
                format!(
                    "a rule makes each new name from the old one, `name`, before any row is read, and `[{}]` is read row by row. For one column, name both: `rename [new] as [{}]`",
                    crate::parse::piece(&column.text),
                    crate::parse::piece(&column.text)
                ),
                caret_of(rule),
            ))
        }
        _ => {
            return Err(Diagnostic::illegal(
                format!("a new name is made from the old one, `name`, by the words that work on text: {words}"),
                caret_of(rule),
            ))
        }
    })
}

/// A rule about names with each `name` a text value, for the checks that ask
/// only what kind of thing stands where.
fn replaced_names(e: &Expr) -> Expr {
    match e {
        Expr::ColumnName { span } => Expr::Text { value: "name".into(), span: *span },
        Expr::Call { name, args, span } => {
            Expr::Call { name: name.clone(), args: args.iter().map(replaced_names).collect(), span: *span }
        }
        other => other.clone(),
    }
}

/// The columns a `pick` of several parts chooses, in the order it chooses them.
///
/// **A column named in a bracket stands where it is named**, so `all_but` and
/// `where` pass over it wherever they stand: `pick all_but [notes], [notes]`
/// puts `notes` last, and `pick where kind is "number", [revenue]` puts
/// `revenue` after the other numbers.
fn chosen_in_parts(parts: &[Choice], schema: &Schema) -> Result<Vec<Name>, Diagnostic> {
    let listed: Vec<Name> = parts
        .iter()
        .filter_map(|p| if let Choice::Named(names) = p { Some(names.clone()) } else { None })
        .flatten()
        .collect();
    for name in listed.iter() {
        known(name, schema)?;
    }
    repeated_column(&listed, "`pick`")?;
    let mut chosen: Vec<Name> = Vec::new();
    for part in parts {
        let (reached, span) = match part {
            Choice::Named(names) => {
                chosen.extend(names.iter().cloned());
                continue;
            }
            Choice::AllBut(names) => {
                for name in names {
                    known(name, schema)?;
                }
                repeated_column(names, "`all_but`")?;
                let span = names.first().map(|n| n.span).unwrap_or(Span::new(0, 0));
                (schema.names().into_iter().filter(|c| !names.iter().any(|n| &n.text == c)).collect(), span)
            }
            Choice::Where(question) => {
                if let Some((refusal, _)) = asked_of_rows(question, true) {
                    return Err(refusal);
                }
                let reached = columns_matching(question, schema)?;
                if reached.is_empty() {
                    return Err(Diagnostic::illegal(
                        format!("no column's name matches that, so it would add nothing here. The table has: {}", list_columns(&schema.names())),
                        question.span(),
                    ));
                }
                (reached, question.span())
            }
        };
        for text in reached {
            if !listed.iter().chain(&chosen).any(|n| n.text == text) {
                chosen.push(Name { text, span });
            }
        }
    }
    Ok(chosen)
}

/// Turn `keep where any name starts with "q" as value > 3` into one ordinary
/// condition per matched column, joined by `or` — or by `and` for `every`.
///
/// **The same move `across` makes, for a question instead of a value.** Once
/// this has run there is no such thing as a quantified condition: what the type
/// rules, the seat rules and every backend see is a condition somebody could
/// have written by hand. None of that code knows this exists, which is why it
/// cost no new checking.
///
/// **The empty match is a refusal rather than an answer**, and the reason is
/// that both answers are defensible and neither is guessable: an `any` over no
/// columns is false and an `every` over no columns is true, so the same
/// mistyped selector would silently empty the table or silently keep it whole.
/// `across` refuses the same case for the same reason.
/// A quantifier left in a `keep` after `expand_quantified`, which takes only
/// the whole condition: one beside `and` or `or`, or under `not`.
///
/// **Asked by the `keep`, because only a `keep` can take this advice.** Both
/// directions end in another `keep`, which filters, and the same quantifier in
/// an `add` is marking rows: told to keep instead, the reader lost the rows
/// they meant to mark. Outside a `keep` the general refusal in `check_expr`
/// speaks.
///
/// **And only where nothing but `and` stands between it and the `keep`.** Two
/// `keep`s ask both questions, which is what `and` asks. Beside `or` they
/// asked both where the reader asked either, and answered with 6 rows of 7;
/// there, and under a `not` of more than the quantifier, the advice is the
/// quantifier written out over the reader's own columns.
fn quantifier_in_keep(condition: &Expr, schema: &Schema) -> Option<Diagnostic> {
    if let Some(seat) = seat_of_quantifier(condition, false, false) {
        let Expr::Quantified { every, selector, test, span } = seat.quantifier else {
            unreachable!("a seat is found only at a quantifier")
        };
        let this = if *every { "every" } else { "any" };
        let other = if *every { "any" } else { "every" };
        if !seat.beside_or && !seat.under_not {
            // A quantifier turned around is the other quantifier with its
            // test turned, and that is the one direction that helps: no
            // sequence of `keep`s can say a `not`.
            if let Some(not) = seat.not {
                let turned = format!("{other} {} as not ({})", written(selector), written(test));
                let example = match without(condition, not) {
                    Some(rest) => format!("then keep where {turned} then keep where {}", written(&rest)),
                    None => format!("then keep where {turned}"),
                };
                return Some(Diagnostic::illegal(
                    format!(
                        "`not` cannot turn `{this}` around, because `{this}` is the whole question a `keep` asks. Say it the other way round, with `{other}` and the test turned: `{example}`"
                    ),
                    not,
                ));
            }
            if let Some(rest) = without(condition, *span) {
                return Some(Diagnostic::illegal(
                    format!(
                        "`{this}` asks a question of many columns, so it is the whole question a `keep` asks and cannot stand here. Ask it in a `keep` of its own, and the rest in the next: `then keep where {} then keep where {}`",
                        written(seat.quantifier),
                        written(&rest)
                    ),
                    *span,
                ));
            }
        }
        let joiner = if *every { "and" } else { "or" };
        let why = if seat.beside_or {
            "Beside `or`, a `keep` of its own would ask both questions where this asks either"
        } else {
            "Under `not`, no `keep` of its own can say it"
        };
        let fix = match spelled_out(seat.quantifier, schema) {
            Some((each, n)) if n <= SPELL_OUT_AT_MOST => format!(
                "so write out the columns it asks of: `then keep where {}`",
                written(&replaced(condition, *span, &each))
            ),
            Some((each, n)) => format!(
                "so write out each of the {n} columns it asks of and join them with `{joiner}`: `{} {joiner} ...`",
                written(&each)
            ),
            None => format!("so name the columns it asks of and join them with `{joiner}`"),
        };
        return Some(Diagnostic::illegal(
            format!("`{this}` asks a question of many columns, so it is the whole question a `keep` asks and cannot stand here. {why}, {fix}"),
            seat.not.unwrap_or(*span),
        ));
    }
    // A quantifier inside something other than `and`, `or` and `not`, such
    // as a `when` in the condition, is the general refusal's.
    None
}

/// Where the first quantifier in a `keep`'s condition sits, reached through
/// `and`, `or` and `not` only.
struct Seat<'a> {
    quantifier: &'a Expr,
    /// The `not` directly around it, if one is.
    not: Option<Span>,
    beside_or: bool,
    /// Under a `not` of more than the quantifier.
    under_not: bool,
}

fn seat_of_quantifier(e: &Expr, beside_or: bool, under_not: bool) -> Option<Seat<'_>> {
    match e {
        Expr::Quantified { .. } => Some(Seat { quantifier: e, not: None, beside_or, under_not }),
        Expr::Not { inner, span } => match &**inner {
            Expr::Quantified { .. } => {
                Some(Seat { quantifier: inner, not: Some(*span), beside_or, under_not })
            }
            _ => seat_of_quantifier(inner, beside_or, true),
        },
        Expr::Logic { op, left, right, .. } => {
            let or = beside_or || *op == Logic::Or;
            seat_of_quantifier(left, or, under_not).or_else(|| seat_of_quantifier(right, or, under_not))
        }
        _ => None,
    }
}

/// A condition joined by `and`, without the part at `target`. `None` when the
/// target is the whole of it.
fn without(e: &Expr, target: Span) -> Option<Expr> {
    if e.span() == target {
        return None;
    }
    match e {
        Expr::Logic { op: Logic::And, left, right, span } => {
            match (without(left, target), without(right, target)) {
                (None, rest) | (rest, None) => rest,
                (Some(left), Some(right)) => Some(Expr::Logic {
                    op: Logic::And,
                    left: Box::new(left),
                    right: Box::new(right),
                    span: *span,
                }),
            }
        }
        other => Some(other.clone()),
    }
}

/// An expression with the part at `target` replaced, wherever inside it that
/// part is.
fn replaced(e: &Expr, target: Span, with: &Expr) -> Expr {
    let mut out = e.clone();
    replace_in(&mut out, target, with);
    out
}

fn replace_in(e: &mut Expr, target: Span, with: &Expr) -> bool {
    if e.span() == target {
        *e = with.clone();
        return true;
    }
    let go = |inner: &mut Expr| replace_in(inner, target, with);
    match e {
        Expr::Arithmetic { left, right, .. }
        | Expr::Compare { left, right, .. }
        | Expr::Logic { left, right, .. } => go(left) || go(right),
        Expr::Not { inner, .. } | Expr::IsMissing { inner, .. } => go(inner),
        Expr::TextTest { left, value, .. } => go(left) || go(value),
        Expr::In { left, set, .. } => go(left) || set.iter_mut().any(go),
        Expr::Call { args, .. } => args.iter_mut().any(go),
        Expr::Rolling { args, count, .. } => args.iter_mut().any(go) || go(count),
        Expr::When { arms, otherwise, .. } => {
            arms.iter_mut().any(|(test, value)| go(test) || go(value)) || otherwise.as_deref_mut().is_some_and(go)
        }
        Expr::Lookup { subject, pairs, otherwise, .. } => {
            go(subject) || pairs.iter_mut().any(|(from, to)| go(from) || go(to)) || go(otherwise)
        }
        _ => false,
    }
}

/// [`check_expr`] for the whole of a value a step was given, so that a
/// quantifier's refusal can hand back the whole of it.
///
/// **The example was the quantifier's part alone**, and under a `not` that
/// is the opposite question: `add [x] as not (any … as value > 100)` was told
/// `[revenue] > 100 or [cost] > 100`, and copied as given it marked every row
/// the other way.
fn check_value(value: &Expr, schema: &Schema) -> Result<Type, Diagnostic> {
    check_expr(value, schema).map_err(|refusal| {
        let mut quantifier = None;
        value.walk(&mut |e| {
            if quantifier.is_none() && matches!(e, Expr::Quantified { span, .. } if Some(*span) == refusal.span) {
                quantifier = Some(e.clone());
            }
        });
        match quantifier {
            Some(q) => quantifier_outside_keep(value, &q, schema),
            None => refusal,
        }
    })
}

/// The refusal for a quantifier outside a `keep`, where `whole` is the value
/// it stands in.
///
/// **Written over the reader's own columns**, which the engine knows: the
/// example was `[q1] > 3 or [q2] > 3`, and copied it was refused for a `q1`
/// the table never had. And where something stands around the quantifier,
/// the example is the whole value and the caret is under all of it, so the
/// part to replace and the text to replace it with are the same size.
fn quantifier_outside_keep(whole: &Expr, quantifier: &Expr, schema: &Schema) -> Diagnostic {
    let Expr::Quantified { every, span, .. } = quantifier else {
        unreachable!("asked only of a quantifier")
    };
    let (this, joiner) = if *every { ("every", "and") } else { ("any", "or") };
    let alone = whole.span() == *span;
    let (fix, at) = match spelled_out(quantifier, schema) {
        Some((each, 1)) if alone => (format!("name the column: `{}`", written(&each)), *span),
        Some((each, n)) if alone && n <= SPELL_OUT_AT_MOST => {
            (format!("name the columns and join them with `{joiner}`: `{}`", written(&each)), *span)
        }
        Some((each, n)) if n <= SPELL_OUT_AT_MOST => {
            let them = if n == 1 { "the column it asks of" } else { "the columns it asks of" };
            (format!("write out {them}: `{}`", written(&replaced(whole, *span, &each))), whole.span())
        }
        Some((each, n)) => {
            let shown = written(&each);
            let pattern = if alone { format!("{shown} {joiner} ...") } else { format!("({shown} {joiner} ...)") };
            let place = if alone { String::new() } else { format!(" in place of the `{this}`") };
            (format!("name each of the {n} columns and join them with `{joiner}`{place}: `{pattern}`"), *span)
        }
        None => (format!("name the columns and join them with `{joiner}`: `[q1] > 3 {joiner} [q2] > 3`"), *span),
    };
    Diagnostic::illegal(
        format!(
            "`{this}` asks a question of many columns, and only a `keep` can ask one: it keeps the rows that answer. To ask it of each row here, {fix}"
        ),
        at,
    )
}

/// How many columns a quantifier's advice writes out in full. Past this the
/// sentence is too long to copy, and the advice shows the pattern instead.
const SPELL_OUT_AT_MOST: usize = 4;

/// A quantifier asked of each column it matches and joined, with how many
/// those are, for advice. `None` when it matches none.
fn spelled_out(quantifier: &Expr, schema: &Schema) -> Option<(Expr, usize)> {
    let Expr::Quantified { every, selector, test, span } = quantifier else {
        return None;
    };
    let chosen = columns_matching(selector, schema).ok()?;
    let n = chosen.len();
    let shown: Vec<String> = if n <= SPELL_OUT_AT_MOST { chosen } else { chosen.into_iter().take(2).collect() };
    (n > 0).then(|| (ask_each(*every, shown, test, *span), n))
}

/// The test asked of each column in turn, joined by `or`, or by `and` for
/// `every`.
fn ask_each(every: bool, chosen: Vec<String>, test: &Expr, span: Span) -> Expr {
    let joiner = if every { Logic::And } else { Logic::Or };
    let mut built: Option<Expr> = None;
    for column in chosen {
        let name = Name { text: column, span };
        let one = substitute_value(test, &name);
        built = Some(match built {
            None => one,
            Some(so_far) => Expr::Logic {
                op: joiner,
                left: Box::new(so_far),
                right: Box::new(one),
                span,
            },
        });
    }
    built.expect("asked of at least one column")
}

/// An example that stands where the reader's part stood, as they would paste
/// it there: an `and` or `or` of its own in parentheses.
///
/// **A refusal's example replaces the span its caret is under**, and that
/// span is often one side of the reader's `and` (round 17). Written bare,
/// `[revenue] is in {100} or [revenue] is [cost]` pasted beside `and [region] is
/// "East"` takes the `and` into its second half, since `and` binds first, and
/// answers rows the reader did not ask for, without a word.
fn written_as_part(e: &Expr) -> String {
    match e {
        Expr::Logic { .. } | Expr::Quantified { .. } => format!("({})", written(e)),
        _ => written(e),
    }
}

/// An expression as a reader would write it, for a refusal to hand back.
///
/// **The text-form backend brackets every part**, which is right for a
/// sentence a machine reads back and heavy in one a reader copies:
/// `(([revenue] > 100) or ([cost] > 100))`. This brackets only where the
/// grammar needs it, between `and` and `or`.
pub(crate) fn written(e: &Expr) -> String {
    match e {
        Expr::Logic { op, left, right, .. } => {
            let word = if *op == Logic::And { "and" } else { "or" };
            let side = |s: &Expr| match s {
                Expr::Logic { op: inner, .. } if inner != op => format!("({})", written(s)),
                Expr::Quantified { .. } => format!("({})", written(s)),
                _ => written(s),
            };
            format!("{} {word} {}", side(left), side(right))
        }
        Expr::Not { inner, .. } => format!("not ({})", written(inner)),
        Expr::Quantified { every, selector, test, .. } => format!(
            "{} {} as {}",
            if *every { "every" } else { "any" },
            written(selector),
            written(test)
        ),
        // A part between commas needs no brackets of its own, so these two
        // are written here rather than by the text form, which brackets each.
        Expr::When { arms, otherwise, .. } => {
            let mut parts: Vec<String> = arms.iter().flat_map(|(test, value)| [written(test), written(value)]).collect();
            if let Some(fallback) = otherwise {
                parts.push(format!("otherwise {}", written(fallback)));
            }
            format!("when({})", parts.join(", "))
        }
        Expr::Call { name, args, .. } => {
            format!("{name}({})", args.iter().map(written).collect::<Vec<_>>().join(", "))
        }
        other => unbracketed(crate::backend::god::expr(other)),
    }
}

/// `text` without the one pair of brackets around all of it, if it has one.
fn unbracketed(text: String) -> String {
    if !text.starts_with('(') {
        return text;
    }
    let (mut depth, mut quoted) = (0usize, false);
    for (at, c) in text.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted => {
                depth -= 1;
                if depth == 0 && at + 1 < text.len() {
                    return text;
                }
            }
            _ => {}
        }
    }
    text[1..text.len() - 1].to_string()
}

fn expand_quantified(condition: &mut Expr, schema: &Schema) -> Result<(), Diagnostic> {
    let (every, selector, test, span) = match condition {
        Expr::Quantified { every, selector, test, span } => {
            (*every, selector.clone(), test.clone(), *span)
        }
        _ => return Ok(()),
    };

    let chosen = columns_matching(&selector, schema)?;
    if chosen.is_empty() {
        return Err(Diagnostic::illegal(
            format!(
                "no column's name matches that, so there is nothing to ask. The table has: {}",
                list_columns(&schema.names())
            ),
            span,
        ));
    }
    *condition = ask_each(every, chosen, &test, span);
    Ok(())
}

/// `value` becomes the column being worked on, everywhere inside the expression.
fn substitute_value(value: &Expr, column: &Name) -> Expr {
    let recur = |e: &Expr| Box::new(substitute_value(e, column));
    match value {
        Expr::ColumnValue { .. } => Expr::Column(column.clone()),
        Expr::Arithmetic { op, left, right, span } => Expr::Arithmetic {
            op: *op,
            left: recur(left),
            right: recur(right),
            span: *span,
        },
        Expr::Compare { op, left, right, span } => Expr::Compare {
            op: *op,
            left: recur(left),
            right: recur(right),
            span: *span,
        },
        Expr::Logic { op, left, right, span } => Expr::Logic {
            op: *op,
            left: recur(left),
            right: recur(right),
            span: *span,
        },
        Expr::Not { inner, span } => Expr::Not { inner: recur(inner), span: *span },
        Expr::IsMissing { inner, negated, span } => Expr::IsMissing {
            inner: recur(inner),
            negated: *negated,
            span: *span,
        },
        Expr::In { left, set, negated, span } => Expr::In {
            left: recur(left),
            set: set.iter().map(|e| substitute_value(e, column)).collect(),
            negated: *negated,
            span: *span,
        },
        Expr::TextTest { op, left, value: v, span } => Expr::TextTest {
            op: *op,
            left: recur(left),
            value: recur(v),
            span: *span,
        },
        Expr::Call { name, args, span } => Expr::Call {
            name: name.clone(),
            args: args.iter().map(|e| substitute_value(e, column)).collect(),
            span: *span,
        },
        Expr::Rolling { agg, agg_span, args, count, span } => Expr::Rolling {
            agg: agg.clone(),
            agg_span: *agg_span,
            args: args.iter().map(|e| substitute_value(e, column)).collect(),
            count: Box::new(substitute_value(count, column)),
            span: *span,
        },
        Expr::Lookup { subject, pairs, otherwise, span } => Expr::Lookup {
            subject: recur(subject),
            pairs: pairs
                .iter()
                .map(|(f, t)| (substitute_value(f, column), substitute_value(t, column)))
                .collect(),
            otherwise: recur(otherwise),
            span: *span,
        },
        // **`when` was the one kind this did not look inside** (2026-12-21),
        // and a catch-all hid it. How many values each column is missing is
        // `summarize where kind is "text" as total(when(value is missing, 1,
        // otherwise 0))`, and it was refused by a message saying `summarize
        // where` is one of the places that has a `value`.
        Expr::When { arms, otherwise, span } => Expr::When {
            arms: arms
                .iter()
                .map(|(test, gives)| (substitute_value(test, column), substitute_value(gives, column)))
                .collect(),
            otherwise: otherwise.as_deref().map(recur),
            span: *span,
        },
        // A quantifier inside has a `value` of its own, and it is that
        // quantifier's column rather than this one. So has a word read across
        // the row.
        Expr::Quantified { .. }
        | Expr::AcrossRow { .. }
        // What holds no `value`, named rather than swept up, so that a new
        // kind fails to compile here instead of being quietly skipped.
        | Expr::Column(_)
        | Expr::Text { .. }
        | Expr::Whole { .. }
        | Expr::Decimal { .. }
        | Expr::Truth { .. }
        | Expr::Missing { .. }
        | Expr::ColumnName { .. }
        | Expr::ColumnKind { .. }
        | Expr::Window { .. }
        | Expr::Matching { .. } => value.clone(),
    }
}

/// Look through a `lower(...)` or `upper(...)` to what is inside, and hand back
/// the folding it asked for.
///
/// **This is how the name tests answer case without a flag.** `name` is text and
/// text has a case, so `lower(name) starts with "q"` is two words the vocabulary
/// already had, rather than a second spelling of `starts with`.
fn unfold(e: &Expr) -> (&Expr, fn(&str) -> String) {
    if let Expr::Call { name, args, .. } = e {
        if args.len() == 1 {
            if name == "lower" {
                return (&args[0], |s| s.to_lowercase());
            }
            if name == "upper" {
                return (&args[0], |s| s.to_uppercase());
            }
        }
    }
    (e, |s| s.to_string())
}

/// The columns whose names answer yes to a `pick where` condition.
///
/// The condition is evaluated once per column, with `name` standing for that
/// column's own name. Only the shapes that can be written about a name are
/// handled, and anything else is refused by `check_expr` before this runs.
fn columns_matching(condition: &Expr, schema: &Schema) -> Result<Vec<String>, Diagnostic> {
    if let Some((refusal, _)) = asked_of_rows(condition, false) {
        return Err(refusal);
    }
    // **A name in a list of them is a column's, as it is in `pick [q1, q2]`**:
    // a slip in one left that column out of a total and said nothing.
    let mut stray = None;
    condition.walk(&mut |e| {
        let Expr::In { left, set, .. } = e else { return };
        let (Expr::ColumnName { .. }, fold) = unfold(left.as_ref()) else { return };
        for member in set {
            if let Expr::Text { value, span } = member {
                if stray.is_none() && !schema.columns.iter().any(|(name, _)| fold(name) == *value) {
                    stray = Some(Name { text: value.clone(), span: *span });
                }
            }
        }
    });
    if let Some(name) = stray {
        return Err(known(&name, schema).err().unwrap_or_else(|| {
            Diagnostic::illegal(format!("no column's name reads `{}`. The table has: {}", name.text, list_columns(&schema.names())), name.span)
        }));
    }
    let mut chosen = Vec::new();
    for (name, kind) in &schema.columns {
        match holds_for(condition, name, *kind) {
            Ok(true) => chosen.push(name.clone()),
            Ok(false) => {}
            Err(refusal) => {
                // **The example is asked before it is shown.** `pick where name
                // starts with 3` was shown `name starts with "3"`, which pasted was
                // refused for matching no column's name: a cause the checker
                // could have found before writing the example (round 13). So
                // the reader's words, read as the text the example would make
                // them, are asked first, and a reading that picks nothing is
                // told that, in the reading's own words.
                if let Some(reading) = read_as_text(condition) {
                    if matches!(columns_matching(&reading, schema), Ok(none) if none.is_empty()) {
                        return Err(Diagnostic::illegal(
                            format!(
                                "no column's name matches `{}`, which is how this reads with its value in quotes. The table has: {}",
                                written(&reading),
                                list_columns(&schema.names())
                            ),
                            condition.span(),
                        ));
                    }
                }
                return Err(quoted_whole(condition, refusal));
            }
        }
    }
    Ok(chosen)
}

/// A name test with the reader's unquoted value read as the text the
/// refusal's example makes of it: `name starts with 3` is `name starts with "3"`, and
/// `name is [region]` is `name is "region"`. `None` where nothing written
/// changes, so asking the reading cannot come back here.
fn read_as_text(condition: &Expr) -> Option<Expr> {
    let as_text = |e: &Expr| -> Option<String> {
        match e {
            Expr::Whole { .. } | Expr::Decimal { .. } => Some(written(e)),
            Expr::Column(c) => Some(c.text.clone()),
            Expr::ColumnName { .. } => Some("name".to_string()),
            Expr::ColumnKind { .. } => Some("kind".to_string()),
            _ => None,
        }
    };
    let quoted = |e: &Expr| as_text(e).map(|value| Box::new(Expr::Text { value, span: e.span() }));
    match condition {
        Expr::TextTest { op, left, value, span } if matches!(unfold(left.as_ref()).0, Expr::ColumnName { .. }) => {
            Some(Expr::TextTest { op: *op, left: left.clone(), value: quoted(value)?, span: *span })
        }
        Expr::Compare { op, left, right, span } if matches!(unfold(left.as_ref()).0, Expr::ColumnName { .. }) => {
            Some(Expr::Compare { op: *op, left: left.clone(), right: quoted(right)?, span: *span })
        }
        Expr::Logic { op, left, right, span } => {
            let (l, r) = (read_as_text(left), read_as_text(right));
            if l.is_none() && r.is_none() {
                return None;
            }
            Some(Expr::Logic {
                op: *op,
                left: Box::new(l.unwrap_or_else(|| (**left).clone())),
                right: Box::new(r.unwrap_or_else(|| (**right).clone())),
                span: *span,
            })
        }
        Expr::Not { inner, span } => Some(Expr::Not { inner: Box::new(read_as_text(inner)?), span: *span }),
        _ => None,
    }
}

/// **A question about each row, asked where the columns are chosen.**
/// `pick where [cost] > [revenue]` was shown `[cost] > "revenue"`, which pasted
/// was shown `name > "revenue"`, which pasted was told text is not put in
/// order: three refusals, and none said `keep`, which is what the reader
/// meant. `pick where [region] is "West"` was shown `name is "West"`.
///
/// A question reads the rows when it holds a column and no `name`, `kind` or
/// `value`: `name is [region]` is the reader's text in brackets, and keeps its
/// own refusal. In a `pick` whose every question reads the rows, the whole
/// condition is `keep`'s, and the example is that step. Mixed with questions
/// about names, the row's question is named in words, since moving it would
/// move the reader's `and` or `or` with it; and a value worked out from the
/// whole table, which `keep` cannot ask either, is said in words too.
fn asked_of_rows(condition: &Expr, in_pick: bool) -> Option<(Diagnostic, bool)> {
    let mut found: Option<Expr> = None;
    let mut of_names = false;
    condition.walk(&mut |e| {
        let question = matches!(
            e,
            Expr::Compare { .. } | Expr::TextTest { .. } | Expr::IsMissing { .. } | Expr::In { .. }
        ) || matches!(e, Expr::Call { name, .. } if name == "between");
        if !question {
            return;
        }
        let (mut names, mut columns) = (false, false);
        e.walk(&mut |inner| match inner {
            Expr::ColumnName { .. } | Expr::ColumnKind { .. } | Expr::ColumnValue { .. } => names = true,
            Expr::Column(_) => columns = true,
            _ => {}
        });
        if names {
            of_names = true;
        } else if columns && found.is_none() {
            found = Some(e.clone());
        }
    });
    let part = found?;
    let mut grouped = false;
    condition.walk(&mut |e| {
        if let Expr::Call { name, .. } = e {
            grouped |= vocabulary::is_aggregate(name);
        }
    });
    let chooses = "the `where` that chooses columns asks about each column's `name` or `kind`, before any row is read";
    Some(if grouped {
        (Diagnostic::illegal(format!("{chooses}, so a value computed from the rows cannot stand there"), part.span()), false)
    } else if in_pick && !of_names {
        let shown = Diagnostic::illegal(
            format!(
                "`pick` chooses columns, and its `where` asks about each column's `name` or `kind`. This asks about each row, which is what `keep` does: `then keep where {}`",
                written(condition)
            ),
            condition.span(),
        );
        (shown, true)
    } else if in_pick {
        let said = Diagnostic::illegal(
            format!("`{}` asks about each row, and {chooses}. A question about the rows is `keep`'s, in a step of its own", written(&part)),
            part.span(),
        );
        (said, false)
    } else {
        (Diagnostic::illegal(format!("`{}` asks about each row, and {chooses}", written(&part)), part.span()), false)
    })
}

/// The first aggregate a value asks, outermost first, for an example built
/// from the reader's own: where it is, how it was written, and its first
/// argument.
fn first_aggregate(e: &Expr) -> Option<(Span, String, Option<Expr>)> {
    let mut found = None;
    e.walk(&mut |inner| {
        if let Expr::Call { name, args, span } = inner {
            if found.is_none() && vocabulary::lookup(name).is_some_and(|f| f.kind == vocabulary::Kind::Aggregate) {
                found = Some((*span, written(inner), args.first().cloned()));
            }
        }
    });
    found
}

/// The first column a value reads from one row beside an aggregate: `[cost]`
/// in `total([revenue]) + [cost]`. A group's answer is one value for the
/// group, so a column read from one row has as many candidates as the group
/// has rows and nothing says which.
///
/// **Its own recursion, as `aggregates` has**, because the inside of an
/// aggregate is read across the group and is the one place a column may
/// stand, so this has to stop there rather than walk on. The leaves are named
/// so that a new variant fails to compile here instead of answering none.
pub(crate) fn read_from_one_row(e: &Expr) -> Option<&Expr> {
    match e {
        // `value` in a `summarize where` is each column in turn, read as one
        // is, so its refusal can point at the reader's own word.
        Expr::Column(_) | Expr::ColumnValue { .. } | Expr::AcrossRow { .. } => Some(e),
        Expr::Call { name, args, .. } => {
            if vocabulary::is_aggregate(name) {
                None
            } else {
                args.iter().find_map(read_from_one_row)
            }
        }
        Expr::Arithmetic { left, right, .. }
        | Expr::Compare { left, right, .. }
        | Expr::Logic { left, right, .. } => {
            read_from_one_row(left).or_else(|| read_from_one_row(right))
        }
        Expr::Not { inner, .. } | Expr::IsMissing { inner, .. } => read_from_one_row(inner),
        Expr::TextTest { left, value, .. } => {
            read_from_one_row(left).or_else(|| read_from_one_row(value))
        }
        Expr::In { left, set, .. } => {
            read_from_one_row(left).or_else(|| set.iter().find_map(read_from_one_row))
        }
        Expr::When { arms, otherwise, .. } => arms
            .iter()
            .find_map(|(test, value)| read_from_one_row(test).or_else(|| read_from_one_row(value)))
            .or_else(|| otherwise.as_deref().and_then(read_from_one_row)),
        Expr::Lookup { subject, pairs, otherwise, .. } => read_from_one_row(subject)
            .or_else(|| {
                pairs
                    .iter()
                    .find_map(|(from, to)| read_from_one_row(from).or_else(|| read_from_one_row(to)))
            })
            .or_else(|| read_from_one_row(otherwise)),
        // A window is refused before this is asked, in both places that ask.
        Expr::Rolling { .. }
        | Expr::Window { .. }
        | Expr::Text { .. }
        | Expr::Whole { .. }
        | Expr::Decimal { .. }
        | Expr::Truth { .. }
        | Expr::Missing { .. }
        | Expr::ColumnName { .. }
        | Expr::ColumnKind { .. }
        | Expr::Matching { .. }
        | Expr::Quantified { .. } => None,
    }
}

/// The wraps that make a column one answer for its group, by what it holds.
/// A total of text is refused, so text is offered what text can take.
fn group_wraps(column: &Expr, schema: &Schema) -> String {
    let number = match column {
        Expr::Column(n) => schema.get(&n.text).unwrap_or(Type::Unknown).agrees_with(Type::Number),
        _ => true,
    };
    wraps_of(&written(column), number)
}

/// [`group_wraps`] for what is written `c`, holding numbers or not.
fn wraps_of(c: &str, number: bool) -> String {
    // `first` and `last` of each group need a sort before them, so the wraps
    // offered first are the ones that need none.
    if number {
        format!("`total({c})`, `average({c})` or `largest({c})`")
    } else {
        format!("`largest({c})`, `smallest({c})`, or `first({c})` after a `sort`")
    }
}

/// The columns an example adds for the aggregates a value asks, written as an
/// `add` writes them, and the column that stands in each aggregate's place:
/// `[n] as total([revenue])` and `[n]`, or `[n1]`, `[n2]` and on where there
/// are several, one column per aggregate as written. `None` where the value
/// asks none.
///
/// **`keep` and `fill_missing` read one row at a time, so a group's answer has
/// to be on the row before either can read it**, which `add ... by` does
/// without losing a row. The example was `summarize`, which keeps one row per
/// group and only the group's columns, so `[revenue] > average([revenue])`
/// followed it was refused for `[revenue]`. And it made a column of the first
/// aggregate alone, which left a second in the step to be refused again.
fn group_answers(e: &Expr, stem: &str) -> Option<(String, Vec<(Span, Expr)>)> {
    let mut asked: Vec<(Span, String)> = Vec::new();
    e.walk(&mut |inner| {
        if let Expr::Call { name, span, .. } = inner {
            if vocabulary::is_aggregate(name) {
                asked.push((*span, written(inner)));
            }
        }
    });
    let mut distinct: Vec<String> = Vec::new();
    for (_, text) in &asked {
        if !distinct.contains(text) {
            distinct.push(text.clone());
        }
    }
    let column = |text: &String| match distinct.len() {
        1 => stem.to_string(),
        _ => format!("{stem}{}", distinct.iter().position(|d| d == text).map_or(0, |i| i + 1)),
    };
    let adds = distinct.iter().map(|text| format!("[{}] as {text}", column(text))).collect::<Vec<_>>().join(", ");
    let places = asked.iter().map(|(at, text)| (*at, made(&column(text)))).collect();
    (!distinct.is_empty()).then_some((adds, places))
}

/// The first column a value reads, as written, for an example that names it.
fn first_column(e: &Expr) -> Option<String> {
    let mut found = None;
    e.walk(&mut |inner| {
        if found.is_some() {
            return;
        }
        match inner {
            Expr::Column(_) => found = Some(written(inner)),
            // A rank's column is its key, which is not an expression.
            Expr::Window { key: Some(k), .. } => found = Some(format!("[{}]", crate::parse::piece(&k.column.text))),
            _ => {}
        }
    });
    found
}

/// The first value worked out along the rows inside `e`, outermost first, for
/// an example that makes it a column of its own.
fn first_window(e: &Expr) -> Option<Expr> {
    let mut found = None;
    e.walk(&mut |inner| {
        let window = match inner {
            Expr::Window { .. } | Expr::Rolling { .. } => true,
            Expr::Call { name, .. } => vocabulary::is_window(name),
            _ => false,
        };
        if found.is_none() && window {
            found = Some(inner.clone());
        }
    });
    found
}

thread_local! {
    /// The step being checked, as the reader wrote it, so that a refusal
    /// raised deep inside one of its values can hand back the whole step with
    /// only the part it refused changed. Set by [`reading`] alone.
    static READING: RefCell<Option<Step>> = const { RefCell::new(None) };
}

/// `check` run with `step` as the one [`reading_with`] writes back.
fn reading<T>(step: &mut Step, check: impl FnOnce(&mut Step) -> T) -> T {
    READING.with(|reading| *reading.borrow_mut() = Some(step.clone()));
    let out = check(step);
    READING.with(|reading| *reading.borrow_mut() = None);
    out
}

/// The step being checked, with the part at `at` put in place of `with`,
/// written the way a reader writes it. `None` outside a step, or where the
/// part is not one of the step's own.
///
/// **A refusal about one value inside a step used to hand back that value and
/// `...` for the rest**, and round 9 counted ten examples where the `...`
/// stood for something the reader had written and the engine had read.
fn reading_with(at: Span, with: &Expr) -> Option<String> {
    reading_with_each(&[(at, with.clone())])
}

/// [`reading_with`] for several parts at once, each at its own place.
fn reading_with_each(parts: &[(Span, Expr)]) -> Option<String> {
    let mut step = read_step()?;
    parts.iter().all(|(at, with)| replace_in_step(&mut step, *at, with)).then(|| said(&step))
}

/// The step being checked, as the reader wrote it.
fn read_step() -> Option<Step> {
    READING.with(|reading| reading.borrow().clone())
}

fn replace_in_step(step: &mut Step, at: Span, with: &Expr) -> bool {
    match step {
        Step::Keep { condition, .. } => replace_in(condition, at, with),
        Step::Pick { condition: Some(c), .. } | Step::Lengthen { condition: Some(c), .. } => {
            replace_in(c, at, with)
        }
        Step::Add { values, .. } | Step::Summarize { values, .. } | Step::FillMissing { values, .. } => {
            values.iter_mut().any(|v| replace_in(&mut v.value, at, with))
        }
        Step::Widen { value, missing, .. } => {
            replace_in(value, at, with) || missing.as_mut().is_some_and(|m| replace_in(m, at, with))
        }
        _ => false,
    }
}

/// A step written back the way a reader writes one, bracketed only where the
/// grammar needs it.
fn said(step: &Step) -> String {
    step_written(step, written)
}

/// Whether a condition reads what is in a column, rather than only asking
/// about columns with `name` and `kind`.
fn reads_a_column(e: &Expr) -> bool {
    let mut found = false;
    e.walk(&mut |e| found |= matches!(e, Expr::Column(_) | Expr::ColumnValue { .. }));
    found
}

/// What a refusal asking for a conversion shows in place of a value: a
/// number written in the sentence is quoted, since text was meant, and
/// anything else is handed to the conversion.
fn converted(e: &Expr, how: &str) -> String {
    match e {
        Expr::Whole { .. } | Expr::Decimal { .. } if how == "to_text" => format!("\"{}\"", written(e)),
        _ => format!("{how}({})", written(e)),
    }
}

/// Whether one kind is a date and the other a number or a truth, between
/// which no conversion runs (ruled 2026-11-10): "convert one of them first"
/// offered a repair the checker refuses (round 14).
fn date_against_number(a: Type, b: Type) -> bool {
    let date = |t: Type| matches!(t, Type::Date | Type::Timestamp);
    let number = |t: Type| matches!(t, Type::Number | Type::Truth);
    (date(a) && number(b)) || (date(b) && number(a))
}

/// What to do where two kinds meet that cannot: the date's parts, named,
/// where one is a date and no conversion runs, and a conversion otherwise.
fn convert_one(a: Type, b: Type) -> &'static str {
    if date_against_number(a, b) {
        "No word makes a date a number or a number a date, and a date's parts are numbers: `year`, `month` and `day` read them"
    } else {
        "Convert one of them first"
    }
}

/// Text beside a date, as the date it is read as: `"2026-01-15"` is
/// `to_date("2026-01-15")`, and with a time of day it is `to_datetime`.
///
/// **This is the first question most readers ask of a date** (2026-12-22).
/// pandas and dplyr read the text as a date unasked, so `[day] > "2026-01-15"`
/// is what they write, and it was told only "convert one of them first". A
/// text written another way round has no reading of its own, so it is `None`.
fn text_as_date(e: &Expr, beside: Type) -> Option<Expr> {
    let with_time = match e {
        Expr::Text { value, .. } => {
            let year = value.trim().split(|c: char| !c.is_ascii_digit()).next().unwrap_or_default();
            if year.len() != 4 {
                return None;
            }
            value.contains(':')
        }
        _ => beside == Type::Timestamp,
    };
    let word = if with_time { "to_datetime" } else { "to_date" };
    Some(Expr::Call { name: word.to_string(), args: vec![e.clone()], span: e.span() })
}

/// The column a refusal asking for a `sort` names in its example, and what
/// to say before the example where it names none (2026-12-05). It was
/// `[when]` in every such message, a column no table has, while the reader's
/// `gapminder` had `year` beside it: the table's first date, or else a column
/// named for a time, is one the reader can paste. Where no column says it
/// holds the time, `[when]` stays, and the words before the example say what
/// it stands for, so the example is still the message's last.
/// What a refusal for want of an order adds when a `sort` was given and a
/// `pick` or `rename` after it took its column away, so "nothing has said" is
/// not left to stand against the reader's own `sort`.
fn gone_note(lost: &Option<(&'static str, String)>) -> String {
    match lost {
        Some(("rename", key)) => {
            let key = crate::parse::piece(key);
            format!(". The `sort` before it ordered the rows by `[{key}]`, and the `rename` after it gave that column another name, so that order can no longer be read: sort after the `rename`, by the new name")
        }
        // **A column written over keeps its name and loses the order the
        // `sort` gave it** (2026-12-06): the rows are where the `sort` left
        // them, and an engine that reads the order again reads it from the
        // new values.
        Some(("add", key)) => {
            let key = crate::parse::piece(key);
            format!(". The `sort` before it ordered the rows by `[{key}]`, and the `add` after it wrote new values into that column, so that order can no longer be read: give the new values a name of their own, or sort after the `add`")
        }
        Some(("add_combinations", key)) => {
            let key = crate::parse::piece(key);
            format!(". The `sort` before it ordered the rows by `[{key}]`, and the `add_combinations` after it puts its new rows among the old in an order of its own, so that order no longer holds: sort after the `add_combinations`")
        }
        Some(("fill_missing", key)) => {
            let key = crate::parse::piece(key);
            format!(". The `sort` before it ordered the rows by `[{key}]`, and the `fill_missing` after it wrote into that column, so that order can no longer be read: sort after the `fill_missing`")
        }
        Some((verb, key)) => {
            let key = crate::parse::piece(key);
            format!(". The `sort` before it ordered the rows by `[{key}]`, and the `{verb}` after it took that column away, so that order can no longer be read: keep `[{key}]` in the `{verb}`, or sort after it")
        }
        None => String::new(),
    }
}

fn order_by(schema: &Schema) -> (String, &'static str) {
    match order_column(schema) {
        Some(name) => (format!("[{}]", crate::parse::piece(&name)), ""),
        None => ("[when]".to_string(), ", by the column that holds the order"),
    }
}

/// [`order_by`] among the columns that differ inside a step's groups: a sort
/// by a group's own column says nothing about the order inside one, so an
/// example that offered it was refused again when it was followed.
fn order_by_inside(schema: &Schema, groups: &[String]) -> (String, &'static str) {
    order_by(&Schema { columns: schema.columns.iter().filter(|(n, _)| !groups.contains(n)).cloned().collect() })
}

/// The column [`order_by`] names, as a name rather than as written.
fn order_column(schema: &Schema) -> Option<String> {
    // A name is read without the underscores at its ends, so the book's
    // `diary`, whose date is `on_`, is read as `on`.
    let timed = |name: &str| {
        let name = name.to_ascii_lowercase();
        let name = name.trim_matches('_');
        ["year", "month", "week", "day", "date", "time", "when", "period", "quarter", "at", "on"].contains(&name)
            || ["_date", "_time", "_at", "_on", "_year", "_month", "_day"].iter().any(|end| name.ends_with(end))
            || ["date_", "time_"].iter().any(|start| name.starts_with(start))
    };
    schema
        .columns
        .iter()
        .find(|(_, kind)| matches!(kind, Type::Date | Type::Timestamp))
        .or_else(|| schema.columns.iter().find(|(name, _)| timed(name)))
        .map(|(name, _)| name.clone())
}

/// **What a `widen` without `giving` is told to write**, naming the column its
/// names come from. Every such message showed `giving [q1, q2, q3]`, the
/// survey's names, to a reader widening `[region]` (2026-12-05). The values
/// are the data's, which the grammar cannot see, so the example says what
/// its names stand for.
pub(crate) fn say_giving(name: &Pattern) -> String {
    let columns: Vec<String> = name
        .parts
        .iter()
        .filter_map(|part| match part {
            PatternPart::Named(c) => Some(format!("`[{}]`", crate::parse::piece(c))),
            PatternPart::Value => None,
        })
        .collect();
    let from = match columns.as_slice() {
        [] => "the data".to_string(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    };
    format!("Say what it makes with `giving` and the names the values in {from} make, as `giving [q1, q2, q3]` does where they are q1, q2 and q3")
}

/// Choices for a message, the last after "or": `a`, `b` or `c`.
fn or_list(choices: &[String]) -> String {
    match choices {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} or {last}", rest.join(", ")),
    }
}

/// **A test written with a pattern, as the grammar's test that means the same**
/// (2026-12-05). R's `grepl` and stringr's `str_detect` read their pattern as a
/// regular expression, and R's binding read `grepl` as `contains`, which reads
/// text as itself: `grepl("^W", product)` looked for the two characters `^W`
/// and kept no rows, without a word. The binding now reads only a `grepl`
/// whose pattern means the same either way, and hands any other here, in R's
/// own argument order: pattern, column, `ignore.case`, `perl`, `fixed`.
///
/// A pattern that is text with a `^` before it, a `$` after it, or both, or
/// several of those joined by `|`, is a test the grammar has, and the message
/// shows it. Anything more is a pattern language the grammar does not have
/// (§14.1), and the message says where that test is made instead.
fn pattern_test(name: &str, args: &[Expr]) -> Option<String> {
    let yes = |e: Option<&Expr>| matches!(e, Some(Expr::Truth { value: true, .. }));
    let (subject, pattern, ignore, fixed, negate) = match name {
        "grepl" if args.len() >= 2 => (&args[1], &args[0], yes(args.get(2)), yes(args.get(4)), false),
        "str_detect" if args.len() >= 2 => (&args[0], &args[1], false, false, yes(args.get(2))),
        _ => return None,
    };
    // stringr's `fixed("W")` says the pattern is text, as R's `fixed = TRUE`.
    let (pattern, fixed) = match pattern {
        Expr::Call { name, args, .. } if name == "fixed" && args.len() == 1 => (&args[0], true),
        other => (other, fixed),
    };
    let subject = if ignore { format!("lower({})", written(subject)) } else { written(subject) };
    // **`grepl` is named as a pattern, never as a function nobody has**
    // (2026-12-08): R has `grepl`. Each test is shown whole, so each is
    // respelled whole.
    let three = format!("`{subject} contains \"...\"`, `{subject} starts with \"...\"` or `{subject} ends with \"...\"`");
    let Expr::Text { value, .. } = pattern else {
        return Some(format!(
            "`{name}` reads a pattern, and the grammar reads none. Its tests read text as itself, written in double quotes: {three}"
        ));
    };
    let value = if ignore { value.to_lowercase() } else { value.clone() };
    const SPECIAL: &str = ".^$*+?()[]{}|\\";
    // One alternative as a test, or None where it needs more than text and its
    // two ends.
    let one = |alt: &str| -> Option<(&'static str, String)> {
        let (starts, rest) = match alt.strip_prefix('^') {
            Some(rest) => (true, rest),
            None => (false, alt),
        };
        let mut text = String::new();
        let mut ends = false;
        let mut chars = rest.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '\\' => match chars.next() {
                    Some(next) if SPECIAL.contains(next) => text.push(next),
                    _ => return None,
                },
                '$' if chars.peek().is_none() => ends = true,
                c if SPECIAL.contains(c) => return None,
                c => text.push(c),
            }
        }
        if text.is_empty() || text.contains('"') {
            return None;
        }
        let word = match (starts, ends) {
            (true, true) => "is",
            (true, false) => "starts with",
            (false, true) => "ends with",
            (false, false) => "contains",
        };
        Some((word, format!("{subject} {word} \"{text}\"")))
    };
    let tests: Option<Vec<(&'static str, String)>> = if fixed {
        (!value.contains('"')).then(|| vec![("contains", format!("{subject} contains \"{value}\""))])
    } else if value.contains(['(', '[', '{']) {
        None
    } else {
        value.split('|').map(one).collect()
    };
    let Some(tests) = tests else {
        // The pattern is quoted as the text it is: bare, `[a-z]` read as a
        // column and was respelled as one (2026-12-08, found by a review).
        return Some(format!(
            "`{name}` reads a pattern, and the grammar reads none, and `{}` asks more of the text than its tests can. They read text as itself: {three}. A test that needs a pattern is made in R or Python, as a column of yes and no, before the pipeline",
            written(pattern)
        ));
    };
    let mut example = if tests.len() == 1 {
        tests[0].1.clone()
    } else {
        tests.iter().map(|(_, t)| format!("({t})")).collect::<Vec<_>>().join(" or ")
    };
    if negate {
        example = format!("not ({example})");
    }
    // The test is shown, not named: a word beside it was the text form's, and
    // R and Python write `is` as `==`.
    Some(format!(
        "`{name}` reads a pattern, and the grammar reads none, so the text is read as itself: `{example}`"
    ))
}

/// **A function handed several columns is asked of each row** (2026-12-22).
/// `max(v, w)` was told `largest([v])` and `sum(v, w)` was told `total([v])`:
/// each example dropped the second column, and each word reads down a column,
/// where the reader asked across. `None` where only one column was handed.
fn across_the_row(name: &str, args: &[Expr]) -> Option<String> {
    // `pmax(v, w, na.rm = TRUE)`: the word passes over a hole without being told.
    let args: Vec<Expr> = args.iter().filter(|a| !matches!(a, Expr::Truth { .. })).cloned().collect();
    let name = ["np.", "numpy.", "pd."].iter().find_map(|p| name.strip_prefix(p)).unwrap_or(name);
    let columns = args.iter().filter(|a| matches!(a, Expr::Column { .. })).count();
    // numpy's `maximum`, R's `pmax` and Julia's `max` compare with a number too: `pmax(v, 0)`.
    let pairwise = matches!(name, "pmax" | "pmin" | "maximum" | "minimum" | "greatest" | "least" | "fmax" | "fmin" | "max" | "min");
    if args.len() < 2 || columns == 0 || (columns < args.len() && !pairwise) {
        return None;
    }
    let part = |e: &Expr| match e {
        Expr::Arithmetic { .. } => format!("({})", written(e)),
        _ => written(e),
    };
    let sum = || args.iter().map(part).collect::<Vec<_>>().join(" + ");
    // Columns alone are asked for by name, and the word reads across them.
    let named: Vec<String> = args.iter().filter_map(|a| if let Expr::Column(c) = a { Some(format!("\"{}\"", c.text)) } else { None }).collect();
    let across = |word: &str| (named.len() == args.len()).then(|| format!("`{word}(where name is in {{{}}})`", named.join(", ")));
    let choice = |sign: &str| {
        // The other's hole is asked about too, so a row with one value answers
        // it, whichever side holds it.
        let (a, b) = (part(&args[0]), part(&args[1]));
        let hole = if matches!(args[1], Expr::Column { .. }) { format!(" or {b} is missing") } else { String::new() };
        let more = if args.len() > 2 { ". Make that a column first, then compare it with the next one the same way" } else { "" };
        format!("`when({a} {sign} {b}{hole}, {a}, otherwise {b})`{more}")
    };
    Some(match name {
        "sum" => format!("`{}`", sum()),
        "rowSums" | "sum_horizontal" => across("total")?,
        "mean" | "rowMeans" | "mean_horizontal" => across("average")?,
        "max" | "pmax" | "maximum" | "greatest" | "fmax" | "max_horizontal" => across("largest").unwrap_or_else(|| choice(">")),
        "min" | "pmin" | "minimum" | "least" | "fmin" | "min_horizontal" => across("smallest").unwrap_or_else(|| choice("<")),
        _ => return None,
    })
}

/// **What another library has one name for and the grammar says in a few
/// words** (2026-12-22): a variance, a change from the row before, a quarter.
/// Each was answered with the whole list of functions, which holds the words
/// and not the way to put them together.
fn composed(name: &str, args: &[Expr]) -> Option<String> {
    let name = ["np.", "numpy.", "pd."].iter().find_map(|p| name.strip_prefix(p)).unwrap_or(name);
    let x = match args.first() {
        Some(e @ Expr::Arithmetic { .. }) => format!("({})", written(e)),
        Some(e) => written(e),
        None => "[x]".to_string(),
    };
    Some(match name {
        "var" | "variance" | "var_samp" | "nanvar" => format!("power(standard_deviation({x}), 2)"),
        "diff" => format!("{x} - previous({x})"),
        "pct_change" => format!("{x} / previous({x}) - 1"),
        "quarter" | "quarterofyear" => format!("round_above(month({x}) / 3)"),
        "trunc" | "fix" => format!("when({x} < 0, round_above({x}), otherwise round_below({x}))"),
        "na_if" | "nullif" => match args {
            [_, gone] => format!("when({x} is not {}, {x})", written(gone)),
            _ => return None,
        },
        "cut" => format!("when({x} > 100, \"high\", {x} > 50, \"middle\", otherwise \"low\")"),
        _ => return None,
    })
}

/// **What another library has a function for and the grammar says in steps**
/// (2026-12-26). The value that comes most often is a count of each, put in
/// order, and the first of them, and each of the three steps is a word that a
/// reader has already.
fn in_steps(name: &str, args: &[Expr]) -> Option<String> {
    let column = match args.first() {
        Some(Expr::Column(c)) => written(&Expr::Column(c.clone())),
        _ => "[x]".to_string(),
    };
    matches!(name, "mode" | "Mode" | "commonest").then(|| {
        format!(
            "The value that comes most often is found in three steps, and the first counts the rows of each: `then summarize [rows] as row_count() by {column} then sort [rows] descending then take 1`"
        )
    })
}

/// **A question written as a function, where the text form puts its word between
/// the two things it compares** (2026-12-22, found while writing the chapter on
/// `keep`). The text form says `[product] contains "dge"`, so a reader writes
/// `contains([product], "dge")`, and the message said there was no function of
/// that name. In R and Python it *is* a function, and each binding reads it, so
/// one arrives here from them only with the wrong number of arguments, or under
/// another package's name.
///
/// The names are the grammar's own words, and the same questions as dplyr,
/// stringr, pandas and polars call them. A second argument that is not a
/// written value leaves a gap in the example, which is also what a pattern
/// gets, `str_starts(x, "[A-Z]")`: these words read text as itself.
fn question_between(name: &str, args: &[Expr]) -> Option<String> {
    let subject = args.first().map(written).unwrap_or_else(|| "[x]".to_string());
    let text = |word: &str| {
        let value = match args.get(1) {
            Some(Expr::Text { value, .. }) if !value.contains(['"', '\\', '^', '$', '[', '(', '*', '|']) => value.as_str(),
            _ => "...",
        };
        Some(format!("this question about text is written `{subject} {word} \"{value}\"`"))
    };
    match name {
        // Julia's `occursin("es", region)` says what to look for first.
        "occursin" => match args {
            [looked_for, column] => question_between("contains", &[column.clone(), looked_for.clone()]),
            _ => text("contains"),
        },
        "contains" | "str_contains" => text("contains"),
        "starts" | "starts_with" | "startswith" | "startsWith" | "str_starts" => text("starts with"),
        "ends" | "ends_with" | "endswith" | "endsWith" | "str_ends" => text("ends with"),
        "in" | "is_in" | "isin" => {
            // R's `is_in(region, c("West", "East"))` hands one list.
            let set = match args {
                [_, Expr::Call { name, args, .. }] if name == "c" => args,
                _ => args.get(1..).unwrap_or_default(),
            };
            let listed = !set.is_empty() && set.iter().all(|e| matches!(e, Expr::Text { .. }) || e.written_number().is_some());
            let set = if listed { set.iter().map(written).collect::<Vec<_>>().join(", ") } else { "\"...\"".to_string() };
            Some(format!("this question about a set of values is written `{subject} is in {{{set}}}`"))
        }
        "is_missing" => Some(format!("this question about a missing value is written `{subject} is missing`")),
        _ => None,
    }
}

/// God's word for a function another library calls `name`, and an example in
/// the reader's own first argument where the two take the same one.
fn host_word(name: &str, args: &[Expr], kind: &dyn Fn(&Expr) -> Option<Type>) -> Option<(&'static str, String)> {
    // **numpy's, Python's `math`'s and pandas' spellings are the bare name's**
    // (round 18): `np.sqrt(…)` and `math.log(…)` are read whole now, and mean
    // what `sqrt` and `log` do. Behind a prefix, a name can be one of the
    // grammar's own words, `np.log` or `np.median`, and is told that word.
    let name = ["np.", "numpy.", "math.", "pd."].iter().find_map(|p| name.strip_prefix(p)).unwrap_or(name);
    let first = args.first().map(written).unwrap_or_else(|| "[x]".to_string());
    // **The reader's later arguments are carried where every library that
    // spells the name means by them what god's word does** (round 18's
    // staging): `round(x, 1)` was shown `round_to(x, 2)`, the reader's own
    // number replaced by a pattern. Only a written number is carried, since
    // god's word takes these places written out; anything else, and the
    // places where the libraries disagree, keep the pattern.
    let whole = |i: usize| args.get(i).and_then(Expr::written_whole);
    let count = |i: usize| whole(i).filter(|n| *n >= 0);
    // Which part of a date is written first, by lubridate's name for it or by
    // the pattern R's and Python's own functions take.
    let pattern = args.iter().skip(1).find_map(|a| match a {
        Expr::Text { value, .. } => Some(value.trim_start_matches(['%', '-']).to_lowercase()),
        _ => None,
    });
    let order = if name.starts_with("mdy") || pattern.as_ref().is_some_and(|p| p.starts_with(['m', 'b'])) {
        ", \"month first\""
    } else if name.starts_with("dmy") || pattern.as_ref().is_some_and(|p| p.starts_with(['d', 'e'])) {
        ", \"day first\""
    } else {
        ""
    };
    let share = args.get(1).and_then(Expr::written_number);
    let out_of_hundred = format!(", {}", share.unwrap_or(90.0));
    let percentile = format!(", {}", share.map(|s| (s * 1e6).round() / 1e4).unwrap_or(90.0));
    let round_places = match (args.len(), whole(1)) {
        (1, _) => ", 0".to_string(), // `round(x)` is to a whole number everywhere
        (_, Some(p)) => format!(", {p}"),
        _ => ", 2".to_string(),
    };
    let exponent = match args.get(1).and_then(Expr::written_number) {
        Some(n) => format!(", {n}"),
        None => ", 2".to_string(),
    };
    let characters = match count(1) {
        Some(n) => format!(", {n}"),
        None => ", 3".to_string(),
    };
    // A start alone is "to the end" in every library. With a third argument
    // R's `substr` and `str_sub` read a last position and SQL's `substring` a
    // count, and the two agree only from the first character.
    let from = match (args.len(), whole(1).filter(|s| *s >= 1), count(2)) {
        (2, Some(s), _) => format!(", {s}"),
        (3, Some(1), Some(n)) => format!(", 1, {n}"),
        _ => ", 2, 3".to_string(),
    };
    // `ifelse(test, yes, no)` is `when`'s one question and its `otherwise` in
    // every library that spells it so, R's two, numpy's `where` and SQL's
    // `iif`, so the reader's three are carried. `case_when` is shown the shape.
    let choice = match args {
        [_, yes, no] => Some(format!(", {}, otherwise {}", written(yes), written(no))),
        _ => None,
    };
    // **Several questions, each with its answer, are `when`'s pairs** (round
    // 19's findings 4 and 7). R's binding hands `case_when`'s formulas on as
    // their two sides, `case_when(q, a, yes, b)`, and Python's hands numpy's
    // `select` its lists flattened with the default last, `select(q, a, b)`.
    // A pair asked of `yes` is the catch-all, as R's `TRUE ~` is.
    let arms = |pairs: &[Expr], otherwise: Option<String>| -> Option<String> {
        if pairs.is_empty() || pairs.len() % 2 != 0 {
            return None;
        }
        let mut out = Vec::new();
        let mut last = otherwise;
        for pair in pairs.chunks(2) {
            if matches!(pair[0], Expr::Truth { value: true, .. }) {
                last = Some(written(&pair[1]));
                break;
            }
            out.push(format!("{}, {}", written(&pair[0]), written(&pair[1])));
        }
        if out.is_empty() {
            return None;
        }
        Some(match last {
            Some(o) => format!("when({}, otherwise {o})", out.join(", ")),
            None => format!("when({})", out.join(", ")),
        })
    };
    // **numpy's own default is 0** (round 20's finding 4), so where every
    // answer is a number and the reader wrote none, the example's `otherwise`
    // is 0, and pasted it answers what numpy did. Beside answers in text
    // numpy's 0 would be refused again, so none is written there, and dplyr's
    // `case_when` with no `.default` answers missing, as `when` does.
    let numbers = args.iter().skip(1).step_by(2).all(|a| kind(a) == Some(Type::Number));
    let paired = match name {
        "case_when" => arms(args, None),
        "select" if args.len() % 2 == 1 => args.split_last().and_then(|(default, pairs)| arms(pairs, Some(written(default)))),
        "select" => arms(args, numbers.then(|| "0".to_string())),
        _ => None,
    };
    // **numpy's weighted average** (round 20's finding 2): Python hands the
    // weights on as a second argument, and `average` of the first alone,
    // pasted, answered the unweighted mean without a word. A row with no
    // value carries no weight, as every aggregate of god's skips it.
    let part = |e: &Expr| match e {
        Expr::Arithmetic { .. } => format!("({})", written(e)),
        _ => written(e),
    };
    let weighted = match args {
        [value, weight] => Some(format!(
            "total({} * {}) / total(when({} is not missing, {}))",
            part(value),
            part(weight),
            part(value),
            written(weight)
        )),
        _ => None,
    };
    // **The rest of a call, where it holds what god's word takes**, in the order
    // that it takes it: every column of a `coalesce`, the two texts of a
    // `replace`, and the text that a `split` goes by. Where the other library reads
    // a pattern, a text that says more to it than its own letters is left out.
    let plain = |e: &Expr| matches!(e, Expr::Text { value, .. } if !value.contains(['\\', '^', '$', '[', '(', '*', '|', '+', '?', '.']));
    let present = match args {
        [_, _, ..] => format!(", {}", args[1..].iter().map(written).collect::<Vec<_>>().join(", ")),
        _ => ", 0".to_string(),
    };
    let replaced = match args {
        [x, old @ Expr::Text { .. }, new @ Expr::Text { .. }] if name == "replace" || (plain(old) && plain(new)) => {
            Some(format!("replace_text({}, {}, {})", written(x), written(old), written(new)))
        }
        // R's `gsub` and `sub` take the text to look in last.
        [old, new, x] if plain(old) && plain(new) => Some(format!("replace_text({}, {}, {})", written(x), written(old), written(new))),
        _ => None,
    };
    let split = match args {
        [x, by @ Expr::Text { .. }, rest @ ..] if matches!(name, "split" | "split_part") || plain(by) => {
            Some(format!("split_text({}, {}, {})", written(x), written(by), rest.first().and_then(Expr::written_whole).filter(|n| *n > 0).unwrap_or(1)))
        }
        _ => None,
    };
    let divisor = match args.get(1) {
        Some(by) => format!(", {}", written(by)),
        None => ", 7".to_string(),
    };
    let (word, tail): (&'static str, Option<&str>) = match name {
        "round" | "around" => ("round_to", Some(round_places.as_str())),
        "mod" | "fmod" | "rem" => ("remainder", Some(divisor.as_str())),
        "upper" | "uppercase" | "toupper" | "to_uppercase" | "str_to_upper" | "ucase" => ("upper", Some("")),
        "lower" | "lowercase" | "tolower" | "to_lowercase" | "str_to_lower" | "lcase" => ("lower", Some("")),
        "dayofweek" | "day_of_week" | "wday" => ("weekday", Some("")),
        "Date" => ("to_date", Some(order)),
        "DateTime" => ("to_datetime", Some(order)),
        "parse" | "tryparse" => ("to_number", Some("")),
        "log" => ("log", Some("")),
        "median" | "nanmedian" => ("median", Some("")),
        // Every library but numpy's two counts to 1, and numpy's two to 100.
        "quantile" | "quantile_cont" | "nanquantile" | "percentile_cont" | "approx_quantile" | "percentile_approx" => {
            ("percentile", Some(percentile.as_str()))
        }
        "percentile" | "nanpercentile" => ("percentile", Some(out_of_hundred.as_str())),
        "absolute" => ("absolute", Some("")),
        "power" => ("power", Some(exponent.as_str())),
        // R's `if (test) yes else no` arrives as `if(test, yes, no)`, the same
        // three, and was offered the whole word list (2026-12-05).
        "ifelse" | "if_else" | "where" | "iif" | "if" => ("when", choice.as_deref()),
        "case_when" | "select" => ("when", None),
        // numpy's names that have a word (round 19's question 20). `rint`
        // rounds a half to the even neighbour, as R's `round` does, so it is
        // told `round_to`, not read as it.
        "average" | "weighted.mean" | "weighted_mean" if weighted.is_some() => ("total", None),
        "average" => ("average", Some("")),
        "rint" => ("round_to", Some(", 0")),
        "nancumsum" => ("running_total", Some("")),
        "isnan" | "isna" | "isnull" | "is.na" | "is_na" | "is_null" | "ismissing" | "isnothing" => ("is missing", None),
        "notna" | "notnull" => ("is not missing", None),
        "abs" | "fabs" => ("absolute", Some("")),
        "sqrt" => ("square_root", Some("")),
        "pow" => ("power", Some(exponent.as_str())),
        "ln" => ("log", Some("")),
        "log10" => ("log", Some(", 10")),
        "log2" => ("log", Some(", 2")),
        "floor" => ("round_below", Some("")),
        "ceiling" | "ceil" => ("round_above", Some("")),
        // numpy's `nan` forms skip the holes, as every aggregate of god's does,
        // so they are the same word (round 18).
        "mean" | "avg" | "nanmean" => ("average", Some("")),
        "sum" | "nansum" => ("total", Some("")),
        "min" | "amin" | "nanmin" | "minimum" => ("smallest", Some("")),
        "max" | "amax" | "nanmax" | "maximum" => ("largest", Some("")),
        "sd" | "std" | "stddev" | "nanstd" => ("standard_deviation", Some("")),
        "n" | "count" => ("row_count", None),
        // With a table in it, `nrow` is R's own question about that table.
        "nrow" if args.is_empty() => ("row_count", None),
        "n_distinct" | "nunique" | "n_unique" | "unique" => ("unique_count", Some("")),
        "lag" | "shift" => ("previous", Some("")),
        "lead" => ("following", Some("")),
        "cumsum" => ("running_total", Some("")),
        "coalesce" => ("first_present", Some(present.as_str())),
        "nchar" | "length" | "len" | "str_length" => ("characters", Some("")),
        "str_trim" | "strip" | "trimws" => ("trim", Some("")),
        "paste" | "paste0" | "str_c" | "concat" => ("join_text", Some(", \"-\"")),
        "gsub" | "sub" | "str_replace" | "str_replace_all" | "replace" => ("replace_text", None),
        "str_split" | "split_part" | "str_split_i" | "split" => ("split_text", None),
        "substr" | "substring" | "str_sub" | "mid" => ("characters_from", Some(from.as_str())),
        "left" => ("first_characters", Some(characters.as_str())),
        "right" => ("last_characters", Some(characters.as_str())),
        "parse_number" | "extract_numeric" => ("digits_of", Some("")),
        "datediff" | "date_diff" | "difftime" => ("days_between", None),
        "date_add" => ("days_after", None),
        "as.numeric" | "as_numeric" | "to_numeric" | "float" | "int" => ("to_number", Some("")),
        "as.character" | "str" => ("to_text", Some("")),
        "as.Date" | "as_date" | "ymd" | "mdy" | "dmy" => ("to_date", Some(order)),
        "to_datetime" | "as.POSIXct" | "as.POSIXlt" | "as_datetime" | "strptime" | "to_timestamp" | "parse_date_time" | "ymd_hms" | "ymd_hm" | "mdy_hms"
        | "mdy_hm" | "dmy_hms" | "dmy_hm" => ("to_datetime", Some(order)),
        _ => return None,
    };
    let example = match (word, tail) {
        (word, Some(tail)) => format!("{word}({first}{tail})"),
        ("row_count", None) => "row_count()".to_string(),
        ("replace_text", None) => replaced.unwrap_or_else(|| "replace_text([x], \"old\", \"new\")".to_string()),
        ("split_text", None) => split.unwrap_or_else(|| "split_text([x], \"-\", 1)".to_string()),
        ("days_between", None) => "days_between([start], [end])".to_string(),
        ("days_after", None) => "days_after([date], 30)".to_string(),
        ("total", None) => weighted.unwrap_or_else(|| "total([x])".to_string()),
        ("when", None) => paired.unwrap_or_else(|| "when([x] > 10, \"big\", otherwise \"small\")".to_string()),
        ("is missing" | "is not missing", None) => format!("{first} {word}"),
        (word, None) => format!("{word}([x])"),
    };
    // **Another library's name inside another's is told in the grammar's words
    // too** (round 19's finding 9). `round(mean(revenue, na.rm = TRUE), 2)`,
    // the most usual summary line an R reader writes, was shown
    // `round_to(mean([revenue], yes), 2)`: pasted, it was refused a second
    // time, for the `mean`, and showed the reader's `na.rm` as a `yes` they
    // never wrote. Each inner name is written as its own example is.
    let mut example = example;
    for arg in args {
        arg.walk(&mut |e| {
            if let Expr::Call { name, args, .. } = e {
                if vocabulary::lookup(name).is_none() {
                    if let Some((_, inner)) = host_word(name, args, kind) {
                        example = example.replace(&written(e), &inner);
                    }
                }
            }
        });
    }
    Some((word, example))
}

/// **`+` between pieces of text puts them together in pandas and polars**
/// (2026-12-22), and the message named a conversion and a comparison, neither
/// of them the wish. The whole chain is one `join_text`, its pieces in the
/// reader's order, with a number among them written as text first. `None`
/// where fewer than two pieces are text: `[price] + 1` with the price held as
/// text is a reader who wants a number, and is told to convert it.
fn text_chain(expr: &Expr, schema: &Schema) -> Option<String> {
    fn pieces<'a>(e: &'a Expr, out: &mut Vec<&'a Expr>) {
        match e {
            Expr::Arithmetic { op: Arith::Add, left, right, .. } => {
                pieces(left, out);
                pieces(right, out);
            }
            other => out.push(other),
        }
    }
    let mut all = Vec::new();
    pieces(expr, &mut all);
    let mut text = 0;
    let mut said = Vec::new();
    for piece in all {
        match type_of(piece, schema).ok()? {
            Type::Text => {
                text += 1;
                said.push(written(piece));
            }
            _ => said.push(format!("to_text({})", written(piece))),
        }
    }
    (text >= 2).then(|| format!("join_text({})", said.join(", ")))
}

/// **What a count beside a date and a time is, said** (round 20's question
/// 17): `days_after` counts days and reads the date alone, where R's own
/// arithmetic on a date and a time counts seconds. So R's `at + 3600`, an hour
/// on, was told the date 3600 days on without a word about either. Said after
/// the example, so the example stays the first thing quoted.
fn on_a_time(kind: Type) -> (&'static str, &'static str) {
    if kind == Type::Timestamp {
        (", with the time of day dropped", ". `days_after` counts days, where R counts seconds beside a date and a time")
    } else {
        ("", "")
    }
}

/// **A date with several counts of days put on or taken off, one after the
/// other** (round 20's finding 9): `[d] - [revenue] - [cost]` was told the
/// first subtraction alone, and pasted, was refused again for the rest. The
/// whole chain is one `days_after`, its counts summed in the reader's order,
/// under a caret on all of it. `None` where it is not such a chain, or only
/// one step of one, which the date arm tells as it always has.
fn date_chain(expr: &Expr, schema: &Schema) -> Option<String> {
    let mut steps = Vec::new();
    let mut at = expr;
    while let Expr::Arithmetic { op: op @ (Arith::Add | Arith::Subtract), left, right, .. } = at {
        steps.push((*op, right.as_ref()));
        at = left;
    }
    if steps.len() < 2 {
        return None;
    }
    let kind = type_of(at, schema).ok()?;
    if !matches!(kind, Type::Date | Type::Timestamp) {
        return None;
    }
    steps.reverse();
    let mut counts = String::new();
    for (i, (op, count)) in steps.iter().enumerate() {
        if !type_of(count, schema).ok()?.agrees_with(Type::Number) {
            return None;
        }
        let part = match count {
            Expr::Arithmetic { op: Arith::Add | Arith::Subtract, .. } => format!("({})", written(count)),
            _ => written(count),
        };
        counts.push_str(&match (i, op) {
            (0, Arith::Add) => written(count),
            (0, _) => match count.written_number() {
                Some(n) => format!("{}", -n),
                None => format!("0 - {part}"),
            },
            (_, Arith::Add) => format!(" + {part}"),
            _ => format!(" - {part}"),
        });
    }
    let (date, what) = if kind == Type::Timestamp {
        (format!("to_date({})", written(at)), "this is a date and a time, which holds none")
    } else {
        (written(at), "this is a date, which holds none")
    };
    let way = if steps.iter().all(|(op, _)| *op == Arith::Subtract) { "before" } else { "on" };
    let (dropped, seconds) = on_a_time(kind);
    Some(format!("{what}. The date so many days {way}{dropped}: `days_after({date}, {counts})`{seconds}"))
}

/// The word that writes a hole of a kind. A truth has no such word, and a
/// value nothing gives a kind has three.
fn conversion_for(kind: Type) -> Option<&'static str> {
    match kind {
        Type::Number => Some("to_number"),
        Type::Text => Some("to_text"),
        Type::Date => Some("to_date"),
        Type::Timestamp => Some("to_datetime"),
        _ => None,
    }
}

/// The hole a kind is written with, standing where a written `missing` was.
fn typed_hole(kind: Type, at: &Expr) -> Option<Expr> {
    let conversion = conversion_for(kind)?;
    Some(Expr::Call { name: conversion.to_string(), args: vec![at.clone()], span: at.span() })
}

/// The kind a written `missing` takes in a function's place, where the place
/// says it: text to change, a date to read a part of, a number to total or
/// to count pieces by. A place that hands back the kind it is given says
/// none, and is shown all three.
fn hole_place(name: &str, i: usize) -> Option<Type> {
    match (name, i) {
        ("split_text", 2) | ("days_after", 1) => Some(Type::Number),
        (
            "lower" | "upper" | "trim" | "characters" | "replace_text" | "split_text" | "join_text" | "first_characters" | "last_characters"
            | "characters_from" | "digits_of",
            _,
        ) => Some(Type::Text),
        ("year" | "month" | "day" | "weekday" | "days_between" | "days_after", _) => Some(Type::Date),
        ("hour", _) => Some(Type::Timestamp),
        (
            "total" | "average" | "median" | "percentile" | "standard_deviation" | "round_below" | "round_above" | "remainder" | "running_total" | "round_to"
            | "absolute" | "square_root" | "power" | "log",
            _,
        ) => Some(Type::Number),
        _ => None,
    }
}

/// **A value carried into a step of its own carries its holes typed**
/// (round 16). `rolling(average([revenue] + missing), 3)` was shown `then add
/// [v] as [revenue] + missing then …`, and the operator rule refuses that
/// `add`, so the example led to a second refusal about words the checker had
/// already read; `previous([cost] + missing, 1)`'s sort did the same. Each
/// written `missing` takes the kind its place wants, a comparison's from its
/// other side, as the operator and function rules show it. What gives a hole
/// no kind, a question's side or a place of any kind, is left as written.
fn typed_holes(e: &Expr, wants: Option<Type>, schema: &Schema) -> Expr {
    let known = |x: &Expr| match x {
        Expr::Missing { .. } => None,
        _ => check_expr(x, schema).ok().filter(|k| conversion_for(*k).is_some()),
    };
    let boxed = |x: &Expr, wants: Option<Type>| Box::new(typed_holes(x, wants, schema));
    match e {
        Expr::Missing { .. } => wants.and_then(|k| typed_hole(k, e)).unwrap_or_else(|| e.clone()),
        Expr::Arithmetic { op, left, right, span } => Expr::Arithmetic {
            op: *op,
            left: boxed(left, Some(Type::Number)),
            right: boxed(right, Some(Type::Number)),
            span: *span,
        },
        Expr::Compare { op, left, right, span } => {
            let other = known(right).or_else(|| known(left)).or(Some(Type::Number));
            Expr::Compare { op: *op, left: boxed(left, other), right: boxed(right, other), span: *span }
        }
        Expr::TextTest { op, left, value, span } => Expr::TextTest {
            op: *op,
            left: boxed(left, Some(Type::Text)),
            value: boxed(value, Some(Type::Text)),
            span: *span,
        },
        Expr::Call { name, args, span } if !matches!(name.as_str(), "to_number" | "to_text" | "to_date" | "to_datetime") => Expr::Call {
            name: name.clone(),
            args: args.iter().enumerate().map(|(i, a)| typed_holes(a, hole_place(name, i), schema)).collect(),
            span: *span,
        },
        Expr::Rolling { agg, agg_span, args, count, span } => Expr::Rolling {
            agg: agg.clone(),
            agg_span: *agg_span,
            args: args.iter().map(|a| typed_holes(a, Some(Type::Number), schema)).collect(),
            count: count.clone(),
            span: *span,
        },
        _ => e.clone(),
    }
}

/// A step with every value's holes typed, for an example that shows the
/// reader's whole step again.
fn typed_step(step: &Step, schema: &Schema) -> Step {
    let mut step = step.clone();
    match &mut step {
        Step::Keep { condition, .. } => *condition = typed_holes(condition, None, schema),
        Step::Add { values, .. } | Step::Summarize { values, .. } | Step::FillMissing { values, .. } => {
            for v in values.iter_mut() {
                v.value = typed_holes(&v.value, None, schema);
            }
        }
        _ => {}
    }
    step
}

/// **An operator handed a written `missing` is refused, as a function handed
/// one is** (2026-11-12).
/// `[revenue] + missing` answered missing on every row, and pandas could not
/// run sixteen of the seventeen operators, printed as `d["revenue"] + None`.
/// The example is the reader's own, the hole given the other side's kind,
/// which every library runs; `and`, `or` and `not` take questions, and no
/// word writes a hole for one, so they are told to ask one.
fn operator_handed_missing(word: &str, whole: &Expr, sides: &[&Expr], wants: Option<Type>, schema: &Schema) -> Result<(), Diagnostic> {
    let is_hole = |e: &Expr| matches!(e, Expr::Missing { .. });
    if !sides.iter().any(|e| is_hole(e)) {
        return Ok(());
    }
    if matches!(word, "and" | "or" | "not") {
        let what = if word == "not" { "turns a question around" } else { "joins two questions" };
        return Err(Diagnostic::illegal(
            format!("`{word}` {what}, and `missing` is a hole, not a question. Ask a question in its place"),
            whole.span(),
        ));
    }
    // The kind the hole takes: the operator's own, or the other side's.
    let kind = match wants {
        Some(kind) => kind,
        None => {
            let mut kind = Type::Unknown;
            for side in sides.iter().filter(|e| !is_hole(e)) {
                kind = check_expr(side, schema)?;
            }
            kind
        }
    };
    let typed = |kind: Type| -> Option<String> {
        let mut out = whole.clone();
        let mut ok = true;
        let mut fill = |e: &mut Expr| {
            if is_hole(e) {
                match typed_hole(kind, e) {
                    Some(hole) => *e = hole,
                    None => ok = false,
                }
            }
        };
        match &mut out {
            Expr::Arithmetic { left, right, .. } | Expr::Compare { left, right, .. } => {
                fill(left);
                fill(right);
            }
            Expr::TextTest { left, value, .. } => {
                fill(left);
                fill(value);
            }
            Expr::In { left, .. } => fill(left),
            _ => ok = false,
        }
        ok.then(|| format!("`{}`", written(&out)))
    };
    let examples: Vec<String> = if kind == Type::Unknown {
        [Type::Number, Type::Text, Type::Date].into_iter().filter_map(typed).collect()
    } else {
        typed(kind).into_iter().collect()
    };
    let lead = format!("`{word}` is handed `missing` here, a hole with no kind, so it answers missing on every row");
    Err(Diagnostic::illegal(
        if examples.is_empty() {
            format!("{lead}. Compare the column with a value instead")
        } else {
            format!("{lead}. Write the hole with its kind: {}", or_list(&examples))
        },
        whole.span(),
    ))
}

/// **A part of a date read from a column with nothing in it** (2026-12-22).
///
/// Every other word takes an empty column as it is and answers missing. The
/// five date parts are the exception, and it is DuckDB's: `year` is defined for
/// a date, for a date and a time and for a length of time, and of a column with
/// no kind it cannot say which was meant. Converted, it can.
fn empty_date(word: &str, of: &Expr, schema: &Schema) -> Result<(), Diagnostic> {
    let Expr::Column(column) = of else { return Ok(()) };
    if !matches!(schema.held(&column.text), Some(Type::Empty(_))) {
        return Ok(());
    }
    let column = crate::parse::piece(&column.text);
    let conversion = if word == "hour" { "to_datetime" } else { "to_date" };
    let repair = format!("Convert it first: `{word}({conversion}([{column}]))`");
    Err(Diagnostic::illegal(
        format!("`{word}` reads part of a date, and every value in `[{column}]` is missing, so nothing says it holds dates. {repair}"),
        of.span(),
    ))
}

/// The numbers a date does hold, each asked of the reader's own date, for a
/// refusal that has just said it holds no number.
fn date_parts(e: &Expr) -> String {
    let d = written(e);
    format!("Its parts are numbers: `year({d})`, `month({d})` or `day({d})`")
}

/// **A written `missing` that nothing gives a kind**, and where the reader
/// would say which.
///
/// `add [a] as missing` came back a number in R and text in Python, and each
/// printer picked another: a truth in dplyr, `Null` in polars, `void` in
/// Spark (round 13). Where something beside it says what it is a hole in — a
/// `when`'s other answers, `first_present`'s other values, the column
/// `fill_missing` fills — it takes that kind, and every engine agrees. The
/// other side of `+` used to be on that list; an operator handed one is
/// refused now, as a function is (round 15). Standing for a whole value, or with every answer around it
/// `missing` too, nothing does. The place given is the first `missing` such a
/// value holds, which is where a conversion makes it one kind.
fn kindless_missing(value: &Expr) -> Option<Span> {
    let missing = |e: &Expr| matches!(e, Expr::Missing { .. });
    let first = match value {
        Expr::Missing { span } => return Some(*span),
        Expr::When { arms, otherwise, .. }
            if arms.iter().all(|(_, then)| missing(then)) && otherwise.as_deref().map_or(true, missing) =>
        {
            arms.first().map(|(_, then)| then)
        }
        Expr::Lookup { pairs, otherwise, .. } if pairs.iter().all(|(_, to)| missing(to)) && missing(otherwise) => {
            pairs.first().map(|(_, to)| to)
        }
        Expr::Call { name, args, .. } if name == "first_present" && args.iter().all(missing) => args.first(),
        _ => None,
    };
    first.map(|e| e.span())
}

/// The refusal for a value [`kindless_missing`] found.
fn kindless_refusal(at: Span) -> Diagnostic {
    Diagnostic::illegal(
        "nothing here says what kind of column this `missing` is a hole in, and each language would choose its own. Say which: `to_number(missing)`, `to_text(missing)` or `to_date(missing)`",
        at,
    )
}

/// A column no table has, standing for one an example makes.
fn made(text: &str) -> Expr {
    Expr::Column(Name { text: text.to_string(), span: Span::new(0, 0) })
}

/// Where a caret goes under a value an example replaces. A bare column's takes
/// in its brackets: under the name alone, `12` put in its place read `[12]`.
/// The reader's value made a question of its own kind, for `and`, `or` and
/// `not` to join or turn around: a number against a number, text against
/// text, and anything else asked whether it is missing.
///
/// **The reader's value, not `[column]`**: `[revenue] and [cost] > 1` was told
/// `[column] is "value"`, a text question for a number column the refusal had
/// just named, under a caret inside the brackets.
fn made_a_question(side: &Expr, kind: Type) -> String {
    let theirs = written(side);
    if kind.agrees_with(Type::Number) {
        format!("{theirs} > 10")
    } else if kind.agrees_with(Type::Text) {
        format!("{theirs} is \"value\"")
    } else {
        format!("{theirs} is missing")
    }
}

fn caret_of(e: &Expr) -> Span {
    match e {
        Expr::Column(c) if !crate::parse::needs_quotes(&c.text) && c.span.start > 0 => {
            Span::new(c.span.start - 1, c.span.len + 2)
        }
        _ => e.span(),
    }
}

/// **A column written where a name or a kind is compared is the reader's text
/// in brackets**: `pick where not (name is [region])` means `"region"`. So the
/// example is the reader's whole condition with that one part quoted, and the
/// caret is under the whole of it. The general example, `kind is "number"`,
/// fitted under the part, and put over the whole condition it dropped the
/// reader's `not` and picked the columns they had left out.
///
/// **Anything else on the right is written in quotes too**: a number as itself,
/// `name is 3` as `name is "3"`, and what cannot be read before the query as
/// the general example for its side, so `not (name is 3)` keeps its `not`.
fn quoted_whole(condition: &Expr, refusal: Diagnostic) -> Diagnostic {
    let Some(at) = refusal.span else { return refusal };
    if !refusal.message.starts_with("this compares a column against text") {
        return refusal;
    }
    let mut quoted = None;
    let mut in_words = false;
    condition.walk(&mut |e| {
        if let Expr::Compare { op, left, right, span } = e {
            if *span != at {
                return;
            }
            // **The reader's own word where they wrote one, and the rule in
            // words where they did not**: `name is name` and `name is
            // when(…)` were told `name is "revenue"`, which picked a column
            // the reader never named.
            let value = match (right.as_ref(), unfold(left.as_ref()).0) {
                (Expr::Column(c), _) => c.text.clone(),
                (Expr::Whole { .. } | Expr::Decimal { .. }, Expr::ColumnName { .. }) => written(right),
                (Expr::ColumnName { .. }, Expr::ColumnName { .. }) => "name".to_string(),
                (Expr::ColumnKind { .. }, Expr::ColumnName { .. }) => "kind".to_string(),
                (_, Expr::ColumnKind { .. }) => "number".to_string(),
                _ => {
                    in_words = true;
                    return;
                }
            };
            let text = Expr::Text { value, span: right.span() };
            quoted = Some(Expr::Compare { op: *op, left: left.clone(), right: Box::new(text), span: *span });
        }
    });
    match quoted {
        Some(with) => Diagnostic::illegal(
            format!(
                "this compares a column against text, written in double quotes: `{}`",
                written(&replaced(condition, at, &with))
            ),
            condition.span(),
        ),
        None if in_words => Diagnostic::illegal(
            "this compares a column's name against text written in double quotes, and a value computed from the rows cannot stand there, because the columns are chosen before any row is read",
            at,
        ),
        None => refusal,
    }
}

/// The two things a column can be asked about without looking at a row: what it
/// is called, and what it holds.
fn holds_for(condition: &Expr, name: &str, kind: Type) -> Result<bool, Diagnostic> {
    match condition {
        Expr::TextTest { op, left, value, span } => {
            let (subject, fold) = unfold(left.as_ref());
            let Expr::ColumnName { .. } = subject else {
                // The reader's own test, asked of the name.
                return Err(Diagnostic::illegal(
                    format!(
                        "`pick where` asks about a column's name, so the thing being tested is `name`: `{}`",
                        written(&replaced(condition, left.span(), &Expr::ColumnName { span: left.span() }))
                    ),
                    *span,
                ));
            };
            let Expr::Text { value: text, .. } = value.as_ref() else {
                // The reader's own value, in quotes: `name starts with 3` was told
                // `"q"`, where `name is 3` was told its own `"3"`, and so was
                // `name starts with [region]`, where `name is [region]` was told
                // `"region"`. A value worked out from the rows has no text to
                // quote, so the rule is said in words: `"q"` picked every
                // `q…` column of a table that had them.
                let theirs = match value.as_ref() {
                    Expr::Whole { .. } | Expr::Decimal { .. } => Some(written(value)),
                    Expr::Column(c) => Some(c.text.clone()),
                    Expr::ColumnName { .. } => Some("name".to_string()),
                    Expr::ColumnKind { .. } => Some("kind".to_string()),
                    _ => None,
                };
                let Some(theirs) = theirs else {
                    return Err(Diagnostic::illegal(
                        "this compares a name against text written in double quotes, and a value computed from the rows cannot stand there, because the columns are chosen before any row is read",
                        *span,
                    ));
                };
                let quoted = Expr::Text { value: theirs, span: value.span() };
                let shown = written(&replaced(condition, value.span(), &quoted));
                return Err(Diagnostic::illegal(
                    format!("this compares a name against text, written in double quotes: `{shown}`"),
                    *span,
                ));
            };
            let value = text;
            let name = fold(name);
            Ok(match op {
                TextOp::Starts => name.starts_with(value.as_str()),
                TextOp::Ends => name.ends_with(value.as_str()),
                TextOp::Contains => name.contains(value.as_str()),
            })
        }
        Expr::Logic { op, left, right, .. } => {
            let l = holds_for(left, name, kind)?;
            let r = holds_for(right, name, kind)?;
            Ok(match op {
                Logic::And => l && r,
                Logic::Or => l || r,
            })
        }
        Expr::Not { inner, .. } => Ok(!holds_for(inner, name, kind)?),
        Expr::Compare { op, left, right, span } => {
            let Expr::Text { value, .. } = right.as_ref() else {
                return Err(Diagnostic::illegal(
                    "this compares a column against text, written in double quotes: `name is \"revenue\"`, or `kind is \"number\"`",
                    *span,
                ));
            };
            // What is being compared: the column's name, or what it holds,
            // either of them possibly with its case folded.
            let subject = match unfold(left.as_ref()) {
                // `name is "revenue"` is worth allowing: it is how someone asks
                // for one exact name inside a longer condition.
                (Expr::ColumnName { .. }, fold) => fold(name),
                (Expr::ColumnKind { .. }, fold) => {
                    let known = Type::words();
                    if !known.contains(&value.as_str()) {
                        return Err(Diagnostic::illegal(
                            format!(
                                "a column holds one of {}, and `\"{value}\"` is none of them",
                                list(&known.iter().map(|w| format!("`{w}`")).collect::<Vec<_>>())
                            ),
                            right.span(),
                        ));
                    }
                    fold(kind.word())
                }
                // The reader's own comparison, asked of the name: `value is
                // "x"` was told `kind is "number"`, which chose every number
                // column on a table that had one.
                _ => {
                    return Err(Diagnostic::illegal(
                        format!(
                            "the `where` that chooses columns asks about `name` or `kind`: `{}`",
                            written(&replaced(condition, left.span(), &Expr::ColumnName { span: left.span() }))
                        ),
                        *span,
                    ))
                }
            };
            Ok(match op {
                Compare::Is => subject == *value,
                Compare::IsNot => subject != *value,
                _ => {
                    return Err(Diagnostic::illegal(
                        "this is text, so it can be `is`, `is not`, `starts with`, `ends with` or `contains`, and not put in order",
                        *span,
                    ))
                }
            })
        }
        // `name is in {"q1", "q2"}`, the columns named one by one.
        Expr::In { left, set, negated, .. } if matches!(unfold(left.as_ref()).0, Expr::ColumnName { .. } | Expr::ColumnKind { .. }) => {
            let mut found = false;
            for member in set {
                let one = Expr::Compare { op: Compare::Is, left: left.clone(), right: Box::new(member.clone()), span: member.span() };
                found |= holds_for(&one, name, kind)?;
            }
            Ok(found != *negated)
        }
        // A value on its own is the reader's text for a name, in quotes.
        other @ (Expr::Text { .. } | Expr::Whole { .. } | Expr::Decimal { .. }) => {
            let text = match other {
                Expr::Text { value, .. } => value.clone(),
                _ => written(other),
            };
            Err(Diagnostic::illegal(
                format!("the `where` that chooses columns asks about a column's name or what it holds, with `name` or `kind`: `name is \"{text}\"`"),
                other.span(),
            ))
        }
        // **A column alone is the reader's name for one**, quoted under a caret
        // on its brackets. Anything else is the rule in words: `pick where
        // name starts with "q"` was shown for `name`, `kind`, `missing` and `-3`
        // alike, and picked the manual's `q…` columns where a table had them.
        Expr::Column(c) => Err(Diagnostic::illegal(
            format!(
                "the `where` that chooses columns asks about a column's name or what it holds, with `name` or `kind`: `name is \"{}\"`",
                c.text
            ),
            caret_of(condition),
        )),
        // A pattern asked of the name, `grepl("^q", name)`, is told the test
        // it means, as it is in a `keep`.
        Expr::Call { name, args, span } if pattern_test(name, args).is_some() => {
            Err(Diagnostic::illegal(pattern_test(name, args).unwrap_or_default(), *span))
        }
        other => Err(Diagnostic::illegal(
            "the `where` that chooses columns asks a question about each column's name or what it holds, with `name` or `kind`, such as whether the name starts with some text, and joins questions with `and`, `or` and `not`",
            other.span(),
        )),
    }
}

/// Where a bare `row_number()` sits in this step, if one does.
///
/// Only the values of `add` are searched, because that is the only step a window
/// may stand in at all; `summarize` and `keep` refuse one outright, with their
/// own messages, and reporting the order first would send someone to add a sort
/// that will not help.
/// **`rank` is the only window that is told its own order**, so it is the only
/// one missing from this. Every other one means something *so far* or *next
/// along*, and neither means anything until a `sort` has said in what order.
/// The first `rolling` in a step whose aggregate reads a computed value, with
/// where that value is and the value itself.
fn computed_rolling(step: &Step) -> Option<(Span, Expr)> {
    let Step::Add { values, .. } = step else {
        return None;
    };
    let mut found = None;
    for Named { value, .. } in values {
        value.walk(&mut |e| {
            if let Expr::Rolling { args, .. } = e {
                if let Some(first) = args.first().filter(|a| !matches!(a, Expr::Column(_))) {
                    found = found.take().or_else(|| Some((first.span(), first.clone())));
                }
            }
        });
    }
    found
}

/// **The value an `add where` makes of each column is read too** (2026-12-06):
/// `add where name starts with "rev" as running_total(value) by [region]` was
/// handed to the engine with no sort, and `previous(value)` became a `lag`
/// over no order at all.
fn window_needing_order(step: &Step) -> Option<(&'static str, Span)> {
    let Step::Add { values, across, .. } = step else {
        return None;
    };
    let mut found = None;
    for value in values.iter().map(|v| &v.value).chain(across.iter().map(|rule| &rule.value)) {
        value.walk(&mut |e| {
            let needs = match e {
                Expr::Window { kind: Window::RowNumber, span, .. } => {
                    Some(("row_number()", *span))
                }
                // A window of the last n rows means nothing until something
                // has said which way the rows run, the same as a total so far.
                Expr::Rolling { span, .. } => Some(("rolling(...)", *span)),
                Expr::Call { name, span, .. }
                    if matches!(
                        name.as_str(),
                        "running_total" | "previous" | "following" | "latest"
                    ) =>
                {
                    Some((
                        match name.as_str() {
                            "running_total" => "running_total(...)",
                            "previous" => "previous(...)",
                            "latest" => "latest(...)",
                            _ => "following(...)",
                        },
                        *span,
                    ))
                }
                _ => None,
            };
            if found.is_none() {
                found = needs;
            }
        });
    }
    found
}

/// The words that read the rows in the order they are already in, without
/// asking for a sort: an ungrouped `take`, and `first`, `last` and, where a
/// `sort` before the join gave it an order to follow, `join_rows`.
///
/// That order is the table's own as it arrived, or one a step settled, and
/// both are the same on every engine. **A `join` breaks that**: it hands its
/// rows back in the order the engine matched them, which differs between
/// engines and between R and Python on one engine. `take 3` after a join gave
/// three different rows in the two languages, and `first` and `last` by a
/// group traded values, from one sentence over one table.
fn reads_rows_in_order(step: &Step, join_rows: bool) -> Option<(&'static str, Span)> {
    let mut found: Option<(&'static str, Span)> = None;
    let mut look = |e: &Expr| {
        if found.is_some() {
            return;
        }
        if let Expr::Call { name, span, .. } = e {
            found = match name.as_str() {
                "first" => Some(("first(...)", *span)),
                "last" => Some(("last(...)", *span)),
                "join_rows" if join_rows => Some(("join_rows(...)", *span)),
                _ => None,
            };
        }
    };
    match step {
        // A grouped `take`, `take_last` and `with ties` already demand a sort
        // of their own, so the plain `take` is the one left to ask about.
        Step::Take { by, last: false, ties: false, span, .. } if by.is_empty() => {
            return Some(("take", *span));
        }
        Step::Add { values, across, .. } | Step::Summarize { values, across, .. } => {
            for Named { value, .. } in values {
                value.walk(&mut look);
            }
            for rule in across {
                rule.value.walk(&mut look);
            }
        }
        Step::Widen { value, missing, .. } => {
            value.walk(&mut look);
            if let Some(missing) = missing {
                missing.walk(&mut look);
            }
        }
        _ => {}
    }
    found
}

/// A `first` or `last` in a step that groups its rows: a `summarize` or an
/// `add` with a `by`, and every `widen`, whose cells are its groups. A
/// `rolling` carries its own demand for a sort, refused before this is asked.
/// Names as the reader wrote them, `[cost]` or `[cost]` and `[notes]`.
fn bracketed<'a>(names: impl Iterator<Item = &'a Name>) -> String {
    let each: Vec<String> = names.map(|n| format!("`[{}]`", crate::parse::piece(&n.text))).collect();
    match each.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    }
}

/// The table's columns other than the ones named, in the table's order.
fn columns_but<'a>(schema: &Schema, named: impl Iterator<Item = &'a Name>) -> Vec<Name> {
    let named: Vec<&str> = named.map(|n| n.text.as_str()).collect();
    schema
        .columns
        .iter()
        .filter(|(n, _)| !named.contains(&n.as_str()))
        .map(|(n, _)| Name { text: n.clone(), span: Span::new(0, 0) })
        .collect()
}

/// The columns that make a step's groups: a `summarize` or an `add` by its
/// `by`, and a `widen` by its `by` and the columns its names come from.
fn group_columns(step: &Step) -> Vec<String> {
    match step {
        Step::Add { by, .. } | Step::Summarize { by, .. } => by.iter().map(|b| b.text.clone()).collect(),
        Step::Widen { name, by, .. } => by
            .iter()
            .map(|b| b.text.clone())
            .chain(name.parts.iter().filter_map(|p| match p {
                crate::plan::PatternPart::Named(c) => Some(c.clone()),
                crate::plan::PatternPart::Value => None,
            }))
            .collect(),
        _ => Vec::new(),
    }
}

/// The columns that make a step's groups where it reads rows in their order:
/// a grouped `take` by its `by`, and every other step as [`group_columns`].
fn order_groups(step: &Step) -> Vec<String> {
    match step {
        Step::Take { by, .. } => by.iter().map(|b| b.text.clone()).collect(),
        _ => group_columns(step),
    }
}

/// The step as the reader wrote it, for an example that hands it back, with
/// the `by` the checker gave a `widen` that said none written in, as the
/// assumption beside the refusal says it.
fn as_written(reader: &Step, checked: &Step) -> Step {
    let mut shown = reader.clone();
    if let (Step::Widen { by, .. }, Step::Widen { by: given, .. }) = (&mut shown, checked) {
        if by.is_empty() {
            by.clone_from(given);
        }
    }
    shown
}

/// The refusal for a step that reads each group's rows in their order after a
/// `sort` whose every key is one of the group's own columns, and so the same in
/// every row of a group.
///
/// **The example mends the `sort`, and the caret is on it** (2026-12-06). The
/// caret was on the step that reads the order and the example was a `sort`, so
/// put where the caret pointed it took the reader's `take` away, and the
/// sentence was accepted without it. The `sort` keeps its own directions and its
/// `missing first`, and gains one column that differs inside a group: one the
/// table had where the `sort` stands and still has here, a date first.
///
/// **A `widen` that said no `by` is mended there instead.** Its cells are told
/// apart by every column it does not read, the sort's own among them, and the
/// column a reader sorted by is not one they meant to widen by: `sort
/// [ordered_on] then widen name [product], value first([revenue])` made one cell
/// for each day, and the `sort` ordered nothing inside one.
#[allow(clippy::too_many_arguments)]
fn sorted_by_the_groups(
    word: &str,
    reader: &Step,
    checked: &Step,
    groups: &[String],
    sort_keys: &[String],
    sort: &Step,
    at_sort: &Schema,
    schema: &Schema,
) -> Diagnostic {
    let keys = sort_keys.iter().map(|k| format!("`[{}]`", crate::parse::piece(k))).collect::<Vec<_>>().join(" and ");
    if let (Step::Widen { by: said_by, .. }, Step::Widen { name, by: given, .. }) = (reader, checked) {
        let named: Vec<&String> = name
            .parts
            .iter()
            .filter_map(|p| match p {
                PatternPart::Named(c) => Some(c),
                PatternPart::Value => None,
            })
            .collect();
        let left: Vec<Name> = given.iter().filter(|b| !sort_keys.contains(&b.text)).cloned().collect();
        if said_by.is_empty() && !left.is_empty() && sort_keys.iter().any(|k| !named.contains(&k)) {
            let mut mended = reader.clone();
            if let Step::Widen { by, .. } = &mut mended {
                *by = left;
            }
            let among = given
                .iter()
                .filter(|b| sort_keys.contains(&b.text))
                .map(|b| format!("`[{}]`", crate::parse::piece(&b.text)))
                .collect::<Vec<_>>()
                .join(" and ");
            return Diagnostic::illegal(
                format!("`widen` was not told `by`, so each cell takes the rows that agree on every other column, {among} among them, and the `sort` before it orders the rows by {keys}, which is the same in every row of a cell, so `{word}` has no order inside one to read. Say which rows go together, leaving the order out: `{}`", said(&mended)),
                checked.span(),
            );
        }
    }
    // A column that differs inside a group: one the `sort` can name, and one
    // still here for the step that reads the order.
    let differs = Schema {
        columns: at_sort.columns.iter().filter(|(n, _)| !groups.contains(n) && schema.get(n).is_some()).cloned().collect(),
    };
    let (_, by_what) = order_by(&differs);
    let mut mended = sort.clone();
    if let Step::Sort { keys: written, .. } = &mut mended {
        let text = order_column(&differs).unwrap_or_else(|| "when".to_string());
        written.push(SortKey::new(Name { text, span: sort.span() }, false));
    }
    Diagnostic::illegal(
        format!("`{word}` reads each group's rows in their order, and this `sort`, before it, orders the rows by {keys}, which is the same in every row of a group, so it says nothing about the order inside one. Sort by a column that differs inside a group as well{by_what}: `{}`", said(&mended)),
        sort.span(),
    )
}

/// A `first`, a `last` or a `join_rows`, grouped or not, that reads a column
/// whose values differ inside its group, in a step that makes values: what
/// an order lost since its `sort` leaves without an answer. `first(2)`, and
/// `first([region])` by `[region]`, are the same whatever the order.
fn read_in_lost_order(step: &Step) -> Option<(&'static str, Span)> {
    let groups = group_columns(step);
    let mut found = None;
    let mut look = |e: &Expr| {
        if let (None, Expr::Call { name, span, args }) = (&found, e) {
            let word = match name.as_str() {
                "first" => "first",
                "last" => "last",
                "join_rows" => "join_rows",
                _ => return,
            };
            let mut reads = false;
            for a in args {
                a.walk(&mut |e| {
                    if let Expr::Column(c) = e {
                        reads |= !groups.contains(&c.text);
                    }
                });
            }
            if reads {
                found = Some((word, *span));
            }
        }
    };
    match step {
        Step::Add { values, .. } | Step::Summarize { values, .. } => {
            for Named { value, .. } in values {
                value.walk(&mut look);
            }
        }
        Step::Widen { value, .. } => value.walk(&mut look),
        _ => {}
    }
    found
}

fn first_or_last_by_group(step: &Step) -> Option<(&'static str, Span)> {
    let groups = group_columns(step);
    let find = |e: &Expr| -> Option<(&'static str, Span)> {
        let mut found = None;
        e.walk(&mut |e| {
            if let (None, Expr::Call { name, span, args, .. }) = (&found, e) {
                // `first(missing)` or `first(2)` is the same in every row, and
                // so is `first([region])` by `[region]` (2026-12-06).
                let mut reads = false;
                for a in args {
                    a.walk(&mut |e| {
                        if let Expr::Column(c) = e {
                            reads |= !groups.contains(&c.text);
                        }
                    });
                }
                found = match name.as_str() {
                    "first" if reads => Some(("first", *span)),
                    "last" if reads => Some(("last", *span)),
                    _ => None,
                };
            }
        });
        found
    };
    match step {
        Step::Add { values, by, .. } | Step::Summarize { values, by, .. } if !by.is_empty() => {
            values.iter().find_map(|Named { value, .. }| find(value))
        }
        // Not in its `missing`, where no aggregate stands, and which has a
        // message of its own (2026-12-06): it was told to sort first, and
        // then, sorted, that `missing` fills one cell at a time.
        Step::Widen { value, .. } => find(value),
        _ => None,
    }
}

fn check_step(
    step: &mut Step,
    schema: &Schema,
    others: &Tables,
    assumptions: &mut Vec<Diagnostic>,
) -> Result<Schema, Diagnostic> {
    // **`add where` and `summarize where` are expanded before anything else
    // looks at the step**, into one ordinary value per matched column. Every
    // rule below then applies to the expansion rather than to the pattern, which
    // is why an aggregate written across many columns is checked by exactly the
    // code that checks one written by hand. What the reader wrote is kept, for
    // a refusal that has to be said in their words.
    let across = expand_across(step, schema)?;
    expand_renaming(step, schema)?;
    if let Step::Pick { names, parts, .. } = step {
        if !parts.is_empty() {
            *names = chosen_in_parts(parts, schema)?;
            parts.clear();
        }
    }
    // The same, for `keep where any ... as ...`. It has to happen before the
    // filtering-join peel below, so that `matching` still sees a condition it
    // recognizes and every rule about what may stand in a `keep` applies to the
    // expansion rather than to the pattern.
    if let Step::Keep { condition, .. } = step {
        expand_quantified(condition, schema)?;
    }
    reach_across_rows(step, schema)?;
    percentiles_out_of_one(step, assumptions);

    match step {
        Step::Keep { condition, .. } => {
            // A filtering join is peeled off before the ordinary check, which
            // refuses `matching` anywhere else. What the checker settles on goes
            // back into the plan, so a backend renders the key that was approved
            // rather than working it out a second time from a schema it cannot
            // see.
            if let Some(Expr::Matching { other, by, span }) = filtering_join(condition) {
                let keys = check_matching(schema, other, by, *span, others, assumptions)?;
                *by = keys;
                return Ok(schema.clone());
            }

            if let Some(refusal) = quantifier_in_keep(condition, schema) {
                return Err(refusal);
            }
            let kind = check_value(condition, schema)?;
            // **A hole is never yes**, so `keep where missing` kept no row,
            // and printed as polars' `.filter(None)` and Spark's `WHERE NULL`
            // it would not run at all. What a reader writing it wants is the
            // question about holes, which is asked of a column.
            if kindless_missing(condition).is_some() {
                return Err(Diagnostic::illegal(
                    "a missing value is never yes, so this would keep no row. A question about holes is asked of a column: `[column] is missing`",
                    condition.span(),
                ));
            }

            // Filtering on an aggregate is the one shape people reach for that
            // the grammar answers with a different sentence rather than a
            // different verb. Saying so is the whole job of the message.
            if condition.aggregates() {
                // The reader's own aggregates, each made a column on every
                // row of its group, and their condition asked of the columns,
                // so every row stays to be asked. The group is the one thing
                // the step cannot say.
                let example = match group_answers(condition, "n") {
                    Some((adds, places)) => {
                        let asked = places.iter().fold(condition.clone(), |c, (at, with)| replaced(&c, *at, with));
                        format!("then add {adds} by [g] then keep where {}", written(&asked))
                    }
                    None => "then add [n] as row_count() by [g] then keep where [n] > 5".into(),
                };
                return Err(Diagnostic::illegal(
                    format!("`keep` decides one row at a time, so it cannot ask a question about a whole group. Make the group's answer a column first, then keep: `{example}`"),
                    condition.span(),
                ));
            }
            // **A window is worked out over the rows that survive**, so it
            // cannot be what decides which rows survive. The two spellings that
            // work are both worth naming: one keeps the place as a column, the
            // other never makes one.
            if condition.windows() {
                // The reader's own window and condition, with the window made
                // a column: the example was `rank([revenue] descending)` and
                // `<= 3` whatever had been written.
                let window = first_window(condition);
                let first = match &window {
                    Some(w) => format!(
                        "`then add [place] as {} then keep where {}`",
                        written(w),
                        written(&replaced(condition, w.span(), &made("place")))
                    ),
                    None => "`then add [place] as ... then keep where [place] <= 3`".to_string(),
                };
                // The reader's count where the condition is `<=` or `<` one.
                let count = match condition {
                    Expr::Compare { op: Compare::LessOrEqual, right, .. } => match **right {
                        Expr::Whole { value, .. } if value > 0 => value,
                        _ => 3,
                    },
                    Expr::Compare { op: Compare::Less, right, .. } => match **right {
                        Expr::Whole { value, .. } if value > 1 => value - 1,
                        _ => 3,
                    },
                    _ => 3,
                };
                let order = match &window {
                    Some(Expr::Window { key: Some(k), .. }) => format!(
                        "[{}]{}",
                        crate::parse::piece(&k.column.text),
                        if k.descending { " descending" } else { "" }
                    ),
                    _ => format!("{} descending", order_by(schema).0),
                };
                return Err(Diagnostic::illegal(
                    format!("a place is computed over the rows that are left, so it cannot be what chooses them. Make it a column first: {first}. For the first rows of each group, `then sort {order} then take {count} by [g]` says it in one step"),
                    condition.span(),
                ));
            }
            if !kind.agrees_with(Type::Truth) {
                return Err(Diagnostic::illegal(
                    format!(
                        "`keep where` needs a question that is either yes or no, and this is {}. Compare it to something: `is`, `>`, `<`, or `is in {{...}}`",
                        kind.name()
                    ),
                    condition.span(),
                ));
            }
            Ok(schema.clone())
        }

        // Choosing by the shape of a name. The checker knows every column, so it
        // works out which ones matched and writes them into the plan, exactly as
        // it settles `join`'s key. A backend is handed an ordinary list.
        Step::Pick { names, all_but, condition, span, .. } if condition.is_some() => {
            if let Some((refusal, shows_keep)) = asked_of_rows(condition.as_ref().unwrap(), true) {
                // **The `keep` is asked before it is shown.** `pick where
                // [cost] > "revenue"` was shown `then keep where [cost] >
                // "revenue"`, which is refused for comparing a number with
                // text: a cause the checker held before it wrote the example.
                // A condition `keep` would refuse is told that cause first.
                if shows_keep {
                    check_value(condition.as_ref().unwrap(), schema)?;
                }
                return Err(refusal);
            }
            let chosen = columns_matching(condition.as_ref().unwrap(), schema)?;
            if chosen.is_empty() {
                return Err(Diagnostic::illegal(
                    format!(
                        "no column's name matches that, so this would leave the table with no columns. It has: {}",
                        list_columns(&schema.names())
                    ),
                    *span,
                ));
            }
            let columns: Vec<(String, Type)> = schema
                .columns
                .iter()
                .filter(|(n, _)| chosen.contains(n))
                .cloned()
                .collect();
            *names = chosen.into_iter().map(|text| Name { text, span: *span }).collect();
            *all_but = false;
            // Cleared, so the plan a backend renders is the one that was
            // approved and holds no rule it would have to apply a second time.
            *condition = None;
            Ok(Schema { columns })
        }

        Step::Pick { names, all_but, .. } => {
            for name in names.iter() {
                known(name, schema)?;
            }
            // **A column chosen twice is refused, not answered twice.** The
            // second copy came back as `region_1`, a name the engine invented
            // and nobody wrote, which a later step could then not have known
            // to ask for. Ruled 2026-10-27, as `add_combinations` already did.
            repeated_column(names, if *all_but { "`all_but`" } else { "`pick`" })?;
            let chosen: Vec<String> = names.iter().map(|n| n.text.clone()).collect();
            let columns = if *all_but {
                schema
                    .columns
                    .iter()
                    .filter(|(n, _)| !chosen.contains(n))
                    .cloned()
                    .collect::<Vec<_>>()
            } else {
                // The caller's order, not the table's: `pick [b, a]` is how you
                // reorder, and a verb that silently kept the original order would
                // be accepting a clause and ignoring it.
                names
                    .iter()
                    .map(|n| (n.text.clone(), schema.held(&n.text).unwrap_or(Type::Unknown)))
                    .collect()
            };
            if columns.is_empty() {
                return Err(Diagnostic::illegal(
                    "this would leave the table with no columns at all. Keep at least one: `pick [a]`, or name fewer columns to drop",
                    step.span(),
                ));
            }
            Ok(Schema { columns })
        }

        Step::Add { values, by, .. } => {
            for name in by.iter() {
                known(name, schema)?;
            }
            made_here_is_not_visible(values, schema, "add")?;
            let mut out = schema.clone();
            for Named { name, value } in values.iter() {
                let kind = check_value(value, schema)?;
                if let Some(at) = kindless_missing(value) {
                    return Err(kindless_refusal(at));
                }
                // **A window is the second thing `by` changes**, and it was not
                // always: this reported that `by` did nothing for a `rank`, which
                // is wrong, because the group is what the rank restarts inside.
                // Both kinds look at more than one row, and that is the property
                // `by` is about.
                if !by.is_empty() && !value.aggregates() && !value.windows() {
                    assumptions.push(Diagnostic::assumption(
                        format!(
                            "`[{}]` does not ask anything about a group, so `by` changes nothing for it. Remove `by`, or use a value like `total(...)` that spans the group",
                            crate::parse::piece(&name.text)
                        ),
                        value.span(),
                    ));
                }
                out.set(&name.text, kind);
            }
            duplicate_names(values)?;
            Ok(out)
        }

        Step::Summarize { values, by, .. } => {
            for name in by.iter() {
                known(name, schema)?;
            }
            duplicate_names(values)?;
            made_here_is_not_visible(values, schema, "summarize")?;

            for (i, Named { name, value }) in values.iter().enumerate() {
                let across = across.get(i).and_then(Option::as_ref);
                let kind = check_value(value, schema)?;
                // A window answers once per row and `summarize` returns one row
                // per group, so there is nowhere for the answer to go. Its own
                // message, because the general one below would tell someone to
                // wrap a rank in `total(...)`, which is not what they meant.
                if value.windows() {
                    let column = first_column(value).unwrap_or_else(|| "...".into());
                    return Err(Diagnostic::illegal(
                        format!(
                            "`summarize` returns one row for each group, and a place is computed for every row, so `[{}]` has nowhere to go. Add it before the summarize, or ask for the value you want here: `largest({column})`, `smallest({column})`, `row_count()`",
                            crate::parse::piece(&name.text)
                        ),
                        value.span(),
                    ));
                }
                // Every value has to collapse the group, because summarize
                // returns one row per group and a value that does not collapse
                // has many candidates and no rule for choosing between them.
                // **Each example is the reader's whole value wrapped**, so the
                // caret is under the whole value, and a bare column's caret
                // takes in its brackets: under the name alone, `row_count()`
                // put in its place read `[row_count()]`.
                // **Every wrap offered answers, and answers what was asked**
                // (round 16). Text was offered `total` and `average`, which
                // refuse it; and a value that reads no row was offered
                // `total(2)`, which sums 2 over the group's rows, as the
                // query and every printer now do (ruled 2026-11-13): the
                // group's 2 is `first(2)`.
                // **A column written bare, `summarize [product], ...`**, as
                // SQL's `SELECT revenue, sum(revenue)` would write it. The
                // parser hands it on as `[x] as [x]` on one span, so the wrap
                // offered here answers for the column's own kind (2026-12-06):
                // the parser, which cannot see kinds, offered `total` to text
                // and dates. A reader who wants every row with its group's
                // value beside it wants `add`, written from their own values.
                // **Not a value `where` made**, whose column and name share
                // the step's span too (2026-12-06): `summarize where name
                // starts with "rev" as value` was told to write `[revenue] as
                // total([revenue])`. It is told below, in its own words.
                if let (Expr::Column(column), None) = (value, across) {
                    if column.span == name.span {
                        let c = crate::parse::piece(&column.text);
                        let keeps = if kind.agrees_with(Type::Number) {
                            format!("`[{c}] as total([{c}])`, or `average` or `largest` in place of `total`")
                        } else {
                            format!("`[{c}] as largest([{c}])`, or `smallest`, or `first` after a `sort`")
                        };
                        let bare = |v: &Named| matches!(&v.value, Expr::Column(k) if k.span == v.name.span);
                        let computed: Vec<String> = values
                            .iter()
                            .filter(|v| !bare(v))
                            .map(|v| format!("[{}] as {}", crate::parse::piece(&v.name.text), written(&v.value)))
                            .collect();
                        let add = if by.is_empty() || computed.is_empty() {
                            String::new()
                        } else {
                            let groups: Vec<String> = by.iter().map(|n| crate::parse::piece(&n.text)).collect();
                            format!(
                                " To keep every row, with its group's value beside it, the verb is `add`: `add {} by [{}]`",
                                computed.join(", "),
                                groups.join(", ")
                            )
                        };
                        return Err(Diagnostic::illegal(
                            format!("`summarize` gives one row for each group, so `[{c}]` has to say which of its values the row keeps: {keeps}.{add}"),
                            name.span,
                        ));
                    }
                }
                // **The value a `where` makes of each column is mended where
                // the reader wrote it, with `value` standing for the column**
                // (2026-12-06), so the example pasted there still makes one
                // answer for each column it reaches.
                if let Some(rule) = across.filter(|_| !value.aggregates()) {
                    let v = written(rule);
                    let wraps = if crate::backend::reads_no_row(value) {
                        format!("`first({v})`")
                    } else if kind.agrees_with(Type::Number) {
                        format!("`total({v})`, `average({v})`, `largest({v})`")
                    } else {
                        format!("`largest({v})`, `smallest({v})`, `first({v})` after a `sort`")
                    };
                    return Err(Diagnostic::illegal(
                        format!(
                            "`summarize` returns one row for each group, so what it makes of each column, `[{}]` among them, has to be a value that spans the group. Wrap it: {wraps}, or count the rows with `row_count()`",
                            crate::parse::piece(&name.text)
                        ),
                        caret_of(rule),
                    ));
                }
                if !value.aggregates() {
                    let at = caret_of(value);
                    let v = written(value);
                    let wraps = if crate::backend::reads_no_row(value) {
                        format!("`first({v})`")
                    } else if kind.agrees_with(Type::Number) {
                        format!("`total({v})`, `average({v})`, `largest({v})`")
                    } else {
                        format!("`largest({v})`, `smallest({v})`, `first({v})` after a `sort`")
                    };
                    return Err(Diagnostic::illegal(
                        format!(
                            "`summarize` returns one row for each group, so `[{}]` has to be a value that spans the group. Wrap it: {wraps}, or count the rows with `row_count()`",
                            crate::parse::piece(&name.text)
                        ),
                        at,
                    ));
                }
                // **Every column it reads has to be read across the group
                // too**, and one beside an aggregate is not: `total([revenue])
                // + [cost]` passed here, and DuckDB refused the query as it
                // ran, saying `cost` must appear in the GROUP BY clause.
                if let Some(one) = across.and_then(read_from_one_row) {
                    let number = read_from_one_row(value).map_or(true, |column| match column {
                        Expr::Column(n) => schema.get(&n.text).unwrap_or(Type::Unknown).agrees_with(Type::Number),
                        _ => true,
                    });
                    return Err(Diagnostic::illegal(
                        format!(
                            "`summarize` returns one row for each group, so what it makes of each column, `[{}]` among them, has to be a value that spans the group, and `{}` here is read from one row. Wrap it: {}",
                            crate::parse::piece(&name.text),
                            written(one),
                            wraps_of(&written(one), number)
                        ),
                        caret_of(one),
                    ));
                }
                if let Some(column) = read_from_one_row(value) {
                    return Err(Diagnostic::illegal(
                        format!(
                            "`summarize` returns one row for each group, so `[{}]` has to be a value that spans the group, and `{}` here is read from one row. Wrap it: {}",
                            crate::parse::piece(&name.text),
                            written(column),
                            group_wraps(column, schema)
                        ),
                        caret_of(column),
                    ));
                }
            }

            // A grouping column keeps its own name and type; the values follow.
            let mut columns: Vec<(String, Type)> = by
                .iter()
                .map(|n| (n.text.clone(), schema.held(&n.text).unwrap_or(Type::Unknown)))
                .collect();
            for Named { name, value } in values.iter() {
                let kind = check_value(value, schema)?;
                columns.push((name.text.clone(), kind));
            }
            Ok(Schema { columns })
        }

        Step::Sort { keys, missing_first, all_but, span } => {
            for key in keys.iter() {
                known(&key.column, schema)?;
            }
            // **The other columns, which only the checker can name**
            // (2026-12-06): the parser's example sorted by the very column
            // the reader had left out.
            if *all_but {
                // A `descending` the reader wrote after the bracket turns
                // every column the example names.
                let left = columns_but(schema, keys.iter().map(|k| &k.column));
                let descending = keys.iter().any(|k| k.descending);
                let mended = Step::Sort {
                    keys: left.into_iter().map(|column| SortKey::new(column, descending)).collect(),
                    missing_first: *missing_first,
                    all_but: false,
                    span: *span,
                };
                let example = match &mended {
                    Step::Sort { keys: left, .. } if !left.is_empty() => format!(". To sort by every column but {}: `{}`", bracketed(keys.iter().map(|k| &k.column)), said(&mended)),
                    _ => String::new(),
                };
                return Err(Diagnostic::illegal(
                    format!("`all_but` chooses columns, and `sort` takes the columns it orders by, each in its own brackets, the first one deciding first{example}"),
                    *span,
                ));
            }
            Ok(schema.clone())
        }

        Step::Take { by, .. } => {
            for name in by.iter() {
                known(name, schema)?;
            }
            Ok(schema.clone())
        }

        Step::AddRows { other, span } => {
            let Some(right) = others.get(&other.text) else {
                let known = others.names();
                // The nearest name, as `join` and `matching` give it.
                let suggestion = nearest(&other.text, known.iter().map(|s| s.as_str()))
                    .map(|s| format!(" Did you mean `{s}`?"))
                    .unwrap_or_default();
                let have = if known.is_empty() {
                    "no other table was described".to_string()
                } else {
                    format!("the tables described are: {}", list(&known))
                };
                return Err(Diagnostic::illegal(
                    format!("this adds rows from a table called `{}`, and {have}.{suggestion}", other.text),
                    other.span,
                ));
            };

            // **The columns have to match, and filling the difference with
            // `missing` is what this refuses.** dplyr's `bind_rows` fills, which
            // is convenient exactly until the day the two tables differ because
            // one of them is wrong, and then it hands back a column that is half
            // empty and says nothing. A column that appears on one side only is
            // either a mistake or a decision, and the caller is the one who
            // knows which.
            let mine = schema.names();
            let theirs = right.names();
            let only_here: Vec<String> =
                mine.iter().filter(|n| right.get(n).is_none()).cloned().collect();
            let only_there: Vec<String> =
                theirs.iter().filter(|n| schema.get(n).is_none()).cloned().collect();
            if !only_here.is_empty() || !only_there.is_empty() {
                let mut said = Vec::new();
                if !only_here.is_empty() {
                    said.push(format!("this table has {} and `{}` does not", list(&only_here), other.text));
                }
                if !only_there.is_empty() {
                    said.push(format!("`{}` has {} and this table does not", other.text, list(&only_there)));
                }
                // **The fix this sentence can make is on this table's side**:
                // drop what only it has, and add, as missing, what only the
                // other has. "Drop it with `pick`" offered the second half as
                // a drop, which only the other table could make.
                let mut steps = Vec::new();
                if !only_here.is_empty() {
                    let pieces: Vec<String> = only_here.iter().map(|c| crate::parse::piece(c)).collect();
                    steps.push(format!("then pick all_but [{}]", pieces.join(", ")));
                }
                if !only_there.is_empty() {
                    // **Each added hole says the kind it is a hole in**, the
                    // other table's: a lone `missing` has none, and is refused
                    // for it (round 13). A truth has no conversion, so its
                    // hole is the `when` no row matches.
                    let adds: Vec<String> = only_there
                        .iter()
                        .map(|c| {
                            let hole = match right.get(c).unwrap_or(Type::Unknown) {
                                Type::Number => "to_number(missing)",
                                Type::Date => "to_date(missing)",
                                Type::Timestamp => "to_datetime(missing)",
                                Type::Truth => "when(no, yes)",
                                Type::Text | Type::Unknown | Type::Empty(_) => "to_text(missing)",
                            };
                            format!("[{}] as {hole}", crate::parse::piece(c))
                        })
                        .collect();
                    steps.push(format!("then add {}", adds.join(", ")));
                }
                return Err(Diagnostic::illegal(
                    format!(
                        "`add_rows` needs both tables to have the same columns: {}. To make this table match, before the rows are added: `{} then add_rows {}`. A sentence changes only its own table, so to change `{}` instead, change it before it is passed in",
                        said.join(", and "),
                        steps.join(" "),
                        other.text,
                        other.text
                    ),
                    *span,
                ));
            }

            for (name, kind) in &schema.columns {
                let theirs = right.get(name).unwrap_or(Type::Unknown);
                if !kind.agrees_with(theirs) {
                    let name = crate::parse::piece(name);
                    // **The fix is on this table's side**, because a sentence
                    // changes only its own table: dropping the column here
                    // left `more` with one this table lacked, and the next
                    // refusal sent the reader back to this one.
                    //
                    // **Offered only where it can work.** Any column becomes
                    // text, and a yes or no a number. Text becomes a number or
                    // a date only when that is how it is written, and `to_number`
                    // on a column of names was refused by DuckDB, so that case
                    // says so. A number never becomes a date, nor a date a
                    // number.
                    let convert = match (*kind, theirs) {
                        (_, Type::Text) => Some(("to_text", "text", None)),
                        (Type::Truth, Type::Number) => Some(("to_number", "a number", None)),
                        (Type::Text, Type::Number) => Some(("to_number", "a number", Some("numbers"))),
                        (Type::Text, Type::Date) => Some(("to_date", "a date", Some("dates"))),
                        (Type::Text, Type::Timestamp) => Some(("to_datetime", "a date and a time", Some("dates and times"))),
                        _ => None,
                    };
                    let fix = match convert {
                        Some((convert, made, written)) => {
                            let sentence = format!(
                                "Make this table's `[{name}]` {made} too, before the rows are added: `then add [{name}] as {convert}([{name}]) then add_rows {}`",
                                other.text
                            );
                            match written {
                                None => format!(
                                    "{sentence}. A sentence changes only its own table, so to change `{}` instead, change it before it is passed in",
                                    other.text
                                ),
                                Some(written) => format!(
                                    "{sentence}. That reads text written as {written}. For any other text, or to change `{}` instead, change it before it is passed in, because a sentence changes only its own table",
                                    other.text
                                ),
                            }
                        }
                        None if matches!(theirs, Type::Truth | Type::Unknown) => format!(
                            "No word makes a column {}, and a sentence changes only its own table, so change `[{name}]` in `{}` before it is passed in",
                            theirs.name(),
                            other.text
                        ),
                        None => format!(
                            "No word makes {} into {}, and a sentence changes only its own table, so change `[{name}]` in `{}` before it is passed in",
                            kind.name(),
                            theirs.name(),
                            other.text
                        ),
                    };
                    return Err(Diagnostic::illegal(
                        format!(
                            "`[{name}]` is {} here and {} in `{}`, so the two columns cannot be stacked. {fix}",
                            kind.name(),
                            theirs.name(),
                            other.text
                        ),
                        *span,
                    ));
                }
            }
            // A column empty on this side holds what the other table's holds.
            let mut out = schema.clone();
            for (name, kind) in out.columns.iter_mut() {
                if matches!(kind, Type::Empty(_)) {
                    *kind = right.held(name).unwrap_or(*kind);
                }
            }
            Ok(out)
        }

        Step::DropDuplicates { .. } => Ok(schema.clone()),

        Step::Rename { values, span, .. } => {
            let mut out = schema.clone();
            for Named { name, value } in values.iter() {
                let Expr::Column(from) = value else {
                    return Err(Diagnostic::illegal(
                        format!(
                            "`rename` takes the column to rename, not a value: `rename [{}] as [old_name]`. To make a column from a value, use `add`",
                            name.text
                        ),
                        value.span(),
                    ));
                };
                // **The two names the other way round**, which is the order
                // English puts them in: `rename [revenue] as [earned]`. The
                // column that is missing is then the new name, so a guess at
                // which column was meant would be about the wrong one.
                if schema.get(&from.text).is_none() && schema.get(&name.text).is_some() {
                    return Err(Diagnostic::illegal(
                        format!(
                            "there is no column called `{}`. `rename` takes the new name first and then the old one: `[{}] as [{}]`",
                            from.text,
                            crate::parse::piece(&from.text),
                            crate::parse::piece(&name.text)
                        ),
                        caret_of(&Expr::Column(name.clone())).to(caret_of(value)),
                    ));
                }
                known(from, schema)?;
                let kind = schema.held(&from.text).expect("the column was just checked");
                if schema.get(&name.text).is_some() {
                    return Err(Diagnostic::illegal(
                        format!(
                            "the table already has a column called `{}`, so renaming `{}` to it would leave two of that name. The new name goes first: `rename [new] as [{}]`",
                            name.text, from.text, from.text
                        ),
                        name.span,
                    ));
                }
                let slot = out
                    .columns
                    .iter_mut()
                    .find(|(n, _)| n == &from.text)
                    .expect("the column was just checked");
                *slot = (name.text.clone(), kind);
            }
            duplicate_names(values)?;
            let _ = span;
            Ok(out)
        }

        Step::DropMissing { names, all_but, span } => {
            for name in names.iter() {
                known(name, schema)?;
            }
            if *all_but {
                let left = columns_but(schema, names.iter());
                let example = if left.is_empty() {
                    String::new()
                } else {
                    let mended = Step::DropMissing { names: left, all_but: false, span: *span };
                    format!(". To look in every column but {}: `{}`", bracketed(names.iter()), said(&mended))
                };
                return Err(Diagnostic::illegal(
                    format!("`drop_missing` takes the columns to look in, named in brackets, or none at all to look in every column. It takes no `all_but`{example}"),
                    *span,
                ));
            }
            Ok(schema.clone())
        }

        Step::AddCombinations { names, by, span } => {
            check_add_combinations(names, by, *span, schema)
        }

        Step::FillMissing { values, .. } => {
            let mut out = schema.clone();
            for Named { name, value } in values.iter() {
                let kind = known(name, schema)?;
                let filler = check_value(value, schema)?;
                if !kind.agrees_with(filler) {
                    return Err(Diagnostic::illegal(
                        format!(
                            "`[{}]` is {} and this fills it with {}, which would change what the column holds. Fill it with {} instead{}",
                            crate::parse::piece(&name.text),
                            kind.name(),
                            filler.name(),
                            kind.name(),
                            if date_against_number(kind, filler) { "" } else { ", or convert the column first" }
                        ),
                        caret_of(value),
                    ));
                }
                if value.aggregates() {
                    // The reader's aggregates made columns on every row of
                    // their group, and their own step filling from them, so
                    // the other fills it holds stay. This said to work the
                    // value out with `summarize`, which keeps one row per
                    // group and so none of the holes, while the seat table
                    // already said `add ... by`.
                    let column = crate::parse::piece(&name.text);
                    let example = match group_answers(value, "v") {
                        Some((adds, places)) => {
                            let step = reading_with_each(&places).unwrap_or_else(|| {
                                let filled = places.iter().fold(value.clone(), |v, (at, with)| replaced(&v, *at, with));
                                format!("fill_missing [{column}] as {}", written(&filled))
                            });
                            format!("then add {adds} by [g] then {step}")
                        }
                        None => format!("then add [v] as largest([{column}]) by [g] then fill_missing [{column}] as [v]"),
                    };
                    return Err(Diagnostic::illegal(
                        format!("`fill_missing` fills one row at a time, so it cannot use a value that spans a group. Make the group's answer a column first, then fill from it: `{example}`"),
                        value.span(),
                    ));
                }
                // `latest` of the reader's own column is filling down: a row
                // with a value keeps it. Their own window copied into an `add`
                // would replace every value, holes or not.
                if value.windows() {
                    let column = crate::parse::piece(&name.text);
                    let (when, by_what) = order_by(schema);
                    return Err(Diagnostic::illegal(
                        format!(
                            "`fill_missing` fills each hole from its own row, and a value that looks along the rows needs their order settled first. Fill down in `add`, where the sort is asked for{by_what}: `then sort {when} then add [{column}] as latest([{column}])`"
                        ),
                        value.span(),
                    ));
                }
                out.set(&name.text, if kind == Type::Unknown { filler } else { kind });
            }
            duplicate_names(values)?;
            Ok(out)
        }

        Step::Lengthen { names, all_but, condition, name, value, resolved, span } => {
            check_lengthen(names, all_but, condition, name, value, resolved, *span, schema)
        }

        Step::Widen { name, value, by, missing, giving, span } => {
            check_widen(name, value, by, missing, giving, *span, schema, assumptions)
        }

        Step::Join { other, by, unmatched, span } => {
            let (out, keys) =
                check_join(schema, other, by, *unmatched, *span, others, assumptions)?;
            // What the checker settled on goes back into the plan, so the
            // backend renders the join that was approved rather than one it
            // would have to infer a second time.
            *by = keys;
            Ok(out)
        }
    }
}

/// What `lengthen` refuses, and what it works out so no backend has to.
///
/// **The pattern is resolved away here**, exactly as `pick where`, `join`'s key
/// and `across` are. The checker knows every column name, so it reads each one
/// apart and writes the literal pieces into the plan. A backend is handed
/// literals and never sees a `{`, which is why this needs no string function in
/// a query and runs unchanged on any engine.
fn check_lengthen(
    names: &mut Vec<Name>,
    all_but: &mut bool,
    condition: &mut Option<Expr>,
    pattern: &Pattern,
    value: &Option<Name>,
    resolved: &mut Option<Lengthened>,
    span: Span,
    schema: &Schema,
) -> Result<Schema, Diagnostic> {
    // The columns are chosen the way `pick` chooses them, and a `where` is
    // resolved into the list it matched for the same reason: a printed pipeline
    // should show what was chosen rather than the rule that chose it.
    let stacked: Vec<String> = if let Some(rule) = condition.as_ref() {
        let chosen = columns_matching(rule, schema)?;
        if chosen.is_empty() {
            return Err(Diagnostic::illegal(
                format!(
                    "no column's name matches that, so there would be nothing to stack. The table has: {}",
                    list_columns(&schema.names())
                ),
                span,
            ));
        }
        *names = chosen.iter().map(|text| Name { text: text.clone(), span }).collect();
        *all_but = false;
        *condition = None;
        chosen
    } else {
        for name in names.iter() {
            known(name, schema)?;
        }
        let listed: Vec<String> = names.iter().map(|n| n.text.clone()).collect();
        if *all_but {
            schema.names().into_iter().filter(|n| !listed.contains(n)).collect()
        } else {
            listed
        }
    };

    if stacked.is_empty() {
        return Err(Diagnostic::illegal(
            "this leaves no columns to stack, so the table would not change. Name the columns that become rows: `lengthen [q1, q2, q3]`",
            span,
        ));
    }

    // **The stacked columns have to agree in type**, because the one column they
    // become holds one kind of thing. This is the fourth place the vocabulary
    // applies that rule, after `join`'s keys, `fill_missing`'s filler and
    // `first_present`'s arguments.
    let mut settled: Option<(String, Type)> = None;
    for column in &stacked {
        let kind = schema.get(column).unwrap_or(Type::Unknown);
        if kind == Type::Unknown {
            continue;
        }
        match &settled {
            None => settled = Some((column.clone(), kind)),
            Some((first, agreed)) if !agreed.agrees_with(kind) => {
                let (first, column) = (crate::parse::piece(first), crate::parse::piece(&column));
                return Err(Diagnostic::illegal(
                    format!(
                        "`[{first}]` is {} and `[{column}]` is {}, so stacking them would put two kinds of thing in one column. {}",
                        agreed.name(),
                        kind.name(),
                        if date_against_number(*agreed, kind) {
                            "No word makes one the other's kind, so lengthen them separately"
                        } else {
                            "Convert one of them first, or lengthen them separately"
                        }
                    ),
                    span,
                ));
            }
            _ => {}
        }
    }
    let holds = settled.map(|(_, k)| k).unwrap_or(Type::Unknown);

    // Every stacked column read apart into its pieces.
    let mut read = Vec::with_capacity(stacked.len());
    for column in &stacked {
        let Some(pieces) = pattern.read(column) else {
            return Err(Diagnostic::illegal(
                format!(
                    "`{}` does not look like `{}`, so there is no way to say which piece of it is which. Every column being stacked has to have the same shape of name",
                    column,
                    pattern.text()
                ),
                pattern.span,
            ));
        };
        read.push((column.clone(), pieces));
    }

    let name_columns: Vec<String> =
        pattern.named_parts().into_iter().map(|s| s.to_string()).collect();

    // **`{value}` is the one thing that makes several value columns**, and it is
    // grouped here: the pieces that are not the value piece say which output row
    // a column belongs to, and the value piece says which column of that row.
    let value_at = pattern.parts.iter().position(|p| *p == PatternPart::Value);
    let (value_columns, rows) = match value_at {
        None => {
            let held = value.as_ref().map(|n| n.text.clone()).unwrap_or_else(|| "value".into());
            let rows = read
                .iter()
                .map(|(column, pieces)| LengthenRow {
                    labels: pieces.clone(),
                    sources: vec![column.clone()],
                })
                .collect();
            (vec![held], rows)
        }
        Some(at) => {
            let mut value_columns: Vec<String> = Vec::new();
            let mut groups: Vec<(Vec<String>, Vec<(String, String)>)> = Vec::new();
            for (column, pieces) in &read {
                let held = pieces[at].clone();
                if !value_columns.contains(&held) {
                    value_columns.push(held.clone());
                }
                let labels: Vec<String> = pieces
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != at)
                    .map(|(_, p)| p.clone())
                    .collect();
                match groups.iter_mut().find(|(l, _)| *l == labels) {
                    Some((_, found)) => found.push((held, column.clone())),
                    None => groups.push((labels, vec![(held, column.clone())])),
                }
            }
            // A group missing one of the value columns is a hole, and filling it
            // silently is what `add_rows` already refuses for the same reason:
            // the two sides differ either by mistake or by decision, and only
            // the caller knows which.
            let mut rows = Vec::with_capacity(groups.len());
            for (labels, found) in groups {
                let mut sources = Vec::with_capacity(value_columns.len());
                for held in &value_columns {
                    let Some((_, column)) = found.iter().find(|(h, _)| h == held) else {
                        return Err(Diagnostic::illegal(
                            format!(
                                "there is no column for `{}` where the rest of the name is `{}`, so that row would have a hole in it. Every combination has to be there, or the ones that are not have to be left out of the pattern",
                                held,
                                labels.join(", ")
                            ),
                            pattern.span,
                        ));
                    };
                    sources.push(column.clone());
                }
                rows.push(LengthenRow { labels, sources });
            }
            (value_columns, rows)
        }
    };

    // What did not get stacked, in the order the table had it.
    let keep: Vec<String> =
        schema.names().into_iter().filter(|n| !stacked.contains(n)).collect();

    // **Two columns of one name is a defect rather than a policy**, which is why
    // tidyr's `names_repair` has nothing to answer here. It is also the case the
    // defaults walk into: a table that already has a column called `name` is
    // exactly the table `lengthen [a, b]` would give two of.
    // **Only the clause that makes the name already there is renamed**: the
    // example named both `[question]` and `[answer]`, so a reader whose
    // `value [amount]` was fine lost it.
    for made in name_columns.iter().chain(value_columns.iter()) {
        if keep.contains(made) {
            let mut clauses = Vec::new();
            if name_columns.iter().any(|n| keep.contains(n)) {
                clauses.push("name [question]".to_string());
            } else if pattern.quoted || pattern.named_parts() != ["name"] {
                clauses.push(format!("name {}", pattern.text()));
            }
            if value_columns.iter().any(|n| keep.contains(n)) {
                clauses.push("value [answer]".to_string());
            } else if let Some(v) = value {
                clauses.push(format!("value [{}]", crate::parse::piece(&v.text)));
            }
            return Err(Diagnostic::illegal(
                format!(
                    "the table already has a column called `{made}`, and this would make a second one. Name them: `lengthen {}{} as {}`",
                    if *all_but { "all_but " } else { "" },
                    crate::backend::god::columns(names),
                    clauses.join(", ")
                ),
                span,
            ));
        }
    }
    for (i, made) in name_columns.iter().chain(value_columns.iter()).enumerate() {
        let all: Vec<&String> = name_columns.iter().chain(value_columns.iter()).collect();
        if all[..i].contains(&made) {
            return Err(Diagnostic::illegal(
                format!("`{made}` is named twice here, and two columns cannot share one name"),
                span,
            ));
        }
    }

    let mut columns: Vec<(String, Type)> =
        keep.iter().map(|n| (n.clone(), schema.held(n).unwrap_or(Type::Unknown))).collect();
    // A column's name is text, which is what makes `lower(name) starts with "q"` work
    // on it in the next step as readily as on any other text column.
    columns.extend(name_columns.iter().map(|n| (n.clone(), Type::Text)));
    columns.extend(value_columns.iter().map(|n| (n.clone(), holds)));

    *resolved = Some(Lengthened { keep, name_columns, value_columns, rows });
    Ok(Schema { columns })
}

/// What `widen` refuses, what it assumes, and the one thing it cannot know.
///
/// **The output columns come from the data, which nothing else in the grammar
/// does.** So a bare `widen` is terminal and a `widen` that means to carry on
/// says what it produces. That is settled in §4.5.5, and the refusal below is
/// where it is enforced.
fn check_widen(
    pattern: &Pattern,
    value: &Expr,
    by: &mut Vec<Name>,
    missing: &Option<Expr>,
    giving: &[Name],
    span: Span,
    schema: &Schema,
    assumptions: &mut Vec<Diagnostic>,
) -> Result<Schema, Diagnostic> {
    // The pieces of the pattern are columns being read here, rather than columns
    // being made, which is the whole difference between the two verbs.
    // **Both columns default to the words `lengthen` makes**, so a table this
    // verb has nothing to read is nearly always one that was never lengthened.
    // Saying that is more use than reporting a missing column, because the
    // reader did not write the name that is missing.
    //
    // The example is the reader's widen with what the table lacks named as a
    // word no table has, so a value they gave is kept.
    let untold = |text: &str, span: Span| {
        let example = read_step()
            .and_then(|mut step| {
                let Step::Widen { name, value, .. } = &mut step else {
                    return None;
                };
                if !name.quoted && name.text() == "[name]" && schema.get("name").is_none() {
                    *name = Pattern::single("question", span);
                }
                if matches!(value, Expr::Column(n) if n.text == "value") && schema.get("value").is_none() {
                    *value = made("answer");
                }
                Some(said(&step))
            })
            .unwrap_or_else(|| "widen name [question], value [answer]".to_string());
        Diagnostic::illegal(
            format!(
                "`widen` reads {what} out of `[{text}]` unless it is told otherwise, and this table has no such column. Say where they come from: `{example}`. The table has: {}",
                list_columns(&schema.names()),
                what = if text == "name" { "the new column names" } else { "what fills the cells" }
            ),
            span,
        )
    };

    let mut from = Vec::with_capacity(pattern.parts.len());
    for part in &pattern.parts {
        if let PatternPart::Named(text) = part {
            if !pattern.quoted && text == "name" && schema.get(text).is_none() {
                return Err(untold("name", pattern.span));
            }
            known(&Name { text: text.clone(), span: pattern.span }, schema)?;
            from.push(text.clone());
        }
    }

    if let Expr::Column(only) = value {
        if only.text == "value" && schema.get("value").is_none() {
            return Err(untold("value", only.span));
        }
    }
    let holds = check_value(value, schema)?;
    if let Some(at) = kindless_missing(value) {
        return Err(kindless_refusal(at));
    }
    if value.windows() {
        // The widen is written out, with the place as its value. Where `by`
        // was left out it is written in: the place would otherwise leave the
        // columns it read among the ones that say which rows go together, and
        // the table would come back as tall as it went in.
        let mut used = from.clone();
        value.walk(&mut |e| {
            if let Expr::Column(n) = e {
                used.push(n.text.clone());
            }
        });
        let then = read_step().and_then(|mut step| {
            let Step::Widen { value: shown, by: rows, .. } = &mut step else {
                return None;
            };
            *shown = made("place");
            if rows.is_empty() {
                *rows = schema
                    .names()
                    .into_iter()
                    .filter(|n| !used.contains(n))
                    .map(|text| Name { text, span })
                    .collect();
            }
            Some(said(&step))
        });
        let example = match then {
            Some(widen) => format!("`then add [place] as {} then {widen}`", written(value)),
            None => format!("`then add [place] as {}`, then widen from that", written(value)),
        };
        return Err(Diagnostic::illegal(
            format!("a place is computed over the rows that are left, so it cannot be what fills a cell. Make it a column first: {example}"),
            value.span(),
        ));
    }
    // **A cell that asks about its rows asks every column across them**, as
    // `summarize`'s value does: `value total([revenue]) + [cost]` has one
    // answer for the cell and as many costs as the cell has rows.
    if value.aggregates() {
        if let Some(column) = read_from_one_row(value) {
            return Err(Diagnostic::illegal(
                format!(
                    "this `value` asks about the rows each cell holds, so `{}` has to be read across them too, and here it is read from one row. Wrap it: {}",
                    written(column),
                    group_wraps(column, schema)
                ),
                caret_of(column),
            ));
        }
    }

    // **Which columns identify a row.** Left out it is everything not named
    // above, which is what tidyr does and is tidyr's footgun: one stray column
    // makes every row unique and the answer comes back as tall as it went in.
    // So the assumption is reported rather than made quietly, exactly as
    // `join` reports the key it worked out.
    let mut used = from.clone();
    value.walk(&mut |e| {
        if let Expr::Column(n) = e {
            used.push(n.text.clone());
        }
    });
    if by.is_empty() {
        let rest: Vec<String> =
            schema.names().into_iter().filter(|n| !used.contains(n)).collect();
        if rest.is_empty() {
            return Err(Diagnostic::illegal(
                // `[id]`, a word no table has, since none is left to name:
                // `[student]` was the manual's own column.
                "every column here is either the one holding the names or the one holding the values, so there is nothing left to say which rows go together and the answer would be one row. Say what identifies a row: `by [id]`",
                span,
            ));
        }
        // **Said outright is the reader's own columns**, which the note has
        // just listed: `by [student]` was the manual's column on any table.
        let outright = rest.iter().map(|n| crate::parse::piece(n)).collect::<Vec<_>>().join(", ");
        // **The reader's whole step, with the `by` written in** (2026-12-08,
        // found by a review): `by [student]` alone is a fragment, which keeps
        // the text form in R and Python, where the step is respelled whole.
        let shown = read_step()
            .and_then(|mut step| {
                let Step::Widen { by: said_by, .. } = &mut step else { return None };
                *said_by = rest.iter().map(|text| Name { text: text.clone(), span }).collect();
                Some(said(&step))
            })
            .unwrap_or_else(|| format!("by [{outright}]"));
        assumptions.push(Diagnostic::assumption(
            format!(
                "`by` was not given, so the rows that go together are the ones agreeing on every other column: {}. Say it outright if that is not what you meant: `{shown}`",
                list(&rest)
            ),
            span,
        ));
        *by = rest.into_iter().map(|text| Name { text, span }).collect();
    } else {
        for name in by.iter() {
            known(name, schema)?;
        }
        for name in by.iter() {
            if used.contains(&name.text) {
                return Err(Diagnostic::illegal(
                    format!(
                        "`[{}]` is already being used for the names or the values, so it cannot also say which rows go together",
                        crate::parse::piece(&name.text)
                    ),
                    name.span,
                ));
            }
        }
    }

    if let Some(filler) = missing {
        // **Saying what an empty cell holds needs the grammar to know which
        // cells there are**, and where nothing was declared it does not: the
        // columns come from the data and only the engine ever names them. So
        // this is one clause requiring another rather than a rule of its own.
        if giving.is_empty() {
            return Err(Diagnostic::illegal(
                format!("to say what an empty cell holds, the grammar has to know which cells there are, and these column names come from the data. {}", say_giving(pattern)),
                filler.span(),
            ));
        }
        let kind = check_value(filler, schema)?;
        if !kind.agrees_with(holds) {
            return Err(Diagnostic::illegal(
                format!(
                    "the cells hold {} and this fills the empty ones with {}, which would put two kinds of thing in one column. Fill them with {} instead",
                    holds.name(),
                    kind.name(),
                    holds.name()
                ),
                filler.span(),
            ));
        }
        if filler.aggregates() || filler.windows() {
            return Err(Diagnostic::illegal(
                "`missing` fills one cell at a time, so it cannot be a value that spans a group",
                filler.span(),
            ));
        }
    }

    // **A declared column has to be one this pattern could produce.** Reading it
    // back through the pattern is the same code that reads a column apart in
    // `lengthen`, which is what keeps the two directions one idea.
    for made in giving {
        let Some(pieces) = pattern.read(&made.text) else {
            return Err(Diagnostic::illegal(
                format!(
                    "`{}` does not look like `{}`, so this could never make a column of that name",
                    made.text,
                    pattern.text()
                ),
                made.span,
            ));
        };
        // **A piece read from a column of numbers is a number** (2026-12-06):
        // `name [year] ... giving [y2002]` was DuckDB's conversion error, from
        // comparing `y2002` with a year. Text around the number is the
        // pattern's to write.
        //
        // **And one read from a column of dates is a date** (2026-12-06):
        // `name [ordered_on] ... giving [d2024]` was accepted and refused by
        // DuckDB as it ran, for the same reason.
        //
        // **The caret is under what the example replaces** (2026-12-06): the
        // example is the whole `widen`, so the caret is under the step, and
        // where there is none it is under the name that cannot be made.
        for (part, piece) in pattern.parts.iter().zip(&pieces) {
            let PatternPart::Named(column) = part else { continue };
            let kind = schema.get(column).unwrap_or(Type::Unknown);
            let (fits, around): (bool, fn(&str) -> Option<Around>) = match kind {
                Type::Number => (piece.parse::<f64>().is_ok(), number_around),
                Type::Date => (date_around(piece).is_some_and(|(b, _, a)| b.is_empty() && a.is_empty()), date_around),
                Type::Timestamp => (date_around(piece).is_some_and(|(b, _, a)| b.is_empty() && (a.is_empty() || is_time_of_day(&a))), date_around),
                _ => (true, number_around),
            };
            if fits {
                continue;
            }
            let shaped = giving.iter().map(|g| around(&g.text)).collect::<Option<Vec<_>>>();
            let mended = match (pattern.parts.len(), shaped, kind) {
                (1, Some(shapes), Type::Number | Type::Date) if shapes.windows(2).all(|w| (&w[0].0, &w[0].2) == (&w[1].0, &w[1].2)) => {
                    let (before, _, after) = &shapes[0];
                    let mended = Pattern {
                        literals: vec![before.clone(), after.clone()],
                        parts: pattern.parts.clone(),
                        span: pattern.span,
                        quoted: true,
                    };
                    Some(match read_step() {
                        Some(mut step) => {
                            if let Step::Widen { name, .. } = &mut step {
                                *name = mended;
                            }
                            said(&step)
                        }
                        None => format!("name {}", mended.text()),
                    })
                }
                _ => None,
            };
            // The values are the data's, which the checker cannot see, so the
            // shape of a date is said in words rather than shown.
            let (is, written) = match kind {
                Type::Number => ("numbers", "numbers too"),
                _ => ("dates", "dates too, each written as its year, month and day with a dash between"),
            };
            let what = if kind == Type::Number { "number" } else { "date" };
            let (example, at) = match mended {
                Some(step) if read_step().is_some() => (format!(": `{step}`"), span),
                Some(name) => (format!(": `{name}`"), made.span),
                None => (String::new(), made.span),
            };
            return Err(Diagnostic::illegal(
                format!(
                    "`[{}]` holds {is}, so the columns it names are {written}, and `{}` is not one. Text around the {what} is written in the name{example}",
                    crate::parse::piece(column),
                    made.text,
                ),
                at,
            ));
        }
        if by.iter().any(|n| n.text == made.text) {
            return Err(Diagnostic::illegal(
                format!(
                    "the table already has a column called `{}`, and this would make a second one",
                    made.text
                ),
                made.span,
            ));
        }
    }

    let mut columns: Vec<(String, Type)> =
        by.iter().map(|n| (n.text.clone(), schema.held(&n.text).unwrap_or(Type::Unknown))).collect();
    // Where nothing was declared, these are the only columns the grammar can
    // name, and no step may follow — so a partial answer here misleads nobody.
    // The refusal that enforces that is in `check_tables`, which is the only
    // place that can see whether anything comes next.
    columns.extend(giving.iter().map(|n| (n.text.clone(), holds)));
    Ok(Schema { columns })
}

/// A name read apart around the piece a column gives it: the text before,
/// the piece, and the text after.
type Around = (String, String, String);

/// A name as the text before its date, the date, and the text after:
/// `d2024-01-31` is `("d", "2024-01-31", "")`. None where it holds no date
/// written as four digits, two and two, with a dash between.
fn date_around(name: &str) -> Option<Around> {
    let bytes = name.as_bytes();
    let shape = b"dddd-dd-dd";
    (0..=bytes.len().checked_sub(shape.len())?)
        .find(|&at| {
            shape.iter().zip(&bytes[at..]).all(|(want, got)| match want {
                b'd' => got.is_ascii_digit(),
                _ => got == want,
            })
        })
        .map(|at| {
            let end = at + shape.len();
            (name[..at].to_string(), name[at..end].to_string(), name[end..].to_string())
        })
}

/// Whether what follows a date is its time of day, ` 10:30` or `T10:30:00`.
fn is_time_of_day(after: &str) -> bool {
    let Some(time) = after.strip_prefix(' ').or_else(|| after.strip_prefix('T')) else {
        return false;
    };
    let parts: Vec<&str> = time.split(':').collect();
    (2..=3).contains(&parts.len())
        && parts.iter().enumerate().all(|(i, p)| {
            let whole = if i == 2 { p.split('.').next().unwrap_or("") } else { p };
            whole.len() == 2 && whole.chars().all(|c| c.is_ascii_digit())
        })
}

/// A name as the text before its number, the number, and the text after:
/// `y2002` is `("y", "2002", "")`. None where it holds no number.
fn number_around(name: &str) -> Option<(String, String, String)> {
    let start = name.find(|c: char| c.is_ascii_digit())?;
    let end = name[start..].find(|c: char| !c.is_ascii_digit() && c != '.').map_or(name.len(), |e| start + e);
    Some((name[..start].to_string(), name[start..end].to_string(), name[end..].to_string()))
}

/// What `join` refuses, and the one thing it assumes.
///
/// The answers here are §4.4's, decided before the verb was written. What it
/// cannot answer is a duplicate key multiplying rows, because the checker is
/// handed column names and never sees a row; that is recorded as owed rather
/// than quietly dropped.
fn check_join(
    schema: &Schema,
    other: &Name,
    by: &[JoinKey],
    _unmatched: Unmatched,
    span: Span,
    others: &Tables,
    assumptions: &mut Vec<Diagnostic>,
) -> Result<(Schema, Vec<JoinKey>), Diagnostic> {
    let Some(right) = others.get(&other.text) else {
        let known = others.names();
        let suggestion = nearest(&other.text, known.iter().map(|s| s.as_str()))
            .map(|s| format!(" Did you mean `{s}`?"))
            .unwrap_or_default();
        let have = if known.is_empty() {
            "no other table was described".to_string()
        } else {
            format!("the tables described are: {}", list(&known))
        };
        return Err(Diagnostic::illegal(
            format!(
                "this joins a table called `{}`, and {have}.{suggestion}",
                other.text
            ),
            other.span,
        ));
    };

    // The key. Given, or worked out from the names both tables share, which is
    // never fatal and never silent (§10).
    let keys: Vec<JoinKey> = if by.is_empty() {
        let shared: Vec<String> = schema
            .names()
            .into_iter()
            .filter(|n| right.get(n).is_some())
            .collect();
        if shared.is_empty() {
            return Err(Diagnostic::illegal(
                format!(
                    "`join` needs to know which columns say that two rows correspond, and these tables share no column name. Write it: `join {} by [id]`, or `join {} by [customer_id] is [id]` where each table names it differently",
                    other.text, other.text
                ),
                span,
            ));
        }
        assumptions.push(Diagnostic::assumption(
            format!(
                "`join` matched on {}, the column names both tables share. Say it to be sure: `join {} by [{}]`",
                list(&shared),
                other.text,
                shared.join(", ")
            ),
            span,
        ));
        shared.into_iter().map(|text| JoinKey::same(Name { text, span })).collect()
    } else {
        by.to_vec()
    };

    keys_agree(schema, right, &keys, other, "join")?;

    // A column on both tables that is not a key would arrive twice. Suffixing it
    // to `name_x` and `name_y` is how pandas hands back a column nobody asked
    // for; refusing names the two tables and the fix.
    //
    // **A differently-named key is exempt on the other table's side only**, and
    // getting that wrong is how the feature would break the join it was built
    // for: `orders.customer_id` against `customers.id` leaves `id` on the other
    // table, which is not a clash because it never arrives — it holds the key's
    // own value and is dropped the way a same-named key is.
    let clashes: Vec<String> = right
        .names()
        .into_iter()
        .filter(|n| schema.get(n).is_some() && !keys.iter().any(|k| &k.other.text == n))
        .collect();
    if !clashes.is_empty() {
        // **Both fixes go before the join, and the message says which table
        // each keeps**, because a sentence changes only its own table. Written
        // after the join, as a bare `then pick` invited, the drop met the same
        // refusal; written before it, it kept the other table's columns, which
        // the reader was not told.
        let quoted: Vec<String> = clashes.iter().map(|c| format!("`{c}`")).collect();
        let pieces: Vec<String> = clashes.iter().map(|c| crate::parse::piece(c)).collect();
        let renames: Vec<String> = pieces.iter().map(|c| format!("[your_{c}] as [{c}]")).collect();
        // The reader's own join, keys and all, where it was `join more ...`.
        let join = read_step().map(|step| said(&step)).unwrap_or_else(|| format!("join {} ...", other.text));
        return Err(Diagnostic::illegal(
            format!(
                "both tables have {}, and a join would bring back two columns of {}. To keep both, rename this table's before the join: `then rename {} then {join}`. To keep only `{}`'s, drop this table's before it: `then pick all_but [{}] then {join}`",
                list(&quoted),
                if clashes.len() == 1 { "that name" } else { "each name" },
                renames.join(", "),
                other.text,
                pieces.join(", "),
            ),
            span,
        ));
    }

    // This table's columns, then the other's, minus the keys, which are already
    // here and hold the same values by construction.
    //
    // **The surviving name is this table's**, which is the choice a
    // differently-named key forces and the one every neighbour makes: the
    // pipeline goes on being about `orders`, so `customer_id` is the word the
    // rest of the sentence is written in. The other table's `id` is dropped.
    let mut columns = schema.columns.clone();
    for (name, kind) in &right.columns {
        if !keys.iter().any(|k| &k.other.text == name) {
            columns.push((name.clone(), *kind));
        }
    }
    Ok((Schema { columns }, keys))
}

/// Every key is on both tables and means the same kind of thing on each.
///
/// A text id matched against a number id can never match, which is the rule
/// every comparison in the grammar already follows. Shared by `join` and
/// `matching` because the question is the same one: two tables, and the columns
/// that are supposed to say which rows correspond.
fn keys_agree(
    schema: &Schema,
    right: &Schema,
    keys: &[JoinKey],
    other: &Name,
    asked: &str,
) -> Result<(), Diagnostic> {
    for key in keys {
        let mine = known(&key.this, schema)?;
        let Some(theirs) = right.get(&key.other.text) else {
            let names = right.names();
            let suggestion = nearest(&key.other.text, names.iter().map(|s| s.as_str()))
                .map(|s| format!(" Did you mean `{s}`?"))
                .unwrap_or_default();
            // **The nudge differs by which shape was written.** Where the two
            // sides were named separately the writer already knows they can
            // differ, so repeating that would be noise; where one name was
            // written for both, not knowing the pair form is the likeliest
            // reason to be here at all.
            //
            // **The example is a whole step, with every key the reader wrote**
            // (2026-12-22). `by [id] is [their_name]` standing alone is not a
            // sentence, so it could not be respelled, and a reader in R or
            // Python was shown the text form.
            let pair = if key.is_same() {
                let said = keys
                    .iter()
                    .map(|k| {
                        let mine = crate::parse::piece(&k.this.text);
                        if std::ptr::eq(k, key) {
                            format!("[{mine}] is [their_name]")
                        } else if k.is_same() {
                            format!("[{mine}]")
                        } else {
                            format!("[{mine}] is [{}]", crate::parse::piece(&k.other.text))
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                let step = if asked == "join" {
                    format!("join {} by {said}", other.text)
                } else {
                    format!("keep where matching({}, by {said})", other.text)
                };
                format!(" If `{}` calls it something else, name both, this table's first: `{step}`.", other.text)
            } else {
                String::new()
            };
            return Err(Diagnostic::illegal(
                format!(
                    "`{}` has no column called `{}`.{suggestion}{pair} It has: {}",
                    other.text,
                    key.other.text,
                    list(&names)
                ),
                key.other.span,
            ));
        };
        if !mine.agrees_with(theirs) {
            // Named the way it was written, so the message points at the two
            // columns the reader can see rather than at one name they would
            // then have to map back to two.
            let named = if key.is_same() {
                format!("`[{}]`", crate::parse::piece(&key.this.text))
            } else {
                format!("`[{}]` against `[{}]`", crate::parse::piece(&key.this.text), crate::parse::piece(&key.other.text))
            };
            return Err(Diagnostic::illegal(
                format!(
                    "{named} is {} here and {} in `{}`, so the two can never match. {}",
                    mine.name(),
                    theirs.name(),
                    other.text,
                    convert_one(mine, theirs)
                ),
                // The key in its brackets, as any bare column's caret
                // (round 15).
                caret_of(&Expr::Column(key.this.clone())),
            ));
        }
    }
    Ok(())
}

/// What `matching` refuses, and the one thing it assumes.
///
/// **It is a filtering join and it changes no columns**, so unlike `join` there
/// is no schema to work out and no clash to report: a column both tables have is
/// simply not a problem when only one table's rows come back.
///
/// **It also cannot multiply rows, which is the guarantee `join` could not
/// make.** Whether the other table has one partner for a key or fifty, the
/// answer here is yes or no, so the row count can only go down. That is the
/// reason to spell a semi join this way rather than as a join with a `pick`
/// after it, and it is worth knowing when choosing between the two.
fn check_matching(
    schema: &Schema,
    other: &Name,
    by: &[JoinKey],
    span: Span,
    others: &Tables,
    assumptions: &mut Vec<Diagnostic>,
) -> Result<Vec<JoinKey>, Diagnostic> {
    let Some(right) = others.get(&other.text) else {
        let known = others.names();
        let suggestion = nearest(&other.text, known.iter().map(|s| s.as_str()))
            .map(|s| format!(" Did you mean `{s}`?"))
            .unwrap_or_default();
        let have = if known.is_empty() {
            "no other table was described".to_string()
        } else {
            format!("the tables described are: {}", list(&known))
        };
        return Err(Diagnostic::illegal(
            format!(
                "this asks for rows matching a table called `{}`, and {have}.{suggestion}",
                other.text
            ),
            other.span,
        ));
    };

    let keys: Vec<JoinKey> = if by.is_empty() {
        let shared: Vec<String> = schema
            .names()
            .into_iter()
            .filter(|n| right.get(n).is_some())
            .collect();
        if shared.is_empty() {
            return Err(Diagnostic::illegal(
                format!(
                    "`matching` needs to know which columns say that two rows correspond, and these tables share no column name. Write it: `matching({}, by [id])`",
                    other.text
                ),
                span,
            ));
        }
        assumptions.push(Diagnostic::assumption(
            format!(
                "`matching` used {}, the column names both tables share. Say it to be sure: `matching({}, by [{}])`",
                list(&shared),
                other.text,
                shared.join(", ")
            ),
            span,
        ));
        shared.into_iter().map(|text| JoinKey::same(Name { text, span })).collect()
    } else {
        by.to_vec()
    };

    keys_agree(schema, right, &keys, other, "matching")?;
    Ok(keys)
}

/// The `matching` standing as a whole condition, through a `not` if there is one.
///
/// **A filtering join is a table operation in every host underneath** — dplyr
/// spells it `semi_join` and `anti_join`, polars spells it `join(how = "semi")`,
/// pandas has no single call for it at all. SQL's `EXISTS` is the outlier in
/// being an ordinary condition that can sit inside `and` and `or`.
///
/// So `matching` stands alone or negated, and nowhere else. Allowing it to
/// compose would mean one backend rendering a structure the others cannot, which
/// is the disagreement between hosts this project exists to refuse. The
/// restriction can be lifted the day every backend can carry it; a refusal is
/// always safe to relax later, and never safe to tighten.
fn filtering_join(condition: &mut Expr) -> Option<&mut Expr> {
    if matches!(condition, Expr::Matching { .. }) {
        return Some(condition);
    }
    if let Expr::Not { inner, .. } = condition {
        if matches!(**inner, Expr::Matching { .. }) {
            return Some(inner);
        }
    }
    None
}

/// The reader's step in two, so that the values reading `name` come after the
/// step that makes it: an `add` stays two `add`s, and a `summarize` is
/// followed by an `add`, because the values it would read are its answers.
fn split_at(step: &Step, name: &str) -> Option<String> {
    let reads = |value: &Expr| {
        let mut found = false;
        value.walk(&mut |e| found |= matches!(e, Expr::Column(n) if n.text == name));
        found
    };
    let (Step::Add { values, by, .. } | Step::Summarize { values, by, .. }) = step else {
        return None;
    };
    let (later, first): (Vec<Named>, Vec<Named>) = values.iter().cloned().partition(|v| reads(&v.value));
    let mut before = step.clone();
    if let Step::Add { values, .. } | Step::Summarize { values, .. } = &mut before {
        *values = first;
    }
    let after = match step {
        Step::Add { .. } => Step::Add { values: later, by: by.clone(), across: Vec::new(), span: step.span() },
        _ => Step::Add { values: later, by: Vec::new(), across: Vec::new(), span: step.span() },
    };
    Some(format!("then {} then {}", said(&before), said(&after)))
}

/// A value in one step reaching for a column another value in that same step makes.
///
/// **Every value in a step is worked out from the table as it arrives**, so the
/// second cannot see the first. That is the same rule SQL's `SELECT` has, and
/// polars' `with_columns`, and it is what makes a step one step rather than a
/// sequence hiding inside one.
///
/// It needs its own message because **dplyr's `mutate` and pandas' `assign` both
/// allow it**, so this is a shape people arrive already expecting, from either
/// language. Left to the general message they would be told there is no column
/// called `margin` while looking straight at the line where they write `margin`,
/// and would go hunting for a typo that is not there. Naming the real rule and
/// the spelling that works is the difference between a refusal and an obstacle.
fn made_here_is_not_visible(
    values: &[Named],
    schema: &Schema,
    verb: &str,
) -> Result<(), Diagnostic> {
    let made: Vec<&str> = values.iter().map(|v| v.name.text.as_str()).collect();

    for Named { name: own, value } in values {
        let mut found: Option<(String, Span)> = None;
        value.walk(&mut |e| {
            if let Expr::Column(n) = e {
                // A name already on the table is visible however this step uses
                // it: `add [revenue] as [revenue] * 2` reads the old value and
                // replaces it, which is the ordinary case and not this one.
                //
                // **A value reading its own name means a column on the table**,
                // never itself: `summarize [margin] as total([margin])` totals
                // the arriving `margin` and names the answer after it. On a
                // table with no `margin` that is a missing column, and this
                // message told the reader it was made by the same step and to
                // make it first, which cannot work. It is left to the ordinary
                // "there is no column called" with its list of what there is.
                if found.is_none()
                    && n.text != own.text
                    && schema.get(&n.text).is_none()
                    && made.contains(&n.text.as_str())
                {
                    found = Some((n.text.clone(), n.span));
                }
            }
        });

        if let Some((name, span)) = found {
            let example = read_step()
                .and_then(|step| split_at(&step, &name))
                .unwrap_or_else(|| format!("then {verb} [{}] as ... then {verb} ...", crate::parse::piece(&name)));
            let name = crate::parse::piece(&name);
            return Err(Diagnostic::illegal(
                format!(
                    "`[{name}]` is made by this same `{verb}`, so it is not on the table yet. Every value in one step is computed from the table as it arrives. Make it in a step of its own: `{example}`"
                ),
                span,
            ));
        }
    }
    Ok(())
}

/// What `add_combinations` refuses.
///
/// **The schema never changes**, which is the whole reason this verb needs no
/// clause for what a new row holds: every column is still there and still
/// nameable, so `fill_missing` can be written after it.
///
/// **One refusal here is a real rule rather than a guard against nonsense.**
/// Fewer than two columns cannot make a combination that is not already in the
/// table, whatever `by` says: the distinct values of one column, crossed with
/// nothing, are the values that column already has. So the sentence would be
/// answered by handing the table straight back, and a step that cannot do
/// anything is better refused than silently obeyed (§10 — say so rather than
/// write something close).
fn check_add_combinations(
    names: &[Name],
    by: &[Name],
    span: Span,
    schema: &Schema,
) -> Result<Schema, Diagnostic> {
    for name in names.iter().chain(by.iter()) {
        known(name, schema)?;
    }

    if names.len() < 2 {
        let one = names.first().map(|n| n.text.clone());
        let hint = match &one {
            Some(text) => {
                // The reader's step with a second column, a word no table has.
                let mended = read_step()
                    .and_then(|mut step| {
                        let Step::AddCombinations { names, .. } = &mut step else {
                            return None;
                        };
                        names.push(Name { text: "b".into(), span: Span::new(0, 0) });
                        Some(said(&step))
                    })
                    .unwrap_or_else(|| format!("add_combinations [{text}, b]"));
                format!("It needs a second column to cross `{text}` against: `{mended}`")
            }
            None => "`add_combinations [a, b]`".to_string(),
        };
        return Err(Diagnostic::illegal(
            format!(
                "`add_combinations` crosses two columns or more, and this names {}. One column on its own has no combinations to make — its distinct values are already the values it holds — so the table would come back unchanged. {hint}",
                match names.len() {
                    0 => "none".to_string(),
                    _ => "one".to_string(),
                }
            ),
            span,
        ));
    }

    // A column cannot be both crossed and held fixed. Left to the query it
    // would join a group against itself and the answer would be the table
    // unchanged, which is the same nothing the rule above refuses.
    for name in names.iter() {
        if let Some(held) = by.iter().find(|b| b.text == name.text) {
            let _ = held;
            return Err(Diagnostic::illegal(
                format!(
                    "`[{}]` is being crossed and held fixed at once, and it can only be one. Take it out of `by` to cross it, or out of the brackets to keep it as the group",
                    crate::parse::piece(&name.text)
                ),
                name.span,
            ));
        }
    }

    repeated_column(names, "the columns being crossed")?;
    repeated_column(by, "`by`")?;

    Ok(schema.clone())
}

/// One column named twice in one list.
fn repeated_column(names: &[Name], where_: &str) -> Result<(), Diagnostic> {
    for (i, a) in names.iter().enumerate() {
        if names[..i].iter().any(|b| b.text == a.text) {
            return Err(Diagnostic::illegal(
                format!("`[{}]` is named twice in {where_}", crate::parse::piece(&a.text)),
                a.span,
            ));
        }
    }
    Ok(())
}

/// A column the caller named that the table does not have.
///
/// The message names the nearest real column when there is one, and lists what
/// is actually there either way, because the list is what someone needs when the
/// name they wrote was not a typo but a memory of a different table.
/// Where `asked` reads as a header a file repeated, every name it could have
/// arrived under.
///
/// **DuckDB reads a header that repeats an earlier one, ignoring case and the
/// spaces at its ends, under a new name with a number added**: `Id,ID`
/// arrives as `Id, ID_1`. Offered the nearest name, a reader who asked for
/// `ID` was sent to `Id`, which is the file's other column.
///
/// **The names alone do not always say which, so every name that fits is
/// offered.** `X,x,x_1` and `X,x_1,x` both arrive as `X, x_1, x_1_1`, and the
/// reader's `x` is `x_1` in the first file and `x_1_1` in the second; offering
/// the first that fitted sent a reader to the wrong column 23 times in 134.
///
/// **A name the reader wrote in another case fits too.** `Id, ID_1` arrives
/// from `Id,ID` and from `Id,ID_1`, and a reader asking `ID` means `ID_1` in
/// the first and has mis-cased `Id` in the second. Offering only the
/// numbered name sent a reader who mis-cased a header to the file's other
/// column, and the names cannot say which reader this is. So a name fits when,
/// with the spaces at its ends dropped and case ignored, it is the one asked,
/// or the one asked with `_` and a number after it, once or more. There are
/// always two at least: the one asked, and a numbered one.
///
/// **The table's names are trimmed as well as the one asked.** DuckDB trims a
/// header, but a table built in the host keeps what it was given: pandas reads
/// `x ,x_1` as `"x "` and `x_1`, and asked `[x]` it was offered `"x "` alone,
/// which is the one-name offer this rule exists to end.
fn renamed_header<'a>(asked: &str, names: &'a [String]) -> Option<Vec<&'a str>> {
    let folded = asked.trim().to_lowercase();
    let same = |n: &str| n.trim().to_lowercase() == folded;
    let numbered = |n: &str| {
        n.trim()
            .to_lowercase()
            .strip_prefix(folded.as_str())
            .and_then(|rest| rest.strip_prefix('_'))
            .is_some_and(|rest| rest.split('_').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())))
    };
    if !names.iter().any(|n| same(n)) || !names.iter().any(|n| numbered(n)) {
        return None;
    }
    Some(names.iter().map(String::as_str).filter(|n| same(n) || numbered(n)).collect())
}

/// **Text compared with no quotes round it, `region == West`** (2026-12-22). A
/// bare name in R is a column, so the reader was told only that the table has
/// no column called `West`. Where the other side is text and no column's name
/// is near, the message shows the comparison with the quotes written.
fn text_without_quotes(mut told: Diagnostic, asked: &Expr, schema: &Schema) -> Diagnostic {
    let Expr::Compare { op, left, right, span } = asked else { return told };
    let text = |e: &Expr| matches!(type_of(e, schema), Ok(Type::Text));
    let mended = if let (Some(quoted), true) = (as_quoted_text(right, schema), text(left)) {
        Expr::Compare { op: *op, left: left.clone(), right: Box::new(quoted), span: *span }
    } else if let (Some(quoted), true) = (as_quoted_text(left, schema), text(right)) {
        Expr::Compare { op: *op, left: Box::new(quoted), right: right.clone(), span: *span }
    } else {
        return told;
    };
    if told.message.starts_with("there is no column called") && !told.message.contains("Did you mean") {
        let shown = format!(" If it is text, write it in quotes: `{}`. The table has:", written_as_part(&mended));
        told.message = told.message.replacen(" The table has:", &shown, 1);
    }
    told
}

/// A name the table has no column for, and none near it, as the text its
/// letters spell. None for anything else.
fn as_quoted_text(e: &Expr, schema: &Schema) -> Option<Expr> {
    let Expr::Column(name) = e else { return None };
    let names = schema.names();
    let absent = schema.get(&name.text).is_none() && nearest(&name.text, names.iter().map(String::as_str)).is_none();
    (absent && !name.text.contains('"')).then(|| Expr::Text { value: name.text.clone(), span: name.span })
}

fn known(name: &Name, schema: &Schema) -> Result<Type, Diagnostic> {
    if let Some(kind) = schema.get(&name.text) {
        return Ok(kind);
    }
    let names = schema.names();
    // **A suggestion the reader can write.** A column whose name begins or ends
    // with a space, or holds a comma or a bracket, is written in quotes inside
    // the bracket (§2.3): `[revenue]` misses ` revenue`, and the message that
    // says only "did you mean ` revenue`" sends someone round in a circle,
    // because the bare spelling of it is the one they already wrote. A name
    // that also holds a double quote cannot be quoted, and the host is the one
    // place it can still be renamed.
    // From a file, a header that repeats an earlier one arrives renamed. The
    // engine sees only the names, and a table built in R or Python can hold
    // the same ones, so what happened to the header is said as an `if`.
    if let Some(many) = renamed_header(&name.text, &names) {
        let written: Vec<String> = many
            .iter()
            .map(|s| if crate::parse::needs_quotes(s) && !s.contains('"') { format!("`[\"{s}\"]`") } else { format!("`{s}`") })
            .collect();
        let (last, rest) = written.split_last().expect("two or more");
        return Err(Diagnostic::illegal(
            format!(
                "there is no column called `{}`. Did you mean {} or {last}? If the table was read from a file, a header that repeats an earlier one, ignoring case and the spaces at its ends, arrives with a number added, and the names alone cannot say which of these is meant by `{}`. The table has: {}",
                name.text,
                rest.join(", "),
                name.text,
                list_columns(&names)
            ),
            name.span,
        ));
    }
    let one = |s: &str| {
        if !crate::parse::needs_quotes(s) {
            format!(" Did you mean `{s}`?")
        } else if s.contains('"') {
            format!(" Did you mean `{s}`? A bracket cannot hold that name, because it would need quotes and it holds a double quote, so rename the column in R or Python before the pipeline.")
        } else {
            // **"In quotes", and not where**: R quotes the name in backticks
            // and Python in `col[...]`, and the example is respelled in each.
            format!(" Did you mean `[\"{s}\"]`? That name begins or ends with a space or holds a comma or a bracket, so it is written in quotes.")
        }
    };
    // **A name that differs from a column's own only in the spaces at its ends
    // or in its case is that column**, with a numbered twin beside it or not.
    // Without one, the nearest name by edits was offered, measured on the
    // names as they stand: a space at the other end costs two edits and a
    // digit one, so ` x_2` asked of `x `, ` x_1`, `x_2 ` was offered ` x_1`.
    let folded = name.text.trim().to_lowercase();
    let fits: Vec<&str> = names.iter().map(String::as_str).filter(|n| n.trim().to_lowercase() == folded).collect();
    let suggestion = match fits.as_slice() {
        [] => nearest(&name.text, names.iter().map(|s| s.as_str())).map(one).unwrap_or_default(),
        [s] => one(s),
        many => {
            let written: Vec<String> = many
                .iter()
                .map(|s| if crate::parse::needs_quotes(s) && !s.contains('"') { format!("`[\"{s}\"]`") } else { format!("`{s}`") })
                .collect();
            let (last, rest) = written.split_last().expect("two or more");
            format!(" Did you mean {} or {last}?", rest.join(", "))
        }
    };
    // **An empty value read as a column** (2026-12-05): R's `otherwise =
    // missing` reaches here as `[missing]`, since a bare name in R is a column,
    // and was told only that there is no such column.
    let empty = if suggestion.is_empty() && ["missing", "NA", "None", "null", "NULL"].contains(&name.text.as_str()) {
        " An empty value is not a column: the text form writes it `missing`, without brackets, R writes `NA`, and Python `None`."
    } else {
        ""
    };
    Err(Diagnostic::illegal(
        format!(
            "there is no column called `{}`.{suggestion}{empty} The table has: {}",
            name.text,
            list_columns(&names)
        ),
        name.span,
    ))
}

fn duplicate_names(values: &[Named]) -> Result<(), Diagnostic> {
    for (i, a) in values.iter().enumerate() {
        if let Some(b) = values[..i].iter().find(|b| b.name.text == a.name.text) {
            let _ = b;
            return Err(Diagnostic::illegal(
                format!(
                    "`[{}]` is made twice in one step, so one of the two would be thrown away. Give them different names, or make the second one in a step of its own",
                    crate::parse::piece(&a.name.text)
                ),
                a.name.span,
            ));
        }
    }
    Ok(())
}

/// What an expression holds, read over the columns a step receives. The SQL
/// writer asks this of `to_text`'s argument, because a number is written as
/// text differently from anything else; the checker remains the one place that
/// knows.
pub(crate) fn type_of(expr: &Expr, schema: &Schema) -> Result<Type, Diagnostic> {
    check_expr(expr, schema)
}

fn check_expr(expr: &Expr, schema: &Schema) -> Result<Type, Diagnostic> {
    match expr {
        Expr::Column(name) => known(name, schema),
        Expr::Text { .. } => Ok(Type::Text),
        Expr::Whole { .. } | Expr::Decimal { .. } => Ok(Type::Number),
        Expr::Truth { .. } => Ok(Type::Truth),
        Expr::Missing { .. } => Ok(Type::Unknown),

        // **Reaching here means it was written outside a `keep`**, in an
        // `add`, a `when`, a `summarize`: a `keep` refuses its own leftovers
        // first, in `quantifier_in_keep`. It asks one question of many columns
        // and answers yes or no, so it is a condition and nothing else — the
        // same restriction `matching` has, for a related reason. Here the
        // reader is marking rows rather than keeping them, so the advice is
        // the condition written out, which a `keep` would only filter by.
        Expr::Quantified { .. } => Err(quantifier_outside_keep(expr, expr, schema)),
        Expr::AcrossRow { agg, selector, parts, .. } => across_kind(agg, selector, parts, schema),

        // **Every test has to be a question and every value has to hold the same
        // kind of thing**, because they all end up in one column. Both are rules
        // the grammar already applies elsewhere: `keep` asks the first of a
        // condition, and `join`'s keys, `fill_missing`'s filler, `first_present`
        // and `lengthen` all ask the second.
        Expr::When { arms, otherwise, span } => {
            for (test, _) in arms.iter() {
                let kind = check_expr(test, schema)?;
                if !kind.agrees_with(Type::Truth) {
                    return Err(Diagnostic::illegal(
                        format!(
                            "each thing `when` tests has to be a question that is either yes or no, and this is {}. Compare it to something: `is`, `>`, `<`, or `is in {{...}}`",
                            kind.name()
                        ),
                        test.span(),
                    ));
                }
            }

            let values = arms
                .iter()
                .map(|(_, v)| v)
                .chain(otherwise.iter().map(|e| e.as_ref()));
            let mut settled: Option<(Type, Span)> = None;
            for value in values {
                let kind = check_expr(value, schema)?;
                if kind == Type::Unknown {
                    continue;
                }
                match settled {
                    None => settled = Some((kind, value.span())),
                    Some((agreed, _)) if !agreed.agrees_with(kind) => {
                        return Err(Diagnostic::illegal(
                            format!(
                                "`when` gives one column, so all of its answers have to be the same kind of thing. One of them is {} and this is {}{}",
                                agreed.name(),
                                kind.name(),
                                if date_against_number(agreed, kind) { format!(". {}", convert_one(agreed, kind)) } else { String::new() }
                            ),
                            value.span(),
                        ));
                    }
                    _ => {}
                }
            }

            if arms.is_empty() {
                return Err(Diagnostic::illegal(
                    "`when` needs at least one question and the answer that goes with it: `when([score] >= 90, \"A\", otherwise \"C\")`",
                    *span,
                ));
            }
            Ok(settled.map(|(k, _)| k).unwrap_or(Type::Unknown))
        }

        Expr::Arithmetic { left, right, op, span } => {
            operator_handed_missing(&op.to_string(), expr, &[left, right], Some(Type::Number), schema)?;
            if let Some(days) = date_chain(expr, schema) {
                return Err(Diagnostic::illegal(format!("`{op}` works on numbers, and {days}"), *span));
            }
            if let Some(joined) = (*op == Arith::Add).then(|| text_chain(expr, schema)).flatten() {
                return Err(Diagnostic::illegal(
                    format!("`+` works on numbers, and this is text. To put text together: `{joined}`"),
                    *span,
                ));
            }
            let l = check_expr(left, schema)?;
            let r = check_expr(right, schema)?;
            // **A date take a date, and a date and a number of days, have
            // words of their own** (round 18): `days_between` and
            // `days_after`. The refusal named a date's parts instead, and
            // `day([e]) - day([d])`, followed, answers -26 across a month's
            // end where the days between are 5. The example is the reader's
            // whole sum, so the caret is too.
            //
            // **A date and a time is read as its date** (round 19's finding 8):
            // a pandas reader's dates are `pd.to_datetime` columns, which god
            // reads as dates and times, and the date's parts, followed, answer
            // wrong across a month's end. The two words read a date, so a date
            // and a time is handed them through `to_date`, and the days between
            // are whole calendar days.
            let date = |k: Type| matches!(k, Type::Date | Type::Timestamp);
            let day = |e: &Expr, k: Type| if k == Type::Timestamp { format!("to_date({})", written(e)) } else { written(e) };
            let (a, b) = (day(left, l), day(right, r));
            let what = |k: Type| if k == Type::Timestamp { "this is a date and a time, which holds none" } else { "this is a date, which holds none" };
            // **A count taken away keeps its own parentheses** (round 19's
            // finding 2): `[d] - ([revenue] + [cost])` was shown `days_after([d],
            // 0 - [revenue] + [cost])`, which takes the revenue off and puts the
            // cost back on, and answers other dates without a word.
            let less = |e: &Expr| match e {
                Expr::Arithmetic { op: Arith::Add | Arith::Subtract, .. } => format!("0 - ({})", written(e)),
                _ => format!("0 - {}", written(e)),
            };
            // Two dates counted between, one of them a date and a time, are
            // calendar days, as `to_date` makes them (round 20's question 17).
            let calendar = if l == Type::Timestamp || r == Type::Timestamp { ("calendar days", ", with the time of day dropped") } else { ("days", "") };
            let days = match (op, date(l), date(r)) {
                (Arith::Subtract, true, true) => Some(format!("these are two dates, which hold none. The {} from one to the other{}: `days_between({b}, {a})`", calendar.0, calendar.1)),
                (Arith::Add, true, false) if r.agrees_with(Type::Number) => {
                    let (dropped, seconds) = on_a_time(l);
                    Some(format!("{}. The date so many days on{dropped}: `days_after({a}, {})`{seconds}", what(l), written(right)))
                }
                (Arith::Add, false, true) if l.agrees_with(Type::Number) => {
                    let (dropped, seconds) = on_a_time(r);
                    Some(format!("{}. The date so many days on{dropped}: `days_after({b}, {})`{seconds}", what(r), written(left)))
                }
                (Arith::Subtract, true, false) if r.agrees_with(Type::Number) => {
                    let (dropped, seconds) = on_a_time(l);
                    Some(format!("{}. The date so many days before{dropped}: `days_after({a}, {})`{seconds}", what(l), match right.written_number() { Some(n) => format!("{}", -n), None => less(right) }))
                }
                _ => None,
            };
            if let Some(days) = days {
                return Err(Diagnostic::illegal(
                    format!("`{op}` works on numbers, and {days}"),
                    *span,
                ));
            }
            for (kind, side) in [(l, left.as_ref()), (r, right.as_ref())] {
                // A date holds no number, and no conversion makes it one: the
                // refusal names its parts, the numbers it does hold, under a
                // caret on the whole of it (round 14).
                if matches!(kind, Type::Date | Type::Timestamp) {
                    return Err(Diagnostic::illegal(
                        format!("`{op}` works on numbers, and this is {}, which holds no number. {}", kind.name(), date_parts(side)),
                        caret_of(side),
                    ));
                }
                if !kind.agrees_with(Type::Number) {
                    return Err(Diagnostic::illegal(
                        format!("`{op}` works on numbers, and this is {}. Convert it first, or compare it instead: `is`, `>`, `<`", kind.name()),
                        side.span(),
                    ));
                }
            }
            Ok(Type::Number)
        }

        Expr::Compare { left, right, span, op } => {
            let word = match op {
                Compare::Is => "is",
                Compare::IsNot => "is not",
                Compare::Less => "<",
                Compare::LessOrEqual => "<=",
                Compare::Greater => ">",
                Compare::GreaterOrEqual => ">=",
            };
            operator_handed_missing(word, expr, &[left, right], None, schema)?;
            let l = check_expr(left, schema).map_err(|d| text_without_quotes(d, expr, schema))?;
            let r = check_expr(right, schema).map_err(|d| text_without_quotes(d, expr, schema))?;
            if !l.agrees_with(r) {
                let date = |t: Type| matches!(t, Type::Date | Type::Timestamp);
                let text = |t: Type| t == Type::Text;
                let repaired = match (l, r) {
                    _ if date(l) && text(r) => Some((left.as_ref().clone(), text_as_date(right, l))),
                    _ if text(l) && date(r) => Some((right.as_ref().clone(), text_as_date(left, r))),
                    _ => None,
                };
                let repair = match repaired {
                    None => convert_one(l, r).to_string(),
                    Some((_, None)) => {
                        "Write the date year first, in `to_date`: `to_date(\"2026-01-15\")`".to_string()
                    }
                    Some((other, Some(made))) => {
                        let (left, right) = if date(l) { (other, made) } else { (made, other) };
                        let example = Expr::Compare { op: *op, left: Box::new(left), right: Box::new(right), span: *span };
                        format!("Make the text a date: `{}`", written_as_part(&example))
                    }
                };
                return Err(Diagnostic::illegal(
                    format!("this compares {} with {}, which can never match. {repair}", l.name(), r.name()),
                    *span,
                ));
            }
            Ok(Type::Truth)
        }

        Expr::Logic { left, right, op, .. } => {
            let word = match op {
                Logic::And => "and",
                Logic::Or => "or",
            };
            operator_handed_missing(word, expr, &[left, right], None, schema)?;
            for side in [left.as_ref(), right.as_ref()] {
                let kind = check_expr(side, schema)?;
                if !kind.agrees_with(Type::Truth) {
                    return Err(Diagnostic::illegal(
                        format!("`{word}` joins two questions, and this is {}. Make it a question first: `{}`", kind.name(), made_a_question(side, kind)),
                        caret_of(side),
                    ));
                }
            }
            Ok(Type::Truth)
        }

        Expr::Not { inner, span } => {
            operator_handed_missing("not", expr, &[inner], None, schema)?;
            let kind = check_expr(inner, schema)?;
            if !kind.agrees_with(Type::Truth) {
                return Err(Diagnostic::illegal(
                    format!("`not` turns a question around, and this is {}. Make it a question first: `not ({})`", kind.name(), made_a_question(inner, kind)),
                    *span,
                ));
            }
            Ok(Type::Truth)
        }

        Expr::In { left, set, span, negated } => {
            // **A set holds values, and a hole is none of them**
            // (2026-11-12). `[revenue] is in {1, missing}`
            // is missing, not no, on every row the set does not hold, as SQL
            // reads it, and dplyr, pandas and polars answered no there,
            // wrong without a word. A reader who writes it means a value or
            // a hole, which is two questions, so the example asks both.
            let hole = |e: &Expr| {
                matches!(e, Expr::Missing { .. })
                    || matches!(e, Expr::Call { name, args, .. }
                        if matches!(name.as_str(), "to_number" | "to_text" | "to_date" | "to_datetime")
                            && matches!(args.as_slice(), [Expr::Missing { .. }]))
            };
            if set.iter().any(hole) {
                let values: Vec<Expr> = set.iter().filter(|e| !hole(e)).cloned().collect();
                let is_missing = Expr::IsMissing { inner: left.clone(), negated: false, span: *span };
                let asked = if values.is_empty() {
                    is_missing
                } else {
                    Expr::Logic {
                        op: Logic::Or,
                        left: Box::new(Expr::In { left: left.clone(), set: values, negated: false, span: *span }),
                        right: Box::new(is_missing),
                        span: *span,
                    }
                };
                let example = match asked {
                    Expr::IsMissing { inner, span, .. } if *negated => Expr::IsMissing { inner, negated: true, span },
                    asked if *negated => Expr::Not { inner: Box::new(asked), span: *span },
                    asked => asked,
                };
                return Err(Diagnostic::illegal(
                    format!(
                        "a set holds the values a column might hold, and `missing` is none of them: every row the set does not hold would be missing rather than no. To ask about holes too: `{}`",
                        written_as_part(&example)
                    ),
                    *span,
                ));
            }
            // **A set holds values written out, and a column is none of them**
            // (2026-11-13). The query asks
            // `[revenue] is in {[cost], 100}` of each row against its own cost,
            // while R's `%in%`, pandas' `isin` and polars' `is_in` read a
            // column in a set as every value it holds, and dplyr answered so
            // without a word. R's `revenue %in% c(cost, 100)` is this
            // sentence, so the host's meaning is the one its reader brings.
            // The example asks each row apart, as the query did: what was
            // written stays in the set.
            if let Some(read) = set.iter().find(|e| !crate::backend::reads_no_row(e)) {
                // **`region %in% c(West, East)` left the quotes out** (2026-12-22),
                // and was told to compare against `West` on its own, which is
                // refused in turn because the table has no such column.
                let quoted: Option<Vec<Expr>> = set
                    .iter()
                    .map(|e| if crate::backend::reads_no_row(e) { Some(e.clone()) } else { as_quoted_text(e, schema) })
                    .collect();
                if let (Some(set), Ok(Type::Text)) = (quoted, type_of(left, schema)) {
                    let example = Expr::In { left: left.clone(), set, negated: *negated, span: *span };
                    return Err(Diagnostic::illegal(
                        format!(
                            "there is no column called `{}`. If it is text, write it in quotes: `{}`. The table has: {}",
                            written(read).trim_matches(['[', ']']),
                            written_as_part(&example),
                            list_columns(&schema.names())
                        ),
                        *span,
                    ));
                }
                let values: Vec<Expr> = set.iter().filter(|e| crate::backend::reads_no_row(e)).cloned().collect();
                let mut parts: Vec<Expr> = Vec::new();
                if !values.is_empty() {
                    parts.push(Expr::In { left: left.clone(), set: values, negated: false, span: *span });
                }
                for member in set.iter().filter(|e| !crate::backend::reads_no_row(e)) {
                    parts.push(Expr::Compare { op: Compare::Is, left: left.clone(), right: Box::new(member.clone()), span: *span });
                }
                let example = match (parts.as_slice(), *negated) {
                    ([Expr::Compare { left, right, span, .. }], true) => {
                        Expr::Compare { op: Compare::IsNot, left: left.clone(), right: right.clone(), span: *span }
                    }
                    _ => {
                        let asked = parts
                            .into_iter()
                            .reduce(|a, b| Expr::Logic { op: Logic::Or, left: Box::new(a), right: Box::new(b), span: *span })
                            .expect("a set that reads a row holds at least one member");
                        if *negated { Expr::Not { inner: Box::new(asked), span: *span } } else { asked }
                    }
                };
                return Err(Diagnostic::illegal(
                    format!(
                        "a set holds values written out, and `{}` is read from the table. Compare against it on its own: `{}`",
                        written(read),
                        written_as_part(&example)
                    ),
                    *span,
                ));
            }
            let mut sides: Vec<&Expr> = vec![left];
            sides.extend(set.iter());
            operator_handed_missing("is in", expr, &sides, None, schema)?;
            let l = check_expr(left, schema)?;
            for value in set {
                let kind = check_expr(value, schema)?;
                if !kind.agrees_with(l) {
                    return Err(Diagnostic::illegal(
                        format!(
                            "this set holds {} while the column is {}, so nothing in it could ever match. {}",
                            kind.name(),
                            l.name(),
                            // A date holds no number, and no word makes
                            // one: the set is written in the column's kind.
                            if date_against_number(kind, l) {
                                format!("Write the values as {} instead, since no word makes a date a number or a number a date", l.name())
                            } else if let Some(made) = Some(set)
                                .filter(|_| matches!(l, Type::Date | Type::Timestamp) && kind == Type::Text)
                                .and_then(|set| set.iter().map(|v| match v {
                                    Expr::Text { .. } => text_as_date(v, l),
                                    _ => Some(v.clone()),
                                }).collect::<Option<Vec<Expr>>>())
                            {
                                let example = Expr::In { left: left.clone(), set: made, negated: false, span: *span };
                                format!("Make each a date: `{}`", written_as_part(&example))
                            } else {
                                format!("Write the values as {} instead", l.name())
                            }
                        ),
                        value.span(),
                    ));
                }
            }
            let _ = span;
            Ok(Type::Truth)
        }

        // Both sides are text, because asking whether a number begins with
        // something is asking about how it happens to be printed.
        Expr::TextTest { op, left, value, span } => {
            operator_handed_missing(op.words(), expr, &[left, value], Some(Type::Text), schema)?;
            for (side, what) in [(left.as_ref(), "this"), (value.as_ref(), "the value")] {
                let kind = check_expr(side, schema)?;
                if !kind.agrees_with(Type::Text) {
                    return Err(Diagnostic::illegal(
                        format!(
                            "`{}` compares text with text, and {what} is {}. Convert it first: `{}`",
                            op.words(),
                            kind.name(),
                            converted(side, "to_text")
                        ),
                        caret_of(side),
                    ));
                }
            }
            let _ = span;
            Ok(Type::Truth)
        }

        // Reaching here means `kind` is outside a `where` that chooses columns,
        // because those resolve the whole condition before this runs.
        //
        // A `keep` asking only about columns, never what is in one, is the
        // reader's own question asked in the right place.
        Expr::ColumnKind { span } => {
            let theirs = read_step().and_then(|step| match step {
                Step::Keep { condition, .. } if !reads_a_column(&condition) => {
                    Some(format!("pick where {}", written(&condition)))
                }
                _ => None,
            });
            Err(Diagnostic::illegal(
                format!(
                    "`kind` means what a column holds, and the `where` that chooses columns is the one place that asks. Write it as `{}`",
                    theirs.unwrap_or_else(|| "pick where kind is \"number\"".to_string())
                ),
                *span,
            ))
        }

        // Reaching here means `value` is outside an `add where`, a
        // `summarize where` or an `any … as`, because those expand it before
        // this runs. The example is the reader's step with a column there.
        Expr::ColumnValue { span } => Err(Diagnostic::illegal(
            match reading_with(*span, &made("column")) {
                Some(step) => format!(
                    "`value` means the column being worked on, and only `add where`, `summarize where` and `any … as` have one. Name the column you mean: `{step}`"
                ),
                // "In brackets" was the text form's spelling, beside an example
                // respelled in the reader's (2026-12-08, found by a review).
                None => "`value` means the column being worked on, and only `add where`, `summarize where` and `any … as` have one. Name the column you mean in its place".to_string(),
            },
            *span,
        )),

        // Reaching here means `name` is somewhere other than a `pick where`,
        // because that case resolves the whole condition before this runs.
        Expr::ColumnName { span } => Err(Diagnostic::illegal(
            "`name` means the name of a column, and `pick where` is the one place that asks about a name. To test what is *in* a column called name, write the column: `[name]`",
            *span,
        )),

        // A window is a number: a place, or a position. What it may be *next to*
        // is decided by the step it sits in, not here.
        Expr::Window { key, .. } => {
            if let Some(k) = key {
                known(&k.column, schema)?;
            }
            Ok(Type::Number)
        }

        // Reaching here means `matching` is somewhere other than standing as a
        // whole `keep` condition, because the Keep arm peels that case off first.
        // The rest of the condition is the reader's, read from the step,
        // wherever only `and` stands between it and the `matching`.
        Expr::Matching { span, .. } => {
            let rest = match read_step() {
                // Unchanged means something other than `and` stood around it.
                Some(Step::Keep { condition, .. }) => {
                    without(&condition, *span).filter(|rest| *rest != condition).map(|e| written(&e))
                }
                _ => None,
            };
            Err(Diagnostic::illegal(
                format!(
                    "`matching` chooses whole rows, so it is the whole question `keep` asks rather than one part of it. Ask it in its own step: `then keep where {} then keep where {}`",
                    written(expr),
                    rest.as_deref().unwrap_or("...")
                ),
                *span,
            ))
        }

        Expr::IsMissing { inner, .. } => {
            check_expr(inner, schema)?;
            Ok(Type::Truth)
        }

        // `look_up([code], "W", "West", …, otherwise [code])` — the lookup
        // table. The pairs are written values on both sides, because the word
        // means a table: a computed test or a computed answer is `when`'s job,
        // and the refusals say so. `otherwise` is any ordinary value — the
        // column itself is the canonical one — so keeping, dropping and
        // defaulting are all the same sentence with a different ending.
        Expr::Lookup { subject, pairs, otherwise, span } => {
            let subject_kind = check_expr(subject, schema)?;
            // A computed value or answer is shown the reader's whole
            // `look_up` written as the `when` it means, under the whole call.
            //
            // **A value looked up that is itself a question is the question
            // `when` asks** (2026-12-05). `look_up([region], [revenue] > 100,
            // "big", ...)` was shown `when([region] is [revenue] > 100, ...)`,
            // which asks whether a region is a yes or a no and is refused
            // when pasted. A question stands in `when` as it was written.
            let as_when = || {
                let arms: Vec<String> = pairs
                    .iter()
                    .map(|(from, to)| match from {
                        Expr::Compare { .. }
                        | Expr::Logic { .. }
                        | Expr::Not { .. }
                        | Expr::In { .. }
                        | Expr::IsMissing { .. }
                        | Expr::TextTest { .. }
                        | Expr::Quantified { .. } => format!("{}, {}", written(from), written(to)),
                        _ => format!("{} is {}, {}", written(subject), written(from), written(to)),
                    })
                    .collect();
                format!("when({}, otherwise {})", arms.join(", "), written(otherwise))
            };

            // The key of a literal, for spotting the same value written twice.
            // Only the shapes admitted below ever reach it.
            let key_of = |e: &Expr| match e {
                Expr::Text { value, .. } => format!("\"{value}\""),
                Expr::Whole { value, .. } => value.to_string(),
                Expr::Decimal { value, .. } => value.to_string(),
                Expr::Truth { value, .. } => if *value { "yes" } else { "no" }.to_string(),
                _ => unreachable!("refused before the key is taken"),
            };

            let mut seen: Vec<String> = Vec::new();
            let mut becomes: Option<Type> = None;
            for (from, to) in pairs {
                match from {
                    Expr::Text { .. }
                    | Expr::Whole { .. }
                    | Expr::Decimal { .. }
                    | Expr::Truth { .. } => {}
                    Expr::Missing { span } => {
                        return Err(Diagnostic::illegal(
                            "a missing value never equals anything, so it cannot be looked up. `fill_missing` is the word for filling holes, and `first_present` chooses around one",
                            *span,
                        ));
                    }
                    other => {
                        return Err(Diagnostic::illegal(
                            format!(
                                "`look_up` pairs written values, so each value looked up is written out, and `{}` is computed. To test anything computed, `when` is the word: `{}`",
                                written(other),
                                as_when()
                            ),
                            *span,
                        ));
                    }
                }
                let from_kind = check_expr(from, schema)?;
                if !from_kind.agrees_with(subject_kind) {
                    return Err(Diagnostic::illegal(
                        format!(
                            "this looks up {} in a column holding {}, so it could never match. Write the value as {}",
                            from_kind.name(),
                            subject_kind.name(),
                            subject_kind.name()
                        ),
                        from.span(),
                    ));
                }
                let key = key_of(from);
                if seen.contains(&key) {
                    return Err(Diagnostic::illegal(
                        format!("`{key}` is looked up twice, and the second answer could never be reached. Name each value once"),
                        from.span(),
                    ));
                }
                seen.push(key);

                match to {
                    Expr::Text { .. }
                    | Expr::Whole { .. }
                    | Expr::Decimal { .. }
                    | Expr::Truth { .. }
                    | Expr::Missing { .. } => {}
                    other => {
                        return Err(Diagnostic::illegal(
                            format!(
                                "what a value becomes is written out too, and `{}` is computed. For a computed answer, `when` is the word: `{}`",
                                written(other),
                                as_when()
                            ),
                            *span,
                        ));
                    }
                }
                let to_kind = check_expr(to, schema)?;
                if to_kind != Type::Unknown {
                    match becomes {
                        None => becomes = Some(to_kind),
                        Some(agreed) if !agreed.agrees_with(to_kind) => {
                            return Err(Diagnostic::illegal(
                                format!(
                                    "`look_up` gives one column, so everything it gives has to hold the same kind of thing. One answer is {} and this is {}",
                                    agreed.name(),
                                    to_kind.name()
                                ),
                                to.span(),
                            ));
                        }
                        _ => {}
                    }
                }
            }

            // The fallback is an ordinary value seat, exactly as `when`'s
            // branches are: whatever may stand in one of those may stand here,
            // and the step's own rules govern the rest.
            let otherwise_kind = check_expr(otherwise, schema)?;
            if otherwise_kind != Type::Unknown {
                match becomes {
                    None => becomes = Some(otherwise_kind),
                    Some(agreed) if !agreed.agrees_with(otherwise_kind) => {
                        return Err(Diagnostic::illegal(
                            format!(
                                "`look_up` gives one column, and `otherwise` is {} where the answers are {}. Give the same kind of thing, or convert",
                                otherwise_kind.name(),
                                agreed.name()
                            ),
                            otherwise.span(),
                        ));
                    }
                    _ => {}
                }
            }

            Ok(becomes.unwrap_or(Type::Unknown))
        }

        // `rolling(average([x]), 7)` — an aggregate asked of the last n rows.
        //
        // **Six aggregates may stand inside it, and each exclusion has a
        // reason a message can say.** `first` derives, `last` is the row
        // itself, `row_count` answers the number that was written, and
        // `unique_count` is a sentence one engine cannot write — measured:
        // Spark refuses a distinct aggregate over any window frame, and a
        // sentence that runs on one engine and is refused by another is the
        // quiet disagreement §3.1 exists to end.
        Expr::Rolling { agg, agg_span, args, count, span } => {
            let Some(function) = vocabulary::lookup(agg) else {
                let suggestion = nearest(agg, vocabulary::FUNCTIONS.iter().map(|f| f.name))
                    .map(|s| format!(" Did you mean `{s}`?"))
                    .unwrap_or_default();
                return Err(Diagnostic::illegal(
                    format!(
                        "there is no function called `{agg}`.{suggestion} The grammar has: {}",
                        vocabulary::FUNCTIONS
                            .iter()
                            .map(|f| f.name)
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    *agg_span,
                ));
            };

            const ROLLING_AGGREGATES: &str =
                "`total`, `average`, `median`, `percentile`, `smallest`, `largest` and `standard_deviation`";
            match function.kind {
                vocabulary::Kind::Window => {
                    return Err(Diagnostic::illegal(
                        format!("`rolling` holds an aggregate — a value that spans rows — and `{agg}` is already a value computed along them. The aggregates are {ROLLING_AGGREGATES}"),
                        *agg_span,
                    ));
                }
                vocabulary::Kind::Scalar => {
                    return Err(Diagnostic::illegal(
                        format!("`rolling` asks about a stretch of rows, and `{agg}` works on one value at a time. The aggregates are {ROLLING_AGGREGATES}"),
                        *agg_span,
                    ));
                }
                vocabulary::Kind::Aggregate => {}
            }

            match agg.as_str() {
                "first" => {
                    let column = args.first().map(written).unwrap_or_else(|| "[x]".into());
                    // **A window of one row is the row**: `rolling(first([cost]),
                    // 1)` was told `previous([cost], 6)`, the manual's window of
                    // seven, which answered with the value six rows back.
                    if matches!(**count, Expr::Whole { value: 1, .. }) {
                        return Err(Diagnostic::illegal(
                            format!("a window of one row holds only the row itself, so its first value is the row's own: `{column}`"),
                            *span,
                        ));
                    }
                    let rows = match **count {
                        Expr::Whole { value, .. } if value > 1 => value,
                        _ => 7,
                    };
                    return Err(Diagnostic::illegal(
                        format!("the first value of the last few rows is a value from a fixed distance back, and `previous` already says that: `previous({column}, {})` is the first of a window of {rows}", rows - 1),
                        *span,
                    ));
                }
                "last" => {
                    return Err(Diagnostic::illegal(
                        "the last value of the last few rows is the row's own value. Use the column",
                        *agg_span,
                    ));
                }
                "row_count" => {
                    return Err(Diagnostic::illegal(
                        "every full window holds the number of rows that was written, and a window that is not yet full answers `missing`, so counting them answers nothing the sentence did not already say",
                        *agg_span,
                    ));
                }
                "unique_count" => {
                    return Err(Diagnostic::illegal(
                        "no query can count distinct values over a moving window on every engine underneath, so the sentence would answer on one and be refused by another. `unique_count` works at full width in `summarize`",
                        *agg_span,
                    ));
                }
                // **The same shape as `unique_count`'s refusal, and it is the
                // printed side that decides it.** Both SQL engines will run a
                // text join over a window frame; pandas and polars have no
                // moving text join at all, their rolling families being numeric
                // throughout. So the sentence would answer where it executes
                // and be unspellable where it prints, which is the quiet
                // disagreement a refusal exists to end.
                //
                // Without this arm the word fell through to the numeric check
                // below and was refused for working on numbers, which is the
                // opposite of what it does.
                "join_rows" => {
                    return Err(Diagnostic::illegal(
                        "`join_rows` runs text together, and no moving window of text can be spelled on every target the grammar writes. Join at full width in `summarize`, or give the rows a group and join within it",
                        *agg_span,
                    ));
                }
                _ => {}
            }

            if !function.arity.accepts(args.len()) {
                let wants = function.arity.wanted();
                return Err(Diagnostic::illegal(
                    format!(
                        "`{agg}` takes {wants}, and {} {} written",
                        args.len(),
                        if args.len() == 1 { "was" } else { "were" }
                    ),
                    *agg_span,
                ));
            }

            // **A plain column, the rule an ordering position already has**:
            // the computed value is one `add` away, and a second spelling of
            // that `add` is what this refusal declines to be.
            let Some(Expr::Column(column)) = args.first() else {
                let computed = args
                    .first()
                    .map(|a| written(&typed_holes(a, Some(Type::Number), schema)))
                    .unwrap_or_else(|| "...".into());
                let step = args.first().and_then(|first| reading_with(first.span(), &made("v")));
                let then = step.unwrap_or_else(|| format!("add [answer] as rolling({agg}([v]), {})", written(count)));
                return Err(Diagnostic::illegal(
                    format!("`rolling` reads a column, and the computed value is an `add` away: `then add [v] as {computed} then {then}`"),
                    args.first().map(Expr::span).unwrap_or(*agg_span),
                ));
            };
            let kind = known(column, schema)?;
            if !kind.agrees_with(Type::Number) {
                return Err(Diagnostic::illegal(
                    format!("`{agg}` works on numbers, and this column is {}. Convert the column first", kind.name()),
                    column.span,
                ));
            }

            if let ("percentile", Some(share)) = (agg.as_str(), args.get(1)) {
                percentile_asked(share, &written(&args[0]))?;
            }

            // How many rows, judged the way `previous` judges how far: a plain
            // whole number, written out, with each wrong shape sent its own
            // sentence. A negative arrives as `0 - n` because the lexer has no
            // negative literal.
            let negated = matches!(
                count.as_ref(),
                Expr::Arithmetic { op: Arith::Subtract, left, right, .. }
                    if matches!(**left, Expr::Whole { value: 0, .. })
                        && matches!(**right, Expr::Whole { .. })
            );
            if negated {
                return Err(Diagnostic::illegal(
                    "the window reaches back from the row itself, so how many rows it holds cannot be negative",
                    count.span(),
                ));
            }
            let Expr::Whole { value, .. } = count.as_ref() else {
                return Err(Diagnostic::illegal(
                    "the second thing `rolling` takes is how many rows the window holds, written as a plain whole number, such as `7`. It cannot be computed per row",
                    caret_of(count),
                ));
            };
            if *value == 0 {
                return Err(Diagnostic::illegal(
                    "a window of no rows asks nothing. It holds the row itself and the rows above it, so the smallest one is 2",
                    count.span(),
                ));
            }
            if *value == 1 {
                return Err(Diagnostic::illegal(
                    "a window of one row is the row itself, so there is nothing rolling about it. Use the column, or widen the window",
                    count.span(),
                ));
            }

            Ok(Type::Number)
        }

        Expr::Call { name, args, span } => {
            let Some(function) = vocabulary::lookup(name) else {
                // **A word the grammar used to have gets its own sentence.**
                // The nearest-name guess cannot help here — `to_whole` is not a
                // near miss for anything — and the reader wrote a word that
                // worked last week, so what they need is which of the two
                // replaced it rather than a list of thirty-four to search.
                if name == "to_whole" {
                    let number = match args.as_slice() {
                        [one] => written(one),
                        _ => "[x]".into(),
                    };
                    return Err(Diagnostic::illegal(
                        format!("there is no function called `to_whole`. The grammar has one kind of number, so a whole number is a rounding, and the words say which way it goes: `round_below({number})` goes down, so -5.5 becomes -6, and `round_above({number})` goes up, so -5.5 becomes -5. For the nearest whole number, `round_to({number}, 0)`"),
                        *span,
                    ));
                }
                // **Another library's word is told god's** (2026-11-14): a reader
                // arriving from R, pandas, polars or SQL writes the name their
                // hands know, and the nearest spelling of god's own was rarely
                // it: `mean` was offered nothing, and `paste` was offered `last`.
                if let Some(message) = pattern_test(name, args) {
                    return Err(Diagnostic::illegal(message, *span));
                }
                if let Some(message) = question_between(name, args) {
                    return Err(Diagnostic::illegal(message, *span));
                }
                if let Some(example) = across_the_row(name, args) {
                    return Err(Diagnostic::illegal(
                        format!("there is no function called `{name}`. Across the columns of each row, the grammar writes it out: {example}"),
                        *span,
                    ));
                }
                if let Some(steps) = in_steps(name, args) {
                    return Err(Diagnostic::illegal(format!("there is no function called `{name}`. {steps}"), *span));
                }
                // **Julia's `÷` and `fld` divide and keep the whole number**, and
                // the first of them goes towards zero.
                if let ("div" | "fld", [number, by]) = (name.as_str(), args.as_slice()) {
                    let side = |e: &Expr| if let Expr::Arithmetic { .. } = e { format!("({})", written(e)) } else { written(e) };
                    let (sign, note) = match name.as_str() {
                        "div" => (" (`÷` in Julia)", ", which goes down below zero too: -3.5 becomes -4, where `div` gives -3"),
                        _ => ("", ""),
                    };
                    return Err(Diagnostic::illegal(
                        format!("there is no function called `{name}`{sign}. The grammar says it with the words it has: `round_below({} / {})`{note}", side(number), side(by)),
                        *span,
                    ));
                }
                if let Some(example) = composed(name, args) {
                    return Err(Diagnostic::illegal(
                        format!("there is no function called `{name}`. The grammar says it with the words it has: `{example}`"),
                        *span,
                    ));
                }
                if let Some((word, example)) = host_word(name, args, &|e| type_of(e, schema).ok()) {
                    // numpy's deviation is the population's, where R's `sd`,
                    // pandas' `.std()` and god's word take the sample's
                    // (round 19's question 21), so the example answers a
                    // little more than numpy did, and says so. **Inside
                    // another library's name too** (round 20's finding 3):
                    // `np.round(np.std(…), 1)` is told the inner word at once,
                    // and the note was lost with the outer name.
                    let numpy_std = |n: &str| matches!(n, "np.std" | "np.nanstd" | "numpy.std" | "numpy.nanstd");
                    let mut population = numpy_std(name);
                    for arg in args {
                        arg.walk(&mut |e| {
                            if let Expr::Call { name, .. } = e {
                                population |= numpy_std(name);
                            }
                        });
                    }
                    let note = if population {
                        ". It is the sample deviation, as R's `sd` and pandas' `.std()` are; numpy's is the population's, a little smaller"
                    } else if word == "to_datetime" {
                        ". Where only the day is wanted, `to_date`"
                    } else if word == "weekday" {
                        ". It counts from Monday, which is 1, to Sunday, which is 7"
                    } else if matches!(name.as_str(), "rem" | "fmod" | "np.fmod" | "math.fmod") {
                        // What is left over takes the sign of the number divided
                        // there, and of the number it is divided by here.
                        ". Below zero the two differ: with -7 and 3 it answers 2, and the other -1"
                    } else {
                        ""
                    };
                    // Julia has a sign for this one, and most write the sign.
                    let sign = if name == "rem" { " (`%` in Julia)" } else { "" };
                    return Err(Diagnostic::illegal(
                        format!("there is no function called `{name}`{sign}; the grammar's word for it is `{word}`: `{example}`{note}"),
                        *span,
                    ));
                }
                let suggestion = nearest(name, vocabulary::FUNCTIONS.iter().map(|f| f.name))
                    .map(|s| format!(" Did you mean `{s}`?"))
                    .unwrap_or_default();
                return Err(Diagnostic::illegal(
                    format!(
                        "there is no function called `{name}`.{suggestion} The grammar has: {}",
                        vocabulary::FUNCTIONS
                            .iter()
                            .map(|f| f.name)
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    *span,
                ));
            };

            if !function.arity.accepts(args.len()) {
                let wants = function.arity.wanted();
                // `total([v], [w])` is a reader asking across the row.
                let across = match name.as_str() {
                    "total" => across_the_row("sum", args),
                    "average" => across_the_row("mean", args),
                    "largest" => across_the_row("max", args),
                    "smallest" => across_the_row("min", args),
                    _ => None,
                }
                .map(|example| format!(". Across the columns of each row, the grammar writes it out: {example}"))
                .unwrap_or_default();
                return Err(Diagnostic::illegal(
                    format!(
                        "`{name}` takes {wants}, and {} {} written{across}",
                        args.len(),
                        if args.len() == 1 { "was" } else { "were" }
                    ),
                    *span,
                ));
            }

            // **A function handed a written `missing` is refused, as a lone
            // `missing` is** (2026-11-12).
            // Its answer is missing on every row, and the hole
            // it was handed has no kind: `year(missing)` passed the checker
            // and DuckDB's binder refused it as it ran, `first(missing)` came
            // back a number in R and text in Python, and the printers could
            // not run most of them. The three conversions that write a hole
            // with its kind stand, and so does `first_present`, where a
            // `missing` sits beside values that give it theirs.
            //
            // **The example is the reader's own call, the hole given the kind
            // its place takes** (round 15). The hole the call answered,
            // `to_number(missing)` for `first(missing)`, was refused again in
            // a `summarize`, which needs the reader's `first` round it. A
            // place that takes any kind is shown all three. `join_rows` takes
            // a column, and says so in its own words below; how far
            // `previous` looks is a written number, and says so too.
            // A place that takes a number written out says so in its own
            // words, below, where a hole is no number written.
            let written_place = |i: usize| {
                matches!(
                    (name.as_str(), i),
                    ("previous" | "following" | "round_to" | "power" | "log" | "first_characters" | "last_characters" | "to_date" | "to_datetime", 1) | ("characters_from", 1 | 2)
                )
            };
            let holes: Vec<usize> = args
                .iter()
                .enumerate()
                .filter(|&(i, a)| matches!(a, Expr::Missing { .. }) && !written_place(i))
                .map(|(i, _)| i)
                .collect();
            if !holes.is_empty() && !matches!(name.as_str(), "to_number" | "to_text" | "to_date" | "to_datetime" | "first_present" | "join_rows") {
                // A pick hands back the kind it is given, and says none.
                let place = |i: usize| hole_place(name, i).and_then(conversion_for);
                let message = match name.as_str() {
                    "between" => {
                        "`between` measures from two ends, and `missing` is a hole with no kind, which is no end. Write both ends as values".to_string()
                    }
                    _ => {
                        let options: &[&str] = if holes.iter().any(|&i| place(i).is_none()) {
                            &["to_number", "to_text", "to_date"]
                        } else {
                            &[""]
                        };
                        let examples: Vec<String> = options
                            .iter()
                            .map(|option| {
                                let typed = args
                                    .iter()
                                    .enumerate()
                                    .map(|(i, a)| {
                                        if holes.contains(&i) {
                                            let conversion = place(i).unwrap_or(option);
                                            Expr::Call { name: conversion.to_string(), args: vec![a.clone()], span: a.span() }
                                        } else {
                                            a.clone()
                                        }
                                    })
                                    .collect();
                                format!("`{}`", written(&Expr::Call { name: name.clone(), args: typed, span: *span }))
                            })
                            .collect();
                        format!(
                            "`{name}` is handed `missing` here, a hole with no kind, so it answers missing on every row. Write the hole with its kind: {}",
                            or_list(&examples)
                        )
                    }
                };
                return Err(Diagnostic::illegal(message, *span));
            }

            // **Arithmetic on a date inside one of its parts goes on the
            // part** (round 15). `year([d] - 1)` was shown the date's parts
            // under `[d]`, and `year(year([d]) - 1)`, put there, was refused
            // as a number with no date to read. No word moves a date by a
            // number, so the reader's sum is asked of the part, under the
            // whole call it replaces.
            if matches!(name.as_str(), "year" | "month" | "day" | "weekday") {
                if let [Expr::Arithmetic { op, left, right, span: inner }] = args.as_slice() {
                    let date = |t: Type| matches!(t, Type::Date | Type::Timestamp);
                    let (l, r) = (check_expr(left, schema)?, check_expr(right, schema)?);
                    let fits = |t: Type| date(t) || t.agrees_with(Type::Number);
                    if (date(l) || date(r)) && fits(l) && fits(r) {
                        let part = |side: &Expr, kind: Type| {
                            if date(kind) {
                                Expr::Call { name: name.clone(), args: vec![side.clone()], span: side.span() }
                            } else {
                                side.clone()
                            }
                        };
                        let moved = Expr::Arithmetic { op: *op, left: Box::new(part(left, l)), right: Box::new(part(right, r)), span: *inner };
                        let (the_date, kind) = if date(l) { (left, l) } else { (right, r) };
                        return Err(Diagnostic::illegal(
                            format!(
                                "`{op}` works on numbers, and `{}` is {}, which holds no number. Its {name} is a number, so the arithmetic goes on that: `{}`",
                                written(the_date),
                                kind.name(),
                                written(&moved)
                            ),
                            *span,
                        ));
                    }
                }
            }

            // An aggregate inside an aggregate asks the same question twice and
            // has no meaning: the inner one has already collapsed the group.
            //
            // **A function of one value around a group's answer is not that**,
            // and answers as arithmetic round one does: `round_below(average(
            // [cost]))` is the average rounded, the way `average([cost]) + 1`
            // is the average and one. It was told `round_below` "is already
            // asking about a whole group", which it never was, and shown
            // `round_below([cost])`, which answers each row's own cost. A
            // window still may not hold one, because its order is walked over
            // rows the group's answer has already collapsed.
            for arg in args {
                if function.kind != vocabulary::Kind::Scalar && arg.aggregates() {
                    // The reader's argument with the inner aggregate taken
                    // away, the size of the caret under it.
                    let said = match first_aggregate(arg) {
                        Some((at, _, Some(first))) => {
                            format!("Ask it of the value the inner one reads: `{}`", written(&replaced(arg, at, &first)))
                        }
                        _ => "Ask it of a column: `[column]`".to_string(),
                    };
                    return Err(Diagnostic::illegal(
                        format!("`{name}` is already asking about a whole group, so it cannot hold another value that does. {said}"),
                        arg.span(),
                    ));
                }
                // **A window inside a function's argument loses the order it
                // walks.** A function renders its arguments without knowing
                // where it stands, so a place worked out along the rows gets no
                // rows to be along — `total(rank([x]))` reached the engine as a
                // window nested in an aggregate, which no engine runs, and a
                // scalar around one dropped the `ORDER BY` and answered in
                // whatever order the rows happened to be. Both are the same
                // refusal: make it a column, then use the column.
                if arg.windows() {
                    let then = reading_with(arg.span(), &made("t")).unwrap_or_else(|| format!("... {name}([t])"));
                    return Err(Diagnostic::illegal(
                        format!("`{}` is computed along the rows, so it has to be a column of its own before `{name}(...)` can use it. Make it a column first: `then add [t] as {} then {then}`", written(arg), written(arg)),
                        arg.span(),
                    ));
                }
            }

            let mut kinds = Vec::new();
            for arg in args {
                kinds.push(check_expr(arg, schema)?);
            }

            match name.as_str() {
                // These reduce whatever they are given to a number, so they need
                // numbers to reduce.
                "total" | "average" | "median" | "percentile" | "standard_deviation" => {
                    if name == "percentile" {
                        percentile_asked(&args[1], &written(&args[0]))?;
                    }
                    if !kinds[0].agrees_with(Type::Number) {
                        // **A column's name in quotes is a piece of text**
                        // (2026-12-22). `pick` and `by` take a name in quotes in
                        // R and Python, so `average("price")` is the next thing
                        // a reader writes, and was told the column is text.
                        if let Expr::Text { value, .. } = &args[0] {
                            if schema.get(value).is_some() {
                                return Err(Diagnostic::illegal(
                                    format!("a name in quotes is a piece of text here, and not the column: `{name}([{}])`", crate::parse::piece(value)),
                                    *span,
                                ));
                            }
                        }
                        // "this column" for a column, which the caret under
                        // the whole call does not say by itself: "this is
                        // text" read as the total being text (round 15).
                        // "this" for a written value, which is no column; and
                        // a date has no conversion to a number, so its parts
                        // are named (round 14).
                        let (this, convert) = if matches!(args[0], Expr::Column(_)) {
                            ("this column", "convert the column first")
                        } else {
                            ("this", "convert it first")
                        };
                        return Err(Diagnostic::illegal(
                            if matches!(kinds[0], Type::Date | Type::Timestamp) {
                                // `percentile` keeps the share it was handed.
                                let share = args.get(1).map_or_else(String::new, |share| format!(", {}", written(share)));
                                format!("`{name}` works on numbers, and {this} is {}, which holds no number. Count the rows instead with `row_count()`, or read a part of it: `{name}(year({}){share})`", kinds[0].name(), written(&args[0]))
                            } else {
                                format!("`{name}` works on numbers, and {this} is {}. Count the rows instead with `row_count()`, or {convert}", kinds[0].name())
                            },
                            *span,
                        ));
                    }
                    Ok(Type::Number)
                }
                // These pick one of the values they were given, so they hand back
                // whatever kind that was.
                "smallest" | "largest" | "first" | "last" => Ok(kinds[0]),
                "row_count" | "unique_count" => Ok(Type::Number),

                // **Every column it looks in has to hold the same kind of
                // thing**, because they are all candidates for one column and a
                // column holds one kind. This is the rule `join`'s keys and
                // `fill_missing`'s filler already follow.
                // Text in, text out. A number has no case, so asking for one is
                // a mistake worth naming rather than silently converting.
                "lower" | "upper" => {
                    if !kinds[0].agrees_with(Type::Text) {
                        return Err(Diagnostic::illegal(
                            // "this", not "this column": `upper(3)` was told
                            // the `3` it wrote was a column (round 13).
                            format!("`{name}` changes the case of text, and this is {}. Only text has a case", kinds[0].name()),
                            args[0].span(),
                        ));
                    }
                    Ok(Type::Text)
                }

                // **A conversion says what it gives, and takes anything that
                // holds one.** The reason to convert is that what you have is
                // not what you want. But a date holds no number and a number
                // no date: DuckDB has no cast for either, and refused one only
                // when a row reached it, so `to_date([revenue])` answered over
                // a table with nothing to convert and was refused over one
                // with something (round 13). Every library a reader would use
                // reads them its own way, as days or as nanoseconds since
                // 1970, so no answer here would mean one thing. The parts of a
                // date are its numbers, and those have words.
                "to_number" => {
                    if matches!(kinds[0], Type::Date | Type::Timestamp) {
                        return Err(Diagnostic::illegal(
                            format!("`to_number` reads the number written in text, or 1 and 0 out of yes and no, and this is {}, which holds no number. {}", kinds[0].name(), date_parts(&args[0])),
                            caret_of(&args[0]),
                        ));
                    }
                    Ok(Type::Number)
                }

                // Both make a whole number out of a number, so both want one.
                // Neither needs a note about which way it goes: the name says
                // it, which is the whole reason they replaced `to_whole`.
                "round_below" | "round_above" => {
                    if !kinds[0].agrees_with(Type::Number) {
                        // `to_number` is the repair only where it answers.
                        let then = if matches!(kinds[0], Type::Date | Type::Timestamp) {
                            format!(", which holds no number. {}", date_parts(&args[0]))
                        } else {
                            ". Convert it first with `to_number`".to_string()
                        };
                        // Under the whole argument, brackets and all, which
                        // is what the example replaces (round 14).
                        return Err(Diagnostic::illegal(
                            format!("`{name}` moves a number to a whole one, and this is {}{then}", kinds[0].name()),
                            caret_of(&args[0]),
                        ));
                    }
                    Ok(Type::Number)
                }
                "to_text" => Ok(Type::Text),
                "to_date" | "to_datetime" => {
                    let (whole, example, made) = if name == "to_date" {
                        ("a date", "2026-01-04", Type::Date)
                    } else {
                        ("a date and a time", "2026-01-04 14:30", Type::Timestamp)
                    };
                    if matches!(kinds[0], Type::Number | Type::Truth) {
                        return Err(Diagnostic::illegal(
                            format!("`{name}` reads {whole} written out in text, as in `\"{example}\"`, and this is {}, which holds no date", kinds[0].name()),
                            caret_of(&args[0]),
                        ));
                    }
                    if let Some(order) = args.get(1) {
                        date_order_asked(name, &args[0], order, *span)?;
                        // What is a date already was written in no order.
                        if matches!(kinds[0], Type::Date | Type::Timestamp) {
                            return Err(Diagnostic::illegal(
                                format!("this is {} already, so there is no text whose order to say: `{name}({})`", kinds[0].name(), written(&args[0])),
                                caret_of(order),
                            ));
                        }
                    }
                    Ok(made)
                }

                // Text in, text out, and the refusal names the conversion,
                // because "this is a number" is only half of what the reader
                // needs.
                "trim" => {
                    if !kinds[0].agrees_with(Type::Text) {
                        return Err(Diagnostic::illegal(
                            format!("`trim` takes the spaces off text, and this is {}. Convert it first: `{}`", kinds[0].name(), converted(&args[0], "to_text")),
                            caret_of(&args[0]),
                        ));
                    }
                    Ok(Type::Text)
                }
                "characters" => {
                    if !kinds[0].agrees_with(Type::Text) {
                        return Err(Diagnostic::illegal(
                            format!("`characters` counts the characters in text, and this is {}. Convert it first: `{}`", kinds[0].name(), converted(&args[0], "to_text")),
                            caret_of(&args[0]),
                        ));
                    }
                    Ok(Type::Number)
                }
                "replace_text" => {
                    // **The text itself is told the conversion, as `trim` is.**
                    // The shape alone sent a reader with a number column to
                    // write it where `[name]` stands, which is this refusal again.
                    for (i, kind) in kinds.iter().enumerate() {
                        if !kind.agrees_with(Type::Text) {
                            let fix = if i == 0 {
                                format!("Convert it first: `{}`", converted(&args[0], "to_text"))
                            } else {
                                format!("It takes the text, what to look for, and what to put there, each of them text: `{}`", converted(&args[i], "to_text"))
                            };
                            return Err(Diagnostic::illegal(
                                format!("`replace_text` works on text, and this is {}. {fix}", kind.name()),
                                caret_of(&args[i]),
                            ));
                        }
                    }
                    Ok(Type::Text)
                }
                // **Every argument is text, and a number is refused rather than
                // converted.** Silently calling `to_text` on a number would be
                // the grammar deciding how it should look: 7 or 7.0, and a date
                // in whose format. The refusal names the word that decides.
                "join_text" => {
                    for (i, kind) in kinds.iter().enumerate() {
                        if !kind.agrees_with(Type::Text) {
                            return Err(Diagnostic::illegal(
                                format!("`join_text` joins text, and this is {}. Convert it first, which is where you say how it should look: `{}`", kind.name(), converted(&args[i], "to_text")),
                                caret_of(&args[i]),
                            ));
                        }
                    }
                    Ok(Type::Text)
                }
                // **The same rule as `join_text`, for the same reason**: a
                // number is refused rather than converted, because how it
                // should look is the writer's decision and `to_text` is where
                // it is made.
                //
                // **The column has to be a column, which is this word alone.**
                // Every other aggregate reduces whatever expression it is
                // handed; pandas reaches a group's answer through one named
                // column, so a computed value here would be a sentence one
                // backend could not write. Refusing it is Law 7's answer —
                // the check belongs to the grammar, not to the binding — and
                // the repair is one step, which is what the message says.
                "join_rows" => {
                    if !matches!(args[0], Expr::Column(_)) {
                        // The reader's separator where it is written out. One
                        // read from a column is refused next, so the example
                        // would be too: it takes `", "` in its place.
                        let separator = match args.get(1) {
                            Some(text @ Expr::Text { .. }) => text.clone(),
                            _ => Expr::Text { value: ", ".into(), span: *span },
                        };
                        let call = Expr::Call { name: name.clone(), args: vec![made("t"), separator.clone()], span: *span };
                        let then = reading_with(*span, &call)
                            .unwrap_or_else(|| format!("summarize [all] as join_rows([t], {})", written(&separator)));
                        // A written `missing` is given its kind in the
                        // column it is made (round 15): `add [t] as missing`
                        // was refused as a lone one.
                        let message = if matches!(args[0], Expr::Missing { .. }) {
                            format!("`join_rows` is handed `missing` here, a hole with no kind, and it runs a column's values together. Make the hole a column first, with its kind: `then add [t] as to_text(missing) then {then}`")
                        } else {
                            format!("`join_rows` runs a column's values together, so it takes the column itself rather than a value computed from one. Make it a column first: `then add [t] as {} then {then}`", written(&args[0]))
                        };
                        return Err(Diagnostic::illegal(message, args[0].span()));
                    }
                    // **The separator is a fixed piece of text, and this is
                    // where it differs from `split_text`.** There, a pattern
                    // per row means something: each row is cut on its own. Here
                    // the rows are being collapsed into one answer, so a
                    // separator that varies by row has no reading — there is no
                    // row left to have taken it from.
                    // The example is the whole call, in the reader's column,
                    // so the caret is under the whole call.
                    if !matches!(args[1], Expr::Text { .. }) {
                        return Err(Diagnostic::illegal(
                            format!(
                                "`join_rows` puts the same text between every pair, so its separator is written out rather than read from a column: `join_rows({}, \", \")`",
                                written(&args[0])
                            ),
                            *span,
                        ));
                    }
                    for (i, kind) in kinds.iter().enumerate() {
                        if !kind.agrees_with(Type::Text) {
                            return Err(Diagnostic::illegal(
                                // `join_rows` takes a column, so the column
                                // it converts is made first, as for any value
                                // worked out from one.
                                match (i, reading_with(args[0].span(), &made("t"))) {
                                    (0, Some(step)) => format!(
                                        "`join_rows` joins text, and this is {}. Convert it first, which is where you say how it should look, as a column of its own: `then add [t] as {} then {step}`",
                                        kind.name(),
                                        converted(&args[0], "to_text")
                                    ),
                                    _ => format!("`join_rows` joins text, and this is {}. Convert it first, which is where you say how it should look: `{}`", kind.name(), converted(&args[i], "to_text")),
                                },
                                caret_of(&args[i]),
                            ));
                        }
                    }
                    Ok(Type::Text)
                }
                "split_text" => {
                    for i in [0usize, 1] {
                        if !kinds[i].agrees_with(Type::Text) {
                            let fix = if i == 0 {
                                format!("Convert it first: `{}`", converted(&args[0], "to_text"))
                            } else {
                                format!("It takes the text, what to cut on, and which piece to keep, the first two text: `{}`", converted(&args[i], "to_text"))
                            };
                            return Err(Diagnostic::illegal(
                                format!("`split_text` cuts text apart, and this is {}. {fix}", kinds[i].name()),
                                caret_of(&args[i]),
                            ));
                        }
                    }
                    if !kinds[2].agrees_with(Type::Number) {
                        return Err(Diagnostic::illegal(
                            if matches!(kinds[2], Type::Date | Type::Timestamp) {
                                format!("the last thing `split_text` takes is which piece to keep, counting from 1, and this is {}, which holds no number. {}", kinds[2].name(), date_parts(&args[2]))
                            } else {
                                format!("the last thing `split_text` takes is which piece to keep, counting from 1, and this is {}", kinds[2].name())
                            },
                            caret_of(&args[2]),
                        ));
                    }
                    Ok(Type::Text)
                }

                // **All three have to hold the same kind of thing**, which is the
                // rule `join`'s keys, `fill_missing`'s filler, `first_present`,
                // `lengthen` and `when` all follow. Asking whether a word is
                // between two numbers is a question with no answer.
                "between" => {
                    let mut settled = kinds[0];
                    for (i, kind) in kinds.iter().enumerate().skip(1) {
                        if !settled.agrees_with(*kind) {
                            return Err(Diagnostic::illegal(
                                format!(
                                    "`between` compares one thing against two ends, so all three have to hold the same kind of thing. This one is {} and an earlier one is {}{}",
                                    kind.name(),
                                    settled.name(),
                                    if date_against_number(*kind, settled) {
                                        format!(". {}", convert_one(*kind, settled))
                                    } else if let Some(made) = Some(settled)
                                        .filter(|k| matches!(k, Type::Date | Type::Timestamp) && *kind == Type::Text)
                                        .and_then(|_| args.iter().zip(&kinds).map(|(a, k)| if *k == Type::Text { text_as_date(a, settled) } else { Some(a.clone()) }).collect::<Option<Vec<Expr>>>())
                                    {
                                        format!(". Make the text a date: `{}`", written(&Expr::Call { name: name.clone(), args: made, span: *span }))
                                    } else {
                                        String::new()
                                    }
                                ),
                                args[i].span(),
                            ));
                        }
                        if settled == Type::Unknown {
                            settled = *kind;
                        }
                    }
                    Ok(Type::Truth)
                }

                // **A calendar part takes a date, and either kind of date has
                // one.** Asking a number for its year is a mistake worth
                // naming, and `to_date(...)` is the answer when the date
                // arrived as text.
                "year" | "month" | "day" | "weekday" => {
                    empty_date(name, &args[0], schema)?;
                    if !kinds[0].agrees_with(Type::Date) {
                        // `to_date` is the repair only for text: of a number
                        // or a truth it is refused, for holding no date.
                        let then = if kinds[0] == Type::Text {
                            format!("Convert it first: `{}`", converted(&args[0], "to_date"))
                        } else {
                            "It holds no date to read".to_string()
                        };
                        return Err(Diagnostic::illegal(
                            format!("`{name}` reads part of a date, and this is {}. {then}", kinds[0].name()),
                            caret_of(&args[0]),
                        ));
                    }
                    Ok(Type::Number)
                }

                // **`hour` reads the clock, and a plain date has no clock.**
                // This is the one place the two date kinds differ, and it is
                // why they are two kinds at all.
                //
                // Answering nought would be handing back a number that quietly
                // assumed midnight, and the engines do not even agree on that
                // much: DuckDB and Spark answer 0 where polars refuses the
                // operation outright. Refusing is the only answer that means
                // one thing everywhere.
                //
                // **Text is told `to_datetime`** (2026-12-22), and so is a
                // `to_date` of text, which had the time and dropped it.
                "hour" => {
                    empty_date(name, &args[0], schema)?;
                    if !matches!(kinds[0], Type::Timestamp | Type::Unknown) {
                        let carries = "`hour` reads the time of day a column carries";
                        let why = match (&args[0], kinds[0]) {
                            // Text a `to_date` dropped the time from still has it.
                            (Expr::Call { name: inner, args: of, .. }, _)
                                if inner == "to_date" && check_expr(&of[0], schema).is_ok_and(|k| k == Type::Text) =>
                            {
                                let order = of.get(1).map(|o| format!(", {}", written(o))).unwrap_or_default();
                                format!("{carries}, and `to_date` drops it. Keep it: `hour(to_datetime({}{order}))`", written(&of[0]))
                            }
                            (_, Type::Text) => format!("{carries}, and this is text. Convert it first: `hour({})`", converted(&args[0], "to_datetime")),
                            (_, kind) if kind.agrees_with(Type::Date) => {
                                format!("{carries}, and a plain date carries none, so this would be nought on every row. Where the date was read from text with a time in it, `to_datetime` in place of `to_date` keeps the time")
                            }
                            (_, kind) => format!("{carries}, and this is {}, which holds none", kind.name()),
                        };
                        return Err(Diagnostic::illegal(why, args[0].span()));
                    }
                    Ok(Type::Number)
                }

                "running_total" => {
                    if !kinds[0].agrees_with(Type::Number) {
                        return Err(Diagnostic::illegal(
                            format!("`running_total` adds values up as it goes, and this is {}. Only numbers add up", kinds[0].name()),
                            args[0].span(),
                        ));
                    }
                    Ok(Type::Number)
                }

                // Both sides divide, so both have to be numbers. Dividing by
                // nought answers missing, as `/` does, so there is nothing
                // here to refuse.
                "remainder" => {
                    for i in [0usize, 1] {
                        if !kinds[i].agrees_with(Type::Number) {
                            return Err(Diagnostic::illegal(
                                // A date holds no number, and its parts
                                // are named (round 15).
                                if matches!(kinds[i], Type::Date | Type::Timestamp) {
                                    format!("`remainder` divides one number by another and hands back what is left over, and this is {}, which holds no number. {}", kinds[i].name(), date_parts(&args[i]))
                                } else {
                                    format!("`remainder` divides one number by another and hands back what is left over, and this is {}", kinds[i].name())
                                },
                                caret_of(&args[i]),
                            ));
                        }
                    }
                    Ok(Type::Number)
                }

                // **The everyday arithmetic shelf** (ruled 2026-11-14). Each
                // works on a number; what each takes after it is written out,
                // because it is how the reader says what they mean, and a
                // column there would ask a different question on every row.
                "round_to" | "absolute" | "square_root" | "power" | "log" => {
                    if !kinds[0].agrees_with(Type::Number) {
                        let then = if matches!(kinds[0], Type::Date | Type::Timestamp) {
                            format!(", which holds no number. {}", date_parts(&args[0]))
                        } else {
                            format!(". Convert it first: `{}`", converted(&args[0], "to_number"))
                        };
                        return Err(Diagnostic::illegal(
                            format!("`{name}` works on numbers, and this is {}{then}", kinds[0].name()),
                            caret_of(&args[0]),
                        ));
                    }
                    match (name.as_str(), args.get(1)) {
                        ("round_to", Some(places)) => match places.written_whole() {
                            Some(p) if (-15..=15).contains(&p) => {}
                            Some(_) => {
                                return Err(Diagnostic::illegal(
                                    "`round_to` keeps at most 15 places either side of the point, which is as far as a number holds digits",
                                    caret_of(places),
                                ));
                            }
                            // **The example is a whole call, so its caret is
                            // the whole call** (round 18): under the places
                            // alone, the example pasted there was refused again
                            // in the same words.
                            None => {
                                return Err(Diagnostic::illegal(
                                    format!("the second thing `round_to` takes is how many places to keep after the point, written as a whole number: `round_to({}, 2)`. A negative one rounds to tens, hundreds and on: `round_to({}, -2)`", written(&args[0]), written(&args[0])),
                                    *span,
                                ));
                            }
                        },
                        ("power", Some(exponent)) if exponent.written_number().is_none() => {
                            return Err(Diagnostic::illegal(
                                format!("the second thing `power` takes is the power, written as a number: `power({}, 2)`, or `power({}, 0.5)`", written(&args[0]), written(&args[0])),
                                *span,
                            ));
                        }
                        ("log", Some(base)) => match base.written_number() {
                            Some(b) if b > 0.0 && b != 1.0 => {}
                            _ => {
                                return Err(Diagnostic::illegal(
                                    format!("the second thing `log` takes is the base, written as a number above 0 other than 1: `log({}, 10)`. Left out, it is the natural logarithm", written(&args[0])),
                                    *span,
                                ));
                            }
                        },
                        _ => {}
                    }
                    Ok(Type::Number)
                }

                // **Whole days, between dates** (ruled 2026-11-14). A date and
                // a time is made a date first, since a count of days between
                // two moments is a count of how much of a day each was.
                "days_between" | "days_after" => {
                    let dates: &[usize] = if name == "days_between" { &[0, 1] } else { &[0] };
                    for &i in dates {
                        if !matches!(kinds[i], Type::Date | Type::Unknown) {
                            let why = match kinds[i] {
                                Type::Timestamp => format!("this is a date and a time. Make it a date first: `{}`", converted(&args[i], "to_date")),
                                Type::Text => format!("this is text. Convert it first: `{}`", converted(&args[i], "to_date")),
                                other => format!("this is {}, which holds no date", other.name()),
                            };
                            return Err(Diagnostic::illegal(
                                format!("`{name}` counts whole days from a date, and {why}"),
                                caret_of(&args[i]),
                            ));
                        }
                    }
                    if name == "days_between" {
                        return Ok(Type::Number);
                    }
                    if !kinds[1].agrees_with(Type::Number) {
                        return Err(Diagnostic::illegal(
                            format!("the second thing `days_after` takes is how many days, a number, and this is {}", kinds[1].name()),
                            caret_of(&args[1]),
                        ));
                    }
                    if let Some(n) = args[1].written_number() {
                        if n.fract() != 0.0 {
                            return Err(Diagnostic::illegal(
                                format!("`days_after` counts whole days, and `{}` is not a whole number", written(&args[1])),
                                caret_of(&args[1]),
                            ));
                        }
                    }
                    Ok(Type::Date)
                }

                // **Parts of text by position** (ruled 2026-11-14). Counted
                // from 1, as `split_text`'s pieces are, and each count written
                // out.
                "first_characters" | "last_characters" | "characters_from" | "digits_of" => {
                    if !kinds[0].agrees_with(Type::Text) {
                        let what = if name == "digits_of" { "reads the number written in text" } else { "takes characters out of text" };
                        let then = if name == "digits_of" && kinds[0] == Type::Number {
                            "It is a number already".to_string()
                        } else {
                            format!("Convert it first: `{}`", converted(&args[0], "to_text"))
                        };
                        return Err(Diagnostic::illegal(
                            format!("`{name}` {what}, and this is {}. {then}", kinds[0].name()),
                            caret_of(&args[0]),
                        ));
                    }
                    let counts: &[(usize, i64, &str)] = match name.as_str() {
                        "first_characters" | "last_characters" => &[(1, 0, "how many characters")],
                        "characters_from" => &[(1, 1, "where to start, counting from 1"), (2, 0, "how many characters")],
                        _ => &[],
                    };
                    for &(i, least, what) in counts {
                        let Some(count) = args.get(i) else { continue };
                        match count.written_whole() {
                            Some(n) if n >= least => {}
                            // **The example is the reader's own call, under a
                            // caret on the whole of it** (round 18). Under the
                            // count alone, pasted there it was refused again.
                            // What the reader wrote rightly is kept, and a start
                            // of 0 is a reader counting from 0, whose first
                            // character is god's 1.
                            _ => {
                                let whole = |j: usize, least: i64| args.get(j).and_then(Expr::written_whole).filter(|n| *n >= least);
                                let example = match name.as_str() {
                                    "characters_from" => {
                                        let start = match (i, args[1].written_whole()) {
                                            (1, Some(0)) => "1".to_string(),
                                            (1, _) => "2".to_string(),
                                            _ => whole(1, 1).map_or("2".to_string(), |n| n.to_string()),
                                        };
                                        let many = if i == 2 { "3".to_string() } else { whole(2, 0).map_or("3".to_string(), |n| n.to_string()) };
                                        match args.len() {
                                            2 if i == 1 => format!("characters_from({}, {start})", written(&args[0])),
                                            _ => format!("characters_from({}, {start}, {many})", written(&args[0])),
                                        }
                                    }
                                    _ => format!("{name}({}, 3)", written(&args[0])),
                                };
                                return Err(Diagnostic::illegal(
                                    format!("`{name}` takes {what}, written as a whole number of at least {least}: `{example}`"),
                                    *span,
                                ));
                            }
                        }
                    }
                    Ok(if name == "digits_of" { Type::Number } else { Type::Text })
                }

                // It hands back a value from this column, so it hands back
                // whatever the column holds. A row with nothing before it and
                // nothing of its own stays missing, which is the one case
                // `fill_missing` covers and this does not.
                "latest" => Ok(kinds[0]),

                // These hand back a value from another row, so they hand back
                // whatever that column holds. A row with nothing before it, or
                // nothing after it, gets `missing`.
                //
                // **How far is optional, and it has to be written out.** A
                // column there would be an offset that changes per row, which is
                // a different operation and one no engine underneath takes in
                // that position. The three refusals are separated because they
                // are three different mistakes: a computed offset, a zero, and a
                // negative each want a different sentence back.
                "previous" | "following" => {
                    if let Some(step) = args.get(1) {
                        // **A negative is written `0 - n` by the time it gets
                        // here**, because the lexer has no negative literal and
                        // a leading `-` is parsed as subtraction from nothing.
                        // It is matched rather than left to fall through, so
                        // that `previous([x], -3)` gets the sentence about the
                        // other word instead of the one about per-row offsets.
                        let negated = matches!(
                            step,
                            Expr::Arithmetic { op: Arith::Subtract, left, right, .. }
                                if matches!(**left, Expr::Whole { value: 0, .. })
                                    && matches!(**right, Expr::Whole { .. })
                        );
                        if negated {
                            let other = if name == "previous" { "following" } else { "previous" };
                            return Err(Diagnostic::illegal(
                                format!("`{name}` already says which way it goes, so how far is counted forwards from 1. To look the other way, use `{other}`"),
                                step.span(),
                            ));
                        }
                        let Expr::Whole { value, .. } = step else {
                            return Err(Diagnostic::illegal(
                                format!("the second thing `{name}` takes is how many rows to look, written as a plain whole number, such as `12`. It cannot be computed per row"),
                                caret_of(step),
                            ));
                        };
                        if *value == 0 {
                            return Err(Diagnostic::illegal(
                                format!("`{name}([column], 0)` is the column itself, so it has no work to do. Use the column"),
                                step.span(),
                            ));
                        }
                    }
                    Ok(kinds[0])
                }

                "first_present" => {
                    let mut settled = kinds[0];
                    for (i, kind) in kinds.iter().enumerate().skip(1) {
                        if !settled.agrees_with(*kind) {
                            return Err(Diagnostic::illegal(
                                format!(
                                    "`first_present` picks one of these to be the answer, so they all have to hold the same kind of thing. This one is {} and an earlier one is {}. {}",
                                    kind.name(),
                                    settled.name(),
                                    convert_one(*kind, settled)
                                ),
                                caret_of(&args[i]),
                            ));
                        }
                        // A known kind beats `Unknown`, so a column the grammar
                        // has no opinion about does not erase one it does.
                        if settled == Type::Unknown {
                            settled = *kind;
                        }
                    }
                    Ok(settled)
                }
                _ => Ok(Type::Unknown),
            }
        }
    }
}
