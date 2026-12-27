//! What another library's function is called here.
//!
//! A reader who comes from R, pandas, polars, SQL or Julia writes the name that their
//! hands know: `mean`, `lag`, `substr`. A refusal tells them the grammar's word, in an
//! example written over their own columns, for them to paste.
//!
//! **The example holds everything the reader gave, or the message says what it leaves
//! out** (2026-12-26). `lag([price], 2)` was told `previous([price])`, which runs, and
//! looks back one row. A line that answers another question is worse than no line,
//! because nothing says that it does.

use crate::check::{
    a_sort, after_a_sort, apart, free_name, name_for, one_row_of_each, quantifier_in_keep, quantifier_outside_keep, quantifier_word,
    read_groups, read_step, replace_in_step, rows_in_order, said, type_of, written, Schema, Type,
};
use crate::plan::{Arith, Compare, Expr, Logic, Name, Named, Span, Step};
use crate::respell;
use crate::spelling::Language;
use crate::vocabulary;

/// What a binding calls square brackets behind a column, R's `price[customer == "Ana"]`. No
/// message shows the name, because the reader wrote none.
const SOME_OF: &str = "some_of";

/// What kind a value holds, where the table settles it.
pub(crate) type KindOf<'a> = &'a dyn Fn(&Expr) -> Option<Type>;

/// The grammar's words for a call of another library's function.
struct Told {
    /// The one word that says it, or none where it takes several.
    word: Option<&'static str>,
    example: String,
    /// What the example does that the reader's call did not.
    note: String,
    /// How many of the reader's arguments the example holds, from the first.
    holds: usize,
}

impl Told {
    fn word(word: &'static str, example: String, holds: usize) -> Told {
        Told { word: Some(word), example, note: String::new(), holds }
    }

    fn words(example: String, holds: usize) -> Told {
        Told { word: None, example, note: String::new(), holds }
    }

    fn saying(mut self, note: impl Into<String>) -> Told {
        self.note = note.into();
        self
    }
}

/// What the grammar calls a verb of dplyr's, tidyr's, pandas', polars', SQL's or DataFrames.jl's, as
/// the rest of a sentence that begins with the verb they wrote. `None` for a word that nobody has.
///
/// **Only where the two do the same thing to a table.** `sample` and `explode` have no verb here, and
/// are told all the verbs there are.
pub(crate) fn told_a_verb(word: &str) -> Option<String> {
    let verb = match word {
        "filter" | "where" | "query" | "subset" | "having" => "keep",
        "select" | "relocate" => "pick",
        "mutate" | "transmute" | "assign" | "with_columns" | "with_column" | "withColumn" | "transform" => "add",
        "arrange" | "order" | "order_by" | "orderBy" | "sort_values" | "sort_by" => "sort",
        "summarise" | "aggregate" | "agg" | "combine" => "summarize",
        "distinct" | "unique" | "dropDuplicates" => "drop_duplicates",
        "head" | "limit" | "top" | "slice_head" => "take",
        "tail" | "slice_tail" => "take_last",
        "left_join" | "inner_join" | "full_join" | "outer_join" | "right_join" | "merge" | "leftjoin" | "innerjoin" | "outerjoin" => "join",
        "union" | "union_all" | "bind_rows" | "rbind" | "concat" | "append" | "vstack" | "vcat" => "add_rows",
        "pivot_longer" | "melt" | "unpivot" | "gather" | "stack" => "lengthen",
        "pivot_wider" | "pivot" | "pivot_table" | "spread" | "unstack" | "dcast" => "widen",
        "fillna" | "fill_null" | "replace_na" => "fill_missing",
        "dropna" | "drop_na" | "drop_nulls" | "dropmissing" => "drop_missing",
        "complete" | "expand" | "crossing" => "add_combinations",
        _ => "",
    };
    if !verb.is_empty() {
        return Some(format!("The grammar's word for it is `{verb}`"));
    }
    Some(match word {
        "group_by" | "groupby" | "groupBy" => "The groups go at the end of the step that works on them: `summarize [rows] as row_count() by [group]`",
        "count" | "value_counts" | "tally" => "To count the rows of each group: `summarize [rows] as row_count() by [group]`",
        "drop" => "To leave columns out: `pick all_but [column]`",
        "semi_join" | "semijoin" => "To keep the rows that have a match: `keep where matching(other_table)`",
        "anti_join" | "antijoin" => "To keep the rows that have no match: `keep where not matching(other_table)`",
        "slice_max" | "nlargest" | "top_n" | "top_k" => "The largest come first after a `sort`: `sort [column] descending then take 5`",
        "slice_min" | "nsmallest" | "bottom_k" => "The smallest come first after a `sort`: `sort [column] then take 5`",
        _ => return None,
    }
    .to_string())
}

/// R's and purrr's functions that give each value to a function of the reader's own.
fn runs_a_function(name: &str) -> bool {
    matches!(
        name,
        "sapply" | "lapply" | "vapply" | "mapply" | "map" | "map_dbl" | "map_int" | "map_chr" | "map_lgl" | "map_vec"
            | "map2" | "map2_dbl" | "map2_int" | "map2_chr" | "map2_lgl" | "map2_vec"
    )
}

/// The whole of the message for a function the grammar has not, where another library has
/// one of that name. A method, `.rank`, is told as one.
pub(crate) fn told(name: &str, args: &[Expr], span: Span, schema: &Schema) -> Option<String> {
    let kind: KindOf = &|e| type_of(e, schema).ok();
    let method = name.starts_with('.');
    let none = if method {
        format!("a column has no method called `{}`", name.trim_start_matches('.'))
    } else if name == SOME_OF {
        BRACKETS.to_string()
    } else {
        format!("there is no function called `{name}`")
    };
    let name = bare_name(name);
    let (ordered, by_name) = in_their_order(name, args);
    // pandas' `code.str.cat(sep = "-")`, with no other column, puts the rows together.
    if name == "put_together" && ordered.len() == 1 {
        let between = taken(&mut by_name.clone(), "sep").unwrap_or(Expr::Text { value: String::new(), span });
        return told(".str.join", &[ordered[0].clone(), between], span, schema)
            .map(|said| said.replacen("no method called `str.join`", "no method called `str.cat`", 1));
    }
    // pandas' `.str.contains("a.b", regex = False)` reads its text as itself, as the grammar's word does.
    let as_itself = |(n, v): &(String, Expr)| matches!((n.as_str(), v), ("regex", Expr::Truth { value: false, .. }) | ("literal", Expr::Truth { value: true, .. }));
    let name = if name == "str_contains" && by_name.iter().any(as_itself) { "contains" } else { name };
    // The grammar's own word, asked of the column rather than given it.
    let turned_in = format!("`{name}` is a function with the column in it, not a method of the column: ");
    if let Some(message) = a_question(name, &ordered, span, schema) {
        return Some(match message.split_once(" is written ") {
            Some((_, example)) if method && matches!(name, "contains" | "starts_with" | "ends_with" | "is_in" | "is_missing") => {
                format!("{turned_in}{example}")
            }
            _ => message,
        });
    }
    if let Some(rest) = another_step(name, &ordered, &by_name, span, schema) {
        return Some(match rest.strip_prefix('=') {
            // The steps answer another library's argument, with no function to speak of.
            Some(whole) => whole.to_string(),
            None => format!("{none}{rest}"),
        });
    }
    if let Some(example) = across_the_row(name, args) {
        return Some(format!("{none}. Across the columns of each row, the grammar writes it out: {example}"));
    }
    if let Some(steps) = in_steps(name, args) {
        return Some(format!("{none}. {steps}"));
    }
    let told = match in_gods_words(if method { of_a_method(name) } else { name }, args, kind) {
        None if name == SOME_OF => return Some(format!("{BRACKETS}. A question in `when` chooses among a column's values, and `first` and `last` take the two ends")),
        None if runs_a_function(name) => {
            let x = args.first().filter(|x| matches!(x, Expr::Column(_))).map_or_else(|| "[price]".to_string(), written);
            return Some(format!(
                "`{name}` runs a function on each value, and god runs none, because the whole sentence is worked out in one place. \
                 Write what it does in the grammar's words: `{x} * 2` for a sum, `when({x} > 10, \"big\", otherwise \"small\")` for a \
                 choice, and `look_up({x}, \"W\", \"West\", otherwise {x})` for values changed one by one"
            ));
        }
        // A word that no other library spells so: `day.year()`, `day.days_between(sent)`.
        None if method && vocabulary::is_function(name) => {
            if vocabulary::takes_nothing(name) {
                return Some(format!("`{name}` is a function of its own, not a method of a column: `{name}()`"));
            }
            let turned = Expr::Call { name: name.to_string(), args: args.to_vec(), span };
            return Some(match vocabulary::takes(name) {
                Some(takes) if !vocabulary::accepts(name, args.len()) => {
                    format!("`{name}` is a function, not a method of a column. It takes {takes}")
                }
                _ => format!("{turned_in}`{}`", written(&turned)),
            });
        }
        told => told?,
    };
    // Julia has a sign for these two, and most write the sign.
    let sign = match name {
        "div" if !method => " (`÷` in Julia)",
        "rem" => " (`%` in Julia)",
        _ => "",
    };
    let says = match told.word {
        Some(word) if method && word == name => return Some(format!("{turned_in}`{}`{}", told.example, told.note)),
        Some(word) => format!("; the grammar's word for it is `{word}`"),
        None => ". The grammar says it with the words it has".to_string(),
    };
    Some(format!("{none}{sign}{says}: `{}`{}", told.example, told.note))
}

/// The same for a call that is asked of a column's name, `name.startswith("q")`, where a word of
/// the grammar's own is none of another library's.
pub(crate) fn asked_of_a_name(name: &str, args: &[Expr], span: Span) -> Option<String> {
    if vocabulary::is_ours(name) {
        return None;
    }
    told(name, args, span, &Schema { columns: Vec::new() })
}

/// A call that asks a question, which the grammar writes with a word between two values.
fn a_question(name: &str, args: &[Expr], span: Span, schema: &Schema) -> Option<String> {
    pattern_test(name, args)
        .or_else(|| part_by_pattern(name, args))
        .or_else(|| question_between(name, args))
        .or_else(|| question_of_many(name, args, span, schema))
}

/// A call that the grammar says with another step, or with the step put another way.
fn another_step(name: &str, args: &[Expr], by_name: &[(String, Expr)], span: Span, schema: &Schema) -> Option<String> {
    let kind: KindOf = &|e| type_of(e, schema).ok();
    many_columns(name, args, span, schema)
        .or_else(|| beside_an_end(name, args, span, schema))
        .or_else(|| each_one_once(name, args, by_name, span))
        .or_else(|| rows_like_it(name, args, span, schema))
        .or_else(|| carried_along(name, by_name, span, schema))
        .or_else(|| holes_filled(name, args, by_name, span))
        .or_else(|| one_end_out(name, args, by_name, span))
        .or_else(|| over_groups(name, args, by_name, span, schema))
        .or_else(|| each_its_own(name, args, kind))
        .or_else(|| a_later_row(name, args, schema))
}

/// The calls of another library's functions in a step's values, put into the grammar's words.
pub(crate) struct PutInOurs {
    /// What is said of them: the grammar's word where there is one call, and their names where
    /// there are several.
    pub says: String,
    /// What is said after an example.
    pub note: String,
    /// Where the first one stands.
    pub at: Span,
    /// The whole of the message where all of it is one call, which has a line of its own.
    pub alone: Option<String>,
}

/// Every call of another library's in these values put into the grammar's words, or `None` where
/// there is none, or one of them takes more than a word to say. The values stay as they were then.
///
/// **A step was told one word at a time** (2026-12-26): `summarize(m = mean(price), s = sd(price),
/// n = n())` took three refusals, and then a fourth where the grammar's word needed a `sort`.
pub(crate) fn put_in_ours(values: Vec<&mut Expr>, schema: &Schema) -> Option<PutInOurs> {
    let kind: KindOf = &|e| type_of(e, schema).ok();
    let mut every: Vec<&Expr> = values.iter().flat_map(|value| foreign(value)).collect();
    every.sort_by_key(|call| call.span().start);
    let mut names: Vec<String> = Vec::new();
    for call in &every {
        let Expr::Call { name, args, span } = call else { continue };
        let bare = bare_name(name);
        let (ordered, by_name) = in_their_order(bare, args);
        if a_question(bare, &ordered, *span, schema).is_some()
            || another_step(bare, &ordered, &by_name, *span, schema).is_some()
            || across_the_row(bare, args).is_some()
            || in_steps(bare, args).is_some()
        {
            return None;
        }
        if !names.contains(name) {
            names.push(name.clone());
        }
    }
    let calls: usize = values.iter().map(|value| outermost(value)).sum();
    let Expr::Call { name, args, span: at } = every.first().copied()?.clone() else { return None };
    // `[day] + days(30)` alone is told with its date, by the sum that it stands in.
    if calls == 1 && length_of_time(&name, &args).is_some() {
        return None;
    }
    let mut note = String::new();
    let mut ours = Vec::new();
    for value in &values {
        let mut one = (*value).clone();
        if !foreign(value).is_empty() {
            in_our_words(&mut one, &mut note, kind);
            // A call with no column in it is told with `[x]` in its place, which is no step to paste.
            let named = |e: &Expr| {
                let mut columns = Vec::new();
                e.walk(&mut |e| if let Expr::Column(c) = e { columns.push(c.text.clone()) });
                columns
            };
            let theirs = named(value);
            if !foreign(&one).is_empty() || !named(&one).iter().all(|c| theirs.contains(c)) {
                return None;
            }
            // Its parts stand where the example has them, so each can be told from the others.
            one = crate::parse::value_in(&written(&one))?;
        }
        ours.push(one);
    }
    let message = told(&name, &args, at, schema)?;
    let says = if names.len() == 1 || calls == 1 { message.split_once(": `")?.0.to_string() } else { none_of_those(&names) };
    for (value, one) in values.into_iter().zip(ours) {
        *value = one;
    }
    Some(PutInOurs { says, note, at, alone: (calls == 1).then_some(message) })
}

/// The calls in a value of functions that the grammar does not have, in the order they are written.
fn foreign(value: &Expr) -> Vec<&Expr> {
    let mut found = Vec::new();
    let called = is_foreign(value);
    if called {
        found.push(value);
    }
    for part in value.parts() {
        let inside = foreign(part);
        found.extend(inside.into_iter().skip(usize::from(called && is_a_part(part))));
    }
    found
}

/// How many of them stand in no other.
fn outermost(value: &Expr) -> usize {
    if is_foreign(value) { 1 } else { value.parts().into_iter().map(outermost).sum() }
}

fn is_foreign(e: &Expr) -> bool {
    matches!(e, Expr::Call { name, .. } if !name.starts_with(' ') && vocabulary::lookup(name).is_none())
}

/// What another library's call holds in one of its own: the values of `c(0, 20, 50)`, the column of
/// `desc(price)`. It is a part of that call, and has no word here.
fn is_a_part(e: &Expr) -> bool {
    matches!(e, Expr::Call { name, .. } if matches!(name.as_str(), "c" | "desc" | "fixed" | "which"))
}

/// What is said of square brackets behind a column.
const BRACKETS: &str = "square brackets take no part of a column here";

/// Several names that the grammar has not: "there is no function called `mean`, `sd` or `n`".
fn none_of_those(names: &[String]) -> String {
    let brackets = names.iter().any(|n| n == SOME_OF).then(|| BRACKETS.to_string());
    let names: Vec<String> = names.iter().filter(|n| *n != SOME_OF).cloned().collect();
    let either = |names: Vec<&str>| {
        let quoted: Vec<String> = names.iter().map(|n| format!("`{n}`")).collect();
        match quoted.split_last() {
            Some((last, [])) => last.clone(),
            Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
            None => String::new(),
        }
    };
    let (methods, functions): (Vec<&str>, Vec<&str>) = names.iter().map(String::as_str).partition(|n| n.starts_with('.'));
    let methods: Vec<&str> = methods.into_iter().map(|m| m.trim_start_matches('.')).collect();
    let said: Vec<String> = [("there is no function called", functions), ("a column has no method called", methods)]
        .into_iter()
        .filter(|(_, names)| !names.is_empty())
        .map(|(start, names)| format!("{start} {}", either(names)))
        .chain(brackets)
        .collect();
    said.join(", and ")
}

/// **The value beside the largest one** (2026-12-26): R's `customer[which.max(price)]`, SQL's
/// `arg_max(customer, price)`, and the row itself, pandas' `price.idxmax()`. It is the first after
/// a `sort`.
fn beside_an_end(name: &str, args: &[Expr], span: Span, schema: &Schema) -> Option<String> {
    let end = |name: &str| match name.trim_start_matches('.') {
        "which.max" | "argmax" | "arg_max" | "max_by" | "idxmax" => Some(true),
        "which.min" | "argmin" | "arg_min" | "min_by" | "idxmin" => Some(false),
        _ => None,
    };
    let (wanted, by, down) = match (name, args) {
        (SOME_OF | "get" | "gather", [wanted, Expr::Call { name, args, .. }]) if args.len() == 1 => (Some(wanted), &args[0], end(name)?),
        // `customer[price == max(price)]`.
        (SOME_OF | "filter", [wanted, Expr::Compare { op: Compare::Is, left, right, .. }]) => match &**right {
            Expr::Call { name, args, .. } if args.first().map(written) == Some(written(left)) => match name.trim_start_matches('.') {
                "max" | "maximum" | "largest" => (Some(wanted), &**left, true),
                "min" | "minimum" | "smallest" => (Some(wanted), &**left, false),
                _ => return None,
            },
            _ => return None,
        },
        (name, [wanted, by]) => (Some(wanted), by, end(name)?),
        (name, [by]) => (None, by, end(name)?),
        _ => return None,
    };
    let Expr::Column(column) = by else { return None };
    let sort = format!("sort [{}]{}", crate::parse::piece(&column.text), if down { " descending" } else { "" });
    let (end, column) = (if down { "largest" } else { "smallest" }, format!("`{}`", written(by)));
    let mut step = read_step()?;
    let Some(wanted) = wanted else {
        let by = read_groups().iter().map(|g| Name { text: g.clone(), span }).collect();
        let take = said(&Step::Take { count: 1, by, last: false, ties: false, span });
        return Some(format!(". The row with the {end} {column} is the first after a `sort`: `then {sort} then {take}`"));
    };
    let first = Expr::Call { name: "first".to_string(), args: vec![wanted.clone()], span };
    if !matches!(step, Step::Summarize { .. } | Step::Add { .. }) || !replace_in_step(&mut step, span, &first) {
        return None;
    }
    let note = the_rest_in_our_words(&mut step, schema);
    Some(format!(". The value beside the {end} {column} is the first after a `sort`: `then {sort} then {}`{note}", said(&step)))
}

