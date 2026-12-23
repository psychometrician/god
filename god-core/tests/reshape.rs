//! The two reshaping verbs, end to end, over real tables.
//!
//! **The assertions are about rows, not about the query.** A pivot is exactly
//! the kind of thing where the generated SQL can look entirely reasonable and
//! return the wrong shape, so every test here reads what came back.
//!
//! Two of them run a query that is *supposed* to stop. `widen` is the first
//! place the grammar refuses from inside the query rather than from the gate,
//! because whether two rows want the same cell is a property of the data and the
//! checker never sees a row. A refusal that only exists in a comment is not one,
//! so those two execute for real and read the message.

use duckdb::Connection;
use god_core::{compile, Schema, Type};

/// A survey in the shape people actually receive one: a row per person, a column
/// per question. Small enough to work out by hand.
fn answers() -> Connection {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE TABLE answers (student VARCHAR, q1 BIGINT, q2 BIGINT, q3 BIGINT);
         INSERT INTO answers VALUES ('ann', 1, 2, 3), ('bob', 4, 5, 6);",
    )
    .expect("the fixture table");
    conn
}

/// The same survey already stacked, which is what `widen` reads.
fn stacked() -> Connection {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE TABLE marks (student VARCHAR, question VARCHAR, mark BIGINT);
         INSERT INTO marks VALUES
             ('ann', 'q1', 1), ('ann', 'q2', 2), ('bob', 'q1', 4);",
    )
    .expect("the fixture table");
    conn
}

fn describe(conn: &Connection, query: &str) -> Vec<(String, Type)> {
    let mut stmt = conn
        .prepare(&format!("DESCRIBE {query}"))
        .unwrap_or_else(|e| panic!("the query would not describe: {e}\n\n{query}\n"));
    stmt.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
        .expect("describe rows")
        .collect::<Result<Vec<_>, _>>()
        .expect("describe rows")
        .into_iter()
        .map(|(name, kind)| {
            let kind = match kind.split('(').next().unwrap_or("").trim() {
                "VARCHAR" | "TEXT" | "STRING" => Type::Text,
                "DOUBLE" | "FLOAT" | "REAL" | "DECIMAL" | "INTEGER" | "BIGINT" | "SMALLINT"
                | "TINYINT" | "HUGEINT" | "UBIGINT" | "UINTEGER" => Type::Number,
                "BOOLEAN" => Type::Truth,
                _ => Type::Unknown,
            };
            (name, kind)
        })
        .collect()
}

fn schema_of(conn: &Connection, table: &str) -> Schema {
    Schema::new(describe(conn, &format!("SELECT * FROM {table}")))
}

/// Run a pipeline and hand back the columns and the rows as text.
///
/// The engine's own account of the columns is compared against the checker's,
/// which is the assertion that matters most here: `widen` is the one verb whose
/// output schema the grammar has to *predict* rather than derive, so a
/// disagreement is exactly the defect this file exists to catch.
fn run(conn: &Connection, table: &str, pipeline: &str) -> (Vec<String>, Vec<Vec<String>>) {
    run_where(conn, table, pipeline, true)
}

/// The same, for a pipeline ending in a `widen` that declares nothing.
///
/// **That is the one case where the grammar does not claim to know the answer's
/// columns**, because they are in the data and the query has not run yet. The
/// checker hands back the columns it does know — the ones saying which rows go
/// together — and no step may follow, so a partial answer misleads nobody. This
/// helper exists so that the assertion in `run` can stay strict everywhere else
/// rather than being loosened to accommodate the one honest exception.
fn run_open(conn: &Connection, table: &str, pipeline: &str) -> (Vec<String>, Vec<Vec<String>>) {
    run_where(conn, table, pipeline, false)
}

fn run_where(
    conn: &Connection,
    table: &str,
    pipeline: &str,
    schema_is_known: bool,
) -> (Vec<String>, Vec<Vec<String>>) {
    let schema = schema_of(conn, table);
    let compiled = match compile(pipeline, &schema, "sql") {
        Ok(c) => c,
        Err(d) => panic!("\n{}\n", d.render(pipeline)),
    };

    let described = describe(conn, &compiled.text);
    let names: Vec<String> = described.iter().map(|(n, _)| n.clone()).collect();
    if schema_is_known {
        assert_eq!(
            names,
            compiled.schema.names(),
            "the checker and the engine disagree about the columns\n\n{}\n",
            compiled.text
        );
    } else {
        assert!(
            names.starts_with(&compiled.schema.names()),
            "the checker named columns the engine did not produce\n\n{}\n",
            compiled.text
        );
    }

    let count = names.len();
    let mut stmt = conn
        .prepare(&compiled.text)
        .unwrap_or_else(|e| panic!("the query would not prepare: {e}\n\n{}\n", compiled.text));
    let rows = stmt
        .query_map([], |row| {
            (0..count)
                .map(|i| {
                    Ok(match row.get_ref(i)? {
                        duckdb::types::ValueRef::Null => "missing".to_string(),
                        duckdb::types::ValueRef::Text(t) => String::from_utf8_lossy(t).to_string(),
                        other => format!("{:?}", duckdb::types::Value::from(other))
                            .replace("Double(", "")
                            .replace("BigInt(", "")
                            .replace("Int(", "")
                            .replace(')', ""),
                    })
                })
                .collect::<Result<Vec<String>, duckdb::Error>>()
        })
        .expect("rows")
        .collect::<Result<Vec<_>, _>>()
        .expect("rows");
    (names, rows)
}

