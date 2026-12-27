//! A column whose name a bare bracket cannot hold, written in quotes inside it.
//!
//! A bare bracket trims the spaces around a name, splits at a comma and ends at
//! `]`, so a column called `price (USD, net)` or ` revenue` reached the engine
//! whole and could not be named in any sentence. Each piece of a bracket may now
//! be a `"…"`, whose contents are the name exactly (§2.3).

use god_core::backend;
use god_core::{compile, Schema, Type};

fn odd() -> Schema {
    Schema::new([
        ("region", Type::Text),
        (" revenue", Type::Number),
        ("price (USD, net)", Type::Number),
        ("a]b", Type::Text),
    ])
}

fn written(pipeline: &str, backend: &str) -> String {
    compile(pipeline, &odd(), backend)
        .unwrap_or_else(|d| panic!("refused:\n{pipeline}\n{}", d.message))
        .text
}

fn refusal(pipeline: &str) -> String {
    match compile(pipeline, &odd(), "sql") {
        Ok(_) => panic!("this was accepted, and should not have been:\n{pipeline}"),
        Err(d) => d.message,
    }
}

#[test]
fn a_quoted_name_is_one_column_spelled_exactly() {
    let sql = written(r#"sales then pick [region, "price (USD, net)", " revenue", "a]b"]"#, "sql");
    assert!(sql.contains(r#"SELECT "region", "price (USD, net)", " revenue", "a]b" FROM"#), "{sql}");
}

#[test]
fn spaces_around_a_quoted_name_are_not_part_of_it() {
    let tight = written(r#"sales then pick ["price (USD, net)",region]"#, "sql");
    let loose = written(r#"sales then pick [  "price (USD, net)"  ,  region  ]"#, "sql");
    assert_eq!(tight, loose);
}

#[test]
fn a_quote_inside_a_bare_name_is_still_part_of_it() {
    // Only a piece that begins with `"` is a quoted name.
    let schema = Schema::new([(r#"say "hi""#, Type::Text)]);
    let sql = compile(r#"sales then pick [say "hi"]"#, &schema, "sql").unwrap().text;
    assert!(sql.contains(r#""say ""hi""""#), "{sql}");
}

/// The god printer writes a name in quotes only where a bare piece would read
/// it back as something else, so what it prints is a sentence it can read.
#[test]
fn the_god_printer_quotes_only_what_needs_it_and_reads_back_as_itself() {
    let sentence = r#"sales then keep where [" revenue"] > 15 then add ["net, after"] as ["price (USD, net)"] * 2 by [region] then sort ["a]b"] descending then pick [region, "net, after"]"#;
    let printed = written(sentence, "god");
    for quoted in [r#"[" revenue"]"#, r#"["net, after"]"#, r#"["price (USD, net)"]"#, r#"["a]b"]"#] {
        assert!(printed.contains(quoted), "expected {quoted} in:\n{printed}");
    }
    assert!(printed.contains("by [region]"), "a plain name stays plain:\n{printed}");
    assert_eq!(written(&printed, "god"), printed, "printed text must read back as itself");
}

#[test]
fn every_backend_writes_a_quoted_name() {
    let sentence = r#"sales then add ["net, after"] as ["price (USD, net)"] * 2 then sort [" revenue"] then pick [region, "net, after"]"#;
    for name in backend::names() {
        let text = written(sentence, name);
        assert!(text.contains("net, after"), "`{name}` lost the name:\n{text}");
    }
}

/// Printed dplyr wrote the new name in `rename` and `fill_missing`, and the keys
/// of a join, as they were, so `rename(gross, before = revenue)` was two
/// arguments. A sentence could not name such a column until quotes, which is
/// how the corpus found it.
#[test]
fn printed_dplyr_backticks_every_name_it_writes() {
    let others = god_core::check::Tables::new([(
        "products",
        Schema::new([("a]b", Type::Text), ("maker", Type::Text)]),
    )]);
    let sentence = r#"sales then drop_missing [" revenue"] then rename ["gross, before"] as [" revenue"] then fill_missing ["price (USD, net)"] as 0 then join products by ["a]b"]"#;
    let text = god_core::compile_tables(sentence, &odd(), &others, "dplyr")
        .unwrap_or_else(|d| panic!("refused: {}", d.message))
        .text;
    for written in [
        "drop_na(` revenue`)",
        "rename(`gross, before` = ` revenue`)",
        "`price (USD, net)` = coalesce(`price (USD, net)`, 0)",
        "join_by(`a]b`)",
    ] {
        assert!(text.contains(written), "expected {written} in:\n{text}");
    }
}

#[test]
fn an_unclosed_quoted_name_is_named() {
    assert_eq!(
        refusal(r#"sales then pick ["price (USD, net)]"#),
        "this quoted name is never closed. Add a `\"` after the column's name, before the `]`"
    );
}

#[test]
fn a_quoted_name_is_the_whole_of_its_piece() {
    assert_eq!(
        refusal(r#"sales then pick ["price" (USD)]"#),
        "a quoted name ends at its second `\"`, and is the whole of its place in the bracket. Follow it with `]`, or with `,` and the next name. A name that needs quotes and holds a `\"` of its own cannot be written in a bracket at all: rename that column in R, Python or Julia before the pipeline"
    );
}

#[test]
fn an_empty_quoted_name_is_an_empty_bracket() {
    assert_eq!(
        refusal(r#"sales then pick [""]"#),
        "a column bracket is empty. Write the column's name between the brackets"
    );
}

#[test]
fn a_misspelling_near_a_name_that_needs_quotes_suggests_the_quotes() {
    assert_eq!(
        refusal("sales then keep where [revenue] > 15"),
        "there is no column called `revenue`. Did you mean `[\" revenue\"]`? That name begins or ends \
         with a space or holds a comma or a bracket, so it is written in quotes. \
         The table has: region, \" revenue\", \"price (USD, net)\", \"a]b\""
    );
}

#[test]
fn a_name_that_needs_quotes_and_holds_one_is_sent_to_the_host() {
    // A name that begins with a quote needs quotes, and cannot have them.
    let schema = Schema::new([(r#""revenue""#, Type::Number)]);
    let said = match compile("sales then pick [revenue]", &schema, "sql") {
        Ok(_) => panic!("accepted"),
        Err(d) => d.message,
    };
    assert!(
        said.contains("it would need quotes and it holds a double quote, so rename the column in R, Python or Julia"),
        "{said}"
    );
}

/// **Printed PySpark fences a name holding a dot wherever Spark reads the name
/// rather than taking it as it stands** (2026-12-06). Spark reads `a.b` there as
/// a field `b` inside a column `a`, so `F.max("a.b")` and `F.col("a.b")` were
/// both `UNRESOLVED_COLUMN`. A name with no dot is written exactly as before,
/// and where Spark takes a name as it stands, `withColumn`, `alias` and `drop`,
/// it stays bare: fenced there, `drop` dropped nothing.
#[test]
fn printed_pyspark_fences_a_dotted_name_where_spark_reads_it() {
    let schema = Schema::new([
        ("re.gion", Type::Text),
        ("a.b", Type::Number),
        ("k", Type::Number),
        ("revenue", Type::Number),
    ]);
    let printed = |sentence: &str| {
        compile(sentence, &schema, "pyspark")
            .unwrap_or_else(|d| panic!("refused:\n{sentence}\n{}", d.message))
            .text
    };
    let grouped = printed("sales then sort [k] then summarize [x.y] as first([revenue]), [c.d] as total([a.b]) by [re.gion]");
    for held in [
        ".withColumn(\"x.y\", F.first(F.col(\"revenue\")).over(Window.partitionBy(\"`re.gion`\")",
        ".groupBy(\"`re.gion`\").agg(F.max(\"`x.y`\").alias(\"x.y\"), F.sum(F.col(\"`a.b`\")).alias(\"c.d\"))",
        ".orderBy(F.col(\"`re.gion`\").asc_nulls_last())",
    ] {
        assert!(grouped.contains(held), "{held}\n  {grouped}");
    }
    let taken = printed("sales then drop_missing [a.b] then pick all_but [k] then sort [a.b] then take 1 by [re.gion]");
    for held in [
        ".dropna(subset=[\"`a.b`\"])",
        ".drop(\"k\")",
        ".orderBy(F.col(\"`a.b`\").asc_nulls_last())",
        "Window.partitionBy(\"`re.gion`\").orderBy(F.col(\"`a.b`\").asc_nulls_last())",
    ] {
        assert!(taken.contains(held), "{held}\n  {taken}");
    }
    let plain = printed("sales then sort [k] then summarize [s] as total([revenue]) by [k]");
    assert!(plain.contains(".groupBy(\"k\").agg(F.sum(F.col(\"revenue\")).alias(\"s\"))") && !plain.contains('`'), "{plain}");
}
