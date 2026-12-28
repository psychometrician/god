//! The command line, exercised as a caller would.
//!
//! **These tests run the built binary**, not a function inside it. A launcher
//! sees a process: an exit code, something on stdout, something on stderr. That
//! is the contract, and testing the library instead would leave the contract
//! itself unchecked — which is how a binding ends up never reaching the engine
//! while every check in the tree is green.

use std::io::Write;
use std::process::{Command, Output, Stdio};

fn god(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_god-cli"))
        .args(args)
        .output()
        .expect("the binary runs")
}

fn god_stdin(args: &[&str], input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_god-cli"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary runs");
    child
        .stdin
        .as_mut()
        .expect("stdin")
        .write_all(input.as_bytes())
        .expect("write");
    child.wait_with_output().expect("output")
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).to_string()
}
fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).to_string()
}

const COLUMNS: &str = "region:text,product:text,revenue:number,cost:number";

#[test]
fn a_pipeline_on_the_command_line_becomes_a_query() {
    let o = god(&[
        "--columns",
        COLUMNS,
        "sales then keep where [region] is \"West\" then take 10",
    ]);
    assert_eq!(o.status.code(), Some(0), "stderr: {}", err(&o));
    assert_eq!(
        out(&o),
        "WITH step0 AS (SELECT * FROM \"sales\"),\n     \
         step1 AS (SELECT * FROM step0 WHERE (\"region\" = 'West')),\n     \
         step2 AS (SELECT * FROM step1 LIMIT 10)\n\
         SELECT * FROM step2\n"
    );
}

/// The way a launcher will usually call this: the text arrives on stdin, so the
/// shell's quoting rules never touch it.
#[test]
fn a_pipeline_on_stdin_works_the_same() {
    let o = god_stdin(
        &["--columns", COLUMNS],
        "sales\n  then keep where [region] is \"West\"\n  then take 10\n",
    );
    assert_eq!(o.status.code(), Some(0), "stderr: {}", err(&o));
    assert!(out(&o).contains("LIMIT 10"), "{}", out(&o));
}

#[test]
fn another_backend_is_one_flag() {
    let o = god(&[
        "--columns",
        COLUMNS,
        "--as",
        "dplyr",
        "sales then keep where [region] is \"West\" then take 10",
    ]);
    assert_eq!(o.status.code(), Some(0), "stderr: {}", err(&o));
    assert_eq!(
        out(&o),
        "sales |>\n  filter((region == \"West\")) |>\n  head(10)\n"
    );
}

/// A missing value is a no to pandas and nothing to polars, so the line for `all` counts other rows (2026-12-28).
#[test]
fn the_library_of_the_table_says_what_a_gap_answers() {
    let asked = |library: &[&str]| {
        let mut args = vec!["--language", "python", "--columns", "sky:text?,station:text"];
        args.extend(library);
        args.push("obs then keep where .all([sky] is \"fog\") by [station]");
        err(&god(&args))
    };
    for library in [&[][..], &["--library", "pandas"][..]] {
        assert!(asked(library).contains("keep(col.result == col.rows)"), "{}", asked(library));
    }
    assert!(asked(&["--library", "polars"]).contains("keep(col.result == 0)"), "{}", asked(&["--library", "polars"]));
    assert!(asked(&["--library", "excel"]).contains("`pandas` or `polars`"), "{}", asked(&["--library", "excel"]));
}

/// A launcher has to know which table to describe before it can describe one,
/// and the alternative is for every launcher to pick the first word out of the
/// pipeline itself. That is parsing, in a host, once per language, and the
/// copies would differ the first time a pipeline could name two tables.
#[test]
fn the_grammar_says_which_table_a_pipeline_reads() {
    let o = god(&["--needs", "sales then keep where [a] > 1 then take 10"]);
    assert_eq!(o.status.code(), Some(0), "stderr: {}", err(&o));
    assert_eq!(out(&o), "sales\n");
}

#[test]
fn asking_what_a_pipeline_needs_does_not_require_a_schema() {
    // It runs before anything is known about the table, which is the whole point
    // of the question.
    let o = god(&["--needs", "anything then take 1"]);
    assert_eq!(o.status.code(), Some(0), "stderr: {}", err(&o));
}

