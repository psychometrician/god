//! What a query asks of the host that holds the tables: the columns it reads, the rows it gives
//! back as places, and what puts them in order.

use std::collections::HashMap;

use duckdb::types::Value;
use duckdb::Connection;
use god_core::check::Tables;
use god_core::keys::Key;
use god_core::places::{Handed, Host, Order};
use god_core::{compile, compile_for_host, compile_tables, Schema, Type};

fn trips() -> Schema {
    Schema::new([("id", Type::Number), ("zone", Type::Text), ("fare", Type::Number), ("day", Type::Number)])
}

fn others() -> Tables {
    Tables::new([
        ("zones", Schema::new([("zone", Type::Text), ("borough", Type::Text), ("size", Type::Number)])),
        ("more", trips()),
    ])
}

fn host(any_order: bool) -> Host {
    let own = |table: &str, columns: &[&str]| (table.to_string(), columns.iter().map(|c| c.to_string()).collect());
    Host { own: vec![own("trips", &["id", "zone", "day"]), own("zones", &["borough"]), own("more", &["id"])], any_order, ..Host::default() }
}

fn written(sentence: &str, host: &Host) -> (String, Handed) {
    let done = compile_for_host(sentence, &trips(), &others(), "sql", Some(host)).unwrap_or_else(|d| panic!("refused: {sentence}\n{}", d.message));
    (done.text, done.handed.expect("a host was described"))
}

/// How many of the columns the query answers with are places, which are its first.
fn places_answered(text: &str, handed: &Handed) -> usize {
    let first = text.lines().next().unwrap_or_default();
    let answered = |name: &str| first.contains(&format!("\"{name}\""));
    let count = handed.numbered.iter().filter(|(_, name)| answered(name)).count();
    if handed.columns.is_some() { count } else { 0 }
}

/// Each column of the answer and where the host finds it, or `whole`. Every column of `trips` but
/// `fare` is offered, and the `borough` of a zone.
fn told(sentence: &str) -> String {
    let (text, handed) = written(sentence, &host(false));
    let Some(columns) = &handed.columns else { return "whole".into() };
    assert!(places_answered(&text, &handed) > 0, "{text}");
    let said = |(name, own): &(String, Option<god_core::carried::Origin>)| match own {
        Some(own) => format!("{name} <- {}.{}", own.table, own.column),
        None => format!("{name} made"),
    };
    columns.iter().map(said).collect::<Vec<_>>().join("; ")
}

#[test]
fn an_answer_made_of_the_tables_own_rows_is_said_as_places() {
    for step in ["keep where [fare] > 1", "sort [fare] descending", "take 3", "drop_missing [zone]", "sort [id] then take 2 by [zone]", "keep where matching(zones, by [zone])"] {
        assert_eq!(told(&format!("trips then {step}")), "id <- trips.id; zone <- trips.zone; fare made; day <- trips.day", "{step}");
    }
    assert_eq!(told("trips then pick [zone]"), "zone <- trips.zone");
    assert_eq!(told("trips then pick all_but [id]"), "zone <- trips.zone; fare made; day <- trips.day");
    assert_eq!(told("trips then rename [place] as [zone] then pick [place]"), "place <- trips.zone");
    assert_eq!(told("trips then pick [zone] then add [zone] as upper([zone]), [was] as [zone]"), "zone made; was <- trips.zone");
}

/// A column of a kind the grammar has no word for is one the host may be unable to hand over, so it
/// is told where the query only names it.
#[test]
fn a_column_no_step_looks_into_is_only_named() {
    let table = Schema::new([("id", Type::Number), ("tags", Type::Unknown), ("zone", Type::Text)]);
    let all = |table: &str| (table.to_string(), ["id", "tags", "zone"].map(String::from).to_vec());
    let host = Host { own: vec![all("t"), all("more")], any_order: true, ..Host::default() };
    let others = Tables::new([("more", table.clone()), ("extra", Schema::new([("id", Type::Number), ("notes", Type::Unknown)]))]);
    let named = |sentence: &str| {
        let done = compile_for_host(sentence, &table, &others, "sql", Some(&host)).unwrap_or_else(|d| panic!("refused: {sentence}\n{}", d.message));
        let handed = done.handed.expect("a host was described");
        assert!(handed.read.iter().any(|(_, columns)| columns.contains(&"tags".to_string())), "{sentence}");
        handed.named.into_iter().map(|own| format!("{}.{}", own.table, own.column)).collect::<Vec<_>>().join(" ")
    };
    for sentence in [
        "t then pick [id, tags]",
        "t then rename [labels] as [tags]",
        "t then add [again] as [tags] then pick [id, again]",
        "t then sort [id] then take 1 by [zone] then pick [tags]",
        "t then keep where [id] > 1 then pick [tags, zone]",
        // It is no column of the answer.
        "t then pick [id, tags] then take 3 then pick [id]",
    ] {
        assert_eq!(named(sentence), "t.tags", "{sentence}");
    }
    for sentence in [
        "t then keep where [tags] is missing then pick [id, tags]",
        "t then add [none] as [tags] is missing then pick [id, tags, none]",
        "t then drop_missing then pick [id, tags]",
        "t then pick [id, tags] then drop_duplicates",
        "t then summarize [n] as row_count() by [tags]",
        "t then add_rows more then pick [id, tags]",
        "t then lengthen [id] as name [what], value [much]",
    ] {
        assert_eq!(named(sentence), "", "{sentence}");
    }
    // One that the host cannot give back is held by the query, so its values are read.
    assert_eq!(named("t then pick [id, tags] then join extra by [id]"), "t.tags");
}

/// A table joined on gives its own rows back too, and the query need not read what it is given.
#[test]
fn a_joined_tables_rows_are_places_in_it() {
    let sentence = "trips then pick [zone] then join zones by [zone]";
    assert_eq!(told(sentence), "zone <- trips.zone; borough <- zones.borough; size made");
    let (_, handed) = written(sentence, &host(false));
    assert_eq!(handed.numbered, [("trips".to_string(), "__god_from".to_string()), ("zones".to_string(), "__god_from_1".to_string())]);
    assert_eq!(handed.read, [("trips".to_string(), vec!["zone".to_string()]), ("zones".to_string(), vec!["zone".to_string(), "size".to_string()])]);
    // Joined twice, its places would come twice, so there the query holds what came of it.
    assert_eq!(told("trips then join zones by [zone] then rename [b] as [borough], [s] as [size] then join zones by [zone] then pick [id, b, borough]"), "id <- trips.id; b made; borough made");
    // Through steps that name every column they hand on.
    assert_eq!(
        told("trips then join zones by [zone] then fill_missing [size] as 0 then rename [part] as [borough] then add [size] as [size] + 1 then pick [part, size]"),
        "part <- zones.borough; size made"
    );
}

#[test]
fn an_answer_of_other_rows_is_answered_whole() {
    for step in [
        "summarize [n] as row_count() by [zone]",
        "drop_duplicates",
        "add_rows more",
        "join zones by [zone] unmatched \"both\"",
        "add_combinations [id, zone]",
        "widen name [zone], value total([fare]) by [id] giving [a, b]",
        // Nothing of the table is left to give back, and the rows are where they were.
        "pick [fare]",
    ] {
        assert_eq!(told(&format!("trips then {step}")), "whole", "{step}");
    }
    // A table joined to itself brings its places twice, and the host has one number for each row of it.
    let itself = Tables::new([("trips", trips())]);
    let done = compile_for_host("trips then pick [id] then join trips by [id]", &trips(), &itself, "sql", Some(&host(true))).expect("legal");
    let handed = done.handed.expect("handed");
    assert_eq!((handed.columns, handed.numbered, handed.order), (None, vec![("trips".to_string(), "__god_from".to_string())], Some(Order::Query)));
}

