//! The expressions, end to end over real tables.
//!
//! **What is checked here is the type rules and the answers**, because those are
//! the two things a walk over the vocabulary cannot check. `grammar.rs` already
//! proves every function is spelled by every backend; that it is spelled
//! *correctly* is only knowable by reading rows back.
//!
//! The harness is smaller than `reshape.rs`'s on purpose. That one compares the
//! checker's account of the columns against the engine's, because `widen` has to
//! predict a schema; an expression makes one ordinary column and has nothing to
//! predict.

use duckdb::Connection;
use god_core::{compile, Schema, Type};


fn pupils() -> Connection {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE TABLE pupils (name VARCHAR, score BIGINT);
         INSERT INTO pupils VALUES ('ann', 95), ('bob', 75), ('cat', 50);",
    )
    .expect("the fixture table");
    conn
}

/// **An aggregate in `add` is a window even with no `by`.** The group is the
/// whole table, and the SQL still has to say `OVER ()`: the bare aggregate
/// this used to render made the engine demand a `GROUP BY` nobody wrote.
/// Found by a cookbook recipe computing a share of the whole.
#[test]
fn a_share_of_the_whole_needs_no_by() {
    let conn = pupils();
    let (names, rows) = run(
        &conn,
        "pupils",
        "pupils then add [share] as [score] / total([score]) then keep where [share] > 0.4 then pick [name]",
    );
    assert_eq!(names, ["name"]);
    // Worked by hand: the total is 220, and 95 over it is the one share past
    // 0.4. The float itself stays out of the assertion on purpose; its text
    // form belongs to the driver.
    assert_eq!(rows, vec![vec!["ann"]]);
}

/// The same aggregate under a `by` spans its group instead, and each row keeps
/// its group's answer.
#[test]
fn a_share_of_the_group_takes_the_by() {
    let conn = pupils();
    let (_, rows) = run(
        &conn,
        "pupils",
        r#"pupils then add [band] as when([score] >= 90, "A", otherwise "B") then add [share] as [score] / total([score]) by [band] then keep where [share] is 1 then pick [name, band]"#,
    );
    // ann is alone in band A, so her share of it is exactly one; bob and cat
    // split band B and neither reaches it.
    assert_eq!(rows, vec![vec!["ann", "A"]]);
}

#[test]
fn the_first_question_that_is_true_wins() {
    let conn = pupils();
    let (names, rows) = run(
        &conn,
        "pupils",
        r#"pupils then add [band] as when([score] >= 90, "A", [score] >= 70, "B", otherwise "C") then sort [name]"#,
    );
    assert_eq!(names, ["name", "score", "band"]);
    assert_eq!(
        rows,
        vec![
            vec!["ann", "95", "A"],
            vec!["bob", "75", "B"],
            vec!["cat", "50", "C"],
        ]
    );
}

/// **Order is the meaning**, so the same questions in the other order answer
/// differently, and that is the property rather than a trap. A test for it
/// because it is the one thing about a conditional people get wrong.
#[test]
fn the_order_of_the_questions_is_the_meaning() {
    let conn = pupils();
    let (_, rows) = run(
        &conn,
        "pupils",
        r#"pupils then add [band] as when([score] >= 70, "B", [score] >= 90, "A", otherwise "C") then sort [name]"#,
    );
    // `ann` scores 95, matches the 70 test first, and gets B. Nothing is wrong
    // with that: it is what the sentence says.
    assert_eq!(rows[0], vec!["ann", "95", "B"]);
}

#[test]
fn a_when_without_its_otherwise_is_refused_and_shown_the_line_with_it() {
    let conn = pupils();
    for (written, line) in [
        (r#"when([score] >= 90, "yes")"#, r#"when([score] >= 90, "yes", otherwise missing)"#),
        (r#"when([score] >= 90, "A", [score] >= 70, "B")"#, r#"when([score] >= 90, "A", [score] >= 70, "B", otherwise missing)"#),
        // Only the word is not there.
        (r#"when([score] >= 90, "yes", "no")"#, r#"when([score] >= 90, "yes", otherwise "no")"#),
        ("when([score] is missing, 0, [score])", "when([score] is missing, 0, otherwise [score])"),
    ] {
        let told = refusal(&conn, "pupils", &format!("pupils then add [top] as {written}"));
        assert!(told.contains("`otherwise`") && told.contains(&format!("`{line}`")), "{written} was told: {told}");
        run(&conn, "pupils", &format!("pupils then add [top] as {line}"));
    }
}

#[test]
fn a_row_matching_nothing_is_missing_where_otherwise_says_so() {
    let conn = pupils();
    let (_, rows) = run(
        &conn,
        "pupils",
        r#"pupils then add [top] as when([score] >= 90, "yes", otherwise missing) then sort [name]"#,
    );
    assert_eq!(rows[0][2], "yes");
    assert_eq!(rows[1][2], "missing");
    assert_eq!(rows[2][2], "missing");
}

#[test]
fn every_answer_has_to_be_the_same_kind_of_thing() {
    let conn = pupils();
    let message = refusal(
        &conn,
        "pupils",
        r#"pupils then add [band] as when([score] >= 90, "A", otherwise 0)"#,
    );
    assert!(
        message.contains("same kind of thing"),
        "the message does not say what is wrong: {message}"
    );
}

#[test]
fn a_question_that_is_not_a_question_is_refused() {
    let conn = pupils();
    let message = refusal(
        &conn,
        "pupils",
        r#"pupils then add [band] as when([score], "A", otherwise "C")"#,
    );
    assert!(
        message.contains("yes or no"),
        "the message does not say what a question is: {message}"
    );
}

#[test]
fn a_question_with_no_answer_beside_it_is_refused() {
    let conn = pupils();
    let message = refusal(
        &conn,
        "pupils",
        r#"pupils then add [band] as when([score] >= 90, "A", [score] >= 70)"#,
    );
    assert!(
        message.contains("needs the answer that goes with it"),
        "the message does not name the shape: {message}"
    );
}

/// An answer written after the catch-all could never be reached, and quietly
/// ignoring it is the kind of thing the grammar refuses elsewhere.
#[test]
fn nothing_may_follow_otherwise() {
    let conn = pupils();
    let message = refusal(
        &conn,
        "pupils",
        r#"pupils then add [band] as when([score] >= 90, "A", otherwise "C", [score] >= 70, "B")"#,
    );
    assert!(
        message.contains("could never be reached"),
        "the message does not say why: {message}"
    );
}

/// `summarize` refuses a value that does not collapse a group, and it has to see
/// *inside* a `when` to know. That works only because `Expr::walk` recurses into
/// the variant; without it every rule that asks `aggregates()` would quietly
/// stop applying to conditionals.
#[test]
fn the_rules_that_look_inside_a_value_look_inside_a_when() {
    let conn = pupils();
    let plain = refusal(
        &conn,
        "pupils",
        r#"pupils then summarize [band] as when([score] >= 90, "A", otherwise "C")"#,
    );
    assert!(
        plain.contains("spans the group"),
        "summarize did not see inside the conditional: {plain}"
    );

    // And an aggregate written inside one is seen, so this is allowed.
    let (_, rows) = run(
        &conn,
        "pupils",
        r#"pupils then summarize [how] as when(average([score]) > 70, "high", otherwise "low")"#,
    );
    assert_eq!(rows, vec![vec!["high"]]);
}

// -- the harness ------------------------------------------------------------

fn schema_of(conn: &Connection, table: &str) -> Schema {
    let mut stmt = conn.prepare(&format!("DESCRIBE SELECT * FROM {table}")).expect("describe");
    let columns = stmt
        .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
        .expect("describe rows")
        .collect::<Result<Vec<_>, _>>()
        .expect("describe rows");
    Schema::new(columns.into_iter().map(|(name, kind)| {
        let kind = match kind.split('(').next().unwrap_or("").trim() {
            "VARCHAR" | "TEXT" | "STRING" => Type::Text,
            "BIGINT" | "INTEGER" | "DOUBLE" | "DECIMAL" | "HUGEINT" => Type::Number,
            "BOOLEAN" => Type::Truth,
            _ => Type::Unknown,
        };
        (name, kind)
    }))
}

/// Run a pipeline and hand back the columns and the rows as text.
fn run(conn: &Connection, table: &str, pipeline: &str) -> (Vec<String>, Vec<Vec<String>>) {
    let compiled = match compile(pipeline, &schema_of(conn, table), "sql") {
        Ok(c) => c,
        Err(d) => panic!("\n{}\n", d.render(pipeline)),
    };
    let names = compiled.schema.names();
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
                        // **Unwrap whatever the driver named the type**, rather
                        // than listing the names. `sum()` hands back a HUGEINT
                        // on DuckDB, and a list of prefixes is a list that goes
                        // stale the first time a function returns a width nobody
                        // thought of.
                        other => {
                            let shown = format!("{:?}", duckdb::types::Value::from(other));
                            match (shown.find('('), shown.rfind(')')) {
                                (Some(a), Some(b)) if b > a => shown[a + 1..b].to_string(),
                                _ => shown,
                            }
                        }
                    })
                })
                .collect::<Result<Vec<String>, duckdb::Error>>()
        })
        .expect("rows")
        .collect::<Result<Vec<_>, _>>()
        .expect("rows");
    (names, rows)
}

