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
use crate::habits;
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
    habits::begin(&plan.source, input);
    // Only a call of R's or Julia's is asked for, which no sentence that runs has.
    let mut answered = None;
    let mut said_of_it = Vec::new();
    for (place, step) in plan.steps.iter().enumerate() {
        let Step::Keep { condition, span } = step else { continue };
        let mut condition = condition.clone();
        if let Some(said) = habits::with_groups_of_no_values(&mut condition) {
            answered.get_or_insert_with(|| plan.clone()).steps[place] = Step::Keep { condition, span: *span };
            said_of_it.push(said);
        }
    }
    let plan = answered.as_ref().unwrap_or(plan);
    let mut at = 0;
    check_steps(plan, input, others, &mut at).map_err(|refusal| {
        let refusal = remade_first(plan, at, input, others).unwrap_or(refusal);
        let mut refusal = if refusal.tried { refusal } else { followed(refusal, plan, at, input, others) };
        if refusal.message.contains("first_present(") {
            refusal.message.push_str(&said_of_it.concat());
        }
        Diagnostic { tried: true, ..refusal }
    })
}

/// The refusal with what a reader does whose table has no column that says which row came first (2026-12-27).
///
/// The rows of a table that somebody typed stand in an order that no column holds, and a sentence cannot number them: that is a `sort` by
/// nothing. `[when]` stands in the line, so the table is given a `when`, and then the line runs as it is. Only for a table that R, Python
/// or Julia holds: one in a database is given no column from here, and its rows stand in no order.
pub(crate) fn with_a_number_for_each_row(refusal: Diagnostic, table: &str, input: &Schema) -> Diagnostic {
    const NUMBER: &str = "umber the rows before the pipeline";
    let stands_in = ["sort [when]", "`[when]` stands for"].iter().any(|said| refusal.message.contains(said));
    if !stands_in || refusal.message.contains(NUMBER) || input.get("when").is_some() {
        return refusal;
    }
    // The reader has a date in sight, and is told why it is not the one.
    let dates = input.columns.iter().filter(|(name, kind)| matches!(kind, Type::Date | Type::Timestamp) && has_gaps(name));
    let gaps: Vec<String> = dates.map(|(name, _)| format!("`[{}]`", crate::parse::piece(name))).collect();
    let why = match gaps.as_slice() {
        [] => ". Where no column holds it, n".to_string(),
        [one] => format!(". {one} is empty in some rows, so it does not hold the order. N"),
        [rest @ .., last] => format!(". {} and {last} are empty in some rows, so neither holds the order. N", rest.join(", ")),
    };
    let plain = !table.is_empty() && table.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '.')) && !table.starts_with(|c: char| c.is_ascii_digit());
    use crate::spelling::Language;
    let line = match crate::respell::language().filter(|_| plain) {
        Some(Language::R) => format!(": `{table}$when <- seq_len(nrow({table}))`"),
        Some(Language::Python) => format!(": `{table}[\"when\"] = range(len({table}))`"),
        Some(Language::Julia) => format!(": `{table}.when = 1:nrow({table})`"),
        None => String::new(),
    };
    Diagnostic { message: format!("{}{why}{NUMBER}{line}", refusal.message), ..refusal }
}