/// **A table that comes in twice is numbered once**, and the query tells its places apart by a name for
/// each time: airports by the code a flight left from, and by the one it went to.
#[test]
fn a_table_that_comes_in_twice_is_numbered_once() {
    let twice = "trips then sort [fare] then join zones by [zone] then rename [b] as [borough], [s] as [size] then join zones by [zone]";
    let (text, handed) = written(twice, &host(true));
    let number = |table: &str, name: &str| (table.to_string(), name.to_string());
    assert_eq!(handed.numbered, [number("trips", "__god_from"), number("zones", "__god_from_1")]);
    assert_eq!(handed.order, Some(Order::Query));
    assert!(text.contains(r#""zones".* EXCLUDE ("zone", "__god_from_1"), "zones"."__god_from_1" AS "__god_from_2" FROM"#), "{text}");
    assert_eq!(text.matches("ORDER BY").count(), 1, "said once, at the end: {text}");
    // Rows added twice, and a table's own rows once more.
    for steps in ["add_rows more then add_rows more then sort [day]", "add_rows trips then sort [day]"] {
        let (text, handed) = written(&format!("trips then {steps}"), &host(true));
        assert_eq!(handed.order, Some(Order::Query), "{steps}");
        assert!(text.contains(" AS \"__god_from_"), "{text}");
    }
}

/// Every column the query says or answers with is handed over, and no other.
#[test]
fn only_what_the_query_reads_is_handed_over() {
    let read = |sentence: &str| {
        let (_, handed) = written(sentence, &host(false));
        handed.read.iter().map(|(table, columns)| format!("{table}: {}", columns.join(", "))).collect::<Vec<_>>().join("; ")
    };
    assert_eq!(read("trips then summarize [t] as total([fare]) by [zone]"), "trips: zone, fare");
    assert_eq!(read("trips then keep where [day] > 1 then pick [id]"), "trips: id, day");
    assert_eq!(read("trips then keep where [day] > 1"), "trips: fare, day");
    assert_eq!(read("trips then drop_duplicates"), "trips: id, zone, fare, day");
    assert_eq!(read("trips then add_rows more"), "trips: id, zone, fare, day; more: id, zone, fare, day");
    assert_eq!(read("trips then keep where matching(zones, by [zone]) then summarize [n] as row_count()"), "trips: zone; zones: zone");
    // Rows are counted by a column, and the first that is not text is the least to hand over.
    assert_eq!(read("trips then summarize [n] as row_count()"), "trips: id");
    // A name inside a text is no column, and a quotation mark in either ends neither.
    assert_eq!(read("trips then keep where [id] > 0 then add [x] as \"a zone isn't\" then summarize [n] as unique_count([x])"), "trips: id");
    let odd = Schema::new([("a\"b", Type::Number), ("c'd", Type::Text), ("e", Type::Text)]);
    let done = compile_for_host("t then summarize [n] as total([a\"b]) by [c'd]", &odd, &Tables::empty(), "sql", Some(&Host::default())).expect("legal");
    assert_eq!(done.handed.expect("handed").read, [("t".to_string(), vec!["a\"b".to_string(), "c'd".to_string()])]);
}

/// A reader's own column of the name is left alone.
#[test]
fn the_column_of_places_is_named_afresh() {
    let schema = Schema::new([("__god_from", Type::Number), ("x", Type::Number)]);
    let host = Host { own: vec![("t".into(), vec!["__god_from".into()])], ..Host::default() };
    let done = compile_for_host("t then add [y] as [x] * 2", &schema, &Tables::empty(), "sql", Some(&host)).expect("legal");
    let handed = done.handed.expect("handed");
    assert_ne!(handed.numbered[0].1, "__god_from");
    let own = handed.columns.expect("places")[0].1.clone().expect("the reader's own");
    assert_eq!((own.table.as_str(), own.column.as_str()), ("t", "__god_from"));
}

/// The tables a host holds, each with its rows numbered and the first with 4 rows to a fare. Beside
/// each column of text stands the number of its text, in the order of the letters.
fn tables(conn: &Connection, rows: usize) {
    conn.execute_batch(&format!(
        "CREATE MACRO word(n) AS (['b', '', 'é', '10', 'Z', '9', 'a'])[(n + 1)::INTEGER];
         CREATE MACRO numbered(said) AS CASE WHEN said IS NOT NULL THEN (dense_rank() OVER (ORDER BY said NULLS LAST))::SMALLINT END;
         CREATE TABLE held_trips AS SELECT *, numbered(zone) AS \"number of zone\" FROM (SELECT i AS id, CASE WHEN i % 11 = 3 THEN NULL ELSE word(hash(i) % 7) END AS zone,
                CASE WHEN i % 13 = 5 THEN NULL ELSE (hash(i + 1) % ({rows} / 4))::DOUBLE END AS fare, (hash(i + 2) % 3)::INTEGER AS day,
                i::INTEGER AS place FROM range({rows}) t(i)) ORDER BY place;
         CREATE TABLE held_zones AS SELECT *, numbered(zone) AS \"number of zone\", numbered(borough) AS \"number of borough\"
                FROM (SELECT word(i % 5) AS zone, 'b' || i AS borough, i::DOUBLE AS size, i::INTEGER AS place FROM range(9) t(i)) ORDER BY place;
         CREATE TABLE held_more AS SELECT * FROM held_trips LIMIT 9;"
    ))
    .expect("tables");
}

/// How a table goes to the engine.
#[derive(Clone, Copy, PartialEq)]
enum Goes {
    /// Every column, which is what the right answer is made from.
    Whole,
    /// The columns the query says it reads.
    Read,
    /// Those, with each column of text whose letters it never reads as the number of its text.
    Numbered,
}

/// Hand the tables over, and where the query wants them the numbers of the rows, under the names it
/// gave.
fn hand_over(conn: &Connection, handed: &Handed, goes: Goes) {
    for (table, columns) in &handed.read {
        let numbers = handed.numbered.iter().filter(|(numbered, _)| numbered == table).map(|(_, name)| format!("place AS \"{name}\""));
        let is_key = |column: &str| goes == Goes::Numbered && handed.keys.iter().any(|key| key.origin.table == *table && key.origin.column == column);
        let said = |column: &String| if is_key(column) { format!("\"number of {column}\" AS \"{column}\"") } else { format!("\"{column}\"") };
        let whole = if table == "trips" { trips().names() } else { others().get(table).expect("a table").names() };
        let columns: Vec<String> = if goes == Goes::Whole { &whole } else { columns }.iter().map(said).chain(numbers).collect();
        conn.execute_batch(&format!("CREATE OR REPLACE TEMP VIEW {table} AS SELECT {} FROM held_{table}", columns.join(", "))).expect("a view");
    }
}

/// What the numbers of a column stand for.
fn texts(conn: &Connection, table: &str, column: &str) -> HashMap<i64, String> {
    conn.prepare(&format!("SELECT DISTINCT \"number of {column}\", \"{column}\" FROM held_{table} WHERE \"{column}\" IS NOT NULL"))
        .expect("a query")
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .expect("rows")
        .map(|row| row.expect("a row"))
        .collect()
}

/// The rows of an answer, each as one text, in the order the host puts them in: that of the places,
/// the first table's and then those of the tables joined on. Or what stopped it, where a value of
/// the table did.
fn rows(conn: &Connection, sentence: &str, host: &Host, goes: Goes) -> (Vec<String>, Option<Order>) {
    let (text, handed) = written(sentence, host);
    hand_over(conn, &handed, goes);
    let said: Vec<(String, HashMap<i64, String>)> =
        handed.said.iter().filter(|_| goes == Goes::Numbered).map(|(name, own)| (name.clone(), texts(conn, &own.table, &own.column))).collect();
    let places = places_answered(&text, &handed);
    let mut asked = conn.prepare(&format!("SELECT * FROM (\n{text}\n)")).unwrap_or_else(|e| panic!("{e}\n{sentence}\n{text}"));
    let mut found: Vec<(Vec<i64>, String)> = Vec::new();
    let mut answer = match asked.query([]) {
        Ok(answer) => answer,
        Err(stopped) if stopped.to_string().contains("illegal: ") => return (vec![stopped.to_string()], handed.order),
        Err(e) => panic!("{e}\n{sentence}\n{text}"),
    };
    while let Some(row) = answer.next().expect("a row") {
        let width = row.as_ref().column_count();
        // The number of a text is read back as the text.
        let value = |at: usize| {
            let held = row.get_ref(at).expect("a value").to_owned();
            let name = row.as_ref().column_name(at).expect("a name");
            match (said.iter().find(|(column, _)| column == name), &held) {
                (Some((_, texts)), Value::SmallInt(number)) => Value::Text(texts[&i64::from(*number)].clone()),
                (Some(_), held) if *held != Value::Null => panic!("{name} came back as {held:?}\n{sentence}\n{text}"),
                _ => held,
            }
        };
        let said: Vec<String> = (places..width).map(|at| format!("{:?}", value(at))).collect();
        let place = (0..places).map(|at| row.get::<_, Option<i64>>(at).expect("a place").unwrap_or(i64::MAX)).collect();
        found.push((place, said.join(" ")));
    }
    if handed.order == Some(Order::Place) {
        found.sort_by(|a, b| a.0.cmp(&b.0));
    }
    // The partner's place is not always asked for, so only the first is compared.
    (found.into_iter().map(|(place, row)| format!("{} {row}", place.first().copied().unwrap_or(0))).collect(), handed.order)
}

/// Sentences of one to five of these steps, as many as the grammar accepts of those tried.
/// `GOD_TRIED` tries more of them, and `GOD_SEED` others.
fn made_up() -> Vec<String> {
    const STEPS: &[&str] = &[
        "keep where [fare] > 20",
        "keep where matching(zones, by [zone])",
        "keep where not matching(zones, by [zone])",
        "add [twice] as [fare] * 2",
        "add [usual] as average([fare]) by [zone]",
        "add [share] as [fare] / total([fare])",
        "add [fare] as [fare] + largest([day]) by [zone]",
        "sort [fare] descending",
        "sort [day]",
        "sort [zone], [day] descending missing first",
        "sort [id]",
        "take 7",
        "take_last 5",
        "take 1 by [zone]",
        "take 2 by [zone]",
        "take_last 2 by [zone, day]",
        "take 3 with ties",
        "take 1 by [zone] with ties",
        "take_last 1 by [day] with ties",
        "add [running] as running_total([fare]) by [zone]",
        "add [before] as previous([fare]), [nth] as row_number() by [day]",
        "add [placed] as rank([fare]) by [zone]",
        "add [recent] as rolling(average([fare]), 3)",
        "pick [zone, fare, day]",
        "pick all_but [id]",
        "rename [price] as [fare]",
        "rename [fare] as [price]",
        "drop_missing [zone]",
        "fill_missing [zone] as \"none\"",
        "fill_missing [fare] as 0",
        "join zones by [zone]",
        "join zones by [zone] unmatched \"none\"",
        "join zones by [zone] unmatched \"both\"",
        "join zones by [zone] then add [borough] as [borough] then rename [b] as [borough], [z] as [size]",
        "add_rows more",
        "add_combinations [zone, day]",
        "drop_duplicates",
        "summarize [n] as row_count(), [fare] as total([fare]) by [zone]",
        "summarize [fare] as first([fare]), [end] as last([id]) by [zone]",
        "summarize [fare] as first([fare]), [zone] as last([zone]), [n] as row_count()",
        "add [index] as [fare] / first([fare]), [end] as last([id])",
        "add [placed] as rank([fare]), [fare] as [fare] - last([fare])",
        "summarize [zone] as join_rows([zone], \",\") by [day]",
        "summarize [n] as unique_count([zone])",
        "lengthen [fare, day] as name [what], value [fare]",
        "widen name [day], value total([fare]) by [zone] giving [0, 1, 2]",
        "widen name [day], value first([fare]) by [zone] giving [0, 1, 2]",
    ];
    // A fixed sequence, so that a failure can be looked at again.
    let given = |name: &str| std::env::var(name).ok().and_then(|held| held.parse::<u64>().ok());
    let mut state = given("GOD_SEED").unwrap_or(20261226);
    let tried = given("GOD_TRIED").unwrap_or(4000);
    let mut next = |below: usize| {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((state >> 33) as usize) % below
    };
    let mut sentences: Vec<String> = STEPS.iter().map(|step| format!("trips then {step}")).collect();
    for _ in 0..tried {
        let steps: Vec<&str> = (0..2 + next(4)).map(|_| STEPS[next(STEPS.len())]).collect();
        sentences.push(format!("trips then {}", steps.join(" then ")));
    }
    sentences.retain(|sentence| compile(sentence, &trips(), "sql").is_ok() || compile_for_host(sentence, &trips(), &others(), "sql", None).is_ok());
    let unheard: Vec<&&str> = STEPS.iter().filter(|step| !sentences.iter().any(|sentence| sentence.contains(*step))).collect();
    assert!(unheard.is_empty(), "no sentence was accepted with {unheard:?}");
    sentences
}

/// Sentences of one step from each of these lists, in this order, as many as the grammar accepts: a
/// table made of groups, another table's rows, a `sort` and a step that reads what it said. Put
/// together at random, four such steps hardly ever stand in a row.
fn built() -> Vec<String> {
    const SHAPES: &[&str] = &[
        "",
        "summarize [n] as row_count(), [fare] as total([fare]), [id] as smallest([id]) by [zone, day]",
        "pick [zone, day] then drop_duplicates then add [fare] as [day] * 2, [id] as [day] + 1",
        "add [trip] as [id] then lengthen [fare, id] as name [what], value [fare]",
        "widen name [day], value total([fare]) by [zone, id] giving [0, 1, 2] then rename [day] as \"0\", [fare] as \"1\"",
    ];
    const OTHERS: &[&str] = &[
        "",
        "join zones by [zone]",
        "join zones by [zone] unmatched \"none\"",
        "join zones by [zone] unmatched \"both\"",
        "add_rows more",
        "add_combinations [zone, day]",
        "keep where not matching(zones, by [zone])",
    ];
    const SORTS: &[&str] = &["", "sort [fare] descending", "sort [day] missing first"];
    const READS: &[&str] = &[
        "take 3",
        "take_last 4",
        "take 1 by [day]",
        "take 2 by [zone]",
        "take_last 1 by [day]",
        "take 2 by [day] with ties",
        "summarize [f] as first([fare]), [l] as last([zone]) by [day]",
        "summarize [all] as join_rows([zone], \",\") by [day]",
        "add [before] as previous([fare]) by [zone]",
        "add [nth] as row_number() by [day]",
        "add [all] as total([fare]) by [day]",
        "add [placed] as rank([fare]) by [day]",
    ];
    let mut sentences = Vec::new();
    for shape in SHAPES {
        for other in OTHERS {
            for sort in SORTS {
                for read in READS {
                    let steps: Vec<&str> = ["trips", shape, other, sort, read].into_iter().filter(|step| !step.is_empty()).collect();
                    sentences.push(steps.join(" then "));
                }
            }
        }
    }
    sentences.retain(|sentence| compile_for_host(sentence, &trips(), &others(), "sql", None).is_ok());
    sentences
}

/// **Rows that arrive in any order give the answer they give in their own**, wherever the query says
/// so, and it says so of most sentences.
///
/// DuckDB may give up the order it met the rows in only where the host puts the answer in order. In
/// 2.0.1 it then gives up a query's own order with it, for an answer of more than one block, 2,048
/// rows. So some of these are longer than that.
#[test]
fn rows_may_arrive_in_any_order() {
    for (count, one_of) in [(400, 1), (9_000, 12)] {
        let stands = Connection::open_in_memory().expect("an in-memory database");
        tables(&stands, count);
        stands.execute_batch("SET threads = 1").expect("one thread");
        let mixed = Connection::open_in_memory().expect("an in-memory database");
        tables(&mixed, count);
        mixed
            .execute_batch(
                "SET threads = 4;
                 CREATE TABLE t AS SELECT * FROM held_trips ORDER BY hash(id + 7); DROP TABLE held_trips; ALTER TABLE t RENAME TO held_trips;",
            )
            .expect("the rows mixed");

        let (mut asked, mut by_place, mut by_query, mut long) = (0, 0, 0, 0);
        for sentence in made_up().into_iter().chain(built()).step_by(one_of) {
            asked += 1;
            let order = written(&sentence, &host(true)).1.order;
            match order {
                None => continue,
                Some(Order::Place) => by_place += 1,
                Some(Order::Query) => by_query += 1,
            }
            mixed.execute_batch(&format!("SET preserve_insertion_order = {}", order == Some(Order::Query))).expect("a setting");
            let (answer, _) = rows(&mixed, &sentence, &host(true), Goes::Read);
            let (expected, _) = rows(&stands, &sentence, &host(false), Goes::Whole);
            let first = answer.iter().zip(&expected).position(|(a, b)| a != b);
            assert!(answer == expected, "{sentence}\n{}\n{} rows and {}, first apart at {first:?}", written(&sentence, &host(true)).0, answer.len(), expected.len());
            long += usize::from(answer.len() > 2_048);
        }
        assert!(asked > 1_400 / one_of && by_place > 60 / one_of && by_query > 900 / one_of, "{asked} sentences, {by_place} put in order by place, {by_query} by the query");
        assert!(one_of == 1 || long > 30, "{long} answers of more than one block");
    }
}

/// Whether a word of the sentence reads the order of the rows. Where nothing settles that order it is
/// the engine's own, and so is what the word answers.
fn reads_an_order(sentence: &str) -> bool {
    ["take", "first(", "last(", "join_rows", "previous", "row_number", "running_total", "rolling"].iter().any(|word| sentence.contains(word))
}

/// **A text column whose letters a sentence never reads may arrive as numbers in their order**, and
/// the answer is the same, where it says which of its columns hold them.
#[test]
fn a_key_may_arrive_as_numbers() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    tables(&conn, 400);
    conn.execute_batch("SET threads = 1").expect("one thread");
    let (mut asked, mut coded) = (0, 0);
    for sentence in made_up() {
        asked += 1;
        let handed = written(&sentence, &host(true)).1;
        if handed.keys.is_empty() || (handed.order.is_none() && reads_an_order(&sentence)) {
            continue;
        }
        coded += 1;
        let (mut answer, mut expected) = (rows(&conn, &sentence, &host(true), Goes::Numbered).0, rows(&conn, &sentence, &host(true), Goes::Whole).0);
        if handed.order.is_none() {
            answer.sort();
            expected.sort();
        }
        let first = answer.iter().zip(&expected).position(|(a, b)| a != b);
        assert!(answer == expected, "{sentence}\n{}\n{} rows and {}, first apart at {first:?}", written(&sentence, &host(true)).0, answer.len(), expected.len());
    }
    assert!(coded > 150, "{asked} sentences, {coded} with a key");
}