/// The message a pipeline was refused with, from the gate or from the engine.
fn refusal(conn: &Connection, table: &str, pipeline: &str) -> String {
    let compiled = match god_core::backend::sql::saying_why(true, || compile(pipeline, &schema_of(conn, table), "sql")) {
        Ok(c) => c,
        Err(d) => return d.message,
    };
    match conn
        .prepare(&compiled.text)
        .and_then(|mut s| s.query_map([], |_| Ok(()))?.collect::<Result<Vec<_>, _>>())
    {
        Ok(_) => panic!("this was supposed to be refused and it ran:\n\n{pipeline}\n"),
        Err(e) => e.to_string(),
    }
}

// -- converting, text, and between ------------------------------------------

fn messy() -> Connection {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE TABLE people (raw VARCHAR, n BIGINT);
         INSERT INTO people VALUES ('  ann marie  ', 7), ('  bob  ', 99);",
    )
    .expect("the fixture table");
    conn
}

#[test]
fn the_text_functions_give_the_answers_worked_out_by_hand() {
    let conn = messy();
    let (names, rows) = run(
        &conn,
        "people",
        r#"people then add [name] as trim([raw]) then add [first] as split_text([name], " ", 1), [size] as characters([name]), [fixed] as replace_text([name], "a", "A") then pick [first, size, fixed] then sort [first]"#,
    );
    assert_eq!(names, ["first", "size", "fixed"]);
    assert_eq!(
        rows,
        vec![
            vec!["ann", "9", "Ann mArie"],
            vec!["bob", "3", "bob"],
        ]
    );
}

/// **`split_text` counts pieces from 1 and says which one**, because every value
/// in the grammar is one value and there is no list to hand back. That is the
/// one place this diverges from what §4.7 first wrote down.
#[test]
fn split_text_says_which_piece_it_wants() {
    let conn = messy();
    let (_, rows) = run(
        &conn,
        "people",
        r#"people then add [second] as split_text(trim([raw]), " ", 2) then pick [second] then sort [second]"#,
    );
    // **`bob` has no second word, and the answer is missing** (ruled
    // 2026-11-10, round 13). It was empty text, which `split_part` answers on
    // both engines, where dplyr and pandas answer missing and polars refused
    // to run; a reader asking `is missing` now finds the rows with no such
    // piece. A missing value sorts last.
    assert_eq!(rows, vec![vec!["marie"], vec!["missing"]]);

    // A piece that is there and empty is still empty text: the second of
    // `a--b` is the nothing between the two dashes.
    let conn = messy();
    let (_, rows) = run(
        &conn,
        "people",
        r#"people then keep where [n] is 7 then add [second] as split_text("a--b", "-", 2), [third] as split_text("a--b", "-", 3), [fourth] as split_text("a--b", "-", 4) then pick [second, third, fourth]"#,
    );
    assert_eq!(rows, vec![vec!["", "b", "missing"]]);
}

#[test]
fn between_counts_both_ends() {
    let conn = messy();
    let (_, rows) = run(&conn, "people", "people then keep where between([n], 7, 99) then pick [n] then sort [n]");
    assert_eq!(rows, vec![vec!["7"], vec!["99"]]);

    let (_, narrower) = run(&conn, "people", "people then keep where between([n], 8, 98) then pick [n]");
    assert!(narrower.is_empty(), "both ends are counted, so nothing is between 8 and 98 here");
}

#[test]
fn a_conversion_says_what_it_gives_whatever_it_was_handed() {
    let conn = messy();
    let (_, rows) = run(
        &conn,
        "people",
        "people then add [word] as to_text([n]) then add [longer] as characters([word]) then pick [longer] then sort [longer]",
    );
    // `characters` needs text, and it only reaches it because `to_text` said so.
    assert_eq!(rows, vec![vec!["1"], vec!["2"]]);
}

/// **Text a conversion cannot read is refused in god's words** (2026-12-09,
/// ruled 2026-10-30). It stopped in DuckDB's, "Conversion Error: Could not
/// convert string ...", which named neither the conversion nor the way round.
/// The text that does read, spaces round it included, converts as it did, and
/// a missing value is missing rather than refused.
#[test]
fn text_a_conversion_cannot_read_is_refused_by_name() {
    let conn = messy();
    let message = refusal(&conn, "people", "people then add [x] as to_number([raw])");
    assert!(
        message.contains(r#"illegal: `to_number([raw])` met the text "  ann marie  ", which is not a number"#)
            || message.contains(r#"illegal: `to_number([raw])` met the text "  bob  ", which is not a number"#),
        "the refusal does not name the call and the value: {message}"
    );
    assert!(message.contains("`to_number(when([raw] is not \"  "), "the refusal does not leave it missing: {message}");

    let message = refusal(&conn, "people", "people then add [d] as to_date([raw])");
    assert!(message.contains("If it means that there is no date, leave it missing: `to_date(when([raw] is not \"  "), "to_date's refusal does not leave it missing: {message}");
    let message = refusal(&conn, "people", "people then add [d] as to_date(\"15/01/2026\")");
    assert!(message.contains("which is not a date. A date is read written year first"), "to_date's refusal does not say what a date looks like: {message}");

    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE TABLE typed (raw VARCHAR, day VARCHAR);
         INSERT INTO typed VALUES (' 12.5 ', '2026-01-15 10:00'), (NULL, NULL);",
    )
    .expect("the fixture table");
    let (_, rows) = run(
        &conn,
        "typed",
        "typed then add [n] as to_number([raw]), [d] as to_text(to_date([day])) then pick [n, d] then sort [n]",
    );
    assert_eq!(rows, vec![vec!["12.5", "2026-01-15"], vec!["missing", "missing"]]);

    // A line break in the value is shown, so the refusal stays on one line,
    // which is all a launcher shows of it.
    conn.execute_batch("CREATE TABLE broken (raw VARCHAR); INSERT INTO broken VALUES (chr(78) || chr(13) || chr(10));")
        .expect("the fixture table");
    let message = refusal(&conn, "broken", "broken then add [x] as to_number([raw])");
    let line = &message[message.find("illegal: ").expect("a refusal")..];
    assert!(
        line.lines().next().unwrap_or("").contains(r#"met the text "N\r\n", which is not a number. `digits_of([raw])` reads"#),
        "a line break in the value broke the refusal's line: {message}"
    );
}

/// **A tab and a line end are taken off with the spaces** (2026-12-28), as dplyr, pandas and polars take them. A file from Windows leaves a `\r` behind
/// the last column of each line, and `to_date` refused a date with one.
#[test]
fn what_stands_around_a_text_is_taken_off_whole() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE TABLE files (id INTEGER, day VARCHAR, stamp VARCHAR);
         INSERT INTO files VALUES (1, '2026-12-03' || chr(13), chr(9) || '2026-12-03 10:30' || chr(10)), (2, '  2026-12-04 ', '2026-12-04 08:00' || chr(13) || chr(10));",
    )
    .expect("the texts");
    let (_, found) = run(&conn, "files", "files then sort [id] then pick [day] then add [size] as characters(trim([day])), [day] as to_text(to_date([day]))");
    assert_eq!(found, vec![vec!["2026-12-03", "10"], vec!["2026-12-04", "10"]]);
    let (_, found) = run(&conn, "files", "files then sort [id] then add [hour] as hour(to_datetime([stamp])) then pick [hour]");
    assert_eq!(found, vec![vec!["10"], vec!["8"]]);
}

