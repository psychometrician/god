//! Properties of the whole grammar, checked by walking it.
//!
//! **Nothing in this file writes down its own copy of the vocabulary.** A test
//! that names the verbs it expects stops testing anything the moment a verb is
//! added: the grammar grows, no assertion moves, and the suite goes on claiming
//! a coverage it lost. So every test here enumerates
//! [`god_core::vocabulary`] and fails when something in it is unfinished.

use god_core::backend;
use god_core::vocabulary::{self, Kind};
use god_core::{compile, parse, Schema, Type};

fn schema() -> Schema {
    Schema::new([
        ("region", Type::Text),
        ("product", Type::Text),
        ("revenue", Type::Number),
        ("cost", Type::Number),
        // **A column the grammar has no opinion about**, which agrees with every
        // type and so suits every function's argument. It is what
        // `pipeline_using` hands over, so the generator never has to know which
        // kind a function wants: this test is about whether a backend can write
        // the word, and a type check firing first would answer a different
        // question. `lower` arriving in the table is what found this.
        ("anything", Type::Unknown),
    ])
}

/// A pipeline that exercises one function, built from its own entry in the
/// vocabulary so neither the arity nor the step is guessed.
///
/// **The step depends on the kind**, and getting that from the table rather than
/// from a list here is the whole point. A window answers once per row, so it
/// belongs in `add` and is refused in `summarize`; `row_number` additionally
/// needs an order, so the sentence carries a `sort`. Anything added to the
/// vocabulary with a kind this does not handle fails loudly rather than being
/// quietly skipped.
fn pipeline_using(f: &vocabulary::Function) -> String {
    // `rolling` is the one function whose first argument is not a value — it
    // holds an aggregate call and a width — so the generic argument builder
    // below cannot spell it. The same exception `rank` gets from the parser,
    // made here.
    if f.name == "rolling" {
        return "sales then sort [revenue] descending then add [answer] as rolling(average([anything]), 3)"
            .to_string();
    }
    // The second exception, and it is the same shape: `join_rows`'s separator is
    // a fixed piece of text rather than a column, because the rows it is
    // collapsing leave no row for a varying one to have come from. The generic
    // builder writes a column in every slot, so it cannot spell this either.
    if f.name == "join_rows" {
        return "sales then summarize [answer] as join_rows([anything], \", \")".to_string();
    }
    // The third, the same again (2026-11-14): how many places, the power, and
    // how many characters from where are written out, because each says what
    // the reader means and a column there would ask a new question per row.
    let written = match f.name {
        "round_to" | "power" => Some(", 2"),
        "first_characters" | "last_characters" => Some(", 3"),
        "characters_from" => Some(", 2, 3"),
        "percentile" => Some(", 90"),
        "to_date" | "to_datetime" => Some(", \"month first\""),
        _ => None,
    };
    if let (Some(rest), vocabulary::Kind::Aggregate) = (written, f.kind) {
        return format!("sales then summarize [answer] as {}([anything]{rest})", f.name);
    }
    if let Some(rest) = written {
        return format!("sales then add [answer] as {}([anything]{rest})", f.name);
    }
    // A variadic function is given its floor plus one, so the sentence exercises
    // the list rather than the smallest legal case.
    //
    // **A function with an optional tail is given the tail**, for the same
    // reason: the shorter call is the one that already worked, so exercising it
    // proves nothing about the argument that was added.
    let (count, tail) = match f.arity {
        vocabulary::Arity::Exactly(n) => (n, None),
        vocabulary::Arity::AtLeast(n) => (n + 1, None),
        // The tail is a plain number rather than a column, because a number is
        // the only thing that may stand there — which is itself the rule this
        // sentence is here to exercise.
        vocabulary::Arity::Between(low, high) => (low, (high > low).then_some("2")),
    };
    // The column of no particular kind, repeated. Using a number here meant the
    // sentence stopped compiling the day a text function was added, which is a
    // type check answering a coverage question.
    let mut args = vec!["[anything]"; count].join(", ");
    if let Some(extra) = tail {
        args.push_str(&format!(", {extra}"));
    }
    match f.kind {
        // An aggregate collapses a group, which is what `summarize` is for, and
        // `summarize` refuses anything that does not.
        vocabulary::Kind::Aggregate => {
            format!("sales then summarize [answer] as {}({args})", f.name)
        }
        // A scalar answers row by row, so it belongs in `add`. This arm shared
        // the one above until `first_present` arrived, and the sharing was
        // wrong the whole time: it was simply never exercised, because every
        // function in the table was an aggregate.
        vocabulary::Kind::Scalar => format!("sales then add [answer] as {}({args})", f.name),
        // A window also belongs in `add`, and `row_number` additionally needs an
        // order, so the sentence carries a `sort`.
        vocabulary::Kind::Window => format!(
            "sales then sort [revenue] descending then add [answer] as {}({args})",
            f.name
        ),
    }
}