/// Which columns those are, and which of them put every row in order.
#[test]
fn what_is_a_key_is_said() {
    let mut schema = trips();
    schema.columns.extend([("kind".to_string(), Type::Text), ("note".to_string(), Type::Text)]);
    let keys = |steps: &str| {
        let done = compile_for_host(&format!("trips then {steps}"), &schema, &others(), "sql", Some(&Host::default())).unwrap_or_else(|d| panic!("refused: {steps}\n{}", d.message));
        let said = |key: &Key| format!("{}.{}{}", key.origin.table, key.origin.column, if key.rows { " of rows" } else { "" });
        done.handed.expect("a host was described").keys.iter().map(said).collect::<Vec<_>>().join(", ")
    };
    // Alike or not, and which comes first, is all a group, a `sort` and a count of values ask.
    assert_eq!(keys("summarize [n] as row_count() by [zone]"), "trips.zone");
    assert_eq!(keys("summarize [n] as unique_count([kind]) by [zone]"), "trips.zone, trips.kind");
    assert_eq!(keys("sort [zone] then pick [zone, id]"), "trips.zone of rows");
    assert_eq!(keys("pick [zone] then rename [area] as [zone] then drop_missing [area] then sort [area]"), "trips.zone of rows");
    assert_eq!(keys("pick [zone, kind] then drop_duplicates"), "trips.zone, trips.kind");
    assert_eq!(keys("sort [id] then take 2 by [zone] then pick [zone]"), "trips.zone");
    // Of rows that a `take` follows only a few are put in order.
    assert_eq!(keys("sort [zone] then take 5 then pick [zone]"), "trips.zone");
    assert_eq!(keys("sort [zone] then take 1 by [kind] then pick [zone, kind]"), "trips.zone, trips.kind");
    // A window goes through every row of its group in order, and an average of it does not.
    assert_eq!(keys("sort [id] then add [b] as previous([fare]) by [zone] then pick [b]"), "trips.zone of rows");
    assert_eq!(keys("add [r] as rank([kind]) by [zone] then pick [r]"), "trips.zone of rows, trips.kind of rows");
    assert_eq!(keys("add [a] as average([fare]) by [zone] then pick [a]"), "trips.zone");
    assert_eq!(keys("sort [zone] then summarize [n] as row_count() by [zone]"), "trips.zone");
    assert_eq!(keys("pick [zone, kind, id] then widen name [kind], value total([id]) by [zone]"), "trips.zone");
    // The letters are read by a value, a question, a join and what makes text of several columns.
    for steps in [
        "keep where [zone] is \"a\" then summarize [n] as row_count() by [zone]",
        "add [area] as upper([zone]) then summarize [n] as row_count() by [zone]",
        "summarize [z] as smallest([zone]), [l] as last([kind])",
        "summarize [z] as unique_count(lower([zone]))",
        "pick [zone] then join zones by [zone] then pick [size]",
        "keep where matching(zones, by [zone]) then pick [zone]",
        "pick [zone] then fill_missing [zone] as \"none\" then summarize [n] as row_count() by [zone]",
        "pick [zone, kind] then add_combinations [zone, kind]",
        "pick [zone, kind, id] then lengthen [zone, kind] as name [what], value [much]",
        "pick [zone, id, day] then widen name [zone], value total([id]) by [day]",
    ] {
        assert_eq!(keys(steps), "", "{steps}");
    }
    assert_eq!(keys("pick [id, zone] then join zones by [zone] then summarize [n] as row_count() by [borough]"), "zones.borough");
    // A name an `add` wrote over is another column.
    assert_eq!(keys("pick [zone, kind] then add [zone] as lower([kind]) then sort [zone] then pick [zone]"), "trips.zone");
    assert_eq!(keys("pick [zone] then add [was] as [zone], [zone] as \"x\" then sort [was]"), "trips.zone of rows");
    // The columns of the answer that hold it, but for one the host gives back itself.
    let said = |steps: &str, own: Vec<(String, Vec<String>)>| {
        let host = Host { own, any_order: true, ..Host::default() };
        let done = compile_for_host(&format!("trips then {steps}"), &schema, &others(), "sql", Some(&host)).expect("legal");
        done.handed.expect("handed").said.iter().map(|(name, own)| format!("{name}: {}.{}", own.table, own.column)).collect::<Vec<_>>().join(", ")
    };
    assert_eq!(said("summarize [n] as row_count() by [zone] then rename [area] as [zone] then add [again] as [area]", vec![]), "area: trips.zone, again: trips.zone");
    assert_eq!(said("sort [zone] then pick [zone, kind]", vec![("trips".into(), vec!["zone".into()])]), "kind: trips.kind");
    assert_eq!(said("pick [zone, id] then summarize [n] as row_count(), [z] as smallest([zone]) by [zone]", vec![]), "");
    // The columns a group is made of beside it, which can make many groups.
    let beside = |steps: &str| {
        let done = compile_for_host(&format!("trips then {steps}"), &schema, &others(), "sql", Some(&Host::default())).expect("legal");
        done.handed.expect("handed").keys.iter().map(|key| format!("{}: {}", key.origin.column, key.beside.join(" "))).collect::<Vec<_>>().join(", ")
    };
    assert_eq!(beside("add [m] as [fare] * 2 then summarize [t] as total([fare]) by [zone, id, m] then summarize [n] as row_count() by [zone, id]"), "zone: id");
    assert_eq!(beside("pick [zone, day, kind] then drop_duplicates"), "zone: day kind, kind: zone day");
    assert_eq!(beside("sort [zone] then pick [zone, id]"), "zone: ");
    // The rows of two tables would be numbered by two lists.
    let more = Tables::new([("more", trips())]);
    let done = compile_for_host("trips then add_rows more then sort [zone]", &trips(), &more, "sql", Some(&Host::default())).expect("legal");
    assert_eq!(done.handed.expect("handed").keys, []);
}

/// Which rows a `take` takes with no `sort`, and where the rows of two tables stand, are what the
/// arrival decides.
#[test]
fn what_the_arrival_decides_is_said() {
    let order = |steps: &str| written(&format!("trips then {steps}"), &host(true)).1.order;
    for steps in [
        "take 5",
        "keep where [fare] > 1 then take 5 then summarize [n] as row_count() by [zone]",
        "add_rows more",
        "sort [id] then add_rows more then keep where [fare] > 1",
    ] {
        assert_eq!(order(steps), None, "{steps}");
    }
    for steps in ["keep where [fare] > 1", "add [m] as [fare] * 2 then pick [m]", "join zones by [zone]", "add [usual] as average([fare]) by [zone]"] {
        assert_eq!(order(steps), Some(Order::Place), "{steps}");
        let text = written(&format!("trips then {steps}"), &host(true)).0;
        assert!(!text.contains("ORDER BY"), "the host counts, so the query need not sort: {text}");
    }
    for steps in [
        "sort [fare]",
        "sort [id] then sort [zone] missing first",
        "sort [fare] then take 5",
        "summarize [n] as row_count()",
        "add_rows more then summarize [n] as row_count() by [day]",
        "add_rows more then sort [day]",
        "add_rows more then add_rows trips then sort [day]",
        "join zones by [zone] then rename [b] as [borough], [s] as [size] then join zones by [zone]",
        "add_rows more then add [usual] as average([fare]) by [zone]",
        "join zones by [zone] unmatched \"both\"",
        "sort [id] then join zones by [zone] unmatched \"both\" then sort [day] then take_last 2 by [zone]",
        "add_combinations [zone, day]",
        "add_combinations [zone, day] then take 5",
        "sort [id] then pick [zone] then join zones by [zone]",
        "sort [id] then pick [zone] then sort [zone]",
        "sort [day] then take 2 by [zone]",
        "sort [day] then join zones by [zone]",
        "sort [fare] descending then take 2 by [zone] then sort [zone]",
        "summarize [n] as row_count() by [zone] then sort [n]",
        "summarize [n] as row_count() by [zone] then join zones by [zone]",
        "summarize [n] as row_count() by [zone] then join zones by [zone] then sort [n]",
    ] {
        assert_eq!(order(steps), Some(Order::Query), "{steps}");
    }
}

/// **A row stays where the first table has it until a sentence sorts**, whichever step moved the
/// rows: a window, a question asked of another table, or a join.
#[test]
fn rows_stay_in_their_places() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE TABLE trips AS SELECT i AS id, (hash(i) % 400)::VARCHAR AS zone, i % 90 AS fare, i % 5 AS day, i::INTEGER AS __god_from FROM range(60000) t(i);
         CREATE TABLE zones AS SELECT (hash(i) % 400)::VARCHAR AS zone, 'b' AS borough, 1 AS size, min(i)::INTEGER AS __god_from_1 FROM range(150000) t(i) GROUP BY ALL;",
    )
    .expect("tables");
    for steps in [
        "add [usual] as average([fare]) by [zone]",
        "pick [fare] then add [share] as [fare] / total([fare])",
        "keep where matching(zones, by [zone])",
        "join zones by [zone]",
        "join zones by [zone] unmatched \"none\" then keep where [fare] > 3 then add [m] as [fare] * 2",
        "join zones by [zone] then add [usual] as average([fare]) by [borough]",
        "add [usual] as average([fare]) by [zone] then add [more] as total([fare]) by [day]",
    ] {
        let sentence = format!("trips then {steps} then add [at] as [fare]");
        let text = written(&sentence, &host(false)).0;
        assert_eq!(text.matches("\"__god_from\" NULLS LAST").count(), 1, "said once, by the last step that moves them: {text}");
        if written(&sentence, &host(false)).1.columns.is_none() {
            continue;
        }
        let mut asked = conn.prepare(&text).expect("a query");
        let places: Vec<i64> = asked.query_map([], |row| row.get(0)).expect("rows").map(|r| r.expect("a place")).collect();
        assert!(places.len() > 1000 && places.windows(2).all(|w| w[0] <= w[1]), "out of place: {steps}\n{text}");
    }
}

/// **Rows that tie on every key of a `sort` stay as the table has them**, on every run.
#[test]
fn rows_that_tie_stay_in_their_places() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    tables(&conn, 40_000);
    // The least fares of each day, worked out by hand: a sort that keeps ties in place.
    let mut held: Vec<(i64, i64, Option<f64>)> = conn
        .prepare("SELECT place, day, fare FROM held_trips ORDER BY place")
        .expect("a query")
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .expect("rows")
        .map(|row| row.expect("a row"))
        .collect();
    let key = |fare: Option<f64>| fare.unwrap_or(f64::INFINITY);
    held.sort_by(|a, b| key(a.2).total_cmp(&key(b.2)));
    let taken = |count: usize, last: bool| {
        let mut seen = [0usize; 3];
        let mut keep: Vec<i64> = Vec::new();
        let mut take = |row: &(i64, i64, Option<f64>)| {
            seen[row.1 as usize] += 1;
            if seen[row.1 as usize] <= count {
                keep.push(row.0);
            }
        };
        if last { held.iter().rev().for_each(&mut take) } else { held.iter().for_each(&mut take) }
        held.iter().map(|row| row.0).filter(|place| keep.contains(place)).collect::<Vec<i64>>()
    };
    let places = |steps: &str| -> Vec<i64> {
        let (text, handed) = written(&format!("trips then {steps}"), &host(true));
        hand_over(&conn, &handed, Goes::Numbered);
        conn.prepare(&text).expect("a query").query_map([], |row| row.get(0)).expect("rows").map(|r| r.expect("a place")).collect()
    };
    assert_eq!(places("sort [fare]"), held.iter().map(|row| row.0).collect::<Vec<_>>());
    assert_eq!(places("sort [fare] then take 50"), held.iter().take(50).map(|row| row.0).collect::<Vec<_>>());
    assert_eq!(places("sort [fare] then take_last 50"), held.iter().skip(40_000 - 50).map(|row| row.0).collect::<Vec<_>>());
    // A later `sort` leaves them as an earlier one did, whose column has another name by then.
    let mut again = held.clone();
    again.sort_by(|a, b| b.1.cmp(&a.1));
    let again: Vec<i64> = again.iter().map(|row| row.0).collect();
    assert_eq!(places("sort [fare] then rename [price] as [fare] then sort [day] descending"), again);
    assert_eq!(places("sort [fare] then sort [day] descending then add [n] as row_number()"), again);
    // And where the two put missing values at different ends.
    let missing_first = |row: &(i64, i64, Option<f64>)| row.2.unwrap_or(f64::NEG_INFINITY);
    let mut mixed = held.clone();
    mixed.sort_by(|a, b| (b.1, missing_first(a)).partial_cmp(&(a.1, missing_first(b))).expect("numbers").then(a.0.cmp(&b.0)));
    let mixed: Vec<i64> = mixed.iter().map(|row| row.0).collect();
    assert_eq!(places("sort [fare] missing first then sort [day] descending"), mixed);
    // Found by going through each group once, and past a thousand of each by a window.
    for count in [1, 2, 7, 1000, 1001] {
        assert_eq!(places(&format!("sort [fare] then take {count} by [day]")), taken(count, false), "{count}");
        assert_eq!(places(&format!("sort [fare] then take_last {count} by [day]")), taken(count, true), "{count}");
        let text = written(&format!("trips then sort [fare] then take {count} by [day]"), &host(true)).0;
        assert_eq!(text.contains("arg_min("), count <= 1000, "{text}");
    }
}

