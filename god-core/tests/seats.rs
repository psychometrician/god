//! A word means the same thing in every seat it can stand in.
//!
//! **Found by building the sentences rather than writing them** (2026-12-21).
//! `parity/grid.py` puts every function in every seat and runs what each
//! printer writes; these are the texts it mended, one test for each reason.

use god_core::check::Tables;
use god_core::{compile_tables, Schema, Type};

fn printed(steps: &str, backend: &str) -> String {
    let schema = Schema::new([
        ("region", Type::Text),
        ("product", Type::Text),
        ("revenue", Type::Number),
        ("cost", Type::Number),
        ("day", Type::Date),
        ("ok", Type::Truth),
        ("at", Type::Timestamp),
    ]);
    let sentence = format!("sales then {steps}");
    match compile_tables(&sentence, &schema, &Tables::default(), backend) {
        Ok(compiled) => compiled.text,
        Err(d) => panic!("\n{}\n", d.render(&sentence)),
    }
}

fn holds(steps: &str, backend: &str, wanted: &str) {
    let text = printed(steps, backend);
    assert!(text.contains(wanted), "{backend}: wanted {wanted}\n{steps}\n{text}");
}

fn lacks(steps: &str, backend: &str, unwanted: &str) {
    let text = printed(steps, backend);
    assert!(!text.contains(unwanted), "{backend}: did not want {unwanted}\n{steps}\n{text}");
}

/// **A method binds tighter than `~`.** `(not [ok]) is missing` was printed
/// `~d["ok"].isna()`, which asks whether the truth is there, in all three of
/// the Python libraries.
#[test]
fn a_method_is_called_on_the_whole_of_a_not() {
    let asked = "add [k] as (not [ok]) is missing";
    holds(asked, "pandas", "(~d[\"ok\"].astype(\"boolean\")).isna()");
    holds(asked, "polars", "(~pl.col(\"ok\")).is_null()");
    holds(asked, "pyspark", "(~F.col(\"ok\")).isNull()");
    let text = "add [k] as to_text(not [ok])";
    holds(text, "polars", "(~pl.col(\"ok\")).cast(pl.String)");
    holds(text, "pyspark", "(~F.col(\"ok\")).cast(\"string\")");
    // `look_up` reads its subject by a method of polars' too.
    holds("add [k] as look_up(not [ok], yes, 1, otherwise 0)", "polars", "(~pl.col(\"ok\")).replace_strict(");
    // `!!x` is R's own, and means something else.
    holds("add [k] as not (not [ok])", "dplyr", "!(!ok)");
}

/// **A stored truth is asked as one that can be missing.** A column of `True`,
/// `False` and `None` is a column of Python's objects, and `~`, `&` and `|` of
/// one stop, or answer numbers.
#[test]
fn a_stored_truth_with_a_hole_is_a_nullable_one_in_pandas() {
    holds("add [k] as not [ok]", "pandas", "~d[\"ok\"].astype(\"boolean\")");
    holds("add [k] as [ok] and [revenue] > 0", "pandas", "(d[\"ok\"].astype(\"boolean\") & ");
}

/// **A choice with no `otherwise` leaves a hole of its answers' own kind.**
/// `None` made a column of objects out of numbers, which arithmetic a step
/// later could not use, and turned a date into a count of microseconds.
#[test]
fn a_choice_that_answers_nothing_keeps_its_kind_in_pandas() {
    holds("add [k] as when([revenue] > 0, [cost], otherwise missing)", "pandas", "default=np.nan");
    holds("add [k] as when([revenue] > 0, [day], otherwise missing)", "pandas", "default=np.datetime64(\"NaT\")");
    holds("add [k] as when([revenue] > 0, [product], otherwise missing)", "pandas", "default=None");
}

/// **A window of an expression keeps its group.** The grouping was dropped and
/// nothing said so: `previous([revenue] - [cost]) by [region]` read the last
/// row of the region before.
#[test]
fn a_window_of_an_expression_is_asked_by_group_in_pandas() {
    for (word, method) in [
        ("previous", ".shift("),
        ("following", ".shift(-"),
        ("latest", ".ffill("),
        ("running_total", ".cumsum("),
    ] {
        let asked = format!("sort [day] then add [k] as {word}([revenue] - [cost]) by [region]");
        holds(&asked, "pandas", ".groupby([d[\"region\"]], dropna=False)");
        holds(&asked, "pandas", method);
        let whole = format!("sort [day] then add [k] as {word}([revenue] - [cost])");
        lacks(&whole, "pandas", "groupby");
    }
}