/// The other calls of a step whose example is the whole of it, in the grammar's words, and what is
/// to be said of them.
fn the_rest_in_our_words(step: &mut Step, schema: &Schema) -> String {
    let kind: KindOf = &|e| type_of(e, schema).ok();
    let mut note = String::new();
    match step {
        Step::Keep { condition, .. } => in_our_words(condition, &mut note, kind),
        Step::Add { values, .. } | Step::Summarize { values, .. } | Step::FillMissing { values, .. } => {
            values.iter_mut().for_each(|v| in_our_words(&mut v.value, &mut note, kind))
        }
        _ => {}
    }
    note
}

/// The calls that put a column's values into one text, or into one list.
fn puts_together(name: &str) -> bool {
    matches!(
        name,
        "toString" | "str_flatten" | "string_agg" | "group_concat" | "listagg" | "array_agg" | "collect_list" | "list" | "tolist"
            | "to_list" | "implode"
    )
}

/// `paste(unique(customer), collapse = ", ")`: each value once, which is a step before the answer.
fn each_one_once(name: &str, args: &[Expr], by_name: &[(String, Expr)], span: Span) -> Option<String> {
    let pasted = matches!(name, "paste" | "paste0" | "str_c") && by_name.iter().any(|(n, _)| n == "collapse");
    if !(puts_together(name) || pasted) {
        return None;
    }
    let mut value = args.first()?;
    while let Expr::Call { name, args, .. } = value {
        match name.trim_start_matches('.') {
            "sort" | "sorted" if !args.is_empty() => value = &args[0],
            "unique" | "distinct" if args.len() == 1 => {
                let Expr::Column(column) = &args[0] else { return None };
                let between = by_name.iter().find(|(n, _)| n == "collapse").map(|(_, v)| written(v)).or_else(|| args_between(by_name));
                let Some(Step::Summarize { values, by, across, .. }) = read_step() else { return None };
                let [only] = values.as_slice() else { return None };
                if !across.is_empty() || only.value.span() != span {
                    return None;
                }
                let bracketed = |names: Vec<&Name>| names.iter().map(|n| crate::parse::piece(&n.text)).collect::<Vec<_>>().join(", ");
                let kept: Vec<&Name> = by.iter().filter(|b| b.text != column.text).chain([column]).collect();
                let by_what = if by.is_empty() { String::new() } else { format!(" by [{}]", bracketed(by.iter().collect())) };
                return Some(format!(
                    ". Each value once is a step of its own, `drop_duplicates`, and `join_rows` puts them into one text: `then pick [{}] then drop_duplicates then summarize [{}] as join_rows([{}], {}){by_what}`",
                    bracketed(kept),
                    crate::parse::piece(&only.name.text),
                    crate::parse::piece(&column.text),
                    between.unwrap_or_else(|| "\", \"".to_string()),
                ));
            }
            _ => return None,
        }
    }
    None
}

/// What goes between two values, where the call gives it by another name than `collapse`.
fn args_between(by_name: &[(String, Expr)]) -> Option<String> {
    by_name.iter().find(|(n, _)| n == "sep" || n == "separator").map(|(_, v)| written(v))
}

/// **Rows that have another like them** (2026-12-26): `keep(!duplicated(customer))` keeps the first
/// row of each customer, and which rows are repeated is a count of each.
fn rows_like_it(name: &str, args: &[Expr], span: Span, schema: &Schema) -> Option<String> {
    let repeated = match name {
        "duplicated" | "is_duplicated" | "nonunique" => true,
        "is_unique" | "is_first_distinct" => false,
        _ => return None,
    };
    let of: Vec<Name> = args.iter().filter_map(|a| if let Expr::Column(c) = a { Some(c.clone()) } else { None }).collect();
    let mut step = read_step()?;
    if of.is_empty() || of.len() != args.len() {
        return None;
    }
    let once = match &step {
        Step::Keep { condition: Expr::Not { inner, .. }, .. } if repeated && name != "is_duplicated" => inner.span() == span,
        Step::Keep { condition, .. } => name == "is_first_distinct" && condition.span() == span,
        Step::Add { across, .. } if across.is_empty() => false,
        _ => return None,
    };
    if once {
        let groups: Vec<String> = of.iter().map(|n| n.text.clone()).collect();
        let (steps, by_what) = one_row_of_each(&groups, false, schema);
        let each = if let [one] = of.as_slice() { format!("each `[{}]`", crate::parse::piece(&one.text)) } else { "each set of those".to_string() };
        return Some(format!(". To keep the first whole row for {each}{by_what}: `then {steps}`"));
    }
    // In an `add` the count is asked in the one step.
    if let Step::Add { by, .. } = &mut step {
        if !by.is_empty() {
            return None;
        }
        *by = of;
        let op = if repeated { Compare::Greater } else { Compare::Is };
        let rows = Expr::Call { name: "row_count".to_string(), args: Vec::new(), span };
        let asked = Expr::Compare { op, left: Box::new(rows), right: Box::new(Expr::Whole { value: 1, span }), span };
        let note = replace_in_step(&mut step, span, &asked).then(|| the_rest_in_our_words(&mut step, schema))?;
        return Some(format!(". Count the rows of each, and ask about the count: `then {}`{note}", said(&step)));
    }
    let times = free_name("times", schema);
    let count = Named {
        name: Name { text: times.clone(), span },
        value: Expr::Call { name: "row_count".to_string(), args: Vec::new(), span },
    };
    let add = said(&Step::Add { values: vec![count], by: of, across: Vec::new(), span });
    let asked = Expr::Compare {
        op: if repeated { Compare::Greater } else { Compare::Is },
        left: Box::new(Expr::Column(Name { text: times, span })),
        right: Box::new(Expr::Whole { value: 1, span }),
        span,
    };
    if !replace_in_step(&mut step, span, &asked) {
        return None;
    }
    let note = the_rest_in_our_words(&mut step, schema);
    let first = if name == "duplicated" { ". It keeps the first of them too" } else { "" };
    Some(format!(". Count the rows of each, and ask about the count: `then {add} then {}`{first}{note}", said(&step)))
}

/// A name without the dot in front, and one behind `.str`, `.dt` or `.list` as the function it is.
///
/// pandas' and polars' methods of a text and of a date stand behind those three, and a few of their
/// names mean something else there: a text's `len` counts its characters.
fn bare_name(name: &str) -> &str {
    let name = name.trim_start_matches('.');
    let Some((behind @ ("str" | "dt" | "list"), method)) = name.split_once('.') else { return name };
    match (behind, method) {
        ("str", "len" | "len_chars" | "len_bytes") => "nchar",
        ("str", "slice") => "slice_text",
        ("str", "pad") => "str_pad",
        ("str" | "list", "get") => "text_at",
        ("list", "first") => "first_piece",
        ("list", "last") => "last_piece",
        ("str", "cat") => "put_together",
        ("str", "join" | "concat") => "str_flatten",
        ("str", "contains") => "str_contains",
        ("str", "match") => "str_match_start",
        ("str", "fullmatch") => "str_match_whole",
        ("str", "count" | "count_matches") => "str_count",
        ("str", "removeprefix" | "strip_prefix") => "remove_prefix",
        ("str", "removesuffix" | "strip_suffix") => "remove_suffix",
        ("str", "extract" | "extract_all" | "findall") => "str_extract",
        ("str", "to_date") => "as.Date",
        ("str", "to_integer") => "as.integer",
        ("str", "to_decimal") => "as.numeric",
        ("str", "head") => "left",
        ("str", "tail") => "right",
        // pandas counts these from 0, and the grammar's word from 1.
        ("dt", "weekday") => "dayofweek",
        ("dt", "floor" | "truncate" | "to_period") => "floor_date",
        ("dt", "to_string") => "strftime",
        ("dt", "normalize") => "date",
        ("dt", "days" | "total_days") => "days_of",
        _ => method,
    }
}

/// What the grammar has for a method behind `.str`, `.dt` or `.list` that has no word of its own:
/// the words of that kind, where the list of every function would hide them.
pub(crate) fn words_behind(name: &str) -> Option<&'static str> {
    match name.trim_start_matches('.').split_once('.')?.0 {
        "str" => Some(
            "For a text the grammar has: lower, upper, trim, replace_text, split_text, join_text, characters, first_characters, \
             last_characters, characters_from, digits_of, to_number, to_date and to_datetime, and the questions starts_with, \
             ends_with and contains",
        ),
        "dt" => Some("For a date the grammar has: year, month, day, weekday, hour, days_between, days_after, to_date, to_datetime and to_text"),
        "list" => Some("A cell holds one value here, and no list. `split_text` takes one piece of a text, and `join_rows` puts the values of several rows into one"),
        _ => None,
    }
}

/// A method's name as the function it is. pandas' `price.div(2)` divides, and Julia's
/// `div(price, 2)` drops what is left over.
fn of_a_method(name: &str) -> &str {
    if name.contains('.') {
        return bare_name(name);
    }
    match name {
        "add" => "plus",
        "sub" => "minus",
        "mul" => "times",
        "div" | "truediv" => "over_it",
        "where" => "kept_where",
        "size" | "len" | "length" => "how_many",
        other => other,
    }
}

/// dplyr's `if_any` and `if_all`, which R's binding hands on with the question that chooses
/// the columns and the one asked of each value both in the grammar's words.
fn many_columns(name: &str, args: &[Expr], span: Span, schema: &Schema) -> Option<String> {
    let every = match name {
        "if_any" => false,
        "if_all" => true,
        _ => return None,
    };
    let [selector, test] = args else { return None };
    let asked = Expr::Quantified { every, selector: Box::new(selector.clone()), test: Box::new(test.clone()), span };
    let word = format!("; the grammar's word for it is `{}`", quantifier_word(every));
    let mut step = read_step()?;
    let whole = |value: &Expr| value.span() == span;
    let alone = match &step {
        Step::Keep { condition, .. } => whole(condition),
        _ => false,
    };
    if alone || !replace_in_step(&mut step, span, &asked) {
        return Some(format!("{word}: `{}`", written(&asked)));
    }
    let refusal = match &step {
        Step::Keep { condition, .. } => quantifier_in_keep(condition, schema)?,
        Step::Add { values, .. } | Step::Summarize { values, .. } | Step::FillMissing { values, .. } => {
            let value = values.iter().map(|v| &v.value).find(|v| v.span().to(span) == v.span())?;
            quantifier_outside_keep(value, &asked, schema)
        }
        _ => return None,
    };
    Some(format!("{word}. {}", refusal.message))
}

/// Which way a value goes into the holes beside it.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    Down,
    Up,
    DownThenUp,
    UpThenDown,
}

/// The way another library's call fills a hole from the rows beside it, where it does:
/// `ffill`, polars' `fill_null(strategy = "backward")`, tidyr's `.direction = "up"`.
fn way_filled(name: &str, by_name: &[(String, Expr)]) -> Option<Way> {
    let told = |wanted: &[&str]| by_name.iter().find(|(n, _)| wanted.contains(&n.as_str())).map(|(_, v)| v);
    let way = match told(&["method", "strategy", "direction"]) {
        Some(Expr::Text { value, .. }) => value.as_str(),
        _ => "",
    };
    Some(match (name, way) {
        ("na.locf", _) if matches!(told(&["fromLast"]), Some(Expr::Truth { value: true, .. })) => Way::Up,
        ("ffill" | "pad" | "forward_fill" | "na.locf", _) => Way::Down,
        ("bfill" | "backfill" | "backward_fill", _) => Way::Up,
        ("fill" | "fillna" | "fill_null", "ffill" | "pad" | "forward" | "down") => Way::Down,
        ("fill" | "fillna" | "fill_null", "bfill" | "backfill" | "backward" | "up") => Way::Up,
        ("fill", "downup") => Way::DownThenUp,
        ("fill", "updown") => Way::UpThenDown,
        _ => return None,
    })
}

/// **A value carried into the holes after it, or before it, in whole steps** (2026-12-26).
/// `latest` is the grammar's word and it goes down, so going up is the same word with the
/// rows sorted the other way. A reader who asked tidyr for `.direction = "up"` was shown
/// the steps for `down`.
fn carried_along(name: &str, by_name: &[(String, Expr)], span: Span, schema: &Schema) -> Option<String> {
    let way = way_filled(name, by_name)?;
    let step = read_step()?;
    let (values, fills) = match &step {
        Step::Add { values, across, .. } if across.is_empty() => (values, false),
        Step::FillMissing { values, .. } => (values, true),
        _ => return None,
    };
    if !values.iter().any(|v| v.value.span() == span) {
        return None;
    }
    // Each value that asks for the same goes into the one `add`, and the rest stay where they are.
    let (mut carried, mut others) = (Vec::new(), Vec::new());
    for v in values {
        let asked = match &v.value {
            Expr::Call { name, args, .. } => {
                let name = name.trim_start_matches('.');
                let (ordered, by_name) = in_their_order(name, args);
                ordered.into_iter().next().filter(|_| way_filled(name, &by_name) == Some(way))
            }
            _ => None,
        };
        match asked {
            Some(Expr::Column(c)) if !fills || c.text == v.name.text => {
                let latest = Expr::Call { name: "latest".to_string(), args: vec![Expr::Column(c)], span };
                carried.push(Named { name: v.name.clone(), value: latest });
            }
            _ => others.push(v.clone()),
        }
    }
    if carried.is_empty() {
        return None;
    }
    let by = read_groups().iter().map(|g| Name { text: g.clone(), span }).collect::<Vec<_>>();
    let mut steps = Vec::new();
    if !others.is_empty() {
        steps.push(said(&match &step {
            Step::Add { by, .. } => Step::Add { values: others, by: by.clone(), across: Vec::new(), span },
            _ => Step::FillMissing { values: others, span },
        }));
    }
    let add = said(&Step::Add { values: carried, by, across: Vec::new(), span });
    let (sort, by_what) = a_sort(false, schema);
    let (back, _) = a_sort(true, schema);
    let in_order = rows_in_order();
    let first = if in_order { Vec::new() } else { vec![sort.clone()] };
    steps.extend(match way {
        Way::Down => [first, vec![add]].concat(),
        Way::Up => vec![back, add],
        Way::DownThenUp => [first, vec![add.clone(), back, add]].concat(),
        Way::UpThenDown => vec![back, add.clone(), sort, add],
    });
    let example = steps.join(" then ");
    let limit = if by_name.iter().any(|(n, _)| n == "limit") {
        ". The example leaves out `limit`, because `latest` takes nothing like it"
    } else {
        ""
    };
    let after = match way {
        Way::Down if in_order => String::new(),
        Way::Down => format!(", after a `sort`{}", by_what.trim_start_matches(',')),
        _ => by_what.to_string(),
    };
    let own_row = name == "fill" && fills;
    let says = match way {
        Way::Down if own_row => "To carry the last value down, `latest` does it in `add`",
        Way::Down => "; the grammar's word for it is `latest`, which carries the last value down",
        Way::Up if own_row => "To carry the next value up, sort the other way and carry it down with `latest`",
        Way::Up => ". `latest` carries the last value down, so sort the other way first",
        _ if own_row => "To carry a value both ways, use `latest` twice, once with the rows sorted each way",
        _ => ". `latest` carries the last value down, so use it twice, once with the rows sorted each way",
    };
    let start = if own_row { "=`fill_missing` fills each hole from its own row. " } else { "" };
    Some(format!("{start}{says}{after}: `then {example}`{limit}"))
}

/// `add [price] as fillna([price], 0)`: the grammar has a verb that fills a column's holes.
fn holes_filled(name: &str, args: &[Expr], by_name: &[(String, Expr)], span: Span) -> Option<String> {
    let [Expr::Column(filled), with] = args else { return None };
    if !matches!(name, "fillna" | "fill_null" | "fill_nan" | "replace_na") || !by_name.is_empty() {
        return None;
    }
    let plain = matches!(with, Expr::Text { .. } | Expr::Column(_)) || with.written_number().is_some();
    match read_step() {
        Some(Step::Add { values, by, across, .. }) if plain && by.is_empty() && across.is_empty() => match values.as_slice() {
            [one] if one.name.text == filled.text && one.value.span() == span => {
                let fill = Step::FillMissing { values: vec![Named { name: one.name.clone(), value: with.clone() }], span };
                Some(format!("; the grammar has a verb for it, `fill_missing`: `then {}`", said(&fill)))
            }
            _ => None,
        },
        _ => None,
    }
}