/// **A `join` keeps the order its rows were in**, that of the table or of a `sort`, and the rows it
/// makes of one stand as the other table has them. DuckDB alone gives them back in pieces.
#[test]
fn a_join_keeps_the_order_of_its_rows() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "SET threads = 4;
         CREATE TABLE trips AS SELECT i AS id, (hash(i) % 50)::VARCHAR AS zone, (hash(i + 1) % 900)::DOUBLE AS fare, i % 5 AS day, i::INTEGER AS __god_from FROM range(300000) t(i);
         CREATE TABLE zones AS SELECT (i % 40)::VARCHAR AS zone, 'b' || i AS borough, i AS size, i::INTEGER AS __god_from_1 FROM range(120) t(i);",
    )
    .expect("tables");
    let whole = |steps: &str| -> Vec<(f64, i64, Option<i64>)> {
        let sentence = format!("trips then {steps} then add [at] as [fare], [there] as [size] then pick [at, id, there]");
        let host = Host::default();
        conn.prepare(&written(&sentence, &host).0)
            .expect("a query")
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .expect("rows")
            .map(|row| row.expect("a row"))
            .collect()
    };
    let absent = |there: Option<i64>| there.unwrap_or(i64::MAX);
    let placed = whole("join zones by [zone]");
    assert!(placed.len() > 600_000);
    assert!(placed.windows(2).all(|w| (w[0].1, absent(w[0].2)) < (w[1].1, absent(w[1].2))), "as the two tables have them");
    let sorted = whole("sort [fare] descending then join zones by [zone]");
    assert!(sorted.windows(2).all(|w| (-w[0].0, w[0].1, absent(w[0].2)) < (-w[1].0, w[1].1, absent(w[1].2))), "as the sort left them");
}

/// The rows of a query written by hand, each as [`rows`] writes one.
fn by_hand(conn: &Connection, query: &str) -> Vec<String> {
    let mut asked = conn.prepare(query).unwrap_or_else(|e| panic!("{e}\n{query}"));
    let mut answer = asked.query([]).unwrap_or_else(|e| panic!("{e}\n{query}"));
    let mut found = Vec::new();
    while let Some(row) = answer.next().expect("a row") {
        let width = row.as_ref().column_count();
        found.push((0..width).map(|at| format!("{:?}", row.get_ref(at).expect("a value").to_owned())).collect::<Vec<_>>().join(" "));
    }
    found
}

/// The rows of a sentence in the order the host leaves them, with nothing of its own given back.
fn whole_rows(conn: &Connection, sentence: &str) -> Vec<String> {
    let host = Host { any_order: true, ..Host::default() };
    let (found, _) = rows(conn, sentence, &host, Goes::Read);
    found.into_iter().map(|row| row.split_once(' ').map_or(String::new(), |(_, said)| said.to_string())).collect()
}

/// **A step that adds rows leaves those it was handed where they stood, and puts its own behind
/// them**: the other table's as that has them, and combinations the smallest first. So does every
/// step after it that moves the rows. Each answer is held to a query that says its whole order.
#[test]
fn rows_that_a_step_adds_stand_behind_the_others() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    tables(&conn, 9_000);
    conn.execute_batch(
        "SET threads = 4;
         CREATE TABLE t AS SELECT * FROM held_trips ORDER BY hash(id + 7); DROP TABLE held_trips; ALTER TABLE t RENAME TO held_trips;
         CREATE TABLE z AS SELECT zone, borough, size, place, \"number of zone\", \"number of borough\" FROM held_zones
             UNION ALL SELECT 'zone ' || i, 'b' || i, i, 9 + i, 0, 0 FROM range(5000) r(i); DROP TABLE held_zones; ALTER TABLE z RENAME TO held_zones;",
    )
    .expect("the rows mixed");
    // The two tables' rows, with the half each is in and where it stands there.
    let joined = "SELECT t.id, coalesce(t.zone, z.zone) AS zone, t.fare, t.day, z.borough, z.size, t.place AS p, z.place AS q FROM held_trips t FULL JOIN held_zones z ON t.zone = z.zone";
    let added = "SELECT id, zone, fare, day, 0 AS half, place FROM held_trips UNION ALL SELECT id, zone, fare, day, 1, place FROM held_more";
    let few = "SELECT id, zone, fare, day, place FROM held_trips WHERE id < 15";
    let made = format!("SELECT NULL::BIGINT AS id, zone, NULL::DOUBLE AS fare, day, 1 AS half, NULL AS place FROM (SELECT DISTINCT zone FROM ({few}) WHERE zone IS NOT NULL) CROSS JOIN (SELECT DISTINCT day FROM ({few})) WHERE (zone, day) NOT IN (SELECT (zone, day) FROM ({few}) WHERE zone IS NOT NULL)");
    let crossed = format!("SELECT id, zone, fare, day, 0 AS half, place FROM ({few}) UNION ALL {made}");
    for (steps, query) in [
        ("join zones by [zone] unmatched \"both\"", format!("SELECT * EXCLUDE (p, q) FROM ({joined}) ORDER BY p NULLS LAST, q NULLS LAST")),
        (
            "join zones by [zone] unmatched \"both\" then add [all] as total([fare]) by [day]",
            format!("SELECT * EXCLUDE (p, q), sum(fare) OVER (PARTITION BY day) FROM ({joined}) ORDER BY p NULLS LAST, q NULLS LAST"),
        ),
        (
            "sort [fare] descending missing first then join zones by [zone] unmatched \"both\" then add [all] as total([size]) by [day]",
            format!("SELECT * EXCLUDE (p, q), sum(size) OVER (PARTITION BY day) FROM ({joined}) ORDER BY p IS NULL, fare DESC NULLS FIRST, p NULLS LAST, q NULLS LAST"),
        ),
        (
            "join zones by [zone] unmatched \"both\" then sort [day] then take 3 by [zone]",
            format!("SELECT * EXCLUDE (p, q) FROM ({joined}) QUALIFY row_number() OVER (PARTITION BY zone ORDER BY day NULLS LAST, p NULLS LAST, q NULLS LAST) <= 3 ORDER BY day NULLS LAST, p NULLS LAST, q NULLS LAST"),
        ),
        ("join zones by [zone] unmatched \"both\" then drop_missing", format!("SELECT * EXCLUDE (p, q) FROM ({joined}) WHERE id IS NOT NULL AND zone IS NOT NULL AND fare IS NOT NULL AND day IS NOT NULL AND borough IS NOT NULL ORDER BY p, q")),
        ("add_rows more then add [all] as total([fare]) by [zone]", format!("SELECT * EXCLUDE (half, place), sum(fare) OVER (PARTITION BY zone) FROM ({added}) ORDER BY half, place")),
        (
            "sort [fare] then add_rows more then keep where matching(zones, by [zone])",
            format!("SELECT * EXCLUDE (half, place) FROM ({added}) WHERE zone IN (SELECT zone FROM held_zones) ORDER BY half, CASE half WHEN 0 THEN fare END NULLS LAST, place"),
        ),
        ("add_rows more then sort [day]", format!("SELECT * EXCLUDE (half, place) FROM ({added}) ORDER BY day, half, place")),
        ("keep where [id] < 15 then add_combinations [zone, day]", format!("SELECT * EXCLUDE (half, place) FROM ({crossed}) ORDER BY half, place, zone, day")),
        (
            "keep where [id] < 15 then sort [fare] then add_combinations [zone, day] then add [n] as row_count() by [zone]",
            format!("SELECT * EXCLUDE (half, place), count(*) OVER (PARTITION BY zone) FROM ({crossed}) ORDER BY half, CASE half WHEN 0 THEN fare END NULLS LAST, place, zone, day"),
        ),
        (
            "summarize [n] as row_count() by [zone] then join zones by [zone] unmatched \"both\" then add [all] as total([n])",
            "SELECT coalesce(g.zone, z.zone), n, borough, size, sum(n) OVER () FROM (SELECT zone, count(*) AS n FROM held_trips GROUP BY zone) g FULL JOIN held_zones z ON g.zone = z.zone ORDER BY n IS NULL, g.zone NULLS LAST, z.place NULLS LAST".to_string(),
        ),
        (
            "join zones by [zone] unmatched \"both\" then pick [id, zone, fare, day] then add_rows more then sort [day] descending",
            format!("SELECT * EXCLUDE (half, p, q) FROM (SELECT id, zone, fare, day, 0 AS half, p, q FROM ({joined}) UNION ALL SELECT id, zone, fare, day, 1, place, NULL FROM held_more) ORDER BY day DESC NULLS LAST, half, p NULLS LAST, q NULLS LAST"),
        ),
    ] {
        let sentence = format!("trips then {steps}");
        let (found, wanted) = (whole_rows(&conn, &sentence), by_hand(&conn, &query));
        let first = found.iter().zip(&wanted).position(|(a, b)| a != b);
        assert!(found == wanted, "{sentence}\n{} rows and {}, first apart at {first:?}: {:?} and {:?}\n{}", found.len(), wanted.len(), first.map(|at| &found[at]), first.map(|at| &wanted[at]), written(&sentence, &Host { any_order: true, ..Host::default() }).0);
    }
}

