//! Which columns of an answer are still a table's own column. A binding gives
//! those back with the order that a factor or a categorical had.

use god_core::check::Tables;
use god_core::{carried_through, Schema, Type};

/// `name <- table.column + table.column`, in the answer's order.
fn told(pipeline: &str) -> String {
    let visits = Schema::new([("day", Type::Text), ("town", Type::Text), ("q1", Type::Number), ("q2", Type::Number)]);
    let others = Tables::new([
        ("towns", Schema::new([("town", Type::Text), ("size", Type::Text)])),
        ("places", Schema::new([("name", Type::Text), ("size", Type::Text)])),
        ("more", visits.clone()),
    ]);
    carried_through(pipeline, &visits, &others)
        .unwrap_or_else(|d| panic!("refused:\n{pipeline}\n{}", d.message))
        .iter()
        .map(|(name, from)| {
            let from: Vec<String> = from.iter().map(|o| format!("{}.{}", o.table, o.column)).collect();
            format!("{name} <- {}", from.join(" + "))
        })
        .collect::<Vec<_>>()
        .join("; ")
}

#[test]
fn a_step_that_only_chooses_rows_or_columns_carries_what_is_left() {
    for step in ["keep where [day] > \"a\"", "sort [day]", "take 3", "drop_duplicates", "drop_missing [day]"] {
        assert_eq!(told(&format!("visits then pick [day] then {step}")), "day <- visits.day", "{step}");
    }
    assert_eq!(told("visits then pick [q1, day]"), "q1 <- visits.q1; day <- visits.day");
    assert_eq!(told("visits then pick [day, town] then add_combinations [day, town]"), "day <- visits.day; town <- visits.town");
}

#[test]
fn a_made_column_is_nobodys_and_a_renamed_one_is_still_the_same() {
    let days = "visits then pick [day]";
    assert_eq!(told(&format!("{days} then add [day] as upper([day])")), "");
    assert_eq!(told(&format!("{days} then add [n] as 1")), "day <- visits.day");
    assert_eq!(told(&format!("{days} then add [weekday] as [day]")), "day <- visits.day; weekday <- visits.day");
    assert_eq!(told(&format!("{days} then rename [weekday] as [day]")), "weekday <- visits.day");
    assert_eq!(told(&format!("{days} then fill_missing [day] as \"none\"")), "");
    // Made once and then carried is still made.
    assert_eq!(told(&format!("{days} then add [day] as upper([day]) then take 2")), "");
}

#[test]
fn a_group_is_carried_and_what_is_worked_out_is_not() {
    assert_eq!(told("visits then summarize [q1] as total([q1]) by [day]"), "day <- visits.day");
    assert_eq!(told("visits then sort [q1] then summarize [day] as first([day]) by [town]"),
        "town <- visits.town");
    assert_eq!(told("visits then lengthen [q1, q2] as name [quarter], value [score]"), "day <- visits.day; town <- visits.town");
    assert_eq!(told("visits then widen name [town], value total([q1]) by [day]"), "day <- visits.day");
}

#[test]
fn a_column_from_two_tables_names_both() {
    assert_eq!(told("visits then pick [day, town] then join towns by [town]"),
        "day <- visits.day; town <- visits.town; size <- towns.size");
    assert_eq!(told("visits then pick [day, town] then join towns by [town] unmatched \"both\""),
        "day <- visits.day; town <- visits.town + towns.town; size <- towns.size");
    assert_eq!(told("visits then pick [day, town] then join places by [town] is [name] unmatched \"both\""),
        "day <- visits.day; town <- visits.town + places.name; size <- places.size");
    assert_eq!(told("visits then add_rows more then pick [day]"), "day <- visits.day + more.day");
    // A made column stays made, whatever table comes after.
    assert_eq!(told("visits then pick [town] then add [town] as upper([town]) then join towns by [town] unmatched \"both\""), "size <- towns.size");
}