/// The message a pipeline was refused with, whether the gate or the engine said
/// it. Both are refusals of the same sentence and a test should not have to care
/// which one spoke.
fn refusal(conn: &Connection, table: &str, pipeline: &str) -> String {
    let schema = schema_of(conn, table);
    let compiled = match compile(pipeline, &schema, "sql") {
        Ok(c) => c,
        Err(d) => return d.message,
    };
    match conn.prepare(&compiled.text).and_then(|mut s| {
        s.query_map([], |_| Ok(()))?.collect::<Result<Vec<_>, _>>()
    }) {
        Ok(_) => panic!("this was supposed to be refused and it ran:\n\n{pipeline}\n"),
        Err(e) => e.to_string(),
    }
}

#[test]
fn lengthen_gives_the_rows_worked_out_by_hand() {
    let conn = answers();
    let (names, rows) = run(&conn, "answers", "answers then lengthen [q1, q2, q3]");

    // The two new columns are called `name` and `value` with nothing said,
    // because those are the grammar's own words for what a column is called and
    // what it holds.
    assert_eq!(names, ["student", "name", "value"]);

    // Six rows, and each original row's new rows together: that is what ordering
    // by every column left to right buys, and it is what `cols_vary` is for
    // elsewhere.
    assert_eq!(
        rows,
        vec![
            vec!["ann", "q1", "1"],
            vec!["ann", "q2", "2"],
            vec!["ann", "q3", "3"],
            vec!["bob", "q1", "4"],
            vec!["bob", "q2", "5"],
            vec!["bob", "q3", "6"],
        ]
    );
}

/// **The two verbs are inverses, and this is the sentence that says so.**
///
/// It is worth a test rather than only a chapter: the defaults on both sides are
/// what make it spellable with no arguments at all, and a change to either one
/// breaks the property silently.
#[test]
fn the_round_trip_gives_back_the_table_it_started_from() {
    let conn = answers();
    let (before_names, before_rows) = run(&conn, "answers", "answers then sort [student]");
    let (after_names, after_rows) =
        run_open(&conn, "answers", "answers then lengthen [q1, q2, q3] then widen");

    assert_eq!(before_names, after_names);
    assert_eq!(before_rows, after_rows);
}

/// **A pivot with no value list names no step outside itself.** It runs a query
/// of its own first, to find the values, and DuckDB 2.0 runs that query outside
/// the `WITH` the pivot sits in, so a pivot naming an earlier step answered that
/// the step did not exist. This suite links DuckDB 1.5, which never minded, so
/// the shape is asserted here and the rows by the round trip above.
#[test]
fn a_widen_with_no_value_list_names_no_step_outside_its_pivot() {
    let schema = Schema::new([
        ("student", Type::Text),
        ("q1", Type::Number),
        ("q2", Type::Number),
    ]);
    let sql = compile(
        "answers then keep where [q1] > 0 then lengthen [q1, q2] then widen",
        &schema,
        "sql",
    )
    .expect("the sentence checks")
    .text;
    let (outer, inside) = sql.split_once(" AS (").expect("a WITH");
    assert_eq!(outer, "WITH step3", "the widen is the outer query's only step:\n{sql}");
    assert!(inside.contains("(WITH step0 AS"), "the steps before it are inside the pivot:\n{sql}");
}

/// The printed code puts the columns in the order `giving` names them, as the
/// query does. pandas' `unstack` sorts them and dplyr and polars take the order
/// they meet them in, so each printed answer agreed with the query only when the
/// data happened to fall in `giving`'s order. The test bed found it on corpus
/// sentences 48 to 50 and 105.
#[test]
fn printed_code_follows_the_column_order_giving_sets() {
    let schema = Schema::new([
        ("region", Type::Text),
        ("product", Type::Text),
        ("revenue", Type::Number),
    ]);
    let sentence = "sales then widen name [product], value [revenue] by [region] giving [Widget, Gadget]";
    let printed = |backend: &str| compile(sentence, &schema, backend).expect("the sentence checks").text;
    assert!(printed("dplyr").contains("select(region, Widget, Gadget)"), "{}", printed("dplyr"));
    assert!(printed("pandas").contains(".loc[:, [\"region\", \"Widget\", \"Gadget\"]]"), "{}", printed("pandas"));
    assert!(printed("polars").contains(".select([\"region\", \"Widget\", \"Gadget\"])"), "{}", printed("polars"));

    // And with no `giving` the order is the data's, so nothing is added.
    let open = compile("sales then widen name [product], value [revenue] by [region]", &schema, "dplyr")
        .expect("the sentence checks")
        .text;
    assert!(!open.contains("select("), "{open}");
}