/// **A `sort` holds past the step that takes its column away**: the rows are numbered there, where a
/// later step has to say again where they stood. Each answer is held to a query that says its whole
/// order, with the columns that are gone.
#[test]
fn an_order_outlives_the_column_it_is_said_by() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    tables(&conn, 9_000);
    conn.execute_batch(
        "SET threads = 4;
         CREATE TABLE t AS SELECT * FROM held_trips ORDER BY hash(id + 7); DROP TABLE held_trips; ALTER TABLE t RENAME TO held_trips;
         CREATE TABLE z AS SELECT * FROM held_zones UNION ALL SELECT 'zone ' || i, 'b' || i, i, 9 + i, 0, 0 FROM range(50000) r(i);
         DROP TABLE held_zones; ALTER TABLE z RENAME TO held_zones;",
    )
    .expect("the rows mixed");
    let beside = "held_trips t LEFT JOIN held_zones z ON t.zone = z.zone";
    for (steps, query) in [
        ("sort [fare] then pick [id, zone] then join zones by [zone]", format!("SELECT id, t.zone, borough, size FROM {beside} ORDER BY fare NULLS LAST, t.place, z.place NULLS LAST")),
        ("sort [fare] descending then pick all_but [fare] then join zones by [zone]", format!("SELECT id, t.zone, day, borough, size FROM {beside} ORDER BY fare DESC NULLS LAST, t.place, z.place NULLS LAST")),
        (
            "sort [fare] then pick [id, zone] then join zones by [zone] unmatched \"both\"",
            "SELECT id, coalesce(t.zone, z.zone), borough, size FROM held_trips t FULL JOIN held_zones z ON t.zone = z.zone ORDER BY t.place IS NULL, fare NULLS LAST, t.place, z.place NULLS LAST".to_string(),
        ),
        ("sort [fare] then pick [id, day] then sort [day] descending", "SELECT id, day FROM held_trips ORDER BY day DESC, fare NULLS LAST, place".to_string()),
        ("sort [day] then add [day] as [day] * -1 then sort [zone] missing first", "SELECT id, zone, fare, day * -1 FROM held_trips ORDER BY zone NULLS FIRST, day, place".to_string()),
        ("sort [zone] then fill_missing [zone] as \"none\" then sort [day]", "SELECT id, coalesce(zone, 'none'), fare, day FROM held_trips ORDER BY day, zone NULLS LAST, place".to_string()),
        (
            "sort [fare] then pick [id, zone, day] then add [n] as row_count() by [zone] then sort [day]",
            "SELECT id, zone, day, count(*) OVER (PARTITION BY zone) FROM held_trips ORDER BY day, fare NULLS LAST, place".to_string(),
        ),
        (
            "sort [fare] then add [fare] as [fare] / total([fare]) by [day] then join zones by [zone]",
            format!("SELECT id, t.zone, f, day, borough, size FROM (SELECT *, fare / sum(fare) OVER (PARTITION BY day) AS f FROM held_trips) t LEFT JOIN held_zones z ON t.zone = z.zone ORDER BY fare NULLS LAST, t.place, z.place NULLS LAST"),
        ),
        (
            "summarize [n] as row_count() by [zone, day] then pick [zone, n] then join zones by [zone]",
            "SELECT g.zone, n, borough, size FROM (SELECT zone, day, count(*) AS n FROM held_trips GROUP BY ALL) g LEFT JOIN held_zones z ON g.zone = z.zone ORDER BY g.zone NULLS LAST, day, z.place NULLS LAST".to_string(),
        ),
        // The last `sort`'s own column goes first, and the one that settles its ties after it.
        (
            "sort [fare] then sort [day] descending then add [day] as 2 - [day] then pick [id, zone] then add [n] as row_count() by [zone]",
            "SELECT id, zone, count(*) OVER (PARTITION BY zone) FROM held_trips ORDER BY day DESC, fare NULLS LAST, place".to_string(),
        ),
        (
            "sort [fare] then sort [day] then fill_missing [day] as 9 then add [fare] as [fare] * 2 then keep where [id] > 5 then keep where matching(zones, by [zone])",
            "SELECT id, zone, fare * 2, day FROM held_trips WHERE id > 5 AND zone IN (SELECT zone FROM held_zones) ORDER BY day, fare NULLS LAST, place".to_string(),
        ),
        // Two sorts, and the column of each goes.
        (
            "sort [fare] then pick [id, zone, day] then sort [day] then pick [id, zone] then join zones by [zone]",
            format!("SELECT id, t.zone, borough, size FROM {beside} ORDER BY day, fare NULLS LAST, t.place, z.place NULLS LAST"),
        ),
        (
            "sort [fare] then pick [id, zone, day] then add_rows other then sort [day] then take 4 by [zone]",
            "SELECT id, zone, day FROM (SELECT id, zone, day, 0 AS half, fare, place FROM held_trips UNION ALL SELECT id, zone, day, 1, 0, place FROM held_more)
             QUALIFY row_number() OVER (PARTITION BY zone ORDER BY day, half, fare NULLS LAST, place) <= 4 ORDER BY day, half, fare NULLS LAST, place".to_string(),
        ),
    ] {
        // A table with the columns the first `pick` leaves.
        let sentence = format!("trips then {steps}").replace("add_rows other", "add_rows less");
        let others = Tables::new([
            ("zones", Schema::new([("zone", Type::Text), ("borough", Type::Text), ("size", Type::Number)])),
            ("less", Schema::new([("id", Type::Number), ("zone", Type::Text), ("day", Type::Number)])),
        ]);
        let host = Host { any_order: true, ..Host::default() };
        let done = compile_for_host(&sentence, &trips(), &others, "sql", Some(&host)).unwrap_or_else(|d| panic!("refused: {sentence}\n{}", d.message));
        let handed = done.handed.expect("handed");
        assert_ne!(handed.order, None, "{sentence}");
        for (table, columns) in &handed.read {
            let held = if table == "less" { "more" } else { table };
            let numbers = handed.numbered.iter().filter(|(numbered, _)| numbered == table).map(|(_, name)| format!("place AS \"{name}\""));
            let columns: Vec<String> = columns.iter().map(|column| format!("\"{column}\"")).chain(numbers).collect();
            conn.execute_batch(&format!("CREATE OR REPLACE TEMP VIEW {table} AS SELECT {} FROM held_{held}", columns.join(", "))).expect("a view");
        }
        let mut found = by_hand(&conn, &done.text);
        let wanted = by_hand(&conn, &query);
        // Rows the host puts in order itself come with their places first.
        assert_eq!(handed.order, Some(Order::Query), "{sentence}");
        found.truncate(wanted.len() + 1);
        let first = found.iter().zip(&wanted).position(|(a, b)| a != b);
        assert!(found == wanted, "{sentence}\n{} rows and {}, first apart at {first:?}: {:?} and {:?}\n{}", found.len(), wanted.len(), first.map(|at| &found[at]), first.map(|at| &wanted[at]), done.text);
    }
}

/// **A `take` takes the rows that stood first, whatever a later step makes of them.** A step before it
/// has moved the rows, a question asked of a longer table or a value of a whole group, and a group or a
/// reshape behind it needs no order of its own. Each answer is held to a query that takes them by their
/// places. A table handed over as it stands, and the two largest a third of a million rows.
#[test]
fn a_take_before_a_group_takes_the_rows_that_stood_first() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    let there = "zone IN (SELECT zone FROM held_zones)";
    let summed = |rows: &str| format!("SELECT sum(id) FROM ({rows})");
    for (rows, steps, query) in [
        (300, "keep where matching(zones, by [zone]) then take 5 then summarize [t] as total([id])", summed(&format!("SELECT * FROM held_trips WHERE {there} ORDER BY place LIMIT 5"))),
        (300, "keep where not matching(zones, by [zone]) then take 5 then summarize [t] as total([id])", summed(&format!("SELECT * FROM held_trips WHERE ({there}) IS NOT TRUE ORDER BY place LIMIT 5"))),
        (
            300,
            "keep where matching(zones, by [zone]) then take 5 then drop_duplicates",
            format!("SELECT id, zone, fare, day FROM (SELECT * FROM held_trips WHERE {there} ORDER BY place LIMIT 5) ORDER BY id"),
        ),
        (
            300,
            "keep where matching(zones, by [zone]) then take 5 then pick [id, day] then lengthen [day] as name [what], value [n] then pick [id]",
            format!("SELECT id FROM (SELECT * FROM held_trips WHERE {there} ORDER BY place LIMIT 5) ORDER BY id"),
        ),
        (300_000, "add [share] as [fare] / total([fare]) then take 5 then summarize [t] as total([id])", summed("SELECT * FROM held_trips ORDER BY place LIMIT 5")),
        (300_000, "add [m] as average([fare]) by [zone, day] then take 900 then summarize [t] as total([id])", summed("SELECT * FROM held_trips ORDER BY place LIMIT 900")),
    ] {
        conn.execute_batch("DROP TABLE IF EXISTS held_trips CASCADE; DROP TABLE IF EXISTS held_zones CASCADE; DROP TABLE IF EXISTS held_more CASCADE; DROP MACRO IF EXISTS word; DROP MACRO IF EXISTS numbered; SET threads = 4")
            .expect("nothing there");
        tables(&conn, rows);
        conn.execute_batch("INSERT INTO held_zones BY NAME SELECT 'zone ' || i AS zone, 'none' AS borough, i AS size, 9 + i AS place FROM range(5000) r(i)").expect("more zones");
        let sentence = format!("trips then {steps}");
        for _ in 0..3 {
            assert_eq!(whole_rows(&conn, &sentence), by_hand(&conn, &query), "{sentence}\n{}", written(&sentence, &Host { any_order: true, ..Host::default() }).0);
        }
    }
}

/// A sentence with every order in it said whole: each `sort` by all the columns there are, and one
/// before a `take`, or a `first` or `last` of all the rows, that has none. Two rows that still tie are
/// the same row twice, so what the sentence answers no longer depends on which of two comes first.
/// `None` where the grammar then refuses it.
fn every_order_said(sentence: &str) -> Option<String> {
    let mut steps = sentence.split(" then ");
    let mut said = steps.next()?.to_string();
    let columns = |so_far: &str| god_core::columns_after(&format!("{so_far} then keep where 1 is 1"), &trips(), &others()).ok();
    for step in steps {
        let sorted = said.rsplit(" then ").next().is_some_and(|last| last.starts_with("sort "));
        if let Some(keys) = step.strip_prefix("sort ") {
            let (keys, first) = keys.strip_suffix(" missing first").map_or((keys, ""), |keys| (keys, " missing first"));
            let rest: Vec<String> = columns(&said)?.iter().map(|c| format!("[{c}]")).filter(|c| !keys.contains(c.as_str())).collect();
            said += &format!(" then sort {}{first}", std::iter::once(keys.to_string()).chain(rest).collect::<Vec<_>>().join(", "));
            continue;
        }
        let end = (step.contains("first(") || step.contains("last(")) && !step.contains(" by ");
        if (end || step.strip_prefix("take ").is_some_and(|count| count.parse::<u32>().is_ok())) && !sorted {
            let all: Vec<String> = columns(&said)?.iter().map(|c| format!("[{c}]")).collect();
            said += &format!(" then sort {}", all.join(", "));
        }
        said += &format!(" then {step}");
    }
    compile_for_host(&said, &trips(), &others(), "sql", None).is_ok().then_some(said)
}

/// **A host's query answers with the rows that a database's does.** It has ways of its own to get
/// there, a group taken by its places, a group's answer joined back, a `sort` left out, and two
/// queries with the same fault in them agree.
#[test]
fn a_hosts_query_answers_as_a_databases_does() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    tables(&conn, 400);
    let mut compared = 0;
    for sentence in made_up().iter().chain(&built()).filter_map(|sentence| every_order_said(sentence)) {
        let mut found = whole_rows(&conn, &sentence);
        let plain = compile_for_host(&sentence, &trips(), &others(), "sql", None).expect("legal").text;
        if found.iter().any(|row| row.contains("illegal: ")) {
            continue;
        }
        conn.execute_batch(
            "CREATE OR REPLACE TEMP VIEW trips AS SELECT id, zone, fare, day FROM held_trips;
             CREATE OR REPLACE TEMP VIEW zones AS SELECT zone, borough, size FROM held_zones;
             CREATE OR REPLACE TEMP VIEW more AS SELECT id, zone, fare, day FROM held_more;",
        )
        .expect("views");
        let mut wanted = by_hand(&conn, &plain);
        found.sort();
        wanted.sort();
        let first = found.iter().zip(&wanted).position(|(a, b)| a != b);
        assert!(found == wanted, "{sentence}\n{} rows and {}, first apart at {first:?}\n{}\n\n{plain}", found.len(), wanted.len(), written(&sentence, &Host { any_order: true, ..Host::default() }).0);
        compared += 1;
    }
    assert!(compared > 1_200, "{compared} sentences");
}