#[test]
fn a_pipeline_that_will_not_parse_is_refused_even_when_only_asked_what_it_needs() {
    let o = god(&["--needs", "sales then keeep where [a] is 1"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(err(&o).contains("Did you mean `keep`?"), "{}", err(&o));
}

// -- the failure contract --------------------------------------------------

#[test]
fn a_refused_pipeline_exits_two_and_explains_itself_on_stderr() {
    let o = god(&["--columns", COLUMNS, "sales then keep where [reveune] > 1"]);
    assert_eq!(o.status.code(), Some(2));
    assert_eq!(out(&o), "", "a refusal writes nothing to stdout");
    let e = err(&o);
    assert!(e.contains("there is no column called `reveune`"), "{e}");
    assert!(e.contains("Did you mean `revenue`?"), "{e}");
    assert!(e.contains("^^^^^^^"), "the caret is part of the message:\n{e}");
}

#[test]
fn a_missing_schema_is_a_usage_error_not_a_refusal() {
    let o = god(&["sales then take 10"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).contains("`--columns` is required"), "{}", err(&o));
}

#[test]
fn a_malformed_column_list_says_how_to_write_one() {
    let o = god(&["--columns", "region", "sales then take 10"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).contains("has no type"), "{}", err(&o));
    assert!(err(&o).contains("name:type"), "{}", err(&o));
}

/// **This test named `pandas` as its unknown backend until pandas was built**,
/// which is the shape worth noticing rather than the one-word fix: a test whose
/// example is "something the grammar does not have" stops testing anything the
/// day the grammar has it. A misspelling can never become a real name, and it
/// checks the more useful half anyway, which is that the message points at what
/// the caller meant.
#[test]
fn an_unknown_backend_lists_the_real_ones() {
    let o = god(&["--columns", COLUMNS, "--as", "panda", "sales then take 10"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(err(&o).contains("there is no backend called `panda`"), "{}", err(&o));
    assert!(err(&o).contains("Did you mean `pandas`?"), "{}", err(&o));
}

#[test]
fn an_unfamiliar_column_type_is_accepted_rather_than_refused() {
    // The host knows its own type system and this list does not, so an unknown
    // word is a type the grammar has no opinion about — not an error.
    let o = god(&["--columns", "id:uuid,n:number", "t then keep where [n] > 1"]);
    assert_eq!(o.status.code(), Some(0), "stderr: {}", err(&o));
}

/// Given twice is refused rather than last-one-wins. A flag the tool quietly
/// dropped would be the same defect as a clause the grammar quietly dropped,
/// and the grammar refuses those.
#[test]
fn a_repeated_as_flag_is_refused() {
    let o = god(&["--columns", COLUMNS, "--as", "dplyr", "--as", "sql", "sales then take 1"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).contains("`--as` was given twice"), "{}", err(&o));
}

#[test]
fn a_second_schema_for_the_head_table_is_refused() {
    let o = god(&["--columns", "a:number", "--columns", "b:number", "t then take 1"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).contains("described the head table twice"), "{}", err(&o));
}

#[test]
fn two_descriptions_of_one_named_table_are_refused() {
    let o = god(&[
        "--columns",
        COLUMNS,
        "--columns",
        "products=id:number",
        "--columns",
        "products=id:text",
        "sales then take 1",
    ]);
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).contains("described `products` twice"), "{}", err(&o));
}

#[test]
fn help_exits_zero_and_shows_an_example() {
    let o = god(&["--help"]);
    assert_eq!(o.status.code(), Some(0));
    assert!(out(&o).contains("--columns"), "{}", out(&o));
    assert!(out(&o).contains("then keep where"), "the help shows a real pipeline");
}

/// A launcher asks which engine it found before bundling it, because an engine
/// of another version answers with another grammar. Until 0.2.4 it could not
/// ask, and a 0.0.1 engine went into a 0.2.3 package.
#[test]
fn the_engine_says_its_version() {
    let o = god(&["--version"]);
    assert_eq!(o.status.code(), Some(0));
    assert_eq!(out(&o), format!("god-cli {}\n", env!("CARGO_PKG_VERSION")));
}

/// A table with no columns is refused by name, never answered with the usage
/// text, which told a reader of R to write `name:type` and quote for a shell.
#[test]
fn a_table_with_no_columns_is_refused_by_name() {
    let o = god_stdin(&["--columns", ""], "nocols then take 1");
    assert_eq!(o.status.code(), Some(2), "{}", err(&o));
    assert!(err(&o).contains("the table `nocols` has no columns"), "{}", err(&o));
    assert!(!err(&o).contains("Options"), "no usage text:\n{}", err(&o));

    let o = god_stdin(&["--columns", COLUMNS, "--columns", "products="], "sales then join products by [product]");
    assert_eq!(o.status.code(), Some(2), "{}", err(&o));
    assert!(err(&o).contains("the table `products` has no columns"), "{}", err(&o));
}

/// A launcher that sends an empty sentence is refused by the parser; only a
/// person at a terminal who gave nothing at all is shown the usage.
#[test]
fn an_empty_pipeline_from_a_launcher_is_refused_not_answered_with_the_usage() {
    for asked in [vec!["--needs"], vec!["--columns", COLUMNS]] {
        for empty in ["", "   ", "\n"] {
            let o = god_stdin(&asked, empty);
            assert_eq!(o.status.code(), Some(2), "{asked:?} {empty:?}: {}", err(&o));
            assert!(err(&o).contains("this one is empty"), "{}", err(&o));
            assert!(!err(&o).contains("Options"), "no usage text:\n{}", err(&o));
        }
    }
    let o = god_stdin(&[], "");
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).contains("no pipeline was given"), "{}", err(&o));
}

