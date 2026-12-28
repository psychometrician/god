//! What the grammar refuses, and exactly what it says.
//!
//! **Every message here is asserted word for word.** A refusal that is only
//! checked for "an error happened" can be reworded into nonsense, or stop being
//! reachable at all, and nothing notices — the sibling project carried a refusal
//! that nothing had triggered for the life of the project. Asserting the words
//! means the test fails when the message changes, which is the point: changing
//! what the grammar says to a person should take a deliberate edit.
//!
//! Each case is written as the pipeline someone would actually type, so the
//! suite doubles as the list of mistakes the grammar knows how to talk about.

use god_core::{compile, Schema, Type};

fn sales() -> Schema {
    Schema::new([
        ("region", Type::Text),
        ("product", Type::Text),
        ("revenue", Type::Number),
        ("cost", Type::Number),
        ("ordered_on", Type::Date),
    ])
}

/// Compile, expect a refusal, and hand back what it said.
fn refusal(pipeline: &str) -> String {
    match compile(pipeline, &sales(), "sql") {
        Ok(_) => panic!("this was accepted, and should not have been:\n{pipeline}"),
        Err(d) => d.message,
    }
}

fn assert_refused(pipeline: &str, expected: &str) {
    let actual = refusal(pipeline);
    assert_eq!(actual, expected, "\n  pipeline: {pipeline}");
}

/// The vocabulary as a message lists it, walked rather than written out.
///
/// **Three assertions in this file used to hold these lists as literal text**,
/// which is the failure `vocabulary.rs` warns about in its own header: a test
/// that restates the vocabulary stops covering it the moment the vocabulary
/// moves. Renaming `rows()` to `row_count()` broke two of them, and the break
/// carried no information, because nothing was wrong.
///
/// Building the list here keeps the rest of each message asserted word for word,
/// which is this suite's whole point. What must not drift silently is the
/// **wording**; what must not go stale is the **list**. The pair of tests below
/// is what stops this from becoming a tautology: they check the refusal really
/// does name every word there is.
fn verbs() -> String {
    god_core::vocabulary::VERBS.join(", ")
}

fn functions() -> String {
    god_core::vocabulary::FUNCTIONS
        .iter()
        .map(|f| f.name)
        .collect::<Vec<_>>()
        .join(", ")
}