/// A table as its rows, and what the grammar's steps do to them, a row at a time. **There is no query
/// in it**, so it says where a row stands without asking one: of rows that tie, the one that stood
/// first, and behind them all a row that a step added.
#[derive(Clone)]
struct Plain {
    columns: Vec<&'static str>,
    rows: Vec<Vec<Value>>,
    /// What the last `sort` went by.
    keys: Vec<(&'static str, bool)>,
    missing_first: bool,
}

/// Of two values that are there, which is the smaller.
fn compared(a: &Value, b: &Value) -> std::cmp::Ordering {
    let number = |held: &Value| match held {
        Value::Int(n) => f64::from(*n),
        Value::BigInt(n) => *n as f64,
        Value::Double(n) => *n,
        other => panic!("{other:?} is no number"),
    };
    match (a, b) {
        (Value::Text(a), Value::Text(b)) => a.cmp(b),
        _ => number(a).total_cmp(&number(b)),
    }
}

fn different(values: impl Iterator<Item = Value>) -> Vec<Value> {
    let mut found: Vec<Value> = Vec::new();
    values.for_each(|value| if value != Value::Null && !found.contains(&value) { found.push(value) });
    found.sort_by(compared);
    found
}

impl Plain {
    /// The columns of a table that a host holds, its rows as they stand.
    fn held(conn: &Connection, table: &str, columns: &[&'static str]) -> Plain {
        let mut asked = conn.prepare(&format!("SELECT {} FROM held_{table} ORDER BY place", columns.join(", "))).expect("a query");
        let mut answer = asked.query([]).expect("rows");
        let mut rows = Vec::new();
        while let Some(row) = answer.next().expect("a row") {
            rows.push((0..columns.len()).map(|at| row.get_ref(at).expect("a value").to_owned()).collect());
        }
        Plain { columns: columns.to_vec(), rows, keys: Vec::new(), missing_first: false }
    }

    fn at(&self, column: &str) -> usize {
        self.columns.iter().position(|held| *held == column).unwrap_or_else(|| panic!("no {column} among {:?}", self.columns))
    }

    /// The values a row has in these columns.
    fn of(&self, row: &[Value], columns: &[&str]) -> Vec<Value> {
        columns.iter().map(|column| row[self.at(column)].clone()).collect()
    }

    fn by_keys(&self, a: &[Value], b: &[Value]) -> std::cmp::Ordering {
        use std::cmp::Ordering::{Equal, Greater, Less};
        let (missing, there) = if self.missing_first { (Less, Greater) } else { (Greater, Less) };
        self.keys.iter().fold(Equal, |so_far, (column, down)| {
            so_far.then_with(|| match (&a[self.at(column)], &b[self.at(column)]) {
                (Value::Null, Value::Null) => Equal,
                (Value::Null, _) => missing,
                (_, Value::Null) => there,
                (a, b) if *down => compared(b, a),
                (a, b) => compared(a, b),
            })
        })
    }

    /// Rows that tie stay as they stood, which is what Rust's own sort promises.
    fn sort(&mut self, keys: &[(&'static str, bool)], missing_first: bool) {
        (self.keys, self.missing_first) = (keys.to_vec(), missing_first);
        let mut rows = std::mem::take(&mut self.rows);
        rows.sort_by(|a, b| self.by_keys(a, b));
        self.rows = rows;
    }

    fn sort_by_all(&mut self) {
        let keys: Vec<(&'static str, bool)> = self.columns.iter().map(|column| (*column, false)).collect();
        self.sort(&keys, false);
    }

    /// Each row with every partner it has, as the other table has them, and with `both` the rows of
    /// that table that are nobody's partner.
    fn join(&mut self, other: &Plain, key: &str, unmatched: &str) {
        let more: Vec<&'static str> = other.columns.iter().filter(|column| **column != key).copied().collect();
        let (mine, theirs) = (self.at(key), other.at(key));
        let mut taken = vec![false; other.rows.len()];
        let mut rows = Vec::new();
        for row in &self.rows {
            let partners: Vec<usize> = (0..other.rows.len()).filter(|i| row[mine] != Value::Null && other.rows[*i][theirs] == row[mine]).collect();
            for i in &partners {
                taken[*i] = true;
                rows.push(row.iter().cloned().chain(other.of(&other.rows[*i], &more)).collect());
            }
            if partners.is_empty() && unmatched != "none" {
                rows.push(row.iter().cloned().chain(more.iter().map(|_| Value::Null)).collect());
            }
        }
        for (_, row) in taken.iter().zip(&other.rows).filter(|(taken, _)| unmatched == "both" && !**taken) {
            let own = |column: &&'static str| if *column == key { row[theirs].clone() } else { Value::Null };
            rows.push(self.columns.iter().map(own).chain(other.of(row, &more)).collect());
        }
        self.columns.extend(more);
        self.rows = rows;
    }

    /// The combinations of what two columns hold that no row has, the smallest first.
    fn add_combinations(&mut self, first: &str, second: &str) {
        let held = |column: &str| different(self.rows.iter().map(|row| row[self.at(column)].clone()));
        let mut added = Vec::new();
        for a in held(first) {
            for b in held(second) {
                if !self.rows.iter().any(|row| row[self.at(first)] == a && row[self.at(second)] == b) {
                    let own = |column: &&'static str| if *column == first { a.clone() } else if *column == second { b.clone() } else { Value::Null };
                    added.push(self.columns.iter().map(own).collect());
                }
            }
        }
        self.rows.extend(added);
    }

    /// The rows of each group, by number.
    fn groups(&self, by: &[&str]) -> Vec<Vec<usize>> {
        let mut found: Vec<(Vec<Value>, Vec<usize>)> = Vec::new();
        for (i, row) in self.rows.iter().enumerate() {
            let group = self.of(row, by);
            match found.iter_mut().find(|(held, _)| *held == group) {
                Some((_, rows)) => rows.push(i),
                None => found.push((group, vec![i])),
            }
        }
        found.into_iter().map(|(_, rows)| rows).collect()
    }

    fn keep_rows(&mut self, keeps: impl Fn(&Plain, usize) -> bool) {
        let kept: Vec<Vec<Value>> = (0..self.rows.len()).filter(|i| keeps(self, *i)).map(|i| self.rows[i].clone()).collect();
        self.rows = kept;
    }

    fn take(&mut self, count: usize, by: &[&str], last: bool, ties: bool) {
        let mut kept = vec![false; self.rows.len()];
        for group in self.groups(by) {
            for (at, i) in group.iter().enumerate() {
                let ahead = |j: &&usize| {
                    let way = self.by_keys(&self.rows[**j], &self.rows[*i]);
                    if last { way.is_gt() } else { way.is_lt() }
                };
                let before = if ties { group.iter().filter(ahead).count() } else if last { group.len() - 1 - at } else { at };
                kept[*i] = before < count;
            }
        }
        self.keep_rows(|_, i| kept[i]);
    }

    /// Give a column its values, where it stands or after the others.
    fn add(&mut self, name: &'static str, values: Vec<Value>) {
        match self.columns.iter().position(|held| *held == name) {
            Some(at) => self.rows.iter_mut().zip(values).for_each(|(row, value)| row[at] = value),
            None => {
                self.rows.iter_mut().zip(values).for_each(|(row, value)| row.push(value));
                self.columns.push(name);
            }
        }
    }

    /// A value for each row out of its group: the rows of the group, and which of them this is.
    fn beside(&self, by: &[&str], value: impl Fn(&[usize], usize) -> Value) -> Vec<Value> {
        let mut values = vec![Value::Null; self.rows.len()];
        for group in self.groups(by) {
            group.iter().enumerate().for_each(|(at, i)| values[*i] = value(&group, at));
        }
        values
    }

    fn each(&self, column: &str, value: impl Fn(&Value) -> Value) -> Vec<Value> {
        self.rows.iter().map(|row| value(&row[self.at(column)])).collect()
    }

    /// A row for each group, in the order of the columns that make it, missing last.
    fn summarize(&mut self, by: &[&'static str], values: &[(&'static str, &'static str, &'static str)]) {
        let mut groups = self.groups(by);
        // A table with no rows is one group where no `by` is said.
        if by.is_empty() && groups.is_empty() {
            groups.push(Vec::new());
        }
        let made = groups.iter().map(|group| {
            let value = |(_, word, of): &(&str, &str, &str)| match *word {
                "row_count" => Value::BigInt(group.len() as i64),
                "first" | "last" if group.is_empty() => Value::Null,
                "first" => self.rows[group[0]][self.at(of)].clone(),
                "last" => self.rows[group[group.len() - 1]][self.at(of)].clone(),
                "largest" => different(group.iter().map(|i| self.rows[*i][self.at(of)].clone())).pop().unwrap_or(Value::Null),
                other => panic!("{other}"),
            };
            let own = if by.is_empty() { Vec::new() } else { self.of(&self.rows[group[0]], by) };
            own.into_iter().chain(values.iter().map(value)).collect()
        });
        self.rows = made.collect();
        self.columns = by.iter().copied().chain(values.iter().map(|(name, _, _)| *name)).collect();
        let keys: Vec<(&'static str, bool)> = by.iter().map(|column| (*column, false)).collect();
        self.sort(&keys, false);
    }

    fn pick(&mut self, columns: &[&'static str]) {
        self.rows = self.rows.iter().map(|row| self.of(row, columns)).collect();
        self.columns = columns.to_vec();
    }

    fn said(&self) -> Vec<String> {
        self.rows.iter().map(|row| row.iter().map(|value| format!("{value:?}")).collect::<Vec<_>>().join(" ")).collect()
    }
}

/// A step, which can say itself in the text form and do itself to a [`Plain`] table.
#[derive(Clone, Copy)]
enum Does {
    Sort(&'static [(&'static str, bool)], bool),
    AddRows,
    /// Its own rows once more, and a join to them.
    Doubled,
    JoinItself,
    Join(&'static str),
    Combinations,
    /// How many, of which groups, from the end, with ties.
    Take(usize, &'static [&'static str], bool, bool),
    Previous(&'static [&'static str]),
    Nth(&'static [&'static str]),
    Of(&'static [&'static str]),
    /// What stands in the first and in the last of all the rows, beside each of them.
    Ends,
    Matching(bool),
    Past(&'static str, i32),
    Pick(&'static [&'static str]),
    Fill,
    Upper,
    Turn,
    Rename(&'static str, &'static str),
    DropMissing,
    DropDuplicates,
    Lengthen,
    Summarize(&'static [&'static str], &'static [(&'static str, &'static str, &'static str)]),
}

impl Does {
    fn said(&self) -> String {
        let listed = |columns: &[&str]| columns.iter().map(|column| format!("[{column}]")).collect::<Vec<_>>().join(", ");
        let by = |columns: &[&str]| if columns.is_empty() { String::new() } else { format!(" by {}", if columns.len() == 1 { listed(columns) } else { format!("[{}]", columns.join(", ")) }) };
        match self {
            Does::Sort(keys, missing_first) => {
                let keys: Vec<String> = keys.iter().map(|(column, down)| format!("[{column}]{}", if *down { " descending" } else { "" })).collect();
                format!("sort {}{}", keys.join(", "), if *missing_first { " missing first" } else { "" })
            }
            Does::AddRows => "add_rows more".into(),
            Does::Doubled => "add_rows trips".into(),
            Does::JoinItself => "join trips by [id]".into(),
            Does::Lengthen => "lengthen [fare, day] as name [what], value [n]".into(),
            Does::Join("this") => "join zones by [zone]".into(),
            Does::Join(unmatched) => format!("join zones by [zone] unmatched \"{unmatched}\""),
            Does::Combinations => "add_combinations [zone, day]".into(),
            Does::Take(count, groups, last, ties) => format!("take{} {count}{}{}", if *last { "_last" } else { "" }, by(groups), if *ties { " with ties" } else { "" }),
            Does::Previous(groups) => format!("add [before] as previous([id]){}", by(groups)),
            Does::Nth(groups) => format!("add [nth] as row_number(){}", by(groups)),
            Does::Of(groups) => format!("add [of] as row_count(){}", by(groups)),
            Does::Ends => "add [opens] as first([id]), [ends] as last([id])".into(),
            Does::Matching(wanted) => format!("keep where {}matching(zones, by [zone])", if *wanted { "" } else { "not " }),
            Does::Past(column, number) => format!("keep where [{column}] > {number}"),
            Does::Pick(columns) => format!("pick [{}]", columns.join(", ")),
            Does::Fill => "fill_missing [zone] as \"none\"".into(),
            Does::Upper => "add [zone] as upper([zone])".into(),
            Does::Turn => "add [day] as 2 - [day]".into(),
            Does::Rename(new, old) => format!("rename [{new}] as [{old}]"),
            Does::DropMissing => "drop_missing [zone]".into(),
            Does::DropDuplicates => "drop_duplicates".into(),
            Does::Summarize(groups, values) => {
                let values: Vec<String> = values.iter().map(|(name, word, of)| format!("[{name}] as {word}({})", if of.is_empty() { String::new() } else { format!("[{of}]") })).collect();
                format!("summarize {}{}", values.join(", "), by(groups))
            }
        }
    }

    fn done(&self, t: &mut Plain, [whole, zones, more]: [&Plain; 3]) {
        match self {
            Does::Doubled => t.rows.extend(whole.rows.iter().map(|row| whole.of(row, &t.columns))),
            Does::JoinItself => t.join(whole, "id", "this"),
            Does::Lengthen => {
                let kept: Vec<&'static str> = t.columns.iter().filter(|column| !["fare", "day"].contains(column)).copied().collect();
                let each = |row: &Vec<Value>| ["fare", "day"].map(|what| t.of(row, &kept).into_iter().chain([Value::Text(what.into()), row[t.at(what)].clone()]).collect::<Vec<Value>>());
                t.rows = t.rows.iter().flat_map(each).collect();
                t.columns = kept.into_iter().chain(["what", "n"]).collect();
                t.sort_by_all();
            }
            Does::Sort(keys, missing_first) => t.sort(keys, *missing_first),
            Does::AddRows => t.rows.extend(more.rows.iter().map(|row| more.of(row, &t.columns))),
            Does::Join(unmatched) => t.join(zones, "zone", unmatched),
            Does::Combinations => t.add_combinations("zone", "day"),
            Does::Take(count, by, last, ties) => t.take(*count, by, *last, *ties),
            Does::Previous(by) => {
                let id = t.at("id");
                t.add("before", t.beside(by, |group, at| if at == 0 { Value::Null } else { t.rows[group[at - 1]][id].clone() }));
            }
            Does::Nth(by) => t.add("nth", t.beside(by, |_, at| Value::BigInt(at as i64 + 1))),
            Does::Of(by) => t.add("of", t.beside(by, |group, _| Value::BigInt(group.len() as i64))),
            Does::Ends => {
                let id = t.at("id");
                let (opens, ends) = (t.beside(&[], |group, _| t.rows[group[0]][id].clone()), t.beside(&[], |group, _| t.rows[group[group.len() - 1]][id].clone()));
                t.add("opens", opens);
                t.add("ends", ends);
            }
            Does::Matching(wanted) => t.keep_rows(|t, i| zones.rows.iter().any(|zone| zone[0] == t.rows[i][t.at("zone")]) == *wanted),
            Does::Past(column, number) => t.keep_rows(|t, i| {
                let held = &t.rows[i][t.at(column)];
                *held != Value::Null && compared(held, &Value::Int(*number)).is_gt()
            }),
            Does::Pick(columns) => t.pick(columns),
            Does::Fill => t.add("zone", t.each("zone", |held| if *held == Value::Null { Value::Text("none".into()) } else { held.clone() })),
            Does::Upper => t.add("zone", t.each("zone", |held| if let Value::Text(said) = held { Value::Text(said.to_uppercase()) } else { held.clone() })),
            Does::Turn => t.add("day", t.each("day", |held| if let Value::Int(day) = held { Value::Int(2 - day) } else { held.clone() })),
            Does::Rename(new, old) => {
                let at = t.at(old);
                t.columns[at] = new;
                t.keys.iter_mut().filter(|(column, _)| column == old).for_each(|(column, _)| *column = new);
            }
            Does::DropMissing => t.keep_rows(|t, i| t.rows[i][t.at("zone")] != Value::Null),
            Does::DropDuplicates => {
                let firsts: Vec<usize> = t.groups(&t.columns).iter().map(|group| group[0]).collect();
                t.keep_rows(|_, i| firsts.contains(&i));
                t.sort_by_all();
            }
            Does::Summarize(by, values) => t.summarize(by, values),
        }
    }
}