/// **What to write instead is told by the look of the text** (2026-12-27). `"43,20"` was told `digits_of`, which runs and answers 4320,
/// and `"-$45.00"` the same, which answers 45. Each line here is put where the call stood, and answers.
#[test]
fn a_text_that_is_no_number_is_told_by_its_look() {
    let units = Connection::open_in_memory().expect("an in-memory database");
    units.execute_batch("CREATE TABLE units AS SELECT '12 kg' AS w").expect("one row");
    let told = refusal(&units, "units", "units then add [x] as to_number([w])");
    assert!(told.contains("`digits_of([w])` reads the first number of each, -3 as 3 and 1,5 as 15"), "{told}");
    let conn = Connection::open_in_memory().expect("an in-memory database");
    for (texts, line, right) in [
        (["43,20", "1.480,00", "-12,5"], r#"to_number(replace_text(replace_text([t], ".", ""), ",", "."))"#, ["43.2", "1480.0", "-12.5"]),
        (["1.250,5 ", "0,99", "7"], r#"to_number(replace_text(replace_text([t], ".", ""), ",", "."))"#, ["1250.5", "0.99", "7.0"]),
        (["-$45.00", "$12.50", "-3"], r#"to_number(replace_text([t], "$", ""))"#, ["-45.0", "12.5", "-3.0"]),
        (["12 kg", "-3 kg", "9"], r#"to_number(replace_text([t], "kg", ""))"#, ["12.0", "-3.0", "9.0"]),
        (["45.00-", "3", "9"], r#"when([t] contains "-", -1, otherwise 1) * digits_of([t])"#, ["-45.0", "3.0", "9.0"]),
        (["(45.00)", "3", "9"], r#"to_number(replace_text(replace_text([t], "(", "-"), ")", ""))"#, ["-45.0", "3.0", "9.0"]),
        (["$1,200", "$3", "about 9"], "digits_of([t])", ["1200.0", "3.0", "9.0"]),
        // `digits_of` made 1200 of `-$1,200`, so the line that keeps the minus stands beside it (2026-12-28).
        (["$1,200", "-$3", "9"], r#"to_number(replace_text(replace_text([t], "$", ""), ",", ""))"#, ["1200.0", "-3.0", "9.0"]),
        (["1,200", "-12,345", "9"], r#"to_number(replace_text([t], ",", ""))"#, ["1200.0", "-12345.0", "9.0"]),
        (["1,00,000", "2,50,000", "3"], r#"to_number(replace_text([t], ",", ""))"#, ["100000.0", "250000.0", "3.0"]),
        (["\u{2212}45.5", "3", "1"], "to_number(replace_text([t], \"\u{2212}\", \"-\"))", ["-45.5", "3.0", "1.0"]),
        (["3k", "12", "-4.5k"], r#"when([t] contains "k", 1000, otherwise 1) * to_number(replace_text([t], "k", ""))"#, ["3000.0", "12.0", "-4500.0"]),
        (["2.5M", "1M", "3"], r#"when([t] contains "M", 1000000, otherwise 1) * to_number(replace_text([t], "M", ""))"#, ["2500000.0", "1000000.0", "3.0"]),
        (["58:13", "4:05", "12:00"], r#"60 * to_number(split_text([t], ":", 1)) + to_number(split_text([t], ":", 2))"#, ["3493.0", "245.0", "720.0"]),
        (["950 EUR", "-1200.5 EUR", "3"], r#"to_number(replace_text([t], "EUR", ""))"#, ["950.0", "-1200.5", "3.0"]),
        // What stands between the thousands: `digits_of` read 1 out of `1 200`, and 2.5 out of `2.500.000 EUR`.
        (["1 200", "-1 450", "3"], r#"to_number(replace_text([t], " ", ""))"#, ["1200.0", "-1450.0", "3.0"]),
        (["1\u{a0}200", "1\u{a0}000\u{a0}000", "3"], "to_number(replace_text([t], \"\u{a0}\", \"\"))", ["1200.0", "1000000.0", "3.0"]),
        (["1 200,50", "0,5", "3"], r#"to_number(replace_text(replace_text([t], " ", ""), ",", "."))"#, ["1200.5", "0.5", "3.0"]),
        (["1''200.50", "7", "3"], r#"to_number(replace_text([t], "'", ""))"#, ["1200.5", "7.0", "3.0"]),
        (["1.234.567", "2.500", "3"], r#"to_number(replace_text([t], ".", ""))"#, ["1234567.0", "2500.0", "3.0"]),
        (["2.500 EUR", "-1.100 EUR", "3"], r#"to_number(replace_text(replace_text([t], "EUR", ""), ".", ""))"#, ["2500.0", "-1100.0", "3.0"]),
        (["2.500 EUR", "1.125 EUR", "3"], r#"to_number(replace_text([t], "EUR", ""))"#, ["2.5", "1.125", "3.0"]),
        (["2.500.000 EUR", "EUR 1.100.000", "3"], r#"to_number(replace_text(replace_text([t], "EUR", ""), ".", ""))"#, ["2500000.0", "1100000.0", "3.0"]),
        (["1.200,50 EUR", "-43,20 EUR", "3"], r#"to_number(replace_text(replace_text(replace_text([t], "EUR", ""), ".", ""), ",", "."))"#, ["1200.5", "-43.2", "3.0"]),
        (["1 200 EUR", "-2 000 000 EUR", "3"], r#"to_number(replace_text(replace_text([t], "EUR", ""), " ", ""))"#, ["1200.0", "-2000000.0", "3.0"]),
    ] {
        let values = texts.iter().enumerate().map(|(i, text)| format!("({i}, '{text}')")).collect::<Vec<_>>().join(", ");
        conn.execute_batch(&format!("CREATE OR REPLACE TABLE sums (id DOUBLE, t VARCHAR); INSERT INTO sums VALUES {values};")).expect("the texts");
        let message = refusal(&conn, "sums", "sums then add [x] as to_number([t])");
        assert!(message.contains(&format!("`{line}`")), "{texts:?}: {message}");
        let (_, found) = run(&conn, "sums", &format!("sums then sort [id] then add [x] as {line} then pick [x]"));
        let numbers = |texts: &[&str]| texts.iter().map(|t| t.parse::<f64>().expect("a number")).collect::<Vec<_>>();
        assert_eq!(numbers(&found.iter().map(|row| row[0].as_str()).collect::<Vec<_>>()), numbers(&right), "{texts:?}");
    }
    // The first line of a number with its unit is the one that stops at a number of another kind (2026-12-28). `digits_of` reads 1 there.
    conn.execute_batch("CREATE OR REPLACE TABLE sums (id DOUBLE, t VARCHAR); INSERT INTO sums VALUES (1, 'CHF 950.00'), (2, 'CHF 1''200.50'), (3, '2026-12-03');").expect("the texts");
    let message = refusal(&conn, "sums", "sums then add [x] as to_number([t])");
    assert!(message.contains("Take the \"CHF\" out: `to_number(replace_text([t], \"CHF\", \"\"))`. A point is read as the decimal point"), "{message}");
    let message = refusal(&conn, "sums", "sums then keep where [id] is 2 then add [x] as to_number(replace_text([t], \"CHF\", \"\"))");
    assert!(message.contains("Take out what stands between the thousands"), "{message}");
    // A date among numbers, of which `digits_of` reads the year.
    let message = refusal(&conn, "sums", "sums then keep where [id] is 3 then add [x] as to_number([t])");
    assert!(message.contains("It is a date, which `to_date([t])` reads"), "{message}");
    // **One text that is no number or no date in a column of good ones is left missing** (2026-12-27), and a date with a part left out has
    // a line of its own. Each was told `"month first"`, and by that the good ones were refused.
    for (texts, called, line, right) in [
        (["n/a", "9.5"], "to_number([t])", r#"to_number(when([t] is not "n/a", [t], otherwise missing))"#, ["missing", "9.5"]),
        (["", "9.5"], "to_number([t])", r#"to_number(when([t] is not "", [t], otherwise missing))"#, ["missing", "9.5"]),
        (["-", "9.5"], "to_number([t])", r#"to_number(when([t] is not "-", [t], otherwise missing))"#, ["missing", "9.5"]),
        (["n/a", "2026-12-03"], "to_date([t])", r#"to_date(when([t] is not "n/a", [t], otherwise missing))"#, ["missing", "2026-12-03"]),
        ([" ", "2026-12-03"], "to_date([t])", r#"to_date(when([t] is not " ", [t], otherwise missing))"#, ["missing", "2026-12-03"]),
        (["2026-02-30", "2026-12-03"], "to_date([t])", r#"to_date(when([t] is not "2026-02-30", [t], otherwise missing))"#, ["missing", "2026-12-03"]),
        (["unknown", "3/12/2026"], r#"to_date([t], "day first")"#, r#"to_date(when([t] is not "unknown", [t], otherwise missing), "day first")"#, ["missing", "2026-12-03"]),
        (["30/02/2026", "3/12/2026"], r#"to_date([t], "day first")"#, r#"to_date(when([t] is not "30/02/2026", [t], otherwise missing), "day first")"#, ["missing", "2026-12-03"]),
        (["15/01/2026", "3/12/2026"], r#"to_date([t], "month first")"#, r#"to_date([t], "day first")"#, ["2026-01-15", "2026-12-03"]),
        (["01/15/2026", "12/3/2026"], r#"to_date([t], "day first")"#, r#"to_date([t], "month first")"#, ["2026-01-15", "2026-12-03"]),
        (["2026-01-15", "2026-12-03"], r#"to_date([t], "month first")"#, "to_date([t])", ["2026-01-15", "2026-12-03"]),
        (["2026", "2027"], "to_date([t])", r#"to_date(join_text([t], "-01-01"))"#, ["2026-01-01", "2027-01-01"]),
        (["12/2026", "1/2027"], "to_date([t])", r#"to_date(join_text("01/", [t]), "day first")"#, ["2026-12-01", "2027-01-01"]),
        (["Q4 2026", "Q1 2027"], "to_date([t])", r#"to_date(join_text(last_characters([t], 4), "-", to_text(3 * digits_of(first_characters([t], 2)) - 2), "-01"))"#, ["2026-10-01", "2027-01-01"]),
        (["2026-Q4", "2027-Q1"], "to_date([t])", r#"to_date(join_text(first_characters([t], 4), "-", to_text(3 * digits_of(last_characters([t], 1)) - 2), "-01"))"#, ["2026-10-01", "2027-01-01"]),
        (["46359", "46023"], "to_date([t])", r#"days_after(to_date("1899-12-30"), to_number([t]))"#, ["2026-12-03", "2026-01-01"]),
        (["2026.12.03", "2027.1.5"], "to_date([t])", r#"to_date(replace_text([t], ".", "-"))"#, ["2026-12-03", "2027-01-05"]),
    ] {
        conn.execute_batch(&format!("CREATE OR REPLACE TABLE sums (id DOUBLE, t VARCHAR); INSERT INTO sums VALUES (1, '{}'), (2, '{}');", texts[0], texts[1])).expect("the texts");
        let message = refusal(&conn, "sums", &format!("sums then add [x] as {called}"));
        assert!(message.contains(&format!("`{line}`")), "{texts:?}: {message}");
        let (_, found) = run(&conn, "sums", &format!("sums then sort [id] then add [x] as to_text({line}) then pick [x]"));
        assert_eq!(found.iter().map(|row| row[0].as_str()).collect::<Vec<_>>(), right, "{texts:?}");
    }
    for (text, says) in [("3-12", "It has no year"), ("26-Dec", "It has no year"), ("2026-W49", "It is a week"), ("\"n/a\"", "A date is read written year first")] {
        conn.execute_batch(&format!("CREATE OR REPLACE TABLE sums (id DOUBLE, t VARCHAR); INSERT INTO sums VALUES (1, '{text}');")).expect("the text");
        let message = refusal(&conn, "sums", "sums then add [x] as to_date([t])");
        assert!(message.contains(says), "{text}: {message}");
    }
    // A date as Excel writes it, and one with nothing between its parts.
    for (text, called, says) in [
        ("3-Dec-26", r#"to_date([t], "day first")"#, "The month is a name, which no word here reads"),
        ("15/01/26", r#"to_date([t], "day first")"#, "Where the year has two digits"),
        ("20261203", "to_date([t])", r#"`to_date(join_text(first_characters([t], 4), "-", characters_from([t], 5, 2), "-", characters_from([t], 7, 2)))`"#),
    ] {
        conn.execute_batch(&format!("CREATE OR REPLACE TABLE sums (id DOUBLE, t VARCHAR); INSERT INTO sums VALUES (1, '{text}');")).expect("the text");
        let message = refusal(&conn, "sums", &format!("sums then add [x] as {called}"));
        assert!(message.contains(says), "{text}: {message}");
    }
    // **The pattern in the line is the one that the text is written in.** By `%d-%b-%y` R reads `3-Dec-2026` as a day of 2020.
    use god_core::spelling::Language::{Julia, Python, R};
    for (text, language, line) in [
        ("3-Dec-26", R, r#"sums$t <- as.Date(sums$t, "%d-%b-%y")"#),
        ("3-Dec-2026", R, r#"sums$t <- as.Date(sums$t, "%d-%b-%Y")"#),
        ("3 December 2026", R, r#"sums$t <- as.Date(sums$t, "%d %b %Y")"#),
        ("December 3, 2026", R, r#"sums$t <- as.Date(sums$t, "%b %d, %Y")"#),
        ("Dec 3 2026", R, r#"sums$t <- as.Date(sums$t, "%b %d %Y")"#),
        ("Dec 2026", R, r#"sums$t <- as.Date(paste(1, sums$t), "%d %b %Y")"#),
        ("5.12.26", R, r#"sums$t <- as.Date(sums$t, "%d.%m.%y")"#),
        ("3. December 2026", R, r#"sums$t <- as.Date(sums$t, "%d. %b %Y")"#),
        ("Thu, 3 Dec 2026", R, r#"sums$t <- as.Date(sums$t, "%a, %d %b %Y")"#),
        ("Thursday, December 3, 2026", R, r#"sums$t <- as.Date(sums$t, "%a, %b %d, %Y")"#),
        ("3rd December 2026", R, r#"sums$t <- as.Date(sub("([0-9])(st|nd|rd|th)", "\\1", sums$t), "%d %b %Y")"#),
        ("December 3rd, 2026", R, r#"sums$t <- as.Date(sub("([0-9])(st|nd|rd|th)", "\\1", sums$t), "%b %d, %Y")"#),
        ("3rd of December 2026", R, r#"sums$t <- as.Date(sub("([0-9])(st|nd|rd|th)", "\\1", sums$t), "%d of %b %Y")"#),
        ("2026-Dec-03", R, r#"sums$t <- as.Date(sums$t, "%Y-%b-%d")"#),
        ("03DEC2026", R, r#"sums$t <- as.Date(sums$t, "%d%b%Y")"#),
        ("Dec-26", R, r#"sums$t <- as.Date(paste(1, sums$t), "%d %b-%y")"#),
        ("Dec-26", Python, r#"sums["t"] = pd.to_datetime(sums["t"], format="%b-%y")"#),
        ("3-December-26", Python, r#"sums["t"] = pd.to_datetime(sums["t"], format="%d-%B-%y")"#),
        ("Thu, 3 Dec 2026", Python, r#"sums["t"] = pd.to_datetime(sums["t"])"#),
        ("3rd December 2026", Python, r#"sums["t"] = pd.to_datetime(sums["t"].str.replace(r"([0-9])(st|nd|rd|th)", r"\1", regex=True))"#),
        ("Thu, 3 Dec 2026", Julia, r#"sums.t = passmissing(Date).(sums.t, dateformat"e, dd u yyyy")"#),
        ("Thursday, December 3, 2026", Julia, r#"sums.t = passmissing(Date).(sums.t, dateformat"E, U dd, yyyy")"#),
        ("2026-Dec-03", Julia, r#"sums.t = passmissing(Date).(sums.t, dateformat"yyyy-u-dd")"#),
        ("Dec-26", Julia, r#"sums.t = passmissing(Date).(sums.t, dateformat"u-yy") .+ Year(2000)"#),
        ("n/a", R, r#"to_date(when(t != "n/a", t, otherwise = NA))"#),
        ("3-Dec-26", Python, r#"sums["t"] = pd.to_datetime(sums["t"], format="%d-%b-%y")"#),
        ("3-Dec-2026", Python, r#"sums["t"] = pd.to_datetime(sums["t"])"#),
        ("December 3, 2026", Python, r#"sums["t"] = pd.to_datetime(sums["t"])"#),
        ("5/12/26", Python, r#"sums["t"] = pd.to_datetime(sums["t"], format="%d/%m/%y")"#),
        ("3-Dec-26", Julia, r#"sums.t = passmissing(Date).(sums.t, dateformat"dd-u-yy") .+ Year(2000)"#),
        ("3-Dec-2026", Julia, r#"sums.t = passmissing(Date).(sums.t, dateformat"dd-u-yyyy")"#),
        ("3 December 2026", Julia, r#"sums.t = passmissing(Date).(sums.t, dateformat"dd U yyyy")"#),
        ("December 3, 2026", Julia, r#"sums.t = passmissing(Date).(sums.t, dateformat"U dd, yyyy")"#),
        ("Dec 2026", Julia, r#"sums.t = passmissing(Date).(sums.t, dateformat"u yyyy")"#),
        ("5.12.26", Julia, r#"sums.t = passmissing(Date).(sums.t, dateformat"dd.mm.yy") .+ Year(2000)"#),
        ("2026-12", R, r#"to_date(join_text(t, "-01"))"#),
    ] {
        conn.execute_batch(&format!("CREATE OR REPLACE TABLE sums (id DOUBLE, t VARCHAR); INSERT INTO sums VALUES (1, '{text}');")).expect("the text");
        let message = god_core::respell::speaking(Some(language), || refusal(&conn, "sums", "sums then add [x] as to_date([t])"));
        assert!(message.contains(&format!("`{line}`")), "{text}: {message}");
    }
    // And a time behind it: `%H` reads `3:04 PM` as four minutes past three in the night, with no word.
    for (text, line) in [
        ("3 Dec 2026 3:04 PM", r#"sums$t <- as.POSIXct(sums$t, format = "%d %b %Y %I:%M %p", tz = "UTC")"#),
        ("Dec 3, 2026, 14:30:05", r#"sums$t <- as.POSIXct(sums$t, format = "%b %d, %Y, %H:%M:%S", tz = "UTC")"#),
        ("03DEC2026:14:30:00", r#"sums$t <- as.POSIXct(sums$t, format = "%d%b%Y:%H:%M:%S", tz = "UTC")"#),
        ("3/12/26 9:05am", r#"sums$t <- as.POSIXct(sums$t, format = "%d/%m/%y %I:%M%p", tz = "UTC")"#),
    ] {
        conn.execute_batch(&format!("CREATE OR REPLACE TABLE sums (id DOUBLE, t VARCHAR); INSERT INTO sums VALUES (1, '{text}');")).expect("the text");
        let message = god_core::respell::speaking(Some(R), || refusal(&conn, "sums", "sums then add [x] as to_datetime([t])"));
        assert!(message.contains(&format!("`{line}`")), "{text}: {message}");
    }
    // A long value has no looks. With them, three conversions inside each other were a query of 196,000 letters, and are 100,000 without.
    let nested = "sums then add [x] as to_date(to_text(to_date(to_text(to_date([t])))))";
    let columns = god_core::Schema::new([("t", god_core::Type::Text)]);
    let query = god_core::compile(nested, &columns, "sql").expect("a sentence").text;
    assert!(query.len() < 130_000, "the query has {} letters", query.len());
    // A pattern given to the grammar's own word is told the same before a row is read.
    for (called, says) in [
        (r#"to_date([t], "%d-%b-%y")"#, r#"`sums$t <- as.Date(sums$t, "%d-%b-%y")`"#),
        (r#"to_date([t], "%Y%m%d")"#, r#"`to_date(join_text(first_characters(t, 4), "-", characters_from(t, 5, 2), "-", characters_from(t, 7, 2)))`"#),
        (r#"to_date([t], "%m/%d/%Y")"#, r#"`to_date(t, "month first")`"#),
    ] {
        let message = god_core::respell::speaking(Some(R), || god_core::respell::spoken(&refusal(&conn, "sums", &format!("sums then add [x] as {called}"))));
        assert!(message.contains(says), "{called}: {message}");
    }
}

#[test]
fn text_functions_refuse_a_number_and_name_the_conversion() {
    let conn = messy();
    for (word, sentence) in [
        ("trim", "people then add [x] as trim([n])"),
        ("characters", "people then add [x] as characters([n])"),
    ] {
        let message = refusal(&conn, "people", sentence);
        assert!(
            message.contains("`to_text([n])`"),
            "`{word}` does not name the conversion of the reader's column: {message}"
        );
    }
}

#[test]
fn between_needs_all_three_to_be_the_same_kind_of_thing() {
    let conn = messy();
    let message = refusal(&conn, "people", r#"people then keep where between([n], 1, "ten")"#);
    assert!(
        message.contains("same kind of thing"),
        "the message does not say what is wrong: {message}"
    );
}

/// Three named roles, so it may not be variadic. The arity comes from the
/// vocabulary rather than from anything written here.
#[test]
fn between_takes_exactly_three() {
    let conn = messy();
    let message = refusal(&conn, "people", "people then keep where between([n], 1)");
    assert!(message.contains("3 values: the value, the low end, and the high end"), "the message does not say what it wants: {message}");
}

// -- dates, and looking along the rows --------------------------------------

fn diary() -> Connection {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE TABLE diary (g VARCHAR, on_ VARCHAR, x BIGINT);
         INSERT INTO diary VALUES
             ('a', '2026-01-02', 10), ('a', '2026-01-05', 20), ('b', '2026-01-06', 30);",
    )
    .expect("the fixture table");
    conn
}

/// **Monday is 1, and it is the grammar's numbering rather than an engine's.**
/// Asked plainly, DuckDB calls 2026-01-02 a 5 and Spark calls it a 4, with
/// nothing raised either way. The dates below span a whole week so a wrong
/// numbering cannot hide behind a lucky day.
#[test]
fn weekday_counts_monday_as_one() {
    let conn = Connection::open_in_memory().expect("a database");
    conn.execute_batch(
        "CREATE TABLE week (d VARCHAR);
         INSERT INTO week VALUES ('2026-01-05'),('2026-01-06'),('2026-01-07'),
                                 ('2026-01-08'),('2026-01-09'),('2026-01-10'),('2026-01-11');",
    )
    .expect("a week");
    let (_, rows) = run(
        &conn,
        "week",
        "week then add [wd] as weekday(to_date([d])) then sort [d] then pick [wd]",
    );
    // Monday the 5th through Sunday the 11th.
    assert_eq!(
        rows,
        vec![vec!["1"], vec!["2"], vec!["3"], vec!["4"], vec!["5"], vec!["6"], vec!["7"]]
    );
}

#[test]
fn the_other_date_parts_read_what_they_say() {
    let conn = diary();
    let (names, rows) = run(
        &conn,
        "diary",
        "diary then add [d] as to_date([on_]) then add [y] as year([d]), [m] as month([d]), [dd] as day([d]) then pick [y, m, dd] then sort [dd]",
    );
    assert_eq!(names, ["y", "m", "dd"]);
    assert_eq!(rows[0], vec!["2026", "1", "2"]);
}

#[test]
fn a_date_part_refuses_a_number_and_names_the_conversion_only_for_text() {
    let conn = diary();
    // **A number holds no date, so `to_date` of it is no repair** (round 13):
    // it is refused itself, and was offered here as the fix.
    let message = refusal(&conn, "diary", "diary then add [y] as year([x])");
    assert!(message.contains("It holds no date to read"), "{message}");
    assert!(!message.contains("to_date"), "a repair that is refused in turn: {message}");
    let message = refusal(&conn, "diary", "diary then add [y] as year([on_])");
    assert!(
        message.contains("`to_date([on_])`"),
        "the message does not name the conversion of the reader's column: {message}"
    );
    // The conversions themselves, where nothing holds what they make.
    let message = refusal(&conn, "diary", "diary then add [d] as to_date([x])");
    assert!(message.contains("which holds no date"), "{message}");
    let message = refusal(&conn, "diary", "diary then add [d] as to_date([on_]) then add [n] as to_number([d])");
    assert!(message.contains("`year([d])`, `month([d])` or `day([d])`"), "{message}");
}

#[test]
fn the_running_total_adds_up_as_it_goes() {
    let conn = diary();
    let (names, rows) = run(
        &conn,
        "diary",
        "diary then sort [on_] then add [so_far] as running_total([x]) then pick [on_, so_far]",
    );
    assert_eq!(names, ["on_", "so_far"]);
    assert_eq!(
        rows,
        vec![
            vec!["2026-01-02", "10"],
            vec!["2026-01-05", "30"],
            vec!["2026-01-06", "60"],
        ]
    );
}

/// **A row whose own value is missing has no running total and no place, and
/// the hole changes no other row.** Ruled 2026-10-01 in spec §4.7. Before it,
/// the query repeated the total above on the hole's row, as if the hole had
/// added 0, and ranked the hole after every value.
#[test]
fn a_hole_has_no_running_total_and_no_place() {
    let conn = Connection::open_in_memory().expect("a database");
    conn.execute_batch(
        "CREATE TABLE holed (on_ VARCHAR, x BIGINT);
         INSERT INTO holed VALUES ('2026-01-01', 10), ('2026-01-02', NULL),
                                  ('2026-01-03', 30), ('2026-01-04', 20);",
    )
    .expect("a table with a hole");
    let (_, rows) = run(
        &conn,
        "holed",
        "holed then sort [on_] then add [so_far] as running_total([x]), [place] as rank([x] descending) then pick [on_, so_far, place]",
    );
    assert_eq!(
        rows,
        vec![
            vec!["2026-01-01", "10", "3"],
            vec!["2026-01-02", "missing", "missing"],
            vec!["2026-01-03", "40", "1"],
            vec!["2026-01-04", "60", "2"],
        ]
    );
}

/// **An aggregate in `add` reads the sort above it and keeps its order.**
/// `first`, `last` and `join_rows` read rows in order, and a window over a group
/// read them in whatever order the engine partitioned them; and every aggregate
/// in an `add` is a window, which reorders the rows, so the sort is said again
/// after it the way it is after `running_total`. Found 2026-10-01 by a corpus
/// sentence that came back in a different order in R and in Python.
#[test]
fn an_aggregate_in_add_reads_the_sort_and_keeps_it() {
    let conn = diary();
    conn.execute_batch("INSERT INTO diary VALUES ('b', '2026-01-03', 7), ('a', '2026-01-01', 5);")
        .expect("two more rows, out of order, so the groups interleave once sorted");
    let (_, rows) = run(
        &conn,
        "diary",
        "diary then add [t] as to_text([x]) then sort [on_] then add [opening] as first([x]), [closing] as last([x]), [all] as join_rows([t], \"-\"), [share] as [x] / total([x]) by [g] then pick [on_, g, opening, closing, all]",
    );
    assert_eq!(
        rows,
        vec![
            vec!["2026-01-01", "a", "5", "20", "5-10-20"],
            vec!["2026-01-02", "a", "5", "20", "5-10-20"],
            vec!["2026-01-03", "b", "7", "30", "7-30"],
            vec!["2026-01-05", "a", "5", "20", "5-10-20"],
            vec!["2026-01-06", "b", "7", "30", "7-30"],
        ]
    );
}

/// `by` restarts it, and the rows come back in the order the `sort` asked for.
///
/// **That second half is the part worth asserting.** Computing a window groups
/// the rows to do it and nothing puts them back, so without the sort being said
/// again the same sentence returns the groups in different orders on different
/// engines, with every value identical.
#[test]
fn a_window_keeps_the_order_that_was_asked_for() {
    let conn = diary();
    let (_, rows) = run(
        &conn,
        "diary",
        "diary then sort [on_] then add [so_far] as running_total([x]) by [g] then pick [on_, so_far]",
    );
    assert_eq!(
        rows,
        vec![
            vec!["2026-01-02", "10"],
            vec!["2026-01-05", "30"],
            vec!["2026-01-06", "30"],
        ]
    );
}

#[test]
fn previous_and_following_look_one_row_each_way() {
    let conn = diary();
    let (_, rows) = run(
        &conn,
        "diary",
        "diary then sort [on_] then add [before] as previous([x]), [after] as following([x]) then pick [before, after]",
    );
    assert_eq!(
        rows,
        vec![
            vec!["missing", "20"],
            vec!["10", "30"],
            vec!["20", "missing"],
        ]
    );
}

/// **How far is an optional second argument**, and one row back stays the
/// default. A year-over-year comparison on monthly rows is `previous([x], 12)`,
/// which every neighbour can say — `shift(x, 12)`, `lag(x, n = 12)`, `LAG(x,
/// 12)` — and which god could not until 2026-08-16.
#[test]
fn previous_and_following_take_how_far_to_look() {
    let conn = diary();
    let (_, rows) = run(
        &conn,
        "diary",
        "diary then sort [on_] then add [back] as previous([x], 2), [on] as following([x], 2) then pick [back, on]",
    );
    assert_eq!(
        rows,
        vec![
            vec!["missing", "30"],
            vec!["missing", "missing"],
            vec!["10", "missing"],
        ]
    );
}

/// The offset is a plain whole number and cannot be worked out per row, which
/// is not a limitation of the checker: no engine underneath takes a column in
/// that position, so accepting one would mean writing a query that runs and
/// answers something else.
#[test]
fn how_far_has_to_be_a_written_number() {
    let conn = diary();
    let message = refusal(&conn, "diary", "diary then sort [on_] then add [v] as previous([x], [x])");
    assert!(message.contains("cannot be computed per row"), "{message}");
}

/// Three mistakes, three sentences. **A negative is the interesting one**,
/// because by the time the checker sees it the lexer has turned `-3` into
/// `0 - 3`, so the shape has to be recognized or the reader gets the message
/// about per-row offsets instead of the one about the other word.
#[test]
fn how_far_refuses_zero_and_negatives_by_name() {
    let conn = diary();
    let zero = refusal(&conn, "diary", "diary then sort [on_] then add [v] as previous([x], 0)");
    assert!(zero.contains("is the column itself"), "{zero}");

    let back = refusal(&conn, "diary", "diary then sort [on_] then add [v] as previous([x], -3)");
    assert!(back.contains("use `following`"), "{back}");

    let forward = refusal(&conn, "diary", "diary then sort [on_] then add [v] as following([x], -3)");
    assert!(forward.contains("use `previous`"), "{forward}");
}

/// The same rule `row_number` has, and for the same reason: a total *so far*
/// means nothing until something has said so far in what order. `rank` is the
/// one window exempt, because it carries its own key.
#[test]
fn the_windows_that_are_not_told_an_order_require_a_sort() {
    let conn = diary();
    for word in ["running_total([x])", "previous([x])", "following([x])"] {
        let message = refusal(&conn, "diary", &format!("diary then add [v] as {word}"));
        assert!(
            message.contains("nothing has said what that order is"),
            "`{word}` was allowed without a sort: {message}"
        );
    }
    // And `rank` is not caught by it, because its argument is the order.
    assert!(run(&conn, "diary", "diary then add [place] as rank([x] descending)").1.len() == 3);
}

// -- what a task list found that four API sweeps could not ------------------

/// **`latest` exists because the workaround this project shipped was wrong.**
/// §14 refused a window in `fill_missing`'s seat and told people to write
/// `first_present([x], previous([x]))` instead, calling it the same thing. It
/// is not: `previous` looks back exactly one row, so a run of two holes left
/// the second one open and nothing said so. This test is the difference.
#[test]
fn latest_fills_a_run_of_holes_where_previous_fills_one() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE TABLE gaps (d BIGINT, x BIGINT);
         INSERT INTO gaps VALUES (1, 10), (2, NULL), (3, NULL), (4, 40), (5, NULL);",
    )
    .expect("the fixture table");

    let (_, carried) = run(&conn, "gaps", "gaps then sort [d] then add [v] as latest([x]) then pick [v]");
    assert_eq!(
        carried,
        vec![vec!["10"], vec!["10"], vec!["10"], vec!["40"], vec!["40"]]
    );

    // The old advice, on the record still — and the record got stronger. It
    // filled one row of a two-hole run and said nothing; now a window inside a
    // function's arguments is refused outright, because the order it walks
    // never reaches it there. The half-answer is no longer even writable.
    let message = refusal(
        &conn,
        "gaps",
        "gaps then sort [d] then add [v] as first_present([x], previous([x])) then pick [v]",
    );
    assert!(
        message.contains("has to be a column of its own before `first_present(...)` can use it"),
        "the old workaround is refused rather than half-answered: {message}"
    );
}

/// A row with nothing above it and nothing of its own stays missing, because
/// there is no earlier value to carry. `fill_missing` is what puts one there.
#[test]
fn latest_leaves_a_leading_hole_alone() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE TABLE gaps (d BIGINT, x BIGINT);
         INSERT INTO gaps VALUES (1, NULL), (2, 30);",
    )
    .expect("the fixture table");
    let (_, rows) = run(&conn, "gaps", "gaps then sort [d] then add [v] as latest([x]) then pick [v]");
    assert_eq!(rows, vec![vec!["missing"], vec!["30"]]);
}

#[test]
fn latest_needs_a_sort_like_every_other_window() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch("CREATE TABLE gaps (d BIGINT, x BIGINT);").expect("the fixture");
    let message = refusal(&conn, "gaps", "gaps then add [v] as latest([x])");
    assert!(message.contains("nothing has said what that order is"), "{message}");
}

/// **A window that is not yet full answers `missing`, the row itself
/// included.** Two rows are not the three-row total; they are a different
/// question wearing its name, and SQL's own frame would quietly answer it —
/// six averaged where seven were asked — so the query carries a guard that
/// counts the window before it answers. pandas, polars, data.table and slider
/// all answer this way by default; SQL is the one being corrected.
#[test]
fn rolling_answers_missing_until_the_window_is_full() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE TABLE walk (d BIGINT, x BIGINT);
         INSERT INTO walk VALUES (1, 1), (2, 2), (3, 4), (4, 8), (5, 16);",
    )
    .expect("the fixture table");
    let (_, rows) = run(
        &conn,
        "walk",
        "walk then sort [d] then add [t] as rolling(total([x]), 3) then pick [t]",
    );
    assert_eq!(
        rows,
        vec![vec!["missing"], vec!["missing"], vec!["7"], vec!["14"], vec!["28"]]
    );
}

/// **A missing value inside a full window answers `missing` too**, because the
/// guard counts the values that are present rather than the rows that exist.
/// That is what every neighbour's rolling does by default, and it is one rule
/// answering both questions: a window is full when it holds n values.
#[test]
fn rolling_answers_missing_over_a_hole_in_a_full_window() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE TABLE walk (d BIGINT, x BIGINT);
         INSERT INTO walk VALUES (1, 1), (2, NULL), (3, 4), (4, 8);",
    )
    .expect("the fixture table");
    let (_, rows) = run(
        &conn,
        "walk",
        "walk then sort [d] then add [t] as rolling(total([x]), 2) then pick [t]",
    );
    assert_eq!(
        rows,
        vec![vec!["missing"], vec!["missing"], vec!["missing"], vec!["12"]]
    );
}

/// `by` restarts the window inside each group, exactly as it does for every
/// other window, so the first rows of each group go back to `missing`.
#[test]
fn rolling_restarts_inside_each_group() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE TABLE walk (g TEXT, d BIGINT, x BIGINT);
         INSERT INTO walk VALUES ('a', 1, 1), ('a', 2, 2), ('a', 3, 4), ('b', 4, 10), ('b', 5, 20);",
    )
    .expect("the fixture table");
    let (_, rows) = run(
        &conn,
        "walk",
        "walk then sort [d] then add [t] as rolling(total([x]), 2) by [g] then pick [g, t]",
    );
    assert_eq!(
        rows,
        vec![
            vec!["a", "missing"],
            vec!["a", "3"],
            vec!["a", "6"],
            vec!["b", "missing"],
            vec!["b", "30"],
        ]
    );
}

/// The deviation slides like any other aggregate the window carries: a pair of
/// equal values has none, and the sample rule divides by one for a pair.
#[test]
fn rolling_carries_the_deviation_like_any_other_aggregate() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE TABLE walk (d BIGINT, x DOUBLE);
         INSERT INTO walk VALUES (1, 2), (2, 2), (3, 4);",
    )
    .expect("the fixture table");
    let (_, rows) = run(
        &conn,
        "walk",
        "walk then sort [d] then add [s] as rolling(standard_deviation([x]), 2) then pick [s]",
    );
    assert_eq!(
        rows,
        vec![vec!["missing"], vec!["0.0"], vec!["1.4142135623730951"]]
    );
}

/// **The sample deviation, which is what the bare word means on every engine
/// the grammar writes** — measured on DuckDB, Spark, R, pandas and polars, all
/// answering 1 for the values 1, 2, 3. numpy alone answers 0.816, the
/// population deviation, and numpy is not a backend; its existence is why the
/// composition was never safe to recommend, and the missing square root is why
/// there was no composition at all.
#[test]
fn standard_deviation_is_the_sample_deviation() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE TABLE nums (g TEXT, x DOUBLE);
         INSERT INTO nums VALUES ('a', 1), ('a', 2), ('a', 3), ('b', 5);",
    )
    .expect("the fixture table");
    let (_, rows) = run(
        &conn,
        "nums",
        "nums then summarize [s] as standard_deviation([x]) by [g]",
    );
    // One value has no spread to measure, so `b` is missing — the answer every
    // engine gives, and not a rule anybody had to invent.
    assert_eq!(rows, vec![vec!["a", "1.0"], vec!["b", "missing"]]);
}

/// An aggregate in `add` broadcasts over the group, and the deviation is no
/// different: each row learns how spread out its own group is.
#[test]
fn standard_deviation_broadcasts_over_the_group_in_add() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE TABLE nums (g TEXT, x DOUBLE);
         INSERT INTO nums VALUES ('a', 1), ('a', 2), ('a', 3), ('b', 5), ('b', 7);",
    )
    .expect("the fixture table");
    let (_, rows) = run(
        &conn,
        "nums",
        "nums then add [s] as standard_deviation([x]) by [g] then pick [g, s] then sort [g]",
    );
    assert_eq!(
        rows,
        vec![
            vec!["a", "1.0"],
            vec!["a", "1.0"],
            vec!["a", "1.0"],
            vec!["b", "1.4142135623730951"],
            vec!["b", "1.4142135623730951"],
        ]
    );
}

/// **The sign is the grammar's rather than the engine's**, which is the second
/// time a function has needed that rule: R, Python, pandas and polars all
/// answer 1 for `-7 % 2`, and DuckDB and Spark both answer -1 with nothing
/// raised. `weekday` was the first.
#[test]
fn remainder_takes_the_divisors_sign_whatever_the_engine_would_do() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE TABLE nums (n BIGINT);
         INSERT INTO nums VALUES (7), (-7), (6), (0);",
    )
    .expect("the fixture table");
    let (_, rows) = run(&conn, "nums", "nums then add [r] as remainder([n], 2) then pick [r]");
    assert_eq!(rows, vec![vec!["1"], vec!["1"], vec!["0"], vec!["0"]]);
}

/// **A remainder is one value wherever it stands** (2026-12-21). The query
/// wrote `((a) % (b) + (b)) % (b)` with nothing round it, and `*`, `/` and `%`
/// bind alike and from the left, so `2 * remainder([n], 7)` took the remainder
/// of the doubled sum: 2 for 250, where it is 10. Every printer had it right.
#[test]
fn a_remainder_is_one_value_beside_any_operator() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE TABLE nums (n BIGINT);
         INSERT INTO nums VALUES (250);",
    )
    .expect("the fixture table");
    // 250 is 5 more than 35 sevens.
    for (asked, answer) in [
        ("remainder([n], 7)", "5"),
        ("2 * remainder([n], 7)", "10"),
        ("remainder([n], 7) * 2", "10"),
        ("[n] / remainder([n], 7)", "50.0"),
        ("remainder([n], 7) / 2", "2.5"),
        ("[n] - remainder([n], 7)", "245"),
        ("100 + remainder([n], 7)", "105"),
        ("remainder(2 * remainder([n], 7), 3)", "1"),
        ("remainder([n], remainder([n], 7) - 1)", "2"),
    ] {
        let (_, rows) = run(&conn, "nums", &format!("nums then add [r] as {asked} then pick [r]"));
        assert_eq!(rows, vec![vec![answer]], "{asked}");
    }
}

/// **A division by 0 has no answer, so it answers missing** (ruled 2026-12-21),
/// however the sentence divides: `/`, a remainder, and a power below 0, which is
/// one over what it raises. DuckDB answered infinity, and `NaN` for 0 over 0,
/// and Spark stopped the whole query.
#[test]
fn a_division_by_nought_is_missing() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE TABLE nums (n BIGINT, z BIGINT, f DOUBLE);
         INSERT INTO nums VALUES (6, 0, 0.0), (0, 0, -0.0);",
    )
    .expect("the fixture table");
    // `[f]` holds 0 and the -0 a multiplication can make of it.
    for asked in [
        "[n] / [z]",
        "[n] / [f]",
        "[n] / ([z] * 2)",
        "[n] / 0",
        "5 / (2 - 2)",
        "[n] / total([z])",
        "remainder([n], [z])",
        "remainder([n], 0)",
        "power([z], -1)",
        "power([f], -0.5)",
        "round_below([n] / [z])",
    ] {
        let (_, rows) = run(&conn, "nums", &format!("nums then add [r] as {asked} then pick [r]"));
        assert_eq!(rows, vec![vec!["missing"], vec!["missing"]], "{asked}");
        let (_, asked_of) = run(&conn, "nums", &format!("nums then add [r] as {asked} is missing then pick [r]"));
        assert_eq!(asked_of, vec![vec!["true"], vec!["true"]], "{asked}");
    }
    // And 0 divided is 0.
    let (_, rows) = run(&conn, "nums", "nums then add [r] as [z] / 2 then pick [r]");
    assert_eq!(rows, vec![vec!["0.0"], vec!["0.0"]]);
}

/// Integer division is why `remainder` is the only arithmetic word the grammar
/// gained: once it exists there is a composition for the other one, and Law 5
/// refuses a second way to say something already sayable.
#[test]
fn whole_division_composes_out_of_remainder() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE TABLE nums (n BIGINT);
         INSERT INTO nums VALUES (7), (-7);",
    )
    .expect("the fixture table");
    let (_, rows) = run(
        &conn,
        "nums",
        "nums then add [d] as ([n] - remainder([n], 2)) / 2 then pick [d]",
    );
    // R's own answers: 7 %/% 2 is 3 and -7 %/% 2 is -4. They come back as
    // doubles because `/` divides rather than divides-and-floors, which is the
    // whole reason the composition needs `remainder` in front of it.
    assert_eq!(rows, vec![vec!["3.0"], vec!["-4.0"]]);
}

#[test]
fn remainder_wants_numbers_on_both_sides() {
    let conn = pupils();
    let message = refusal(&conn, "pupils", "pupils then add [r] as remainder([name], 2)");
    assert!(message.contains("`remainder` divides one number"), "{message}");
}

/// **`round_below` and `round_above` say which way they go, and `to_whole` did
/// not.** That was the whole defect: the grammar has one number type, so
/// `to_whole` converted nothing and was a rounding wearing a conversion's
/// name — and nobody could tell from the name whether -5.5 came back as -5 or
/// -6. These two can only be read one way.
#[test]
fn rounding_goes_the_way_its_name_says_including_for_negatives() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE TABLE edges (n DOUBLE);
         INSERT INTO edges VALUES (5.5), (5.1), (-5.5), (-5.7), (5.0), (-5.0);",
    )
    .expect("the fixture table");

    let (_, below) = run(&conn, "edges", "edges then add [v] as round_below([n]) then pick [v]");
    assert_eq!(
        below,
        vec![vec!["5"], vec!["5"], vec!["-6"], vec!["-6"], vec!["5"], vec!["-5"]],
        "below is always the smaller number, which is what `down` would have muddied"
    );

    let (_, above) = run(&conn, "edges", "edges then add [v] as round_above([n]) then pick [v]");
    assert_eq!(
        above,
        vec![vec!["6"], vec!["6"], vec!["-5"], vec!["-5"], vec!["5"], vec!["-5"]]
    );
}

/// The nearest whole number is a composition rather than a third word, which is
/// the same call Law 5 made for integer division once `remainder` existed.
#[test]
fn the_nearest_whole_number_composes() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE TABLE edges (n DOUBLE);
         INSERT INTO edges VALUES (5.4), (5.5), (5.6);",
    )
    .expect("the fixture table");
    let (_, rows) = run(
        &conn,
        "edges",
        "edges then add [v] as round_below([n] + 0.5) then pick [v]",
    );
    assert_eq!(rows, vec![vec!["5"], vec!["6"], vec!["6"]]);
}

/// A word the grammar used to have gets a sentence of its own rather than the
/// nearest-name guess, because the reader wrote something that worked last week
/// and needs to know which of the two replaced it.
#[test]
fn to_whole_is_refused_by_name_with_both_replacements() {
    let conn = pupils();
    let message = refusal(&conn, "pupils", "pupils then add [v] as to_whole([score])");
    assert!(message.contains("round_below"), "{message}");
    assert!(message.contains("round_above"), "{message}");
    assert!(message.contains("-6"), "the message shows which way each goes: {message}");
}

#[test]
fn rounding_wants_a_number() {
    let conn = pupils();
    let message = refusal(&conn, "pupils", "pupils then add [v] as round_below([name])");
    assert!(message.contains("moves a number to a whole one"), "{message}");
}

/// The lookup table, all three endings of the same sentence: keep the
/// unpaired values, drop them, or hand them a default. One word, where the
/// neighbours split into two over exactly this.
#[test]
fn look_up_maps_pairs_and_the_otherwise_says_where_the_rest_go() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE TABLE codes (code TEXT);
         INSERT INTO codes VALUES ('W'), ('E'), ('X');",
    )
    .expect("the fixture table");

    let (_, kept) = run(
        &conn,
        "codes",
        r#"codes then add [r] as look_up([code], "W", "West", "E", "East", otherwise [code]) then pick [r]"#,
    );
    assert_eq!(kept, vec![vec!["West"], vec!["East"], vec!["X"]]);

    let (_, dropped) = run(
        &conn,
        "codes",
        r#"codes then add [r] as look_up([code], "W", "West", "E", "East", otherwise missing) then pick [r]"#,
    );
    assert_eq!(dropped, vec![vec!["West"], vec!["East"], vec!["missing"]]);

    let (_, defaulted) = run(
        &conn,
        "codes",
        r#"codes then add [r] as look_up([code], "W", "West", "E", "East", otherwise "elsewhere") then pick [r]"#,
    );
    assert_eq!(defaulted, vec![vec!["West"], vec!["East"], vec!["elsewhere"]]);
}

/// A pair may send a value missing, which is how "this value means absent" is
/// written: `look_up([x], "", missing, otherwise [x])` is the whole of what
/// dplyr spells `na_if`.
#[test]
fn look_up_can_send_a_value_missing() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE TABLE codes (code TEXT);
         INSERT INTO codes VALUES ('W'), (''), ('E');",
    )
    .expect("the fixture table");
    let (_, rows) = run(
        &conn,
        "codes",
        r#"codes then add [r] as look_up([code], "", missing, otherwise [code]) then pick [r]"#,
    );
    assert_eq!(rows, vec![vec!["W"], vec!["missing"], vec!["E"]]);
}

/// Numbers look up the way text does; the pairs are values, not text about
/// values.
#[test]
fn look_up_reads_numbers_too() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE TABLE marks (score BIGINT);
         INSERT INTO marks VALUES (1), (2), (9);",
    )
    .expect("the fixture table");
    let (_, rows) = run(
        &conn,
        "marks",
        r#"marks then add [word] as look_up([score], 1, "one", 2, "two", otherwise "many") then pick [word]"#,
    );
    assert_eq!(rows, vec![vec!["one"], vec!["two"], vec!["many"]]);
}

/// **A whole number is written as text whole, however the host stored it.**
/// The grammar has one `number` kind, and a bare cast let the storage decide:
/// R's double 7 answered "7.0" where Python's integer answered "7", and
/// `characters` then counted 3 against 1, from one sentence. Run over the
/// three storages a host hands DuckDB for a number.
#[test]
fn to_text_writes_a_whole_number_whole_whatever_it_is_stored_as() {
    for kind in ["DOUBLE", "BIGINT", "INTEGER"] {
        let conn = Connection::open_in_memory().expect("an in-memory database");
        conn.execute_batch(&format!(
            "CREATE TABLE t (n {kind}); INSERT INTO t VALUES (7), (99), (NULL);"
        ))
        .expect("the fixture table");
        let (_, rows) = run(
            &conn,
            "t",
            "t then add [word] as to_text([n]), [digits] as characters(to_text([n])) then pick [word, digits]",
        );
        assert_eq!(
            rows,
            vec![vec!["7", "1"], vec!["99", "2"], vec!["missing", "missing"]],
            "stored as {kind}"
        );
    }

    // A fraction keeps its point, and text that only looks like a number is
    // left exactly as it was: the rule is for numbers, and only numbers.
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch("CREATE TABLE t (n DOUBLE, s VARCHAR); INSERT INTO t VALUES (3.5, '1.0');")
        .expect("the fixture table");
    let (_, rows) = run(&conn, "t", "t then add [a] as to_text([n]), [b] as to_text([s]) then pick [a, b]");
    assert_eq!(rows, vec![vec!["3.5", "1.0"]]);
}

/// **One file is one table**: the query both bindings run to read a CSV, with
/// every option pinned rather than sniffed.
///
/// R's `read.csv` and pandas' `read_csv` made this file into two different
/// tables. This is the one reader both now use, and these are its answers: a
/// repeated header and a blank one get names, `NA` is missing, `None` is text,
/// `T` is truth, a date stays text, and a column named in `text` keeps its
/// leading zero. And a row with a field too many is refused, where one reader
/// made it a row of its own and a sniffer left to itself returned no rows at all.
#[test]
fn a_csv_is_read_with_every_option_pinned() {
    use god_core::backend::sql::read_csv_query;

    let dir = std::env::temp_dir().join(format!("god-read-csv-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a scratch folder");
    let tricky = dir.join("tricky.csv");
    std::fs::write(&tricky, "x,x,,flag,note,when,code\n1,NA,a,T,None,2026-01-02,01\n3,4,b,F,,2026-01-03,02\n")
        .expect("the tricky file");
    let ragged = dir.join("ragged.csv");
    std::fs::write(&ragged, "name,n\nann,5\nfay,6,late\n").expect("the ragged file");

    let conn = Connection::open_in_memory().expect("an in-memory database");
    let sql = read_csv_query(tricky.to_str().unwrap(), &["code".to_string()]);
    let mut stmt = conn.prepare(&format!("DESCRIBE {sql}")).expect("the query describes");
    let described: Vec<(String, String)> = stmt
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .expect("rows")
        .collect::<Result<_, _>>()
        .expect("rows");
    let expected = [
        ("x", "BIGINT"),
        ("x_1", "BIGINT"),
        ("column2", "VARCHAR"),
        ("flag", "BOOLEAN"),
        ("note", "VARCHAR"),
        ("when", "VARCHAR"),
        ("code", "VARCHAR"),
    ];
    assert_eq!(
        described,
        expected.iter().map(|(n, k)| (n.to_string(), k.to_string())).collect::<Vec<_>>()
    );
    let (_, rows) = {
        let table = format!("CREATE TABLE tricky AS {sql}");
        conn.execute_batch(&table).expect("the file reads");
        run(&conn, "tricky", "tricky then pick [x_1, note, code]")
    };
    assert_eq!(rows, vec![vec!["missing", "None", "01"], vec!["4", "missing", "02"]]);

    let refused = conn
        .prepare(&read_csv_query(ragged.to_str().unwrap(), &[]))
        .and_then(|mut s| s.query([]).map(|_| ()));
    assert!(refused.is_err(), "a row with a field too many was read rather than refused");

    std::fs::remove_dir_all(&dir).ok();
}
