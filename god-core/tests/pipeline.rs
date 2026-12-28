//! A pipeline, end to end, over a real table.
//!
//! **These tests read the rows that came back.** Asserting on the generated SQL
//! would be checking a proxy: the query can be exactly what was expected and the
//! answer still wrong, and a suite built on proxies passes for years while the
//! thing it covers is broken. So every assertion here is about the table — its
//! rows, the order of its columns, and the values in them.
//!
//! The schema comes from the engine rather than from a literal in the test, by
//! asking DuckDB to describe the table. That is the path a real host takes, and
//! writing it out by hand here would test a fiction.

use duckdb::Connection;
use god_core::check::Tables;
use god_core::{compile, compile_tables, Held, Schema, Type};

/// The table every test in this file runs against.
///
/// Small enough to work out by hand, and shaped so the arithmetic is checkable:
/// four West rows across two products, and one East row that the first step has
/// to remove.
fn sales() -> Connection {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE TABLE sales (
             region  VARCHAR,
             product VARCHAR,
             revenue DOUBLE,
             cost    DOUBLE
         );
         INSERT INTO sales VALUES
             ('West', 'Widget', 100, 40),
             ('West', 'Widget', 200, 50),
             ('West', 'Gadget', 300, 100),
             ('West', 'Gadget', 150, 50),
             ('East', 'Widget', 500, 100);",
    )
    .expect("the fixture table");
    conn
}

/// What a query returns, asked of the engine without running it.
///
/// This is the path a host takes to hand the grammar a schema, so the tests use
/// it rather than writing the columns out as a literal. A literal would agree
/// with the checker forever, including on the day the table changed.
fn describe(conn: &Connection, query: &str) -> Vec<(String, Type)> {
    let mut stmt = conn
        .prepare(&format!("DESCRIBE {query}"))
        .unwrap_or_else(|e| panic!("the query would not describe: {e}\n\n{query}\n"));
    stmt.query_map([], |row| {
        let name: String = row.get(0)?;
        let kind: String = row.get(1)?;
        Ok((name, kind))
    })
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
            "DATE" | "TIMESTAMP" | "TIMESTAMP_NS" => Type::Date,
            _ => Type::Unknown,
        };
        (name, kind)
    })
    .collect()
}

fn schema_of(conn: &Connection, table: &str) -> Schema {
    Schema::new(describe(conn, &format!("SELECT * FROM {table}")))
}

/// Run a pipeline and hand back the column names and the rows as text, so a test
/// can compare the whole table in one assertion.
fn run(conn: &Connection, pipeline: &str) -> (Vec<String>, Vec<Vec<String>>) {
    run_on(conn, pipeline, "sales")
}

