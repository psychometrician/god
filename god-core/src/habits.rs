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
    read_groups, read_step, replace_in, replace_in_step, rows_in_order, said, type_of, written, Schema, Type,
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
    /// What the example does not hold, named after it.
    fn leaving_out(mut self, left: Vec<String>) -> Told {
        if !left.is_empty() {
            let takes = match self.word {
                Some(word) => format!("`{word}` takes nothing like it"),
                None => "the grammar has nothing like it".to_string(),
            };
            let left: Vec<String> = left.iter().map(|one| format!("`{one}`")).collect();
            self.note.push_str(&format!(". The example leaves out {}, because {takes}", left.join(" and ")));
        }
        self
    }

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

    /// Something more, behind what is said already.
    fn also(mut self, note: impl AsRef<str>) -> Told {
        self.note.push_str(note.as_ref());
        self
    }
}

/// What stands behind another library's verb, as the text form writes it: `count [shop] descending`, `slice_max [price], 3 by [shop]`,
/// `semi_join vip by [customer]`. An R package hands its reader's arguments on in the same words.
#[derive(Default)]
pub(crate) struct Behind {
    /// The columns and the values, as a `by` and a `sort` take them, `[shop, customer]` or `[shop], year([day])`, and whether there
    /// are several.
    pub(crate) columns: Option<String>,
    pub(crate) several: bool,
    /// The ones that are given a name on the way, `[year] as year([day])`: a step before this one makes them.
    pub(crate) made: Option<String>,
    pub(crate) by: Option<String>,
    pub(crate) number: Option<String>,
    pub(crate) table: Option<String>,
    /// dplyr's `count(shop, name = "orders", wt = price, sort = TRUE)`.
    pub(crate) called: Option<String>,
    pub(crate) value: Option<String>,
    pub(crate) descending: bool,
    /// dplyr's `with_ties = FALSE`.
    pub(crate) no_ties: bool,
    /// tidyr's `fill(price, .direction = "up")`.
    pub(crate) up: bool,
}

/// What the grammar calls a verb of dplyr's, tidyr's, pandas', polars', SQL's or DataFrames.jl's, as
/// the rest of a sentence that begins with the verb they wrote. `None` for a word that nobody has.
///
/// **Only where the two do the same thing to a table.** `sample` and `explode` have no verb here, and
/// are told all the verbs there are.
pub(crate) fn told_a_verb(word: &str, behind: &Behind) -> Option<String> {
    // Where the verb alone does something else, the rest is said beside it (2026-12-27). `inner_join(vip)` keeps the rows with a
    // partner alone, and was told `join`, which keeps every row.
    let beside = match word {
        "inner_join" | "innerjoin" | "merge" => ", and `unmatched \"none\"` keeps only the rows with a partner",
        "full_join" | "outer_join" | "outerjoin" => ", and `unmatched \"both\"` keeps every row of both tables",
        "right_join" | "rightjoin" => ". Keeping every row of the other table is the same join, starting from the other table",
        "transmute" => ", and a `pick` after it leaves the other columns out",
        "relocate" => ", with `all_but` for the other columns",
        "rename_with" => ", which makes each new name from the old one, `name`",
        "union" => ", and `drop_duplicates` after it keeps each row once",
        "expand" | "crossing" => ", which keeps the table's own rows too",
        _ => "",
    };
    if let Some(verb) = verb_for(word) {
        return Some(format!("The grammar's word for it is `{verb}`{beside}"));
    }
    let said = |part: &Option<String>, otherwise: &str| part.clone().unwrap_or(otherwise.to_string());
    let group = said(&behind.columns, "[group]");
    let made = behind.made.as_ref().map(|columns| format!("add {columns} then ")).unwrap_or_default();
    let column = said(&behind.columns.clone().filter(|_| !behind.several), "[column]");
    let by = behind.by.as_ref().map(|keys| format!(" by {keys}")).unwrap_or_default();
    let table = said(&behind.table, "other_table") + if by.is_empty() { "" } else { "," } + &by;
    let first = |order: &str, ties: bool| {
        let ties = if ties && !behind.no_ties { " with ties" } else { "" };
        // `nlargest(3, ["price", "id"])` sorts by each of them the same way round.
        let named = behind.columns.as_deref().and_then(|columns| columns.strip_prefix('[')?.strip_suffix(']')).filter(|names| behind.several && !names.contains('['));
        let keys = named.map_or(format!("{column}{order}"), |names| names.split(", ").map(|name| format!("[{name}]{order}")).collect::<Vec<_>>().join(", "));
        format!("`sort {keys} then take {}{by}{ties}`", said(&behind.number, "5"))
    };
    let rows = said(&behind.called, "[rows]");
    let counted = behind.value.as_ref().map_or("row_count()".to_string(), |value| format!("total({value})"));
    let sorted = if behind.descending { format!(" then sort {rows} descending") } else { String::new() };
    Some(match word {
        "group_by" | "groupby" | "groupBy" => format!("The groups go at the end of the step that works on them: `{made}summarize [rows] as row_count() by {group}`"),
        "ungroup" => "The groups are named in the step that works on them, so there is nothing to undo. Leave it out".to_string(),
        "rowwise" => "`add` works on each row by itself, so it is not needed. Leave it out".to_string(),
        // dplyr's `tally(price)` adds up that column, and `count(price)` counts the rows of each price.
        "tally" if behind.columns.is_some() && !behind.several && behind.value.is_none() => {
            format!("To add up a column: `summarize {rows} as total({column}){by}`")
        }
        "count" | "value_counts" | "tally" => match (&behind.columns, &behind.value) {
            (None, Some(_)) => format!("To add up a column: `summarize {rows} as {counted}`, with a `by` for the ones of each group"),
            (None, None) => format!("To count the rows: `summarize {rows} as {counted}`, with a `by` for the ones of each group"),
            (_, None) => format!("To count the rows of each group: `{made}summarize {rows} as {counted} by {group}{sorted}`"),
            _ => format!("To add up the values of each group: `{made}summarize {rows} as {counted} by {group}{sorted}`"),
        },
        "add_count" => format!("To put the count of its group beside each row: `{made}add {rows} as {counted} by {group}{sorted}`"),
        "drop" => format!("To leave columns out: `pick all_but {}`", said(&behind.columns, "[column]")),
        "fill" | "ffill" | "forward_fill" | "bfill" | "backward_fill" => {
            let names = said(&behind.columns, "[column]");
            let each: Vec<String> = names.trim_matches(['[', ']']).split(", ").map(|name| format!("[{name}] as latest([{name}])")).collect();
            let each = each.join(", ");
            if behind.up || word.starts_with('b') {
                return Some(format!(
                    "`latest` gives an empty cell the value above it. For the one below, the order is turned round first: `sort [when] descending then add {each}{by}`"
                ));
            }
            let sorted = if behind.columns.is_none() { " after a `sort`" } else { "" };
            format!("To give an empty cell the value above it, use `latest`{sorted}: `add {each}{by}`")
        }
        "semi_join" | "semijoin" => format!("To keep the rows that have a match: `keep where matching({table})`"),
        "anti_join" | "antijoin" => format!("To keep the rows that have no match: `keep where not matching({table})`"),
        "slice_max" | "top_n" => format!("The largest come first after a `sort`: {}", first(" descending", true)),
        "nlargest" | "top_k" => format!("The largest come first after a `sort`: {}", first(" descending", false)),
        "slice_min" => format!("The smallest come first after a `sort`: {}", first("", true)),
        "nsmallest" | "bottom_k" => format!("The smallest come first after a `sort`: {}", first("", false)),
        _ => return None,
    })
}

/// The grammar's verb for another library's, or `None` where no one verb is the word for it.
pub(crate) fn verb_for(word: &str) -> Option<&'static str> {
    Some(match word {
        "filter" | "where" | "query" | "subset" | "having" => "keep",
        "select" | "relocate" => "pick",
        "mutate" | "transmute" | "assign" | "with_columns" | "with_column" | "withColumn" | "transform" | "insertcols" => "add",
        "arrange" | "order" | "order_by" | "orderBy" | "sort_values" | "sort_by" => "sort",
        "summarise" | "aggregate" | "agg" | "combine" => "summarize",
        "distinct" | "unique" | "dropDuplicates" => "drop_duplicates",
        "head" | "limit" | "top" | "slice_head" | "slice" => "take",
        "tail" | "slice_tail" => "take_last",
        "left_join" | "inner_join" | "full_join" | "outer_join" | "right_join" | "merge" | "leftjoin" | "innerjoin" | "outerjoin" | "rightjoin" => "join",
        "union" | "union_all" | "bind_rows" | "rbind" | "concat" | "append" | "vstack" | "vcat" => "add_rows",
        "pivot_longer" | "melt" | "unpivot" | "gather" | "stack" => "lengthen",
        "pivot_wider" | "pivot" | "pivot_table" | "spread" | "unstack" | "dcast" => "widen",
        "fillna" | "fill_null" | "replace_na" => "fill_missing",
        "dropna" | "drop_na" | "drop_nulls" | "dropmissing" => "drop_missing",
        "complete" | "expand" | "crossing" => "add_combinations",
        "rename_with" => "rename",
        _ => return None,
    })
}

/// R's and purrr's functions that give each value to a function of the reader's own.
fn runs_a_function(name: &str) -> bool {
    matches!(
        name,
        "sapply" | "lapply" | "vapply" | "mapply" | "map" | "map_dbl" | "map_int" | "map_chr" | "map_lgl" | "map_vec"
            | "map2" | "map2_dbl" | "map2_int" | "map2_chr" | "map2_lgl" | "map2_vec" | "apply" | "map_elements"
    )
}

thread_local! {
    /// How many calls are being told, one inside another.
    static TOLD: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// How many were told for this sentence.
    static ASKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// What the last message is about, where that is more than the call it was asked for.
    static ABOUT: std::cell::Cell<Option<Span>> = const { std::cell::Cell::new(None) };
    /// The columns whose missing values a `first` or a `last` of the reader's passes over, and the grammar's does not.
    static PASSED_OVER: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    /// The table that the sentence starts from, and its columns, for a line that a reader runs before it.
    static FROM: std::cell::RefCell<(String, Schema)> = const { std::cell::RefCell::new((String::new(), Schema { columns: Vec::new() })) };
}

/// A new sentence is read. A line of it is checked in its turn, and what was told of the reader's own stays.
pub(crate) fn begin_reading() {
    PASSED_OVER.with(|columns| columns.borrow_mut().clear());
}

/// A new sentence is checked, and nothing of it has been told.
pub(crate) fn begin(table: &str, input: &Schema) {
    ASKED.with(|n| n.set(0));
    FROM.with(|from| *from.borrow_mut() = (table.to_string(), input.clone()));
}

/// `first(na.omit([sky]))` and `first([sky][!is.na([sky])])`: the grammar's word, the column, and where the part inside it stands (2026-12-28).
///
/// It was told `first([sky])`, which gives the missing value where one stands first.
fn the_first_there_is(e: &Expr) -> Option<(&'static str, &Expr, Span)> {
    let Expr::Call { name, args, .. } = e else { return None };
    let word = match bare_name(name) {
        "first" => "first",
        "last" => "last",
        _ => return None,
    };
    let [Expr::Call { name, args, span }] = args.as_slice() else { return None };
    let is_there = |question: &Expr, of: &Expr| match question {
        Expr::IsMissing { inner, negated: true, .. } => written(inner) == written(of),
        Expr::Not { inner, .. } => match &**inner {
            Expr::IsMissing { inner, negated: false, .. } => written(inner) == written(of),
            Expr::Call { name, args, .. } => matches!(bare_name(name), "is.na" | "isna" | "isnull" | "is_null") && args.len() == 1 && written(&args[0]) == written(of),
            _ => false,
        },
        Expr::Call { name, args, .. } => matches!(bare_name(name), "notna" | "notnull" | "is_not_null") && args.len() == 1 && written(&args[0]) == written(of),
        _ => false,
    };
    let of = match (bare_name(name), args.as_slice()) {
        ("skipmissing" | "na.omit" | "dropna" | "drop_nulls" | "drop_nans", [of]) => of,
        (SOME_OF | "filter" | "kept_where", [of, question]) if is_there(question, of) => of,
        _ => return None,
    };
    matches!(of, Expr::Column(_)).then_some((word, of, *span))
}

/// What is said of a `first` that was told for one that passes over a missing value, and the column kept for the line.
fn passing_over(word: &str, column: &Expr) -> String {
    let column = written(column);
    PASSED_OVER.with(|columns| {
        let mut columns = columns.borrow_mut();
        if !columns.contains(&column) {
            columns.push(column.clone());
        }
    });
    format!(". `{word}` gives a missing value where one stands {word}. `drop_missing {column}` in a step before takes those rows out, and a group with no `{column}` at all")
}

/// The step in front of the `sort` that takes out the rows a `first` of the reader's passes over. A step with another value counts those rows too,
/// so the reader is only told of it there.
pub(crate) fn taken_out_first(step: &Step) -> String {
    let columns = PASSED_OVER.with(|columns| columns.borrow().join(", "));
    match step {
        Step::Summarize { values, .. } if values.len() == 1 && !columns.is_empty() => format!("drop_missing [{}] then ", columns.replace(['[', ']'], "")),
        _ => String::new(),
    }
}

/// The columns of the table that the sentence starts from, with what each holds, but for those that the sentence `made` over.
///
/// **What is told while a sentence is read knows no more of its columns than this** (2026-12-27). With nothing known,
/// `by = format(at, "%Y-%m-%d")` was told `to_text(at)`, which has the clock in it, and counted each minute for itself.
pub(crate) fn known_but(made: &[String]) -> Schema {
    FROM.with(|from| Schema { columns: from.borrow().1.columns.iter().filter(|(name, _)| !made.contains(name)).cloned().collect() })
}

/// A column of the table that the sentence starts from as the reader's own language names it, `d$t`, `d["t"]` or `d.t`, with
/// that language. `None` where the pipeline made the column, or where one of the two has no plain name.
pub(crate) fn before_the_pipeline(column: &Expr) -> Option<(String, Language)> {
    let Expr::Column(column) = column else { return None };
    let plain = |name: &str| !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_') && !name.starts_with(|c: char| c.is_ascii_digit());
    let (table, ours) = FROM.with(|from| (from.borrow().0.clone(), from.borrow().1.columns.iter().any(|(name, _)| *name == column.text)));
    let language = respell::language()?;
    if !ours || !plain(&table) || !plain(&column.text) {
        return None;
    }
    let held = match language {
        Language::R => format!("{table}${}", column.text),
        Language::Python => format!("{table}[\"{}\"]", column.text),
        Language::Julia => format!("{table}.{}", column.text),
    };
    Some((held, language))
}

/// The line that changes a column of text to dates before the pipeline, with the pattern that its dates are written in.
///
/// pandas needs none where it is empty. Julia reads `26` as the year 26, so the thousands are added there.
pub(crate) fn dates_read_before(column: &Expr, pattern: &str, with_time: bool, two_digits: bool, how: Beforehand) -> Option<String> {
    let (column, language) = before_the_pipeline(column)?;
    let mut pattern = date_marks(pattern);
    // What is read stands on the right of the line, and the column that holds it on the left.
    let held = match (how, language) {
        // R reads no date without a day.
        (Beforehand::NoDay, Language::R) => {
            pattern = format!("%d {pattern}");
            format!("paste(1, {column})")
        }
        (Beforehand::AsItIs | Beforehand::NoDay, _) => column.clone(),
        (Beforehand::ShortSeptember, Language::R) => format!("sub(\"Sept\\\\b\", \"Sep\", {column})"),
        (Beforehand::ShortSeptember, Language::Python) => format!("{column}.str.replace(r\"Sept\\b\", \"Sep\", regex=True)"),
        (Beforehand::ShortSeptember, Language::Julia) => format!("passmissing(replace).({column}, r\"Sept\\b\" => \"Sep\")"),
        (Beforehand::NoEndings, Language::R) => format!("sub(\"([0-9])(st|nd|rd|th)\", \"\\\\1\", {column})"),
        (Beforehand::NoEndings, Language::Python) => format!("{column}.str.replace(r\"([0-9])(st|nd|rd|th)\", r\"\\1\", regex=True)"),
        (Beforehand::NoEndings, Language::Julia) => format!("passmissing(replace).({column}, r\"([0-9])(st|nd|rd|th)\" => s\"\\1\")"),
    };
    Some(match (language, with_time) {
        (Language::R, false) => format!("{column} <- as.Date({held}, \"{pattern}\")"),
        (Language::R, true) => format!("{column} <- as.POSIXct({held}, format = \"{pattern}\", tz = \"UTC\")"),
        (Language::Python, _) if pattern.is_empty() => format!("{column} = pd.to_datetime({held})"),
        (Language::Python, _) => format!("{column} = pd.to_datetime({held}, format=\"{pattern}\")"),
        (Language::Julia, _) => {
            let word = if with_time { "DateTime" } else { "Date" };
            let thousands = if two_digits { " .+ Year(2000)" } else { "" };
            format!("{column} = passmissing({word}).({held}, dateformat\"{pattern}\"){thousands}")
        }
    })
}

/// What is done to a text before it is read as a date: nothing, a day is put in front of `Jan 2026`, or the letters behind the day of
/// `3rd December 2026` go out, or `Sept` is written `Sep`.
#[derive(Clone, Copy)]
pub(crate) enum Beforehand {
    AsItIs,
    NoDay,
    NoEndings,
    ShortSeptember,
}

/// **Whether a text is a number is asked of the table first** (2026-12-27): `code.str.isdigit()`, and `!is.na(as.numeric(code))`.
///
/// It was told `to_number([code]) is not missing`, and `to_number` stops at the first text that is no number, which is the row that the
/// question is about. No word of the grammar's asks it.
fn whether_it_is_a_number(name: &str, args: &[Expr], span: Span, kind: KindOf) -> Option<String> {
    let bare = bare_name(name);
    let of = args.first()?;
    let digits = bare == "all_digits";
    let mut asks_whether = digits;
    if matches!(bare, "as.numeric" | "as.double" | "as.integer" | "to_numeric" | "parse_number" | "tryparse") && matches!(kind(of), Some(Type::Text)) {
        if let Some(step) = read_step() {
            crate::check::values_in(&step).into_iter().for_each(|value| {
                value.walk(&mut |e| asks_whether |= matches!(e, Expr::IsMissing { inner, .. } if inner.span() == span));
            });
        }
    }
    if !asks_whether {
        return None;
    }
    let line = before_the_pipeline(of).map(|(held, language)| {
        let (table, _) = held.split_once(['$', '[', '.']).unwrap_or((&held, ""));
        match language {
            Language::R => format!("{table}$is_number <- !is.na(suppressWarnings(as.numeric({held})))"),
            Language::Python if digits => format!("{table}[\"is_number\"] = {held}.str.isdigit()"),
            Language::Python => format!("{table}[\"is_number\"] = pd.to_numeric({held}, errors=\"coerce\").notna()"),
            Language::Julia => format!("{table}.is_number = [!ismissing(text) && tryparse(Float64, text) !== nothing for text in {held}]"),
        }
    });
    let first = "no word here asks whether a text is a number, and `to_number` stops at the first one that is not. Make that column before the pipeline";
    Some(match line {
        Some(line) => format!("{first}, and use it as `[is_number]`: `{line}`"),
        None => format!("{first}, as a column of yes and no"),
    })
}

/// The marks of a date's pattern as the reader's language writes them: `%d-%b-%Y`, and `dd-u-yyyy` in Julia.
pub(crate) fn date_marks(pattern: &str) -> String {
    if respell::language() != Some(Language::Julia) {
        return pattern.to_string();
    }
    [
        ("%Y", "yyyy"), ("%y", "yy"), ("%m", "mm"), ("%d", "dd"), ("%b", "u"), ("%B", "U"), ("%H", "HH"), ("%M", "MM"), ("%S", "SS"),
        ("%a", "e"), ("%A", "E"), ("%I", "II"), ("%p", "p"),
    ]
        .iter()
        .fold(pattern.to_string(), |text, (from, to)| text.replace(from, to))
}

/// `as.Date(t, "%d-%b-%y")`, and the same of pandas' and of Julia's: a date written with a month's name or with two digits of the
/// year, which `to_date` does not read (2026-12-27).
///
/// It was told `to_date(t, "day first")`, which was refused at the first row with the four digits of a year, and nothing more. The
/// format is in the reader's own call, so what to do is known before a row is read.
fn a_date_to_read_before(name: &str, args: &[Expr], by_name: &[(String, Expr)]) -> Option<String> {
    let given = |a: &Expr| match a {
        Expr::Text { value, .. } => Some(value.clone()),
        _ => None,
    };
    let texts: Vec<String> = args.iter().skip(1).chain(by_name.iter().filter(|(n, _)| n == "format").map(|(_, v)| v)).filter_map(given).collect();
    // polars says which of the two it makes in front of the pattern, `.str.strptime(pl.Date, "%d-%b-%y")`.
    let kind = texts.iter().find(|text| matches!(text.as_str(), "Date" | "Datetime"));
    let word = if kind.is_some_and(|kind| kind == "Date") { "to_date" } else { date_word(name)? };
    // `pd.to_datetime` is told in Python itself, so a name that comes here is a method of polars'.
    read_by_a_pattern(word, args.first()?, texts.iter().find(|text| Some(*text) != kind)?, true).map(|told| format!("={told}"))
}

/// What is told of a pattern, `"%d-%b-%y"` or `"%Y%m%d"`, given to a word of the grammar that takes which part comes first.
pub(crate) fn another_pattern(word: &str, of: &Expr, pattern: &str) -> Option<String> {
    let flat = || each_by_its_place(&written(of), &pattern.trim_start_matches(['%', '-']).to_lowercase());
    read_by_a_pattern(word, of, pattern, false)
        .or_else(|| flat().map(|line| format!("`{word}` reads the parts of a date with something between them. Each of yours is found by its place: `{line}`")))
}

/// What is told of a pattern that the grammar has no word for, with a month's name or two digits of the year in it.
fn read_by_a_pattern(word: &str, of: &Expr, pattern: &str, polars: bool) -> Option<String> {
    let julia = respell::language() == Some(Language::Julia) && !pattern.contains('%');
    let month = if julia { pattern.contains(['u', 'U']) } else { ["%b", "%B", "%h"].iter().any(|mark| pattern.contains(mark)) };
    let year = if julia { pattern.contains("yy") && !pattern.contains("yyyy") } else { pattern.contains("%y") };
    if !month && !year {
        return None;
    }
    let what = match (month, year) {
        (true, true) => "a month's name or a year in two digits",
        (true, false) => "a month's name",
        _ => "a year in two digits",
    };
    let line = match respell::language() {
        Some(Language::Python) if polars => FROM.with(|from| {
            let table = from.borrow().0.clone();
            let Expr::Column(column) = of else { return None };
            before_the_pipeline(of)?;
            Some(format!("{table} = {table}.with_columns(pl.col(\"{}\").str.{word}(\"{pattern}\"))", column.text))
        }),
        Some(Language::Julia) if julia => before_the_pipeline(of).map(|(held, _)| {
            let thousands = if year { " .+ Year(2000)" } else { "" };
            format!("{held} = passmissing({}).({held}, dateformat\"{pattern}\"){thousands}", if word == "to_date" { "Date" } else { "DateTime" })
        }),
        _ => dates_read_before(of, pattern, word == "to_datetime", year, Beforehand::AsItIs),
    };
    Some(match line {
        Some(line) => format!("`{word}` does not read {what}. Read the column before the pipeline: `{line}`"),
        None => format!("`{word}` does not read {what}. Make it a column of dates before the pipeline"),
    })
}

/// The grammar's word for another library's that reads a date, or a date and a time, out of a text.
fn date_word(name: &str) -> Option<&'static str> {
    match name {
        "Date" | "as.Date" | "as_date" | "parse_date" | "as.IDate" => Some("to_date"),
        "DateTime" | "to_datetime" | "as.POSIXct" | "as.POSIXlt" | "as_datetime" | "strptime" | "fast_strptime" | "to_timestamp" | "parse_datetime" => Some("to_datetime"),
        _ => None,
    }
}

/// The whole of the message for a function the grammar has not, where another library has
/// one of that name. A method, `.rank`, is told as one.
///
/// A call inside a call is told on the way, and so is one inside that. No sentence that a person writes goes twelve deep, so a
/// step that comes back to itself ends there, with the list of the grammar's words, and never with a full stack.
///
/// A call that has no line is asked about again at every level above it. Five such calls, one inside the other, made 38,500
/// questions and took 1.5 seconds. A sentence that a person writes makes fewer than 50, so 1,000 is the end.
pub(crate) fn told(name: &str, args: &[Expr], span: Span, schema: &Schema) -> Option<String> {
    let deep = TOLD.with(|n| n.replace(n.get() + 1));
    let asked = ASKED.with(|n| n.replace(n.get() + 1));
    let said = if deep < 12 && asked < 1_000 { told_of(name, args, span, schema) } else { None };
    TOLD.with(|n| n.set(deep));
    said
}

/// The part that the last message is about: `wday(day) == 1`, where the refusal was asked for `wday(day)`.
pub(crate) fn about(asked: Span) -> Span {
    ABOUT.with(|about| about.take()).unwrap_or(asked)
}

fn told_of(name: &str, args: &[Expr], span: Span, schema: &Schema) -> Option<String> {
    let kind: KindOf = &|e| type_of(e, schema).ok();
    ABOUT.with(|about| about.set(None));
    if let Some(said) = whether_it_is_a_number(name, args, span, kind) {
        return Some(said);
    }
    // `day.dt.weekday.isin([5, 6])`: the numbers are other days here.
    let asked = Expr::Call { name: name.to_string(), args: args.to_vec(), span };
    if let Some((_, args)) = its_first_is_a_weekday(&asked) {
        let counts = holds_a_weekday(&args).then(|| format!(". `weekday`{COUNTS_FROM_MONDAY}")).unwrap_or_default();
        return told_of(name, &args, span, schema).map(|said| format!("{said}{counts}"));
    }
    let method = name.starts_with('.');
    let none = if method {
        format!("a column has no method called `{}`", name.trim_start_matches('.'))
    } else if name == SOME_OF {
        BRACKETS.to_string()
    } else if name == "c" {
        ONE_AFTER_ANOTHER.to_string()
    } else {
        format!("there is no function called `{name}`")
    };
    if let Some(said) = the_clock_first(name, args, schema) {
        return Some(format!("{none}{said}"));
    }
    if let Some((word, column)) = inside_a_first(span) {
        return Some(format!("{none}. The grammar says it with the words it has: `{}`{}", written(&column), passing_over(word, &column)));
    }
    let name = bare_name(name);
    // R's `anyNA(fee)` is its `any(is.na(fee))`.
    if let ("anyNA", [of]) = (name, args) {
        return told_of("any", &[Expr::IsMissing { inner: Box::new(of.clone()), negated: false, span }], span, schema);
    }
    if let (false, Some(said)) = (matches!(name, "any" | "all" | "every"), beside_a_question_of_many(schema)) {
        return Some(said);
    }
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
    // What stands inside the question is in the grammar's words too: `shop.str.lower().isin(["a"])`.
    let (mut asked, mut inner) = (ordered.clone(), String::new());
    // `all(skipmissing(rain .> 5))` says what `na.rm = TRUE` says, and it is heard before the words inside are put into the grammar's.
    let of_many = matches!(name, "any" | "all" | "every");
    let skipped = of_many && asked.iter_mut().fold(false, |found, arg| past_the_gaps(arg) || found);
    if name == "any" {
        asked.iter_mut().for_each(|arg| *arg = among_some(arg).unwrap_or_else(|| arg.clone()));
    }
    asked.iter_mut().filter(|arg| holds_another_librarys(arg)).for_each(|arg| in_our_words(arg, &mut inner, kind));
    // `any(rain > 5, na.rm = TRUE)` says what becomes of a missing value.
    let passed_over = skipped || by_name.iter().any(|(n, v)| n == "na.rm" && matches!(v, Expr::Truth { value: true, .. }));
    if passed_over && of_many {
        asked.push(Expr::Call { name: format!("{GIVEN_BY_NAME}na.rm"), args: vec![Expr::Truth { value: true, span }], span });
    }
    if let Some(message) = a_question(name, &asked, span, schema) {
        if another_librarys_left(&asked) {
            return None;
        }
        let answers = answering_a_hole(message, &by_name, span);
        let message = keeping_the_holes(name, answers, span) + &inner;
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
    // `np.minimum(price.isna(), 200)`: what stands inside is in the grammar's words first.
    let (mut across, mut inside) = (args.to_vec(), String::new());
    across.iter_mut().filter(|arg| holds_another_librarys(arg)).for_each(|arg| in_our_words(arg, &mut inside, kind));
    if let Some(example) = across_the_row(name, &across) {
        if another_librarys_left(&across) {
            return None;
        }
        return Some(format!("{none}. Across the columns of each row, the grammar writes it out: {example}{inside}"));
    }
    if let Some(message) = other_length(name, args, Arith::Add, "[date]", kind) {
        return Some(message);
    }
    if let Some(steps) = in_steps(name, args, kind) {
        return Some(format!("{none}. {steps}"));
    }
    // `wday(day) == 1`: the number beside the call is told with it.
    if let Some((asked, ours)) = read_step().and_then(|step| beside_a_number(&step, span)) {
        let mut ours = ours;
        let mut inner = String::new();
        in_our_words(&mut ours, &mut inner, kind);
        if !holds_theirs(&ours) {
            ABOUT.with(|about| about.set(Some(asked)));
            let (says, counts) = match asked_of(&ours) {
                Some("weekday") => ("; the grammar's word for it is `weekday`", format!(". It{COUNTS_FROM_MONDAY}")),
                Some("month") => ("; the grammar's word for it is `month`", ". It gives a number".to_string()),
                _ => (". The grammar says it with the words it has", String::new()),
            };
            return Some(format!("{none}{says}: `{}`{counts}{inner}", written(&ours)));
        }
    }
    // `ceiling_date(day, "month") - 1` is told whole, because the two together mean the last day of a month.
    if let Some((asked, last)) = read_step().and_then(|step| the_day_before(&step, span, kind)) {
        let Expr::Call { name, args, .. } = &last else { return None };
        let told = in_gods_words(name, args, kind)?;
        ABOUT.with(|about| about.set(Some(asked)));
        return Some(format!("{none}. The grammar says it with the words it has: `{}`{}", told.example, told.note));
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
    // **A line with a call in it that the grammar does not have is a line in no language** (2026-12-27). What it holds is
    // told on its own, by [`with_no_word`].
    if crate::parse::value_in(&told.example).is_some_and(|example| holds_another_librarys(&example)) {
        return None;
    }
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
    // `split(";")` inside a call that counts the pieces leaves no `split_text` in the line (2026-12-27).
    let note = if told.example.contains("split_text(") { told.note } else { told.note.replace(". The last number says which piece", "") };
    Some(keeping_the_holes(name, format!("{none}{sign}{says}: `{}`", told.example), span) + &note)
}

/// The call inside these that the grammar has no words for, the innermost first, for the message to be about.
///
/// `shop.duplicated().sum()` was told `total(.duplicated([shop]))` (2026-12-27).
pub(crate) fn with_no_word<'a>(args: &'a [Expr], schema: &Schema) -> Option<&'a Expr> {
    let kind: KindOf = &|e| type_of(e, schema).ok();
    let mut without: Vec<&Expr> = args.iter().flat_map(foreign).collect();
    without.reverse();
    without.retain(|call| {
        let mut ours = (*call).clone();
        in_our_words(&mut ours, &mut String::new(), kind);
        !call_is_a_part(call) && holds_another_librarys(&ours)
    });
    let has_a_line = |call: &&&Expr| matches!(call, Expr::Call { name, args, span } if told(name, args, *span, schema).is_some());
    without.iter().find(has_a_line).or_else(|| without.first()).copied()
}

fn another_librarys_left(args: &[Expr]) -> bool {
    args.iter().any(|arg| foreign(arg).into_iter().any(|call| !call_is_a_part(call)))
}

/// A list, or an argument given by its name, which is no call of a function.
fn call_is_a_part(e: &Expr) -> bool {
    is_a_part(e) || matches!(e, Expr::Call { name, .. } if name.starts_with(GIVEN_BY_NAME))
}

/// The same for a call that is asked of a column's name, `name.startswith("q")`, where a word of
/// the grammar's own is none of another library's.
pub(crate) fn asked_of_a_name(name: &str, args: &[Expr], span: Span) -> Option<String> {
    if vocabulary::is_ours(name) {
        return None;
    }
    told(name, args, span, &Schema { columns: Vec::new() })
}

/// The `first` or `last` of the step being read whose missing values are taken out by the call at `span`, and its column.
fn inside_a_first(span: Span) -> Option<(&'static str, Expr)> {
    let step = read_step()?;
    let mut found = None;
    crate::check::values_in(&step).into_iter().for_each(|value| {
        value.walk(&mut |e| {
            if let (None, Some((word, column, at))) = (&found, the_first_there_is(e)) {
                found = (at == span).then(|| (word, column.clone()));
            }
        })
    });
    found
}

/// A call that asks a question, which the grammar writes with a word between two values.
fn a_question(name: &str, args: &[Expr], span: Span, schema: &Schema) -> Option<String> {
    pattern_test(name, args)
        .or_else(|| part_by_pattern(name, args))
        .or_else(|| question_between(name, args))
        .or_else(|| question_of_many(name, args, span, schema))
}

/// pandas' `.str.contains("a", na = False)` says what a missing text answers, and the line says it too (2026-12-27).
///
/// It was dropped, so `keep(~code.str.contains("a", na = False))` was told a line that leaves out the rows with no code,
/// which pandas keeps. In a `keep` that asks the question itself, no and no answer are one, and the short line stands.
fn answering_a_hole(message: String, by_name: &[(String, Expr)], span: Span) -> String {
    fn asks(e: &Expr, span: Span) -> bool {
        e.span() == span || matches!(e, Expr::Logic { left, right, .. } if asks(left, span) || asks(right, span))
    }
    let Some((_, Expr::Truth { value: yes, .. })) = by_name.iter().find(|(n, _)| n == "na") else { return message };
    if !yes && matches!(read_step(), Some(Step::Keep { condition, .. }) if asks(&condition, span)) {
        return message;
    }
    match message.strip_suffix('`').and_then(|said| said.rsplit_once('`')) {
        Some((before, example)) => format!("{before}`first_present({example}, {})`", if *yes { "yes" } else { "no" }),
        None => message,
    }
}

/// pandas' `keep(~shop.isin(["Ulm"]))` keeps the rows with no shop, and the grammar's question has no answer for them
/// (2026-12-27). The line was the question without its `~`, and nothing said that a pasted one keeps fewer rows. `~price.gt(5)`
/// and `price.ne(5)` keep them there too, and so does Julia's `!isequal(price, 5)`.
fn keeping_the_holes(name: &str, message: String, span: Span) -> String {
    let a_word = matches!(name, "isin" | "str_contains" | "contains" | "startswith" | "endswith" | "str_match_start" | "str_match_whole");
    let a_sign = matches!(name, "eq" | "isequal" | "ne" | "gt" | "ge" | "lt" | "le") && !message.ends_with(" is missing`");
    if !a_word && !a_sign {
        return message;
    }
    let Some(Step::Keep { condition, .. }) = read_step() else { return message };
    let (mut turned, mut joined) = (false, false);
    let is_it = |e: &Expr| match e {
        Expr::Not { inner, .. } => name != "ne" && inner.span() == span,
        e => name == "ne" && e.span() == span,
    };
    // `~price.ne(5)` leaves them out in both.
    let mut twice = false;
    condition.walk(&mut |e| {
        twice |= name == "ne" && matches!(e, Expr::Not { inner, .. } if inner.span() == span)
            || matches!(e, Expr::Not { inner, .. } if matches!(&**inner, Expr::Not { inner, .. } if inner.span() == span))
    });
    if twice {
        return message;
    }
    condition.walk(&mut |e| {
        turned |= is_it(e);
        joined |= matches!(e, Expr::Logic { left, right, .. } if is_it(left) || is_it(right));
    });
    let Some((before, example)) = message.strip_suffix('`').and_then(|said| said.rsplit_once('`')).filter(|_| turned) else { return message };
    let Some(asked) = crate::parse::value_in(example) else { return message };
    let [column] = asked_about(&asked).try_into().unwrap_or_else(|_| [String::new()]);
    if column.is_empty() || matches!(&asked, Expr::Call { name, .. } if name == "first_present") {
        return message;
    }
    let not = if name == "ne" { example.to_string() } else { written(&Expr::Not { inner: Box::new(asked), span }) };
    let both = format!("{not} or {column} is missing");
    let both = if joined { format!("({both})") } else { both };
    format!("{before}`{not}`. A row where `{column}` is missing has no answer, and is left out. To keep it too: `{both}`")
}