/// **A row stands where the steps leave it, whatever a query does to find it.** Each sentence is worked
/// out a row at a time beside its query, over rows that arrive in no order: rows that a step adds, a
/// `sort` in which some rows tie, a step that takes away the column an order was said by, and one that
/// reads which row comes first.
#[test]
fn a_row_stands_where_the_steps_leave_it() {
    use Does::*;
    const STEPS: &[Does] = &[
        Sort(&[("zone", false)], false),
        Sort(&[("zone", false)], true),
        Sort(&[("fare", true)], false),
        Sort(&[("fare", false)], true),
        Sort(&[("day", true)], false),
        Sort(&[("day", false), ("zone", true)], true),
        Sort(&[("n", true)], false),
        Sort(&[("n", false)], true),
        AddRows,
        Doubled,
        JoinItself,
        Join("this"),
        Join("none"),
        Join("both"),
        Combinations,
        Take(3, &[], false, false),
        Take(4, &[], true, false),
        Take(2, &["zone"], false, false),
        Take(1, &["day"], false, false),
        Take(1, &["day"], true, false),
        Take(3, &[], false, true),
        Take(1, &["zone"], true, true),
        Previous(&["day"]),
        Previous(&[]),
        Nth(&["zone"]),
        Of(&["day"]),
        Of(&[]),
        Ends,
        Ends,
        Matching(true),
        Matching(false),
        Past("id", 20),
        Past("day", 0),
        Pick(&["id", "day"]),
        Pick(&["id", "zone", "day"]),
        Pick(&["zone", "day"]),
        Pick(&["id"]),
        Lengthen,
        Fill,
        Upper,
        Turn,
        Rename("area", "zone"),
        Rename("zone", "area"),
        DropMissing,
        DropDuplicates,
        Summarize(&["zone", "day"], &[("n", "row_count", ""), ("id", "largest", "id")]),
        Summarize(&["zone"], &[("n", "row_count", ""), ("id", "first", "id"), ("day", "largest", "day")]),
        Summarize(&["day"], &[("id", "last", "id"), ("n", "row_count", "")]),
        Summarize(&[], &[("id", "first", "id"), ("day", "last", "day"), ("n", "row_count", "")]),
        Summarize(&[], &[("id", "last", "id"), ("n", "row_count", "")]),
    ];
    let given = |name: &str| std::env::var(name).ok().and_then(|held| held.parse::<u64>().ok());
    let (seed, tried) = (given("GOD_SEED").unwrap_or(20261227), given("GOD_TRIED").unwrap_or(2_400));
    const HANDS: u64 = 4;
    let search = |hand: u64| {
        let mut state = seed * HANDS + hand;
        let mut next = |below: usize| {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((state >> 33) as usize) % below
        };
        // Rows that arrive as they stand, and in no order at all.
        let (stands, mixed) = (Connection::open_in_memory().expect("a database"), Connection::open_in_memory().expect("a database"));
        for conn in [&stands, &mixed] {
            tables(conn, 60);
        }
        stands.execute_batch("SET threads = 1").expect("one thread");
        mixed
            .execute_batch("SET threads = 2; CREATE TABLE t AS SELECT * FROM held_trips ORDER BY hash(id + 7); DROP TABLE held_trips; ALTER TABLE t RENAME TO held_trips;")
            .expect("the rows mixed");
        // **DuckDB begins with the shorter of two tables**, and where that is the reader's own, its rows come back in
        // another order. So half of the search has other tables that are longer, in zones that no trip has.
        if hand % 2 == 1 {
            for conn in [&stands, &mixed] {
                conn.execute_batch("INSERT INTO held_zones BY NAME SELECT 'zone ' || lpad(i::text, 3, '0') AS zone, 'none' AS borough, i AS size, 100 + i AS place FROM range(120) r(i)")
                    .expect("more zones");
            }
        }
        let own = ["id", "zone", "fare", "day"];
        let (whole, zones, more) = (Plain::held(&stands, "trips", &own), Plain::held(&stands, "zones", &["zone", "borough", "size"]), Plain::held(&stands, "more", &own));
        let legal = |sentence: &str| compile_for_host(sentence, &trips(), &others(), "sql", None).is_ok();
        let same_kind = |said: String| said.replace("BigInt(", "Int(").replace(".0)", ")").replace("Double(", "Int(");
        let (mut heard, mut apart) = (std::collections::BTreeSet::new(), Vec::new());
        for _ in 0..tried / HANDS {
            let (mut sentence, mut t) = ("trips".to_string(), whole.clone());
            for _ in 0..3 + next(4) {
                // One of the steps that can stand here. Of a row that is there twice, nobody can say which
                // of the two has a partner, and a `lengthen` puts such two together.
                // Rows that a `lengthen` leaves alike in every column are the engine's to put in order.
                let told_apart = |step: &Does| {
                    if !matches!(step, Lengthen) {
                        return true;
                    }
                    let mut after = t.clone();
                    step.done(&mut after, [&whole, &zones, &more]);
                    after.groups(&after.columns).len() == after.rows.len()
                };
                let step = (0..40).map(|_| STEPS[next(STEPS.len())]).find(|step| legal(&format!("{sentence} then {}", step.said())) && told_apart(step));
                let Some(step) = step else { break };
                sentence = format!("{sentence} then {}", step.said());
                step.done(&mut t, [&whole, &zones, &more]);
                heard.insert(step.said());
            }
            let ordered = written(&sentence, &Host { any_order: true, ..Host::default() }).1.order.is_some();
            let found: Vec<String> = whole_rows(if ordered { &mixed } else { &stands }, &sentence).into_iter().map(same_kind).collect();
            let wanted: Vec<String> = t.said().into_iter().map(same_kind).collect();
            if found != wanted {
                let at = found.iter().zip(&wanted).position(|(a, b)| a != b);
                apart.push(format!("{sentence}\n  {} rows and {}, first apart at {at:?}: {:?} and {:?}", found.len(), wanted.len(), at.map(|at| &found[at]), at.map(|at| &wanted[at])));
            }
        }
        (heard, apart)
    };
    let found: Vec<(std::collections::BTreeSet<String>, Vec<String>)> = std::thread::scope(|scope| {
        let hands: Vec<_> = (0..HANDS).map(|hand| scope.spawn(move || search(hand))).collect();
        hands.into_iter().map(|hand| hand.join().expect("a hand")).collect()
    });
    let unheard: Vec<String> = STEPS.iter().map(Does::said).filter(|step| !found.iter().any(|(heard, _)| heard.contains(step))).collect();
    assert!(unheard.is_empty(), "no sentence was made with {unheard:?}");
    let mut apart: Vec<String> = found.into_iter().flat_map(|(_, apart)| apart).collect();
    // The shortest sentences say most.
    apart.sort_by_key(|said| said.matches(" then ").count());
    assert!(apart.is_empty(), "{} of {tried} sentences:\n{}", apart.len(), apart.iter().take(20).cloned().collect::<Vec<_>>().join("\n"));
}

/// **With no `sort`, `first` and `last` read the rows where they stand**, whichever step left them there, and
/// not where an engine that reads a table from several places at once meets them. Each answer is held to a
/// query that finds the row by its place, over a table of several blocks whose rows are stored in no order.
#[test]
fn the_first_and_the_last_are_the_rows_that_stand_there() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    tables(&conn, 300_000);
    conn.execute_batch(
        "SET threads = 4;
         CREATE TABLE t AS SELECT * FROM held_trips ORDER BY hash(id + 7); DROP TABLE held_trips; ALTER TABLE t RENAME TO held_trips;",
    )
    .expect("the rows mixed");
    let there = "zone IN (SELECT zone FROM held_zones)";
    // The first and the last `id` of these rows, in this order.
    let ends = |rows: &str, order: &str| {
        format!("SELECT (SELECT id FROM ({rows}) ORDER BY {order} LIMIT 1), (SELECT id FROM ({rows}) ORDER BY {} DESC LIMIT 1)", order.replace(", ", " DESC, "))
    };
    let held = "SELECT * FROM held_trips";
    let grouped = |of: &str| format!("SELECT {of} AS key, sum(day) AS id FROM held_trips GROUP BY ALL");
    for (steps, query) in [
        ("", ends(held, "place")),
        ("keep where [day] > 0 then ", ends("SELECT * FROM held_trips WHERE day > 0", "place")),
        ("keep where matching(zones, by [zone]) then ", ends(&format!("SELECT * FROM held_trips WHERE {there}"), "place")),
        ("add [usual] as average([fare]) by [zone] then ", ends(held, "place")),
        ("add [placed] as rank([fare]) then ", ends(held, "place")),
        ("add [placed] as rank([fare]), [share] as [fare] / total([fare]) by [day] then pick [id] then ", ends(held, "place")),
        ("add_rows more then ", format!("SELECT (SELECT id FROM held_trips ORDER BY place LIMIT 1), (SELECT id FROM held_more ORDER BY place DESC LIMIT 1)")),
        // A `sort` that a step since has put another table's rows behind.
        ("sort [fare] then add_rows more then ", format!("SELECT (SELECT id FROM held_trips ORDER BY fare, place LIMIT 1), (SELECT id FROM held_more ORDER BY place DESC LIMIT 1)")),
        // The order of the groups, and not of the `sort` before them, nor of the values.
        ("summarize [id] as total([day]) by [fare] then ", ends(&grouped("fare"), "key IS NULL, key")),
        ("sort [fare] descending then summarize [id] as total([day]) by [fare] then ", ends(&grouped("fare"), "key IS NULL, key")),
        ("summarize [id] as total([day]) by [fare] then pick [id] then ", ends(&grouped("fare"), "key IS NULL, key")),
        ("summarize [id] as total([day]) by [fare] then rename [cost] as [fare] then add [cost] as 0 - [cost] then ", ends(&grouped("fare"), "key IS NULL, key")),
        ("pick [id] then drop_duplicates then ", ends("SELECT DISTINCT id FROM held_trips", "id")),
        ("pick [id, day] then lengthen [day] as name [what], value [n] then ", ends(held, "id")),
    ] {
        let wanted = by_hand(&conn, &query);
        let wanted = &wanted[0];
        for (read, shape) in [("summarize [f] as first([id]), [l] as last([id])", ""), ("add [f] as first([id]), [l] as last([id])", " then pick [f, l] then drop_duplicates")] {
            let sentence = format!("trips then {steps}{read}{shape}");
            for _ in 0..2 {
                let found = whole_rows(&conn, &sentence);
                assert_eq!(found, [wanted.clone()], "{sentence}\n{}", written(&sentence, &Host { any_order: true, ..Host::default() }).0);
            }
        }
    }
}

/// **A table of one row is in order, with nothing to say it by**: the rows that a step brings to it stay where they stand in their own table.
#[test]
fn what_is_joined_to_one_row_stays_in_its_order() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    tables(&conn, 300_000);
    conn.execute_batch(
        "SET threads = 4;
         CREATE TABLE t AS SELECT * FROM held_trips ORDER BY hash(id + 7); DROP TABLE held_trips; ALTER TABLE t RENAME TO held_trips;",
    )
    .expect("the rows mixed");
    let latest = "SELECT day, id, zone, fare, place FROM held_trips WHERE day = (SELECT max(day) FROM held_trips)";
    let joined = format!("SELECT t.day, t.id, coalesce(t.zone, z.zone) AS zone, t.fare, z.borough, z.size, t.place AS p, z.place AS q FROM ({latest}) t FULL JOIN held_zones z ON t.zone = z.zone");
    let one = "SELECT max(id) AS id, arg_min_null(zone, place) AS zone, sum(fare) AS fare, max(day) AS day, 0 AS half, 0 AS place FROM held_trips";
    for (steps, query) in [
        ("summarize [day] as largest([day]) then join trips by [day]", format!("SELECT * EXCLUDE (place) FROM ({latest}) ORDER BY place")),
        ("summarize [day] as largest([day]) then sort [day] then join trips by [day] then add [n] as row_count() by [zone]", format!("SELECT * EXCLUDE (place), count(*) OVER (PARTITION BY zone) FROM ({latest}) ORDER BY place")),
        ("summarize [day] as largest([day]) then join trips by [day] then join zones by [zone] unmatched \"both\"", format!("SELECT * EXCLUDE (p, q) FROM ({joined}) ORDER BY p NULLS LAST, q NULLS LAST")),
        (
            "summarize [id] as largest([id]), [zone] as first([zone]), [fare] as total([fare]), [day] as largest([day]) then add_rows more then add [n] as row_count() by [day]",
            format!("SELECT * EXCLUDE (half, place), count(*) OVER (PARTITION BY day) FROM ({one} UNION ALL SELECT id, zone, fare, day, 1, place FROM held_more) ORDER BY half, place"),
        ),
        // One row read again, and written over: no order is said, for there is none to say.
        ("summarize [n] as total([day]) then add [share] as [n] / total([n]), [f] as first([n])", "SELECT sum(day), 1.0::DOUBLE, sum(day) FROM held_trips".to_string()),
    ] {
        let sentence = format!("trips then {steps}");
        let (found, wanted) = (whole_rows(&conn, &sentence), by_hand(&conn, &query));
        let apart = found.iter().zip(&wanted).position(|(a, b)| a != b);
        assert!(found.len() == wanted.len() && apart.is_none(), "{sentence}\n  {} rows and {}, first apart at {apart:?}: {:?} and {:?}\n{}", found.len(), wanted.len(),
            apart.map(|at| &found[at]), apart.map(|at| &wanted[at]), written(&sentence, &Host { any_order: true, ..Host::default() }).0);
    }
}