/// The same, for a pipeline whose table is not the fixture. A qualified name is
/// the case that needs it: the schema has to be asked for under the name the
/// sentence used.
fn run_on(
    conn: &Connection,
    pipeline: &str,
    table: &str,
) -> (Vec<String>, Vec<Vec<String>>) {
    let schema = schema_of(conn, table);
    let compiled = match compile(pipeline, &schema, "sql") {
        Ok(c) => c,
        Err(d) => panic!("\n{}\n", d.render(pipeline)),
    };

    // The engine's own account of what the query returns, name and type, without
    // running it. Both are compared against the checker's account below: if the
    // grammar and the engine disagree about the shape of the answer, that is a
    // defect in the grammar and this is where it surfaces.
    let described = describe(conn, &compiled.text);
    let names: Vec<String> = described.iter().map(|(n, _)| n.clone()).collect();
    let count = described.len();

    assert_eq!(
        names,
        compiled.schema.names(),
        "the checker and the engine disagree about the columns"
    );
    let engine_types: Vec<Type> = described.iter().map(|(_, t)| *t).collect();
    let checked_types: Vec<Type> = compiled.schema.columns.iter().map(|(_, t)| *t).collect();
    for ((name, engine), checked) in names.iter().zip(&engine_types).zip(&checked_types) {
        if *checked != Type::Unknown && *engine != Type::Unknown {
            assert_eq!(
                checked, engine,
                "the checker says `{name}` is {} and the engine says it is {}",
                checked.name(),
                engine.name()
            );
        }
    }

    let mut stmt = conn.prepare(&compiled.text).unwrap_or_else(|e| {
        panic!("the query would not prepare: {e}\n\n{}\n", compiled.text)
    });

    let rows = stmt
        .query_map([], |row| {
            (0..count)
                .map(|i| {
                    // Read every column as whatever it is and render it the same
                    // way, so a test compares tables rather than types.
                    Ok(match row.get_ref(i)? {
                        duckdb::types::ValueRef::Null => "missing".to_string(),
                        duckdb::types::ValueRef::Text(t) => {
                            String::from_utf8_lossy(t).to_string()
                        }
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

/// The sentence the whole grammar is built around, run for real.
#[test]
fn the_pipeline_returns_the_table_worked_out_by_hand() {
    let conn = sales();
    let (columns, rows) = run(
        &conn,
        r#"sales
             then keep where [region] is "West"
             then add [margin] as [revenue] - [cost]
             then summarize [margin] as total([margin]), [orders] as row_count() by [product]
             then sort [margin] descending
             then take 10"#,
    );

    // West only: Gadget is (300-100) + (150-50) = 300 over two orders; Widget is
    // (100-40) + (200-50) = 210 over two. The East row is gone, and Gadget sorts
    // first because 300 is larger.
    assert_eq!(columns, vec!["product", "margin", "orders"]);
    assert_eq!(
        rows,
        vec![
            vec!["Gadget".to_string(), "300.0".to_string(), "2".to_string()],
            vec!["Widget".to_string(), "210.0".to_string(), "2".to_string()],
        ]
    );
}

#[test]
fn columns_come_back_in_the_order_they_were_asked_for() {
    let conn = sales();
    let (columns, rows) = run(
        &conn,
        r#"sales then keep where [region] is "East" then pick [cost, product]"#,
    );
    assert_eq!(columns, vec!["cost", "product"]);
    assert_eq!(rows, vec![vec!["100.0".to_string(), "Widget".to_string()]]);
}

#[test]
fn all_but_drops_the_columns_it_names_and_keeps_the_rest() {
    let conn = sales();
    let (columns, _) = run(
        &conn,
        "sales then pick all_but [cost, revenue]",
    );
    assert_eq!(columns, vec!["region", "product"]);
}

#[test]
fn add_replaces_a_column_rather_than_producing_it_twice() {
    let conn = sales();
    let (columns, rows) = run(
        &conn,
        r#"sales
             then keep where [region] is "East"
             then add [cost] as [cost] * 2
             then pick [product, cost]"#,
    );
    assert_eq!(columns, vec!["product", "cost"]);
    assert_eq!(rows, vec![vec!["Widget".to_string(), "200.0".to_string()]]);
}

/// An aggregate written in `add` spans the group and comes back to every row in
/// it, which is what makes a share one idea rather than a second verb.
#[test]
fn an_aggregate_in_add_broadcasts_over_the_group() {
    let conn = sales();
    let (columns, rows) = run(
        &conn,
        r#"sales
             then keep where [region] is "West"
             then add [product_total] as total([revenue]) by [product]
             then pick [product, revenue, product_total]
             then sort [revenue]"#,
    );
    assert_eq!(columns, vec!["product", "revenue", "product_total"]);
    assert_eq!(
        rows,
        vec![
            vec!["Widget".to_string(), "100.0".to_string(), "300.0".to_string()],
            vec!["Gadget".to_string(), "150.0".to_string(), "450.0".to_string()],
            vec!["Widget".to_string(), "200.0".to_string(), "300.0".to_string()],
            vec!["Gadget".to_string(), "300.0".to_string(), "450.0".to_string()],
        ]
    );
}

#[test]
fn a_set_of_choices_matches_any_of_them() {
    let conn = sales();
    let (_, rows) = run(
        &conn,
        r#"sales
             then keep where [product] is in {"Gadget"}
             then summarize [n] as row_count() by [region]"#,
    );
    assert_eq!(rows, vec![vec!["West".to_string(), "2".to_string()]]);
}

#[test]
fn summarizing_with_no_groups_returns_one_row() {
    let conn = sales();
    let (columns, rows) = run(
        &conn,
        "sales then summarize [orders] as row_count(), [biggest] as largest([revenue])",
    );
    assert_eq!(columns, vec!["orders", "biggest"]);
    assert_eq!(rows, vec![vec!["5".to_string(), "500.0".to_string()]]);
}

/// Groups come back in a settled order, every time.
///
/// `GROUP BY` promises nothing about row order, so a hash aggregation yields
/// groups in whatever order its table happens to hold — which differs between
/// two runs of the same pipeline, never mind between two hosts. This was found
/// by running one sentence in R and in Python and getting the same rows in a
/// different order, which is the kind of defect that hides for a long time
/// because every individual run looks fine.
#[test]
fn summarizing_returns_its_groups_in_order() {
    let conn = sales();
    let (_, rows) = run(&conn, "sales then summarize [n] as row_count() by [product]");
    assert_eq!(
        rows,
        vec![
            vec!["Gadget".to_string(), "2".to_string()],
            vec!["Widget".to_string(), "3".to_string()],
        ]
    );

    // Several grouping columns order by all of them, left to right.
    let (_, rows) = run(&conn, "sales then summarize [n] as row_count() by [region, product]");
    assert_eq!(
        rows.iter().map(|r| r[..2].join("/")).collect::<Vec<_>>(),
        vec!["East/Widget", "West/Gadget", "West/Widget"]
    );
}

/// The guard has to be able to fail. A pipeline whose expected answer is wrong
/// on purpose proves the assertions above are measuring the rows and not merely
/// running without complaint.
#[test]
#[should_panic(expected = "assertion")]
fn the_row_assertions_can_fail() {
    let conn = sales();
    let (_, rows) = run(&conn, "sales then take 1");
    assert_eq!(rows, vec![vec!["this is not what the table holds".to_string()]]);
}

/// A table named in parts is found, which is what a catalog needs.
///
/// **The mistake this covers reads perfectly and cannot work.** Quoting the
/// whole of `sch.orders` names one table whose name contains a dot, and no
/// catalog has one, so the query parses and then fails looking for something
/// that was never there. Each part is an identifier of its own.
///
/// It runs rather than reading the SQL, for the reason the header gives: the
/// query can look exactly right and the answer still be wrong. Here the engine
/// settles it by finding the table or not.
#[test]
fn a_table_named_in_parts_is_found() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE SCHEMA sch;
         CREATE TABLE sch.orders (product VARCHAR, revenue DOUBLE);
         INSERT INTO sch.orders VALUES ('Widget', 100), ('Gadget', 300);",
    )
    .expect("the fixture schema and table");

    let (_, rows) = run_on(&conn, "sch.orders then sort [revenue] descending then take 1", "sch.orders");
    assert_eq!(rows, vec![vec!["Gadget".to_string(), "300.0".to_string()]]);

    // And three parts, which is the shape a warehouse catalog uses. `memory` is
    // the name DuckDB gives the database an in-memory connection opens.
    let (_, rows) = run_on(&conn, "memory.sch.orders then sort [revenue] then take 1", "memory.sch.orders");
    assert_eq!(rows, vec![vec!["Widget".to_string(), "100.0".to_string()]]);
}

/// A dot joins a name only where a table is named.
///
/// The four positions that read a table accept one. Everywhere else the dot
/// means what it always meant, which is nothing, and the grammar says so.
/// A quoted table name is told the quotes are the trouble, and shown unquoted.
#[test]
fn a_quoted_table_name_says_quotes_are_for_text() {
    let columns = Schema::new([("a", Type::Number)]);
    // The reader's own sentence with the quotes off, steps and all.
    let refused = compile(r#""sales" then take 1"#, &columns, "sql").err().expect("refused");
    assert!(refused.message.contains("Quotes are for text: `sales then take 1`"), "{}", refused.message);
    // A name that cannot be written plainly is told so, with one that can.
    let refused = compile(r#""my sales" then take 1"#, &columns, "sql").err().expect("refused");
    assert!(refused.message.contains("`my sales` cannot be"), "{}", refused.message);
    assert!(refused.message.contains("`my_sales then take 1`"), "{}", refused.message);
    let refused = compile(r#""2024" then take 1"#, &columns, "sql").err().expect("refused");
    assert!(refused.message.contains("`table_2024 then take 1`"), "{}", refused.message);
    // A number unquoted is told the same, where it was given `take 10`.
    let refused = compile("3 then take 1", &columns, "sql").err().expect("refused");
    assert!(refused.message.ends_with("`table_3 then take 1`"), "{}", refused.message);
    // And a name in parentheses, without them.
    let refused = compile("(sales) then take 1", &columns, "sql").err().expect("refused");
    assert!(refused.message.ends_with("Parentheses group the parts of a value: `sales then take 1`"), "{}", refused.message);
    for followed in ["my_sales then take 1", "table_2024 then take 1", "table_3 then take 1", "sales then take 1"] {
        compile(followed, &columns, "sql").expect("the name it offers is a name");
    }
}

#[test]
fn a_dot_outside_a_table_name_is_still_refused() {
    let columns = Schema::new([("a", Type::Number)]);

    // A value is not a name, so this is the message it always gave.
    let refused = compile("t then keep where [a] > x.y", &columns, "sql")
        .err()
        .expect("a dot in an expression is not a table name");
    assert!(
        refused.message.contains("bare word"),
        "the message changed: {}",
        refused.message
    );

    // **The word after the dot is looked at before the dot is taken.** `then` is
    // an ordinary word to the lexer, so without that lookahead this reads as a
    // table called `t.then` and the error lands on the next step instead.
    let refused = compile("t. then take 3", &columns, "sql")
        .err()
        .expect("a dot with no part after it is not a name");
    assert!(
        refused.message.contains("names a table in parts"),
        "the message did not name the real problem: {}",
        refused.message
    );
}

/// `add_combinations` makes the absent combination appear, and nothing else.
///
/// **The fixture holds four of the six combinations**: West sells Widgets and
/// Gadgets, East sells only Widgets, and neither region sells Gizmos, so the two
/// absent pairs are East/Gadget and both Gizmos — five products across two
/// regions is not the shape here. Written out rather than counted, because a
/// test that computes its own expectation agrees with a broken engine.
#[test]
fn add_combinations_adds_the_pairs_that_were_missing() {
    let conn = sales();
    let (columns, rows) = run(
        &conn,
        "sales then add_combinations [region, product] then pick [region, product, revenue]",
    );

    assert_eq!(columns, vec!["region", "product", "revenue"]);

    // The five rows that were there, in the order they were in, then the one
    // that was not. Nothing is touched, reordered or filled in.
    assert_eq!(
        rows,
        vec![
            vec!["West".to_string(), "Widget".to_string(), "100.0".to_string()],
            vec!["West".to_string(), "Widget".to_string(), "200.0".to_string()],
            vec!["West".to_string(), "Gadget".to_string(), "300.0".to_string()],
            vec!["West".to_string(), "Gadget".to_string(), "150.0".to_string()],
            vec!["East".to_string(), "Widget".to_string(), "500.0".to_string()],
            vec!["East".to_string(), "Gadget".to_string(), "missing".to_string()],
        ]
    );
}

/// The new rows are missing everywhere else, and `fill_missing` is what says
/// otherwise. That is the whole reason this verb carries no clause of its own.
#[test]
fn what_a_new_row_holds_is_a_second_step() {
    let conn = sales();
    let (_, rows) = run(
        &conn,
        r#"sales
             then add_combinations [region, product]
             then fill_missing [revenue] as 0
             then summarize [sold] as total([revenue]) by [region, product]"#,
    );

    // East/Gadget is a real group now and totals nothing, which is the answer a
    // survey wanted and the reason the verb exists.
    assert!(
        rows.contains(&vec!["East".to_string(), "Gadget".to_string(), "0.0".to_string()]),
        "the combination that was absent should total zero: {rows:?}"
    );
}

/// `by` makes the combinations inside each group, and a new row keeps the group
/// filled in rather than going missing. That is the difference between naming a
/// column in `by` and crossing it.
#[test]
fn by_holds_a_column_fixed_and_crosses_inside_it() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE TABLE scores (school VARCHAR, student VARCHAR, question VARCHAR);
         INSERT INTO scores VALUES
             ('east', 'ann', 'q1'),
             ('east', 'ann', 'q2'),
             ('east', 'bob', 'q1'),
             ('west', 'cal', 'q3');",
    )
    .expect("the fixture table");

    let (columns, rows) = run_on(
        &conn,
        "scores then add_combinations [student, question] by [school] then sort [school], [student], [question]",
        "scores",
    );

    // Inside `east` the students are ann and bob and the questions are q1 and
    // q2, so bob/q2 is the one pair missing. **`west` gains nothing**, and that
    // is the point: cal is never crossed against a question from another school,
    // and the school on the new row says `east` rather than nothing.
    assert_eq!(columns, vec!["school", "student", "question"]);
    assert_eq!(
        rows,
        vec![
            vec!["east".to_string(), "ann".to_string(), "q1".to_string()],
            vec!["east".to_string(), "ann".to_string(), "q2".to_string()],
            vec!["east".to_string(), "bob".to_string(), "q1".to_string()],
            vec!["east".to_string(), "bob".to_string(), "q2".to_string()],
            vec!["west".to_string(), "cal".to_string(), "q3".to_string()],
        ]
    );
}

/// A missing value makes no combination, and keeps its own row.
///
/// **Both halves matter and the second is the one a query gets wrong.** Building
/// the grid from the values that are there is a choice; losing the row whose
/// value is missing would be a defect, and a full join written the obvious way
/// makes it. This verb never joins the rows it was given, so it cannot.
#[test]
fn a_missing_value_is_not_a_category_and_costs_no_rows() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE TABLE t (region VARCHAR, product VARCHAR);
         INSERT INTO t VALUES ('West', 'Widget'), ('East', 'Gadget'), (NULL, 'Gizmo');",
    )
    .expect("the fixture table");

    let (_, rows) = run_on(
        &conn,
        "t then add_combinations [region, product] then sort [region], [product]",
        "t",
    );

    // Two regions and three products is six pairs, four of them absent; the row
    // with no region is still there, and no seventh region was invented for it.
    assert_eq!(rows.len(), 3 + 4, "{rows:?}");
    assert!(
        rows.contains(&vec!["missing".to_string(), "Gizmo".to_string()]),
        "the row whose region is missing must survive: {rows:?}"
    );
    assert!(
        rows.iter().filter(|r| r[0] == "missing").count() == 1,
        "no combination should be made from a missing value: {rows:?}"
    );
}

/// The message a pipeline this file expects to be refused comes back with.
fn refusal(conn: &Connection, pipeline: &str) -> String {
    let schema = schema_of(conn, "sales");
    match compile(pipeline, &schema, "sql") {
        Ok(_) => panic!("this was accepted, and should not have been:\n{pipeline}"),
        Err(d) => d.message,
    }
}

// -- a question asked of many columns at once --------------------------------
//
// **`keep` was the one verb the column selector never reached**, and nobody had
// written down why. `pick`, `add`, `summarize` and `lengthen` all take
// `where name ...`; asking eight columns one question meant writing it eight
// times joined by `or`, on exactly the wide tables the selector exists for.

#[test]
fn any_keeps_a_row_where_one_matched_column_answers_yes() {
    let conn = sales();
    let (_, rows) = run(
        &conn,
        r#"sales then keep where any name is "revenue" or name is "cost" as value > 250 then pick [product, revenue]"#,
    );
    // Only the two rows with revenue past 250; no cost in the fixture reaches it.
    assert_eq!(rows.len(), 2);
}

#[test]
fn every_keeps_a_row_only_where_all_of_them_do() {
    let conn = sales();
    let (_, rows) = run(
        &conn,
        r#"sales then keep where every name is "revenue" or name is "cost" as value > 90 then pick [revenue, cost]"#,
    );
    // revenue and cost both over 90: (300, 100) and (500, 100).
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|r| r[1] == "100.0"), "{rows:?}");
}

/// **`value` inside a `when` is the column being worked on**, as it is
/// everywhere else those three words put it. One kind of value was skipped
/// where the column goes in, so how many values each column is missing could
/// not be asked at once, and the refusal named `summarize where` as a place
/// that has a `value` to a reader who was in one.
#[test]
fn value_is_read_inside_a_when() {
    let conn = sales();
    for (short, long) in [
        (
            r#"summarize where name is "revenue" or name is "cost" as total(when(value > 250, 1, otherwise 0))"#,
            "summarize [revenue] as total(when([revenue] > 250, 1, otherwise 0)), [cost] as total(when([cost] > 250, 1, otherwise 0))",
        ),
        (
            r#"add where name is "revenue" or name is "cost" as when(value < 100, 0, otherwise value)"#,
            "add [revenue] as when([revenue] < 100, 0, otherwise [revenue]), [cost] as when([cost] < 100, 0, otherwise [cost])",
        ),
        (
            r#"summarize where name is "revenue" or name is "cost" as total(when(value is missing, 1, otherwise missing)) by [region]"#,
            "summarize [revenue] as total(when([revenue] is missing, 1, otherwise missing)), [cost] as total(when([cost] is missing, 1, otherwise missing)) by [region]",
        ),
        (
            r#"keep where any name is "revenue" or name is "cost" as when(value > 250, yes, otherwise no)"#,
            "keep where when([revenue] > 250, yes, otherwise no) or when([cost] > 250, yes, otherwise no)",
        ),
    ] {
        assert_eq!(run(&conn, &format!("sales then {short}")), run(&conn, &format!("sales then {long}")), "{short}");
    }
}

/// It expands into ordinary conditions before anything is checked, which is the
/// move `across` already makes. **The point is that no rule had to learn about
/// it**: what the type checker, the seat rules and every backend see is a
/// condition somebody could have typed.
#[test]
fn a_quantified_condition_expands_into_ordinary_ones() {
    let conn = sales();
    let schema = schema_of(&conn, "sales");
    let printed = compile(
        r#"sales then keep where any name is "revenue" or name is "cost" as value > 250"#,
        &schema,
        "god",
    )
    .expect("legal")
    .text;
    assert!(printed.contains("[revenue] > 250"), "{printed}");
    assert!(printed.contains("[cost] > 250"), "{printed}");
    assert!(printed.contains(" or "), "any joins with or: {printed}");
}

/// A quantifier under `not` is pointed at the other quantifier, because the
/// general advice, a `keep` of its own, cannot say a negation.
#[test]
fn a_quantifier_turned_around_names_the_other_one() {
    let conn = sales();
    let schema = schema_of(&conn, "sales");
    for (written, other) in [("any", "every"), ("every", "any")] {
        let refused = compile(
            &format!(r#"sales then keep where not ({written} name is "revenue" as value > 100)"#),
            &schema,
            "sql",
        )
        .err()
        .expect("a quantifier under not is refused");
        assert!(
            refused.message.contains(&format!("with `{other}` and the test turned")),
            "{}",
            refused.message
        );
    }
    // And what it points at answers.
    compile(r#"sales then keep where every name is "revenue" as not (value > 100)"#, &schema, "sql")
        .expect("the turned-round sentence is legal");
    // The caret reaches the `)`, which a group's own span stops short of.
    let written = r#"sales then keep where not (any name is "revenue" as value > 100)"#;
    let refused = compile(written, &schema, "sql").err().expect("refused");
    let span = refused.span.expect("a span");
    assert_eq!(span.start + span.len, written.len(), "{refused:?}");
}

#[test]
fn a_number_given_to_a_text_function_is_told_the_conversion() {
    // The shape alone, `replace_text([name], ...)`, sent a reader with a
    // number column to put it where `[name]` stands: this refusal again. Round
    // 9 found `to_text(...)` where the reader's own value was known, so the
    // example is that value converted, and put where the caret is it answers.
    let columns = Schema::new([("revenue", Type::Number), ("region", Type::Text)]);
    for (written, example) in [
        (r#"t then add [x] as replace_text([revenue], "a", "b")"#, "to_text([revenue])"),
        (r#"t then add [x] as replace_text([region], 1, "b")"#, r#""1""#),
        (r#"t then add [x] as split_text([revenue], " ", 1)"#, "to_text([revenue])"),
        ("t then add [x] as trim([revenue])", "to_text([revenue])"),
        ("t then add [x] as characters([revenue])", "to_text([revenue])"),
        (r#"t then add [x] as join_text([revenue], "-")"#, "to_text([revenue])"),
        (r#"t then keep where [revenue] contains "1""#, "to_text([revenue])"),
        ("t then keep where [region] contains 1", r#""1""#),
        ("t then add [x] as year([region])", "to_date([region])"),
    ] {
        let refused = compile(written, &columns, "sql").err().expect("refused");
        let span = refused.span.expect("a caret");
        assert!(refused.message.ends_with(&format!("`{example}`")), "{written}\n  {}", refused.message);
        let followed = format!("{}{example}{}", &written[..span.start], &written[span.start + span.len..]);
        compile(&followed, &columns, "sql").unwrap_or_else(|e| panic!("{followed}\n  {}", e.message));
    }
}

#[test]
fn a_quantifier_outside_a_keep_is_told_to_name_the_columns() {
    // Told to ask it in a `keep`, a reader marking rows in an `add` filtered
    // them instead. Only a `keep` gets the `keep` advice, `not` or no `not`.
    let conn = sales();
    let schema = schema_of(&conn, "sales");
    // Written over the reader's own columns: the example was `[q1] > 3`, and
    // copied it was refused for a `q1` the table never had. Where something
    // stands around the quantifier, the example is all of the value: under
    // `not` it was the quantifier's part alone, and copied as given it marked
    // every row the other way.
    for (written, advice, by_hand) in [
        (
            r#"any name is "revenue" or name is "cost" as value > 100"#,
            "name the columns and join them with `or`: `[revenue] > 100 or [cost] > 100`",
            "[revenue] > 100 or [cost] > 100",
        ),
        (
            r#"any name is "revenue" as value > 100"#,
            "name the column: `[revenue] > 100`",
            "[revenue] > 100",
        ),
        (
            r#"not (every name is "revenue" or name is "cost" as value > 100)"#,
            "write out the columns it asks of: `not ([revenue] > 100 and [cost] > 100)`",
            "not ([revenue] > 100 and [cost] > 100)",
        ),
        (
            r#"when(not (any name is "revenue" or name is "cost" as value > 100), 1, otherwise 0)"#,
            "write out the columns it asks of: `when(not ([revenue] > 100 or [cost] > 100), 1, otherwise 0)`",
            "when(not ([revenue] > 100 or [cost] > 100), 1, otherwise 0)",
        ),
    ] {
        let refused = compile(&format!("sales then add [x] as {written}"), &schema, "sql").err().expect("refused");
        assert!(refused.message.contains("only a `keep` can ask one"), "{}", refused.message);
        assert!(refused.message.ends_with(advice), "{}", refused.message);
        let example = advice.rsplit_once(": `").expect("an example").1.trim_end_matches('`');
        assert_eq!(
            run(&conn, &format!("sales then add [x] as {example} then pick [x]")),
            run(&conn, &format!("sales then add [x] as {by_hand} then pick [x]")),
            "followed, `{written}` answers what was asked"
        );
    }
}

#[test]
fn a_quantifier_in_a_keep_is_told_the_fix_that_asks_the_same_question() {
    // Beside `or`, two `keep`s asked both questions where the reader asked
    // either, and answered with 6 rows of 7.
    let conn = sales();
    let schema = schema_of(&conn, "sales");
    for (written, told, followed) in [
        (
            r#"sales then keep where (any name is "revenue" or name is "cost" as value > 100) and [cost] > 1"#,
            "Ask it in a `keep` of its own",
            r#"sales then keep where any name is "revenue" or name is "cost" as value > 100 then keep where [cost] > 1"#,
        ),
        (
            r#"sales then keep where (any name is "revenue" or name is "cost" as value > 100) or [cost] > 1"#,
            "Beside `or`",
            "sales then keep where [revenue] > 100 or [cost] > 100 or [cost] > 1",
        ),
        (
            r#"sales then keep where not (any name is "revenue" or name is "cost" as value > 100) and [cost] > 1"#,
            "Say it the other way round",
            r#"sales then keep where every name is "revenue" or name is "cost" as not (value > 100) then keep where [cost] > 1"#,
        ),
        (
            r#"sales then keep where not ((any name is "revenue" as value > 100) and [cost] > 1)"#,
            "Under `not`",
            "sales then keep where not ([revenue] > 100 and [cost] > 1)",
        ),
    ] {
        let refused = compile(written, &schema, "sql").err().expect("refused");
        assert!(refused.message.contains(told), "{}", refused.message);
        let example = followed.strip_prefix("sales ").expect("a sentence");
        assert!(refused.message.ends_with(&format!("`{example}`")), "{}", refused.message);
        compile(followed, &schema, "sql").expect("the advice, followed, is legal");
    }
}

#[test]
fn names_that_differ_only_in_case_are_refused() {
    // DuckDB took `[Revenue]` for `[revenue]`, so `pick [Revenue]` answered
    // with the original column and said nothing.
    let schema = Schema::new([("region", Type::Text), ("revenue", Type::Number)]);
    let refused = compile("s then add [Revenue] as [revenue] * 2 then pick [Revenue]", &schema, "sql")
        .err()
        .expect("refused");
    assert!(refused.message.contains("`[Revenue]` differs from `[revenue]` only in case"), "{}", refused.message);
    assert!(refused.message.contains("or call it `revenue` to replace that column"), "{}", refused.message);
    let refused = compile("s then summarize [N] as row_count(), [n] as row_count()", &schema, "sql")
        .err()
        .expect("refused");
    assert!(refused.message.contains("Give one of them a name of its own"), "{}", refused.message);
    // A rename has nothing to replace, so it is told only the name.
    let refused = compile("s then rename [Revenue] as [region]", &schema, "sql").err().expect("refused");
    assert!(refused.message.ends_with("Give the new column a name of its own"), "{}", refused.message);
    compile("s then add [revenue] as [revenue] * 2", &schema, "sql").expect("replacing it is legal");

    let both = Schema::new([("X", Type::Number), ("x", Type::Number)]);
    let refused = compile("t then pick [x]", &both, "sql").err().expect("refused");
    assert!(refused.message.contains("the table `t` has `[X]` and `[x]`"), "{}", refused.message);
    assert!(refused.message.ends_with("Rename one before the table is passed in"), "{}", refused.message);
}

/// A file's `Id,ID` arrives as `Id, ID_1`, and `pick [ID]` was offered `Id`:
/// the file's other column, which answered with the other values.
///
/// **Where the names cannot say which column the header became, every one
/// that fits is offered.** `X,x,x_1` and `X,x_1,x` both arrive as
/// `X, x_1, x_1_1`, and ` revenue,revenue` and `revenue,revenue ` both as
/// `revenue, revenue_1`. Offering the first that fitted led to the wrong
/// column 23 times in 134 header files.
///
/// **A name written in another case fits too**, because `Id, ID_1` also
/// arrives from `Id,ID_1`, where a reader asking `ID` mis-cased `Id`. Offered
/// `ID_1` alone, that reader was sent to the file's other column.
#[test]
fn a_header_a_file_renamed_is_offered_under_its_new_name() {
    let both = compile("t then pick [ID]", &Schema::new([("Id", Type::Number), ("ID_1", Type::Number)]), "sql")
        .err()
        .expect("refused");
    assert!(
        both.message.ends_with("Did you mean `Id` or `ID_1`? If the table was read from a file, a header that repeats an earlier one, ignoring case and the spaces at its ends, arrives with a number added, and the names alone cannot say which of these is meant by `ID`. The table has: Id, ID_1"),
        "{}",
        both.message
    );

    for (columns, asked, offered) in [
        (vec!["X", "x_1", "x_1_1"], "[x]", "`X`, `x_1` or `x_1_1`"),
        (vec!["X", "X_1", "x_1_1", "x_2"], "[x]", "`X`, `X_1`, `x_1_1` or `x_2`"),
        // `x,x` arrives as `x, x_1`, and either could be the reader's `X`.
        (vec!["x", "x_1"], "[X]", "`x` or `x_1`"),
        // `X,x_1,X` and `X,x,X_1` both arrive as these three.
        (vec!["X", "x_1", "X_1_1"], "[x]", "`X`, `x_1` or `X_1_1`"),
        // In `x,x,x_1` the file's own `x_1` arrived as `x_1_1`.
        (vec!["x", "x_1", "x_1_1"], "[X_1]", "`x_1` or `x_1_1`"),
        (vec!["id", "revenue", "revenue_1"], r#"["revenue "]"#, "`revenue` or `revenue_1`"),
        (vec!["revenue", "revenue_1"], r#"[" revenue"]"#, "`revenue` or `revenue_1`"),
        (vec!["revenue", "revenue_1", "revenue_2"], r#"["revenue "]"#, "`revenue`, `revenue_1` or `revenue_2`"),
    ] {
        let schema = Schema::new(columns.iter().map(|n| (*n, Type::Number)));
        let refused = compile(&format!("t then pick {asked}"), &schema, "sql").err().expect("refused");
        assert!(
            refused.message.contains(&format!("Did you mean {offered}? If the table was read from a file")),
            "{}",
            refused.message
        );
        assert!(refused.message.contains("the names alone cannot say which of these"), "{}", refused.message);
        // Every name offered is a column, and the reader's is among them.
        for name in offered.split('`').skip(1).step_by(2) {
            compile(&format!("t then pick [{name}]"), &schema, "sql").expect("an offer is a column");
        }
    }

    // A table built in the host keeps a header's end spaces, where DuckDB
    // drops them: pandas reads `x ,x_1` as `"x "` and `x_1`. Its own names
    // are trimmed the way the one asked is, so both are offered, not the
    // first alone.
    let schema = Schema::new([("x ", Type::Number), ("x_1", Type::Number)]);
    let refused = compile("t then pick [x]", &schema, "sql").err().expect("refused");
    assert!(refused.message.contains(r#"Did you mean `["x "]` or `x_1`?"#), "{}", refused.message);

    // A name that matches only once its spaces are dropped, with no numbered
    // twin, is the nearest name and nothing is said about files.
    let refused = compile(r#"t then pick ["revenue "]"#, &Schema::new([("revenue", Type::Number)]), "sql")
        .err()
        .expect("refused");
    assert!(refused.message.contains("Did you mean `revenue`? The table has"), "{}", refused.message);
    // An ordinary misspelling is offered the nearest name, as before.
    let refused = compile("t then pick [Revenue]", &Schema::new([("revenue", Type::Number)]), "sql")
        .err()
        .expect("refused");
    assert!(refused.message.contains("Did you mean `revenue`? The table has"), "{}", refused.message);
}

/// **An example that is the whole call has its caret under the whole call**,
/// so it can be put where the caret points. Round 7 found six whose caret
/// was under one part: the example, put there, was refused again. Round 8
/// found four more the other way round, a whole call under a caret on one
/// argument, and examples on another column than the reader's: put in place,
/// `rolling([cost], 3)`'s answered with revenue's seven-row average.
#[test]
fn an_example_put_where_its_caret_points_answers() {
    let conn = sales();
    let schema = schema_of(&conn, "sales");
    for sentence in [
        "sales then sort [revenue] then add [r] as rolling(average([revenue]))",
        "sales then sort [revenue] then add [r] as rolling([revenue], 3)",
        r#"sales then add [r] as rank("cost")"#,
        "sales then summarize [x] as join_rows([product], [region])",
        "sales then summarize [r] as [revenue]",
        "sales then lengthen [revenue, cost] as [a], [b]",
        "sales then pick where not (name is [region])",
        "sales then add [x] as row_number([cost])",
        "sales then sort [revenue] then add [x] as previous([revenue], [cost])",
        "sales then summarize [x] as total([region])",
        "sales then sort [revenue] then add [x] as rolling(average([revenue]), [cost])",
        "sales then sort [revenue] then add [x] as rolling([cost], 3)",
        "sales then pick where not (name is 3)",
    ] {
        let refused = compile(sentence, &schema, "sql").err().expect("refused");
        let span = refused.span.expect("a caret");
        let example = refused.message.rsplit('`').nth(1).expect("an example");
        let followed = format!("{}{example}{}", &sentence[..span.start], &sentence[span.start + span.len..]);
        compile(&followed, &schema, "sql").unwrap_or_else(|e| panic!("{sentence}\n  became {followed}\n  {}", e.message));
    }
    for (sentence, theirs) in [
        ("sales then sort [revenue] then add [x] as rolling([cost], 3)", "`rolling(average([cost]), 3)`"),
        ("sales then sort [revenue] then add [x] as rolling(total([cost]))", "`rolling(total([cost]), 7)`"),
        ("sales then add [x] as row_number([cost])", "`rank([cost])`"),
        (r#"sales then add [x] as rank("cost")"#, "`rank([cost] descending)`"),
    ] {
        let refused = compile(sentence, &schema, "sql").err().expect("refused");
        assert!(refused.message.contains(theirs), "{sentence}\n  {}", refused.message);
    }
}

/// **An example names the reader's own columns wherever the message knows
/// them.** Round 8 found 24 that wrote `[x]`, `[column]`, `[score]` or `[id]`
/// where the reader's column was in the sentence. Refused when pasted, they
/// were safe, and still sent the reader to rewrite an example the message
/// could have written for them. What a step cannot say, the column to sort
/// on or to group by, stays a word no table has.
#[test]
fn an_example_names_the_readers_own_columns() {
    let schema = schema_of(&sales(), "sales");
    let others = Tables::new([("products", Schema::new([("product", Type::Text), ("maker", Type::Text)]))]);
    // A whole call, condition or step, put where its caret points, answers.
    for sentence in [
        "sales then keep [revenue] > 1",
        "sales then add [x] as when([revenue] > 1)",
        r#"sales then add [x] as when([cost] > 2, "a", [revenue] > 1, otherwise "o")"#,
        r#"sales then add [x] as look_up([region], "W", otherwise "o")"#,
        "sales then add [x] as look_up([region], otherwise [region])",
        "sales then keep where matching(products, [product])",
        "sales then join products by [region, product] is [maker, product]",
        "sales then summarize [r] as total(average([cost]))",
        "sales then sort [revenue] then add [r] as rolling(first([cost]), 5)",
        "sales then add [r] as to_whole([cost] / 2)",
        "sales then lengthen [revenue, cost] as name [region], value [amount]",
    ] {
        let refused = compile_tables(sentence, &schema, &others, "sql").err().expect("refused");
        let span = refused.span.expect("a caret");
        let example = refused.message.rsplit('`').nth(1).expect("an example");
        let followed = format!("{}{example}{}", &sentence[..span.start], &sentence[span.start + span.len..]);
        compile_tables(&followed, &schema, &others, "sql")
            .unwrap_or_else(|e| panic!("{sentence}\n  became {followed}\n  {}", e.message));
    }
    // A step rewritten from `then` carries the reader's own step or value.
    for (sentence, theirs) in [
        ("sales then take 1 by [region]", "`then sort [when] then take 1 by [region]`"),
        ("sales then take_last 2", "`then sort [when] then take_last 2`"),
        ("sales then take 2 with ties", "then take 2 with ties`"),
        ("sales then add [r] as running_total([revenue])", "`then sort [when] then add [r] as running_total([revenue])`"),
        ("sales then join products by [product] then take 3", "`then sort [when] then take 3`"),
        ("sales then keep where total([revenue]) > 100", "`then add [total_revenue] as total([revenue]) then keep where [total_revenue] > 100`"),
        ("sales then fill_missing [cost] as latest([cost])", "then add [cost] as latest([cost])`"),
        // Filling down, never the reader's own window copied: that would
        // replace every value, not only the holes.
        ("sales then fill_missing [cost] as previous([cost])", "then add [cost] as latest([cost])`"),
        ("sales then sort [revenue] then add [r] as rolling(average([cost] * 2), 5)", "`then add [v] as [cost] * 2 then add [r] as rolling(average([v]), 5)`"),
        ("sales then summarize [r] as total(rank([cost]))", "`then add [t] as rank([cost]) then summarize [r] as total([t])`"),
        (
            "sales then summarize [r] as total([revenue] + average([cost]))",
            "`then add [average_cost] as average([cost]) then summarize [r] as total([revenue] + [average_cost])`",
        ),
        (r#"sales then summarize [r] as join_rows(to_text([cost]), "; ")"#, r#"`then add [t] as to_text([cost]) then summarize [r] as join_rows([t], "; ")`"#),
        ("sales then keep where matching(products, by [product]) and [revenue] > 1", "`then keep where matching(products, by [product]) then keep where [revenue] > 1`"),
        ("sales then widen name [product], value rank([revenue]) by [region]", "`then add [place] as rank([revenue]) then widen name [product], value [place] by [region]`"),
        ("sales then summarize [r] as rank([revenue] descending)", "`largest([revenue])`, `smallest([revenue])`"),
    ] {
        let refused = compile_tables(sentence, &schema, &others, "sql").err().expect("refused");
        assert!(refused.message.contains(theirs), "{sentence}\n  {}", refused.message);
    }
}

/// **Every example knows what the refusal knew.** Round 9 found examples that
/// dropped the reader's `otherwise` and other pairs, renamed their new
/// column, put `...` where their step was known, and fixed patterns in the
/// manual's columns that answered on its tables. Each case here is followed
/// as a reader would follow it: a `then` example in place of the whole step
/// its caret is in, with `[when]` and `[g]` filled by a column, and it must
/// answer; anything else must hold the reader's own text.
#[test]
fn an_example_keeps_what_the_refusal_knew() {
    let schema = schema_of(&sales(), "sales");
    let others = Tables::new([("products", Schema::new([("product", Type::Text), ("maker", Type::Text)]))]);
    let followed_as_step = |sentence: &str, at: usize, example: &str| {
        let start = sentence[..at].rfind(" then ").map(|i| i + 6).expect("a step");
        let end = sentence[at..].find(" then ").map_or(sentence.len(), |i| at + i);
        let example = example
            .strip_prefix("then ")
            .expect("a `then` example")
            .replace("[when]", "[revenue]")
            .replace("[g]", "[region]");
        format!("{}{example}{}", &sentence[..start], &sentence[end..])
    };
    for sentence in [
        "sales then sort [revenue] then add [r] as rolling([cost] * 2, 3)",
        "sales then sort [revenue] then add [r] as not (rolling([cost] * 2, 3) > 1)",
        "sales then sort [revenue] then add [r] as rolling(average([cost] * 2), 5)",
        "sales then add [r] as rolling(average([cost] * 2), 5)",
        "sales then summarize [x] as join_rows(upper([product]), [region])",
        r#"sales then summarize [x] as join_rows(to_text([cost]), "; ") by [region]"#,
        "sales then summarize [x] as total(rank([cost]))",
        "sales then widen name [product], value rank([revenue])",
        "sales then keep where matching(products, by [product]) and [revenue] > 1",
        "sales then add [a] as [cost] * 2, [b] as [a] + 1",
        "sales then summarize [t] as total([cost]), [s] as [t] / 2 by [region]",
        "sales then keep where rank([cost] descending) <= 2",
        r#"sales then summarize [x] as join_rows([revenue], ", ") by [region]"#,
    ] {
        let refused = compile_tables(sentence, &schema, &others, "sql").err().expect("refused");
        let span = refused.span.expect("a caret");
        // The first `then` example: where there are two, the second is an
        // alternative.
        let example = refused
            .message
            .split('`')
            .skip(1)
            .step_by(2)
            .find(|e| e.starts_with("then "))
            .unwrap_or_else(|| panic!("{sentence}\n  {}", refused.message));
        let followed = followed_as_step(sentence, span.start, example);
        compile_tables(&followed, &schema, &others, "sql")
            .unwrap_or_else(|e| panic!("{sentence}\n  became {followed}\n  {}", e.message));
    }
    for (sentence, theirs) in [
        (r#"sales then add [x] as look_up([region], "W", "West", "E", otherwise "o")"#, r#"`look_up([region], "W", "West", "E", "answer", otherwise "o")`"#),
        ("sales then add [x] as look_up([region], 1, 2, 3, otherwise 0)", "`look_up([region], 1, 2, 3, 0, otherwise 0)`"),
        (r#"sales then add [x] as when([cost] > 2, "a", [revenue] > 1, otherwise "o")"#, r#"`when([cost] > 2, "a", [revenue] > 1, "yes", otherwise "o")`"#),
        ("sales then add [x] as when([cost] > 2, 1, [revenue] > 1, otherwise 0)", "`when([cost] > 2, 1, [revenue] > 1, 1, otherwise 0)`"),
        ("sales then lengthen [revenue, cost] as name [region], value [amount]", "`lengthen [revenue, cost] as name [question], value [amount]`"),
        (r#"sales then pick where value is "x""#, r#"`name is "x"`"#),
        ("sales then pick where 3", r#"`name is "3"`"#),
        ("sales then pick where name starts with 3", r#"`name starts with "3"`"#),
        ("sales then keep where rank([cost] descending) <= 2", "`then sort [cost] descending then take 2 with ties`"),
        (r#"sales then add [x] as look_up([region], "West", [product], otherwise "o")"#, r#"`when([region] is "West", [product], otherwise "o")`"#),
        (r#"sales then add [x] as look_up([region], "W", "x", upper([product]), "y", otherwise [region])"#, r#"`when([region] is "W", "x", [region] is upper([product]), "y", otherwise [region])`"#),
    ] {
        let refused = compile_tables(sentence, &schema, &others, "sql").err().expect("refused");
        assert!(refused.message.contains(theirs), "{sentence}\n  {}", refused.message);
    }
    // What the sentence cannot know is a word no table has, so the example
    // pasted as it stands is refused rather than answering on another column.
    for sentence in [
        "sales then add [x] as rank(3)",
        "sales then add [x] as row_number(3)",
        "sales then add_combinations",
    ] {
        let refused = compile_tables(sentence, &schema, &others, "sql").err().expect("refused");
        let span = refused.span.expect("a caret");
        let example = refused.message.rsplit('`').nth(1).expect("an example");
        let followed = format!("{}{example}{}", &sentence[..span.start], &sentence[span.start + span.len..]);
        assert!(compile_tables(&followed, &schema, &others, "sql").is_err(), "{sentence}\n  became {followed}");
    }
}

/// **An example led by a verb is a whole step, and is followed as one.** Round
/// 9 found 40 that the `then` rule did not reach, and 27 of them were fixed
/// patterns: `sort revenue` told `sort [amount]`, `join [product]` told
/// `join products by [id]`. Each is now the reader's own step, mended, and
/// put in place of the step its caret is in, with each word no table has
/// filled, it answers.
#[test]
fn an_example_led_by_a_verb_is_followed_as_a_step() {
    const VERBS: [&str; 16] = [
        "keep", "pick", "add", "summarize", "sort", "take", "take_last", "join", "add_rows",
        "drop_duplicates", "rename", "drop_missing", "fill_missing", "add_combinations", "lengthen", "widen",
    ];
    let sales = schema_of(&sales(), "sales");
    let answers = Schema::new([("student", Type::Text), ("question", Type::Text), ("answer", Type::Number)]);
    let others = Tables::new([("products", Schema::new([("product", Type::Text), ("maker", Type::Text)]))]);
    for sentence in [
        "sales then widen value [revenue]",
        "sales then widen name 3, value [revenue]",
        "sales then widen name",
        r#"answers then widen name "{question}_{value}", value [answer]"#,
        "sales then sort revenue",
        "sales then sort by [revenue]",
        "sales then sort by [revenue] descending",
        "sales then sort [revenue] ascending",
        "sales then sort [revenue] missing middle",
        "sales then sort [revenue] missing",
        "sales then sort [revenue] then take 3 with friends",
        "sales then pick except [cost]",
        "sales then pick [region], [product]",
        "sales then pick",
        r#"sales then keep where any name starts with "rev" value > 1"#,
        "sales then join [product]",
        "sales then lengthen [revenue, cost] as name [a], value 3",
        "sales then lengthen [revenue, cost] as name [a], value average([cost])",
        "sales then keep where value > 1",
        r#"sales then keep where kind is "text""#,
        "sales then rename [x] as 3",
        "sales then take [revenue]",
        "sales then add_combinations",
        "sales then add_combinations [region]",
    ] {
        let schema = if sentence.starts_with("answers") { &answers } else { &sales };
        let refused = compile_tables(sentence, schema, &others, "sql").err().expect("refused");
        let at = refused.span.expect("a caret").start;
        let start = sentence[..at].rfind(" then ").map(|i| i + 6).expect("a step");
        let end = sentence[at..].find(" then ").map_or(sentence.len(), |i| at + i);
        // Every backticked step but a construct named in passing, `add where`.
        let examples: Vec<&str> = refused
            .message
            .split('`')
            .skip(1)
            .step_by(2)
            .filter(|e| e.split_once(' ').is_some_and(|(verb, rest)| VERBS.contains(&verb) && rest != "where"))
            .collect();
        assert!(!examples.is_empty(), "{sentence}\n  {}", refused.message);
        for example in examples {
            // `answers` has a `[question]` and an `[answer]` of its own.
            let mut filled = example.to_string();
            if !sentence.starts_with("answers") {
                filled = filled
                    .replace("[when]", "[revenue]")
                    .replace("[question]", "[region]")
                    .replace("[a, b]", "[region, product]")
                    .replace("[column]", "[revenue]")
                    .replace("[old_name]", "[revenue]")
                    .replace(", b]", ", product]");
                if filled.starts_with("widen") {
                    filled = filled.replace("[answer]", "[revenue]");
                }
            }
            let followed = format!("{}{filled}{}", &sentence[..start], &sentence[end..]);
            compile_tables(&followed, schema, &others, "sql")
                .unwrap_or_else(|e| panic!("{sentence}\n  became {followed}\n  {}", e.message));
        }
    }
}

/// **A step runs to the last token it read**, so a caret under a whole step
/// takes in a closing `]`. Round 8 found fifteen that stopped one short.
#[test]
fn a_caret_under_a_step_reaches_its_last_bracket() {
    let schema = schema_of(&sales(), "sales");
    let sentence = "sales then take 1 by [region]";
    let refused = compile(sentence, &schema, "sql").err().expect("refused");
    let span = refused.span.expect("a caret");
    assert_eq!(&sentence[span.start..span.start + span.len], "take 1 by [region]");
}

/// **The case check runs on every table and after every step**, and the first
/// one written compared every name with every other: 15,000 columns took 4 s
/// where they had taken 0.006 s. Checked in one pass, this table is a few
/// hundredths of a second in a debug build, and the bound is wide enough that
/// only a check growing faster than the width can reach it.
#[test]
fn a_wide_table_is_checked_in_time_that_grows_with_its_width() {
    let names: Vec<String> = (0..60_000).map(|i| format!("Column_{i:05}")).collect();
    let wide = Schema::new(names.iter().map(|n| (n.as_str(), Type::Number)));
    let started = std::time::Instant::now();
    compile("wide then add [z] as 1 then add [y] as 2 then take 1", &wide, "sql").expect("legal");
    let took = started.elapsed();
    assert!(took.as_secs_f64() < 5.0, "60,000 columns and three steps took {took:?}");
}

#[test]
fn every_joins_with_and_rather_than_or() {
    let conn = sales();
    let schema = schema_of(&conn, "sales");
    let printed = compile(
        r#"sales then keep where every name is "revenue" or name is "cost" as value > 90"#,
        &schema,
        "god",
    )
    .expect("legal")
    .text;
    assert!(printed.contains(" and "), "{printed}");
}

/// **Both answers are defensible and neither is guessable**, which is why this
/// refuses rather than answering. An `any` over no columns is false and an
/// `every` over no columns is true, so one mistyped selector would silently
/// empty the table and the other would silently keep it whole.
#[test]
fn a_selector_matching_nothing_is_refused_rather_than_answered() {
    let conn = sales();
    for word in ["any", "every"] {
        let message = refusal(
            &conn,
            &format!(r#"sales then keep where {word} name starts with "zz" as value > 1"#),
        );
        assert!(message.contains("nothing to ask"), "`{word}`: {message}");
    }
}

// -- the rows level with the cut ---------------------------------------------

/// dplyr's `slice_max` keeps ties by default and `take` drops them, so the same
/// request in the two tools returned different rows with neither saying
/// anything. That is the disagreement this word exists to end.
#[test]
fn with_ties_keeps_the_rows_level_with_the_last_one_taken() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE TABLE scores (who VARCHAR, points BIGINT);
         INSERT INTO scores VALUES ('ana', 10), ('ben', 9), ('cal', 9), ('dee', 8);",
    )
    .expect("the fixture table");

    let (_, plain) = run_on(&conn, "scores then sort [points] descending then take 2", "scores");
    assert_eq!(plain.len(), 2, "a plain take gives exactly what it was asked for");

    let (_, tied) = run_on(
        &conn,
        "scores then sort [points] descending then take 2 with ties",
        "scores",
    );
    assert_eq!(tied.len(), 3, "ben and cal are level at 9 and both survive");
}

/// A cut that falls on no tie takes exactly what it asked for, so the word costs
/// nothing when it is not needed.
#[test]
fn with_ties_changes_nothing_when_the_cut_is_clean() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE TABLE scores (who VARCHAR, points BIGINT);
         INSERT INTO scores VALUES ('ana', 10), ('ben', 9), ('cal', 8);",
    )
    .expect("the fixture table");
    let (_, tied) = run_on(
        &conn,
        "scores then sort [points] descending then take 2 with ties",
        "scores",
    );
    assert_eq!(tied.len(), 2);
}

/// **The sharpest of the three sort demands on `take`.** Without a sort the
/// other two would still give a defensible answer; this one would give none,
/// because level with the last row *on what*?
#[test]
fn with_ties_refuses_without_a_sort() {
    let conn = sales();
    let message = refusal(&conn, "sales then take 2 with ties");
    assert!(message.contains("nothing has said which column decides a tie"), "{message}");
}

#[test]
fn with_takes_only_the_word_ties() {
    let conn = sales();
    let message = refusal(&conn, "sales then sort [revenue] then take 2 with rows");
    assert!(message.contains("after `with` is `ties`"), "{message}");
}

/// **Round 10's findings, each held to its message and followed where its
/// caret points.** A closed call is told what it takes rather than to add a
/// `)` it already has; a `lengthen` value in parentheses is replaced whole; a
/// name compared with something that is not text keeps the reader's word or
/// is said in words; `and`, `or` and `not` are shown the reader's own column
/// made a question of its kind, under a caret on its brackets; and `widen`,
/// `row_number` and `rolling(first(…), 1)` keep what the refusal knew.
#[test]
fn round_ten_examples_say_the_cause_and_answer_where_they_point() {
    let schema = schema_of(&sales(), "sales");
    let others = Tables::new([("products", Schema::new([("product", Type::Text), ("maker", Type::Text)]))]);
    let refused = |sentence: &str| compile_tables(sentence, &schema, &others, "sql").err().unwrap_or_else(|| panic!("{sentence} answered"));
    let last_example = |message: &str| message.rsplit('`').nth(1).expect("an example").to_string();

    // Columns by their names need no `where`, and the whole step is shown.
    assert!(refused("sales then pick where [region]").message.ends_with("need no `where`: `pick [region]`"));

    // Each example replaces exactly what its caret covers, and put there it
    // answers on `sales`.
    for (sentence, told) in [
        ("sales then add [x] as rank([revenue], [cost])", "`rank` takes one column to rank by, and 2 were written: `rank([revenue])`"),
        ("sales then add [x] as rank([revenue], 3)", "and 2 were written: `rank([revenue])`"),
        ("sales then add [x] as rank([revenue] descending, [cost])", "`rank([revenue] descending)`"),
        ("sales then add [x] as rank([revenue] 3)", "and nothing else before its `)`: `rank([revenue])`"),
        ("sales then sort [revenue] then add [x] as rolling(average([cost]), 3, 4)", "`rolling` takes the aggregate and how many rows, and 3 were written: `rolling(average([cost]), 3)`"),
        ("sales then keep where matching(products, by [product], 3)", "and 3 were written: `matching(products, by [product])`"),
        ("sales then keep where matching(products 3)", "`matching(products)`"),
        ("sales then keep where [revenue] and [cost] > 1", "Write the question for each of them: `[revenue] > 1 and [cost] > 1`"),
        (r#"sales then keep where [region] is "West" or "East""#, r#"To ask for any of several values: `[region] is in {"West", "East"}`"#),
        ("sales then pick where name starts with [region]", r#"`name starts with "region"`"#),
        ("sales then sort [revenue] then add [x] as rolling(first([cost]), 1)", "the row's own: `[cost]`"),
    ] {
        let r = refused(sentence);
        assert!(r.message.contains(told), "{sentence}\n  {}", r.message);
        assert!(!r.message.contains("never closed"), "{sentence}\n  {}", r.message);
        let span = r.span.expect("a caret");
        let example = last_example(&r.message);
        let followed = format!("{}{example}{}", &sentence[..span.start], &sentence[span.start + span.len..]);
        compile_tables(&followed, &schema, &others, "sql")
            .unwrap_or_else(|e| panic!("{sentence}\n  became {followed}\n  {}", e.message));
    }

    // A `then` example is the reader's step, put in place of its whole step.
    let r = refused("sales then add [x] as row_number([revenue], [cost])");
    assert!(r.message.ends_with("`then sort [revenue], [cost] then add [x] as row_number()`"), "{}", r.message);
    compile_tables("sales then sort [revenue], [cost] then add [x] as row_number()", &schema, &others, "sql").expect("answers");

    // An example that is followed and refused again for the same cause never
    // ends: `value (3)` was told `value ([answer])`, then `value ([[answer]])`.
    for sentence in [
        "sales then lengthen [revenue, cost] as name [a], value (3)",
        "sales then lengthen [revenue, cost] as name [a], value ((3))",
    ] {
        let r = refused(sentence);
        let example = last_example(&r.message);
        assert_eq!(example, "lengthen [revenue, cost] as name [a], value [answer]");
        compile_tables(&format!("sales then {example}"), &schema, &others, "sql").expect("answers");
    }

    // **A condition's caret runs to the last token it read**, so a part the
    // reader wrapped in parentheses is replaced whole: `name is ([region])`,
    // told `name is "region"`, kept a stray `)` where its caret pointed.
    for sentence in [
        "sales then pick where name is ([region])",
        "sales then pick where name starts with ([region])",
        "sales then keep where ([revenue]) and [cost] > 1",
        "sales then keep where (([revenue])) and [cost] > 1",
    ] {
        let r = refused(sentence);
        let span = r.span.expect("a caret");
        let example = last_example(&r.message);
        let followed = format!("{}{example}{}", &sentence[..span.start], &sentence[span.start + span.len..]);
        compile_tables(&followed, &schema, &others, "sql")
            .unwrap_or_else(|e| panic!("{sentence}\n  became {followed}\n  {}", e.message));
    }

    // `widen` makes names; `lengthen` splits them. Each is told its own job,
    // in the reader's step, with the reader's columns as the pieces.
    let r = refused("sales then summarize [revenue] as total([revenue]) by [region, product] then widen name [product, region], value [revenue]");
    assert!(r.message.contains(r#"say how their values are put together: `widen name "{product}_{region}", value [revenue]`"#), "{}", r.message);
    let r = refused("sales then lengthen [revenue, cost] as name [a, b], value [v]");
    assert!(r.message.contains(r#"say what the old names look like: `lengthen [revenue, cost] as name "{a}_{b}", value [v]`"#), "{}", r.message);

    // Where the reader wrote no text, the rule is said in words: a pattern in
    // the manual's columns picked a column the reader never named.
    for sentence in [
        r#"sales then pick where name is when([cost] > 1, "a", otherwise "b")"#,
        "sales then pick where name",
        "sales then pick where kind",
        "sales then pick where missing",
        "sales then pick where -3",
    ] {
        let r = refused(sentence);
        assert!(!r.message.contains("revenue") && !r.message.contains(r#""q""#), "{sentence}\n  {}", r.message);
    }
    // **And the reading is asked before it is shown** (round 13): `name is
    // name` read as `name is "name"` names no column of this table, which was
    // the second refusal of a chain of two, so it is the first.
    let r = refused("sales then pick where name is name");
    assert!(r.message.starts_with(r#"no column's name matches `name is "name"`"#), "{}", r.message);
    let r = refused("sales then pick where name starts with 3");
    assert!(r.message.starts_with(r#"no column's name matches `name starts with "3"`"#), "{}", r.message);
    // Where the reading does pick a column, the example is shown as before.
    let r = refused("sales then pick where name starts with 3 or name is [region]");
    assert!(r.message.contains(r#"written in double quotes: `name starts with "3"`"#), "{}", r.message);

    // A closed call that holds something it cannot read is never told it is
    // unclosed, whatever the function.
    for sentence in [
        "sales then add [x] as total([revenue] [cost])",
        r#"sales then add [x] as when([cost] > 1, "a" "b", otherwise "c")"#,
        r#"sales then add [x] as look_up([region], "W", "West" "x", otherwise "o")"#,
        "sales then add [x] as row_number() 3",
    ] {
        let r = refused(sentence);
        assert!(!r.message.contains("never closed"), "{sentence}\n  {}", r.message);
    }
}

/// **A name that differs from a column's only in its end spaces or its case is
/// offered that column, with a numbered twin beside it or without one.** The
/// trim was applied on the renamed-header path alone, so the fallback measured
/// the untrimmed names by edits, and ` x_2` was offered ` x_1`.
#[test]
fn an_end_spaced_name_is_offered_the_column_it_differs_from_by_spaces() {
    let offered = |names: &[&str], asked: &str| {
        let schema = Schema::new(names.iter().map(|n| (*n, Type::Number)));
        let others = Tables::new(Vec::<(String, Schema)>::new());
        compile_tables(&format!("t then pick [{asked}]"), &schema, &others, "sql")
            .err()
            .expect("refused")
            .message
    };
    for (names, asked, meant) in [
        (&["x ", " x_1", "x_2 "][..], r#"" x_2""#, r#"Did you mean `["x_2 "]`?"#),
        (&["x ", " x_1", "x_2 "][..], r#""x_1 ""#, r#"Did you mean `[" x_1"]`?"#),
        (&["x", "x_1 "][..], r#"" x_1""#, r#"Did you mean `["x_1 "]`?"#),
        (&["x", "x "][..], r#"" x""#, r#"Did you mean `x` or `["x "]`?"#),
        (&["Revenue", "cost"][..], "revenue", "Did you mean `Revenue`?"),
    ] {
        let message = offered(names, asked);
        assert!(message.contains(meant), "{names:?} asked {asked}\n  {message}");
    }
}

/// **A group's answer is made a column before `keep` or `fill_missing` reads
/// it.** Both decide one row at a time. `keep`'s example was `summarize`,
/// which keeps one row per group and only the group's columns, so
/// `[revenue] > average([revenue])` followed it was refused for `[revenue]`.
/// It made a column of the first aggregate alone, so a second was refused
/// again, and `fill_missing` was told to work its value out with `summarize`.
/// Each is followed as a reader would follow it, in place of the reader's step
/// with `[g]` filled, and must answer with every column the table had.
#[test]
fn a_groups_answer_is_made_a_column_before_keep_or_fill_missing_reads_it() {
    let conn = sales();
    let schema = schema_of(&conn, "sales");
    let follow = |sentence: &str, message: &str, at: usize| {
        let start = sentence[..at].rfind(" then ").map(|i| i + 6).expect("a step");
        let end = sentence[at..].find(" then ").map_or(sentence.len(), |i| at + i);
        let example = message
            .split('`')
            .skip(1)
            .step_by(2)
            .find(|e| e.starts_with("then "))
            .unwrap_or_else(|| panic!("{sentence}\n  {message}"));
        let step = example["then ".len()..].replace("[g]", "[region]");
        format!("{}{step}{}", &sentence[..start], &sentence[end..])
    };
    for (sentence, theirs) in [
        ("sales then keep where [revenue] > average([revenue])", "`then add [average_revenue] as average([revenue]) then keep where [revenue] > [average_revenue]`"),
        ("sales then keep where total([revenue]) > 2 * total([cost])", "`then add [total_revenue] as total([revenue]), [total_cost] as total([cost]) then keep where [total_revenue] > (2 * [total_cost])`"),
        ("sales then keep where total([revenue]) > 100 and total([revenue]) < 1000", "`then add [total_revenue] as total([revenue]) then keep where [total_revenue] > 100 and [total_revenue] < 1000`"),
        ("sales then keep where row_count() > 2 then sort [revenue]", "`then add [rows] as row_count() then keep where [rows] > 2`"),
        ("sales then fill_missing [cost] as average([cost])", "`then add [average_cost] as average([cost]) then fill_missing [cost] as [average_cost]`"),
        ("sales then fill_missing [revenue] as 0, [cost] as total([cost]) / row_count()", "`then add [total_cost] as total([cost]), [rows] as row_count() then fill_missing [revenue] as 0, [cost] as [total_cost] / [rows]`"),
    ] {
        let refused = compile(sentence, &schema, "sql").err().expect("refused");
        assert!(refused.message.contains(theirs), "{sentence}\n  {}", refused.message);
        assert!(!refused.message.contains("summarize"), "{sentence}\n  {}", refused.message);
        let followed = follow(sentence, &refused.message, refused.span.expect("a caret").start);
        let (columns, _) = run(&conn, &followed);
        for column in ["region", "product", "revenue", "cost"] {
            assert!(columns.iter().any(|c| c == column), "{followed} lost [{column}]: {columns:?}");
        }
    }
    // Each row asked against its own group, with the reader's own `by`: the West's
    // revenue averages 187.5 and the East's one row is its own average, so two West
    // rows stay. The example gave the `by` up until 2026-12-26, and asked the whole
    // table without a word.
    let sentence = "sales then keep where [revenue] > average([revenue]) by [region]";
    let refused = compile(sentence, &schema, "sql").err().expect("refused");
    assert!(refused.message.contains("`then add [average_revenue] as average([revenue]) by [region] then keep where [revenue] > [average_revenue]`"), "{}", refused.message);
    let (_, rows) = run(&conn, &follow(sentence, &refused.message, refused.span.expect("a caret").start));
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert!(rows.iter().all(|row| row[0] == "West"), "{rows:?}");
}

/// **Round 11's findings.** A `widen`'s cell kept only the first argument of
/// its aggregate, so `join_rows` lost its separator: one DuckDB refused the
/// query that was left and the other answered with its own `,`. A `pick where`
/// asking about rows was never told `keep`; `matching` took a word of the
/// grammar for its table and dropped the reader's `by`; a quantifier's caret
/// stopped before the reader's `)`; and `row_count(` was told a value belongs
/// there. Each example is followed where its caret points, or in place of the
/// whole step where it begins with `then`.
#[test]
fn round_eleven_examples_say_the_cause_and_answer_where_they_point() {
    let conn = sales();

    // The separator survives the cell, and so does a count of its rows.
    let (columns, rows) = run(&conn, r#"sales then add [g] as 1 then pick [g, region, product] then widen name [product], value join_rows([region], " & ") by [g] giving [Widget, Gadget]"#);
    let widget = columns.iter().position(|c| c == "Widget").expect("a Widget column");
    // With no sort the values go in their own order (2026-12-08).
    assert_eq!(rows[0][widget], "East & West & West", "{columns:?} {rows:?}");
    let (columns, rows) = run(&conn, "sales then widen name [product], value row_count() by [region] giving [Widget, Gadget]");
    assert_eq!(columns, ["region", "Widget", "Gadget"]);
    assert_eq!(rows, [["East", "1", "0"], ["West", "2", "2"]], "a cell the table never had counts 0");

    let schema = schema_of(&conn, "sales");
    let others = Tables::new([("products", Schema::new([("product", Type::Text), ("maker", Type::Text)]))]);
    let refused = |sentence: &str| compile_tables(sentence, &schema, &others, "sql").err().unwrap_or_else(|| panic!("{sentence} answered"));
    let last_example = |message: &str| message.rsplit('`').nth(1).expect("an example").to_string();
    let answers = |sentence: &str, followed: &str| {
        compile_tables(followed, &schema, &others, "sql").unwrap_or_else(|e| panic!("{sentence}\n  became {followed}\n  {}", e.message));
    };

    // A question about each row, where the columns are chosen, is `keep`'s.
    for sentence in ["sales then pick where [cost] > [revenue]", r#"sales then pick where [region] is "West""#, "sales then pick where [cost] > 1", "sales then pick where [region] is missing"] {
        let r = refused(sentence);
        let example = last_example(&r.message);
        let step = &sentence["sales then pick ".len()..];
        assert_eq!(example, format!("then keep {step}"), "{sentence}\n  {}", r.message);
        answers(sentence, &format!("sales {example}"));
    }
    // Mixed with a question about names, the row's is named in words.
    let r = refused(r#"sales then pick where name is "cost" and [cost] > 1"#);
    assert!(r.message.starts_with("`[cost] > 1` asks about each row"), "{}", r.message);
    assert!(r.message.contains("`keep`'s"), "{}", r.message);
    // And `name is [region]` is the reader's text in brackets, as before.
    assert!(refused("sales then pick where name is [region]").message.contains(r#"`name is "region"`"#));

    // `matching`'s table is a name: a word with a `(` after it is not one,
    // and a `by` with no `,` before it is shown the `,`.
    for (sentence, told) in [
        ("sales then keep where matching(not (products), by [product])", "`not matching(products, by [product])`"),
        ("sales then keep where matching(upper(products), by [product])", "`matching(products, by [product])`"),
        ("sales then keep where matching(products by [product])", "`matching(products, by [product])`"),
    ] {
        let r = refused(sentence);
        assert!(r.message.ends_with(told), "{sentence}\n  {}", r.message);
        let span = r.span.expect("a caret");
        let example = last_example(&r.message);
        answers(sentence, &format!("{}{example}{}", &sentence[..span.start], &sentence[span.start + span.len..]));
    }

    // A quantifier's caret reaches the reader's `)`, so the example put
    // there leaves none of theirs behind.
    let sentence = r#"sales then add [x] as any name is "revenue" as (value > 100)"#;
    let r = refused(sentence);
    let span = r.span.expect("a caret");
    assert!(sentence[span.start..span.start + span.len].ends_with("100)"), "{}", &sentence[span.start..]);
    answers(sentence, &format!("{}{}", &sentence[..span.start], last_example(&r.message)));

    // A `widen`'s `by`, said outright, is the reader's own columns, and where
    // none is left it is a word no table has: both were `by [student]`, the
    // manual's column. It is shown in the reader's whole step, which a binding
    // respells, where `by [...]` alone was a fragment it could not.
    let compiled = compile_tables("sales then widen name [product], value [revenue]", &schema, &others, "sql").expect("answers");
    assert!(
        compiled.assumptions.iter().any(|a| a.message.ends_with("`widen name [product], value [revenue] by [region, cost]`")),
        "{:?}",
        compiled.assumptions
    );
    let r = refused(r#"sales then summarize [revenue] as total([revenue]) by [region, product] then widen name "{product}_{region}", value [revenue]"#);
    assert!(r.message.ends_with("Say what identifies a row: `by [id]`"), "{}", r.message);
    // And so is the parser's, for a `by` with nothing after it (owed since
    // round 17): it named `[student]` to every reader.
    let r = refused("sales then widen name [product], value [revenue] by");
    assert!(r.message.ends_with("in brackets: `by [id]`"), "{}", r.message);

    // A call that takes nothing, with no `)`, is told to add one.
    for word in ["row_count", "row_number"] {
        for sentence in [format!("sales then add [x] as {word}("), format!("sales then add [x] as {word}( then take 1")] {
            assert_eq!(refused(&sentence).message, format!("`{word}(` is never closed. Add a `)` after it"), "{sentence}");
        }
    }
}

/// Round 12's findings: what the printers write for a value they had each
/// spelled their own way, and the refusals that named a cause the sentence did
/// not have or showed a fixed column where the reader's word was there to use.
#[test]
fn round_twelve_printers_write_every_seat_and_examples_use_the_readers_words() {
    let conn = sales();
    let schema = schema_of(&conn, "sales");
    let others = Tables::new([("products", Schema::new([("product", Type::Text), ("price", Type::Number)]))]);
    let printed = |sentence: &str, backend: &str| {
        compile_tables(sentence, &schema, &others, backend)
            .unwrap_or_else(|e| panic!("{sentence} as {backend}: {}", e.message))
            .text
    };

    // pandas' grouped summarize of what named aggregation cannot hold is
    // worked out over each group's rows; it had aggregated the group column.
    let pandas = printed("sales then summarize [margin] as total([revenue] - [cost]), [per_row] as total([revenue]) / row_count() by [region]", "pandas");
    assert!(pandas.contains(r#"apply(lambda d: pd.Series({"margin": (d["revenue"] - d["cost"]).sum(min_count=1), "per_row": ((d["revenue"].sum(min_count=1) / pd.Series([len(d)]).replace(0, np.nan))).iloc[0]}), include_groups=False)"#), "{pandas}");
    assert!(!pandas.contains(r#"("region", "#), "{pandas}");
    // One aggregate of one column keeps named aggregation.
    assert!(printed("sales then summarize [t] as total([revenue]) by [region]", "pandas").contains(r#"agg(t=("revenue", "#));

    // A computed cell is worked out first, then pivoted, in all three.
    let cell = "sales then widen name [product], value total([revenue] - [cost]) by [region] giving [Widget, Gadget]";
    let dplyr = printed(cell, "dplyr");
    assert!(dplyr.contains("summarise(value = ") && dplyr.contains(".by = c(region, product)) |>\n  pivot_wider(") && dplyr.contains("values_from = value"), "{dplyr}");
    let polars = printed(cell, "polars");
    assert!(polars.contains(r#"group_by(["region", "product"], maintain_order=True).agg("#) && polars.contains(r#"values="value""#), "{polars}");
    let pandas = printed(cell, "pandas");
    assert!(pandas.contains(r#"groupby(["region", "product"], dropna=False).apply(lambda d: (d["revenue"] - d["cost"]).sum(min_count=1), include_groups=False)"#), "{pandas}");

    // Spark refuses `*` inside a pivot, so `row_count()` counts a value every
    // row has, in every seat.
    for sentence in ["sales then widen name [product], value row_count() by [region] giving [Widget, Gadget]", "sales then summarize [n] as row_count() by [region]"] {
        let spark = printed(sentence, "pyspark");
        assert!(spark.contains("F.count(F.lit(1))") && !spark.contains(r#"F.count("*")"#), "{spark}");
    }
    // polars' pivot takes eight names for its function, and `std` is not one.
    let polars = printed("sales then widen name [product], value standard_deviation([revenue]) by [region]", "polars");
    assert!(polars.contains("aggregate_function=pl.element().std()") && polars.contains("sort_columns=True"), "{polars}");
    // Without `giving`, the new columns are sorted, as the query sorts them.
    let dplyr = printed("sales then widen name [product], value total([revenue]) by [region]", "dplyr");
    assert!(dplyr.contains("names_sort = TRUE"), "{dplyr}");
    assert!(!printed("sales then widen name [product], value total([revenue]) by [region] giving [Widget, Gadget]", "dplyr").contains("names_sort"));

    // R's `min` and `max` of a truth are numbers, so its extremes are `all`
    // and `any`, in a summarize and in a cell alike.
    let dplyr = printed("sales then add [big] as [revenue] > 150 then summarize [low] as smallest([big]), [high] as largest([big]) by [region]", "dplyr");
    assert!(dplyr.contains("else all(big, na.rm = TRUE)") && dplyr.contains("else any(big, na.rm = TRUE)"), "{dplyr}");
    let dplyr = printed("sales then add [big] as [revenue] > 150 then widen name [product], value largest([big]) by [region]", "dplyr");
    assert!(dplyr.contains(r"values_fn = \(x) if (all(is.na(x))) x[NA_integer_] else any(x, na.rm = TRUE)"), "{dplyr}");

    // A written value is put in the library's own wrapper where it stands as
    // a column or is what a method is asked of.
    let constants = r#"sales then add [g] as 1, [h] as -1, [label] as upper("x"), [flag] as yes"#;
    let polars = printed(constants, "polars");
    for part in [r#"pl.lit(1).alias("g")"#, r#"pl.lit((0 - 1)).alias("h")"#, r#"pl.lit("x").str.to_uppercase()"#, r#"pl.lit(True).alias("flag")"#] {
        assert!(polars.contains(part), "{part} in {polars}");
    }
    let spark = printed(constants, "pyspark");
    for part in [r#"withColumn("g", F.lit(1))"#, r#"F.upper(F.lit("x"))"#, r#"withColumn("flag", F.lit(True))"#] {
        assert!(spark.contains(part), "{part} in {spark}");
    }
    let pandas = printed(r#"sales then add [n] as characters("abc")"#, "pandas");
    assert!(pandas.contains(r#"pd.Series("abc", index=d.index).str.len()"#), "{pandas}");

    // The refusals: each example is followed where its caret points, and
    // answers.
    let refused = |sentence: &str| compile_tables(sentence, &schema, &others, "sql").err().unwrap_or_else(|| panic!("{sentence} answered"));
    let last_example = |message: &str| message.rsplit('`').nth(1).expect("an example").to_string();
    let follow = |sentence: &str| {
        let r = refused(sentence);
        let span = r.span.expect("a caret");
        let example = last_example(&r.message);
        let followed = format!("{}{example}{}", &sentence[..span.start], &sentence[span.start + span.len..]);
        (r.message, followed)
    };
    let answers = |sentence: &str, followed: &str| {
        compile_tables(followed, &schema, &others, "sql").unwrap_or_else(|e| panic!("{sentence}\n  became {followed}\n  {}", e.message));
    };
    for (sentence, told) in [
        ("sales then summarize [x] as total([revenue]) by region", "`by [region]`"),
        ("sales then summarize [x] as total([revenue]) by region, product then take 1", "`by [region, product]`"),
        ("sales then sort [revenue] then take 1 by region", "`by [region]`"),
        (r#"sales then add [x] as total([revenue]) by "region""#, "`by [region]`"),
        ("sales then join products by product", "`by [product]`"),
        ("sales then join products by [product] is product", "`is [product]`"),
        ("sales then join products by [product] unmatched both", r#"`unmatched "both"`"#),
        ("sales then join products by [product] unmatched", r#"`unmatched "both"`"#),
        ("sales then keep where [region] is 'West'", r#"`"West"`"#),
        ("sales then lengthen [revenue, cost] as [a], [b], [c]", "`name [a], value [b]`"),
        (r#"sales then keep where [region] in ("West", "East")"#, r#"`is in {"West", "East"}`"#),
        ("sales then keep where matching(not by [product])", "`not matching(products, by [product])`"),
        ("sales then keep where matching(by [product])", "`matching(products, by [product])`"),
        ("sales then keep where matching(where, by [product])", "`matching(products, by [product])`"),
    ] {
        let (message, followed) = follow(sentence);
        assert!(message.ends_with(told), "{sentence}\n  {message}");
        answers(sentence, &followed);
    }
    // A table's place with a `(` after the word, or a `,` before `join`'s
    // `by`, is told so, and the step shown answers in place of the reader's.
    for (sentence, told) in [
        ("sales then join upper(products) by [product]", "`join products by [product]`"),
        ("sales then join products, by [product]", "`join products by [product]`"),
        ("sales then join not by [product]", "`join products by [product]`"),
        ("sales then add_rows upper(sales)", "`add_rows sales`"),
    ] {
        let message = refused(sentence).message;
        assert!(message.ends_with(told) && !message.contains("`then`"), "{sentence}\n  {message}");
        answers(sentence, &format!("sales then {}", last_example(&message)));
    }
    let message = refused("upper(sales) then take 3").message;
    assert!(message.ends_with("`sales then take 3`"), "{message}");
    answers("upper(sales) then take 3", &last_example(&message));

    // `pick`'s row question is checked as `keep` would check it before
    // `keep` is shown: a number against text is told that first.
    let message = refused(r#"sales then pick where [cost] > "revenue""#).message;
    assert!(message.starts_with("this compares a number with text"), "{message}");
    assert!(refused("sales then pick where [cost] > [revenue]").message.ends_with("`then keep where [cost] > [revenue]`"));
}

/// **A function of one value round a group's answer answers, in every seat
/// arithmetic round one answers in** (round 12's finding 9). `round_below(
/// average([cost]))` was told `round_below` "is already asking about a whole
/// group", the words for an aggregate inside an aggregate, and shown
/// `round_below([cost])`, which answers each row's own cost.
///
/// Making it answer found three things the checker and the query had let
/// through: an `add` wrote the aggregate inside a function without its
/// `OVER`, a `widen` cell worked out round an aggregate was written into
/// every row, and a column read from one row beside an aggregate in a
/// `summarize` or a cell passed the checker for DuckDB to refuse.
#[test]
fn a_function_round_a_groups_answer_answers_where_arithmetic_round_one_does() {
    let conn = sales();
    let owned = |rows: &[&[&str]]| -> Vec<Vec<String>> {
        rows.iter().map(|r| r.iter().map(|c| c.to_string()).collect()).collect()
    };

    // The whole table's answer, and each group's, handed to every row.
    let (_, rows) = run(&conn, "sales then add [x] as round_below(average([cost])) then pick [x] then take 1");
    assert_eq!(rows, owned(&[&["68"]]));
    let (_, rows) = run(&conn, "sales then add [x] as round_below(average([cost])) by [region] then sort [region], [cost] then pick [region, x]");
    assert_eq!(rows, owned(&[&["East", "100"], &["West", "60"], &["West", "60"], &["West", "60"], &["West", "60"]]));
    // Inside a function of several values too, beside the row's own column.
    let (_, rows) = run(&conn, "sales then add [x] as first_present(largest([cost]), 0) - [cost] by [region] then sort [region], [cost] then pick [x]");
    assert_eq!(rows, owned(&[&["0.0"], &["60.0"], &["50.0"], &["50.0"], &["0.0"]]));

    // One row per group.
    let (_, rows) = run(&conn, "sales then summarize [x] as round_above(average([revenue]) / 7), [t] as to_text(total([cost])) by [region]");
    assert_eq!(rows, owned(&[&["East", "72", "100"], &["West", "27", "240"]]));

    // A cell worked out round an aggregate is worked out per cell, then
    // spread, with `giving` and without.
    let (columns, rows) = run(&conn, "sales then widen name [product], value round_below(average([revenue])) + 1 by [region] giving [Widget, Gadget]");
    assert_eq!(columns, ["region", "Widget", "Gadget"]);
    assert_eq!(rows, owned(&[&["East", "501", "missing"], &["West", "151", "226"]]));
    let (_, rows) = run(&conn, "sales then widen name [product], value total([revenue]) / row_count() by [region] giving [Widget, Gadget]");
    assert_eq!(rows, owned(&[&["East", "500.0", "missing"], &["West", "150.0", "225.0"]]));
    // Without `giving` the engine names the columns, so the query is asked
    // directly: it ran into a bare aggregate beside every column before.
    let schema = schema_of(&conn, "sales");
    let query = compile("sales then widen name [product], value total([revenue]) / row_count() by [region]", &schema, "sql")
        .unwrap_or_else(|d| panic!("{}", d.message))
        .text;
    let found: Vec<(String, Option<f64>, Option<f64>)> = conn
        .prepare(&query)
        .unwrap_or_else(|e| panic!("{e}\n{query}"))
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .expect("rows")
        .collect::<Result<_, _>>()
        .expect("rows");
    assert_eq!(found, [("East".to_string(), None, Some(500.0)), ("West".to_string(), Some(225.0), Some(150.0))]);

    let refused = |sentence: &str| match compile(sentence, &schema, "sql") {
        Ok(_) => panic!("{sentence} answered"),
        Err(d) => d,
    };
    let followed = |sentence: &str| {
        let r = refused(sentence);
        let span = r.span.expect("a caret");
        let example = r.message.rsplit('`').nth(1).expect("an example").to_string();
        (r.message.clone(), format!("{}{example}{}", &sentence[..span.start], &sentence[span.start + span.len..]))
    };

    // `keep` and `fill_missing` reach the group's answer made a column first.
    let r = refused("sales then keep where round_below(average([cost])) > 40");
    assert!(r.message.ends_with("`then add [average_cost] as average([cost]) then keep where round_below([average_cost]) > 40`"), "{}", r.message);

    // A column read from one row beside an aggregate is the checker's to
    // refuse, under the column, and the first wrap followed answers.
    for sentence in [
        "sales then summarize [x] as total([revenue]) + [cost] by [region]",
        "sales then summarize [x] as first_present(average([cost]), [cost])",
        "sales then widen name [product], value total([revenue]) + [cost] by [region] giving [Widget, Gadget]",
    ] {
        let (message, followed) = followed(sentence);
        assert!(message.contains("`[cost]`") && message.ends_with("`total([cost])`, `average([cost])` or `largest([cost])`"), "{sentence}\n  {message}");
        let (_, rows) = run(&conn, &followed.replace("`total([cost])`, `average([cost])` or ", ""));
        assert!(!rows.is_empty(), "{followed}");
    }
    // Text is offered what text takes.
    let r = refused("sales then sort [revenue] then summarize [x] as join_text(first([region]), [product]) by [region]");
    assert!(r.message.ends_with("`largest([product])`, `smallest([product])`, or `first([product])` after a `sort`"), "{}", r.message);

    // An aggregate inside an aggregate is still refused, and a window still
    // may not hold one.
    let r = refused("sales then summarize [x] as total(round_below(average([cost])))");
    assert!(r.message.starts_with("`total` is already asking about a whole group"), "{}", r.message);
    let r = refused("sales then sort [revenue] then add [x] as running_total(average([cost]))");
    assert!(r.message.starts_with("`running_total` is already asking about a whole group"), "{}", r.message);
}

/// **What the thirteenth test round found, held where it was found.** Each
/// refusal's example is the reader's own words, under a caret on what it
/// replaces, and followed it answers; the query answers one way whatever the
/// rows' order; and the printers write what their library runs.
#[test]
fn round_thirteen_examples_hold_the_readers_words_and_the_query_one_answer() {
    let conn = sales();
    let schema = schema_of(&conn, "sales");
    let refused = |sentence: &str| match compile(sentence, &schema, "sql") {
        Ok(_) => panic!("{sentence} answered"),
        Err(d) => d,
    };
    // The example put where the caret points, as a reader would paste it.
    let followed = |sentence: &str| -> String {
        let r = refused(sentence);
        let span = r.span.expect("a caret");
        let example = r.message.rsplit('`').nth(1).expect("an example").to_string();
        format!("{}{example}{}", &sentence[..span.start], &sentence[span.start + span.len..])
    };

    // A list in parentheses after a marker is the reader's names, and the
    // caret reaches its `)`.
    let sentence = "sales then summarize [x] as total([revenue]) by (region, product)";
    assert!(refused(sentence).message.ends_with("`by [region, product]`"));
    let (columns, rows) = run(&conn, &followed(sentence));
    assert_eq!(columns, ["region", "product", "x"]);
    assert_eq!(rows.len(), 3, "by region and product, not by product alone");

    // `is in` holds the reader's values; `matching`'s `by` example is its clause.
    assert!(refused(r#"sales then keep where [region] in "Central""#).message.ends_with(r#"`is in {"Central"}`"#));
    assert!(refused("sales then keep where [region] in West, East").message.ends_with(r#"`is in {"West", "East"}`"#));
    let (_, rows) = run(&conn, &followed("sales then keep where [region] in West, East"));
    assert_eq!(rows.len(), 5);
    // The short forms, followed, are the same questions.
    for (short, whole) in [
        (r#"[region] in {"West", "East"} and [cost] > 1"#, r#"[region] is in {"West", "East"} and [cost] > 1"#),
        (r#"[region] not in {"West"}"#, r#"[region] is not in {"West"}"#),
        (r#"[product] starts "W" or [region] is "East""#, r#"[product] starts with "W" or [region] is "East""#),
        (r#"not ([product] ends "t")"#, r#"not ([product] ends with "t")"#),
    ] {
        assert_eq!(followed(&format!("sales then keep where {short}")), format!("sales then keep where {whole}"));
    }
    assert_eq!(followed("sales then rename [revenue] as [earned] then take 2"), "sales then rename [earned] as [revenue] then take 2");
    let r = refused("sales then keep where matching(sales, by 3)");
    assert!(r.message.contains("in brackets: `by [id]`,"), "{}", r.message);
    let r = refused("sales then keep where matching(sales, by)");
    let span = r.span.expect("a caret");
    assert_eq!(&"sales then keep where matching(sales, by)"[span.start..span.start + span.len], "by", "the reader's `)` is theirs");

    // `name` and `value` hold the reader's words.
    let sentence = "sales then lengthen [revenue, cost] as name measure, value [amount]";
    assert!(refused(sentence).message.ends_with("`lengthen [revenue, cost] as name [measure], value [amount]`"));
    let sentence = "sales then lengthen [revenue, cost] as name [measure], value amount, other";
    let r = refused(sentence);
    assert!(r.message.contains("and 2 were written") && r.message.ends_with("value [amount]`"), "{}", r.message);
    let sentence = "sales then lengthen [revenue, cost] as name (measure, label), value [amount]";
    assert!(refused(sentence).message.ends_with(r#"`lengthen [revenue, cost] as name "{measure}_{label}", value [amount]`"#));
    let sentence = "sales then lengthen [revenue, cost] as name, value [amount]";
    assert!(refused(sentence).message.contains("`lengthen [revenue, cost] as name [question], value [amount]`"), "the reader's `,` stays");

    // `then` where a table's name goes keeps the reader's other words.
    let r = refused("sales then keep where matching(then, by [product])");
    assert!(r.message.ends_with("`matching(products, by [product])`"), "{}", r.message);

    // A conversion with nothing to convert is refused before a row is read,
    // and a lone `missing` is told to say its kind.
    assert!(refused("sales then add [d] as to_date([revenue])").message.contains("which holds no date"));
    let r = refused("sales then add [a] as missing");
    assert!(r.message.ends_with("`to_number(missing)`, `to_text(missing)` or `to_date(missing)`"), "{}", r.message);
    let (_, rows) = run(&conn, "sales then add [a] as to_number(missing) then keep where [a] is missing then pick [a]");
    assert_eq!(rows.len(), 5);
    assert!(refused("sales then keep where missing").message.contains("`[column] is missing`"));

    // **One `widen` that holds a missing name and an unlisted one is told the
    // missing name, whichever row comes first** (round 13): the guards asked
    // each row, and the first one a row met spoke.
    for order in ["ASC", "DESC"] {
        let conn = Connection::open_in_memory().expect("an in-memory database");
        conn.execute_batch(&format!(
            "CREATE TABLE holes AS SELECT * FROM (VALUES ('West', 'Gizmo', 1.0), ('West', NULL, 2.0), ('East', 'Widget', 3.0)) t(region, product, revenue) ORDER BY product {order} NULLS LAST;"
        ))
        .expect("the fixture table");
        let schema = schema_of(&conn, "holes");
        let query = compile("holes then widen name [product], value [revenue] by [region] giving [Widget]", &schema, "sql")
            .unwrap_or_else(|d| panic!("{}", d.message))
            .text;
        let said = conn.prepare(&query).and_then(|mut s| s.query_map([], |_| Ok(())).map(|r| r.count())).err().map(|e| e.to_string()).unwrap_or_default();
        assert!(said.contains("a row has no `product`"), "{order}: {said}");
    }

    // A piece read from a column a host holds as a fraction is a whole
    // number, and past the last piece the answer is missing.
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch("CREATE TABLE t (s VARCHAR, i DOUBLE); INSERT INTO t VALUES ('a-b', 2.0), ('a-b', NULL), ('a-b', 3.0);")
        .expect("the fixture table");
    let (_, rows) = run_on(&conn, r#"t then add [p] as split_text([s], "-", [i]) then pick [p]"#, "t");
    assert_eq!(rows, vec![vec!["b".to_string()], vec!["missing".to_string()], vec!["missing".to_string()]]);
    // A date written out with something after it is read the same on every
    // DuckDB: refused, where 1.5 read the date and 2.0 refused it.
    conn.execute_batch("CREATE TABLE d (on_ VARCHAR); INSERT INTO d VALUES ('2026-01-06 10:30:00');").expect("the fixture table");
    let (_, rows) = run_on(&conn, "d then add [day] as to_text(to_date([on_])) then pick [day]", "d");
    assert_eq!(rows, vec![vec!["2026-01-06".to_string()]]);
    conn.execute_batch("INSERT INTO d VALUES ('2026-01-06, 2026-01-07');").expect("one more row");
    let schema = schema_of(&conn, "d");
    let query = compile("d then add [day] as to_date([on_])", &schema, "sql").expect("it checks").text;
    let said = conn.prepare(&query).and_then(|mut s| s.query_map([], |_| Ok(())).map(|r| r.count())).err().map(|e| e.to_string()).unwrap_or_default();
    assert!(said.contains("2026-01-06, 2026-01-07"), "refused, for that text: {said}");

    // What each printer writes where its library wants another kind of thing.
    let wide = Schema::new([
        ("region", Type::Text),
        ("product", Type::Text),
        ("revenue", Type::Number),
        ("cost", Type::Number),
        ("ordered_on", Type::Text),
        ("b", Type::Truth),
        ("d", Type::Date),
    ]);
    let printed = |sentence: &str, backend: &str| {
        compile(sentence, &wide, backend).unwrap_or_else(|d| panic!("{sentence}: {}", d.message)).text
    };
    let dplyr = printed("sales then summarize [a] as total([revenue]) > 200 by [product]", "dplyr");
    assert!(dplyr.contains("((if (all(is.na(revenue))) revenue[NA_integer_] else sum(revenue, na.rm = TRUE)) > 200)"), "{dplyr}");
    assert!(printed("sales then add [t] as to_text([b])", "dplyr").contains(r#"if_else(b, "true", "false")"#));
    assert!(printed(r#"sales then add [t] as replace_text([product], [region], "/")"#, "dplyr").contains("stringr::str_replace_all(product, stringr::fixed(region), \"/\")"));
    assert!(printed("sales then add [n] as to_number([b])", "pandas").contains(r#"d["b"].astype("Float64")"#));
    assert!(printed("sales then add [t] as to_text([b])", "pandas").contains(r#".map({True: "true", False: "false"})"#));
    assert!(printed("sales then keep where yes", "pandas").contains("pd.Series(True, index=d.index)"));
    assert!(printed(r#"sales then keep where between([ordered_on], "2026-01-04", "Gizmo")"#, "polars").contains(r#"pl.lit("2026-01-04"), pl.lit("Gizmo")"#));
    assert!(printed(r#"sales then add [p] as split_text([product], "-", 2)"#, "polars").contains("list.get(1, null_on_oob=True)"));
    assert!(printed("sales then add [x] as to_date([d])", "polars").contains(r#"pl.col("d").cast(pl.Date)"#));
    assert!(printed("sales then keep where yes", "pyspark").contains("filter(F.lit(True))"));
}

/// **What the fourteenth test round found, held where it was found.** The
/// new examples stand under carets the size of what they replace, a date
/// meets a number with its parts named rather than a conversion that is
/// refused, a `then` or a `by` where a table goes keeps the reader's words,
/// and the printers keep the kind the query gives.
#[test]
fn round_fourteen_examples_fit_their_carets_and_the_printers_keep_kinds() {
    let wide = Schema::new([
        ("region", Type::Text),
        ("product", Type::Text),
        ("revenue", Type::Number),
        ("cost", Type::Number),
        ("ordered_on", Type::Text),
        ("b", Type::Truth),
        ("d", Type::Date),
    ]);
    let refused = |sentence: &str| match compile(sentence, &wide, "sql") {
        Ok(_) => panic!("{sentence} answered"),
        Err(d) => d,
    };
    let under = |sentence: &str| {
        let r = refused(sentence);
        let span = r.span.expect("a caret");
        sentence[span.start..span.start + span.len].to_string()
    };

    // A new example under a caret on the whole argument, brackets and all.
    assert_eq!(under("sales then add [r] as round_below([d])"), "[d]");
    // A date meets a number: its parts, not a conversion that is refused.
    // Since round 18, a date and a count of days are told `days_after`, under
    // the whole sum, and a date times a number keeps the parts.
    let r = refused("sales then add [r] as [d] + 1");
    assert!(r.message.ends_with("`days_after([d], 1)`") && !r.message.contains("Convert it first"), "{}", r.message);
    assert_eq!(under("sales then add [r] as [d] + 1"), "[d] + 1");
    let r = refused("sales then add [r] as [d] * 2");
    assert!(r.message.contains("`year([d])`, `month([d])` or `day([d])`") && !r.message.contains("Convert it first"), "{}", r.message);
    for sentence in ["sales then keep where [d] > 3", "sales then add [x] as first_present([d], [revenue])"] {
        let r = refused(sentence);
        assert!(r.message.contains("No word makes a date a number") && !r.message.contains("Convert one of them first"), "{sentence}\n  {}", r.message);
    }
    assert!(refused("sales then summarize [t] as total([d])").message.ends_with("`total(year([d]))`"));
    // A plain name in quotes is offered in brackets.
    assert!(refused(r#"sales then lengthen [revenue, cost] as name "measure", value [amount]"#).message.ends_with("`[measure]`"));
    // `then` before a table in parentheses, and a stray `by`, keep the
    // reader's other words and write the table once.
    assert!(refused("sales then keep where matching(then (products), by [product])").message.ends_with("`matching(products, by [product])`"));
    assert!(refused("then (sales) then take 3").message.ends_with("`sales then take 3`"));
    assert!(refused("sales then join then (products) by [product]").message.ends_with("`join products by [product]`"));
    assert!(refused("sales then keep where matching(by, by [product])").message.ends_with("`matching(products, by [product])`"));

    // The printers, each where round 14 found it.
    let printed = |sentence: &str, backend: &str| {
        compile(sentence, &wide, backend).unwrap_or_else(|d| panic!("{sentence}: {}", d.message)).text
    };
    assert!(printed(r#"sales then add [r] as replace_text([product], "-", [region])"#, "dplyr")
        .contains("if_else(is.na(region), NA_character_, stringr::str_replace_all(product, stringr::fixed(\"-\"), region))"));
    assert!(printed("sales then sort [d] then add [a] as not first([b]) by [region, product]", "pandas").contains(".transform(lambda s: s.iloc[0]).astype(\"boolean\")"));
    assert!(printed(r#"sales then add [p] as split_text([product], "-", 2)"#, "pandas").contains(".str[1].astype(\"string\")"));
    assert!(printed(r#"sales then keep where join_text("Widget", "-") is "Widget-""#, "pandas").contains("loc[lambda d: pd.Series("));
    assert!(printed("sales then fill_missing [cost] as -1", "pyspark").contains("F.coalesce(F.col(\"cost\"), F.lit((0 - 1)))"));
    assert!(printed(r#"sales then add [p] as split_text([product], "-", [cost])"#, "polars").contains("pl.col(\"cost\").cast(pl.Float64).floor()"));
}

/// Round 15's examples, each in the reader's words where its caret points,
/// and the printers' new spellings.
#[test]
fn round_fifteen_examples_keep_the_readers_words_and_the_printers_run_a_hole() {
    let wide = Schema::new([
        ("region", Type::Text),
        ("product", Type::Text),
        ("revenue", Type::Number),
        ("cost", Type::Number),
        ("d", Type::Date),
    ]);
    let refused = |sentence: &str| match compile(sentence, &wide, "sql") {
        Ok(_) => panic!("{sentence} answered"),
        Err(d) => d,
    };
    let under = |sentence: &str| {
        let r = refused(sentence);
        let span = r.span.expect("a caret");
        sentence[span.start..span.start + span.len].to_string()
    };

    // The reader's `by` once, after a stray one; a table in parentheses with
    // no word before it, with the reader's `by` kept.
    assert!(refused("sales then keep where matching(by by [product])").message.ends_with("`matching(products, by [product])`"));
    let r = refused("sales then join (products) by [product]");
    assert!(r.message.ends_with("`join products by [product]`"), "{}", r.message);
    assert_eq!(under("sales then join (products) by [product]"), "(products)");
    assert!(refused("sales then keep where matching((products), by [product])").message.ends_with("`matching(products, by [product])`"));

    // `this column` for a column; `this` for a written value.
    assert!(refused("sales then summarize [t] as total([region])").message.contains("and this column is text"));
    assert!(refused("sales then summarize [t] as average([d])").message.contains("and this column is a date, which holds no number"));

    // A date's parts, where a date meets a number in four more places.
    for sentence in [
        "sales then add [x] as remainder([d], 2)",
        r#"sales then add [x] as split_text([product], "-", [d])"#,
    ] {
        assert!(refused(sentence).message.ends_with("`year([d])`, `month([d])` or `day([d])`"), "{sentence}");
    }
    for sentence in ["sales then add [x] as when([revenue] > 1, [d], otherwise 3)", "sales then keep where between([d], 1, 3)"] {
        assert!(refused(sentence).message.ends_with("`year`, `month` and `day` read them"), "{sentence}");
    }

    // A bare column's caret takes in its brackets.
    assert_eq!(under("sales then fill_missing [revenue] as [d]"), "[d]");
    assert_eq!(under("sales then add [f] as first_present([d], [revenue])"), "[revenue]");

    // The printers.
    let printed = |sentence: &str, backend: &str| {
        compile(sentence, &wide, backend).unwrap_or_else(|d| panic!("{sentence}: {}", d.message)).text
    };
    assert!(printed(r#"sales then add [j] as join_text([product], to_text(missing))"#, "sql").contains("CAST((\"product\" || CAST(NULL AS STRING)) AS STRING)"));
    assert!(printed("sales then add [e] as to_date(missing)", "polars").contains("pl.lit(None).cast(pl.Date)"));
    assert!(printed(r#"sales then add [r] as replace_text([product], "-", to_text(missing))"#, "dplyr").contains("if (is.na(as.character(NA))) NA_character_ else "));
    assert!(printed("sales then add [s] as [product] starts with [region]", "pandas").contains("apply(lambda t: t.x.startswith(t.p) if t.notna().all() else pd.NA, axis=1)"));
    assert!(printed("sales then fill_missing [cost] as when([revenue] > 200, 1, otherwise 0)", "pandas").contains("notna(), pd.Series(np.select("));
}

/// **A function handed a written `missing` is refused, as a lone one is**
/// (ruled 2026-11-12, round 14's question 24), and shown the hole itself
/// with its kind. The conversions that write one stand, and so does
/// `first_present`, where the `missing` sits beside a value.
#[test]
fn a_function_handed_missing_is_told_to_write_the_hole_with_its_kind() {
    let conn = sales();
    let schema = schema_of(&conn, "sales");
    let refused = |sentence: &str| match compile(sentence, &schema, "sql") {
        Ok(_) => panic!("{sentence} answered"),
        Err(d) => d.message,
    };
    // The reader's own call, with the hole given the kind its place takes
    // (round 15): the hole the call answered, `to_number(missing)` for
    // `first(missing)`, was refused again in a `summarize`. Each example,
    // put where the reader's call stood, answers.
    for (sentence, call, example) in [
        ("sales then add [y] as year(missing)", "year(missing)", "year(to_date(missing))"),
        ("sales then add [t] as upper(missing)", "upper(missing)", "upper(to_text(missing))"),
        ("sales then summarize [a] as first(missing)", "first(missing)", "first(to_number(missing))"),
        ("sales then summarize [a] as total(missing)", "total(missing)", "total(to_number(missing))"),
        ("sales then summarize [a] as last(missing) by [region]", "last(missing)", "last(to_number(missing))"),
        (r#"sales then add [p] as split_text([product], "-", missing)"#, r#"split_text([product], "-", missing)"#, r#"split_text([product], "-", to_number(missing))"#),
        (r#"sales then add [r] as replace_text([product], "-", missing)"#, r#"replace_text([product], "-", missing)"#, r#"replace_text([product], "-", to_text(missing))"#),
        (r#"sales then add [j] as join_text(missing, "-")"#, r#"join_text(missing, "-")"#, r#"join_text(to_text(missing), "-")"#),
    ] {
        let message = refused(sentence);
        assert!(message.contains(&format!("Write the hole with its kind: `{example}`")), "{sentence}\n{message}");
        let followed = sentence.replace(call, example);
        let (_, rows) = run(&conn, &followed);
        assert!(!rows.is_empty(), "{followed}");
    }
    assert!(refused("sales then summarize [a] as first(missing)").ends_with("`first(to_number(missing))`, `first(to_text(missing))` or `first(to_date(missing))`"));
    assert!(refused("sales then keep where between([revenue], missing, 300)").starts_with("`between` measures from two ends"));
    // `join_rows` takes a column, so the hole is made one, with its kind.
    assert!(refused(r#"sales then summarize [a] as join_rows(missing, ", ")"#)
        .ends_with(r#"`then add [t] as to_text(missing) then summarize [a] as join_rows([t], ", ")`"#));
    for answers in ["sales then add [a] as first_present([cost], missing)", "sales then add [a] as to_text(missing)"] {
        let (_, rows) = run(&conn, answers);
        assert_eq!(rows.len(), 5, "{answers}");
    }
}

/// **An operator handed a written `missing` is refused as a function handed
/// one is** (ruled 2026-11-12, round 15's question 23), with the hole given
/// the other side's kind, and that example answers in place of the reader's.
/// `and`, `or` and `not` take questions, and are told to ask one.
#[test]
fn an_operator_handed_missing_is_told_the_hole_with_its_kind() {
    let conn = sales();
    let schema = schema_of(&conn, "sales");
    let refused = |sentence: &str| match compile(sentence, &schema, "sql") {
        Ok(_) => panic!("{sentence} answered"),
        Err(d) => d.message,
    };
    for (sentence, value, example) in [
        ("sales then add [r] as [revenue] + missing", "[revenue] + missing", "[revenue] + to_number(missing)"),
        ("sales then add [r] as missing * [cost]", "missing * [cost]", "to_number(missing) * [cost]"),
        ("sales then add [r] as [revenue] > missing", "[revenue] > missing", "[revenue] > to_number(missing)"),
        ("sales then add [r] as [product] starts with missing", "[product] starts with missing", "[product] starts with to_text(missing)"),
        ("sales then add [r] as [product] contains missing", "[product] contains missing", "[product] contains to_text(missing)"),
    ] {
        let message = refused(sentence);
        assert!(message.ends_with(&format!("Write the hole with its kind: `{example}`")), "{sentence}\n{message}");
        let (_, rows) = run(&conn, &sentence.replace(value, example));
        assert_eq!(rows.len(), 5, "{sentence}");
    }
    for sentence in ["sales then add [r] as not missing", "sales then keep where [revenue] > 1 and missing"] {
        assert!(refused(sentence).ends_with("is a hole, not a question. Ask a question in its place"), "{sentence}");
    }
    // Beside `or` it is the question about holes, asked of the column beside it.
    let message = refused("sales then keep where missing or [revenue] > 1");
    assert!(message.ends_with("Write the whole question again: `[revenue] is missing or [revenue] > 1`"), "{message}");
    // `[revenue] is missing` is the question about holes, and answers.
    let (_, rows) = run(&conn, "sales then keep where [revenue] is missing");
    assert!(rows.is_empty());
}

/// **A hole in a set is refused** (ruled 2026-11-12, round 15): the query
/// answered missing, not no, for every row the set did not hold, and three
/// printers answered no. The example asks both questions the reader meant.
#[test]
fn a_hole_in_a_set_is_told_to_ask_about_holes_apart() {
    let conn = sales();
    let schema = schema_of(&conn, "sales");
    let refused = |sentence: &str| match compile(sentence, &schema, "sql") {
        Ok(_) => panic!("{sentence} answered"),
        Err(d) => d.message,
    };
    for (sentence, example) in [
        ("sales then keep where [revenue] is in {100, missing}", "[revenue] is in {100} or [revenue] is missing"),
        ("sales then keep where [cost] > 1 and [revenue] is in {100, missing}", "([revenue] is in {100} or [revenue] is missing)"),
        ("sales then keep where [revenue] is in {to_number(missing)}", "[revenue] is missing"),
        ("sales then keep where [revenue] is not in {missing}", "[revenue] is not missing"),
        ("sales then keep where [revenue] is not in {100, missing}", "not ([revenue] is in {100} or [revenue] is missing)"),
    ] {
        let message = refused(sentence);
        assert!(message.ends_with(&format!("To ask about holes too: `{example}`")), "{sentence}\n{message}");
        let followed = format!("sales then keep where {example}");
        run(&conn, &followed);
    }
    let (_, rows) = run(&conn, "sales then keep where [revenue] is in {100} or [revenue] is missing");
    assert_eq!(rows.len(), 1);
}

/// **A set's example pasted where its caret points keeps the reader's `and`
/// out of its `or`** (round 17). Written bare, `[revenue] is in {100} or
/// [revenue] is [cost]` beside `and [region] is "East"` took the `and` into
/// its second half and answered West's 100 row, which is not East.
#[test]
fn a_sets_example_pasted_beside_and_answers_the_question_asked() {
    let conn = sales();
    let schema = schema_of(&conn, "sales");
    for (reader, meant) in [
        (
            r#"sales then keep where [revenue] is in {[cost], 100} and [region] is "East""#,
            r#"sales then keep where ([revenue] is 100 or [revenue] is [cost]) and [region] is "East""#,
        ),
        (
            r#"sales then keep where [region] is "East" and [revenue] is in {[cost], 100}"#,
            r#"sales then keep where [region] is "East" and ([revenue] is 100 or [revenue] is [cost])"#,
        ),
        (
            r#"sales then keep where not [revenue] is in {[cost], 100}"#,
            r#"sales then keep where not ([revenue] is 100 or [revenue] is [cost])"#,
        ),
        (
            r#"sales then keep where [revenue] is in {100, missing} and [region] is "East""#,
            r#"sales then keep where ([revenue] is 100 or [revenue] is missing) and [region] is "East""#,
        ),
    ] {
        let refusal = match compile(reader, &schema, "sql") {
            Ok(_) => panic!("{reader} answered"),
            Err(d) => d,
        };
        let example = refusal.message.rsplit('`').nth(1).expect("an example in backticks").to_string();
        let mut pasted = reader.to_string();
        let span = refusal.span.expect("a refusal with a caret");
        pasted.replace_range(span.start..span.start + span.len, &example);
        let (_, got) = run(&conn, &pasted);
        let (_, want) = run(&conn, meant);
        assert_eq!(got, want, "{reader}\npasted: {pasted}");
    }
}

/// **Arithmetic on a date inside one of its parts goes on the part** (round
/// 15): `year([d] - 1)` was shown the date's parts under `[d]`, and the part
/// put there was refused as a number with no date to read.
#[test]
fn arithmetic_on_a_date_inside_its_part_is_shown_the_part_first() {
    let conn = sales();
    let schema = schema_of(&conn, "sales");
    let sentence = r#"sales then add [d] as to_date("2026-01-04") then add [x] as year([d] - 1)"#;
    let message = match compile(sentence, &schema, "sql") {
        Ok(_) => panic!("{sentence} answered"),
        Err(d) => d.message,
    };
    assert!(message.ends_with("Its year is a number, so the arithmetic goes on that: `year([d]) - 1`"), "{message}");
    let (_, rows) = run(&conn, &sentence.replace("year([d] - 1)", "year([d]) - 1"));
    assert!(rows.iter().all(|r| r.last().map(String::as_str) == Some("2025")), "{rows:?}");
}

/// **A text test whose value is read from a column is the test asked**
/// (round 16). The query wrote such a value as the `LIKE` pattern itself,
/// with no `%`, the same for all three words: `Widget` did not start `Wid`,
/// and `W_dget` and `%` matched it, while every printer asked the test.
#[test]
fn a_text_test_reads_a_columns_value_as_text_and_not_as_a_pattern() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        r"CREATE TABLE t (a VARCHAR, b VARCHAR);
          INSERT INTO t VALUES ('Widget', 'Wid'), ('Widget', 'Widget'), ('Gadget', 'get'),
            ('Widget', 'W_dget'), ('Widget', '%'), ('Widget', ''), ('Wi\dget', 'Wi\'),
            (NULL, 'x'), ('abc', NULL);",
    )
    .expect("the table");
    let pairs: [(Option<&str>, Option<&str>); 9] = [
        (Some("Widget"), Some("Wid")),
        (Some("Widget"), Some("Widget")),
        (Some("Gadget"), Some("get")),
        (Some("Widget"), Some("W_dget")),
        (Some("Widget"), Some("%")),
        (Some("Widget"), Some("")),
        (Some("Wi\\dget"), Some("Wi\\")),
        (None, Some("x")),
        (Some("abc"), None),
    ];
    let asked: [(&str, fn(&str, &str) -> bool); 3] = [
        ("starts with", |a, b| a.starts_with(b)),
        ("ends with", |a, b| a.ends_with(b)),
        ("contains", |a, b| a.contains(b)),
    ];
    for (word, test) in asked {
        let (_, rows) = run_on(&conn, &format!("t then add [s] as [a] {word} [b]"), "t");
        assert_eq!(rows.len(), pairs.len());
        for (row, (a, b)) in rows.iter().zip(pairs) {
            let want = match (a, b) {
                (Some(a), Some(b)) => format!("Boolean({}", test(a, b)),
                _ => "missing".to_string(),
            };
            assert_eq!(row[2], want, "`{a:?} {word} {b:?}`");
        }
    }
    // Worked out from the row too, not only read from it.
    let (_, rows) = run_on(&conn, r#"t then keep where [a] is "Widget" then add [s] as [a] starts with replace_text([a], "get", "")"#, "t");
    assert!(rows.iter().all(|r| r[2] == "Boolean(true"), "{rows:?}");
}

/// Round 16's refusals and printers: a set holding a column, a bare column's
/// caret over its brackets, examples that carry a value with its holes typed,
/// the wraps `summarize` offers, and the printers' guards for a value that
/// reads no row.
#[test]
fn round_sixteen_refuses_a_column_in_a_set_and_the_printers_follow_the_query() {
    let wide = Schema::new([
        ("region", Type::Text),
        ("product", Type::Text),
        ("revenue", Type::Number),
        ("cost", Type::Number),
        ("ordered_on", Type::Date),
    ]);
    let refused = |sentence: &str| match compile(sentence, &wide, "sql") {
        Ok(_) => panic!("{sentence} answered"),
        Err(d) => d,
    };
    let caret = |sentence: &str| {
        let r = refused(sentence);
        let shown = r.render(sentence);
        let marks = shown.lines().last().expect("a caret line").trim_start_matches(' ').trim_start_matches('|');
        let start = shown.lines().last().unwrap().find('^').expect("a caret") - "  | ".len();
        sentence[start..start + marks.trim().len()].to_string()
    };

    // A set holds values written out: the example asks each row apart.
    let set = "a set holds values written out, and `[cost]` is read from the table. Compare against it on its own: ";
    for (sentence, example) in [
        ("sales then keep where [revenue] is in {[cost], 100}", "`[revenue] is in {100} or [revenue] is [cost]`"),
        ("sales then keep where [revenue] is in {[cost], 100} and [region] is \"East\"", "`([revenue] is in {100} or [revenue] is [cost])`"),
        ("sales then keep where [revenue] is not in {[cost], 100}", "`not ([revenue] is in {100} or [revenue] is [cost])`"),
        ("sales then keep where [revenue] is in {[cost]}", "`[revenue] is [cost]`"),
        ("sales then keep where [revenue] is not in {[cost]}", "`[revenue] is not [cost]`"),
    ] {
        assert_eq!(refused(sentence).message, format!("{set}{example}"), "{sentence}");
    }
    assert!(refused("sales then keep where 100 is in {[revenue], [cost]}").message.ends_with("`100 is [revenue] or 100 is [cost]`"));
    assert!(compile(r#"sales then keep where [revenue] is in {to_number("100"), 500}"#, &wide, "sql").is_ok());

    // A bare column's caret takes in its brackets, wherever it is; a name in
    // a list keeps its own.
    assert_eq!(caret("sales then keep where [reveune] > 1"), "[reveune]");
    assert_eq!(caret("sales then add [x] as [region] + 1"), "[region]");
    assert_eq!(caret("sales then pick [region, reveune]"), "reveune");

    // An example that carries the reader's value carries its holes typed.
    assert!(refused("sales then sort [ordered_on] then add [r] as rolling(average([revenue] + missing), 3)")
        .message
        .ends_with("`then add [v] as [revenue] + to_number(missing) then add [r] as rolling(average([v]), 3)`"));
    assert!(refused("sales then sort [ordered_on] then add [r] as rolling(total(year(missing)), 3)")
        .message
        .ends_with("`then add [v] as year(to_date(missing)) then add [r] as rolling(total([v]), 3)`"));
    assert!(refused("sales then add [x] as previous([cost] + missing, 1)")
        .message
        .contains("`then sort [ordered_on] then add [x] as previous([cost] + to_number(missing), 1)`"));

    // Each wrap `summarize` offers answers what was asked.
    assert!(refused("sales then summarize [a] as 2 by [region]").message.ends_with("Wrap it: `first(2)`, or count the rows with `row_count()`"));
    assert!(refused("sales then summarize [a] as [region] by [product]")
        .message
        .ends_with("Wrap it: `largest([region])`, `smallest([region])`, `first([region])` after a `sort`, or count the rows with `row_count()`"));

    // The printers: an aggregate of a value that reads no row is worked out
    // over the rows; a written subject is one per row beside a column; a
    // written question, and `not` of a written truth, are the library's own.
    let printed = |sentence: &str, backend: &str| {
        compile(sentence, &wide, backend).unwrap_or_else(|d| panic!("{sentence}: {}", d.message)).text
    };
    assert!(printed("sales then summarize [a] as total(2) by [region]", "dplyr").contains("sum(rep(2, n()), na.rm = TRUE)"));
    assert!(printed("sales then summarize [a] as total(2) by [region]", "polars").contains("pl.repeat(pl.lit(2), pl.len()).sum()"));
    assert!(printed("sales then widen name [product], value total(2) by [region]", "pyspark").contains("F.sum(F.lit(2))"));
    assert!(printed("sales then add [u] as unique_count(2) by [region]", "pyspark").contains("F.collect_set(F.lit(2))"));
    assert!(printed("sales then add [w] as when(1 > 2, [revenue], otherwise [cost])", "pyspark").contains("F.when(F.lit((1 > 2)), "));
    for backend in ["pandas", "polars", "pyspark"] {
        assert!(printed("sales then add [a] as not yes", backend).contains("(not True)"), "{backend}");
    }
    assert!(printed(r#"sales then add [s] as split_text("West-Widget", [region], round_below([cost] / 50))"#, "dplyr").contains("seq_along(rep_len(\"West-Widget\", n()))"));
    assert!(printed("sales then keep where between(150, [cost], [revenue])", "dplyr").contains("between(rep_len(150, n()), cost, revenue)"));
    assert!(printed("sales then add [s] as split_text(to_text(missing), [region], 1)", "polars").contains("pl.repeat(pl.lit(None).cast(pl.String), pl.len()).str.split("));
    assert!(printed(r#"sales then keep where [revenue] is in {to_number("100"), 500}"#, "pandas").contains(r#"(d["revenue"] == 500)"#));
    assert!(printed(r#"sales then keep where [revenue] is in {to_number("100"), 500}"#, "polars").contains(r#"(pl.col("revenue") == 500)"#));
    assert!(printed("sales then add [b] as [revenue] > 150 then keep where not [b]", "pandas").contains(r#"d["b"].eq(False).fillna(False).astype(bool)"#));
    // dplyr: a question that is one value beside an answer read from the row
    // is spread to the rows, which dplyr 1.2.0 asks of `case_when`; where every
    // answer is one value too, it is left alone (round 17).
    assert!(printed("sales then add [w] as when(no, [revenue], otherwise [cost])", "dplyr").contains("case_when(rep_len(FALSE, n()) ~ revenue"));
    assert!(printed("sales then add [x] as when(total([revenue]) > 1000, [revenue], otherwise 0) by [region]", "dplyr").contains("case_when(rep_len(("));
    assert!(!printed(r#"sales then add [x] as when(average([revenue]) > 200, "high", otherwise "low")"#, "dplyr").contains("rep_len"));
    assert!(!printed("sales then add [x] as when([revenue] > 100, [revenue], otherwise 0)", "dplyr").contains("rep_len"));
    // pandas: a filler read from the rows goes through `where`, which pandas
    // 3.1 does not warn of; a written one keeps `fillna`.
    assert!(printed("sales then fill_missing [cost] as round_below([revenue])", "pandas").contains(r#"d["cost"].astype("Float64").where(d["cost"].notna(), np.floor(d["revenue"])"#));
    assert!(printed("sales then fill_missing [cost] as 0", "pandas").contains(r#"d["cost"].fillna(0)"#));
    let grouped = printed("sales then sort [ordered_on] then summarize [a] as first([product]) starts with first([region]) by [region]", "pandas");
    assert!(!grouped.contains("}, index=d.index).apply("), "{grouped}");
}

/// **What the eighteenth test round found in the printed code**: each of the
/// three ran in its host's error where god's own query answers. PySpark's
/// `log` took a whole base as a Java `Integer`, dplyr's guard bound its
/// comparison inside a group's `else`, and pandas and polars refused a whole
/// column raised to a negative whole power.
#[test]
fn round_eighteen_printed_programs_run_where_the_query_answers() {
    let schema = Schema::new([
        ("region", Type::Text),
        ("product", Type::Text),
        ("revenue", Type::Number),
        ("cost", Type::Number),
    ]);
    let printed = |sentence: &str, backend: &str| compile(sentence, &schema, backend).expect("legal").text;
    let log = printed("sales then add [l] as log([revenue], 3), [m] as log([revenue], 1.5)", "pyspark");
    assert!(log.contains("F.log(3.0, F.col(\"revenue\"))") && log.contains("F.log(1.5, F.col(\"revenue\"))"), "{log}");
    assert!(printed("sales then add [r] as power([revenue], -1)", "pandas").contains("(d[\"revenue\"].replace(0, np.nan) ** -1.0)"));
    assert!(printed("sales then add [r] as power([revenue], -1)", "polars").contains("pl.col(\"revenue\").replace(0, None).pow(-1.0)"));
    assert!(printed("sales then add [r] as power([revenue], 2)", "pandas").contains("(d[\"revenue\"] ** 2)"));
    let guard = printed(
        "sales then summarize [l] as log(total([revenue])), [s] as square_root(smallest([cost])), [p] as power(largest([cost]), 0.5) by [region, product]",
        "dplyr",
    );
    for held in [
        "if_else((if (all(is.na(revenue))) revenue[NA_integer_] else sum(revenue, na.rm = TRUE)) > 0",
        "if_else((if (all(is.na(cost))) cost[NA_integer_] else min(cost, na.rm = TRUE)) >= 0",
        "if_else((if (all(is.na(cost))) cost[NA_integer_] else max(cost, na.rm = TRUE)) >= 0",
    ] {
        assert!(guard.contains(held), "{held}\n  {guard}");
    }
}


/// What a reference query returns, every column cast to text by the query
/// itself, read the way `run` reads a table.
fn texts(conn: &Connection, sql: &str) -> Vec<Vec<String>> {
    let mut stmt = conn.prepare(sql).expect("the reference query");
    stmt.query_map([], |row| {
        (0..row.as_ref().column_count()).map(|i| row.get::<_, String>(i)).collect::<Result<Vec<_>, _>>()
    })
        .expect("rows")
        .collect::<Result<Vec<_>, _>>()
        .expect("rows")
}

/// **A `sort` reaches `first`, `last` and `join_rows` past one row group**
/// (2026-12-06). Written straight into a `GROUP BY` they read each group in the
/// order a parallel aggregate met its rows: DuckDB kept the sort while the table
/// fit in one row group, 122,880 rows, and lost it past that, in every group.
/// Small tables cannot show it, which is why every other test here passed, so
/// this one is 200,000 rows on four threads. Each answer is checked against a
/// query that says its order outright.
#[test]
fn a_sort_reaches_first_last_and_join_rows_past_one_row_group() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "SET threads = 4;
         CREATE TABLE orders AS
             SELECT 'r' || (i % 7) AS region, 'p' || (i % 3) AS product,
                    ((i * 7919) % 200000)::DOUBLE AS k, i::DOUBLE AS revenue
             FROM range(200000) t(i);",
    )
    .expect("the fixture table");
    let cases = [
        (
            "orders then sort [k] then summarize [f] as first([revenue]), [l] as last([revenue]) by [region]",
            "SELECT region, arg_min(revenue, k)::VARCHAR, arg_max(revenue, k)::VARCHAR FROM orders GROUP BY region ORDER BY region",
        ),
        (
            "orders then sort [k] descending then summarize [f] as first([revenue]) + 1",
            "SELECT (arg_max(revenue, k) + 1)::VARCHAR FROM orders",
        ),
        (
            "orders then sort [k] then add [t] as to_text([revenue]) then summarize [j] as join_rows([t], \",\") by [region]",
            "SELECT region, string_agg(revenue::BIGINT::VARCHAR, ',' ORDER BY k) FROM orders GROUP BY region ORDER BY region",
        ),
        (
            "orders then sort [k] then widen name [product], value first([revenue]) by [region] giving [p0, p1, p2]",
            "SELECT region, arg_min(revenue, k) FILTER (product = 'p0')::VARCHAR, arg_min(revenue, k) FILTER (product = 'p1')::VARCHAR, arg_min(revenue, k) FILTER (product = 'p2')::VARCHAR FROM orders GROUP BY region ORDER BY region",
        ),
    ];
    for (sentence, by_hand) in cases {
        let (_, got) = run_on(&conn, sentence, "orders");
        assert_eq!(got, texts(&conn, by_hand), "{sentence}");
    }
}

/// **With no sort, `join_rows` joins the values in their own order**
/// (2026-12-08), in a `summarize`, an `add` and a `widen`. It had joined them in
/// the order the engine read the rows, which past one row group is a different
/// order on every run: `parity/steady.py` found a `widen` of `join_rows` whose
/// text moved each time. Ordered by the value, the answer is one, and each is
/// checked against a query that says that order outright, on 200,000 rows and
/// four threads, three times over.
#[test]
fn a_join_with_no_sort_puts_the_values_in_their_own_order() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "SET threads = 4;
         CREATE TABLE orders AS
             SELECT 'r' || (i % 7) AS region, 'p' || (i % 3) AS product,
                    ((i * 7919) % 200000)::VARCHAR AS t
             FROM range(200000) t(i);",
    )
    .expect("the fixture table");
    let cases = [
        (
            "orders then summarize [j] as join_rows([t], \",\") by [region]",
            "SELECT region, string_agg(t, ',' ORDER BY t) FROM orders GROUP BY region ORDER BY region",
        ),
        (
            "orders then add [j] as join_rows([product], \",\") by [region] then pick [region, j] then drop_duplicates",
            "SELECT region, string_agg(product, ',' ORDER BY product) FROM orders GROUP BY region ORDER BY region",
        ),
        (
            "orders then widen name [product], value join_rows([t], \",\") by [region] giving [p0, p1, p2]",
            "SELECT region, string_agg(t, ',' ORDER BY t) FILTER (product = 'p0'), string_agg(t, ',' ORDER BY t) FILTER (product = 'p1'), string_agg(t, ',' ORDER BY t) FILTER (product = 'p2') FROM orders GROUP BY region ORDER BY region",
        ),
    ];
    for (sentence, by_hand) in cases {
        let want = texts(&conn, by_hand);
        for _ in 0..3 {
            let (_, got) = run_on(&conn, sentence, "orders");
            let mut got = got;
            got.sort();
            assert_eq!(got, want, "{sentence}");
        }
    }
}

/// **`join_rows` after a `sort` is one ordered aggregate, in both dialects**
/// (2026-12-06), where it was a window collapsed with `max`. A window hands every
/// row of a group the group's whole joined text, so the work grew with the
/// square of the group: 5.6 seconds over a million rows on DuckDB, and 343 over
/// four million, where the aggregate takes 0.04 and 0.14. The cases are the
/// ways `join_rows` stands in a value: alone, descending with the holes first,
/// inside a larger value beside a `first`, beside `first` and `last` in one
/// `summarize`, and as a `widen`'s cell with `missing`. Each is checked at
/// 200,000 rows on four threads, past one row group, against a query that says
/// its order outright.
#[test]
fn join_rows_after_a_sort_is_one_ordered_aggregate() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "SET threads = 4;
         CREATE TABLE orders AS
             SELECT 'r' || (i % 7) AS region, 'p' || (i % 3) AS product,
                    CASE WHEN i < 7 THEN NULL ELSE ((i * 7919) % 200000)::DOUBLE END AS k,
                    i::DOUBLE AS revenue, 'v' || i AS t
             FROM range(200000) t(i);",
    )
    .expect("the fixture table");
    let cases = [
        (
            "orders then sort [k] descending missing first then summarize [j] as join_rows([t], \",\") by [region]",
            "SELECT region, string_agg(t, ',' ORDER BY k DESC NULLS FIRST) FROM orders GROUP BY region ORDER BY region",
        ),
        (
            "orders then keep where [k] is not missing then sort [k] then summarize [j] as join_text(join_rows([t], \",\"), \"!\", first([t])) by [region]",
            "SELECT region, string_agg(t, ',' ORDER BY k) || '!' || arg_min(t, k) FROM orders WHERE k IS NOT NULL GROUP BY region ORDER BY region",
        ),
        (
            "orders then keep where [k] is not missing then sort [k] then summarize [f] as first([t]), [j] as join_rows([t], \"|\"), [l] as last([t]) by [region]",
            "SELECT region, arg_min(t, k), string_agg(t, '|' ORDER BY k), arg_max(t, k) FROM orders WHERE k IS NOT NULL GROUP BY region ORDER BY region",
        ),
        (
            "orders then keep where [k] is not missing then sort [k] then widen name [product], value join_rows([t], \",\") by [region] missing \"none\" giving [p0, p1, p2, p3]",
            "SELECT region, string_agg(t, ',' ORDER BY k) FILTER (product = 'p0'), string_agg(t, ',' ORDER BY k) FILTER (product = 'p1'), string_agg(t, ',' ORDER BY k) FILTER (product = 'p2'), 'none' FROM orders WHERE k IS NOT NULL GROUP BY region ORDER BY region",
        ),
    ];
    for (sentence, by_hand) in cases {
        let (_, got) = run_on(&conn, sentence, "orders");
        assert_eq!(got, texts(&conn, by_hand), "{sentence}");
    }

    // And the text each dialect is given: no window, and the sort's keys inside
    // the aggregate, in the order and with the holes where the sort put them.
    let schema = schema_of(&conn, "orders");
    let sentence = "orders then sort [k] descending missing first then summarize [j] as join_rows([t], \",\") by [region]";
    let duckdb = compile(sentence, &schema, "sql").expect("legal").text;
    assert!(duckdb.contains("string_agg(\"t\", ',' ORDER BY \"k\" DESC NULLS FIRST) AS \"j\""), "{duckdb}");
    let spark = compile(sentence, &schema, "spark").expect("legal").text;
    assert!(spark.contains("listagg(`t`, ',') WITHIN GROUP (ORDER BY `k` DESC NULLS FIRST) AS `j`"), "{spark}");
    for text in [&duckdb, &spark] {
        assert!(!text.contains("OVER"), "{text}");
    }
    let wide = compile(
        "orders then sort [k] then widen name [product], value join_rows([t], \",\") by [region] giving [p0, p1, p2]",
        &schema,
        "spark",
    )
    .expect("legal")
    .text;
    assert!(wide.contains("ELSE listagg(`t`, ',') WITHIN GROUP (ORDER BY `k` NULLS LAST) END AS `__god_cell` FROM step0 GROUP BY `region`, `product`"), "{wide}");
}

/// **A name the query parks something under is one the table does not have**
/// (2026-12-06). Each was a fixed name, and a table holding it was answered
/// wrongly without a word: a real `__god_in_order0` was what `first` read back,
/// a real `__god_row` made a grouped `take` keep no rows, a real `__god_cell`
/// was what a `widen` filled its cells with, and a table called `step1` was
/// read as the pipeline's own second step, so `add_rows` added the pipeline to
/// itself.
#[test]
fn a_parked_name_is_one_the_table_does_not_have() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE TABLE held AS SELECT region, k::DOUBLE AS k, t, __god_in_order0, __god_row::DOUBLE AS __god_row,
                 __god_cell::DOUBLE AS __god_cell FROM (VALUES
             ('e', 2.0, 'a', 'zz', 9.0, 0.0), ('e', 1.0, 'b', 'zz', 9.0, 0.0),
             ('w', 4.0, 'c', 'zz', 9.0, 0.0), ('w', 3.0, 'd', 'zz', 9.0, 0.0))
             t(region, k, t, __god_in_order0, __god_row, __god_cell);
         CREATE TABLE step1 AS SELECT region, k::DOUBLE AS k, t FROM (VALUES ('z', 0.0, 'q')) t(region, k, t);",
    )
    .expect("the fixture tables");
    for (sentence, wanted) in [
        ("held then sort [k] then summarize [f] as first([t]) by [region]", vec![vec!["e", "b"], vec!["w", "d"]]),
        (
            "held then sort [k] then summarize [f] as first([t]), [j] as join_rows([t], \",\") by [region]",
            vec![vec!["e", "b", "b,a"], vec!["w", "d", "d,c"]],
        ),
        ("held then sort [k] then take 1 by [region] then pick [region, t]", vec![vec!["e", "b"], vec!["w", "d"]]),
        ("held then sort [k] then take 1 by [region] with ties then pick [region, t]", vec![vec!["e", "b"], vec!["w", "d"]]),
        (
            "held then sort [k] then widen name [t], value first([k]) by [region] giving [a, b, c, d]",
            vec![vec!["e", "2.0", "1.0", "missing", "missing"], vec!["w", "missing", "missing", "4.0", "3.0"]],
        ),
    ] {
        let (_, got) = run_on(&conn, sentence, "held");
        assert_eq!(got, wanted, "{sentence}");
    }

    let schema = schema_of(&conn, "held");
    let others = Tables::new([("step1", schema_of(&conn, "step1"))]);
    let sentence = "held then pick [region, k, t] then sort [k] then add_rows step1";
    let compiled = compile_tables(sentence, &schema, &others, "sql").unwrap_or_else(|d| panic!("{}", d.render(sentence)));
    assert!(compiled.text.contains("FROM \"step1\"") && !compiled.text.contains("step1 AS"), "{}", compiled.text);
    let rows = texts(&conn, &format!("SELECT count(*)::VARCHAR, max(t) FROM ({})", compiled.text));
    assert_eq!(rows, vec![vec!["5".to_string(), "q".to_string()]], "{}", compiled.text);
}

/// **A sort whose column is gone orders nothing, and asks the engine for
/// nothing** (2026-12-06). Its keys were restated in every later window and
/// closing `ORDER BY`, so these were DuckDB's binder error, "Referenced column
/// not found". Neither needs the order, so both now run.
#[test]
fn a_sort_whose_column_is_gone_is_not_asked_for() {
    let conn = sales();
    for sentence in [
        "sales then sort [cost] then pick [region, revenue] then add [s] as [revenue] / total([revenue]) by [region]",
        "sales then sort [cost] then summarize [t] as total([revenue]) by [region] then add [s] as [t] / total([t])",
    ] {
        let (_, rows) = run(&conn, sentence);
        assert_eq!(rows.len(), if sentence.contains("summarize") { 2 } else { 5 }, "{sentence}");
    }
}

/// **A name's own text is kept round a lone column** (2026-12-06):
/// `"wk{week}"` named the columns `1` and `2` wherever `giving` did not list
/// them.
#[test]
fn a_widen_name_keeps_its_own_text_without_giving() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE TABLE marks AS SELECT * FROM (VALUES ('ann', 1.0, 10.0), ('ann', 2.0, 12.0), ('bob', 1.0, 9.0)) t(student, week, mark);",
    )
    .expect("the fixture table");
    let schema = schema_of(&conn, "marks");
    for (sentence, names) in [
        ("marks then widen name \"wk{week}\", value [mark] by [student]", ["student", "wk1", "wk2"]),
        ("marks then widen name \"{week}th\", value [mark] by [student]", ["student", "1th", "2th"]),
        ("marks then widen name [week], value [mark] by [student]", ["student", "1", "2"]),
    ] {
        let compiled = compile(sentence, &schema, "sql").unwrap_or_else(|d| panic!("{}", d.render(sentence)));
        let got: Vec<String> = describe(&conn, &compiled.text).into_iter().map(|(n, _)| n).collect();
        assert_eq!(got, names, "{sentence}");
    }
}

/// **A `widen` without `giving` orders its columns by the values they are
/// named from** (2026-12-06): a number as a number, so `wk1, wk2, wk10`, where
/// the pivot sorted the names as text, `wk1, wk10, wk2`, even for a bare
/// number column. A name from two columns sorts by the first, then the next.
#[test]
fn a_widen_orders_its_columns_by_the_values_they_are_named_from() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE TABLE marks AS SELECT * FROM (VALUES ('ann', 1.0, 1.0), ('ann', 2.0, 2.0), ('ann', 10.0, 3.0), ('bob', 2.5, 4.0), ('bob', 100000.0, 5.0)) t(student, week, mark);
         CREATE TABLE two AS SELECT * FROM (VALUES ('ann', 'x', 10.0, 1.0), ('ann', 'x', 9.0, 2.0), ('ann', 'a', 10.0, 3.0)) t(student, k, week, mark);",
    )
    .expect("the fixture tables");
    for (table, sentence, names) in [
        ("marks", "marks then widen name \"wk{week}\", value [mark] by [student]", vec!["student", "wk1", "wk2", "wk2.5", "wk10", "wk100000"]),
        ("marks", "marks then widen name [week], value [mark] by [student]", vec!["student", "1", "2", "2.5", "10", "100000"]),
        ("two", "two then widen name \"{k}_{week}\", value [mark] by [student]", vec!["student", "a_10", "x_9", "x_10"]),
    ] {
        let schema = schema_of(&conn, table);
        let compiled = compile(sentence, &schema, "sql").unwrap_or_else(|d| panic!("{}", d.render(sentence)));
        let got: Vec<String> = describe(&conn, &compiled.text).into_iter().map(|(n, _)| n).collect();
        assert_eq!(got, names, "{sentence}");
    }
}

/// **Printed PySpark carries a `sort` into `first`, `last` and `join_rows` the
/// way the query does** (2026-12-06): each is worked out as a window holding
/// the sort's keys, across the whole group, and the group collapsed after with
/// `F.max`. `orderBy(...).groupBy(...).agg(F.first(...))` read each group in
/// the order the shuffle handed its pieces back, which keeps the sort on one
/// machine and loses it on a cluster: at 200,000 rows on three executors,
/// every sentence here answered wrongly, `first` in six groups of seven.
#[test]
fn printed_pyspark_carries_a_sort_into_values_that_read_the_rows_in_order() {
    let schema = Schema::new([
        ("region", Type::Text),
        ("product", Type::Text),
        ("k", Type::Number),
        ("revenue", Type::Number),
        ("t", Type::Text),
    ]);
    let printed = |sentence: &str| compile(sentence, &schema, "pyspark").expect("legal").text;
    let frame = |keys: &str| format!(".orderBy({keys}).rowsBetween(Window.unboundedPreceding, Window.unboundedFollowing)");

    // `first` and `join_rows` each read the order, so the `sort` numbers the
    // rows and the number is the last key of both.
    let grouped = printed("sales then sort [k] then summarize [f] as first([revenue]), [l] as last([revenue]), [j] as join_rows([t], \",\") by [region]");
    let over = format!("Window.partitionBy(\"region\"){}", frame("F.col(\"k\").asc_nulls_last(), F.col(\"__god_place\").asc_nulls_last()"));
    for held in [
        format!(".withColumn(\"f\", F.first(F.col(\"revenue\")).over({over}))"),
        format!(".withColumn(\"l\", F.last(F.col(\"revenue\")).over({over}))"),
        ".groupBy(\"region\").agg(F.max(\"f\").alias(\"f\"), F.max(\"l\").alias(\"l\"), ".to_string(),
    ] {
        assert!(grouped.contains(&held), "{held}\n  {grouped}");
    }
    // **`join_rows` is joined as the group collapses, in the order each row's
    // place says** (2026-12-06), rather than as a window: a window hands every
    // row the group's whole joined text, so it grew with the square of the
    // group, 83 seconds over 160,000 rows. `F.listagg` takes no order, so the
    // rows are numbered in the sort's order, collected with their places, and
    // put in order before they are joined.
    for held in [
        ".withColumn(\"__place\", F.row_number().over(Window.partitionBy(\"region\").orderBy(F.col(\"k\").asc_nulls_last(), F.col(\"__god_place\").asc_nulls_last())))",
        "F.when(F.count(F.col(\"t\")) > 0, F.array_join(F.sort_array(F.collect_list(F.struct(\"__place\", F.col(\"t\").alias(\"value\")))).getField(\"value\"), \",\")).alias(\"j\")",
    ] {
        assert!(grouped.contains(held), "{held}\n  {grouped}");
    }
    assert!(!grouped.contains("F.collect_list(F.col(\"t\")).over("), "{grouped}");

    // Descending with the holes first, a place named like a column the table
    // has, and `join_rows` inside a larger value with `first` beside it: the
    // `first` is worked out as a window of its own and read back by name.
    let inside = printed(
        "sales then rename [__place] as [product] then sort [k] descending missing first then summarize [j] as join_text(join_rows([t], \",\"), \"!\", first([t])) by [region]",
    );
    for held in [
        ".withColumn(\"__place_1\", F.row_number().over(Window.partitionBy(\"region\").orderBy(F.col(\"k\").desc_nulls_first(), F.col(\"__god_place\").asc_nulls_first())))",
        &format!(
            ".withColumn(\"__first\", F.first(F.col(\"t\")).over(Window.partitionBy(\"region\"){}))",
            frame("F.col(\"k\").desc_nulls_first(), F.col(\"__god_place\").asc_nulls_first()")
        ),
        "F.sort_array(F.collect_list(F.struct(\"__place_1\", F.col(\"t\").alias(\"value\"))))",
        "F.max(\"__first\")",
    ] {
        assert!(inside.contains(held), "{held}\n  {inside}");
    }

    // Descending, with the holes first, and over the whole table. A value
    // named like a column another value reads is parked under a name of its
    // own, so `total` still reads the rows' revenue.
    let whole = printed("sales then sort [k] descending missing first then summarize [revenue] as first([revenue]) + 1, [n] as total([revenue])");
    let over = format!("Window.partitionBy(){}", frame("F.col(\"k\").desc_nulls_first()"));
    assert!(whole.contains(&format!(".withColumn(\"__revenue\", (F.first(F.col(\"revenue\")).over({over}) + 1))")), "{whole}");
    assert!(whole.contains(".agg(F.max(\"__revenue\").alias(\"revenue\"), F.sum(F.col(\"revenue\")).alias(\"n\"))"), "{whole}");

    // A pivot's cell is the group and the name together.
    let wide = printed("sales then sort [k] then widen name [product], value last([revenue]) by [region] giving [p0, p1]");
    let over = format!("Window.partitionBy(\"region\", \"product\"){}", frame("F.col(\"k\").asc_nulls_last()"));
    assert!(wide.contains(&format!(".withColumn(\"value\", F.last(F.col(\"revenue\")).over({over}))")), "{wide}");
    assert!(wide.contains(".pivot(\"product\", [\"p0\", \"p1\"]).agg(F.max(\"value\"))"), "{wide}");

    // A value that does not read the order is collapsed as it always was.
    let total = printed("sales then sort [k] then summarize [s] as total([revenue]) by [region]");
    assert!(total.contains(".groupBy(\"region\").agg(F.sum(F.col(\"revenue\")).alias(\"s\"))") && !total.contains("Window"), "{total}");

    // And a sort whose column a `summarize` took away is not said again after
    // an `add`: `orderBy` of it was Spark's `UNRESOLVED_COLUMN`.
    let gone = printed("sales then sort [k] then summarize [t] as total([revenue]) by [region] then add [s] as [t] / total([t])");
    assert_eq!(gone.matches("F.col(\"k\")").count(), 1, "{gone}");
}

/// **Every value of one `add` reads the table as it arrives, in every printer**
/// (2026-12-06). pandas' `assign`, PySpark's chain of `withColumn` and dplyr's
/// `mutate` each work their values out in turn, so a later value read an
/// earlier one's answer: `add [region] as lower([region]), [f] as total([t]) by
/// [region]` grouped pandas' total by the lowered names, and `add [region] as
/// upper([product]), [product] as [region]` handed `product` the new names in
/// all three. Where nothing later reads a remade column, the plain form is
/// printed as before.
#[test]
fn every_value_of_one_add_reads_the_table_as_it_arrives_in_every_printer() {
    let schema = Schema::new([("region", Type::Text), ("product", Type::Text), ("t", Type::Number)]);
    let printed = |sentence: &str, backend: &str| compile(sentence, &schema, backend).expect("legal").text;
    let swapped = "sales then add [region] as upper([product]), [product] as [region]";
    assert!(
        printed(swapped, "pandas").contains(".pipe(lambda d: d.assign(region=d[\"product\"].str.upper(), product=d[\"region\"]))"),
        "{}",
        printed(swapped, "pandas")
    );
    assert!(
        printed(swapped, "pyspark").contains(".withColumns({\"region\": F.upper(F.col(\"product\")), \"product\": F.col(\"region\")})"),
        "{}",
        printed(swapped, "pyspark")
    );
    let dplyr = printed(swapped, "dplyr");
    assert!(
        dplyr.contains("mutate(`.region` = toupper(product), product = region) |>\n  mutate(region = `.region`, `.region` = NULL)"),
        "{dplyr}"
    );
    // polars works the values of one `with_columns` out together already.
    assert!(printed(swapped, "polars").contains(".with_columns(pl.col(\"product\").str.to_uppercase().alias(\"region\"), pl.col(\"region\").alias(\"product\"))"));

    let regrouped = "sales then add [region] as lower([region]), [f] as total([t]) by [region]";
    let pandas = printed(regrouped, "pandas");
    assert!(pandas.contains(".pipe(lambda d: d.assign(region=d[\"region\"].str.lower(), f=d.groupby("), "{pandas}");
    let pyspark = printed(regrouped, "pyspark");
    assert!(pyspark.contains(".withColumns({\"region\": F.lower(F.col(\"region\")), \"f\": F.sum(F.col(\"t\")).over(Window.partitionBy(\"region\"))})"), "{pyspark}");
    // dplyr settles `.by`'s groups before the first value, so nothing is held.
    assert!(!printed(regrouped, "dplyr").contains("`.region`"));

    let plain = "sales then add [region] as lower([region]), [f] as [t] * 2";
    assert!(printed(plain, "pandas").contains(".assign(region=lambda d: d[\"region\"].str.lower(), f=lambda d: (d[\"t\"] * 2))"), "{}", printed(plain, "pandas"));
    assert!(printed(plain, "pyspark").contains(".withColumn(\"region\", F.lower(F.col(\"region\")))\n    .withColumn(\"f\","), "{}", printed(plain, "pyspark"));
}

/// **Printed polars sorts again only after a step that settled an order of its
/// own, and only by columns still there** (2026-12-06 and 2026-12-22). A window
/// moves no row in polars, so after one there is nothing to put back, and a
/// second `sort` may break a tie another way than the first. After `pick` took
/// the sort's column away, a sort on it stopped with `ColumnNotFoundError`.
#[test]
fn printed_polars_does_not_sort_by_a_column_that_is_gone() {
    let schema = Schema::new([("region", Type::Text), ("product", Type::Text), ("k", Type::Number), ("revenue", Type::Number)]);
    let polars = compile(
        "sales then sort [k] then pick [region, product, revenue] then add [r] as rank([revenue]) by [region]",
        &schema,
        "polars",
    )
    .expect("legal")
    .text;
    assert_eq!(polars.matches("\"k\"").count(), 1, "{polars}");
    for (sentence, sorts) in [
        ("sales then sort [k] then add [r] as rank([revenue]) by [region]", 1),
        ("sales then sort [k] then add_rows sales then add [r] as rank([revenue]) by [region]", 2),
    ] {
        let others = god_core::check::Tables::new([("sales", schema.clone())]);
        let kept = god_core::compile_tables(sentence, &schema, &others, "polars").expect("legal").text;
        assert_eq!(kept.matches(".sort([\"k\"], nulls_last=True)").count(), sorts, "{kept}");
    }
}

/// 30,000 rows on 60 days, so about 500 rows tie on each day, which DuckDB
/// reads on several threads. `seq` is the order the rows were stored in.
fn tied() -> Connection {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "SET threads = 8;
         CREATE TABLE orders AS
             SELECT (hash(i) % 60)::DOUBLE AS day, 'r' || (hash(i * 3) % 4) AS region,
                    'p' || (hash(i * 7) % 5) AS product, (hash(i * 11) % 300)::DOUBLE AS revenue,
                    i::DOUBLE AS seq, 's' || i AS label, 's' || i AS again,
                    i::DOUBLE AS __god_place
             FROM range(30000) t(i);",
    )
    .expect("the fixture table");
    conn
}

/// **Rows that tie on a `sort` stand in one order for every step after it**
/// (2026-12-22). Each step said the sort's keys again, and DuckDB on several
/// threads broke one tie two ways, so an answer could be one no order of the
/// rows gives: a streak holding both kinds of row, a second numbering that
/// contradicted the first, two joined lists that did not line up. Each case
/// here counts the rows that contradict each other, whatever the ties' order.
///
/// The table has a column called `__god_place`, the name the number is held
/// under, and `run_on` compares the columns that come back with the checker's
/// own account, so the number is never in an answer.
#[test]
fn rows_that_tie_stand_in_one_order_for_every_step() {
    let conn = tied();
    let compiled = |sentence: &str| {
        compile(sentence, &schema_of(&conn, "orders"), "sql").unwrap_or_else(|d| panic!("{}", d.render(sentence))).text
    };
    let one = |sql: String| texts(&conn, &sql)[0][0].clone();

    // A streak holds one kind of row, and the rows come back as numbered.
    let streaks = "orders then sort [day] then add [big] as [revenue] >= 150 then add [new] as when([big] is previous([big]), 0, otherwise 1) then add [streak] as running_total([new]) then add [n] as row_number()";
    let mixed = one(format!("SELECT count(*)::VARCHAR FROM (SELECT streak FROM ({}) GROUP BY streak HAVING count(DISTINCT big) > 1)", compiled(streaks)));
    assert_eq!(mixed, "0", "streaks holding both kinds of row");
    let (names, rows) = run_on(&conn, streaks, "orders");
    let n = names.iter().position(|c| c == "n").expect("n");
    assert!(rows.iter().enumerate().all(|(i, row)| row[n].parse::<f64>().expect("a number") == (i + 1) as f64), "the rows come back in the order they were numbered");

    // A step between two readings hands the number on, whatever it does to the
    // columns, and a second count never contradicts the first.
    for between in [
        "keep where [revenue] > 20",
        "pick [day, n, region, product]",
        "pick all_but [seq]",
        "rename [place] as [product]",
        "fill_missing [product] as \"none\"",
        "drop_missing [product]",
        "add [region] as upper([region])",
        "add [share] as [revenue] / total([revenue]) by [region]",
        "take 20000",
        "take 40 by [region]",
        "take_last 40 by [region]",
        "take_last 20000",
        "take 40 by [region] with ties",
        "take_last 300 with ties",
    ] {
        let sentence = format!("orders then sort [day] then add [n] as row_number() then {between} then add [m] as row_number()");
        let (names, rows) = run_on(&conn, &sentence, "orders");
        let at = |c: &str| names.iter().position(|n| n == c).expect("the column");
        let read = |row: &Vec<String>, i: usize| row[i].parse::<f64>().expect("a number");
        assert!(!rows.is_empty(), "{sentence}");
        assert!(rows.windows(2).all(|w| read(&w[0], at("n")) < read(&w[1], at("n"))), "the first count is out of order: {sentence}");
        assert!(rows.iter().enumerate().all(|(i, row)| read(row, at("m")) == (i + 1) as f64), "the second count is out of order: {sentence}");
    }

    // Two lists joined from one group line up, and so do a list and its first.
    let lists = compiled("orders then sort [day] then summarize [a] as join_rows([label], \",\"), [b] as join_rows([again], \",\"), [f] as first([label]) by [region]");
    assert_eq!(one(format!("SELECT count(*)::VARCHAR FROM ({lists}) WHERE a <> b OR split_part(a, ',', 1) <> f")), "0");

    // **Rows that tie keep the order they were stored in**, so the answer is
    // the same on every run.
    let stored = compiled("orders then sort [day] descending then add [p] as previous([seq])");
    assert_eq!(one(format!("SELECT count(*)::VARCHAR FROM (SELECT p, lag(seq) OVER (ORDER BY day DESC, seq) AS q FROM ({stored})) WHERE p IS DISTINCT FROM q")), "0");
}

/// **The rows are numbered where an order is read more than once, and nowhere
/// else** (2026-12-22): one reading has nothing to disagree with, and its query
/// stays the short one. The number goes no further than the last step that
/// reads it.
#[test]
fn a_sort_numbers_its_rows_only_where_its_order_is_read_twice() {
    let schema = Schema::new([("region", Type::Text), ("product", Type::Text), ("k", Type::Number), ("revenue", Type::Number)]);
    let numbered = |sentence: &str| {
        let found: Vec<bool> = ["sql", "spark", "pyspark"]
            .iter()
            .map(|b| compile(sentence, &schema, b).unwrap_or_else(|d| panic!("{}", d.render(sentence))).text.contains("__god_place"))
            .collect();
        assert!(found.iter().all(|f| *f == found[0]), "the query and printed PySpark number the same sentences: {sentence}");
        found[0]
    };
    for once in [
        "sales then sort [k]",
        "sales then sort [k] then take 3",
        "sales then sort [k] then take 1 by [region]",
        "sales then sort [k] then take_last 2",
        "sales then sort [k] then take 2 with ties",
        "sales then sort [k] then add [s] as [revenue] / total([revenue]) by [region]",
        "sales then sort [k] then add [r] as rank([revenue])",
        "sales then sort [k] then summarize [f] as first([revenue]), [l] as last([revenue]) by [region]",
        "sales then sort [k] then summarize [j] as join_rows([product], \",\") by [region]",
        "sales then sort [k] then summarize [t] as total([revenue]) by [region] then add [s] as [t] / total([t])",
        "sales then add [r] as rank([revenue])",
    ] {
        assert!(!numbered(once), "{once}");
    }
    for twice in [
        "sales then sort [k] then add [n] as row_number()",
        "sales then sort [k] then add [p] as previous([revenue]) by [region]",
        "sales then sort [k] then add [m] as rolling(average([revenue]), 3)",
        "sales then sort [k] then add [f] as first([revenue]) by [region]",
        "sales then sort [k] then take 3 by [region] then take_last 2",
        "sales then sort [k] then summarize [a] as join_rows([product], \",\"), [b] as join_rows([region], \",\")",
        "sales then sort [k] then summarize [f] as first([revenue]), [j] as join_rows([product], \",\") by [region]",
    ] {
        assert!(numbered(twice), "{twice}");
    }

    // Dropped by the last step that reads it, and each `sort` numbers its own.
    let sql = compile("sales then sort [k] then add [n] as row_number() then keep where [n] > 1 then sort [revenue] then add [m] as row_number() then keep where [m] > 1", &schema, "sql").expect("legal").text;
    assert_eq!(sql.matches("ROW_NUMBER() OVER () AS \"__god_place\"").count(), 2, "{sql}");
    assert_eq!(sql.matches("SELECT * EXCLUDE (\"__god_place\")").count(), 2, "{sql}");
}

/// **A sort's own column written over in an `add` does not move the rows**
/// (2026-12-22). `ORDER BY` reads a name the `SELECT` makes before a column of
/// the table, so the rows came back in the order of the new values, and a
/// `take 1` after it took a row the sort had not put first.
#[test]
fn a_sort_column_written_over_leaves_the_rows_where_they_were() {
    let conn = sales();
    for (step, wanted) in [
        ("add [revenue] as 0 - [revenue], [t] as total([cost])", [-100.0, -150.0, -200.0, -300.0, -500.0]),
        ("add [revenue] as rank([revenue] descending)", [5.0, 4.0, 3.0, 2.0, 1.0]),
    ] {
        let sentence = format!("sales then sort [revenue] then {step} then pick [revenue]");
        let (_, rows) = run(&conn, &sentence);
        let read = |rows: Vec<Vec<String>>| rows.iter().map(|r| r[0].parse::<f64>().expect("a number")).collect::<Vec<_>>();
        assert_eq!(read(rows), wanted, "{sentence}");
        let (_, first) = run(&conn, &format!("{sentence} then take 1"));
        assert_eq!(read(first), wanted[..1], "{sentence}");
    }
}

/// **A step that moves its rows puts them back in the last order settled**
/// (2026-12-22), whichever step settled it. `keep where matching(...)` is a join
/// underneath, and where the other table is the larger one it lost a `sort`
/// before it, so a `take 5` after it took five rows from anywhere. And only a
/// `sort` was ever said again after a window: a `summarize`'s sorted groups came
/// back in the engine's order from an `add ... by` after it, on sixty rows.
#[test]
fn a_step_that_moves_its_rows_puts_them_back_in_the_order_settled_before_it() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "SET threads = 8;
         CREATE TABLE orders AS
             SELECT 'r' || (hash(i * 5) % 6) AS region, 'p' || (hash(i) % 40) AS product,
                    (hash(i * 3) % 1000003)::DOUBLE AS revenue, i::DOUBLE AS seq
             FROM range(3000) t(i);
         CREATE TABLE stocked AS SELECT 'r' || (i % 4) AS region FROM range(100000) t(i);",
    )
    .expect("the fixture tables");
    let others = god_core::check::Tables::new([("stocked", schema_of(&conn, "stocked"))]);
    let schema = schema_of(&conn, "orders");
    let query = |sentence: &str| {
        god_core::compile_tables(sentence, &schema, &others, "sql").unwrap_or_else(|d| panic!("{}", d.render(sentence))).text
    };
    for (settled, columns) in [
        ("sort [revenue]", vec!["revenue"]),
        ("sort [revenue] then take 3 by [region, product]", vec!["revenue"]),
        ("summarize [t] as total([revenue]) by [region, product]", vec!["region", "product"]),
        ("pick [region, product] then drop_duplicates", vec!["region", "product"]),
        ("pick [region, product, revenue, seq] then lengthen [revenue, seq] as name [what], value [held]", vec!["region", "product", "what", "held"]),
        ("add [q] as when([seq] > 9, \"a\", otherwise \"b\") then summarize [t] as total([revenue]) by [region, product, q] then widen name [q], value [t] by [region, product] giving [a, b]", vec!["region", "product"]),
    ] {
        for moves in [
            "keep where matching(stocked, by [region])",
            "keep where not matching(stocked, by [region])",
            "add [z] as row_count() by [region]",
            "add [z] as rank([product]) by [region]",
        ] {
            let sentence = format!("orders then {settled} then {moves}");
            // As text that sorts the way the column does: numbers to the
            // right, words to the left.
            let keys: Vec<String> = columns
                .iter()
                .map(|c| format!("{}({c}::VARCHAR, 24, ' ')", if matches!(*c, "revenue" | "held") { "lpad" } else { "rpad" }))
                .collect();
            let rows = texts(&conn, &format!("SELECT {} FROM ({})", keys.join(", "), query(&sentence)));
            assert!(rows.len() > 9, "{sentence}");
            assert!(rows.windows(2).all(|w| w[0] <= w[1]), "the rows moved: {sentence}");
        }
    }

    // The five a reader asked for, wherever the other table is larger.
    let five = texts(&conn, &format!("SELECT revenue::VARCHAR FROM ({})", query("orders then sort [revenue] then keep where matching(stocked, by [region]) then take 5")));
    assert_eq!(five, texts(&conn, "SELECT revenue::VARCHAR FROM orders WHERE region IN ('r0', 'r1', 'r2', 'r3') ORDER BY revenue LIMIT 5"));

    // A group's name written over is held as it was, and written over in the
    // step itself, it is read as it was.
    let over = query("orders then summarize [t] as total([revenue]) by [region] then add [region] as \"x\" then add [z] as row_count() by [region]");
    assert!(over.contains("'x' AS \"region\", \"t\", \"region\" AS \"__god_key_region\" FROM step1"), "{over}");
    assert!(over.contains("EXCLUDE (\"__god_key_region\")") && over.contains("ORDER BY \"__god_key_region\" NULLS LAST"), "{over}");
    let within = query("orders then summarize [t] as total([revenue]) by [region] then add [region] as \"x\", [z] as row_count()");
    assert!(within.contains("ORDER BY step1.\"region\" NULLS LAST"), "{within}");

    let spark = god_core::compile_tables("orders then sort [revenue] then keep where matching(stocked, by [region])", &schema, &others, "pyspark").expect("legal").text;
    assert!(spark.ends_with(".orderBy(F.col(\"revenue\").asc_nulls_last()))"), "{spark}");
}

/// **Whatever follows a `sort`, up to three steps of it, the answer holds no
/// column of god's own and its rows stand in the sort's order** (2026-12-22).
///
/// The number a sort's rows are held by has to be left out by the last step
/// that reads it, whichever step that is. `keep where matching(...)` did not
/// when it was the last, so `__god_place` came back as a column of the answer,
/// with every other test green: each had put that step first.
///
/// **Four of the steps take the sort's column away, rename it or write over
/// it**, and the rows stand in its order all the same: each row's `id` says what
/// its `k` was. One `k` in twelve is missing, and a missing key goes last.
#[test]
fn no_steps_after_a_sort_show_the_number_or_lose_the_order() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE TABLE t AS
             SELECT i::DOUBLE AS id, CASE WHEN hash(i * 11) % 12 = 0 THEN NULL ELSE hash(i * 3) % 40 END::DOUBLE AS k,
                    (hash(i * 7) % 100)::DOUBLE AS x, 'r' || (hash(i * 5) % 6) AS r, 'a' AS note
             FROM range(300) s(i);
         CREATE TABLE stocked AS SELECT 'r' || (i % 4) AS r FROM range(4000) s(i);",
    )
    .expect("the fixture tables");
    let others = Tables::new([("stocked", schema_of(&conn, "stocked"))]);
    let schema = schema_of(&conn, "t");
    // Where a row stands by its `k`, a missing one after every other.
    let stands: std::collections::HashMap<String, String> = texts(&conn, "SELECT id::VARCHAR, lpad(coalesce(k, 999)::VARCHAR, 9, ' ') FROM t")
        .into_iter()
        .map(|row| (row[0].clone(), row[1].clone()))
        .collect();
    let steps = [
        "add [n#] as row_number()",
        "add [p#] as previous([x]) by [r]",
        "add [s#] as [x] / total([x]) by [r]",
        "add [c#] as [x] + 1",
        "add [note] as to_text(running_total([x]))",
        "keep where not matching(stocked, by [r])",
        "keep where matching(stocked, by [r])",
        "keep where [x] > 5",
        "drop_missing [x]",
        "fill_missing [note] as \"none\"",
        "pick [id, k, x, r, note]",
        "pick all_but [k]",
        "rename [key#] as [k]",
        "add [k] as 0 - [x]",
        "fill_missing [k] as 5",
        "take 9 by [r]",
        "take_last 90",
        "take 80 with ties",
        "summarize [first_id#] as first([id]), [last_id#] as last([id]) by [r]",
    ];
    let one = |at: usize, place: usize| steps[at].replace('#', &place.to_string());
    let mut sentences = Vec::new();
    for a in 0..steps.len() {
        for b in 0..steps.len() {
            sentences.push((format!("t then sort [k] then {} then {}", one(a, 1), one(b, 2)), a + 1 == steps.len() || b + 1 == steps.len()));
            for c in 0..steps.len() {
                let summed = [a, b, c].contains(&(steps.len() - 1));
                sentences.push((format!("t then sort [k] then {} then {} then {}", one(a, 1), one(b, 2), one(c, 3)), summed));
            }
        }
    }
    let mut ran = 0;
    for (sentence, summed) in &sentences {
        // A step after a `summarize` asks for columns it took away.
        let Ok(query) = compile_tables(sentence, &schema, &others, "sql") else { continue };
        let query = query.text;
        let names: Vec<String> = describe(&conn, &query).into_iter().map(|(name, _)| name).collect();
        assert!(!names.iter().any(|n| n.starts_with("__")), "{sentence} answers with {names:?}");
        ran += 1;
        if names.iter().any(|n| n == "id") {
            let ids = texts(&conn, &format!("SELECT id::VARCHAR FROM ({query})"));
            assert!(ids.windows(2).all(|w| stands[&w[0][0]] <= stands[&w[1][0]]), "the rows are out of order: {sentence}\n{query}");
        }
        // And the numbers given in its order.
        for held in names.iter().filter(|n| n.starts_with('n') && *n != "note") {
            let values = texts(&conn, &format!("SELECT lpad({held}::VARCHAR, 9, ' ') FROM ({query})"));
            assert!(values.windows(2).all(|w| w[0] <= w[1]), "`{held}` is out of order: {sentence}");
        }
        let spark = compile_tables(sentence, &schema, &others, "pyspark").expect("legal").text;
        // Every column of god's own is left out again, by its name.
        let dropped: Vec<&str> = spark.split(".drop(").skip(1).map(|d| d.split(')').next().unwrap_or("")).collect();
        for held in spark.split(".withColumn(\"").skip(1).filter_map(|w| w.split('"').next()).filter(|w| w.starts_with("__")) {
            assert!(*summed || dropped.iter().any(|d| d.contains(&format!("\"{held}\""))), "{sentence} prints\n{spark}");
        }
    }
    assert!(ran > 4_000, "only {ran} of {} were legal", sentences.len());
}

/// **The rows are numbered after the filters that stand before the first step to
/// read their order** (2026-12-22): a filter cannot reach the table past a
/// number, and a query that kept one row in a hundred read them all.
#[test]
fn a_filter_after_a_sort_comes_before_the_numbering() {
    let schema = Schema::new([("k", Type::Number), ("x", Type::Number)]);
    let sql = |sentence: &str| compile(sentence, &schema, "sql").expect("legal").text;
    let filtered = sql("t then sort [k] then keep where [x] > 1 then drop_missing [x] then add [p] as previous([x])");
    // And the sort itself is not written: `previous` says its keys, and nothing else reads it.
    assert!(!filtered.contains("step1"), "{filtered}");
    assert!(filtered.contains("step3 AS (SELECT *, ROW_NUMBER() OVER () AS \"__god_place\" FROM step2 WHERE \"x\" IS NOT NULL)"), "{filtered}");
    // Not one between two readings, which the number has to outlive.
    let between = sql("t then sort [k] then add [p] as previous([x]) then keep where [x] > 1 then add [n] as row_number()");
    assert!(between.contains("step1 AS (SELECT *, ROW_NUMBER() OVER () AS \"__god_place\" FROM step0)"), "{between}");
    assert!(between.contains("step3 AS (SELECT * FROM step2 WHERE"), "{between}");
}

/// **An order outlives the column it goes by** (2026-12-22), whichever step set
/// it: `sort [day] then pick [region, revenue] then add [share] as ... by
/// [region] then take 5` took five rows from anywhere, on fifty rows.
#[test]
fn an_order_outlives_the_step_that_takes_its_column_away() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "SET threads = 8;
         CREATE TABLE t AS
             SELECT 'r' || (hash(i * 5) % 6) AS r, 'p' || (hash(i) % 40) AS p, (hash(i * 3) % 1000003)::DOUBLE AS k, i::DOUBLE AS id
             FROM range(4000) s(i);",
    )
    .expect("the fixture table");
    let schema = schema_of(&conn, "t");
    let compiled = |sentence: &str, backend: &str| compile(sentence, &schema, backend).unwrap_or_else(|d| panic!("{}", d.render(sentence))).text;
    // Each answer beside the one whose column was never taken away.
    for (settled, lose, moves, names) in [
        ("sort [k]", "pick [r, id]", "add [s] as row_count() by [r]", "id, r"),
        ("sort [k] descending", "pick all_but [k, p]", "add [s] as rank([id]) by [r]", "id, r"),
        ("sort [k], [id]", "rename [when] as [k]", "add [s] as row_count() by [r]", "id, r"),
        ("sort [k]", "add [k] as 0", "add [s] as row_count() by [r]", "id, r"),
        ("sort [k]", "fill_missing [k] as 0", "add [s] as row_count() by [r]", "id, r"),
        ("summarize [n] as smallest([id]) by [r, p]", "pick [r, n]", "add [s] as row_count() by [r]", "n, r"),
        ("pick [r, p] then drop_duplicates", "pick all_but [r]", "add [s] as row_count() by [p]", "p"),
        ("pick [r, p, k, id] then lengthen [k, id] as name [what], value [held]", "pick [p, held]", "add [s] as row_count() by [p]", "p, held"),
    ] {
        let of = |sentence: String| texts(&conn, &format!("SELECT {} FROM ({})", names.split(", ").map(|n| format!("{n}::VARCHAR")).collect::<Vec<_>>().join(", "), compiled(&sentence, "sql")));
        let lost = of(format!("t then {settled} then {lose} then {moves}"));
        assert!(lost.len() > 200, "{settled}");
        assert_eq!(lost, of(format!("t then {settled}")), "the rows moved: {settled} then {lose} then {moves}");
        let five = of(format!("t then {settled} then {lose} then {moves} then take 5"));
        assert_eq!(five, lost[..5], "another five: {settled} then {lose} then {moves}");
    }

    // Nothing is held where no later step moves the rows, nor past the last
    // step that does.
    assert!(!compiled("t then sort [k] then pick [r, id] then take 5", "sql").contains("__god"));
    let twice = compiled("t then sort [k] then pick [r, id] then add [s] as total([id]) by [r] then add [c] as [s] + 1 then add [z] as total([c]) by [r] then add [y] as 1", "sql");
    assert!(twice.contains("step6 AS (SELECT *, 1 AS \"y\" FROM step5)"), "{twice}");
    assert!(twice.contains("EXCLUDE (\"__god_place\", \"__god_key_k\"), sum(\"c\")"), "{twice}");

    // `dropna()` asks every column, and one held for its order may be missing
    // where the reader's are not.
    let spark = compiled("t then sort [k] then pick [r, id] then drop_missing then add [s] as total([id]) by [r]", "pyspark");
    assert!(spark.contains(".dropna(subset=[\"r\", \"id\"])"), "{spark}");
    assert!(spark.ends_with(".drop(\"__god_key_k\"))"), "{spark}");
    assert!(compiled("t then sort [k] then drop_missing", "pyspark").contains(".dropna()"));
}

/// **Groups stand by their names in printed polars too** (2026-12-22): a `rank`
/// after `sort [r] descending then summarize ... by [r]` was printed with the
/// `sort` said again, descending, where the query keeps the groups in order.
/// After a `join` the `sort` is said again by both.
#[test]
fn printed_polars_says_a_sort_again_only_where_the_query_does() {
    let schema = Schema::new([("r", Type::Text), ("k", Type::Number)]);
    let others = Tables::new([("o", Schema::new([("r", Type::Text), ("m", Type::Text)]))]);
    let polars = |sentence: &str| compile_tables(sentence, &schema, &others, "polars").expect("legal").text;
    let grouped = polars("t then sort [r] descending then summarize [t] as total([k]) by [r] then add [n] as rank([t])");
    assert_eq!(grouped.matches("descending=[True]").count(), 1, "{grouped}");
    let joined = polars("t then sort [k] descending then join o by [r] then add [n] as rank([k])");
    assert_eq!(joined.matches("descending=[True]").count(), 2, "{joined}");
    // Not by values an `add` wrote over the sort's column.
    let over = polars("t then sort [k] descending then join o by [r] then add [k] as 1 then add [n] as rank([k])");
    assert_eq!(over.matches("descending=[True]").count(), 1, "{over}");
}

/// **Printed pandas leaves rows that tie as they came** (2026-12-22), as printed
/// dplyr and polars do. pandas sorts one column with a quicksort unless told
/// otherwise, and several with a sort that keeps ties.
#[test]
fn printed_pandas_keeps_tied_rows_as_they_came() {
    let schema = Schema::new([("k", Type::Number), ("day", Type::Text)]);
    let pandas = |sentence: &str| compile(sentence, &schema, "pandas").expect("legal").text;
    assert!(pandas("t then sort [k]").contains(".sort_values([\"k\"], kind=\"stable\")"));
    assert!(pandas("t then sort [k] descending missing first").contains(".sort_values([\"k\"], ascending=[False], na_position=\"first\", kind=\"stable\")"));
    assert!(pandas("t then sort [k], [day]").contains(".sort_values([\"k\", \"day\"])"));
}

/// **`with ties` is level on every key of the `sort`, in every printer**
/// (2026-12-22). polars, pandas and dplyr ranked the first key alone, so after
/// `sort [k], [day]` a `take 3 with ties` handed back each row of the lowest
/// `k`, and after `sort [g], [k]` a `take 1 by [g] with ties` handed back the
/// table. No sentence of the corpus had a second key and `with ties`; three do.
#[test]
fn ties_are_level_on_every_key_of_the_sort_in_every_printer() {
    let schema = Schema::new([("g", Type::Text), ("k", Type::Number), ("day", Type::Text)]);
    let printed = |sentence: &str, backend: &str| compile(sentence, &schema, backend).expect("legal").text;
    let two = "t then sort [k], [day] descending then take 3 with ties";
    let grouped = "t then sort [g], [k] then take_last 1 by [g] with ties";
    for (sentence, backend, wanted) in [
        (two, "polars", ".filter(pl.int_range(pl.len()) - pl.int_range(pl.len()).over([\"k\", \"day\"]) < 3)"),
        (two, "pandas", ".loc[lambda d: np.arange(len(d)) - d.groupby([\"k\", \"day\"], dropna=False).cumcount() < 3]"),
        (two, "dplyr", "mutate(place = min(place), .by = c(k, day)) |>\n  filter(place <= 3)"),
        (grouped, "polars", ".reverse().over([\"g\"]) - pl.int_range(pl.len()).reverse().over([\"g\", \"k\"]) < 1)"),
        (grouped, "pandas", "d.groupby([\"g\"], dropna=False).cumcount(ascending=False) - d.groupby([\"g\", \"k\"], dropna=False).cumcount(ascending=False) < 1]"),
        (grouped, "dplyr", "mutate(place = rev(row_number()), .by = g) |>\n  mutate(place = min(place), .by = c(g, k))"),
    ] {
        let text = printed(sentence, backend);
        assert!(text.contains(wanted), "{backend} prints\n{text}");
    }
    // One key is one column to rank, and keeps the shorter code.
    let one = printed("t then sort [k] then take 3 with ties", "dplyr");
    assert!(one.contains("slice_min(order_by = k, n = 3, with_ties = TRUE)"), "{one}");
}

/// **A library that keeps rows where they are takes from each group without
/// moving them** (2026-12-22), where another step reads the order too: sorted
/// again by every column, rows tied on the sort's keys took a second order, and
/// a count after the `take` contradicted the one before it.
#[test]
fn a_printed_take_keeps_the_rows_where_another_step_reads_their_order() {
    let schema = Schema::new([("the region", Type::Text), ("k", Type::Number), ("place", Type::Number)]);
    let printed = |take: &str, backend: &str| {
        compile(&format!("sales then sort [k] then add [n] as row_number() then {take}"), &schema, backend).expect("legal").text
    };
    for (take, backend, wanted) in [
        ("take 2 by [the region]", "dplyr", "\n  filter(row_number() <= 2, .by = c(`the region`))"),
        ("take_last 2 by [the region]", "dplyr", "\n  filter(row_number() > n() - 2, .by = c(`the region`))"),
        ("take_last 2", "dplyr", "\n  tail(2)"),
        ("take 2 with ties", "dplyr", "\n  mutate(place_1 = row_number()) |>\n  slice_min(order_by = k, n = 2, with_ties = TRUE) |>\n  arrange(place_1) |>\n  select(-place_1)"),
        ("take 2 by [the region]", "pandas", ".groupby([\"the region\"], as_index=False, dropna=False).head(2))"),
        ("take_last 2", "pandas", ".tail(2))"),
        ("take 2 by [the region]", "polars", ".filter(pl.int_range(pl.len()).over([\"the region\"]) < 2))"),
        ("take_last 2 by [the region]", "polars", ".filter(pl.int_range(pl.len()).reverse().over([\"the region\"]) < 2))"),
        ("take_last 2", "polars", ".tail(2))"),
    ] {
        let text = printed(take, backend);
        assert!(text.ends_with(wanted), "wanted {wanted}\n{text}");
    }
    // A name R cannot read bare is in backticks where the order is read once too.
    let alone = compile("sales then sort [k] then take 1 by [the region]", &schema, "dplyr").expect("legal").text;
    assert!(alone.contains("slice_head(n = 1, by = c(`the region`))"), "{alone}");
    // polars puts the columns it groups by first, so a group that stands further on is put back.
    for (take, asked) in [("take 1 by [k]", ".head(1)"), ("take_last 1 by [k]", ".tail(1)")] {
        let alone = compile(&format!("sales then sort [place] then {take}"), &schema, "polars").expect("legal").text;
        assert!(alone.contains(asked) && alone.ends_with(".select([\"the region\", \"k\", \"place\"]))"), "{alone}");
    }
}

/// **Another library's way of saying it is told what to write** (2026-12-22):
/// several columns in one aggregate, a name the grammar says in a few words,
/// text put together with `+`, and a column's name in quotes. Each example is
/// compiled in its turn, because one refused a second time is worse than none.
#[test]
fn a_reader_from_another_library_is_told_what_to_write() {
    let conn = sales();
    let schema = schema_of(&conn, "sales");
    for (written, told) in [
        ("sales then add [m] as max([revenue], [cost])", "largest(where name is in {\"revenue\", \"cost\"})"),
        ("sales then add [m] as pmin([revenue], [cost])", "smallest(where name is in {\"revenue\", \"cost\"})"),
        // The number goes where the column falls short of it, so a hole stays a hole, as
        // it does in R. SQL's `greatest` and an `na.rm` pass over one, and so does theirs.
        ("sales then add [m] as pmax([revenue], 0)", "when([revenue] < 0, 0, otherwise [revenue])"),
        ("sales then add [m] as greatest([revenue], 0)", "when([revenue] > 0, [revenue], otherwise 0)"),
        ("sales then add [m] as pmax([revenue], 0, na.rm = yes)", "when([revenue] > 0, [revenue], otherwise 0)"),
        ("sales then add [m] as mdy([product])", "to_date([product], \"month first\")"),
        ("sales then add [m] as as.Date([product], \"%d.%m.%Y\")", "to_date([product], \"day first\")"),
        ("sales then add [m] as pd.to_datetime([product])", "to_datetime([product])"),
        ("sales then add [m] as hour([product])", "hour(to_datetime([product]))"),
        ("sales then add [m] as total([revenue], [cost])", "total(where name is in {\"revenue\", \"cost\"})"),
        ("sales then add [m] as mean([revenue], [cost])", "average(where name is in {\"revenue\", \"cost\"})"),
        ("sales then add [m] as na_if([revenue], 0)", "when([revenue] is not 0, [revenue], otherwise missing)"),
        ("sales then add [m] as cut([revenue], 3)", "when([revenue] > 100, \"high\", [revenue] > 50, \"middle\", otherwise \"low\")"),
        ("sales then add [m] as [region] + \"-\" + [product]", "join_text([region], \"-\", [product])"),
        ("sales then add [m] as [region] + \"-\" + [revenue]", "join_text([region], \"-\", to_text([revenue]))"),
    ] {
        let message = refusal(&conn, written);
        assert!(message.contains(&format!("`{told}`")), "{written}\n{message}");
        compile(&format!("sales then add [m] as {told}"), &schema, "sql").unwrap_or_else(|d| panic!("{told}\n{}", d.message));
    }
    for (written, told) in [
        ("sales then summarize [m] as var([revenue])", "power(standard_deviation([revenue]), 2)"),
        ("sales then summarize [m] as quantile([revenue], 0.9)", "percentile([revenue], 90)"),
        ("sales then summarize [m] as percentile_cont([revenue], 0.025)", "percentile([revenue], 2.5)"),
        ("sales then summarize [m] as np.percentile([revenue], 90)", "percentile([revenue], 90)"),
        ("sales then summarize [m] as average(\"revenue\")", "average([revenue])"),
    ] {
        let message = refusal(&conn, written);
        assert!(message.contains(&format!("`{told}`")), "{written}\n{message}");
        compile(&format!("sales then summarize [m] as {told}"), &schema, "sql").unwrap_or_else(|d| panic!("{told}\n{}", d.message));
    }
    // One column is asked down its rows, as before, and text beside a number is
    // a reader who wants a number.
    assert!(refusal(&conn, "sales then summarize [m] as max([revenue])").contains("`largest([revenue])`"));
    assert!(refusal(&conn, "sales then add [m] as [region] + 1").contains("Convert it first"));
}

/// **A column with nothing in it fits beside any kind** (2026-12-22). Its host
/// calls it a truth, a number or text for want of anything better, and a file
/// with one empty column was refused in five verbs over a kind nobody chose.
/// `kind` still answers with the host's word, so no choice of columns moves.
#[test]
fn an_empty_column_fits_beside_any_kind() {
    let conn = sales();
    conn.execute_batch("CREATE VIEW notes AS SELECT *, NULL AS note FROM sales").expect("the fixture view");
    for held in [Held::Number, Held::Text, Held::Truth] {
        let mut schema = schema_of(&conn, "sales");
        schema.columns.push(("note".to_string(), Type::Empty(held)));
        for sentence in [
            "notes then lengthen [revenue, note]",
            "notes then lengthen [region, note]",
            "notes then add [n] as [revenue] + [note]",
            "notes then add [n] as first_present([note], [revenue])",
            "notes then add [n] as first_present([note], [region])",
            "notes then add [n] as when([revenue] > 150, [note], otherwise [region])",
            "notes then add [n] as upper([note])",
            "notes then summarize [n] as total([note]) by [region]",
            "notes then keep where [note] > 3",
            "notes then fill_missing [note] as \"none\"",
            "notes then fill_missing [note] as 0",
        ] {
            let sql = compile(sentence, &schema, "sql").unwrap_or_else(|d| panic!("{sentence}\n{}", d.message)).text;
            conn.prepare(&sql).and_then(|mut s| s.query([]).map(|_| ())).unwrap_or_else(|e| panic!("{sentence}\n{e}\n{sql}"));
        }
        let word = match held { Held::Number => "number", Held::Text => "text", Held::Truth => "truth" };
        let kept = compile(&format!("notes then rename [n] as [note] then pick where kind is \"{word}\""), &schema, "sql").expect("legal").text;
        assert!(kept.contains("\"n\""), "{kept}");
        let message = compile("notes then add [n] as year([note])", &schema, "sql").err().expect("a kind is needed").message;
        assert!(message.contains("`year(to_date([note]))`"), "{message}");
        compile("notes then add [n] as year(to_date([note]))", &schema, "sql").expect("what it is told");
    }
    // Stacked on a table where the column holds something, it holds that.
    let mut mine = schema_of(&conn, "sales");
    let mut theirs = mine.clone();
    mine.columns.push(("note".to_string(), Type::Empty(Held::Number)));
    theirs.columns.push(("note".to_string(), Type::Text));
    let tables = Tables::new([("march", theirs)]);
    let stacked = compile_tables("notes then add_rows march then add [n] as [note] + 1", &mine, &tables, "sql").err().expect("text now").message;
    assert!(stacked.contains("text"), "{stacked}");
}

/// **A `pick` of several parts, and rules that name what they make**
/// (2026-12-22). Each is said in the columns it comes to, which is what every
/// backend is handed.
#[test]
fn a_rule_comes_to_the_columns_it_reaches() {
    let conn = sales();
    let schema = schema_of(&conn, "sales");
    let names = |s: &str| {
        let sql = compile(s, &schema, "sql").unwrap_or_else(|d| panic!("{s}\n{}", d.message)).text;
        describe(&conn, &sql).into_iter().map(|(n, _)| n).collect::<Vec<_>>().join(" ")
    };
    let refused = |s: &str| compile(s, &schema, "sql").err().unwrap_or_else(|| panic!("{s} was accepted")).message;
    let all = names("sales then pick all_but [cost]");
    assert_eq!(names("sales then pick [cost], all_but [cost]"), format!("cost {all}"));
    assert_eq!(names("sales then pick all_but [cost], [cost]"), format!("{all} cost"));
    assert_eq!(names("sales then pick where kind is \"number\", [revenue]"), "cost revenue");
    assert_eq!(names("sales then pick [cost], where kind is \"number\""), "cost revenue");
    assert!(refused("sales then pick all_but [cost], [region]").contains("`pick all_but [cost, region], [region]`"));
    assert!(refused("sales then pick [cost], [region]").contains("`pick [cost, region]`"));
    assert!(refused("sales then pick [cost], all_but [cost], [cost]").contains("twice"));

    assert_eq!(
        names("sales then summarize where kind is \"number\" as average(value) name \"mean {name}\", [n] as row_count(), where kind is \"number\" as total(value) by [region]"),
        "region mean revenue mean cost n revenue cost"
    );
    // `region` is text too, and it says which rows go together.
    assert!(!names("sales then summarize where kind is \"text\" as unique_count(value) by [region]").contains("region region"));
    assert!(refused("sales then summarize where name is \"region\" as unique_count(value) by [region]").contains("nothing left to compute"));
    assert!(refused("sales then add where name is \"cost\" as value * 2 name \"twice\"").contains("`name \"{name}_twice\"`"));
    assert!(refused("sales then add where name is \"cost\" as value, [cost] as 1").contains("made twice"), "a rule and a name");

    assert_eq!(names("sales then rename as upper(name) then pick [COST, REVENUE]"), "COST REVENUE");
    for (rule, want) in [
        ("join_text(\"old_\", name)", "old_cost"),
        ("join_text(name, \"_\", first_characters(name, 1))", "cost_c"),
        ("replace_text(name, \"o\", \"0\")", "c0st"),
        ("replace_text(name, \"\", \"0\")", "cost"),
        ("last_characters(name, 2)", "st"),
        ("characters_from(name, 2, 2)", "os"),
        ("split_text(name, \"o\", 2)", "st"),
        ("trim(\" spend \")", "spend"),
    ] {
        let sentence = format!("sales then rename where name is \"cost\" as {rule} then pick where name ends with \"{want}\"");
        assert!(names(&sentence).split(' ').any(|n| n == want), "{rule} gives {}", names(&sentence));
    }
    for (rule, told) in [
        ("total(name)", "not one of them"),
        ("[region]", "before any row is read"),
        ("\"region\"", "already has a column of that name"),
        ("split_text(name, \"_\", 2)", "no piece 2"),
        ("last_characters(name, 0)", "no name at all"),
        ("lower(3)", ""),
    ] {
        let message = refused(&format!("sales then rename where name is \"cost\" as {rule}"));
        assert!(message.contains(told), "{rule}: {message}");
    }
    // Every word of the new sentences is written back as it was read.
    for sentence in [
        "sales then rename as lower(name)",
        "sales then pick [cost], all_but [cost]",
        "sales then add where kind is \"number\" as value * 2 name \"{name}_twice\" by [region]",
    ] {
        let once = compile(sentence, &schema, "god").expect("legal").text;
        assert_eq!(compile(&once, &schema, "god").expect("its own answer").text, once);
    }
}

/// **`total(where …)` reads across a row** (2026-12-22): a hole is passed over,
/// and a row with nothing to read answers `missing`.
#[test]
fn a_word_over_chosen_columns_reads_across_each_row() {
    let conn = Connection::open_in_memory().expect("duckdb");
    conn.execute_batch(
        "CREATE TABLE marks AS SELECT * FROM (VALUES
           (1, 'a', 1.0::DOUBLE, 4.0::DOUBLE, DATE '2024-01-01', DATE '2024-02-01', true),
           (2, 'a', NULL, 5.0, NULL, DATE '2024-03-01', false),
           (3, 'b', NULL, NULL, NULL, NULL, true)) t(id, grp, q1, q2, d1, d2, ok)",
    )
    .expect("the fixture");
    let schema = schema_of(&conn, "marks");
    let rows = |s: &str| run_on(&conn, s, "marks").1.into_iter().map(|r| r.join(" ")).collect::<Vec<_>>();
    assert_eq!(rows("marks then add [s] as total(where name starts with \"q\") then pick [s]"), ["5.0", "5.0", "missing"]);
    assert_eq!(rows("marks then add [s] as average(where name is in {\"q1\", \"q2\"}) then pick [s]"), ["2.5", "5.0", "missing"]);
    assert_eq!(rows("marks then add [s] as smallest(where name starts with \"q\" as value * 10) then pick [s]"), ["10.0", "50.0", "missing"]);
    assert_eq!(rows("marks then add [s] as to_text(largest(where kind is \"date\")) then pick [s]"), ["2024-02-01", "2024-03-01", "missing"]);
    assert_eq!(rows("marks then add [s] as total(where name starts with \"q\" as when(value is missing, 1, otherwise 0)) then pick [s]"), ["0", "1", "2"]);
    // Inside a word that reads down, and inside a rule with a `value` of its own.
    assert_eq!(rows("marks then summarize [s] as total(total(where name starts with \"q\")) by [grp]"), ["a 10.0", "b missing"]);
    assert_eq!(rows("marks then add where name starts with \"q\" as value / total(where name starts with \"q\") then pick where name starts with \"q\" then take 1"), ["0.2 0.8"]);
    assert_eq!(rows("marks then keep where every name starts with \"q\" as value <= largest(where name starts with \"q\") then pick [id]"), ["1"]);
    // The columns in `by` are passed over: `id` here is not added.
    assert_eq!(rows("marks then summarize [s] as largest(total(where kind is \"number\")) by [id]"), ["1 5.0", "2 5.0", "3 missing"]);

    let refused = |s: &str| compile(&format!("marks then {s}"), &schema, "sql").err().unwrap_or_else(|| panic!("{s} was accepted")).message;
    for (sentence, told) in [
        ("add [s] as total(where kind is \"text\" or name starts with \"q\")", "and kind is \"number\")`"),
        ("add [s] as total(where kind is \"text\")", "none of the columns this reaches holds any"),
        ("add [s] as largest(where name is in {\"q1\", \"d1\"})", "hold one kind of thing"),
        ("add [s] as largest(where kind is \"truth\")", "puts values in order"),
        ("add [s] as median(where name starts with \"q\")", "does not read across a row"),
        ("add [s] as unique_count(where name starts with \"q\")", "total(where name starts with \"q\" as when(value is missing, 1, otherwise 0))"),
        ("add [s] as total(where name starts with \"z\")", "no column's name matches"),
        ("add [s] as total(where name is in {\"q1\", \"q3\"})", "there is no column called `q3`"),
        ("add [s] as total(where name starts with \"q\" as 1)", "with `value` standing for it"),
        ("add [s] as total(where name starts with \"q\" as average(value))", "reads many"),
        ("summarize [s] as total(where name starts with \"q\")", "`summarize [s] as total(total(where name starts with \"q\"))`"),
        ("add [s] as pmax([q1], [q2], yes)", "`largest(where name is in {\"q1\", \"q2\"})`"),
        ("add [s] as total([q1], [q2])", "`total(where name is in {\"q1\", \"q2\"})`. It leaves a missing value out"),
    ] {
        let message = refused(sentence);
        assert!(message.contains(told), "{sentence}\n{message}");
    }
}

/// **`percentile` counts to 100** (2026-12-22), and takes the point between two
/// values as `median` does. DuckDB answers a decimal's middle as a decimal of
/// no more places, so both are asked of a `DOUBLE`.
#[test]
fn a_percentile_stands_between_its_values() {
    let conn = Connection::open_in_memory().expect("duckdb");
    conn.execute_batch(
        "CREATE TABLE waits AS SELECT * FROM (VALUES
           (1, 'a', 1.1), (2, 'a', 1.2), (3, 'b', 2.0), (4, 'b', 4.0), (5, 'b', 10.0), (6, 'c', NULL)) t(id, grp, x)",
    )
    .expect("the fixture");
    let schema = schema_of(&conn, "waits");
    let rows = |s: &str| run_on(&conn, s, "waits").1.into_iter().map(|r| r.join(" ")).collect::<Vec<_>>();
    assert_eq!(rows("waits then summarize [m] as median([x]) by [grp]"), ["a 1.15", "b 4.0", "c missing"]);
    assert_eq!(rows("waits then summarize [m] as percentile([x], 25) by [grp]"), ["a 1.125", "b 3.0", "c missing"]);
    assert_eq!(rows("waits then summarize [m] as percentile([x], 0), [n] as percentile([x], 100)"), ["1.1 10.0"]);
    assert_eq!(rows("waits then add [m] as percentile([x], 50) by [grp] then keep where [id] is 3 then pick [m]"), ["4.0"]);
    assert_eq!(rows("waits then sort [id] then add [m] as rolling(percentile([x], 25), 3) then keep where [id] is in {3, 4} then pick [m]"), ["1.15", "1.6"]);

    let refused = |s: &str| compile(&format!("waits then {s}"), &schema, "sql").err().unwrap_or_else(|| panic!("{s} was accepted")).message;
    for (sentence, told) in [
        ("summarize [m] as percentile([x])", "takes 2 values: the column, and a share out of 100"),
        ("summarize [m] as percentile([x], 101)", "to 100, the largest"),
        ("summarize [m] as percentile([x], -1)", "to 100, the largest"),
        ("summarize [m] as percentile([x], [id])", "a number written out"),
        ("summarize [m] as percentile([grp], 50)", "works on numbers"),
        ("summarize [m] as percentile(to_date(\"2026-01-01\"), 50)", "`percentile(year(to_date(\"2026-01-01\")), 50)`"),
        ("sort [id] then add [m] as rolling(percentile([x], 200), 3)", "to 100, the largest"),
    ] {
        let message = refused(sentence);
        assert!(message.contains(told), "{sentence}\n{message}");
    }
    let noted = compile("waits then summarize [m] as percentile([x], 0.9)", &schema, "sql").expect("legal").assumptions;
    assert!(noted.iter().any(|d| d.message.contains("`percentile([x], 90)`")), "{noted:?}");
}

/// **Text holding a date is read in the order the reader names, and no other**
/// (2026-12-22). DuckDB alone reads `1/2/24` as a day in the year 1, and
/// `1:45 PM` as a quarter to two in the morning, and says neither.
#[test]
fn a_date_in_text_is_read_in_the_order_it_was_written() {
    let conn = Connection::open_in_memory().expect("duckdb");
    conn.execute_batch(
        "CREATE TABLE notes (id INTEGER, iso VARCHAR, us VARCHAR, eu VARCHAR);
         INSERT INTO notes VALUES
           (1, '2026-01-02', '1/2/2026', '2.1.2026'),
           (2, '2026-01-02T13:45:10Z', '01/02/2026 1:45:10 PM', '02-01-2026 13:45:10'),
           (3, '2026/1/2 0:05', ' 1/2/2026 12:05am ', '02/01/2026 0:05'),
           (4, NULL, NULL, NULL);",
    )
    .expect("the fixture");
    let schema = schema_of(&conn, "notes");
    let rows = |s: &str| run_on(&conn, s, "notes").1.into_iter().map(|r| r.join(" ")).collect::<Vec<_>>();
    let days = ["2026-01-02", "2026-01-02", "2026-01-02", "missing"];
    let times = ["2026-01-02 00:00:00", "2026-01-02 13:45:10", "2026-01-02 00:05:00", "missing"];
    for (column, order) in [("iso", ""), ("us", ", \"month first\""), ("eu", ", \"day first\"")] {
        assert_eq!(rows(&format!("notes then add [x] as to_text(to_date([{column}]{order})) then pick [x]")), days, "{column}");
        assert_eq!(rows(&format!("notes then add [x] as to_text(to_datetime([{column}]{order})) then pick [x]")), times, "{column}");
    }
    assert_eq!(rows("notes then keep where to_datetime([iso]) > to_datetime(\"2026-01-02 12:00\") then pick [id]"), ["2"]);
    assert_eq!(rows("notes then add [h] as hour(to_datetime([us], \"month first\")) then pick [h]"), ["0", "13", "0", "missing"]);

    // Each of these has more than one reading, or none.
    for (text, sentence) in [
        ("1/2/24", "to_date([t])"),
        ("1/2/24", "to_date([t], \"month first\")"),
        ("2026-01-02", "to_date([t], \"month first\")"),
        ("13/02/2026", "to_date([t], \"month first\")"),
        ("2026-01-02 13:45:10+02", "to_datetime([t])"),
        ("2026-01-02 13:45 PM", "to_datetime([t])"),
        ("2026-02-30", "to_datetime([t])"),
    ] {
        conn.execute_batch(&format!("CREATE OR REPLACE TABLE one AS SELECT '{text}' AS t")).expect("one row");
        let schema = schema_of(&conn, "one");
        let query = compile(&format!("one then add [x] as {sentence}"), &schema, "sql").expect("legal").text;
        let ran: Result<i64, _> = conn.query_row(&format!("SELECT count(x) FROM ({query})"), [], |r| r.get(0));
        let message = ran.err().unwrap_or_else(|| panic!("{sentence} read {text}")).to_string();
        assert!(message.contains("met the text") && message.contains(text), "{message}");
    }

    let refused = |s: &str| compile(&format!("notes then {s}"), &schema, "sql").err().unwrap_or_else(|| panic!("{s} was accepted")).message;
    for (sentence, told) in [
        ("add [x] as to_date([us], \"%m/%d/%Y\")", "`to_date([us], \"month first\")`"),
        ("add [x] as to_datetime([eu], \"dmy\")", "`to_datetime([eu], \"day first\")`"),
        ("add [x] as to_date([iso], \"year first\")", "without being told: `to_date([iso])`"),
        ("add [x] as to_date([us], [eu])", "in words"),
        ("add [x] as to_datetime([id])", "holds no date"),
        ("add [x] as to_date(to_date([iso]), \"day first\")", "a date already"),
        ("add [x] as hour(to_date([us], \"month first\"))", "`hour(to_datetime([us], \"month first\"))`"),
        ("keep where to_date([iso]) > \"2026-01-01\"", "`to_date([iso]) > to_date(\"2026-01-01\")`"),
        ("keep where to_date([iso]) > \"2026-01-01 14:00\"", "`to_date([iso]) > to_datetime(\"2026-01-01 14:00\")`"),
        ("keep where to_date([iso]) is in {\"2026-01-01\"}", "`to_date([iso]) is in {to_date(\"2026-01-01\")}`"),
        ("keep where between(to_date([iso]), \"2026-01-01\", \"2026-02-01\")", "`between(to_date([iso]), to_date(\"2026-01-01\"), to_date(\"2026-02-01\"))`"),
        ("keep where to_date([iso]) is \"1/2/2026\"", "year first"),
    ] {
        let message = refused(sentence);
        assert!(message.contains(told), "{sentence}\n{message}");
    }
}