/// `between(1, 5, inclusive = "left")`: a question that leaves one of its ends out, or both.
fn one_end_out(name: &str, args: &[Expr], by_name: &[(String, Expr)], span: Span) -> Option<String> {
    let ([value, low, high], "between" | "is_between") = (args, name) else { return None };
    let ends = by_name.iter().find_map(|(n, v)| match v {
        Expr::Text { value, .. } if n == "inclusive" || n == "closed" => Some(value.as_str()),
        _ => None,
    })?;
    let (from, to) = match ends {
        "left" => (Compare::GreaterOrEqual, Compare::Less),
        "right" => (Compare::Greater, Compare::LessOrEqual),
        "neither" | "none" => (Compare::Greater, Compare::Less),
        _ => return None,
    };
    let ask = |op, end: &Expr| Box::new(Expr::Compare { op, left: Box::new(value.clone()), right: Box::new(end.clone()), span });
    let both = Expr::Logic { op: Logic::And, left: ask(from, low), right: ask(to, high), span };
    Some(format!(". The grammar's `between` takes in both of its ends, so each end is a question of its own here: `{}`", in_its_place(span, &both)))
}

/// R's `ave(price, customer)`, pandas' `price.groupby(customer).sum()` and its `.transform("sum")`, as
/// the value and then its group, the order of polars' `price.sum().over(customer)`.
fn in_its_group(name: &str, args: &[Expr], by_name: &[(String, Expr)], span: Span) -> Option<Vec<Expr>> {
    let answer = |word: &str, of: &Expr, rest: &[Expr]| Expr::Call {
        name: word.to_string(),
        args: std::iter::once(of).chain(rest).cloned().collect(),
        span,
    };
    let (value, groups) = match (name, args) {
        ("ave", [value, groups @ ..]) => {
            let word = match by_name.iter().find(|(n, _)| n == "FUN") {
                None => "mean",
                Some((_, Expr::Column(word))) => word.text.as_str(),
                _ => return None,
            };
            (answer(word, value, &[]), groups)
        }
        (_, [Expr::Call { name: grouped, args: of, .. }, rest @ ..]) if matches!(grouped.as_str(), ".groupby" | ".group_by") => {
            let (value, groups) = of.split_first()?;
            match (name, rest) {
                ("transform" | "agg" | "aggregate", [Expr::Text { value: word, .. }]) => (answer(word, value, &[]), groups),
                ("transform" | "agg" | "aggregate", _) => return None,
                _ => (answer(name, value, rest), groups),
            }
        }
        _ => return None,
    };
    (!groups.is_empty()).then(|| std::iter::once(value).chain(groups.iter().cloned()).collect())
}

/// pandas' `price.agg(["mean", "max"])`: each answer is a column with a name of its own.
fn each_its_own(name: &str, args: &[Expr], kind: KindOf) -> Option<String> {
    let ("agg" | "aggregate", [value, Expr::Call { name: list, args: words, .. }]) = (name, args) else { return None };
    if list != "c" || words.is_empty() {
        return None;
    }
    let mut said = Vec::new();
    for word in words {
        let Expr::Text { value: word, .. } = word else { return None };
        let answer = in_gods_words(word, std::slice::from_ref(value), kind)?.example;
        said.push(format!("[{}] as {answer}", crate::parse::piece(&name_for(&crate::parse::value_in(&answer)?))));
    }
    let groups = read_groups();
    let by = if groups.is_empty() { String::new() } else { format!(" by [{}]", bracketed(&groups)) };
    Some(format!(". Each answer is a column with a name of its own: `then summarize {}{by}`", said.join(", ")))
}

/// dplyr's `nth(price, 2)`: a row is found by its number in the order it stands in.
fn a_later_row(name: &str, args: &[Expr], schema: &Schema) -> Option<String> {
    let at = args.get(1).and_then(Expr::written_whole).filter(|at| *at > 1 && name == "nth")?;
    let groups = read_groups();
    let by = if groups.is_empty() { String::new() } else { format!(" by [{}]", bracketed(&groups)) };
    let (sort, by_what) = a_sort(false, schema);
    let (first, by_what) = if rows_in_order() { (String::new(), "") } else { (format!("then {sort} "), by_what) };
    let place = crate::parse::piece(&free_name("place", schema));
    Some(format!(
        ". A row is found by its number in the order it stands in{by_what}: `{first}then add [{place}] as row_number(){by} then keep where [{place}] is {at}`"
    ))
}

/// Names of columns as the text form lists them.
fn bracketed(names: &[String]) -> String {
    names.iter().map(|n| crate::parse::piece(n)).collect::<Vec<_>>().join(", ")
}

/// polars' `over("region")`: the group goes in the verb, after its values.
fn over_groups(name: &str, args: &[Expr], by_name: &[(String, Expr)], span: Span, schema: &Schema) -> Option<String> {
    let kind: KindOf = &|e| type_of(e, schema).ok();
    let grouped = in_its_group(name, args, by_name, span);
    if name != "over" && grouped.is_none() {
        return None;
    }
    let args = grouped.unwrap_or_else(|| args.to_vec());
    let (value, groups) = args.split_first()?;
    let mut names = Vec::new();
    for group in groups {
        let several = match group {
            Expr::Call { name, args, .. } if name == "c" => args.as_slice(),
            one => std::slice::from_ref(one),
        };
        for one in several {
            names.push(match one {
                Expr::Column(c) => c.clone(),
                Expr::Text { value, .. } => Name { text: value.clone(), span },
                _ => return None,
            });
        }
    }
    let mut step = read_step()?;
    let (mut value, mut note) = (value.clone(), String::new());
    in_our_words(&mut value, &mut note, kind);
    if names.is_empty() || !replace_in_step(&mut step, span, &value) {
        return None;
    }
    match &mut step {
        Step::Add { by, .. } | Step::Summarize { by, .. } if by.is_empty() => *by = names,
        _ => return None,
    }
    if let Some((_, order)) = by_name.iter().find(|(n, _)| n == "order_by") {
        let order = match order {
            Expr::Text { value, .. } => format!("[{}]", crate::parse::piece(value)),
            other => written(other),
        };
        return Some(format!(". The group goes in the verb, after its values: `then sort {order} then {}`{note}", said(&step)));
    }
    // `price.shift(1).over("customer")` reads the rows in their order, so the example has a `sort`.
    let groups: Vec<String> = match &step {
        Step::Add { by, .. } | Step::Summarize { by, .. } => by.iter().map(|n| n.text.clone()).collect(),
        _ => Vec::new(),
    };
    let (example, sorting) = after_a_sort(&[step], &groups, schema);
    Some(format!(". The group goes in the verb, after its values{sorting}: `{example}`{note}"))
}

/// A value with each call of another library's in the grammar's words, `average([price])` for
/// `mean([price])`, and what is to be said of it. Its parts stand where the example has them, so
/// each can be told from the others, and nowhere in the reader's sentence.
pub(crate) fn in_words_of_ours(value: &Expr, schema: &Schema) -> Option<(Expr, String)> {
    let kind: KindOf = &|e| type_of(e, schema).ok();
    let (mut ours, mut note) = (value.clone(), String::new());
    in_our_words(&mut ours, &mut note, kind);
    Some((crate::parse::value_in(&written(&ours))?, note))
}

/// Whether a call of another library's is left anywhere in a value.
pub(crate) fn holds_theirs(value: &Expr) -> bool {
    outermost(value) > 0
}

/// Each call of another library's inside a value put into the grammar's words, and what is to
/// be said of each.
///
/// **It is the value that changes and not its text** (2026-12-26). A call was looked for as text in
/// the example, and `mean([price], na.rm = yes) * 100` writes it another way than it stands alone, so
/// `round(mean(price, na.rm = TRUE) * 100, 1)` was told `round_to(mean([price],  na.rm(yes)) * 100, 1)`.
fn in_our_words(e: &mut Expr, note: &mut String, kind: KindOf) {
    // `[day] + days(30)` is one call here, `days_after([day], 30)`.
    let dated = match &*e {
        Expr::Arithmetic { op, left, right, .. } => days_from(left, *op, right).and_then(|(_, example)| crate::parse::value_in(&example)),
        _ => None,
    };
    if let Some(dated) = dated {
        *e = dated;
    }
    if let (true, Expr::Call { name, args, .. }) = (is_foreign(e), &*e) {
        if let Some(told) = in_gods_words(name, args, kind) {
            if let Some(ours) = crate::parse::value_in(&told.example) {
                if !note.contains(&told.note) {
                    note.push_str(&told.note);
                }
                *e = ours;
                return;
            }
        }
    }
    for part in e.children_mut() {
        in_our_words(part, note, kind);
    }
}

/// **Several questions given to `any` or `all`, or one asked of all the rows**, and the
/// choice of columns that `where` makes, standing where a `keep` asks its question.
fn question_of_many(name: &str, args: &[Expr], span: Span, schema: &Schema) -> Option<String> {
    let every = match name {
        "any" => false,
        "every" | "all" => true,
        "where" => return chosen_by_name(args),
        _ => return None,
    };
    let args: Vec<&Expr> = args.iter().filter(|a| !matches!(a, Expr::Call { name, .. } if name.starts_with(GIVEN_BY_NAME))).collect();
    // `any(name starts with "q", value > 4)`: the grammar's own word, with a comma for its `as`.
    if let [selector, test] = args.as_slice() {
        if names_columns(selector) {
            return Some(format!("`{name}` puts its question after `as`: `{name} {} as {}`", written(selector), written(test)));
        }
    }
    let question = |e: &&Expr| {
        matches!(
            e,
            Expr::Compare { .. } | Expr::Logic { .. } | Expr::Not { .. } | Expr::IsMissing { .. } | Expr::In { .. } | Expr::TextTest { .. }
        )
    };
    if args.is_empty() || !args.iter().all(question) {
        return None;
    }
    let (op, word) = if every { (Logic::And, "and") } else { (Logic::Or, "or") };
    let joined = args.iter().skip(1).fold(args[0].clone(), |left, right| Expr::Logic {
        op,
        left: Box::new(left),
        right: Box::new((*right).clone()),
        span,
    });
    let step = read_step();
    let groups = read_groups();
    let of_a_group = matches!(step, Some(Step::Summarize { .. })) || !groups.is_empty();
    if args.len() > 1 && !of_a_group {
        return Some(format!("`{name}` is not needed here. Questions are joined with `{word}`: `{}`", in_its_place(span, &joined)));
    }
    if matches!(step, Some(Step::Keep { .. })) && !of_a_group {
        return Some(format!("a `keep` asks its question of each row by itself, so `{name}` is not needed here: `{}`", in_its_place(span, &joined)));
    }
    // One question of all the rows in a group: how many of them answer it, or do not.
    // Each part has a place of its own, which no sentence reaches, because a part is
    // found by its place when the count is made a column first.
    let made = |at: usize| Span::new(usize::MAX - at, 0);
    let call = |name: &str, at: usize, inside: Expr| Expr::Call { name: name.to_string(), args: vec![inside], span: made(at) };
    let counted = Expr::Compare {
        op: if every { Compare::Is } else { Compare::Greater },
        left: Box::new(call("total", 1, call("to_number", 2, if every { turned(joined) } else { joined }))),
        right: Box::new(Expr::Whole { value: 0, span: made(3) }),
        span,
    };
    let which = if every { "how many rows do not answer it" } else { "how many rows answer it" };
    let example = step
        .filter(|step| matches!(step, Step::Keep { .. }))
        .and_then(|mut step| replace_in_step(&mut step, span, &counted).then_some(step))
        .and_then(|step| apart(&step, &groups, schema))
        .map_or_else(|| in_its_place(span, &counted), |(steps, _)| steps);
    Some(format!("`{name}` asks one question of all the rows in a group, and the grammar counts {which}: `{example}`"))
}

/// A question the other way round: `[price] > 35` as `[price] <= 35`.
fn turned(question: Expr) -> Expr {
    match question {
        Expr::Compare { op, left, right, span } => {
            let op = match op {
                Compare::Is => Compare::IsNot,
                Compare::IsNot => Compare::Is,
                Compare::Less => Compare::GreaterOrEqual,
                Compare::LessOrEqual => Compare::Greater,
                Compare::Greater => Compare::LessOrEqual,
                Compare::GreaterOrEqual => Compare::Less,
            };
            Expr::Compare { op, left, right, span }
        }
        Expr::IsMissing { inner, negated, span } => Expr::IsMissing { inner, negated: !negated, span },
        Expr::Not { inner, .. } => *inner,
        other => {
            let span = other.span();
            Expr::Not { inner: Box::new(other), span }
        }
    }
}

/// What takes the place of the part at `span`, with the question around it where there is
/// one: `any(a, b) and c` is `(a or b) and c`, and `a or b` alone would take the `and`
/// into its second half.
fn in_its_place(span: Span, with: &Expr) -> String {
    let mut around = None;
    if let Some(mut step) = read_step() {
        let values: Vec<Expr> = match &step {
            Step::Keep { condition, .. } => vec![condition.clone()],
            Step::Add { values, .. } | Step::Summarize { values, .. } | Step::FillMissing { values, .. } => {
                values.iter().map(|v| v.value.clone()).collect()
            }
            _ => Vec::new(),
        };
        for value in values {
            value.walk(&mut |e| {
                let holds = e.span() != span && e.span().to(span) == e.span();
                if around.is_none() && holds && matches!(e, Expr::Logic { .. } | Expr::Not { .. }) {
                    around = Some(e.span());
                }
            });
        }
        if let Some(whole) = around {
            if replace_in_step(&mut step, span, with) {
                let mut found = None;
                let values: Vec<&Expr> = match &step {
                    Step::Keep { condition, .. } => vec![condition],
                    Step::Add { values, .. } | Step::Summarize { values, .. } | Step::FillMissing { values, .. } => {
                        values.iter().map(|v| &v.value).collect()
                    }
                    _ => Vec::new(),
                };
                for value in values {
                    value.walk(&mut |e| {
                        if found.is_none() && e.span() == whole && matches!(e, Expr::Logic { .. } | Expr::Not { .. }) {
                            found = Some(written(e));
                        }
                    });
                }
                if let Some(found) = found {
                    return found;
                }
            }
        }
    }
    written(with)
}

/// Whether a question asks about a column's name or its kind, whichever way the reader
/// wrote the word.
fn names_columns(e: &Expr) -> bool {
    let mut asks = false;
    e.walk(&mut |inner| asks |= matches!(inner, Expr::ColumnName { .. } | Expr::ColumnKind { .. }));
    asks
}

/// `keep(where(starts_with(name, "q"), value > 4))`: `where` chooses columns, and a `keep`
/// says of the ones it chose whether one is enough. In R the three words arrive as columns.
fn chosen_by_name(args: &[Expr]) -> Option<String> {
    let [selector, test] = args else { return None };
    let word = |e: &Expr| match e {
        Expr::Column(c) if c.text == "name" => Some("name"),
        Expr::Column(c) if c.text == "kind" => Some("kind"),
        Expr::Column(c) if c.text == "value" => Some("value"),
        _ => None,
    };
    let mut about = names_columns(selector);
    selector.walk(&mut |e| about |= matches!(word(e), Some("name" | "kind")));
    if !about {
        return None;
    }
    let bare = |e: &Expr| ["name", "kind", "value"].iter().fold(written(e), |said, w| said.replace(&format!("[{w}]"), w));
    Some(format!(
        "`where` chooses columns, and a `keep` also says whether one of them is enough or every one has to answer: `any {} as {}`",
        bare(selector),
        bare(test)
    ))
}

/// What another library calls the arguments of a function, in its order.
fn their_names(name: &str) -> &'static [&'static str] {
    match name {
        "lag" | "lead" | "shift" => &["x", "n", "default", "order_by"],
        "diff" | "pct_change" => &["x", "n"],
        "between" | "is_between" => &["x", "low", "high"],
        "fillna" | "fill_null" | "fill_nan" => &["x", "value"],
        "replace_na" => &["x", "replace"],
        "near" => &["x", "y"],
        "ntile" | "str_trunc" | "zfill" | "text_at" | "nlargest" | "nsmallest" | "top_k" | "bottom_k" | "nth" => &["x", "n"],
        "str_pad" => &["string", "width", "side", "pad"],
        "rjust" | "ljust" | "pad_start" | "pad_end" | "lpad" | "rpad" => &["x", "width", "pad"],
        "str_count" | "str_extract" | "str_extract_all" | "str_match" | "str_match_all" => &["string", "pattern"],
        "slice_text" => &["x", "start", "stop"],
        "make_date" => &["year", "month", "day"],
        "formatC" => &["x", "width"],
        "ave" | "switch" | "sprintf" | "put_together" => &[],
        "clip" | "clamp" => &["x", "lower", "upper"],
        "log" => &["x", "base"],
        "strip" | "str_strip" | "strip_chars" => &["x", "characters"],
        "astype" | "cast" => &["x", "dtype"],
        "round" | "signif" => &["x", "digits"],
        "substr" | "SubString" => &["x", "start", "stop"],
        "substring" => &["text", "first", "last"],
        "str_sub" => &["string", "start", "end"],
        "grepl" => &["pattern", "x", "ignore.case", "perl", "fixed"],
        "gsub" | "sub" => &["pattern", "replacement", "x"],
        "str_replace" | "str_replace_all" => &["string", "pattern", "replacement"],
        "str_detect" | "str_starts" | "str_ends" => &["string", "pattern", "negate"],
        "str_contains" | "str_match_start" | "str_match_whole" => &["x", "pattern", "case"],
        "str_split" | "str_split_fixed" => &["string", "pattern", "n"],
        "str_split_i" => &["string", "pattern", "i"],
        "strsplit" => &["x", "split"],
        "quantile" => &["x", "probs"],
        "rowMeans" | "rowSums" => &["x"],
        "difftime" => &["time1", "time2"],
        "ifelse" => &["test", "yes", "no"],
        "if_else" => &["condition", "true", "false", "missing"],
        "cut" => &["x", "breaks", "labels"],
        "na_if" => &["x", "y"],
        "mean" => &["x", "trim"],
        "weighted.mean" => &["x", "w"],
        "as.Date" | "as_date" | "as.POSIXct" | "as.POSIXlt" | "strptime" | "format" | "strftime" => &["x", "format"],
        "floor_date" => &["x", "unit"],
        // Every name comes after the values these join.
        "paste" | "paste0" | "str_c" | "recode" | "case_match" | "recode_values" | "replace_values" => &[],
        "rolling" => &["x", "window"],
        "str_remove" | "str_remove_all" => &["string", "pattern"],
        "str_flatten" => &["x", "collapse"],
        _ => &["x"],
    }
}