/// **A whole number is widened where arithmetic is coming.** polars counts in
/// 32 bits with no sign and keeps a month in eight, pandas ranks a nullable
/// column in 64 with no sign, and all of them wrap round and say nothing:
/// `row_count() - 100` was 4294967203. A pipeline that only counts is left as a
/// reader would write it.
#[test]
fn a_count_is_given_room_for_the_arithmetic_after_it() {
    let wide = ".cast(pl.Int64)";
    holds("summarize [n] as row_count() - 100 by [region]", "polars", "pl.len().cast(pl.Int64) - 100");
    holds("summarize [n] as row_count() by [region] then add [m] as [n] - 100", "polars", "pl.len().cast(pl.Int64)");
    holds("add [k] as month([day]) * 100", "polars", "dt.month().cast(pl.Int64) * 100");
    holds("add [k] as hour([at]) * 60", "polars", "dt.hour().cast(pl.Int64) * 60");
    holds("add [k] as characters([product]) - 10", "polars", wide);
    holds("add [k] as unique_count([product]) - 10", "polars", wide);
    holds("add [k] as rank([revenue]) - 10", "polars", wide);
    holds("add [k] as rank([revenue]) - 10", "pandas", "rank(method=\"min\").astype(\"Float64\")");
    for plain in [
        "summarize [n] as row_count() by [region]",
        "add [k] as [cost] - 1 then summarize [n] as row_count() by [region]",
        "add [k] as month([day])",
        "add [k] as rank([revenue]) then keep where [k] <= 3",
        "add [k] as [revenue] / row_count()",
    ] {
        lacks(plain, "polars", wide);
        lacks(plain, "pandas", "astype(\"Float64\")");
    }
}

/// **A column widened by date is named for the day.** pandas pivoted on the
/// date as it stood and named its columns `2026-01-02 00:00:00`.
#[test]
fn a_day_names_its_column_as_the_query_does_in_pandas() {
    holds("widen name [day], value total([revenue]) by [region]", "pandas", "d[\"day\"].astype(\"string\")");
    lacks("widen name [product], value total([revenue]) by [region]", "pandas", "astype(\"string\")");
}

/// **A column of whole numbers is given room for a fraction before it is
/// filled with one.** pandas' own `Int64` refuses it: "cannot safely cast".
#[test]
fn a_filler_that_may_be_a_fraction_is_given_room_in_pandas() {
    let room = "d[\"cost\"].astype(\"Float64\")";
    holds("fill_missing [cost] as [revenue] / 8", "pandas", room);
    holds("fill_missing [cost] as 2.5", "pandas", room);
    holds("add [k] as first_present([cost], [revenue])", "pandas", room);
    lacks("fill_missing [cost] as 0", "pandas", "Float64");
    lacks("fill_missing [product] as \"none\"", "pandas", "Float64");
}

/// **`first` and `last` of a group keep the column's kind in pandas**, so a
/// group whose first row is missing can still be compared with.
#[test]
fn a_picked_row_keeps_its_columns_kind_in_pandas() {
    holds("sort [day] then add [k] as [revenue] is first([revenue]) by [region]", "pandas", ".transform(lambda s: s.iloc[0]).astype(d[\"revenue\"].dtype)");
    holds("sort [day] then add [k] as last([product]) by [region]", "pandas", ".transform(lambda s: s.iloc[-1]).astype(d[\"product\"].dtype)");
}

/// **The largest text is the last by its bytes in dplyr too.** R's own `max`
/// asks the reader's locale, where `apple` comes before `Widget`.
#[test]
fn the_ends_of_a_text_are_by_bytes_in_dplyr() {
    holds("summarize [k] as largest([product]) by [region]", "dplyr", "last(sort(product, method = \"radix\"))");
    holds("summarize [k] as smallest([product]) by [region]", "dplyr", "first(sort(product, method = \"radix\"))");
    holds("summarize [k] as largest([revenue]) by [region]", "dplyr", "max(revenue, na.rm = TRUE)");
}

/// **A divisor that is 0 is made missing first, in each library's own word**
/// (ruled 2026-12-21), and one that cannot be is left as it was written.
#[test]
fn a_divisor_of_nought_is_missing_in_every_writer() {
    let own = [
        ("sql", "nullif(\"cost\", 0)"),
        ("spark", "nullif(`cost`, 0)"),
        ("pandas", "d[\"cost\"].replace(0, np.nan)"),
        ("polars", "pl.col(\"cost\").replace(0, None)"),
        ("pyspark", "F.nullif(F.col(\"cost\"), F.lit(0))"),
        ("dplyr", "na_if(cost, 0)"),
    ];
    for (backend, wanted) in own {
        for asked in ["[revenue] / [cost]", "remainder([revenue], [cost])", "power([cost], -1)"] {
            holds(&format!("add [k] as {asked}"), backend, wanted);
        }
        for safe in ["[revenue] / 1000", "[revenue] / -2.5", "remainder([revenue], 7)", "power([cost], 2)", "[revenue] / rank([cost])"] {
            let word = wanted.split('(').next().expect("a word before the parenthesis");
            let word = if wanted.contains(".replace(") { ".replace(" } else { word };
            lacks(&format!("add [k] as {safe}"), backend, word);
        }
    }
    // One group's answer is a bare number to pandas, so the divisor is held as
    // a column to be asked, and what it divides stays the number it is.
    holds(
        "summarize [k] as total([revenue]) / total([cost])",
        "pandas",
        "d[\"revenue\"].sum(min_count=1) / pd.Series([d[\"cost\"].sum(min_count=1)], dtype=\"Float64\").replace(0, np.nan)",
    );
    holds("summarize [k] as total([revenue]) / 1000", "pandas", "[(d[\"revenue\"].sum(min_count=1) / 1000)]");
}
