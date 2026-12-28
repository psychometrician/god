//! A plan as SQL: one step, one common table expression.
//!
//! **The shape of a pipeline and the shape of a chain of CTEs are the same
//! shape**, which is why this file is short. Each step reads from the one before
//! it by name, so the query reads top to bottom in the order the caller wrote,
//! and anyone who knows SQL can see exactly what their sentence asked for.
//!
//! ```sql
//! WITH step0 AS (SELECT * FROM sales),
//!      step1 AS (SELECT * FROM step0 WHERE "region" = 'West'),
//!      step2 AS (SELECT *, "revenue" - "cost" AS "margin" FROM step1)
//! SELECT * FROM step2
//! ```
//!
//! **One assumption is recorded rather than hidden.** `ORDER BY` inside a CTE is
//! not something the SQL standard promises to carry outward. Checked on the two
//! engines this targets — DuckDB and Spark 4.2 — and both carry it. The grammar's
//! own rule covers the rest: where an engine cannot honor what a sentence means,
//! that is a refusal rather than a quiet difference, so an engine that reordered
//! here would get a refusal on `sort` instead of a wrong answer nobody notices.
//!
//! **One renderer, two dialects, and the differences are a struct rather than a
//! second file.** `Dialect` holds them, one field each. That is still a table of
//! spellings rather than a rewrite, which is the claim. This comment used to
//! count them, and the count went stale twice without anything noticing, so the
//! struct is the count now; the manual's `what-it-wrote` names each one.
//!
//! **Two of them decide whether the answer is right rather than whether the
//! query runs**, and both were found by running the corpus on both engines and
//! comparing rows. `SELECT "region"` is a column on DuckDB and the text
//! `'region'` on Spark, so the wrong quote returns the column's own name in every
//! row of every column, and the query looks perfect. A backslash inside a text
//! value is a backslash on DuckDB and an escape on Spark.
//!
//! **A check that asked "did the query parse" would have passed both.** That is
//! the whole argument for `parity/spark.py` running the corpus on two engines and
//! comparing tables, rather than a test asserting on the SQL.

use super::Backend;
use crate::check::Schema;
use crate::diagnostic::Diagnostic;
use crate::plan::*;
use crate::vocabulary;

/// The name the row number is parked under while a grouped `take` uses it.
///
/// It never survives the step that makes it. **Nothing reserves it, so it is
/// made fresh against the step's columns** (2026-12-06): on a table with a
/// column called `__god_row`, the filter read the table's column rather than
/// the row number, and a grouped `take` kept no rows at all.
const RANK: &str = "__god_row";

/// The most rows of a group that are looked for by going through it once. Past this many a
/// window finds them, and DuckDB takes no more than a million.
const BEST: u64 = 1000;

/// The name each row's cell is parked under while `widen` checks it and pivots
/// it. Made fresh the way `RANK` is, and it never survives its step.
const CELL: &str = "__god_cell";

/// What a `summarize` value that reads the rows in order is parked under,
/// numbered by the value's place, while the groups are collapsed. Made fresh
/// the way `RANK` is: a table's own `__god_in_order0` was read back as the
/// answer in place of the window's, wrong and without a word.
const IN_ORDER: &str = "__god_in_order";

/// What each column's distinct values are called while `add_combinations`
/// crosses them. Numbered, one per crossed column. It names a table inside the
/// step rather than a column, so no column of the table can be mistaken for
/// it, and the step reads no other table.
const GRID: &str = "__god_grid";

/// What the rows already in the table are called while `add_combinations` asks
/// which combinations are absent from them.
const ROWS: &str = "__god_rows";

/// What the steps of the query are called: `step`, numbered, unless a table
/// the pipeline reads is called that.
///
/// **A table called `step1` was read as the query's own first step**
/// (2026-12-06). Inside a `WITH`, a name the `WITH` defines is the step and not
/// the table, quoted or not, so `then add_rows step1` anywhere after the first
/// step added the pipeline's own rows a second time, `join step1` joined the
/// pipeline to an earlier copy of itself, and `matching(step1, ...)` kept every
/// row, each without a word. The steps take a name no table the pipeline reads
/// can be mistaken for: `step_`, `step__` and on. A table named in parts is
/// read through its catalog and cannot be.
fn steps_named(plan: &Plan) -> String {
    let mut tables: Vec<String> = vec![plan.source.clone()];
    for step in &plan.steps {
        match step {
            Step::Join { other, .. } | Step::AddRows { other, .. } => tables.push(other.text.clone()),
            Step::Keep { condition, .. } => condition.walk(&mut |e| {
                if let Expr::Matching { other, .. } = e {
                    tables.push(other.text.clone());
                }
            }),
            _ => {}
        }
    }
    let mut named = "step".to_string();
    let taken = |prefix: &str| {
        tables.iter().any(|t| {
            t.to_lowercase()
                .strip_prefix(prefix)
                .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
        })
    };
    while taken(&named) {
        named.push('_');
    }
    named
}