/// A call that the grammar says with another step, or with the step put another way.
fn another_step(name: &str, args: &[Expr], by_name: &[(String, Expr)], span: Span, schema: &Schema) -> Option<String> {
    let kind: KindOf = &|e| type_of(e, schema).ok();
    many_columns(name, args, span, schema)
        .or_else(|| a_date_to_read_before(name, args, by_name))
        .or_else(|| finer_than_a_day(name, args, by_name, kind))
        .or_else(|| some_of_its_rows(span, schema))
        .or_else(|| beside_an_end(name, args, span, schema))
        .or_else(|| each_one_once(name, args, by_name, span))
        .or_else(|| each_one_once_first(args, span, schema))
        .or_else(|| a_place_of_its_own(name, args, by_name, span, schema))
        .or_else(|| a_place_by_a_value(name, args, by_name, span, schema))
        .or_else(|| rows_like_it(name, args, by_name, span, schema))
        .or_else(|| carried_along(name, by_name, span, schema))
        .or_else(|| holes_filled(name, args, by_name, span))
        .or_else(|| one_end_out(name, args, by_name, span))
        .or_else(|| over_groups(name, args, by_name, span, schema))
        .or_else(|| each_its_own(name, args, kind))
        .or_else(|| a_later_row(name, args, schema))
        .or_else(|| rows_with_no_hole(name, args, span))
}

/// The hours, minutes or seconds between two times, of which the grammar counts the days alone: pandas'
/// `(back - taken).dt.total_seconds()` and R's `difftime(back, taken, units = "hours")` (2026-12-27).
///
/// `(back - taken).dt.total_seconds() / 3600` was told `days_between(...)`, and the line with it in its place divided days by 3,600.
/// The two libraries work it out on the table itself, so the reader is told that line where both dates are columns of it.
fn finer_than_a_day(name: &str, args: &[Expr], by_name: &[(String, Expr)], kind: KindOf) -> Option<String> {
    let bare = bare_name(name);
    let named = |given: &[(String, Expr)], positional: &[Expr]| {
        given
            .iter()
            .filter(|(n, _)| matches!(n.as_str(), "units" | "unit"))
            .map(|(_, v)| v)
            .chain(positional)
            .find_map(|e| if let Expr::Text { value, .. } = e { Some(value.to_lowercase()) } else { None })
    };
    // The two dates, the later one first, and the unit.
    let (later, sooner, unit) = match (bare, args) {
        ("seconds_of" | "minutes_of" | "hours_of", [between, ..]) => {
            let mut between = between.clone();
            in_our_words_of_rows(&mut between, kind);
            let Expr::Arithmetic { op: Arith::Subtract, left, right, .. } = between else { return None };
            (*left, *right, bare.trim_end_matches("_of").to_string())
        }
        ("difftime", [later, sooner, rest @ ..]) => (later.clone(), sooner.clone(), named(by_name, rest)?),
        // `round(as.numeric(difftime(back, taken, units = "hours")), 1)` was told a `round_to` of days (2026-12-28).
        ("as.numeric" | "as.double" | "as.integer" | "round" | "abs" | "floor" | "ceiling" | "trunc" | "round_to" | "round_above" | "round_below",
         [Expr::Call { name: within, args: inner, span }, ..]) if matches!(bare_name(within), "as.numeric" | "as.double" | "as.integer" | "round" | "abs" | "difftime") && (bare_name(within) != "difftime" || !bare.starts_with("as.")) => {
            let (inner, inner_by_name) = in_their_order(within, inner);
            let said = finer_than_a_day(within, &inner, &inner_by_name, kind)?;
            // What stands around it stays, with the column in its place: `round_to(hours, 1)`.
            let held = said.split_once("use it as `").and_then(|(_, rest)| crate::parse::value_in(rest.split('`').next()?));
            let after = held.and_then(|held| {
                let mut ours = args[0].clone();
                (replace_in(&mut ours, *span, &held)).then_some(())?;
                let given: Vec<Expr> = std::iter::once(ours).chain(args.iter().skip(1).cloned()).collect();
                let told = in_gods_words(name, &given, kind)?;
                Some(format!(". The step then has `{}`", told.example))
            });
            return Some(said + &after.unwrap_or_default());
        }
        ("as.numeric" | "as.double" | "as.integer", [Expr::Call { name, args, .. }, ..]) if bare_name(name) == "difftime" => {
            let (given, given_by_name) = in_their_order("difftime", args);
            let [later, sooner, rest @ ..] = given.as_slice() else { return None };
            (later.clone(), sooner.clone(), named(&given_by_name, rest).or_else(|| named(by_name, &[]))?)
        }
        ("as.numeric" | "as.double", [Expr::Arithmetic { op: Arith::Subtract, left, right, .. }]) => {
            (left.as_ref().clone(), right.as_ref().clone(), named(by_name, &[])?)
        }
        _ => return None,
    };
    let (unit, short, in_a_day) = match unit.trim_end_matches('s') {
        "hour" => ("hours", "hours", 24),
        "minute" | "min" => ("minutes", "mins", 1_440),
        "second" | "sec" => ("seconds", "secs", 86_400),
        _ => return None,
    };
    let (Some(last), Some(first)) = (kind(&later), kind(&sooner)) else { return None };
    match (first, last) {
        // Two dates with no time of day are whole days apart.
        (Type::Date, Type::Date) => return Some(format!(". The grammar counts in days: `days_between({}, {}) * {in_a_day}`", written(&sooner), written(&later))),
        (Type::Date | Type::Timestamp, Type::Date | Type::Timestamp) => {}
        _ => return None,
    }
    let says = format!(". The grammar counts whole days, with `days_between`, and has no word for {unit}");
    let line = before_the_pipeline(&later).zip(before_the_pipeline(&sooner)).and_then(|((later, language), (sooner, _))| {
        let table = FROM.with(|from| from.borrow().0.clone());
        Some(match language {
            Language::R => format!("{table}${unit} <- as.numeric(difftime({later}, {sooner}, units = \"{short}\"))"),
            Language::Python => format!("{table}[\"{unit}\"] = ({later} - {sooner}).dt.total_seconds(){}", match unit {
                "hours" => " / 3600",
                "minutes" => " / 60",
                _ => "",
            }),
            Language::Julia => return None,
        })
    });
    Some(match line {
        Some(line) => format!("{says}. Make that column before the pipeline, and use it as `[{unit}]`: `{line}`"),
        None => says,
    })
}

/// What a step asks once `asks` stands at `at`, with everything round it. `not ([back] - [taken] > hours(2))` was told that the step then has
/// `[hours] > 2`, which is the opposite (2026-12-28).
///
/// `gap` where one of the two times may be missing. pandas says no there, and a `~` in front of it makes that a yes. To a `!=` it says yes.
fn what_the_step_has(at: Span, asks: &str, gap: bool) -> String {
    let as_pandas = gap && respell::language() == Some(Language::Python) && !crate::check::gaps_are_passed_over();
    let unlike = matches!(crate::parse::value_in(asks), Some(Expr::Compare { op: Compare::IsNot, .. }));
    let mut note = "";
    if as_pandas && unlike {
        note = ". Where a time is missing, `first_present` gives `True`, as pandas does";
    }
    let mut whole = || {
        let step = read_step()?;
        let around = crate::check::values_in(&step).into_iter().find(|value| {
            let mut found = false;
            value.walk(&mut |e| found |= e.span() == at);
            found
        })?;
        let mut ours = around.clone();
        let mut asked = crate::parse::value_in(asks)?;
        let mut turned = false;
        around.walk(&mut |e| turned |= matches!(e, Expr::Not { inner, .. } if inner.span().to(at) == inner.span()));
        if as_pandas && unlike {
            asked = or_else(asked, true);
        } else if as_pandas && turned {
            asked = or_else(asked, false);
            note = ". Where a time is missing, `first_present` gives `False`, as pandas does";
        }
        if around.span() == at || !replace_in(&mut ours, at, &asked) {
            return None;
        }
        // Another library's call beside it is told in its own time.
        Some((!holds_another_librarys(&ours)).then(|| written(&ours)))
    };
    let whole = whole();
    match whole {
        None if as_pandas && unlike => format!(". The step then has `first_present({asks}, yes)`{note}"),
        None => format!(". The step then has `{asks}`"),
        Some(Some(whole)) => format!(". The step then has `{whole}`{note}"),
        Some(None) => format!(". The step then has `{asks}` in the place of this one, with what stands round it"),
    }
}

/// `(finish - start) / pd.Timedelta(minutes = 1)` and `finish - start > hours(2)` (2026-12-28): what is said of the hours, the minutes or the seconds
/// between two times, and what the step asks of the column that holds them. It was told `days_between`, which answered with days.
pub(crate) fn finer_stretch(whole: &Expr, between: &Expr, length: &Expr, kind: KindOf) -> Option<String> {
    let Expr::Call { name, args, .. } = length else { return None };
    let (unit, count) = match args.as_slice() {
        [Expr::Call { name: unit, args, .. }] if unit.starts_with(GIVEN_BY_NAME) => (unit.trim_start_matches(GIVEN_BY_NAME), args.first()?),
        [count] => (name.trim_start_matches("lubridate.").trim_start_matches('d'), count),
        _ => return None,
    };
    let unit = ["hours", "minutes", "seconds"].into_iter().find(|one| *one == unit)?;
    let said = finer_than_a_day(&format!("{unit}_of"), std::slice::from_ref(between), &[], kind)?;
    // What the step asks, with this column where the two times were.
    let asking = |held: &str| {
        let (mut ours, held) = (whole.clone(), crate::parse::value_in(held)?);
        let alone = matches!(count.written_whole(), Some(1)).then_some(());
        let divides = |e: &Expr| matches!(e, Expr::Arithmetic { op: Arith::Divide, left, .. } if left.span() == between.span());
        let inside = if let Expr::Call { args, .. } = &ours { args.first() } else { Some(&ours) };
        match (alone, inside.filter(|e| divides(e)).map(Expr::span)) {
            (Some(()), Some(at)) => (at == ours.span()).then(|| ours = held.clone()).or_else(|| replace_in(&mut ours, at, &held).then_some(()))?,
            _ => (replace_in(&mut ours, between.span(), &held) && replace_in(&mut ours, length.span(), count)).then_some(())?,
        }
        Some(written(&ours))
    };
    if let Some((counts, days)) = said.split_once(": `").filter(|_| said.contains("counts in days")) {
        return Some(format!("{counts}: `{}`", asking(days.trim_end_matches('`'))?));
    }
    let asks = asking(&format!("[{unit}]")).filter(|asks| said.contains(": `") && *asks != format!("[{unit}]"));
    let gap = reads_a_gap(between);
    Some(said + &asks.map(|asks| what_the_step_has(whole.span(), &asks, gap)).unwrap_or_default())
}

/// `taken.diff()` as the difference that it is, `[taken] - previous([taken])`, and nothing made of the two dates in it.
fn in_our_words_of_rows(e: &mut Expr, kind: KindOf) {
    if let Expr::Call { name, args, .. } = &*e {
        let bare = bare_name(name);
        if let ("diff", Some(of)) = (bare, args.first()) {
            if matches!(kind(of), Some(Type::Date | Type::Timestamp)) {
                if let Some(ours) = crate::parse::value_in(&format!("{0} - previous({0})", written(of))) {
                    *e = ours;
                }
            }
        }
    }
}