/// What the parser puts in front of the name of an argument given by name, `default = 0`,
/// which it hands on as a call of that name.
pub(crate) const GIVEN_BY_NAME: &str = " ";

/// One name for an argument that the libraries call by several.
fn same_argument(name: &str) -> &str {
    match name {
        "periods" | "lag" | "k" => "n",
        "pat" => "pattern",
        "fillchar" | "fill_char" => "pad",
        "length" => "width",
        "fill_value" | "fill" => "default",
        "decimals" | "ndigits" => "digits",
        "q" | "quantile" => "probs",
        "lower_bound" | "a_min" | "min" => "lower",
        "upper_bound" | "a_max" | "max" => "upper",
        "left" => "low",
        "right" => "high",
        other => other,
    }
}

/// The names that change nothing in what the grammar's word answers: it passes over a
/// missing value without being told.
const CHANGES_NOTHING: &[&str] = &["na.rm", "skipna", "axis", "numeric_only", "fixed", "useBytes", "names", "quiet", "tz"];

/// `skipna = False` asks for what the grammar's words do not do, and `skipna = True` for
/// what they do anyway.
fn changes_nothing(name: &str, value: &Expr) -> bool {
    // The grammar's `between` takes in both of its ends.
    (matches!(name, "inclusive" | "closed") && matches!(value, Expr::Text { value, .. } if value == "both"))
        || CHANGES_NOTHING.contains(&name) && !(name == "skipna" && matches!(value, Expr::Truth { value: false, .. }))
}

/// A call's arguments in the order that the other library takes them, and the ones it
/// gives by name alone.
fn in_their_order(name: &str, args: &[Expr]) -> (Vec<Expr>, Vec<(String, Expr)>) {
    let places = their_names(name);
    let mut slots: Vec<Option<Expr>> = vec![None; places.len()];
    let mut by_name = Vec::new();
    let mut rest = Vec::new();
    for arg in args {
        match arg {
            Expr::Call { name: called, args: given, .. } if called.starts_with(GIVEN_BY_NAME) => {
                // dplyr puts a dot in front of its own: `.default`.
                let called = called.trim_start_matches(GIVEN_BY_NAME).trim_start_matches('.');
                match places.iter().position(|p| *p == same_argument(called) || *p == called) {
                    Some(at) => slots[at] = Some(given[0].clone()),
                    None => by_name.push((called.to_string(), given[0].clone())),
                }
            }
            other => rest.push(other.clone()),
        }
    }
    let mut rest = rest.into_iter();
    for slot in slots.iter_mut().filter(|slot| slot.is_none()) {
        *slot = rest.next();
    }
    let mut ordered = Vec::new();
    let last = slots.iter().rposition(Option::is_some);
    let mut open = false;
    for (at, slot) in slots.into_iter().enumerate() {
        match slot {
            Some(value) if !open => ordered.push(value),
            Some(value) => by_name.push((places[at].to_string(), value)),
            // One row back, or from the first character, where the reader wrote neither.
            None if matches!(places[at], "n" | "start") && last > Some(at) => {
                ordered.push(Expr::Whole { value: 1, span: Span::new(0, 0) })
            }
            None => open = true,
        }
    }
    ordered.extend(rest);
    (ordered, by_name)
}

/// [`the_word`], with every other library's name inside the call told too, and what the
/// example leaves out named after it.
///
/// `round(mean(revenue, na.rm = TRUE), 2)` is the most usual summary line an R reader
/// writes. Told `round_to(mean([revenue]), 2)`, they were refused a second time.
fn in_gods_words(name: &str, args: &[Expr], kind: KindOf) -> Option<Told> {
    let name = name.strip_prefix('.').map_or(name, of_a_method);
    let (mut args, mut by_name) = in_their_order(name, args);
    // pandas' `price.rolling(7).mean()`: the window goes round the answer here.
    if let Some(Expr::Call { name: window, args: of, .. }) = args.first() {
        if let (".rolling", (of, _)) = (window.as_str(), in_their_order("rolling", of)) {
            let [value, rows, ..] = of.as_slice() else { return None };
            let answer = in_gods_words(name, std::slice::from_ref(value), kind)?;
            return Some(Told::word("rolling", format!("rolling({}, {})", answer.example, written(rows)), 1).saying(answer.note));
        }
        // And `price.expanding().mean()`, every row so far.
        if window == ".expanding" {
            let so_far = match name { "sum" => "cumsum", "mean" => "cummean", "count" => "cum_count", _ => return None };
            return in_gods_words(so_far, of, kind);
        }
    }
    let of_some = matches!(args.first(), Some(Expr::Call { name, .. }) if matches!(name.as_str(), SOME_OF | ".filter"));
    let mut inner = String::new();
    for arg in args.iter_mut().chain(by_name.iter_mut().map(|(_, value)| value)) {
        in_our_words(arg, &mut inner, kind);
    }
    // R's, pandas' and polars' `sum` of no rows is 0, and a `total` of none is missing.
    if let (true, "sum", Some(Expr::When { otherwise, .. })) = (of_some, name, args.first_mut()) {
        otherwise.get_or_insert_with(|| Box::new(Expr::Whole { value: 0, span: Span::new(0, 0) }));
    }
    let mut told = the_word(name, &args, &mut by_name, kind)?;
    if !told.note.contains(&inner) {
        told.note.push_str(&inner);
    }
    let left: Vec<String> = args
        .iter()
        .skip(told.holds)
        .filter(|a| !matches!(a, Expr::Truth { .. }))
        .map(written)
        .chain(by_name.into_iter().filter(|(n, v)| !changes_nothing(n, v)).map(|(n, _)| n))
        .map(|one| format!("`{one}`"))
        .collect();
    if !left.is_empty() {
        let takes = match told.word {
            Some(word) => format!("`{word}` takes nothing like it"),
            None => "the grammar has nothing like it".to_string(),
        };
        told.note.push_str(&format!(". The example leaves out {}, because {takes}", left.join(" and ")));
    }
    Some(told)
}

/// A value as part of a sum or a comparison.
fn part(e: &Expr) -> String {
    match e {
        Expr::Arithmetic { .. } => format!("({})", written(e)),
        _ => written(e),
    }
}

/// A value as it stands in front of `is missing`: a question is in parentheses there, or the words
/// after it would belong to its last part.
fn in_front_of_is(e: &Expr) -> String {
    match e {
        Expr::Column(_) | Expr::Call { .. } => written(e),
        _ => format!("({})", written(e)),
    }
}

/// An argument given by name, taken off the list.
fn taken(by_name: &mut Vec<(String, Expr)>, name: &str) -> Option<Expr> {
    let at = by_name.iter().position(|(n, _)| n == name)?;
    Some(by_name.remove(at).1)
}