/// God's own ordering, added wherever an engine promises nothing about row
/// order, with the placement written out.
///
/// **These are the orderings nobody asked for**, put there so a `summarize`, a
/// `drop_duplicates`, a `lengthen` or a `widen` hands its rows back the same
/// way twice. They order by data columns, so a hole in one of them lands the
/// row at a different end on the two dialects, and the ordering added for
/// determinism was itself undetermined: `summarize [n] as row_count() by [g]`
/// over a `g` with one missing value answered `east, west, missing` on DuckDB
/// and `missing, east, west` on Spark. Measured on both, through god.
///
/// Ascending and missing last, which is the pinned default. The names arrive
/// quoted, because only the dialect knows how to quote them.
fn settled(names: &[String]) -> String {
    names
        .iter()
        .map(|n| format!("{n} NULLS LAST"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// One key of a window's `ORDER BY`, placement and all.
///
/// **Written every time, for the reason the table sort writes it every time**:
/// DuckDB defaults to missing last in both directions while Spark defaults to
/// first ascending and last descending, so a bare `ORDER BY` inside an `OVER`
/// frames the window two ways. The name arrives quoted, because only the
/// dialect knows how to quote it.
fn window_key(name: &str, descending: bool, missing_first: bool) -> String {
    format!(
        "{name}{} {}",
        if descending { " DESC" } else { "" },
        if missing_first { "NULLS FIRST" } else { "NULLS LAST" }
    )
}

/// How one engine spells the few things engines spell differently.
///
/// **A table of spellings rather than a second backend**, which is the claim
/// §15.2 makes and the reason a third engine is cheap. What is *not* a spelling
/// is recorded as a refusal instead: where an engine cannot say what a sentence
/// means, §3.1 has already settled the answer, which is to say so rather than to
/// write something close.
pub struct Dialect {
    /// What an identifier is wrapped in, and **the most dangerous entry here by
    /// a wide margin.** DuckDB reads `"region"` as a column; Spark reads it as
    /// the text `'region'`. So the wrong one does not fail. It returns the
    /// column's own name once per row, for every row, and the query looks
    /// perfect while every value in it is wrong. Measured rather than assumed,
    /// on a real session, by reading the rows back.
    quote: char,
    /// What follows `SELECT *` to leave a column out.
    exclude: &'static str,
    /// What gives every row a number of its own, which settles the ties of a
    /// `sort` read more than once: [`super::Numbered`].
    ///
    /// DuckDB counts the rows as they arrive, so rows that tie keep that order.
    /// Spark wants a window's `ORDER BY` before it will count, and then counts
    /// on one machine; its id is made where each row is, and is different for
    /// every row, which is all the number has to be.
    number: &'static str,
    /// The function that stops a query and says why.
    raise: &'static str,
    /// Whether a backslash inside a text literal escapes the next character.
    ///
    /// **The second silent-wrongness entry in this table**, and it was found the
    /// same way as the first: by running the corpus and reading the rows.
    /// DuckDB reads `'a\\b'` as three characters. Spark reads it as `a` and a
    /// backspace, and reads `'\\'` as an unterminated string, which is what
    /// `starts with` emits for its `ESCAPE` clause. So a backslash is doubled going
    /// in, or the same sentence means two things on two engines.
    escapes_backslash: bool,
    /// How this engine is asked which day of the week a date is, **numbered so
    /// that Monday is 1**.
    ///
    /// The plain question is the trap: DuckDB's `dayofweek` and Spark's
    /// `weekday` both exist, both answer, and both answer differently — 5 and 4
    /// for the same Friday, with nothing raised. So the grammar names the
    /// numbering it means rather than passing the word through, and each engine
    /// gets the spelling that produces it.
    weekday: &'static str,
    /// Whether the engine can pivot on a set of values it works out for itself.
    /// Where it cannot, a `widen` that declares nothing is a sentence this
    /// dialect cannot write, and `refuses` says so.
    dynamic_pivot: bool,
    /// How this engine is told to skip missing values in `last_value`, which is
    /// what `latest` is built from.
    ///
    /// **The sixth entry, and the third that had to be measured on a live
    /// session.** DuckDB takes the standard `IGNORE NULLS` after the argument;
    /// Spark rejects that syntax outright and takes a second boolean argument
    /// instead. Neither is a superset of the other, so this is a spelling in
    /// the table rather than one form with a workaround.
    ///
    /// `{}` is the value being looked at.
    last_present: &'static str,
    /// How this engine takes a median, over a group and over a window frame,
    /// which is what `rolling(median(...), n)` is built from.
    ///
    /// **The seventh entry, measured on a live Spark 4.2 session on
    /// 2026-08-18.** DuckDB's `median` accepts a frame; Spark's refuses one —
    /// `INVALID_WINDOW_SPEC_FOR_AGGREGATION_FUNC` — while its `percentile(x,
    /// 0.5)` accepts the same frame and answers the same interpolated middle.
    /// One idea, two spellings, so it is a table entry rather than a
    /// workaround.
    ///
    /// `{}` is the value being measured.
    median: &'static str,
    /// What reads a date written year first, and is missing where the text is
    /// not one. **DuckDB reads `1/2/24` as the second of the year 1** and says
    /// nothing (2026-12-22), so it is handed only text with four digits first.
    dated: &'static str,
    /// What reads a date and a time out of text `moment` has already put year
    /// first, with the time on the 24-hour clock or with AM or PM. **DuckDB's
    /// cast reads `1:45 PM` as a quarter to two in the morning**, so its
    /// formats are named instead.
    timed: &'static str,
    /// How a replacement names what a pattern's group caught.
    caught: &'static str,
    /// How this engine takes a percentile, over a group or over a frame:
    /// `{value}` is what is measured, and `{share}` how far up it, out of 1.
    percentile: &'static str,
    /// How this engine runs a group's values together into one text, which is
    /// what `join_rows` is built from.
    ///
    /// **The eighth entry, and the two engines share no spelling at all.**
    /// DuckDB has `string_agg(value, separator)`; Spark has no such function and
    /// reaches it by collecting the group into an array and joining that,
    /// `array_join(collect_list(value), separator)`. Neither name exists on the
    /// other engine, so this is a table entry rather than one form with a
    /// workaround. Both skip a missing value, which is the rule the grammar
    /// settled on — measured on live sessions rather than read.
    ///
    /// `{value}` is the column and `{separator}` is the text between. `{over}`
    /// is where a window goes when `join_rows` stands in an `add`, after every
    /// aggregate in the spelling, which on Spark is not the outside of it:
    /// `array_join(...) OVER (...)` is refused there, because `array_join` is
    /// not an aggregate. And Spark joins an empty list into an empty text, where
    /// a join of nothing is missing on DuckDB and in the grammar, so its entry
    /// asks `count` first. Both found 2026-10-01 on a live Spark 4.2 session.
    ///
    /// **With no sort, the values go in their own order** (2026-12-08): the
    /// join is ordered by the value it joins, so the answer does not depend on
    /// the order the engine read the rows in. Without it, a table past one of
    /// DuckDB's row groups gave a different text on every run. A group's
    /// values in their own order is the rule `summarize` keeps for groups,
    /// which come out in the order of their keys. DuckDB takes the order inside
    /// the call; Spark sorts the collected array, and both compare text byte
    /// by byte.
    group_concat: &'static str,
    /// The same join with no order of its own, for a window whose `OVER`
    /// already says the sort's order and a frame over the whole group: the
    /// rows reach the join in that order, and an order inside the call would
    /// override it.
    framed_concat: &'static str,
    /// The same join, collapsing a group in the order a `sort` gave its rows.
    ///
    /// **The ninth entry, and an ordered aggregate rather than a window**
    /// (2026-12-06). `join_rows` after a `sort` had been worked out as a window
    /// carrying the sort's keys and the group collapsed after, so every row
    /// held its group's whole text: 5.6 seconds over 1,000,000 rows on DuckDB
    /// and 343 over 4,000,000, where this takes 0.04 and 0.14. DuckDB takes
    /// the order inside the call, `string_agg(value, separator ORDER BY ...)`;
    /// Spark 4 takes it after,
    /// `listagg(value, separator) WITHIN GROUP (ORDER BY ...)`, which skips a
    /// missing value and joins nothing into a missing one, as DuckDB's does.
    /// Measured on DuckDB 1.5.5 and pyspark 4.3.0, descending and with the
    /// holes first included.
    ///
    /// `{value}` and `{separator}` as above, and `{order}` the sort's keys.
    ordered_concat: &'static str,
    /// A count of distinct values over a window, for `unique_count` in an
    /// `add`. Spark refuses a distinct window function outright
    /// (`DISTINCT_WINDOW_FUNCTION_UNSUPPORTED`), and the set of values it can
    /// collect over one has the same size. `{value}` and `{over}` as above.
    distinct_over: &'static str,
    /// Whole days from `{start}` to `{end}`, a later end positive.
    days_between: &'static str,
    /// The date `{days}` whole days after `{date}`. Spark's `date_add` takes
    /// an integer and refuses a double, so the count is floored to one on both.
    days_after: &'static str,
    /// The same value, read in a way that no attached database can be handed,
    /// for [`super::exact`]: the first of a list of one. SQL Server has no
    /// lists, and a list takes a value of any kind, where `decode(encode())`
    /// refused a `uniqueidentifier`. Nothing is attached to Spark.
    exactly: Option<&'static str>,
    /// Whether its own counts are 32 bits, a year or the length of a text, and
    /// whether a number that does not fit may come back wrong rather than stop
    /// the query. Both are Spark's: [`super::wide`].
    counts_in_32: bool,
}

/// DuckDB, which is what `--as sql` has always meant.
const DUCKDB: Dialect = Dialect {
    quote: '"',
    exclude: "EXCLUDE",
    number: "ROW_NUMBER() OVER ()",
    raise: "error",
    escapes_backslash: false,
    weekday: "isodow({})",
    dynamic_pivot: true,
    last_present: "last_value({} IGNORE NULLS)",
    // **As a `DOUBLE`, because DuckDB answers a decimal's middle as a decimal
    // with no more places** (2026-12-22): the median of 1.1 and 1.2 was 1.1.
    median: "median(CAST({} AS DOUBLE))",
    percentile: "quantile_cont(CAST({value} AS DOUBLE), {share})",
    dated: "TRY_CAST(regexp_extract({}, '^[0-9]{4}[^0-9].*') AS TIMESTAMP)",
    timed: "try_strptime({}, ['%Y-%m-%d', '%Y-%m-%d %H:%M', '%Y-%m-%d %H:%M:%S', '%Y-%m-%d %H:%M:%S.%f', '%Y-%m-%d %I:%M %p', '%Y-%m-%d %I:%M:%S %p'])",
    caught: "\\",
    group_concat: "string_agg({value}, {separator} ORDER BY {value} NULLS LAST){over}",
    framed_concat: "string_agg({value}, {separator}){over}",
    ordered_concat: "string_agg({value}, {separator} ORDER BY {order})",
    distinct_over: "count(DISTINCT {value}){over}",
    days_between: "date_diff('day', {start}, {end})",
    days_after: "({date} + CAST(floor({days}) AS INTEGER))",
    exactly: Some("[{}][1]"),
    counts_in_32: false,
};

/// The query that reads a CSV file into a table, for `god_table` in both
/// bindings.
///
/// **One reader, so one file is one table.** R's `read.csv` and pandas'
/// `read_csv` disagreed about the same file in a dozen ways: an empty text cell
/// was `""` in one and missing in the other, `None` and `null` were text in one
/// and missing in the other, `T` was truth in one and text in the other, a
/// duplicate header was rejected by one and renamed by the other, and R sized
/// its columns from the first five lines, so a later row with an extra field
/// became a phantom row where pandas raised. 27 of the book's 38 tables came
/// out of the two with different types. Both bindings now run this, on their
/// own DuckDB, and get the same names, the same values and the same kinds.
///
/// Every option is pinned rather than sniffed, and each was measured on
/// DuckDB 1.5.5 against files built to break it:
///
/// - `delim`, `quote`, `escape` and `skip = 0`: left to the sniffer, a file
///   with one bad row was read as a single text column, or the sniffer skipped
///   to the bad row and took it for the header, and handed back no rows at all
///   without an error. Pinned, a row with the wrong number of fields is
///   refused, which `strict_mode` makes certain.
/// - `sample_size = -1`: the whole file decides a column's kind, not the first
///   rows of it.
/// - `nullstr = ['', 'NA']`: an empty field and `NA` are missing, which is what
///   both languages' own readers agree on. `None` and `null` stay text.
/// - `auto_type_candidates`: truth, whole numbers, decimals and text, and no
///   dates. A date stays the text it was written as, the way the book keeps
///   them, until `to_date` says otherwise.
///
/// `text` names columns that must stay text, so `1001` is not read as a number.
/// DuckDB keeps `01` as text by itself since 2.0, the oldest one god takes.
pub fn read_csv_query(path: &str, text: &[String]) -> String {
    let mut options: Vec<String> = [
        "header = true",
        "skip = 0",
        "delim = ','",
        "quote = '\"'",
        "escape = '\"'",
        "strict_mode = true",
        "sample_size = -1",
        "nullstr = ['', 'NA']",
        "auto_type_candidates = ['BOOLEAN', 'BIGINT', 'DOUBLE', 'VARCHAR']",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    if !text.is_empty() {
        let kinds: Vec<String> =
            text.iter().map(|column| format!("{}: 'VARCHAR'", DUCKDB.text(column))).collect();
        options.push(format!("types = {{{}}}", kinds.join(", ")));
    }
    format!("SELECT * FROM read_csv({}, {})", DUCKDB.text(path), options.join(", "))
}

/// Spark, measured against a real 4.2 session on 2026-08-07 rather than read
/// out of a manual. Most of these entries were found by running the
/// constructs this file emits and reading what came back.
const SPARK: Dialect = Dialect {
    quote: '`',
    exclude: "EXCEPT",
    number: "monotonically_increasing_id()",
    raise: "raise_error",
    escapes_backslash: true,
    weekday: "extract(DAYOFWEEK_ISO FROM {})",
    dynamic_pivot: false,
    last_present: "last_value({}, true)",
    median: "percentile({}, 0.5)",
    percentile: "percentile({value}, {share})",
    dated: "TRY_CAST({} AS TIMESTAMP)",
    timed: "coalesce(try_to_timestamp({}, 'y-M-d h:m[:s] a'), TRY_CAST({} AS TIMESTAMP))",
    caught: "$",
    group_concat: "CASE WHEN count({value}){over} > 0 THEN array_join(array_sort(collect_list({value}){over}), {separator}) END",
    framed_concat: "CASE WHEN count({value}){over} > 0 THEN array_join(collect_list({value}){over}, {separator}) END",
    ordered_concat: "listagg({value}, {separator}) WITHIN GROUP (ORDER BY {order})",
    distinct_over: "size(collect_set({value}){over})",
    days_between: "datediff({end}, {start})",
    days_after: "date_add({date}, CAST(floor({days}) AS INT))",
    exactly: None,
    counts_in_32: true,
};

pub struct Sql;

/// Some columns of what a DuckDB query answers with, in the order it answers them.
pub fn columns_of(query: &str, columns: &[String]) -> String {
    let named: Vec<String> = columns.iter().map(|c| DUCKDB.name(c)).collect();
    format!("SELECT {} FROM (\n{query}\n)", named.join(", "))
}

/// Every name a DuckDB query says: what stands between two `"`, outside a text.
pub fn names_said(query: &str) -> std::collections::HashSet<String> {
    let mut said = std::collections::HashSet::new();
    let mut left = query;
    while let Some(at) = left.find(['"', '\'']) {
        let mark = if left[at..].starts_with('"') { '"' } else { '\'' };
        left = &left[at + 1..];
        let mut inside = String::new();
        while let Some(end) = left.find(mark) {
            inside.push_str(&left[..end]);
            left = &left[end + 1..];
            // Written twice, it is one of what the name or the text holds.
            if !left.starts_with(mark) {
                break;
            }
            inside.push(mark);
            left = &left[1..];
        }
        if mark == '"' {
            said.insert(inside);
        }
    }
    said
}

/// A divisor, missing where it is 0. DuckDB answers infinity for one and Spark
/// stops the query.
fn divided_by(e: &Expr, written: String) -> String {
    match super::divisor(e) {
        super::Divisor::Safe => written,
        super::Divisor::Nought => "NULL".to_string(),
        super::Divisor::Read => format!("nullif({written}, 0)"),
    }
}

impl Backend for Sql {
    fn name(&self) -> &'static str {
        "sql"
    }

    fn render(&self, plan: &Plan, entering: &[Schema]) -> String {
        DUCKDB.render(plan, entering)
    }
}

pub struct SparkSql;

impl Backend for SparkSql {
    fn name(&self) -> &'static str {
        "spark"
    }

    /// **The one sentence Spark cannot say.** Its `PIVOT` needs the values
    /// listed in the query, and a `widen` that declares nothing takes them from
    /// the data. This is exactly the case `giving` was built for, so the fix is
    /// a clause the grammar already has rather than anything new.
    fn refuses(&self, plan: &Plan) -> Option<Diagnostic> {
        for step in &plan.steps {
            if let Step::Widen { name, giving, span, .. } = step {
                if giving.is_empty() {
                    return Some(Diagnostic::illegal(
                        format!("Spark has to be told which columns a `widen` makes, and this one takes them from the data. {}", crate::check::say_giving(name)),
                        *span,
                    ));
                }
            }
        }
        None
    }

    fn render(&self, plan: &Plan, entering: &[Schema]) -> String {
        SPARK.render(plan, entering)
    }
}

impl Dialect {
    fn render(&self, plan: &Plan, entering: &[Schema]) -> String {
        let step = steps_named(plan);
        let numbered = super::Numbered::new(plan, entering);
        let mut parts = Vec::new();
        // **Over a database that calls `West` and `west` one value**, every
        // table is read once, exactly, and the steps read that ([`super::exact`]).
        // The names after `step0` are `step01`, `step02` and on, which are no
        // step's and, by `steps_named`, no table's.
        // A wide query reads its narrow columns there too ([`super::wide`]).
        let text = self.exactly.and_then(|_| super::exact::text_columns(plan, entering));
        let wide = super::wide::needed(plan, entering, self.counts_in_32);
        let held = if wide { super::wide::tables(plan, self.counts_in_32) } else { Vec::new() };
        let cast = |table: &str| held.iter().find(|(name, _)| name == table).map(|(_, columns)| columns.as_slice());
        // A wide query that compares no text reads the same tables, with no text
        // column among them.
        let read = text.clone().or_else(|| wide.then(|| plan.tables().into_iter().map(|t| (t, Vec::new())).collect()));
        match read.as_deref() {
            Some([(head, columns), others @ ..]) => {
                let asked = super::exact::narrowed(plan, columns, |e| self.expr(e));
                let narrowed = if asked.is_empty() { String::new() } else { format!(" WHERE {}", asked.join(" AND ")) };
                let wider = cast(head).unwrap_or_default();
                parts.push(format!("{step}0 AS ({}{narrowed})", self.read_exactly(&self.table(head), columns, wider)));
                // The head again where a step reads it a second time, because
                // that read is of the whole table and the first may not be.
                let again = super::exact::reads_again(plan).then_some((head, columns));
                let read = again.into_iter().chain(others.iter().map(|(table, columns)| (table, columns)));
                let named: Vec<(String, String)> = read
                    .enumerate()
                    .map(|(k, (table, columns))| {
                        let name = format!("{step}0{}", k + 1);
                        let wider = cast(table).unwrap_or_default();
                        parts.push(format!("{name} AS ({})", self.read_exactly(&self.table(table), columns, wider)));
                        (table.clone(), name)
                    })
                    .collect();
                super::exact::reading(Some(named), text.is_some());
            }
            _ => parts.push(format!("{step}0 AS (SELECT * FROM {})", self.table(&plan.source))),
        }

        super::wide::writing(wide);

        // The step whose rows the next one reads. A `sort` that nothing reads writes
        // no step of its own, so this is not always the one before.
        let mut from = format!("{step}0");
        for (i, step_) in plan.steps.iter().enumerate() {
            super::writing(plan, entering, Some(i));
            // The order the rows are in, and the number that settles its ties
            // where this step hands it on or is the last to read it.
            let in_force = numbered.order(plan, entering, i);
            let sorted = in_force.as_ref().map(|(keys, missing_first)| (keys.as_slice(), *missing_first));
            let dropped: Vec<String> = numbered.dropped(i).into_iter().map(|held| self.name(held)).collect();
            // A column of god's own that a later step reads: handed on as it
            // came, or taken from the column this step takes away.
            let mut kept: Vec<String> =
                numbered.kept(i).iter().map(|(column, held)| format!("{} AS {}", self.name(column), self.name(held))).collect();
            // Or the number of each row, as they stand by a column that this step takes away.
            kept.extend(self.numbered_where_they_stand(plan, entering, i).map(|(name, number)| format!("{number} AS {name}")));
            let mut carried: Vec<String> = numbered.carried(i).into_iter().map(|held| self.name(held)).collect();
            carried.extend(kept.iter().cloned());
            // Every column but the ones named, and those of god's own that this
            // step is the last to read.
            let all_but = |also: &[String]| {
                let out: Vec<String> = also.iter().chain(&dropped).cloned().collect();
                if out.is_empty() { "*".to_string() } else { format!("* {} ({})", self.exclude, out.join(", ")) }
            };
            // And the rows' number beside them, where this step makes it.
            let every = match numbered.made(i) {
                Some(place) => format!("{}, {} AS {}", all_but(&[]), self.number, self.name(place)),
                None => all_but(&[]),
            };
            // Whether anything reads where this step leaves its rows. A `sort` is not written
            // where nothing does, nor is the order said again after a step that moved them.
            let read = super::order_is_read(plan, entering, i);
            let unread = matches!(step_, Step::Sort { .. }) && !read;
            let standing = || if read { numbered.standing(plan, entering, i) } else { None };
            if unread && every == "*" {
                continue;
            }
            // The order this step leaves its rows in, where anything reads it.
            let closing = |order: String| if read { format!(" ORDER BY {order}") } else { String::new() };
            // Set where a step takes every step before it inside itself, so
            // they are not written twice.
            let mut nested = false;
            let body = match step_ {
                Step::Keep { condition, .. } => {
                    // **A `keep` that asks another table is a join underneath,
                    // and moves the rows** (2026-12-22): where that table is the
                    // larger one, `sort [revenue] then keep where matching(...)
                    // then take 5` took five rows from anywhere in the order.
                    // So the order is said again, as after a window.
                    let ordered = if super::asks_a_table(condition) { self.said_again(standing(), &from, &[]) } else { String::new() };
                    format!(
                        "SELECT {every} FROM {from} WHERE {}{ordered}",
                        self.condition_sql(condition, &from)
                    )
                }
                Step::Pick { names, all_but, .. } => {
                    if *all_but {
                        let dropped: Vec<String> =
                            names.iter().map(|n| self.name(&n.text)).collect();
                        let mut listed = vec![format!("* {} ({})", self.exclude, dropped.join(", "))];
                        listed.extend(kept);
                        format!("SELECT {} FROM {from}", listed.join(", "))
                    } else {
                        let mut kept: Vec<String> = names.iter().map(|n| self.name(&n.text)).collect();
                        kept.extend(carried);
                        format!("SELECT {} FROM {from}", kept.join(", "))
                    }
                }
                Step::Add { values, by, .. } => {
                    let entered = entering.get(i).map(|s| s.names()).unwrap_or_default();
                    let stand = sorted.filter(|_| super::as_they_stand(plan, entering, i));
                    let (once, groups) = self.once_a_group(values, by, stand, &from, entered);
                    let added: Vec<String> = values
                        .iter()
                        .map(|v| {
                            // An aggregate written in `add` spans the group and
                            // hands the same answer back to every row in it,
                            // which is a window rather than a collapse.
                            let over = Over {
                                partition: by,
                                order: sorted.map(|(keys, _)| keys),
                                missing_first: sorted.is_some_and(|(_, m)| m),
                                windowed: true,
                                collapse: None,
                                once: &once,
                            };
                            // A window writes its own `OVER`, because it needs an
                            // `ORDER BY` inside it that the group alone cannot
                            // supply. An aggregate does not, and gets the group
                            // wrapped around it here.
                            // One path for both kinds. A window writes its
                            // own `OVER` because it needs an `ORDER BY`
                            // inside it; an aggregate has its `OVER`
                            // attached where the aggregate is, which is not
                            // always the outside of the value.
                            let value = self.first_of(&[&v.value], over);
                            format!("{value} AS {}", self.name(&v.name.text))
                        })
                        .collect();
                    // `add` covers making a column and remaking one, because to
                    // whoever writes it those are the same act. SQL does not
                    // agree: a name that is already there has to be excluded
                    // first or it arrives twice, and a name that is not there
                    // cannot be excluded at all. So the two cases are told apart
                    // here, from the columns this step was handed.
                    let held = entering.get(i).map(|s| s.names()).unwrap_or_default();
                    let replaced: Vec<String> = values
                        .iter()
                        .filter(|v| held.contains(&v.name.text))
                        .map(|v| self.name(&v.name.text))
                        .collect();
                    // **A column remade keeps its place.** It was excluded and
                    // written again at the end, so `add [revenue] as
                    // [revenue] * 2` moved `revenue` after every other
                    // column, while dplyr's `mutate`, pandas' `assign` and
                    // polars' `with_columns`, and the code this grammar prints
                    // for each, all leave it where it stood. Ruled 2026-10-27:
                    // the columns arriving, in their order, each remade one in
                    // its own place, and the new ones after them.
                    let projection = if replaced.is_empty() {
                        // Beside the groups, every column of the rows and none of theirs.
                        let of_the_rows = if groups.is_empty() { String::new() } else { format!("{from}.") };
                        format!("{of_the_rows}{}, {}", all_but(&[]), added.join(", "))
                    } else {
                        let mut list: Vec<String> = held
                            .iter()
                            .map(|name| match values.iter().position(|v| &v.name.text == name) {
                                Some(k) => added[k].clone(),
                                None => self.name(name),
                            })
                            .collect();
                        for (k, v) in values.iter().enumerate() {
                            if !held.contains(&v.name.text) {
                                list.push(added[k].clone());
                            }
                        }
                        list.extend(carried);
                        list.join(", ")
                    };
                    // **A window makes the row order the engine's choice, so
                    // the sort has to be said again.** Computing one groups
                    // the rows to do it, and nothing puts them back: the
                    // same sentence returned the two regions in opposite
                    // orders on two engines, with every value identical.
                    //
                    // This is the fourth time this exact shape has been
                    // found, after `summarize`, `drop_duplicates` and
                    // `take ... by`, and all four times by running two
                    // things rather than by reading a query. The rule
                    // underneath is worth stating plainly: **wherever a step
                    // reorders rows to do its work, the order somebody asked
                    // for has to be restated afterwards.**
                    //
                    // **An aggregate in `add` is a window too**, a total over the
                    // group handed to every row of it, and it reorders the rows
                    // the same way. It was left out of this rule until
                    // 2026-10-01, so `sort [when] then add [share] as [x] /
                    // total([x]) by [g]` came back grouped in the engine's order.
                    //
                    // **A key this step remakes is named with the step it came
                    // from** (2026-12-22). `ORDER BY` reads a name the `SELECT`
                    // makes before a column of the table, so `sort [day] then
                    // add [day] as [x] / total([x])` came back in the order of
                    // the new values, and a `take 1` after it took another row.
                    let ordered = if values.iter().any(|v| v.value.windows() || v.value.aggregates()) {
                        self.said_again(standing(), &from, &replaced)
                    } else {
                        String::new()
                    };
                    format!("SELECT {projection} FROM {from}{groups}{ordered}")
                }
                Step::Summarize { values, by, .. } => {
                    // **A value that reads the rows in order is worked out as a
                    // window first, and the groups collapsed after** (2026-12-06).
                    // `first`, `last` and `join_rows` written straight into a
                    // `GROUP BY` read each group in the order the aggregate
                    // happened to meet its rows, and the `sort` before it was
                    // one step up, where nothing carried it in. DuckDB kept it
                    // while the table fit in one row group and lost it past
                    // that: `sort [k] then summarize [f] as first([revenue]) by
                    // [region]` was wrong in all seven groups at 125,000 rows,
                    // and ungrouped, `first` answered 195520 where the first
                    // row held 0, at 200,000. Measured by a review, then here.
                    // A window takes the sort's keys inside it, as `add ... by`
                    // always has, so each row holds its group's answer; every
                    // row of a group holds the same one, so `max` hands it on.
                    //
                    // **A value holding `join_rows` collapses in order
                    // instead** (2026-12-06), because a window handed every row
                    // its group's whole text: `join_rows` is the dialect's
                    // ordered aggregate, and only the `first` and `last` beside
                    // it are windows, parked one by one.
                    let mut taken: Vec<String> = entering.get(i).map(|s| s.names()).unwrap_or_default();
                    let mut windows: Vec<String> = Vec::new();
                    let mut whole: Vec<Option<String>> = vec![None; values.len()];
                    let mut parked: Vec<(*const Expr, String)> = Vec::new();
                    // Where no two rows share the order, the first and the last of a group are
                    // its least and its most, which one pass finds.
                    let apart = numbered.tells_apart(plan, entering, i);
                    if let Some((keys, missing_first)) = sorted.filter(|_| !apart) {
                        let over = Over {
                            partition: by,
                            order: Some(keys),
                            missing_first,
                            windowed: true,
                            ..Over::default()
                        };
                        // **In its own order, `join_rows` is a plain aggregate**
                        // (2026-12-08): a step that settled an order of its own
                        // stands between the sort and this one, so only a
                        // `first` or a `last` beside it reads the sort.
                        let own = super::in_own_order();
                        for (k, v) in values.iter().enumerate() {
                            if super::joins_rows(&v.value) && !own {
                                parked.extend(park_in_order(
                                    &v.value,
                                    k,
                                    &mut taken,
                                    |e| self.expr_over(e, over),
                                    &mut windows,
                                    |n| self.name(n),
                                ));
                            } else if super::reads_order(&v.value) && !(own && !super::reads_first_or_last(&v.value)) {
                                let held = super::fresh(&format!("{IN_ORDER}{k}"), &taken);
                                taken.push(held.clone());
                                windows.push(format!("{} AS {}", self.expr_over(&v.value, over), self.name(&held)));
                                whole[k] = Some(held);
                            }
                        }
                    }
                    let in_order = sorted.map(|(keys, missing_first)| InOrder { keys, missing_first, parked, apart });
                    let source = if windows.is_empty() {
                        from.clone()
                    } else {
                        format!("(SELECT *, {} FROM {from})", windows.join(", "))
                    };
                    let mut selected: Vec<String> = by.iter().map(|n| self.name(&n.text)).collect();
                    selected.extend(values.iter().enumerate().map(|(k, v)| {
                        let value = match (&whole[k], &in_order) {
                            (Some(held), _) => format!("max({})", self.name(held)),
                            (None, Some(in_order)) if apart || (super::joins_rows(&v.value) && !super::in_own_order()) => self.expr_over(
                                &v.value,
                                Over { collapse: Some(in_order), ..Over::default() },
                            ),
                            _ => self.expr(&v.value),
                        };
                        format!("{value} AS {}", self.name(&v.name.text))
                    }));
                    let mut out = format!("SELECT {} FROM {source}", selected.join(", "));
                    if !by.is_empty() {
                        let groups: Vec<String> = by.iter().map(|n| self.name(&n.text)).collect();
                        out.push_str(&format!(" GROUP BY {}", groups.join(", ")));
                        // **The groups come back in order, and they have to.**
                        // `GROUP BY` promises nothing about row order, so a hash
                        // aggregation hands them over in whatever order its table
                        // yields — which differs between two runs of the same
                        // pipeline, never mind between two hosts. That was found
                        // by running one sentence in R and in Python and getting
                        // the same rows in different orders.
                        //
                        // A pipeline whose answer reorders itself between runs is
                        // not predictable, and predictable is the whole promise.
                        // So the irregularity is made explicit rather than left
                        // to the engine: groups are ordered by the columns that
                        // define them. dplyr and pandas both do this, so it is
                        // also what anyone arriving from either already expects.
                        out.push_str(&closing(settled(&groups)));
                    }
                    out
                }
                // Its rows are numbered, and nothing reads where they stand.
                Step::Sort { .. } if unread => format!("SELECT {every} FROM {from}"),
                Step::Sort { keys, missing_first, .. } => {
                    // **`NULLS FIRST`/`NULLS LAST` is written every time, even
                    // where it agrees with the engine.** Both dialects take the
                    // standard clause, and both need it: DuckDB defaults to
                    // nulls last in both directions while Spark defaults to
                    // first ascending and last descending, so a bare `ORDER BY`
                    // means two different things. Measured on live sessions.
                    //
                    // **Where later steps read this order more than once, the
                    // rows are numbered here**, and the number is the last key,
                    // so rows that tie stand one way round for every step. Where
                    // a host holds the table, they stay where they were.
                    let ordered: Vec<String> = keys
                        .iter()
                        .cloned()
                        .chain(super::ties_settled(plan, entering, i))
                        .chain(numbered.made(i).map(super::place_key))
                        .map(|k| window_key(&self.name(&k.column.text), k.descending, k.missing_first.unwrap_or(*missing_first)))
                        .collect();
                    format!("SELECT {every} FROM {from} ORDER BY {}", ordered.join(", "))
                }
                Step::AddRows { other, .. } => {
                    // `UNION ALL` rather than `UNION`, because adding rows adds
                    // rows. Dropping the repeats would be `drop_duplicates`, and
                    // a verb that quietly did two things is the trap `stack` was
                    // renamed to escape.
                    //
                    // **The columns are written out on both sides rather than
                    // matched by name.** DuckDB has `UNION ALL BY NAME` for
                    // that and Spark has nothing, so naming them is what makes
                    // one query serve both. It is also the more honest query:
                    // the checker has already refused two tables that do not
                    // hold the same columns, so the list exists and saying it
                    // costs nothing. What it buys is that the two sides line up
                    // by name even where the other table holds them in another
                    // order, which is exactly what `BY NAME` was doing.
                    let (handed, added) = self.places_apart(plan, entering, i);
                    let of_table = super::host_places(i);
                    let columns: Vec<String> =
                        entering[i].columns.iter().filter(|(c, _)| !of_table.contains(c)).map(|(c, _)| self.name(c)).collect();
                    let columns = columns.join(", ");
                    format!(
                        "SELECT {columns}{handed} FROM {from} UNION ALL SELECT {columns}{added} FROM {}{}",
                        self.table(&other.text),
                        self.said_again(super::joined_in_order(plan, entering, i), &from, &[])
                    )
                }

                Step::AddCombinations { names, by, .. } => {
                    // **The original rows are not touched, and that is the
                    // shape of the query rather than a promise about it.** The
                    // first half is the table, unchanged and unjoined; the
                    // second half is the combinations that are not in it. So
                    // this is `add_rows` against a grid the query builds, which
                    // is what the verb's name says, and no row can be lost or
                    // reordered by a join that never runs on it.
                    //
                    // **A grid built from non-missing values is what lets the
                    // whole query use plain `=`.** A null-safe comparison is
                    // spelled two ways on the two engines and would be a sixth
                    // dialect entry. It is not needed: a missing value makes no
                    // combination, so nothing in the grid is null, and a row
                    // whose key is missing simply matches nothing and keeps its
                    // place in the first half.
                    let held: Vec<String> =
                        by.iter().map(|n| self.name(&n.text)).collect();

                    // Each crossed column's own distinct values, carrying the
                    // held columns along so the cross can be done inside each
                    // group. With no `by` the join condition is empty and this
                    // is an unrestricted cross, which is the same query with one
                    // group.
                    let parts: Vec<String> = names
                        .iter()
                        .enumerate()
                        .map(|(k, n)| {
                            let mut selected = held.clone();
                            selected.push(self.name(&n.text));
                            format!(
                                "(SELECT DISTINCT {} FROM {from} WHERE {} IS NOT NULL) {GRID}{k}",
                                selected.join(", "),
                                self.name(&n.text)
                            )
                        })
                        .collect();

                    let mut grid = parts[0].clone();
                    for (k, part) in parts.iter().enumerate().skip(1) {
                        let on: Vec<String> = by
                            .iter()
                            .map(|n| {
                                format!(
                                    "{GRID}0.{0} = {GRID}{k}.{0}",
                                    self.name(&n.text)
                                )
                            })
                            .collect();
                        grid.push_str(&if on.is_empty() {
                            format!(" CROSS JOIN {part}")
                        } else {
                            format!(" JOIN {part} ON {}", on.join(" AND "))
                        });
                    }

                    // Every column, in the order the table holds them: the ones
                    // the grid knows come from the grid, and the rest are
                    // missing, which is the rule this verb was built on.
                    let of_table = super::host_places(i);
                    let own = || entering[i].columns.iter().filter(|(c, _)| !of_table.contains(c));
                    let listed: Vec<String> = own().map(|(c, _)| self.name(c)).collect();
                    let taken: Vec<String> = own()
                        .map(|(c, _)| {
                            let quoted = self.name(c);
                            if let Some(k) = names.iter().position(|n| &n.text == c) {
                                format!("{GRID}{k}.{quoted}")
                            } else if by.iter().any(|n| &n.text == c) {
                                format!("{GRID}0.{quoted}")
                            } else {
                                format!("NULL AS {quoted}")
                            }
                        })
                        .collect();

                    let absent: Vec<String> = names
                        .iter()
                        .enumerate()
                        .map(|(k, n)| {
                            format!(
                                "{ROWS}.{0} = {GRID}{k}.{0}",
                                self.name(&n.text)
                            )
                        })
                        .chain(by.iter().map(|n| {
                            format!("{ROWS}.{0} = {GRID}0.{0}", self.name(&n.text))
                        }))
                        .collect();

                    let (handed, added) = self.places_apart(plan, entering, i);
                    format!(
                        "SELECT {}{handed} FROM {from} UNION ALL SELECT {}{added} FROM {grid} WHERE NOT EXISTS (SELECT 1 FROM {from} {ROWS} WHERE {}){}",
                        listed.join(", "),
                        taken.join(", "),
                        absent.join(" AND "),
                        self.said_again(super::joined_in_order(plan, entering, i), &from, &[])
                    )
                }

                Step::DropDuplicates { .. } => {
                    // **The same irregularity `summarize` has, and the same
                    // answer.** `SELECT DISTINCT` promises nothing about the
                    // order it hands rows back in, so a hash implementation
                    // returns them in whatever order its table holds, and that
                    // can differ between engines and between two runs of one.
                    //
                    // Its groups are the distinct rows, defined by every column,
                    // so ordering by every column is the same rule summarize
                    // follows rather than a second one.
                    let all: Vec<String> = entering[i]
                        .columns
                        .iter()
                        .map(|(c, _)| self.name(c))
                        .collect();
                    // A row's place in the host's table is no part of what it says.
                    let places: Vec<String> = super::host_places(i).iter().map(|held| self.name(held)).collect();
                    // **A host hands over the columns a query names, so each is named to it.** Two
                    // rows can differ in one that nothing else in the sentence reads.
                    let compared = if super::for_a_host() {
                        all.iter().filter(|column| !places.contains(column)).cloned().collect::<Vec<_>>().join(", ")
                    } else {
                        all_but(&places)
                    };
                    format!("SELECT DISTINCT {compared} FROM {from}{}", closing(settled(&all)))
                }

                Step::Rename { values, .. } => {
                    // The columns are written out rather than renamed in place,
                    // so the order is the order they were in. `SELECT * EXCLUDE`
                    // plus the new name would move every renamed column to the
                    // end, which is a change nobody asked for.
                    let mut renamed: Vec<String> = entering[i]
                        .columns
                        .iter()
                        .map(|(column, _)| {
                            match values.iter().find(|v| match &v.value {
                                Expr::Column(from) => &from.text == column,
                                _ => false,
                            }) {
                                Some(v) => {
                                    format!("{} AS {}", self.name(column), self.name(&v.name.text))
                                }
                                None => self.name(column),
                            }
                        })
                        .collect();
                    renamed.extend(carried);
                    format!("SELECT {} FROM {from}", renamed.join(", "))
                }

                Step::DropMissing { names, .. } => {
                    let wanted: Vec<String> = if names.is_empty() {
                        // A row that a step added has no place in the first table, and is not missing one.
                        let places = super::host_places(i);
                        entering[i].columns.iter().map(|(c, _)| c.clone()).filter(|c| !places.contains(c)).collect()
                    } else {
                        names.iter().map(|n| n.text.clone()).collect()
                    };
                    let tests: Vec<String> = wanted
                        .iter()
                        .map(|c| format!("{} IS NOT NULL", self.name(c)))
                        .collect();
                    format!("SELECT {every} FROM {from} WHERE {}", tests.join(" AND "))
                }

                Step::FillMissing { values, .. } => {
                    let mut filled: Vec<String> = entering[i]
                        .columns
                        .iter()
                        .map(
                            |(column, _)| match values.iter().find(|v| &v.name.text == column) {
                                Some(v) => format!(
                                    "COALESCE({}, {}) AS {}",
                                    self.name(column),
                                    self.expr(&v.value),
                                    self.name(column)
                                ),
                                None => self.name(column),
                            },
                        )
                        .collect();
                    filled.extend(carried);
                    format!("SELECT {} FROM {from}", filled.join(", "))
                }

                // **Every literal here was worked out by the checker**, which is
                // why this is a plain `UNION ALL` over ordinary columns and not
                // a dialect's `UNPIVOT`. No pattern is matched, no string is
                // split, and nothing in it is specific to an engine.
                Step::Lengthen { resolved, .. } => {
                    let it = resolved
                        .as_ref()
                        .expect("the checker resolves every lengthen");
                    let branches: Vec<String> = it
                        .rows
                        .iter()
                        .map(|row| {
                            let mut selected: Vec<String> =
                                it.keep.iter().map(|c| self.name(c)).collect();
                            selected.extend(row.labels.iter().zip(&it.name_columns).map(
                                |(label, into)| {
                                    format!("{} AS {}", self.text(label), self.name(into))
                                },
                            ));
                            selected.extend(row.sources.iter().zip(&it.value_columns).map(
                                |(src, into)| format!("{} AS {}", self.name(src), self.name(into)),
                            ));
                            format!("SELECT {} FROM {from}", selected.join(", "))
                        })
                        .collect();
                    // **Ordered by every column of the result, left to right**,
                    // which is not a new rule but the one `drop_duplicates`
                    // already follows. A union promises nothing about row order,
                    // and the columns that stayed come first, so each original
                    // row's new rows land together — which is what tidyr spends
                    // `cols_vary` on.
                    let ordered: Vec<String> = it
                        .keep
                        .iter()
                        .chain(it.name_columns.iter())
                        .chain(it.value_columns.iter())
                        .map(|c| self.name(c))
                        .collect();
                    format!("{}{}", branches.join(" UNION ALL "), closing(settled(&ordered)))
                }

                Step::Widen {
                    name: pattern,
                    value,
                    by,
                    missing,
                    giving,
                    ..
                } => {
                    let groups: Vec<String> = by.iter().map(|n| self.name(&n.text)).collect();
                    let labelled: Vec<String> =
                        pattern.named_parts().iter().map(|c| self.name(c)).collect();

                    // Which rows belong in a declared column, one test per piece
                    // of its name. It is the pattern read backwards, by the same
                    // code `lengthen` reads a column apart with.
                    let belongs = |made: &str| -> String {
                        pattern
                            .read(made)
                            .expect("the checker read every declared column")
                            .iter()
                            .zip(pattern.named_parts())
                            .map(|(piece, column)| {
                                format!("{} = {}", self.name(column), self.text(piece))
                            })
                            .collect::<Vec<_>>()
                            .join(" AND ")
                    };

                    // **The refusals are worked out once, before anything is
                    // pivoted, and they have to be.** A dialect's `PIVOT` takes
                    // exactly one aggregate, so a `CASE` that counts cannot sit
                    // inside it; and writing them per column would repeat a
                    // whole sentence of English in the query for every column
                    // made. Doing it here also makes the two shapes below behave
                    // identically, which matters more than either: one verb may
                    // not refuse in one spelling and shrug in the other.
                    let cell: Vec<String> = groups.iter().chain(labelled.iter()).cloned().collect();
                    let mut guards = Vec::new();
                    // **A missing name is refused the way an unlisted one is,
                    // and for the same reason**: a column is named by a value,
                    // a missing value names none, and the row would be dropped
                    // without a word. `PIVOT` ignores it and the `FILTER`s below
                    // never match it, so without this the row simply vanished.
                    // Ruled 2026-10-01, spec §4.5.5.
                    //
                    // **Each guard asks the whole table, so the rows' order
                    // cannot choose the message** (round 13). Asked of each
                    // row, the first `WHEN` a row met won, and R's scan and
                    // pandas' handed DuckDB the rows in different orders: one
                    // `widen` holding both a missing name and an unlisted one
                    // was told one in R and the other in Python, and in Python
                    // not always the same. Asked over every row, every row
                    // holds the same answers, so the first guard that holds
                    // anywhere is the one that speaks.
                    //
                    // **The only guard of a `widen` asks each row**, since no
                    // other can speak before it. To ask the whole table there
                    // took 6 of the 16 ms a million rows took to widen
                    // (2026-12-26).
                    let alone = giving.is_empty() && value.aggregates();
                    let unnamed: Vec<String> =
                        labelled.iter().map(|c| format!("{c} IS NULL")).collect();
                    let first = pattern.named_parts()[0].to_string();
                    // No double quote in it, because Spark reads one as text
                    // rather than a name and a guard holds the dialect to that.
                    let fill = if giving.is_empty() {
                        format!("fill it with `then fill_missing [{first}] as ...`")
                    } else {
                        format!("fill it with `then fill_missing [{first}] as ...` and add what fills it to `giving`")
                    };
                    let unnamed = unnamed.join(" OR ");
                    guards.push(format!(
                        "WHEN {} THEN {}({})",
                        if alone { unnamed } else { format!("bool_or({unnamed}) OVER ()") },
                        self.raise,
                        self.refusal(&format!("a row has no `{first}`, and a missing value cannot name a column, so widening would drop that row without saying so. Drop it first with `then drop_missing [{first}]`, or {fill}"))
                    ));
                    if !giving.is_empty() {
                        let known: Vec<String> = giving
                            .iter()
                            .map(|m| format!("({})", belongs(&m.text)))
                            .collect();
                        guards.push(format!(
                                "WHEN bool_or(NOT ({})) OVER () THEN {}({})",
                                known.join(" OR "),
                                self.raise,
                                self.refusal("this holds a value that `giving` does not list, so widening would drop those rows without saying so. Add it to `giving`, or keep only the rows you meant first")
                            ));
                    }
                    if !value.aggregates() {
                        guards.push(format!(
                                "WHEN count(*) OVER (PARTITION BY {}) > 1 THEN {}({})",
                                cell.join(", "),
                                self.raise,
                                // No em dash: this text is printed in the manual, so
                                // it is the book's prose as much as the engine's.
                                self.refusal("two rows want the same cell, and nothing here says which of them wins. Say what to do about that with `value average(...)`, with `value first(...)` after a `sort`, or summarize before widening")
                            ));
                    }

                    // An aggregate in `value` is what answers the second of
                    // those, so the guarded column holds what it is aggregating
                    // and the aggregate itself is written around it below.
                    let inner = match aggregate_argument(value) {
                        Some(arg) => arg,
                        None => value.clone(),
                    };
                    // **A value that reads the rows in order is worked out per
                    // cell as a window, with the sort's keys inside it**, for the
                    // reason `summarize` gives above: `first` in a pivot read
                    // each cell's rows in the order the engine met them, and at
                    // 200,000 rows three runs of one sentence gave three tables.
                    // Every row of a cell then holds the cell's answer, and the
                    // pivot hands it on with `max`, as it does a lone value.
                    //
                    // **A value holding `join_rows` collapses each cell in order
                    // instead** (2026-12-06), as `summarize` does and for its
                    // reason: worked out per row, every row held its cell's whole
                    // text. Its `first` and `last` are parked as windows, each
                    // cell is grouped to one row with `join_rows` ordered inside
                    // it, and the pivot hands that row on.
                    let sorted = sorted.filter(|_| super::reads_order(value));
                    // In its own order (2026-12-08), `join_rows` is neither
                    // collapsed by the sort nor read as a `first`.
                    let joins = sorted.is_some() && super::joins_rows(value) && !super::in_own_order();
                    let in_order = sorted.is_some() && !super::joins_rows(value);
                    let cell_names: Vec<Name> = by
                        .iter()
                        .cloned()
                        .chain(pattern.named_parts().iter().map(|c| Name {
                            text: c.to_string(),
                            span: Span::new(0, 0),
                        }))
                        .collect();
                    let mut taken: Vec<String> = entering.get(i).map(|s| s.names()).unwrap_or_default();
                    let parked_cell = super::fresh(CELL, &taken);
                    taken.push(parked_cell.clone());
                    let mut windows: Vec<String> = Vec::new();
                    let collapse = sorted.filter(|_| joins).map(|(keys, missing_first)| {
                        let over = Over {
                            partition: &cell_names,
                            order: Some(keys),
                            missing_first,
                            windowed: true,
                            ..Over::default()
                        };
                        let parked = park_in_order(value, 0, &mut taken, |e| self.expr_over(e, over), &mut windows, |n| self.name(n));
                        InOrder { keys, missing_first, parked, apart: false }
                    });
                    let worked = match (sorted, &collapse) {
                        (Some(_), Some(collapse)) => self.expr_over(value, Over { collapse: Some(collapse), ..Over::default() }),
                        (Some((keys, missing_first)), None) => {
                            let over = Over {
                                partition: &cell_names,
                                order: Some(keys),
                                missing_first,
                                windowed: true,
                                ..Over::default()
                            };
                            self.expr_over(value, over)
                        }
                        (None, _) => self.expr(&inner),
                    };
                    let held = if guards.is_empty() {
                        worked
                    } else {
                        format!("CASE {} ELSE {} END", guards.join(" "), worked)
                    };
                    // **A value worked out round a group's answer is worked
                    // out per cell first, then spread.** `value total([revenue])
                    // + 1` and `value round_below(average([cost]))` are not one
                    // aggregate a pivot can be handed, and written into each
                    // row they were bare aggregates beside every column, so
                    // DuckDB asked for a `GROUP BY` nobody wrote. Grouped by
                    // the rows and the names, each cell is one row, and the
                    // guards still read the names, which are what it groups by.
                    let computed = joins || (!in_order && value.aggregates() && aggregate_argument(value).is_none());
                    let rows_of = |source: &str| -> String {
                        let source = if windows.is_empty() {
                            source.to_string()
                        } else {
                            format!("(SELECT *, {} FROM {source})", windows.join(", "))
                        };
                        if computed {
                            format!(
                                "(SELECT {}, {held} AS {} FROM {source} GROUP BY {})",
                                cell.join(", "),
                                self.name(&parked_cell),
                                cell.join(", ")
                            )
                        } else {
                            format!("(SELECT *, {held} AS {} FROM {source})", self.name(&parked_cell))
                        }
                    };
                    let counted = rows_of(&from);

                    let guarded = Expr::Column(Name {
                        text: parked_cell.clone(),
                        span: Span::new(0, 0),
                    });
                    let aggregate = match value {
                        Expr::Call {
                            name: fname, args, ..
                        } if !computed && !in_order && value.aggregates() => {
                            if args.is_empty() {
                                // `row_count()` asks about rows rather than a
                                // column, and the guarded cell stands in for the
                                // row so that the guard is still read. `count(*)`
                                // would name nothing and could be optimized past.
                                format!("count({})", self.expr(&guarded))
                            } else {
                                // **The cell stands in for the first argument
                                // and every other one is kept.** Written around
                                // the cell alone, `join_rows` lost the reader's
                                // separator and became `string_agg(cell, )`,
                                // which DuckDB 1.5 refuses and 2.0 reads as
                                // its own `,`: one language refused what the
                                // other answered wrongly.
                                let mut with = args.clone();
                                with[0] = guarded.clone();
                                self.call(fname, &with)
                            }
                        }
                        // No aggregate was written, so the one value in the cell
                        // is the answer, and the guard above has already refused
                        // the case where there is more than one. A value worked
                        // out per cell above is one row a cell too.
                        _ => format!("max({})", self.expr(&guarded)),
                    };

                    if giving.is_empty() {
                        // Nothing was declared, so the columns come from the
                        // data and only the engine can name them. The checker
                        // has already refused any step after this one.
                        //
                        // **The steps before it go inside the pivot, as a
                        // `WITH` of their own.** A pivot with no value list runs
                        // a query first to find the values, and DuckDB 2.0 runs
                        // that query outside the `WITH` the pivot sits in, so a
                        // pivot naming an earlier step answered that the step
                        // does not exist. Measured 2026-10-26: DuckDB 1.5.5 ran
                        // the old shape and 2.0.0 refused it, and both run this
                        // one, which names nothing outside itself.
                        let chain = format!(
                            "(WITH {} SELECT * FROM {from}) AS {from}",
                            parts.join(",\n     ")
                        );
                        let counted = rows_of(&chain);
                        nested = true;
                        // **A number names its column whole, however the
                        // host stored it** (2026-12-05), by `to_text`'s rule:
                        // the pivot cast the value as stored, so `widen` on a
                        // `[year]` named the columns `2002.0` from R, which
                        // holds a year as a double, and `2002` from Python.
                        let spelled: Vec<String> = pattern
                            .named_parts()
                            .iter()
                            .zip(&labelled)
                            .map(|(column, written)| {
                                let read = Expr::Column(Name { text: column.to_string(), span: Span::new(0, 0) });
                                if super::holds_number(&read) {
                                    format!(
                                        "(CASE WHEN {x} = floor({x}) AND abs({x}) < 1e15 THEN CAST(CAST({x} AS BIGINT) AS STRING) ELSE CAST({x} AS STRING) END)",
                                        x = written
                                    )
                                } else {
                                    written.clone()
                                }
                            })
                            .collect();
                        // **A name's own text is kept round a lone column**
                        // (2026-12-06): `widen name "wk{week}"` named its
                        // columns `1` and `2`, dropping the `wk`, wherever
                        // `giving` did not list them, because one column was
                        // taken to mean the name was that column alone.
                        let bare_name = spelled.len() == 1 && pattern.literals.iter().all(|l| l.is_empty());
                        let on = if bare_name {
                            spelled[0].clone()
                        } else {
                            let mut parts = Vec::new();
                            for (i, column) in spelled.iter().enumerate() {
                                if !pattern.literals[i].is_empty() {
                                    parts.push(self.text(&pattern.literals[i]));
                                }
                                parts.push(column.clone());
                            }
                            if let Some(tail) = pattern.literals.last() {
                                if !tail.is_empty() {
                                    parts.push(self.text(tail));
                                }
                            }
                            parts.join(" || ")
                        };
                        // Only a dialect that can work the value list out for
                        // itself gets here. `refuses` has already turned this
                        // sentence away for one that cannot, which is why this
                        // arm may assume rather than check.
                        debug_assert!(self.dynamic_pivot, "a dialect without a dynamic pivot refuses this sentence before it is rendered");
                        // **The columns come in the order of the values they
                        // are named from** (2026-12-06): a number as a
                        // number, so `wk1, wk2, wk10`. A pivot left to find
                        // its own values sorts the names as text, `wk1, wk10,
                        // wk2`, and does even for a bare number column, which
                        // a reader takes for a wrong sort. So the values are
                        // listed, read from the rows before the guard, and
                        // without a missing one, whose own message comes from
                        // the guard. dplyr's `names_sort` orders them so too.
                        //
                        // The name is in a pair of its own: DuckDB 2.0 reads
                        // `ON 'wk' || ... IN (...)` as one comparison, `IN`
                        // binding tighter than `||`, and refused to pivot on it.
                        let order: Vec<String> = labelled.iter().map(|w| format!("min({w})")).collect();
                        format!(
                                "SELECT * FROM (PIVOT {counted} ON ({on}) IN (SELECT {on} FROM {chain} WHERE {on} IS NOT NULL GROUP BY 1 ORDER BY {}) USING {aggregate} GROUP BY {}){}",
                                order.join(", "),
                                groups.join(", "),
                                closing(settled(&groups))
                            )
                    } else {
                        let cells: Vec<String> = giving
                            .iter()
                            .map(|made| {
                                let filter = format!(" FILTER (WHERE {})", belongs(&made.text));
                                let one = match value {
                                    // **`join_rows` takes the filter on its own
                                    // aggregates**, where the dialect says a
                                    // window goes: Spark joins an array, and a
                                    // `FILTER` after `array_join(...)` was a
                                    // syntax error, where it belongs to
                                    // `collect_list` inside it.
                                    Expr::Call { name: fname, args, .. }
                                        if !computed && !in_order && fname == "join_rows" =>
                                    {
                                        self.group_concat
                                            .replace("{value}", &self.expr(&guarded))
                                            .replace("{separator}", &args.get(1).map(|a| self.expr(a)).unwrap_or_default())
                                            .replace("{over}", &filter)
                                    }
                                    _ => format!("{aggregate}{filter}"),
                                };
                                let filled = match missing {
                                    Some(f) => format!("COALESCE({one}, {})", self.expr(f)),
                                    None => one,
                                };
                                format!("{filled} AS {}", self.name(&made.text))
                            })
                            .collect();
                        format!(
                            "SELECT {}, {} FROM {counted} GROUP BY {}{}",
                            groups.join(", "),
                            cells.join(", "),
                            groups.join(", "),
                            closing(settled(&groups))
                        )
                    }
                }

                Step::Join {
                    other,
                    by,
                    unmatched,
                    ..
                } => {
                    // **A partner named in parts is joined under a name of its
                    // own.** Its columns are reached through the table's name,
                    // and DuckDB's parser will not read a star qualified by a
                    // name in parts, `"shop"."products".*`, so the join that a
                    // dotted name was documented to allow failed to parse.
                    // `partner` is one word inside this step, which is all the
                    // references need. A plain name keeps its own, so every
                    // other join reads as it always has.
                    let named = self.table(&other.text);
                    let (joined, right) = if other.text.contains('.') {
                        (format!("{named} AS partner"), "partner".to_string())
                    } else {
                        (named.clone(), named)
                    };
                    let on: Vec<String> = by
                        .iter()
                        .map(|k| {
                            format!(
                                "{from}.{} = {right}.{}",
                                self.name(&k.this.text),
                                self.name(&k.other.text)
                            )
                        })
                        .collect();
                    // **What is dropped is the other table's name for the key**,
                    // which is the same column it always was: for a same-named
                    // key the two halves are one word, and for a pair the value
                    // is already here under this table's name.
                    let mut dropped: Vec<String> =
                        by.iter().map(|k| self.name(&k.other.text)).collect();
                    // A table that has come in before is numbered once, and its places are told apart
                    // from those it brought then by a name of their own.
                    let again = super::number_in(&other.text).filter(|_| super::comes_again(plan, i)).map(|held| self.name(&held));
                    dropped.extend(again.clone());
                    let kind = match unmatched {
                        Unmatched::This => "LEFT JOIN",
                        Unmatched::None => "JOIN",
                        Unmatched::Both => "FULL JOIN",
                    };

                    // **A full join has to coalesce the key, and this is where
                    // the obvious query is silently wrong.** Taking the key from
                    // this table's side works for every row that this table has.
                    // A row that exists only in the other table has no left side
                    // at all, so the key comes back empty while the value is
                    // sitting in the other table untouched. The column that says
                    // which rows correspond is the one column that must never be
                    // empty in the answer.
                    //
                    // The other two kinds cannot hit it: `LEFT JOIN` keeps every
                    // row of this table and `JOIN` keeps only matches, so in
                    // both the left key is always there.
                    let left_side = if *unmatched == Unmatched::Both {
                        entering[i]
                            .columns
                            .iter()
                            .map(|(column, _)| {
                                let quoted = self.name(column);
                                // The pair is coalesced across its two names,
                                // and keeps this table's. A row that exists only
                                // in `customers` still answers with its `id`,
                                // under the name `customer_id` the rest of the
                                // sentence is written in.
                                match by.iter().find(|k| &k.this.text == column) {
                                    Some(key) => format!(
                                        "COALESCE({from}.{quoted}, {right}.{}) AS {quoted}",
                                        self.name(&key.other.text)
                                    ),
                                    None => format!("{from}.{quoted}"),
                                }
                            })
                            .collect::<Vec<_>>()
                            .join(", ")
                    } else {
                        format!("{from}.*")
                    };

                    // The sort's keys are this table's, and the other can have the key it is
                    // joined by under the same name.
                    let own: Vec<String> = entering[i].columns.iter().map(|(column, _)| self.name(column)).collect();
                    // Numbered as they stand, where the order they are in is said by columns that a
                    // row of the other table alone does not have.
                    let numbered = self.numbered_where_they_stand(plan, entering, i);
                    let left_side = numbered.iter().fold(left_side, |side, (name, _)| format!("{side}, {from}.{name}"));
                    let left = numbered.map_or(from.clone(), |(name, number)| format!("(SELECT *, {number} AS {name} FROM {from}) {from}"));
                    let of_table = |(name, of): &(String, super::Rows)| (*of == super::Rows::Table).then(|| self.name(name));
                    let begun = super::places_begun(i).iter().find_map(of_table);
                    let brought = again.zip(begun).map_or_else(String::new, |(held, name)| format!(", {right}.{held} AS {name}"));
                    format!(
                        "SELECT {left_side}, {right}.* {} ({}){brought} FROM {left} {kind} {joined} ON {}{}",
                        self.exclude,
                        dropped.join(", "),
                        on.join(" AND "),
                        self.said_again(super::joined_in_order(plan, entering, i), &from, &own)
                    )
                }
                Step::Take { count, by, last, ties, .. } => {
                    let rank = super::fresh(RANK, &entering[i].names());
                    // The order the caller asked for, and the same order walked
                    // backwards. `take_last` is `take` over the second one, with
                    // the first restored afterwards so the answer still reads
                    // the way the `sort` said it should.
                    let written = |keys: &[SortKey], missing_first: bool, flip: bool| {
                        keys.iter()
                            .map(|k| {
                                let down = if flip { !k.descending } else { k.descending };
                                // **Reading from the far end moves the absent
                                // rows with everything else.** `take_last` is
                                // `take` over a reversed order, and a reversal
                                // that left the missing values where they were
                                // would take a different set from the one the
                                // sort put at that end.
                                let absent = k.missing_first.unwrap_or(missing_first) != flip;
                                window_key(&self.name(&k.column.text), down, absent)
                            })
                            .collect::<Vec<_>>()
                            .join(", ")
                    };
                    // **Ties in the restored order are broken by the groups,
                    // then by every other column**, which is the rule
                    // `summarize` and `drop_duplicates` already follow. The
                    // sort's keys alone left two rows that tie on them in
                    // whatever order the window handed back, and that changed
                    // between runs: `take 1 by [product]`, where Widget and
                    // Doohickey both kept a 200, listed them either way round,
                    // and one page's tabs disagreed. This orders what was kept;
                    // which of two rows tied at a group's cut is kept is still
                    // the engine's, as it is for `take` without `by`, and
                    // `with ties` is the word that keeps both.
                    //
                    // **Each column is asked about once** (2026-12-06): the
                    // list was searched for every column, so the query took
                    // the square of the table's width to write, 2.9 seconds
                    // for a grouped `take` over 60,000 columns.
                    //
                    // **Rows the `sort` numbered go back by their number**, as
                    // every other step reads them.
                    let apart = !super::still_settled(plan, entering, i).is_empty();
                    let place = super::host_number(i).filter(|_| apart);
                    let settles = numbered.settles(i) || apart;
                    let restored = |sorted: &[SortKey], absent: bool| {
                        if settles {
                            return written(sorted, absent, false);
                        }
                        let keyed: std::collections::HashSet<&str> =
                            sorted.iter().map(|k| k.column.text.as_str()).collect();
                        let mut seen: std::collections::HashSet<&str> =
                            by.iter().map(|n| n.text.as_str()).collect();
                        let mut names: Vec<String> =
                            by.iter().map(|n| self.name(&n.text)).collect();
                        for (column, _) in &entering[i].columns {
                            if !keyed.contains(column.as_str()) && seen.insert(column.as_str()) {
                                names.push(self.name(column));
                            }
                        }
                        let keys = written(sorted, absent, false);
                        if names.is_empty() {
                            keys
                        } else {
                            format!("{keys}, {}", settled(&names))
                        }
                    };
                    if *ties {
                        // **`with ties` is one query shape for both the grouped
                        // and ungrouped cases**, because `LIMIT` cannot express
                        // it at all: the count is not known until the rows are
                        // ranked. `RANK` is the whole of it — it gives tied rows
                        // the same place and skips the next, so `rank <= n`
                        // keeps every row level with the last one taken.
                        // `ROW_NUMBER` is what the untied case uses and is
                        // exactly the wrong function here, since it breaks ties
                        // arbitrarily and silently.
                        let (sorted, absent) = sorted.expect("ties are only reached after a sort");
                        // Level on the reader's own keys, which no two rows
                        // are once the number is among them.
                        let level = &sorted[..sorted.len() - numbered.numbers(plan, entering, i).len()];
                        let keys = written(level, absent, *last);
                        let restore = restored(sorted, absent);
                        let partition = if by.is_empty() {
                            String::new()
                        } else {
                            let groups: Vec<String> =
                                by.iter().map(|n| self.name(&n.text)).collect();
                            format!("PARTITION BY {} ", groups.join(", "))
                        };
                        format!(
                            "SELECT {} FROM (SELECT *, RANK() OVER ({partition}ORDER BY {keys}) AS {rank} FROM {from}) WHERE {rank} <= {count}{}",
                            all_but(&[self.name(&rank)]),
                            closing(restore),
                            rank = self.name(&rank)
                        )
                    } else if by.is_empty() {
                        if *last {
                            let (keys, absent) = sorted.expect("take_last is only reached after a sort");
                            // Restored with the same tiebreak the grouped and
                            // tied shapes use. The sort's keys alone left two
                            // rows tied at the far end in each engine's order:
                            // two missing revenues came back one way round on
                            // DuckDB and the other on Spark. Found 2026-10-01
                            // on the parity fixture with holes.
                            format!(
                                "SELECT {} FROM (SELECT * FROM {from} ORDER BY {} LIMIT {count}){}",
                                all_but(&[]),
                                written(keys, absent, true),
                                closing(restored(keys, absent))
                            )
                        } else {
                        format!("SELECT * FROM {from} LIMIT {count}")
                        }
                    } else {
                        // **The window carries the sort's own keys**, rather than
                        // trusting the engine to number rows in the order they
                        // arrived. DuckDB does happen to, and SQL promises
                        // nothing about it, which is the difference between a
                        // query that works and a query that works here. The
                        // checker has already refused this without a sort before
                        // it, so there is always something to find.
                        let (sorted, absent) = sorted.expect("a grouped take is only reached after a sort");
                        // Numbering from the far end is the same window counting
                        // the other way, which is why this needs no second query
                        // shape. The `ORDER BY` at the end is always the order
                        // the caller asked for.
                        let keys = written(sorted, absent, *last);
                        let restore = restored(sorted, absent);
                        let groups: Vec<String> = by.iter().map(|n| self.name(&n.text)).collect();
                        match place.filter(|_| (1..=BEST).contains(count)) {
                            // **Where the host numbered the rows, their places are taken and
                            // then the rows** (2026-12-26). A window sorts every group whole to
                            // keep two rows of each. The least two of a group are found by going
                            // through it once: 9 ms where the window took 50, on a million rows in
                            // 260 groups.
                            //
                            // It wants one key, so the sort's are made into one.
                            Some(place) => {
                                let place = self.name(&place);
                                let best = if *last { "arg_max" } else { "arg_min" };
                                let key = self.sort_key(sorted, absent);
                                let taken = if *count == 1 {
                                    format!("{best}({place}, {key})")
                                } else {
                                    format!("unnest({best}({place}, {key}, {count}))")
                                };
                                format!(
                                    "SELECT {} FROM {from} WHERE {place} IN (SELECT {taken} FROM {from} GROUP BY {}){}",
                                    all_but(&[]),
                                    groups.join(", "),
                                    closing(restore)
                                )
                            }
                            // **The order the sort established has to survive the
                            // window.** Filtering on the row number is a `WHERE`,
                            // and a `WHERE` promises nothing about what order the
                            // rows come out in, so without repeating the keys the
                            // groups come back in whatever order the engine chose.
                            // The parity harness caught exactly that: R and Python
                            // ran this sentence and returned the same two rows the
                            // other way round.
                            None => format!(
                                "SELECT {} FROM (SELECT *, ROW_NUMBER() OVER (PARTITION BY {} ORDER BY {keys}) AS {rank} FROM {from}) WHERE {rank} <= {count}{}",
                                all_but(&[self.name(&rank)]),
                                groups.join(", "),
                                closing(restore),
                                rank = self.name(&rank)
                            ),
                        }
                    }
                }
            };
            if nested {
                parts.clear();
            }
            from = format!("{step}{}", i + 1);
            parts.push(format!("{from} AS ({body})"));
        }
        super::writing(plan, entering, None);
        super::exact::reading(None, false);

        let answered = self.exactly.map_or_else(Vec::new, |_| super::exact::answered(plan));
        super::wide::writing(false);
        format!("WITH {}\n{}", parts.join(",\n     "), self.read_exactly(&from, &answered, &[]))
    }

    /// The keys of a `sort` made into one, which orders as they do, each with its missing values
    /// where they belong. DuckDB's own.
    fn sort_key(&self, keys: &[SortKey], missing_first: bool) -> String {
        // A row's place is a key as it stands.
        if let [only] = keys {
            if !only.descending && super::is_the_place(&only.column.text) {
                return self.name(&only.column.text);
            }
        }
        let keys: Vec<String> = keys
            .iter()
            .map(|k| {
                let way = if k.descending { "DESC" } else { "ASC" };
                let absent = if k.missing_first.unwrap_or(missing_first) { "FIRST" } else { "LAST" };
                format!("{}, '{way} NULLS {absent}'", self.name(&k.column.text))
            })
            .collect();
        format!("create_sort_key({})", keys.join(", "))
    }

    /// The value in the first or the last row of an order in which no two rows tie, found in one pass.
    /// DuckDB's own.
    fn at_an_end(&self, name: &str, args: &[Expr], keys: &[SortKey], missing_first: bool) -> String {
        let best = if name == "first" { "arg_min_null" } else { "arg_max_null" };
        let value = args.first().map(|a| self.expr(a)).unwrap_or_default();
        format!("{best}({value}, {})", self.sort_key(keys, missing_first))
    }

    /// The column that numbers the rows the step at `i` is handed, as they stand, and what numbers
    /// them. `None` where it does not.
    fn numbered_where_they_stand(&self, plan: &Plan, entering: &[Schema], i: usize) -> Option<(String, String)> {
        let (name, _) = super::places_begun(i).into_iter().find(|(_, of)| *of == super::Rows::Handed)?;
        let (keys, missing_first) = super::stood(plan, entering, i, i, None)?;
        let keys: Vec<String> =
            keys.iter().map(|k| window_key(&self.name(&k.column.text), k.descending, k.missing_first.unwrap_or(missing_first))).collect();
        let order = if keys.is_empty() { String::new() } else { format!("ORDER BY {}", keys.join(", ")) };
        Some((self.name(&name), format!("ROW_NUMBER() OVER ({order})")))
    }

    /// The places of the rows the step at `i` is handed and of those it adds, as the two halves of a
    /// `UNION ALL` hold them after their other columns. **Each row has those of its own half and none
    /// in the other's**, so in the order of the places one half stands behind the other.
    fn places_apart(&self, plan: &Plan, entering: &[Schema], i: usize) -> (String, String) {
        let (mut handed, mut added) = (String::new(), String::new());
        let begun = super::places_begun(i);
        let mut hold = |name: &str, first: String, second: String| {
            let held = |value: String| if value == name { format!(", {name}") } else { format!(", {value} AS {name}") };
            handed += &held(first);
            added += &held(second);
        };
        let none = || "NULL".to_string();
        for name in super::host_places(i + 1) {
            let (own, of) = (self.name(&name), begun.iter().find(|(begun, _)| *begun == name).map(|(_, of)| *of));
            match (of, &plan.steps[i]) {
                (None, _) => hold(&own, own.clone(), none()),
                (Some(super::Rows::Handed), _) => {
                    let number = self.numbered_where_they_stand(plan, entering, i).map_or_else(none, |(_, number)| number);
                    hold(&own, number, none())
                }
                (Some(super::Rows::Table), Step::AddRows { other, .. }) => {
                    hold(&own, none(), super::number_in(&other.text).map_or(own.clone(), |held| self.name(&held)))
                }
                // The combinations in the order of the columns they are made of, each group's together.
                (Some(super::Rows::Added), Step::AddCombinations { names, by, .. }) => {
                    let keys: Vec<String> = by
                        .iter()
                        .map(|n| format!("{GRID}0.{}", self.name(&n.text)))
                        .chain(names.iter().enumerate().map(|(k, n)| format!("{GRID}{k}.{}", self.name(&n.text))))
                        .collect();
                    hold(&own, none(), format!("ROW_NUMBER() OVER (ORDER BY {})", settled(&keys)))
                }
                (Some(super::Rows::Added | super::Rows::Table), _) => {}
            }
        }
        (handed, added)
    }

    /// The order a step that moved its rows puts them back in, as the clause
    /// that ends its query. A column in `remade` is one the step writes over,
    /// so it is named with `from`, the step it was read from.
    fn said_again(&self, standing: Option<(Vec<SortKey>, bool)>, from: &str, remade: &[String]) -> String {
        let Some((keys, missing_first)) = standing.filter(|(keys, _)| !keys.is_empty()) else {
            return String::new();
        };
        let written: Vec<String> = keys
            .iter()
            .map(|k| {
                let mut key = self.name(&k.column.text);
                if remade.contains(&key) {
                    key = format!("{from}.{key}");
                }
                window_key(&key, k.descending, k.missing_first.unwrap_or(missing_first))
            })
            .collect();
        format!(" ORDER BY {}", written.join(", "))
    }

    /// An identifier, quoted so that a column called `select` or `순서` is a column.
    /// Text holding a date and perhaps a time, rewritten year first: `1/2/2026
    /// 3:04pm` as `2026-1-2 3:04 pm`. Text written any other way comes out as
    /// `--`, which nothing reads as a date.
    ///
    /// **The year has four digits**, since `1/2/24` does not say its century,
    /// and **the only time zone read is UTC**, which moves no clock.
    fn moment(&self, x: &str, order: Option<super::DateOrder>, with_time: bool) -> String {
        let (year, part) = ("([0-9]{4})", "([0-9]{1,2})");
        let (written, [y, m, d]) = match order {
            None => (format!("{year}[-/]{part}[-/]{part}"), [1, 2, 3]),
            Some(super::DateOrder::MonthFirst) => (format!("{part}[-/.]{part}[-/.]{year}"), [3, 1, 2]),
            Some(super::DateOrder::DayFirst) => (format!("{part}[-/.]{part}[-/.]{year}"), [3, 2, 1]),
        };
        let time = "(?:[ T]([0-9]{1,2}:[0-9]{2}(?::[0-9]{2}(?:[.][0-9]{1,6})?)?)[0-9]* ?([AaPp][Mm])?(?: ?(?:Z|UTC|[+]00(?::?00)?))?)?";
        let c = self.caught;
        let (kept, end) = if with_time { (format!(" {c}4 {c}5"), ")") } else { (String::new(), "") };
        let rewritten = format!("regexp_replace({x}, '^(?:{written}{time}|.*)$', '{c}{y}-{c}{m}-{c}{d}{kept}')");
        if end.is_empty() { rewritten } else { format!("trim({rewritten}{end}") }
    }

    /// The value `share` in a hundred fall at or below, over a group or a frame.
    fn percentile(&self, value: &str, share: Option<&Expr>) -> String {
        self.percentile.replace("{value}", value).replace("{share}", &super::out_of_one(share))
    }

    /// A text value, quoted so that an apostrophe is an apostrophe and a
    /// backslash is a backslash.
    fn text(&self, value: &str) -> String {
        let mut out = value.to_string();
        if self.escapes_backslash {
            out = out.replace('\\', "\\\\");
        }
        format!("'{}'", out.replace('\'', "''"))
    }

    /// A refusal the query raises as it runs, worded as every other refusal is.
    ///
    /// **It begins `illegal: ` because that is where a launcher finds it.** The
    /// driver wraps it in words of its own (`Invalid Input Error:` in Python;
    /// `Invalid Error:`, a context line and a pointer to a traceback in R, each
    /// changing with the driver's version), and both bindings show the reader
    /// the refusal from this word to the end of its line and nothing else. It
    /// was the one refusal in the corpus that read differently in the two
    /// languages.
    ///
    /// **Written in the reader's language** (2026-12-08, found by a review):
    /// the message travels inside the query, so it is respelled here or never,
    /// and `widen`'s three runtime refusals had shown the text form to a
    /// reader of R and of Python alike.
    fn refusal(&self, message: &str) -> String {
        self.text(&format!("illegal: {}", crate::respell::spoken(message)))
    }

    /// A conversion of text, refused in god's words on the first value that
    /// will not convert, with that value quoted between `before` and `after`.
    ///
    /// **The value is the row's, so which one is quoted can move with the
    /// rows' order**, as DuckDB's own message's did (ruled 2026-11-12): the
    /// words around it never move. A guard asked over the whole table, as
    /// `widen`'s are, would pin it, and cannot be written here: a conversion
    /// stands inside aggregates and windows, where another window may not.
    /// Forty characters of it are shown, and a missing value is never
    /// refused.
    ///
    /// **A line break in the value is shown as `\n`, and a carriage return as
    /// `\r`** (2026-12-09, found by a review). Both launchers show a refusal
    /// to the end of its line, since the driver writes lines of its own after
    /// it, so `"N/A\r\n"` cut the message at the value and lost what to write
    /// instead.
    ///
    /// **What to write instead is told by the look of the text** (2026-12-27), where `shapes` has one for it. `"43,20"` was told
    /// `digits_of(price)`, which runs and answers 4320, and `"-$45.00"` the same, which answers 45.
    fn converted(&self, x: &str, attempt: &str, cast: &str, before: &str, after: &str, looks: &[Look]) -> String {
        let told = |text: &str| self.text(&crate::respell::spoken(text));
        let each: Vec<String> = (if WHY.get() { looks } else { &[] })
            .iter()
            .map(|look| {
                let said = crate::respell::spoken(&look.said);
                let mut parts = said.splitn(look.put.len() + 1, "{}");
                let front = self.text(parts.next().unwrap_or_default());
                let said = parts.zip(&look.put).fold(front, |front, (behind, put)| format!("{front} || {put} || {}", self.text(behind)));
                format!("WHEN {} THEN {said}", look.asks)
            })
            .collect();
        format!(
            "CASE WHEN {x} IS NOT NULL AND {attempt} IS NULL THEN {raise}({said} || replace(replace(left({x}, 40), chr(10), {n}), chr(13), {r}) || {rest}) ELSE {cast} END",
            raise = self.raise,
            said = self.refusal(before),
            n = self.text("\\n"),
            r = self.text("\\r"),
            rest = if each.is_empty() { told(after) } else { format!("CASE {} ELSE {} END", each.join(" "), told(after)) },
        )
    }

    /// Whether a text has a part that looks so.
    fn looks(&self, x: &str, like: &str) -> String {
        format!("regexp_extract({x}, {}, 0) <> {}", self.text(like), self.text(""))
    }

    /// What is said of a text that `to_date` or `to_datetime` cannot read, by the look of it, with a line that reads it.
    ///
    /// **The pattern in the line is the one that the text is written in, which the query works out from the text** (2026-12-27).
    /// Every month's name was told `"%d-%b-%y"`, as Excel writes it. By that R reads `3-Dec-2026` as the third of December 2020,
    /// with no word, and `December 3, 2026` as no date at all.
    ///
    /// `written` is the text as it stands in the column. A long one has no looks: each is asked of the text itself, so a `to_date`
    /// inside a `to_date` would make a query of a hundred thousand letters.
    fn dates_by_their_look(&self, x: &str, written: &str, args: &[Expr], fname: &str, order: Option<super::DateOrder>, not_so: &str) -> Vec<Look> {
        use crate::habits::{dates_read_before, Beforehand};
        if x.len() > LONGEST_LOOKED_AT {
            return Vec::new();
        }
        let (with_time, of) = (fname != "to_date", super::god::expr(&args[0]));
        let given = match order {
            None => "",
            Some(super::DateOrder::MonthFirst) => ", \"month first\"",
            Some(super::DateOrder::DayFirst) => ", \"day first\"",
        };
        let python = crate::respell::language() == Some(crate::spelling::Language::Python);
        let mut told = Vec::new();
        // What the query puts in a line stands between quotes, and an end of a line would break it.
        let look = |like: &str, said: String, put: Option<String>| Look {
            asks: if put.is_some() { format!("{} AND NOT {}", self.looks(x, like), self.looks(written, "[\\x00-\\x1f]")) } else { self.looks(x, like) },
            said,
            put: put.into_iter().collect(),
        };
        let missing = |why: &str| format!("{not_so}. {why}: `{fname}(when({of} is not \"{{}}\", {of}, otherwise missing){given})`");
        told.push(self.no_digits(missing("If it means that there is no date, leave it missing"), written));
        // Where the pipeline made the column, or a name is not a plain one, there is no line.
        let read = |asks: String, why: &str, how: Beforehand, two_digits: bool, pattern: Option<String>, more: &str| {
            let holds = if pattern.is_some() { "{}" } else { "" };
            match dates_read_before(&args[0], holds, with_time, two_digits, how) {
                // R says nothing of a text that its pattern does not read (2026-12-28).
                Some(line) => {
                    let gone = if crate::respell::language() == Some(crate::spelling::Language::R) { ". R makes a text that is written another way `NA`" } else { "" };
                    Look { asks, said: format!("{not_so}. {why} the column before the pipeline: `{line}`{gone}{more}"), put: pattern.into_iter().collect() }
                }
                None => Look { asks, said: format!("{not_so}. {why} it before the pipeline"), put: Vec::new() },
            }
        };
        let of_marks = |text: &str, marks: &[&str]| self.pattern_of(text, marks, with_time);
        let four_digits: [&[&str]; 5] = [&["%d", "%b", "%Y"], &["%a", "%d", "%b", "%Y"], &["%b", "%d", "%Y"], &["%a", "%b", "%d", "%Y"], &["%Y", "%b", "%d"]];
        // `3rd December 2026`, whose letters no pattern has a mark for.
        let plain = format!("regexp_replace({x}, '([0-9])(st|nd|rd|th)', '{}1')", self.caught);
        let pattern = (!python).then(|| {
            let each: Vec<String> = four_digits[..4].iter().map(|marks| of_marks(&plain, marks)).map(|(asks, pattern)| format!("WHEN {asks} THEN {pattern}")).collect();
            format!("CASE {} ELSE {} END", each.join(" "), self.text("..."))
        });
        told.push(read(self.looks(x, "[0-9](st|nd|rd|th)([^A-Za-z]|$)"), "With no letters behind the day, read", Beforehand::NoEndings, false, pattern, ""));
        let why = "The month is a name, which no word here reads. Read";
        if !python {
            // R's `%b` and Julia's `u` read `Sep` and not `Sept`, and R gives a missing date with no error (2026-12-28).
            let short = format!("regexp_replace({x}, 'Sept([^A-Za-z]|$)', 'Sep{}1')", self.caught);
            let each: Vec<String> = [four_digits[0], four_digits[2]].iter().map(|marks| of_marks(&short, marks)).map(|(asks, pattern)| format!("WHEN {asks} THEN {pattern}")).collect();
            let pattern = format!("CASE {} ELSE {} END", each.join(" "), self.text("..."));
            told.push(read(self.looks(x, "Sept([^A-Za-z]|$)"), "The month is a name, and its short form is Sep. Read", Beforehand::ShortSeptember, false, Some(pattern), ""));
        }
        for marks in [&["%d", "%b", "%y"], &["%b", "%d", "%y"]] {
            let (asks, pattern) = of_marks(x, marks);
            told.push(read(asks, why, Beforehand::AsItIs, true, Some(pattern), ""));
        }
        let first = "It has no day. Read the first of each month from";
        let (asks, pattern) = of_marks(x, &["%b", "%y"]);
        told.push(read(asks, "It has no day. Where the number is the year, read the first of each month from", Beforehand::NoDay, true, Some(pattern), ""));
        if python {
            // A time behind the date is not always one that pandas finds by itself, and it stops at `03DEC2026:14:30:00`.
            for marks in four_digits.iter().step_by(if with_time { 1 } else { 2 }).take(if with_time { 5 } else { 2 }) {
                let (asks, pattern) = self.pattern_of(x, marks, true);
                told.push(read(format!("{asks} AND {}", self.looks(x, ":")), why, Beforehand::AsItIs, false, Some(pattern), ""));
            }
            // pandas reads a month's name with no pattern at all, and `Jan 2026` as the first of the month.
            told.push(read(self.looks(x, "[A-Za-z]{3,}[^A-Za-z]*[0-9]"), why, Beforehand::AsItIs, false, None, ""));
        } else {
            for marks in [&["%b", "%Y"], &["%Y", "%b"]] {
                let (asks, pattern) = of_marks(x, marks);
                told.push(read(asks, first, Beforehand::NoDay, false, Some(pattern), ""));
            }
            for marks in four_digits {
                let (asks, pattern) = of_marks(x, marks);
                told.push(read(asks, why, Beforehand::AsItIs, false, Some(pattern), ""));
            }
        }
        told.push(look("^[0-9]{1,2}[^0-9A-Za-z]*[A-Za-z]{3,}$", format!("{not_so}. It has no year. Add the year before the pipeline"), None));
        let day_first = ["%d", "%m", "%y"];
        let (marks, other) = match order {
            Some(super::DateOrder::MonthFirst) => (["%m", "%d", "%y"], String::new()),
            Some(super::DateOrder::DayFirst) => (day_first, String::new()),
            None => {
                let mark = crate::habits::date_marks;
                (day_first, format!(". Where the month comes first, `{}` goes before `{}`", mark("%m"), mark("%d")))
            }
        };
        let (asks, pattern) = of_marks(x, &marks);
        told.push(read(asks, "Where the year has two digits, read", Beforehand::AsItIs, true, Some(pattern), &other));
        let by = |how: String| format!("{not_so}. {how}");
        told.push(look("^[0-9]{4}$", by(format!("It has no month and no day. For the first day of each year: `{fname}(join_text({of}, \"-01-01\"))`")), None));
        told.push(look("^[0-9]{4}-[0-9]{1,2}$", by(format!("It has no day. For the first of each month: `{fname}(join_text({of}, \"-01\"))`")), None));
        told.push(look("^[0-9]{1,2}[-/.][0-9]{4}$", by(format!("It has no day. For the first of each month: `{fname}(join_text(\"01/\", {of}), \"day first\")`")), None));
        told.push(look(
            "^[0-9]{1,2}[-/.][0-9]{1,2}[.]?$",
            by(format!("It has no year. Add the year: `{fname}(join_text({of}, \"/2026\"), \"day first\")`, or `\"month first\"`")),
            None,
        ));
        // `Q4 2026` and `2026-Q4`, by the first day of the quarter.
        for (like, year, number) in [
            ("^[Qq][1-4][^0-9A-Za-z]*[0-9]{4}$", "last_characters", format!("first_characters({of}, 2)")),
            ("^[0-9]{4}[^0-9A-Za-z]*[Qq][1-4]$", "first_characters", format!("last_characters({of}, 1)")),
        ] {
            let line = format!("{fname}(join_text({year}({of}, 4), \"-\", to_text(3 * digits_of({number}) - 2), \"-01\"))");
            told.push(look(like, by(format!("It is a quarter. For the first day of each: `{line}`")), None));
        }
        told.push(look("^[0-9]{4}[^0-9A-Za-z]*[Ww][0-9]{1,2}", by("It is a week, which no word here reads. Make it a column of dates before the pipeline".to_string()), None));
        told.push(look("^[0-9]{4}[.][0-9]{1,2}[.][0-9]{1,2}", by(format!("With a `-` between its parts: `{fname}(replace_text({of}, \".\", \"-\"))`")), None));
        if !with_time {
            let parts = format!("to_date(join_text(first_characters({of}, 4), \"-\", characters_from({of}, 5, 2), \"-\", characters_from({of}, 7, 2)))");
            told.push(look("^[0-9]{8}$", by(format!("With nothing between its parts, each is found by its place: `{parts}`")), None));
            let counted = format!("days_after(to_date(\"1899-12-30\"), to_number({of}))");
            told.push(look("^[0-9]{5}$", by(format!("If it is Excel's number for a day: `{counted}`")), None));
        }
        // `2026-02-30`, and `15/01/2026` where the month was said to come first.
        let no_such = missing("There is no such date. To leave it missing");
        let year_first = "^[0-9]{4}[-/][0-9]{1,2}[-/][0-9]{1,2}$";
        if order.is_none() {
            told.push(look(year_first, no_such, Some(written.to_string())));
        } else {
            let (turned, said) = match order {
                Some(super::DateOrder::MonthFirst) => ("^(1[3-9]|[2-9][0-9])[-/.](0?[1-9]|1[0-2])[-/.][0-9]{4}", "day first"),
                _ => ("^(0?[1-9]|1[0-2])[-/.](1[3-9]|[2-9][0-9])[-/.][0-9]{4}", "month first"),
            };
            told.push(look(turned, by(format!("It has no such month. Where it is the other way round: `{fname}({of}, \"{said}\")`")), None));
            told.push(look("^[0-9]{1,2}[-/.][0-9]{1,2}[-/.][0-9]{4}$", no_such, Some(written.to_string())));
            told.push(look(year_first, by(format!("It is written year first, as `{fname}({of})` reads it")), None));
        }
        told
    }

    /// A text with no digit in it, `n/a`, `-` or nothing at all, put in the line that leaves it missing (2026-12-27). One that would
    /// not stand in a text of the reader's language as it is has no line.
    fn no_digits(&self, said: String, written: &str) -> Look {
        // Julia puts the value of a name in the place of a `$` and what follows it.
        let and = if crate::respell::language() == Some(crate::spelling::Language::Julia) { "$" } else { "" };
        Look { asks: format!("NOT {}", self.looks(written, &format!("[0-9\"{and}`\\\\\\x00-\\x1f]"))), said, put: vec![written.to_string()] }
    }

    /// The pattern that a date is written in, `%a, %d %b %Y` for `Thu, 3 Dec 2026`, as the query works it out from the text: `marks` in
    /// their order, with what stands between them in the text. In front of it, the question whether the text looks so.
    fn pattern_of(&self, x: &str, marks: &[&str], with_time: bool) -> (String, String) {
        use crate::habits::date_marks;
        use crate::spelling::Language;
        let c = self.caught;
        let (mut like, mut put) = ("^".to_string(), String::new());
        for (i, mark) in marks.iter().enumerate() {
            if i > 0 {
                let numbers = !matches!(*mark, "%b") && marks[i - 1] != "%b" || marks[i - 1] == "%a";
                like += if numbers { "([^0-9A-Za-z]+)" } else { "((?: of |[^0-9A-Za-z])*)" };
                put += &format!("{c}{i}");
            }
            like += match *mark {
                "%Y" => "[0-9]{4}",
                "%y" => "[0-9]{2}",
                "%b" => "[A-Za-z]{3,}",
                "%a" => "[A-Za-z]{2,}",
                _ => "[0-9]{1,2}",
            };
            put += &date_marks(mark);
        }
        // Something stands between a date and its time, or `03DEC2026:14:30` is read as the year 20.
        like += "(?:([^0-9A-Za-z]+)(?:[0-9]{1,2}:.*)?)?$";
        let mut pattern = format!("regexp_replace({x}, '{like}', '{put}{}')", if with_time { format!("{c}{}", marks.len()) } else { String::new() });
        // R's `%b` and `%a` read a whole name too. pandas and Julia have another mark for it.
        let language = crate::respell::language();
        let mut whole = |short: &str, long: &str, asks: &str| {
            pattern = format!("replace({pattern}, {short}, CASE WHEN {} THEN {} ELSE {short} END)", self.looks(x, asks), self.text(long), short = self.text(short));
        };
        let weekday = marks[0] == "%a";
        if matches!(language, Some(Language::Julia | Language::Python)) && marks.contains(&"%b") {
            let month = if weekday { "^[A-Za-z]+[^A-Za-z]+(?:of )?[A-Za-z]{4,}" } else { "^[^A-Za-z]*(?:of )?[A-Za-z]{4,}" };
            whole(&date_marks("%b"), &date_marks("%B"), month);
            if weekday {
                whole(&date_marks("%a"), &date_marks("%A"), "^[A-Za-z]{4,}");
            }
        }
        if with_time {
            let when = |asks: &str, yes: &str, no: &str| format!("CASE WHEN {} THEN {} ELSE {} END", self.looks(x, asks), self.text(&date_marks(yes)), self.text(&date_marks(no)));
            // `3:04 pm` read by `%H` is four minutes past three in the night, with no word.
            pattern += &format!(
                " || CASE WHEN {} THEN {} || {} || {} || {} || {} ELSE {} END",
                self.looks(x, ":"),
                when("[0-9] ?[AaPp][Mm]", "%I:%M", "%H:%M"),
                when(":[0-9]+:", ":%S", ""),
                when("[0-9] [AaPp][Mm]", " ", ""),
                when("[0-9] ?[AaPp][Mm]", "%p", ""),
                // `03/Dec/2026:14:30:00 +0000`, as a web server writes it. Julia's dates have no mark for a zone.
                if language == Some(Language::Julia) { self.text("") } else { when("[0-9] [+-][0-9]{4}$", " %z", "") },
                self.text(""),
            );
        }
        (self.looks(x, &like), pattern)
    }

    fn name(&self, text: &str) -> String {
        // Doubling the quote is how both dialects escape one inside an
        // identifier, so the rule is shared and only the character moves.
        let q = self.quote;
        format!("{q}{}{q}", text.replace(q, &format!("{q}{q}")))
    }

    /// A table's name, whose parts are quoted one at a time.
    ///
    /// **Quoting the whole of `main.sales.orders` names one table whose name
    /// contains dots**, which is not a table any catalog has. The query parses,
    /// and it fails looking for something that was never there, so this is a
    /// mistake that reads correctly and cannot work. Each part is an identifier
    /// of its own and is quoted as one.
    ///
    /// A column is *not* run through this and must not be: what is inside `[ ]`
    /// is a name exactly as written, so a column really can be called `a.b`, and
    /// splitting one would break it.
    fn table(&self, text: &str) -> String {
        if let Some(name) = super::exact::read_as(text) {
            return name;
        }
        text.split('.')
            .map(|part| self.name(part))
            .collect::<Vec<_>>()
            .join(".")
    }

    /// A whole table, with every text in it read in a way that no database is
    /// handed, so what a step asks about one is asked here. `table` is as it
    /// goes in the query. `wider` is every column it has, each with whether it is
    /// read as a 64-bit number ([`super::wide`]).
    fn read_exactly(&self, table: &str, columns: &[String], wider: &[(String, bool)]) -> String {
        let text = |c: &String| format!("{} AS {}", self.exact_text(&self.name(c)), self.name(c));
        let wide = |c: &String| format!("CAST({} AS BIGINT) AS {}", self.name(c), self.name(c));
        let casts = wider.iter().any(|(_, cast)| *cast);
        if casts && self.counts_in_32 {
            // Spark has no `REPLACE`, so every column is named, in its place.
            let read: Vec<String> = wider.iter().map(|(c, cast)| if *cast { wide(c) } else { self.name(c) }).collect();
            return format!("SELECT {} FROM {table}", read.join(", "));
        }
        let read: Vec<String> =
            columns.iter().map(text).chain(wider.iter().filter(|(_, cast)| *cast).map(|(c, _)| wide(c))).collect();
        if read.is_empty() {
            return format!("SELECT * FROM {table}");
        }
        format!("SELECT * REPLACE ({}) FROM {table}", read.join(", "))
    }

    fn exact_text(&self, value: &str) -> String {
        self.exactly.map_or_else(|| value.to_string(), |held| held.replace("{}", value))
    }

    /// A `CASE`, and where one of its answers is a written text over a database
    /// that compares loosely, one that database is not handed. It takes a
    /// `CASE` over a number, and then `when([x] > 3, "West", otherwise "west")
    /// is "west"` is a question it answers with every row.
    fn chosen<'a>(&self, case: String, mut answers: impl Iterator<Item = &'a Expr>) -> String {
        if super::exact::is_reading() && answers.any(|a| matches!(a, Expr::Text { .. })) {
            self.exact_text(&case)
        } else {
            case
        }
    }

    fn expr(&self, e: &Expr) -> String {
        self.expr_over(e, Over::default())
    }

    fn expr_over(&self, e: &Expr, over: Over) -> String {
        let written = self.written(e, over);
        if self.counts_in_32 && super::wide::is_writing() && super::wide::is_a_count(e) {
            format!("CAST({written} AS BIGINT)")
        } else {
            written
        }
    }

    /// The first of the values an answer is made of. **A number the sentence
    /// wrote is 32 bits to an engine**, so in a wide query, where every one of
    /// `all` is such a number, one is cast and the rest follow it. Beside a
    /// column it takes the column's kind and is left alone: a cast there would
    /// cost Spark a decimal's last places.
    fn first_of(&self, all: &[&Expr], over: Over) -> String {
        let written = self.expr_over(all[0], over);
        let whole = |e: &&Expr| matches!(e, Expr::Whole { .. });
        let numbers = all.iter().any(whole) && all.iter().all(|e| whole(e) || matches!(e, Expr::Missing { .. }));
        if numbers && super::wide::is_writing() { format!("CAST({written} AS BIGINT)") } else { written }
    }

    fn written(&self, e: &Expr, over: Over) -> String {
        match e {
            Expr::Column(n) => self.name(&n.text),
            Expr::Text { value, .. } => self.text(value),
            Expr::Whole { value, .. } => value.to_string(),
            Expr::Decimal { value, .. } => format_decimal(*value),
            Expr::Truth { value, .. } => if *value { "TRUE" } else { "FALSE" }.to_string(),
            Expr::Missing { .. } => "NULL".to_string(),

            Expr::Arithmetic {
                op, left, right, ..
            } => {
                let first = self.first_of(&[left, right], over);
                let right = match op {
                    Arith::Divide => divided_by(right, self.expr_over(right, over)),
                    _ => self.expr_over(right, over),
                };
                format!("({first} {op} {right})")
            }
            Expr::Compare {
                op, left, right, ..
            } => {
                let symbol = match op {
                    Compare::Is => "=",
                    Compare::IsNot => "<>",
                    Compare::Less => "<",
                    Compare::LessOrEqual => "<=",
                    Compare::Greater => ">",
                    Compare::GreaterOrEqual => ">=",
                };
                format!(
                    "({} {symbol} {})",
                    self.expr_over(left, over),
                    self.expr_over(right, over)
                )
            }
            Expr::Logic {
                op, left, right, ..
            } => {
                let word = match op {
                    Logic::And => "AND",
                    Logic::Or => "OR",
                };
                format!(
                    "({} {word} {})",
                    self.expr_over(left, over),
                    self.expr_over(right, over)
                )
            }
            Expr::Not { inner, .. } => format!("(NOT {})", self.expr_over(inner, over)),
            Expr::In {
                left, set, negated, ..
            } => {
                let values: Vec<String> = set.iter().map(|v| self.expr_over(v, over)).collect();
                format!(
                    "({} {}IN ({}))",
                    self.expr_over(left, over),
                    if *negated { "NOT " } else { "" },
                    values.join(", ")
                )
            }
            Expr::IsMissing { inner, negated, .. } => {
                format!(
                    "({} IS {}NULL)",
                    self.expr_over(inner, over),
                    if *negated { "NOT " } else { "" }
                )
            }
            // `LIKE` rather than a dialect's `starts_with`, because it is the one
            // spelling every engine has. The value is escaped, so a `%` someone
            // typed is a percent sign and not "anything at all".
            Expr::TextTest {
                op, left, value, ..
            } => {
                let pattern = match value.as_ref() {
                    Expr::Text { value, .. } => {
                        let escaped = value
                            .replace('\\', "\\\\")
                            .replace('%', "\\%")
                            .replace('_', "\\_");
                        match op {
                            TextOp::Starts => self.text(&format!("{escaped}%")),
                            TextOp::Ends => self.text(&format!("%{escaped}")),
                            TextOp::Contains => self.text(&format!("%{escaped}%")),
                        }
                    }
                    // **A value read from a column is escaped as the query
                    // runs, the way written text is escaped here.** The
                    // checker takes text of any kind after the word, so a
                    // column, a function and a hole with its kind all arrive.
                    // This arm said "not reachable" and wrote the value as
                    // the pattern itself, with no `%`: `[a] starts with [b]` asked
                    // whether `a` matched `b` as a pattern, the same for all
                    // three words, so `Widget` did not start `Wid` and
                    // `W_dget` matched it. Every printer asked the test
                    // itself, and god's own answer was the one wrong (round
                    // 16). A hole stays a hole, through `replace` and `||`.
                    other => {
                        let escaped = format!(
                            "replace(replace(replace({}, {}, {}), {}, {}), {}, {})",
                            self.expr_over(other, over),
                            self.text("\\"),
                            self.text("\\\\"),
                            self.text("%"),
                            self.text("\\%"),
                            self.text("_"),
                            self.text("\\_")
                        );
                        match op {
                            TextOp::Starts => format!("({escaped} || {})", self.text("%")),
                            TextOp::Ends => format!("({} || {escaped})", self.text("%")),
                            TextOp::Contains => format!("({} || {escaped} || {})", self.text("%"), self.text("%")),
                        }
                    }
                };
                // The escape character goes through the same writer every other
                // text value does, because it *is* a text value: on an engine
                // where a backslash escapes, `'\'` is an unterminated string
                // rather than a backslash.
                format!(
                    "({} LIKE {pattern} ESCAPE {})",
                    self.expr_over(left, over),
                    self.text("\\")
                )
            }
            // Resolved away by the checker, which turns `pick where` into a list.
            // Resolved away by the checker, which expands `add where` into ordinary
            // values, one per matched column.
            Expr::ColumnValue { .. } => "NULL".to_string(),
            Expr::ColumnKind { .. } => "NULL".to_string(),
            // A conditional is `CASE WHEN` and always was; the grammar's word
            // for it is just the plain one. `ELSE` is left off where nothing was
            // said, which is exactly what makes an unmatched row missing.
            Expr::When {
                arms, otherwise, ..
            } => {
                let mut out = String::from("CASE");
                let answers: Vec<&Expr> = arms.iter().map(|(_, value)| value).chain(otherwise.as_deref()).collect();
                for (k, (test, value)) in arms.iter().enumerate() {
                    out.push_str(&format!(
                        " WHEN {} THEN {}",
                        self.expr_over(test, over),
                        if k == 0 { self.first_of(&answers, over) } else { self.expr_over(value, over) }
                    ));
                }
                if let Some(fallback) = otherwise {
                    out.push_str(&format!(" ELSE {}", self.expr_over(fallback, over)));
                }
                out.push_str(" END");
                self.chosen(out, arms.iter().map(|(_, value)| value).chain(otherwise.as_deref()))
            }
            Expr::ColumnName { .. } => "NULL".to_string(),
            // Expanded by the checker before any backend runs; written out
            // rather than panicking so a drawing of an unchecked sentence has
            // something to show.
            Expr::Quantified { every, .. } => format!(
                "/* {} of the matched columns */",
                if *every { "every" } else { "any" }
            ),
            // **A windowed call writes its own `OVER` too**, and it is here
            // rather than in `call` because `call` renders an expression
            // without knowing where it stands. All three take the order the
            // rows are already in, which the checker has refused to leave
            // unsaid.
            Expr::Call { name, args, .. }
                if matches!(
                    name.as_str(),
                    "running_total" | "previous" | "following" | "latest"
                ) =>
            {
                let mut clauses = Vec::new();
                if !over.partition.is_empty() {
                    let groups: Vec<String> =
                        over.partition.iter().map(|n| self.name(&n.text)).collect();
                    clauses.push(format!("PARTITION BY {}", groups.join(", ")));
                }
                let ordering: Vec<String> = over
                    .order
                    .unwrap_or_default()
                    .iter()
                    .map(|k| {
                        window_key(
                            &self.name(&k.column.text),
                            k.descending,
                            k.missing_first.unwrap_or(over.missing_first),
                        )
                    })
                    .collect();
                if !ordering.is_empty() {
                    clauses.push(format!("ORDER BY {}", ordering.join(", ")));
                }
                let inner = self.expr_over(&args[0], Over::default());
                match name.as_str() {
                    // **The frame is written out.** A `SUM` with an `ORDER BY`
                    // and no frame defaults to `RANGE`, which ties rows sharing
                    // a sort key together and gives them all the same total.
                    // That is a running total that stalls on a tie, and it is
                    // the sort of thing that looks right on a fixture where the
                    // keys happen to be distinct.
                    //
                    // **A row whose value is missing has no running total**,
                    // ruled 2026-10-01 in spec §4.7: the hole adds nothing to
                    // the rows after it, and its own row answers missing rather
                    // than repeating the row above as if it had added 0.
                    "running_total" => format!(
                        "CASE WHEN {inner} IS NULL THEN NULL ELSE sum({inner}) OVER ({} ROWS BETWEEN UNBOUNDED PRECEDING AND CURRENT ROW) END",
                        clauses.join(" ")
                    ),
                    // **How far is written out only when it was asked for.**
                    // `lag(x)` and `lag(x, 1)` mean the same thing to both
                    // dialects, and the shorter one is what a reader of the
                    // sentence wrote.
                    // **The frame is written out here too, and for a sharper
                    // reason than `running_total`'s.** `last_value` with an
                    // `ORDER BY` and no frame defaults to `RANGE ... CURRENT
                    // ROW`, which on a tie hands every tied row the last value
                    // of the whole tie rather than its own — and with the
                    // default frame some engines look at the entire partition,
                    // so a hole would be filled from *below*. Naming the frame
                    // is what makes this fill downward and only downward.
                    "latest" => format!(
                        "{} OVER ({} ROWS BETWEEN UNBOUNDED PRECEDING AND CURRENT ROW)",
                        self.last_present.replace("{}", &inner),
                        clauses.join(" ")
                    ),
                    "previous" => {
                        format!("lag({inner}{}) OVER ({})", super::step(args), clauses.join(" "))
                    }
                    _ => format!("lead({inner}{}) OVER ({})", super::step(args), clauses.join(" ")),
                }
            }

            // The lookup table is what `CASE` always was in SQL: the pairs
            // become `WHEN subject = from THEN to`, and the required
            // `otherwise` is the `ELSE`, so unlike the conditional this one
            // never renders without it.
            Expr::Lookup { subject, pairs, otherwise, .. } => {
                let subj = self.expr_over(subject, over);
                let mut out = String::from("CASE");
                let answers: Vec<&Expr> = pairs.iter().map(|(_, to)| to).chain([&**otherwise]).collect();
                for (k, (from, to)) in pairs.iter().enumerate() {
                    out.push_str(&format!(
                        " WHEN {subj} = {} THEN {}",
                        self.expr_over(from, over),
                        if k == 0 { self.first_of(&answers, over) } else { self.expr_over(to, over) }
                    ));
                }
                out.push_str(&format!(" ELSE {} END", self.expr_over(otherwise, over)));
                self.chosen(out, pairs.iter().map(|(_, to)| to).chain([otherwise.as_ref()]))
            }

            // Both engines pass over a hole in `greatest` and `least`, and
            // Spark's takes two values or more.
            Expr::AcrossRow { agg, parts, span, .. } => match (agg.as_str(), parts.as_slice()) {
                ("largest" | "smallest", [_, _, ..]) => {
                    let parts: Vec<String> = parts.iter().map(|p| self.expr_over(p, over)).collect();
                    let word = if agg == "largest" { "greatest" } else { "least" };
                    format!("{word}({})", parts.join(", "))
                }
                _ => self.expr_over(&super::across_the_row(agg, parts, *span), over),
            },

            // **The frame is the window and the guard is the meaning.** A
            // `ROWS BETWEEN n-1 PRECEDING AND CURRENT ROW` frame computes over
            // whatever rows it can reach, so at the top of the table SQL would
            // quietly answer a narrower question wearing the sentence's name —
            // six rows averaged where seven were asked for. The `CASE` counts
            // the values actually in frame and answers `missing` until all n
            // are present, which also settles a missing value *inside* a full
            // window the way pandas, polars, data.table and slider all settle
            // it: an average over a hole is not the average that was asked for.
            Expr::Rolling { agg, args, count, .. } => {
                let mut clauses = Vec::new();
                if !over.partition.is_empty() {
                    let groups: Vec<String> =
                        over.partition.iter().map(|n| self.name(&n.text)).collect();
                    clauses.push(format!("PARTITION BY {}", groups.join(", ")));
                }
                let ordering: Vec<String> = over
                    .order
                    .unwrap_or_default()
                    .iter()
                    .map(|k| {
                        window_key(
                            &self.name(&k.column.text),
                            k.descending,
                            k.missing_first.unwrap_or(over.missing_first),
                        )
                    })
                    .collect();
                if !ordering.is_empty() {
                    clauses.push(format!("ORDER BY {}", ordering.join(", ")));
                }
                let inner = self.expr_over(&args[0], Over::default());
                let n = match count.as_ref() {
                    Expr::Whole { value, .. } => *value,
                    _ => unreachable!("the checker admits only a written whole number"),
                };
                let call = match agg.as_str() {
                    "total" => format!("sum({inner})"),
                    "average" => format!("avg({inner})"),
                    "median" => self.median.replace("{}", &inner),
                    "percentile" => self.percentile(&inner, args.get(1)),
                    "smallest" => format!("min({inner})"),
                    "largest" => format!("max({inner})"),
                    "standard_deviation" => format!("stddev({inner})"),
                    other => unreachable!("`{other}` reached the SQL backend inside `rolling`"),
                };
                let frame = format!(
                    "{} ROWS BETWEEN {} PRECEDING AND CURRENT ROW",
                    clauses.join(" "),
                    n - 1
                );
                format!(
                    "CASE WHEN count({inner}) OVER ({frame}) = {n} THEN {call} OVER ({frame}) END"
                )
            }

            // **An aggregate under a grouping takes its own `OVER`, and it has
            // to be here rather than around the whole value.** `add [share] as
            // [revenue] / total([revenue]) by [product]` means the row's revenue
            // over the group's total, so the window belongs to `sum` alone.
            // Wrapping the finished expression instead produced
            // `("revenue" / sum("revenue")) OVER (...)`, which no engine parses,
            // and the checker had already accepted the sentence. Found by
            // writing the example in the book, which is what the book is for.
            //
            // `Over::default()` carries no partition, so a `summarize` reaches
            // this arm and gets a plain call, which is what collapsing a group
            // means.
            Expr::Call {
                name: fname, args, ..
            } => {
                if !vocabulary::is_aggregate(fname) {
                    return self.call_over(fname, args, over);
                }
                if let Some((_, held)) = over.once.iter().find(|(at, _)| std::ptr::eq(*at, e)) {
                    return self.name(held);
                }
                if let Some(in_order) = over.collapse {
                    if let Some((_, held)) = in_order.parked.iter().find(|(at, _)| std::ptr::eq(*at, e)) {
                        return format!("max({})", self.name(held));
                    }
                    if let ("first" | "last", true) = (fname.as_str(), in_order.apart) {
                        return self.at_an_end(fname, args, in_order.keys, in_order.missing_first);
                    }
                    if fname == "join_rows" && !super::in_own_order() {
                        let order: Vec<String> = in_order
                            .keys
                            .iter()
                            .map(|k| window_key(&self.name(&k.column.text), k.descending, k.missing_first.unwrap_or(in_order.missing_first)))
                            .collect();
                        let arg = |i: usize| args.get(i).map(|a| self.expr(a)).unwrap_or_default();
                        return fill(
                            self.ordered_concat,
                            &[("value", &arg(0)), ("separator", &arg(1)), ("order", &order.join(", "))],
                        );
                    }
                }
                let written = self.call(fname, args);
                if !over.windowed {
                    return written;
                }
                // With no `by` the window is the whole table, and `OVER ()` has
                // to be said: `add [share] as [x] / total([x])` rendered a bare
                // aggregate and the engine demanded a `GROUP BY` nobody wrote.
                // Found by a cookbook recipe, which is what the book is for.
                let mut clauses = Vec::new();
                if !over.partition.is_empty() {
                    let groups: Vec<String> =
                        over.partition.iter().map(|n| self.name(&n.text)).collect();
                    clauses.push(format!("PARTITION BY {}", groups.join(", ")));
                }
                // **`first`, `last` and `join_rows` read the rows in order**, and
                // a window over a group reads them in whatever order the engine
                // partitioned them, so the sort above is said inside it, over the
                // whole group. Without the frame, an `ORDER BY` would turn
                // `last` into the current row and `join_rows` into a running
                // join. Found 2026-10-01: the corpus's first `first(...) by`
                // in an `add` came back in a different order in R and Python.
                // `join_rows` past a step that settled an order of its own
                // follows no sort, as the printers do (2026-12-08).
                let follows = matches!(fname.as_str(), "first" | "last")
                    || (fname == "join_rows" && !super::in_own_order());
                let framed = follows && over.order.is_some_and(|k| !k.is_empty());
                if follows {
                    if let Some(keys) = over.order.filter(|k| !k.is_empty()) {
                        let ordering: Vec<String> = keys
                            .iter()
                            .map(|k| {
                                window_key(&self.name(&k.column.text), k.descending, k.missing_first.unwrap_or(over.missing_first))
                            })
                            .collect();
                        clauses.push(format!(
                            "ORDER BY {} ROWS BETWEEN UNBOUNDED PRECEDING AND UNBOUNDED FOLLOWING",
                            ordering.join(", ")
                        ));
                    }
                }
                let over_clause = format!(" OVER ({})", clauses.join(" "));
                let arg = |i: usize| args.get(i).map(|a| self.expr(a)).unwrap_or_default();
                if fname == "join_rows" {
                    // With no sort, the window says only the group, and the
                    // values go in their own order, as they do collapsed.
                    let concat = if framed { self.framed_concat } else { self.group_concat };
                    return concat
                        .replace("{value}", &arg(0))
                        .replace("{separator}", &arg(1))
                        .replace("{over}", &over_clause);
                }
                if fname == "unique_count" {
                    return self
                        .distinct_over
                        .replace("{value}", &arg(0))
                        .replace("{over}", &over_clause);
                }
                format!("{written}{over_clause}")
            }

            Expr::Window { kind, key, .. } => {
                let ordering: Vec<String> = match key {
                    // `rank` says what it ranks by, so its own key is the order.
                    // **It takes the pinned default rather than a preceding
                    // sort's clause**, because the clause belongs to that
                    // sort's keys and this is a different key: `sort [a]
                    // missing first then add [r] as rank([b])` says nothing
                    // about where a missing `b` goes.
                    Some(k) => vec![window_key(
                        &self.name(&k.column.text),
                        k.descending,
                        false,
                    )],
                    // `row_number` does not, so the order is the one the rows are
                    // already in. The checker has refused this without a `sort`
                    // before it, so there is always something to find — and
                    // the placement of that sort comes with it.
                    None => over
                        .order
                        .unwrap_or_default()
                        .iter()
                        .map(|k| {
                            window_key(
                                &self.name(&k.column.text),
                                k.descending,
                                k.missing_first.unwrap_or(over.missing_first),
                            )
                        })
                        .collect(),
                };
                let mut clauses = Vec::new();
                if !over.partition.is_empty() {
                    let groups: Vec<String> =
                        over.partition.iter().map(|n| self.name(&n.text)).collect();
                    clauses.push(format!("PARTITION BY {}", groups.join(", ")));
                }
                if !ordering.is_empty() {
                    clauses.push(format!("ORDER BY {}", ordering.join(", ")));
                }
                let word = match kind {
                    Window::Rank => "RANK",
                    Window::RowNumber => "ROW_NUMBER",
                };
                let windowed = format!("{word}() OVER ({})", clauses.join(" "));
                // **A row with no value has no place**, ruled 2026-10-01 in
                // spec §4.7. The key sorts its missing values last, so the
                // present ones are ranked among themselves and only the holes
                // change, from a place after every value to missing.
                match (kind, key) {
                    (Window::Rank, Some(k)) => format!(
                        "CASE WHEN {} IS NULL THEN NULL ELSE {windowed} END",
                        self.name(&k.column.text)
                    ),
                    _ => windowed,
                }
            }

            // Unreachable in a checked plan: the checker refuses `matching` anywhere
            // but as a whole `keep` condition, and `condition_sql` renders that case
            // before this function is ever reached.
            Expr::Matching { other, .. } => {
                format!("EXISTS (SELECT 1 FROM {})", self.table(&other.text))
            }
        }
    }

    /// A `keep` condition, which is the one place a filtering join can stand.
    ///
    /// **`EXISTS` needs the name of the table being filtered** so the inner query can
    /// compare against it, and `expr` renders an expression without knowing what it
    /// is being applied to. So this case is handled here, where the alias is in
    /// hand, rather than by threading it through every expression in the grammar for
    /// the sake of one of them.
    fn condition_sql(&self, condition: &Expr, from: &str) -> String {
        let exists = |other: &Name, by: &[JoinKey], negated: bool| {
            let right = self.table(&other.text);
            let on: Vec<String> = by
                .iter()
                .map(|k| {
                    format!(
                        "{right}.{} = {from}.{}",
                        self.name(&k.other.text),
                        self.name(&k.this.text)
                    )
                })
                .collect();
            format!(
                "{}EXISTS (SELECT 1 FROM {right} WHERE {})",
                if negated { "NOT " } else { "" },
                on.join(" AND ")
            )
        };

        match condition {
            Expr::Matching { other, by, .. } => exists(other, by, false),
            Expr::Not { inner, .. } => match inner.as_ref() {
                Expr::Matching { other, by, .. } => exists(other, by, true),
                _ => self.expr(condition),
            },
            _ => self.expr(condition),
        }
    }

    /// How SQL spells each of the grammar's functions.
    ///
    /// A function the grammar has and this list does not is caught by a test that
    /// walks the vocabulary, not by someone remembering to come here.
    fn call(&self, fname: &str, args: &[Expr]) -> String {
        self.call_over(fname, args, Over::default())
    }

    /// The aggregates of an `add` that can be worked out once for each group, each with the column
    /// it is in, and the join that hands every row its own group's.
    ///
    /// **A window works a group's answer out for each of its rows**: the average of each zone beside
    /// a million rows took 17 ms, and 5 this way (2026-12-26). DuckDB makes the same of a window over
    /// a table of its own, and cannot over one that a host holds. So this is for a host alone, and a
    /// database is given the window, which it plans as it likes.
    ///
    /// What reads the group in an order is a window still, but for the first and the last of all the rows as
    /// they stand: `stand` is the order they stand in, in which no two of them tie.
    fn once_a_group(
        &self,
        values: &[Named],
        by: &[Name],
        stand: Option<(&[SortKey], bool)>,
        from: &str,
        mut taken: Vec<String>,
    ) -> (Vec<(*const Expr, String)>, String) {
        let (mut once, mut asked) = (Vec::new(), Vec::<(String, String)>::new());
        if !super::for_a_host() {
            return (once, String::new());
        }
        taken.extend(values.iter().map(|v| v.name.text.clone()));
        let mut named = |wanted: &str| {
            let name = super::fresh(wanted, &taken);
            taken.push(name.clone());
            name
        };
        for value in values {
            value.value.walk(&mut |e: &Expr| {
                let Expr::Call { name, args, .. } = e else { return };
                if !vocabulary::is_aggregate(name) || args.iter().any(|a| a.windows() || a.aggregates()) {
                    return;
                }
                let call = match (name.as_str(), stand) {
                    ("first" | "last", Some((keys, missing_first))) => self.at_an_end(name, args, keys, missing_first),
                    ("first" | "last" | "join_rows", _) => return,
                    _ => self.call(name, args),
                };
                let held = match asked.iter().find(|(said, _)| *said == call) {
                    Some((_, held)) => held.clone(),
                    None => named("__god_once"),
                };
                if !asked.iter().any(|(said, _)| *said == call) {
                    asked.push((call, held.clone()));
                }
                once.push((e as *const Expr, held));
            });
        }
        if once.is_empty() {
            return (once, String::new());
        }
        let keys: Vec<(String, String)> = by.iter().map(|n| (self.name(&n.text), self.name(&named("__god_group")))).collect();
        let selected: Vec<String> = keys
            .iter()
            .map(|(column, held)| format!("{column} AS {held}"))
            .chain(asked.iter().map(|(call, held)| format!("{call} AS {}", self.name(held))))
            .collect();
        let selected = selected.join(", ");
        let join = if keys.is_empty() {
            format!(" CROSS JOIN (SELECT {selected} FROM {from})")
        } else {
            let grouped: Vec<&str> = keys.iter().map(|(column, _)| column.as_str()).collect();
            let same: Vec<String> = keys.iter().map(|(column, held)| format!("{column} IS NOT DISTINCT FROM {held}")).collect();
            // **The condition holds for every group, and says that there are fewer groups than rows.**
            // DuckDB knows how many rows a table of the host's has and not how many groups they
            // make, so it took the two for equal and at times built its join on the rows: a
            // million against 261, 15 ms where the other way round takes 8 (2.0.1, 2026-12-26).
            format!(" JOIN (SELECT {selected} FROM {from} GROUP BY {} HAVING count(*) > 0) ON {}", grouped.join(", "), same.join(" AND "))
        };
        (once, join)
    }

    /// The call, its arguments written where it stands. **A function of one
    /// value hands its place on to what it holds**, so the group's answer in
    /// `add [x] as round_below(average([cost]))` keeps the `OVER` an `add`
    /// gives an aggregate: written plain, it was a bare `avg` beside every
    /// column, and DuckDB asked for a `GROUP BY` nobody wrote.
    fn call_over(&self, fname: &str, args: &[Expr], over: Over) -> String {
        let arg = |i: usize| args.get(i).map(|e| self.expr_over(e, over)).unwrap_or_default();
        match fname {
            "total" => format!("sum({})", arg(0)),
            "average" => format!("avg({})", arg(0)),
            "median" => self.median.replace("{}", &arg(0)),
            "percentile" => self.percentile(&arg(0), args.get(1)),
            "smallest" => format!("min({})", arg(0)),
            "largest" => format!("max({})", arg(0)),
            // The sample deviation, which is what a bare `stddev` means on both
            // engines — measured, 1.0 for the values 1, 2, 3 on each.
            "standard_deviation" => format!("stddev({})", arg(0)),
            "first" => format!("first({})", arg(0)),
            "last" => format!("last({})", arg(0)),
            "unique_count" => format!("count(DISTINCT {})", arg(0)),
            // Counting asks about rows rather than about a column, and `count(*)` is
            // the spelling that counts a row whose every column is missing.
            "row_count" => "count(*)".to_string(),
            // The one variadic function, so it renders its whole argument list
            // rather than a fixed number of slots.
            "first_present" => format!(
                "coalesce({})",
                args.iter()
                    .map(|e| self.expr_over(e, over))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            // **`||` rather than `concat`, and it was measured.** DuckDB's
            // `concat` *skips* a null and hands back the rest, so a label built
            // from an absent middle name would come back looking finished. `||`
            // propagates, which is the rule the grammar settled on, and both
            // engines spell it the same way, so this is not a dialect entry.
            // **Cast back to text, because a hole joined loses its kind**
            // (round 15): DuckDB 1.5.5 types `CAST(NULL AS STRING) || '-'`,
            // and `x || CAST(NULL AS STRING)`, as no kind at all, and R's
            // client hands such a column over as integers, where DuckDB
            // 2.0.0 keeps text. The cast says it once for every engine.
            "join_text" => format!(
                "CAST(({}) AS STRING)",
                args.iter()
                    .map(|e| self.expr_over(e, over))
                    .collect::<Vec<_>>()
                    .join(" || ")
            ),
            // `STRING` rather than `VARCHAR`, and it was measured: Spark refuses a
            // bare `VARCHAR` because it wants a length, and both engines take
            // `STRING`. One spelling serves both, so this is not a dialect entry.
            "year" => format!("year({})", arg(0)),
            "month" => format!("month({})", arg(0)),
            "day" => format!("day({})", arg(0)),
            "hour" => format!("hour({})", arg(0)),
            "weekday" => self.weekday.replace("{}", &arg(0)),
            // **Text that is not a number is refused in god's words, naming
            // the value** (2026-12-09, ruled 2026-10-30). A bare cast stopped
            // in DuckDB's words, "Conversion Error: Could not convert string
            // 'abc' to DOUBLE", which named neither the conversion nor what to
            // do, and Spark without ANSI answered missing instead. A number or
            // a truth always converts, so only text is guarded.
            "to_number" if args.first().is_some_and(super::holds_text) => {
                let (x, of) = (arg(0), super::god::expr(&args[0]));
                let no_number = "\", which is not a number";
                // **The line is made from one cell, and pasted for all of them, so it is made with `to_number`** (2026-12-28). With `digits_of`
                // "12,50 EUR" was told a line that read "-3,00 EUR" as 3, and "950 kr" one that read "1 200 kr" as 1. `to_number` stops at a text that
                // is written another way, and the next message has the line for both.
                //
                // Between the thousands stands a space, as French and Swedish write it, or an apostrophe, as Swiss does.
                let wide = "\u{a0}\u{2009}\u{202f}";
                let between = format!("[ '\u{2019}{wide}]");
                let mark = format!("regexp_extract(regexp_extract({x}, {}, 0), {}, 0)", self.text(&format!("[0-9]{between}[0-9]{{3}}")), self.text(&between));
                // What stands beside the number, `EUR`, `$` or `kr.`: one run of anything but digits and the signs of a number, and nothing
                // that could end the quotes of the line. The spaces that a cast does not pass over go with it.
                let (no, inside) = ("-+0-9.,'()\"`\\\\\\x00-\\x1f\u{2019}\u{2212}", " ");
                let unit = format!("[^{no}{inside}{wide}]([^{no}]*[^{no}{inside}{wide}])?[.]?");
                let beside = format!("regexp_extract({x}, {}, 0)", self.text(&format!("[{wide}]*{unit}[{wide}]*")));
                let named = beside.clone();
                let beside = if crate::respell::language() == Some(crate::spelling::Language::Julia) {
                    format!("replace({beside}, '$', {})", self.text("\\$"))
                } else {
                    beside
                };
                let look = |like: String, said: String, put: Vec<String>| Look { asks: self.looks(&x, &like), said: format!("{no_number}. {said}"), put };
                let gap = format!("[ {wide}]*");
                // The number with a unit in front of it or behind it. In a code, `A-12`, the sign is no minus.
                let with_unit = |sign: &str, number: &str| {
                    format!("^{gap}({sign}{gap}{unit}{gap}{number}|{unit}[ {wide}]+{sign}{number}|[^{no}{inside}{wide}A-Za-z]{sign}{number}|{sign}{gap}{number}{gap}{unit}){gap}$")
                };
                let alone = |number: &str| format!("^{gap}[-+]?{number}{gap}$");
                let (spaced, points, commas) = (format!("[0-9]{{1,3}}({between}[0-9]{{3}})+"), "[0-9]{1,3}([.][0-9]{3}){2,}", "[0-9]{1,3}(,[0-9]{2,3})*,[0-9]{3}([.][0-9]+)?");
                let comma = "([0-9]{1,3}([.][0-9]{3})+,[0-9]+|0,[0-9]+|[0-9]+,[0-9][0-9]?)";
                let without = |of: &str, what: &str, by: &str| format!("replace_text({of}, \"{what}\", \"{by}\")");
                let bare = without(&of, "{}", "");
                let (no_marks, no_points) = (without(&bare, "{}", ""), without(&bare, ".", ""));
                let (beside_it, and_marks) = ("Take the \"{}\" out", "Take the \"{}\" out, and what stands between the thousands");
                let point = "and put a point where the comma is";
                let part = |n: usize| format!("to_number(split_text({of}, \":\", {n}))");
                self.converted(
                    &x,
                    &format!("TRY_CAST({x} AS DOUBLE)"),
                    &format!("CAST({x} AS DOUBLE)"),
                    &format!("`{fname}({of})` met the text \""),
                    &format!(
                        "{no_number}. `digits_of({of})` reads the first number in each text, passes over its commas, and leaves out the rest, a minus sign too. \
                         Where a text has no number, it is missing"
                    ),
                    // A `{}` of the reader's own would take the place of what the query puts there.
                    &if x.len() > LONGEST_LOOKED_AT || of.contains("{}") { Vec::new() } else { vec![
                        self.no_digits(format!("{no_number}. If it means that there is no number, leave it missing: `to_number(when({of} is not \"{{}}\", {of}, otherwise missing))`"), &x),
                        look(with_unit("[-+]?", &format!("{spaced},[0-9]+")), format!("{and_marks}, {point}: `to_number({})`", without(&no_marks, ",", ".")), vec![named.clone(), beside.clone(), mark.clone()]),
                        look(with_unit("[-+]?", &format!("{spaced}([.][0-9]+)?")), format!("{and_marks}: `to_number({no_marks})`"), vec![named.clone(), beside.clone(), mark.clone()]),
                        look(with_unit("[-+]?", comma), format!("{beside_it}, {point}: `to_number({})`", without(&no_points, ",", ".")), vec![named.clone(), beside.clone()]),
                        look(with_unit("[-+]?", points), format!("{and_marks}: `to_number({no_points})`"), vec![named.clone(), beside.clone()]),
                        // `2.500 EUR`: a point with three digits behind it is either.
                        look(
                            with_unit("[-+]?", "[0-9]{1,3}[.][0-9]{3}"),
                            format!("{beside_it}: `to_number({bare})`. That reads the point as the decimal point. Where it stands between thousands: `to_number({no_points})`"),
                            vec![named.clone(), beside.clone(), beside.clone()],
                        ),
                        // `3k` and `2.5M`, where the letter is a part of the number.
                        look(
                            format!("^{gap}[-+]?[0-9]+([.][0-9]+)?[kK]{gap}$"),
                            format!("Where the letter stands for thousands: `when({of} contains \"{{}}\", 1000, otherwise 1) * to_number({bare})`"),
                            vec![beside.clone(), beside.clone()],
                        ),
                        look(
                            format!("^{gap}[-+]?[0-9]+([.][0-9]+)?(M|{gap}([Mm]io|mn|[Mm]illion)[.]?){gap}$"),
                            format!("Where it stands for millions: `when({of} contains \"{{}}\", 1000000, otherwise 1) * to_number({bare})`"),
                            vec![beside.clone(), beside.clone()],
                        ),
                        look(with_unit("-", commas), format!("{and_marks}: `to_number({})`", without(&bare, ",", "")), vec![named.clone(), beside.clone()]),
                        look(with_unit("-", "[0-9]+([.][0-9]+)?"), format!("{beside_it}: `to_number({bare})`"), vec![named.clone(), beside.clone()]),
                        // `digits_of` is the shorter word, and it reads `1'200.50` as 1, `-3` as 3 and `1,5` as 15 with no error. So the line that
                        // stops at a text of another kind comes first, and the other says when it is for and what it reads (2026-12-28).
                        look(
                            with_unit("[+]?", commas),
                            format!("{and_marks}: `to_number({})`. Where other words stand beside other numbers, `digits_of({of})` reads the first number of each, -3 as 3 and 1,5 as 15", without(&bare, ",", "")),
                            vec![named.clone(), beside.clone()],
                        ),
                        look(
                            with_unit("[+]?", "[0-9]+([.][0-9]+)?"),
                            format!(
                                "{beside_it}: `to_number({bare})`. A point is read as the decimal point, so 12.500 is 12.5. \
                                 Where other words stand beside other numbers, `digits_of({of})` reads the first number of each, -3 as 3 and 1,5 as 15"
                            ),
                            vec![named.clone(), beside],
                        ),
                        // One date among numbers. `digits_of` reads its year.
                        look(
                            format!("^{gap}[0-9]{{4}}-[0-9]{{1,2}}-[0-9]{{1,2}}([ T]|$)"),
                            format!("It is a date, which `to_date({of})` reads"),
                            Vec::new(),
                        ),
                        // A time, `58:13` or `1:02:40`, of which `digits_of` reads the first part alone.
                        look(
                            format!("^{gap}[0-9]+:[0-9]{{2}}{gap}$"),
                            format!("It is a time in two parts. Where every text has two, this counts in the smaller one: `60 * {} + {}`", part(1), part(2)),
                            Vec::new(),
                        ),
                        look(
                            format!("^{gap}[0-9]+:[0-9]{{2}}:[0-9]{{2}}([.][0-9]+)?{gap}$"),
                            format!("It is a time in three parts. Where every text has three, this counts the seconds: `3600 * {} + 60 * {} + {}`", part(1), part(2), part(3)),
                            Vec::new(),
                        ),
                        look(
                            "^[^0-9]*\u{2212}".to_string(),
                            format!("Its minus is another sign than the one that a number has: `to_number({})`", without(&of, "\u{2212}", "-")),
                            Vec::new(),
                        ),
                        look(
                            format!("[0-9]{between}[0-9]{{3}},[0-9]"),
                            format!("Take out what stands between the thousands, {point}: `to_number({})`", without(&bare, ",", ".")),
                            vec![mark.clone()],
                        ),
                        look(format!("[0-9]{between}[0-9]{{3}}($|[^0-9])"), format!("Take out what stands between the thousands: `to_number({bare})`"), vec![mark]),
                        look(alone(commas), format!("Take out the commas between the thousands: `to_number({})`", without(&of, ",", "")), Vec::new()),
                        // A comma with one or two digits behind it, behind a point, or behind a 0 that begins the number.
                        look(
                            "[.][0-9]+,|(^|[^0-9])0,|,[0-9][0-9]?($|[^0-9])".to_string(),
                            format!("Where a comma stands for the decimal point: `to_number({})`", without(&without(&of, ".", ""), ",", ".")),
                            Vec::new(),
                        ),
                        // Two points or more, `1.234.567`, stand between thousands.
                        look(
                            "[0-9][.][0-9]{3}[.][0-9]{3}($|[^0-9])".to_string(),
                            format!("Take out the points between the thousands: `to_number({})`", without(&of, ".", "")),
                            Vec::new(),
                        ),
                        // A minus before the digits or after them, and none between two numbers or in a code.
                        look(
                            "^([^0-9]*[^0-9A-Za-z])?-[^0-9]*[0-9]|[0-9] *-$".to_string(),
                            format!("`digits_of({of})` reads the digits and leaves the minus out. With it: `when({of} contains \"-\", -1, otherwise 1) * digits_of({of})`"),
                            Vec::new(),
                        ),
                        look(
                            "^[^0-9A-Za-z]*[(][^0-9]*[0-9]".to_string(),
                            format!("Where parentheses say that a number is below zero: `to_number({})`", without(&without(&of, "(", "-"), ")", "")),
                            Vec::new(),
                        ),
                    ] },
                )
            }
            "to_number" => format!("CAST({} AS DOUBLE)", arg(0)),
            // **`trunc` first, and it is not decoration.** A bare
            // `CAST(7.5 AS BIGINT)` is 8 on DuckDB and 7 on Spark, and R,
            // pandas and polars all answer 7 — so the same sentence meant two
            // things depending on which engine ran it, with nothing raised.
            // Measured, on both engines, rather than read out of a manual.
            //
            // The grammar names truncation toward zero, because that is what a
            // conversion does in every host language and what five of the six
            // targets already did. Rounding is a different operation and would
            // be a different word.
            // **`floor` and `ceil` need no dialect entry**, which is the
            // measurement that chose this pair over `round` and over the
            // truncating `to_whole` before it: DuckDB, Spark, R, pandas and
            // polars all agree on both, negatives included. The cast is what
            // keeps the answer printing as a whole number.
            "round_below" => format!("CAST(floor({}) AS BIGINT)", arg(0)),
            "round_above" => format!("CAST(ceil({}) AS BIGINT)", arg(0)),
            // **The floored remainder, spelled so both dialects produce it.**
            // Both answer -1 for -7 % 2 and R, Python, pandas and polars all
            // answer 1. Spark has `pmod` and DuckDB does not, so the wrap is
            // used for both rather than keeping a dialect entry for one word.
            //
            // **And the whole of it is held in parentheses** (2026-12-21).
            // `%` and `*` bind alike and read left to right, so the last `%`
            // took whatever stood before it: `2 * remainder([x], 7)` answered
            // 2 for 250 where it is 10, on both engines, and said nothing.
            "remainder" => {
                format!("(((({a}) % ({b})) + ({b})) % ({b}))", a = arg(0), b = divided_by(&args[1], arg(1)))
            }
            // **Halves away from zero, as arithmetic, on both dialects**
            // (2026-11-14). DuckDB's own `round` does this, and Spark's rounds
            // the decimal it would print, so `round(1.005, 2)` is 1.0 on one
            // and 1.01 on the other; the same arithmetic is one answer. `+ 0`
            // makes the -0 of a small negative 0.
            "round_to" => super::round_to(&arg(0), &args[1], "sign", "floor", "abs"),
            "absolute" => format!("abs({})", arg(0)),
            "square_root" => format!("CASE WHEN {x} >= 0 THEN sqrt({x}) END", x = arg(0)),
            "power" => {
                let whole = args[1].written_number().is_some_and(|n| n.fract() == 0.0);
                let under = super::divides(&args[1]);
                if whole && under {
                    format!("power(nullif({}, 0), {})", arg(0), arg(1))
                } else if whole {
                    format!("power({}, {})", arg(0), arg(1))
                } else {
                    let test = if under { ">" } else { ">=" };
                    format!("CASE WHEN {x} {test} 0 THEN power({x}, {n}) END", x = arg(0), n = arg(1))
                }
            }
            // `ln`, `log10` and `log2` on both; DuckDB's own `log` is base 10
            // and Spark's takes the base first, so neither is written.
            "log" => {
                let x = arg(0);
                let of = match args.get(1).and_then(Expr::written_number) {
                    None => format!("ln({x})"),
                    Some(b) if b == 10.0 => format!("log10({x})"),
                    Some(b) if b == 2.0 => format!("log2({x})"),
                    Some(_) => format!("ln({x}) / ln({})", arg(1)),
                };
                format!("CASE WHEN {x} > 0 THEN {of} END")
            }
            "days_between" => self.days_between.replace("{start}", &arg(0)).replace("{end}", &arg(1)),
            "days_after" => self.days_after.replace("{date}", &arg(0)).replace("{days}", &arg(1)),
            "first_characters" => format!("left({}, {})", arg(0), arg(1)),
            "last_characters" => format!("right({}, {})", arg(0), arg(1)),
            "characters_from" => match args.get(2) {
                Some(_) => format!("substring({}, {}, {})", arg(0), arg(1), arg(2)),
                None => format!("substring({}, {})", arg(0), arg(1)),
            },
            // The first run of digits, with a point and its digits, after the
            // commas are taken out; no digits is missing. The pattern holds no
            // backslash, so the dialects' text rules cannot reach it.
            "digits_of" => format!(
                "CAST(NULLIF(regexp_extract(replace({}, {}, {}), {}, 0), {}) AS DOUBLE)",
                arg(0),
                self.text(","),
                self.text(""),
                self.text("[0-9]+([.][0-9]+)?"),
                self.text("")
            ),
            // **A whole number is written whole, however the host stored it.**
            // The grammar has one `number` kind, and a bare cast let storage
            // decide: R holds 7 as a double and Python as an integer, so the
            // same sentence answered "7.0" in one language and "7" in the
            // other, and `characters` then counted 3 against 1. `floor` rather
            // than `trunc`, because Spark's `trunc` is a date function; the
            // bound keeps the cast to a whole number exact. Anything that is
            // not a number is cast as it always was.
            "to_text" => {
                if args.first().is_some_and(super::holds_number) {
                    format!(
                        "CASE WHEN {x} = floor({x}) AND abs({x}) < 1e15 THEN CAST(CAST({x} AS BIGINT) AS STRING) ELSE CAST({x} AS STRING) END",
                        x = arg(0)
                    )
                } else {
                    format!("CAST({} AS STRING)", arg(0))
                }
            }
            // **Text is read by one rule on every DuckDB.** `CAST(x AS DATE)`
            // read `2026-01-06, 2026-01-07` as the sixth on DuckDB 1.5 and
            // refused it on 2.0 (round 13), so one sentence answered in R and
            // was refused in Python. Read as a timestamp first, it is refused
            // on both, and on both it reads exactly the texts 2.0 reads as a
            // date: a time of day after the date, a `T` before one, `/` for
            // `-`, spaces round it. Measured on 1.5.5 and 2.0.0. A date
            // handed to it is already one.
            //
            // **And text that is not a date is refused in god's words**, as
            // `to_number`'s is, by the same rule it is read by.
            "to_date" | "to_datetime" => {
                let (whole, kind) = if fname == "to_date" { ("a date", "DATE") } else { ("a date and a time", "TIMESTAMP") };
                let order = super::date_order(args);
                if args.first().is_some_and(super::holds_text) {
                    let x = trimmed(&arg(0));
                    let of = super::god::expr(&args[0]);
                    let (attempt, cast) = match (fname, order) {
                        ("to_date", None) => (self.dated.replace("{}", &x), format!("CAST(CAST({x} AS TIMESTAMP) AS DATE)")),
                        ("to_date", _) => {
                            let read = format!("TRY_CAST({} AS DATE)", self.moment(&x, order, false));
                            (read.clone(), read)
                        }
                        _ => {
                            let read = self.timed.replace("{}", &self.moment(&x, order, true));
                            (read.clone(), read)
                        }
                    };
                    // **A date the other way round is told the words that read
                    // it**, since `01/15/2026` is what most readers meet this
                    // refusal with.
                    let time = if fname == "to_date" { "" } else { " 14:30" };
                    let (told, how) = match order {
                        None => (
                            String::new(),
                            format!("{} is read written year first, as \"2026-01-15{time}\". Where the month or the day comes first, say so: `{fname}({of}, \"month first\")` or `{fname}({of}, \"day first\")`", whole.replacen('a', "A", 1)),
                        ),
                        Some(super::DateOrder::MonthFirst) => (
                            ", \"month first\"".to_string(),
                            format!("With \"month first\" it looks like \"01/15/2026{time}\", with all four digits of the year"),
                        ),
                        Some(super::DateOrder::DayFirst) => (
                            ", \"day first\"".to_string(),
                            format!("With \"day first\" it looks like \"15/01/2026{time}\", with all four digits of the year"),
                        ),
                    };
                    let zone = if fname == "to_date" { "" } else { ". A time zone other than UTC is not read" };
                    // **What no word here reads is read before the pipeline** (2026-12-27): `"3-Dec-26"`, as Excel writes it, was told
                    // the four digits of a year, and nothing more.
                    let not_so = format!("\", which is not {whole}");
                    let looks = self.dates_by_their_look(&x, &arg(0), args, fname, order, &not_so);
                    self.converted(
                        &x,
                        &attempt,
                        &cast,
                        &format!("`{fname}({of}{told})` met the text \""),
                        &format!("{not_so}. {how}{zone}"),
                        &looks,
                    )
                } else {
                    format!("CAST({} AS {kind})", arg(0))
                }
            }
            "trim" => trimmed(&arg(0)),
            "characters" => format!("length({})", arg(0)),
            "replace_text" => format!("replace({}, {}, {})", arg(0), arg(1), arg(2)),
            // **Past the last piece there is no piece, so the answer is
            // missing** (ruled 2026-11-10, round 13). `split_part` answers
            // empty text there, on DuckDB and on Spark alike, where dplyr and
            // pandas answer missing; a piece that is there and empty, the
            // second of `a--b`, stays empty text. The pieces are counted the
            // way `replace` finds the separator, which is literally, as
            // `split_part` splits.
            //
            // **The piece is a whole number however the host stored it.**
            // pandas holds a whole-number column with a hole as a fraction,
            // and DuckDB will not index with one: the same sentence answered
            // in R and was refused in Python. `floor`, for the reason
            // `round_below` uses it.
            "split_text" => {
                let piece = match args.get(2) {
                    Some(Expr::Whole { .. }) => arg(2),
                    _ => format!("CAST(floor({}) AS INT)", arg(2)),
                };
                format!(
                    "CASE WHEN {piece} <> 0 AND abs({piece}) <= (length({x}) - length(replace({x}, {sep}, ''))) / NULLIF(length({sep}), 0) + 1 THEN split_part({x}, {sep}, {piece}) END",
                    x = arg(0),
                    sep = arg(1)
                )
            }
            // The one here that is not a call. Both engines spell it as an operator
            // and both are inclusive at each end.
            "between" => format!("({} BETWEEN {} AND {})", arg(0), arg(1), arg(2)),
            "lower" => format!("lower({})", arg(0)),
            "upper" => format!("upper({})", arg(0)),
            "join_rows" => self
                .group_concat
                .replace("{value}", &arg(0))
                .replace("{separator}", &arg(1))
                .replace("{over}", ""),
            other => unreachable!("`{other}` reached the SQL backend without a spelling"),
        }
    }
}

/// What is said of a text that a word cannot read, by the look of it: the question that the query asks of the text, what is said, and
/// what the query puts in the place of each `{}` in it.
struct Look {
    asks: String,
    said: String,
    put: Vec<String>,
}

/// A text with nothing around it: no space, no tab and no end of a line (2026-12-28). A bare `trim` takes off spaces alone on both
/// engines, where dplyr, pandas and polars take off all four, and `to_date` stopped at the `\r` that a file of Windows' leaves.
fn trimmed(x: &str) -> String {
    format!("trim(BOTH ' ' || chr(9) || chr(10) || chr(13) FROM {x})")
}

thread_local! {
    /// Whether a conversion says why it stopped, while [`saying_why`] runs. A slot, as the backends' others are.
    static WHY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Run `work`, and where `asked` is so a conversion in the query that it writes has a line for each look of a text that it cannot read.
///
/// **A query has one message there, and the other is asked for where the first one stopped** (2026-12-28). The lines are 15,000 letters for
/// one `to_number`. Spark worked through them for every row, though no row needed one: three million times took 35 seconds, and take 6.5.
pub fn saying_why<T>(asked: bool, work: impl FnOnce() -> T) -> T {
    let was = WHY.replace(asked);
    let done = work();
    WHY.set(was);
    done
}

/// The longest text, as the query writes it, that its look is asked of.
const LONGEST_LOOKED_AT: usize = 300;

/// The `PARTITION BY` and the fallback `ORDER BY` a window needs, carried down
/// through an expression because a window can sit anywhere inside one.
///
/// **A window is the one value that has to know where it is being written.**
/// Everything else in an expression renders the same wherever it stands;
/// `RANK()` needs the group it is ranking inside, which is the step's `by`, and
/// `ROW_NUMBER()` needs the order the rows are in, which is whatever `sort` last
/// established. Neither is visible from the expression itself.
#[derive(Clone, Copy, Default)]
struct Over<'a> {
    partition: &'a [Name],
    /// The keys of the last `sort` before this step. `row_number` is refused
    /// without one, so this is present whenever it is needed.
    order: Option<&'a [SortKey]>,
    /// Where that same `sort` put its missing values. **It travels with the
    /// keys**: a window riding on a sort frames the way that sort framed, and
    /// the two halves of one clause going separate ways is what left every
    /// window unpinned after the table sort was settled.
    missing_first: bool,
    /// Whether this expression stands where a group's answer is handed back to
    /// every row (`add`), rather than where groups collapse (`summarize`). An
    /// aggregate there is a window even with no `by`: the group is the whole
    /// table, and SQL still has to be told, or the bare aggregate beside plain
    /// columns is a `GROUP BY` nobody wrote.
    windowed: bool,
    /// Where groups collapse in the order a `sort` gave the rows: what
    /// `join_rows` is ordered by, and which `first` and `last` were worked out
    /// already as windows.
    collapse: Option<&'a InOrder<'a>>,
    /// The aggregates of an `add` that were worked out once for each group, and
    /// the column each is in.
    once: &'a [(*const Expr, String)],
}

/// **How a value holding `join_rows` collapses a group in order** (2026-12-06):
/// `join_rows` as the dialect's ordered aggregate, and each `first` and `last`
/// in it worked out first as a window carrying the sort's keys, which hands
/// every row one value, and read back with `max`.
///
/// The whole value used to be one window, collapsed with `max`, which is
/// right and is still how a value with no `join_rows` is written; but a window
/// hands every row the group's whole text, so the work grew with the square of
/// the group. Collapsing in order is the same answer in one pass.
struct InOrder<'a> {
    keys: &'a [SortKey],
    missing_first: bool,
    /// Each `first` and `last` already worked out, by where it stands in the
    /// plan, and the column it was parked under.
    parked: Vec<(*const Expr, String)>,
    /// Whether no two rows share every key, so that a `first` and a `last` are aggregates too:
    /// the values of a group's least and of its most (2026-12-26).
    apart: bool,
}

/// What an aggregate in `widen`'s `value` is working on.
///
/// `value average([answer])` has to come apart, because the guarded cell holds
/// the column being averaged and the average is written around it. An aggregate
/// that names no column stands for the row, so it gets one.
fn aggregate_argument(value: &Expr) -> Option<Expr> {
    match value {
        Expr::Call {
            name: fname, args, ..
        } if crate::vocabulary::is_aggregate(fname) => {
            Some(args.first().cloned().unwrap_or(Expr::Whole {
                value: 1,
                span: Span::new(0, 0),
            }))
        }
        _ => None,
    }
}

/// A dialect's spelling with its holes filled in one pass, so a separator that
/// itself reads `{order}` is written as it stands rather than filled again.
fn fill(template: &str, holes: &[(&str, &str)]) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(at) = rest.find('{') {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        match holes.iter().find(|(hole, _)| tail.starts_with(&format!("{{{hole}}}"))) {
            Some((hole, value)) => {
                out.push_str(value);
                rest = &tail[hole.len() + 2..];
            }
            None => {
                out.push('{');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The `first` and `last` calls inside a value, each worked out as a window in
/// the sort's order and parked under a name no column has, for a value that
/// collapses in order. `windows` gets the projections; the answer is what an
/// `InOrder` reads them back by.
fn park_in_order(
    value: &Expr,
    numbered: usize,
    taken: &mut Vec<String>,
    mut window: impl FnMut(&Expr) -> String,
    windows: &mut Vec<String>,
    name: impl Fn(&str) -> String,
) -> Vec<(*const Expr, String)> {
    let mut parked = Vec::new();
    value.walk(&mut |e| {
        if matches!(e, Expr::Call { name: f, .. } if f == "first" || f == "last") {
            let held = super::fresh(&format!("{IN_ORDER}{numbered}_{}", parked.len()), taken);
            taken.push(held.clone());
            windows.push(format!("{} AS {}", window(e), name(&held)));
            parked.push((e as *const Expr, held));
        }
    });
    parked
}

/// A number written so it reads back as the same number.
fn format_decimal(value: f64) -> String {
    if value == value.trunc() && value.abs() < 1e15 {
        format!("{value:.1}")
    } else {
        let mut s = format!("{value}");
        if !s.contains('.') && !s.contains('e') {
            s.push_str(".0");
        }
        s
    }
}