/// `keep(complete.cases(.))`: every column of the table is asked, which is a step of its own (2026-12-27).
fn rows_with_no_hole(name: &str, args: &[Expr], span: Span) -> Option<String> {
    if name != "complete.cases" || !args.is_empty() {
        return None;
    }
    let says = ". The rows with no hole in any column are a step of their own";
    let mut step = read_step()?;
    let alone = matches!(&step, Step::Keep { condition, .. } if condition.span() == span);
    if alone {
        return Some(format!("{says}: `then drop_missing`"));
    }
    // `complete.cases(.) & price > 5`: what stands beside it is asked after.
    let Step::Keep { condition, .. } = &mut step else { return Some(format!("{says}, `drop_missing`, in front of this one")) };
    let beside = match &*condition {
        Expr::Logic { op: Logic::And, left, right, .. } if left.span() == span => right.clone(),
        Expr::Logic { op: Logic::And, left, right, .. } if right.span() == span => left.clone(),
        _ => return Some(format!("{says}, `drop_missing`, in front of this one")),
    };
    *condition = *beside;
    Some(format!("{says}: `then drop_missing then {}`", said(&step)))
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
        let mut unsaid = String::new();
        if (a_question(bare, &ordered, *span, schema).is_some() && as_a_question(name, args, &mut unsaid, kind).is_none())
            || another_step(bare, &ordered, &by_name, *span, schema).is_some()
            || across_the_row(bare, args).is_some()
            || in_steps(bare, args, kind).is_some()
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
    if calls == 1 && a_length(&name, &args).is_some() {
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
    let at = about(at);
    let says = if names.len() == 1 || calls == 1 { message.split_once(": `")?.0.to_string() } else { none_of_those(&names) };
    // **The line of the call alone is told where it is all that changes** (2026-12-27). `as.Date("2026-04-30") - read_on` was told
    // `to_date("2026-04-30")`, and the two dates, one taken from the other, were refused in turn.
    let alone = calls == 1
        && values.iter().zip(&ours).all(|(value, one)| {
            let mut put = (**value).clone();
            in_ours_at(&mut put, at, kind);
            crate::parse::value_in(&written(&put)).is_some_and(|put| written(&put) == written(one))
        });
    for (value, one) in values.into_iter().zip(ours) {
        *value = one;
    }
    Some(PutInOurs { says, note, at, alone: alone.then_some(message) })
}

/// The part of a value that stands at `at` put into the grammar's words, with everything around it as it was.
fn in_ours_at(e: &mut Expr, at: Span, kind: KindOf) -> bool {
    if e.span() == at {
        in_our_words(e, &mut String::new(), kind);
        return true;
    }
    e.children_mut().into_iter().any(|part| in_ours_at(part, at, kind))
}

/// Whether a value calls a function that the grammar does not have.
pub(crate) fn holds_another_librarys(value: &Expr) -> bool {
    !foreign(value).is_empty()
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
    matches!(e, Expr::Call { name, .. } if matches!(name.as_str(), "c" | "desc" | "fixed" | "coll" | "regex" | "boundary" | "which"))
}

/// What is said of square brackets behind a column.
const BRACKETS: &str = "square brackets take no part of a column here";
const ONE_AFTER_ANOTHER: &str = "`c` puts values one after another, and a column here is worked out row by row";

/// Several names that the grammar has not: "there is no function called `mean`, `sd` or `n`".
fn none_of_those(names: &[String]) -> String {
    let brackets = names.iter().any(|n| n == SOME_OF).then(|| BRACKETS.to_string());
    let after_another = names.iter().any(|n| n == "c").then(|| ONE_AFTER_ANOTHER.to_string());
    let names: Vec<String> = names.iter().filter(|n| *n != SOME_OF && *n != "c").cloned().collect();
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
        .chain(after_another)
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
    let beside = if read_groups().is_empty() { wanted.clone() } else { where_it_has_one(by, wanted) };
    let first = Expr::Call { name: "first".to_string(), args: vec![beside], span };
    if !matches!(step, Step::Summarize { .. } | Step::Add { .. }) || !replace_in_step(&mut step, span, &first) {
        return None;
    }
    let note = the_rest_in_our_words(&mut step, schema);
    Some(format!(". The value beside the {end} {column} is the first after a `sort`: `then {sort} then {}`{note}", said(&step)))
}

/// A value beside the largest of a column, where the column can be empty. A group with nothing in it has no such row, and `first` after a
/// `sort` gave it the value of any (2026-12-28).
fn where_it_has_one(by: &Expr, wanted: &Expr) -> Expr {
    let span = wanted.span();
    match by {
        Expr::Column(column) if crate::check::has_gaps(&column.text) => Expr::When {
            arms: vec![(Expr::IsMissing { inner: Box::new(by.clone()), negated: true, span }, wanted.clone())],
            otherwise: Some(Box::new(Expr::Missing { span })),
            span,
        },
        _ => wanted.clone(),
    }
}

/// `pet[kind == "dog"][1]`, `first(pet[kind == "dog"])` and polars' `.filter(...).first()`: one end of some of a group's values. And R's and
/// Julia's `score[time == "pre"]` alone, which is the value of the one row that answers it.
struct SomeOfAGroup {
    which: Which,
    of: Expr,
    question: Expr,
    /// The column whose largest value the question asks for, `day == max(day)`, or whose smallest.
    end: Option<(String, bool)>,
    span: Span,
    /// Where the part without the end stands, which is refused by itself in a `first(...)`.
    inner: Span,
}

#[derive(Clone, Copy, PartialEq)]
enum Which {
    First,
    Last,
    Only,
}

fn some_of_a_group(e: &Expr) -> Option<SomeOfAGroup> {
    let Expr::Call { name, args, span } = e else { return None };
    let alone = matches!(respell::language(), Some(Language::R | Language::Julia | Language::Python)) && name == SOME_OF;
    let (which, some) = match (bare_name(name), args.as_slice()) {
        ("first", [some]) => (Which::First, some),
        ("last", [some]) => (Which::Last, some),
        // `head(x, 1)`, `tail(x, 1)`, `nth(x, 1)` and `nth(x, -1)` are the same two.
        ("head" | "tail" | "nth", [some, at]) if some.span() != e.span() => match (bare_name(name), at.written_whole()) {
            ("head" | "nth", Some(1)) => (Which::First, some),
            ("tail", Some(1)) | ("nth", Some(-1)) => (Which::Last, some),
            _ => return None,
        },
        // Julia's word for the one value there is.
        ("only", [some]) => (Which::Only, some),
        (SOME_OF, [some, at]) => match at.written_whole() {
            Some(1) => (Which::First, some),
            Some(-1) => (Which::Last, some),
            _ if matches!(at, Expr::Call { name, args, .. } if matches!(bare_name(name), "n" | "length" | "row_count") && args.len() < 2) => (Which::Last, some),
            _ if alone => (Which::Only, e),
            _ => return None,
        },
        _ => return None,
    };
    if the_first_there_is(e).is_some() {
        return None;
    }
    let Expr::Call { name, args, span: inner } = some else { return None };
    let (SOME_OF | "filter" | "kept_where", [of, question]) = (bare_name(name), args.as_slice()) else { return None };
    let named = |name: &str| match bare_name(name) {
        "max" | "maximum" | "largest" | "which.max" | "argmax" | "arg_max" | "idxmax" => Some(true),
        "min" | "minimum" | "smallest" | "which.min" | "argmin" | "arg_min" | "idxmin" => Some(false),
        _ => None,
    };
    let question = match question {
        Expr::Call { name, args, .. } if name == "which" && args.len() == 1 => &args[0],
        other => other,
    };
    let end = match question {
        Expr::Compare { op: Compare::Is, left, right, .. } => match (&**left, &**right) {
            (Expr::Column(column), Expr::Call { name, args, .. }) if args.first().map(written) == Some(written(left)) => named(name).map(|down| (column.text.clone(), down)),
            _ => None,
        },
        Expr::Call { name, args, .. } if name.contains("which.") || name.contains("arg") || name.contains("idx") => match args.as_slice() {
            [Expr::Column(column)] => Some((column.text.clone(), named(name)?)),
            _ => return None,
        },
        _ => None,
    };
    // **In Python only an end is read alone** (2026-12-28). `pet[kg.idxmax()]` beside `pet[id.idxmin()]` was told two `sort`s, and the second
    // undid the first. Some of a column's values, `fee[kind == "dog"]`, are many there, and have a line of their own.
    if which == Which::Only && end.is_none() && respell::language() == Some(Language::Python) {
        return None;
    }
    question.written_whole().is_none().then(|| SomeOfAGroup { which, of: of.clone(), question: question.clone(), end, span: *span, inner: *inner })
}

/// What a refusal says of the row that its line takes, for a line that holds more than that one value.
///
/// `summarise(n = n(), dog = pet[kind == "dog"][1])` is told about `n()` first, and the whole of it had the `sort` and no word of why.
pub(crate) fn of_which_row(message: &str) -> Option<String> {
    if message.contains(ONE_SUCH_ROW) {
        return Some(". `largest` gives the value where each group has one such row".to_string());
    }
    [ROWS_STAND_IN, STANDS_FOR_THE_ORDER, LATER_OF_EQUALS].iter().find_map(|end| {
        let end = message.find(end)? + end.len();
        Some(message[message[..end].rfind(". `").max(message[..end].rfind(". Where "))?..end].to_string())
    })
}

/// `which.max` takes the first of two equal ones, and the last row after a `sort` is the later.
const LATER_OF_EQUALS: &str = "`last` takes the later one";
const ROWS_STAND_IN: &str = "and not by the order that the rows stand in";
const STANDS_FOR_THE_ORDER: &str = "stands for the column that says which row came first";
const ONE_SUCH_ROW: &str = "each group has one such row";

/// Each of those in a value. One alone inside a call may be what that call asks of many rows, `sum(fee[kind == "dog"])`, so it is looked for only
/// where the value of one row is meant.
fn each_some_of_a_group(e: &Expr, found: &mut Vec<SomeOfAGroup>) {
    if let Some(some) = some_of_a_group(e) {
        return found.push(some);
    }
    let of_each_row = |name: &str| {
        matches!(
            bare_name(name),
            "round" | "abs" | "sqrt" | "log" | "exp" | "ifelse" | "if_else" | "coalesce" | "replace_na" | "as.numeric" | "as.character" | "toupper" | "tolower"
        ) || name == crate::check::STRAY_BY || vocabulary::is_function(name) && !vocabulary::is_aggregate(name) && !vocabulary::is_window(name)
    };
    match e {
        Expr::Call { name, args, .. } if !of_each_row(name) => args.iter().for_each(|arg| {
            let mut inside = Vec::new();
            each_some_of_a_group(arg, &mut inside);
            found.extend(inside.into_iter().filter(|some| some.which != Which::Only));
        }),
        other => other.parts().into_iter().for_each(|part| each_some_of_a_group(part, found)),
    }
}

/// **The first of some of a group's rows, and the value of one of them** (2026-12-28).
///
/// `pet[kind == "dog"][1]` was told `first(when([kind] is "dog", [pet], otherwise missing))`. `first` gives the value in the first row, and
/// not the first value that is there, so a group whose first row is no dog had none. The rows that count come first: by a `keep` where the
/// step asks for nothing else, and by a `sort` where it does. Two questions have a first row each, and no one `sort` puts both in front, so
/// each is found by its place in the order. And `score - score[time == "pre"]` was told `score - when(time == "pre", ...)`, which is missing
/// in every other row.
fn some_of_its_rows(span: Span, schema: &Schema) -> Option<String> {
    let kind: KindOf = &|e| type_of(e, schema).ok();
    let step = read_step()?;
    let within = |inner: Span, outer: Span| outer.start <= inner.start && inner.start + inner.len <= outer.start + outer.len;
    let mut found = Vec::new();
    let values: &[Named] = match &step {
        Step::Summarize { values, .. } | Step::Add { values, .. } => values,
        Step::Keep { .. } => &[],
        _ => return None,
    };
    values.iter().for_each(|v| each_some_of_a_group(&v.value, &mut found));
    if let Step::Keep { condition, .. } = &step {
        each_some_of_a_group(condition, &mut found);
    }
    // The call that is refused is one of those, the part in it, or one round it, `toupper(pet[kind == "dog"][1])`.
    let asked = found.iter().position(|some| some.inner == span || within(some.span, span))?;
    let mut note = String::new();
    for some in &mut found {
        crate::check::with_no_step(|| in_our_words(&mut some.question, &mut note, kind));
        if some.end.is_none() && (holds_another_librarys(&some.question) || kind(&some.question) != Some(Type::Truth)) {
            return None;
        }
        if some.end.is_none() {
            let (question, said) = asked_by_a_when(&some.question);
            note = said_once(&note, &said);
            some.question = question;
        }
    }
    let asked = &found[asked];
    let groups = read_groups();
    let call = |name: &str, args: Vec<Expr>| Expr::Call { name: name.to_string(), args, span };
    let missing = || Some(Box::new(Expr::Missing { span }));
    // The step with each of those values as `made` has it, and the rest of it in the grammar's words. A `keep` asks no question of many rows, so
    // they are columns before it.
    let with_each = |made: &dyn Fn(&SomeOfAGroup) -> Expr| {
        let mut step = step.clone();
        if !found.iter().all(|some| replace_in_step(&mut step, some.span, &made(some))) {
            return None;
        }
        let note = the_rest_in_our_words(&mut step, schema);
        if !matches!(step, Step::Keep { .. }) {
            return Some((said(&step), note));
        }
        let (steps, _, more) = counted_first(&step, &groups, schema)?;
        let steps = steps.strip_prefix("then ")?;
        // The line has a `sort` of its own where one is needed.
        let steps = if steps.starts_with("sort ") { steps.split_once(" then ")?.1 } else { steps };
        Some((steps.to_string(), note + &more))
    };
    // Whether a value asks for nothing but such ends, so that the other rows are not missed.
    let alone = |v: &Named| {
        let mut rest = v.value.clone();
        let held = found.iter().filter(|some| within(some.span, v.value.span())).filter(|some| replace_in(&mut rest, some.span, &some.of)).count();
        crate::check::with_no_step(|| in_our_words(&mut rest, &mut String::new(), kind));
        held > 0 && !rest.aggregates() && !holds_another_librarys(&rest)
    };
    let all_alone = matches!(&step, Step::Summarize { across, .. } if across.is_empty()) && values.iter().all(alone);
    let left_out = if groups.is_empty() { "" } else { ". A group with none of those rows is not in the answer" };
    // **Another value may read the rows in their order**, `last_visit = last(pet)`, and a `sort` that puts some of them in front would turn
    // it (2026-12-28).
    let order_is_read = {
        let mut rest = step.clone();
        let held = found.iter().all(|some| replace_in_step(&mut rest, some.span, &some.of));
        the_rest_in_our_words(&mut rest, schema);
        let mut reads = !held;
        if let Step::Summarize { values, .. } | Step::Add { values, .. } = &rest {
            let in_order = |name: &str| matches!(name, "first" | "last" | "join_rows") || vocabulary::is_window(name);
            values.iter().for_each(|v| {
                v.value.walk(&mut |e| reads |= matches!(e, Expr::Window { .. }) || matches!(e, Expr::Call { name, .. } if in_order(name)))
            });
        }
        reads
    };
    let of_column = |text: &str| Expr::Column(Name { text: text.to_string(), span });
    let where_it_is = |test: Expr, of: &Expr| Expr::When { arms: vec![(test, of.clone())], otherwise: missing(), span };
    let is = |left: Expr, right: Expr| Expr::Compare { op: Compare::Is, left: Box::new(left), right: Box::new(right), span };
    // The name of a column that the line makes, beside the ones it has made.
    let new_name = |base: &str, taken: &[String]| {
        let name = free_name(base, schema);
        (2..).map(|n| if n == 2 { name.clone() } else { format!("{name}_{}", n - 1) }).find(|name| !taken.contains(name)).unwrap_or(name)
    };
    let of_value = |some: &SomeOfAGroup| values.iter().find(|v| within(some.span, v.value.span())).map(|v| v.name.text.clone());
    let by_groups = if groups.is_empty() { String::new() } else { format!(" by [{}]", groups.iter().map(|g| crate::parse::piece(g)).collect::<Vec<_>>().join(", ")) };
    let adds = |made: &[(String, Expr)]| made.iter().map(|(name, value)| format!("[{}] as {}", crate::parse::piece(name), written(value))).collect::<Vec<_>>().join(", ");
    // The rows with nothing in the column go last, so only one of the two ends is where a `sort` puts it.
    let one_end = found.iter().all(|some| some.end.as_ref().map(|end| end.1) == asked.end.as_ref().map(|end| end.1));
    let one_sort = asked.end.as_ref().filter(|end| found.iter().all(|some| some.end.as_ref().is_some_and(|own| own.0 == end.0)));
    let one_sort = one_sort.filter(|end| !order_is_read && (one_end || all_alone || !crate::check::has_gaps(&end.0)));
    if let Some((column, down)) = one_sort {
        // One end of a whole table is there wherever the column has a value at all.
        let gaps = crate::check::has_gaps(column) && !(one_end && groups.is_empty());
        let word = |some: &SomeOfAGroup| if !one_end && some.end.as_ref().is_some_and(|end| end.1) { "last" } else { "first" };
        let has_one = |some: &SomeOfAGroup| if all_alone || !gaps { some.of.clone() } else { where_it_has_one(&of_column(column), &some.of) };
        let (line, more) = with_each(&|some| call(word(some), vec![has_one(some)]))?;
        let column = crate::parse::piece(column);
        let (front, left_out) = if gaps && all_alone { (format!("then drop_missing [{column}] "), left_out) } else { (String::new(), "") };
        let says = match (one_end, *down) {
            (true, true) => format!("The value beside the largest `[{column}]` is the first after a `sort`"),
            (true, false) => format!("The value beside the smallest `[{column}]` is the first after a `sort`"),
            (false, _) => format!("After a `sort`, the first value is the one beside the smallest `[{column}]`, and the last the one beside the largest"),
        };
        // `which.max` takes the first of two equal ones.
        let of_equals = if one_end { String::new() } else { format!(". Where two rows share the largest `[{column}]`, {LATER_OF_EQUALS}") };
        let sort = if one_end && *down { " descending" } else { "" };
        return Some(format!(". {says}: `{front}then sort [{column}]{sort} then {line}`{of_equals}{note}{more}{left_out}"));
    }
    // **Two values with two orders never share one `sort`** (2026-12-28): `top = pet[which.max(kg)]` beside `dog = first(pet[kind == "dog"])`.
    let mixed = found.iter().any(|some| some.end.is_some());
    let same = |some: &SomeOfAGroup| some.which == asked.which && written(&some.question) == written(&asked.question);
    let together = asked.which != Which::Only && found.iter().all(same);
    let both_ends = found.iter().all(|some| some.which != Which::Only && written(&some.question) == written(&asked.question));
    let last = asked.which == Which::Last;
    // **The order is one that the line brings**, where R takes the rows as they stand, and nothing said so (2026-12-28).
    let goes_by = |column: &str| {
        let word = if found.iter().all(|some| some.which == Which::Last) { "last" } else { "first" };
        if crate::check::rows_in_order() { String::new() } else { format!(". `{word}` goes by `[{column}]` here, {ROWS_STAND_IN}") }
    };
    if both_ends && all_alone && !mixed {
        let keep = Step::Keep { condition: asked.question.clone(), span };
        let (kept, _, more) = counted_first(&keep, &groups, schema).unwrap_or_else(|| (format!("then {}", said(&keep)), String::new(), String::new()));
        let (sort, by_what) = if kept.starts_with("then sort ") { (String::new(), "") } else { crate::check::sorted_inside(&groups, schema) };
        let says = match sort.strip_prefix("sort [").and_then(|rest| rest.strip_suffix(']')) {
            Some(column) if by_what.is_empty() => goes_by(column),
            Some(_) => format!(". The `sort` is {}", by_what.trim_start_matches([',', ' '])),
            None => String::new(),
        };
        let sort = if sort.is_empty() { sort } else { format!("{sort} then ") };
        let word = if last { "last" } else { "first" };
        let end = |some: &SomeOfAGroup| if some.which == Which::Last { "last" } else { "first" };
        let (line, rest) = with_each(&|some| call(end(some), vec![some.of.clone()]))?;
        return Some(format!(". Keep the rows that count, and take the {word} of them: `{kept} then {sort}{line}`{says}{note}{more}{rest}{left_out}"));
    }
    // Beside another value the rows have to stay, so the ones that count are put first.
    let by_place = found.iter().any(|some| some.end.is_none() && some.which != Which::Only);
    let ordered = crate::check::rows_in_order();
    let (column, down, goes_by) = match crate::check::ordered_by(&groups, schema) {
        _ if !by_place && !order_is_read => (String::new(), false, String::new()),
        Some((column, down)) => (column.clone(), down, goes_by(&crate::parse::piece(&column))),
        None if ordered => (String::new(), false, String::new()),
        None => ("when".to_string(), false, format!(". `[when]` {STANDS_FOR_THE_ORDER}")),
    };
    if let (true, Some(value)) = (together && !last && !order_is_read && !mixed && !column.is_empty(), values.iter().find(|v| within(asked.span, v.value.span()))) {
        let of_many = asked.question.aggregates();
        let name = free_name(&format!("{}_{column}", value.name.text), schema);
        let first = where_it_is(asked.question.clone(), &of_column(&column));
        let by = if of_many { by_groups.as_str() } else { "" };
        let has_one = Expr::IsMissing { inner: Box::new(of_column(&name)), negated: true, span };
        let test = if of_many { has_one } else { asked.question.clone() };
        let (line, rest) =
            with_each(&|some| call("first", vec![where_it_is(test.clone(), &some.of)]))?;
        let down = if down { " descending" } else { "" };
        let name = crate::parse::piece(&name);
        return Some(format!(
            ". `first` gives the value in a group's first row, so a `sort` puts the rows that count in front: `then add [{name}] as {}{by} then sort [{name}]{down} then {line}`{goes_by}{note}{rest}",
            written(&first)
        ));
    }
    if mixed || by_place {
        // **The rows are numbered in their order, and each value is read from the row with its number** (2026-12-28). A day or a weight that two
        // rows share is no number: `largest(when(kg == largest_kg, ...))` took the name from one of the two and the id from the other.
        let place = free_name("place", schema);
        // With no order asked for, any one will do, and the first of the ends has one.
        let by_end = if ordered || !column.is_empty() { None } else { found.iter().find_map(|some| some.end.as_ref()).map(|end| end.0.clone()) };
        let sort = match (&by_end, ordered) {
            (_, true) => String::new(),
            (Some(end), _) => format!("then sort [{}] ", crate::parse::piece(end)),
            _ => format!("then sort [{}]{} ", crate::parse::piece(&column), if down { " descending" } else { "" }),
        };
        let has_one = |column: &str| Expr::IsMissing { inner: Box::new(of_column(column)), negated: true, span };
        let (mut before, mut made, mut tests) = (Vec::new(), Vec::new(), Vec::new());
        for some in &found {
            let key = (some.end.as_ref().map_or_else(|| written(&some.question), |end| format!("{} {}", end.0, end.1)), some.which == Which::Last);
            if some.which == Which::Only && some.end.is_none() || tests.iter().any(|(held, _): &((String, bool), Expr)| *held == key) {
                continue;
            }
            let base = of_value(some).unwrap_or_else(|| if some.which == Which::Last { "last" } else { "first" }.to_string());
            let taken: Vec<String> = before.iter().chain(&made).map(|(name, _): &(String, Expr)| name.clone()).collect();
            let name = new_name(&format!("{base}_{place}"), &taken);
            let mut last = some.which == Which::Last;
            let question = match &some.end {
                Some((column, largest)) if by_end.as_ref() == Some(column) => {
                    last = *largest;
                    has_one(column)
                }
                Some((column, largest)) => {
                    let end = if *largest { "largest" } else { "smallest" };
                    let of_end = new_name(&format!("{end}_{column}"), &[]);
                    if !taken.contains(&of_end) {
                        before.push((of_end.clone(), call(end, vec![of_column(column)])));
                    }
                    is(of_column(column), of_column(&of_end))
                }
                None => some.question.clone(),
            };
            let mut at = where_it_is(question.clone(), &of_column(&place));
            if question.aggregates() {
                let each = new_name(&format!("{name}_each"), &taken);
                before.push((each.clone(), at));
                at = of_column(&each);
            }
            made.push((name.clone(), call(if last { "largest" } else { "smallest" }, vec![at])));
            tests.push((key, is(of_column(&place), of_column(&name))));
        }
        let test = |some: &SomeOfAGroup| {
            let key = (some.end.as_ref().map_or_else(|| written(&some.question), |end| format!("{} {}", end.0, end.1)), some.which == Which::Last);
            tests.iter().find(|(held, _)| *held == key).map_or_else(|| some.question.clone(), |(_, test)| test.clone())
        };
        let (line, rest) = with_each(&|some| call("largest", vec![where_it_is(test(some), &some.of)]))?;
        let before = if before.is_empty() { String::new() } else { format!("then add {}{by_groups} ", adds(&before)) };
        let place = crate::parse::piece(&place);
        // Another library takes the first of two equal rows, and here the `sort` of the line has moved them (2026-12-28).
        let of_equals = if by_end.is_some() && mixed { format!(". Where two rows share such a value, the `sort` says which is taken, {ROWS_STAND_IN}") } else { String::new() };
        return Some(format!(
            ". Number the rows, find the place of each one that is wanted, and then the value in it: `{sort}then add [{place}] as row_number() {before}then add {}{by_groups} then {line}`{goes_by}{of_equals}{note}{rest}",
            adds(&made)
        ));
    }
    let (line, rest) = with_each(&|some| call("largest", vec![where_it_is(some.question.clone(), &some.of)]))?;
    let one = if groups.is_empty() { "the table has one such row" } else { ONE_SUCH_ROW };
    Some(format!(". Where {one}, `largest` gives its value: `then {line}`{note}{rest}"))
}

/// The other calls of a step whose example is the whole of it, in the grammar's words, and what is
/// to be said of them.
fn the_rest_in_our_words(step: &mut Step, schema: &Schema) -> String {
    let kind: KindOf = &|e| type_of(e, schema).ok();
    let mut note = String::new();
    crate::check::with_no_step(|| match step {
        Step::Keep { condition, .. } => in_our_words(condition, &mut note, kind),
        Step::Add { values, .. } | Step::Summarize { values, .. } | Step::FillMissing { values, .. } => {
            values.iter_mut().for_each(|v| in_our_words(&mut v.value, &mut note, kind))
        }
        _ => {}
    });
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

/// `unique(shop)` for each value once, and `sum(unique(price))` for an answer about them (2026-12-27).
///
/// The first was told how many there are, and the second `total([price])`, which counts a value as often as it comes.
fn each_one_once_first(args: &[Expr], span: Span, schema: &Schema) -> Option<String> {
    let once = |e: &Expr| matches!(e, Expr::Call { name, args, .. } if matches!(name.trim_start_matches('.'), "unique" | "distinct") && args.len() == 1);
    let step = read_step()?;
    let (values, by, alone) = match &step {
        Step::Summarize { values, by, across, .. } => (values, by, values.len() == 1 && across.is_empty()),
        Step::Add { values, by, .. } => (values, by, false),
        _ => return None,
    };
    let mut holder = None;
    for v in values {
        v.value.walk(&mut |e| holder = holder.or_else(|| (e.span() == span).then_some(v)));
    }
    let holder = holder?;
    // The one call that takes each value once, and the call right around it.
    let (mut found, mut around) = (Vec::new(), None);
    holder.value.walk(&mut |e| {
        if once(e) {
            found.push(e.clone());
        } else if let (Expr::Call { name, .. }, true) = (e, e.parts().into_iter().any(once)) {
            around = Some(name.trim_start_matches('.').to_string());
        }
    });
    let [call] = found.as_slice() else { return None };
    if !(args.first().is_some_and(once) || call.span() == span) {
        return None;
    }
    let Expr::Call { args: inside, .. } = call else { return None };
    let around = around.as_deref();
    // How many there are is one word, and the smallest and the largest are the same with or without it.
    if matches!(around, Some("length" | "len" | "size" | "n" | "count" | "how_many" | "nchar")) {
        return None;
    }
    let kind: KindOf = &|e| type_of(e, schema).ok();
    let mut value = holder.value.clone();
    crate::check::replace_in(&mut value, call.span(), &inside[0]);
    let mut note = String::new();
    in_our_words(&mut value, &mut note, kind);
    if matches!(around, Some("min" | "max" | "smallest" | "largest" | "minimum" | "maximum")) {
        let mut step = step.clone();
        return replace_in_step(&mut step, holder.value.span(), &value)
            .then(|| format!(". The smallest and the largest are the same with each value once, so it is not needed here: `{}`", said(&step)));
    }
    let many = format!("How many there are is `unique_count({})`", written(&inside[0]));
    let says = ". Each value once is a step of its own, `drop_duplicates`";
    let Expr::Column(column) = &inside[0] else { return Some(format!("{says}. {many}")) };
    let mut others = false;
    value.walk(&mut |e| {
        others |= matches!(e, Expr::Column(c) if c.text != column.text) || matches!(e, Expr::Call { args, .. } if args.is_empty());
    });
    if !alone || others || (call.span() != holder.value.span() && !value.aggregates()) {
        return Some(format!("{says}. {many}"));
    }
    let names = |names: Vec<&Name>| names.iter().map(|n| crate::parse::piece(&n.text)).collect::<Vec<_>>().join(", ");
    let kept = names(by.iter().filter(|b| b.text != column.text).chain([column]).collect());
    let first = format!("then pick [{kept}] then drop_duplicates");
    if call.span() == holder.value.span() {
        return Some(format!("{says}: `{first}`. {many}"));
    }
    let mut step = step.clone();
    replace_in_step(&mut step, holder.value.span(), &value).then(|| format!("{says}: `{first} then {}`{note}", said(&step)))
}

/// What goes between two values, where the call gives it by another name than `collapse`.
fn args_between(by_name: &[(String, Expr)]) -> Option<String> {
    by_name.iter().find(|(n, _)| n == "sep" || n == "separator").map(|(_, v)| written(v))
}

/// `min_rank(price - cost)`: a rank goes by a column, so what it goes by is made one first (2026-12-27).
///
/// It was told `rank([price] - [cost])`, which the grammar does not read.
fn a_place_by_a_value(name: &str, args: &[Expr], by_name: &[(String, Expr)], span: Span, schema: &Schema) -> Option<String> {
    let bare = name.trim_start_matches('.');
    if !matches!(bare, "rank" | "min_rank" | "dense_rank" | "percent_rank" | "cume_dist" | "ntile" | "qcut" | "row_number") {
        return None;
    }
    let first = args.first()?;
    // `desc(price - cost)` and `-(price - cost)` turn it round.
    let (of, down) = match first {
        Expr::Call { name, args, .. } if name == "desc" && args.len() == 1 => (&args[0], true),
        Expr::Arithmetic { op: Arith::Subtract, left, right, .. } if matches!(**left, Expr::Whole { value: 0, .. }) => (&**right, true),
        other => (other, false),
    };
    let mut reads = false;
    of.walk(&mut |e| reads |= matches!(e, Expr::Column(_)));
    if !reads || matches!(of, Expr::Column(_)) {
        return None;
    }
    let kind: KindOf = &|e| type_of(e, schema).ok();
    let key = Name { text: crate::check::free_name("key", schema), span: Span::new(0, 0) };
    let column = Expr::Column(key.clone());
    let asked = if down { Expr::Call { name: "desc".to_string(), args: vec![column], span } } else { column };
    let given = by_name.iter().map(|(n, v)| Expr::Call { name: format!("{GIVEN_BY_NAME}{n}"), args: vec![v.clone()], span });
    let theirs: Vec<Expr> = std::iter::once(asked).chain(args[1..].iter().cloned()).chain(given).collect();
    let told = in_gods_words(bare, &theirs, kind)?;
    let mut step = read_step()?;
    if !replace_in_step(&mut step, span, &crate::parse::value_in(&told.example)?) {
        return None;
    }
    let (mut value, mut note) = (of.clone(), String::new());
    in_our_words(&mut value, &mut note, kind);
    let first = Step::Add { values: vec![Named { name: key, value }], by: Vec::new(), across: Vec::new(), span };
    Some(format!(". `rank` goes by a column, so what it goes by is made one first: `then {} then {}`{}{note}", said(&first), said(&step), told.note))
}

/// `price.rank(method = "first")`, where the rows that tie keep the order they stand in: a `sort` by that column, and the
/// number of each row. The line sorted by the table's first date (2026-12-27).
fn a_place_of_its_own(name: &str, args: &[Expr], by_name: &[(String, Expr)], span: Span, schema: &Schema) -> Option<String> {
    let mut by_name = by_name.to_vec();
    let own = matches!(taken(&mut by_name, "method"), Some(Expr::Text { value, .. }) if value == "first" || value == "ordinal");
    if name.trim_start_matches('.') != "rank" || !own {
        return None;
    }
    let (column, down) = which_end(args, &mut by_name);
    let mut step = read_step().filter(|step| matches!(step, Step::Add { .. }))?;
    if !replace_in_step(&mut step, span, &crate::parse::value_in("row_number()")?) {
        return None;
    }
    let down = if down { " descending" } else { "" };
    let made = if matches!(crate::parse::value_in(&column)?, Expr::Column(_)) {
        column.clone()
    } else {
        format!("[{}]", crate::check::free_name("key", schema))
    };
    let first = if made == column { String::new() } else { format!("then add {made} as {column} ") };
    Some(format!(
        "; the grammar's word for it is `row_number`, which numbers the rows in the order they are in: `{first}then sort {made}{down} then {}`. \
         A row where `{column}` is missing gets a number too, after the others",
        said(&step)
    ))
}

/// **Rows that have another like them** (2026-12-26): `keep(!duplicated(customer))` keeps the first
/// row of each customer, and which rows are repeated is a count of each.
///
/// **`duplicated` asks which of them comes first** (2026-12-27), so its answer is a number for each row, and never the count.
/// `add(first = !duplicated(customer))` was told a line that marks the customers who are there once, `keep(!duplicated(customer) &
/// price > 15)` one that leaves out both rows of the others, `keep = "last"` and `fromLast = TRUE` one that keeps the first, and a value
/// beside it in the same `add` was worked out for each customer.
fn rows_like_it(name: &str, args: &[Expr], by_name: &[(String, Expr)], span: Span, schema: &Schema) -> Option<String> {
    let repeated = match name {
        "duplicated" | "is_duplicated" | "nonunique" | "anyDuplicated" => true,
        "is_unique" | "is_first_distinct" | "is_last_distinct" => false,
        _ => return None,
    };
    // `duplicated(data.frame(customer, day))` asks of the two together.
    let args = match args {
        [Expr::Call { name, args, .. }] if matches!(name.as_str(), "data.frame" | "cbind" | "tibble" | "pick" | "list") => args.as_slice(),
        _ => args,
    };
    let of: Vec<Name> = args.iter().filter_map(|a| if let Expr::Column(c) = a { Some(c.clone()) } else { None }).collect();
    let mut step = read_step()?;
    if of.is_empty() || of.len() != args.len() {
        return None;
    }
    let given = |name: &str| by_name.iter().find(|(n, _)| n == name).map(|(_, value)| value);
    let last = name == "is_last_distinct"
        || matches!(given("keep"), Some(Expr::Text { value, .. }) if value == "last")
        || matches!(given("fromLast"), Some(Expr::Truth { value: true, .. }));
    let every_one = matches!(given("keep"), Some(Expr::Truth { value: false, .. }));
    let by_place = matches!(name, "duplicated" | "is_first_distinct" | "is_last_distinct") && !every_one;
    if let Some(many) = how_many_repeat(name, &of, repeated, by_place, span, &mut step, schema) {
        return many;
    }
    // `filter(duplicated(sky), .by = station)` asks inside each station (2026-12-28).
    let whose = read_groups().into_iter().filter(|group| matches!(step, Step::Keep { .. }) && !of.iter().any(|name| name.text == *group));
    let of: Vec<Name> = whose.map(|text| Name { text, span }).chain(of.iter().cloned()).collect();
    // A `not` in front of it is read with it.
    let mut around = None;
    crate::check::values_in(&step).into_iter().for_each(|value| {
        value.walk(&mut |e| {
            if let Expr::Not { inner, span: whole } = e {
                around = around.or((inner.span() == span).then_some(*whole));
            }
        })
    });
    let (at, repeated) = around.map_or((span, repeated), |whole| (whole, !repeated));
    let (end, groups) = (if last { "last" } else { "first" }, of.iter().map(|n| n.text.clone()).collect::<Vec<_>>());
    if matches!(&step, Step::Keep { condition, .. } if by_place && !repeated && condition.span() == at) {
        let (steps, by_what) = one_row_of_each(&groups, last, schema);
        let each = if let [one] = of.as_slice() { format!("each `[{}]`", crate::parse::piece(&one.text)) } else { "each set of those".to_string() };
        return Some(format!(". To keep the {end} whole row for {each}{by_what}: `then {steps}`"));
    }
    let number = |value: i64| Expr::Whole { value, span };
    let call = |name: &str| Expr::Call { name: name.to_string(), args: Vec::new(), span };
    let compare = |left: Expr, op: Compare, right: Expr| Expr::Compare { op, left: Box::new(left), right: Box::new(right), span };
    let (sort, by_what) = crate::check::sorted_inside(&groups, schema);
    let numbered = "Number the rows of each, and ask about the number";
    let counted = "Count the rows of each, and ask about the count";
    // In an `add` it is asked in the one step, and the values beside it keep a step of their own, for its groups are not theirs.
    if let Step::Add { values, by, across, .. } = &step {
        if !across.is_empty() {
            return None;
        }
        let here = values.iter().position(|v| {
            let mut holds = false;
            v.value.walk(&mut |e| holds |= e.span() == at);
            holds
        })?;
        let mut whose = by.clone();
        whose.extend(of.iter().filter(|name| !by.iter().any(|b| b.text == name.text)).cloned());
        let asked = match (by_place, last) {
            (true, false) => compare(call("row_number"), if repeated { Compare::Greater } else { Compare::Is }, number(1)),
            (true, true) => compare(call("row_number"), if repeated { Compare::Less } else { Compare::Is }, call("row_count")),
            _ => compare(call("row_count"), if repeated { Compare::Greater } else { Compare::Is }, number(1)),
        };
        let part = |values: &[Named], by: &[Name]| (!values.is_empty()).then(|| Step::Add { values: values.to_vec(), by: by.to_vec(), across: Vec::new(), span });
        let mut parts = vec![part(&values[..here], by), part(&values[here..=here], &whose), part(&values[here + 1..], by)];
        let mut notes = String::new();
        let mut steps = Vec::new();
        for (i, part) in parts.iter_mut().enumerate() {
            let Some(part) = part else { continue };
            if i == 1 && !replace_in_step(part, at, &asked) {
                return None;
            }
            notes.push_str(&the_rest_in_our_words(part, schema));
            if i == 1 && by_place && !sort.is_empty() {
                steps.push(sort.clone());
            }
            steps.push(said(part));
        }
        let (how, by_what) = if by_place { (numbered, by_what) } else { (counted, "") };
        return Some(format!(". {how}{by_what}: `then {}`{notes}", steps.join(" then ")));
    }
    if !matches!(&step, Step::Keep { .. }) {
        return None;
    }
    // In a `keep` the number or the count is a column first. A reader who keeps the repeated rows is shown all of them.
    let place = by_place && !repeated;
    let column = free_name(if place { "place" } else { "times" }, schema);
    let value = match (place, last) {
        (true, true) => Expr::Arithmetic {
            op: Arith::Subtract,
            left: Box::new(call("row_count")),
            right: Box::new(call("row_number")),
            span,
        },
        (true, false) => call("row_number"),
        _ => call("row_count"),
    };
    let add = said(&Step::Add {
        values: vec![Named { name: Name { text: column.clone(), span }, value }],
        by: of,
        across: Vec::new(),
        span,
    });
    let column = Expr::Column(Name { text: column, span });
    let asked = compare(column, if repeated { Compare::Greater } else { Compare::Is }, number(if place && last { 0 } else { 1 }));
    if !replace_in_step(&mut step, at, &asked) {
        return None;
    }
    let note = the_rest_in_our_words(&mut step, schema);
    let too = if by_place && repeated { format!(". It keeps the {end} of them too, which `{name}` leaves out") } else { String::new() };
    let first = if place && !sort.is_empty() { format!("{sort} then ") } else { String::new() };
    let (how, by_what) = if place { (numbered, by_what) } else { (counted, "") };
    Some(format!(". {how}{by_what}: `then {first}{add} then {}`{too}{note}", said(&step)))
}

/// **How many rows repeat one before them** (2026-12-27): `sum(duplicated(id))` and `any(duplicated(id))`, which a reader asks of a table
/// before anything else, and pandas' `id.is_unique`. They were told the list of the grammar's words.
///
/// `None` where it is not asked, and `Some(None)` where it is asked in a way that has no line.
fn how_many_repeat(name: &str, of: &[Name], repeated: bool, by_place: bool, span: Span, step: &mut Step, schema: &Schema) -> Option<Option<String>> {
    let mut around: Option<(String, Span)> = None;
    crate::check::values_in(step).into_iter().for_each(|value| {
        value.walk(&mut |e| {
            let Expr::Call { name, args, span: whole } = e else { return };
            let ours = our_word_for(bare_name(name));
            if matches!(args.first(), Some(first) if first.span() == span) && (vocabulary::is_aggregate(ours) || matches!(ours, "any" | "all")) {
                around = Some((ours.to_string(), *whole));
            }
        });
        // R's `anyDuplicated(id) > 0`, a place that is 0 where none repeats.
        value.walk(&mut |e| {
            if let Expr::Compare { op: Compare::Greater, left, right, span: whole } = e {
                if name == "anyDuplicated" && left.span() == span && right.written_number() == Some(0.0) {
                    around = Some(("any".to_string(), *whole));
                }
            }
        });
    });
    if name == "anyDuplicated" && around.is_none() {
        around = Some(("any".to_string(), span));
    }
    let [one] = of else { return around.map(|_| None) };
    let column = crate::parse::piece(&one.text);
    let (at, asked) = match (&around, &*step) {
        (Some((outer, at)), _) if outer == "total" && repeated && by_place => (*at, format!("row_count() - unique_count([{column}])")),
        (Some((outer, at)), _) if outer == "average" && repeated && by_place => {
            (*at, format!("(row_count() - unique_count([{column}])) / row_count()"))
        }
        // Where the column has gaps, two rows with none are alike too, and one is like no other.
        (Some((outer, at)), _) if outer == "any" && repeated && crate::check::has_gaps(&one.text) => {
            return Some(the_largest_of_the_counts(one, *at, true, step, schema));
        }
        (Some((outer, at)), _) if outer == "all" && name == "is_unique" && crate::check::has_gaps(&one.text) => {
            return Some(the_largest_of_the_counts(one, *at, false, step, schema));
        }
        (Some((outer, at)), _) if outer == "any" && repeated => (*at, format!("row_count() > unique_count([{column}])")),
        (Some((outer, at)), _) if outer == "all" && name == "is_unique" => (*at, format!("row_count() is unique_count([{column}])")),
        (Some(_), _) => return Some(None),
        (None, Step::Summarize { .. }) if name == "is_unique" && crate::check::has_gaps(&one.text) => {
            return Some(the_largest_of_the_counts(one, span, false, step, schema));
        }
        (None, Step::Summarize { .. }) if name == "is_unique" => (span, format!("row_count() is unique_count([{column}])")),
        _ => return None,
    };
    if !crate::parse::value_in(&asked).is_some_and(|asked| replace_in_step(step, at, &asked)) {
        return Some(None);
    }
    let note = the_rest_in_our_words(step, schema);
    let holes = format!(". `unique_count` counts no missing value, so each row with no `[{column}]` counts as repeated");
    let holes = if respell::language().is_some() && !reads_a_gap(&Expr::Column(one.clone())) { String::new() } else { holes };
    let steps = if let Step::Keep { .. } = step { in_the_groups(step, schema)? } else { format!("then {}", said(step)) };
    Some(Some(format!(". Count the rows, and the different values in them: `{steps}`{holes}{note}")))
}

/// A `keep` with what it asks of its groups a column first (2026-12-28). `filter(any(duplicated(kind)), .by = vet)` was told an `add` with no `by`.
fn in_the_groups(keep: &Step, schema: &Schema) -> Option<String> {
    let steps = crate::check::steps_in(&said(keep))?;
    Some(apart(steps.first()?, &read_groups(), schema)?.0)
}

/// `any(duplicated(kind))` in a group whose `kind` has gaps: the rows of each kind, and the largest of those counts. Where nothing is
/// `repeated`, it is one.
fn the_largest_of_the_counts(of: &Name, at: Span, repeated: bool, step: &mut Step, schema: &Schema) -> Option<String> {
    let groups = match &*step {
        Step::Add { by, .. } | Step::Summarize { by, .. } => by.iter().map(|name| name.text.clone()).collect(),
        _ => read_groups(),
    };
    let mut each: Vec<String> = groups;
    if !each.contains(&of.text) {
        each.push(of.text.clone());
    }
    let times = free_name("times", schema);
    let asked = if repeated { "> 1" } else { "is 1" };
    let largest = crate::parse::value_in(&format!("largest([{}]) {asked}", crate::parse::piece(&times)))?;
    if !replace_in_step(step, at, &largest) {
        return None;
    }
    let note = the_rest_in_our_words(step, schema);
    let columns: Vec<String> = each.iter().map(|name| crate::parse::piece(name).to_string()).collect();
    let steps = if let Step::Keep { .. } = &*step { in_the_groups(step, schema)? } else { format!("then {}", said(step)) };
    Some(format!(". Count the rows of each, and ask for the largest count: `then add [{}] as row_count() by [{}] {steps}`{note}", crate::parse::piece(&times), columns.join(", ")))
}

/// The grammar's word for a summary that R and pandas call by another, for a look at what stands around a question.
fn our_word_for(name: &str) -> &str {
    match name {
        "sum" => "total",
        "mean" => "average",
        "max" => "largest",
        "min" => "smallest",
        other => other,
    }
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
        ("str", "replace_all") => "str_replace_all",
        // pandas counts these from 0, and the grammar's word from 1.
        ("dt", "weekday") => "dayofweek",
        ("dt", "floor" | "truncate") => "date_trunc",
        // A number's words, and a date has none like them.
        ("dt", "round" | "ceil") => "to_a_nearer_time",
        ("dt", "to_string") => "strftime",
        ("dt", "normalize") => "date",
        ("dt", "days" | "total_days") => "days_of",
        ("dt", "seconds" | "total_seconds") => "seconds_of",
        ("dt", "total_minutes") => "minutes_of",
        ("dt", "total_hours") => "hours_of",
        ("dt", "time") => "time_of_day",
        ("str", "isdigit" | "isnumeric" | "isdecimal") => "all_digits",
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
        "sub" | "subtract" => "minus",
        "mul" | "multiply" => "times",
        "div" | "truediv" | "divide" => "over_it",
        "where" => "kept_where",
        "size" | "len" | "length" => "how_many",
        // A column of polars' has a `cut`, with a class below its first end and one above its last. One of pandas' has none.
        "cut" => "cut_all",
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
    Some(format!("{word}. {}", begun(&refusal.message)))
}

/// A message as it stands after another sentence: with a capital.
pub(crate) fn begun(message: &str) -> String {
    let mut letters = message.chars();
    match letters.next() {
        Some(first) if first.is_lowercase() => first.to_uppercase().chain(letters).collect(),
        _ => message.to_string(),
    }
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
    let gaps: Vec<String> = carried.iter().flat_map(|v| crate::check::columns_read(&v.value)).collect();
    let add = said(&Step::Add { values: carried, by, across: Vec::new(), span });
    let (sort, by_what) = a_sort(false, &gaps, schema);
    let (back, _) = a_sort(true, &gaps, schema);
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
    let (sort, by_what) = a_sort(false, &[], schema);
    let (first, by_what) = if rows_in_order() { (String::new(), "") } else { (format!("then {sort} "), by_what) };
    let place = crate::parse::piece(&free_name("place", schema));
    // `nth(pet[kind == "dog"], 2)` is the second dog, and the line was for the second row (2026-12-28).
    let (mut first, mut said) = (first, String::new());
    if let Some(Expr::Call { name, args, .. }) = args.first() {
        if let (SOME_OF | "filter", [_, question]) = (bare_name(name), args.as_slice()) {
            let kind: KindOf = &|e| type_of(e, schema).ok();
            let mut question = question.clone();
            in_our_words(&mut question, &mut String::new(), kind);
            if kind(&question) != Some(Type::Truth) {
                return None;
            }
            let asked = asked_by_a_when(&question);
            first.push_str(&format!("then keep where {} ", written(&asked.0)));
            said = asked.1;
        }
    }
    Some(format!(
        ". A row is found by its number in the order it stands in{by_what}: `{first}then add [{place}] as row_number(){by} then keep where [{place}] is {at}`{said}"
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
    let (mut value, mut note, mut at) = (value.clone(), String::new(), span);
    crate::check::values_in(&step).into_iter().for_each(|whole| {
        whole.walk(&mut |e| {
            if let Some(ours) = counted_from_one(e, span) {
                (value, at) = (ours, e.span());
            }
        })
    });
    in_our_words(&mut value, &mut note, kind);
    if names.is_empty() || !replace_in_step(&mut step, at, &value) {
        return None;
    }
    if matches!(step, Step::Keep { .. }) {
        let groups: Vec<String> = names.into_iter().map(|n| n.text).collect();
        let (line, sorting) = apart(&step, &groups, schema)?;
        return Some(format!(
            ". A group goes in the verb, after its values, and `keep` decides one row at a time. Make the group's answer a column first, then keep{sorting}: `{line}`{note}"
        ));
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
///
/// **`None` where the example has a column of its own** (2026-12-27). `add(sd())` was read again as
/// `standard_deviation([x])`, and the reader was told that the table has no `x`.
pub(crate) fn in_words_of_ours(value: &Expr, schema: &Schema) -> Option<(Expr, String)> {
    let kind: KindOf = &|e| type_of(e, schema).ok();
    let (mut ours, mut note) = (value.clone(), String::new());
    in_our_words(&mut ours, &mut note, kind);
    // A column of theirs can stand in quotes: `.sum("price")`.
    let mut theirs = Vec::new();
    value.walk(&mut |e| match e {
        Expr::Column(Name { text, .. }) | Expr::Text { value: text, .. } => theirs.push(text.clone()),
        _ => {}
    });
    let mut own = true;
    ours.walk(&mut |e| if let Expr::Column(column) = e { own &= theirs.contains(&column.text) });
    if !own {
        return None;
    }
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
    let last = match &*e {
        Expr::Arithmetic { op, left, right, .. } => last_of_a_month(left, *op, right, kind),
        _ => None,
    };
    if let Some(last) = last {
        *e = last;
    }
    if let Some(ours) = days_of_the_week(e) {
        *e = ours;
        if holds_a_weekday(std::slice::from_ref(e)) && !note.contains(COUNTS_FROM_MONDAY) {
            note.push_str(&format!(". `weekday`{COUNTS_FROM_MONDAY}"));
        }
    }
    // `[day] + days(30)` is one call here, `days_after([day], 30)`.
    let dated = match &*e {
        Expr::Arithmetic { op, left, right, .. } => days_from(left, *op, right, kind).and_then(|(_, example)| crate::parse::value_in(&example)),
        _ => None,
    };
    if let Some(dated) = dated {
        *e = dated;
    }
    if let Some((word, column, _)) = the_first_there_is(e) {
        let said = passing_over(word, column);
        if !note.contains(&said) {
            note.push_str(&said);
        }
        *e = Expr::Call { name: word.to_string(), args: vec![column.clone()], span: e.span() };
        return;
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
        if let Some(ours) = as_a_question(name, args, note, kind) {
            *e = ours;
            return;
        }
        // `[day].dt.year()`: a function that both have, asked of the column where the grammar gives it the column.
        let bare = bare_name(name);
        if name.starts_with('.') && vocabulary::is_function(bare) && !vocabulary::takes_nothing(bare) && vocabulary::accepts(bare, args.len()) {
            let mut args = args.clone();
            args.iter_mut().for_each(|arg| in_our_words(arg, note, kind));
            if let Some(ours) = crate::parse::value_in(&written(&Expr::Call { name: bare.to_string(), args, span: e.span() })) {
                *e = ours;
                return;
            }
        }
    }
    if a_length_beside_a_stretch(e, note, kind) {
        return;
    }
    for part in e.children_mut() {
        in_our_words(part, note, kind);
    }
    // `mean(due - day)`: the days from one date to the other are a number by a word of their own.
    if let (Expr::Arithmetic { .. }, Some(days)) = (&*e, stretch(e, kind)) {
        let said = whole_days(std::slice::from_ref(e), kind);
        if !note.contains(said) {
            note.push_str(said);
        }
        *e = days;
    }
}

/// How the grammar counts the days of a week.
const COUNTS_FROM_MONDAY: &str = " counts from Monday, which is 1, to Sunday, which is 7";

/// What is said behind a line whose `weekday` stands for another library's, which may count the days from another one (2026-12-27).
pub(crate) fn note_on_the_week(theirs: &[Expr], ours: &[Expr]) -> String {
    if theirs.iter().any(holds_another_librarys) && holds_a_weekday(ours) && !holds_a_weekday(theirs) { format!(". `weekday`{COUNTS_FROM_MONDAY}") } else { String::new() }
}

/// Whether the grammar's `weekday` stands in one of these.
fn holds_a_weekday(values: &[Expr]) -> bool {
    let mut found = false;
    values.iter().for_each(|value| value.walk(&mut |e| found |= matches!(e, Expr::Call { name, .. } if name == "weekday")));
    found
}

/// The word that a question is asked of: `month` for `month([day]) is 3`.
fn asked_of(question: &Expr) -> Option<&str> {
    match question {
        Expr::Compare { left, right, .. } => asked_of(left).or_else(|| asked_of(right)),
        Expr::In { left, .. } => asked_of(left),
        Expr::Call { name, .. } => Some(name),
        _ => None,
    }
}

/// The days of a week and the months of a year by their names, as the other libraries write them.
const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const MONTHS: [&str; 12] =
    ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// A date's day or month asked for by its name: pandas' `day.dt.day_name()`, R's `weekdays(day)`, lubridate's
/// `wday(day, label = TRUE)`, Julia's `monthabbr(day)` and `format(day, "%b")`.
///
/// **The number alone was told for the name** (2026-12-27), and nothing could be put beside it: `weekdays(day) %in% c("Saturday",
/// "Sunday")` was told that the set holds text while the column is a number.
struct ByName {
    /// The grammar's word for the number of it, `weekday` or `month`.
    word: &'static str,
    /// The first three letters alone, `Mon` and `Jan`.
    short: bool,
    date: Expr,
}

impl ByName {
    fn names(&self) -> Vec<&'static str> {
        let every: &[&'static str] = if self.word == "month" { &MONTHS } else { &DAYS };
        every.iter().map(|name| if self.short { &name[..3] } else { *name }).collect()
    }

    /// The number of a name, or `None` where nothing is called so.
    fn number_of(&self, name: &Expr) -> Option<Expr> {
        let Expr::Text { value, span } = name else { return None };
        let at = self.names().iter().position(|one| one == value)?;
        Some(Expr::Whole { value: at as i64 + 1, span: *span })
    }

    /// The numbers of several, the first one first.
    fn numbers_of(&self, names: &[Expr]) -> Option<Vec<Expr>> {
        let mut numbers = names.iter().map(|name| self.number_of(name)).collect::<Option<Vec<Expr>>>()?;
        numbers.sort_by_key(Expr::written_whole);
        Some(numbers)
    }

    /// The number that the date has, `weekday([day])`.
    fn number(&self, span: Span) -> Expr {
        Expr::Call { name: self.word.to_string(), args: vec![self.date.clone()], span }
    }

    /// Each number beside its name, as the value that the reader asked for.
    fn written_out(&self) -> String {
        let pairs: Vec<String> = self.names().iter().enumerate().map(|(at, name)| format!("{}, \"{name}\"", at + 1)).collect();
        format!("look_up({}, {}, otherwise missing)", written(&self.number(Span::new(0, 0))), pairs.join(", "))
    }
}

/// The name that a call asks for, where it asks for one, and what it says of it taken out of `by_name`.
fn by_its_name(bare: &str, args: &[Expr], by_name: &mut Vec<(String, Expr)>) -> Option<ByName> {
    let yes = |e: Option<&Expr>| matches!(e, Some(Expr::Truth { value: true, .. }));
    let date = args.first()?.clone();
    let (word, short) = match (bare, args.get(1)) {
        ("day_name" | "dayname", None) => ("weekday", false),
        ("dayabbr", None) => ("weekday", true),
        ("month_name" | "monthname", None) => ("month", false),
        ("monthabbr", None) => ("month", true),
        // lubridate's `months(1)` is a length of time.
        ("weekdays" | "months", short) if date.written_number().is_none() => {
            let short = yes(short) || yes(taken(by_name, "abbreviate").as_ref());
            (if bare == "months" { "month" } else { "weekday" }, short)
        }
        ("wday", second) if yes(second) || by_name.iter().any(|(n, v)| n == "label" && yes(Some(v))) => {
            taken(by_name, "label");
            // Its names are the same whichever day the week starts on.
            taken(by_name, "week_start");
            ("weekday", !matches!(taken(by_name, "abbr"), Some(Expr::Truth { value: false, .. })))
        }
        ("format" | "strftime" | "date_format" | "format_date" | "to_char", Some(Expr::Text { value, .. })) => a_name_asked_for(value)?,
        _ => return None,
    };
    Some(ByName { word, short, date })
}

/// The name that one mark of a pattern asks for, `%A`: the word for its number, and whether it is the first three letters alone.
fn a_name_asked_for(pattern: &str) -> Option<(&'static str, bool)> {
    let julia = respell::language() == Some(Language::Julia);
    Some(match pattern {
        "%A" => ("weekday", false),
        "%a" => ("weekday", true),
        "%B" => ("month", false),
        "%b" | "%h" => ("month", true),
        "E" if julia => ("weekday", false),
        "e" if julia => ("weekday", true),
        "U" if julia => ("month", false),
        "u" if julia => ("month", true),
        "EEEE" if !julia => ("weekday", false),
        "E" | "EE" | "EEE" if !julia => ("weekday", true),
        "MMMM" if !julia => ("month", false),
        "MMM" if !julia => ("month", true),
        _ => return None,
    })
}

/// The same of a value, with nothing else said in the call.
fn name_of_theirs(e: &Expr) -> Option<ByName> {
    let Expr::Call { name, args, .. } = e else { return None };
    let bare = bare_name(name);
    let (args, mut by_name) = in_their_order(bare, args);
    let named = by_its_name(bare, &args, &mut by_name)?;
    (is_foreign(e) && by_name.is_empty()).then_some(named)
}

/// A question about the name of a day or of a month asked of its number, `weekday([day]) is 1` for `day.dt.day_name() == "Monday"`,
/// and one about a period beside a text, `day.dt.to_period("M") == "2026-02"` (2026-12-27), asked of the text.
fn by_its_number(e: &Expr) -> Option<Expr> {
    match e {
        Expr::In { left, set, negated, span } => {
            if let Some(named) = name_of_theirs(left) {
                let set = named.numbers_of(set)?;
                return Some(Expr::In { left: Box::new(named.number(left.span())), set, negated: *negated, span: *span });
            }
            let left = Box::new(a_period_beside(left, set)?);
            Some(Expr::In { left, set: set.clone(), negated: *negated, span: *span })
        }
        Expr::Compare { op, left, right, span } => {
            let turned = name_of_theirs(right).is_some() || a_period_beside(right, std::slice::from_ref(left)).is_some();
            let (asked, beside) = if turned { (right, left) } else { (left, right) };
            let (asked, beside) = match name_of_theirs(asked) {
                Some(named) if matches!(op, Compare::Is | Compare::IsNot) => (named.number(asked.span()), named.number_of(beside)?),
                Some(_) => return None,
                None => (a_period_beside(asked, std::slice::from_ref(beside))?, beside.as_ref().clone()),
            };
            let (left, right) = if turned { (beside, asked) } else { (asked, beside) };
            Some(Expr::Compare { op: *op, left: Box::new(left), right: Box::new(right), span: *span })
        }
        _ => None,
    }
}

/// `day.dt.to_period("M")` beside a month written as pandas writes one, `"2026-02"`, or a quarter, `"2026Q1"`: the text of that part.
fn a_period_beside(period: &Expr, beside: &[Expr]) -> Option<Expr> {
    let Expr::Call { name, args, span } = period else { return None };
    let (given, _) = in_their_order("to_period", args);
    let ([date, Expr::Text { value: unit, .. }], "to_period") = (given.as_slice(), bare_name(name)) else { return None };
    let shaped = |form: &str| {
        !beside.is_empty()
            && beside.iter().all(|e| {
                matches!(e, Expr::Text { value, .. } if value.len() == form.len()
                    && value.chars().zip(form.chars()).all(|(c, f)| if f == '0' { c.is_ascii_digit() } else { c == f }))
            })
    };
    let x = written(date);
    let text = match unit.to_lowercase().as_str() {
        "m" if shaped("0000-00") => format!("first_characters(to_text({x}), 7)"),
        "q" if shaped("0000Q0") => a_quarter(&x),
        "y" | "a" if shaped("0000") => format!("first_characters(to_text({x}), 4)"),
        _ => return None,
    };
    let mut ours = crate::parse::value_in(&text)?;
    if let Expr::Call { span: at, .. } = &mut ours {
        *at = *span;
    }
    Some(ours)
}

/// How another library counts the days of a week.
#[derive(Clone, Copy, PartialEq)]
enum Week {
    /// From Monday, which is 1: Julia, polars, and lubridate with `week_start = 1`.
    AsHere,
    /// From Monday, which is 0: pandas.
    FromZero,
    /// From Sunday, which is 1: lubridate and data.table.
    FromSunday,
}

impl Week {
    /// The number of the same day here, or `None` where the week has no day of that number.
    fn here(self, day: i64) -> Option<i64> {
        match self {
            Week::AsHere => (1..=7).contains(&day).then_some(day),
            Week::FromZero => (0..=6).contains(&day).then_some(day + 1),
            Week::FromSunday => (1..=7).contains(&day).then_some(if day == 1 { 7 } else { day - 1 }),
        }
    }
}

/// The day of the week as another library asks for it, with how it counts them, and the date.
///
/// **A number beside it means another day here** (2026-12-27). `filter(wday(day) %in% c(1, 7))`, lubridate's weekend, was told
/// `keep(is_in(weekday(day), 1, 7))`, which keeps Monday and Sunday, and pandas' `.dt.weekday.isin([5, 6])` Friday and Saturday.
fn weekday_of_theirs(e: &Expr) -> Option<(Week, Expr)> {
    let Expr::Call { name, args, .. } = e else { return None };
    let (given, mut by_name) = in_their_order("weekday", args);
    let [date] = given.as_slice() else { return None };
    let starts = taken(&mut by_name, "week_start").map(|start| start.written_whole());
    let week = match (bare_name(name), respell::language(), starts) {
        ("wday" | "dayofweek", _, Some(Some(1))) => Week::AsHere,
        ("wday", _, None | Some(Some(7))) => Week::FromSunday,
        ("dayofweek" | "day_of_week", Some(Language::Python), None) => Week::FromZero,
        ("dayofweek", Some(Language::Julia), None) => Week::AsHere,
        _ => return None,
    };
    // `label = TRUE` asks for the names of the days.
    (is_foreign(e) && by_name.is_empty()).then(|| (week, date.clone()))
}

/// The call of a question whose first value is such a day, `.isin(.dt.weekday([day]), c(5, 6))`, with its values as they are here.
fn its_first_is_a_weekday(e: &Expr) -> Option<(String, Vec<Expr>)> {
    let Expr::Call { name, args, span } = e else { return None };
    let asks = bare_name(name);
    let several = matches!(asks, "isin" | "is_in" | "is.element");
    let (first, rest) = args.split_first()?;
    if let Some(named) = name_of_theirs(first) {
        let rest = match rest {
            [Expr::Call { name: list, args: names, span }] if several && list == "c" => {
                vec![Expr::Call { name: "c".to_string(), args: named.numbers_of(names)?, span: *span }]
            }
            names if several && !names.is_empty() => named.numbers_of(names)?,
            [one] if matches!(asks, "eq" | "ne") => vec![named.number_of(one)?],
            _ => return None,
        };
        return Some((name.clone(), std::iter::once(named.number(first.span())).chain(rest).collect()));
    }
    if several {
        let texts = match rest {
            [Expr::Call { name: list, args, .. }] if list == "c" => args.as_slice(),
            texts => texts,
        };
        if let Some(text) = a_period_beside(first, texts) {
            return Some((name.clone(), std::iter::once(text).chain(rest.iter().cloned()).collect()));
        }
    }
    let (week, date) = weekday_of_theirs(first)?;
    let ours = Expr::Call { name: "weekday".to_string(), args: vec![date], span: first.span() };
    let number = |value: i64| Expr::Whole { value, span: *span };
    let rest = match rest {
        [Expr::Call { name: list, args: days, span }] if several && list == "c" => {
            vec![Expr::Call { name: "c".to_string(), args: in_order(week, days)?.into_iter().map(number).collect(), span: *span }]
        }
        days if several && !days.is_empty() => in_order(week, days)?.into_iter().map(number).collect(),
        [day] if matches!(asks, "eq" | "ne") => vec![number(week.here(day.written_whole()?)?)],
        // The days of a week that starts on a Sunday stand in another order here.
        days if matches!(asks, "gt" | "ge" | "lt" | "le" | "between" | "is_between") && !days.is_empty() => {
            let days = days.iter().map(Expr::written_whole).collect::<Option<Vec<i64>>>()?;
            match in_the_same_order(week, &days) {
                Some(moved) => moved.into_iter().map(number).collect(),
                // `between(wday(day), 2, 6)` is Monday to Friday, and was told Tuesday to Saturday (2026-12-27). From Monday on, the two
                // weeks have their days in one order. With Sunday in it, the day is counted as the reader counts it.
                None if days.len() == 2 && days.iter().all(|day| (2..=7).contains(day)) => days.into_iter().map(|day| number(day - 1)).collect(),
                None => {
                    let ours = crate::parse::value_in(&format!("remainder({}, 7) + 1", written(&ours)))?;
                    return Some((name.clone(), std::iter::once(ours).chain(days.into_iter().map(number)).collect()));
                }
            }
        }
        _ => return None,
    };
    Some((name.clone(), std::iter::once(ours).chain(rest).collect()))
}

/// The days of a set, as they are counted here, Monday first.
fn in_order(week: Week, days: &[Expr]) -> Option<Vec<i64>> {
    let mut here = days.iter().map(|day| week.here(day.written_whole()?)).collect::<Option<Vec<i64>>>()?;
    here.sort_unstable();
    Some(here)
}

/// Numbers that days are held against, before or after: each moves by as much. Not where Sunday is among them and comes first there.
fn in_the_same_order(week: Week, days: &[i64]) -> Option<Vec<i64>> {
    match week {
        Week::AsHere => Some(days.to_vec()),
        Week::FromZero => Some(days.iter().map(|day| day + 1).collect()),
        Week::FromSunday => None,
    }
}

/// A question about the day of the week, with the numbers as the grammar counts the days. `None` for any other value.
fn days_of_the_week(e: &Expr) -> Option<Expr> {
    if let Some(asked) = by_its_number(e) {
        return Some(asked);
    }
    let weekday = |date: Expr, span: Span| Box::new(Expr::Call { name: "weekday".to_string(), args: vec![date], span });
    let number = |value: i64, span: Span| Box::new(Expr::Whole { value, span });
    // lubridate's own number, for a question of before and after: its Sunday is 1, and Monday 2.
    let as_theirs = |date: Expr| crate::parse::value_in(&format!("remainder(weekday({}), 7) + 1", written(&date))).map(Box::new);
    match e {
        Expr::In { left, set, negated, span } => {
            let (week, date) = weekday_of_theirs(left)?;
            let set = in_order(week, set)?.into_iter().map(|day| Expr::Whole { value: day, span: *span }).collect();
            Some(Expr::In { left: weekday(date, left.span()), set, negated: *negated, span: *span })
        }
        Expr::Compare { op, left, right, span } => {
            let turned = weekday_of_theirs(right).is_some();
            let (asked, day) = if turned { (right, left) } else { (left, right) };
            let ((week, date), day) = (weekday_of_theirs(asked)?, day.written_whole()?);
            let (asked, day) = match (op, in_the_same_order(week, &[day])) {
                (Compare::Is | Compare::IsNot, _) => (weekday(date, asked.span()), number(week.here(day)?, *span)),
                (_, Some(moved)) => (weekday(date, asked.span()), number(moved[0], *span)),
                (_, None) => (as_theirs(date)?, number(day, *span)),
            };
            let (left, right) = if turned { (day, asked) } else { (asked, day) };
            Some(Expr::Compare { op: *op, left, right, span: *span })
        }
        Expr::Call { span, .. } => {
            let (name, args) = its_first_is_a_weekday(e)?;
            Some(Expr::Call { name, args, span: *span })
        }
        _ => None,
    }
}

/// The question that holds the call at `at` beside a number, and the same with the number as it is here.
fn beside_a_number(step: &Step, at: Span) -> Option<(Span, Expr)> {
    let mut found = None;
    crate::check::values_in(step).into_iter().for_each(|value| {
        value.walk(&mut |e| {
            let holds = match e {
                Expr::In { left, .. } => left.span() == at,
                Expr::Compare { left, right, .. } => left.span() == at || right.span() == at,
                _ => false,
            };
            if holds && found.is_none() {
                found = days_of_the_week(e).map(|ours| (e.span(), ours));
            }
            if found.is_none() {
                found = counted_from_one(e, at).map(|ours| (e.span(), ours));
            }
        })
    });
    found
}

/// pandas' `cumcount() + 1` is the number of the row, which `row_number()` gives as it stands (2026-12-27).
fn counted_from_one(e: &Expr, at: Span) -> Option<Expr> {
    let Expr::Arithmetic { op: Arith::Add, left, right, span } = e else { return None };
    let (call, one) = if left.span() == at { (left, right) } else { (right, left) };
    let counts = matches!(call.as_ref(), Expr::Call { name, .. } if bare_name(name) == "cumcount");
    (counts && call.span() == at && one.written_whole() == Some(1))
        .then(|| Expr::Call { name: "row_number".to_string(), args: Vec::new(), span: *span })
}

/// `due - day > days(5)` and pandas' `(end - start) / pd.Timedelta(days = 7)`: the length of time beside the days between two
/// dates is a number of days there. Whether it was so.
fn a_length_beside_a_stretch(e: &mut Expr, note: &mut String, kind: KindOf) -> bool {
    let (Expr::Compare { left, right, .. } | Expr::Arithmetic { op: Arith::Divide, left, right, .. }) = e else { return false };
    let (between, length) = if in_days(right).is_some() { (left, right) } else { (right, left) };
    let Some(days) = in_days(length).and_then(|(_, days)| crate::parse::value_in(&days)) else { return false };
    let mut ours = between.as_ref().clone();
    in_our_words(&mut ours, note, kind);
    if !matches!(&ours, Expr::Call { name, .. } if name == "days_between") {
        return false;
    }
    let one = days.written_whole() == Some(1);
    (**between, **length) = (ours.clone(), days);
    if let (true, Expr::Arithmetic { .. }) = (one, &*e) {
        *e = ours;
    }
    true
}

/// pandas' `shop.isin(["a", "c"])` and `shop.str.contains("a")`, and R's `str_detect(shop, "a")`, as the grammar's own
/// question, to stand inside another value (2026-12-27).
///
/// Each has a line where it stands alone, and inside another call it stayed as the reader wrote it: `shop.isin(["a"]).sum()`
/// was told `total(.isin([shop], c("a")))`.
fn as_a_question(name: &str, args: &[Expr], note: &mut String, kind: KindOf) -> Option<Expr> {
    let bare = bare_name(name);
    let (mut args, by_name) = in_their_order(bare, args);
    let as_itself = by_name.iter().any(|(n, v)| matches!((n.as_str(), v), ("regex", Expr::Truth { value: false, .. }) | ("literal", Expr::Truth { value: true, .. })));
    let bare = if bare == "str_contains" && as_itself { "contains" } else { bare };
    let mut inner = String::new();
    args.iter_mut().for_each(|arg| in_our_words(arg, &mut inner, kind));
    let message = pattern_test(bare, &args).or_else(|| question_between(bare, &args))?;
    let example = [" is written `", "so the text is read as itself: `"].iter().find_map(|before| message.split_once(before))?.1.strip_suffix('`')?;
    // `"..."` stands for what the question does not say in the grammar's words.
    let asked = (!example.contains("\"...\"")).then(|| crate::parse::value_in(example))??;
    if !note.contains(&inner) {
        note.push_str(&inner);
    }
    // pandas' `na = False` says what a missing text answers.
    let hole = by_name.into_iter().find(|(n, v)| n == "na" && matches!(v, Expr::Truth { .. }));
    Some(match hole {
        Some((_, answer)) => Expr::Call { name: "first_present".to_string(), span: asked.span(), args: vec![asked, answer] },
        None => asked,
    })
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
    let mut args = args.to_vec();
    let by_a_word = args.iter_mut().fold(false, |found, arg| past_the_gaps(arg) || found);
    let (given_by_name, args): (Vec<&Expr>, Vec<&Expr>) = args.iter().partition(|a| matches!(a, Expr::Call { name, .. } if name.starts_with(GIVEN_BY_NAME)));
    // `any(name starts with "q", value > 4)`: the grammar's own word, with a comma for its `as`.
    if let [selector, test] = args.as_slice() {
        if names_columns(selector) {
            return Some(format!("`{name}` puts its question after `as`: `{name} {} as {}`", written(selector), written(test)));
        }
    }
    // A column of yes and no is a question too, and so is `between([fee], 20, 60)`.
    let question = |e: &&Expr| {
        matches!(
            e,
            Expr::Compare { .. } | Expr::Logic { .. } | Expr::Not { .. } | Expr::IsMissing { .. } | Expr::In { .. } | Expr::TextTest { .. }
        ) || type_of(e, schema).ok() == Some(Type::Truth)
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
    let (mut step, mut groups) = (read_step(), read_groups());
    if let (true, Some((kept, over))) = (groups.is_empty(), step.as_ref().and_then(with_its_over)) {
        (step, groups) = (Some(kept), over);
    }
    let of_a_group = matches!(step, Some(Step::Summarize { .. })) || !groups.is_empty();
    if args.len() > 1 && !of_a_group {
        return Some(format!("`{name}` is not needed here. Questions are joined with `{word}`: `{}`", in_its_place(span, &joined)));
    }
    let passed_over = by_a_word
        || given_by_name.iter().any(|a| matches!(a, Expr::Call { name, args, .. } if name.ends_with("na.rm") && matches!(args[..], [Expr::Truth { value: true, .. }])));
    // A `not` in front of it is read with it: `not any(...)` asks whether every row says no.
    let around = step.as_ref().and_then(|step| the_not_around(step, span));
    let keep = step.as_ref().and_then(|step| if let Step::Keep { condition, .. } = step { Some((step, condition)) } else { None });
    let asks = OfMany { every, question: joined.clone(), passed_over, span };
    let Counted { value: counted, which, note } = counted_answers(asks, around.is_some(), keep.is_some());
    let at = around.unwrap_or(span);
    let Some((keep, condition)) = keep else {
        // The `not` goes with it, or the line would turn the answer round once more.
        if let Some(around) = around {
            ABOUT.with(|about| about.set(Some(around)));
        }
        let with_it = around.map_or(String::new(), |_| {
            let sign = match respell::language() {
                Some(Language::R | Language::Julia) => "!",
                Some(Language::Python) => "~",
                None => "not",
            };
            format!(". It takes the place of the `{sign}` too")
        });
        return Some(format!("`{name}` asks one question of all the rows in a group, and the grammar counts {which}: `{}`{with_it}{note}", in_its_place(at, &counted)));
    };
    let first = counted_first(keep, &groups, schema);
    let (example, sorting, note) = first.unwrap_or_else(|| (in_its_place(at, &counted), String::new(), note));
    if of_a_group {
        return Some(format!("`{name}` asks one question of all the rows in a group, and the grammar counts {which}{sorting}: `{example}`{note}"));
    }
    let alone = of_each_row_alone(condition, schema).map(|asked| format!(". Of each row alone, it needs no `{name}`: `{asked}`")).unwrap_or_default();
    Some(format!("`keep` looks at one row at a time{alone}. `{name}` asks one question of all the rows, and the grammar counts {which}{sorting}: `{example}`{note}"))
}

/// A question with every `any` and `all` in it taken off, for a reader who meant each row. `None` where another part asks many rows.
fn of_each_row_alone(condition: &Expr, schema: &Schema) -> Option<String> {
    fn off(e: &mut Expr, kind: KindOf) {
        if let Some(asks) = one_question_of_many(e, kind) {
            *e = asks.question;
        }
        e.children_mut().into_iter().for_each(|part| off(part, kind));
    }
    let mut asked = condition.clone();
    let kind: KindOf = &|e| type_of(e, schema).ok();
    off(&mut asked, kind);
    in_our_words(&mut asked, &mut String::new(), kind);
    let mut of_many = holds_another_librarys(&asked);
    asked.walk(&mut |e| of_many |= matches!(e, Expr::Call { name, .. } if vocabulary::is_aggregate(name) || vocabulary::is_window(name)));
    (!of_many).then(|| written(&asked))
}

/// One question of all the rows, `any(sky is "fog")`.
struct OfMany {
    /// Whether it is `all`.
    every: bool,
    question: Expr,
    /// Whether the reader's own call passes over a missing value, as `na.rm = TRUE` says.
    passed_over: bool,
    span: Span,
}

/// The same as a count of the rows that answer it, with what is counted, and what is said of a missing value.
struct Counted {
    value: Expr,
    which: &'static str,
    note: String,
}

/// Whether a column in a value is empty in some rows, as the host says, or is made by the pipeline, where nobody has looked.
///
/// The host looks only where it holds the table, and it says which language it is.
fn reads_a_gap(e: &Expr) -> bool {
    let theirs = FROM.with(|from| from.borrow().1.names());
    fn reads(e: &Expr, empty: &dyn Fn(&str) -> bool) -> bool {
        match e {
            Expr::Column(column) => empty(&column.text),
            Expr::IsMissing { .. } => false,
            // The last of them is there for the rows that have none of the others, and a `when` always picks one of its answers.
            Expr::Call { name, args, .. } if name == "first_present" => args.iter().all(|each| reads(each, empty)),
            Expr::When { arms, otherwise, .. } => {
                arms.iter().any(|(_, answer)| reads(answer, empty)) || otherwise.as_deref().map_or(true, |rest| matches!(rest, Expr::Missing { .. }) || reads(rest, empty))
            }
            other => other.clone().children_mut().into_iter().any(|each| reads(each, empty)),
        }
    }
    reads(e, &|name| crate::check::has_gaps(name) || respell::language().is_some() && !theirs.is_empty() && !theirs.iter().any(|each| each == name))
}

/// Whether every gap that a question reads is in a column of the kind that answers with nothing in the reader's library too.
fn open_there_too(e: &Expr) -> bool {
    let (mut some, mut all) = (false, true);
    e.walk(&mut |part| {
        if let Expr::Column(column) = part {
            if reads_a_gap(part) {
                some = true;
                all &= crate::check::answers_with_nothing(&column.text);
            }
        }
    });
    some && all
}

/// What pandas answers of a question where a value in it is missing: no, and yes where it asks whether one is not another.
///
/// `None` where every row has an answer, and `Some(None)` where the parts of the question answer in two ways.
fn over_a_gap(e: &Expr) -> Option<Option<bool>> {
    match e {
        Expr::Logic { left, right, .. } => match (over_a_gap(left), over_a_gap(right)) {
            (None, answer) | (answer, None) => answer,
            (left, right) if left == right => left,
            _ => Some(None),
        },
        Expr::Not { inner, .. } => over_a_gap(inner).map(|answer| answer.map(|yes| !yes)),
        Expr::IsMissing { .. } => None,
        Expr::Call { name, args, .. } if name == "first_present" && matches!(args.last(), Some(Expr::Truth { .. })) => None,
        other if !reads_a_gap(other) => None,
        // It has none there either, and what stands beside it may have one. `isin` says no in a column of any kind.
        other if !matches!(other, Expr::In { .. }) && open_there_too(other) => Some(None),
        // Each of the two has an answer of its own there, and those are held to each other.
        other if of_two_questions(other) => Some(None),
        Expr::Compare { op: Compare::IsNot, .. } | Expr::In { negated: true, .. } => Some(Some(true)),
        _ => Some(Some(false)),
    }
}

/// `first_present([sky] is "fog", no)`: a question with an answer for the rows that have none.
fn or_else(question: Expr, answer: bool) -> Expr {
    let span = question.span();
    Expr::Call { name: "first_present".to_string(), args: vec![question, Expr::Truth { value: answer, span }], span }
}

/// A question as the reader's own library answers it over a missing value: all of it as pandas does, or the sets in it alone, for R's `%in%`
/// says no there where its other questions say nothing.
fn answered(question: Expr, all_of_it: bool) -> Expr {
    match (over_a_gap(&question), question) {
        (None, question) => question,
        (Some(Some(answer)), question) if all_of_it || matches!(question, Expr::In { .. }) => or_else(question, answer),
        (_, Expr::Logic { op, left, right, span }) => {
            Expr::Logic { op, left: Box::new(answered(*left, all_of_it)), right: Box::new(answered(*right, all_of_it)), span }
        }
        (_, Expr::Not { inner, span }) => Expr::Not { inner: Box::new(answered(*inner, all_of_it)), span },
        (_, question) if !of_two_questions(&question) => question,
        (_, Expr::Compare { op, left, right, span }) => {
            // A column has no answer of its own to give where it is empty.
            let side = |e: Expr| if matches!(e, Expr::Column(_)) { e } else { answered(e, all_of_it) };
            // Nothing is not a yes and not a no, so pandas says yes to a `!=` beside an empty one.
            let empty = all_of_it && [&left, &right].iter().any(|e| matches!(***e, Expr::Column(_)) && reads_a_gap(e) && !open_there_too(e));
            let both = Expr::Compare { op, left: Box::new(side(*left)), right: Box::new(side(*right)), span };
            if empty { or_else(both, op == Compare::IsNot) } else { both }
        }
        (_, question) => question,
    }
}

/// A question as the reader's own library answers it over a missing value, for the place where it stands. `no_answer_is_no` in a `keep` and
/// a `when`, which take the two alike: only what is turned round there, or held to another question, needs an answer of its own.
///
/// **pandas says no to every question about a missing value** and yes to a `!=`, and R says no with `%in%` and `grepl` alone (2026-12-28).
/// `~((west.price > 100) | (west.hours > 2))` lost the rows with no hours, and `np.where(~(west.hours > 2) & west.dear, "a", "b")` gave them "b".
fn as_theirs(question: Expr, no_answer_is_no: bool) -> Expr {
    match (respell::language(), question) {
        (Some(Language::Python), question) if crate::check::gaps_are_passed_over() => question,
        (Some(Language::Python), Expr::Logic { op, left, right, span }) if no_answer_is_no => {
            Expr::Logic { op, left: Box::new(as_theirs(*left, true)), right: Box::new(as_theirs(*right, true)), span }
        }
        (Some(Language::Python), question) => match over_a_gap(&question) {
            None => question,
            Some(Some(false)) if no_answer_is_no => question,
            _ => answered(question, true),
        },
        (Some(Language::R), question) => as_r(question, no_answer_is_no),
        (_, question) => question,
    }
}

/// [`as_theirs`] for R, whose questions answer nothing too, but for a set and a `grepl`. The second arrives with its answer, for what
/// stands there is `contains` by then, and stringr's `str_detect` is that as well.
fn as_r(question: Expr, no_answer_is_no: bool) -> Expr {
    let side = |e: Expr| if is_question(&e) { as_r(e, false) } else { e };
    match question {
        Expr::Logic { op, left, right, span } => {
            Expr::Logic { op, left: Box::new(as_r(*left, no_answer_is_no)), right: Box::new(as_r(*right, no_answer_is_no)), span }
        }
        Expr::Not { inner, span } => Expr::Not { inner: Box::new(as_r(*inner, false)), span },
        Expr::Compare { op, left, right, span } => Expr::Compare { op, left: Box::new(side(*left)), right: Box::new(side(*right)), span },
        Expr::In { negated, .. } if (negated || !no_answer_is_no) && over_a_gap(&question).is_some() => or_else(question, negated),
        Expr::Call { ref name, ref args, .. } if name == "first_present" => match args.as_slice() {
            [test @ Expr::TextTest { .. }, Expr::Truth { value: false, .. }] if no_answer_is_no || !reads_a_gap(test) => test.clone(),
            _ => question,
        },
        other => other,
    }
}

/// A value of a `mutate` with [`as_theirs`] in each question that it holds, `(kind %in% "dog") + 1`. What is asked of many rows at once is
/// told by [`counted_answers`].
fn with_their_answers(value: Expr) -> Expr {
    if is_question(&value) {
        return as_theirs(value, false);
    }
    match value {
        Expr::When { arms, otherwise, span } => Expr::When {
            arms: arms.into_iter().map(|(asked, answer)| (as_theirs(asked, true), with_their_answers(answer))).collect(),
            otherwise: otherwise.map(|rest| Box::new(with_their_answers(*rest))),
            span,
        },
        Expr::Call { ref name, .. } if vocabulary::is_aggregate(name) || vocabulary::is_window(name) => value,
        mut value => {
            value.children_mut().into_iter().for_each(|part| *part = with_their_answers(part.clone()));
            value
        }
    }
}

/// The values of a `mutate` as [`with_their_answers`] has them, and what is said of it. `None` where nothing is another.
pub(crate) fn with_the_answers_theirs_has(values: &[crate::plan::Named]) -> Option<(Vec<crate::plan::Named>, String)> {
    let mut said = String::new();
    let kept = values
        .iter()
        .map(|each| {
            let mut kept = each.clone();
            kept.value = with_their_answers(each.value.clone());
            said = said_once(&said, &said_of_the_answer(respell::language(), &each.value, &kept.value));
            kept
        })
        .collect::<Vec<_>>();
    let other = values.iter().zip(&kept).any(|(was, is)| written(&was.value) != written(&is.value));
    (other || !said.is_empty()).then_some((kept, said))
}

/// A question that a `when` asks, as [`as_theirs`] has it, and what is said of that.
fn asked_by_a_when(test: &Expr) -> (Expr, String) {
    let asked = as_theirs(test.clone(), true);
    let said = said_of_the_answer(respell::language(), test, &asked);
    (asked, said)
}

/// What R and Julia make of no values at all, which is what `na.rm = TRUE` and `skipmissing` leave of a group of nothing but gaps. `None`
/// where that is a missing value, or stops, and such a group is left out there as it is here.
fn made_of_none(e: &Expr) -> Option<f64> {
    let Expr::Call { name, args, .. } = e else { return None };
    let (given, of): (Vec<&Expr>, Vec<&Expr>) = args.iter().partition(|a| matches!(a, Expr::Call { name, .. } if name.starts_with(GIVEN_BY_NAME)));
    let [of] = of.as_slice() else { return None };
    let mut of = (*of).clone();
    let past = past_the_gaps(&mut of)
        || given.iter().any(|a| matches!(a, Expr::Call { name, args, .. } if name.ends_with("na.rm") && matches!(args[..], [Expr::Truth { value: true, .. }])));
    // Where the reader says it with Julia's `init`, the line has that number in it.
    let said = given.iter().any(|a| matches!(a, Expr::Call { name, .. } if name.ends_with("init")));
    if !past || said || is_question(&of) || !reads_a_gap(&of) {
        return None;
    }
    match (bare_name(name), respell::language()?) {
        ("sum", Language::R | Language::Julia) => Some(0.0),
        ("max", Language::R) => Some(f64::NEG_INFINITY),
        ("min", Language::R) => Some(f64::INFINITY),
        ("mean" | "std" | "var", Language::Julia) => Some(f64::NAN),
        _ => None,
    }
}

/// A `keep` that asks about a whole group, with the reader's own answer for a group that has no values, and what is said of it.
///
/// **Such a group was left out** (2026-12-28). `filter(!(sum(fee, na.rm = TRUE) > 50))` keeps a vet with no fee at all, whose sum is 0 in R
/// and in Julia. A `total` of no values is missing, and so is the `not` in front of it.
///
/// Where the sum is not held to a plain number, `sum(fee, na.rm = TRUE) / n() < 20`, the 0 is given to the `total` itself.
pub(crate) fn with_groups_of_no_values(condition: &mut Expr) -> Option<String> {
    fn sums(e: &mut Expr) -> bool {
        if made_of_none(e) == Some(0.0) {
            let span = e.span();
            *e = Expr::Call { name: "first_present".to_string(), args: vec![e.clone(), Expr::Whole { value: 0, span }], span };
            return true;
        }
        e.children_mut().into_iter().fold(false, |found, part| sums(part) || found)
    }
    fn put(e: &mut Expr, kept: bool, answers: &mut Vec<bool>, empty: &mut Vec<String>, zero: &mut bool) {
        match e {
            Expr::Logic { left, right, .. } => {
                put(left, kept, answers, empty, zero);
                put(right, kept, answers, empty, zero);
            }
            Expr::Not { inner, .. } => put(inner, false, answers, empty, zero),
            Expr::Compare { op, left, right, .. } => {
                let (Some(one), Some(other), true) = (
                    made_of_none(left).or(left.written_number()),
                    made_of_none(right).or(right.written_number()),
                    left.written_number().is_some() != right.written_number().is_some(),
                ) else {
                    *zero |= sums(e);
                    return;
                };
                let answer = match op {
                    Compare::Is => one == other,
                    Compare::IsNot => one != other,
                    Compare::Less => one < other,
                    Compare::LessOrEqual => one <= other,
                    Compare::Greater => one > other,
                    Compare::GreaterOrEqual => one >= other,
                };
                // A `keep` leaves out what has no answer, as it does a no.
                if kept && !answer {
                    return;
                }
                e.walk(&mut |part| {
                    let name = written(part);
                    if matches!(part, Expr::Column(_)) && !empty.contains(&name) {
                        empty.push(name);
                    }
                });
                answers.push(answer);
                *e = or_else(e.clone(), answer);
            }
            _ => *zero |= sums(e),
        }
    }
    let (mut answers, mut empty, mut zero) = (Vec::new(), Vec::new(), false);
    // The groups of a `keep` are held round its question.
    let condition = match condition {
        Expr::Call { name, args, .. } if name == crate::check::STRAY_BY => args.first_mut()?,
        other => other,
    };
    put(condition, true, &mut answers, &mut empty, &mut zero);
    let whose = if respell::language() == Some(Language::R) { "R" } else { "Julia" };
    let of_sums = if zero {
        format!(". A sum of no values is 0 in {whose} and missing here, so `first_present` gives the 0")
    } else {
        String::new()
    };
    let Some(first) = answers.first() else { return zero.then_some(of_sums) };
    let answer = if answers.iter().all(|each| each == first) { format!("`{}`", in_their_word(*first)) } else { "yes or no".to_string() };
    let columns = empty.iter().map(|name| format!("`{name}`")).collect::<Vec<_>>().join(" or ");
    Some(format!(". For a group with no {columns} at all, `first_present` gives {answer}, as {whose} does{of_sums}"))
}

/// Whether an `is` or an `is not` holds two questions to each other, `([fee] > 40) is not ([kg] > 20)`, or a question to a yes or a no.
fn of_two_questions(e: &Expr) -> bool {
    let Expr::Compare { op: Compare::Is | Compare::IsNot, left, right, .. } = e else { return false };
    // A column of yes and no is one side of it too (2026-12-28): `(fee > 40) != ok` was told a line that keeps other rows.
    let answer = |e: &Expr| matches!(e, Expr::Truth { .. }) || matches!(e, Expr::Column(_)) && type_of(e, &known_but(&[])).ok() == Some(Type::Truth);
    is_question(left) && (is_question(right) || answer(right)) || is_question(right) && answer(left)
}

/// A yes or a no as the reader's language writes it.
fn in_their_word(yes: bool) -> &'static str {
    match (respell::language(), yes) {
        (Some(Language::R), true) => "TRUE",
        (Some(Language::R), false) => "FALSE",
        (Some(Language::Python), true) => "True",
        (Some(Language::Python), false) => "False",
        (Some(Language::Julia), true) => "true",
        (Some(Language::Julia), false) => "false",
        (None, true) => "yes",
        (None, false) => "no",
    }
}

/// What is said of a `first_present` that a line has and the reader's own does not.
fn said_of_the_answer(language: Option<Language>, before: &Expr, after: &Expr) -> String {
    let mut empty: Vec<String> = Vec::new();
    before.walk(&mut |e| {
        let name = written(e);
        if matches!(e, Expr::Column(_)) && reads_a_gap(e) && !empty.contains(&name) {
            empty.push(name);
        }
    });
    // R's `grepl` comes with its answer beside it, which is not a word that the reader wrote.
    let of_grepl = |of: &Expr| matches!(language, Some(Language::R)) && matches!(of, Expr::TextTest { .. });
    let given = |question: &Expr, own: bool| {
        let mut answers = Vec::new();
        question.walk(&mut |e| {
            if let Expr::Call { name, args, .. } = e {
                if let ("first_present", [of, .., Expr::Truth { value, .. }]) = (name.as_str(), args.as_slice()) {
                    if !(own && of_grepl(of)) {
                        answers.push(*value);
                    }
                }
            }
        });
        answers
    };
    let answers = given(after, false);
    if answers.is_empty() || answers.len() == given(before, true).len() || empty.is_empty() {
        return String::new();
    }
    let answer = match answers.as_slice() {
        [first, rest @ ..] if rest.iter().all(|each| each == first) => format!("`{}`", in_their_word(*first)),
        _ => "yes or no".to_string(),
    };
    let whose = match language {
        Some(Language::Python) if !crate::check::gaps_are_passed_over() => "pandas",
        Some(Language::Python) => "polars",
        Some(Language::R) => "R",
        _ => "yours",
    };
    let columns = empty.iter().map(|name| format!("`{name}`")).collect::<Vec<_>>().join(" or ");
    format!(". Where {columns} is missing, `first_present` gives {answer}, as {whose} does")
}

/// [`OfMany`] as a count, with the `not` in front of it where there is one. `kept` where a `keep` asks it, which takes no answer for a no.
///
/// **`all` counts the rows that say yes, and holds that to all of them** (2026-12-28). It counted the ones that say no, and a row with a
/// missing value says neither, so a group with one was kept where dplyr and pandas leave it out.
///
/// **And a row with a missing value is not one thing to the three libraries.** To dplyr it says nothing, and `!any(...)` is then open too, so
/// the group is kept only where every row says no. To pandas it says no, and yes to `!=`. polars passes over it, as R does with `na.rm = TRUE`.
fn counted_answers(asks: OfMany, turned_round: bool, kept: bool) -> Counted {
    let OfMany { every, question, passed_over, span } = asks;
    let language = respell::language();
    let pandas = language == Some(Language::Python) && !crate::check::gaps_are_passed_over();
    // A column of yes and no with holes in it is asked past them by pandas too.
    let passed_over = passed_over || crate::check::gaps_are_passed_over() || pandas && matches!(question, Expr::Column(_));
    let call = |name: &str, args: Vec<Expr>| Expr::Call { name: name.to_string(), args, span };
    let count = |question: Expr| call("total", vec![call("to_number", vec![question])]);
    let always = match &question {
        Expr::Not { inner, .. } => matches!(**inner, Expr::IsMissing { .. }),
        other => matches!(other, Expr::IsMissing { .. }),
    };
    // In a `keep`, a count that is missing keeps nothing, and neither does one of no rows.
    let as_it_is = kept && !turned_round && over_a_gap(&question) == Some(Some(false));
    let asked = match () {
        // R's `%in%` has an answer for every row, and `na.rm = TRUE` has nothing of it to pass over.
        _ if passed_over && language == Some(Language::R) && (every || turned_round || !kept) => as_r(question.clone(), false),
        _ if passed_over && language == Some(Language::R) => as_r(question.clone(), true),
        _ if passed_over || as_it_is => question.clone(),
        _ => answered(question.clone(), pandas),
    };
    // Where nobody has looked for a gap, a row may have one.
    let gap = over_a_gap(&asked).is_some() || language.is_none() && !always;
    let past = |question: Expr| if passed_over && over_a_gap(&question).is_some() && !(kept && every == turned_round) { or_else(question, false) } else { question };
    let (yes, no) = (asked.clone(), turned(asked.clone()));
    let (zero, rows) = (Expr::Whole { value: 0, span }, call("row_count", Vec::new()));
    let (op, said, right, which) = match (every, turned_round) {
        (false, false) => (Compare::Greater, past(yes), zero, "how many rows answer it"),
        (false, true) if gap && !passed_over => (Compare::Is, no, rows, "how many rows say no to it, which one with a missing value does not"),
        (false, true) => (Compare::Is, past(yes), zero, "how many rows answer it"),
        (true, false) if always || passed_over => (Compare::Is, past(no), zero, "how many rows do not answer it"),
        (true, false) if written(&asked) == written(&question) => {
            (Compare::Is, yes, rows, "how many rows say yes to it, which one with a missing value does not")
        }
        (true, false) => (Compare::Is, yes, rows, "how many rows say yes to it"),
        (true, true) => (Compare::Greater, past(no), zero, "how many rows say no to it"),
    };
    let open = !kept && !passed_over && over_a_gap(&asked).is_some() && matches!(language, Some(Language::R | Language::Julia));
    let note = if open {
        let word = if every { "all" } else { "any" };
        let missing = if language == Some(Language::R) { "NA" } else { "missing" };
        format!(". Where a missing value leaves the answer open, `{word}` is `{missing}` there and `{}` here", in_their_word(false))
    } else {
        said_of_the_answer(language, &question, &said)
    };
    Counted { value: Expr::Compare { op, left: Box::new(count(said)), right: Box::new(right), span }, which, note }
}

/// The question inside `any(sky is "fog")` or pandas' `.any()`, in the grammar's words where it has another library's.
fn one_question_of_many(e: &Expr, kind: KindOf) -> Option<OfMany> {
    let Expr::Call { name, args, span } = e else { return None };
    let every = match bare_name(name) {
        "any" | "anyNA" => false,
        "all" | "every" => true,
        _ => return None,
    };
    let given = |a: &&Expr| matches!(a, Expr::Call { name, .. } if name.starts_with(GIVEN_BY_NAME));
    let mut asked = args.iter().filter(|a| !given(a));
    let (question, more) = (asked.next()?, asked.next());
    if more.is_some() || names_columns(question) {
        return None;
    }
    let mut question = among_some(question).filter(|_| !every).unwrap_or_else(|| question.clone());
    let by_a_word = past_the_gaps(&mut question);
    if name == "anyNA" {
        question = Expr::IsMissing { inner: Box::new(question), negated: false, span: *span };
    }
    in_our_words(&mut question, &mut String::new(), kind);
    Some(OfMany { every, question, passed_over: by_a_word || args.iter().any(|a| given(&a)), span: *span })
}

/// `kind[fee > 40] == "dog"` where only a yes is counted, by a `sum` or an `any`: `fee > 40 & kind == "dog"` (2026-12-28).
///
/// With the brackets as a `when`, a group with no fee over 40 had a missing count, and it is 0.
fn among_some(question: &Expr) -> Option<Expr> {
    if !is_question(question) {
        return None;
    }
    let mut found: Vec<(Span, Expr, Expr)> = Vec::new();
    question.walk(&mut |e| {
        if let Expr::Call { name, args, span } = e {
            if let (SOME_OF | "filter", [of, which]) = (bare_name(name), args.as_slice()) {
                found.push((*span, of.clone(), which.clone()));
            }
        }
    });
    let [(at, of, which)] = found.as_slice() else { return None };
    if !is_question(which) {
        return None;
    }
    let mut asked = question.clone();
    replace_in(&mut asked, *at, of).then(|| Expr::Logic { op: Logic::And, left: Box::new(which.clone()), right: Box::new(asked), span: question.span() })
}

/// Julia's `skipmissing(...)`, R's `na.omit(...)` and pandas' `.dropna()` taken off a question, and whether one was there. Each says what
/// `na.rm = TRUE` says.
///
/// **It was taken off and not heard** (2026-12-28), so `!any(skipmissing(g.fine .> 2))` lost each group with one fine that is not known.
fn past_the_gaps(e: &mut Expr) -> bool {
    let mut found = false;
    while let Expr::Call { name, args, .. } = e {
        let ([of], "skipmissing" | "na.omit" | "dropna" | "drop_nulls") = (args.as_slice(), bare_name(name)) else { break };
        (*e, found) = (of.clone(), true);
    }
    e.children_mut().into_iter().fold(found, |found, part| past_the_gaps(part) || found)
}

/// polars' `~(pl.col("sky") == "fog").any().over("station")` in a `keep`: the step without the `over`, and its groups (2026-12-28). With a `not` in
/// front of it the reader was told that a column has no method called `any`. `None` where two of them have other groups.
fn with_its_over(step: &Step) -> Option<(Step, Vec<String>)> {
    fn out(e: &mut Expr, all: &mut Vec<Vec<String>>) {
        if let Expr::Call { name, args, .. } = e {
            if bare_name(name) == "over" && matches!(args.first(), Some(Expr::Call { name, .. }) if matches!(bare_name(name), "any" | "all")) {
                let named = |e: &Expr| match e {
                    Expr::Column(c) => Some(c.text.clone()),
                    Expr::Text { value, .. } => Some(value.clone()),
                    _ => None,
                };
                let listed = args[1..].iter().flat_map(|one| match one {
                    Expr::Call { name, args, .. } if name == "c" => args.iter().collect::<Vec<_>>(),
                    one => vec![one],
                });
                all.push(listed.map(named).collect::<Option<Vec<_>>>().unwrap_or_default());
                *e = args[0].clone();
            }
        }
        e.children_mut().into_iter().for_each(|part| out(part, all));
    }
    let mut kept = step.clone();
    let Step::Keep { condition, .. } = &mut kept else { return None };
    let mut all = Vec::new();
    out(condition, &mut all);
    let groups = all.first()?.clone();
    (!groups.is_empty() && all.iter().all(|one| *one == groups)).then_some((kept, groups))
}

/// Where the `not` stands that is in front of the part at `span` in a step.
fn the_not_around(step: &Step, span: Span) -> Option<Span> {
    let mut around = None;
    crate::check::values_in(step).into_iter().for_each(|value| {
        value.walk(&mut |e| {
            if let Expr::Not { inner, span: whole } = e {
                around = around.or((inner.span() == span).then_some(*whole));
            }
        })
    });
    around
}

/// `n() > 2 and any(sky is "fog")`, where a word in front of the `any` is another library's: what is said of the `any`, whose line has both.
fn beside_a_question_of_many(schema: &Schema) -> Option<String> {
    let step = read_step()?;
    let Step::Keep { condition, .. } = &step else { return None };
    let mut found = None;
    condition.walk(&mut |e| {
        if found.is_none() {
            found = one_question_of_many(e, &|e| type_of(e, schema).ok()).map(|_| e.clone());
        }
    });
    let Expr::Call { name, args, span } = found? else { return None };
    counted_first(&step, &read_groups(), schema)?;
    let (name, args) = match (bare_name(&name), args.as_slice()) {
        ("anyNA", [of]) => ("any", vec![Expr::IsMissing { inner: Box::new(of.clone()), negated: false, span }]),
        (name, _) => (name, args.clone()),
    };
    question_of_many(name, &args, span, schema)
}

/// A `keep` with every answer about many rows a column first, in one `add` that has the groups, whichever words it is written in.
///
/// **Only the first `any` was put right** (2026-12-28). `any(sky is "fog") and any(sky is "clear")` kept the rows that are clear, and what
/// stood beside it, `n() > 2`, was worked out over the whole table.
///
/// The steps, what is said of a `sort` among them, and what is said behind them.
fn counted_first(keep: &Step, groups: &[String], schema: &Schema) -> Option<(String, String, String)> {
    // A `not` goes down to each question behind it, `not (any(a) and any(b))`, for the count of a question turned round is another one.
    // `held` where it stands beside another, `any(a) is any(b)`, and a count that is missing is not a no.
    fn each(e: &mut Expr, turned_round: bool, held: bool, note: &mut String, kind: KindOf) {
        if let Some(asks) = one_question_of_many(e, kind) {
            let counted = counted_answers(asks, turned_round, !held);
            if !note.contains(&counted.note) {
                note.push_str(&counted.note);
            }
            *e = counted.value;
            return;
        }
        let mut of_many = false;
        e.walk(&mut |part| of_many |= one_question_of_many(part, kind).is_some());
        match e {
            Expr::Not { inner, .. } if of_many => {
                each(inner, !turned_round, held, note, kind);
                *e = (**inner).clone();
            }
            Expr::Logic { op, left, right, .. } if turned_round && of_many => {
                *op = if *op == Logic::And { Logic::Or } else { Logic::And };
                each(left, true, held, note, kind);
                each(right, true, held, note, kind);
            }
            Expr::Compare { op: op @ (Compare::Is | Compare::IsNot), left, right, .. } if of_many => {
                if turned_round {
                    *op = if *op == Compare::Is { Compare::IsNot } else { Compare::Is };
                }
                each(left, false, true, note, kind);
                each(right, false, true, note, kind);
            }
            other if turned_round => *other = turned(other.clone()),
            other => other.children_mut().into_iter().for_each(|part| each(part, false, held, note, kind)),
        }
    }
    let mut step = keep.clone();
    let Step::Keep { condition, .. } = &mut step else { return None };
    let mut note = String::new();
    each(condition, false, false, &mut note, &|e| type_of(e, schema).ok());
    in_our_words(condition, &mut note, &|e| type_of(e, schema).ok());
    if holds_another_librarys(condition) {
        return None;
    }
    // A part is found by its place, so the step is read once more as it is written now.
    let steps = crate::check::steps_in(&said(&step))?;
    apart(steps.first()?, groups, schema).map(|(steps, sorting)| (steps, sorting, note))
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
        // What it answers for a missing value is turned with it.
        Expr::Call { name, mut args, span } if name == "first_present" && args.len() == 2 && matches!(args[1], Expr::Truth { .. }) => {
            if let Expr::Truth { value, .. } = &mut args[1] {
                *value = !*value;
            }
            args[0] = turned(args[0].clone());
            Expr::Call { name, args, span }
        }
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
                            // Where another library's call stands beside it, the line is of this part, and the whole of it follows.
                            let mut theirs = false;
                            e.walk(&mut |part| theirs |= matches!(part, Expr::Call { name, .. } if !crate::vocabulary::is_function(name)));
                            found = Some(written(if theirs { with } else { e }));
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
        "strip" | "str_strip" | "strip_chars" | "lstrip" | "rstrip" | "strip_chars_start" | "strip_chars_end" => &["x", "characters"],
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
        "cut" | "cut_all" => &["x", "breaks", "labels"],
        "findInterval" => &["x", "vec"],
        "mask" | "kept_where" => &["x", "cond", "other"],
        "na_if" => &["x", "y"],
        "mean" => &["x", "trim"],
        "weighted.mean" => &["x", "w"],
        "as.Date" | "as_date" | "as.POSIXct" | "as.POSIXlt" | "strptime" | "fast_strptime" | "parse_date" | "parse_datetime" | "as.IDate" | "format" | "strftime" => &["x", "format"],
        "floor_date" | "ceiling_date" | "date_trunc" | "trunc" | "to_period" => &["x", "unit"],
        // Every name comes after the values these join.
        "paste" | "paste0" | "str_c" | "glue" | "str_glue" | "recode" | "case_match" | "recode_values" | "replace_values" => &[],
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
        "bins" => "breaks",
        "freq" | "every" | "units" => "unit",
        other => other,
    }
}

/// The names that change nothing in what the grammar's word answers: it passes over a
/// missing value without being told.
const CHANGES_NOTHING: &[&str] = &["na.rm", "skipna", "axis", "numeric_only", "fixed", "useBytes", "names", "quiet"];

/// `skipna = False` asks for what the grammar's words do not do, and `skipna = True` for
/// what they do anyway.
fn changes_nothing(name: &str, value: &Expr) -> bool {
    // R's `na.rm = FALSE` asks for a missing answer where a value is missing, as `skipna = False` does.
    let kept = matches!(name, "skipna" | "na.rm" | "na_rm") && matches!(value, Expr::Truth { value: false, .. });
    // The grammar's clock is UTC, so another zone would move the hours.
    let in_utc = match value {
        Expr::Text { value, .. } => name == "tz" && matches!(value.as_str(), "UTC" | "GMT" | "Etc/UTC"),
        Expr::Truth { value, .. } => name == "utc" && *value,
        _ => false,
    };
    // The grammar's `between` takes in both of its ends.
    in_utc
        || (matches!(name, "inclusive" | "closed") && matches!(value, Expr::Text { value, .. } if value == "both"))
        || CHANGES_NOTHING.contains(&name) && !kept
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
                // pandas and polars count the characters from 0: `slice(stop = 3)` is the first three (2026-12-27).
                let first = if name == "slice_text" { 0 } else { 1 };
                ordered.push(Expr::Whole { value: first, span: Span::new(0, 0) })
            }
            None => open = true,
        }
    }
    ordered.extend(rest);
    // polars' `price.rank("ordinal")` says the method first.
    if name == "rank" && matches!(ordered.get(1), Some(Expr::Text { .. })) {
        by_name.push(("method".to_string(), ordered.remove(1)));
    }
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
        if let (".rolling", (of, options)) = (window.as_str(), in_their_order("rolling", of)) {
            let [value, rows, more @ ..] = of.as_slice() else { return None };
            let mut options: Vec<(String, Expr)> = more.iter().map(|e| (written(e), e.clone())).chain(options).chain(by_name).collect();
            let told = in_its_words(over_the_last(name, value, rows, &mut options, kind)?, value, kind);
            return Some(told.leaving_out(options.into_iter().map(|(n, _)| n).collect()));
        }
        // And `price.expanding().mean()`, every row so far.
        if window == ".expanding" {
            let so_far = match name { "sum" => "cumsum", "mean" => "cummean", "count" => "cum_count", _ => return None };
            return in_gods_words(so_far, of, kind);
        }
    }
    if let Some(told) =
        a_period_as_text(name, &args, kind)
            .or_else(|| how_many_pieces(name, &args, kind))
            .or_else(|| pieces_joined(name, &args, kind))
            .or_else(|| digits_left(name, &args, kind))
            .or_else(|| moved_by_a_row(name, &args, kind))
    {
        return Some(told);
    }
    let of_some = matches!(args.first(), Some(Expr::Call { name, .. }) if matches!(name.as_str(), SOME_OF | ".filter"));
    // `mean(fee)` is missing where one fee is, in R and in Julia, and that is said to a reader who did not write that it should not be.
    let stops_at_a_gap = matches!(respell::language(), Some(Language::R | Language::Julia))
        && matches!(name, "sum" | "mean" | "max" | "min" | "median" | "sd" | "maximum" | "minimum" | "std")
        && !by_name.iter().any(|(n, _)| n == "na.rm")
        && matches!(args.as_slice(), [of] if !of_some && !is_question(of) && reads_a_gap(of) && !past_the_gaps(&mut of.clone()));
    // `length(na.omit(fee))` counts the values, and `row_count()` counts the rows with none too (2026-12-28).
    if let ("length" | "len" | "size" | "how_many" | "nrow" | "NROW" | "n", [of]) = (name, args.as_slice()) {
        let mut value = of.clone();
        if past_the_gaps(&mut value) && !matches!(value, Expr::Call { .. }) {
            return Some(Told::words(format!("total(to_number({} is not missing))", in_front_of_is(&value)), 1));
        }
    }
    // `maximum(skipmissing(fine), init = 0)`: Julia stops at a group with no fine at all where nothing says what it gets, and the line left that
    // out (2026-12-28). A `sum` that begins at another number than 0 adds it to every group.
    let begins = |word: &str, given: &(String, Expr)| given.0 == "init" && given.1.written_number().is_some_and(|n| word != "total" || n == 0.0);
    let word = match name { "maximum" => "largest", "minimum" => "smallest", "sum" => "total", _ => "" };
    if let (true, Some(Language::Julia), [of]) = (!word.is_empty(), respell::language(), args.as_slice()) {
        let mut value = of.clone();
        if let (true, Some(at)) = (past_the_gaps(&mut value), by_name.iter().position(|given| begins(word, given))) {
            let init = written(&by_name.remove(at).1);
            return Some(
                Told::words(format!("first_present({word}({}), {init})", written(&value)), 1)
                    .saying(format!(". `first_present` gives the {init} to a group with no values, as `init` does"))
                    .leaving_out(by_name.into_iter().map(|(n, _)| n).collect()),
            );
        }
    }
    // `all(skipmissing(fine .> 2))` says it in another way than `na.rm = TRUE` does.
    if matches!(name, "any" | "all" | "every") && args.iter_mut().fold(false, |found, arg| past_the_gaps(arg) || found) {
        by_name.push(("na.rm".to_string(), Expr::Truth { value: true, span: Span::new(0, 0) }));
    }
    // R's `mean(price > 100, na.rm = TRUE)` leaves the same rows out.
    let leaves_out = by_name.iter().any(|(n, v)| n == "na.rm" && matches!(v, Expr::Truth { value: true, .. }));
    if let (true, Some(asked)) = (name == "sum", args.first_mut()) {
        *asked = among_some(asked).unwrap_or_else(|| asked.clone());
    }
    let mut inner = String::new();
    for arg in args.iter_mut().chain(by_name.iter_mut().map(|(_, value)| value)) {
        in_our_words(arg, &mut inner, kind);
    }
    // R's, pandas' and polars' `sum` of no rows is 0, and a `total` of none is missing.
    if let (true, "sum", Some(Expr::When { otherwise, .. })) = (of_some, name, args.first_mut()) {
        otherwise.get_or_insert_with(|| Box::new(Expr::Whole { value: 0, span: Span::new(0, 0) }));
    }
    // pandas counts a row with a missing value as a no, and dplyr and polars pass over it, so none of the three has a missing count (2026-12-28).
    let mut said_of_it = None;
    if let ("sum" | "mean", Some(asked)) = (name, args.first_mut().filter(|asked| is_question(asked))) {
        let past = leaves_out || crate::check::gaps_are_passed_over();
        let given = match respell::language() {
            Some(Language::Python) if !past => answered(asked.clone(), true),
            // R's `%in%` answers first, and what is still open is passed over.
            Some(Language::R) => match as_r(asked.clone(), false) {
                asked if past && name == "sum" && over_a_gap(&asked).is_some() => or_else(asked, false),
                asked => asked,
            },
            Some(_) if past && name == "sum" && over_a_gap(asked).is_some() => or_else(asked.clone(), false),
            _ => asked.clone(),
        };
        if written(&given) != written(asked) {
            said_of_it = Some(said_of_the_answer(respell::language(), asked, &given));
            *asked = given;
        }
    }
    let mut told = the_word(name, &args, &mut by_name, kind)?;
    if let Some(said) = said_of_it {
        told = told.also(said);
    } else if let Some(asked) = args.first().filter(|asked| !leaves_out && is_question(asked)) {
        told = told.also(rows_with_no_answer(name, asked));
    }
    if let (true, Some(word)) = (stops_at_a_gap, told.word) {
        told = told.also(format!(". `{word}` passes over a missing value, and `{name}` gives a missing one"));
    }
    // `seq_len(length(shop))` says how many, and `row_number()` asks for no count. An answer in hours says itself that it is days.
    if name == "seq_len" {
        inner.clear();
    }
    told.note = said_once(&told.note, &inner);
    let left: Vec<String> = args
        .iter()
        .skip(told.holds)
        .filter(|a| !matches!(a, Expr::Truth { .. }))
        .map(written)
        .chain(by_name.into_iter().filter(|(n, v)| !changes_nothing(n, v)).map(|(n, _)| n))
        .collect();
    Some(told.leaving_out(left))
}

/// Two notes as one, with each sentence in it once (2026-12-27). `as.numeric(difftime(due, day, units = "weeks"))` was told twice
/// that the earlier date goes first. Each sentence of a note begins with a full stop and a space.
fn said_once(first: &str, then: &str) -> String {
    if !(first.is_empty() || first.starts_with(". ")) || !(then.is_empty() || then.starts_with(". ")) {
        return if first.contains(then) { first.to_string() } else { format!("{first}{then}") };
    }
    let mut all: Vec<String> = Vec::new();
    for note in [first, then] {
        let mut sentence = String::new();
        for part in note.split(". ").skip(1) {
            if !sentence.is_empty() {
                sentence.push_str(". ");
            }
            sentence.push_str(part);
            // A line of code can hold the same two signs.
            if sentence.matches('`').count() % 2 == 0 && sentence.matches('"').count() % 2 == 0 {
                all.push(std::mem::take(&mut sentence));
            }
        }
        all.extend((!sentence.is_empty()).then_some(sentence));
    }
    let said = |(at, one): &(usize, &String)| {
        !all.iter().enumerate().any(|(i, other)| i < *at && other == *one || other.len() > one.len() && other.starts_with(one.as_str()))
    };
    all.iter().enumerate().filter(said).map(|(_, one)| format!(". {one}")).collect()
}

/// pandas' `day.dt.to_period("M").astype(str)`, the month of a date as a text (2026-12-27). The period alone is a date here,
/// so its text was the whole of that date.
fn a_period_as_text(name: &str, args: &[Expr], kind: KindOf) -> Option<Told> {
    let [Expr::Call { name: period, args: of, .. }, asked, ..] = args else { return None };
    let text = matches!(asked, Expr::Text { value, .. } if value.starts_with("str") || value == "object");
    let (of, _) = in_their_order("to_period", of);
    let ([date, Expr::Text { value: unit, .. }], true) = (of.as_slice(), matches!(name, "astype" | "cast") && text && bare_name(period) == "to_period") else {
        return None;
    };
    let (mut date, mut note) = (date.clone(), String::new());
    in_our_words(&mut date, &mut note, kind);
    let x = written(&date);
    let example = match unit.to_lowercase().as_str() {
        "m" => format!("first_characters(to_text({x}), 7)"),
        "q" => a_quarter(&x),
        "y" | "a" => format!("to_text(year({x}))"),
        "d" => format!("to_text(to_date({x}))"),
        _ => return None,
    };
    Some(Told::words(example, 2).saying(note))
}

/// **What day it is, or what time**: R's `Sys.Date()`, which R answers before the pipeline, and the step with that answer in it, in the
/// grammar's words (2026-12-27).
///
/// `add(days = Sys.Date() - read_on)` was told `add(days = answer - read_on)`, and one date taken from another was refused in turn. Python and
/// Julia work the day out before god sees it.
fn the_clock_first(name: &str, args: &[Expr], schema: &Schema) -> Option<String> {
    let made = match name {
        "Sys.Date" | "today" => Type::Date,
        "Sys.time" | "now" => Type::Timestamp,
        _ => return None,
    };
    if !args.is_empty() || respell::language() != Some(Language::R) {
        return None;
    }
    let mut step = read_step()?;
    let answer = Name { text: crate::check::free_name("answer", schema), span: Span::new(0, 0) };
    let mut asked = Vec::new();
    crate::check::values_in(&step).into_iter().for_each(|value| {
        value.walk(&mut |e| if let Expr::Call { name: called, args, span } = e {
            if called == name && args.is_empty() {
                asked.push(*span);
            }
        })
    });
    if asked.is_empty() || !asked.into_iter().all(|at| replace_in_step(&mut step, at, &Expr::Column(answer.clone()))) {
        return None;
    }
    let mut known = schema.clone();
    known.columns.push((answer.text.clone(), made));
    let note = the_rest_in_our_words(&mut step, &known);
    if crate::check::values_in(&step).into_iter().any(|value| holds_another_librarys(value) || type_of(value, &known).is_err()) {
        return None;
    }
    let answer = &answer.text;
    Some(format!(
        ". god runs no function of R's in a pipeline, so let R answer it first and use the name: `{answer} <- {name}()`, then `{}`{note}",
        said(&step)
    ))
}

/// R's `c(NA, diff(price))`, `c(NA, head(price, -1))`, `c(NA, price[-n()])` and `c(price[-1], NA)`, by which base R sets each row beside
/// the one before it or after it (2026-12-27).
fn moved_by_a_row(name: &str, args: &[Expr], kind: KindOf) -> Option<Told> {
    let ("c", [first, last]) = (name, args) else { return None };
    let fills = |e: &Expr| matches!(e, Expr::Missing { .. } | Expr::Text { .. } | Expr::Truth { .. }) || e.written_number().is_some();
    let (fill, moved, in_front) = match (fills(first), fills(last)) {
        (true, false) => (first, last, true),
        (false, true) => (last, first, false),
        _ => return None,
    };
    let Expr::Call { name: call, args: of, .. } = moved else { return None };
    let (of, _) = in_their_order(bare_name(call), of);
    let without = of.get(1);
    let one = without.and_then(Expr::written_whole) == Some(-1);
    // `price[-n()]` and `price[-length(price)]` leave the last row out.
    let the_last = matches!(without, Some(Expr::Arithmetic { op: Arith::Subtract, left, right, .. })
        if left.written_whole() == Some(0) && matches!(&**right, Expr::Call { name, .. } if matches!(name.as_str(), "n" | "length" | "row_count")));
    let x = of.first()?.clone();
    let at = Span::new(0, 0);
    let filled = |word: &str, args: Vec<Expr>| {
        let given = Expr::Call { name: format!("{GIVEN_BY_NAME}default"), args: vec![fill.clone()], span: at };
        let args: Vec<Expr> = if matches!(fill, Expr::Missing { .. }) { args } else { args.into_iter().chain([given]).collect() };
        in_gods_words(word, &args, kind).map(|told| Told { holds: 2, ..told })
    };
    match (in_front, bare_name(call)) {
        (true, "diff") if without.is_none() => {
            let told = in_gods_words("diff", &[x], kind)?;
            Some(match fill {
                Expr::Missing { .. } => Told { holds: 2, ..told },
                fill => Told { example: format!("when(row_number() is 1, {}, otherwise {})", written(fill), told.example), holds: 2, ..told },
            })
        }
        (true, "head") if one => filled("lag", vec![x]),
        (true, SOME_OF) if the_last => filled("lag", vec![x]),
        (false, "tail" | SOME_OF) if one => filled("lead", vec![x]),
        _ => None,
    }
}

/// `as.integer(gsub("[A-Z]", "", shelf))`: the number in a text, once its letters are out (2026-12-27). A pattern of letters was
/// told `replace_text([shelf], "...", "")`.
fn digits_left(name: &str, args: &[Expr], kind: KindOf) -> Option<Told> {
    let numbers = |e: Option<&Expr>| {
        matches!(e, Some(Expr::Text { value, .. }) if ["int", "uint", "float", "double", "number"].iter().any(|s| value.to_lowercase().starts_with(s)))
    };
    let made_a_number = match name {
        "astype" | "cast" => numbers(args.get(1)),
        name => matches!(name.trim_start_matches("pd."), "as.numeric" | "as.integer" | "as.double" | "as_integer" | "to_numeric" | "float" | "int"),
    };
    let (true, Some(Expr::Call { name: changes, args: given, .. })) = (made_a_number, args.first()) else { return None };
    let changes = bare_name(changes);
    let (given, by_name) = in_their_order(changes, given);
    let (x, pattern) = match (changes, given.as_slice()) {
        ("gsub" | "sub", [pattern, Expr::Text { value, .. }, x]) if value.is_empty() => (x, pattern),
        ("str_replace" | "str_replace_all" | "replace", [x, pattern, Expr::Text { value, .. }]) if value.is_empty() => (x, pattern),
        ("str_remove" | "str_remove_all", [x, pattern]) => (x, pattern),
        _ => return None,
    };
    let as_itself = by_name.iter().any(|(n, v)| matches!((n.as_str(), v), ("fixed", Expr::Truth { value: true, .. }) | ("regex", Expr::Truth { value: false, .. })));
    let Expr::Text { value: pattern, .. } = pattern else { return None };
    let letters = matches!(
        pattern.trim_end_matches('+'),
        "[A-Z]" | "[a-z]" | "[A-Za-z]" | "[a-zA-Z]" | "[[:alpha:]]" | "[A-Za-z ]" | "[a-zA-Z ]" | "[^0-9.]" | "[^0-9.-]" | "[^0-9\\.]" | "[^\\d.]"
    );
    if !letters || as_itself {
        return None;
    }
    let (mut x, mut note) = (x.clone(), String::new());
    in_our_words(&mut x, &mut note, kind);
    Some(Told::word("digits_of", format!("digits_of({})", written(&x)), args.len()).saying(format!("{note}. It leaves a minus sign out")))
}

/// The quarter of a year as a text, `2026Q1`, which sorts as the quarters do.
fn a_quarter(x: &str) -> String {
    format!("join_text(to_text(year({x})), \"Q\", to_text(round_above(month({x}) / 3)))")
}

/// The first of January of a date's year.
fn first_of_its_year(x: &str) -> String {
    format!("to_date(join_text(to_text(year({x})), \"-01-01\"))")
}

/// The Monday and the Thursday of a date's week. The week belongs to the year that its Thursday is in, by ISO's rule.
fn monday_of(date: &str) -> String {
    format!("days_after({date}, 1 - weekday({date}))")
}

fn thursday_of(date: &str) -> String {
    format!("days_after({date}, 4 - weekday({date}))")
}

/// The number of a week by the day of it that says which year it belongs to: how many sevens of days that year has had by then
/// (2026-12-27). The Monday alone was told for it, which is a date.
fn number_of_the_week(day: &str) -> String {
    format!("round_below(days_between({}, {day}) / 7) + 1", first_of_its_year(day))
}

/// What is said where a question is counted (2026-12-27). To R's `%in%` and to pandas a row with no value answers no,
/// so it is one of the rows that `mean` divides by, and one that a turned question counts. Here it has no answer.
fn rows_with_no_answer(name: &str, asked: &Expr) -> &'static str {
    let turned = matches!(asked, Expr::Not { .. } | Expr::Compare { op: Compare::IsNot, .. } | Expr::In { negated: true, .. });
    let asks_for_holes = matches!(asked, Expr::IsMissing { .. }) || matches!(asked, Expr::Not { inner, .. } if matches!(**inner, Expr::IsMissing { .. }));
    match name.trim_start_matches("np.") {
        "mean" | "average" if !asks_for_holes => ". A row where the value is missing has no answer, and is not counted",
        "sum" if turned && !asks_for_holes => ". A row where the value is missing has no answer, and is not counted",
        _ => "",
    }
}