/// The grammar's word for one call, its arguments in their library's order.
fn the_word(name: &str, args: &[Expr], by_name: &mut Vec<(String, Expr)>, kind: KindOf) -> Option<Told> {
    // numpy's, Python's `math`'s and pandas' spellings are the bare name's. Behind a
    // prefix a name can be one of the grammar's own words, `np.log` or `np.median`.
    let bare = ["np.", "numpy.", "math.", "pd."].iter().find_map(|p| name.strip_prefix(p)).unwrap_or(name);
    let numpy = name.starts_with("np.") || name.starts_with("numpy.");
    let x = args.first().map(written).unwrap_or_else(|| "[x]".to_string());
    let inside = args.first().map(part).unwrap_or_else(|| "[x]".to_string());
    let one = |word: &'static str| Told::word(word, format!("{word}({x})"), 1);
    // R's, pandas' and polars' `sum` of a question counts the rows that answer it, and
    // `mean` says what share they are. A yes is 1 there without being asked.
    let of_numbers = |word: &'static str| match args.first().map(kind) {
        Some(Some(Type::Truth)) => Told::word(word, format!("{word}(to_number({x}))"), 1),
        _ => Told::word(word, format!("{word}({x})"), 1),
    };
    let whole = |at: usize| args.get(at).and_then(Expr::written_whole);
    let number = |at: usize| args.get(at).and_then(Expr::written_number);
    let text = |at: usize| match args.get(at) {
        Some(Expr::Text { value, .. }) => Some(value.as_str()),
        _ => None,
    };
    // **A number the grammar takes written out is the reader's own where they wrote one**,
    // and the pattern's where they did not: `round(x, 1)` was shown `round_to(x, 2)`.
    let with = |word: &'static str, theirs: Option<String>, pattern: &str| match (theirs, args.get(1)) {
        (Some(value), _) => Told::word(word, format!("{word}({x}, {value})"), 2),
        (None, None) => Told::word(word, format!("{word}({x}, {pattern})"), 1),
        (None, Some(other)) => Told::word(word, format!("{word}({x}, {pattern})"), 2)
            .saying(format!(". The number there is written out, so `{}` cannot stand in its place", written(other))),
    };
    let count = |at: usize| whole(at).filter(|n| *n >= 0).map(|n| n.to_string());

    // numpy's deviation is the population's, where R's `sd`, pandas' `.std()` and the
    // grammar's word take the sample's, so the example answers a little more than numpy did.
    let population = match taken(by_name, "ddof").as_ref().and_then(Expr::written_whole) {
        Some(1) => "",
        Some(0) => ". It is the sample's, and `ddof = 0` asks for the population's, which is a little smaller",
        _ if numpy => ". It is the sample deviation, as R's `sd` and pandas' `.std()` are; numpy's is the population's, a little smaller",
        _ => "",
    };

    let not_text = ". It is a number, where yours is a text";
    // The words that count days take a date, and a time is made one first.
    let day_of = |e: &Expr| match kind(e) {
        Some(Type::Timestamp) => format!("to_date({})", written(e)),
        _ => written(e),
    };
    let date = args.first().map(day_of).unwrap_or_else(|| "[x]".to_string());

    Some(match bare {
        // -- one word for one -----------------------------------------------------------
        // numpy's `nan` forms skip the holes, as every aggregate here does.
        "mean" | "avg" | "nanmean" => of_numbers("average"),
        "average" | "weighted.mean" | "weighted_mean" => match args {
            // A row with no value carries no weight, as every aggregate here skips it.
            [value, weight] => Told::word(
                "total",
                format!("total({} * {}) / total(when({} is not missing, {}))", part(value), part(weight), part(value), written(weight)),
                2,
            ),
            _ => one("average"),
        },
        "sum" | "nansum" => of_numbers("total"),
        "min" | "amin" | "nanmin" | "minimum" => one("smallest"),
        "max" | "amax" | "nanmax" | "maximum" => one("largest"),
        "median" | "nanmedian" => one("median"),
        "sd" | "std" | "stddev" | "stddev_samp" | "nanstd" => one("standard_deviation").saying(population),
        "cumsum" | "cum_sum" | "nancumsum" => of_numbers("running_total"),
        "cum_count" => Told::word("running_total", format!("running_total(to_number({inside} is not missing))"), 1),
        "casefold" if matches!(taken(by_name, "upper"), Some(Expr::Truth { value: true, .. })) => one("upper"),
        "casefold" => one("lower"),
        "upper" | "uppercase" | "toupper" | "to_uppercase" | "str_to_upper" | "ucase" => one("upper"),
        "lower" | "lowercase" | "tolower" | "to_lowercase" | "str_to_lower" | "lcase" => one("lower"),
        "absolute" | "abs" | "fabs" => one("absolute"),
        "sqrt" => one("square_root"),
        "floor" => one("round_below"),
        "ceiling" | "ceil" => one("round_above"),
        "nchar" | "str_length" => one("characters"),
        "length" | "len" | "how_many" => match args {
            // `length(unique(x))`, whose inside is the grammar's already.
            [Expr::Call { name, .. }] if name == "unique_count" => Told::word("unique_count", x.clone(), 1),
            // `length(which(price > 3))` and `length(price[price > 3])` count the rows that answer.
            [Expr::Call { name, args, .. }] if name == "which" && args.len() == 1 => {
                Told::word("total", format!("total(to_number({}))", written(&args[0])), 1)
            }
            [Expr::When { arms, otherwise: None, .. }] if arms.len() == 1 => {
                Told::word("total", format!("total(to_number({}))", written(&arms[0].0)), 1)
            }
            // SQL's `length` is of a text.
            [text] if bare != "how_many"
                && !matches!(respell::language(), Some(Language::R | Language::Julia))
                && matches!(kind(text), Some(Type::Text) | None) => one("characters"),
            [text] => Told::word("row_count", "row_count()".to_string(), 1).saying(match kind(text) {
                Some(Type::Text) => format!(". `characters({x})` says how long each text is"),
                _ => String::new(),
            }),
            _ => Told::word("row_count", "row_count()".to_string(), 1),
        },
        // Every word that summarizes passes over a missing value without being told.
        "skipmissing" | "na.omit" | "dropna" | "drop_nulls" | "drop_nans" => {
            Told::words(x.clone(), 1).saying(". Every word that summarizes passes over a missing value")
        }
        "str_trim" | "strip" | "strip_chars" | "str_strip" | "trimws" => match args.get(1) {
            // Python's `strip("$,")` takes each of those characters off the two ends.
            Some(Expr::Text { value, .. }) if name != "trimws" && value.chars().any(|c| !c.is_whitespace()) => {
                let gone = value.chars().fold(x.clone(), |inside, c| format!("replace_text({inside}, \"{c}\", \"\")"));
                Told::word("replace_text", gone, 2).saying(format!(". It takes the text out wherever it stands, where `{bare}` takes it off the two ends"))
            }
            _ => one("trim"),
        },
        "lstrip" | "rstrip" | "ltrim" | "rtrim" => one("trim").saying(format!(". It takes the spaces off both ends, where `{bare}` takes them off one")),
        "first" => one("first"),
        "last" => one("last"),
        "between" | "is_between" => match args {
            [_, _, _] => Told::word("between", format!("between({})", listed(args)), 3),
            _ => return None,
        },
        // A kind of value, as pandas and polars name one.
        "astype" | "cast" => {
            let theirs = text(1).unwrap_or_default().to_lowercase();
            let is = |starts: &[&str]| starts.iter().any(|s| theirs.starts_with(s));
            let word = if is(&["str", "object", "utf8", "categor", "enum"]) {
                "to_text"
            } else if is(&["datetime", "timestamp"]) {
                "to_datetime"
            } else if is(&["date"]) {
                "to_date"
            } else if is(&["int", "uint"]) && args.first().map(kind) == Some(Some(Type::Number)) {
                "round_below"
            } else if is(&["float", "int", "uint", "number", "double", "decimal"]) {
                "to_number"
            } else {
                return None;
            };
            Told::word(word, format!("{word}({x})"), 2).saying(if word == "round_below" {
                ". It goes down below zero too: -3.5 becomes -4, where a conversion to a whole number gives -3"
            } else {
                ""
            })
        }
        "fillna" | "fill_null" | "fill_nan" | "replace_na" | "ffill" | "pad" | "forward_fill" | "na.locf" | "bfill" | "backfill"
        | "backward_fill" => {
            let strategy = match by_name.iter().find(|(n, _)| n == "strategy") {
                Some((_, Expr::Text { value, .. })) => value.clone(),
                _ => String::new(),
            };
            let with = match strategy.as_str() {
                "zero" => Some("0".to_string()),
                "one" => Some("1".to_string()),
                "mean" => Some(format!("average({x})")),
                "min" => Some(format!("smallest({x})")),
                "max" => Some(format!("largest({x})")),
                _ => args.get(1).map(written),
            };
            match way_filled(bare, by_name) {
                Some(way) => {
                    by_name.retain(|(n, _)| !matches!(n.as_str(), "strategy" | "method" | "fromLast"));
                    one("latest").saying(match way {
                        Way::Down => ". It carries the last value down, so a `sort` goes before it",
                        _ => ". It carries the last value down, so a `sort` that runs the other way goes before it",
                    })
                }
                None => {
                    by_name.retain(|(n, _)| n != "strategy" || with.is_none());
                    let holds = args.len().max(1);
                    Told::word("first_present", format!("first_present({x}, {})", with.unwrap_or_else(|| "0".to_string())), holds)
                }
            }
        }
        "parse_number" | "extract_numeric" => one("digits_of"),
        "parse" | "tryparse" | "as.numeric" | "as_numeric" | "as.double" | "as.integer" | "as_integer" | "to_numeric" | "float" | "int" => {
            one("to_number")
        }
        "as.character" | "str" => one("to_text"),
        "isnan" | "isna" | "is.na" | "is_na" | "is_nan" | "is_null" | "is.null" | "ismissing" | "isnothing" => {
            Told::word("is missing", format!("{x} is missing"), 1)
        }
        // A question with no answer is a no there, and stays missing here.
        "isTRUE" => Told::word("first_present", format!("first_present({x}, no)"), 1),
        "isnull" if args.len() < 2 => Told::word("is missing", format!("{x} is missing"), 1),
        "notna" | "notnull" | "is_not_null" | "is_not_nan" => Told::word("is not missing", format!("{x} is not missing"), 1),
        "dayofweek" | "day_of_week" | "wday" => one("weekday").saying(". It counts from Monday, which is 1, to Sunday, which is 7"),
        "weekdays" | "day_name" | "dayname" | "dayabbr" => {
            one("weekday").saying(format!(". It counts from Monday, which is 1, to Sunday, which is 7, where `{bare}` gives the name"))
        }
        "months" | "month_name" | "monthname" | "monthabbr" => one("month").saying(format!(". It is a number, where `{bare}` gives the name")),
        "mday" | "day_of_month" | "dayofmonth" => one("day"),
        "date" => one("to_date"),
        // The text of a time is always `2026-01-05 10:20:30`, so each part of it has a place.
        "minute" => Told::words(format!("to_number(characters_from(to_text({x}), 15, 2))"), 1),
        "second" => Told::words(format!("to_number(characters_from(to_text({x}), 18, 2))"), 1),
        "week" | "isoweek" | "weekofyear" | "epiweek" => Told::words(format!("days_after({date}, 1 - weekday({date}))"), 1)
            .saying(format!(". It is the Monday of that week, where `{bare}` gives the week a number")),
        "yday" | "dayofyear" | "day_of_year" | "ordinal_day" => {
            Told::words(format!("days_between(to_date(join_text(to_text(year({x})), \"-01-01\")), {date}) + 1"), 1)
        }
        "semester" => Told::words(format!("when(month({x}) <= 6, 1, otherwise 2)"), 1),
        "month_start" => Told::words(format!("days_after({date}, 1 - day({date}))"), 1),
        // `(sent - ordered).dt.days`: the two dates arrive in the difference they stand in.
        "days_of" => match args.first() {
            Some(Expr::Arithmetic { op: Arith::Subtract, left, right, .. }) => {
                Told::word("days_between", format!("days_between({}, {})", written(right), written(left)), 1)
            }
            _ => return None,
        },
        "interval" => match args {
            [from, to] => Told::word("days_between", format!("days_between({}, {})", written(from), written(to)), 2),
            _ => return None,
        },
        "make_date" => match args {
            [_, _, _] => {
                let piece = |e: &Expr| match (e, e.written_whole()) {
                    (_, Some(number)) => format!("\"{number}\""),
                    (Expr::Text { .. }, _) => written(e),
                    _ => format!("to_text({})", written(e)),
                };
                Told::word("to_date", format!("to_date(join_text({}))", args.iter().map(piece).collect::<Vec<_>>().join(", \"-\", ")), 3)
            }
            _ => return None,
        },
        "factor" | "as.factor" | "as_factor" | "ordered" | "as.ordered" => match taken(by_name, "levels") {
            // An order of the reader's own.
            Some(Expr::Call { name, args: levels, .. }) if name == "c" && !levels.is_empty() => {
                let places: Vec<String> = levels.iter().enumerate().map(|(i, level)| format!("{}, {}", written(level), i + 1)).collect();
                Told::word("look_up", format!("look_up({x}, {}, otherwise missing)", places.join(", ")), args.len())
                    .saying(". The numbers say the order, and `sort` reads them")
            }
            _ => one("to_text").saying(". A column of text needs nothing done to it"),
        },
        "as.logical" | "as_logical" => match args.first().map(kind) {
            Some(Some(Type::Number)) => Told::words(format!("{x} is not 0"), 1),
            Some(Some(Type::Text)) => Told::words(format!("lower({x}) is \"true\""), 1),
            _ => return None,
        },
        // SQL's `extract` and `date_part` say which part of a date first.
        "extract" | "date_part" | "datepart" => {
            let part = text(0)?.to_lowercase();
            let date = args.get(1).map(written)?;
            let word = match part.trim_end_matches('s') {
                "year" | "yyyy" => "year",
                "month" | "mm" => "month",
                "day" | "dd" => "day",
                "hour" | "hh" => "hour",
                "dow" | "isodow" | "weekday" | "dayofweek" => "weekday",
                "quarter" | "qq" => return Some(Told::words(format!("round_above(month({date}) / 3)"), 2)),
                _ => return None,
            };
            Told::word(word, format!("{word}({date})"), 2)
        }

        // -- some of a column's values ------------------------------------------------------
        SOME_OF | "filter" | "kept_where" | "mask" => some_of_them(bare, args, kind)?,
        "head" | "tail" | "nth" => match whole(1) {
            Some(1) if bare != "tail" => Told::word("first", format!("first({x})"), 2),
            Some(-1) if bare == "nth" => Told::word("last", format!("last({x})"), 2),
            Some(1) => Told::word("last", format!("last({x})"), 2),
            _ => return None,
        },

        // -- an average, or another answer, of the last few rows ------------------------------
        // `price.rolling(7)` with no answer asked of the window yet.
        "rolling" => {
            let rows = args.get(1).and_then(Expr::written_whole).filter(|n| *n > 0).unwrap_or(7);
            Told::word("rolling", format!("rolling(average({x}), {rows})"), 2)
        }
        "rolling_mean" | "roll_mean" | "rollmean" | "frollmean" | "rolling_sum" | "roll_sum" | "rollsum" | "frollsum" | "rolling_max"
        | "roll_max" | "rollmax" | "rolling_min" | "roll_min" | "rolling_median" | "roll_median" | "rollmedian" | "rolling_std"
        | "roll_sd" => {
            let of = bare.trim_start_matches("rolling_").trim_start_matches("roll_").trim_start_matches("froll").trim_start_matches("roll");
            let answer = in_gods_words(of, &args[..1.min(args.len())], kind)?;
            let given = args.get(1).cloned().or_else(|| taken(by_name, "window_size")).or_else(|| taken(by_name, "k"));
            let rows = given.as_ref().and_then(Expr::written_whole).filter(|n| *n > 0)?;
            Told::word("rolling", format!("rolling({}, {rows})", answer.example), 2).saying(answer.note)
        }

        // R's `sapply(price, function(x) x * 2)` and purrr's `map_dbl(price, ~ .x * 2)`, handed on with
        // what the function makes of the column behind the column.
        name if runs_a_function(name) => {
            let made = args.last().filter(|_| args.len() > 1)?;
            let mut theirs = matches!(made, Expr::Column(_));
            made.walk(&mut |e| theirs |= is_foreign(e));
            if theirs {
                return None;
            }
            Told::words(written(made), args.len()).saying(". It works on the whole column, so no function goes over the values")
        }
        // pandas' `price.agg("mean")`, with the answer's name in quotes.
        "agg" | "aggregate" | "transform" => {
            let told = in_gods_words(text(1)?, &args[..1], kind)?;
            Told { word: told.word, example: told.example, note: told.note, holds: 2 }
        }
        // pandas' `price.expanding().sum()`: every row so far.
        "expanding" => Told::word("running_total", format!("running_total({x})"), 1),
        "combine_first" => match args {
            [_, _] => Told::word("first_present", format!("first_present({})", listed(args)), 2),
            _ => return None,
        },

        // -- a sign, spelled as a method --------------------------------------------------------
        "plus" | "minus" | "times" | "over_it" | "eq" | "ne" | "gt" | "ge" | "lt" | "le" => {
            let [_, other] = args else { return None };
            let sign = match bare {
                "plus" => "+",
                "minus" => "-",
                "times" => "*",
                "over_it" => "/",
                "eq" => "is",
                "ne" => "is not",
                "gt" => ">",
                "ge" => ">=",
                "lt" => "<",
                _ => "<=",
            };
            Told::words(format!("{inside} {sign} {}", part(other)), 2)
        }

        // -- one word, and the number or the text that goes with it ----------------------
        "round" | "around" if args.len() < 2 => with("round_to", Some("0".to_string()), ""),
        "round" | "around" => with("round_to", whole(1).map(|p| p.to_string()), "2"),
        "rint" => with("round_to", Some("0".to_string()), ""),
        "log" => match args.get(1) {
            Some(base) => with("log", Some(written(base)), ""),
            None => one("log"),
        },
        "ln" => one("log"),
        "log10" => with("log", Some("10".to_string()), ""),
        "log2" => with("log", Some("2".to_string()), ""),
        "log1p" => Told::words(format!("log(1 + {inside})"), 1),
        "power" | "pow" => with("power", number(1).map(|n| n.to_string()), "2"),
        // What is left over takes the sign of the number divided there, and of the number
        // it is divided by here.
        "rem" | "fmod" => with("remainder", args.get(1).map(written), "7")
            .saying(". Below zero the two differ: with -7 and 3 it answers 2, and the other -1"),
        "mod" => with("remainder", args.get(1).map(written), "7"),
        "left" => with("first_characters", count(1), "3"),
        "right" => with("last_characters", count(1), "3"),
        // Every library but numpy's two counts to 1, and numpy's two to 100.
        "quantile" | "quantile_cont" | "nanquantile" | "percentile_cont" | "approx_quantile" | "percentile_approx" => {
            let share = |e: &Expr| e.written_number().map(|share| ((share * 1e6).round() / 1e4).to_string());
            match args.get(1) {
                // R's `quantile(x, c(0.25, 0.5))` answers with several.
                Some(Expr::Call { name, args: several, .. }) if name == "c" && !several.is_empty() => {
                    with("percentile", share(&several[0]), "90").saying(". Each share is a column of its own, with a `percentile` for each")
                }
                theirs => with("percentile", theirs.and_then(share), "90"),
            }
        }
        "percentile" | "nanpercentile" => with("percentile", number(1).map(|share| share.to_string()), "90"),
        "coalesce" | "ifnull" | "nvl" | "isnull" => match args {
            [_, _, ..] => Told::word("first_present", format!("first_present({})", listed(args)), args.len()),
            _ => with("first_present", None, "0"),
        },
        "Date" | "as.Date" | "as_date" | "ymd" | "mdy" | "dmy" => read_as_a_date("to_date", bare, &x, args),
        "strptime" if text(1) == Some("Date") => {
            let given: Vec<Expr> = args.iter().take(1).chain(&args[2..]).cloned().collect();
            let mut told = read_as_a_date("to_date", bare, &x, &given);
            told.holds = args.len();
            told
        }
        "DateTime" | "to_datetime" | "as.POSIXct" | "as.POSIXlt" | "as_datetime" | "strptime" | "to_timestamp" | "parse_date_time"
        | "ymd_hms" | "ymd_hm" | "mdy_hms" | "mdy_hm" | "dmy_hms" | "dmy_hm" => {
            read_as_a_date("to_datetime", bare, &x, args).saying(". Where only the day is wanted, `to_date`")
        }

        // -- the rows, and how many there are ----------------------------------------------
        // With a table in it, `nrow` is R's own question about that table.
        "n" => Told::word("row_count", "row_count()".to_string(), 1),
        "seq_along" | "seq_len" => Told::word("row_number", "row_number()".to_string(), 1),
        // pandas counts from 0.
        "cumcount" => Told::words("row_number() - 1".to_string(), 1),
        "nrow" if args.is_empty() => Told::word("row_count", "row_count()".to_string(), 1),
        // **SQL's, pandas' and polars' `count` of a column leaves out the rows with none**, and
        // Julia's of a question counts the rows that answer yes.
        "count" => match args {
            [value] if kind(value) == Some(Type::Truth) && respell::language() == Some(Language::Julia) => {
                Told::words(format!("total(to_number({}))", written(value)), 1)
            }
            [value] => Told::words(format!("total(to_number({} is not missing))", in_front_of_is(value)), 1)
                .saying(format!(". `row_count()` counts every row, and `count` leaves out the ones where `{x}` is missing")),
            _ => Told::word("row_count", "row_count()".to_string(), 1),
        },
        "n_distinct" | "nunique" | "n_unique" | "unique" => match args {
            [_, _, ..] => different_rows(args)?,
            // dplyr's and polars' count the missing value as one more.
            _ if matches!(bare, "n_distinct" | "n_unique") && taken(by_name, "na.rm").is_none() => {
                one("unique_count").saying(". A missing value is not counted")
            }
            _ => one("unique_count"),
        },
        "lag" | "shift" | "lead" => a_row_away(bare, args, by_name),
        "rank" | "min_rank" | "dense_rank" => a_place(bare, args, by_name),
        "percent_rank" | "cume_dist" | "ntile" | "qcut" => {
            let (x, down) = which_way(args.first());
            let place = |down: bool| if down { format!("rank({x} descending)") } else { format!("rank({x})") };
            let present = format!("total(to_number({x} is not missing))");
            match bare {
                "percent_rank" => Told::words(format!("({} - 1) / ({present} - 1)", place(down)), 1),
                "cume_dist" => Told::words(format!("1 - ({} - 1) / {present}", place(!down)), 1),
                _ => {
                    let groups = whole(1).filter(|n| *n > 1)?;
                    // The larger groups come first, as they do in SQL's own.
                    Told::words(format!("round_below(({} - 1) * {groups} / {present}) + 1", place(down)), 2).saying(format!(
                        ". Rows that tie go into the same group, where `{bare}` can part them, and where the rows do not divide \
                         evenly another group can hold the one that is left over"
                    ))
                }
            }
        }
        // A row's own place in the order, asked with the rows before it.
        // A row with no answer counts as a no, as it does where dplyr's own stands in a `filter`.
        "cumany" => Told::words(format!("running_total(when({x}, 1, otherwise 0)) > 0"), 1),
        "cumall" => Told::words(format!("running_total(when({x}, 0, otherwise 1)) is 0"), 1),
        "consecutive_id" | "rleid" => {
            Told::words(format!("running_total(when({x} is not previous({x}), 1, otherwise 0)) + 1"), 1)
                .saying(". A missing value starts no new number")
        }

        // -- questions and their answers ---------------------------------------------------
        // R's `if (test) yes else no` arrives as `if(test, yes, no)`, the same three.
        "ifelse" | "if_else" | "where" | "iif" | "if" => match args {
            [test, yes, no, rest @ ..] => {
                let rest_of_it = format!("{}, {}, otherwise {}", written(test), written(yes), written(no));
                match (rest, asked_about(test).as_slice()) {
                    // dplyr's `missing = "none"`, for a question with no answer.
                    ([none], [column]) => Told::word("when", format!("when({column} is missing, {}, {rest_of_it})", written(none)), 4),
                    _ => Told::word("when", format!("when({rest_of_it})"), 3).saying(if matches!(bare, "ifelse" | "if_else") {
                        format!(". Where a missing value leaves the question with no answer, `when` gives the `otherwise`, and `{bare}` gives a missing one")
                    } else {
                        String::new()
                    }),
                }
            }
            _ => Told::word("when", "when([x] > 10, \"big\", otherwise \"small\")".to_string(), args.len()),
        },
        "case_when" | "select" => {
            // numpy's own default is 0. Beside answers in text it would be refused again, so
            // it is written only where every answer is a number.
            let numbers = args.iter().skip(1).step_by(2).all(|a| kind(a) == Some(Type::Number));
            let paired = match args.split_last() {
                _ if bare == "case_when" => arms(args, None),
                Some((default, pairs)) if args.len() % 2 == 1 => arms(pairs, Some(written(default))),
                _ => arms(args, numbers.then(|| "0".to_string())),
            };
            Told::word("when", paired.unwrap_or_else(|| "when([x] > 10, \"big\", otherwise \"small\")".to_string()), args.len())
        }
        // `recode(customer, "Ana", "A")`, its pairs in a row, and what the others keep.
        "recode" | "case_match" | "recode_values" | "replace_values" | "decode" => {
            let given = taken(by_name, "default");
            let pairs = args.get(1..).filter(|pairs| !pairs.is_empty() && pairs.len() % 2 == 0)?;
            // R's `recode` takes its values as names, so a number arrives as text.
            let numbers = kind(&args[0]) == Some(Type::Number);
            let pairs: Vec<String> = pairs
                .iter()
                .enumerate()
                .map(|(i, e)| match e {
                    Expr::Text { value, .. } if numbers && i % 2 == 0 && value.parse::<f64>().is_ok() => value.clone(),
                    _ => written(e),
                })
                .collect();
            let rest = match given {
                Some(other) => written(&other),
                // The rest stay as they are, where one column can hold both.
                None if matches!(bare, "recode" | "replace_values") && kind(&args[2]) == kind(&args[0]) => x.clone(),
                None => "missing".to_string(),
            };
            Told::word("look_up", format!("look_up({x}, {}, otherwise {rest})", pairs.join(", ")), args.len())
        }
        // R's `switch(region, W = "West", "other")`: each name is a value, and what has none is for the rest.
        "switch" if !by_name.is_empty() => {
            let numbers = kind(args.first()?) == Some(Type::Number);
            let pairs: Vec<String> = by_name
                .drain(..)
                .map(|(value, answer)| match value.parse::<f64>() {
                    Ok(_) if numbers => format!("{value}, {}", written(&answer)),
                    _ => format!("\"{value}\", {}", written(&answer)),
                })
                .collect();
            let rest = args.get(1).map_or_else(|| "missing".to_string(), written);
            Told::word("look_up", format!("look_up({x}, {}, otherwise {rest})", pairs.join(", ")), args.len())
        }
        "near" | "isclose" => match args {
            [a, b] => Told::words(format!("absolute({} - {}) < 0.00000001", part(a), part(b)), 2),
            _ => return None,
        },
        "xor" => match args {
            [a, b] => {
                let (a, b) = (written(a), written(b));
                Told::words(format!("(({a}) and not ({b})) or (({b}) and not ({a}))"), 2)
            }
            _ => return None,
        },
        "na_if" | "nullif" => match args {
            [_, gone] => Told::words(format!("when({x} is not {}, {x})", written(gone)), 2),
            _ => return None,
        },
        "cut" => bands(&x, args),
        "clip" | "clamp" => {
            let (low, high) = (args.get(1), args.get(2).cloned().or_else(|| taken(by_name, "upper")));
            let given = |e: &Expr| (!matches!(e, Expr::Missing { .. })).then(|| written(e));
            let low = low.and_then(given).map(|low| format!("{x} < {low}, {low}, "));
            let high = high.as_ref().and_then(given).map(|high| format!("{x} > {high}, {high}, "));
            if low.is_none() && high.is_none() {
                return None;
            }
            Told::words(format!("when({}{}otherwise {x})", low.unwrap_or_default(), high.unwrap_or_default()), 3)
        }
        "sign" => Told::words(format!("when({x} > 0, 1, {x} < 0, -1, {x} is 0, 0)"), 1),
        "trunc" | "fix" if args.len() < 2 => {
            Told::words(format!("when({x} < 0, round_above({x}), otherwise round_below({x}))"), 1)
        }

        // -- numbers, in a few words -------------------------------------------------------
        "var" | "variance" | "var_samp" | "nanvar" => {
            Told::words(format!("power(standard_deviation({x}), 2)"), 1).saying(population)
        }
        "scale" if args.len() == 1 => Told::words(format!("({inside} - average({x})) / standard_deviation({x})"), 1),
        "prop.table" | "proportions" => Told::words(format!("{inside} / total({x})"), 1),
        "IQR" | "iqr" => Told::words(format!("percentile({x}, 75) - percentile({x}, 25)"), 1),
        "range" | "ptp" | "extrema" => Told::words(format!("largest({x}) - smallest({x})"), 1).saying(if bare == "ptp" {
            String::new()
        } else {
            format!(". For the two ends themselves, `smallest({x})` and `largest({x})` are a column each")
        }),
        "diff" => match whole(1).filter(|n| *n > 1) {
            Some(n) => Told::words(format!("{inside} - previous({x}, {n})"), 2),
            None => Told::words(format!("{inside} - previous({x})"), if whole(1) == Some(1) { 2 } else { 1 }),
        },
        "pct_change" => match whole(1).filter(|n| *n > 1) {
            Some(n) => Told::words(format!("{inside} / previous({x}, {n}) - 1"), 2),
            None => Told::words(format!("{inside} / previous({x}) - 1"), if whole(1) == Some(1) { 2 } else { 1 }),
        },
        // Divided by the row's number, the average took a missing value for a nothing.
        "cummean" => Told::words(format!("running_total({x}) / running_total(to_number({inside} is not missing))"), 1),
        // Julia's `÷` and `fld` divide and keep the whole number, and the first of them
        // goes towards zero.
        "div" | "fld" | "floordiv" | "floor_div" => match args {
            [number, by] => Told::words(format!("round_below({} / {})", part(number), part(by)), 2).saying(if bare == "div" {
                ". It goes down below zero too: -3.5 becomes -4, where `div` gives -3"
            } else {
                ""
            }),
            _ => return None,
        },

        // -- text ----------------------------------------------------------------------------
        "substr" | "substring" | "str_sub" | "mid" | "SubString" => part_of_a_text(bare, &x, args),
        "slice_text" => sliced(&x, args)?,
        "text_at" => a_piece(&x, args.first(), whole(1)?, args.len())?,
        "first_piece" => a_piece(&x, args.first(), 0, 1)?,
        "last_piece" => a_piece(&x, args.first(), -1, 1)?,
        "str_trunc" => {
            let kept = whole(1).filter(|n| *n > 0)?;
            Told::word("first_characters", format!("first_characters({x}, {kept})"), 2).saying(". It writes no dots at the end")
        }
        "str_squish" => Told::words(format!("replace_text(trim({x}), \"  \", \" \")"), 1)
            .saying(". It makes one space of two, so it is asked again where more stand together"),
        "str_to_title" | "str_to_sentence" | "title" | "to_titlecase" | "titlecase" | "toTitleCase" | "capitalize" | "initcap"
        | "uppercasefirst" => {
            let rest = format!("characters_from({x}, 2)");
            let rest = if bare == "uppercasefirst" { rest } else { format!("lower({rest})") };
            Told::words(format!("join_text(upper(first_characters({x}, 1)), {rest})"), 1).saying(
                if matches!(bare, "str_to_sentence" | "capitalize" | "uppercasefirst") {
                    String::new()
                } else {
                    format!(". It is the first letter of the whole text, where `{bare}` changes the first of each word")
                },
            )
        }
        // How much shorter the text is without it.
        "str_count" => {
            let look = text(1).filter(|look| !look.is_empty() && plain(look))?;
            let fewer = format!("characters({x}) - characters(replace_text({x}, {}, \"\"))", written(&args[1]));
            let long = look.chars().count();
            Told::words(if long == 1 { fewer } else { format!("({fewer}) / {long}") }, 2)
        }
        "str_extract" | "str_extract_all" | "str_match" | "regmatches" if all_digits(text(1)) => {
            Told::word("digits_of", format!("digits_of({x})"), args.len()).saying(". It reads all the digits of the text as one number")
        }
        "str_pad" | "zfill" | "rjust" | "ljust" | "pad_start" | "pad_end" | "lpad" | "rpad" => padded(bare, args, by_name, kind)?,
        "formatC" => match args.get(1) {
            Some(_) => padded(bare, args, by_name, kind)?,
            None => a_number_as_text(args.first()?, by_name),
        },
        "sprintf" => formatted(args, kind)?,
        "put_together" => {
            // pandas' `product.str.cat([region, shop], sep = "-")`.
            let pieces: Vec<Expr> = args
                .iter()
                .flat_map(|a| match a {
                    Expr::Call { name, args, .. } if name == "c" => args.clone(),
                    one => vec![one.clone()],
                })
                .collect();
            let mut told = if pieces.len() == 1 {
                let between = taken(by_name, "sep").unwrap_or(Expr::Text { value: String::new(), span: Span::new(0, 0) });
                put_together("paste0", &pieces, &mut vec![("collapse".to_string(), between)], kind)
            } else {
                put_together("paste0", &pieces, by_name, kind)
            };
            told.holds = args.len();
            told
        }
        "paste" | "paste0" | "str_c" | "concat" | "concat_ws" | "concat_str" => put_together(bare, args, by_name, kind),
        name if puts_together(name) => {
            let between = args.get(1).cloned().or_else(|| taken(by_name, "collapse")).or_else(|| taken(by_name, "sep"));
            let between = between.unwrap_or(Expr::Text { value: ", ".to_string(), span: Span::new(0, 0) });
            let mut told = put_together("paste0", &args[..1.min(args.len())], &mut vec![("collapse".to_string(), between)], kind);
            told.holds = 2;
            told
        }
        "remove_prefix" => off_the_front(&x, text(1)?, 2)?,
        "remove_suffix" => {
            Told::word("replace_text", format!("replace_text({x}, {}, \"\")", quoted(text(1)?)?), 2).saying(". It takes the text out wherever it stands")
        }
        // stringr's `str_remove(code, "^A-")`.
        "str_remove" | "str_remove_all" if text(1).is_some_and(|p| p.strip_prefix('^').is_some_and(|p| !p.is_empty() && plain(p))) => {
            off_the_front(&x, &text(1)?[1..], 2)?
        }
        "str_remove" | "str_remove_all" => {
            let nothing = Expr::Text { value: String::new(), span: Span::new(0, 0) };
            let mut told = changed_text(bare, &[args.first()?.clone(), args.get(1)?.clone(), nothing], by_name);
            told.holds = 2;
            told
        }
        "gsub" | "sub" | "str_replace" | "str_replace_all" | "regexp_replace" | "replace" => changed_text(bare, args, by_name),
        "str_split" | "split_part" | "str_split_i" | "str_split_fixed" | "strsplit" | "split" => cut_text(bare, &x, args),

        // -- dates ---------------------------------------------------------------------------
        "quarter" | "quarterofyear" => Told::words(format!("round_above(month({x}) / 3)"), 1),
        "datediff" | "date_diff" | "difftime" | "timestampdiff" => days_apart(bare, args, by_name),
        "date_add" | "dateadd" | "adddate" | "date_sub" | "subdate" => {
            // SQL Server's and Snowflake's `dateadd` names the unit first, and the date last.
            let (date, days) = match args {
                [Expr::Text { .. }, days, date] | [date, days, ..] => (date, days),
                _ => return Some(Told::word("days_after", "days_after([date], 30)".to_string(), 1)),
            };
            let back = matches!(bare, "date_sub" | "subdate");
            let days = match days.written_whole() {
                _ if !other_unit(args).is_empty() => "...".to_string(),
                Some(n) => (if back { -n } else { n }).to_string(),
                None if back => format!("0 - {}", part(days)),
                None => written(days),
            };
            Told::word("days_after", format!("days_after({}, {days})", written(date)), args.len()).saying(other_unit(args))
        }
        "days" | "ddays" | "weeks" | "dweeks" => Told::word("days_after", format!("days_after([date], {})", length_of_time(bare, args)?), 1),
        "floor_date" | "date_trunc" => {
            let (date, unit) = match (text(0), text(1)) {
                (Some(unit), _) => (args.get(1).map(day_of)?, unit),
                (_, Some(unit)) => (date, unit),
                _ => return None,
            };
            // `"month"` in R and SQL, `"M"` in pandas and `"1mo"` in polars.
            match unit.trim_start_matches('1').trim_end_matches('s').to_lowercase().as_str() {
                "month" | "m" | "mo" => Told::words(format!("days_after({date}, 1 - day({date}))"), 2),
                "week" | "w" => Told::words(format!("days_after({date}, 1 - weekday({date}))"), 2).saying(". The week starts on its Monday"),
                "year" | "y" => Told::words(format!("to_date(join_text(to_text(year({date})), \"-01-01\"))"), 2),
                "day" | "d" => Told::word("to_date", format!("to_date({x})"), 2),
                _ => return None,
            }
        }
        // In Julia `mm` is the month and `MM` the minute, the other way round from most.
        "format" if text(1).is_none() && args.len() == 1 && matches!(args.first().map(kind), Some(Some(Type::Number))) => {
            a_number_as_text(&args[0], by_name)
        }
        "format" | "strftime" | "date_format" | "format_date" | "to_char" => match text(1)? {
            "MM" if respell::language() == Some(Language::Julia) => return None,
            "%Y-%m" | "yyyy-MM" | "YYYY-MM" | "yyyy-mm" => Told::words(format!("first_characters(to_text({x}), 7)"), 2),
            "%Y-%m-%d" | "%F" | "yyyy-MM-dd" | "YYYY-MM-DD" | "yyyy-mm-dd" => Told::word("to_text", format!("to_text({x})"), 2),
            "%Y" | "yyyy" | "YYYY" => Told::word("year", format!("year({x})"), 2).saying(not_text),
            "%m" | "MM" | "mm" => Told::word("month", format!("month({x})"), 2).saying(not_text),
            "%d" | "dd" | "DD" => Told::word("day", format!("day({x})"), 2).saying(not_text),
            "%H" | "HH" | "HH24" => Told::word("hour", format!("hour({x})"), 2).saying(not_text),
            // The name of the month or of the day.
            "%B" | "%b" | "U" | "u" => Told::word("month", format!("month({x})"), 2).saying(not_text),
            "%A" | "%a" | "E" | "e" => Told::word("weekday", format!("weekday({x})"), 2).saying(". It counts from Monday, which is 1, to Sunday, which is 7"),
            pattern => match a_date_as_text(&x, pattern) {
                Some(told) => told,
                None => named_part(&x, pattern)?,
            },
        },
        _ => return None,
    })
}