/// R writes its input with a line ending after it and Python does not. The
/// caret of a refusal at the end of the sentence stands in the same column
/// either way.
#[test]
fn one_line_ending_after_the_sentence_moves_no_caret() {
    let bare = god_stdin(&["--columns", COLUMNS], "sales then pick");
    for ending in ["\n", "\r\n"] {
        let ended = god_stdin(&["--columns", COLUMNS], &format!("sales then pick{ending}"));
        assert_eq!(err(&ended), err(&bare), "with {ending:?}");
    }
}

/// A table too wide for the command line arrives from a file, one description
/// per line, and means what the same flags would.
#[test]
fn column_lists_from_a_file_mean_what_the_flags_mean() {
    let dir = std::env::temp_dir().join(format!("god-columns-from-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a scratch folder");
    let file = dir.join("columns.txt");
    let wide: Vec<String> = (0..60_000).map(|i| format!("gene_{i:06}:number")).collect();
    std::fs::write(&file, format!("{},region:text\nproducts=product:text,price:number\n", wide.join(","))).expect("written");
    let o = god_stdin(
        &["--columns-from", file.to_str().expect("a path")],
        "sales then join products by [product]",
    );
    // `product` is on the products table and not on sales, so the join is
    // refused for the key; what matters is that both tables arrived.
    assert_eq!(o.status.code(), Some(2), "{}", err(&o));
    assert!(err(&o).contains("product"), "{}", err(&o));

    std::fs::write(&file, "region:text,product:text\nproducts=product:text,price:number\n").expect("written");
    let from_file = god_stdin(&["--columns-from", file.to_str().expect("a path")], "sales then join products by [product]");
    let from_flags = god_stdin(
        &["--columns", "region:text,product:text", "--columns", "products=product:text,price:number"],
        "sales then join products by [product]",
    );
    assert_eq!(from_file.status.code(), Some(0), "{}", err(&from_file));
    assert_eq!(out(&from_file), out(&from_flags));
    std::fs::remove_dir_all(&dir).ok();
}

/// A refusal on a very wide table lists fifty of its columns and says how many
/// more there are, rather than all of them: at sixty thousand it was 780,192
/// characters, and R cut its copy at 8,190 without a mark.
#[test]
fn a_wide_table_is_listed_in_part_in_a_refusal() {
    let wide: Vec<String> = (0..1000).map(|i| format!("c{i}:number")).collect();
    let o = god_stdin(&["--columns", &wide.join(",")], "t then keep where [nope] > 1");
    assert_eq!(o.status.code(), Some(2));
    assert!(err(&o).contains("c49, and 950 more"), "{}", err(&o));
    assert!(!err(&o).contains("c50,"), "{}", err(&o));
}

// -- the guard has to be able to fail --------------------------------------

/// Proof that these assertions read the process rather than merely starting it.
#[test]
#[should_panic(expected = "assertion")]
fn the_command_line_assertions_can_fail() {
    let o = god(&["--columns", COLUMNS, "sales then take 1"]);
    assert_eq!(out(&o), "this is not what the binary prints");
}

/// Over a database that calls `West` and `west` one value, DuckDB compares the
/// text and the database only narrows.
#[test]
fn text_is_compared_exactly_where_the_database_would_not() {
    let sql = |pipeline: &str, extra: &[&str]| {
        let mut args = vec!["--columns", "id:number,region:text", "--columns", "far.codes=region:text,boss:text"];
        args.extend_from_slice(extra);
        args.push(pipeline);
        let o = god(&args);
        assert_eq!(o.status.code(), Some(0), "{pipeline}: {}", err(&o));
        out(&o)
    };
    let exact = |pipeline: &str| sql(pipeline, &["--exact-text"]);

    // The server is asked first, and only for what holds every exact answer.
    let first = |pipeline: &str| exact(pipeline).lines().next().unwrap_or_default().to_string();
    let read = "WITH step0 AS (SELECT * REPLACE ([\"region\"][1] AS \"region\") FROM \"far\".\"big\"";
    for (asked, narrowed) in [
        ("[region] is \"west\"", " WHERE (\"region\" = 'west')"),
        ("[region] is in {\"west\", \"East\"}", " WHERE (\"region\" IN ('west', 'East'))"),
        ("[region] is \"west\" and [id] > 3", " WHERE (\"region\" = 'west')"),
        ("[region] is \"a\" or [region] is \"b\"", " WHERE ((\"region\" = 'a') OR (\"region\" = 'b'))"),
        ("[region] is \"a\" or [id] > 3", ""),
        ("[region] is not \"west\"", ""),
        ("not ([region] is \"west\")", ""),
        ("[region] is not in {\"west\"}", ""),
        ("[region] < \"west\"", ""),
        ("[region] starts with \"w\"", ""),
    ] {
        assert_eq!(first(&format!("far.big then keep where {asked}")), format!("{read}{narrowed}),"), "{asked}");
    }
    // A step that changes the column ends the narrowing.
    let remade = "far.big then add [region] as upper([region]) then keep where [region] is \"WEST\"";
    assert_eq!(first(remade), format!("{read}),"));

    // Every table is read so, the head again where a step reads it whole.
    let joined = exact("far.big then keep where [region] is \"west\" then pick [region] then join far.big by [region] then join far.codes by [region]");
    assert!(joined.contains("step01 AS (SELECT * REPLACE ([\"region\"][1] AS \"region\") FROM \"far\".\"big\")"), "{joined}");
    assert!(joined.contains("JOIN step01 AS partner") && joined.contains("JOIN step02 AS partner"), "{joined}");
    assert!(joined.contains("[\"boss\"][1] AS \"boss\") FROM \"far\".\"codes\")"), "{joined}");

    // Text the sentence makes is text too, with no column of it in sight.
    let made = exact("far.big then add [size] as when([id] > 3, \"Big\", otherwise \"big\") then keep where [size] is \"big\"");
    assert!(made.contains("[CASE WHEN (\"id\" > 3) THEN 'Big' ELSE 'big' END][1] AS \"size\""), "{made}");

    // A sentence that compares no text is the server's to work out whole.
    for plain in ["far.big then keep where [id] > 3 then summarize [n] as total([id])", "far.big then pick [region] then take 3"] {
        assert_eq!(exact(plain), sql(plain, &[]));
    }
    // And the other languages are written as they were.
    let kept = "far.big then keep where [region] is \"west\"";
    for backend in ["spark", "dplyr", "pandas", "polars", "pyspark", "god"] {
        assert_eq!(sql(kept, &["--exact-text", "--as", backend]), sql(kept, &["--as", backend]), "{backend}");
    }
}

/// A database that gives a text back as bytes, and a truth as 1 or 0, is handed
/// no query whose answer holds one.
#[test]
fn an_answer_keeps_its_kinds_where_the_database_would_not() {
    let sql = |pipeline: &str, extra: &[&str]| {
        let mut args = vec!["--columns", "id:number,region:text,ok:truth,code:unknown,day:date"];
        args.extend_from_slice(extra);
        args.push(pipeline);
        let o = god(&args);
        assert_eq!(o.status.code(), Some(0), "{pipeline}: {}", err(&o));
        out(&o)
    };
    let last = |pipeline: &str| sql(pipeline, &["--exact-kinds"]).trim_end().lines().last().unwrap_or_default().to_string();
    for (pipeline, answered) in [
        ("far.big then take 3", "[\"region\"][1] AS \"region\", [\"ok\"][1] AS \"ok\", [\"code\"][1] AS \"code\""),
        ("far.big then add [size] as when([id] > 3, \"big\", otherwise \"small\") then pick [id, size]", "[\"size\"][1] AS \"size\""),
        ("far.big then add [large] as [id] > 3 then pick [id, large]", "[\"large\"][1] AS \"large\""),
        // Numbers, by way of something the database does its own way.
        ("far.big then add [n] as characters(to_text([ok])) then pick [n]", "[\"n\"][1] AS \"n\""),
        ("far.big then add [n] as [id] - 10 then pick [n]", "[\"n\"][1] AS \"n\""),
    ] {
        let from = format!("SELECT * REPLACE ({answered}) FROM step");
        assert!(last(pipeline).starts_with(&from), "{pipeline}: {}", last(pipeline));
    }

    // An answer of numbers and dates is the database's to work out whole, and so
    // is written as it was. A `widen` that finds its own columns is no database's.
    for plain in [
        "far.big then keep where [ok] and [id] > 3 then summarize [n] as total([id] * 2), [m] as average([id])",
        "far.big then pick [id, day] then sort [day]",
        "far.big then pick [region, id, day] then widen name [region], value [id]",
    ] {
        assert_eq!(sql(plain, &["--exact-kinds"]), sql(plain, &[]), "{plain}");
    }
    for backend in ["spark", "dplyr", "pandas", "polars", "pyspark", "god"] {
        let kept = "far.big then keep where [region] is \"west\"";
        assert_eq!(sql(kept, &["--exact-kinds", "--as", backend]), sql(kept, &["--as", backend]), "{backend}");
    }
}

/// A whole number held in fewer than 64 bits is worked out in 64 where a wide
/// query is asked for, and on Spark wherever a number could pass 32.
#[test]
fn a_whole_number_is_worked_out_in_64_bits_where_32_would_not_hold_it() {
    let sql = |pipeline: &str, extra: &[&str]| {
        let columns = "id:number,price:narrow-number,stock:narrow-number,region:text,day:date";
        let mut args = vec!["--columns", columns, "--columns", "far.more=region:text,held:narrow-number"];
        args.extend_from_slice(extra);
        args.push(pipeline);
        let o = god(&args);
        assert_eq!(o.status.code(), Some(0), "{pipeline}: {}", err(&o));
        out(&o)
    };
    let sales = "sales then add [x] as [price] * [stock]";

    // DuckDB stops where a number does not fit, so the plain query is written
    // until the wide one is asked for: R's narrow table and Python's wide one
    // have one query.
    let plain = sql(sales, &[]);
    assert!(!plain.contains("CAST"), "{plain}");
    let wide = sql(sales, &["--wide"]);
    let read = "SELECT * REPLACE (CAST(\"price\" AS BIGINT) AS \"price\", CAST(\"stock\" AS BIGINT) AS \"stock\") FROM \"sales\"";
    assert!(wide.contains(read), "{wide}");
    // A column the sentence only hands on keeps the kind it came in.
    let one = sql("sales then add [x] as [price] * 2", &["--wide"]);
    assert!(one.contains("AS \"price\") FROM") && !one.contains("CAST(\"stock\""), "{one}");
    // Unless a step gives it another name, where a later step may use it.
    let renamed = sql("sales then rename [held] as [stock] then add [x] as [held] * 2", &["--wide"]);
    assert!(renamed.contains("CAST(\"stock\" AS BIGINT)"), "{renamed}");
    // The second table is read so too, and text is still compared as it was.
    let joined = sql("sales then join far.more by [region] then add [x] as [held] - 10", &["--wide"]);
    assert!(joined.contains("step01 AS (SELECT * REPLACE (CAST(\"held\" AS BIGINT) AS \"held\") FROM \"far\".\"more\")"), "{joined}");
    let sized = sql("sales then add [size] as when([price] > 3, \"big\", otherwise \"small\")", &["--wide"]);
    assert!(sized.contains("CASE WHEN (\"price\" > 3) THEN 'big' ELSE 'small' END AS \"size\""), "{sized}");

    // What the sentence wrote is known before anything runs, on either engine. On
    // DuckDB it is no reason to cast a column, which would part R from Python.
    let both = sql("sales then add [x] as [price] / (1000 * 60 * 60 * 24 * 30)", &[]);
    assert!(both.contains("CAST(1000 AS BIGINT)") && !both.contains("CAST(\"price\""), "{both}");
    for backend in ["sql", "spark"] {
        let month = sql("sales then add [ms] as 1000 * 60 * 60 * 24 * 30", &["--as", backend]);
        assert!(month.contains("((((CAST(1000 AS BIGINT) * 60) * 60) * 24) * 30)"), "{month}");
        let day = sql("sales then add [ms] as 1000 * 60 * 60 * 24", &["--as", backend]);
        assert!(!day.contains("CAST"), "{day}");
    }

    // Spark may answer wrongly rather than stop, so a narrow column is enough.
    // It has no `REPLACE`, so every column is named, in its place.
    let spark = |pipeline: &str| sql(pipeline, &["--as", "spark"]);
    let read = "SELECT `id`, CAST(`price` AS BIGINT) AS `price`, CAST(`stock` AS BIGINT) AS `stock`, `region`, `day` FROM `sales`";
    assert!(spark(sales).contains(read), "{}", spark(sales));
    // Its own counts are 32 bits, and each is as large as it can be.
    assert!(spark("sales then add [n] as year([day]) then add [x] as [n] * 3000000").contains("CAST(year(`day`) AS BIGINT) AS `n`"));
    for small in [
        "sales then add [x] as year([day]) * 100 + month([day])",
        "sales then add [x] as [id] * 3 then keep where [price] > 3",
        "sales then summarize [x] as total([price]) by [region]",
        "sales then add [x] as [price] / [stock]",
    ] {
        assert!(!spark(small).contains("CAST"), "{}", spark(small));
    }

    // What the grammar assumed was said the first time.
    let assumed = "sales then join far.more";
    let columns = ["--columns", "id:number,region:text", "--columns", "far.more=region:text,held:narrow-number"];
    let said = |extra: &[&str]| err(&god(&[&columns[..], extra, &[assumed]].concat()));
    assert!(!said(&[]).is_empty() && said(&["--wide"]).is_empty(), "{}", said(&["--wide"]));
}

/// A time that its table keeps in a zone of its own is read in UTC, and a sentence that asks its clock says so, once, with the
/// host's own line for taking the zone away.
#[test]
fn a_clock_of_its_own_is_said_with_the_hosts_line() {
    let columns = ["--columns", "id:number,left%20at:timestamp,end:timestamp"];
    let line = r#"visits["left at"] = visits["left at"].dt.tz_localize(None)"#;
    let clock = format!("visits,left%20at,America/Chicago,{line}");
    let asked = |extra: &[&str], sentence: &str| {
        let o = god(&[&columns[..], &["--clock", &clock], extra, &[sentence]].concat());
        assert_eq!(o.status.code(), Some(0), "stderr: {}", err(&o));
        err(&o)
    };
    let hour = "visits then add [h] as hour([left at])";
    let said = asked(&["--language", "python"], hour);
    assert!(
        said.starts_with(&format!(
            "assumption: `col[\"left at\"]` is kept in the time zone America/Chicago, and god reads a time in UTC, so `hour(col[\"left at\"])` is \
             worked out in UTC. To read the clock that `col[\"left at\"]` shows, take its zone away first: {line}\n"
        )),
        "{said}"
    );
    assert!(asked(&["--language", "r"], hour).contains("so `` hour(`left at`) `` is worked out in UTC"));
    assert_eq!(asked(&[], "visits then sort [left at] then add [h] as hour([end])"), "");
    // It was said the first time.
    assert_eq!(asked(&["--wide"], hour), "");

    // The groups that the table came in, whose names are sent as any other.
    let count = "visits then summarize [n] as row_count()";
    let grouped = |extra: &[&str]| err(&god(&[&columns[..], &["--groups", "left%20at,id"], extra, &[count]].concat()));
    let said = grouped(&["--language", "r"]);
    assert!(said.starts_with("assumption: the table is grouped by `` `left at` `` and `id`, and god does not use that grouping, so `summarize` works on"), "{said}");
    assert!(said.contains("in the step itself: `` summarize(n = row_count(), by = c(`left at`, id)) ``\n"), "{said}");
    assert_eq!(grouped(&["--wide"]), "");
    let none = god(&[&columns[..], &["--groups"]].concat());
    assert!(out(&none).is_empty() && err(&none).contains("`--groups` needs the columns that the table is grouped by"), "{}", err(&none));

    // What is missing from it is asked for, and nothing runs.
    let short = god(&[&columns[..], &["--clock", "visits,at", hour]].concat());
    assert_ne!(short.status.code(), Some(0));
    assert!(out(&short).is_empty() && err(&short).contains("`--clock` needs a table, its column, the column's time zone"), "{}", err(&short));
}