#[test]
fn an_unknown_verb_names_every_verb_there_is() {
    // Enumerates the table rather than restating it, so a verb added later is
    // covered on the day it is added rather than the day someone remembers to
    // widen a list here.
    let message = refusal(r#"sales then frobnicate [x]"#);
    for verb in god_core::vocabulary::VERBS {
        assert!(message.contains(verb), "the refusal never names `{verb}`:\n  {message}");
    }
}

#[test]
fn an_unknown_function_names_every_function_there_is() {
    let message = refusal(r#"sales then summarize [n] as frobnicate([revenue])"#);
    for function in god_core::vocabulary::FUNCTIONS {
        assert!(
            message.contains(function.name),
            "the refusal never names `{}`:\n  {message}",
            function.name
        );
    }
}

// -- columns ---------------------------------------------------------------

#[test]
fn an_unknown_column_names_the_nearest_one_and_lists_the_rest() {
    assert_refused(
        r#"sales then keep where [reveune] > 100"#,
        "there is no column called `reveune`. Did you mean `revenue`? The table has: region, product, revenue, cost, ordered_on",
    );
}

#[test]
fn an_unknown_column_that_is_nothing_like_a_real_one_offers_no_guess() {
    // A wrong suggestion is worse than none: it sends someone to check a column
    // that was never the one they wanted.
    assert_refused(
        r#"sales then keep where [quarterly_forecast] > 100"#,
        "there is no column called `quarterly_forecast`. The table has: region, product, revenue, cost, ordered_on",
    );
}

#[test]
fn a_column_is_checked_against_the_step_that_reaches_it_not_the_original_table() {
    // `margin` exists by step three, and `cost` is gone by then. Checking against
    // the original table would accept this, run it, and fail in the engine.
    assert_refused(
        r#"sales
             then add [margin] as [revenue] - [cost]
             then pick [product, margin]
             then keep where [cost] > 10"#,
        "there is no column called `cost`. The table has: product, margin",
    );
}

// -- verbs and functions ---------------------------------------------------

#[test]
fn a_verb_of_another_library_names_the_grammars() {
    assert_refused(
        r#"sales then filter where [revenue] > 100"#,
        "`filter` is not one of the verbs. The grammar's word for it is `keep`: `keep where [revenue] > 100`",
    );
}

#[test]
fn a_misspelled_verb_is_guessed() {
    assert_refused(
        r#"sales then sumarize [n] as row_count()"#,
        &format!(
            "`sumarize` is not one of the verbs. Did you mean `summarize`? The verbs are: {}",
            verbs()
        ),
    );
}

#[test]
fn an_unknown_function_names_the_nearest_one() {
    assert_refused(
        r#"sales then summarize [n] as amount([revenue])"#,
        &format!(
            "there is no function called `amount`. The grammar has: {}",
            functions()
        ),
    );
}

/// **Another library's word is told god's** (2026-11-14), with the reader's own
/// column in the example: `mean` was offered nothing, and `paste` was offered
/// `last`, the nearest spelling and the wrong word.
#[test]
fn another_librarys_function_is_told_the_grammars_word() {
    for (written, told) in [
        ("sum([revenue])", "there is no function called `sum`; the grammar's word for it is `total`: `total([revenue])`"),
        ("mean([revenue])", "there is no function called `mean`; the grammar's word for it is `average`: `average([revenue])`"),
        ("n()", "there is no function called `n`; the grammar's word for it is `row_count`: `row_count()`"),
        // numpy's own, as the Python binding writes them, and its `nan` forms,
        // which skip the holes as god's aggregates do (round 18)
        ("np.mean([revenue])", "there is no function called `np.mean`; the grammar's word for it is `average`: `average([revenue])`"),
        ("np.nansum([revenue])", "there is no function called `np.nansum`; the grammar's word for it is `total`: `total([revenue])`"),
        ("np.nanmax([revenue])", "there is no function called `np.nanmax`; the grammar's word for it is `largest`: `largest([revenue])`"),
        ("np.nanstd([revenue])", "there is no function called `np.nanstd`; the grammar's word for it is `standard_deviation`: `standard_deviation([revenue])`. It is the sample deviation, as R's `sd` and pandas' `.std()` are; numpy's is the population's, a little smaller"),
    ] {
        assert_refused(&format!("sales then summarize [x] as {written}"), told);
    }
    for (written, told) in [
        ("round([revenue], 2)", "there is no function called `round`; the grammar's word for it is `round_to`: `round_to([revenue], 2)`"),
        ("log10([revenue])", "there is no function called `log10`; the grammar's word for it is `log`: `log([revenue], 10)`"),
        ("substr([region], 1, 2)", "there is no function called `substr`; the grammar's word for it is `characters_from`: `characters_from([region], 1, 2)`"),
        ("datediff([ordered_on], [ordered_on])", "there is no function called `datediff`; the grammar's word for it is `days_between`: `days_between([ordered_on], [ordered_on])`. The earlier date goes first"),
    ] {
        assert_refused(&format!("sales then add [x] as {written}"), told);
    }
}

/// `nrow(patches)` asks how long a table is, and R answers that before the sentence runs.
#[test]
fn a_question_about_a_whole_table_is_not_told_a_word_for_rows() {
    assert_refused(
        "sales then keep where [cost] > nrow([region])",
        &format!("there is no function called `nrow`. The grammar has: {}", functions()),
    );
}

/// **The words of Julia, SQL and the rest that the engine did not know** (2026-12-26),
/// each with the reader's own columns and texts in the example, and each example
/// answering where the reader's call was refused.
#[test]
fn another_librarys_function_keeps_the_rest_of_the_readers_call() {
    for (written, word, example) in [
        ("maximum([revenue])", "largest", "largest([revenue])"),
        ("minimum([revenue])", "smallest", "smallest([revenue])"),
        ("nrow()", "row_count", "row_count()"),
    ] {
        let called = &written[..written.find('(').unwrap()];
        assert_refused(
            &format!("sales then summarize [x] as {written}"),
            &format!("there is no function called `{called}`; the grammar's word for it is `{word}`: `{example}`"),
        );
        let pasted = format!("sales then summarize [x] as {example}");
        assert!(compile(&pasted, &sales(), "sql").is_ok(), "the example was refused: {pasted}");
    }
    // Which values there are is a step, and how many is a word.
    assert_refused(
        "sales then summarize [x] as unique([region])",
        "there is no function called `unique`. Each value once is a step of its own, `drop_duplicates`: `then pick [region] then drop_duplicates`. How many there are is `unique_count([region])`",
    );
    for (written, word, example) in [
        ("mod([revenue], [cost])", "remainder", "remainder([revenue], [cost])"),
        ("uppercase([region])", "upper", "upper([region])"),
        ("toupper([region])", "upper", "upper([region])"),
        ("lowercase([region])", "lower", "lower([region])"),
        ("split_part([region], \"-\", 2)", "split_text", "split_text([region], \"-\", 2)"),
        ("replace([region], \"a.\", \"b\")", "replace_text", "replace_text([region], \"a.\", \"b\")"),
        ("gsub(\"a\", \"b\", [region])", "replace_text", "replace_text([region], \"a\", \"b\")"),
        ("coalesce([cost], [revenue], 0)", "first_present", "first_present([cost], [revenue], 0)"),
        ("Date([region], \"d/m/yyyy\")", "to_date", "to_date([region], \"day first\")"),
        ("parse([region])", "to_number", "to_number([region])"),
    ] {
        let called = &written[..written.find('(').unwrap()];
        assert_refused(
            &format!("sales then add [x] as {written}"),
            &format!("there is no function called `{called}`; the grammar's word for it is `{word}`: `{example}`"),
        );
        let pasted = format!("sales then add [x] as {example}");
        assert!(compile(&pasted, &sales(), "sql").is_ok(), "the example was refused: {pasted}");
    }
    // A pattern of R's is not a text, so it is not carried as one.
    assert_refused(
        r#"sales then add [x] as gsub("[aeiou]", "", [region])"#,
        "there is no function called `gsub`; the grammar's word for it is `replace_text`: `replace_text([region], \"...\", \"\")`. `replace_text` takes plain text, not a pattern",
    );
    // `split` gives every piece, and the word one of them.
    assert_refused(
        "sales then add [x] as split([region], \".\")",
        "there is no function called `split`; the grammar's word for it is `split_text`: `split_text([region], \".\", 1)`. The last number says which piece",
    );
}

/// **What takes more than one word, and where the two differ below zero** (2026-12-26).
#[test]
fn a_function_said_in_several_words_shows_them() {
    for (written, told) in [
        ("mode([region])", "there is no function called `mode`. The value that comes most often is found in three steps, and the first counts the rows of each: `then summarize [rows] as row_count() by [region] then sort [rows] descending then take 1`"),
        ("trunc([revenue])", "there is no function called `trunc`. The grammar says it with the words it has: `when([revenue] < 0, round_above([revenue]), otherwise round_below([revenue]))`"),
        ("fld([revenue], 7)", "there is no function called `fld`. The grammar says it with the words it has: `round_below([revenue] / 7)`"),
        ("div([revenue] + [cost], 7)", "there is no function called `div` (`÷` in Julia). The grammar says it with the words it has: `round_below(([revenue] + [cost]) / 7)`. It always goes down: -3.5 becomes -4, and `div` gives -3"),
        ("rem([revenue], 7)", "there is no function called `rem` (`%` in Julia); the grammar's word for it is `remainder`: `remainder([revenue], 7)`. Below zero the two differ: with -7 and 3 it answers 2, and the other -1"),
        ("quarterofyear([ordered_on])", "there is no function called `quarterofyear`. The grammar says it with the words it has: `round_above(month([ordered_on]) / 3)`"),
        ("max([revenue], 0)", "there is no function called `max`. Across the columns of each row, the grammar writes it out: `when([revenue] < 0, 0, otherwise [revenue])`"),
        ("dayofweek([ordered_on])", "there is no function called `dayofweek`; the grammar's word for it is `weekday`: `weekday([ordered_on])`. It counts from Monday, which is 1, to Sunday, which is 7"),
    ] {
        assert_refused(&format!("sales then add [x] as {written}"), told);
    }
    // The commonest value, by its three steps.
    let steps = "sales then summarize [rows] as row_count() by [region] then sort [rows] descending then take 1";
    assert!(compile(steps, &sales(), "sql").is_ok(), "the example was refused: {steps}");
    assert_refused(r#"sales then keep where occursin("es", [region])"#, "this question about text is written `[region] contains \"es\"`");
}

/// **The reader's own number is carried where the libraries agree on it**
/// (round 18's staging): `round([revenue], 1)` was shown `round_to([revenue],
/// 2)`. A column in that place, and a `substr` past the first character, where
/// R reads a last position and SQL a count, keep the pattern.
#[test]
fn another_librarys_function_keeps_the_readers_own_number() {
    for (name, args, word, example) in [
        ("round", "[revenue], 1", "round_to", "round_to([revenue], 1)"),
        ("round", "[revenue]", "round_to", "round_to([revenue], 0)"),
        ("round", "[revenue], -2", "round_to", "round_to([revenue], -2)"),
        ("pow", "[revenue], 3", "power", "power([revenue], 3)"),
        ("pow", "[revenue], 0.5", "power", "power([revenue], 0.5)"),
        ("left", "[product], 1", "first_characters", "first_characters([product], 1)"),
        ("right", "[product], 2", "last_characters", "last_characters([product], 2)"),
        ("str_sub", "[product], 3", "characters_from", "characters_from([product], 3)"),
    ] {
        assert_refused(
            &format!("sales then add [x] as {name}({args})"),
            &format!("there is no function called `{name}`; the grammar's word for it is `{word}`: `{example}`"),
        );
        // and the example, pasted where the reader's call was, answers
        let pasted = format!("sales then add [x] as {example}");
        assert!(compile(&pasted, &sales(), "sql").is_ok(), "the example was refused: {pasted}");
    }
}

#[test]
fn a_function_given_the_wrong_number_of_columns_says_how_many_it_takes() {
    assert_refused(
        r#"sales then summarize [n] as row_count([revenue])"#,
        "`row_count` takes no columns, and 1 was written",
    );
}

// -- the shapes people actually reach for ----------------------------------

#[test]
fn filtering_on_a_group_is_answered_with_the_sentence_that_works() {
    // The grammar does not have a second verb for it; it has an order of
    // steps, and the message is where that gets taught: the group's answer
    // made a column on each of its rows, and then the `keep` that reads it.
    // `summarize` was taught here, and it keeps one row per group, so the
    // rows the reader meant to keep were gone.
    assert_refused(
        r#"sales then keep where total([revenue]) > 100"#,
        "`keep` decides one row at a time, so it cannot ask about many rows at once. Make that answer a column first, with a `by` where each group has its own, then keep: `then add [total_revenue] as total([revenue]) then keep where [total_revenue] > 100`",
    );
}

#[test]
fn a_summarized_value_that_does_not_span_the_group_is_refused_with_the_fix() {
    assert_refused(
        r#"sales then summarize [r] as [revenue] by [product]"#,
        "`summarize` returns one row for each group, so `[r]` has to be a value that spans the group. Wrap it: `total([revenue])`, `average([revenue])`, `largest([revenue])`, or count the rows with `row_count()`",
    );
}

#[test]
fn keeping_on_something_that_is_not_a_question_says_what_to_do() {
    assert_refused(
        r#"sales then keep where [revenue]"#,
        "`keep` needs a question that is either yes or no, and this is a number. Compare it to something: `is`, `>`, `<`, or `is in {...}`",
    );
}

#[test]
fn totalling_text_is_refused() {
    // "this column" for a column, under a caret on the whole call, where
    // "this is text" read as the total being text (round 15); "this" for a
    // written value, which is no column to convert.
    assert_refused(
        r#"sales then summarize [r] as total([region])"#,
        "`total` works on numbers, and this column is text. Count the rows instead with `row_count()`, or convert the column first: `total(to_number([region]))`",
    );
    assert_refused(
        r#"sales then summarize [r] as total("x")"#,
        "`total` works on numbers, and this is text. Count the rows instead with `row_count()`, or convert it first: `total(to_number(\"x\"))`",
    );
}

#[test]
fn comparing_two_different_kinds_of_thing_is_refused() {
    assert_refused(
        r#"sales then keep where [region] is 3"#,
        "this compares text with a number, which can never match. The other side is text, so the number goes in quotes: `[region] is \"3\"`",
    );
}

#[test]
fn an_aggregate_inside_an_aggregate_is_refused() {
    assert_refused(
        r#"sales then summarize [r] as total(average([revenue]))"#,
        "`total` is already asking about a whole group, so it cannot hold another value that does. Ask it of the value the inner one reads: `[revenue]`",
    );
}

#[test]
fn a_column_made_in_a_step_is_not_visible_to_the_rest_of_that_step() {
    // dplyr's `mutate` and pandas' `assign` both allow this, so it arrives as an
    // expectation rather than as a mistake. The general "no such column" message
    // would send someone hunting for a typo in a name they can see themselves
    // writing one clause to the left.
    assert_refused(
        r#"sales then add [margin] as [revenue] - [cost], [doubled] as [margin] * 2"#,
        "`[margin]` is made by this same `add`, so it is not on the table yet. Every value in one step is computed from the table as it arrives. Make it in a step of its own: `then add [margin] as [revenue] - [cost] then add [doubled] as [margin] * 2`",
    );
}

#[test]
fn summarize_says_the_same_thing_in_its_own_words() {
    assert_refused(
        r#"sales then summarize [t] as total([revenue]), [half] as [t] / 2 by [product]"#,
        "`[t]` is made by this same `summarize`, so it is not on the table yet. Every value in one step is computed from the table as it arrives. Make it in a step of its own: `then summarize [t] as total([revenue]) by [product] then add [half] as [t] / 2`",
    );
}

#[test]
fn replacing_a_column_reads_its_old_value_and_is_not_that_case() {
    // `add [revenue] as [revenue] * 2` names a column the table already has, so
    // the name resolves to the arriving value. Guarding against the rule above
    // catching this, which would break the ordinary case to fix the rare one.
    let schema = sales();
    assert!(compile(r#"sales then add [revenue] as [revenue] * 2"#, &schema, "sql").is_ok());
}

#[test]
fn making_the_same_column_twice_in_one_step_is_refused() {
    assert_refused(
        r#"sales then add [x] as [revenue], [x] as [cost]"#,
        "`[x]` is made twice in one step, so one of the two would be thrown away. Give them different names, or make the second one in a step after this",
    );
}

// -- host habits the grammar does not share --------------------------------

#[test]
fn equality_is_a_word_not_a_symbol() {
    assert_refused(
        r#"sales then keep where [region] = "West""#,
        "the grammar writes equality as the word `is`, so that one spelling works in every language. Write `is` instead of `=`",
    );
}

#[test]
fn negation_is_a_word_not_a_symbol() {
    assert_refused(
        r#"sales then keep where [region] != "West""#,
        "the grammar writes negation as the word `not`. Write `is not` instead of `!=`, and `not` instead of `!`",
    );
}

#[test]
fn and_is_a_word_not_an_ampersand() {
    assert_refused(
        r#"sales then keep where [revenue] > 1 & [cost] > 1"#,
        "the grammar writes this as the word `and`, so that one spelling works in every language",
    );
}

#[test]
fn sort_does_not_take_the_word_by() {
    // `by` names the columns that say which rows go together. A sort key says
    // nothing about which rows correspond, so it does not get the word.
    assert_refused(
        r#"sales then sort by [revenue]"#,
        "`sort` does not take the word `by`. Write `sort [revenue]`, and `descending` after it to run the other way",
    );
    // The reader's own step, mended: a direction they gave is kept, and a
    // bare name gets its brackets.
    assert_refused(
        r#"sales then sort by [revenue] descending"#,
        "`sort` does not take the word `by`. Write `sort [revenue] descending`",
    );
    assert_refused(
        r#"sales then sort by revenue"#,
        "`sort` does not take the word `by`. Write `sort [revenue]`, and `descending` after it to run the other way",
    );
}

#[test]
fn there_is_no_word_for_the_default_direction() {
    assert_refused(
        r#"sales then sort [revenue] ascending"#,
        "there is no word `ascending`, because ascending is what `sort` does when nothing is asked of it. Write `sort [revenue]`",
    );
}

// -- one spelling, and the second one names the first ----------------------
//
// Every case here is a habit someone arrives with from SQL, R or Python. None of
// them is *accepted* — two ways to write one thing is what the grammar refuses —
// but a refusal that only says "no" leaves a person guessing. Each of these names
// the word the grammar takes.

#[test]
fn a_text_value_is_double_quoted_and_only_double_quoted() {
    assert_refused(
        r#"sales then keep where [region] is 'West'"#,
        "the grammar writes a text value with double quotes, and only double quotes, so there is one spelling rather than two. Write `\"West\"`",
    );
}

#[test]
fn sqls_not_equal_names_the_words_that_replace_it() {
    assert_refused(
        r#"sales then keep where [revenue] <> 1"#,
        "the grammar writes this as the words `is not`, so that one spelling works in every language. Write `is not` instead of `<>`",
    );
}

#[test]
fn a_shouted_grammar_word_is_told_it_is_lowercase() {
    // SQL is written in capitals by habit, so `IS` and `AND` arrive often.
    assert_refused(
        r#"sales then keep where [revenue] IS 1"#,
        "the grammar's words are lowercase. Write `is` instead of `IS`",
    );
}

#[test]
fn each_hosts_spelling_of_truth_names_the_grammars() {
    for (theirs, ours) in [("TRUE", "yes"), ("True", "yes"), ("FALSE", "no"), ("F", "no")] {
        assert_refused(
            &format!("sales then keep where [revenue] is {theirs}"),
            &format!("the grammar writes this as `{ours}`, so there is one spelling rather than one per language. Write `{ours}` instead of `{theirs}`"),
        );
    }
}

#[test]
fn each_hosts_spelling_of_the_absent_value_names_the_grammars() {
    // R writes NA, Python writes None, SQL writes NULL. The grammar writes one.
    for theirs in ["NULL", "NA", "None", "nan"] {
        assert_refused(
            &format!("sales then keep where [revenue] is {theirs}"),
            &format!("the grammar writes this as `missing`, so there is one spelling rather than one per language. Write `missing` instead of `{theirs}`"),
        );
    }
}

#[test]
fn sort_keys_take_their_own_brackets_and_the_message_shows_the_form() {
    // Each key can have its own direction, so they cannot share one bracket —
    // and saying only that they cannot leaves the reader to guess the shape.
    assert_refused(
        r#"sales then sort [revenue, cost]"#,
        "each key gets its own brackets here, so that each can have its own direction. Write `[revenue], [cost]`",
    );
}

#[test]
fn pick_takes_one_bracket_and_the_message_shows_the_form() {
    // This used to blame a missing `then`, which sent the reader to the wrong
    // end of the line entirely.
    assert_refused(
        r#"sales then pick [revenue], [cost]"#,
        "`pick` takes one list of columns in one bracket. Write `pick [revenue, cost]`",
    );
}

// -- the parser ------------------------------------------------------------

#[test]
fn the_flow_word_cannot_appear_inside_a_value() {
    // The rule that cost the most to learn: a word doing structural work does
    // that work and nothing else. A conditional phrased with `then` tore itself
    // in half.
    assert_refused(
        r#"sales then add [grade] as then"#,
        "`then` separates steps and cannot appear inside a value. Something is missing before it",
    );
}

#[test]
fn a_bare_word_where_a_value_belongs_says_how_to_write_both_kinds() {
    assert_refused(
        r#"sales then keep where region is "West""#,
        "`region` is a bare word where a value belongs. A column is written in brackets, as `[region]`, and a function is written with parentheses.",
    );
}

#[test]
fn an_unclosed_column_bracket_is_named() {
    assert_refused(
        r#"sales then keep where [region is "West""#,
        "this column bracket is never closed. Add a `]` after the column name",
    );
}

#[test]
fn an_unclosed_text_value_is_named() {
    assert_refused(
        r#"sales then keep where [region] is "West"#,
        "this text value is never closed. Add a `\"` at the end of it",
    );
}

#[test]
fn an_empty_column_bracket_is_refused() {
    assert_refused(
        r#"sales then pick []"#,
        "a column bracket is empty. Write the column's name between the brackets",
    );
}

#[test]
fn a_pipeline_has_to_start_with_a_table() {
    assert_refused(
        r#"keep where [region] is "West""#,
        "steps are joined by the word `then`, and one is missing here",
    );
}

#[test]
fn an_empty_set_can_never_match() {
    assert_refused(
        r#"sales then keep where [region] is in {}"#,
        "this set has no values in it, so nothing could ever match it. Write the values between the braces: `is in {\"West\", \"East\"}`",
    );
}

/// `is in` and `starts with` read aloud as English, and their short forms do
/// not. Each refusal holds the reader's own values.
#[test]
fn a_question_without_its_second_word_is_told_the_whole_of_it() {
    for (asked, told) in [
        (r#"[region] in {"West", "East"}"#, r#"`is in {"West", "East"}`"#),
        (r#"[region] not in {"West"}"#, r#"`is not in {"West"}`"#),
        (r#"[region] not in ("West")"#, r#"`is not in {"West"}`"#),
        (r#"[product] starts "W""#, r#"`starts with "W"`"#),
        (r#"[product] ends lower([region])"#, "`ends with lower([region])`"),
    ] {
        let said = refusal(&format!("sales then keep where {asked}"));
        assert!(said.ends_with(told), "{asked}\n{said}");
    }
    assert_refused(r#"sales then pick where name starts "q""#, r#"`starts` is followed by `with`: `starts with "q"`"#);
}

/// English says "rename revenue as earned", and the grammar puts the new name
/// first in every verb. The two names the other way round are told so.
#[test]
fn a_rename_the_other_way_round_is_told_its_order() {
    assert_refused(
        "sales then rename [revenue] as [earned]",
        "there is no column called `earned`. `rename` takes the new name first and then the old one: `[earned] as [revenue]`",
    );
    // Neither name is a column, so there is no order to tell.
    assert_refused("sales then rename [x] as [y]", "there is no column called `y`. The table has: region, product, revenue, cost, ordered_on");
}

#[test]
fn a_set_holding_the_wrong_kind_of_value_is_refused() {
    assert_refused(
        r#"sales then keep where [region] is in {1, 2}"#,
        "this set holds a number while the column is text, so nothing in it could ever match. Write the values as text instead: `[region] is in {\"1\", \"2\"}`",
    );
}

#[test]
fn choosing_no_columns_at_all_is_refused() {
    assert_refused(
        r#"sales then pick all_but [region, product, revenue, cost, ordered_on]"#,
        "this would leave the table with no columns at all. Keep at least one: `pick [a]`, or name fewer columns to drop",
    );
}

// -- the message a person actually sees ------------------------------------

#[test]
fn a_refusal_puts_a_caret_under_the_word_that_caused_it() {
    let pipeline = "sales\n  then keep where [reveune] > 100";
    let Err(d) = compile(pipeline, &sales(), "sql") else {
        panic!("this was accepted");
    };
    // The caret sits under `[reveune]` — from column 18 of the second line,
    // where `[` is — and takes in its brackets, since the column is what the
    // reader wrote (round 16). Written as a repeat count rather than as typed
    // spaces, because a hand-counted column is a test that fails for the
    // wrong reason.
    let expected = format!(
        "illegal: there is no column called `reveune`. Did you mean `revenue`? \
         The table has: region, product, revenue, cost, ordered_on\n\
         \x20 |\n\
         2 |   then keep where [reveune] > 100\n\
         \x20 | {}{}",
        " ".repeat(18),
        "^".repeat("[reveune]".len())
    );
    assert_eq!(d.render(pipeline), expected);
}

// -- an hour that could only ever be midnight ------------------------------

/// **`hour` of a plain date is refused, and it is the only date word that
/// tells the two date kinds apart.** A year, a month, a day and a weekday are
/// parts of the calendar and every date has them. An hour is not, and a plain
/// date carries none, so the answer would be 0 on every row.
///
/// The engines cannot even agree on how to say that — DuckDB and Spark answer
/// 0, and polars refuses the operation outright — so a sentence that reached
/// them would mean two things. Refusing is the only answer that means one.
const NO_CLOCK: &str = "`hour` reads the time of day a column carries, and a \
     plain date carries none, so this would be 0 on every row. Where the \
     date was read from text with a time in it, `to_datetime` in place of \
     `to_date` keeps the time";

#[test]
fn the_hour_of_a_converted_date_is_refused() {
    assert_refused("sales then add [h] as hour(to_date([ordered_on]))", NO_CLOCK);
}

/// **The same sentence spread over two steps, which is the shape a type
/// system catches and a syntactic check cannot.** The first version of this
/// refusal looked for `to_date` inside `hour`'s brackets and missed this
/// entirely; the column is what carries the answer, not the spelling.
#[test]
fn the_hour_of_a_date_made_in_an_earlier_step_is_refused() {
    assert_refused(
        "sales then add [d] as to_date([ordered_on]) then add [h] as hour([d])",
        NO_CLOCK,
    );
}

/// **And a plain date that never met `to_date` at all**, which is the case
/// that proves this is about the column rather than about the conversion: a
/// `Date` column handed straight in by the host.
#[test]
fn the_hour_of_a_date_column_from_the_host_is_refused() {
    let schema = Schema::new([("d", Type::Date)]);
    match compile("t then add [h] as hour([d])", &schema, "sql") {
        Ok(_) => panic!("an hour of a plain date column was accepted"),
        Err(d) => assert_eq!(d.message, NO_CLOCK),
    }
}

/// The half that must keep working: a column that *does* carry a time.
#[test]
fn the_hour_of_a_time_is_read() {
    let schema = Schema::new([("at", Type::Timestamp)]);
    assert!(
        compile("t then add [h] as hour([at])", &schema, "sql").is_ok(),
        "an hour of a column carrying a time should be read"
    );
}

/// **`kind` reports both date kinds as `"date"`, and that is load-bearing.**
/// A sentence selecting the date columns means both, so splitting the type
/// must not split the word a reader writes.
#[test]
fn both_date_kinds_answer_to_the_word_date() {
    let schema = Schema::new([("d", Type::Date), ("at", Type::Timestamp), ("n", Type::Text)]);
    let kept: Vec<String> = compile("t then pick where kind is \"date\"", &schema, "sql")
        .expect("selecting by kind should work")
        .schema
        .columns
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(kept, vec!["d".to_string(), "at".to_string()]);
}

/// The other four go through the same conversion untouched, which is the half
/// that would break if the refusal above were written too widely.
#[test]
fn the_other_date_parts_still_read_a_converted_date() {
    for part in ["year", "month", "day", "weekday"] {
        let pipeline = format!("sales then add [p] as {part}(to_date([ordered_on]))");
        assert!(
            compile(&pipeline, &sales(), "sql").is_ok(),
            "{part} should read a converted date"
        );
    }
}

// -- the guard has to be able to fail --------------------------------------

/// Proof that the assertions above measure the words rather than merely running.
#[test]
#[should_panic(expected = "assertion")]
fn asserting_the_wrong_message_fails() {
    assert_refused(
        r#"sales then keep where [reveune] > 100"#,
        "some message this grammar has never produced",
    );
}

/// Proof that a pipeline the grammar accepts is not reported as refused.
#[test]
#[should_panic(expected = "this was accepted")]
fn a_legal_pipeline_is_not_counted_as_a_refusal() {
    refusal(r#"sales then keep where [revenue] > 100"#);
}

#[test]
fn the_old_word_for_all_but_names_the_new_one() {
    // `except` was the grammar's own spelling until 2026-08-07, and it is also
    // what SQL and dplyr habits reach for. Anyone who learned it, or who guesses
    // from another tool, gets told the one word rather than a generic complaint
    // about brackets.
    for habit in ["except", "exclude", "excluding", "drop", "omit", "without"] {
        let message = refusal(&format!("sales then pick {habit} [cost]"));
        assert!(
            message.contains("`all_but`"),
            "`{habit}` should name the word that works: {message}"
        );
    }
}

// -- choosing a column by the shape of its name ----------------------------

#[test]
fn name_is_only_a_word_where_a_name_is_being_asked_about() {
    // Everywhere else a column is `[name]`, brackets and all, which is what lets
    // a table have a column actually called `name`.
    let message = refusal(r#"sales then keep where name starts with "q""#);
    assert!(message.contains("`pick where` is the one place"), "{message}");
    assert!(message.contains("[name]"), "it names the bracket form: {message}");
}

#[test]
fn a_pattern_that_matches_nothing_is_refused_rather_than_emptying_the_table() {
    let message = refusal(r#"sales then pick where name starts with "zzz""#);
    assert!(message.contains("no column's name matches"), "{message}");
    // And it lists what there was, so the reader can see the near miss.
    assert!(message.contains("region"), "{message}");
}

#[test]
fn pick_where_asks_about_a_name_and_says_so_when_given_a_value() {
    // A column's values tested is a question about each row, which is
    // `keep`'s. Shown `name starts with "W"`, the reader was handed a question
    // about names they had not asked.
    let message = refusal(r#"sales then pick where [region] starts with "W""#);
    assert!(message.contains("asks about each column's `name` or `kind`"), "{message}");
    assert!(message.contains(r#"`then keep where [region] starts with "W"`"#), "{message}");
}

#[test]
fn a_text_test_needs_text_on_both_sides() {
    let message = refusal(r#"sales then keep where [revenue] starts with "1""#);
    assert!(message.contains("compares text with text"), "{message}");
    assert!(message.contains("to_text"), "it names the conversion: {message}");
}

// -- one value applied to many columns -------------------------------------

#[test]
fn value_is_only_a_word_where_a_column_is_being_worked_on() {
    let message = refusal(r#"sales then add [x] as value * 2"#);
    assert!(message.contains("`value` is what a column holds where a `where` chooses the columns, and here none does"), "{message}");
    assert!(message.contains("Name the column you mean: `add [x] as [cost] * 2`"), "{message}");
}

#[test]
fn an_across_that_matches_nothing_is_refused() {
    let message = refusal(r#"sales then add where name starts with "zzz" as value * 2"#);
    assert!(message.contains("no column's name matches"), "{message}");
}

#[test]
fn the_expansion_is_checked_by_the_rules_that_check_a_written_out_value() {
    // **The point of expanding before checking**: nothing here knows about
    // patterns. `summarize` refuses a value that does not collapse a group, and
    // it names the column it refused, which it could only do after expansion.
    // `revenue` is the only number whose name ends in `nue`, so the pattern
    // picks out one column and the refusal below is the summarize rule rather
    // than a type rule tripping first.
    let message = refusal(r#"sales then summarize where name ends with "nue" as value * 2"#);
    assert!(message.contains("[revenue]"), "it names the column: {message}");
    assert!(message.contains("spans the group"), "{message}");

    // And the type rule applies the same way.
    let typed = refusal(r#"sales then add where name is "region" as value * 2"#);
    assert!(typed.contains("works on numbers"), "{typed}");
}

#[test]
fn across_says_what_to_make_of_each_column() {
    // The example makes something of the columns the reader chose, and runs.
    assert_refused(
        r#"sales then add where name starts with "re""#,
        r#"`add` has to say what to make of each column, where `value` is the column in hand: `add where name starts with "re" as to_text(value)`"#,
    );
    let message = refusal(r#"sales then summarize where kind is "number" by [product]"#);
    assert!(message.ends_with(r#"`summarize where kind is "number" as average(value) by [product]`"#), "{message}");
}

// -- choosing a column by what it holds ------------------------------------

#[test]
fn a_kind_the_grammar_does_not_have_lists_the_ones_it_does() {
    let message = refusal(r#"sales then pick where kind is "numeric""#);
    assert!(message.contains("`text`"), "{message}");
    assert!(message.contains("`number`"), "{message}");
}

#[test]
fn kind_is_only_a_word_where_columns_are_being_chosen() {
    let message = refusal(r#"sales then keep where kind is "number""#);
    assert!(message.contains("what a column holds"), "{message}");
}

// -- making the absent combinations appear ---------------------------------

/// **One column has no combinations to make**, whatever else the sentence says,
/// so this is a refusal rather than a step that quietly does nothing.
#[test]
fn one_column_cannot_be_crossed_with_itself() {
    let message = refusal("sales then add_combinations [region]");
    assert!(message.contains("two columns or more"), "{message}");
    assert!(
        message.contains("the table would come back unchanged"),
        "the message should say what the sentence would actually do: {message}"
    );
    assert!(
        message.contains("`add_combinations [region, b]`"),
        "the repair should be written with the column they already named, and a word no table has for the second: {message}"
    );
}

/// A column cannot be crossed and held fixed at once, and the message says which
/// of the two to take it out of rather than only that it cannot be both.
#[test]
fn a_column_is_crossed_or_held_fixed_and_not_both() {
    let message = refusal("sales then add_combinations [region, product] by [region]");
    assert!(message.contains("crossed and held fixed"), "{message}");
    assert!(message.contains("Take it out of `by`"), "{message}");
}

/// **The neighbour is the mistake worth catching.** `add_rows` takes a table and
/// this takes columns; the two words start alike, and left to the general
/// message a reader would be told a word was unexpected rather than that they
/// had reached for the other verb.
#[test]
fn a_table_here_points_at_the_verb_that_takes_one() {
    let message = refusal("sales then add_combinations products");
    assert!(message.contains("takes columns rather than a table"), "{message}");
    // The neighbour is named, not written out: `add_rows products` answers
    // only where the two tables have the same columns.
    assert!(message.contains("the rows of `products` underneath this table's, the verb is `add_rows`"), "{message}");
}

#[test]
fn a_column_named_twice_is_refused_in_either_list() {
    assert!(refusal("sales then add_combinations [region, region]")
        .contains("named twice in the columns being crossed"));
    assert!(refusal("sales then add_combinations [region, product] by [cost, cost]")
        .contains("named twice in `by`"));
}

// -- the rows at the far end -----------------------------------------------

/// **`take_last` needs an order where `take` does not**, and the message says
/// which of the two the reader wanted.
#[test]
fn take_last_needs_something_to_say_which_end() {
    let message = refusal("sales then take_last 3");
    assert!(message.contains("nothing has said which end that is"), "{message}");
    assert!(message.contains("then sort"), "{message}");
    assert!(
        message.contains("`take` needs no sort"),
        "the message should name the verb that does not need one: {message}"
    );
}

/// A bare `take` is still allowed without a sort, which is the asymmetry the
/// rule above is worth having.
#[test]
fn take_is_still_allowed_without_a_sort() {
    assert!(compile("sales then take 3", &sales(), "sql").is_ok());
}

// -- an aggregate over the last few rows ------------------------------------

/// The exclusions each carry their reason: `first` derives, `last` is the row
/// itself, `row_count` answers the number that was written, and `unique_count`
/// is a sentence one engine cannot write — measured, on a live Spark session,
/// which refuses a distinct aggregate over any window frame.
#[test]
fn rolling_refuses_the_aggregates_that_cannot_slide() {
    let sorted = "sales then sort [ordered_on] then add [r] as ";
    assert!(refusal(&format!("{sorted}rolling(first([revenue]), 7)"))
        .contains("`previous` already says that"));
    assert!(refusal(&format!("{sorted}rolling(last([revenue]), 7)"))
        .contains("the row's own value. Use the column"));
    assert!(refusal(&format!("{sorted}rolling(row_count(), 7)"))
        .contains("answers nothing the sentence did not already say"));
    assert!(refusal(&format!("{sorted}rolling(unique_count([revenue]), 7)"))
        .contains("on every engine underneath"));
}

/// A scalar and a window are each sent their own sentence, and both name the
/// six words that do stand.
#[test]
fn rolling_names_the_aggregates_it_takes() {
    let scalar = refusal(
        "sales then sort [ordered_on] then add [r] as rolling(upper([region]), 7)",
    );
    assert!(scalar.contains("works on one value at a time"), "{scalar}");
    assert!(scalar.contains("`standard_deviation`"), "{scalar}");
    let window = refusal(
        "sales then sort [ordered_on] then add [r] as rolling(running_total([revenue]), 7)",
    );
    assert!(window.contains("already a value computed along them"), "{window}");
}

/// The width is judged the way `previous` judges how far: a plain whole
/// number, written out, with each wrong shape sent its own sentence.
#[test]
fn rolling_judges_its_width_by_shape() {
    let sorted = "sales then sort [ordered_on] then add [r] as ";
    assert!(refusal(&format!("{sorted}rolling(average([revenue]), 0)"))
        .contains("the smallest one is 2"));
    assert!(refusal(&format!("{sorted}rolling(average([revenue]), 1)"))
        .contains("nothing rolling about it"));
    assert!(refusal(&format!("{sorted}rolling(average([revenue]), -3)"))
        .contains("cannot be negative"));
    assert!(refusal(&format!("{sorted}rolling(average([revenue]), [cost])"))
        .contains("cannot be computed per row"));
}

/// The computed value is an `add` away, which is the rule an ordering
/// position already has, applied to the column a window reads.
#[test]
fn rolling_reads_a_column_and_the_computed_value_is_an_add_away() {
    let message = refusal(
        "sales then sort [ordered_on] then add [r] as rolling(average([revenue] - [cost]), 7)",
    );
    assert!(message.contains("this is a value worked out from one. Make the value a column first: `then add [v] as [revenue] - [cost] then add"), "{message}");
}

/// **A window inside a function's arguments loses the order it walks**, so it
/// is refused wherever it stands: nested in an aggregate it reached the engine
/// as SQL no engine runs, and wrapped in a scalar it dropped its `ORDER BY`
/// and answered in whatever order the rows happened to be.
#[test]
fn a_window_cannot_stand_inside_a_functions_arguments() {
    let aggregate = refusal(
        "sales then sort [ordered_on] then add [r] as total(rank([revenue]))",
    );
    assert!(aggregate.contains("has to be a column of its own before `total(...)` can use it"), "{aggregate}");
    let scalar = refusal(
        "sales then sort [ordered_on] then add [r] as round_below(running_total([revenue]))",
    );
    assert!(scalar.contains("has to be a column of its own before `round_below(...)` can use it"), "{scalar}");
    assert!(scalar.contains("Make it a column first"), "{scalar}");
}

// -- the lookup table --------------------------------------------------------

/// `otherwise` is required, and the refusal is the design: the neighbours
/// split into two words over what happens to an unpaired value, so a default
/// either way would surprise half of everyone arriving. The message names all
/// three endings.
#[test]
fn look_up_requires_its_otherwise() {
    let message = refusal(r#"sales then add [r] as look_up([region], "W", "West")"#);
    assert!(message.contains("ends with `otherwise`"), "{message}");
    assert!(message.contains("`otherwise missing`"), "{message}");
}

/// The pairs are written values on both sides; anything computed is `when`'s
/// job, and each refusal says so.
#[test]
fn look_up_pairs_written_values_and_names_when_for_the_rest() {
    let from = refusal(
        r#"sales then add [r] as look_up([region], [product], "x", otherwise [region])"#,
    );
    assert!(from.contains("`when` is the word"), "{from}");
    let to = refusal(
        r#"sales then add [r] as look_up([region], "W", upper([region]), otherwise [region])"#,
    );
    assert!(to.contains("`when` is the word"), "{to}");
}

/// A value looked up twice has a second answer that could never be reached,
/// and a missing value never equals anything, so both are refused by name.
#[test]
fn look_up_refuses_a_duplicate_and_a_missing_from() {
    let twice = refusal(
        r#"sales then add [r] as look_up([region], "W", "a", "W", "b", otherwise [region])"#,
    );
    assert!(twice.contains("looked up twice"), "{twice}");
    let hole = refusal(
        r#"sales then add [r] as look_up([region], missing, "none", otherwise [region])"#,
    );
    assert!(hole.contains("`fill_missing` is the word for filling holes"), "{hole}");
}

/// **One list written as several brackets is told the one bracket**, as
/// `pick` already was (round 17). The parser read the first bracket as the
/// list and the comma as the next step, so `by [region], [product]` was told a
/// `then` was missing, and the `then` it asked for was refused next.
#[test]
fn a_list_written_as_several_brackets_is_told_the_one_bracket() {
    for (pipeline, expected) in [
        (
            "sales then summarize [t] as total([revenue]) by [region], [product]",
            "`by` takes one list of columns in one bracket. Write `by [region, product]`",
        ),
        ("sales then take 1 by [region], [product]", "`by` takes one list of columns in one bracket. Write `by [region, product]`"),
        (
            "sales then add_combinations [region], [product]",
            "`add_combinations` takes one list of columns in one bracket. Write `add_combinations [region, product]`",
        ),
        (
            "sales then drop_missing [cost], [revenue]",
            "`drop_missing` takes one list of columns in one bracket. Write `drop_missing [cost, revenue]`",
        ),
        (
            "sales then lengthen all_but [region], [product]",
            "`lengthen all_but` takes one list of columns in one bracket. Write `lengthen all_but [region, product]`",
        ),
    ] {
        assert_refused(pipeline, expected);
        // The example stands where the caret points, and the list is read:
        // whatever is said next is about something else (`take 1 by` asks
        // for an order, and `lengthen` for one kind of value).
        let Err(d) = compile(pipeline, &sales(), "sql") else { panic!("{pipeline} answered") };
        let span = d.span.expect("a caret");
        let example = expected.rsplit('`').nth(1).unwrap();
        let mut pasted = pipeline.to_string();
        pasted.replace_range(span.start..span.start + span.len, example);
        if let Err(next) = compile(&pasted, &sales(), "sql") {
            assert!(!next.message.contains("in one bracket") && !next.message.starts_with("steps are joined"), "{pasted}\n{}", next.message);
        }
    }
    // A comma after a question is not a list, and keeps its own refusal.
    assert!(refusal("sales then keep where [region] is [product], [cost]").starts_with("steps are joined by the word `then`"));
}

/// **A list where one column goes is told what the verb does with one**, not
/// `sort`'s reason about directions (round 17): a filler has no direction.
#[test]
fn a_list_where_one_column_goes_is_told_one_at_a_time() {
    assert_refused(
        "sales then fill_missing [cost, revenue] as 0",
        "`fill_missing` takes one column at a time, each with its own `as`. Write `[cost] as 0, [revenue] as 0`",
    );
    assert!(compile("sales then fill_missing [cost] as 0, [revenue] as 0", &sales(), "sql").is_ok());
    assert_refused(
        "sales then rename [a, b] as [cost]",
        "`rename` takes one column at a time, each with its own `as`. Write `[a] as ..., [b] as ...`",
    );
    assert_refused(
        "sales then add [a, b] as [revenue] * 2",
        "`add` takes one column at a time, each with its own `as`. Write `[a] as ..., [b] as ...`",
    );
    assert_refused(
        "sales then sort [revenue, cost]",
        "each key gets its own brackets here, so that each can have its own direction. Write `[revenue], [cost]`",
    );
}

/// **What the eighteenth test round found, held where it was found.** An
/// example that is a whole call stands under a caret on the whole call, so
/// pasted where the caret points it answers; a date's `-` and `+` are told
/// the two words for them; and another library's dotted name, and its
/// `ifelse`, reach the grammar's word.
#[test]
fn round_eighteen_examples_answer_where_their_carets_point() {
    let told = |sentence: &str| match compile(sentence, &sales(), "sql") {
        Ok(_) => panic!("{sentence} answered"),
        Err(d) => d,
    };
    // What stands after the first `: `, because a sentence can follow the example.
    let example = |message: &str| {
        let start = message.find(": `").expect("an example") + 3;
        message[start..start + message[start..].find('`').expect("an example's end")].to_string()
    };
    for (sentence, under, shown) in [
        ("sales then add [x] as characters_from([product], 0, 3)", "characters_from([product], 0, 3)", "characters_from([product], 1, 3)"),
        ("sales then add [x] as characters_from([product], 2, [cost])", "characters_from([product], 2, [cost])", "characters_from([product], 2, 3)"),
        ("sales then add [x] as characters_from([product], 0)", "characters_from([product], 0)", "characters_from([product], 1)"),
        ("sales then add [x] as first_characters([product], -1)", "first_characters([product], -1)", "first_characters([product], 3)"),
        ("sales then add [x] as round_to([revenue], [cost])", "round_to([revenue], [cost])", "round_to([revenue], 2)"),
        ("sales then add [x] as log([cost], 1)", "log([cost], 1)", "log([cost], 10)"),
        ("sales then add [x] as [ordered_on] - [ordered_on]", "[ordered_on] - [ordered_on]", "days_between([ordered_on], [ordered_on])"),
        ("sales then add [x] as [ordered_on] + 30", "[ordered_on] + 30", "days_after([ordered_on], 30)"),
        ("sales then add [x] as [ordered_on] - 30", "[ordered_on] - 30", "days_after([ordered_on], -30)"),
        ("sales then add [x] as as.Date([product])", "as.Date([product])", "to_date([product])"),
        ("sales then add [x] as as.numeric([product])", "as.numeric([product])", "to_number([product])"),
        ("sales then add [x] as np.sqrt([revenue])", "np.sqrt([revenue])", "square_root([revenue])"),
        ("sales then add [x] as np.log10([revenue])", "np.log10([revenue])", "log([revenue], 10)"),
        ("sales then add [x] as math.log([revenue])", "math.log([revenue])", "log([revenue])"),
        ("sales then add [x] as ifelse([revenue] > 200, \"big\", \"small\")", "ifelse([revenue] > 200, \"big\", \"small\")", "when([revenue] > 200, \"big\", otherwise \"small\")"),
        ("sales then add [x] as np.where([revenue] > 200, \"big\", \"small\")", "np.where([revenue] > 200, \"big\", \"small\")", "when([revenue] > 200, \"big\", otherwise \"small\")"),
    ] {
        let d = told(sentence);
        let span = d.span.expect("a caret");
        assert_eq!(&sentence[span.start..span.start + span.len], under, "{sentence}\n  {}", d.message);
        assert_eq!(example(&d.message), shown, "{sentence}\n  {}", d.message);
        let pasted = format!("{}{shown}{}", &sentence[..span.start], &sentence[span.start + span.len..]);
        assert!(compile(&pasted, &sales(), "sql").is_ok(), "pasted where the caret points, it was refused: {pasted}");
    }
    assert_refused(
        "sales then add [x] as [ordered_on] - [ordered_on]",
        "`-` works on numbers, and these are two dates, not numbers. For the days between them: `days_between([ordered_on], [ordered_on])`",
    );
    assert_refused(
        "sales then add [x] as [ordered_on] + 30",
        "`+` works on numbers, and this is a date, not a number. The date so many days on: `days_after([ordered_on], 30)`",
    );
    // A date times a number has no word, and keeps its parts.
    assert!(refusal("sales then add [x] as [ordered_on] * 2").contains("`year([ordered_on])`, `month([ordered_on])` or `day([ordered_on])`"));
    // A dotted name is read whole only where it is called.
    assert!(refusal("sales then add [x] as as").starts_with("`as` is a bare word"));
}

/// 2026-12-05: a refusal asking for a `sort` names a column the table has,
/// its first date or else one named for a time, where it named `[when]`, a
/// column no table has. Only where none says it holds the time does `[when]`
/// stay, and the words before the example say what it stands for.
#[test]
fn a_sort_is_asked_for_by_a_column_the_table_has() {
    let told = |columns: Vec<(&str, Type)>, sentence: &str| match compile(sentence, &Schema::new(columns), "sql") {
        Ok(_) => panic!("{sentence} answered"),
        Err(d) => d.message,
    };
    // The table's date first, wherever it stands.
    assert!(refusal("sales then add [p] as previous([revenue])")
        .contains("Sort before it: `then sort [ordered_on] then add [p] as previous([revenue])`"));
    assert!(refusal("sales then take 1 by [region]").contains("`then sort [ordered_on] then take 1 by [region]`"));
    // A year held as a number, as gapminder holds it.
    let gapminder = vec![("country", Type::Text), ("year", Type::Number), ("life", Type::Number)];
    let previous = told(gapminder.clone(), "g then add [c] as [life] - previous([life])");
    assert!(previous.ends_with("Sort before it: `then sort [year] then add [c] as [life] - previous([life])`"), "{previous}");
    // `rank` is named beside `row_number` alone, the place that carries its
    // own order (2026-12-05); beside `previous` it answered another question.
    assert!(told(gapminder, "g then add [n] as row_number()")
        .contains("Sort before it: `then sort [year] then add [n] as row_number()`. `rank([year] descending)` is the one that says what it goes by"));
    // Text goes by its letters, whatever its column is called: a `month` of "Jan", "Feb" and "Mar" begins with "Feb" (2026-12-27).
    for name in ["date", "month", "on_"] {
        let texted = vec![(name, Type::Text), ("revenue", Type::Number)];
        let message = told(texted, "s then add [r] as running_total([revenue])");
        assert!(message.contains("by the column that holds the order: `then sort [when] then add [r]"), "{message}");
    }
    // No column says it holds the time.
    let plain = vec![("a", Type::Number), ("b", Type::Text)];
    assert!(told(plain, "t then add [c] as previous([a])")
        .contains("Sort before it, by the column that holds the order: `then sort [when] then add [c] as previous([a])`"));
}

/// 2026-12-04: R's `is.na` is told `is missing`, as pandas' `isna` was, and
/// a conversion that keeps the time of day is told `to_date` with what
/// `to_date` drops.
#[test]
fn is_na_and_a_date_with_its_time_are_told_their_words() {
    assert_refused(
        "sales then keep where is.na([cost])",
        "there is no function called `is.na`; the grammar's word for it is `is missing`: `[cost] is missing`",
    );
    for name in ["pd.to_datetime", "as.POSIXct", "ymd_hms", "as_datetime"] {
        assert_refused(
            &format!("sales then add [x] as {name}([product])"),
            &format!(
                "there is no function called `{name}`; the grammar's word for it is `to_datetime`: `to_datetime([product])`. \
                 Where only the day is wanted, `to_date`"
            ),
        );
    }
    // `as.Date` keeps no time, so it is told the word alone.
    assert!(refusal("sales then add [x] as as.Date([product])").ends_with("`to_date([product])`"));
}

/// Round 19: a date less a sum keeps the sum's parentheses, a date and a time
/// is told the days through `to_date`, another library's name inside another
/// is told in the grammar's words, and `case_when`'s and numpy's `select`'s
/// pairs are `when`'s. Each example answers where its caret points.
#[test]
fn round_nineteen_examples_answer_where_their_carets_point() {
    let schema = Schema::new([
        ("region", Type::Text),
        ("product", Type::Text),
        ("revenue", Type::Number),
        ("cost", Type::Number),
        ("ordered_on", Type::Date),
        ("at", Type::Timestamp),
        ("shipped", Type::Timestamp),
    ]);
    let told = |sentence: &str| match compile(sentence, &schema, "sql") {
        Ok(_) => panic!("{sentence} answered"),
        Err(d) => d,
    };
    let example = |message: &str| {
        let start = message.find(": `").expect("an example") + 3;
        let end = start + message[start..].find('`').expect("an example");
        message[start..end].to_string()
    };
    for (sentence, under, shown) in [
        ("sales then add [x] as [ordered_on] - ([revenue] + [cost])", "[ordered_on] - ([revenue] + [cost])", "days_after([ordered_on], 0 - ([revenue] + [cost]))"),
        ("sales then add [x] as [ordered_on] - ([revenue] - [cost])", "[ordered_on] - ([revenue] - [cost])", "days_after([ordered_on], 0 - ([revenue] - [cost]))"),
        ("sales then add [x] as [ordered_on] - [revenue] * 2", "[ordered_on] - [revenue] * 2", "days_after([ordered_on], 0 - [revenue] * 2)"),
        ("sales then add [x] as [shipped] - [at]", "[shipped] - [at]", "days_between(to_date([at]), to_date([shipped]))"),
        ("sales then add [x] as [at] + 30", "[at] + 30", "days_after(to_date([at]), 30)"),
        ("sales then add [x] as [at] - [cost]", "[at] - [cost]", "days_after(to_date([at]), 0 - [cost])"),
        ("sales then add [x] as [at] - [ordered_on]", "[at] - [ordered_on]", "days_between([ordered_on], to_date([at]))"),
        ("sales then summarize [m] as round(mean([revenue], yes), 2)", "round(mean([revenue], yes), 2)", "round_to(average([revenue]), 2)"),
        ("sales then add [m] as round(mean([revenue]) / 7, 2)", "round(mean([revenue]) / 7, 2)", "round_to(average([revenue]) / 7, 2)"),
        ("sales then summarize [m] as np.round(np.mean([revenue]), 2)", "np.round(np.mean([revenue]), 2)", "round_to(average([revenue]), 2)"),
        (
            "sales then add [m] as case_when([revenue] > 300, \"big\", [revenue] > 100, \"mid\", yes, \"small\")",
            "case_when([revenue] > 300, \"big\", [revenue] > 100, \"mid\", yes, \"small\")",
            "when([revenue] > 300, \"big\", [revenue] > 100, \"mid\", otherwise \"small\")",
        ),
        ("sales then add [m] as case_when([revenue] > 300, \"big\")", "case_when([revenue] > 300, \"big\")", "when([revenue] > 300, \"big\", otherwise missing)"),
        ("sales then add [m] as np.select([revenue] > 200, \"big\", \"small\")", "np.select([revenue] > 200, \"big\", \"small\")", "when([revenue] > 200, \"big\", otherwise \"small\")"),
        ("sales then add [m] as np.select([revenue] > 200, \"big\", [revenue] > 100, \"mid\")", "np.select([revenue] > 200, \"big\", [revenue] > 100, \"mid\")", "when([revenue] > 200, \"big\", [revenue] > 100, \"mid\", otherwise missing)"),
        ("sales then add [m] as np.isnan([cost])", "np.isnan([cost])", "[cost] is missing"),
        ("sales then add [m] as pd.notna([cost])", "pd.notna([cost])", "[cost] is not missing"),
        ("sales then add [m] as np.average([cost])", "np.average([cost])", "average([cost])"),
        ("sales then add [m] as np.rint([cost])", "np.rint([cost])", "round_to([cost], 0)"),
        ("sales then add [m] as np.fabs([cost])", "np.fabs([cost])", "absolute([cost])"),
        ("sales then add [m] as np.std([cost])", "np.std([cost])", "standard_deviation([cost])"),
    ] {
        let d = told(sentence);
        let span = d.span.expect("a caret");
        assert_eq!(&sentence[span.start..span.start + span.len], under, "{sentence}\n  {}", d.message);
        assert_eq!(example(&d.message), shown, "{sentence}\n  {}", d.message);
        let pasted = format!("{}{shown}{}", &sentence[..span.start], &sentence[span.start + span.len..]);
        assert!(compile(&pasted, &schema, "sql").is_ok(), "pasted where the caret points, it was refused: {pasted}");
    }
    // numpy's deviation is the population's, and the message says so.
    let d = told("sales then add [m] as np.std([cost])");
    assert!(d.message.ends_with("numpy's is the population's, a little smaller"), "{}", d.message);
    // A date and a time times a number has no word, and keeps its parts.
    assert!(told("sales then add [x] as [at] * 2").message.contains("`year([at])`"));
}

/// Round 20: an example keeps what the reader handed numpy, and a date with
/// several counts on it is told one `days_after`. Each is checked where its
/// caret points, pasted there, and compiled.
#[test]
fn round_twenty_examples_keep_what_the_reader_wrote() {
    let schema = Schema::new([
        ("region", Type::Text),
        ("revenue", Type::Number),
        ("cost", Type::Number),
        ("ordered_on", Type::Date),
        ("at", Type::Timestamp),
    ]);
    let told = |sentence: &str| match compile(sentence, &schema, "sql") {
        Ok(_) => panic!("{sentence} answered"),
        Err(d) => d,
    };
    let example = |message: &str| {
        let start = message.find(": `").expect("an example") + 3;
        let end = start + message[start..].find('`').expect("an example");
        message[start..end].to_string()
    };
    for (sentence, under, shown) in [
        ("sales then add [x] as [ordered_on] - [revenue] - [cost]", "[ordered_on] - [revenue] - [cost]", "days_after([ordered_on], 0 - [revenue] - [cost])"),
        ("sales then add [x] as [ordered_on] - ([revenue] + [cost]) - 1", "[ordered_on] - ([revenue] + [cost]) - 1", "days_after([ordered_on], 0 - ([revenue] + [cost]) - 1)"),
        ("sales then add [x] as [ordered_on] - 30 - [cost]", "[ordered_on] - 30 - [cost]", "days_after([ordered_on], -30 - [cost])"),
        ("sales then add [x] as [ordered_on] + 5 - [cost]", "[ordered_on] + 5 - [cost]", "days_after([ordered_on], 5 - [cost])"),
        ("sales then add [x] as [at] - [revenue] - [cost]", "[at] - [revenue] - [cost]", "days_after(to_date([at]), 0 - [revenue] - [cost])"),
        ("sales then summarize [m] as np.average([revenue], [cost])", "np.average([revenue], [cost])", "total([revenue] * [cost]) / total(when([revenue] is not missing, [cost], otherwise missing))"),
        ("sales then summarize [m] as np.average([revenue] + 1, [cost])", "np.average([revenue] + 1, [cost])", "total(([revenue] + 1) * [cost]) / total(when(([revenue] + 1) is not missing, [cost], otherwise missing))"),
        ("sales then add [k] as np.select([revenue] > 300, 3, [revenue] > 100, 2)", "np.select([revenue] > 300, 3, [revenue] > 100, 2)", "when([revenue] > 300, 3, [revenue] > 100, 2, otherwise 0)"),
        ("sales then add [k] as np.select([revenue] > 300, [cost], [revenue] > 100, [revenue])", "np.select([revenue] > 300, [cost], [revenue] > 100, [revenue])", "when([revenue] > 300, [cost], [revenue] > 100, [revenue], otherwise 0)"),
        ("sales then add [k] as np.select([revenue] > 300, \"a\", [revenue] > 100, \"b\")", "np.select([revenue] > 300, \"a\", [revenue] > 100, \"b\")", "when([revenue] > 300, \"a\", [revenue] > 100, \"b\", otherwise missing)"),
        ("sales then add [k] as case_when([revenue] > 300, 3)", "case_when([revenue] > 300, 3)", "when([revenue] > 300, 3, otherwise missing)"),
        ("sales then summarize [m] as np.round(np.std([revenue]), 1)", "np.round(np.std([revenue]), 1)", "round_to(standard_deviation([revenue]), 1)"),
    ] {
        let d = told(sentence);
        let span = d.span.expect("a caret");
        assert_eq!(&sentence[span.start..span.start + span.len], under, "{sentence}\n  {}", d.message);
        assert_eq!(example(&d.message), shown, "{sentence}\n  {}", d.message);
        let pasted = format!("{}{shown}{}", &sentence[..span.start], &sentence[span.start + span.len..]);
        assert!(compile(&pasted, &schema, "sql").is_ok(), "pasted where the caret points, it was refused: {pasted}");
    }
    // numpy's deviation is the population's, inside another name too.
    let d = told("sales then summarize [m] as np.round(np.std([revenue]), 1)");
    assert!(d.message.ends_with("numpy's is the population's, a little smaller"), "{}", d.message);
    // R's own deviation is the sample's, and says nothing of numpy's.
    assert!(!told("sales then summarize [m] as round(sd([revenue]), 1)").message.contains("numpy"));
    // One step on a date is told as it was.
    assert!(told("sales then add [x] as [ordered_on] - [revenue]").message.ends_with("`days_after([ordered_on], 0 - [revenue])`"));
}

/// Round 20's question 17: a count beside a date and a time is days, and the
/// time of day is dropped, where R counts seconds there. The message says so
/// after its example, for one step and for a chain; two dates and times are
/// counted between in calendar days. A plain date's message is as it was.
#[test]
fn a_count_beside_a_date_and_a_time_says_it_counts_days() {
    let schema = Schema::new([
        ("revenue", Type::Number),
        ("cost", Type::Number),
        ("ordered_on", Type::Date),
        ("at", Type::Timestamp),
        ("shipped", Type::Timestamp),
    ]);
    let told = |sentence: &str| match compile(sentence, &schema, "sql") {
        Ok(_) => panic!("{sentence} answered"),
        Err(d) => d.message,
    };
    let seconds = "`days_after` counts days, where R counts seconds beside a date and a time";
    for (sentence, example) in [
        ("sales then add [x] as [at] + 3600", "with the time of day dropped: `days_after(to_date([at]), 3600)`. "),
        ("sales then add [x] as 30 + [at]", "with the time of day dropped: `days_after(to_date([at]), 30)`. "),
        ("sales then add [x] as [at] - 30", "with the time of day dropped: `days_after(to_date([at]), -30)`. "),
        ("sales then add [x] as [at] - [revenue] - [cost]", "with the time of day dropped: `days_after(to_date([at]), 0 - [revenue] - [cost])`. "),
    ] {
        let m = told(sentence);
        assert!(m.contains(example) && m.ends_with(seconds), "{sentence}\n  {m}");
    }
    for sentence in ["sales then add [x] as [shipped] - [at]", "sales then add [x] as [at] - [ordered_on]"] {
        let m = told(sentence);
        assert!(m.contains("For the calendar days between them, with the time of day dropped: `days_between("), "{sentence}\n  {m}");
    }
    for sentence in ["sales then add [x] as [ordered_on] + 30", "sales then add [x] as [ordered_on] - [revenue] - [cost]", "sales then add [x] as [ordered_on] - [ordered_on]"] {
        let m = told(sentence);
        assert!(!m.contains("time of day") && !m.contains("seconds"), "{sentence}\n  {m}");
    }
}

/// 2026-12-05: a message that pointed the wrong way, each found by a reader
/// of the book and reproduced. Every example is pasted back where the caret
/// points and must then be accepted, or the message is still pointing wrong.
#[test]
fn messages_found_pointing_the_wrong_way_point_at_the_fix() {
    let pasted = |sentence: &str, example: &str| {
        let Err(d) = compile(sentence, &sales(), "sql") else { panic!("{sentence} answered") };
        let at = d.span.expect("a caret");
        let mended = format!("{}{example}{}", &sentence[..at.start], &sentence[at.start + at.len..]);
        assert!(compile(&mended, &sales(), "sql").is_ok(), "pasted where the caret points, it was refused: {mended}");
        d.message
    };
    // SQL's `DESC`, dplyr's `desc`, after the key and around it, were told a
    // `then` is missing, or `sort [desc]([revenue])`.
    assert_eq!(
        pasted("sales then sort [revenue] desc", "descending"),
        "there is no word `desc`. The other direction is written in full: `sort [revenue] descending`"
    );
    assert!(refusal("sales then sort [revenue] DESC, [cost]").contains("`sort [revenue] descending, [cost]`"));
    assert_eq!(
        pasted("sales then sort desc([revenue])", "[revenue] descending"),
        "there is no word `desc`. The other direction is written after the column, in full: `sort [revenue] descending`"
    );
    assert!(refusal("sales then sort [cost], [revenue] asc").ends_with("Write `sort [cost], [revenue]`"));
    // `all_but` was told `sort [when]` in a `sort` and a missing `then` in a
    // `drop_missing`. Then its example was the columns it had left out
    // (2026-12-06), and it is now every other column, from the table.
    assert_eq!(
        pasted("sales then sort all_but [cost, region]", "sort [product], [revenue], [ordered_on]"),
        "`all_but` chooses columns, and `sort` takes the columns it orders by, each in its own brackets, the first one deciding first. To sort by every column but `[cost]` and `[region]`: `sort [product], [revenue], [ordered_on]`"
    );
    assert_eq!(
        pasted("sales then drop_missing all_but [cost]", "drop_missing [region, product, revenue, ordered_on]"),
        "`drop_missing` takes the columns to look in, named in brackets, or none at all to look in every column. It takes no `all_but`. To look in every column but `[cost]`: `drop_missing [region, product, revenue, ordered_on]`"
    );
    assert!(refusal("sales then drop_missing all_but").ends_with("It takes no `all_but`: `drop_missing`"));
    assert!(refusal("sales then sort all_but [cots]").starts_with("there is no column called `cots`"));
    // `look_up` of a question was shown `when([region] is [revenue] > 100, ...)`.
    assert!(refusal("sales then add [x] as look_up([region], [revenue] > 100, \"big\", otherwise [region])")
        .ends_with("`when([revenue] > 100, \"big\", otherwise [region])`"));
    // `latest` was told about `rank`; R's `if` was given the whole word list.
    assert!(!refusal("sales then add [x] as latest([revenue])").contains("rank("));
    assert!(refusal("sales then add [x] as if([revenue] > 100, 1, 2)")
        .ends_with("the grammar's word for it is `when`: `when([revenue] > 100, 1, otherwise 2)`"));
    assert!(refusal("sales then add [x] as trimws([region])").ends_with("`trim([region])`"));
    // `otherwise missing` empties a value; it drops no row.
    assert!(refusal("sales then add [x] as look_up([region], \"West\", \"w\")").contains("leave them empty with `otherwise missing`"));
    // The phrase the book swept, and the history voice of `to_whole`.
    for sentence in [
        "sales then add [x] as look_up([region], [revenue] > 100, \"big\", otherwise [region])",
        "sales then add [m] as [revenue] - [cost], [d] as [m] * 2",
        "sales then add [x] as to_whole([revenue])",
    ] {
        let m = refusal(sentence);
        assert!(!m.contains("worked out") && !m.contains(" is now ") && !m.contains("wearing"), "{sentence}\n  {m}");
    }
}

/// 2026-12-22: a question's word written as a function was told that no such
/// function exists, `startsWith` in R among them. It is shown where the word
/// goes, and every example shown is a sentence the grammar accepts.
#[test]
fn a_question_written_as_a_function_is_shown_where_its_word_goes() {
    for (asked, shown) in [
        ("contains([product], \"dge\")", "[product] contains \"dge\""),
        ("starts_with([product], \"S\")", "[product] starts with \"S\""),
        ("starts_with([product], \"S\")", "[product] starts with \"S\""),
        ("endswith([product], \"et\")", "[product] ends with \"et\""),
        ("is_in([region], \"West\", \"East\")", "[region] is in {\"West\", \"East\"}"),
        ("isin([revenue], 1, 2)", "[revenue] is in {1, 2}"),
        ("is_in([region], c(\"West\", \"East\"))", "[region] is in {\"West\", \"East\"}"),
        ("is_missing([revenue])", "[revenue] is missing"),
        ("ends_with([product], [region])", "[product] ends with [region]"),
        ("ends_with([product], c(\"t\", \"r\"))", "[product] ends with \"t\" or [product] ends with \"r\""),
    ] {
        let told = refusal(&format!("sales then keep where {asked}"));
        assert!(told.contains(&format!("is written `{shown}`")), "{asked}\n  {told}");
        assert!(!told.contains("no function"), "{asked}\n  {told}");
        let mended = format!("sales then keep where {shown}");
        assert!(compile(&mended, &sales(), "sql").is_ok(), "{mended}");
    }
    // A value that is not there leaves a gap, and so does a pattern, since these
    // words read text as itself.
    for asked in ["ends_with([product])", "str_ends([product], \"t$\")"] {
        assert!(refusal(&format!("sales then keep where {asked}")).contains("`[product] ends with \"...\"`"), "{asked}");
    }
}

/// 2026-12-22: `region == West` with no quotes was told only that the table has
/// no column called `West`, and `region %in% c(West, East)` was told to compare
/// against a column that is not there. Each is shown its own quotes.
#[test]
fn text_with_no_quotes_is_shown_them() {
    for (asked, shown) in [
        ("[region] is [West]", "[region] is \"West\""),
        ("[West] is not [region]", "\"West\" is not [region]"),
        ("[region] is in {[West], [East]}", "[region] is in {\"West\", \"East\"}"),
        ("[region] is not in {[West], \"East\"}", "[region] is not in {\"West\", \"East\"}"),
    ] {
        let told = refusal(&format!("sales then keep where {asked}"));
        assert!(told.starts_with("there is no column called `West`. If it is text"), "{asked}\n  {told}");
        assert!(told.contains(&format!("in quotes: `{shown}`. The table has: ")), "{asked}\n  {told}");
        let mended = format!("sales then keep where {shown}");
        assert!(compile(&mended, &sales(), "sql").is_ok(), "{mended}");
    }
    // A name near a column's is that column misspelled, and a number compared
    // with a name is not text.
    assert!(refusal("sales then keep where [region] is [regoin]").contains("Did you mean `region`?"));
    for asked in ["[region] is [regoin]", "[revenue] is [West]", "[region] is in {[product], \"East\"}"] {
        let told = refusal(&format!("sales then keep where {asked}"));
        assert!(!told.contains("in quotes"), "{asked}\n  {told}");
    }
}

/// 2026-12-05: R's `grepl` and stringr's `str_detect` read a regular
/// expression, and the grammar's tests read text as itself. R's binding read
/// every `grepl` as `contains`, so `grepl("^W", product)` kept no rows without
/// a word; now it hands the engine the ones that would mean something else,
/// and each is told the test it means, or that the grammar has none.
#[test]
fn a_pattern_is_told_the_test_it_means_or_that_there_is_none() {
    let told = |sentence: &str| refusal(sentence);
    assert!(told("sales then keep where grepl(\"^W\", [product], no, no, no)")
        .starts_with("`grepl` reads a pattern, and the grammar reads none, so the text is read as itself: `[product] starts with \"W\"`"));
    assert!(told("sales then keep where grepl(\"et$\", [product])").contains("`[product] ends with \"et\"`"));
    assert!(told("sales then keep where grepl(\"^Widget$\", [product])").contains("`[product] is \"Widget\"`"));
    // Text with a space in it is one piece of text.
    assert!(told("sales then keep where grepl(\"a b$\", [product])")
        .starts_with("`grepl` reads a pattern, and the grammar reads none, so the text is read as itself: `[product] ends with \"a b\"`"));
    assert!(told("sales then keep where grepl(\"^W|^G\", [product])")
        .contains("`([product] starts with \"W\") or ([product] starts with \"G\")`"));
    // A character a pattern reads specially, written with its backslash, is itself.
    assert!(told("sales then keep where grepl(\"\\.\", [product])").contains("`[product] contains \".\"`"));
    // `ignore.case` lowers the column and the text.
    assert!(told("sales then keep where grepl(\"W\", [product], yes, no, no)").contains("`lower([product]) contains \"w\"`"));
    // stringr's order is the other way round, and `negate` is a `not`.
    assert!(told("sales then keep where str_detect([product], \"^G\", yes)").contains("`not ([product] starts with \"G\")`"));
    // A pattern that needs more than text and its two ends has no test.
    let more = told("sales then keep where grepl(\"W.d\", [product])");
    assert!(more.contains("reads a pattern, and the grammar reads none") && more.contains("made in R, Python or Julia"), "{more}");
    // Every example offered is a sentence the grammar accepts.
    for (sentence, test) in [
        ("sales then keep where grepl(\"^W|^G\", [product])", "([product] starts with \"W\") or ([product] starts with \"G\")"),
        ("sales then keep where grepl(\"W\", [product], yes, no, no)", "lower([product]) contains \"w\""),
    ] {
        assert!(told(sentence).contains(test));
        let mended = format!("sales then keep where {test}");
        assert!(compile(&mended, &sales(), "sql").is_ok(), "{mended}");
    }
}

/// **The open items the book's reading logged, each told what it means**
/// (2026-12-05, later): a grouped `first` with no order, a bare column in a
/// `summarize`, `widen`'s `giving` example, the window inside a function, an
/// empty value read as a column, and a quoted name holding a quote.
#[test]
fn the_reading_items_are_told_what_they_mean() {
    let pasted = |sentence: &str, example: &str| {
        let Err(d) = compile(sentence, &sales(), "sql") else { panic!("{sentence} answered") };
        let at = d.span.expect("a caret");
        let mended = format!("{}{example}{}", &sentence[..at.start], &sentence[at.start + at.len..]);
        assert!(compile(&mended, &sales(), "sql").is_ok(), "pasted where the caret points, it was refused: {mended}");
        d.message
    };
    // `first` and `last` of each group ask what `take 1 by` asks.
    for sentence in [
        "sales then summarize [f] as first([product]) by [region]",
        "sales then add [l] as last([cost]) by [region]",
        "sales then widen name [region], value first([revenue])",
    ] {
        let m = refusal(sentence);
        assert!(m.contains("nothing has said what order the rows are in") && m.contains("`then sort [ordered_on] then "), "{sentence}\n  {m}");
        // The example, followed in place of the step. A `widen` that said no
        // `by` is shown its `by` without the column it is told to sort by,
        // which would otherwise make its cells (2026-12-06).
        let example = m.rsplit_once("Sort before it: `").map(|(_, e)| e.trim_end_matches('`')).expect("an example");
        let sorted = format!("sales {example}");
        assert!(compile(&sorted, &sales(), "sql").is_ok(), "{sorted}");
    }
    assert!(refusal("sales then widen name [region], value first([revenue])")
        .ends_with("`then sort [ordered_on] then widen name [region], value first([revenue]) by [product, cost]`"));
    // Ungrouped, they read the rows the pipeline reached, as `take` does; a
    // join still unsettles that.
    assert!(compile("sales then summarize [f] as first([product])", &sales(), "sql").is_ok());
    // A bare column beside an aggregate: say which value, or `add ... by`.
    assert!(pasted("sales then summarize [revenue], [t] as total([revenue]) by [region]", "[revenue] as total([revenue])")
        .ends_with("the verb is `add`: `add [t] as total([revenue]) by [region]`"));
    assert!(refusal("sales then summarize [region], [t] as total([revenue]) by [region]")
        .starts_with("`[region]` is one of the columns in `by`"));
    // `giving` names the column its names come from.
    assert!(refusal("sales then widen name [region], value [revenue] missing 0")
        .ends_with("the names the values in `[region]` make, as `giving [q1, q2, q3]` does where they are q1, q2 and q3"));
    // The window inside a function, said plainly with the reader's own value.
    assert!(refusal("sales then sort [ordered_on] then add [r] as round_to(rolling(average([revenue]), 3), 1)")
        .starts_with("`rolling(average([revenue]), 3)` is computed along the rows, so it has to be a column of its own before `round_to(...)` can use it"));
    // R's `otherwise = missing` arrives as `[missing]`.
    assert!(refusal("sales then add [k] as look_up([region], \"West\", \"w\", otherwise [missing])")
        .contains("An empty value is not a column: the text form writes it `missing`, without brackets, R writes `NA`, and Python `None`."));
    // A name that needs quotes and holds one, as a binding writes it.
    assert!(refusal("sales then keep where [\"x,\"y\"] > 1").ends_with("rename that column in R, Python or Julia before the pipeline"));
}

/// What a review of the reading's fixes found in their messages (2026-12-06):
/// each is pasted back where it points, or said in the order a reader meets it.
#[test]
fn the_review_of_those_items_is_told_what_it_means() {
    let pasted = |sentence: &str, example: &str| {
        let Err(d) = compile(sentence, &sales(), "sql") else { panic!("{sentence} answered") };
        let at = d.span.expect("a caret");
        let mended = format!("{}{example}{}", &sentence[..at.start], &sentence[at.start + at.len..]);
        assert!(compile(&mended, &sales(), "sql").is_ok(), "pasted where the caret points, it was refused: {mended}");
        d.message
    };
    // A bare text column is offered what text can take, and `add` is written
    // from the reader's own values, not from the bare column.
    let m = pasted("sales then summarize [product], [t] as total([revenue]) by [region]", "[product] as largest([product])");
    assert!(m.contains("`[product] as largest([product])`") && m.ends_with("`add [t] as total([revenue]) by [region]`"), "{m}");
    let m = pasted("sales then summarize [ordered_on] by [region]", "[ordered_on] as largest([ordered_on])");
    assert!(!m.contains("total") && !m.contains("`add"), "{m}");
    assert!(refusal("sales then summarize [cost], [t] as total([revenue]) by [region]")
        .ends_with("`add [t] as total([revenue]) by [region]`"));
    // A misspelled column is told before the want of a sort.
    assert!(refusal("sales then summarize [f] as first([revenue]) by [regoin]").starts_with("there is no column called `regoin`"));
    assert!(refusal("sales then summarize [f] as first([revnue]) by [region]").starts_with("there is no column called `revnue`"));
    // A `pick` or a `rename` that takes the sort's column away takes its order.
    for sentence in [
        "sales then sort [ordered_on] then pick [region, revenue] then add [f] as first([revenue]) by [region]",
        "sales then sort [ordered_on] then pick [region, revenue] then take 1 by [region]",
        "sales then sort [ordered_on] then pick all_but [ordered_on] then add [n] as row_number() by [region]",
    ] {
        assert!(refusal(sentence).ends_with("keep `[ordered_on]` in the `pick`, or sort after it"), "{sentence}");
    }
    assert!(refusal("sales then sort [ordered_on] then rename [day] as [ordered_on] then take 1 by [region]")
        .ends_with("sort after the `rename`, by the new name"));
    assert!(compile("sales then sort [ordered_on] then pick [region, revenue, ordered_on] then add [f] as first([revenue]) by [region]", &sales(), "sql").is_ok());
    // And a step that sets its own order says nothing about a lost one.
    let m = refusal("sales then sort [ordered_on] then pick [region, revenue] then summarize [t] as total([revenue]) by [region] then take 1 by [region]");
    assert!(!m.contains("took that column away"), "{m}");
}

/// What a second pass over the review's logged items settled (2026-12-06).
#[test]
fn the_logged_items_are_told_in_the_right_order() {
    // A misspelled column is told before the want of an order, in the
    // refusals that run before the step's own check as well.
    for pipeline in [
        "sales then take 1 by [regoin]",
        "sales then add [r] as row_number() by [regoin]",
        "sales then add [r] as rolling(average([revnue]), 3)",
        "sales then take 2 by [regoin] with ties",
    ] {
        let m = refusal(pipeline);
        assert!(m.starts_with("there is no column called"), "{pipeline}\n{m}");
    }
    // With every column there, the order is what is asked for.
    assert!(refusal("sales then take 1 by [region]").contains("Sort before it"));

    // A group of one row has a first row without a sort.
    let one = "sales then summarize [r] as total([revenue]) by [region, product]";
    for after in [
        "widen name [product], value first([r]) by [region] giving [Widget, Gadget]",
        "add [x] as [r] * 2 then keep where [r] > 0 then widen name [product], value last([r]) by [region] giving [Widget, Gadget]",
        "add [f] as first([r]) by [region, product]",
    ] {
        let pipeline = format!("{one} then {after}");
        assert!(compile(&pipeline, &sales(), "sql").is_ok(), "{pipeline}");
    }
    // A minus sign before a sort key is told the direction in full, where
    // its caret points.
    for (sentence, example) in [
        ("sales then sort -[revenue]", "sort [revenue] descending"),
        ("sales then sort -revenue", "sort [revenue] descending"),
        ("sales then sort [region], -[revenue] missing first", "sort [region], [revenue] descending missing first"),
    ] {
        let Err(d) = compile(sentence, &sales(), "sql") else { panic!("{sentence} answered") };
        assert!(d.message.ends_with(&format!("in full: `{example}`")), "{sentence}\n{}", d.message);
        let at = d.span.expect("a caret");
        let mended = format!("{}{example}{}", &sentence[..at.start], &sentence[at.start + at.len..]);
        let step = sentence.find("sort").unwrap();
        let mended = if mended.matches("sort").count() > 1 { format!("{}{example}", &sentence[..step]) } else { mended };
        assert!(compile(&mended, &sales(), "sql").is_ok(), "{mended}");
    }

    // Not when a group holds more than one, or a key column was written over.
    for after in [
        "summarize [f] as first([r]) by [region]",
        "add [product] as \"x\" then widen name [product], value first([r]) by [region] giving [x]",
        "rename [p] as [product] then widen name [p], value first([r]) by [region] giving [Widget, Gadget]",
    ] {
        let m = refusal(&format!("{one} then {after}"));
        assert!(m.contains("nothing has said what order"), "{after}\n{m}");
    }
}

/// The engine's edges from the same review (2026-12-06).
#[test]
fn the_review_edges_are_told_what_they_are() {
    // `missing` is told its own message, not the want of a sort.
    let m = refusal("sales then widen name [product], value total([revenue]) by [region] missing first([cost]) giving [Widget, Gadget]");
    assert!(m.starts_with("`missing` fills one cell at a time"), "{m}");
    // A group's own column is the same in every row of the group.
    assert!(compile("sales then summarize [f] as first([region]), [t] as total([revenue]) by [region]", &sales(), "sql").is_ok());
    // A sort by the group's own columns orders nothing inside a group.
    for pipeline in [
        "sales then sort [region] then take 1 by [region]",
        "sales then sort [region] then summarize [f] as first([product]) by [region]",
        "sales then sort [region] then add [n] as row_number() by [region]",
        "sales then sort [region] then take 1 by [region, product]",
    ] {
        let m = refusal(pipeline);
        assert!(m.contains("which is the same in every row of a group") && m.ends_with("`sort [region], [ordered_on]`"), "{pipeline}\n{m}");
    }
    for pipeline in [
        "sales then sort [region], [revenue] then take 1 by [region]",
        "sales then sort [region] then add [n] as row_number()",
    ] {
        assert!(compile(pipeline, &sales(), "sql").is_ok(), "{pipeline}");
    }
    // `desc(...)` around several columns, bracketed or bare.
    for pipeline in ["sales then sort desc([revenue], [cost])", "sales then sort desc([revenue, cost])", "sales then sort desc(revenue, cost)"] {
        assert!(refusal(pipeline).ends_with("`sort [revenue] descending, [cost] descending`"), "{pipeline}");
    }
    // A value named like a `by` column is told so, not that two names differ
    // in case, and the step it is given is accepted.
    let m = refusal("sales then summarize [region] as total([revenue]) by [region]");
    assert!(m.ends_with("`summarize [total_revenue] as total([revenue]) by [region]`"), "{m}");
    assert!(compile("sales then summarize [total_revenue] as total([revenue]) by [region]", &sales(), "sql").is_ok());
    // A name read from a column of numbers is a number; text around it is the
    // pattern's, and the step it is given is accepted.
    let marks = Schema::new([("student", Type::Text), ("year", Type::Number), ("mark", Type::Number)]);
    let Err(d) = compile("marks then widen name [year], value [mark] by [student] giving [y2002, y2003]", &marks, "sql") else {
        panic!("a text name from a number column was accepted")
    };
    let fixed = "widen name \"y{year}\", value [mark] by [student] giving [y2002, y2003]";
    assert!(d.message.ends_with(&format!("`{fixed}`")), "{}", d.message);
    assert!(compile(&format!("marks then {fixed}"), &marks, "sql").is_ok());
    // The engine's own printer writes an argument without a pair of its own,
    // as both bindings do.
    let printed = compile("sales then add [k] as when([product] starts with \"W\", round_below([revenue] / 7), otherwise 0)", &sales(), "god").unwrap().text;
    assert!(printed.contains("when([product] starts with \"W\", round_below([revenue] / 7), otherwise 0)"), "{printed}");
}

/// Paste `example` where the refusal of `sentence` puts its caret, compile
/// the result, and hand back the message. The example must be the message's
/// own, written at its end.
fn pasted_at_caret(sentence: &str, example: &str) -> String {
    let Err(d) = compile(sentence, &sales(), "sql") else { panic!("{sentence} answered") };
    assert!(d.message.ends_with(&format!("`{example}`")), "{sentence}\n  {}", d.message);
    let at = d.span.expect("a caret");
    let mended = format!("{}{example}{}", &sentence[..at.start], &sentence[at.start + at.len..]);
    assert!(compile(&mended, &sales(), "sql").is_ok(), "pasted where the caret points, it was refused: {mended}");
    d.message
}

/// A second review of the order the checker tracks (2026-12-06): sentences
/// accepted whose answer hung on an order nobody had set, each now refused.
#[test]
fn an_order_nobody_set_is_refused_wherever_it_hides() {
    for pipeline in [
        // A `widen` that says no `by` makes a cell of every other column, the
        // sort's own among them, so the sort orders nothing inside one.
        "sales then sort [ordered_on] then widen name [product], value first([revenue])",
        // The values an `add where` or a `summarize where` makes are read by
        // every rule about order, as values written out are.
        "sales then sort [region] then summarize where name starts with \"rev\" as first(value) by [region]",
        "sales then add where name starts with \"rev\" as running_total(value) by [region]",
        "sales then add where name starts with \"rev\" as previous(value)",
        "sales then add where name starts with \"rev\" as rolling(average(value), 3)",
        // A step that writes over the sort's column loses its order.
        "sales then sort [revenue] descending then add [revenue] as [revenue] * -1 then take 1 by [region]",
        "sales then sort [revenue] then fill_missing [revenue] as 0 then summarize [f] as first([product]) by [region]",
        "sales then sort [revenue] then add where name starts with \"rev\" as value * 2 then take 1 by [region]",
        // `add_combinations` adds rows that the `sort` did not put in order.
        "sales then sort [ordered_on] then add_combinations [region, product] then take 1 by [region]",
        // An order asked for and lost is refused wherever the rows are read
        // in it, grouped or not.
        "sales then sort [cost] then pick [region, revenue] then summarize [f] as first([revenue])",
        "sales then sort [cost] then pick [region, revenue] then summarize [l] as last([revenue])",
        "sales then sort [cost] then pick [region, product] then summarize [j] as join_rows([product], \",\") by [region]",
        "sales then sort [cost] then pick [region, product] then summarize [j] as join_rows([product], \",\")",
        "sales then sort [cost] then pick [region, product, ordered_on] then widen name [region], value join_rows([product], \",\") by [ordered_on] giving [East, West]",
        "sales then sort [cost] then add [cost] as 0 then add [f] as first([revenue])",
    ] {
        assert!(compile(pipeline, &sales(), "sql").is_err(), "accepted: {pipeline}");
    }
    // Each says which step lost the order.
    assert!(refusal("sales then sort [revenue] descending then add [revenue] as [revenue] * -1 then take 1 by [region]")
        .ends_with("the `add` after it wrote new values into that column, so that order can no longer be read: give the new values a name of their own, or sort after the `add`"));
    assert!(refusal("sales then sort [revenue] then fill_missing [revenue] as 0 then summarize [f] as first([product]) by [region]")
        .ends_with("the `fill_missing` after it wrote into that column, so that order can no longer be read: sort after the `fill_missing`"));
    assert!(refusal("sales then sort [ordered_on] then add_combinations [region, product] then take 1 by [region]")
        .ends_with("adds rows that the `sort` did not put in order: sort after the `add_combinations`"));
    let m = refusal("sales then sort [cost] then pick [region, revenue] then summarize [f] as first([revenue])");
    assert!(m.starts_with("`first` reads the rows in the order they are in") && m.ends_with("keep `[cost]` in the `pick`, or sort after it"), "{m}");
    assert!(refusal("sales then sort [cost] then pick [region, product] then summarize [j] as join_rows([product], \",\") by [region]")
        .starts_with("`join_rows` after a `sort` joins the values in the order the rows are in"));
    // The `add where` is handed back as it was written.
    assert!(refusal("sales then add where name starts with \"rev\" as running_total(value) by [region]")
        .ends_with("`then sort [ordered_on] then add where name starts with \"rev\" as running_total(value) by [region]`"));

    // Still accepted: with no sort anywhere, an ungrouped `first` reads the
    // first row the pipeline reached, and `join_rows` joins the values in
    // their own order;
    // a value that is the same in every row needs no order; a sort that
    // still holds is an order; and a group of one row has a first row.
    for pipeline in [
        "sales then summarize [f] as first([revenue])",
        "sales then summarize [j] as join_rows([product], \",\") by [region]",
        "sales then sort [cost] then pick [region, revenue] then summarize [f] as first(2)",
        "sales then sort [cost] then pick [region, revenue, cost] then summarize [f] as first([revenue])",
        "sales then sort [cost] then add [c] as [cost] * 2 then take 1 by [region]",
        "sales then sort [ordered_on] then widen name [product], value first([revenue]) by [region, cost]",
        "sales then summarize [t] as total([revenue]) by [region] then sort [region] then add [f] as first([t]) by [region]",
        "sales then summarize [t] as total([revenue]) by [region, product] then sort [region] then widen name [product], value first([t]) by [region] giving [Widget, Gadget]",
        "sales then summarize [t] as total([revenue]) by [region] then sort [region] then take 1 by [region]",
    ] {
        assert!(compile(pipeline, &sales(), "sql").is_ok(), "refused: {pipeline}");
    }
}

/// The messages that review found, each pasted where its caret points
/// (2026-12-06).
#[test]
fn the_second_review_of_order_is_told_where_to_mend_it() {
    // A sort by the group's own column is mended where it stands, keeping
    // its directions and its `missing first`, and `take_last` is named.
    let m = pasted_at_caret("sales then sort [region] then take 1 by [region]", "sort [region], [ordered_on]");
    assert!(m.starts_with("`take ... by` reads each group's rows in their order, and this `sort`, before it, orders the rows by `[region]`, which is the same in every row of a group"), "{m}");
    let m = pasted_at_caret(
        "sales then sort [region] descending missing first then take_last 1 by [region]",
        "sort [region] descending, [ordered_on] missing first",
    );
    assert!(m.starts_with("`take_last ... by` reads each group's rows"), "{m}");
    pasted_at_caret("sales then sort [region] then summarize [f] as first([product]) by [region]", "sort [region], [ordered_on]");
    pasted_at_caret("sales then sort [region] then add [n] as row_number() by [region]", "sort [region], [ordered_on]");
    pasted_at_caret("sales then sort [region] then summarize where name starts with \"rev\" as first(value) by [region]", "sort [region], [ordered_on]");
    // A sort column that is itself a group column is not offered.
    assert!(refusal("sales then sort [ordered_on] then take 1 by [ordered_on]")
        .ends_with("by the column that holds the order: `sort [ordered_on], [when]`"));
    assert!(refusal("sales then take 1 by [ordered_on]").contains("`then sort [when] then take 1 by [ordered_on]`"));
    // A `widen` that said no `by` is shown the `by` without the order.
    let m = pasted_at_caret(
        "sales then sort [ordered_on] then widen name [product], value first([revenue])",
        "widen name [product], value first([revenue]) by [region, cost]",
    );
    assert!(m.starts_with("`widen` was not told `by`, so each cell takes the rows that agree on every other column, `[ordered_on]` among them"), "{m}");
    // Grouped and with nothing sorted, `take_last` is named as itself.
    assert_eq!(
        refusal("sales then take_last 1 by [region]"),
        "`take_last ... by` gives the last rows of each group, and nothing has said what order the rows are in, so \"last\" has no meaning yet. Sort before it: `then sort [ordered_on] then take_last 1 by [region]`"
    );

    // A misspelled column is told before a sort by the group's column.
    assert!(refusal("sales then sort [region] then summarize [f] as first([revnue]) by [region]").starts_with("there is no column called `revnue`"));
    assert!(refusal("sales then sort [region] then take 1 by [regoin]").starts_with("there is no column called `regoin`"));

    // `all_but` is under the caret, and `descending` after its columns is read.
    pasted_at_caret("sales then drop_missing all_but then take 1", "drop_missing");
    let Err(d) = compile("sales then sort all_but then take 1", &sales(), "sql") else { panic!("answered") };
    assert_eq!(d.span.map(|s| (s.start, s.len)), Some((11, 12)), "under `sort all_but`");
    pasted_at_caret(
        "sales then sort all_but [cost] descending",
        "sort [region] descending, [product] descending, [revenue] descending, [ordered_on] descending",
    );
    pasted_at_caret("sales then sort all_but [cost, region] missing first", "sort [product], [revenue], [ordered_on] missing first");

    // A minus or a `desc` with `descending` after it, several columns behind
    // one minus, and a `desc` holding something that is not a column.
    for (sentence, example) in [
        ("sales then sort -[revenue] descending", "sort [revenue] descending"),
        ("sales then sort desc([revenue]) descending", "sort [revenue] descending"),
        ("sales then sort -[revenue, cost]", "sort [revenue] descending, [cost] descending"),
        ("sales then sort desc([revenue], missing)", "sort [revenue] descending"),
    ] {
        let m = refusal(sentence);
        assert!(m.ends_with(&format!("in full: `{example}`")), "{sentence}\n{m}");
        assert!(compile(&format!("sales then {example}"), &sales(), "sql").is_ok(), "{example}");
    }

    // `value` in a `summarize where` is told in its own words, under itself.
    let m = pasted_at_caret("sales then summarize where name starts with \"rev\" as value by [region]", "row_count()");
    assert!(m.contains("Wrap it: `total(value)`, `average(value)`, `largest(value)`"), "{m}");
    let sentence = "sales then summarize where name starts with \"rev\" as value by [region]";
    let at = compile(sentence, &sales(), "sql").err().and_then(|d| d.span).expect("a caret");
    assert_eq!(&sentence[at.start..at.start + at.len], "value");
    assert!(compile("sales then summarize where name starts with \"rev\" as total(value) by [region]", &sales(), "sql").is_ok());
    pasted_at_caret("sales then summarize where name starts with \"rev\" as total(value) + value by [region]", "largest(value)");

    // `widen`'s number refusal is under the step its example replaces, and a
    // date is refused the same way, in words where no example can be known.
    pasted_at_caret(
        "sales then widen name [revenue], value [cost] by [region] giving [r10, r20]",
        "widen name \"r{revenue}\", value [cost] by [region] giving [r10, r20]",
    );
    pasted_at_caret(
        "sales then widen name [ordered_on], value [revenue] by [region] giving [d2024-01-03, d2024-01-04]",
        "widen name \"d{ordered_on}\", value [revenue] by [region] giving [d2024-01-03, d2024-01-04]",
    );
    assert_eq!(
        refusal("sales then widen name [ordered_on], value [revenue] by [region] giving [d2024]"),
        "`[ordered_on]` holds dates, so the columns it names are dates too, each written as its year, month and day with a dash between, and `d2024` is not one. Text around the date is written in the name"
    );
    assert!(compile("sales then widen name [ordered_on], value [revenue] by [region] giving [2024-01-03, 2024-01-04]", &sales(), "sql").is_ok());

    // Every value named like a `by` column is renamed, each to a name new to
    // the whole step.
    pasted_at_caret(
        "sales then summarize [product] as total([revenue]), [region] as total([cost]) by [region, product]",
        "summarize [total_revenue] as total([revenue]), [total_cost] as total([cost]) by [region, product]",
    );
    pasted_at_caret(
        "sales then summarize [region] as total([revenue]), [Total_Revenue] as total([cost]) by [region]",
        "summarize [total_revenue_2] as total([revenue]), [Total_Revenue] as total([cost]) by [region]",
    );
}

/// **A `when` without its `otherwise` where no value goes was told as the word alone** (2026-12-28), `sort(when)`. The line has it whole.
#[test]
fn an_unfinished_when_is_made_a_column_first() {
    for (sentence, line) in [
        ("sales then sort when([region] is \"West\", 1)", "then add [key] as when([region] is \"West\", 1, otherwise missing) then sort [key]"),
        ("sales then sort when([region] is \"West\", 1, 2) descending", "then add [key] as when([region] is \"West\", 1, otherwise 2) then sort [key] descending"),
        (
            "sales then summarize [n] as row_count() by when([revenue] > 100, \"big\")",
            "then add [key] as when([revenue] > 100, \"big\", otherwise missing) then summarize [n] as row_count() by [key]",
        ),
    ] {
        let said = refusal(sentence);
        assert!(said.ends_with(&format!("Make it a column first: `{line}`")), "{sentence}\n{said}");
        assert!(compile(&format!("sales {line}"), &sales(), "sql").is_ok(), "{line}");
    }
    // R's `case_when` ends in `TRUE ~ "small"`, and the line says it with the word.
    for rest in ["\"small\"", "[cost]", "missing"] {
        let said = refusal(&format!("sales then add [k] as when([revenue] > 100, \"big\", yes, {rest})"));
        let line = said.split('`').rev().nth(1).unwrap().to_string();
        assert!(said.starts_with("`when` says with `otherwise` what the rows that are left get: `when([revenue] > 100, \"big\", otherwise "), "{said}");
        assert!(line.ends_with(&format!("{rest})")), "{said}");
    }
    assert!(refusal("sales then sort when([revenue] > 100, 1, yes, 2)").ends_with("`then add [key] as when([revenue] > 100, 1, otherwise 2) then sort [key]`"));
    // A step that is right in every other way still asks for it.
    assert!(refusal("sales then add [k] as when([revenue] > 100, 1)").contains("so it ends with `otherwise`"));
}

/// **`join_rows` after a sort by its own group's columns is refused, as
/// `first` is** (2026-12-08, found by a review). Every row of a group holds the
/// same `[region]`, so the sort orders nothing inside one, and the values were
/// joined in whatever order the engine met them: four texts in four runs of a
/// large table.
#[test]
fn join_rows_after_a_sort_by_its_own_group_is_refused() {
    for sentence in [
        "sales then sort [region] then add [j] as join_rows([product], \", \") by [region]",
        "sales then sort [region] then summarize [j] as join_rows([product], \", \") by [region]",
    ] {
        let said = refusal(sentence);
        assert!(said.starts_with("`join_rows` reads each group's rows in their order, and this `sort`, before it, orders the rows by `[region]`"), "{sentence}\n{said}");
    }
}