/// The mark of a window that zoo or RcppRoll lays around the row, where the reader's call says nothing of it.
const IN_THE_MIDDLE: &str = "\u{2}";

/// An answer over the last few rows, `rolling(average([price]), 7)`. What the reader said of the window that changes
/// nothing, or that the line holds, is taken out of `options`, and the rest is named as left out.
///
/// **`price.rolling(2, min_periods = 1).sum()` was told `rolling(total([price]), 2)`** (2026-12-27), whose first row is
/// missing where pandas answers with the row itself, and nothing said so.
fn over_the_last(of: &str, value: &Expr, rows: &Expr, options: &mut Vec<(String, Expr)>, kind: KindOf) -> Option<Told> {
    let answer = in_gods_words(of, std::slice::from_ref(value), kind)?;
    let window = format!("rolling({}, {})", answer.example, written(rows));
    let in_the_middle = taken(options, IN_THE_MIDDLE).is_some();
    let enough = |n: &str| matches!(n, "min_periods" | "min_samples");
    options.retain(|(n, v)| {
        !(matches!(v, Expr::Missing { .. })
            || enough(n) && v.written_whole().is_some() && v.written_whole() == rows.written_whole()
            || matches!((n.as_str(), v), ("center", Expr::Truth { value: false, .. }))
            || matches!((n.as_str(), v), ("closed" | "align", Expr::Text { value, .. }) if value == "right")
            || matches!(n.as_str(), "axis" | "method"))
    });
    // One row is enough: every row so far, until the window is full.
    let from_the_first = options.iter().position(|(n, v)| enough(n) && v.written_whole() == Some(1));
    let x = written(value);
    let so_far = match of {
        "sum" => Some(format!("running_total({x})")),
        "mean" => Some(format!("running_total({x}) / running_total(to_number({} is not missing))", in_front_of_is(value))),
        _ => None,
    };
    if let (Some(at), Some(so_far)) = (from_the_first, so_far) {
        options.remove(at);
        // **By the place of the row, and not where `rolling` is missing**: a hole in the window makes it missing
        // too, and every row so far is no answer there.
        return Some(Told::words(format!("when(row_number() < {}, {so_far}, otherwise {window})", written(rows)), 2).saying(answer.note).also(format!(
            ". `rolling` is missing until there are {} rows, and the rows so far give the answer there. It is also missing where a value in the window is",
            written(rows)
        )));
    }
    let told = Told::word("rolling", window, 2).saying(answer.note);
    Some(match () {
        _ if in_the_middle || options.iter().any(|(n, _)| n == "center" || n == "align") => {
            told.also(". `rolling` answers for a row and the ones before it, and yours for the rows on both sides")
        }
        _ if options.iter().any(|(n, _)| enough(n)) => told.also(format!(". `rolling` is missing until there are {} rows", written(rows))),
        _ => told,
    })
}