/// Some of a column's values: R's `price[customer == "Ana"]`, polars' `.filter(...)`, pandas'
/// `.where(...)` and `.mask(...)`.
fn some_of_them(name: &str, args: &[Expr], kind: KindOf) -> Option<Told> {
    let (value, asked) = (args.first()?, args.get(1)?);
    let asked = match asked {
        Expr::Call { name, args, .. } if name == "which" && args.len() == 1 => &args[0],
        other => other,
    };
    let x = written(value);
    if name == SOME_OF {
        // `price[1]`, `price[n()]` and `price[length(price)]`, which is `row_count()` by now.
        let last = matches!(asked, Expr::Call { name, .. } if name == "row_count") || asked.written_whole() == Some(-1);
        if last {
            return Some(Told::word("last", format!("last({x})"), 2));
        }
        if asked.written_whole() == Some(1) {
            return Some(Told::word("first", format!("first({x})"), 2));
        }
    }
    if kind(asked) != Some(Type::Truth) {
        return None;
    }
    let other = args.get(2).filter(|other| !matches!(other, Expr::Missing { .. })).map(written);
    if name == "mask" {
        let example = match other {
            Some(other) => format!("when({}, {other}, otherwise {x})", written(asked)),
            None => format!("when({}, {x})", written(&turned(asked.clone()))),
        };
        return Some(Told::word("when", example, 3));
    }
    let rest = other.map_or(String::new(), |other| format!(", otherwise {other}"));
    Some(Told::word("when", format!("when({}, {x}{rest})", written(asked)), 3))
}

/// The columns a question reads.
fn asked_about(test: &Expr) -> Vec<String> {
    let mut columns = Vec::new();
    test.walk(&mut |e| {
        if let Expr::Column(_) = e {
            let column = written(e);
            if !columns.contains(&column) {
                columns.push(column);
            }
        }
    });
    columns
}

/// Values as an argument list.
fn listed(args: &[Expr]) -> String {
    args.iter().map(written).collect::<Vec<_>>().join(", ")
}

/// `rank`, pandas' or polars', and dplyr's two: which end is the first place, and what the
/// rows that tie get.
fn a_place(name: &str, args: &[Expr], by_name: &mut Vec<(String, Expr)>) -> Told {
    let (x, mut down) = which_way(args.first());
    let is = |e: Option<Expr>, wanted: bool| matches!(e, Some(Expr::Truth { value, .. }) if value == wanted);
    if is(taken(by_name, "ascending"), false) || is(taken(by_name, "descending"), true) {
        down = !down;
    }
    let place = if down { format!("{x} descending") } else { x.clone() };
    let ties = match taken(by_name, "method") {
        Some(Expr::Text { value, .. }) => value,
        _ => match name {
            "dense_rank" => "dense",
            "min_rank" => "min",
            _ => "average",
        }
        .to_string(),
    };
    // Each row its own place, by where it stands.
    if matches!(ties.as_str(), "first" | "ordinal") {
        return Told::word("row_number", "row_number()".to_string(), 1)
            .saying(format!(". It counts the rows in the order they are in, so `sort {place}` goes before it"));
    }
    let share = is(taken(by_name, "pct"), true);
    let example = if share {
        format!("rank({place}) / total(to_number({x} is not missing))")
    } else {
        format!("rank({place})")
    };
    Told::word("rank", example, 1).saying(match ties.as_str() {
        "dense" => format!(
            ". Rows that tie share a place, and the places after them are passed over, where {} goes on with the next",
            if name == "dense_rank" { "`dense_rank`" } else { "`method = \"dense\"`" }
        ),
        "average" => ". Rows that tie share the first of their places, where `.rank()` gives them the middle one".to_string(),
        "max" => ". Rows that tie share the first of their places, where `method = \"max\"` gives them the last".to_string(),
        _ => String::new(),
    })
}

/// What a rank is of, and whether the largest comes first: `desc(price)` and `-price` say so.
fn which_way(of: Option<&Expr>) -> (String, bool) {
    match of {
        Some(Expr::Call { name, args: of, .. }) if name == "desc" && of.len() == 1 => (written(&of[0]), true),
        Some(Expr::Arithmetic { op: Arith::Subtract, left, right, .. }) if matches!(**left, Expr::Whole { value: 0, .. }) => {
            (written(right), true)
        }
        Some(other) => (written(other), false),
        None => ("[x]".to_string(), false),
    }
}

/// Python's `code.str[0:2]`, which counts from 0 and stops before its second number.
fn sliced(x: &str, args: &[Expr]) -> Option<Told> {
    let end = |at: usize| match args.get(at) {
        None | Some(Expr::Missing { .. }) => Some(None),
        Some(e) => e.written_whole().map(Some),
    };
    let holds = args.len();
    Some(match (end(1)?.unwrap_or(0), end(2)?) {
        (0, Some(count)) if count > 0 => Told::word("first_characters", format!("first_characters({x}, {count})"), holds),
        (from, None) if from < 0 => Told::word("last_characters", format!("last_characters({x}, {})", -from), holds),
        (from, None) if from > 0 => {
            Told::word("characters_from", format!("characters_from({x}, {})", from + 1), holds).saying(". It counts from 1")
        }
        (from, Some(to)) if from > 0 && to > from => {
            Told::word("characters_from", format!("characters_from({x}, {}, {})", from + 1, to - from), holds)
                .saying(". It counts from 1, and the last number is how many characters")
        }
        _ => return None,
    })
}

/// Python's `code.str[0]`, one character of a text, or one piece where the text was cut before.
fn a_piece(x: &str, of: Option<&Expr>, at: i64, holds: usize) -> Option<Told> {
    if let Some(Expr::Call { name, args: cut, .. }) = of {
        if name == "split_text" && cut.len() == 3 {
            let piece = if at < 0 { at } else { at + 1 };
            return Some(Told::word("split_text", format!("split_text({}, {}, {piece})", written(&cut[0]), written(&cut[1])), holds));
        }
    }
    Some(match at {
        0 => Told::word("first_characters", format!("first_characters({x}, 1)"), holds),
        -1 => Told::word("last_characters", format!("last_characters({x}, 1)"), holds),
        at if at > 0 => Told::word("characters_from", format!("characters_from({x}, {}, 1)", at + 1), holds).saying(". It counts from 1"),
        _ => return None,
    })
}