/// **The printed code names a `widen`'s columns as the query does, its own
/// text and all** (2026-12-06). All four printers pivoted on the column alone,
/// so `"wk{week}"` named the columns `1` and `2`, and with `giving [wk1, wk2]`
/// selected columns nothing had made. pandas, polars and PySpark now work the
/// name out into a column first, writing a number whole by `to_text`'s rule,
/// so a week held as a double names `wk1` rather than `wk1.0`; dplyr hands
/// the pattern to `names_glue`. `parity/printed.py` runs the corpus's own.
#[test]
fn printed_code_keeps_a_names_own_text_round_its_columns() {
    let schema = Schema::new([
        ("student", Type::Text),
        ("week", Type::Number),
        ("term", Type::Text),
        ("mark", Type::Number),
    ]);
    let printed = |sentence: &str, backend: &str| compile(sentence, &schema, backend).expect("the sentence checks").text;
    let whole = r#"d["week"].map(lambda v: str(int(v)) if float(v).is_integer() and abs(v) < 1e15 else str(v), na_action="ignore").astype("string")"#;
    let whole_polars = r#"pl.when((pl.col("week") % 1 == 0) & (pl.col("week").abs() < 1e15)).then(pl.col("week").cast(pl.Int64, strict=False).cast(pl.String)).otherwise(pl.col("week").cast(pl.String))"#;
    let whole_spark = r#"F.when((F.col("week") == F.floor(F.col("week"))) & (F.abs(F.col("week")) < 1e15), F.col("week").cast("bigint").cast("string")).otherwise(F.col("week").cast("string"))"#;
    let whole_r = "{ifelse(week == floor(week) & abs(week) < 1e15, sprintf('%.0f', as.double(week)), as.character(week))}";
    for giving in ["", " giving [wk1, wk2]"] {
        let sentence = format!(r#"marks then widen name "wk{{week}}", value [mark] by [student]{giving}"#);
        let dplyr = printed(&sentence, "dplyr");
        assert!(dplyr.contains(&format!(r#"names_from = week, names_glue = "wk{whole_r}""#)), "{dplyr}");
        let pandas = printed(&sentence, "pandas");
        assert!(pandas.contains(&format!(r#".assign(name=lambda d: ("wk" + {whole}))"#)), "{pandas}");
        assert!(pandas.contains(r#".groupby(["student", "name"], dropna=False"#) && pandas.contains(r#".unstack("name")"#), "{pandas}");
        let polars = printed(&sentence, "polars");
        assert!(polars.contains(&format!(r#".with_columns(pl.concat_str([pl.lit("wk"), {whole_polars}]).alias("name"))"#)), "{polars}");
        assert!(polars.contains(r#".pivot(on="name", index=["student"], values="mark""#), "{polars}");
        let spark = printed(&sentence, "pyspark");
        assert!(spark.contains(&format!(r#".withColumn("name", F.concat(F.lit("wk"), {whole_spark}))"#)), "{spark}");
        let pivot = if giving.is_empty() { r#"pivot("name", [r[0] for r in d.groupBy("name")"# } else { r#"pivot("name", ["wk1", "wk2"])"# };
        assert!(spark.contains(pivot), "{spark}");
    }

    // Text after the part, and around a name in parts. `names_sep` is the
    // pattern only where nothing stands outside the parts.
    assert!(printed(r#"marks then widen name "{week}th", value [mark] by [student]"#, "dplyr").contains(&format!(r#"names_glue = "{whole_r}th""#)));
    assert!(printed(r#"marks then widen name "{week}th", value [mark] by [student]"#, "pandas").contains(&format!(r#"({whole} + "th")"#)));
    let parts = r#"marks then widen name "x{term}_{week}", value [mark] by [student]"#;
    let dplyr = printed(parts, "dplyr");
    assert!(dplyr.contains(&format!(r#"names_from = c(term, week), names_glue = "x{{term}}_{whole_r}""#)) && !dplyr.contains("names_sep"), "{dplyr}");
    assert!(printed(r#"marks then widen name "{term}_{student}", value [mark] by [week]"#, "dplyr").contains(r#"names_sep = "_""#));
    // A number among the parts is written whole in the glue, which
    // `names_sep` cannot do.
    let numbered = printed(r#"marks then widen name "{term}_{week}", value [mark] by [student]"#, "dplyr");
    assert!(numbered.contains(&format!(r#"names_glue = "{{term}}_{whole_r}""#)) && !numbered.contains("names_sep"), "{numbered}");
    let spark = printed(parts, "pyspark");
    assert!(spark.contains(r#"F.concat(F.lit("x"), F.col("term"), F.lit("_"), "#) && !spark.contains("concat_ws"), "{spark}");

    // A lone text column names the columns as it stands, as it always has.
    let plain = "marks then widen name [term], value [mark] by [student]";
    assert!(printed(plain, "pandas").contains(r#".unstack("term")"#), "{}", printed(plain, "pandas"));
    assert!(printed(plain, "polars").contains(r#"pivot(on="term""#), "{}", printed(plain, "polars"));
    assert!(printed(plain, "pyspark").contains(r#"pivot("term")"#), "{}", printed(plain, "pyspark"));
    assert!(!printed(plain, "dplyr").contains("names_glue"), "{}", printed(plain, "dplyr"));
}

/// **The printed code puts a `widen`'s columns in the order of the values they
/// are named from** (2026-12-06), as the query does: a number as a number, so
/// `wk1, wk2, wk10`, and a name in parts by its first part, then the next.
/// pandas, polars and PySpark each sorted the names they were handed, and a
/// name worked out as text sorts as text, `wk1, wk10, wk2`, so the corpus's
/// two `widen`s on `[cost]` came back in another order in all three. dplyr's
/// `names_sort` already sorted the values, and named 100000 `1e+05`.
/// `parity/printed.py` runs the corpus's own; these pin the shapes.
#[test]
fn printed_code_orders_a_widens_columns_by_what_names_them() {
    let schema = Schema::new([
        ("student", Type::Text),
        ("week", Type::Number),
        ("term", Type::Text),
        ("mark", Type::Number),
    ]);
    let printed = |sentence: &str, backend: &str| compile(sentence, &schema, backend).expect("the sentence checks").text;
    let whole = r#"d["week"].map(lambda v: str(int(v)) if float(v).is_integer() and abs(v) < 1e15 else str(v), na_action="ignore").astype("string")"#;
    let whole_polars = r#"pl.when((pl.col("week") % 1 == 0) & (pl.col("week").abs() < 1e15)).then(pl.col("week").cast(pl.Int64, strict=False).cast(pl.String)).otherwise(pl.col("week").cast(pl.String))"#;
    let whole_spark = r#"F.when((F.col("week") == F.floor(F.col("week"))) & (F.abs(F.col("week")) < 1e15), F.col("week").cast("bigint").cast("string")).otherwise(F.col("week").cast("string"))"#;
    let whole_r = "{ifelse(week == floor(week) & abs(week) < 1e15, sprintf('%.0f', as.double(week)), as.character(week))}";

    // The whole of each, for a name with a number in it.
    let weeks = r#"marks then widen name "wk{week}", value [mark] by [student]"#;
    assert_eq!(
        printed(weeks, "pandas"),
        format!(
            r#"(marks
    .assign(name=lambda d: ("wk" + {whole}))
    .assign(name=lambda d: pd.Categorical(d["name"], categories=d.sort_values(["week"])["name"].unique()))
    .groupby(["student", "name"], dropna=False, observed=True)["mark"].agg("first")
    .unstack("name")
    .reset_index()
    .rename_axis(columns=None))"#
        )
    );
    assert_eq!(
        printed(weeks, "polars"),
        format!(
            r#"(marks
    .with_columns(pl.concat_str([pl.lit("wk"), {whole_polars}]).alias("name"))
    .sort(["week"])
    .pivot(on="name", index=["student"], values="mark")
    .sort(["student"], nulls_last=True))"#
        )
    );
    assert_eq!(
        printed(weeks, "pyspark"),
        format!(
            r#"(marks
    .withColumn("name", F.concat(F.lit("wk"), {whole_spark}))
    .transform(lambda d: d.groupBy("student").pivot("name", [r[0] for r in d.groupBy("name").agg(F.min("week").alias("week")).orderBy("week").collect()]).agg(F.first("mark")))
    .orderBy(F.col("student").asc_nulls_last()))"#
        )
    );
    assert_eq!(
        printed(weeks, "dplyr"),
        format!(
            r#"marks |>
  pivot_wider(id_cols = student, names_from = week, names_glue = "wk{whole_r}", values_from = mark, names_sort = TRUE) |>
  arrange(student)"#
        )
    );

    // A name in parts is ordered by its first part, then the next, and listed
    // once each in Spark's list, by the smallest of each part.
    let parts = r#"marks then widen name "{term}_{week}", value total([mark]) by [student]"#;
    assert!(printed(parts, "pandas").contains(r#"d.sort_values(["term", "week"])["name"].unique()"#), "{}", printed(parts, "pandas"));
    assert!(printed(parts, "polars").contains(".sort([\"term\", \"week\"])\n    .pivot("), "{}", printed(parts, "polars"));
    let spark = printed(parts, "pyspark");
    assert!(
        spark.contains(r#"d.groupBy("name").agg(F.min("term").alias("term"), F.min("week").alias("week")).orderBy("term", "week").collect()"#),
        "{spark}"
    );

    // A value that reads the rows in order keeps its cell's order through
    // polars' sort, which keeps ties only when asked.
    let first = r#"marks then sort [mark] then widen name "wk{week}", value first([mark]) by [student]"#;
    assert!(printed(first, "polars").contains(r#".sort(["week"], maintain_order=True)"#), "{}", printed(first, "polars"));

    // A cell worked out first is grouped inside Spark's `transform`, where the
    // frame still holds the week; pandas' `apply` is asked of observed groups.
    let computed = r#"marks then widen name "wk{week}", value total([mark]) + 1 by [student]"#;
    let spark = printed(computed, "pyspark");
    assert!(
        spark.contains(r#".transform(lambda d: d.groupBy("student", "name").agg((F.sum(F.col("mark")) + 1).alias("value")).groupBy("student").pivot("name", [r[0] for r in d.groupBy("name")"#),
        "{spark}"
    );
    assert!(printed(computed, "pandas").contains(r#".groupby(["student", "name"], dropna=False, observed=True).apply("#), "{}", printed(computed, "pandas"));

    // A lone number column is ordered the same way, and dplyr writes it whole.
    let bare = "marks then widen name [week], value [mark] by [student]";
    assert!(printed(bare, "dplyr").contains(&format!(r#"names_from = week, names_glue = "{whole_r}""#)), "{}", printed(bare, "dplyr"));
    assert!(printed(bare, "polars").contains(".sort([\"week\"])\n    .pivot("), "{}", printed(bare, "polars"));

    // `giving` sets the order itself, so none of this is written.
    let given = r#"marks then widen name "wk{week}", value [mark] by [student] giving [wk1, wk2]"#;
    assert!(!printed(given, "pandas").contains("Categorical") && !printed(given, "pandas").contains("observed"), "{}", printed(given, "pandas"));
    assert!(!printed(given, "polars").contains(".sort([\"week\"])"), "{}", printed(given, "polars"));
    assert!(printed(given, "pyspark").contains(r#".groupBy("student").pivot("name", ["wk1", "wk2"])"#) && !printed(given, "pyspark").contains("transform"), "{}", printed(given, "pyspark"));

    // A lone text column sorts the same as text or as itself, so its printed
    // code is what it was.
    let plain = "marks then widen name [term], value [mark] by [student]";
    assert_eq!(
        printed(plain, "pandas"),
        r#"(marks
    .groupby(["student", "term"], dropna=False)["mark"].agg("first")
    .unstack("term")
    .reset_index()
    .rename_axis(columns=None))"#
    );
    assert_eq!(
        printed(plain, "polars"),
        r#"(marks
    .pivot(on="term", index=["student"], values="mark", sort_columns=True)
    .sort(["student"], nulls_last=True))"#
    );
    assert_eq!(
        printed(plain, "pyspark"),
        r#"(marks
    .groupBy("student").pivot("term").agg(F.first("mark"))
    .orderBy(F.col("student").asc_nulls_last()))"#
    );
}

#[test]
fn a_pattern_splits_one_name_into_two_columns() {
    let conn = Connection::open_in_memory().expect("a database");
    conn.execute_batch(
        "CREATE TABLE t (id BIGINT, q1_2020 BIGINT, q1_2021 BIGINT);
         INSERT INTO t VALUES (1, 10, 11);",
    )
    .expect("the fixture");

    let (names, rows) = run(
        &conn,
        "t",
        r#"t then lengthen all_but [id] as name "{question}_{year}", value [answer]"#,
    );
    assert_eq!(names, ["id", "question", "year", "answer"]);
    assert_eq!(rows, vec![vec!["1", "q1", "2020", "10"], vec!["1", "q1", "2021", "11"]]);
}

/// `{value}` is tidyr's `.value`, and it is the piece of `pivot_longer` people
/// reliably have to look up twice. Here it is the word the grammar already uses.
#[test]
fn the_value_piece_makes_one_column_for_each_thing_measured() {
    let conn = Connection::open_in_memory().expect("a database");
    conn.execute_batch(
        "CREATE TABLE r (id BIGINT, x_mean DOUBLE, x_sd DOUBLE, y_mean DOUBLE, y_sd DOUBLE);
         INSERT INTO r VALUES (1, 1.0, 0.5, 2.0, 0.25);",
    )
    .expect("the fixture");

    let (names, rows) =
        run(&conn, "r", r#"r then lengthen all_but [id] as name "{sensor}_{value}""#);
    assert_eq!(names, ["id", "sensor", "mean", "sd"]);
    assert_eq!(rows, vec![vec!["1", "x", "1.0", "0.5"], vec!["1", "y", "2.0", "0.25"]]);
}

/// The fourth place the vocabulary applies this rule, after `join`'s keys,
/// `fill_missing`'s filler and `first_present`'s arguments.
#[test]
fn stacking_two_kinds_of_column_is_refused() {
    let conn = answers();
    let message = refusal(&conn, "answers", "answers then lengthen [student, q1]");
    assert!(
        message.contains("two kinds of thing in one column"),
        "the message does not say what is wrong: {message}"
    );
    assert!(
        message.contains("[student]") && message.contains("[q1]"),
        "the message does not name both columns: {message}"
    );
}

/// **The refusal `pivot_wider` will not make.** It warns and hands back a
/// list-column, which keeps the pipeline running and gives downstream a shape
/// nothing expects.
#[test]
fn two_rows_wanting_one_cell_stops_the_query() {
    let conn = stacked();
    conn.execute_batch("INSERT INTO marks VALUES ('ann', 'q1', 99);")
        .expect("a second answer for one cell");

    let message = refusal(
        &conn,
        "marks",
        "marks then widen name [question], value [mark] by [student]",
    );
    assert!(
        message.contains("two rows want the same cell"),
        "the message does not name the collision: {message}"
    );
    assert!(
        message.contains("value average(...)"),
        "the message does not name the fix: {message}"
    );
    // The manual prints this message, so it is held to the book's rules too.
    assert!(!message.contains('—'), "a refusal the book prints has an em dash in it");
}

/// The same data with an aggregate written: the collision was a question, and
/// answering it is a value rather than a new word.
#[test]
fn an_aggregate_says_what_to_do_about_the_collision() {
    let conn = stacked();
    conn.execute_batch("INSERT INTO marks VALUES ('ann', 'q1', 99);")
        .expect("a second answer for one cell");

    let (names, rows) = run(
        &conn,
        "marks",
        "marks then widen name [question], value average([mark]) by [student] giving [q1, q2]",
    );
    assert_eq!(names, ["student", "q1", "q2"]);
    assert_eq!(rows, vec![vec!["ann", "50.0", "2.0"], vec!["bob", "4.0", "missing"]]);
}

/// Declaring a schema the data then contradicts is worse than not declaring one,
/// so the value that was left out stops the query instead of vanishing from it.
#[test]
fn a_value_that_giving_does_not_list_stops_the_query() {
    let conn = stacked();
    let message = refusal(
        &conn,
        "marks",
        "marks then widen name [question], value [mark] by [student] giving [q1]",
    );
    assert!(
        message.contains("`giving` does not list"),
        "the message does not say what happened: {message}"
    );
}

/// A missing name is refused for the reason an unlisted one is: a column is
/// named by a value, a missing value names none, and the row would vanish
/// without a word. Before 2026-10-01 it did, in both shapes: `PIVOT` ignores a
/// null name and the declared shape's `FILTER`s never match one.
#[test]
fn a_row_with_no_name_stops_the_query() {
    let conn = stacked();
    conn.execute_batch("INSERT INTO marks VALUES ('bob', NULL, 7);")
        .expect("a mark with no question");

    for sentence in [
        "marks then widen name [question], value [mark] by [student]",
        "marks then widen name [question], value [mark] by [student] giving [q1, q2]",
        "marks then widen name [question], value average([mark]) by [student] giving [q1, q2]",
    ] {
        let message = refusal(&conn, "marks", sentence);
        assert!(
            message.contains("a row has no `question`") && message.contains("drop_missing [question]"),
            "the message does not say what happened or what to write: {message}"
        );
        assert!(!message.contains('—'), "a refusal the book prints has an em dash in it");
    }

    // Saying what to do about it is a step, and the row comes back named.
    let (names, rows) = run(
        &conn,
        "marks",
        "marks then fill_missing [question] as \"none\" then widen name [question], value [mark] by [student] giving [q1, q2, none]",
    );
    assert_eq!(names, ["student", "q1", "q2", "none"]);
    assert_eq!(
        rows,
        vec![vec!["ann", "1", "2", "missing"], vec!["bob", "4", "missing", "7"]]
    );
}

#[test]
fn empty_cells_are_missing_unless_something_says_otherwise() {
    let conn = stacked();
    let (_, plain) = run(
        &conn,
        "marks",
        "marks then widen name [question], value [mark] by [student] giving [q1, q2]",
    );
    assert_eq!(plain, vec![vec!["ann", "1", "2"], vec!["bob", "4", "missing"]]);

    let (_, filled) = run(
        &conn,
        "marks",
        "marks then widen name [question], value [mark] by [student] missing 0 giving [q1, q2]",
    );
    assert_eq!(filled, vec![vec!["ann", "1", "2"], vec!["bob", "4", "0"]]);
}

/// The whole reason `giving` exists: with the columns written down, everything
/// after a `widen` is checked by exactly the code that checks everything else.
#[test]
fn a_widen_that_declares_can_be_carried_on_from() {
    let conn = stacked();
    let (names, rows) = run(
        &conn,
        "marks",
        "marks then widen name [question], value [mark] by [student] missing 0 giving [q1, q2] then add [gain] as [q2] - [q1]",
    );
    assert_eq!(names, ["student", "q1", "q2", "gain"]);
    assert_eq!(rows, vec![vec!["ann", "1", "2", "1"], vec!["bob", "4", "0", "-4"]]);
}

#[test]
fn a_step_after_a_bare_widen_is_refused_and_names_the_fix() {
    let conn = stacked();
    let message = refusal(
        &conn,
        "marks",
        "marks then widen name [question], value [mark] by [student] then take 1",
    );
    assert!(
        message.contains("giving [q1, q2, q3]"),
        "the message does not name the fix: {message}"
    );
}

/// One clause needing another, rather than a rule of its own: saying what an
/// empty cell holds means knowing which cells there are.
#[test]
fn filling_empty_cells_needs_the_columns_named() {
    let conn = stacked();
    let message = refusal(
        &conn,
        "marks",
        "marks then widen name [question], value [mark] by [student] missing 0",
    );
    assert!(
        message.contains("which cells there are"),
        "the message does not explain the tie: {message}"
    );
}

/// The three ways `pick` chooses columns are the three ways `lengthen` chooses
/// them, which is what made the commonest reshaping of all cost nothing.
#[test]
fn lengthen_chooses_columns_the_way_pick_does() {
    let conn = answers();
    let listed = run(&conn, "answers", "answers then lengthen [q1, q2, q3]");
    let inverted = run(&conn, "answers", "answers then lengthen all_but [student]");
    let matched = run(&conn, "answers", r#"answers then lengthen where name starts "q""#);

    assert_eq!(listed, inverted);
    assert_eq!(listed, matched);
}

/// A pattern that matches nothing is a typo every time, and an empty answer is
/// not a useful one.
#[test]
fn a_column_that_does_not_fit_the_pattern_is_refused() {
    let conn = answers();
    let message = refusal(
        &conn,
        "answers",
        r#"answers then lengthen [q1, q2, q3] as name "{a}_{b}", value [v]"#,
    );
    assert!(
        message.contains("does not look like"),
        "the message does not say what failed: {message}"
    );
}

/// The defaults walk straight into this, so it has its own message: a table with
/// a column called `name` is exactly the table `lengthen [a, b]` would give two
/// of.
#[test]
fn making_a_column_the_table_already_has_is_refused() {
    let conn = Connection::open_in_memory().expect("a database");
    conn.execute_batch(
        "CREATE TABLE t (name VARCHAR, q1 BIGINT, q2 BIGINT); INSERT INTO t VALUES ('a', 1, 2);",
    )
    .expect("the fixture");

    let message = refusal(&conn, "t", "t then lengthen [q1, q2]");
    assert!(
        message.contains("already has a column called `name`"),
        "the message does not name the clash: {message}"
    );
    // Only the clause that makes the clash is renamed: the default `value`
    // is not on the table, so the fix leaves it as it is.
    assert!(
        message.contains("`lengthen [q1, q2] as name [question]`"),
        "the message does not name the fix: {message}"
    );
}

/// **Every printer names a widened column as the query does** (2026-12-06):
/// a whole number whole however R stores it, and a truth `true` or `false`.
/// bit64's whole numbers, which a DBI connection hands back for
/// `bigint = "integer64"`, are doubles' bits under another class, so
/// `sprintf('%.0f', ...)` wrote every name as `wk0` and tidyr stopped on names
/// that were not unique; glue wrote a truth `TRUE`, and pandas, pivoting on the
/// column as it stood, Python's `True`.
#[test]
fn a_widened_name_is_written_as_the_query_writes_it() {
    let schema = Schema::new([
        ("region", Type::Text),
        ("week", Type::Number),
        ("flag", Type::Truth),
        ("revenue", Type::Number),
    ]);
    let printed = |sentence: &str, backend: &str| compile(sentence, &schema, backend).expect("legal").text;
    let dplyr = printed("sales then widen name \"wk{week}\", value total([revenue]) by [region]", "dplyr");
    assert!(dplyr.contains("sprintf('%.0f', as.double(week))"), "{dplyr}");
    let bare = printed("sales then widen name [week], value total([revenue]) by [region]", "dplyr");
    assert!(bare.contains("as.double(week)"), "{bare}");
    for (sentence, glue) in [
        ("sales then widen name \"f{flag}\", value total([revenue]) by [region]", "names_glue = \"f{ifelse(flag, 'true', 'false')}\""),
        ("sales then widen name [flag], value total([revenue]) by [region]", "names_glue = \"{ifelse(flag, 'true', 'false')}\""),
    ] {
        let dplyr = printed(sentence, "dplyr");
        assert!(dplyr.contains(glue), "{glue}\n  {dplyr}");
    }
    let pandas = printed("sales then widen name [flag], value total([revenue]) by [region]", "pandas");
    assert!(pandas.contains(".assign(name=lambda d: d[\"flag\"].map({True: \"true\", False: \"false\"}).astype(\"string\"))"), "{pandas}");
    // polars and Spark already name the columns `true` and `false`, and pivot
    // on the column as before.
    let polars = printed("sales then widen name [flag], value total([revenue]) by [region]", "polars");
    assert!(polars.contains(".pivot(on=\"flag\""), "{polars}");
}

/// **`missing` fills every empty cell of the new columns, and nothing else**
/// (2026-12-06). dplyr's `values_fill` fills only a cell no row reached, so a
/// cell whose rows held only holes stayed `NA` where the query writes the
/// filler; polars' `fill_null` and Spark's `na.fill` on the whole frame filled a
/// `by` column's hole too, wherever the filler was text.
#[test]
fn missing_fills_the_new_columns_and_nothing_else() {
    let schema = Schema::new([
        ("region", Type::Text),
        ("product", Type::Text),
        ("k", Type::Number),
        ("t", Type::Text),
        ("revenue", Type::Number),
    ]);
    let printed = |sentence: &str, backend: &str| compile(sentence, &schema, backend).expect("legal").text;
    let total = "sales then widen name [product], value total([revenue]) by [region] missing 0 giving [a, b]";
    let joined = "sales then sort [k] then widen name [product], value join_rows([t], \"|\") by [region] missing \"none\" giving [a, b]";
    let dplyr = printed(total, "dplyr");
    assert!(dplyr.contains("mutate(across(c(a, b), \\(x) coalesce(x, 0)))") && !dplyr.contains("values_fill"), "{dplyr}");
    let dplyr = printed(joined, "dplyr");
    assert!(dplyr.contains("mutate(across(c(a, b), \\(x) coalesce(x, \"none\")))"), "{dplyr}");
    let polars = printed(joined, "polars");
    assert!(polars.contains(".with_columns(pl.col([\"a\", \"b\"]).fill_null(\"none\"))"), "{polars}");
    let pyspark = printed(joined, "pyspark");
    assert!(pyspark.contains(".na.fill(\"none\", subset=[\"`a`\", \"`b`\"])"), "{pyspark}");
    // A count already fills with 0, as it did.
    let counted = printed("sales then widen name [product], value row_count() by [region] missing 0 giving [a, b]", "dplyr");
    assert!(counted.contains("values_fill = 0") && !counted.contains("coalesce"), "{counted}");
}

/// **A printed `lengthen` holds its work under names the table does not have**
/// (2026-12-06). It used `name`, `value` and `__value` whatever the table held,
/// so a table with a column called `name` had it stacked over, and polars
/// stopped on a duplicate column. And PySpark's `F.split_part` takes three
/// columns, so its separator and place are in `F.lit`: a bare `"_"` was read as
/// a column and a bare `1` refused.
#[test]
fn a_printed_lengthen_holds_its_work_under_names_of_its_own() {
    let schema = Schema::new([
        ("name", Type::Text),
        ("value", Type::Number),
        ("__value", Type::Text),
        ("a_2020", Type::Number),
        ("a_2021", Type::Number),
    ]);
    let printed = |sentence: &str, backend: &str| compile(sentence, &schema, backend).expect("legal").text;
    let both = "sales then lengthen [a_2020, a_2021] as name \"{medium}_{value}\"";
    let pandas = printed(both, "pandas");
    assert!(pandas.contains("var_name=\"name_1\", value_name=\"value_1\"") && pandas.contains(".unstack(\"__value_1\")"), "{pandas}");
    let polars = printed(both, "polars");
    assert!(polars.contains("variable_name=\"name_1\", value_name=\"value_1\"") && polars.contains("pivot(on=\"__value_1\""), "{polars}");
    let pyspark = printed(both, "pyspark");
    for held in [
        "variableColumnName=\"name_1\", valueColumnName=\"value_1\"",
        ".withColumn(\"medium\", F.split_part(F.col(\"name_1\"), F.lit(\"_\"), F.lit(1)))",
        ".withColumn(\"__value_1\", F.split_part(F.col(\"name_1\"), F.lit(\"_\"), F.lit(2)))",
        ".pivot(\"__value_1\", [\"2020\", \"2021\"]).agg(F.first(\"value_1\"))",
    ] {
        assert!(pyspark.contains(held), "{held}\n  {pyspark}");
    }
}