/// Every function the grammar has must be spelled by every backend.
///
/// This does not compare two lists; it runs each function through each backend
/// for real. A backend that has never been told how to write a function does not
/// return a wrong answer here — it fails, loudly, which is the only way this
/// check is worth having.
#[test]
fn every_function_is_spelled_by_every_backend() {
    for f in vocabulary::FUNCTIONS {
        for name in backend::names() {
            let pipeline = pipeline_using(f);
            let result = compile(&pipeline, &schema(), name);
            assert!(
                result.is_ok(),
                "the `{name}` backend cannot write `{}`: {}",
                f.name,
                result.err().map(|d| d.message).unwrap_or_default()
            );
            let text = result.unwrap().text;
            assert!(
                !text.is_empty(),
                "the `{name}` backend produced nothing for `{}`",
                f.name
            );
        }
    }
}

/// Every aggregate must also be spelled by every backend in a grouped `add`.
///
/// The test above puts an aggregate only in `summarize`, and an `add ... by` is
/// a different path through most printers: the group's answer is handed back to
/// every row in it, through `transform` in pandas and a window everywhere else.
/// pandas had no word for `join_rows` there and panicked rather than refusing,
/// and nothing walked that path to see it.
#[test]
fn every_aggregate_is_spelled_in_a_grouped_add_by_every_backend() {
    for f in vocabulary::FUNCTIONS
        .iter()
        .filter(|f| f.kind == vocabulary::Kind::Aggregate)
    {
        let summarized = pipeline_using(f);
        let (_, call) = summarized.split_once(" as ").expect("an aggregate is summarized");
        let pipeline = format!("sales then sort [revenue] then add [answer] as {call} by [region]");
        for name in backend::names() {
            let result = compile(&pipeline, &schema(), name);
            assert!(
                result.is_ok(),
                "the `{name}` backend cannot write `{}` in a grouped `add`: {}",
                f.name,
                result.err().map(|d| d.message).unwrap_or_default()
            );
        }
    }
}