/// A text without what it starts with.
fn off_the_front(x: &str, start: &str, holds: usize) -> Option<Told> {
    let written = quoted(start)?;
    Some(Told::words(
        format!("when({x} starts with {written}, characters_from({x}, {}), otherwise {x})", start.chars().count() + 1),
        holds,
    ))
}

/// Whether a pattern asks for the digits of a text and no more.
fn all_digits(pattern: Option<&str>) -> bool {
    pattern.is_some_and(|p| {
        let p = p.strip_prefix('(').and_then(|p| p.strip_suffix(')')).unwrap_or(p);
        matches!(p, "\\d+" | "[0-9]+" | "[[:digit:]]+" | "\\d*")
    })
}

/// A text made as wide as the others, with what goes before it or after it: `str_pad(id, 3, pad = "0")`.
fn padded(name: &str, args: &[Expr], by_name: &mut Vec<(String, Expr)>, kind: KindOf) -> Option<Told> {
    let width = args.get(1).and_then(Expr::written_whole).filter(|n| (2..=40).contains(n))? as usize;
    let mut said = |at: usize, called: &str| match args.get(at).cloned().or_else(|| taken(by_name, called)) {
        Some(Expr::Text { value, .. }) => Some(value),
        _ => None,
    };
    let (after, with) = match name {
        "zfill" => (false, "0".to_string()),
        "str_pad" => {
            let side = said(2, "side").unwrap_or_else(|| "left".to_string());
            if side == "both" {
                return None;
            }
            (side == "right", said(3, "pad").unwrap_or_else(|| " ".to_string()))
        }
        "formatC" => (false, if said(9, "flag").is_some_and(|flag| flag.contains('0')) { "0" } else { " " }.to_string()),
        _ => (matches!(name, "ljust" | "pad_end" | "rpad"), said(2, "pad").unwrap_or_else(|| " ".to_string())),
    };
    if with.chars().count() != 1 || with == "\"" {
        return None;
    }
    let (text, filling) = (as_text(args.first()?, kind), with.repeat(width - 1));
    let example = if after {
        format!("first_characters(join_text({text}, \"{filling}\"), {width})")
    } else {
        format!("last_characters(join_text(\"{filling}\", {text}), {width})")
    };
    Some(Told::words(example, args.len()).saying(format!(". A longer text is cut to {width} characters")))
}

/// A value as text, where it is none already.
fn as_text(e: &Expr, kind: KindOf) -> String {
    match kind(e) {
        Some(Type::Number | Type::Truth | Type::Date | Type::Timestamp) => format!("to_text({})", written(e)),
        _ => written(e),
    }
}

/// What a number with so many places is told: the text of a number has no zeros at its end.
const NO_ZEROS: &str = ". It writes no zeros at the end, 2.5 and not 2.50";

/// R's `format(price, nsmall = 2)` and `formatC(price, digits = 2, format = "f")`.
fn a_number_as_text(value: &Expr, by_name: &mut Vec<(String, Expr)>) -> Told {
    let places = taken(by_name, "nsmall").or_else(|| taken(by_name, "digits")).as_ref().and_then(Expr::written_whole);
    taken(by_name, "format");
    let rounded = matches!(value, Expr::Call { name, .. } if name == "round_to");
    match places.filter(|_| !rounded) {
        Some(places) => Told::words(format!("to_text(round_to({}, {places}))", written(value)), 1).saying(NO_ZEROS),
        None => Told::word("to_text", format!("to_text({})", written(value)), 1).saying(if places.is_some() { NO_ZEROS } else { "" }),
    }
}

/// `sprintf("%s-%03d", customer, id)`: the pieces that its pattern puts together.
fn formatted(args: &[Expr], kind: KindOf) -> Option<Told> {
    let Some((Expr::Text { value: pattern, .. }, values)) = args.split_first() else { return None };
    let (mut values, mut pieces, mut between, mut note) = (values.iter(), Vec::new(), String::new(), "");
    let mut letters = pattern.chars().peekable();
    while let Some(letter) = letters.next() {
        if letter != '%' {
            between.push(letter);
            continue;
        }
        if letters.next_if_eq(&'%').is_some() {
            between.push('%');
            continue;
        }
        let mut asked = String::new();
        let what = loop {
            match letters.next()? {
                letter if letter.is_alphabetic() => break letter,
                other => asked.push(other),
            }
        };
        let value = values.next()?;
        if !between.is_empty() {
            pieces.push(quoted(&between)?);
            between.clear();
        }
        pieces.push(match (what, asked.as_str()) {
            ('s' | 'd' | 'i', "") => as_text(value, kind),
            ('d' | 'i', wide) if wide.starts_with('0') => {
                let width = wide.parse::<usize>().ok().filter(|n| (2..=40).contains(n))?;
                format!("last_characters(join_text(\"{}\", {}), {width})", "0".repeat(width - 1), as_text(value, kind))
            }
            ('f', places) => {
                note = NO_ZEROS;
                format!("to_text(round_to({}, {}))", written(value), places.strip_prefix('.')?.parse::<u32>().ok()?)
            }
            _ => return None,
        });
    }
    if !between.is_empty() {
        pieces.push(quoted(&between)?);
    }
    if values.next().is_some() {
        return None;
    }
    Some(joined(pieces, args.len())?.saying(note))
}

/// A text of the reader's in double quotes, where nothing in it would end them.
fn quoted(text: &str) -> Option<String> {
    (!text.contains(['"', '\\'])).then(|| format!("\"{text}\""))
}

/// Pieces of text put together, or the one there is.
fn joined(pieces: Vec<String>, holds: usize) -> Option<Told> {
    match pieces.as_slice() {
        [] => None,
        [one] => Some(Told::words(one.clone(), holds)),
        several => Some(Told::word("join_text", format!("join_text({})", several.join(", ")), holds)),
    }
}

/// `format(day, "%b %Y")`: the grammar has no names of months and of weekdays.
fn named_part(x: &str, pattern: &str) -> Option<Told> {
    let asks = |marks: &[&str]| marks.iter().any(|mark| pattern.contains(mark));
    let (word, first, second) = if asks(&["%B", "%b", "MMM"]) {
        ("month", "January", "February")
    } else if asks(&["%A", "%a", "EEE"]) {
        ("weekday", "Monday", "Tuesday")
    } else {
        return None;
    };
    Some(
        Told::word("look_up", format!("look_up({word}({x}), 1, \"{first}\", 2, \"{second}\", otherwise missing)"), 2)
            .saying(format!(". The grammar has no names of its own for a {word}, so each one is written once")),
    )
}

/// `format(day, "%d/%m/%Y")`: the parts of a date in an order of the reader's own, each from its place
/// in `2026-01-05 10:20:30`.
fn a_date_as_text(x: &str, pattern: &str) -> Option<Told> {
    let from = |start: usize, count: usize| Some(format!("characters_from(to_text({x}), {start}, {count})"));
    let year = format!("first_characters(to_text({x}), 4)");
    let percent = pattern.contains('%');
    let julia = respell::language() == Some(Language::Julia);
    let (mut pieces, mut between, mut letters) = (Vec::new(), String::new(), pattern.chars().peekable());
    while let Some(letter) = letters.next() {
        if !(percent && letter == '%' || !percent && letter.is_ascii_alphabetic()) {
            between.push(letter);
            continue;
        }
        let part = if percent {
            match letters.next()? {
                'Y' => Some(year.clone()),
                'm' => from(6, 2),
                'd' => from(9, 2),
                'H' => from(12, 2),
                'M' => from(15, 2),
                'S' => from(18, 2),
                'y' => from(3, 2),
                'F' => from(1, 10),
                'T' => from(12, 8),
                _ => None,
            }
        } else {
            let mut long = 1;
            while letters.next_if_eq(&letter).is_some() {
                long += 1;
            }
            // Julia's `mm` is the month and `MM` the minute, the other way round from most.
            match (letter, long) {
                ('y' | 'Y', 4) => Some(year.clone()),
                ('y' | 'Y', 2) => from(3, 2),
                ('d' | 'D', 2) => from(9, 2),
                ('H', 2) => from(12, 2),
                ('m', 2) => if julia { from(6, 2) } else { from(15, 2) },
                ('M', 2) => if julia { from(15, 2) } else { from(6, 2) },
                ('s' | 'S', 2) => from(18, 2),
                _ => None,
            }
        }?;
        if !between.is_empty() {
            pieces.push(quoted(&between)?);
            between.clear();
        }
        pieces.push(part);
    }
    if !between.is_empty() {
        pieces.push(quoted(&between)?);
    }
    joined(pieces, 2)
}

/// `lag`, `lead` and `shift`: how many rows away, and what the rows with none there get.
fn a_row_away(name: &str, args: &[Expr], by_name: &mut Vec<(String, Expr)>) -> Told {
    let x = args.first().map(written).unwrap_or_else(|| "[x]".to_string());
    let away = match args.get(1) {
        None => Some(1),
        Some(n) => n.written_whole(),
    };
    // pandas looks the other way with a number below zero, and data.table with its `type`.
    let leads = name == "lead" || matches!(taken(by_name, "type"), Some(Expr::Text { value, .. }) if value == "lead");
    let ahead = leads != (away.unwrap_or(1) < 0);
    let rows = away.unwrap_or(1).abs().max(1);
    let word = if ahead { "following" } else { "previous" };
    let there = if rows == 1 { format!("{word}({x})") } else { format!("{word}({x}, {rows})") };
    let mut holds = if away.is_some() { 2 } else { 1 };
    let mut example = there.clone();
    if let (Some(given), true) = (args.get(2), away.is_some()) {
        holds = 3;
        if !matches!(given, Expr::Missing { .. }) {
            let none_there = match (ahead, rows) {
                (false, 1) => "row_number() is 1".to_string(),
                (false, _) => format!("row_number() <= {rows}"),
                (true, 1) => "row_number() is row_count()".to_string(),
                (true, _) => format!("row_number() > row_count() - {rows}"),
            };
            example = format!("when({none_there}, {}, otherwise {there})", written(given));
        }
    }
    // The order a `sort` gives is the only one there is.
    match args.get(3).cloned().or_else(|| taken(by_name, "order_by")) {
        Some(order) => Told::word(word, example, args.len())
            .saying(format!(". It reads the rows in the order they are in, so `sort {}` goes before it", written(&order))),
        None => Told::word(word, example, holds),
    }
}

/// `n_distinct(a, b)`: how many different rows those columns make.
fn different_rows(args: &[Expr]) -> Option<Told> {
    let mut names = read_groups();
    let groups = names.clone();
    for arg in args {
        let Expr::Column(c) = arg else { return None };
        if !names.contains(&c.text) {
            names.push(c.text.clone());
        }
    }
    let answer = match read_step() {
        Some(Step::Summarize { values, .. }) if values.len() == 1 => values[0].name.text.clone(),
        _ => "n".to_string(),
    };
    let bracketed = |names: &[String]| names.iter().map(|n| crate::parse::piece(n)).collect::<Vec<_>>().join(", ");
    let by = if groups.is_empty() { String::new() } else { format!(" by [{}]", bracketed(&groups)) };
    Some(Told::words(
        format!("then pick [{}] then drop_duplicates then summarize [{}] as row_count(){by}", bracketed(&names), crate::parse::piece(&answer)),
        args.len(),
    ))
}

/// Several questions, each with its answer, as `when` takes them.
///
/// R's binding hands `case_when`'s formulas on as their two sides, and Python's hands
/// numpy's `select` its two lists the same way. A question that is `yes` is the rest, as
/// R's `TRUE ~` is.
fn arms(pairs: &[Expr], otherwise: Option<String>) -> Option<String> {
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
        out.push(listed(pair));
    }
    if out.is_empty() {
        return None;
    }
    Some(match last {
        Some(o) => format!("when({}, otherwise {o})", out.join(", ")),
        None => format!("when({})", out.join(", ")),
    })
}

/// `cut`: a number told which band it is in, each band from above its low end up to its
/// high one.
fn bands(x: &str, args: &[Expr]) -> Told {
    let several = |at: usize| match args.get(at) {
        Some(Expr::Call { name, args, .. }) if name == "c" => args.as_slice(),
        _ => &[],
    };
    let ends: Vec<String> = several(1).iter().filter_map(|e| e.written_number()).map(|n| n.to_string()).collect();
    // With no names of the reader's, R's own: `(50,100]`.
    let names: Vec<String> = match several(2) {
        [] => ends.windows(2).map(|two| format!("\"({},{}]\"", two[0], two[1])).collect(),
        theirs => theirs.iter().map(written).collect(),
    };
    if ends.len() == names.len() + 1 && !names.is_empty() {
        let above = format!("{x} > {}, missing", ends[names.len()]);
        let bands = (0..names.len()).rev().map(|at| format!("{x} > {}, {}", ends[at], names[at]));
        return Told::words(format!("when({})", std::iter::once(above).chain(bands).collect::<Vec<_>>().join(", ")), args.len());
    }
    Told::words(format!("when({x} > 100, \"high\", {x} > 50, \"middle\", otherwise \"low\")"), 1)
}

/// A date read from text, with which part of it comes first where the reader's pattern or
/// lubridate's name says so.
fn read_as_a_date(word: &'static str, name: &str, x: &str, args: &[Expr]) -> Told {
    let pattern = args.iter().skip(1).find_map(|a| match a {
        Expr::Text { value, .. } => Some(value.trim_start_matches(['%', '-']).to_lowercase()),
        _ => None,
    });
    let first = |letters: [char; 2]| pattern.as_ref().is_some_and(|p| p.starts_with(letters));
    let order = if name.starts_with("mdy") || first(['m', 'b']) {
        ", \"month first\""
    } else if name.starts_with("dmy") || first(['d', 'e']) {
        ", \"day first\""
    } else {
        ""
    };
    Told::word(word, format!("{word}({x}{order})"), if pattern.is_some() { args.len() } else { 1 })
}

/// `substr` and the rest: where a part of a text starts, and where it ends.
///
/// R's `substr`, `substring` and `str_sub` say the last place, and SQL's how many
/// characters. The language of the sentence tells which one the reader means.
fn part_of_a_text(name: &str, x: &str, args: &[Expr]) -> Told {
    let whole = |at: usize| args.get(at).and_then(Expr::written_whole);
    let last_place = matches!(name, "str_sub" | "SubString") || respell::language() == Some(Language::R);
    let from = |start: i64, count: i64| Told::word("characters_from", format!("characters_from({x}, {start}, {count})"), 3);
    let end = |count: i64, holds: usize| Told::word("last_characters", format!("last_characters({x}, {count})"), holds);
    match (whole(1), args.len(), whole(2)) {
        (Some(start), 2, _) if start >= 1 => Told::word("characters_from", format!("characters_from({x}, {start})"), 2),
        (Some(start), 2, _) if start < 0 => end(-start, 2),
        (Some(1), 3, Some(count)) if count >= 0 => from(1, count),
        (Some(start), 3, Some(last)) if last_place && start >= 1 && last >= start => from(start, last - start + 1)
            .saying(format!(". The last number is how many characters, where `{name}` takes the last place")),
        (Some(start), 3, Some(-1)) if last_place && start < 0 => end(-start, 3),
        (Some(start), 3, Some(count)) if !last_place && start >= 1 && count >= 0 => {
            from(start, count).saying(". The last number is how many characters")
        }
        (Some(start), 3, Some(count)) if !last_place && start < 0 && count >= -start => end(-start, 3),
        (Some(start), 3, _) if start >= 1 => Told::word("characters_from", format!("characters_from({x}, {start}, ...)"), 3)
            .saying(". The last number is how many characters"),
        _ => Told::word("characters_from", format!("characters_from({x}, ..., ...)"), args.len())
            .saying(". It takes where to start, and how many characters"),
    }
}

/// `paste` and the rest: pieces of text put together, with something between them.
fn put_together(name: &str, args: &[Expr], by_name: &mut Vec<(String, Expr)>, kind: KindOf) -> Told {
    let as_text = |e: &Expr| as_text(e, kind);
    // `concat_ws` says what goes between them first.
    let (between, pieces) = match args.split_first() {
        Some((between, pieces)) if name == "concat_ws" => (Some(between.clone()), pieces),
        _ => (taken(by_name, "sep"), args),
    };
    let between = match between {
        Some(Expr::Text { value, .. }) if value.is_empty() => None,
        Some(other) => Some(written(&other)),
        None => (name == "paste").then(|| "\" \"".to_string()),
    };
    let texts: Vec<String> = pieces.iter().map(as_text).collect();
    let joined = match (&between, texts.as_slice()) {
        (_, []) => "join_text([x], \"-\", [y])".to_string(),
        (_, [alone]) => alone.clone(),
        (Some(between), texts) => format!("join_text({})", texts.join(&format!(", {between}, "))),
        (None, texts) => format!("join_text({})", texts.join(", ")),
    };
    // `paste(x, collapse = ", ")` goes down the rows.
    if let Some(between) = taken(by_name, "collapse") {
        // `sort(unique(x))` has `unique_count(x)` in it by now, and each value once is a step before.
        let (mut value, mut once) = (pieces.first(), false);
        while let (Some(Expr::Call { name, args, .. }), 1) = (value, pieces.len()) {
            match name.trim_start_matches('.') {
                "sort" | "sorted" | "rev" => {}
                "unique_count" | "distinct" => once = true,
                _ => break,
            }
            value = args.first();
        }
        let (joined, note) = match value {
            Some(value) if once => (as_text(value), ". It joins a value as often as it comes, and `drop_duplicates` before it leaves each one once"),
            _ => (joined, ""),
        };
        return Told::word("join_rows", format!("join_rows({joined}, {})", written(&between)), args.len()).saying(note);
    }
    match pieces {
        [alone] => Told::word("to_text", format!("to_text({})", written(alone)), args.len()),
        _ => Told::word("join_text", joined, args.len()),
    }
}

