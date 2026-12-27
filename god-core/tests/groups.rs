//! A note where a table comes in groups, and the sentence has a step that could have worked in them.
//!
//! A step names its own groups, as `by`, so what dplyr's `group_by()` did to the table before says nothing to it. Which steps that
//! makes a difference to is asked here, and that the step in the note is one that runs.

use god_core::check::Tables;
use god_core::diagnostic::Diagnostic;
use god_core::{groups_passed_over, Schema, Type};

fn asked(sentence: &str, groups: &[&str]) -> Option<Diagnostic> {
    let orders = Schema::new([
        ("id", Type::Number),
        ("customer", Type::Text),
        ("shop", Type::Text),
        ("sold on", Type::Date),
        ("price", Type::Number),
        ("cost", Type::Number),
    ]);
    let others = Tables::new([("people", Schema::new([("customer", Type::Text), ("town", Type::Text)]))]);
    let groups: Vec<String> = groups.iter().map(|group| group.to_string()).collect();
    groups_passed_over(sentence, &orders, &others, &groups).unwrap_or_else(|d| panic!("refused:\n{sentence}\n{}", d.message))
}

fn note(sentence: &str, groups: &[&str]) -> String {
    asked(sentence, groups).unwrap_or_else(|| panic!("no note:\n{sentence}")).message
}

#[test]
fn a_step_that_reads_the_whole_table_says_so() {
    assert_eq!(
        note("orders then summarize [spent] as total([price])", &["customer"]),
        "the table is grouped by `[customer]`, and god does not use that grouping, so `summarize` works on the whole table. Name the \
         groups in the step itself: `summarize [spent] as total([price]) by [customer]`"
    );
    assert_eq!(
        note("orders then keep where [price] > 5 then add [usual] as average([price])", &["shop", "sold on"]),
        "the table is grouped by `[shop]` and `[sold on]`, and god does not use that grouping, so `add` works on the whole table. Name \
         the groups in the step itself: `add [usual] as average([price]) by [shop, sold on]`"
    );
}

/// The step in the note takes the place of the one above the caret, and the sentence runs and has no note.
#[test]
fn the_step_in_the_note_works_in_the_groups() {
    for (sentence, step) in [
        ("orders then summarize [spent] as total([price]), [n] as row_count()", "summarize [spent] as total([price]), [n] as row_count() by [customer]"),
        ("orders then summarize where kind is \"number\" as average(value)", "summarize where kind is \"number\" as average(value) by [customer]"),
        ("orders then add [share] as [price] / total([price])", "add [share] as [price] / total([price]) by [customer]"),
        ("orders then sort [price] then add [before] as previous([price])", "add [before] as previous([price]) by [customer]"),
        ("orders then add [place] as rank([price])", "add [place] as rank([price]) by [customer]"),
        ("orders then sort [price] descending then take 2", "take 2 by [customer]"),
        ("orders then sort [price] descending then take 2 with ties", "take 2 by [customer] with ties"),
        ("orders then sort [sold on] then take_last 1", "take_last 1 by [customer]"),
        ("orders then add_combinations [shop, sold on]", "add_combinations [shop, sold on] by [customer]"),
        ("orders then join people by [customer] then summarize [n] as unique_count([town])", "summarize [n] as unique_count([town]) by [customer]"),
    ] {
        let found = asked(sentence, &["customer"]).unwrap_or_else(|| panic!("no note:\n{sentence}"));
        let line = found.message.split(": `").nth(1).and_then(|rest| rest.split('`').next()).unwrap_or_else(|| panic!("{}", found.message));
        assert_eq!(line, step, "{sentence}");
        let at = found.span.expect("the note stands under its step");
        let mended = format!("{}{line}{}", &sentence[..at.start], &sentence[at.start + at.len..]);
        assert_eq!(asked(&mended, &["customer"]), None, "{mended}");
    }
}

#[test]
fn a_step_that_means_one_thing_in_groups_and_out_of_them_has_no_note() {
    for sentence in [
        "orders then keep where [price] > 5",
        "orders then pick [customer, price]",
        "orders then add [profit] as [price] - [cost]",
        "orders then sort [price] descending",
        "orders then drop_duplicates",
        "orders then drop_missing [price]",
        "orders then fill_missing [price] as 0",
        "orders then rename [who] as [customer]",
        "orders then lengthen [price, cost] as name [what], value [much]",
        // Any rows at all, to look at: nothing says which come first in a group.
        "orders then take 5",
        // Its own groups, whichever they are.
        "orders then summarize [spent] as total([price]) by [shop]",
        "orders then add [usual] as average([price]) by [customer] then sort [price] then take 3",
    ] {
        assert_eq!(asked(sentence, &["customer"]).map(|d| d.message), None, "{sentence}");
    }
    // A table in no groups.
    assert_eq!(asked("orders then summarize [spent] as total([price])", &[]).map(|d| d.message), None);
}

#[test]
fn the_first_of_several_steps_is_told_and_no_other() {
    let sentence = "orders then add [usual] as average([price]) then sort [price] then take 2";
    let found = asked(sentence, &["customer"]).expect("a note");
    assert!(found.message.contains("so `add` works on the whole table"), "{}", found.message);
    // And then the reader has named the groups once, and means what the later steps say.
    assert_eq!(asked("orders then add [usual] as average([price]) by [customer] then sort [price] then take 2", &["customer"]), None);
}

#[test]
fn a_column_that_is_renamed_is_called_what_it_is_called_there() {
    let said = note("orders then rename [who] as [customer] then summarize [n] as row_count()", &["customer"]);
    assert!(said.contains("grouped by `[who]`") && said.ends_with("`summarize [n] as row_count() by [who]`"), "{said}");
    let said = note("orders then rename as upper(name) then summarize [n] as row_count()", &["customer", "shop"]);
    assert!(said.ends_with("`summarize [n] as row_count() by [CUSTOMER, SHOP]`"), "{said}");
}

#[test]
fn a_step_that_cannot_name_the_groups_is_told_what_it_needs() {
    let gone = note("orders then pick [price, shop] then summarize [spent] as total([price])", &["customer", "shop"]);
    assert!(gone.ends_with("Name the groups in the step itself, with `by`, and keep `[customer]` in the table until then"), "{gone}");
    // The groups' own column is made anew by the step, which cannot name it as well.
    let made = note("orders then summarize [customer] as smallest([customer])", &["customer"]);
    assert!(made.ends_with("Name the groups in the step itself, with `by`"), "{made}");
    // A `take` that could not have worked in them says nothing.
    assert_eq!(asked("orders then pick [price] then sort [price] then take 2", &["customer"]), None);
}