/// One well-formed sentence per verb.
///
/// Written as data rather than as a second list of verbs: the assertion in
/// `every_verb_parses` is what forces this table to stay complete, and more than
/// one test walks it, so a verb added to the vocabulary is covered everywhere at
/// once rather than wherever somebody remembered.
fn verb_sentences() -> &'static [(&'static str, &'static str)] {
    &[
        ("keep", r#"sales then keep where [revenue] > 1"#),
        ("pick", r#"sales then pick [region]"#),
        ("add", r#"sales then add [x] as [revenue] - [cost]"#),
        ("summarize", r#"sales then summarize [n] as row_count()"#),
        ("sort", r#"sales then sort [revenue] descending"#),
        ("take", r#"sales then take 3"#),
        // Always after a sort, which is the one rule that sets it apart from
        // `take`: a table has no far end until something says which way it runs.
        ("take_last", r#"sales then sort [revenue] then take_last 3"#),
        ("join", r#"sales then join products by [region]"#),
        ("add_rows", r#"sales then pick [region] then add_rows products"#),
        // Two columns, always: one on its own has no combinations to make, so
        // the shortest legal sentence here is the two-column one.
        ("add_combinations", r#"sales then add_combinations [region, product]"#),
        ("drop_duplicates", r#"sales then drop_duplicates"#),
        ("rename", r#"sales then rename [area] as [region]"#),
        ("drop_missing", r#"sales then drop_missing [region]"#),
        ("fill_missing", r#"sales then fill_missing [region] as "none""#),
        ("lengthen", r#"sales then lengthen [revenue, cost]"#),
        // `widen` reads the names out of one column and the values out of
        // another, so it needs a table shaped like one something has lengthened.
        // `region` holds the names and `revenue` the values, which leaves
        // `product` to say which rows go together.
        //
        // **It declares what it makes, and it has to here.** A bare `widen` is a
        // sentence Spark cannot write, which is a decision rather than a defect
        // (§4.5.5), so the one sentence shared by every walker of this table is
        // the one every backend can render. The bare form is covered in
        // `reshape.rs`, and the refusal itself in
        // `spark_refuses_the_one_sentence_it_cannot_write`.
        ("widen", r#"sales then pick [product, region, revenue] then widen name [region], value [revenue] giving [West, East]"#),
    ]
}

/// Every verb the grammar declares must actually parse.
///
/// The list and the parser are two statements of the same fact, and a verb in
/// one and not the other is the shape where a chapter documents something that
/// was never built.
#[test]
fn every_verb_parses() {
    let sentences = verb_sentences();

    // `join` is the only verb that names a second table, so it is the only one
    // that needs anything beyond the head schema. Describing it for every verb
    // costs nothing and keeps the loop one loop.
    let others = god_core::check::Tables::new([(
        "products",
        // Just the one column, so `add_rows` has a table it can legally stack
        // against after a `pick`, and `join` still has a key to match on.
        Schema::new([("region", Type::Text)]),
    )]);

    for verb in vocabulary::VERBS {
        let found = sentences.iter().find(|(v, _)| v == verb).unwrap_or_else(|| {
            panic!("`{verb}` is in the vocabulary and has no sentence in this test")
        });
        let result = god_core::compile_tables(found.1, &schema(), &others, "sql");
        assert!(
            result.is_ok(),
            "`{verb}` is in the vocabulary and will not parse: {}",
            result.err().map(|d| d.message).unwrap_or_default()
        );
    }

    assert_eq!(
        sentences.len(),
        vocabulary::VERBS.len(),
        "this test has a sentence for a verb the vocabulary does not have"
    );
}

/// Every verb the grammar declares must draw a band.
///
/// **This lives here rather than beside the drawing's own tests because the
/// table of sentences lives here.** A second copy of it would go stale the day a
/// verb is added, which is the failure this whole file exists to prevent, and a
/// drawing that quietly omits a step is the worst kind of wrong: it looks
/// finished.
#[test]
fn every_verb_draws_a_band() {
    let others = god_core::check::Tables::new([(
        "products",
        Schema::new([("region", Type::Text)]),
    )]);

    for (verb, sentence) in verb_sentences() {
        let plan = parse::parse(sentence).expect("the sentence for this verb parses");
        let drawn = god_core::draw::ladder(&plan, sentence, &schema(), &others);
        let bands = drawn.lines().filter(|l| l.starts_with('├') || l.starts_with('└')).count();
        assert_eq!(
            bands,
            plan.steps.len(),
            "`{verb}` has {} steps and the drawing shows {bands} of them:\n{drawn}",
            plan.steps.len()
        );
    }
}

/// No word may hold two roles.
///
/// A name that is a verb in one place and a function in another is a rule a
/// reader has to learn twice, and it is the defect that an audit catches and
/// reading never does.
#[test]
fn no_name_holds_two_roles() {
    let names = vocabulary::all_names();
    for (i, name) in names.iter().enumerate() {
        assert!(
            !names[..i].contains(name),
            "`{name}` appears twice in the vocabulary, in two different roles"
        );
    }
}

/// The plan has to agree with the vocabulary about what each function *is*.
///
/// Three kinds and two questions the plan can answer, so this checks both:
/// whether a value collapses a group, and whether it answers once per row. A
/// disagreement here is what lets a window slip into a `summarize`, or an
/// aggregate be refused from one.
#[test]
fn the_plan_agrees_with_the_vocabulary_about_every_kind() {
    for f in vocabulary::FUNCTIONS {
        let plan = parse::parse(&pipeline_using(f)).expect("a legal sentence");
        // The step holding the value, whichever step that is: a window sentence
        // carries a `sort` in front of its `add`.
        let value = plan
            .steps
            .iter()
            .find_map(|step| match step {
                god_core::plan::Step::Summarize { values, .. }
                | god_core::plan::Step::Add { values, .. } => Some(&values[0].value),
                _ => None,
            })
            .expect("the sentence makes a value");

        assert_eq!(
            value.aggregates(),
            f.kind == Kind::Aggregate,
            "`{}` is {:?} in the vocabulary and the plan disagrees about collapsing",
            f.name,
            f.kind
        );
        assert_eq!(
            value.windows(),
            f.kind == Kind::Window,
            "`{}` is {:?} in the vocabulary and the plan disagrees about windowing",
            f.name,
            f.kind
        );
    }
}

// -- the round trip --------------------------------------------------------

/// Text becomes a plan and a plan becomes text, and doing both changes nothing.
///
/// **The comparison is between the two plans, not between the two strings.**
/// Comparing the printed pipeline to itself printed twice only proves the
/// printer is consistent: one that drops the same clause on every pass drops it
/// on both, the two strings agree perfectly, and the sentence quietly means less
/// than it did. That hole was found by deliberately breaking the printer and
/// watching this test stay green, which is the reason it is written this way.
#[test]
fn a_pipeline_survives_being_written_back_out() {
    let pipelines = [
        r#"sales then keep where [region] is "West""#,
        r#"sales then keep where [region] is not "West""#,
        r#"sales then keep where [cost] is missing"#,
        r#"sales then keep where [cost] is not missing"#,
        r#"sales then keep where [region] is in {"West", "East"}"#,
        r#"sales then add [name] as look_up([region], "W", "West", "E", "East", otherwise [region])"#,
        r#"sales then add [flag] as look_up([revenue], 0, "none", otherwise "some")"#,
        r#"sales then add [cleaned] as look_up([region], "", missing, otherwise [region])"#,
        r#"sales then keep where [region] is not in {"West"}"#,
        r#"sales then keep where not ([revenue] > 1)"#,
        r#"sales then keep where [revenue] > 1 and [cost] < 2 or [region] is "West""#,
        r#"sales then add [x] as [revenue] - [cost] * 2"#,
        r#"sales then add [x] as ([revenue] - [cost]) * 2"#,
        r#"sales then add [share] as total([revenue]) by [product]"#,
        r#"sales then summarize [a] as total([revenue]), [b] as row_count() by [region, product]"#,
        r#"sales then sort [revenue] descending, [cost]"#,
        r#"sales then pick all_but [cost]"#,
        r#"sales then take 10"#,
        r#"sales then keep where [revenue] > 1.5"#,
        r#"sales then keep where [region] is "it's quoted""#,
        r#"sales then lengthen [revenue, cost]"#,
        r#"sales then lengthen [revenue, cost] as name [thing], value [amount]"#,
        r#"sales then lengthen all_but [region, product, anything]"#,
        // **`widen` writes its `by` out here**, because the checker fills it in
        // where the caller left it out and what comes back is the settled
        // sentence. A pipeline that left it out would print with it and so would
        // not survive this comparison — which is a property of every clause the
        // checker settles, and the reason `join` is not in this list either.
        r#"sales then pick [product, region, revenue] then widen name [region], value [revenue] by [product]"#,
        r#"sales then pick [product, region, revenue] then widen name [region], value average([revenue]) by [product] missing 0 giving [West, East]"#,
    ];

    for pipeline in pipelines {
        let printed = show_as_god(pipeline);

        let before = parse::parse(pipeline).expect("a legal sentence");
        let after = parse::parse(&printed).expect("what was printed is legal");
        assert_eq!(
            after.without_spans(),
            before.without_spans(),
            "\n  writing this out changed what it means\n  from: {pipeline}\n  to:   {printed}"
        );

        // And printing is stable, so a saved pipeline does not drift each time
        // it passes through.
        assert_eq!(show_as_god(&printed), printed, "\n  from: {pipeline}");
    }
}

fn show_as_god(pipeline: &str) -> String {
    match compile(pipeline, &schema(), "god") {
        Ok(c) => c.text,
        Err(d) => panic!("\n{}\n", d.render(pipeline)),
    }
}

// -- what a reader is handed -----------------------------------------------

/// The whole pitch, in one assertion: a sentence in the grammar, and the same
/// sentence in a language the reader already uses.
#[test]
fn the_pipeline_reads_as_dplyr() {
    let pipeline = r#"sales
         then keep where [region] is "West"
         then add [margin] as [revenue] - [cost]
         then summarize [margin] as total([margin]), [orders] as row_count() by [product]
         then sort [margin] descending
         then take 10"#;

    assert_eq!(
        compile(pipeline, &schema(), "dplyr").unwrap().text,
        "sales |>\n\
         \x20 filter((region == \"West\")) |>\n\
         \x20 mutate(margin = (revenue - cost)) |>\n\
         \x20 summarise(margin = if (all(is.na(margin))) margin[NA_integer_] else sum(margin, na.rm = TRUE), orders = n(), .by = product) |>\n\
         \x20 arrange(desc(margin)) |>\n\
         \x20 head(10)"
    );
}

/// **The order the query settles is said again in dplyr.** The query sorts by
/// the columns that identify a row after a grouped `summarize`,
/// `drop_duplicates`, `lengthen` and `widen ... by`, and dplyr keeps the order
/// rows arrived in, so `summarise(.by = )` handed groups back in first-seen
/// order and a `take` after it took a different group: `West` where the query
/// took `East`. Found by the 2026-09-30 code review; the parity harness
/// compared rows as a set until 2026-10-01 and could not see it.
#[test]
fn printed_dplyr_restates_the_order_the_query_settles() {
    for (sentence, restated) in [
        ("sales then summarize [n] as row_count() by [region] then take 1", "arrange(region)"),
        ("sales then drop_duplicates", "arrange(region, product, revenue, cost, anything)"),
        ("sales then lengthen [revenue, cost] as name [measure], value [amount]", "arrange(region, product, anything, measure, amount)"),
        ("sales then widen name [product], value [revenue] by [region] giving [a, b] then take 1", "arrange(region)"),
    ] {
        let text = compile(sentence, &schema(), "dplyr").unwrap().text;
        assert!(text.contains(restated), "{sentence}\nwanted {restated}\n{text}");
    }
    let then_sorted = compile(
        "sales then summarize [n] as row_count() by [region] then sort [n]",
        &schema(),
        "dplyr",
    )
    .unwrap()
    .text;
    assert_eq!(
        then_sorted.matches("arrange(").count(),
        1,
        "a sort straight after is the order, and one arrange says it:\n{then_sorted}"
    );
}

#[test]
fn a_column_name_r_cannot_write_bare_gets_backticks() {
    let schema = Schema::new([("order id", Type::Number)]);
    assert_eq!(
        compile("orders then sort [order id]", &schema, "dplyr").unwrap().text,
        "orders |>\n  arrange(`order id`)"
    );
}

/// A column may be called anything at all, including a word the grammar uses.
/// Inside brackets it is a column, always — which is the rule that lets the
/// grammar keep plain words without forbidding anyone from using them.
#[test]
fn a_column_may_be_named_after_a_verb() {
    let schema = Schema::new([("sort", Type::Number), ("then", Type::Text)]);
    let compiled = compile(
        r#"t then keep where [then] is "x" then sort [sort] descending"#,
        &schema,
        "sql",
    )
    .expect("a column called `sort` is a column");
    assert!(compiled.text.contains(r#""sort" DESC"#), "{}", compiled.text);
    assert!(compiled.text.contains(r#""then" = 'x'"#), "{}", compiled.text);
}

/// A `%` in the value is a percent sign, not "anything at all".
///
/// **`LIKE` gives the value's own characters a second meaning**, so a pattern
/// built by pasting it together is wrong the moment someone searches for a
/// percentage or an underscore. The failure is silent: the query runs and
/// matches too much.
#[test]
fn a_wildcard_in_the_value_is_escaped() {
    let sql = match compile(r#"sales then keep where [region] contains "100%""#, &schema(), "sql") {
        Ok(c) => c.text,
        Err(d) => panic!("\n{}\n", d.render("")),
    };
    assert!(sql.contains(r"'%100\%%'"), "the percent is escaped: {sql}");
    assert!(sql.contains(r"ESCAPE '\'"), "and the escape is declared: {sql}");

    let underscore =
        compile(r#"sales then keep where [region] starts with "a_b""#, &schema(), "sql")
            .expect("a legal sentence")
            .text;
    assert!(underscore.contains(r"'a\_b%'"), "the underscore too: {underscore}");
}

/// The two dialects, and the difference that decides whether the answer is right
/// rather than whether the query runs.
///
/// **`SELECT "region"` is a column on DuckDB and the text `'region'` on Spark.**
/// So the wrong quote does not fail: it returns the column's own name once per
/// row, for every row, and the query reads perfectly. That is why this is
/// asserted here and why `parity/spark.py` compares tables on two engines rather
/// than checking that a query parsed.
#[test]
fn the_two_sql_dialects_differ_where_they_have_to() {
    let sentence = r#"sales then pick all_but [cost] then keep where [region] starts with "W""#;
    let duck = compile(sentence, &schema(), "sql").expect("legal").text;
    let spark = compile(sentence, &schema(), "spark").expect("legal").text;

    assert!(duck.contains("\"region\""), "DuckDB quotes an identifier with double quotes:\n{duck}");
    assert!(spark.contains("`region`"), "Spark quotes an identifier with backticks:\n{spark}");
    assert!(!spark.contains('"'), "a double quote in Spark's output is a text value, not a column:\n{spark}");

    assert!(duck.contains("EXCLUDE"), "{duck}");
    assert!(spark.contains("EXCEPT") && !spark.contains("EXCLUDE"), "{spark}");

    // A backslash is a backslash on one engine and an escape on the other, so
    // the escape character `starts with` emits has to be written twice for Spark.
    assert!(duck.contains(r"ESCAPE '\'"), "{duck}");
    assert!(spark.contains(r"ESCAPE '\\'"), "{spark}");
}

/// Where an engine cannot say what a sentence means, it says so.
///
/// This is §3.1's rule reaching the backends: a quiet difference between engines
/// is the one outcome the design is against, because it is the one nobody sees.
#[test]
fn spark_refuses_the_one_sentence_it_cannot_write() {
    let schema = Schema::new([
        ("student", Type::Text),
        ("question", Type::Text),
        ("mark", Type::Number),
    ]);
    let bare = "marks then widen name [question], value [mark] by [student]";
    let declared =
        "marks then widen name [question], value [mark] by [student] giving [q1, q2]";

    // DuckDB works the values out for itself, so the bare form is fine there.
    assert!(compile(bare, &schema, "sql").is_ok());

    let Err(refusal) = compile(bare, &schema, "spark") else {
        panic!("Spark cannot write this sentence and did not say so");
    };
    assert!(
        refusal.message.contains("giving [q1, q2, q3]"),
        "the refusal has to name the fix: {}",
        refusal.message
    );

    // And the fix is a clause the grammar already had, rather than anything new.
    let written = compile(declared, &schema, "spark").expect("declared is writable").text;
    let duck = compile(declared, &schema, "sql").expect("declared is writable").text;
    // `raise_error(` contains `error(`, so the two are told apart by the word
    // each engine actually uses rather than by a substring of one of them.
    assert!(written.contains("raise_error("), "Spark spells this `raise_error`: {written}");
    assert!(duck.contains("error(") && !duck.contains("raise_error("), "DuckDB spells this `error`: {duck}");
}

/// Every `ORDER BY` either dialect writes says where the missing values go.
///
/// **A bare `ORDER BY` means two different things.** DuckDB puts the absent
/// rows last in both directions; Spark puts them first ascending and last
/// descending. So the same sentence, run on the two engines god executes on,
/// answered differently whenever a sort key or a grouping column had a hole in
/// it — measured through god before this was fixed: `rank([x])` over
/// `10, missing, 30, 20` came back `1, 4, 3, 2` on DuckDB and `2, 1, 4, 3` on
/// Spark, and `summarize [n] as row_count() by [g]` returned its groups in
/// opposite orders.
///
/// **This walks the vocabulary rather than a list of the places it went
/// wrong**, because the places were the point: the window renderers were known,
/// and `summarize`, `drop_duplicates`, `lengthen` and `widen` were not. A verb
/// or a function added later gets this check for free, which is the only kind
/// worth having.
#[test]
fn every_ordering_says_where_the_missing_values_go() {
    let others = god_core::check::Tables::new([("products", Schema::new([("region", Type::Text)]))]);

    // **Every shape that writes an ordering, and the grouped forms are the
    // point.** The first version of this test walked `verb_sentences()` alone
    // and passed with the defect deliberately put back, because that table's
    // `summarize` has no `by` and so writes no ordering at all. A guard that
    // cannot fail is worse than none, so each sentence here is required to
    // produce one.
    let ordering_shapes = [
        ("sort", r#"sales then sort [revenue]"#),
        ("sort missing first", r#"sales then sort [revenue] missing first"#),
        ("summarize by", r#"sales then summarize [n] as row_count() by [region]"#),
        ("drop_duplicates", r#"sales then drop_duplicates"#),
        ("take_last", r#"sales then sort [revenue] then take_last 3"#),
        ("take by", r#"sales then sort [revenue] then take 1 by [region]"#),
        ("take with ties", r#"sales then sort [revenue] then take 1 with ties"#),
        ("lengthen", r#"sales then lengthen [revenue, cost]"#),
        (
            "widen",
            r#"sales then pick [product, region, revenue] then widen name [region], value [revenue] giving [West, East]"#,
        ),
        ("rank", r#"sales then add [r] as rank([revenue])"#),
        ("row_number", r#"sales then sort [revenue] then add [n] as row_number()"#),
        ("previous", r#"sales then sort [revenue] then add [p] as previous([cost])"#),
        (
            "running_total",
            r#"sales then sort [revenue] then add [t] as running_total([cost])"#,
        ),
        (
            "rolling",
            r#"sales then sort [revenue] then add [m] as rolling(average([cost]), 3)"#,
        ),
        ("latest", r#"sales then sort [revenue] then add [l] as latest([cost])"#),
    ];

    // Each clause runs to the parenthesis that closes it, or to the end of the
    // query. That is enough: nothing the grammar writes puts a `(` of its own
    // inside an `ORDER BY`.
    fn orderings(text: &str) -> Vec<&str> {
        text.match_indices("ORDER BY ")
            .map(|(at, _)| {
                let rest = &text[at..];
                &rest[..rest.find(')').unwrap_or(rest.len())]
            })
            .collect()
    }

    for dialect in ["sql", "spark"] {
        for (what, sentence) in ordering_shapes {
            let compiled = god_core::compile_tables(sentence, &schema(), &others, dialect)
                .unwrap_or_else(|d| panic!("`{what}` will not render as {dialect}: {}", d.message));
            let found = orderings(&compiled.text);
            assert!(
                !found.is_empty(),
                "`{what}` wrote no `ORDER BY` at all as {dialect}, so this test is \
                 no longer reaching the thing it checks:\n{}",
                compiled.text
            );
            for clause in found {
                assert!(
                    clause.contains("NULLS"),
                    "`{what}` wrote an `ORDER BY` with no placement as {dialect}, so the \
                     two dialects order its missing values differently:\n  {clause}\n\
                     in:\n{}",
                    compiled.text
                );
            }
        }

        // And the whole vocabulary besides, so a function added later is covered
        // wherever it happens to write an ordering.
        for f in vocabulary::FUNCTIONS {
            if let Ok(compiled) = compile(&pipeline_using(f), &schema(), dialect) {
                for clause in orderings(&compiled.text) {
                    assert!(
                        clause.contains("NULLS"),
                        "`{}` wrote an `ORDER BY` with no placement as {dialect}:\n  {clause}",
                        f.name
                    );
                }
            }
        }
    }
}

/// No verb may write a double-quoted identifier into Spark's dialect.
///
/// **This is the cheap half of the guard against the defect that does not
/// fail.** Spark reads `"region"` as the text `'region'` rather than as a
/// column, so a query with one in it parses, runs, returns the right number of
/// rows, and puts the column's own name in every cell of that column. Nothing
/// throws. `parity/spark.py` catches it by comparing tables across two engines,
/// and that needs pyspark and a JVM; this catches the same class in the default
/// suite, needing neither.
///
/// It walks the same sentence-per-verb table `every_verb_parses` does, so a verb
/// added tomorrow is covered here without anyone remembering to come back.
#[test]
fn spark_never_writes_a_double_quoted_identifier() {
    let others = god_core::check::Tables::new([("products", Schema::new([("region", Type::Text)]))]);

    for (verb, sentence) in verb_sentences() {
        let compiled = god_core::compile_tables(sentence, &schema(), &others, "spark")
            .unwrap_or_else(|d| panic!("`{verb}` will not render as Spark: {}", d.message));
        assert!(
            !outside_text_values(&compiled.text).contains('"'),
            "`{verb}` wrote a double quote into Spark's dialect, where it is a text value \
             rather than a column, so the query would run and answer wrongly:\n{}",
            compiled.text
        );
    }

    // And the same for every function, since a function is where a quote is most
    // likely to be hand-written into a format string.
    for f in vocabulary::FUNCTIONS {
        let sentence = pipeline_using(f);
        let compiled = compile(&sentence, &schema(), "spark")
            .unwrap_or_else(|d| panic!("`{}` will not render as Spark: {}", f.name, d.message));
        assert!(
            !outside_text_values(&compiled.text).contains('"'),
            "`{}` wrote a double quote into Spark's dialect:\n{}",
            f.name,
            compiled.text
        );
    }

    // **A conversion of text is written apart, with a refusal inside it**
    // (2026-12-09), so the sentences above, whose column has no kind, never
    // reach it. A double quote inside a text value is a character of the
    // message, and is what the refusal quotes a value with.
    for sentence in [
        "sales then add [answer] as to_number([region])",
        "sales then add [answer] as to_date([region])",
    ] {
        let compiled = compile(sentence, &schema(), "spark").unwrap();
        assert!(compiled.text.contains("raise_error("), "{sentence} wrote no refusal:\n{}", compiled.text);
        assert!(
            !outside_text_values(&compiled.text).contains('"'),
            "{sentence} wrote a double quote into Spark's dialect:\n{}",
            compiled.text
        );
    }
}

/// The query with every text value taken out, as Spark's dialect writes one:
/// a single quote either side, a doubled one inside, and a backslash before
/// the character it escapes.
fn outside_text_values(sql: &str) -> String {
    let mut out = String::new();
    let mut chars = sql.chars().peekable();
    let mut inside = false;
    while let Some(c) = chars.next() {
        if !inside {
            if c == '\'' {
                inside = true;
            } else {
                out.push(c);
            }
            continue;
        }
        match c {
            '\\' => {
                chars.next();
            }
            '\'' if chars.peek() == Some(&'\'') => {
                chars.next();
            }
            '\'' => inside = false,
            _ => {}
        }
    }
    out
}