/// Whether a text says no more to another library's pattern than its own letters.
fn plain(value: &str) -> bool {
    !value.contains(['\\', '^', '$', '[', '(', '*', '|', '+', '?', '.', '{'])
}

/// `gsub`, `str_replace` and the rest: one text changed for another, inside a text.
fn changed_text(name: &str, args: &[Expr], by_name: &mut Vec<(String, Expr)>) -> Told {
    // R's `gsub` and `sub` take the text to look in last.
    let (x, old, new) = match args {
        [old, new, x] if matches!(name, "gsub" | "sub") => (Some(x), Some(old), Some(new)),
        [x, old, new, ..] => (Some(x), Some(old), Some(new)),
        [x, old] => (Some(x), Some(old), None),
        _ => (args.first(), None, None),
    };
    // stringr's `fixed("a.b")` and R's `fixed = TRUE` say that the pattern is a text.
    let (old, mut as_itself) = match old {
        Some(Expr::Call { name, args, .. }) if name == "fixed" && args.len() == 1 => (args.first(), true),
        other => (other, false),
    };
    let truth = |e: Option<Expr>| if let Some(Expr::Truth { value, .. }) = e { Some(value) } else { None };
    as_itself |= match (truth(taken(by_name, "fixed")), truth(taken(by_name, "regex"))) {
        (Some(fixed), _) => fixed,
        (_, Some(pattern)) => !pattern,
        _ => name == "replace",
    };
    // `gsub("[^0-9]", "", code)` leaves the digits.
    if let (Some(Expr::Text { value, .. }), Some(Expr::Text { value: put, .. }), Some(x), false) = (old, new, x, as_itself) {
        if put.is_empty() && matches!(value.as_str(), "[^0-9]" | "[^0-9]+" | "\\D" | "\\D+" | "[^[:digit:]]" | "[^[:digit:]]+") {
            return Told::word("digits_of", format!("digits_of({})", written(x)), args.len()).saying(". It answers with a number, and keeps a decimal point");
        }
    }
    let held = |e: Option<&Expr>| match e {
        Some(Expr::Text { value, .. }) if as_itself || plain(value) => Some(written(e?)),
        _ => None,
    };
    let subject = x.map(written).unwrap_or_else(|| "[x]".to_string());
    let (from, to) = (held(old), held(new));
    let example = format!(
        "replace_text({subject}, {}, {})",
        from.clone().unwrap_or_else(|| "\"...\"".to_string()),
        to.clone().unwrap_or_else(|| "\"...\"".to_string())
    );
    let mut told = Told::word("replace_text", example, args.len());
    if matches!(old, Some(Expr::Text { .. })) && from.is_none() {
        told.note.push_str(". `replace_text` reads text as itself, so a pattern cannot stand there");
    }
    if matches!(name, "sub" | "str_replace" | "str_remove") {
        told.note.push_str(&format!(". It changes the text wherever it stands, where `{name}` changes only the first"));
    }
    told
}

/// `str_split_i`, `split_part` and the rest: a text cut into pieces, and one of them.
fn cut_text(name: &str, x: &str, args: &[Expr]) -> Told {
    let by = match args.get(1) {
        Some(Expr::Text { value, .. }) if matches!(name, "split" | "split_part") || plain(value) => args.get(1).map(written),
        _ => None,
    };
    // Which piece is a number that some of them take, and R's own `strsplit(x, "-")[[1]][2]` comes as
    // `strsplit(x, "-", 2)`. The others give every piece.
    let names_one = matches!(name, "split_part" | "str_split_i" | "split" | "strsplit");
    let piece = args.get(2).and_then(Expr::written_whole).filter(|n| *n > 0 && names_one);
    let holds = 1 + by.is_some() as usize + (by.is_some() && piece.is_some()) as usize;
    let told = Told::word(
        "split_text",
        format!("split_text({x}, {}, {})", by.unwrap_or_else(|| "\"-\"".to_string()), piece.unwrap_or(1)),
        holds,
    );
    if piece.is_none() { told.saying(". The last number says which piece") } else { told }
}

/// lubridate's length of time as a number of days: `days(30)`, `weeks(2)`.
fn length_of_time(name: &str, args: &[Expr]) -> Option<String> {
    let [count] = args else { return None };
    match (name.trim_start_matches("lubridate."), count.written_whole()) {
        ("days" | "ddays", _) => Some(written(count)),
        ("weeks" | "dweeks", Some(n)) => Some((n * 7).to_string()),
        ("weeks" | "dweeks", None) => Some(format!("{} * 7", part(count))),
        _ => None,
    }
}

/// `[day] + days(30)`, told `days_after` with the reader's own date.
pub(crate) fn put_on_a_date(date: &Expr, op: Arith, length: &Expr) -> Option<String> {
    let (name, example) = days_from(date, op, length)?;
    Some(format!("there is no function called `{name}`; the grammar's word for it is `days_after`: `{example}`"))
}

/// The function that `[day] + days(30)` calls, and the sum as the grammar says it.
fn days_from(date: &Expr, op: Arith, length: &Expr) -> Option<(String, String)> {
    let Expr::Call { name, args, .. } = length else { return None };
    let days = length_of_time(name, args)?;
    let days = match (op, args[0].written_whole()) {
        (Arith::Add, _) => days,
        (Arith::Subtract, Some(_)) => format!("-{days}"),
        (Arith::Subtract, None) => format!("0 - {days}"),
        _ => return None,
    };
    Some((name.clone(), format!("days_after({}, {days})", written(date))))
}

/// What is said where a call counts in something other than days.
fn other_unit(args: &[Expr]) -> String {
    let unit = args.iter().find_map(|a| match a {
        Expr::Text { value, .. } if !matches!(value.to_lowercase().as_str(), "day" | "days" | "dd" | "d" | "auto") => Some(value),
        _ => None,
    });
    unit.map_or(String::new(), |unit| format!(". It counts days, and yours counts in `{unit}`"))
}

/// `difftime`, `datediff` and the rest: how far two dates are apart.
///
/// Most say the later date first, as a subtraction does, and the grammar the earlier. The
/// SQL that names the unit in front says the earlier one first too.
fn days_apart(name: &str, args: &[Expr], by_name: &mut Vec<(String, Expr)>) -> Told {
    let (start, end) = match args {
        [Expr::Text { .. }, start, end] | [end, start, ..] => (start, end),
        _ => return Told::word("days_between", "days_between([start], [end])".to_string(), args.len()),
    };
    let theirs: Vec<Expr> = args.iter().cloned().chain(taken(by_name, "units")).collect();
    let turned = !matches!(args.first(), Some(Expr::Text { .. })) && name != "timestampdiff";
    let first = if turned { ". The earlier date goes first" } else { "" };
    Told::word("days_between", format!("days_between({}, {})", written(start), written(end)), args.len())
        .saying(format!("{first}{}", other_unit(&theirs)))
}

/// **A function handed several columns is asked of each row** (2026-12-22).
/// `max(v, w)` was told `largest([v])` and `sum(v, w)` was told `total([v])`:
/// each example dropped the second column, and each word reads down a column,
/// where the reader asked across. `None` where only one column was handed.
pub(crate) fn across_the_row(name: &str, args: &[Expr]) -> Option<String> {
    let (args, by_name) = in_their_order(name, args);
    // `pmax(v, w, na.rm = TRUE)`: the word passes over a hole without being told.
    let passes = by_name.iter().any(|(n, v)| n == "na.rm" && matches!(v, Expr::Truth { value: true, .. }))
        || args.iter().any(|a| matches!(a, Expr::Truth { value: true, .. }));
    let args: Vec<Expr> = args.into_iter().filter(|a| !matches!(a, Expr::Truth { .. })).collect();
    let bare = ["np.", "numpy.", "pd."].iter().find_map(|p| name.strip_prefix(p)).unwrap_or(name);
    let written_out = |e: &Expr| matches!(e, Expr::Text { .. } | Expr::Decimal { .. }) || e.written_number().is_some();
    let columns = args.iter().filter(|a| !written_out(a)).count();
    // numpy's `maximum`, R's `pmax` and Julia's `max` compare with a number too: `pmax(v, 0)`.
    let pairwise = matches!(bare, "pmax" | "pmin" | "maximum" | "minimum" | "greatest" | "least" | "fmax" | "fmin" | "max" | "min");
    if args.len() < 2 || columns == 0 || (columns < args.len() && !pairwise) {
        return None;
    }
    // SQL's two and numpy's `fmax` pass over a hole, and so does a word that reads across.
    // The others answer missing where either side is.
    let passes = passes || matches!(bare, "greatest" | "least" | "fmax" | "fmin");
    let sum = || args.iter().map(part).collect::<Vec<_>>().join(" + ");
    // Columns alone are asked for by name, and the word reads across them.
    let named: Vec<String> = args.iter().filter_map(|a| if let Expr::Column(c) = a { Some(format!("\"{}\"", c.text)) } else { None }).collect();
    let across = |word: &str| (named.len() == args.len()).then(|| format!("`{word}(where name is in {{{}}})`", named.join(", ")));
    let choice = |word: &str, sign: &str, other: &str| match across(word) {
        Some(example) if passes => example,
        Some(example) => format!("{example}. It passes over a missing value, where `{name}` gives a missing answer"),
        None => {
            // The number is put in where the column falls short of it, so a hole in the column
            // stays one. A word that passes over holes takes the number there too. A second
            // value that can have a hole of its own is asked about it.
            let at = args.iter().position(|a| !written_out(a)).unwrap_or(0);
            let next = &args[if at == 0 { 1 } else { 0 }];
            let (a, b) = (written(&args[at]), written(next));
            let hole = if written_out(next) { String::new() } else { format!(" or {b} is missing") };
            let example = if passes {
                format!("when({a} {sign} {b}{hole}, {a}, otherwise {b})")
            } else {
                format!("when({a} {other} {b}{hole}, {b}, otherwise {a})")
            };
            let more = if args.len() > 2 { ". Make that a column first, then compare it with the next one the same way" } else { "" };
            format!("`{example}`{more}")
        }
    };
    Some(match bare {
        "sum" => format!("`{}`", sum()),
        "rowSums" | "sum_horizontal" => across("total")?,
        "mean" | "rowMeans" | "mean_horizontal" => across("average")?,
        "max" | "pmax" | "maximum" | "greatest" | "fmax" => choice("largest", ">", "<"),
        "min" | "pmin" | "minimum" | "least" | "fmin" => choice("smallest", "<", ">"),
        "max_horizontal" => across("largest")?,
        "min_horizontal" => across("smallest")?,
        _ => return None,
    })
}

/// **What another library has a function for and the grammar says in steps**
/// (2026-12-26). The value that comes most often is a count of each, put in
/// order, and the first of them, and each of the three steps is a word that a
/// reader has already. pandas' `value_counts` is the first two.
fn in_steps(name: &str, args: &[Expr]) -> Option<String> {
    // pandas' `price.nlargest(2)`.
    let largest = matches!(name, "nlargest" | "top_k");
    if let (true, Some(Expr::Column(column))) = (largest || matches!(name, "nsmallest" | "bottom_k"), args.first()) {
        let rows = args.get(1).and_then(Expr::written_whole).filter(|n| *n > 0).unwrap_or(5);
        let groups = read_groups();
        let by = if groups.is_empty() { String::new() } else { format!(" by [{}]", bracketed(&groups)) };
        let (end, down) = if largest { ("largest", " descending") } else { ("smallest", "") };
        return Some(format!(
            "The rows with the {end} `{}` are the first after a `sort`: `then sort [{}]{down} then take {rows}{by}`",
            written(&args[0]),
            crate::parse::piece(&column.text)
        ));
    }
    let counted = matches!(name, "value_counts" | "countmap" | "table");
    if !counted && !matches!(name, "mode" | "Mode" | "commonest") {
        return None;
    }
    let column = match args.first() {
        Some(Expr::Column(c)) => c.text.clone(),
        _ => "x".to_string(),
    };
    let groups = read_groups();
    let bracketed = |names: &[String]| names.iter().map(|n| crate::parse::piece(n)).collect::<Vec<_>>().join(", ");
    let each: Vec<String> = groups.iter().cloned().chain([column]).collect();
    let inside = if groups.is_empty() { String::new() } else { format!(" by [{}]", bracketed(&groups)) };
    // The answer's name beside a column that has it already.
    let rows = if each.iter().any(|name| name == "rows") { "times" } else { "rows" };
    let count = format!("then summarize [{rows}] as row_count() by [{}] then sort [{rows}] descending", bracketed(&each));
    Some(if counted {
        format!("How many rows each value has is a step of its own: `{count}`")
    } else {
        format!("The value that comes most often is found in three steps, and the first counts the rows of each: `{count} then take 1{inside}`")
    })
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
pub(crate) fn pattern_test(name: &str, args: &[Expr]) -> Option<String> {
    let yes = |e: Option<&Expr>| matches!(e, Some(Expr::Truth { value: true, .. }));
    let no = |e: Option<&Expr>| matches!(e, Some(Expr::Truth { value: false, .. }));
    let (subject, pattern, ignore, fixed, negate) = match name {
        // pandas' `.str.contains("^A")` reads a pattern unless it is told not to.
        "str_contains" if args.len() >= 2 && (no(args.get(2)) || matches!(&args[1], Expr::Text { value, .. } if !plain(value))) => {
            (&args[0], &args[1], no(args.get(2)), false, false)
        }
        "str_match_start" | "str_match_whole" if args.len() >= 2 => (&args[0], &args[1], no(args.get(2)), false, false),
        "grepl" if args.len() >= 2 => (&args[1], &args[0], yes(args.get(2)), yes(args.get(4)), false),
        "str_detect" if args.len() >= 2 => (&args[0], &args[1], false, false, yes(args.get(2))),
        // Julia's `occursin(r"^ab", code)`, and every other function of its that takes such a pattern.
        "Regex" if args.len() == 2 => (&args[0], &args[1], false, false, false),
        _ => return None,
    };
    // stringr's `fixed("W")` says the pattern is text, as R's `fixed = TRUE`.
    let (pattern, fixed) = match pattern {
        Expr::Call { name, args, .. } if name == "fixed" && args.len() == 1 => (&args[0], true),
        other => (other, fixed),
    };
    let subject = if ignore { format!("lower({})", written(subject)) } else { written(subject) };
    let (called, before, after) = match name {
        "str_contains" => ("str.contains", "", ""),
        "str_match_start" => ("str.match", "^", ""),
        "str_match_whole" => ("str.fullmatch", "^", "$"),
        _ => (name, "", ""),
    };
    let reads = if name == "Regex" { "a `Regex` is a pattern".to_string() } else { format!("`{called}` reads a pattern") };
    // **`grepl` is named as a pattern, never as a function nobody has**
    // (2026-12-08): R has `grepl`. Each test is shown whole, so each is
    // respelled whole.
    let three = format!("`{subject} contains \"...\"`, `{subject} starts with \"...\"` or `{subject} ends with \"...\"`");
    let Expr::Text { value, .. } = pattern else {
        return Some(format!(
            "{reads}, and the grammar reads none. Its tests read text as itself, written in double quotes: {three}"
        ));
    };
    let value = if ignore { value.to_lowercase() } else { value.clone() };
    let value = format!("{before}{}{after}", value.strip_prefix(before).unwrap_or(&value));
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
            "{reads}, and the grammar reads none, and `{}` asks more of the text than its tests can. They read text as itself: {three}. A test that needs a pattern is made in R, Python or Julia, as a column of yes and no, before the pipeline",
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
        "{reads}, and the grammar reads none, so the text is read as itself: `{example}`"
    ))
}

/// stringr's `str_extract(code, "[A-Z]+")` and pandas' `.str.extract`: the part of a text that a
/// pattern finds. The grammar finds a part by its place, or by what the text is cut at.
fn part_by_pattern(name: &str, args: &[Expr]) -> Option<String> {
    let pattern = match args.get(1) {
        Some(Expr::Text { value, .. }) => Some(value.as_str()),
        _ => None,
    };
    if !matches!(name, "str_extract" | "str_extract_all" | "str_match" | "str_match_all" | "regmatches") || all_digits(pattern) {
        return None;
    }
    let x = args.first().map(written).unwrap_or_else(|| "[x]".to_string());
    Some(format!(
        "`{name}` reads a pattern, and the grammar reads none. A part of a text is found by its place, `characters_from({x}, 1, 3)`, by what the text is cut at, `split_text({x}, \"-\", 1)`, or as the digits in it, `digits_of({x})`"
    ))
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
/// stringr, pandas and polars call them. A pattern leaves a gap in the example,
/// `str_starts(x, "[A-Z]")`, because these words read text as itself, and so does
/// another library's call. Any other value stays as the reader wrote it.
fn question_between(name: &str, args: &[Expr]) -> Option<String> {
    let subject = args.first().map(written).unwrap_or_else(|| "[x]".to_string());
    let text = |word: &str| {
        let value = match args.get(1) {
            Some(Expr::Text { value, .. }) if value.contains(['"', '\\', '^', '$', '[', '(', '*', '|']) => None,
            Some(other) if foreign(other).is_empty() => Some(written(other)),
            _ => None,
        };
        Some(format!("this question about text is written `{subject} {word} {}`", value.unwrap_or_else(|| "\"...\"".to_string())))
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