/// A database is given the order that a group leaves its rows in, and of a table of its own it knows the order alone.
#[test]
fn a_database_is_told_which_group_is_the_first() {
    let query = |steps: &str, target: &str| compile(&format!("trips then {steps}"), &trips(), target).expect("legal").text;
    let window = r#"OVER (ORDER BY "zone" NULLS LAST ROWS BETWEEN UNBOUNDED PRECEDING AND UNBOUNDED FOLLOWING)"#;
    for read in ["add [index] as [n] / first([n])", "summarize [f] as first([n])", "sort [n] then drop_duplicates then rename [m] as [n] then add [f] as last([m])"] {
        let steps = format!("summarize [n] as row_count() by [zone] then {read}");
        let said = query(&steps, "sql");
        assert!(said.contains(&window[..window.len() - 1]) || said.contains(r#"OVER (ORDER BY "zone" NULLS LAST, "m" NULLS LAST ROWS"#), "{steps}\n{said}");
        assert!(query(&steps, "spark").contains("ORDER BY `zone` NULLS LAST"), "{steps}");
        assert!(query(&steps, "pyspark").contains(r#"orderBy(F.col("zone").asc_nulls_last()"#), "{steps}\n{}", query(&steps, "pyspark"));
    }
    assert!(query("add [f] as first([fare])", "sql").contains(r#"first("fare") OVER ()"#));
}

/// Two groups joined to one row of a table share that row's place, so it tells no two rows apart.
#[test]
fn one_place_of_another_table_is_many_rows() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    tables(&conn, 400);
    let sentence = "trips then summarize [n] as row_count() by [zone, day] then join zones by [zone] then sort [n], [borough] then take 1 by [day]";
    assert_eq!(whole_rows(&conn, sentence).len(), 3);
    assert!(!written(sentence, &host(true)).0.contains("arg_min("));
    assert!(written("trips then sort [fare] then take 1 by [day]", &host(true)).0.contains("arg_min("));
}

/// A step that says the order again does not read the one its rows arrive in, so a `sort`
/// that only such a step follows is not written.
#[test]
fn a_sort_that_nothing_reads_is_not_written() {
    let sorted = |steps: &str| {
        let query = compile(&format!("trips then sort [fare] descending then {steps}"), &trips(), "sql").expect("legal").text;
        query.contains("step1 AS (SELECT * FROM step0 ORDER BY")
    };
    for unread in [
        "take 2 by [zone]",
        "take_last 2",
        "add [before] as previous([fare])",
        "keep where [id] > 3 then add [before] as previous([fare])",
        "summarize [top] as first([zone]) by [id]",
        "drop_duplicates",
    ] {
        assert!(!sorted(unread), "{unread}");
    }
    for read in ["take 2", "keep where [id] > 3", "pick [id]", "sort [zone]", "add [m] as [fare] * 2 then take 5"] {
        assert!(sorted(read), "{read}");
    }
    assert!(compile("trips then sort [fare]", &trips(), "sql").expect("legal").text.contains("ORDER BY"));
    // Nor is it said again after a step that moves the rows, where a later one says it.
    let twice = compile("trips then sort [fare] then add [a] as previous([fare]) then add [b] as previous([day])", &trips(), "sql").expect("legal").text;
    let closing = |step: &str| twice.lines().find(|line| line.contains(&format!("{step} AS"))).expect("a step").matches("ORDER BY").count();
    assert_eq!((closing("step2"), closing("step3")), (1, 2), "{twice}");
}

/// **A group's answer beside each of its rows is worked out once a group and joined back**, over a
/// table the host holds: a third of the time of the window that a database is given.
#[test]
fn a_groups_answer_is_joined_back_for_a_host() {
    let step = |steps: &str| written(&format!("trips then {steps}"), &Host { any_order: true, ..Host::default() }).0;
    let joined = r#"JOIN (SELECT "zone" AS "__god_group", avg("fare") AS "__god_once" FROM step0 GROUP BY "zone" HAVING count(*) > 0) ON "zone" IS NOT DISTINCT FROM "__god_group""#;
    let usual = step("add [usual] as average([fare]) by [zone]");
    assert!(usual.contains(joined) && !usual.contains("OVER"), "{usual}");
    // One asked for twice is worked out once, and with no group there is one for them all.
    let twice = step("add [share] as [fare] / total([fare]), [rest] as total([fare]) - [fare] by [zone]");
    assert_eq!((twice.matches("sum(").count(), twice.contains("OVER")), (1, false), "{twice}");
    assert!(step("add [usual] as average([fare])").contains(r#"CROSS JOIN (SELECT avg("fare") AS "__god_once" FROM step0)"#));
    // A name the reader has already taken is passed over.
    assert!(step("rename [__god_once] as [fare] then add [usual] as average([__god_once]) by [zone]").contains(r#"AS "__god_once_1""#));
    // What reads its group in an order is a window, and so is all of it to a database.
    for steps in ["sort [id] then add [r] as running_total([fare]) by [zone]", "add [r] as rank([fare]) by [zone]"] {
        assert!(step(steps).contains("OVER") && !step(steps).contains("JOIN"), "{steps}");
    }
    let database = compile_tables("trips then add [usual] as average([fare]) by [zone]", &trips(), &others(), "sql").expect("legal");
    assert!(database.text.contains("OVER (PARTITION BY") && !database.text.contains("JOIN"), "{}", database.text);
}

/// **A table that stands in the order of the first `sort` already is not sorted**, and every step
/// after it reads the rows as it would have.
#[test]
fn a_table_that_stands_in_order_is_not_sorted() {
    // One reads its rows as they stand and the other has them mixed.
    let (stands, mixed) = (Connection::open_in_memory().expect("a database"), Connection::open_in_memory().expect("a database"));
    for (conn, threads) in [(&stands, 1), (&mixed, 4)] {
        tables(conn, 400);
        conn.execute_batch(&format!("ALTER TABLE held_trips RENAME TO given; SET threads = {threads}")).expect("the tables");
    }
    let sorted = Host { sorted: true, ..host(true) };
    // Each sentence with the order its first `sort` asks for, those of one order together.
    let mut sentences: Vec<(String, String)> = made_up()
        .into_iter()
        .filter_map(|sentence| {
            let keys = written(&sentence, &host(true)).1.sorted;
            let absent = if sentence[sentence.find("then sort")?..].split(" then ").next()?.ends_with("missing first") { "FIRST" } else { "LAST" };
            let key = |(column, down): &(String, bool)| format!("\"{column}\" {} NULLS {absent}", if *down { "DESC" } else { "ASC" });
            (!keys.is_empty()).then(|| (keys.iter().map(key).collect::<Vec<_>>().join(", "), sentence))
        })
        .collect();
    sentences.sort();
    let (mut last, mut asked, mut by_place) = (String::new(), 0, 0);
    for (keys, sentence) in sentences {
        if keys != last {
            for (conn, stored) in [(&stands, "place"), (&mixed, "hash(id + 7)")] {
                conn.execute_batch(&format!(
                    "CREATE OR REPLACE TABLE held_trips AS SELECT * EXCLUDE (place), (row_number() OVER (ORDER BY {keys}, place) - 1)::INTEGER AS place FROM given ORDER BY {stored}"
                ))
                .expect("the rows in order");
            }
            last = keys;
        }
        // Told so, a query may say an order that it could not say again without: that of a column
        // which a later step writes over.
        let unsaid = written(&sentence, &host(true)).1.order.is_none();
        if unsaid && reads_an_order(&sentence) {
            continue;
        }
        asked += 1;
        let (text, handed) = written(&sentence, &sorted);
        assert!(handed.sorted.is_empty(), "{sentence}\n{text}");
        by_place += usize::from(handed.order == Some(Order::Place));
        // With no word of what puts them in order, the rows have to arrive in theirs.
        let conn = if handed.order.is_some() { &mixed } else { &stands };
        conn.execute_batch(&format!("SET preserve_insertion_order = {}", handed.order != Some(Order::Place))).expect("a setting");
        // Places are answered with where the query answered whole, and the other way round.
        let said = |conn: &Connection, host: &Host, goes: Goes| -> Vec<String> {
            rows(conn, &sentence, host, goes).0.iter().map(|row| row.split_once(' ').map_or("", |(_, row)| row).to_string()).collect()
        };
        let (mut answer, mut expected) = (said(conn, &sorted, Goes::Read), said(&stands, &host(true), Goes::Whole));
        if unsaid {
            answer.sort();
            expected.sort();
        }
        let first = answer.iter().zip(&expected).position(|(a, b)| a != b);
        assert!(answer == expected, "{sentence}\n{text}\n{} rows and {}, first apart at {first:?}\n{:?}\n{:?}", answer.len(), expected.len(), &answer[first.unwrap_or(0)], &expected[first.unwrap_or(0)]);
    }
    assert!(asked > 250 && by_place > 100, "{asked} sentences, {by_place} put in order by place");
}

/// Which columns a table would have to stand in the order of, and what is saved where it does.
#[test]
fn what_the_first_sort_goes_by_is_said() {
    let goes_by = |steps: &str| {
        let said = |(column, down): (String, bool)| format!("{column}{}", if down { " down" } else { "" });
        written(&format!("trips then {steps}"), &host(true)).1.sorted.into_iter().map(said).collect::<Vec<_>>().join(", ")
    };
    assert_eq!(goes_by("sort [day], [id] descending"), "day, id down");
    // Past steps that leave the rows where they are, by the name the table has the column under.
    assert_eq!(goes_by("keep where [fare] > 2 then rename [hour] as [day] then sort [hour] then take 5"), "day");
    assert_eq!(goes_by("join zones by [zone] then sort [id]"), "id");
    assert_eq!(goes_by("sort [day] then sort [fare]"), "day");
    // Not of a column a step made or another table brought, nor of rows a step has made of others.
    for steps in [
        "add [day] as [day] + 1 then sort [day]",
        "join zones by [zone] then sort [size]",
        "summarize [n] as row_count() by [day] then sort [day]",
        "add_rows more then sort [id]",
        "join zones by [zone] unmatched \"both\" then sort [id]",
        "take 7 then sort [id]",
        // Which rows are level is asked of the columns, and so is the order of rows with no place.
        "sort [day] then take 3 with ties",
        "sort [id] then add_rows more",
        "sort [id] then join zones by [zone] unmatched \"both\"",
        "sort [id] then add_combinations [zone, day]",
        "add [a] as [fare] * 2",
    ] {
        assert_eq!(goes_by(steps), "", "{steps}");
    }
    assert!(written("trips then sort [day]", &host(false)).1.sorted.is_empty());

    let sorted = Host { sorted: true, ..host(true) };
    let (text, handed) = written("trips then sort [id] then add [before] as previous([fare]) by [zone]", &sorted);
    assert_eq!((text.matches("ORDER BY").count(), handed.order), (1, Some(Order::Place)), "{text}");
    assert_eq!(handed.read[0].1, ["zone", "fare"], "{text}");
    // A plain `take` has its rows put in order for it, and a second `sort` its ties settled.
    let (text, _) = written("trips then sort [id] then add [before] as previous([fare]) by [zone] then take 5", &sorted);
    assert_eq!(text.matches("ORDER BY").count(), 2, "{text}");
    let (text, handed) = written("trips then sort [id] then sort [fare]", &sorted);
    assert!(text.contains(r#"ORDER BY "fare" NULLS LAST, "__god_from" NULLS LAST"#) && handed.order == Some(Order::Query), "{text}");
    // The place is a key as it stands.
    let (text, _) = written("trips then sort [id] then take 2 by [zone]", &sorted);
    assert!(text.contains(r#"arg_min("__god_from", "__god_from", 2)"#), "{text}");
}