thread_local! {
    /// The columns of the tables that are empty in some rows, as far as the host says. Set by [`gaps_in`] alone.
    static GAPS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// The ones among them whose questions have no answer in the reader's own library either. Set by [`open_in`] alone.
    static OPEN: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// Whether the table is of a library that passes over a missing value, as polars does. Set by [`passes_over_gaps`] alone.
    static PASSES_OVER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The columns that have no value in some rows, as the host found them: every date (2026-12-27), and every other column where the
/// sentence asks a question of many rows, `any([sky] is "fog")`, whose line depends on it (2026-12-28).
///
/// **Such a column does not hold the order of its rows.** A day that stands on the first of its rows alone was the one to sort by, so
/// `tail(2)` was told `sort(day) |> take_last(2)`: two rows with no day, and not the two at the end. No sentence is read another way.
pub fn gaps_in(columns: Vec<String>) {
    GAPS.with(|held| *held.borrow_mut() = columns);
}

/// The columns with gaps that answer a question with nothing in the reader's library too, as pandas' `Int64` and `boolean` do. Its other
/// columns answer no (2026-12-28).
pub fn open_in(columns: Vec<String>) {
    OPEN.with(|held| *held.borrow_mut() = columns);
}

pub(crate) fn answers_with_nothing(column: &str) -> bool {
    OPEN.with(|held| held.borrow().iter().any(|name| name == column))
}

pub(crate) fn has_gaps(column: &str) -> bool {
    GAPS.with(|held| held.borrow().iter().any(|name| name == column))
}

/// The table is of a library whose `any`, `all` and `sum` pass over a missing value, as polars' do and pandas' do not (2026-12-28).
pub fn passes_over_gaps(yes: bool) {
    PASSES_OVER.with(|held| held.set(yes));
}

pub(crate) fn gaps_are_passed_over() -> bool {
    PASSES_OVER.with(std::cell::Cell::get)
}

/// **A line that would be refused in turn is followed to the steps that run** (2026-12-27).
///
/// `[day] - previous([day])` was told `days_between(previous([day]), [day])`, then that `previous` has to be a column
/// first, and then that nothing has said what order the rows are in. Each of those has a line of its own, so the
/// first refusal is given the last of them. It is left as it is where one of them has none.
fn followed(refusal: Diagnostic, plan: &Plan, at: usize, input: &Schema, others: &Tables) -> Diagnostic {
    let refusal = match plan.steps.get(at) {
        Some(step) => with_its_brackets(refusal, step),
        None => return refusal,
    };
    let Some(line) = line_of(&refusal, &plan.steps[at]) else { return refusal };
    let mut steps = line.steps.clone();
    let mut chosen = String::new();
    // What a value further on says of its line, which goes behind the whole.
    let mut beside: Vec<String> = Vec::new();
    // A `sort` that an example puts in front holds `[when]` where no column says which row came first. **The line is followed as if the
    // table had one** (2026-12-28). It stopped there, so `n()` beside `first(pet[kind == "dog"])` was told of the `n()` alone, and
    // `row_number()` beside it was shown the brackets by the name that the engine has for them.
    let holds_when = |steps: &[Step]| steps.iter().any(|step| said(step).contains("[when]"));
    let stands_in = input.get("when").is_none() && !holds_when(&plan.steps);
    let with_when = Schema { columns: input.columns.iter().cloned().chain([("when".to_string(), Type::Number)]).collect() };
    for _ in 0..6 {
        let whole = Plan { steps: plan.steps[..at].iter().chain(&steps).cloned().collect(), ..plan.clone() };
        let mut reached = 0;
        let table = if stands_in && holds_when(&steps) { &with_when } else { input };
        let Err(next) = check_steps(&whole, table, others, &mut reached) else { break };
        let Some(place) = reached.checked_sub(at).filter(|place| *place < steps.len()) else { return refusal };
        let Some(instead) = line_of(&next, &steps[place]) else { return refusal };
        beside.extend(crate::habits::of_which_row(&next.message).filter(|said| !beside.contains(said) && !refusal.message.contains(said.as_str())));
        // `mutate(x = lag(kg), y = first(pet[kind == "dog"]))` was told a line with a `sort` in it, and no word of why (2026-12-28).
        const NO_ORDER: &str = "othing has said what order the rows are in";
        let unordered = next.message.contains("nothing has said what");
        if unordered && !refusal.message.contains("othing has said what") && !beside.iter().any(|said| said.contains(NO_ORDER)) {
            beside.push(format!(". N{NO_ORDER}, so the line sorts them first"));
        }
        let written: Vec<String> = steps[..place].iter().chain(&instead.steps).chain(&steps[place + 1..]).map(said).collect();
        // No line grows to many times what the reader wrote, whatever its steps say of each other.
        if written.iter().map(String::len).sum::<usize>() > 600 + 6 * said(&plan.steps[at]).len() {
            return refusal;
        }
        let Some(again) = steps_in(&written.join(" then ")) else { return refusal };
        if again.iter().map(said).eq(steps.iter().map(said)) {
            return refusal;
        }
        steps = again;
    }
    if steps.iter().map(said).eq(line.steps.iter().map(said)) {
        return refusal;
    }
    let told = |mark: &str| refusal.message.contains(mark) || beside.iter().any(|said| said.contains(mark));
    if stands_in && holds_when(&steps) && !told("`[when]` stands for") && !told("the column that holds the order") {
        chosen = ", where `[when]` stands for the column that says which row came first".to_string();
    }
    let whole = format!("`then {}`{chosen}", steps.iter().map(said).collect::<Vec<_>>().join(" then "));
    let message = if line.is_a_value {
        format!("{}. The whole of it: {whole}", refusal.message)
    } else {
        refusal.message.replacen(&format!("`{}`", line.text), &whole, 1)
    };
    Diagnostic { message: message + &beside.concat(), ..refusal }
}

/// A refusal of the parser's, which has not seen the table: where its example makes a column called `key` and the table
/// has one, the example calls it something else.
pub fn beside_its_columns(mut refusal: Diagnostic, schema: &Schema) -> Diagnostic {
    if !refusal.message.contains("then add [key") {
        return refusal;
    }
    let theirs: Vec<String> = (1..10).map(|n| if n == 1 { "key".to_string() } else { format!("key_{n}") }).collect();
    let stands = |message: &str, name: &str| [("[", "]"), ("[", ","), (" ", "]")].iter().any(|(a, b)| message.contains(&format!("{a}{name}{b}")));
    let used: Vec<String> = theirs.iter().filter(|name| stands(&refusal.message, name)).cloned().collect();
    for name in used.iter().rev().filter(|name| schema.get(name).is_some()) {
        let free = free_name_beside("key", schema, &used);
        for (a, b) in [("[", "]"), ("[", ","), (" ", "]"), (" ", ", ")] {
            refusal.message = refusal.message.replace(&format!("{a}{name}{b}"), &format!("{a}{free}{b}"));
        }
    }
    refusal
}

/// The line that a refusal gives, and the steps that it makes of the step refused.
pub(crate) struct Line {
    pub(crate) text: String,
    pub(crate) is_a_value: bool,
    pub(crate) steps: Vec<Step>,
}

/// Whether a line is the whole of a value with only the part at `at` written another way, and not that part alone.
///
/// `any(...) and any(...)` in a `keep` is told with both of them in the line (2026-12-27). It was put where the first one stood,
/// and then again for the second, so the line doubled at every step.
fn holds_the_whole(text: &str, whole: &Expr, at: Span) -> bool {
    const PART: &str = "[\u{1}]";
    let mut around = whole.clone();
    let put = whole.span() != at && crate::parse::value_in(PART).is_some_and(|part| replace_in(&mut around, at, &part));
    put && written(&around).split_once(PART).is_some_and(|(before, behind)| text.starts_with(before) && text.ends_with(behind))
}

/// The first example of a message.
fn first_example(message: &str) -> Option<String> {
    let after = |mark: &str| message.find(mark).map(|at| at + mark.len());
    let from = after(": `").or_else(|| after(" is written `"))?;
    Some(message[from..].split('`').next().unwrap_or_default().to_string())
}

/// The first example of a message, or the whole steps where they stand after a part of one.
pub(crate) fn line_of(refusal: &Diagnostic, step: &Step) -> Option<Line> {
    let message = refusal.message.as_str();
    // `year([day])`, `month([day])` or `day([day])`: which of them is the reader's to say.
    if message.contains("Its parts are numbers: ") {
        return None;
    }
    let quoted = |from: usize| message[from..].split('`').next().unwrap_or_default().to_string();
    let mut text = first_example(message)?;
    if let Some(at) = message.find(": `then ").filter(|_| !text.starts_with("then ")) {
        text = quoted(at + 3);
    } else if refusal.for_a_part {
        return None;
    }
    // `contains([code], "...")` stands for what a pattern asks, and as a whole step it ran and found nothing.
    if text.contains("\"...\"") {
        return None;
    }
    if let Some(steps) = steps_in(text.strip_prefix("then ").unwrap_or(&text)) {
        return Some(Line { text, is_a_value: false, steps });
    }
    // A value stands for the part under the caret, and holds the same columns.
    let value = crate::parse::value_in(&text)?;
    let mut step = step.clone();
    let mut held = None;
    let mut around = None;
    values_in(&step).into_iter().for_each(|v| {
        v.walk(&mut |e| {
            // The caret under a bare column takes in its brackets.
            if held.is_none() && (Some(e.span()) == refusal.span || Some(caret_of(e)) == refusal.span) {
                (held, around) = (Some(e.clone()), Some(v.clone()));
            }
        })
    });
    let held = held.filter(|held| columns_read(held).iter().all(|c| columns_read(&value).contains(c)))?;
    let around = around?;
    // The line that keeps a row with no value holds the reader's `not`, so it stands for the `not` and the call in it.
    // `west[~west.shop.isin(["Ulm"])]` was told `~(~is_in(col.shop, "Ulm") | is_missing(col.shop))`, the rows that were to go.
    let mut part = held.span();
    if message.contains("To keep it too: `") {
        around.walk(&mut |e| {
            if matches!(e, Expr::Not { inner, .. } if Some(inner.span()) == refusal.span) {
                part = e.span();
            }
        });
    }
    let at = if holds_the_whole(&text, &around, part) { around.span() } else { part };
    replace_in_step(&mut step, at, &value).then_some(())?;
    let steps = steps_in(&said(&step))?;
    Some(Line { text, is_a_value: true, steps })
}

/// The refusal with brackets around its line, where the place under the caret needs them.
fn with_its_brackets(refusal: Diagnostic, step: &Step) -> Diagnostic {
    let (Some(text), Some(at), false) = (first_example(&refusal.message), refusal.span, refusal.for_a_part) else { return refusal };
    let Some(value) = crate::parse::value_in(&text) else { return refusal };
    // The line that keeps a row with a missing value stands for the `not` around the call as well, and `habits.rs` gave it the
    // brackets that it needs.
    let mut turned = false;
    values_in(step).into_iter().for_each(|whole| whole.walk(&mut |e| turned |= matches!(e, Expr::Not { inner, .. } if inner.span() == at)));
    if turned && refusal.message.contains("To keep it too: `") {
        return refusal;
    }
    let needed = values_in(step).into_iter().any(|whole| {
        let mut holds = false;
        whole.walk(&mut |e| holds |= e.span() == at);
        holds && !holds_the_whole(&text, whole, at) && needs_brackets(whole, at, &value)
    });
    if !needed {
        return refusal;
    }
    let message = refusal.message.replacen(&format!("`{text}`"), &format!("`({text})`"), 1);
    Diagnostic { message, ..refusal }
}

/// Whether a value needs brackets to stand where the part at `at` stands (2026-12-27).
///
/// `[revenue] is in {100} or [revenue] is [cost]`, pasted beside `and [region] is "East"`, takes the `and` into its second half and
/// answers other rows, without a word. Until this day the brackets were put around every `or`, needed or not, and around nothing else.
///
/// `.sub([price], 5) * 2` was told `[price] - 5`. A reader puts that where the call was, and then only the 5 is doubled. **It is
/// asked in the reader's language**, because Python and Julia read `&` before `>`, and R after it.
fn needs_brackets(whole: &Expr, at: Span, value: &Expr) -> bool {
    let spelled = |e: &Expr| match crate::respell::language() {
        Some(language) => crate::spelling::expression(e, language).ok(),
        None => Some(written(e)),
    };
    let put = |with: &Expr| {
        let mut around = whole.clone();
        (whole.span() != at && replace_in(&mut around, at, with)).then(|| spelled(&around)).flatten()
    };
    // The text form writes `not (...)` and `(...) is missing` whatever stands there, and the reader wrote no brackets.
    let mut asked_of = false;
    whole.walk(&mut |e| asked_of |= matches!(e, Expr::Not { inner, .. } | Expr::IsMissing { inner, .. } if inner.span() == at));
    if crate::respell::language().is_none() && asked_of && matches!(value, Expr::Logic { .. }) {
        return true;
    }
    // `x ** 2`, `x ^ 2` and `x % 7` reach the engine as `power(x, 2)` and `remainder(x, 7)`, whose own brackets the reader never wrote.
    let mut as_a_sign = false;
    whole.walk(&mut |e| {
        as_a_sign |= matches!(e, Expr::Call { name, args, .. } if matches!(name.as_str(), "power" | "remainder") && args.iter().any(|arg| arg.span() == at));
    });
    if as_a_sign && crate::respell::language().is_some() {
        return matches!(value, Expr::Arithmetic { .. } | Expr::Compare { .. } | Expr::Logic { .. } | Expr::Not { .. });
    }
    let part = Expr::Column(Name { text: "the_part_that_is_told".to_string(), span: at });
    let (Some(column), Some(alone), Some(around), Some(filled)) = (spelled(&part), spelled(value), put(&part), put(value)) else {
        return false;
    };
    around.split_once(&column).is_some_and(|(before, behind)| filled == format!("{before}({alone}){behind}"))
}

/// Steps read back from their own words, each part of them with a place of its own.
pub(crate) fn steps_in(text: &str) -> Option<Vec<Step>> {
    crate::parse::parse(&format!("t then {text}")).ok().map(|plan| plan.steps).filter(|steps| !steps.is_empty())
}

/// The values that a step works out.
pub(crate) fn values_in(step: &Step) -> Vec<&Expr> {
    match step {
        Step::Keep { condition, .. } => vec![condition],
        Step::Add { values, across, .. } | Step::Summarize { values, across, .. } => {
            values.iter().map(|v| &v.value).chain(across.iter().map(|rule| &rule.value)).collect()
        }
        Step::FillMissing { values, .. } => values.iter().map(|v| &v.value).collect(),
        Step::Widen { value, .. } => vec![value],
        Step::Rename { rule: Some(rule), .. } => vec![&rule.value],
        _ => Vec::new(),
    }
}

/// Several things in a sentence: `a`, `b` and `c`.
pub(crate) fn one_after_another(all: &[String]) -> String {
    match all {
        [rest @ .., last] if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => all.concat(),
    }
}

/// The columns that a value reads, the one that a `rank` goes by among them.
pub(crate) fn columns_read(value: &Expr) -> Vec<String> {
    let mut found = Vec::new();
    value.walk(&mut |e| match e {
        Expr::Column(n) => found.push(n.text.clone()),
        Expr::Window { key: Some(key), .. } => found.push(key.column.text.clone()),
        _ => {}
    });
    found
}

/// The refusal for a step that reads a column which it made anew before, where that is what stops it: the text was
/// made a number in front, and `[price] * [qty]` was told that this is text.
fn remade_first(plan: &Plan, at: usize, input: &Schema, others: &Tables) -> Option<Diagnostic> {
    let before = Plan { steps: plan.steps[..at].to_vec(), ..plan.clone() };
    let schema = check_steps(&before, input, others, &mut 0).ok()?.schema;
    let step = plan.steps.get(at)?;
    let (reads, column, span) = reads_a_remade(step, &schema, true)?;
    let line = split_at(step, &schema)?;
    let steps = steps_in(line.strip_prefix("then ")?)?;
    let whole = Plan { steps: before.steps.into_iter().chain(steps).collect(), ..plan.clone() };
    check_steps(&whole, input, others, &mut 0).ok()?;
    Some(Diagnostic::illegal(
        format!(
            "`[{reads}]` reads `[{column}]` as it was before this `{}`, because every value in one step is computed from the table as it arrives. To read the new one, take two steps: `{line}`",
            step.verb()
        ),
        span,
    ))
}

/// The last step of a plan as several, where a value of it reads a column that the same step makes anew in front of it, and each value
/// is meant to read the ones before: dplyr's `mutate(price = price * 2, z = price + 1)`.
pub(crate) fn one_after_another_step(plan: &Plan, input: &Schema, others: &Tables) -> Option<String> {
    let (step, before) = plan.steps.split_last()?;
    let schema = check_steps(&Plan { steps: before.to_vec(), ..plan.clone() }, input, others, &mut 0).ok()?.schema;
    reads_a_remade(step, &schema, false)?;
    split_at(step, &schema)?.strip_prefix("then ").map(str::to_string)
}

/// One value of a step, or one rule that makes a value of each column it reaches, with the columns that it makes and
/// the ones that it reads.
struct Maker {
    made: Vec<String>,
    read: Vec<String>,
    /// How many of the columns read are the ones that a rule reaches, each of which makes the name of its own place.
    reached: usize,
    value: Option<Named>,
    rule: Option<Across>,
    span: Span,
}

/// What a step makes, in the order it is written. `None` where a rule cannot be read.
fn makers(step: &Step, schema: &Schema) -> Option<Vec<Maker>> {
    let none = Vec::new();
    let (values, rules) = match step {
        Step::Add { values, across, .. } | Step::Summarize { values, across, .. } => (values, across),
        Step::FillMissing { values, .. } => (values, &none),
        _ => return None,
    };
    let mut out = Vec::new();
    for at in 0..=values.len() {
        for rule in rules.iter().filter(|r| r.at == at) {
            let reached = columns_matching(&rule.selector, schema).ok()?;
            out.push(Maker {
                made: reached.iter().map(|c| rule.name.as_ref().map_or_else(|| c.clone(), |t| t.of(c))).collect(),
                reached: reached.len(),
                read: reached.into_iter().chain(columns_read(&rule.value)).collect(),
                value: None,
                rule: Some(rule.clone()),
                span: rule.value.span(),
            });
        }
        if let Some(v) = values.get(at) {
            let read = columns_read(&v.value);
            out.push(Maker { made: vec![v.name.text.clone()], reached: 0, read, value: Some(v.clone()), rule: None, span: v.value.span() });
        }
    }
    Some(out)
}

/// The first value of an `add` or a `fill_missing` that reads a column which the same step makes anew in front of it:
/// the value's name, the column's, and where the value stands.
///
/// Behind the reading, dplyr and pandas read the old column too, so nothing is said of `add [a] as [b], [b] as 0`. Nor of
/// `add [a] as [b], [b] as [a]`, where two columns change places and only the old ones can be meant, unless `change_places` is false.
fn reads_a_remade(step: &Step, schema: &Schema, change_places: bool) -> Option<(String, String, Span)> {
    if matches!(step, Step::Summarize { .. }) {
        return None;
    }
    let takes = |made: &str, from: &str| match step {
        Step::Add { values, .. } => values.iter().any(|v| v.name.text == made && matches!(&v.value, Expr::Column(c) if c.text == from)),
        _ => false,
    };
    let makers = makers(step, schema)?;
    makers.iter().enumerate().find_map(|(i, m)| {
        let remade = |name: &String| {
            schema.get(name).is_some()
                && !m.made.contains(name)
                // `add [price] as [price]` leaves it as it was.
                && !takes(name, name)
                && makers[..i].iter().any(|before| before.made.contains(name))
                && !(change_places && m.made.iter().any(|own| takes(own, name) && takes(name, own)))
        };
        let at = m.read.iter().position(remade)?;
        let own = m.made.get(if at < m.reached { at } else { 0 })?;
        Some((crate::parse::piece(own), crate::parse::piece(&m.read[at]), m.span))
    })
}

fn check_steps(
    plan: &Plan,
    input: &Schema,
    others: &Tables,
    reached: &mut usize,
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
        *reached = at;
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
        // **A `by` written after a `keep` or a `fill_missing` is taken off first**
        // (2026-12-26), so the rest of the step is read as it would be without it,
        // and an example puts the group where it goes.
        let nameless = named_for_the_reader(step, &schema)?;
        if nameless.is_none() {
            if let Some(theirs) = in_the_grammars_words(step, &schema)? {
                let steps = plan.steps[..at].iter().cloned().chain([theirs.step.clone()]).collect();
                let needs = check_tables(&Plan { steps, ..plan.clone() }, input, others).err();
                let refusal = theirs.refusal(needs, |ours| {
                    let steps = plan.steps[..at].iter().chain(ours).cloned().collect();
                    check_tables(&Plan { steps, ..plan.clone() }, input, others).is_ok()
                });
                return Err(with_its_brackets(refusal, step));
            }
        }
        let stray = by_taken_off(step, &schema);
        let reader = step.clone();
        let groups = match &stray {
            Some((by, _)) => by.iter().map(|b| known(b, &schema).map(|_| b.text.clone())).collect::<Result<Vec<_>, _>>()?,
            None => group_columns(&reader),
        };
        let in_order = sorted.as_ref().filter(|_| ordered).map(|(_, sort)| sort.clone());
        let outcome = match reading(step, in_order, groups, |s| check_step(s, &schema, others, &mut assumptions)) {
            Err(d) if d.message.starts_with("there is no column called") => return Err(d),
            _ if nameless.is_some() => return Err(needs_a_name(&with_something_to_make(reader, &schema), &nameless.expect("just seen"))),
            Ok(_) if stray.is_some() => Err(takes_no_by(&reader, &stray.as_ref().expect("just seen").0, stray.as_ref().expect("just seen").1)),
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
            // **The first rows are the first of the order as it runs, so the
            // example's `sort` runs that way** (2026-12-26). It sorted
            // `descending`, and "the first order of each customer", pasted, gave
            // each customer's last: the same rows as the example for `take_last`.
            let either_end = format!("That starts from the earliest, and `sort {when} descending` from the latest");
            if *ties && !ordered {
                return Err(Diagnostic::illegal(
                    format!("`with ties` keeps the rows level with the last one taken, and nothing has said which column decides a tie. Sort before it{by_what}: `then sort {when} then {}`. {either_end}{gone}", said(&reader)),
                    span,
                ));
            }
            // **`take_last` is named as itself** (2026-12-06): grouped, it
            // was told that `take ... by` gives the first rows of each group.
            if !by.is_empty() && !ordered && *last {
                return Err(Diagnostic::illegal(
                    format!("`take_last ... by` gives the last rows of each group, and nothing has said what order the rows are in, so \"last\" has no meaning yet. Sort before it{by_what}: `then sort {when} then {}`{gone}", said(&reader)),
                    span,
                ));
            }
            if !by.is_empty() && !ordered {
                return Err(Diagnostic::illegal(
                    format!("`take ... by` gives the first rows of each group, and nothing has said what order the rows are in, so \"first\" has no meaning yet. Sort before it{by_what}: `then sort {when} then {}`. {either_end}{gone}", said(&reader)),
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
                    format!("`take_last` gives the rows at the far end, and nothing has said which end that is. Sort before it{by_what}: `then sort {when} then {}`. To see any few rows, `take` needs no sort{gone}", said(&reader)),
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
                // A `rolling` of a computed value is refused next, and so is a
                // window inside a function, so the sorted step makes each a
                // column too: followed, the sort alone was refused again.
                let shown = match columns_first(&reader, &group_columns(&reader), &schema) {
                    Some(steps) => steps.iter().map(|s| said(&typed_step(s, &schema))).collect::<Vec<_>>().join(" then "),
                    None => said(&typed_step(&reader, &schema)),
                };
                let (when, by_what) = order_by_inside(&schema, &[order_groups(&reader), filled(std::slice::from_ref(&reader), &schema)].concat());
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
                    format!("{reads}, and a `join` hands its rows back in an order that is not the same on every engine. Sort after the join{by_what}, so the order is one you chose: {instead}"),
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
                    format!("`{word}` {gives}, and nothing has said what order the rows are in, so \"{none}\" has no meaning yet. Sort before it{by_what}: `then {}sort {when} then {}`{gone}", habits::taken_out_first(step), said(&shown)),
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
            if says_nothing(rule) {
                let step = match verb {
                    "add" => Step::Add { values: named, by: by.clone(), across: rules.clone(), span },
                    _ => Step::Summarize { values: named, by: by.clone(), across: rules.clone(), span },
                };
                return Err(says_what_of_each(step, rule.selector.span(), schema));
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

/// Whether a rule names its columns and nothing to make of them, `summarize where kind is "number"`.
fn says_nothing(rule: &Across) -> bool {
    matches!(&rule.value, Expr::Call { name, .. } if name == crate::parse::NOTHING_MADE)
}

/// The refusal for one, with the reader's whole step and a value that suits every column it reaches.
fn says_what_of_each(step: Step, at: Span, schema: &Schema) -> Diagnostic {
    let verb = step.verb();
    let step = with_something_to_make(step, schema);
    Diagnostic::illegal(
        format!("`{verb}` has to say what to make of each column, where `value` is the column in hand: `{}`", said(&step)),
        at,
    )
}

/// The step with a value in each rule that says none, for an example of it.
fn with_something_to_make(mut step: Step, schema: &Schema) -> Step {
    let verb = step.verb();
    if let Step::Add { across, by, .. } | Step::Summarize { across, by, .. } = &mut step {
        for rule in across.iter_mut().filter(|r| says_nothing(r)) {
            let reached = columns_matching(&rule.selector, schema).unwrap_or_default();
            let kinds: Vec<Type> = reached.iter().filter(|c| !by.iter().any(|b| b.text == **c)).filter_map(|c| schema.get(c)).collect();
            let all = |held: &[Type]| kinds.iter().all(|kind| held.contains(kind));
            let example = match verb {
                "add" if all(&[Type::Number]) => "value * 2",
                "add" if all(&[Type::Text]) => "trim(value)",
                "add" if all(&[Type::Truth]) => "not value",
                "add" if all(&[Type::Date, Type::Timestamp]) => "days_after(value, 1)",
                "add" => "to_text(value)",
                _ if all(&[Type::Number]) => "average(value)",
                _ if all(&[Type::Truth]) => "total(when(value, 1, otherwise 0))",
                _ if all(&[Type::Date, Type::Timestamp]) => "largest(value)",
                _ => "unique_count(value)",
            };
            rule.value = crate::parse::value_in(example).expect("an example is a value");
        }
    }
    step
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
            // Another library's `sum(where(...))`, `max` and `mean` have a word that does.
            let asked = Expr::Call { name: agg.clone(), args: vec![Expr::ColumnValue { span: *span }], span: *span };
            let ours = crate::habits::in_words_of_ours(&asked, schema).map(|(ours, _)| ours);
            if let Some(Expr::Call { name: ours, .. }) = ours.filter(|_| !crate::vocabulary::is_function(agg)) {
                if matches!(ours.as_str(), "total" | "average" | "largest" | "smallest") {
                    let put = Expr::AcrossRow { agg: ours.clone(), selector: selector.clone(), value: value.clone(), parts: Vec::new(), span: *span };
                    return Err(Diagnostic::illegal(format!("there is no function called `{agg}`; the grammar's word for it is `{ours}`: `{}`", written(&put)), *span));
                }
            }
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
    if let Expr::Text { value, .. } = order {
        if let Some(told) = habits::another_pattern(word, of, value) {
            return Err(Diagnostic::illegal(told, span));
        }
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
            let each_one = parts.iter().all(|part| matches!(part, Expr::Column(_))) && kinds.iter().all(|kind| *kind == Type::Text);
            let line = if each_one { format!(". Make a number of each: `{agg}(where {} as to_number(value))`", written(selector)) } else { String::new() };
            format!("`{agg}` works on numbers, and none of the columns this reaches holds any: `{part}` is {kind}{line}")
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
        // What the packages hand on for `rename(\(n) tools::toTitleCase(n))`: the word in it is the reader's, and `function` is not.
        Expr::Call { name, args, span } if name == "function" && args.len() == 1 => {
            new_name(&args[0], old)?;
            return Err(Diagnostic::illegal("a rule makes each new name from the old one, `name`, and needs no function of its own", *span));
        }
        Expr::Call { name, args, span } => {
            let wants = match name.as_str() {
                "lower" | "upper" | "trim" => 1..=1,
                "join_text" => 2..=usize::MAX,
                "replace_text" | "split_text" => 3..=3,
                "first_characters" | "last_characters" => 2..=2,
                "characters_from" => 2..=3,
                _ => {
                    // Python's `name.lower()` and dplyr's `toupper(name)` are the grammar's by another name.
                    let theirs = habits::asked_of_a_name(name, args, *span).filter(|message| {
                        words.split(['`', ',', ' ']).any(|word| !word.is_empty() && message.contains(&format!("`{word}(")))
                    });
                    let told = theirs.map(|message| message.replace("the column", "the name").replace("a column has", "a name has")).unwrap_or_else(
                        || format!("a new name is made from the old one, `name`, by the words that work on text: {words}. `{name}` is not one of them"),
                    );
                    return Err(Diagnostic::illegal(told, *span));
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
        // `"x_" + name`, and `"x_" * n` in Julia.
        Expr::Arithmetic { op: op @ (Arith::Add | Arith::Multiply), .. } if rule_put_together(rule, *op).is_some() => {
            let line = rule_put_together(rule, *op).unwrap_or_default();
            return Err(Diagnostic::illegal(format!("names are text, and `join_text` puts text together: `{line}`"), caret_of(rule)));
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

/// `join_text("x_", name)` of `"x_" + name`, where each piece is a text, the name or a word that makes one from it.
fn rule_put_together(rule: &Expr, joining: Arith) -> Option<String> {
    fn pieces(e: &Expr, joining: Arith, out: &mut Vec<String>) -> Option<()> {
        match e {
            Expr::Arithmetic { op, left, right, .. } if *op == joining => {
                pieces(left, joining, out)?;
                pieces(right, joining, out)
            }
            Expr::Text { .. } | Expr::ColumnName { .. } | Expr::Call { .. } => {
                out.push(written(e));
                Some(())
            }
            _ => None,
        }
    }
    let mut out = Vec::new();
    pieces(rule, joining, &mut out)?;
    Some(format!("join_text({})", out.join(", ")))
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
pub(crate) fn quantifier_in_keep(condition: &Expr, schema: &Schema) -> Option<Diagnostic> {
    if let Some(seat) = seat_of(condition, &|e| matches!(e, Expr::Quantified { .. }), false, false) {
        let Expr::Quantified { every, selector, test, span } = seat.asked else {
            unreachable!("a seat is found only at a quantifier")
        };
        let this = quantifier_word(*every);
        let other = quantifier_word(!*every);
        if !seat.beside_or && !seat.under_not {
            // A quantifier turned around is the other quantifier with its
            // test turned, and that is the one direction that helps: no
            // sequence of `keep`s can say a `not`.
            if let Some(not) = seat.not {
                let turned = written(&Expr::Quantified {
                    every: !*every,
                    selector: selector.clone(),
                    test: Box::new(Expr::Not { inner: test.clone(), span: test.span() }),
                    span: *span,
                });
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
                        written(seat.asked),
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
        let fix = match spelled_out(seat.asked, schema) {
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

/// `matching` beside other questions in a `keep`, told to ask them one after the other.
///
/// **The two `keep`s ask what the one did** (2026-12-26). The example dropped the `not`
/// in front of a `matching`, and beside another question that kept the rows the reader
/// wanted out. And beside `or`, two `keep`s asked both questions where the reader asked
/// either, so there the words say how instead.
fn matching_in_keep(condition: &Expr, schema: &Schema) -> Option<Diagnostic> {
    let seat = seat_of(condition, &|e| matches!(e, Expr::Matching { .. }), false, false)?;
    let Expr::Matching { other, .. } = seat.asked else { return None };
    let at = seat.not.unwrap_or_else(|| seat.asked.span());
    if !seat.beside_or && !seat.under_not {
        let rest = without(condition, at)?;
        let this = match seat.not {
            Some(span) => Expr::Not { inner: Box::new(seat.asked.clone()), span },
            None => seat.asked.clone(),
        };
        // **An answer about many rows is about all of them** (2026-12-27), and a `keep` in front of it leaves some out.
        let first = Step::Keep { condition: this.clone(), span: at };
        if let Some((line, sorting)) = ahead_of(first, &rest, schema) {
            return Some(Diagnostic::illegal(
                format!("`matching` has to be alone in its `keep`, and an answer about many rows is made a column before any row is left out{sorting}: `{line}`"),
                at,
            ));
        }
        return Some(Diagnostic::illegal(
            format!("`matching` has to be alone in its `keep`. Ask the two one after the other: `then keep where {} then keep where {}`", written(&this), written(&rest)),
            at,
        ));
    }
    Some(Diagnostic::illegal(
        format!(
            "`matching` has to be alone in its `keep`, and two `keep`s one after the other would ask for both. To ask it together with another question, make its answer a column: give `{}` a column that says yes in every row, `join` it, fill the holes with no, and ask about that column in one `keep`",
            other.text
        ),
        at,
    ))
}

/// The steps that ask `rest`, a question about many rows, with `first` standing after the columns made for it.
fn ahead_of(first: Step, rest: &Expr, schema: &Schema) -> Option<(String, String)> {
    if !rest.aggregates() && !rest.windows() {
        return None;
    }
    let asked = Step::Keep { condition: rest.clone(), span: rest.span() };
    let (line, sorting) = apart(&asked, &read_groups(), schema)?;
    let mut steps = steps_in(line.strip_prefix("then ")?)?;
    let last = steps.pop()?;
    steps.extend([first, last]);
    Some((format!("then {}", steps.iter().map(said).collect::<Vec<_>>().join(" then ")), sorting))
}

/// The word a reader wrote for a value worked out along the rows, as a message names it.
fn word_of(window: &Expr) -> String {
    match window {
        Expr::Window { kind: Window::Rank, .. } => "`rank`".to_string(),
        Expr::Window { .. } => "`row_number`".to_string(),
        Expr::Rolling { .. } => "`rolling`".to_string(),
        Expr::Call { name, .. } => format!("`{name}`"),
        _ => "this".to_string(),
    }
}

/// **The first few places, which `take` says in one step**, for a `keep` that asks a
/// `rank` or a `row_number` to be at most so many and nothing else.
fn taken_instead(condition: &Expr, groups: &[String], schema: &Schema) -> String {
    let Expr::Compare { op, left, right, .. } = condition else { return String::new() };
    let Expr::Window { kind, key, .. } = &**left else { return String::new() };
    // A row with nothing to rank has no place, and a `take` that has room for it takes it (2026-12-28).
    if *kind == Window::Rank && key.as_ref().is_some_and(|k| has_gaps(&k.column.text)) {
        return String::new();
    }
    let count = match (op, right.written_whole()) {
        (Compare::LessOrEqual, Some(n)) => n,
        (Compare::Less, Some(n)) => n - 1,
        (Compare::Is, Some(1)) => 1,
        _ => return String::new(),
    };
    let Ok(count) = u64::try_from(count) else { return String::new() };
    if count == 0 {
        return String::new();
    }
    let take = said(&Step::Take { count, by: names_of(groups), last: false, ties: *kind == Window::Rank, span: Span::new(0, 0) });
    let sort = match key {
        Some(k) => format!("sort [{}]{} then ", crate::parse::piece(&k.column.text), if k.descending { " descending" } else { "" }),
        None if groups.is_empty() || rows_in_order() => String::new(),
        None => format!("sort {} then ", order_by_inside(schema, groups).0),
    };
    format!(". `then {sort}{take}` says the same in one step")
}

/// A `rename` that gives one column two names, told to make the second with `add`.
fn named_twice(values: &[Named], column: &str, at: Span) -> Diagnostic {
    let of = |v: &&Named| matches!(&v.value, Expr::Column(c) if c.text == column);
    let first = values.iter().find(of).map(|v| v.name.text.clone());
    let (more, kept): (Vec<Named>, Vec<Named>) =
        values.iter().cloned().partition(|v| of(&v) && Some(&v.name.text) != first.as_ref());
    let span = Span::new(0, 0);
    let add = Step::Add { values: more, by: Vec::new(), across: Vec::new(), span };
    let rename = Step::Rename { values: kept, rule: None, span };
    Diagnostic::illegal(
        format!(
            "`[{}]` is given two names here, and a column has one. For two columns that hold the same, `add` makes the second: `then {} then {}`",
            crate::parse::piece(column),
            said(&add),
            said(&rename)
        ),
        at,
    )
}

/// Add what is to be said after an example, once.
fn say_once(said: &mut String, note: &str) {
    if !said.contains(note) {
        said.push_str(note);
    }
}

/// What a step holds whose reader named no column for a value.
struct Nameless {
    /// The first of those values.
    at: Span,
    several: bool,
    /// What a word of another library's leaves to say, once it is the grammar's.
    note: String,
    /// Whether dplyr's `across` stood among them.
    across: bool,
}

/// dplyr's `across`, as the `where` it is here. R's binding hands it on with the question that
/// chooses the columns, what is made of each, and what the answers are called.
fn across_as_a_rule(value: &Expr) -> Option<Across> {
    let Expr::Call { name, args, .. } = value else { return None };
    let (selector, made, rest) = match args.as_slice() {
        [selector, made, rest @ ..] if name == "across" => (selector, made, rest),
        _ => return None,
    };
    let called = rest.iter().find_map(|e| match e {
        Expr::Call { args, .. } => match args.as_slice() {
            [Expr::Text { value, span }] => Some(Template { text: value.clone(), span: *span }),
            _ => None,
        },
        _ => None,
    });
    Some(Across { at: 0, selector: selector.clone(), value: made.clone(), name: called })
}

/// A name for each value that has none, `summarize average([price])` or `fill_missing 0`, so
/// that the step is read as it would stand with them. `None` where every value has one.
///
/// **The example is the reader's whole step with a name in front of each value** (2026-12-26).
/// It was `margin = revenue - cost`, an `add` over columns that the table did not have, and in
/// a `summarize` it was refused again.
fn named_for_the_reader(step: &mut Step, schema: &Schema) -> Result<Option<Nameless>, Diagnostic> {
    let fills = matches!(step, Step::FillMissing { .. });
    let mut none = Vec::new();
    let (values, rules) = match step {
        Step::Add { values, across, .. } | Step::Summarize { values, across, .. } => (values, across),
        Step::FillMissing { values, .. } => (values, &mut none),
        _ => return Ok(None),
    };
    let Some(first) = values.iter().find(|v| v.name.text.is_empty()) else { return Ok(None) };
    let several = values.iter().filter(|v| v.name.text.is_empty()).count() > 1;
    let mut nameless = Nameless { at: first.value.span(), several, note: String::new(), across: false };
    if fills {
        if values.len() == 1 {
            nameless.note = filled_everywhere(&values[0].value, schema).unwrap_or_default();
        }
        beside_their_columns(values, schema);
        if values.iter().all(|v| !v.name.text.is_empty() && is_bare(v)) {
            return Ok(None);
        }
    }
    for at in (0..values.len()).rev() {
        let Some(mut rule) = Some(&values[at]).filter(|v| v.name.text.is_empty()).and_then(|v| across_as_a_rule(&v.value)) else {
            continue;
        };
        values.remove(at);
        rule.at = at;
        if let Some((ours, note)) = crate::habits::in_words_of_ours(&rule.value, schema) {
            rule.value = ours;
            say_once(&mut nameless.note, &note);
        }
        for after in rules.iter_mut().filter(|r| r.at > at) {
            after.at -= 1;
        }
        let place = rules.iter().position(|r| r.at >= at).unwrap_or(rules.len());
        rules.insert(place, rule);
        nameless.across = true;
    }
    let mut made: Vec<String> = values.iter().map(|v| v.name.text.clone()).collect();
    let mut theirs = None;
    for (at, v) in values.iter_mut().enumerate().filter(|(_, v)| v.name.text.is_empty()) {
        // `margin is [revenue] - [cost]`, with one word where `as` was meant.
        if let Expr::Compare { op: Compare::Is, left, right, .. } = &v.value {
            if let Expr::Column(column) = &**left {
                if schema.get(&column.text).is_none() {
                    v.name.text = column.text.clone();
                    made.push(column.text.clone());
                    v.value = (**right).clone();
                    continue;
                }
            }
        }
        let mut missing = None;
        v.value.walk(&mut |e| {
            if let (None, Expr::Column(column)) = (&missing, e) {
                missing = read_as_a_value(column, schema).err();
            }
        });
        if let Some(refusal) = missing {
            return Err(refusal);
        }
        let as_written = v.value.clone();
        if let Some((ours, note)) = crate::habits::in_words_of_ours(&v.value, schema) {
            v.value = ours;
            say_once(&mut nameless.note, &note);
        }
        if theirs.is_none() && habits::holds_theirs(&v.value) {
            theirs = Some((at, as_written));
        }
        let name = if fills {
            let kind = type_of(&v.value, schema).unwrap_or(Type::Unknown);
            let fits = |(name, held): &&(String, Type)| held.agrees_with(kind) && !made.contains(name);
            schema.columns.iter().find(fits).map_or_else(|| "column".to_string(), |(name, _)| name.clone())
        } else {
            free_name_beside(&name_for(&v.value), schema, &made)
        };
        made.push(name.clone());
        v.name.text = name;
    }
    // **A name does not mend a call that takes a step of its own**, `price.agg(["min", "max"])`, nor a
    // function that the grammar has no word for, which is refused as one that has a name is.
    if let Some((at, as_written)) = theirs {
        if let Step::Add { values, .. } | Step::Summarize { values, .. } | Step::FillMissing { values, .. } = step {
            values[at].value = as_written.clone();
        }
        if let Expr::Call { name, args, span } = &as_written {
            let steps = reading(&mut step.clone(), None, group_columns(step), |_| habits::told(name, args, *span, schema));
            if let Some(message) = steps {
                return Err(Diagnostic::illegal(message, *span));
            }
        }
        return Ok(None);
    }
    Ok(Some(nameless))
}

/// A step written in another library's words, `summarize [m] as mean([price]), [n] as n()`, as the
/// grammar says it.
struct InTheGrammarsWords {
    step: Step,
    theirs: habits::PutInOurs,
}

impl InTheGrammarsWords {
    /// What the reader is told, with whatever else the step needs in the grammar's own words.
    ///
    /// **A line for a part of the step stands inside it** (2026-12-27). `nchar([id])` over a number is `characters(to_text([id]))`, and was
    /// told `to_text([id])` alone, which the reader put where the whole call was. So the step stands behind such a line, where `runs` says
    /// that nothing else is wrong with it.
    fn refusal(self, needs: Option<Diagnostic>, runs: impl Fn(&[Step]) -> bool) -> Diagnostic {
        let line = needs.as_ref().and_then(|needs| line_of(needs, &self.step));
        let for_a_part = needs.is_some() && line.as_ref().map_or(true, |line| {
            let whole = |value: &Expr| crate::parse::value_in(&line.text).is_some_and(|told| written(&told) == written(value));
            let behind_a_part = || needs.as_ref().and_then(|needs| first_example(&needs.message)).is_some_and(|first| first != line.text);
            if line.is_a_value { !line.steps.iter().flat_map(values_in).any(whole) } else { behind_a_part() }
        });
        let inside = line.filter(|line| for_a_part && line.is_a_value && runs(&line.steps));
        let whole = inside.map(|line| line.steps.iter().map(said).collect::<Vec<_>>().join(" then "));
        let habits::PutInOurs { says, note, at, alone } = self.theirs;
        let refusal = match (needs, alone) {
            (Some(needs), _) if needs.message.starts_with("there is no column called") => return Diagnostic { tried: true, ..needs },
            (Some(needs), _) => {
                let note = if needs.message.contains(&note) { String::new() } else { note };
                let whole = whole.map_or_else(String::new, |step| format!(". The whole of it: `then {step}`"));
                Diagnostic::illegal(format!("{says}. {}{note}{whole}", habits::begun(&needs.message)), at)
            }
            (None, Some(alone)) => Diagnostic::illegal(alone, at),
            (None, None) => Diagnostic::illegal(format!("{says}. The step in the grammar's words: `{}`{note}", said(&self.step)), at),
        };
        // The step in those words has been checked, and a line for a part of it was tried there.
        Diagnostic { tried: true, for_a_part, ..refusal }
    }
}

/// The step with every call of another library's in it put into the grammar's words, or `None` where
/// it holds none, or one that takes more than a word to say.
///
/// **It is read again as it would stand then** (2026-12-26). `[price] > mean([price])` was told the word
/// for `mean`, and `average` was refused the second time, because `keep` asks about one row.
/// Three such words in a `summarize` took three refusals.
fn in_the_grammars_words(step: &Step, schema: &Schema) -> Result<Option<InTheGrammarsWords>, Diagnostic> {
    let mut ours = step.clone();
    let made: Vec<String> = match &ours {
        Step::Add { values, .. } | Step::Summarize { values, .. } => values.iter().map(|v| v.name.text.clone()).collect(),
        _ => Vec::new(),
    };
    let values: Vec<&mut Expr> = match &mut ours {
        // What stands in front of a `by`, where one was written.
        Step::Keep { condition: Expr::Call { name, args, .. }, .. } if name == STRAY_BY && args.len() > 1 => vec![&mut args[0]],
        Step::Keep { condition, .. } => vec![condition],
        Step::FillMissing { values, .. } => values.iter_mut().map(|v| &mut v.value).collect(),
        Step::Add { values, across, .. } | Step::Summarize { values, across, .. } => {
            values.iter_mut().map(|v| &mut v.value).chain(across.iter_mut().map(|rule| &mut rule.value)).collect()
        }
        Step::Widen { value, .. } => vec![value],
        _ => return Ok(None),
    };
    let mut missing = None;
    for value in &values {
        value.walk(&mut |e| {
            if let (None, Expr::Column(column)) = (&missing, e) {
                // R's `Inf`, an end of `cut`, is no column.
                missing = if made.contains(&column.text) || column.text == "Inf" { None } else { read_as_a_value(column, schema).err() };
            }
        });
    }
    let theirs = reading(&mut step.clone(), None, group_columns(step), |_| habits::put_in_ours(values, schema));
    match (theirs, missing) {
        (None, _) => Ok(None),
        (Some(_), Some(refusal)) => Err(refusal),
        (Some(theirs), None) => Ok(Some(InTheGrammarsWords { step: ours, theirs })),
    }
}

/// A line that a message shows in the grammar's words, with what is said after it. The line as it came where a part of it has none.
///
/// **`by = month(came)` was told a line with `mean(price)` still in it** (2026-12-28), and `.sum([price])`, which is in no language that
/// a reader writes.
pub(crate) fn line_in_our_words(line: String, schema: &Schema) -> (String, String) {
    let steps = steps_in(&line).filter(|steps| steps.len() == 1);
    match steps.and_then(|steps| in_the_grammars_words(&steps[0], schema).ok().flatten()) {
        Some(ours) => (said(&ours.step), ours.theirs.note),
        None => (line, String::new()),
    }
}

/// The refusal for a step whose values were given names above.
fn needs_a_name(step: &Step, nameless: &Nameless) -> Diagnostic {
    let columns = if nameless.several { "each column" } else { "the column" };
    let message = match step {
        _ if nameless.across => "`across` is dplyr's word for one answer from each of many columns. The grammar chooses the columns with `where`, and calls each one's value `value`".to_string(),
        Step::FillMissing { .. } => "`fill_missing` takes each column with the value to put in its holes".to_string(),
        _ => format!("`{}` needs a name for {columns} it makes", step.verb()),
    };
    Diagnostic::illegal(format!("{message}: `{}`{}", said(step), nameless.note), nameless.at)
}

/// What an example calls the column that holds a value: `average_price` for `average([price])`.
pub(crate) fn name_for(value: &Expr) -> String {
    let Expr::Call { name, args, .. } = value else { return "result".to_string() };
    let of_a_column = vocabulary::is_aggregate(name) || matches!(name.as_str(), "previous" | "following" | "running_total");
    match args.first() {
        None if name == "row_count" => "rows".to_string(),
        Some(Expr::Column(column)) if of_a_column => {
            let plain: String = column.text.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
            format!("{name}_{plain}")
        }
        _ => "result".to_string(),
    }
}

/// A column of `fill_missing` with nothing said to put in its holes: `[price]` alone.
fn is_bare(v: &Named) -> bool {
    matches!(&v.value, Expr::Column(c) if c.span == v.name.span)
}

/// Something to put in a column's holes, for an example: `0`, `"unknown"`, `no` or a day.
fn a_filler(name: &Name, schema: &Schema) -> Expr {
    let span = Span::new(0, 0);
    match schema.get(&name.text) {
        Some(Type::Text) => Expr::Text { value: "unknown".to_string(), span },
        Some(Type::Truth) => Expr::Truth { value: false, span },
        Some(Type::Date | Type::Timestamp) => Expr::Call {
            name: "to_date".to_string(),
            args: vec![Expr::Text { value: "2026-01-01".to_string(), span }],
            span,
        },
        _ => Expr::Whole { value: 0, span },
    }
}

/// `fill_missing(price, 0)`: a column, and what goes in its holes, one after the other
/// (2026-12-27). The 0 went to another column, beside `price = price`.
///
/// A text that is a column's name is that column, as `fill_missing("price", 0)` writes one.
fn beside_their_columns(values: &mut Vec<Named>, schema: &Schema) {
    let mut at = 0;
    while at < values.len() {
        if let (true, Expr::Text { value, span }) = (values[at].name.text.is_empty(), &values[at].value) {
            if schema.get(value).is_some() {
                let held = Name { text: value.clone(), span: *span };
                values[at] = Named { name: held.clone(), value: Expr::Column(held) };
            }
        }
        if !values[at].name.text.is_empty() && is_bare(&values[at]) {
            let beside = values.get(at + 1).is_some_and(|v| {
                v.name.text.is_empty() && !matches!(&v.value, Expr::Text { value, .. } if schema.get(value).is_some())
            });
            if beside {
                values[at].value = values.remove(at + 1).value;
            } else if values.iter().any(|v| v.name.text.is_empty()) {
                values[at].value = a_filler(&values[at].name, schema);
            }
        }
        at += 1;
    }
}

/// How a `fill_missing` of one value and no column, pandas' `fillna(0)`, fills every column that
/// the value fits. `None` where one column at most is of that kind.
fn filled_everywhere(value: &Expr, schema: &Schema) -> Option<String> {
    let (word, held) = match value {
        Expr::Whole { .. } | Expr::Decimal { .. } => ("number", "numbers"),
        Expr::Text { value, .. } if schema.get(value).is_none() => ("text", "text"),
        Expr::Truth { .. } => ("truth", "yes or no"),
        _ => return None,
    };
    let kind = type_of(value, schema).ok()?;
    let many = schema.columns.iter().filter(|(_, t)| *t == kind).count() > 1;
    many.then(|| format!(". To fill every column that holds {held}: `add where kind is \"{word}\" as first_present(value, {})`", written(value)))
}

/// The refusal for `fill_missing [price]`, which says no value for the holes.
fn nothing_to_fill_with(values: &[Named], schema: &Schema) -> Option<Diagnostic> {
    let at = values.iter().find(|v| is_bare(v))?.name.span;
    let span = Span::new(0, 0);
    let filled = values
        .iter()
        .map(|v| if is_bare(v) { Named { name: v.name.clone(), value: a_filler(&v.name, schema) } } else { v.clone() })
        .collect();
    let example = said(&Step::FillMissing { values: filled, span });
    Some(Diagnostic::illegal(format!("`fill_missing` takes each column with the value to put in its holes: `{example}`"), at))
}

/// The refusal for a `fill_missing` whose value is worked out from more rows than its own.
///
/// **Each way of filling has its own line** (2026-12-26). Every value that reads another row
/// was told to fill down with the column itself, for the whole table: filling up, filling
/// from another column, and filling inside each group, which is how most tables are filled.
fn filled_from_many_rows(values: &[Named], name: &Name, value: &Expr, schema: &Schema) -> Diagnostic {
    let groups = read_groups();
    let same = |e: &Expr| matches!(e, Expr::Column(c) if c.text == name.text);
    let near = |args: &[Expr]| args.first().is_some_and(same) && args.get(1).map_or(true, |n| n.written_whole() == Some(1));
    let span = Span::new(0, 0);
    // **The value before, carried down, is `latest`**: `previous` looks back one row, so a
    // second hole after the first stayed one.
    let down = matches!(value, Expr::Call { name, args, .. } if matches!(name.as_str(), "previous" | "latest") && near(args));
    if down {
        let latest = Expr::Call { name: "latest".to_string(), args: vec![made(&name.text)], span };
        let add = Step::Add { values: vec![Named { name: name.clone(), value: latest }], by: names_of(&groups), across: Vec::new(), span };
        let others: Vec<Named> = values.iter().filter(|v| v.name.text != name.text).cloned().collect();
        let steps = if others.is_empty() { vec![add] } else { vec![Step::FillMissing { values: others, span }, add] };
        let (example, sorting) = after_a_sort(&steps, &groups, schema);
        return Diagnostic::illegal(
            format!("`fill_missing` fills each hole from its own row. To carry the last value down, `latest` does it in `add`{sorting}: `{example}`"),
            value.span(),
        );
    }
    let step = Step::FillMissing { values: values.to_vec(), span };
    let column = crate::parse::piece(&name.text);
    let (example, sorting) = apart(&step, &groups, schema)
        .unwrap_or_else(|| (format!("then add [v] as ... then fill_missing [{column}] as [v]"), String::new()));
    let up = matches!(value, Expr::Call { name, args, .. } if name == "following" && near(args));
    let message = match first_window(value) {
        Some(window) => format!(
            "`fill_missing` fills each hole from its own row, and {} reads other rows. Make it a column first{sorting}, then fill from it: `{example}`{}",
            word_of(&window),
            if up { ". Where holes follow one another, that fills only the last of them. To fill them all, sort the other way and carry the value down with `latest`" } else { "" }
        ),
        None if groups.is_empty() => format!(
            "`fill_missing` fills one row at a time, so it cannot use a value made from many rows. Make that value a column first, with a `by` where each group has its own, then fill from it: `{example}`"
        ),
        None => format!(
            "`fill_missing` fills one row at a time, so it cannot use a value that spans a group. Make the group's answer a column first, then fill from it: `{example}`"
        ),
    };
    Diagnostic::illegal(message, value.span())
}

/// Where the first quantifier or `matching` in a `keep`'s condition sits, reached
/// through `and`, `or` and `not` only.
struct Seat<'a> {
    asked: &'a Expr,
    /// The `not` directly around it, if one is.
    not: Option<Span>,
    beside_or: bool,
    /// Under a `not` of more than it alone.
    under_not: bool,
}

fn seat_of<'a>(e: &'a Expr, wanted: &dyn Fn(&Expr) -> bool, beside_or: bool, under_not: bool) -> Option<Seat<'a>> {
    if wanted(e) {
        return Some(Seat { asked: e, not: None, beside_or, under_not });
    }
    match e {
        Expr::Not { inner, span } if wanted(inner) => Some(Seat { asked: inner, not: Some(*span), beside_or, under_not }),
        Expr::Not { inner, .. } => seat_of(inner, wanted, beside_or, true),
        Expr::Logic { op, left, right, .. } => {
            let or = beside_or || *op == Logic::Or;
            seat_of(left, wanted, or, under_not).or_else(|| seat_of(right, wanted, or, under_not))
        }
        _ => None,
    }
}

/// A condition without the question at `target`, one of those that `and` and `or`
/// join. `None` when the target is the whole of it.
fn without(e: &Expr, target: Span) -> Option<Expr> {
    if e.span() == target {
        return None;
    }
    match e {
        Expr::Logic { op, left, right, span } => {
            match (without(left, target), without(right, target)) {
                (None, rest) | (rest, None) => rest,
                (Some(left), Some(right)) => Some(Expr::Logic {
                    op: *op,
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

pub(crate) fn replace_in(e: &mut Expr, target: Span, with: &Expr) -> bool {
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

/// What the reader's language calls `any` and `every`. Python has both for its own, so the
/// three languages write each with a `where_` in front, and a sentence of text does not.
pub(crate) fn quantifier_word(every: bool) -> &'static str {
    match (every, crate::respell::language().is_some()) {
        (false, false) => "any",
        (true, false) => "every",
        (false, true) => "where_any",
        (true, true) => "where_every",
    }
}

/// The refusal for a quantifier outside a `keep`, where `whole` is the value
/// it stands in.
///
/// **Written over the reader's own columns**, which the engine knows: the
/// example was `[q1] > 3 or [q2] > 3`, and copied it was refused for a `q1`
/// the table never had. And where something stands around the quantifier,
/// the example is the whole value and the caret is under all of it, so the
/// part to replace and the text to replace it with are the same size.
pub(crate) fn quantifier_outside_keep(whole: &Expr, quantifier: &Expr, schema: &Schema) -> Diagnostic {
    let Expr::Quantified { every, span, .. } = quantifier else {
        unreachable!("asked only of a quantifier")
    };
    let (this, joiner) = (quantifier_word(*every), if *every { "and" } else { "or" });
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
pub(crate) const SPELL_OUT_AT_MOST: usize = 4;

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
pub(crate) fn ask_each(every: bool, chosen: Vec<String>, test: &Expr, span: Span) -> Expr {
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
            parts.push(format!("otherwise {}", otherwise.as_deref().map_or("missing".to_string(), written)));
            format!("when({})", parts.join(", "))
        }
        // An argument given by its name to a function that the grammar does not have.
        Expr::Call { name, args, .. } if name.starts_with(crate::habits::GIVEN_BY_NAME) && args.len() == 1 => {
            format!("{} = {}", name.trim_start_matches(crate::habits::GIVEN_BY_NAME), written(&args[0]))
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
        // It stands where the reader's `value` stood, so a line for it has a place to go.
        Expr::ColumnValue { span } => Expr::Column(Name { text: column.text.clone(), span: *span }),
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

/// Whether a value reads each row beside an answer for the whole group, as
/// `[price] > average([price])` does.
fn beside_the_groups(e: &Expr) -> bool {
    e.aggregates() && read_from_one_row(e).is_some()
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

/// A name for a column that an example makes: `stem`, or `stem_2` and on where the
/// table has a column of that name, whatever its capitals (2026-12-26).
///
/// **An example is pasted into the reader's own pipeline**, so a column of its own
/// that the table has too is written over. A count called `n` was shown `then add
/// [n] as largest([n]) then keep where [n] is [n]`, which kept every row, and `n`
/// is what most readers call a count.
pub(crate) fn free_name(stem: &str, schema: &Schema) -> String {
    free_name_beside(stem, schema, &[])
}

/// The same, where the example makes columns called `made` as well.
fn free_name_beside(stem: &str, schema: &Schema, made: &[String]) -> String {
    let taken = |name: &str| {
        let name = name.to_lowercase();
        schema.columns.iter().map(|(held, _)| held).chain(made).any(|held| held.to_lowercase() == name)
    };
    if !taken(stem) {
        return stem.to_string();
    }
    (2..).map(|n| format!("{stem}_{n}")).find(|name| !taken(name)).unwrap_or_else(|| stem.to_string())
}

/// Whether a value is itself worked out along the rows: a place, a value from
/// another row, a total so far.
fn is_window(e: &Expr) -> bool {
    match e {
        Expr::Window { .. } | Expr::Rolling { .. } => true,
        Expr::Call { name, .. } => vocabulary::is_window(name),
        _ => false,
    }
}

/// What an example calls the column it makes of a value that `keep` cannot ask
/// about, so that the question after it reads as one: `[price] > [before]`,
/// `[price] > [average_price]`.
fn stem_of(e: &Expr) -> String {
    let word = match e {
        Expr::Window { .. } => "place",
        Expr::Rolling { .. } => "recent",
        Expr::Call { name, .. } => match name.as_str() {
            "previous" => "before",
            "following" => "after",
            "running_total" => "so_far",
            "latest" => "last_seen",
            _ => return name_for(e),
        },
        _ => return name_for(e),
    };
    word.to_string()
}

/// A value that has to be a column before the step around it can read it.
struct First {
    at: Span,
    value: Expr,
    stem: String,
}

/// The values inside `e` that have to be columns first, the innermost of them where
/// one holds another. `alone` where the step cannot read an answer about many rows at
/// all, as `keep` and `fill_missing` cannot.
fn values_first(e: &Expr, alone: Option<&dyn Fn(&Expr) -> String>, schema: &Schema, out: &mut Vec<First>) {
    let before = out.len();
    for part in e.parts() {
        values_first(part, alone, schema, out);
    }
    if out.len() > before {
        return;
    }
    match e {
        Expr::Rolling { args, .. } => {
            if let Some(first) = args.first().filter(|a| !matches!(a, Expr::Column(_))) {
                out.push(First { at: first.span(), value: typed_holes(first, Some(Type::Number), schema), stem: "v".to_string() });
            }
        }
        Expr::Call { name, args, .. } => {
            out.extend(args.iter().filter(|a| a.windows()).map(|a| First { at: a.span(), value: a.clone(), stem: "t".to_string() }));
            // `average(when([price] > average([price]), [price]))`: each row beside the group's
            // own answer, which has to stand on the rows before another can be asked of them.
            if !vocabulary::lookup(name).is_some_and(|f| f.kind == vocabulary::Kind::Scalar) {
                for held in args.iter().filter(|a| !a.windows() && beside_the_groups(a)) {
                    held.walk(&mut |inner| {
                        if matches!(inner, Expr::Call { name, .. } if vocabulary::is_aggregate(name)) {
                            out.push(First { at: inner.span(), value: inner.clone(), stem: name_for(inner) });
                        }
                    });
                }
            }
        }
        _ => {}
    }
    let many = is_window(e) || matches!(e, Expr::Call { name, .. } if vocabulary::is_aggregate(name));
    if let Some(stem) = alone.filter(|_| many && out.len() == before) {
        out.push(First { at: e.span(), value: e.clone(), stem: stem(e) });
    }
}

/// **The steps that say what one step says, where it holds a value that has to be a
/// column first** (2026-12-26): each such value made one by an `add` in front, and the
/// step reading the column. `None` where it holds none.
///
/// **The line a refusal gives is pasted, so it has to answer what was asked.** Each of
/// these examples lost something on the way. The `add` had no `by` where the step had
/// one, so the change since a customer's last order was held to another customer's. It
/// had `by [g]`, a column no table has. It named its column `n`, `v`, `t` or `place`,
/// which wrote over the reader's own. And it was refused in turn where a value held
/// two of them, or where nothing was sorted.
///
/// `groups` are what the step answers by, and each `add` that asks about other rows
/// asks about the same ones.
fn columns_first(step: &Step, groups: &[String], schema: &Schema) -> Option<Vec<Step>> {
    let alone: Option<&dyn Fn(&Expr) -> String> = match step {
        Step::Keep { .. } | Step::FillMissing { .. } => Some(&stem_of),
        _ => None,
    };
    let mut step = step.clone();
    let mut schema = schema.clone();
    let mut steps = Vec::new();
    loop {
        let mut found = Vec::new();
        match &step {
            Step::Keep { condition, .. } => values_first(condition, alone, &schema, &mut found),
            Step::Add { values, .. } | Step::Summarize { values, .. } | Step::FillMissing { values, .. } => {
                values.iter().for_each(|v| values_first(&v.value, alone, &schema, &mut found));
            }
            Step::Widen { value, .. } => values_first(value, alone, &schema, &mut found),
            _ => {}
        }
        if found.is_empty() {
            break;
        }
        // One column for each value as it is written, and a number after its name
        // where several would have the same one.
        let mut columns: Vec<(String, String, Expr)> = Vec::new();
        for part in &found {
            let text = written(&part.value);
            if !columns.iter().any(|(held, ..)| *held == text) {
                columns.push((text, part.stem.clone(), part.value.clone()));
            }
        }
        let names: Vec<String> = columns
            .iter()
            .enumerate()
            .map(|(i, (_, stem, _))| {
                let alike = |(_, other, _): &&(String, String, Expr)| other == stem;
                match columns.iter().filter(alike).count() {
                    1 => free_name(stem, &schema),
                    _ => free_name(&format!("{stem}{}", columns[..=i].iter().filter(alike).count()), &schema),
                }
            })
            .collect();
        for part in &found {
            let text = written(&part.value);
            let name = columns.iter().zip(&names).find(|((held, ..), _)| *held == text).map(|(_, name)| name)?;
            if !replace_in_step(&mut step, part.at, &made(name)) {
                return None;
            }
        }
        // A value read from one row alone needs no group.
        let (grouped, plain): (Vec<_>, Vec<_>) = columns.into_iter().zip(names).partition(|((_, _, value), _)| value.windows() || value.aggregates());
        for (made_here, by) in [(plain, &[][..]), (grouped, groups)] {
            if made_here.is_empty() {
                continue;
            }
            let values = made_here
                .into_iter()
                .map(|((_, _, value), name)| {
                    schema.set(&name, Type::Unknown);
                    Named { name: Name { text: name, span: Span::new(0, 0) }, value }
                })
                .collect();
            steps.push(Step::Add { values, by: names_of(by), across: Vec::new(), span: step.span() });
        }
    }
    if steps.is_empty() {
        return None;
    }
    // An `add` left with nothing to ask of a group needs no `by`.
    if let Step::Add { values, by, .. } = &mut step {
        if !values.iter().any(|v| v.value.windows() || v.value.aggregates()) {
            by.clear();
        }
    }
    steps.push(step);
    Some(steps)
}

/// What stands around a `by` written after a step that takes none, `keep where [price] >
/// average([price]) by [customer]`: the parser puts the question and the columns in
/// a call of this name, which no reader can write, and [`by_taken_off`] takes it apart.
pub(crate) const STRAY_BY: &str = " by";

/// The `by` of a step that takes none, taken off the step, with where it was written.
///
/// **Every reader writes one sooner or later** (2026-12-26): `fill_missing [price] as
/// average([price]) by [customer]` is how filling with each customer's average reads.
/// R, Python and Julia hand it on as one more column to fill, `[by] as [customer]`, and
/// it was told that the table has no column called `by`, under a line that kept it.
fn by_taken_off(step: &mut Step, schema: &Schema) -> Option<(Vec<Name>, Span)> {
    let columns = |value: &Expr| -> Option<Vec<Name>> {
        let one = |e: &Expr| match e {
            Expr::Column(c) => Some(c.clone()),
            Expr::Text { value, span } if schema.get(value).is_some() => Some(Name { text: value.clone(), span: *span }),
            _ => None,
        };
        match value {
            Expr::Call { name, args, .. } if name == "c" || name == STRAY_BY => args.iter().map(one).collect(),
            other => one(other).map(|c| vec![c]),
        }
    };
    match step {
        Step::Keep { condition, .. } => {
            let Expr::Call { name, args, span } = condition else { return None };
            if name != STRAY_BY || args.len() < 2 {
                return None;
            }
            let by = args[1..].iter().filter_map(|a| if let Expr::Column(c) = a { Some(c.clone()) } else { None }).collect();
            let (asked, span) = (args.remove(0), *span);
            *condition = asked;
            Some((by, span))
        }
        Step::FillMissing { values, .. } if values.len() > 1 => {
            let at = values.iter().position(|v| {
                let named = v.name.text.trim_start_matches('.').to_lowercase();
                let theirs = matches!(&v.value, Expr::Call { name, .. } if name == STRAY_BY);
                theirs || (named == "by" && schema.get(&v.name.text).is_none() && columns(&v.value).is_some())
            })?;
            let by = values.remove(at);
            Some((columns(&by.value)?, by.name.span.to(by.value.span())))
        }
        _ => None,
    }
}

/// The refusal for a `by` that a step takes none of and has no use for.
fn takes_no_by(step: &Step, by: &[Name], span: Span) -> Diagnostic {
    let example = said(step);
    Diagnostic::illegal(
        match step {
            // The key of a `matching` goes inside it, where the table it reads is named.
            Step::Keep { condition, .. } if filtering_join(&mut condition.clone()).is_some() => {
                let mut condition = condition.clone();
                if let Some(Expr::Matching { by: keys, .. }) = filtering_join(&mut condition) {
                    if keys.is_empty() {
                        *keys = by.iter().map(|b| JoinKey { this: b.clone(), other: b.clone() }).collect();
                    }
                }
                format!("`keep` takes no `by`, and `matching` takes one, inside its own parentheses: `keep where {}`", written(&condition))
            }
            Step::Keep { .. } => format!("`keep` looks at one row at a time, so it takes no `by`: `{example}`"),
            _ => format!("`fill_missing` fills each hole from its own row, so it takes no `by`: `{example}`"),
        },
        span,
    )
}

/// A `widen` that says no `by`, with the columns it leaves over written in.
///
/// An example that makes a column first has to name them. The column it makes would be
/// one more of them, and so would one that only the old value read.
fn with_the_rest_named(step: &Step, schema: &Schema) -> Step {
    let mut step = step.clone();
    if let Step::Widen { name, value, by, .. } = &mut step {
        if by.is_empty() {
            let mut used: Vec<String> = name.parts.iter().filter_map(|p| if let PatternPart::Named(c) = p { Some(c.clone()) } else { None }).collect();
            value.walk(&mut |e| {
                if let Expr::Column(n) = e {
                    used.push(n.text.clone());
                }
            });
            *by = names_of(&schema.names().into_iter().filter(|n| !used.contains(n)).collect::<Vec<_>>());
        }
    }
    step
}

/// Names an example writes, which stand nowhere in the sentence.
pub(crate) fn names_of(columns: &[String]) -> Vec<Name> {
    columns.iter().map(|text| Name { text: text.clone(), span: Span::new(0, 0) }).collect()
}

/// [`columns_first`], written as the example that takes the step's place, and what to
/// say in front of it about the `sort` it starts with.
///
/// **A value that reads another row needs the rows in an order**, and an example that
/// left the `sort` out was refused for it when it was pasted. So it is there, unless
/// one stands before the step already.
pub(crate) fn apart(step: &Step, groups: &[String], schema: &Schema) -> Option<(String, String)> {
    let steps = columns_first(step, groups, schema)?;
    Some(after_a_sort(&steps, groups, schema))
}

/// Steps written as an example, with a `sort` in front where one of them reads the rows
/// in their order and nothing has set it, and what to say about that `sort`.
pub(crate) fn after_a_sort(steps: &[Step], groups: &[String], schema: &Schema) -> (String, String) {
    let steps_written = steps.iter().map(said).collect::<Vec<_>>().join(" then ");
    if rows_in_order() || !steps.iter().any(|s| window_needing_order(s).is_some()) {
        return (format!("then {steps_written}"), String::new());
    }
    let (when, by_what) = order_by_inside(schema, &[groups.to_vec(), filled(steps, schema)].concat());
    (format!("then sort {when} then {steps_written}"), format!(", after a `sort`{}", by_what.trim_start_matches(',')))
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

/// The first value worked out along the rows inside `e`, outermost first.
fn first_window(e: &Expr) -> Option<Expr> {
    let mut found = None;
    e.walk(&mut |inner| {
        if found.is_none() && is_window(inner) {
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
    /// The `sort` that the rows of that step are still in the order of, so that an
    /// example says `sort` only where none stands before it, and turns the reader's own
    /// round where it needs the other end. Set by [`reading`] alone.
    static IN_ORDER: RefCell<Option<Step>> = const { RefCell::new(None) };
    /// The columns that step answers by, so that an `add` an example puts in front of
    /// it asks about the same rows. Set by [`reading`] alone.
    static GROUPS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// `check` run with `step` as the one [`reading_with`] writes back.
fn reading<T>(step: &mut Step, order: Option<Step>, groups: Vec<String>, check: impl FnOnce(&mut Step) -> T) -> T {
    // A line is read while another step is, so what was held comes back after it.
    let before = (READING.replace(Some(step.clone())), IN_ORDER.replace(order), GROUPS.replace(groups));
    let out = check(step);
    READING.set(before.0);
    IN_ORDER.set(before.1);
    GROUPS.set(before.2);
    out
}

/// `act` with no step being read, so that nothing in it writes one back.
///
/// **What a line holds beside the reader's call is put into words on its own** (2026-12-27). It was told as if it were the call
/// being refused, so it asked for the step once more, and that one for the first: `summarize(n = sum(duplicated(id)), again =
/// any(duplicated(id)))` went round until the stack was full, and an engine that is called as a library takes R down with it.
pub(crate) fn with_no_step<T>(act: impl FnOnce() -> T) -> T {
    let held = READING.with(|reading| reading.borrow_mut().take());
    let out = act();
    READING.with(|reading| *reading.borrow_mut() = held);
    out
}

/// The columns the step being checked answers by.
pub(crate) fn read_groups() -> Vec<String> {
    GROUPS.with(|held| held.borrow().clone())
}

/// Whether a `sort` before the step being checked still sets its rows' order.
pub(crate) fn rows_in_order() -> bool {
    IN_ORDER.with(|held| held.borrow().is_some())
}

/// The column that says which of a group's rows came first, and whether the largest is the first one: the only one that the reader's `sort`
/// goes by inside a group, or the one that [`order_by`] names.
pub(crate) fn ordered_by(groups: &[String], schema: &Schema) -> Option<(String, bool)> {
    let own = IN_ORDER.with(|held| held.borrow().clone());
    let Some(Step::Sort { keys, missing_first: false, all_but: false, .. }) = own else {
        let inside = Schema { columns: schema.columns.iter().filter(|(n, _)| !groups.contains(n)).cloned().collect() };
        return order_column(&inside).filter(|_| !rows_in_order()).map(|column| (column, false));
    };
    let mut inside = keys.into_iter().filter(|k| !groups.contains(&k.column.text));
    let first = inside.next().filter(|k| !has_gaps(&k.column.text))?;
    inside.next().is_none().then_some((first.column.text, first.descending))
}

/// The `sort` that an example needs before a step which reads its rows in order, one way or
/// the other: the reader's own where they have one, and one by the column that holds the
/// order where they have not. With what to say of the column, which is none of `gaps`, the ones that are filled.
pub(crate) fn a_sort(turned: bool, gaps: &[String], schema: &Schema) -> (String, &'static str) {
    if let Some(Step::Sort { keys, missing_first, all_but, span }) = IN_ORDER.with(|held| held.borrow().clone()) {
        let keys = keys.into_iter().map(|k| SortKey { descending: k.descending != turned, ..k }).collect();
        return (said(&Step::Sort { keys, missing_first, all_but, span }), "");
    }
    let (when, by_what) = order_by_inside(schema, &[read_groups(), gaps.to_vec()].concat());
    (format!("sort {when}{}", if turned { " descending" } else { "" }), by_what)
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
pub(crate) fn read_step() -> Option<Step> {
    READING.with(|reading| reading.borrow().clone())
}

pub(crate) fn replace_in_step(step: &mut Step, at: Span, with: &Expr) -> bool {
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
        Step::Rename { rule: Some(rule), .. } => replace_in(&mut rule.value, at, with),
        _ => false,
    }
}

/// A step written back the way a reader writes one, bracketed only where the
/// grammar needs it.
pub(crate) fn said(step: &Step) -> String {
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
        // A number in quotes needs only its quotes taken off.
        Expr::Text { value, .. } if how == "to_number" && matches!(crate::parse::value_in(value), Some(Expr::Whole { .. } | Expr::Decimal { .. })) => value.clone(),
        // **The largest of a text is by its letters**, "9" before "10" (2026-12-27), so the column is converted and not what was found in it.
        Expr::Call { name, args, .. } if how != "to_text" && matches!(name.as_str(), "largest" | "smallest") && args.len() == 1 => {
            format!("{name}({})", converted(&args[0], how))
        }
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

/// A text that reads as a number, as that number: `"10"`.
fn text_as_number(e: &Expr) -> Option<Expr> {
    let Expr::Text { value, span } = e else { return None };
    let number = crate::parse::value_in(value.trim()).filter(|n| n.written_number().is_some())?;
    Some(match number {
        Expr::Whole { value, .. } => Expr::Whole { value, span: *span },
        other => other,
    })
}

/// A `when` of which some answers are text, with each of them a text: `when([price] > 5, [price], otherwise "none")`.
fn answers_as_text(arms: &[(Expr, Expr)], otherwise: Option<&Expr>, span: Span, schema: &Schema) -> Option<Expr> {
    let values: Vec<Expr> = arms.iter().map(|(_, value)| value).chain(otherwise).cloned().collect();
    let kinds: Vec<Type> = values.iter().map(|value| check_expr(value, schema).unwrap_or(Type::Unknown)).collect();
    let mut made = all_as_text(&values, &kinds)?.into_iter();
    let arms = arms.iter().map(|(asked, _)| Some((asked.clone(), made.next()?))).collect::<Option<Vec<_>>>()?;
    Some(Expr::When { arms, otherwise: made.next().map(Box::new), span })
}

/// Values of which some are text, each as a text: `[price], "none"` as `to_text([price]), "none"`.
fn all_as_text(args: &[Expr], kinds: &[Type]) -> Option<Vec<Expr>> {
    let one = |(e, kind): (&Expr, &Type)| match kind {
        Type::Text | Type::Unknown => e.clone(),
        _ => number_as_text(e).unwrap_or_else(|| Expr::Call { name: "to_text".to_string(), args: vec![e.clone()], span: e.span() }),
    };
    kinds.contains(&Type::Text).then(|| args.iter().zip(kinds).map(one).collect())
}

/// A number written in the sentence, as a text: `10` as `"10"`.
fn number_as_text(e: &Expr) -> Option<Expr> {
    e.written_number().map(|_| Expr::Text { value: written(e), span: e.span() })
}

/// The two sides of a comparison made one kind, and what is said of it (2026-12-27): `[price] is "10"` is `[price] is 10`,
/// `[price] is [code]` is `to_text([price]) is [code]`, and `[paid] is 1` is `[paid] is yes`.
///
/// Each was told to convert one of them first, and which one and how is what the reader asked.
fn made_one_kind(left: &Expr, l: Type, op: Compare, right: &Expr, r: Type) -> Option<(&'static str, Expr)> {
    let call = |word: &str, e: &Expr| Expr::Call { name: word.to_string(), args: vec![e.clone()], span: e.span() };
    let equal = matches!(op, Compare::Is | Compare::IsNot);
    // The number or the question is `one`, and each stays on its own side.
    let turned = matches!((l, r), (Type::Text, Type::Number | Type::Truth) | (Type::Number, Type::Truth));
    let (one, other, kinds) = if turned { (right, left, (r, l)) } else { (left, right, (l, r)) };
    let put = |one: Expr, other: Expr| {
        let (left, right) = if turned { (other, one) } else { (one, other) };
        let span = left.span().to(right.span());
        Expr::Compare { op, left: Box::new(left), right: Box::new(right), span }
    };
    let answer = |value: bool| put(one.clone(), Expr::Truth { value, span: other.span() });
    Some(match kinds {
        (Type::Number, Type::Text) => {
            if let Some(number) = text_as_number(other) {
                ("Take the quotes off the number", put(one.clone(), number))
            } else if let Some(text) = number_as_text(one).filter(|_| equal) {
                ("The other side is text, so the number goes in quotes", put(text, other.clone()))
            } else if matches!(other, Expr::Text { .. }) {
                return None;
            } else if equal {
                ("Make the number a text", put(call("to_text", one), other.clone()))
            } else {
                ("Make the text a number", put(one.clone(), call("to_number", other)))
            }
        }
        (Type::Truth, Type::Number) => match other.written_whole() {
            Some(n @ 0..=1) if equal => ("One side is yes or no", answer(n == 1)),
            _ => ("A yes is 1 as a number, and a no is 0", put(call("to_number", one), other.clone())),
        },
        (Type::Truth, Type::Text) => match other {
            Expr::Text { value, .. } if equal => match value.to_lowercase().as_str() {
                "yes" | "true" | "t" | "y" => ("One side is yes or no", answer(true)),
                "no" | "false" | "f" | "n" => ("One side is yes or no", answer(false)),
                _ => return None,
            },
            _ => return None,
        },
        _ => return None,
    })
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
            format!(". The `sort` before it ordered the rows by `[{key}]`, and the `add_combinations` after it adds rows that the `sort` did not put in order: sort after the `add_combinations`")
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
    // **A table with two dates has two orders** (2026-12-26), `born` and `joined`,
    // and the example names the first of them. So the words say what the column
    // is for, as they do where the table shows none.
    let dates = schema.columns.iter().filter(|(name, kind)| matches!(kind, Type::Date | Type::Timestamp) && !has_gaps(name)).count();
    let choose = ", by the column that holds the order";
    match order_column(schema) {
        Some(name) => (format!("[{}]", crate::parse::piece(&name)), if dates > 1 { choose } else { "" }),
        None => ("[when]".to_string(), choose),
    }
}

/// The columns that these steps fill from the row above. Each has the gaps, so it cannot hold the order (2026-12-27).
///
/// `add [date] as latest([date])` was told to sort by `[date]`, the only date of its table. That puts the rows with no date last, and
/// `latest` gave each of them the last date there is.
fn filled(steps: &[Step], schema: &Schema) -> Vec<String> {
    let reads = |value: &Expr| {
        let mut found = Vec::new();
        value.walk(&mut |e| match e {
            Expr::Call { name, args, .. } if name == "latest" => found.extend(args.iter().flat_map(columns_read)),
            _ => {}
        });
        found
    };
    let of_a_rule = |rule: &Across| {
        let mut carries = false;
        rule.value.walk(&mut |e| carries |= matches!(e, Expr::Call { name, .. } if name == "latest"));
        if carries { columns_matching(&rule.selector, schema).unwrap_or_default() } else { Vec::new() }
    };
    steps
        .iter()
        .flat_map(|step| match step {
            Step::Add { values, across, .. } => values.iter().flat_map(|v| reads(&v.value)).chain(across.iter().flat_map(of_a_rule)).collect(),
            _ => Vec::new(),
        })
        .collect()
}

/// [`order_by`] among the columns that differ inside a step's groups: a sort
/// by a group's own column says nothing about the order inside one, so an
/// example that offered it was refused again when it was followed.
fn order_by_inside(schema: &Schema, groups: &[String]) -> (String, &'static str) {
    order_by(&Schema { columns: schema.columns.iter().filter(|(n, _)| !groups.contains(n)).cloned().collect() })
}

/// **`drop_duplicates [customer]`, told the steps that do it.** dplyr's `.keep_all = TRUE`
/// and pandas' `subset=` keep one whole row of each, and `distinct(customer)` the values
/// alone, so the message says both, the first being what the reader's arguments ask for.
fn whole_rows_of_each(of: &[Name], kept: Kept, schema: &Schema, span: Span) -> Diagnostic {
    let all = schema.names();
    let listed = |names: &[String]| names.iter().map(|n| crate::parse::piece(n)).collect::<Vec<_>>().join(", ");
    if kept == Kept::Neither {
        // A row that stands alone is the only one of its group. Whole rows are the same where
        // every column is, so the `by` has them all: with fewer, the line answers another question.
        let by = if of.is_empty() { listed(&all) } else { listed(&of.iter().map(|n| n.text.clone()).collect::<Vec<_>>()) };
        let n = crate::parse::piece(&free_name("rows", schema));
        return Diagnostic::illegal(
            format!("`drop_duplicates` keeps one row of each, and here none of the repeated ones are wanted. Count the rows of each, and keep the ones that stand alone: `then add [{n}] as row_count() by [{by}] then keep where [{n}] is 1`"),
            span,
        );
    }
    let groups: Vec<String> = of.iter().map(|n| n.text.clone()).collect();
    let by = listed(&groups);
    let which = if kept == Kept::Last { "last" } else { "first" };
    let (steps, by_what) = one_row_of_each(&groups, kept == Kept::Last, schema);
    let each = if of.len() == 1 { format!("each `[{by}]`") } else { "each set of those".to_string() };
    Diagnostic::illegal(
        format!("`drop_duplicates` compares whole rows, so it takes no columns. To keep the {which} whole row for {each}{by_what}: `then {steps}`. For those values alone, once each: `then pick [{by}] then drop_duplicates`"),
        span,
    )
}

/// The steps that keep one whole row of each, `sort [day] then take 1 by [customer]`, and what to
/// say of the column they sort by.
pub(crate) fn one_row_of_each(groups: &[String], last: bool, schema: &Schema) -> (String, &'static str) {
    let (sort, by_what) = sorted_inside(groups, schema);
    let sort = if sort.is_empty() { sort } else { format!("{sort} then ") };
    let by = groups.iter().map(|n| crate::parse::piece(n)).collect::<Vec<_>>().join(", ");
    (format!("{sort}{} 1 by [{by}]", if last { "take_last" } else { "take" }), by_what)
}

/// The `sort` that a step by these groups needs in front, or nothing where the rows are in an order already, and what to say of
/// the column that it goes by.
pub(crate) fn sorted_inside(groups: &[String], schema: &Schema) -> (String, &'static str) {
    if rows_in_order() {
        return (String::new(), "");
    }
    let (when, by_what) = order_by_inside(schema, groups);
    (format!("sort {when}"), by_what)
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
    // A `month` of `"Jan"` and `"Feb"` is in the order of its letters, and a running total by it was wrong without a word (2026-12-27).
    schema
        .columns
        .iter()
        .find(|(name, kind)| matches!(kind, Type::Date | Type::Timestamp) && !has_gaps(name))
        .or_else(|| schema.columns.iter().find(|(name, kind)| timed(name) && !matches!(kind, Type::Text | Type::Truth) && !has_gaps(name)))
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

/// **`+` between pieces of text puts them together in pandas and polars**
/// (2026-12-22), and the message named a conversion and a comparison, neither
/// of them the wish. The whole chain is one `join_text`, its pieces in the
/// reader's order, with a number among them written as text first. `None`
/// where fewer than two pieces are text: `[price] + 1` with the price held as
/// text is a reader who wants a number, and is told to convert it. One piece is
/// enough where it is words in quotes, `"no " + [id]`, which hold no number.
fn text_chain(expr: &Expr, joining: Arith, schema: &Schema) -> Option<String> {
    fn pieces<'a>(e: &'a Expr, joining: Arith, out: &mut Vec<&'a Expr>) {
        match e {
            Expr::Arithmetic { op, left, right, .. } if *op == joining => {
                pieces(left, joining, out);
                pieces(right, joining, out);
            }
            other => out.push(other),
        }
    }
    let mut all = Vec::new();
    pieces(expr, joining, &mut all);
    let mut text = 0;
    let mut said = Vec::new();
    let words = all.iter().any(|piece| matches!(piece, Expr::Text { value, .. } if value.trim().parse::<f64>().is_err()));
    for piece in all {
        match type_of(piece, schema).ok()? {
            Type::Text => {
                text += 1;
                said.push(written(piece));
            }
            _ => said.push(format!("to_text({})", written(piece))),
        }
    }
    (text >= 2 || words).then(|| format!("join_text({})", said.join(", ")))
}

/// The other thing that `[shop] + [id]` can mean, a text and a number: the two put together. The kinds do not say which.
fn or_joined(expr: &Expr, schema: &Schema) -> String {
    let Expr::Arithmetic { op: Arith::Add, left, right, .. } = expr else { return String::new() };
    let column = |e: &Expr| matches!(e, Expr::Column(_)).then(|| type_of(e, schema).ok()).flatten();
    let put = |e: &Expr, kind: Type| if kind == Type::Text { written(e) } else { converted(e, "to_text") };
    match (column(left), column(right)) {
        (Some(l), Some(r)) => format!(". To put text together: `join_text({}, {})`", put(left, l), put(right, r)),
        _ => String::new(),
    }
}

/// `first(col.code, 3)`, which in Julia is the first letters of a text and in data.table the first
/// rows: the grammar has a word for the one and a step for the other.
fn a_count_of_them(name: &str, args: &[Expr], schema: &Schema) -> Option<String> {
    let (characters, step) = match name {
        "first" => ("first_characters", "take"),
        "last" => ("last_characters", "take_last"),
        _ => return None,
    };
    let [of, count] = args else { return None };
    let count = count.written_whole().filter(|count| *count >= 1)?;
    Some(if type_of(of, schema).ok()? == Type::Text {
        format!(". For the {name} {count} characters of each text: `{characters}({}, {count})`", written(of))
    } else {
        format!(". For the {name} {count} rows, a step of its own: `then {step} {count}`")
    })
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
        (format!("to_date({})", written(at)), "this is a date and a time, not a number")
    } else {
        (written(at), "this is a date, not a number")
    };
    let way = if steps.iter().all(|(op, _)| *op == Arith::Subtract) { "before" } else { "on" };
    let (dropped, seconds) = on_a_time(kind);
    Some(format!("{what}. The date so many days {way}{dropped}: `days_after({date}, {counts})`{seconds}"))
}

/// **How long it is from one date to another, held to a length of time or to a number** (2026-12-27): `[end] - [at] > days(5)`,
/// `[due] - [day] > 5`, and pandas' `(end - start) / pd.Timedelta(days=1)`.
///
/// The subtraction alone was told `days_between`, and the length beside it, once that was pasted, was told `days_after`.
///
/// Python's `(due - day) // pd.Timedelta(weeks=1)` arrives as a division with `round_below` around it, and both are in its line.
fn a_stretch_measured(whole: &Expr, schema: &Schema) -> Option<String> {
    let divided = match whole {
        Expr::Call { name, args, .. } if name == "round_below" => args.first()?,
        _ => whole,
    };
    let (Expr::Compare { left, right, .. } | Expr::Arithmetic { op: Arith::Divide, left, right, .. }) = divided else { return None };
    let kind = |e: &Expr| type_of(e, schema).ok();
    let stretch = |e: &Expr| matches!(e, Expr::Arithmetic { .. }).then(|| habits::stretch(e, &kind)).flatten();
    let (days, between, other) = match (stretch(left), stretch(right)) {
        (Some(days), None) => (days, left, right),
        (None, Some(days)) if matches!(divided, Expr::Compare { .. }) => (days, right, left),
        _ => return None,
    };
    let timed = matches!(between.as_ref(), Expr::Arithmetic { left, right, .. } if [left, right].iter().any(|e| kind(e) == Some(Type::Timestamp)));
    let (which, dropped) = if timed { ("calendar days", ", with the time of day dropped") } else { ("days", "") };
    let said = match habits::length_of_days(other) {
        Some(false) if habits::finer_stretch(whole, between, other, &kind).is_some() => {
            let said = habits::finer_stretch(whole, between, other, &kind)?;
            return Some(format!("`-` works on numbers, and these are two dates, not numbers{said}"));
        }
        // Hours and months between two dates have no word.
        Some(false) => format!("these are two dates, not numbers. The grammar counts the time between them in whole days: `{}`", written(&days)),
        None if kind(other) != Some(Type::Number) => return None,
        _ => {
            let (ours, _) = habits::in_words_of_ours(whole, schema)?;
            // The days are whole already where nothing divides them.
            let ours = match &ours {
                Expr::Call { name, args, .. } if name == "round_below" && matches!(args.as_slice(), [Expr::Call { .. }]) => &args[0],
                _ => &ours,
            };
            format!("these are two dates, not numbers. For the {which} between them{dropped}: `{}`", written(ours))
        }
    };
    Some(format!("`-` works on numbers, and {said}{}", and_a_column_first(&said, whole.span(), schema)))
}

/// What else a step needs once the example in `days` stands at `at`: its answer about many rows
/// made a column first, or nothing.
///
/// **The last three days of a table are `keep where [day] > largest([day]) - 3`** (2026-12-26), as
/// everybody writes it, and it took two refusals: one for the subtraction, and then `keep`'s.
fn and_a_column_first(days: &str, at: Span, schema: &Schema) -> String {
    let steps = || {
        let mut step = read_step()?;
        let example = crate::parse::value_in(days.split_once(": `")?.1.split('`').next()?)?;
        replace_in_step(&mut step, at, &example).then_some(())?;
        let one_row = matches!(step, Step::Keep { .. } | Step::FillMissing { .. });
        Some((step.verb(), apart(&step, &read_groups(), schema).filter(|_| one_row)?.0))
    };
    steps().map_or(String::new(), |(verb, steps)| {
        format!(". `{verb}` reads one row at a time, so an answer about many rows is a column first: `{steps}`")
    })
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

/// The reader's value made a question of its own kind, for `and`, `or` and
/// `not` to join or turn around: a number against a number, text against
/// text, and anything else asked whether it is missing.
///
/// **The reader's value, not `[column]`**: `[revenue] and [cost] > 1` was told
/// `[column] is "value"`, a text question for a number column the refusal had
/// just named, under a caret inside the brackets.
///
/// **What it is held to is left open** (2026-12-26), since only the reader knows it.
/// The example said `> 10` and `is "value"`, and pasted as it stood it ran.
fn made_a_question(side: &Expr, kind: Type) -> String {
    let theirs = written(side);
    match side {
        Expr::Text { .. } => format!("[column] is {theirs}"),
        Expr::Whole { .. } | Expr::Decimal { .. } => format!("[column] > {theirs}"),
        _ if kind.agrees_with(Type::Number) => format!("{theirs} > ..."),
        _ if kind.agrees_with(Type::Text) => format!("{theirs} is \"...\""),
        _ => format!("{theirs} is missing"),
    }
}

/// The parts that one `or` after another joins, or one `and` after another.
fn run_of(e: &Expr, joined: Logic) -> Vec<&Expr> {
    match e {
        Expr::Logic { op, left, right, .. } if *op == joined => {
            let mut parts = run_of(left, joined);
            parts.extend(run_of(right, joined));
            parts
        }
        other => vec![other],
    }
}

/// Every question in a condition that `and` and `or` join, in the order written, each
/// with what it asks about.
fn questions(e: &Expr) -> Vec<(&Expr, &Expr)> {
    match e {
        Expr::Logic { left, right, .. } => {
            let mut all = questions(left);
            all.extend(questions(right));
            all
        }
        // `"Ana" is [customer]` asks about the customer.
        Expr::Compare { left, right, .. } if is_literal(left) => vec![(e, right)],
        Expr::Compare { left, .. } | Expr::In { left, .. } | Expr::TextTest { left, .. } => vec![(e, left)],
        Expr::IsMissing { inner, .. } => vec![(e, inner)],
        _ => Vec::new(),
    }
}

/// A value written out: a text or a number.
fn is_literal(e: &Expr) -> bool {
    matches!(e, Expr::Text { .. } | Expr::Whole { .. } | Expr::Decimal { .. })
}

/// The written values a question holds its column to, and whether it asks for none of
/// them: `is "Ana"`, `is not "Ana"` and `is in {"Ana", "Ben"}`.
fn held_to(question: &Expr) -> Option<(Vec<Expr>, bool)> {
    match question {
        Expr::Compare { op: op @ (Compare::Is | Compare::IsNot), left, right, .. } => {
            let value = [right, left].into_iter().find(|side| is_literal(side))?;
            Some((vec![value.as_ref().clone()], *op == Compare::IsNot))
        }
        Expr::In { set, negated, .. } => Some((set.clone(), *negated)),
        _ => None,
    }
}

/// **Half a question beside `or` or `and`, told the whole one it was meant to be**
/// (2026-12-26). `[customer] is "Ana" or "Ben"` is how a person says it, and it was told
/// to ask `"Ben" is "value"`, which ran and kept Ana's rows alone. So is `[q1] or [q2] > 4`.
///
/// The other half is the nearest question's: the one before a value, and the one after a
/// column. Several values of one column are one question, `is in`.
fn half_a_question(whole: &Expr, word: &str, schema: &Schema) -> Option<Diagnostic> {
    let Expr::Logic { op: joined, span, .. } = whole else { return None };
    let kind = |e: &Expr| check_expr(e, schema).ok();
    let parts = run_of(whole, *joined);
    // `missing` is a value here too: `[customer] is "Ana" or missing`.
    let hole = |e: &Expr| matches!(e, Expr::Missing { .. });
    let halves: Vec<usize> = (0..parts.len())
        .filter(|i| is_literal(parts[*i]) || hole(parts[*i]) || kind(parts[*i]).is_some_and(|k| !k.agrees_with(Type::Truth)))
        .collect();
    // No value is both above 1 and missing, so what `and missing` meant is not for an
    // example to say.
    if *joined == Logic::And && halves.iter().any(|at| hole(parts[*at])) {
        return None;
    }
    let first = parts[*halves.first()?];
    let nearest = |at: usize| {
        let half = parts[at];
        let fits = |(_, about): &(&Expr, &Expr)| {
            kind(about).is_some_and(|k| hole(half) || kind(half).is_some_and(|theirs| theirs.agrees_with(k)))
        };
        let before = || parts[..at].iter().rev().flat_map(|p| questions(p).into_iter().rev()).find(fits);
        let after = || parts[at + 1..].iter().flat_map(|p| questions(p)).find(fits);
        if is_literal(half) || hole(half) { before().or_else(after) } else { after().or_else(before) }
    };
    let said = |to: &str, example: &Expr| {
        Diagnostic::illegal(
            format!("`{word}` joins two questions, and `{}` by itself is not one. {to}: `{}`", written(first), written(example)),
            *span,
        )
    };

    let (question, about) = nearest(halves[0])?;
    let theirs = held_to(question).filter(|_| is_literal(first));
    if let Some((_, negated)) = theirs {
        // The values of that column, in the order they were written, become one set, and
        // every other part they stood in goes.
        let (mut set, mut gone) = (Vec::new(), Vec::new());
        for part in &parts {
            if is_literal(part) && kind(part) == kind(first) {
                set.push((*part).clone());
                gone.push(part.span());
                continue;
            }
            for (asked, of) in questions(part) {
                let Some((values, not)) = held_to(asked) else { continue };
                let here = asked.span() == question.span();
                if here || (asked.span() == part.span() && not == negated && written(of) == written(about)) {
                    set.extend(values);
                    if !here {
                        gone.push(part.span());
                    }
                }
            }
        }
        let none = Span::new(0, 0);
        let set = Expr::In { left: Box::new(about.clone()), set, negated: false, span: none };
        let set = if negated { Expr::Not { inner: Box::new(set), span: none } } else { set };
        let mut example = gone.iter().try_fold(replaced(whole, question.span(), &set), |rest, at| without(&rest, *at))?;
        for at in halves.iter().filter(|at| hole(parts[**at])) {
            let asked = Expr::IsMissing { inner: Box::new(about.clone()), negated: false, span: none };
            example = replaced(&example, parts[*at].span(), &asked);
        }
        let to = if negated { "To leave out several values of a column" } else { "To ask for any of several values" };
        return Some(said(to, &example));
    }

    let mut example = whole.clone();
    for at in &halves {
        let half = parts[*at];
        let Some((question, about)) = nearest(*at) else { continue };
        // A value takes the place of the value it was meant to follow, and a column that
        // of the column.
        let (again, none) = (Box::new(about.clone()), Span::new(0, 0));
        let completed = match question {
            _ if hole(half) => Expr::IsMissing { inner: again, negated: false, span: none },
            _ if !is_literal(half) => replaced(question, about.span(), half),
            Expr::Compare { left, right, .. } => {
                let value = if about.span() == left.span() { right } else { left };
                replaced(question, value.span(), half)
            }
            Expr::TextTest { value, .. } => replaced(question, value.span(), half),
            _ => Expr::Compare { op: Compare::Is, left: again, right: Box::new(half.clone()), span: none },
        };
        example = replaced(&example, half.span(), &completed);
    }
    let to = if is_literal(first) || hole(first) { "Write the whole question again" } else { "Write the question for each of them" };
    Some(said(to, &example))
}

/// Where a caret goes under a value an example replaces. A bare column's takes
/// in its brackets: under the name alone, `12` put in its place read `[12]`.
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
pub(crate) fn holds_for(condition: &Expr, name: &str, kind: Type) -> Result<bool, Diagnostic> {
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
        // it means, as it is in a `keep`, and so is Python's `name.startswith("q")`.
        Expr::Call { name, args, span } if habits::asked_of_a_name(name, args, *span).is_some() => {
            Err(Diagnostic::illegal(habits::asked_of_a_name(name, args, *span).unwrap_or_default(), *span))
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
/// both are the same on every engine. **A `join` breaks that**: over a table in
/// a database it hands its rows back in the order the engine matched them, which
/// differs between engines. `take 3` after a join gave three different rows on
/// two of them, and `first` and `last` by a group traded values, from one
/// sentence over one table. A table on the reader's computer keeps its order
/// through a join, and one sentence is refused or answered in both places.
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
pub(crate) fn bracketed<'a>(names: impl Iterator<Item = &'a Name>) -> String {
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

/// The table after a step, with a refusal inside a `where` in the reader's own word for the column in hand.
///
/// **`where(is_in(name, "price", "qty"), average(value))` over two columns of text was told `average(to_number([price]))`**
/// (2026-12-27), because each column is checked as if it were written by hand. In its place that ran, and gave the average of the price
/// under both names.
fn check_step(
    step: &mut Step,
    schema: &Schema,
    others: &Tables,
    assumptions: &mut Vec<Diagnostic>,
) -> Result<Schema, Diagnostic> {
    let rules = made_of_many(step, schema);
    check_one_step(step, schema, others, assumptions).map_err(|refusal| with_its_value(refusal, &rules))
}

/// What a step makes or asks of each column that a `where` chooses, with those columns.
fn made_of_many(step: &Step, schema: &Schema) -> Vec<(Expr, Vec<String>)> {
    let mut found = Vec::new();
    let mut put = |selector: &Expr, value: &Expr| {
        if let Ok(chosen) = columns_matching(selector, schema) {
            found.push((value.clone(), chosen));
        }
    };
    if let Step::Add { across, .. } | Step::Summarize { across, .. } = step {
        across.iter().for_each(|rule| put(&rule.selector, &rule.value));
    }
    for value in values_in(step) {
        value.walk(&mut |e| match e {
            Expr::Quantified { selector, test, .. } => put(selector, test),
            Expr::AcrossRow { selector, value: Some(value), .. } => put(selector, value),
            _ => {}
        });
    }
    found
}

fn with_its_value(refusal: Diagnostic, rules: &[(Expr, Vec<String>)]) -> Diagnostic {
    let Some(at) = refusal.span else { return refusal };
    let holds = |of: Span| of.start <= at.start && at.start + at.len <= of.start + of.len;
    let Some((rule, chosen)) = rules.iter().find(|(rule, _)| holds(rule.span())) else { return refusal };
    let own = columns_read(rule);
    let mut message = refusal.message.clone();
    for column in chosen.iter().filter(|column| !own.contains(column)) {
        let bracketed = format!("[{}]", crate::parse::piece(column));
        let parts: Vec<String> = message
            .split('`')
            .enumerate()
            .map(|(at, part)| {
                // The column on its own is named, and a whole step has the columns that it has.
                let a_value = at % 2 == 1 && part != bracketed && steps_in(part.strip_prefix("then ").unwrap_or(part)).is_none();
                if a_value { part.replace(&bracketed, "value") } else { part.to_string() }
            })
            .collect();
        let with_it = parts.join("`");
        if with_it != message {
            // Which of them it is stood in the line, and stands in the words now.
            message = with_it.replacen("this column is", &format!("`{bracketed}` is"), 1);
        }
    }
    Diagnostic { message, ..refusal }
}

/// The question that chooses the columns a rule can be asked of, for a rule that came with none.
///
/// **`keep(is_missing(value))` was told `where_any(kind == "number", ...)`** (2026-12-27), which passed over the row with no shop. A
/// question that suits every column is asked of every column, and `value == "Ulm"` of the ones that hold text.
pub(crate) fn columns_it_suits(rule: &Expr, schema: &Schema) -> &'static str {
    let kinds = [(Type::Number, "kind is \"number\""), (Type::Text, "kind is \"text\""), (Type::Date, "kind is \"date\""), (Type::Truth, "kind is \"truth\"")];
    let one_of = |kind: Type| schema.columns.iter().find(|(_, held)| *held == kind).map(|(name, _)| name.clone());
    let there: Vec<_> = kinds.iter().filter_map(|(kind, asked)| Some((one_of(*kind)?, *asked))).collect();
    let suits = |name: &str| {
        let put = substitute_value(rule, &Name { text: name.to_string(), span: rule.span() });
        type_of(&put, schema).is_ok()
    };
    let fits: Vec<&str> = there.iter().filter(|(name, _)| suits(name)).map(|(_, asked)| *asked).collect();
    if there.len() > 1 && fits.len() == there.len() {
        return "name is not \"\"";
    }
    fits.first().copied().unwrap_or("kind is \"number\"")
}

fn check_one_step(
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
        Step::Keep { condition, span } => {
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
            if let Some(refusal) = matching_in_keep(condition, schema) {
                return Err(refusal);
            }
            let kind = check_value(condition, schema)?;
            // **A hole is never yes**, so `keep where missing` kept no row,
            // and printed as polars' `.filter(None)` and Spark's `WHERE NULL`
            // it would not run at all. What a reader writing it wants is the
            // question about holes, which is asked of a column.
            if kindless_missing(condition).is_some() {
                return Err(Diagnostic::illegal(
                    "a missing value is never yes, so this would keep no row. To ask whether a value is missing: `[column] is missing`",
                    condition.span(),
                ));
            }

            // Filtering on an aggregate is the one shape people reach for that
            // the grammar answers with a different sentence rather than a
            // different verb. Saying so is the whole job of the message.
            //
            // **A window is worked out over the rows that survive**, so it
            // cannot be what decides which rows survive.
            //
            // Each answer about many rows is made a column on every row, and the
            // reader's question asked of the columns, so every row stays to be
            // asked. They are named from the question as it was expanded, where a
            // `where_any` asks an average of each column it reaches.
            if condition.aggregates() || condition.windows() {
                let asked = Step::Keep { condition: condition.clone(), span: *span };
                let groups = read_groups();
                let (example, sorting) = apart(&asked, &groups, schema)
                    .unwrap_or_else(|| ("then add [n] as ... then keep where [n] > 5".to_string(), String::new()));
                let refusal = match first_window(condition) {
                    Some(window) if !condition.aggregates() => format!(
                        "{} is worked out after the rows are chosen, so it cannot choose them. Make it a column first{sorting}: `{example}`{}",
                        word_of(&window),
                        taken_instead(condition, &groups, schema)
                    ),
                    _ if groups.is_empty() => format!(
                        "`keep` decides one row at a time, so it cannot ask about many rows at once. Make that answer a column first{sorting}, with a `by` where each group has its own, then keep: `{example}`"
                    ),
                    _ => format!(
                        "`keep` decides one row at a time, so it cannot ask about a whole group. Make the group's answer a column first{sorting}, then keep: `{example}`"
                    ),
                };
                return Err(Diagnostic::illegal(refusal, condition.span()));
            }
            if !kind.agrees_with(Type::Truth) {
                return Err(Diagnostic::illegal(
                    format!(
                        "`keep` needs a question that is either yes or no, and this is {}. Compare it to something: `is`, `>`, `<`, or `is in {{...}}`",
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

        Step::Add { values, by, span, .. } => {
            for name in by.iter() {
                known(name, schema)?;
            }
            made_here_is_not_visible(values, schema, "add")?;
            assumptions.extend(remade_and_read(schema));
            if let Some((says, at)) = groups_by_another_word(values, by, *span, false, schema) {
                assumptions.push(Diagnostic::assumption(says, at));
            }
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

        Step::Summarize { values, by, span, .. } => {
            for name in by.iter() {
                known(name, schema)?;
            }
            duplicate_names(values)?;
            made_here_is_not_visible(values, schema, "summarize")?;
            if let Some((says, at)) = groups_by_another_word(values, by, *span, true, schema) {
                return Err(Diagnostic::illegal(says, at));
            }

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
                            "{} gives one value for each row, and `summarize` keeps one row for each group, so it does not fit in `[{}]`. Add it before the summarize, or ask for the value you want here: `largest({column})`, `smallest({column})`, `row_count()`",
                            first_window(value).as_ref().map(word_of).unwrap_or_default(),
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
            for (at, key) in keys.iter().enumerate() {
                let way = |told| if *all_but { told } else { way_as_a_column(at, keys, *missing_first, *span, schema).unwrap_or(told) };
                known(&key.column, schema).map_err(way)?;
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
                                Type::Truth => "when(no, yes, otherwise missing)",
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

        Step::DropDuplicates { of, kept, span } => {
            match kept {
                None if of.is_empty() => return Ok(schema.clone()),
                Some(Kept::First | Kept::Last) if of.is_empty() => {
                    return Err(Diagnostic::illegal(
                        "the rows of each set are the same in every column, so it makes no difference which of them stays: `then drop_duplicates`",
                        *span,
                    ))
                }
                _ => {}
            }
            for name in of.iter() {
                known(name, schema)?;
            }
            Err(whole_rows_of_each(of, kept.unwrap_or(Kept::First), schema, *span))
        }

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
                // **A column given two names is two columns** (2026-12-26), and a
                // `rename` makes none: the second name met a table where the first
                // had taken the column, and the engine stopped there.
                let Some(slot) = out.columns.iter_mut().find(|(n, _)| n == &from.text) else {
                    return Err(named_twice(values, &from.text, value.span()));
                };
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
            assumptions.extend(remade_and_read(schema));
            for v in values.iter() {
                known(&v.name, schema)?;
            }
            if let Some(refusal) = nothing_to_fill_with(values, schema) {
                return Err(refusal);
            }
            let mut out = schema.clone();
            for Named { name, value } in values.iter() {
                let kind = known(name, schema)?;
                let filler = check_value(value, schema)?;
                if !kind.agrees_with(filler) {
                    let column = format!("[{}]", crate::parse::piece(&name.text));
                    let with = |other: Expr| {
                        let one = |v: &Named| format!("[{}] as {}", crate::parse::piece(&v.name.text), written(if v.name.text == name.text { &other } else { &v.value }));
                        format!("then fill_missing {}", values.iter().map(one).collect::<Vec<_>>().join(", "))
                    };
                    let instead = match (kind, filler) {
                        (Type::Number, Type::Text) => match text_as_number(value) {
                            Some(number) => format!("Take the quotes off the number: `{}`", with(number)),
                            None if values.len() == 1 && matches!(value, Expr::Text { .. }) => format!(
                                "Fill it with a number instead, or make it a column of text: `then add {column} as first_present(to_text({column}), {})`",
                                written(value)
                            ),
                            None => "Fill it with a number instead, or convert the column first".to_string(),
                        },
                        (Type::Text, Type::Number) if value.written_number().is_some() => {
                            format!("The number goes in quotes: `{}`", with(number_as_text(value).unwrap_or_else(|| value.clone())))
                        }
                        _ => format!("Fill it with {} instead{}", kind.name(), if date_against_number(kind, filler) { "" } else { ", or convert the column first" }),
                    };
                    return Err(Diagnostic::illegal(
                        format!("`{column}` is {} and this fills it with {}, which would change what the column holds. {instead}", kind.name(), filler.name()),
                        caret_of(value),
                    ));
                }
                if value.aggregates() || value.windows() {
                    return Err(filled_from_many_rows(values, name, value, schema));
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
        let window = first_window(value).unwrap_or_else(|| value.clone());
        let place = free_name(&stem_of(&window), schema);
        let add = Step::Add {
            values: vec![Named { name: Name { text: place.clone(), span }, value: value.clone() }],
            by: Vec::new(),
            across: Vec::new(),
            span,
        };
        let steps = match read_step().map(|step| with_the_rest_named(&step, schema)) {
            Some(mut step) => {
                if let Step::Widen { value: shown, .. } = &mut step {
                    *shown = made(&place);
                }
                vec![add, step]
            }
            None => vec![add],
        };
        let (example, sorting) = after_a_sort(&steps, &[], schema);
        return Err(Diagnostic::illegal(
            format!("{} gives one value for each row, and a cell of a `widen` can be made from several. Make it a column first{sorting}: `{example}`", word_of(&window)),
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
                "`by` was not given, so the rows that go together are the ones agreeing on every other column: {}. If you meant something else, write it: `{shown}`",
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
                "both tables have {}, and a join would bring back two columns of {}. To keep both, rename this table's before the join: `then rename {} then {join}`. To keep only `{}`'s, drop them from this table before the join: `then pick all_but [{}] then {join}`",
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
            // This table's key is made anew in a step before, as the other table's kind (2026-12-27).
            let name = crate::parse::piece(&key.this.text);
            let made = match (mine, theirs) {
                (Type::Number, Type::Text) => Some("to_text"),
                (Type::Text, Type::Number) => Some("to_number"),
                _ => None,
            };
            let line = made.zip(read_step()).map(|(word, step)| {
                format!("Make `[{name}]` {} first: `then add [{name}] as {word}([{name}]) then {}`", theirs.name(), said(&step))
            });
            return Err(Diagnostic::illegal(
                format!(
                    "{named} is {} here and {} in `{}`, so the two can never match. {}",
                    mine.name(),
                    theirs.name(),
                    other.text,
                    line.unwrap_or_else(|| convert_one(mine, theirs).to_string())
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

/// The reader's step in as many as its values need, each value after the ones it reads: an `add` stays `add`s, and a
/// `summarize` is followed by them, because what they read is its answers.
///
/// **An answer about many rows stays in the `summarize`** (2026-12-27), as a column of its own where it stood in a
/// value that moves. `summarize [t] as total([price]), [avg] as [t] / row_count() by [shop]` was told
/// `… then add [avg] as [t] / row_count()`, which divides by how many shops there are.
fn split_at(step: &Step, schema: &Schema) -> Option<String> {
    let makers = makers(step, schema)?;
    let summed = matches!(step, Step::Summarize { .. });
    let groups = match step {
        Step::Add { by, .. } | Step::Summarize { by, .. } => by.clone(),
        _ => Vec::new(),
    };
    let arrives = |name: &String| schema.get(name).is_some();
    // How many steps each one waits for. One that reads a column as it was stands no later than the one that makes it
    // anew behind it.
    let mut waits = vec![0usize; makers.len()];
    let mut settled = false;
    for _ in 0..=makers.len() * 2 {
        let before = waits.clone();
        for (i, reader) in makers.iter().enumerate() {
            for (j, maker) in makers.iter().enumerate().filter(|(j, _)| *j != i) {
                let reads: Vec<&String> = maker.made.iter().filter(|name| reader.read.contains(name)).collect();
                if reads.iter().any(|name| !arrives(name)) || (!reads.is_empty() && j < i && !summed) {
                    waits[i] = waits[i].max(waits[j] + 1);
                } else if !reads.is_empty() && !summed {
                    waits[j] = waits[j].max(waits[i]);
                }
            }
        }
        settled = waits == before;
        if settled {
            break;
        }
    }
    let last = waits.iter().max().copied().unwrap_or(0);
    if !settled || last == 0 {
        return None;
    }
    let written = |steps: &[Step]| format!("then {}", steps.iter().map(said).collect::<Vec<_>>().join(" then "));
    // Each step's values and rules, with the rules at their places among the values.
    let mut each: Vec<(Vec<Named>, Vec<Across>)> = vec![Default::default(); last + 1];
    for (maker, wait) in makers.iter().zip(&waits) {
        let (values, rules) = &mut each[*wait];
        if let Some(rule) = &maker.rule {
            rules.push(Across { at: values.len(), ..rule.clone() });
        }
        values.extend(maker.value.clone());
    }
    if summed {
        let mut taken = schema.clone();
        makers.iter().flat_map(|m| &m.made).for_each(|name| taken.set(name, Type::Unknown));
        let made: Vec<String> = makers.iter().flat_map(|m| m.made.clone()).filter(|name| !arrives(name)).collect();
        let (first, later) = each.split_first_mut()?;
        if later.iter().any(|(_, rules)| !rules.is_empty()) {
            return None;
        }
        let asked = first.0.clone();
        for value in later.iter_mut().flat_map(|(values, _)| values).map(|v| &mut v.value) {
            answers_first(value, &made, &mut first.0, &mut taken);
        }
        // Nothing else of the table is there once the groups are rows.
        let there = |c: &String| groups.iter().any(|b| b.text == *c) || first.0.iter().any(|v| v.name.text == *c) || made.contains(c);
        if !later.iter().flat_map(|(values, _)| values).all(|v| columns_read(&v.value).iter().all(there)) {
            // **How many are above the average asks each row**, so the average is a column on every row first.
            let read: Vec<String> = makers.iter().zip(&waits).filter(|(_, wait)| **wait > 0).flat_map(|(m, _)| m.read.clone()).collect();
            let values: Vec<Named> = asked.into_iter().filter(|v| read.contains(&v.name.text)).collect();
            let before = Step::Add { values, by: groups, across: Vec::new(), span: step.span() };
            return (last == 1).then(|| written(&[before, step.clone()]));
        }
    }
    let mut steps = Vec::new();
    for (values, across) in each {
        // Another library's word in it may ask about the group, `score[time == "pre"]`, and is put into the grammar's behind this.
        let of_a_group = |v: &Expr| v.aggregates() || v.windows() || habits::holds_theirs(v);
        let of_a_group = values.iter().map(|v| &v.value).chain(across.iter().map(|r| &r.value)).any(of_a_group);
        steps.push(match step {
            Step::FillMissing { span, .. } => Step::FillMissing { values, span: *span },
            Step::Summarize { .. } if steps.is_empty() => Step::Summarize { values, by: groups.clone(), across, span: step.span() },
            _ => Step::Add { values, by: if of_a_group && !summed { groups.clone() } else { Vec::new() }, across, span: step.span() },
        });
    }
    Some(written(&steps))
}

/// Each answer about many rows inside a value, made a column of the step in front, `first`, and read from there. One
/// that reads a column of `made` stays, because that column is an answer of the same step.
fn answers_first(value: &mut Expr, made: &[String], first: &mut Vec<Named>, taken: &mut Schema) {
    if matches!(&*value, Expr::Call { name, .. } if vocabulary::is_aggregate(name)) {
        if columns_read(value).iter().any(|c| made.contains(c)) {
            return;
        }
        let text = written(value);
        let name = first.iter().find(|v| written(&v.value) == text).map(|v| v.name.text.clone()).unwrap_or_else(|| {
            let name = free_name(&name_for(value), taken);
            taken.set(&name, Type::Unknown);
            first.push(Named { name: Name { text: name.clone(), span: Span::new(0, 0) }, value: value.clone() });
            name
        });
        *value = crate::check::made(&name);
        return;
    }
    for part in value.children_mut() {
        answers_first(part, made, first, taken);
    }
}

/// A function that the grammar does not have, told as the word that it does have, where there is one.
fn no_such_function(name: &str, args: &[Expr], span: Span, schema: &Schema) -> Diagnostic {
    // **A word the grammar used to have gets its own sentence.** The nearest-name guess cannot help
    // here — `to_whole` is not a near miss for anything — and the reader wrote a word that worked last
    // week, so what they need is which of the two replaced it rather than a list of thirty-four to search.
    if name == "to_whole" {
        let number = match args {
            [one] => written(one),
            _ => "[x]".into(),
        };
        return Diagnostic::illegal(
            format!("there is no function called `to_whole`. The grammar has one kind of number, so a whole number is a rounding, and the words say which way it goes: `round_below({number})` goes down, so -5.5 becomes -6, and `round_above({number})` goes up, so -5.5 becomes -5. For the nearest whole number, `round_to({number}, 0)`"),
            span,
        );
    }
    // **Another library's word is told god's** (2026-11-14): a reader arriving from R, pandas, polars or
    // SQL writes the name their hands know, and the nearest spelling of god's own was rarely it: `mean`
    // was offered nothing, and `paste` was offered `last`.
    if let Some(message) = habits::told(name, args, span, schema) {
        return Diagnostic::illegal(message, habits::about(span));
    }
    // What stands inside is told first, where that is what has no word here (2026-12-27).
    if let Some(Expr::Call { name, args, span }) = habits::with_no_word(args, schema) {
        return no_such_function(name, args, *span, schema);
    }
    let suggestion = nearest(name, vocabulary::FUNCTIONS.iter().map(|f| f.name))
        .map(|s| format!(" Did you mean `{s}`?"))
        .unwrap_or_default();
    let called = match name.strip_prefix('.') {
        Some(method) => format!("a column has no method called `{method}`"),
        None => format!("there is no function called `{name}`"),
    };
    if let Some(words) = habits::words_behind(name).filter(|_| name.starts_with('.')) {
        return Diagnostic::illegal(format!("{called}. {words}"), span);
    }
    let every = vocabulary::FUNCTIONS.iter().map(|f| f.name).collect::<Vec<_>>().join(", ");
    Diagnostic::illegal(format!("{called}.{suggestion} The grammar has: {every}"), span)
}

/// **Python and Julia read `&` before `>`** (2026-12-27), so a comparison with no parentheses of its own beside a question
/// arrives as a comparison of the two: `is_missing(cost) & price > 200` as `(is_missing(cost) & price) > 200`.
///
/// It is the slip that pandas' readers make most, and each half was told alone: that `price` is no question and could be
/// `is_missing(price)`, or that `200` is none and could be `cost == 200`. Both lines run, and ask something else.
fn a_comparison_taken_apart(whole: &Expr, schema: &Schema) -> Option<Diagnostic> {
    // The part of a question that stands beside the sign, and the word that joins it to the rest.
    fn beside(e: &Expr, last: bool) -> (&Expr, Option<Logic>) {
        match e {
            Expr::Logic { op, left, right, .. } => match beside(if last { right } else { left }, last) {
                (part, None) => (part, Some(*op)),
                found => found,
            },
            other => (other, None),
        }
    }
    // The comparison made of those two, with every other question where it was. `and` is read before `or`.
    fn put_together(left: &Expr, right: &Expr, op: Compare, span: Span) -> Expr {
        let logic = |op: &Logic, left: Expr, right: Expr| Expr::Logic { op: *op, left: Box::new(left), right: Box::new(right), span };
        match (left, right) {
            (Expr::Logic { op: Logic::Or, left: rest, right: near, .. }, Expr::Logic { op: Logic::And, .. }) => {
                logic(&Logic::Or, rest.as_ref().clone(), put_together(near, right, op, span))
            }
            (_, Expr::Logic { op: joins, left: near, right: rest, .. }) => logic(joins, put_together(left, near, op, span), rest.as_ref().clone()),
            (Expr::Logic { op: joins, left: rest, right: near, .. }, _) => logic(joins, rest.as_ref().clone(), put_together(near, right, op, span)),
            _ => Expr::Compare { op, left: Box::new(left.clone()), right: Box::new(right.clone()), span },
        }
    }
    let Expr::Compare { op, left, right, span } = whole else { return None };
    let ((a, before), (b, after)) = (beside(left, true), beside(right, false));
    let word = before.or(after)?;
    let no_question = |e: &Expr| {
        let (ours, _) = habits::in_words_of_ours(e, schema)?;
        check_expr(&ours, schema).ok().map(|kind| !kind.agrees_with(Type::Truth))
    };
    if (before.is_some() && !no_question(a)?) || (after.is_some() && !no_question(b)?) {
        return None;
    }
    let (meant, note) = habits::in_words_of_ours(&put_together(left, right, *op, *span), schema)?;
    let joins = if word == Logic::And { "and" } else { "or" };
    // What is left beside the sign can be no question either, `price > 100 & n`, and is told the question for each.
    if !matches!(check_expr(&meant, schema), Ok(Type::Truth)) {
        return half_a_question(&meant, joins, schema);
    }
    Some(Diagnostic::illegal(
        format!(
            "`{joins}` is read before `{}`, so each comparison needs its own parentheses: `{}`{note}",
            sign_of(*op),
            written(&meant)
        ),
        *span,
    ))
}

fn sign_of(op: Compare) -> &'static str {
    match op {
        Compare::Is => "is",
        Compare::IsNot => "is not",
        Compare::Less => "<",
        Compare::LessOrEqual => "<=",
        Compare::Greater => ">",
        Compare::GreaterOrEqual => ">=",
    }
}

/// What is said of a step that reads a column which it made anew before.
///
/// **dplyr's `mutate` and pandas' `assign` read the new one** (2026-12-27), and with a name that the table has already
/// nothing said that this is another answer: `add [name] as trim([name]), [n] as characters([name])` counts the spaces
/// that the first value takes off.
fn remade_and_read(schema: &Schema) -> Option<Diagnostic> {
    let step = read_step()?;
    let (reads, column, span) = reads_a_remade(&step, schema, true)?;
    let steps = split_at(&step, schema).map(|line| format!(", take two steps: `{line}`")).unwrap_or_else(|| ", make it in a step before this one".to_string());
    Some(Diagnostic::assumption(
        format!("`[{reads}]` reads `[{column}]` as it was before this `{}`. To read the new one{steps}", step.verb()),
        span,
    ))
}

/// **The words of dplyr, pandas, polars and SQL for a step's groups, where the step reads them as the name of a new
/// column** (2026-12-27).
///
/// `add(share = price / total(price), group_by = shop)` made a column called `group_by`, and its `total` was the whole
/// table's. A column may have any name, so `add` says it in a note. `summarize` refuses a plain column anyway, and was
/// told to wrap it, `largest([shop])`, which makes one row of the whole table.
///
/// pandas' reader names the column in quotes, `group_by="shop"`, and that is a text here. It is the groups where the table has a column
/// of that name.
pub(crate) const GROUPS_ELSEWHERE: [&str; 6] = ["group_by", "groupby", "partition_by", "over", "group", "groups"];

fn groups_by_another_word(values: &[Named], by: &[Name], span: Span, summarized: bool, schema: &Schema) -> Option<(String, Span)> {
    let one = |e: &Expr| match e {
        Expr::Column(one) => Some(one.clone()),
        Expr::Text { value, span } if schema.get(value).is_some() => Some(Name { text: value.clone(), span: *span }),
        _ => None,
    };
    let theirs = |v: &&Named| {
        // **`group` is the first word that somebody tries who has forgotten `by`** (2026-12-28): `add(m = largest(fee), group = vet)` gave the
        // largest of the whole table without a word. The note stops nothing, for a table that is to have a column of that name.
        GROUPS_ELSEWHERE.contains(&v.name.text.as_str())
    };
    let named = values.iter().find(theirs)?;
    let groups: Vec<Name> = match &named.value {
        Expr::Call { name, args, .. } if name == "c" => args.iter().map(one).collect::<Option<_>>()?,
        value => vec![one(value)?],
    };
    let rest: Vec<Named> = values.iter().filter(|v| v.name.text != named.name.text).cloned().collect();
    if !by.is_empty() || !rest.iter().any(|v| v.value.aggregates() || v.value.windows()) {
        return None;
    }
    let step = if summarized {
        Step::Summarize { values: rest, by: groups, across: Vec::new(), span }
    } else {
        Step::Add { values: rest, by: groups, across: Vec::new(), span }
    };
    let called = crate::parse::piece(&named.name.text);
    let is = if summarized { "names a new column here" } else { "is a new column here, and each value is of the whole table" };
    Some((format!("`[{called}]` {is}. The groups go in `by`: `{}`", said(&step)), named.name.span))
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
                .and_then(|step| split_at(&step, schema))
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
        let shown = format!(" If it is text, write it in quotes: `{}`. The table has:", written(&mended));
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

/// SQL's `order by price desc`, read as a second column: `sort(price, desc)` in R and `sort(col.price, "desc")` in Python
/// (2026-12-27). It was told that the table has no column called `desc`.
fn way_as_a_column(at: usize, keys: &[SortKey], missing_first: bool, span: Span, schema: &Schema) -> Option<Diagnostic> {
    let way = &keys[at].column;
    let turned = match way.text.to_lowercase().as_str() {
        "desc" | "descending" | "decreasing" => true,
        "asc" | "ascending" | "increasing" => false,
        _ => return None,
    };
    let mut keys = keys.to_vec();
    keys.remove(at);
    keys.get_mut(at.checked_sub(1)?)?.descending = turned;
    if !keys.iter().all(|key| schema.get(&key.column.text).is_some()) {
        return None;
    }
    let line = said(&Step::Sort { keys, missing_first, all_but: false, span });
    let how = if turned { "To put the largest first" } else { "The smallest comes first without a word for it" };
    Some(Diagnostic::illegal(format!("there is no column called `{}`. {how}: `{line}`", way.text), way.span))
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
            format!(" Did you mean `{s}`? A bracket cannot hold that name, because it would need quotes and it holds a double quote, so rename the column in R, Python or Julia before the pipeline.")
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

/// R reads a bare `value` as a column outside a `where`, so `keep(value > 3)` was told only that there is none (2026-12-27). Shown
/// with the `where` that it goes in, where nothing else in the value names a column.
fn value_of_no_column(name: &Name, refusal: &Diagnostic, schema: &Schema) -> Option<String> {
    use crate::spelling::Language;
    if name.text != "value" || crate::respell::language() != Some(Language::R) || refusal.message.contains("Did you mean") {
        return None;
    }
    let of_each = |e: &Expr| {
        let mut others = false;
        e.walk(&mut |e| others |= matches!(e, Expr::Column(c) if c.text != "value") || matches!(e, Expr::Quantified { .. } | Expr::AcrossRow { .. }));
        (!others).then(|| crate::parse::chosen::in_its_words(e, schema))
    };
    let step = read_step()?;
    let whole = match &step {
        Step::Keep { condition, .. } => {
            let rule = of_each(condition)?;
            format!("keep where any {} as {}", columns_it_suits(&rule, schema), written(&rule))
        }
        Step::Add { values, .. } | Step::Summarize { values, .. } => {
            let verb = if matches!(step, Step::Add { .. }) { "add" } else { "summarize" };
            let read = |e: &Expr| {
                let mut read = false;
                e.walk(&mut |e| read |= e.span() == name.span);
                read
            };
            let made = values.iter().find(|v| read(&v.value))?;
            let rule = of_each(&made.value)?;
            format!("{verb} where {} as {}", columns_it_suits(&rule, schema), written(&rule))
        }
        _ => return None,
    };
    Some(format!(" Inside a `where`, `value` is what each chosen column holds: `{whole}`. The table has:"))
}

/// A column that a value reads. **A function with no parentheses is read as a column in R** (2026-12-27), `summarize(n =
/// row_count)`, so a name that the table has not and the grammar has is told both.
fn read_as_a_value(name: &Name, schema: &Schema) -> Result<Type, Diagnostic> {
    known(name, schema).map_err(|mut refusal| {
        let word = &name.text;
        let hint = if let Some(told) = value_of_no_column(name, &refusal, schema) {
            told
        } else if crate::vocabulary::takes_nothing(word) {
            format!(" `{word}` is a function, so it is written with its parentheses: `{word}()`. The table has:")
        } else if crate::vocabulary::is_function(word) && !refusal.message.contains("Did you mean") {
            format!(" `{word}` is also a function, with what it works on in its parentheses: `{word}(...)`. The table has:")
        } else {
            return refusal;
        };
        refusal.message = refusal.message.replacen(" The table has:", &hint, 1);
        refusal
    })
}

fn duplicate_names(values: &[Named]) -> Result<(), Diagnostic> {
    for (i, a) in values.iter().enumerate() {
        if let Some(b) = values[..i].iter().find(|b| b.name.text == a.name.text) {
            let _ = b;
            return Err(Diagnostic::illegal(
                format!(
                    "`[{}]` is made twice in one step, so one of the two would be thrown away. Give them different names, or make the second one in a step after this",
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

pub(crate) fn check_expr(expr: &Expr, schema: &Schema) -> Result<Type, Diagnostic> {
    match expr {
        Expr::Column(name) => read_as_a_value(name, schema),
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
                                match answers_as_text(arms, otherwise.as_deref(), *span, schema) {
                                    _ if date_against_number(agreed, kind) => format!(". {}", convert_one(agreed, kind)),
                                    Some(example) => format!(". Make each a text: `{}`", written(&example)),
                                    None => String::new(),
                                }
                            ),
                            if kind == Type::Text || agreed == Type::Text { *span } else { value.span() },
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
            if let Some(message) = a_stretch_measured(expr, schema).or_else(|| habits::put_on_a_date(left, *op, right, schema)) {
                return Err(Diagnostic::illegal(message, *span));
            }
            if let Some(days) = date_chain(expr, schema) {
                return Err(Diagnostic::illegal(format!("`{op}` works on numbers, and {days}{}", and_a_column_first(&days, *span, schema)), *span));
            }
            // Julia joins two texts with `*`.
            let joins = *op == Arith::Add || (*op == Arith::Multiply && crate::respell::language() == Some(crate::spelling::Language::Julia));
            if let Some(joined) = joins.then(|| text_chain(expr, *op, schema)).flatten() {
                return Err(Diagnostic::illegal(
                    format!("`{op}` works on numbers, and this is text. To put text together: `{joined}`"),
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
            let what = |k: Type| if k == Type::Timestamp { "this is a date and a time, not a number" } else { "this is a date, not a number" };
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
                (Arith::Subtract, true, true) => Some(format!("these are two dates, not numbers. For the {} between them{}: `days_between({b}, {a})`", calendar.0, calendar.1)),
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
                    format!("`{op}` works on numbers, and {days}{}", and_a_column_first(&days, *span, schema)),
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
                if kind == Type::Truth {
                    return Err(Diagnostic::illegal(
                        format!("`{op}` works on numbers, and this is {}. A yes is 1 as a number, and a no is 0: `to_number({})`", kind.name(), written(side)),
                        side.span(),
                    ));
                }
                if !kind.agrees_with(Type::Number) {
                    return Err(Diagnostic::illegal(
                        format!("`{op}` works on numbers, and this is {}. Convert it first: `{}`{}", kind.name(), converted(side, "to_number"), or_joined(expr, schema)),
                        caret_of(side),
                    ));
                }
            }
            Ok(Type::Number)
        }

        Expr::Compare { left, right, span, op } => {
            if let Some(refusal) = a_comparison_taken_apart(expr, schema) {
                return Err(refusal);
            }
            if let Some(message) = a_stretch_measured(expr, schema) {
                return Err(Diagnostic::illegal(message, *span));
            }
            operator_handed_missing(sign_of(*op), expr, &[left, right], None, schema)?;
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
                    None => match made_one_kind(left, l, *op, right, r) {
                        Some((said, example)) => format!("{said}: `{}`", written(&example)),
                        None => convert_one(l, r).to_string(),
                    },
                    Some((_, None)) => {
                        "Write the date year first, in `to_date`: `to_date(\"2026-01-15\")`".to_string()
                    }
                    Some((other, Some(made))) => {
                        let (left, right) = if date(l) { (other, made) } else { (made, other) };
                        let example = Expr::Compare { op: *op, left: Box::new(left), right: Box::new(right), span: *span };
                        format!("Make the text a date: `{}`", written(&example))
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
            if let Some(refusal) = half_a_question(expr, word, schema) {
                return Err(refusal);
            }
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
                        written(&example)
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
                            written(&example),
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
                        written(&example)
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
                                format!("Make each a date: `{}`", written(&example))
                            } else if let Some(made) = set
                                .iter()
                                .map(|v| match l {
                                    Type::Number => text_as_number(v).or_else(|| v.written_number().map(|_| v.clone())),
                                    Type::Text => number_as_text(v).or_else(|| matches!(v, Expr::Text { .. }).then(|| v.clone())),
                                    _ => None,
                                })
                                .collect::<Option<Vec<Expr>>>()
                            {
                                let example = Expr::In { left: left.clone(), set: made, negated: false, span: *span };
                                format!("Write the values as {} instead: `{}`", l.name(), written(&example))
                            } else {
                                format!("Write the values as {} instead", l.name())
                            }
                        ),
                        // The line is of the whole question, so the caret is too.
                        *span,
                    ));
                }
            }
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
        // this runs. The example is the reader's step with a column of the table there, and a `keep` that asks of
        // nothing else can be meant for several.
        Expr::ColumnValue { span } => {
            let named = schema.columns.iter().rfind(|(_, kind)| *kind == Type::Number).or(schema.columns.first());
            let one = named.and_then(|(name, _)| reading_with(*span, &made(name)));
            let several = read_step().and_then(|step| match step {
                Step::Keep { condition, .. } => {
                    let mut own = false;
                    condition.walk(&mut |e| own |= matches!(e, Expr::Column(_) | Expr::Quantified { .. }));
                    (!own).then(|| {
                        format!(". For several columns, say which: `keep where any {} as {}`", columns_it_suits(&condition, schema), written(&condition))
                    })
                }
                _ => None,
            });
            Err(Diagnostic::illegal(
                format!(
                    "`value` is what a column holds where a `where` chooses the columns, and here none does. Name the column you mean{}{}",
                    one.map_or(" in its place".to_string(), |step| format!(": `{step}`")),
                    several.unwrap_or_default()
                ),
                *span,
            ))
        }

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
                    // A code is a number in the reader's list and text in the column, or the other way round.
                    let how = if subject_kind == Type::Text { "to_text" } else { "to_number" };
                    let put: Vec<String> = pairs.iter().map(|(from, to)| format!("{}, {}", if matches!(type_of(from, schema), Ok(k) if k == subject_kind) { written(from) } else { converted(from, how) }, written(to))).collect();
                    let whole = format!("look_up({}, {}, otherwise {})", written(subject), put.join(", "), written(otherwise));
                    let written_out = !put.iter().any(|pair| pair.starts_with("to_")) && matches!(subject_kind, Type::Text | Type::Number);
                    return Err(Diagnostic::illegal(
                        format!(
                            "this looks up {} in a column holding {}, so it could never match. Write the value as {}{}",
                            from_kind.name(),
                            subject_kind.name(),
                            subject_kind.name(),
                            if written_out { format!(": `{whole}`") } else { String::new() }
                        ),
                        if written_out { *span } else { from.span() },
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
                let theirs = read_step().and_then(|step| apart(&step, &read_groups(), schema));
                let (example, sorting) = theirs.unwrap_or_else(|| {
                    let v = free_name("v", schema);
                    (format!("then add [{v}] as {computed} then add [answer] as rolling({agg}([{v}]), {})", written(count)), String::new())
                });
                return Err(Diagnostic::illegal(
                    format!("`rolling` reads a column, and this is a value worked out from one. Make the value a column first{sorting}: `{example}`"),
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
            if let Some(message) = (name == "round_below").then(|| a_stretch_measured(expr, schema)).flatten() {
                return Err(Diagnostic::illegal(message, *span));
            }
            let Some(function) = vocabulary::lookup(name) else {
                return Err(no_such_function(name, args, *span, schema));
            };

            if !function.arity.accepts(args.len()) {
                let wants = match vocabulary::takes(name) {
                    Some(each) => format!("{}: {each}. ", function.arity.wanted()),
                    None => format!("{}, and ", function.arity.wanted()),
                };
                // `total([v], [w])` is a reader asking across the row.
                let across = match name.as_str() {
                    "total" => habits::across_the_row("total", args),
                    "average" => habits::across_the_row("mean", args),
                    "largest" => habits::across_the_row("greatest", args),
                    "smallest" => habits::across_the_row("least", args),
                    _ => None,
                }
                .map(|example| {
                    let holes = if example.contains("(where ") { ". It leaves a missing value out" } else { "" };
                    format!(". Across the columns of each row, the grammar writes it out: {example}{holes}")
                })
                .or_else(|| a_count_of_them(name, args, schema))
                .or_else(|| if name == "unique_count" { habits::pairs_of(args) } else { None })
                .unwrap_or_default();
                return Err(Diagnostic::illegal(
                    format!(
                        "`{name}` takes {wants}{} {} written{across}",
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
                        "`between` measures from two ends, and `missing` is no value, so it cannot be an end. Write both ends as values".to_string()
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
            // The steps that say the same where the value has to be a column first.
            let theirs = || {
                read_step().and_then(|step| match &step {
                    Step::Widen { .. } => {
                        let step = with_the_rest_named(&step, schema);
                        apart(&step, &group_columns(&step), schema)
                    }
                    _ => apart(&step, &read_groups(), schema),
                })
            };
            for arg in args {
                if function.kind != vocabulary::Kind::Scalar && arg.aggregates() {
                    // **The inner answer taken away left `[price] > [price]`** (2026-12-26), which
                    // runs and keeps nothing, where the reader held each price to the average.
                    let first = if beside_the_groups(arg) { theirs() } else { None };
                    // The reader's argument with the inner aggregate taken
                    // away, the size of the caret under it.
                    let said = match first_aggregate(arg) {
                        _ if first.is_some() => {
                            let (example, sorting) = first.unwrap_or_default();
                            format!("Make the inner one a column first{sorting}: `{example}`")
                        }
                        _ if beside_the_groups(arg) => "Make the inner one a column first, in an `add` before this step".to_string(),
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
                    let (example, sorting) = theirs().unwrap_or_else(|| {
                        let t = free_name("t", schema);
                        (format!("then add [{t}] as {} then ... {name}([{t}])", written(arg)), String::new())
                    });
                    return Err(Diagnostic::illegal(
                        format!("`{}` is computed along the rows, so it has to be a column of its own before `{name}(...)` can use it. Make it a column first{sorting}: `{example}`", written(arg)),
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
                                let rest = args[1..].iter().map(|a| format!(", {}", written(a))).collect::<String>();
                                let example = format!("`{name}(to_number({}){rest})`", written(&args[0]));
                                // A yes is 1, so the total of a question is how many rows say yes.
                                let instead = match (kinds[0], name.as_str()) {
                                    (Type::Truth, "total") => format!("Converted, it counts the rows that say yes: {example}"),
                                    (Type::Truth, "average") => format!("Converted, it is the share of the rows that say yes: {example}"),
                                    (Type::Truth, _) => format!("Convert it first: {example}"),
                                    _ => format!("Count the rows instead with `row_count()`, or {convert}: {example}"),
                                };
                                format!("`{name}` works on numbers, and {this} is {}. {instead}", kinds[0].name())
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
                            format!(". Convert it first: `{}`", converted(&args[0], "to_number"))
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
                                format!("`join_text` joins text, and this is {}. Convert it first, and say there how it should look: `{}`", kind.name(), converted(&args[i], "to_text")),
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
                        let t = free_name("t", schema);
                        let call = Expr::Call { name: name.clone(), args: vec![made(&t), separator.clone()], span: *span };
                        let then = reading_with(*span, &call)
                            .unwrap_or_else(|| format!("summarize [all] as join_rows([{t}], {})", written(&separator)));
                        // A written `missing` is given its kind in the
                        // column it is made (round 15): `add [t] as missing`
                        // was refused as a lone one.
                        let message = if matches!(args[0], Expr::Missing { .. }) {
                            format!("`join_rows` is handed `missing` here, a hole with no kind, and it runs a column's values together. Make the hole a column first, with its kind: `then add [{t}] as to_text(missing) then {then}`")
                        } else {
                            format!("`join_rows` runs a column's values together, so it takes the column itself rather than a value computed from one. Make it a column first: `then add [{t}] as {} then {then}`", written(&args[0]))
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
                            let t = free_name("t", schema);
                            return Err(Diagnostic::illegal(
                                // `join_rows` takes a column, so the column
                                // it converts is made first, as for any value
                                // worked out from one.
                                match (i, reading_with(args[0].span(), &made(&t))) {
                                    (0, Some(step)) => format!(
                                        "`join_rows` joins text, and this is {}. Convert it first, and say there how it should look, as a column of its own: `then add [{t}] as {} then {step}`",
                                        kind.name(),
                                        converted(&args[0], "to_text")
                                    ),
                                    _ => format!("`join_rows` joins text, and this is {}. Convert it first, and say there how it should look: `{}`", kind.name(), converted(&args[i], "to_text")),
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
                    // **There is no piece 0** (2026-12-28). A reader who counts from 0 had a column with nothing in it, without a word.
                    if args[2].written_whole() == Some(0) {
                        let piece = |which: &str| format!("`split_text({}, {}, {which})`", written(&args[0]), written(&args[1]));
                        return Err(Diagnostic::illegal(
                            format!("`split_text` counts its pieces from 1, so there is no piece 0. The first one is {}, and the last one {}", piece("1"), piece("-1")),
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
                    if settled == Type::Text && kinds[1..].iter().all(|kind| *kind == Type::Number) {
                        let ends: Vec<String> = args[1..].iter().map(written).collect();
                        return Err(Diagnostic::illegal(
                            format!(
                                "`between` compares one thing against two ends, and this is text between two numbers. Make the text a number: `between({}, {})`",
                                converted(&args[0], "to_number"),
                                ends.join(", ")
                            ),
                            *span,
                        ));
                    }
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
                                format!("{carries}, and a plain date carries none, so this would be 0 on every row. Where the date was read from text with a time in it, `to_datetime` in place of `to_date` keeps the time")
                            }
                            (_, kind) => format!("{carries}, and this is {}", kind.name()),
                        };
                        return Err(Diagnostic::illegal(why, args[0].span()));
                    }
                    Ok(Type::Number)
                }

                "running_total" => {
                    if !kinds[0].agrees_with(Type::Number) {
                        let then = if matches!(kinds[0], Type::Date | Type::Timestamp) {
                            "Only numbers add up".to_string()
                        } else {
                            format!("Convert it first: `{}`", converted(&args[0], "to_number"))
                        };
                        return Err(Diagnostic::illegal(
                            format!("`running_total` adds values up as it goes, and this is {}. {then}", kinds[0].name()),
                            caret_of(&args[0]),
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
                                    format!(
                                        "`remainder` divides one number by another and hands back what is left over, and this is {}. Convert it first: `{}`",
                                        kinds[i].name(),
                                        converted(&args[i], "to_number")
                                    )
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
                            let of = written(&args[0]);
                            // `(price + 1)^(1/2)` was told the square, which is what the first example works out (2026-12-27).
                            if let Some(made) = exponent.number_made() {
                                return Err(Diagnostic::illegal(format!("`power` takes the value first, and then the power as one number: `power({of}, {made})`"), *span));
                            }
                            let mut of_a_row = false;
                            exponent.walk(&mut |e| of_a_row |= matches!(e, Expr::Column(_) | Expr::ColumnValue { .. }));
                            let told = if of_a_row {
                                "`power` takes one power for all the rows, written as a number, and this one is another in each row. Make that column before the pipeline".to_string()
                            } else {
                                format!("`power` takes the value first, and then the power as a number: `power({of}, 2)`, or `power({of}, 0.5)`")
                            };
                            return Err(Diagnostic::illegal(told, *span));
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
                                    match all_as_text(args, &kinds) {
                                        Some(args) => format!("Make each a text: `{}`", written(&Expr::Call { name: name.clone(), args, span: *span })),
                                        None => convert_one(*kind, settled).to_string(),
                                    }
                                ),
                                if kinds.contains(&Type::Text) { *span } else { caret_of(&args[i]) },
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