/// A value as part of a sum.
///
/// **A question is 1 or 0 there** (2026-12-27): `(col.p > 8).mul(col.k)` was told `[p] > 8 * [k]`, which asks whether
/// `[p]` is above eight times `[k]`.
fn part(e: &Expr) -> String {
    match e {
        Expr::Arithmetic { .. } => format!("({})", written(e)),
        e if is_question(e) => format!("to_number({})", written(e)),
        _ => written(e),
    }
}

/// A value as one side of a comparison.
fn side(e: &Expr) -> String {
    if matches!(e, Expr::Arithmetic { .. }) || is_question(e) { format!("({})", written(e)) } else { written(e) }
}

/// A value beside a number, which a question is too in R, pandas and polars.
fn as_a_number(e: &Expr) -> String {
    if is_question(e) { format!("to_number({})", written(e)) } else { written(e) }
}

/// Whether a value reads the `value` that stands for each of many columns.
fn holds_a_value(e: &Expr) -> bool {
    let mut holds = false;
    e.walk(&mut |part| holds |= matches!(part, Expr::ColumnValue { .. }));
    holds
}

/// A question written with words or a sign between its parts, or one with an answer for a missing value.
pub(crate) fn is_question(e: &Expr) -> bool {
    matches!(e, Expr::Call { name, .. } if name == "between") || matches!(e, Expr::Call { name, args, .. } if name == "first_present" && matches!(args.last(), Some(Expr::Truth { .. }))) || matches!(
        e,
        Expr::Compare { .. } | Expr::Logic { .. } | Expr::Not { .. } | Expr::In { .. } | Expr::IsMissing { .. } | Expr::TextTest { .. } | Expr::Quantified { .. }
    )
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

/// The place of a value in an example, until the example is read as the tree that it is. No column is called this.
const ITS_PLACE: &str = "[\u{1}]";

/// Whether a value has parts that something beside it could take: `[price] > 35` in front of `* [list]`.
fn has_parts(e: &Expr) -> bool {
    is_question(e) || matches!(e, Expr::Arithmetic { .. }) && e.written_number().is_none()
}

/// An example with the reader's value in its place.
///
/// **A value goes in as a part of the tree, and never as text** (2026-12-27). `(price > 200).isna()` was told
/// `[price] > 200 is missing`, whose last word belongs to the 200, and `var(price > 200)` a line that takes the deviation of
/// a question. In the tree the parentheses stand where they are needed, and a question is 1 or 0 where a number goes.
fn in_its_words(mut told: Told, value: &Expr, kind: KindOf) -> Told {
    told.note = told.note.replace(ITS_PLACE, &written(value));
    let (held, asked) = (told.example.contains(ITS_PLACE), kind(value) == Some(Type::Truth));
    if !held && !asked {
        return told;
    }
    let tree = crate::parse::value_in(&told.example).map(|mut tree| {
        put_in_its_place(&mut tree, value);
        in_numbers(&mut tree, kind);
        written(&tree)
    });
    told.example = match tree.filter(|tree| !tree.contains(ITS_PLACE)) {
        Some(tree) => tree,
        // `rank` goes by a column, so a tree has no place for a value there.
        None => told.example.replace(ITS_PLACE, &format!("({})", written(value))),
    };
    told
}

fn put_in_its_place(e: &mut Expr, value: &Expr) {
    if matches!(e, Expr::Column(c) if ITS_PLACE[1..].starts_with(&c.text)) {
        *e = value.clone();
        return;
    }
    e.children_mut().into_iter().for_each(|part| put_in_its_place(part, value));
}

/// The words that work on a number, which comes first.
const ON_NUMBERS: &[&str] = &[
    "total", "average", "median", "percentile", "standard_deviation", "running_total", "round_to", "round_below", "round_above",
    "absolute", "square_root", "power", "log", "remainder",
];

/// Each question in a sum, and in a word that works on numbers, as the 1 or the 0 that it is there.
fn in_numbers(e: &mut Expr, kind: KindOf) {
    e.children_mut().into_iter().for_each(|part| in_numbers(part, kind));
    let is = |part: &Expr, wanted: Type| kind(part) == Some(wanted);
    let as_number = |part: &mut Expr| {
        let span = part.span();
        let asked = std::mem::replace(part, Expr::Missing { span });
        *part = Expr::Call { name: "to_number".to_string(), args: vec![asked], span };
    };
    match e {
        Expr::Arithmetic { left, right, .. } => {
            for side in [left, right] {
                if is(side, Type::Truth) {
                    as_number(side);
                }
            }
        }
        Expr::Compare { left, right, .. } => match (kind(left), kind(right)) {
            (Some(Type::Truth), Some(Type::Number)) => as_number(left),
            (Some(Type::Number), Some(Type::Truth)) => as_number(right),
            _ => {}
        },
        Expr::Call { name: word, args, .. } | Expr::Rolling { agg: word, args, .. } if ON_NUMBERS.contains(&word.as_str()) => {
            if let Some(first) = args.first_mut().filter(|first| is(first, Type::Truth)) {
                as_number(first);
            }
        }
        _ => {}
    }
}

/// The grammar's word for one call, its arguments in their library's order.
fn the_word(name: &str, args: &[Expr], by_name: &mut Vec<(String, Expr)>, kind: KindOf) -> Option<Told> {
    let told = its_word(name, args, by_name, kind)?;
    Some(match args.first() {
        Some(value) => in_its_words(told, value, kind),
        None => told,
    })
}

fn its_word(name: &str, args: &[Expr], by_name: &mut Vec<(String, Expr)>, kind: KindOf) -> Option<Told> {
    // numpy's, Python's `math`'s and pandas' spellings are the bare name's. Behind a
    // prefix a name can be one of the grammar's own words, `np.log` or `np.median`.
    let bare = ["np.", "numpy.", "math.", "pd."].iter().find_map(|p| name.strip_prefix(p)).unwrap_or(name);
    let numpy = name.starts_with("np.") || name.starts_with("numpy.");
    let in_place = |e: &Expr| if has_parts(e) { ITS_PLACE.to_string() } else { written(e) };
    let x = args.first().map(in_place).unwrap_or_else(|| "[x]".to_string());
    let inside = x.clone();
    let one = |word: &'static str| Told::word(word, format!("{word}({x})"), 1);
    // R's, pandas' and polars' `sum` of a question counts the rows that answer it, and
    // `mean` says what share they are. A yes is 1 there without being asked.
    // The kind of a `value` that stands for each of many columns is not known, and a question about it is a yes or no all the same:
    // `summarise(across(everything(), ~ sum(is.na(.x))))` was told `total(is_missing(value))`, which stops (2026-12-27).
    let of_numbers = |word: &'static str| match args.first().map(|value| (kind(value), is_question(value))) {
        Some((Some(Type::Truth), _) | (_, true)) => Told::word(word, format!("{word}(to_number({x}))"), 1),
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

    let not_text = ". It gives a number, and yours gives text";
    // The words that count days take a date, and a time is made one first.
    let day_of = |e: &Expr| match kind(e) {
        Some(Type::Timestamp) => format!("to_date({})", written(e)),
        _ => written(e),
    };
    let date = args.first().map(day_of).unwrap_or_else(|| "[x]".to_string());
    if let Some(named) = by_its_name(bare, args, by_name) {
        let (number, each) = (written(&named.number(Span::new(0, 0))), if named.word == "month" { "months" } else { "days" });
        return Some(Told::words(named.written_out(), args.len()).saying(format!(". A text sorts by its letters, and `{number}`, a number, sorts as the {each} do")));
    }

    Some(match bare {
        // -- one word for one -----------------------------------------------------------
        // numpy's `nan` forms skip the holes, as every aggregate here does.
        "mean" | "avg" | "nanmean" => of_numbers("average"),
        "average" | "weighted.mean" | "weighted_mean" => match args {
            // A row with no value carries no weight, as every aggregate here skips it.
            [value, weight] => Told::word(
                "total",
                format!("total({} * {}) / total(when({} is not missing, {}, otherwise missing))", part(value), part(weight), in_front_of_is(value), part(weight)),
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
        "cum_count" => Told::word("running_total", format!("running_total(to_number({} is not missing))", in_front_of_is(args.first()?)), 1),
        "casefold" if matches!(taken(by_name, "upper"), Some(Expr::Truth { value: true, .. })) => one("upper"),
        "casefold" => one("lower"),
        "upper" | "uppercase" | "toupper" | "to_uppercase" | "str_to_upper" | "ucase" => one("upper"),
        "lower" | "lowercase" | "tolower" | "to_lowercase" | "str_to_lower" | "lcase" => one("lower"),
        "absolute" | "abs" | "fabs" => one("absolute"),
        "sqrt" => one("square_root"),
        "floor" if text(1).is_none() => one("round_below"),
        "ceiling" | "ceil" => one("round_above"),
        "nchar" | "str_length" => one("characters"),
        "length" | "len" | "how_many" => match args {
            // `length(unique(x))`, whose inside is the grammar's already.
            [Expr::Call { name, .. }] if name == "unique_count" => {
                Told::word("unique_count", x.clone(), 1).saying(". A missing value is not counted")
            }
            // `length(which(price > 3))` and `length(price[price > 3])` count the rows that answer.
            [Expr::Call { name, args, .. }] if name == "which" && args.len() == 1 => {
                Told::word("total", format!("total(to_number({}))", written(&args[0])), 1)
            }
            // `s[s != "dog"].size` counts the rows with nothing in them in pandas, which says yes to a `!=` there (2026-12-28).
            [Expr::When { arms, otherwise: None, .. }] if arms.len() == 1 => {
                let asked = as_theirs(arms[0].0.clone(), false);
                let said = said_of_the_answer(respell::language(), &arms[0].0, &asked);
                Told::word("total", format!("total(to_number({}))", written(&asked)), 1).saying(said)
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
                let gone = value.chars().try_fold(x.clone(), |inside, c| Some(format!("replace_text({inside}, {}, \"\")", quoted(&c.to_string())?)))?;
                Told::word("replace_text", gone, 2).saying(format!(". It takes out every one of them, and `{bare}` only those at the two ends"))
            }
            _ => one("trim"),
        },
        // `.str.lstrip("$")`: a sign that is no space, at the one end.
        "lstrip" | "rstrip" | "ltrim" | "rtrim" | "strip_chars_start" | "strip_chars_end" => match args.get(1) {
            Some(Expr::Text { value, .. }) if value.chars().any(|c| !c.is_whitespace()) => {
                let gone = value.chars().try_fold(x.clone(), |inside, c| Some(format!("replace_text({inside}, {}, \"\")", quoted(&c.to_string())?)))?;
                Told::word("replace_text", gone, 2).saying(format!(". It takes out every one of them, and `{bare}` only those at one end"))
            }
            _ => one("trim").saying(format!(". It takes the spaces off both ends, and `{bare}` takes them off one")),
        },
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
            // The number that it is asked for is there already.
            let number = |e: &Expr| !matches!(e, Expr::Column(_)) && e.written_number().is_none() && kind(e) == Some(Type::Number);
            if is(&["int", "uint"]) && args.first().is_some_and(is_whole) || is(&["float", "double", "decimal"]) && args.first().is_some_and(number) {
                return Some(Told::words(written(&args[0]), 2));
            }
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
                GOES_DOWN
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
        // `parse_number(paid, locale = locale(decimal_mark = ","))` reads "1.480,50".
        "parse_number" | "extract_numeric" => {
            let comma = |e: &Expr| {
                matches!(e, Expr::Call { name, args, .. } if name.strip_prefix(GIVEN_BY_NAME) == Some("decimal_mark")
                    && matches!(args.as_slice(), [Expr::Text { value, .. }] if value == ","))
            };
            let at = by_name.iter().position(|(n, v)| n == "locale" && matches!(v, Expr::Call { args, .. } if args.iter().any(comma)));
            let read = match at {
                Some(at) => {
                    by_name.remove(at);
                    Told::word("digits_of", format!("digits_of(replace_text(replace_text({x}, \".\", \"\"), \",\", \".\"))"), 1)
                }
                None => one("digits_of"),
            };
            read.saying(". It leaves a minus sign out")
        }
        // `as.numeric(day - lag(day))`: the days from one date to the other are a number.
        "as.numeric" | "as_numeric" | "as.double" | "as.integer" | "as_integer" | "to_numeric" | "float" | "int" | "days" | "Dates.value" | "Dates.days"
            if between_dates(args, kind).is_some() =>
        {
            let unit: Vec<Expr> = taken(by_name, "units").into_iter().collect();
            let days = between_dates(args, kind)?;
            if in_weeks(&unit) && !days.ends_with("/ 7") && whole_days(args, kind).is_empty() {
                return Some(Told::words(format!("{days} / 7"), 1).saying(". The earlier date goes first. The answer is a number"));
            }
            Told::word("days_between", days, 1)
                .saying(format!(". The earlier date goes first. The answer is a number{}", unit_of_an_answer(&unit)))
        }
        // `ceiling(id / 3)` is a whole number in the grammar's words, and `scale(price)` a number (2026-12-27).
        "as.integer" | "as_integer" | "int" | "Int" if args.first().is_some_and(is_whole) => Told::words(x.clone(), 1),
        "as.numeric" | "as_numeric" | "as.double" | "to_numeric" | "float" | "Float64"
            if args.first().is_some_and(|e| !matches!(e, Expr::Column(_)) && e.written_number().is_none() && kind(e) == Some(Type::Number)) =>
        {
            Told::words(written(&args[0]), 1)
        }
        // A whole number made of a number leaves the rest of it out (2026-12-27).
        "as.integer" | "as_integer" | "int" | "Int" if args.first().map(kind) == Some(Some(Type::Number)) => {
            one("round_below").saying(GOES_DOWN)
        }
        "parse" | "tryparse" | "as.numeric" | "as_numeric" | "as.double" | "as.integer" | "as_integer" | "to_numeric" | "float" | "int" | "Int" | "Float64" => {
            one("to_number")
        }
        "as.character" | "str" => one("to_text"),
        "isnan" | "isna" | "is.na" | "is_na" | "is_nan" | "is_null" | "is.null" | "ismissing" | "isnothing" => {
            Told::word("is missing", format!("{x} is missing"), 1)
        }
        "null_count" => Told::words(format!("total(to_number({x} is missing))"), 1),
        // A question with no answer is a no there, and stays missing here.
        "isTRUE" => Told::word("first_present", format!("first_present({x}, no)"), 1),
        // A row with no hole in any of these.
        "complete.cases" if !args.is_empty() => {
            let each: Vec<String> = args.iter().map(|a| format!("{} is not missing", in_front_of_is(a))).collect();
            Told::words(each.join(" and "), args.len())
        }
        "isnull" if args.len() < 2 => Told::word("is missing", format!("{x} is missing"), 1),
        "notna" | "notnull" | "is_not_null" | "is_not_nan" => Told::word("is not missing", format!("{x} is not missing"), 1),
        "dayofweek" | "day_of_week" | "wday" => match by_name.iter().position(|(n, v)| n == "week_start" && v.written_whole() == Some(1)) {
            Some(same) => {
                by_name.remove(same);
                one("weekday")
            }
            None => one("weekday").saying(format!(". It{COUNTS_FROM_MONDAY}")),
        },
        "isoweekday" => one("weekday"),
        "mday" | "day_of_month" | "dayofmonth" => one("day"),
        "date" => one("to_date"),
        // The text of a time is always `2026-01-05 10:20:30`, so each part of it has a place.
        "minute" => Told::words(format!("to_number(characters_from(to_text({x}), 15, 2))"), 1),
        "second" => Told::words(format!("to_number(characters_from(to_text({x}), 18, 2))"), 1),
        // lubridate's and data.table's `week` counts sevens of days from the first of January, whatever day that is.
        "week" if respell::language() == Some(Language::R) => Told::words(number_of_the_week(&date), 1)
            .saying(format!(". It counts seven days at a time from the first of January. For the Monday of the week: `{}`", monday_of(&date))),
        "week" | "isoweek" | "weekofyear" | "week_of_year" => Told::words(number_of_the_week(&thursday_of(&date)), 1)
            .saying(format!(". The first days of January can be in the last week of the year before. For the Monday of the week, which is a date: `{}`", monday_of(&date))),
        "epiweek" => Told::words(number_of_the_week(&format!("days_after({date}, 3 - remainder(weekday({date}), 7))")), 1),
        "isoyear" | "iso_year" => Told::words(format!("year({})", thursday_of(&date)), 1),
        "yday" | "dayofyear" | "day_of_year" | "ordinal_day" => {
            Told::words(format!("days_between({}, {date}) + 1", first_of_its_year(&x)), 1)
        }
        "semester" => Told::words(format!("when(month({x}) <= 6, 1, otherwise 2)"), 1),
        // The 32nd day from the first of a month is in the next one, and its day says how long the month is.
        "days_in_month" | "daysinmonth" => Told::words(format!("32 - day(days_after({date}, 32 - day({date})))"), 1),
        "leap_year" | "is_leap_year" | "isleapyear" => {
            Told::words(format!("day(days_after(to_date(join_text(to_text(year({x})), \"-02-28\")), 1)) is 29"), 1)
        }
        "rollback" | "rollbackward" => Told::words(format!("days_after({date}, 0 - day({date}))"), 1).saying(". It is the last day of the month before"),
        "rollforward" | "month_end" | "lastdayofmonth" => {
            let next = format!("days_after({date}, 32 - day({date}))");
            Told::words(format!("days_after({next}, 0 - day({next}))"), 1).saying(". It is the last day of that month")
        }
        "am" => Told::words(format!("hour({x}) < 12"), 1),
        "pm" => Told::words(format!("hour({x}) >= 12"), 1),
        "is_month_start" => Told::words(format!("day({x}) is 1"), 1),
        "is_month_end" => Told::words(format!("day(days_after({date}, 1)) is 1"), 1),
        "month_start" | "firstdayofmonth" => Told::words(format!("days_after({date}, 1 - day({date}))"), 1),
        "firstdayofweek" => Told::words(format!("days_after({date}, 1 - weekday({date}))"), 1).saying(". The week begins on Monday"),
        // `(sent - ordered).dt.days`: the two dates arrive in the difference they stand in.
        "days_of" => Told::word("days_between", between_dates(args, kind)?, 1),
        // A time between two dates in anything shorter than a day, where neither of them has a time of day.
        "hours_of" | "minutes_of" | "seconds_of" if whole_days(args, kind).is_empty() => {
            let in_a_day = match bare { "hours_of" => 24, "minutes_of" => 1_440, _ => 86_400 };
            Told::words(format!("{} * {in_a_day}", between_dates(args, kind)?), 1)
        }
        // lubridate's `time_length(back - taken, "day")`.
        "time_length" => {
            let unit = text(1).or_else(|| by_name.iter().find_map(|(n, v)| match v {
                Expr::Text { value, .. } if n == "unit" => Some(value.as_str()),
                _ => None,
            }))?;
            let each = match unit.trim_end_matches('s') { "day" => "", "week" => " / 7", _ => return None };
            let told = Told::words(format!("{}{each}", between_dates(&args[..1], kind)?), args.len());
            taken(by_name, "unit");
            told.saying(whole_days(&args[..1], kind))
        }
        "interval" => match args {
            [from, to] => Told::word("days_between", format!("days_between({}, {})", on_its_day(from, kind), on_its_day(to, kind)), 2),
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
                // `factor(paid, levels = c(0, 1), labels = c("no", "yes"))`: the names are the answer (2026-12-27).
                let named = match taken(by_name, "labels") {
                    Some(Expr::Call { name, args: labels, .. }) if name == "c" && labels.len() == levels.len() => Some(labels),
                    Some(other) => {
                        by_name.push(("labels".to_string(), other));
                        None
                    }
                    None => None,
                };
                let answer = |at: usize| named.as_ref().map_or_else(|| (at + 1).to_string(), |labels| written(&labels[at]));
                let places: Vec<String> = levels.iter().enumerate().map(|(i, level)| format!("{}, {}", written(level), answer(i))).collect();
                Told::word("look_up", format!("look_up({x}, {}, otherwise missing)", places.join(", ")), args.len()).saying(match named {
                    Some(_) => ". It is a text, which sorts by its letters",
                    None => ". The numbers give the order, and `sort` can use them",
                })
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
            let given = args.get(1).cloned().or_else(|| taken(by_name, "window_size")).or_else(|| taken(by_name, "k"));
            let rows = given.filter(|n| n.written_whole().is_some_and(|n| n > 0))?;
            // **zoo's and RcppRoll's look at the rows on both sides**, where nothing says `align = "right"` (2026-12-27).
            if (bare.starts_with("rollm") || bare.starts_with("rolls") || bare.starts_with("roll_")) && !by_name.iter().any(|(n, _)| n == "align") {
                by_name.push((IN_THE_MIDDLE.to_string(), Expr::Missing { span: Span::new(0, 0) }));
            }
            over_the_last(of, args.first()?, &rows, by_name, kind)?
        }

        // R's `sapply(price, function(x) x * 2)` and purrr's `map_dbl(price, ~ .x * 2)`, handed on with
        // what the function makes of the column behind the column.
        // pandas' `.transform(lambda s: s - s.mean())` gives its function the whole column, and is handed on in the same way.
        name if runs_a_function(name)
            || matches!((name, args), ("agg" | "aggregate" | "transform" | "pipe", [_, made])
                if !matches!(made, Expr::Text { .. }) && !matches!(made, Expr::Call { name, .. } if name == "c")) =>
        {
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
        // Julia's `isequal` asks about a hole as about any value.
        "isequal" if matches!(args, [_, Expr::Missing { .. }]) => Told::words(format!("{} is missing", in_front_of_is(&args[0])), 2),
        "plus" | "minus" | "times" | "over_it" | "eq" | "isequal" | "ne" | "gt" | "ge" | "lt" | "le" => {
            let [_, other] = args else { return None };
            let sign = match bare {
                "plus" => "+",
                "minus" => "-",
                "times" => "*",
                "over_it" => "/",
                "eq" | "isequal" => "is",
                "ne" => "is not",
                "gt" => ">",
                "ge" => ">=",
                "lt" => "<",
                _ => "<=",
            };
            let of = if matches!(bare, "plus" | "minus" | "times" | "over_it") { part } else { side };
            let asked = format!("{} {sign} {}", of(&args[0]), of(other));
            // Julia's `isequal` says no where there is nothing, and `==` says nothing (2026-12-28).
            if bare == "isequal" && reads_a_gap(&args[0]) && !reads_a_gap(other) && !stands_open(args[0].span()) {
                return Some(Told::words(format!("first_present({asked}, no)"), 2).saying(". Where a value is missing, `isequal` says no, and so does `first_present`"));
            }
            Told::words(asked, 2)
        }

        // -- one word, and the number or the text that goes with it ----------------------
        "round" | "around" if args.len() < 2 => with("round_to", Some("0".to_string()), "").also(to_the_even(bare)),
        "round" | "around" => with("round_to", whole(1).map(|p| p.to_string()), "2").also(to_the_even(bare)),
        "rint" => with("round_to", Some("0".to_string()), "").also(to_the_even(bare)),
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
        "Date" | "as.Date" | "as_date" | "parse_date" | "as.IDate" | "anydate" | "ymd" | "mdy" | "dmy" => read_as_a_date("to_date", bare, &x, args),
        "strptime" if text(1) == Some("Date") => {
            let given: Vec<Expr> = args.iter().take(1).chain(&args[2..]).cloned().collect();
            let mut told = read_as_a_date("to_date", bare, &x, &given);
            told.holds = args.len();
            told
        }
        "DateTime" | "to_datetime" | "as.POSIXct" | "as.POSIXlt" | "as_datetime" | "strptime" | "fast_strptime" | "to_timestamp" | "parse_date_time"
        | "parse_datetime" | "anytime" | "ymd_hms" | "ymd_hm" | "mdy_hms" | "mdy_hm" | "dmy_hms" | "dmy_hm" => {
            read_as_a_date("to_datetime", bare, &x, args).saying(". Where only the day is wanted, `to_date`")
        }

        // -- the rows, and how many there are ----------------------------------------------
        // With a table in it, `nrow` is R's own question about that table.
        "n" => Told::word("row_count", "row_count()".to_string(), 1),
        "seq_along" | "seq_len" | "eachindex" => Told::word("row_number", "row_number()".to_string(), 1),
        // pandas counts from 0.
        "cumcount" => Told::words("row_number() - 1".to_string(), 1),
        "time_of_day" => Told::words(format!("characters_from(to_text({x}), 12)"), 1).saying(". It is text"),
        "nrow" if args.is_empty() => Told::word("row_count", "row_count()".to_string(), 1),
        // One question of all the rows about each of many columns, where `question_of_many` has no step to write it in.
        "any" if args.len() == 1 && is_question(&args[0]) && holds_a_value(&args[0]) => Told::words(format!("total(to_number({x})) > 0"), 1),
        "all" | "every" if args.len() == 1 && is_question(&args[0]) && holds_a_value(&args[0]) => {
            let asks = OfMany { every: true, question: args[0].clone(), passed_over: taken(by_name, "na.rm").is_some(), span: args[0].span() };
            Told::words(written(&counted_answers(asks, false, false).value), 1)
        }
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
            // pandas' `nunique(dropna=False)` counts it as one more too (2026-12-28).
            _ if matches!(taken(by_name, "dropna"), Some(Expr::Truth { value: false, .. })) => {
                Told::words(format!("unique_count({inside}) + to_number(total(to_number({} is missing)) > 0)", in_front_of_is(&args[0])), 1)
                    .saying(". `unique_count` counts no missing value, so the line adds one for it")
            }
            _ => one("unique_count"),
        },
        "lag" | "shift" | "lead" => a_row_away(bare, args, by_name),
        "rank" | "min_rank" | "dense_rank" => a_place(bare, args, by_name),
        // pandas' and polars' `qcut` parts the rows where a quarter of them ends, and a row at that place is in the lower part (2026-12-27).
        "qcut" => {
            let (x, down) = which_way(args.first());
            let groups = whole(1).filter(|n| *n > 1)?;
            let place = if down { format!("rank({x} descending)") } else { format!("rank({x})") };
            let part = format!("round_above(({place} - 1) * {groups} / (total(to_number({x} is not missing)) - 1))");
            let numbered = |first: i64| format!("when({place} is 1, {first}, otherwise {part}{})", if first == 0 { " - 1" } else { "" });
            match taken(by_name, "labels").or_else(|| args.get(2).cloned()) {
                Some(Expr::Truth { value: false, .. }) => Told::words(numbered(0), args.len()),
                Some(Expr::Call { name, args: labels, .. }) if name == "c" && labels.len() as i64 == groups => {
                    let pairs: Vec<String> = labels.iter().enumerate().map(|(at, label)| format!("{}, {}", at + 1, written(label))).collect();
                    Told::words(format!("look_up({}, {}, otherwise missing)", numbered(1), pairs.join(", ")), args.len())
                }
                Some(_) => return None,
                None => Told::words(numbered(1), args.len()).saying(". It is the number of the part, from 1, and `qcut` gives the two ends of it"),
            }
        }
        "percent_rank" | "cume_dist" | "ntile" => {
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
                        ". Rows that tie go into the same group, and `{bare}` can part them. If the rows do not divide evenly, the \
                         row that is left over can be in another group"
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
                let (asked, answers) = asked_by_a_when(test);
                let (rest_of_it, answers) = match the_other_way(test).filter(|_| matches!(bare, "where" | "ifelse" | "if_else")) {
                    Some(opposite) => (format!("{}, {}, otherwise {}", written(&opposite), written(no), written(yes)), String::new()),
                    None => (format!("{}, {}, otherwise {}", written(&asked), written(yes), written(no)), answers),
                };
                // R's `%in%` and `grepl` always have an answer.
                let answered_there = respell::language() == Some(Language::R) && holds_an_answer(test) && over_a_gap(&as_theirs(test.clone(), false)).is_none();
                match (rest, asked_about(test).as_slice()) {
                    // dplyr's `missing = "none"`, for a question with no answer.
                    ([none], [column]) if !answered_there => Told::word("when", format!("when({column} is missing, {}, {rest_of_it})", written(none)), 4),
                    _ => Told::word("when", format!("when({rest_of_it})"), 3).also(answers).also(if matches!(bare, "ifelse" | "if_else") && !answered_there {
                        // Julia's own asks each row for a yes or a no.
                        let theirs = if respell::language() == Some(Language::Julia) { "stops there" } else { "gives a missing one" };
                        format!(". If the question cannot be answered because a value is missing, `when` gives the `otherwise` value, and `{bare}` {theirs}")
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
            // Each question stands in front of its answer, and numpy's default behind them all.
            let mut said = String::new();
            let asked = args.iter().enumerate().map(|(i, each)| {
                if i % 2 == 1 || i + 1 == args.len() {
                    return each.clone();
                }
                let (asked, answers) = asked_by_a_when(each);
                said = said_once(&said, &answers);
                asked
            });
            let args = &asked.collect::<Vec<_>>()[..];
            let paired = match args.split_last() {
                _ if bare == "case_when" => arms(args, None),
                Some((default, pairs)) if args.len() % 2 == 1 => arms(pairs, Some(written(default))),
                _ => arms(args, numbers.then(|| "0".to_string())),
            };
            Told::word("when", paired.unwrap_or_else(|| "when([x] > 10, \"big\", otherwise \"small\")".to_string()), args.len()).saying(said)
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
            let (answers, of) = (kind(&args[2]), kind(&args[0]));
            let keeps = matches!(bare, "recode" | "replace_values");
            // **dplyr's `recode` leaves a gap as it is, or gives it its `.missing`** (2026-12-27), and `look_up` gives it what the rest get.
            let of_a_gap = if bare == "recode" { taken(by_name, "missing") } else { None };
            let (rest, note) = match given {
                Some(other) if bare == "recode" => match of_a_gap {
                    Some(gap) => (format!("when({x} is missing, {}, otherwise {})", written(&gap), written(&other)), ""),
                    None => (format!("when({x} is not missing, {}, otherwise missing)", written(&other)), ". A gap stays one"),
                },
                None if of_a_gap.is_some() && answers == of => (format!("first_present({x}, {})", written(of_a_gap.as_ref()?)), ""),
                Some(other) => (written(&other), ""),
                // The rest stay as they are, where one column can hold both.
                None if keeps && answers == of => (x.clone(), ""),
                None if keeps && answers == Some(Type::Text) && of.is_some_and(|of| of != Type::Truth) => {
                    (format!("to_text({x})"), ". A column holds one kind of value, so the rest become text too")
                }
                None if keeps && of != Some(Type::Truth) => ("missing".to_string(), ". A column holds one kind of value, so the rest become missing"),
                None => ("missing".to_string(), ""),
            };
            Told::word("look_up", format!("look_up({x}, {}, otherwise {rest})", pairs.join(", ")), args.len()).saying(note)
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
            [_, gone] => Told::words(format!("when({x} is not {}, {x}, otherwise missing)", written(gone)), 2),
            _ => return None,
        },
        // R's `cut(day, "month")` is the first day of each month (2026-12-27).
        "cut" if matches!(args.get(1), Some(Expr::Text { .. })) => return the_word("date_trunc", args, by_name, kind),
        // R's `findInterval(price, c(0, 10, 50))` counts the ends that a value has reached.
        "findInterval" => match args {
            [_, Expr::Call { name, args: ends, .. }] if name == "c" => {
                let numbers = ends.iter().map(Expr::written_number).collect::<Option<Vec<f64>>>()?;
                let first = numbers.first().filter(|_| numbers.windows(2).all(|two| two[0] < two[1]))?;
                let each: Vec<String> = ends.iter().enumerate().rev().map(|(at, end)| format!("{x} >= {}, {}", written(end), at + 1)).collect();
                Told::words(format!("when({}, {x} < {}, 0, otherwise missing)", each.join(", "), first), 2)
            }
            _ => return None,
        },
        "cut" => bands(&x, args, by_name, false),
        "cut_all" => bands(&x, args, by_name, true),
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
        "sign" => Told::words(format!("when({x} > 0, 1, {x} < 0, -1, {x} is 0, 0, otherwise missing)"), 1),
        // R's `nzchar(code)`, whether a text has anything in it. It says yes to a missing one.
        "nzchar" => Told::words(format!("{} is not \"\"", in_front_of_is(args.first()?)), 1)
            .saying(format!(". Where `{x}` is missing it has no answer, and `nzchar` says yes")),
        // scales' `rescale(price)`, from 0 for the smallest to 1 for the largest.
        "rescale" if args.len() == 1 && !by_name.iter().any(|(n, _)| n == "to" || n == "from") => {
            Told::words(format!("({inside} - smallest({x})) / (largest({x}) - smallest({x}))"), 1)
        }
        // forcats' words about the levels of a factor. A text has none here.
        "fct_relevel" if args.len() > 1 && args[1..].iter().all(|level| matches!(level, Expr::Text { .. })) => {
            let pairs: Vec<String> = args[1..].iter().enumerate().map(|(at, level)| format!("{}, {}", written(level), at + 1)).collect();
            Told::word("look_up", format!("look_up({x}, {}, otherwise {})", pairs.join(", "), args.len()), args.len())
                .saying(". A text has no order of its own here. The numbers give one, and `sort` can use them")
        }
        "fct_recode" if !by_name.is_empty() && by_name.iter().all(|(_, old)| matches!(old, Expr::Text { .. })) => {
            let pairs: Vec<String> = by_name.drain(..).map(|(new, old)| Some(format!("{}, {}", written(&old), quoted(&new)?))).collect::<Option<_>>()?;
            Told::word("look_up", format!("look_up({x}, {}, otherwise {x})", pairs.join(", ")), args.len())
        }
        "fct_collapse" if !by_name.is_empty() => {
            let mut pairs = Vec::new();
            for (new, old) in by_name.iter() {
                let old = match old {
                    Expr::Call { name, args, .. } if name == "c" => args.as_slice(),
                    one => std::slice::from_ref(one),
                };
                for one in old {
                    pairs.push(format!("{}, {}", written(one), quoted(new)?));
                }
            }
            by_name.clear();
            Told::word("look_up", format!("look_up({x}, {}, otherwise {x})", pairs.join(", ")), args.len())
        }
        "fct_other" => {
            let (kept, gone) = (taken(by_name, "keep"), taken(by_name, "drop"));
            let other = taken(by_name, "other_level").map_or_else(|| "\"Other\"".to_string(), |other| written(&other));
            let several = |e: &Expr| match e {
                Expr::Call { name, args, .. } if name == "c" => listed(args),
                one => written(one),
            };
            match (kept.as_ref().map(several), gone.as_ref().map(several)) {
                (Some(kept), None) => Told::word("when", format!("when({x} is in {{{kept}}}, {x}, otherwise {other})"), args.len()),
                (None, Some(gone)) => Told::word("when", format!("when({x} is in {{{gone}}}, {other}, otherwise {x})"), args.len()),
                _ => return None,
            }
        }
        "fct_explicit_na" | "fct_na_value_to_level" => {
            let level = args.get(1).cloned().or_else(|| taken(by_name, "na_level")).or_else(|| taken(by_name, "level"))?;
            Told::word("first_present", format!("first_present({x}, {})", written(&level)), args.len())
        }
        "fct_infreq" | "fct_rev" | "fct_inorder" | "fct_inseq" | "fct_reorder" | "fct_reorder2" | "fct_drop" | "fct_shift" | "fct_expand" | "droplevels" => {
            by_name.clear();
            Told::word("to_text", format!("to_text({x})"), args.len())
                .saying(". A text has no order of its own here. `sort` puts the rows in order, and a column of numbers can say which")
        }
        // slider's `slide_dbl(price, mean, .before = 2)`, and zoo's `rollapply(price, 3, mean)`: the function arrives by its name.
        "slide_dbl" | "slide_vec" | "slide_int" | "slide_mean" | "slide_sum" | "slide_max" | "slide_min" => {
            let of = match (bare, text(1)) {
                ("slide_mean" | "slide_sum" | "slide_max" | "slide_min", _) => bare.trim_start_matches("slide_").to_string(),
                (_, Some(function)) => function.to_string(),
                _ => return None,
            };
            let rows = taken(by_name, "before")?.written_whole().filter(|n| *n > 0)? + 1;
            let rows = Expr::Whole { value: rows, span: Span::new(0, 0) };
            // slider answers with fewer rows at the start, where nothing says `.complete = TRUE`.
            if !matches!(taken(by_name, "complete"), Some(Expr::Truth { value: true, .. })) {
                by_name.push(("min_periods".to_string(), Expr::Whole { value: 1, span: Span::new(0, 0) }));
            }
            let told = over_the_last(&of, args.first()?, &rows, by_name, kind)?;
            Told { holds: args.len(), ..told }
        }
        "rollapply" | "rollapplyr" | "frollapply" => {
            let (rows, of) = (args.get(1).cloned().or_else(|| taken(by_name, "width"))?, text(2).map(String::from).or_else(|| match taken(by_name, "FUN") {
                Some(Expr::Text { value, .. }) => Some(value),
                _ => None,
            })?);
            // zoo's `rollapply` looks at the rows on both sides, unless it is told `align = "right"`.
            if bare == "rollapply" && !by_name.iter().any(|(n, _)| n == "align") {
                by_name.push((IN_THE_MIDDLE.to_string(), Expr::Missing { span: Span::new(0, 0) }));
            }
            let told = over_the_last(&of, args.first()?, &rows, by_name, kind)?;
            Told { holds: args.len(), ..told }
        }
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
        // pandas' `price.diff(-1)` looks at the row after.
        "diff" | "pct_change" if whole(1).is_some_and(|n| n < 0) => {
            let there = match -whole(1)? { 1 => format!("following({x})"), n => format!("following({x}, {n})") };
            Told::words(if bare == "diff" { format!("{inside} - {there}") } else { format!("{inside} / {there} - 1") }, 2)
        }
        // base R's `diff(range(price))` is from one end to the other, and `range` is in our words by now.
        "diff" if args.len() == 1 && written(&args[0]).starts_with("largest(") && written(&args[0]).contains(" - smallest(") => {
            Told::words(written(&args[0]), 1)
        }
        "diff" => match whole(1).filter(|n| *n > 1) {
            Some(n) => Told::words(format!("{inside} - previous({x}, {n})"), 2),
            None => Told::words(format!("{inside} - previous({x})"), if whole(1) == Some(1) { 2 } else { 1 }),
        },
        "pct_change" => match whole(1).filter(|n| *n > 1) {
            Some(n) => Told::words(format!("{inside} / previous({x}, {n}) - 1"), 2),
            None => Told::words(format!("{inside} / previous({x}) - 1"), if whole(1) == Some(1) { 2 } else { 1 }),
        },
        // Divided by the row's number, the average took a missing value for a nothing.
        "cummean" => Told::words(format!("running_total({x}) / running_total(to_number({} is not missing))", in_front_of_is(args.first()?)), 1),
        // Julia's `÷` and `fld` divide and keep the whole number, and the first of them
        // goes towards zero.
        "div" | "fld" | "floordiv" | "floor_div" => match args {
            [number, by] => Told::words(format!("round_below({} / {})", part(number), part(by)), 2).saying(if bare == "div" {
                ". It always goes down: -3.5 becomes -4, and `div` gives -3"
            } else {
                ""
            }),
            _ => return None,
        },

        // -- text ----------------------------------------------------------------------------
        "substr" | "substring" | "str_sub" | "mid" | "SubString" => part_of_a_text(bare, &x, args),
        "slice_text" => sliced(&x, args)?,
        // stringr's `word(title, 1)`, and `word(title, -1)` for the last one.
        "word" => {
            let between = match taken(by_name, "sep").or_else(|| args.get(3).cloned()) {
                None => "\" \"".to_string(),
                Some(Expr::Text { value, .. }) => quoted(&only_text(&value)?)?,
                Some(_) => return None,
            };
            let piece = if args.len() < 2 { 1 } else { whole(1).filter(|n| *n != 0)? };
            if args.get(2).is_some_and(|end| end.written_whole() != Some(piece)) {
                return None;
            }
            Told::word("split_text", format!("split_text({x}, {between}, {piece})"), args.len())
                .saying(if piece < 0 { ". The last number says which piece, and -1 is the last one" } else { ". The last number says which piece" })
        }
        "text_at" => a_piece(&x, args.first(), whole(1)?, args.len())?,
        "first_piece" => a_piece(&x, args.first(), 0, 1)?,
        "last_piece" => a_piece(&x, args.first(), -1, 1)?,
        "str_trunc" => {
            let kept = whole(1).filter(|n| *n > 0)?;
            Told::word("first_characters", format!("first_characters({x}, {kept})"), 2).saying(". It writes no dots at the end")
        }
        "str_squish" => Told::words(format!("replace_text(trim({x}), \"  \", \" \")"), 1).saying(TWO_SPACES),
        "str_to_title" | "str_to_sentence" | "title" | "to_titlecase" | "titlecase" | "toTitleCase" | "capitalize" | "initcap"
        | "uppercasefirst" => {
            let rest = format!("characters_from({x}, 2)");
            let rest = if bare == "uppercasefirst" { rest } else { format!("lower({rest})") };
            Told::words(format!("join_text(upper(first_characters({x}, 1)), {rest})"), 1).saying(
                if matches!(bare, "str_to_sentence" | "capitalize" | "uppercasefirst") {
                    String::new()
                } else {
                    format!(". It changes the first letter of the whole text, and `{bare}` changes the first letter of each word")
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
        "paste" | "paste0" | "str_c" | "glue" | "str_glue" | "concat" | "concat_ws" | "concat_str" => put_together(bare, args, by_name, kind),
        name if puts_together(name) => {
            let between = args.get(1).cloned().or_else(|| taken(by_name, "collapse")).or_else(|| taken(by_name, "sep"));
            let between = between.unwrap_or(Expr::Text { value: ", ".to_string(), span: Span::new(0, 0) });
            let mut told = put_together("paste0", &args[..1.min(args.len())], &mut vec![("collapse".to_string(), between)], kind);
            told.holds = 2;
            told
        }
        "remove_prefix" => off_the_front(&x, text(1)?, 2)?,
        "remove_suffix" => {
            Told::word("replace_text", format!("replace_text({x}, {}, \"\")", quoted(text(1)?)?), 2)
                .saying(format!(". It takes out every match, and `{bare}` only the one at the end"))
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
        // pandas' `paid.replace({True: "yes"})` and Julia's `replace(paid, true => "yes")` change whole values, and polars'
        // `replace_strict` says what the others become (2026-12-27).
        "replace" if whole_values(args) => return the_word("replace_values", args, by_name, kind),
        "replace_strict" => return the_word("recode_values", args, by_name, kind),
        // R's own `replace(price, is.na(price), 0)` asks which values to change (2026-12-27), and was told to look for a text.
        "replace" if args.len() == 3 && asked_where(&args[1], kind).is_some() => {
            let (asked, new) = (asked_where(&args[1], kind)?, written(&args[2]));
            match &asked {
                Expr::IsMissing { inner, negated: false, .. } if written(inner) == x => {
                    Told::word("first_present", format!("first_present({x}, {new})"), 3)
                }
                asked => Told::word("when", format!("when({}, {new}, otherwise {x})", written(asked)), 3),
            }
        }
        "gsub" | "sub" | "str_replace" | "str_replace_all" | "regexp_replace" | "replace" => changed_text(bare, args, by_name),
        "str_split" | "split_part" | "str_split_i" | "str_split_fixed" | "strsplit" | "split" => cut_text(bare, &x, args),

        // -- dates ---------------------------------------------------------------------------
        // polars' `day.dt.offset_by("30d")`.
        "offset_by" => {
            let Some(Expr::Text { value, .. }) = args.get(1) else { return None };
            let (count, unit) = value.split_at(value.find(char::is_alphabetic)?);
            let count: i64 = count.parse().ok()?;
            let (days, long) = match unit {
                "d" => (1, ""),
                "w" => (7, ""),
                "mo" => (30, ". The grammar counts time in days, and a month has 28 to 31 of them"),
                "q" => (91, ". The grammar counts time in days, and a quarter has 90 to 92 of them"),
                "y" => (365, ". The grammar counts time in days, and a year has 365 or 366 of them"),
                _ => return None,
            };
            Told::word("days_after", format!("days_after({date}, {})", count * days), 2).saying(long)
        }
        "quarter" | "quarterofyear" => Told::words(format!("round_above(month({x}) / 3)"), 1),
        "quarters" => Told::words(format!("join_text(\"Q\", to_text(round_above(month({x}) / 3)))"), 1),
        "datediff" | "date_diff" | "difftime" | "timestampdiff" => days_apart(bare, args, by_name, kind),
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
        "days" | "ddays" | "Day" | "weeks" | "dweeks" | "Week" => {
            let length = Expr::Call { name: bare.to_string(), args: args.to_vec(), span: Span::new(0, 0) };
            Told::word("days_after", format!("days_after([date], {})", in_days(&length)?.1), 1)
        }
        // The first day of the next one. A date that begins a month goes to the next too, as lubridate has it for dates (2026-12-27).
        "ceiling_date" if kind(args.first()?) == Some(Type::Date) => {
            let next = format!("days_after({x}, 32 - day({x}))");
            match text(1)?.trim_end_matches('s') {
                "month" => Told::words(format!("days_after({next}, 1 - day({next}))"), 2).saying(". It is the first day of the next month"),
                "week" => {
                    let start = week_start(by_name)?;
                    Told::words(format!("days_after({x}, 7 - {})", into_its_week(&x, start)), 2)
                }
                "year" => Told::words(format!("to_date(join_text(to_text(year({x}) + 1), \"-01-01\"))"), 2),
                _ => return None,
            }
        }
        // **lubridate's week starts on a Sunday** where nothing else is said (2026-12-27). It was told a line that starts on Monday,
        // so each week of a report had another Sunday in it.
        "floor_date" if matches!(text(1), Some("week" | "weeks" | "1 week")) => {
            let says = by_name.iter().any(|(n, _)| n == "week_start");
            let start = week_start(by_name)?;
            let monday = format!("days_after({date}, 1 - weekday({date}))");
            let line = if start == 1 { monday.clone() } else { format!("days_after({date}, 0 - {})", into_its_week(&date, start)) };
            Told::words(line, 2).saying(if says {
                String::new()
            } else {
                format!(". The week starts on a Sunday, as it does in `floor_date`. For one that starts on a Monday: `{monday}`")
            })
        }
        "floor_date" | "date_trunc" | "floor" | "trunc" => {
            let (of, unit) = match (text(0), text(1)) {
                (Some(unit), _) => (args.get(1)?, unit),
                (_, Some(unit)) => (args.first()?, unit),
                _ => return None,
            };
            let (x, date) = (written(of), day_of(of));
            // `"month"` in R and SQL, `"M"` in pandas and `"1mo"` in polars.
            match unit.trim_start_matches('1').trim_end_matches('s').to_lowercase().as_str() {
                "month" | "m" | "mo" => Told::words(format!("days_after({date}, 1 - day({date}))"), 2),
                "week" | "w" => Told::words(format!("days_after({date}, 1 - weekday({date}))"), 2).saying(". The week starts on its Monday"),
                "year" | "y" => Told::words(format!("to_date(join_text(to_text(year({date})), \"-01-01\"))"), 2),
                "day" | "d" => Told::word("to_date", format!("to_date({x})"), 2),
                // The text of a time is always `2026-01-05 10:20:30`, and the hour ends at its 13th character.
                "hour" | "h" if kind(of) != Some(Type::Date) => {
                    Told::word("to_datetime", format!("to_datetime(join_text(first_characters(to_text({x}), 13), \":00:00\"))"), 2)
                }
                "quarter" | "q" => {
                    let first = format!("to_text(3 * round_above(month({x}) / 3) - 2)");
                    Told::words(format!("to_date(join_text(to_text(year({x})), \"-\", {first}, \"-01\"))"), 2)
                }
                _ => return None,
            }
        }
        // pandas' `day.dt.to_period("M")` and zoo's `as.yearmon(day)`: a month of a year (2026-12-27).
        "to_period" | "as.yearmon" | "yearmonth" => {
            let unit = if bare == "to_period" { text(1)?.to_lowercase() } else { "m".to_string() };
            match unit.as_str() {
                "m" => Told::words(format!("days_after({date}, 1 - day({date}))"), 2).saying(". It is the first day of that month, which is a date"),
                "q" => Told::words(a_quarter(&x), 2).saying(". It is a text, such as 2026Q1, which sorts and groups as the quarters do"),
                "y" | "a" => Told::word("year", format!("year({x})"), 2),
                "d" => Told::word("to_date", format!("to_date({x})"), 2),
                _ => return None,
            }
        }
        // scales' `percent(share)`, a share written as a text.
        "percent" | "label_percent" => {
            let places = match taken(by_name, "accuracy").as_ref().and_then(Expr::written_number) {
                Some(accuracy) if accuracy > 0.0 && accuracy < 1.0 => (-accuracy.log10()).round() as i64,
                _ => 0,
            };
            Told::words(format!("join_text(to_text(round_to(100 * {x}, {places})), \"%\")"), 1)
        }
        // In Julia `mm` is the month and `MM` the minute, the other way round from most.
        "format" if text(1).is_none() && args.len() == 1 && matches!(args.first().map(kind), Some(Some(Type::Number))) => {
            a_number_as_text(&args[0], by_name)
        }
        "format" | "strftime" | "date_format" | "format_date" | "to_char" => match text(1)? {
            "MM" if respell::language() == Some(Language::Julia) => return None,
            "%Y-%m" | "yyyy-MM" | "YYYY-MM" | "yyyy-mm" => Told::words(format!("first_characters(to_text({x}), 7)"), 2),
            // **The day alone** (2026-12-27): of a date and a time, `to_text` writes the clock too, and the rows of one day were as
            // many groups as they had seconds.
            "%Y-%m-%d" | "%F" | "yyyy-MM-dd" | "YYYY-MM-DD" | "yyyy-mm-dd" => {
                let day = if args.first().is_some_and(|of| kind(of).is_none()) { format!("to_date({x})") } else { date };
                Told::word("to_text", format!("to_text({day})"), 2)
            }
            "%Y" | "yyyy" | "YYYY" => Told::word("year", format!("year({x})"), 2).saying(not_text),
            "%m" | "MM" | "mm" => Told::word("month", format!("month({x})"), 2).saying(not_text),
            "%d" | "dd" | "DD" => Told::word("day", format!("day({x})"), 2).saying(not_text),
            "%H" | "HH" | "HH24" => Told::word("hour", format!("hour({x})"), 2).saying(not_text),
            "%u" => Told::word("weekday", format!("weekday({x})"), 2).saying(not_text),
            "%j" => Told::words(format!("days_between({}, {date}) + 1", first_of_its_year(&x)), 2).saying(not_text),
            // ISO's week, and the two that begin with the first Sunday of the year or its first Monday.
            "%V" => Told::words(number_of_the_week(&thursday_of(&date)), 2).saying(not_text),
            "%G" => Told::words(format!("year({})", thursday_of(&date)), 2).saying(not_text),
            "%U" => Told::words(format!("round_below((days_between({}, {date}) + 7 - remainder(weekday({date}), 7)) / 7)", first_of_its_year(&x)), 2)
                .saying(not_text),
            "%W" => Told::words(format!("round_below((days_between({}, {date}) + 8 - weekday({date})) / 7)", first_of_its_year(&x)), 2)
                .saying(not_text),
            pattern => match a_month_of_a_year(&x, &date, pattern) {
                Some(told) => told,
                None => a_date_as_text(&x, pattern)?,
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
    // Where the question is a `!=`, a row with no value is a yes to pandas, and here it takes the `otherwise`.
    if let (Some(opposite), Some(other)) = (the_other_way(asked).filter(|_| matches!(name, "kept_where" | "mask")), &other) {
        let (first, second) = if name == "mask" { (&x, other) } else { (other, &x) };
        return Some(Told::word("when", format!("when({}, {first}, otherwise {second})", written(&opposite)), 3));
    }
    if name == "mask" {
        let (yes, said) = asked_by_a_when(asked);
        let (no, said_of_no) = asked_by_a_when(&turned(asked.clone()));
        return Some(match other {
            Some(other) => Told::word("when", format!("when({}, {other}, otherwise {x})", written(&yes)), 3).saying(said),
            None => Told::word("when", format!("when({}, {x}, otherwise missing)", written(&no)), 3).saying(said_of_no),
        });
    }
    // R's `fee[!(kind %in% "dog")]` has the rows with no kind in it (2026-12-28). polars' `.filter(...)` has none of them.
    let (asked, said) = if matches!(name, "kept_where" | SOME_OF) { asked_by_a_when(asked) } else { (asked.clone(), String::new()) };
    let rest = other.unwrap_or_else(|| "missing".to_string());
    Some(Told::word("when", format!("when({}, {x}, otherwise {rest})", written(&asked)), 3).saying(said))
}

/// Whether the question whose first part is at `first` stands where no answer is as good as a no: in a `keep` with only `and` and `or` round
/// it, or as what an `ifelse` asks.
fn stands_open(first: Span) -> bool {
    fn seek(e: &Expr, first: Span, open: bool) -> Option<bool> {
        let own = |e: &Expr| matches!(e, Expr::Call { args, .. } if args.first().is_some_and(|part| part.span() == first));
        match e {
            e if own(e) => Some(open),
            Expr::Logic { left, right, .. } => seek(left, first, open).or_else(|| seek(right, first, open)),
            Expr::When { arms, otherwise, .. } => arms
                .iter()
                .find_map(|(asked, answer)| seek(asked, first, true).or_else(|| seek(answer, first, false)))
                .or_else(|| seek(otherwise.as_deref()?, first, false)),
            Expr::Call { name, args, .. } if matches!(bare_name(name), "ifelse" | "if") => {
                args.iter().enumerate().find_map(|(i, part)| seek(part, first, i == 0))
            }
            other => other.clone().children_mut().into_iter().find_map(|part| seek(part, first, false)),
        }
    }
    read_step().and_then(|step| {
        let keeps = matches!(step, Step::Keep { .. });
        crate::check::values_in(&step).into_iter().find_map(|value| seek(value, first, keeps))
    }) == Some(true)
}

/// Whether a question holds R's `%in%`, a `grepl`, which has its answer beside it, or an `is.na`.
fn holds_an_answer(test: &Expr) -> bool {
    let mut holds = false;
    test.walk(&mut |e| holds |= matches!(e, Expr::In { .. } | Expr::IsMissing { .. }) || matches!(e, Expr::Call { name, .. } if name == "first_present"));
    holds
}

/// The question that a `!=`, a `~...isin` or another lone `not` turns round, for Python alone.
///
/// **numpy and pandas answer yes to `title != "Emma"` where there is no title**, and here no question about a missing value has an
/// answer, so the row went to the `otherwise` (2026-12-27). With the question the other way round it goes to the same side in both.
fn the_other_way(asked: &Expr) -> Option<Expr> {
    // `~((price > 100) | (hours > 2))`: with the question the other way round, both parts say no together.
    let of_either = |e: &Expr| match e {
        Expr::Not { inner, .. } => matches!(**inner, Expr::Logic { .. }) && over_a_gap(inner) == Some(Some(false)) && nothing_turned(inner),
        _ => false,
    };
    // R's own set has an answer for a missing value, and its other questions have none.
    let of_a_set = |e: &Expr| {
        matches!(e, Expr::In { negated: true, .. }) || matches!(e, Expr::Not { inner, .. } if matches!(**inner, Expr::In { negated: false, .. } | Expr::Call { .. }) && holds_an_answer(inner))
    };
    match respell::language() {
        Some(Language::Python) if (a_lone_not(asked) || of_either(asked)) && !open_there_too(asked) => (),
        Some(Language::R) if of_a_set(asked) && over_a_gap(asked).is_some() => (),
        _ => return None,
    }
    Some(match asked {
        Expr::In { left, set, negated: true, span } => Expr::In { left: left.clone(), set: set.clone(), negated: false, span: *span },
        other => turned(other.clone()),
    })
}

/// Whether no part of a question is turned round, asks about what is missing, or is held to another.
fn nothing_turned(asked: &Expr) -> bool {
    let mut plain = true;
    asked.walk(&mut |part| {
        plain &= !matches!(part, Expr::Not { .. } | Expr::Compare { op: Compare::IsNot, .. } | Expr::In { negated: true, .. } | Expr::IsMissing { .. })
            && !of_two_questions(part)
    });
    plain
}

/// Whether a question is one `not` around a question that has none in it, and is not about what is missing.
fn a_lone_not(asked: &Expr) -> bool {
    let plain = |e: &Expr| {
        let mut plain = true;
        e.walk(&mut |part| {
            plain &= !matches!(
                part,
                Expr::Not { .. } | Expr::Compare { op: Compare::IsNot, .. } | Expr::In { negated: true, .. } | Expr::IsMissing { .. } | Expr::Quantified { .. }
                    | Expr::Logic { op: Logic::Or, .. }
            )
        });
        plain
    };
    match asked {
        Expr::Compare { op: Compare::IsNot, left, right, .. } => plain(left) && plain(right) && !matches!(**right, Expr::Missing { .. }),
        Expr::In { left, negated: true, .. } => plain(left),
        Expr::Not { inner, .. } => (is_question(inner) || matches!(&**inner, Expr::Call { name, .. } if name == "between")) && plain(inner),
        _ => false,
    }
}

/// 8. The question of a `filter` with the rows that the reader's library keeps and no line of the grammar's does: the ones with no
/// value where a `not` asks about it. `None` where the two keep the same.
///
/// pandas' `west[~(west.price > 5)]` and `west[west.shop != "Ulm"]` keep a row with no price and no shop, and so does dplyr's
/// `filter(!shop %in% "Ulm")`, whose `%in%` answers no and never a missing value. The line left them out without a word (2026-12-27).
///
/// **Two questions held to each other each have an answer first** (2026-12-28). `west[(west.price > 5) != (west.day > start)]` was told a
/// line that keeps every row with no price, and pandas says no to the first question there and then asks whether the second says no too.
pub(crate) fn with_the_rows_theirs_keeps(word: &str, condition: &Expr) -> Option<(Expr, String)> {
    let pandas = respell::language() == Some(Language::Python) && word == "query";
    let theirs = |e: &Expr| match (respell::language(), word) {
        (Some(Language::Python), "query") => a_lone_not(e),
        (Some(Language::R), "filter" | "subset") => {
            matches!(e, Expr::In { negated: true, .. }) || matches!(e, Expr::Not { inner, .. } if matches!(**inner, Expr::In { negated: false, .. }))
        }
        _ => false,
    };
    fn put(e: &Expr, theirs: &dyn Fn(&Expr) -> bool, columns: &mut Vec<String>, two: &mut Option<String>) -> Expr {
        // The rows with no value in every column that the other side asks about.
        let asks_for_holes = |e: &Expr, other: &Expr| match e {
            Expr::IsMissing { negated: false, inner, .. } => asked_about(other).iter().all(|column| *column == written(inner)),
            _ => false,
        };
        match e {
            // A reader who asks for them has them.
            Expr::Logic { op: Logic::Or, left, right, .. } if asks_for_holes(left, right) || asks_for_holes(right, left) => e.clone(),
            Expr::Logic { op, left, right, span } => {
                let (left, right) = (put(left, theirs, columns, two), put(right, theirs, columns, two));
                Expr::Logic { op: *op, left: Box::new(left), right: Box::new(right), span: *span }
            }
            e if two.is_some() && (holds_two_questions(e) || !theirs(e)) => {
                let given = as_theirs(e.clone(), true);
                if let Some(said) = two {
                    *said = said_once(said, &said_of_the_answer(respell::language(), e, &given));
                }
                given
            }
            // The rows that pandas leaves out as well, `Int64` having no answer for them.
            e if theirs(e) && open_there_too(e) => e.clone(),
            e if theirs(e) => {
                let mut reads = Vec::new();
                e.walk(&mut |part| if let Expr::Column(column) = part { reads.push(column.clone()) });
                reads.dedup_by(|a, b| a.text == b.text);
                reads.iter().fold(e.clone(), |asked, column| {
                    let name = written(&Expr::Column(column.clone()));
                    if !columns.contains(&name) {
                        columns.push(name);
                    }
                    let inner = Box::new(Expr::Column(column.clone()));
                    Expr::Logic { op: Logic::Or, left: Box::new(asked), right: Box::new(Expr::IsMissing { inner, negated: false, span: e.span() }), span: e.span() }
                })
            }
            other => other.clone(),
        }
    }
    let r = respell::language() == Some(Language::R) && matches!(word, "filter" | "subset");
    let (mut columns, mut two) = (Vec::new(), (pandas || r).then(String::new));
    let kept = put(condition, &theirs, &mut columns, &mut two);
    let two = two.unwrap_or_default();
    let Some(last) = columns.pop() else { return (written(&kept) != written(condition) || !two.is_empty()).then_some((kept, two)) };
    let which = if columns.is_empty() { format!("`{last}`") } else { format!("`{}` or `{last}`", columns.join("`, `")) };
    let library = if respell::language() == Some(Language::R) { "`%in%`" } else { "pandas" };
    Some((kept, format!(". A row where {which} is missing has no answer here, and `is_missing` keeps it, as {library} does{two}")))
}

/// Whether two questions are held to each other anywhere in this one.
fn holds_two_questions(e: &Expr) -> bool {
    let mut holds = false;
    e.walk(&mut |part| holds |= of_two_questions(part));
    holds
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
    let (x, down) = which_end(args, by_name);
    let is = |e: Option<Expr>, wanted: bool| matches!(e, Some(Expr::Truth { value, .. }) if value == wanted);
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
            ". Rows that tie share a place, and the places after them are passed over. {} goes on with the next place",
            if name == "dense_rank" { "`dense_rank`" } else { "`method = \"dense\"`" }
        ),
        "average" => ". Rows that tie share the first of their places, and `.rank()` gives them the middle one".to_string(),
        "max" => ". Rows that tie share the first of their places, and `method = \"max\"` gives them the last".to_string(),
        _ => String::new(),
    })
}

/// The same, with pandas' `ascending = False` and polars' `descending = True` read too.
fn which_end(args: &[Expr], by_name: &mut Vec<(String, Expr)>) -> (String, bool) {
    let (x, down) = which_way(args.first());
    let is = |e: Option<Expr>, wanted: bool| matches!(e, Some(Expr::Truth { value, .. }) if value == wanted);
    let turned = is(taken(by_name, "ascending"), false) || is(taken(by_name, "descending"), true);
    (x, down != turned)
}

/// `desc([price])` and `0 - [price]` as a `rank` says it, `[price] descending`.
pub(crate) fn turned_round(of: &Expr) -> Option<String> {
    let (column, down) = which_way(Some(of));
    (down && matches!(crate::parse::value_in(&column), Some(Expr::Column(_)))).then(|| format!("{column} descending"))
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
    let holds = args.len().min(3);
    Some(match (end(1)?.unwrap_or(0), end(2)?) {
        (0, Some(count)) if count > 0 => Told::word("first_characters", format!("first_characters({x}, {count})"), holds),
        (from, None) if from < 0 => Told::word("last_characters", format!("last_characters({x}, {})", -from), holds),
        (from, None) if from > 0 => {
            Told::word("characters_from", format!("characters_from({x}, {})", from + 1), holds).saying(". It counts from 1")
        }
        (from, Some(to)) if from > 0 && to > from => {
            Told::word("characters_from", format!("characters_from({x}, {}, {})", from + 1, to - from), holds)
                .saying(". It counts from 1, and the last number is how many characters to take")
        }
        _ => return None,
    })
}

/// Whether a value of the grammar's is a whole number as it stands: `round_above([id] / 3)`, `characters([code]) + 1`.
fn is_whole(e: &Expr) -> bool {
    match e {
        Expr::Whole { .. } => true,
        Expr::Arithmetic { op: Arith::Add | Arith::Subtract | Arith::Multiply, left, right, .. } => is_whole(left) && is_whole(right),
        Expr::Call { name, args, .. } => match name.as_str() {
            "round_to" => args.get(1).and_then(Expr::written_whole) == Some(0),
            word => matches!(
                word,
                "round_below" | "round_above" | "characters" | "year" | "month" | "day" | "weekday" | "hour" | "row_number" | "row_count"
                    | "unique_count" | "rank" | "days_between"
            ),
        },
        _ => false,
    }
}

/// What is said of `round_below` in the place of a conversion to a whole number, which goes towards zero.
const GOES_DOWN: &str = ". It always goes down: -3.5 becomes -4, and a conversion to a whole number gives -3";

/// What is said where R, numpy or Julia rounds a half to the even number beside it, and the grammar away from zero as SQL does.
fn to_the_even(name: &str) -> String {
    match respell::language() {
        Some(_) => format!(". It rounds a half away from zero, 2.5 to 3, and `{name}` rounds it to the even number, 2"),
        None => String::new(),
    }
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

/// Whether a `replace` was handed values and what each becomes, `replace(paid, true, "yes")`, and not a part of a text. R's own takes
/// the places of the values in the column.
fn whole_values(args: &[Expr]) -> bool {
    let written = |e: &Expr| matches!(e, Expr::Text { .. } | Expr::Truth { .. } | Expr::Missing { .. }) || e.written_number().is_some();
    let several = args.len() > 2 && args.len() % 2 == 1;
    several && respell::language() != Some(Language::R) && args[1..].iter().all(written) && args[1..].iter().any(|e| !matches!(e, Expr::Text { .. }))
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

/// `format(day, "%b %Y")`: a month by its name with the year beside it is told by its number, which sorts (2026-12-27).
/// `"%b %Y"` was told the names of the months alone, so December 2025 and December 2026 were one group.
fn a_month_of_a_year(x: &str, date: &str, pattern: &str) -> Option<Told> {
    let asks = |marks: &[&str]| marks.iter().any(|mark| pattern.contains(mark));
    let month = asks(&["%B", "%b", "%h", "MMM"]) || respell::language() == Some(Language::Julia) && !pattern.contains('%') && asks(&["u", "U"]);
    if !month || !asks(&["%Y", "%y", "yy", "YY"]) || asks(&["%A", "%a", "EEE"]) {
        return None;
    }
    Some(if asks(&["%d", "%e", "dd", "DD"]) {
        Told::word("to_text", format!("to_text({date})"), 2).saying(". The grammar has no names of months, and writes the day as \"2026-12-05\"")
    } else {
        Told::words(format!("first_characters(to_text({x}), 7)"), 2)
            .saying(". The grammar has no names of months, and writes this one as \"2026-12\", which sorts as the months do")
    })
}

/// `format(day, "%d/%m/%Y")`: the parts of a date in an order of the reader's own, each from its place
/// in `2026-01-05 10:20:30`.
fn a_date_as_text(x: &str, pattern: &str) -> Option<Told> {
    let from = |start: usize, count: usize| Some(format!("characters_from(to_text({x}), {start}, {count})"));
    let year = format!("first_characters(to_text({x}), 4)");
    let named = |mark: &str| {
        let ((word, short), date) = (a_name_asked_for(mark)?, crate::parse::value_in(x)?);
        Some(ByName { word, short, date }.written_out())
    };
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
                // `%-d` is the day with no zero in front.
                '-' => match letters.next()? {
                    'd' => Some(format!("to_text(day({x}))")),
                    'm' => Some(format!("to_text(month({x}))")),
                    'H' => Some(format!("to_text(hour({x}))")),
                    _ => None,
                },
                mark @ ('A' | 'a' | 'B' | 'b' | 'h') => named(&format!("%{mark}")),
                'R' => from(12, 5),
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
                ('d', 1) => Some(format!("to_text(day({x}))")),
                ('m', 1) if julia => Some(format!("to_text(month({x}))")),
                (letter, long) => named(&letter.to_string().repeat(long)),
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

/// The grammar's own `unique_count` with several columns behind it, whose reader counts the pairs.
pub(crate) fn pairs_of(args: &[Expr]) -> Option<String> {
    let told = different_rows(args).filter(|_| args.len() > 1)?;
    Some(format!(". The different rows that several columns make are counted in steps: `{}`", told.example))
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
        None => format!("when({}, otherwise missing)", out.join(", ")),
    })
}

/// `cut`: a number told which band it is in, each band from above its low end up to its
/// high one.
///
/// R's `right = FALSE` and polars' `left_closed = True` put a band's low end into it, and `include.lowest = TRUE` the one end
/// of all that no band holds. R's `Inf` is no end at all. With `every`, what is below the first end and above the last has a
/// band too, as in polars. `labels = FALSE` asks for the number of the band, from 1 in R and from 0 in pandas.
fn bands(x: &str, args: &[Expr], by_name: &mut Vec<(String, Expr)>, every: bool) -> Told {
    let is = |e: Option<Expr>, wanted: bool| matches!(e, Some(Expr::Truth { value, .. }) if value == wanted);
    let low = is(taken(by_name, "right"), false) || is(taken(by_name, "left_closed"), true);
    let both = is(taken(by_name, "include.lowest"), true) || is(taken(by_name, "include_lowest"), true);
    let infinite = |e: &Expr| match e {
        Expr::Column(c) if c.text == "Inf" => Some(f64::INFINITY),
        Expr::Arithmetic { op: Arith::Subtract, left, right, .. } if left.written_number() == Some(0.0) && matches!(&**right, Expr::Column(c) if c.text == "Inf") => {
            Some(f64::NEG_INFINITY)
        }
        _ => None,
    };
    let several = |at: usize| match args.get(at) {
        Some(Expr::Call { name, args, .. }) if name == "c" => args.as_slice(),
        _ => &[],
    };
    let mut ends: Vec<f64> = several(1).iter().filter_map(|e| e.written_number().or_else(|| infinite(e))).collect();
    if every && ends.first().is_some_and(|first| first.is_finite()) {
        ends.insert(0, f64::NEG_INFINITY);
        ends.push(f64::INFINITY);
    }
    // With no names of the reader's, R's own, `(50,100]`, or `(50, 100]` as pandas and polars have it.
    let (comma, no_end) = if respell::language() == Some(Language::Python) { (", ", "inf") } else { (",", "Inf") };
    // **R writes `[0, Inf)` where `-Inf` is one of the ends**, to make the two as wide, and `(100,Inf]` where it is not.
    let wider = respell::language() == Some(Language::R) && ends.contains(&f64::NEG_INFINITY);
    let end = |n: f64| match (n.is_finite(), n > 0.0) {
        (true, _) => n.to_string(),
        (false, true) => format!("{}{no_end}", if wider { " " } else { "" }),
        (false, false) => format!("-{no_end}"),
    };
    // **pandas writes `(0.0, 5.0]` where one of the ends is no whole number**, and `(0, 5]` where all are. polars writes `(-inf, 5]`.
    let point = respell::language() == Some(Language::Python) && !every && !both && ends.iter().any(|n| !n.is_finite() || n.fract() != 0.0);
    let shown = |n: f64| if point && n.is_finite() && n.fract() == 0.0 { format!("{n:.1}") } else { end(n) };
    let first = if respell::language() == Some(Language::Python) { 0 } else { 1 };
    let names: Vec<String> = match several(2) {
        [] if matches!(args.get(2), Some(Expr::Truth { value: false, .. })) => {
            (0..ends.len().saturating_sub(1)).map(|at| (at + first).to_string()).collect()
        }
        [] => {
            let last = ends.len().saturating_sub(2);
            let one = |(at, two): (usize, &[f64])| {
                let (open, close) = match low {
                    false => (if both && at == 0 { '[' } else { '(' }, ']'),
                    true => ('[', if both && at == last { ']' } else { ')' }),
                };
                format!("\"{open}{}{comma}{}{close}\"", shown(two[0]), shown(two[1]))
            };
            ends.windows(2).enumerate().map(one).collect()
        }
        theirs => theirs.iter().map(written).collect(),
    };
    if ends.len() == names.len() + 1 && !names.is_empty() && ends.windows(2).all(|two| two[0] < two[1]) {
        // From the top: what is above every band, and then each band by its low end.
        let top = ends[names.len()];
        let above = top.is_finite().then(|| format!("{x} {} {}, missing", if low && !both { ">=" } else { ">" }, end(top)));
        let bands = (0..names.len()).rev().map(|at| {
            let sign = if low || both && at == 0 { ">=" } else { ">" };
            match ends[at].is_finite() {
                true => format!("{x} {sign} {}, {}", end(ends[at]), names[at]),
                // With no low end, what is left is asked by the high one, so that a missing value stays missing.
                false if ends[at + 1].is_finite() => format!("{x} {} {}, {}", if low { "<" } else { "<=" }, end(ends[at + 1]), names[at]),
                false => format!("{x} is not missing, {}", names[at]),
            }
        });
        return Told::words(format!("when({}, otherwise missing)", above.into_iter().chain(bands).collect::<Vec<_>>().join(", ")), args.len());
    }
    let told = Told::words(format!("when({x} > 100, \"high\", {x} > 50, \"middle\", otherwise \"low\")"), 1);
    // `cut(price, 3)`: as many classes, each as wide as the others.
    match args.get(1).and_then(Expr::written_whole) {
        Some(_) => told.saying(". Say where each class begins, with numbers of your own. `cut` works them out from the smallest value and the largest"),
        None => told,
    }
}

/// `%Y%m%d`, with nothing between its parts: each part is found by its place (2026-12-27). `pattern` is in small letters, without its first `%`.
fn each_by_its_place(x: &str, pattern: &str) -> Option<String> {
    let part = |start: usize, count: usize| match (start, count) {
        (1, count) => format!("first_characters({x}, {count})"),
        (start, count) => format!("characters_from({x}, {start}, {count})"),
    };
    let [year, month, day] = match pattern {
        "y%m%d" | "yyyymmdd" => [part(1, 4), part(5, 2), part(7, 2)],
        "d%m%y" | "ddmmyyyy" => [part(5, 4), part(3, 2), part(1, 2)],
        "m%d%y" | "mmddyyyy" => [part(5, 4), part(1, 2), part(3, 2)],
        _ => return None,
    };
    Some(format!("to_date(join_text({year}, \"-\", {month}, \"-\", {day}))"))
}

/// A date read from text, with which part of it comes first where the reader's pattern or
/// lubridate's name says so.
fn read_as_a_date(word: &'static str, name: &str, x: &str, args: &[Expr]) -> Told {
    let pattern = args.iter().skip(1).find_map(|a| match a {
        Expr::Text { value, .. } => Some(value.trim_start_matches(['%', '-']).to_lowercase()),
        _ => None,
    });
    if let Some(example) = pattern.as_deref().and_then(|pattern| each_by_its_place(x, pattern)) {
        return Told::word("to_date", example, args.len()).saying(". It reads the parts of a date with something between them");
    }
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
    // `substr(code, 3, nchar(code))`, to the end of the text.
    let to_the_end = matches!(args.get(2), Some(Expr::Call { name, args: of, .. }) if name == "characters" && of.len() == 1 && written(&of[0]) == written(&args[0]));
    match (whole(1), args.len(), whole(2)) {
        (Some(start), 3, None) if start >= 1 && to_the_end => Told::word("characters_from", format!("characters_from({x}, {start})"), 3),
        (Some(start), 2, _) if start >= 1 => Told::word("characters_from", format!("characters_from({x}, {start})"), 2),
        (Some(start), 2, _) if start < 0 => end(-start, 2),
        (Some(1), 3, Some(count)) if count >= 0 => from(1, count),
        (Some(start), 3, Some(last)) if last_place && start >= 1 && last >= start => from(start, last - start + 1)
            .saying(format!(". The last number is how many characters to take. In `{name}` it is where to stop")),
        (Some(start), 3, Some(-1)) if last_place && start < 0 => end(-start, 3),
        (Some(start), 3, Some(count)) if !last_place && start >= 1 && count >= 0 => {
            from(start, count).saying(". The last number is how many characters to take")
        }
        (Some(start), 3, Some(count)) if !last_place && start < 0 && count >= -start => end(-start, 3),
        (Some(start), 3, _) if start >= 1 => Told::word("characters_from", format!("characters_from({x}, {start}, ...)"), 3)
            .saying(". The last number is how many characters to take"),
        _ => Told::word("characters_from", format!("characters_from({x}, ..., ...)"), args.len())
            .saying(". It takes the place to start from, and how many characters to take"),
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

/// The text that a pattern looks for, where it looks for that one alone: `\\.` is a dot.
fn only_text(pattern: &str) -> Option<String> {
    let mut text = String::new();
    let mut letters = pattern.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '\\' => text.push(letters.next().filter(|c| !c.is_alphanumeric())?),
            letter if ".^$*+?()[]{}|".contains(letter) => return None,
            letter => text.push(letter),
        }
    }
    (!text.is_empty()).then_some(text)
}

/// `sub(" > .*", "", route)` takes off everything from the first `" > "` on, and `sub(".* > ", "", route)` everything up to the
/// last one (2026-12-27): the first and the last piece of a text that is cut there.
fn a_piece_left(pattern: &str) -> Option<(String, i64)> {
    if let Some(from) = pattern.strip_suffix('$').unwrap_or(pattern).strip_suffix(".*") {
        return Some((quoted(&only_text(from)?)?, 1));
    }
    let to = pattern.strip_prefix('^').unwrap_or(pattern).strip_prefix(".*")?;
    Some((quoted(&only_text(to)?)?, -1))
}

/// The texts that a pattern looks for, where a `replace_text` for each, one inside the other, does what it does (2026-12-27):
/// `[.]` is a dot, and `[$,]` and `\\$|,` are a dollar sign and a comma. With nothing put in, `[$,]+` is no different.
fn each_text(pattern: &str, put: &str) -> Option<Vec<String>> {
    let whole = if put.is_empty() { pattern.strip_suffix('+').filter(|p| !p.ends_with('\\')).unwrap_or(pattern) } else { pattern };
    let of_a_set = |set: &str| {
        let mut signs: Vec<char> = Vec::new();
        let mut rest = set.chars().peekable();
        while let Some(sign) = rest.next() {
            let sign = match sign {
                '\\' => rest.next().filter(|c| !c.is_alphanumeric())?,
                // `[^,]` is every other sign, `[a-z]` a run of them and `[[:space:]]` a kind.
                '^' | '[' | ']' if signs.is_empty() || sign != '^' => return None,
                '-' if !signs.is_empty() && rest.peek().is_some() => return None,
                sign => sign,
            };
            if !signs.contains(&sign) {
                signs.push(sign);
            }
        }
        Some(signs.into_iter().map(String::from).collect::<Vec<_>>())
    };
    let texts = match whole.strip_prefix('[').and_then(|set| set.strip_suffix(']')) {
        _ if matches!(whole, "\\s" | "[[:space:]]") && put.is_empty() => vec![" ".to_string()],
        Some(set) if !set.is_empty() => of_a_set(set)?,
        _ => {
            // `kg+` takes the `g` again, and not the `kg`.
            let whole = if whole.chars().count() == 1 || whole.starts_with('\\') && whole.chars().count() == 2 { whole } else { pattern };
            whole.split('|').map(only_text).collect::<Option<Vec<_>>>()?
        }
    };
    // One after the other is as good as all at once where what is put in is none of them, and none is a part of another.
    let one_of_them = texts.iter().any(|text| text == put && text.chars().count() == 1);
    let apart = texts.iter().enumerate().all(|(i, a)| texts.iter().enumerate().all(|(j, b)| i == j || !a.contains(b.as_str())));
    let holds_none = one_of_them || texts.iter().all(|text| !put.contains(text.as_str()));
    (matches!(texts.len(), 1..=4) && apart && holds_none).then_some(texts).map(|texts| texts.into_iter().filter(|text| text != put).collect())
}

/// Whether a text says no more to another library's pattern than its own letters.
fn plain(value: &str) -> bool {
    !value.contains(['\\', '^', '$', '[', '(', '*', '|', '+', '?', '.', '{'])
}

/// The question that says which values to change, `price > 100` or R's `which(price > 100)`.
fn asked_where(which: &Expr, kind: KindOf) -> Option<Expr> {
    match which {
        Expr::Call { name, args, .. } if name == "which" && args.len() == 1 => asked_where(&args[0], kind),
        asked => (kind(asked) == Some(Type::Truth) && !matches!(asked, Expr::Truth { .. })).then(|| asked.clone()),
    }
}

/// The days from one date to the other, for a subtraction of two dates.
fn between_dates(args: &[Expr], kind: KindOf) -> Option<String> {
    // What stands inside a call is in the grammar's words already: the days, or the weeks as a seventh of them.
    let days = |e: &Expr| matches!(e, Expr::Call { name, .. } if name == "days_between");
    if matches!(args, [asked] if days(asked) || matches!(asked, Expr::Arithmetic { op: Arith::Divide, left, right, .. } if days(left) && right.written_number() == Some(7.0))) {
        return args.first().map(written);
    }
    let [Expr::Arithmetic { op: Arith::Subtract, left, right, .. }] = args else { return None };
    let date = |e: &Expr| matches!(kind(e), Some(Type::Date | Type::Timestamp));
    (date(left) && date(right)).then(|| format!("days_between({}, {})", on_its_day(right, kind), on_its_day(left, kind)))
}

/// What is said of the days between two dates where one of them has a time of day.
fn whole_days(args: &[Expr], kind: KindOf) -> &'static str {
    let timed = |e: &Expr| kind(e) == Some(Type::Timestamp);
    let made_a_date = |e: &Expr| matches!(e, Expr::Call { name, args, .. } if name == "to_date" && args.iter().any(timed));
    let left_out = match args {
        [Expr::Arithmetic { left, right, .. }] => timed(left) || timed(right),
        [Expr::Call { args, .. }] => args.iter().any(made_a_date),
        _ => false,
    };
    if left_out { ". It counts calendar days, with the time of day left out" } else { "" }
}

/// The days from one date to the other as a value of the grammar's, for a subtraction of two dates.
pub(crate) fn stretch(e: &Expr, kind: KindOf) -> Option<Expr> {
    crate::parse::value_in(&between_dates(std::slice::from_ref(e), kind)?)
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
        Some(Expr::Call { name, args, .. }) if matches!(name.as_str(), "fixed" | "coll") && !args.is_empty() => (args.first(), true),
        Some(Expr::Call { name, args, .. }) if name == "regex" && args.len() == 1 => (args.first(), false),
        other => (other, false),
    };
    let truth = |e: Option<Expr>| if let Some(Expr::Truth { value, .. }) = e { Some(value) } else { None };
    as_itself |= match (truth(taken(by_name, "fixed")).or_else(|| truth(taken(by_name, "literal"))), truth(taken(by_name, "regex"))) {
        (Some(fixed), _) => fixed,
        (_, Some(pattern)) => !pattern,
        _ => name == "replace",
    };
    // `gsub("[^0-9]", "", code)` leaves the digits.
    if let (Some(Expr::Text { value, .. }), Some(Expr::Text { value: put, .. }), Some(x), false) = (old, new, x, as_itself) {
        if put.is_empty() && matches!(value.as_str(), "[^0-9]" | "[^0-9]+" | "\\D" | "\\D+" | "[^[:digit:]]" | "[^[:digit:]]+") {
            return Told::word("digits_of", format!("digits_of({})", written(x)), args.len()).saying(". It answers with a number, and keeps a decimal point");
        }
        // Several spaces made one.
        if put == " " && matches!(value.as_str(), "\\s+" | " +" | "[[:space:]]+" | "\\s{2,}" | " {2,}" | "[ ]+") {
            return Told::word("replace_text", format!("replace_text({}, \"  \", \" \")", written(x)), args.len()).saying(TWO_SPACES);
        }
        // `gsub("[0-9]", "", shelf)` leaves what is no digit: ten signs, each taken out by one word (2026-12-27).
        if put.is_empty() && matches!(value.trim_end_matches('+'), "[0-9]" | "\\d" | "[[:digit:]]") && !matches!(name, "sub" | "str_replace" | "str_remove") {
            let gone = (0..10).fold(written(x), |inside, digit| format!("replace_text({inside}, \"{digit}\", \"\")"));
            return Told::word("replace_text", gone, args.len()).saying(". Each digit is taken out by itself");
        }
        if let Some((between, piece)) = a_piece_left(value).filter(|_| put.is_empty()) {
            return Told::word("split_text", format!("split_text({}, {between}, {piece})", written(x)), args.len())
                .saying(if piece < 0 { ". The last number says which piece, and -1 is the last one" } else { ". The last number says which piece" });
        }
    }
    let subject = x.map(written).unwrap_or_else(|| "[x]".to_string());
    // **The text that is put in is no pattern** (2026-12-27), and only a backslash is read in it, as in `\\1`.
    // `sub(",", ".", price)`, the usual way in R to read a decimal comma, was told `replace_text(price, ",", "...")`.
    let to = match new {
        Some(Expr::Text { value, .. }) if as_itself || !value.contains('\\') => new.map(written),
        Some(Expr::Text { .. }) | None => None,
        Some(_) => new.map(written),
    };
    let from: Option<Vec<String>> = match (old, new) {
        (Some(Expr::Text { value, .. }), _) if as_itself || plain(value) => old.map(|old| vec![written(old)]),
        (Some(Expr::Text { value, .. }), Some(Expr::Text { value: put, .. })) => {
            each_text(value, put).and_then(|texts| texts.iter().map(|text| quoted(text)).collect())
        }
        _ => None,
    };
    let to_put = to.unwrap_or_else(|| "\"...\"".to_string());
    let example = match &from {
        Some(texts) => texts.iter().fold(subject, |inside, text| format!("replace_text({inside}, {text}, {to_put})")),
        None => format!("replace_text({subject}, \"...\", {to_put})"),
    };
    let mut told = Told::word("replace_text", example, args.len());
    if matches!(old, Some(Expr::Text { .. })) && from.is_none() {
        told.note.push_str(". `replace_text` takes plain text, not a pattern");
    }
    if matches!(name, "sub" | "str_replace" | "str_remove") {
        told.note.push_str(&format!(". It changes every match. `{name}` changes only the first"));
    }
    told
}

/// What a text is cut at. pandas' `title.str.split()` names nothing, and cuts at the spaces (2026-12-27).
fn cut_at(name: &str, args: &[Expr]) -> Option<String> {
    match args.get(1) {
        None | Some(Expr::Missing { .. }) if name == "split" => Some(" ".to_string()),
        Some(Expr::Text { value, .. }) if matches!(name, "split" | "split_part") || plain(value) => quoted(value).map(|_| value.clone()),
        Some(Expr::Text { value, .. }) if matches!(value.as_str(), "\\s" | "\\s+" | " +" | "[[:space:]]" | "[[:space:]]+") => Some(" ".to_string()),
        Some(Expr::Text { value, .. }) => only_text(value).filter(|text| quoted(text).is_some()),
        Some(Expr::Call { name: said, args: given, .. }) => match (said.as_str(), given.first()) {
            ("boundary", _) => Some(" ".to_string()),
            ("fixed" | "coll", Some(Expr::Text { value, .. })) => quoted(value).map(|_| value.clone()),
            _ => None,
        },
        _ => None,
    }
}

/// How many pieces a text is cut into, which is one more than what it is cut at comes in it: pandas' `title.str.split().str.len()`,
/// R's `lengths(strsplit(title, " "))` and Julia's `length.(split.(title))` (2026-12-27).
fn how_many_pieces(name: &str, args: &[Expr], kind: KindOf) -> Option<Told> {
    let [Expr::Call { name: cut, args: of, .. }] = args else { return None };
    let cut = bare_name(cut);
    if !matches!(bare_name(name), "nchar" | "length" | "len" | "lengths" | "how_many") || !matches!(cut, "split" | "strsplit" | "str_split") {
        return None;
    }
    let (mut of, _) = in_their_order(cut, of);
    let between = cut_at(cut, &of).filter(|between| of.len() < 3 && !between.is_empty())?;
    let mut note = String::new();
    in_our_words(of.first_mut()?, &mut note, kind);
    let x = written(&of[0]);
    let fewer = format!("characters({x}) - characters(replace_text({x}, \"{between}\", \"\"))");
    let long = between.chars().count();
    let pieces = if long == 1 { format!("{fewer} + 1") } else { format!("({fewer}) / {long} + 1") };
    Some(Told::words(pieces, 1).saying(note).also(if between == " " { ". It counts the spaces, and one more" } else { "" }))
}

/// `str_split_i`, `split_part` and the rest: a text cut into pieces, and one of them.
fn cut_text(name: &str, x: &str, args: &[Expr]) -> Told {
    let by = cut_at(name, args).map(|at| format!("\"{at}\""));
    // R's `str_split_fixed(name, ", ", 2)[, 1]`, whose last number is the column that is taken.
    if let ("str_split_fixed", [_, _, pieces, one], Some(by)) = (name, args, &by) {
        if let (Some(pieces), Some(one)) = (pieces.written_whole(), one.written_whole()) {
            let told = Told::word("split_text", format!("split_text({x}, {by}, {one})"), 4);
            return if one == pieces { told.saying(". `str_split_fixed` puts the rest of the text into its last piece") } else { told };
        }
    }
    // Which piece is a number that some of them take, and R's own `strsplit(x, "-")[[1]][2]` comes as
    // `strsplit(x, "-", 2)`. The others give every piece.
    let names_one = matches!(name, "split_part" | "str_split_i" | "split" | "strsplit");
    let from_the_end = matches!(name, "split_part" | "str_split_i");
    let piece = args.get(2).and_then(Expr::written_whole).filter(|n| (*n > 0 || *n < 0 && from_the_end) && names_one);
    let holds = 1 + by.is_some() as usize + (by.is_some() && piece.is_some()) as usize;
    let told = Told::word(
        "split_text",
        // Python's `split()` passes over the space at the two ends, and `" On the Road "` has an empty text in front of its first one
        // here (2026-12-27).
        format!("split_text({}, {}, {})", without_its_ends(name, args, &x), by.unwrap_or_else(|| "\"-\"".to_string()), piece.unwrap_or(1)),
        holds,
    );
    match piece {
        None => told.saying(". The last number says which piece"),
        Some(-1) => told.saying(". The last piece is -1"),
        Some(_) => told,
    }
}

/// The text with no space at its two ends, where a `split` with nothing in it cuts it, as Python's and Julia's do.
fn without_its_ends(name: &str, args: &[Expr], x: &str) -> String {
    let at_a_space = name == "split" && matches!(args.get(1), None | Some(Expr::Missing { .. }));
    let trimmed = matches!(args.first(), Some(Expr::Call { name, .. }) if name == "trim");
    if at_a_space && !trimmed { format!("trim({x})") } else { x.to_string() }
}

/// pandas' `x.str.split("-").str.join("+")`: what stands between the pieces is changed, and no row is joined to another
/// (2026-12-27). It was told `join_rows`, which wrote the whole column into every row.
fn pieces_joined(name: &str, args: &[Expr], kind: KindOf) -> Option<Told> {
    let [Expr::Call { name: cut, args: of, .. }, Expr::Text { value: between, .. }] = args else { return None };
    let cut = bare_name(cut);
    if !matches!(bare_name(name), "str_flatten" | "join") || !matches!(cut, "split" | "strsplit" | "str_split") {
        return None;
    }
    let (mut of, _) = in_their_order(cut, of);
    let (at, put) = (cut_at(cut, &of).filter(|at| of.len() < 3 && !at.is_empty())?, quoted(between)?);
    let mut note = String::new();
    in_our_words(of.first_mut()?, &mut note, kind);
    let x = written(&of[0]);
    // `x.str.split().str.join(" ")` makes one space of several.
    if at == " " && between == " " {
        return Some(Told::words(format!("replace_text(trim({x}), \"  \", \" \")"), 2).saying(note).also(TWO_SPACES));
    }
    Some(Told::word("replace_text", format!("replace_text({x}, \"{at}\", {put})"), 2).saying(note))
}

/// What is said of a `replace_text` that takes one of two spaces away.
const TWO_SPACES: &str = ". It turns two spaces into one. Where more than two stand together, a second `replace_text` goes around it";

/// A length of time as its unit and how many of them (2026-12-27): lubridate's `days(30)`, Julia's `Day(30)`, and what Python
/// says by name, `pd.Timedelta(days = 30)` and `pd.DateOffset(months = 1)`. What is shorter than a day is an `hour` here.
fn a_length<'a>(name: &'a str, args: &'a [Expr]) -> Option<(&'static str, &'a Expr)> {
    let [given] = args else { return None };
    let name = name.trim_start_matches("lubridate.");
    let pythons = matches!(name.rsplit('.').next(), Some("Timedelta" | "timedelta" | "timedelta64" | "DateOffset" | "relativedelta"));
    let (unit, count) = match given {
        Expr::Call { name: unit, args, .. } if pythons && unit.starts_with(GIVEN_BY_NAME) => (unit.trim_start_matches(GIVEN_BY_NAME), args.first()?),
        _ if pythons => return None,
        count => (name, count),
    };
    let unit = match unit {
        "days" | "ddays" | "Day" => "day",
        "weeks" | "dweeks" | "Week" => "week",
        "months" | "dmonths" | "Month" => "month",
        "Quarter" => "quarter",
        "years" | "dyears" | "Year" => "year",
        "hours" | "dhours" | "Hour" | "minutes" | "dminutes" | "Minute" | "seconds" | "dseconds" | "Second" | "Millisecond" => "hour",
        _ => return None,
    };
    Some((unit, count))
}

/// How many days a length of time counts, and the function that it calls: `days(30)`, `weeks(2)`, and pandas'
/// `[n] * pd.Timedelta(days = 1)`.
fn in_days(length: &Expr) -> Option<(&str, String)> {
    let days = |unit: &str| match unit { "day" => Some(1), "week" => Some(7), _ => None };
    let times = |count: &Expr, each: i64| match (count.written_whole(), each) {
        (Some(n), each) => (n * each).to_string(),
        (None, 1) => written(count),
        (None, each) => format!("{} * {each}", part(count)),
    };
    match length {
        Expr::Call { name, args, .. } => {
            let (unit, count) = a_length(name, args)?;
            Some((name, times(count, days(unit)?)))
        }
        Expr::Arithmetic { op: Arith::Multiply, left, right, .. } => {
            let (count, length) = if in_days(right).is_some() { (left, right) } else { (right, left) };
            let Expr::Call { name, args, .. } = length.as_ref() else { return None };
            let (unit, each) = a_length(name, args)?;
            Some((name, times(count, each.written_whole()? * days(unit)?)))
        }
        _ => None,
    }
}

/// Whether a value is a length of time, and whether it is one of whole days: hours and months are not.
pub(crate) fn length_of_days(length: &Expr) -> Option<bool> {
    if in_days(length).is_some() {
        return Some(true);
    }
    matches!(length, Expr::Call { name, args, .. } if a_length(name, args).is_some()).then_some(false)
}

/// A date for a word that counts days: a date and a time is made a date first.
fn on_its_day(e: &Expr, kind: KindOf) -> String {
    if kind(e) == Some(Type::Timestamp) { format!("to_date({})", written(e)) } else { written(e) }
}

/// `ceiling_date(day, "month") - 1`, which is how lubridate's readers write the last day of a month, as the one call that means it
/// (2026-12-27). `None` for anything else, and for a time: one at the very start of a month stays there in `ceiling_date`.
fn last_of_a_month(left: &Expr, op: Arith, right: &Expr, kind: KindOf) -> Option<Expr> {
    let Expr::Call { name, args, span } = left else { return None };
    let day_before = op == Arith::Subtract && (right.written_whole() == Some(1) || in_days(right).is_some_and(|(_, days)| days == "1"));
    let (given, by_name) = in_their_order("ceiling_date", args);
    let [date, Expr::Text { value: unit, .. }] = given.as_slice() else { return None };
    let is_it = name == "ceiling_date" && day_before && by_name.is_empty() && unit.trim_end_matches('s') == "month" && kind(date) == Some(Type::Date);
    is_it.then(|| Expr::Call { name: "rollforward".to_string(), args: vec![date.clone()], span: *span })
}

/// The sum around the call at `at` that asks for the last day of a month, and the one call that means it.
fn the_day_before(step: &Step, at: Span, kind: KindOf) -> Option<(Span, Expr)> {
    let mut found = None;
    crate::check::values_in(step).into_iter().for_each(|value| {
        value.walk(&mut |e| match e {
            Expr::Arithmetic { op, left, right, span } if left.span() == at && found.is_none() => {
                found = last_of_a_month(left, *op, right, kind).map(|last| (*span, last));
            }
            _ => {}
        })
    });
    found
}

/// The day that lubridate's week starts on, from 1 for Monday. It is a Sunday where nothing is said.
fn week_start(by_name: &mut Vec<(String, Expr)>) -> Option<i64> {
    let Some(given) = taken(by_name, "week_start") else { return Some(7) };
    match &given {
        Expr::Text { value, .. } => {
            let days = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
            days.iter().position(|day| value.to_lowercase().starts_with(day)).map(|at| at as i64 + 1)
        }
        _ => given.written_whole().filter(|day| (1..=7).contains(day)),
    }
}

/// How many days of its week a date has behind it, where the week starts on the day `start`.
fn into_its_week(date: &str, start: i64) -> String {
    match start {
        1 => format!("(weekday({date}) - 1)"),
        7 => format!("remainder(weekday({date}), 7)"),
        _ => format!("remainder(weekday({date}) + {}, 7)", 7 - start),
    }
}

/// `[day] + days(30)`, told `days_after` with the reader's own date.
pub(crate) fn put_on_a_date(left: &Expr, op: Arith, right: &Expr, schema: &Schema) -> Option<String> {
    let kind: KindOf = &|e| type_of(e, schema).ok();
    let sides = if op == Arith::Add { vec![(left, right), (right, left)] } else { vec![(left, right)] };
    for (date, length) in sides {
        if let Expr::Call { name, args, .. } = length {
            if let Some(message) = other_length(name, args, op, &on_its_day(date, kind), kind) {
                return Some(message);
            }
        }
    }
    let (name, example) = days_from(left, op, right, kind)?;
    let timed = [left, right].iter().any(|e| kind(e) == Some(Type::Timestamp));
    let dropped = if timed { ". It gives a date, with the time of day left out" } else { "" };
    Some(format!("there is no function called `{name}`; the grammar's word for it is `days_after`: `{example}`{dropped}"))
}

/// lubridate's `months(1)`, and the others that are no number of days (2026-12-27). `[day] + months(1)` was told `month(1)`.
fn other_length(name: &str, args: &[Expr], op: Arith, date: &str, kind: KindOf) -> Option<String> {
    let (unit, count) = a_length(name, args)?;
    let (days, long) = match unit {
        "month" => (30, "a month has 28 to 31 of them"),
        "quarter" => (91, "a quarter has 90 to 92 of them"),
        "year" => (365, "a year has 365 or 366 of them"),
        "hour" => return Some(format!("there is no function called `{name}`. The grammar counts time in whole days")),
        _ => return None,
    };
    let (way, days) = match count.written_whole() {
        Some(0) => return None,
        Some(n) => {
            let days = if op == Arith::Subtract { -n * days } else { n * days };
            (format!("The date {} days {}", days.abs(), if days < 0 { "before" } else { "on" }), days.to_string())
        }
        // `months(day)` is the name of a date's month in R.
        None if kind(count) != Some(Type::Number) => return None,
        None => (format!("With {days} days for each"), format!("{}{} * {days}", if op == Arith::Subtract { "0 - " } else { "" }, part(count))),
    };
    Some(format!("there is no function called `{name}`. The grammar counts time in days, and {long}. {way}: `days_after({date}, {days})`"))
}

/// The function that `[day] + days(30)` calls, and the sum as the grammar says it.
fn days_from(left: &Expr, op: Arith, right: &Expr, kind: KindOf) -> Option<(String, String)> {
    let (date, length) = if op == Arith::Add && in_days(left).is_some() { (right, left) } else { (left, right) };
    let (name, days) = in_days(length)?;
    let days = match op {
        Arith::Add => days,
        Arith::Subtract => {
            let count = crate::parse::value_in(&days)?;
            count.written_whole().map_or_else(|| format!("0 - {}", part(&count)), |n| (-n).to_string())
        }
        _ => return None,
    };
    Some((name.to_string(), format!("days_after({}, {days})", on_its_day(date, kind))))
}

/// What is said where a call counts in something other than days.
fn other_unit(args: &[Expr]) -> String {
    let unit = args.iter().find_map(|a| match a {
        Expr::Text { value, .. } if !matches!(value.to_lowercase().as_str(), "day" | "days" | "dd" | "d" | "auto") => Some(value),
        _ => None,
    });
    unit.map_or(String::new(), |unit| format!(". It counts days, and yours counts in `{unit}`"))
}

/// The same of an answer: `. The answer is a number of days, and yours is in `hours``.
fn unit_of_an_answer(args: &[Expr]) -> String {
    let other = other_unit(args);
    match other.strip_prefix(". It counts days, and yours counts in ") {
        Some(unit) => format!(" of days, and yours is in {unit}"),
        None => String::new(),
    }
}

/// Whether a length of time is asked for in weeks, `units = "weeks"`.
fn in_weeks(units: &[Expr]) -> bool {
    matches!(units, [Expr::Text { value, .. }] if matches!(value.to_lowercase().as_str(), "week" | "weeks"))
}

/// Whether R's `difftime` is asked for days, or is left to choose a unit by itself.
fn unit_in_days(units: &[Expr]) -> bool {
    units.iter().all(|unit| matches!(unit, Expr::Text { value, .. } if matches!(value.as_str(), "days" | "day" | "auto")))
}

/// `difftime`, `datediff` and the rest: how far two dates are apart.
///
/// Most say the later date first, as a subtraction does, and the grammar the earlier. The
/// SQL that names the unit in front says the earlier one first too.
fn days_apart(name: &str, args: &[Expr], by_name: &mut Vec<(String, Expr)>, kind: KindOf) -> Told {
    let (start, end) = match args {
        [Expr::Text { .. }, start, end] | [end, start, ..] => (start, end),
        _ => return Told::word("days_between", "days_between([start], [end])".to_string(), args.len()),
    };
    let units: Vec<Expr> = taken(by_name, "units").into_iter().collect();
    let theirs: Vec<Expr> = args.iter().chain(&units).cloned().collect();
    let turned = !matches!(args.first(), Some(Expr::Text { .. })) && name != "timestampdiff";
    let first = if turned { ". The earlier date goes first" } else { "" };
    let days = format!("days_between({}, {})", on_its_day(start, kind), on_its_day(end, kind));
    // A week is 7 days, and R's `difftime(due, day, units = "weeks")` is so many of them.
    let timed = |e: &Expr| kind(e) == Some(Type::Timestamp);
    if in_weeks(&units) && !timed(start) && !timed(end) {
        return Told::words(format!("{days} / 7"), args.len()).saying(first);
    }
    let unit = unit_of_an_answer(&theirs);
    let unit = if unit.is_empty() { unit } else { format!(". The answer is a number{unit}") };
    // R's own answer has the part of a day in it, 0.17 for four hours (2026-12-28).
    let parts = name == "difftime" && unit_in_days(&units) && (timed(start) || timed(end));
    let unit = if parts { format!("{unit}. It counts whole calendar days, and `difftime` has parts of a day") } else { unit };
    Told::word("days_between", days, args.len()).saying(format!("{first}{unit}"))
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
        Some(example) => format!("{example}. It leaves a missing value out. `{name}` gives a missing answer"),
        None => {
            // The number is put in where the column falls short of it, so a hole in the column
            // stays one. A word that passes over holes takes the number there too. A second
            // value that can have a hole of its own is asked about it.
            let at = args.iter().position(|a| !written_out(a)).unwrap_or(0);
            let next = &args[if at == 0 { 1 } else { 0 }];
            let (a, b) = (as_a_number(&args[at]), as_a_number(next));
            let hole = if written_out(next) { String::new() } else { format!(" or {} is missing", in_front_of_is(next)) };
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
        "total" => across("total").unwrap_or_else(|| format!("`{}`", sum())),
        "sum" if passes => across("total").unwrap_or_else(|| format!("`{}`", sum())),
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

/// `names(which.max(table(title)))`, `title.value_counts().idxmax()`: the value that comes most often is asked for, and not how many
/// rows each has (2026-12-27).
fn asks_for_the_top(counts: &str) -> bool {
    let Some(step) = read_step() else { return false };
    let holds = |e: &Expr| {
        let mut found = false;
        e.walk(&mut |e| found |= matches!(e, Expr::Call { name, .. } if name.trim_start_matches('.') == counts));
        found
    };
    let mut top = false;
    crate::check::values_in(&step).into_iter().for_each(|value| {
        value.walk(&mut |e| {
            let Expr::Call { name, args, .. } = e else { return };
            let one = args.get(1).and_then(Expr::written_whole).is_some_and(|n| n.abs() <= 1);
            top |= match name.trim_start_matches('.') {
                "which.max" | "idxmax" | "argmax" | "arg_max" => args.iter().any(holds),
                SOME_OF | "head" | "tail" | "get" => one && args.iter().any(holds),
                _ => false,
            };
        })
    });
    top
}

/// **What another library has a function for and the grammar says in steps**
/// (2026-12-26). The value that comes most often is a count of each, put in
/// order, and the first of them, and each of the three steps is a word that a
/// reader has already. pandas' `value_counts` is the first two.
fn in_steps(name: &str, args: &[Expr], kind: KindOf) -> Option<String> {
    // pandas' `price.nlargest(2)`.
    let largest = matches!(name, "nlargest" | "top_k");
    if let (true, Some(Expr::Column(column))) = (largest || matches!(name, "nsmallest" | "bottom_k"), args.first()) {
        let rows = args.get(1).and_then(Expr::written_whole).filter(|n| *n > 0).unwrap_or(5);
        let groups = read_groups();
        let by = if groups.is_empty() { String::new() } else { format!(" by [{}]", bracketed(&groups)) };
        let (end, down) = if largest { ("largest", " descending") } else { ("smallest", "") };
        let level = |e: &Expr| matches!(e, Expr::Call { name, args, .. } if name.starts_with(GIVEN_BY_NAME) && name.ends_with("keep")
            && matches!(args.first(), Some(Expr::Text { value, .. }) if value == "all"));
        let ties = if args.iter().any(level) { " with ties" } else { "" };
        return Some(format!(
            "The rows with the {end} `{}` are the first after a `sort`: `then sort [{}]{down} then take {rows}{ties}{by}`",
            written(&args[0]),
            crate::parse::piece(&column.text)
        ));
    }
    let counted = matches!(name, "value_counts" | "countmap" | "table") && !asks_for_the_top(name);
    let name = if !counted && matches!(name, "value_counts" | "countmap" | "table") { "mode" } else { name };
    if !counted && !matches!(name, "mode" | "Mode" | "commonest") {
        return None;
    }
    // What is counted is a column first, `(price - cost).mode()`.
    let (column, made) = match args.first() {
        Some(Expr::Column(c)) => (c.text.clone(), String::new()),
        value => {
            let mut ours = value.cloned();
            ours.iter_mut().for_each(|ours| in_our_words(ours, &mut String::new(), kind));
            let ours = ours.filter(|ours| !holds_another_librarys(ours));
            ("x".to_string(), ours.map_or_else(String::new, |ours| format!("then add [x] as {} ", written(&ours))))
        }
    };
    let groups = read_groups();
    let bracketed = |names: &[String]| names.iter().map(|n| crate::parse::piece(n)).collect::<Vec<_>>().join(", ");
    let each: Vec<String> = groups.iter().cloned().chain([column]).collect();
    let inside = if groups.is_empty() { String::new() } else { format!(" by [{}]", bracketed(&groups)) };
    // The answer's name beside a column that has it already.
    let rows = if each.iter().any(|name| name == "rows") { "times" } else { "rows" };
    let count = format!("{made}then summarize [{rows}] as row_count() by [{}] then sort [{rows}] descending", bracketed(&each));
    Some(match (counted, made.is_empty()) {
        (true, true) => format!("How many rows each value has is a step of its own: `{count}`"),
        (true, false) => format!("The values are a column first, and then a step counts how many rows each has: `{count}`"),
        (false, true) => {
            format!("The value that comes most often is found in three steps, and the first counts the rows of each: `{count} then take 1{inside}`")
        }
        (false, false) => format!(
            "The value that comes most often is found in four steps. The first makes the values a column, and the second counts the rows of each: \
             `{count} then take 1{inside}`"
        ),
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
    // stringr's `fixed("W")` says the pattern is text, as R's `fixed = TRUE`, and `regex("w", ignore_case = TRUE)` that a capital
    // is no other letter.
    let (pattern, fixed, ignore) = match pattern {
        Expr::Call { name, args, .. } if matches!(name.as_str(), "fixed" | "coll" | "regex") && !args.is_empty() => {
            let (given, by_name) = in_their_order("regex", args);
            let any_case = |e: &Expr| matches!(e, Expr::Truth { value: true, .. });
            let any_case = given.get(1).is_some_and(any_case) || by_name.iter().any(|(n, v)| n == "ignore_case" && any_case(v));
            let at = args.iter().position(|a| matches!(a, Expr::Text { .. })).unwrap_or(0);
            (&args[at], name != "regex", ignore || any_case)
        }
        other => (other, fixed, ignore),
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
    let whole = |e: &Expr| if is_question(e) { format!("({})", written(e)) } else { written(e) };
    let subject = args.first().map(whole).unwrap_or_else(|| "[x]".to_string());
    let text = |word: &str| {
        let said = |value: &Expr| match value {
            Expr::Text { value, .. } if value.contains(['"', '\\', '^', '$', '[', '(', '*', '|']) => None,
            other if foreign(other).is_empty() => Some(written(other)),
            _ => None,
        };
        // Python's `code.str.startswith(("A", "B"))` asks for one of several.
        if let Some(Expr::Call { name, args: several, .. }) = args.get(1).filter(|e| is_a_part(e)) {
            let each: Option<Vec<String>> = several.iter().map(|value| Some(format!("{subject} {word} {}", said(value)?))).collect();
            if let Some(each) = each.filter(|each| name == "c" && each.len() > 1) {
                return Some(format!("this question about text is written `{}`", each.join(" or ")));
            }
        }
        let value = args.get(1).and_then(said);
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
        "in" | "is_in" | "isin" | "is.element" => {
            // R's `is_in(region, c("West", "East"))` hands one list.
            let set = match args {
                [_, Expr::Call { name, args, .. }] if name == "c" => args,
                _ => args.get(1..).unwrap_or_default(),
            };
            // pandas' `price.isin([80, None])` asks for the rows with no price too, and a set holds no missing value.
            let (holes, set): (Vec<&Expr>, Vec<&Expr>) = set.iter().partition(|e| matches!(e, Expr::Missing { .. }));
            if set.is_empty() && !holes.is_empty() {
                return Some(format!("this question about a missing value is written `{subject} is missing`"));
            }
            let a_date = |e: &Expr| matches!(e, Expr::Call { name, args, .. } if name.starts_with("to_date") && matches!(args.as_slice(), [Expr::Text { .. }]));
            let a_value = |e: &&Expr| matches!(e, Expr::Text { .. } | Expr::Truth { .. }) || e.written_number().is_some() || a_date(e);
            let listed = !set.is_empty() && set.iter().all(a_value);
            // A question among numbers is the 1 or the 0 that it is there.
            let subject = match args.first() {
                Some(asked) if is_question(asked) && listed && set.iter().all(|e| e.written_number().is_some()) => as_a_number(asked),
                _ => subject,
            };
            let set = if listed { set.into_iter().map(written).collect::<Vec<_>>().join(", ") } else { "\"...\"".to_string() };
            let or_missing = if holes.is_empty() { String::new() } else { format!(" or {subject} is missing") };
            Some(format!("this question about a set of values is written `{subject} is in {{{set}}}{or_missing}`"))
        }
        "is_missing" => Some(format!("this question about a missing value is written `{subject} is missing`")),
        _ => None,
    }
}
