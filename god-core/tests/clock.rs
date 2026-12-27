//! A note where a sentence reads the clock of a time that its table keeps in a zone of its own.
//!
//! Every engine works with a time in UTC, so a moment is one moment everywhere. Its hour, its day and its text are not: 08:30 in
//! Chicago is 14:30 in UTC. Which steps read a clock is asked here, and which only put moments in order or compare two of them.

use god_core::carried::Origin;
use god_core::check::Tables;
use god_core::clock::Clock;
use god_core::{clocks_read, Schema, Type};

fn clock(table: &str, column: &str) -> Clock {
    Clock { origin: Origin { table: table.to_string(), column: column.to_string() }, zone: "America/Chicago".to_string() }
}

/// Every note, and the column each is about.
fn notes(sentence: &str) -> Vec<(String, String)> {
    let visits = Schema::new([
        ("id", Type::Number),
        ("at", Type::Timestamp),
        ("end", Type::Timestamp),
        ("day", Type::Date),
        ("place", Type::Text),
    ]);
    let others = Tables::new([
        ("places", Schema::new([("place", Type::Text), ("opened", Type::Timestamp)])),
        ("late", visits.clone()),
    ]);
    let clocks = [clock("visits", "at"), clock("places", "opened"), clock("late", "at")];
    clocks_read(sentence, &visits, &others, &clocks)
        .unwrap_or_else(|d| panic!("refused:\n{sentence}\n{}", d.message))
        .into_iter()
        .map(|(note, clock)| (note.message, format!("{}.{}", clock.origin.table, clock.origin.column)))
        .collect()
}

/// The one note a sentence gives.
fn note(sentence: &str) -> String {
    let mut all = notes(sentence);
    assert_eq!(all.len(), 1, "{sentence}\n{all:?}");
    all.remove(0).0
}

#[test]
fn a_part_of_a_time_is_read_from_a_clock() {
    for asked in ["hour([at])", "day([at])", "weekday([at])", "month([at])", "year([at])", "to_date([at])", "to_text([at])"] {
        let said = note(&format!("visits then add [x] as {asked}"));
        assert_eq!(
            said,
            format!(
                "`[at]` is kept in the time zone America/Chicago, and god reads a time in UTC, so `{asked}` is worked out in UTC. \
                 To read the clock that `[at]` shows, take its zone away first"
            )
        );
        // A column that its table keeps in UTC, or with no zone at all, has no note.
        assert_eq!(notes(&format!("visits then add [x] as {}", asked.replace("[at]", "[end]"))), vec![], "{asked}");
    }
    assert!(note("visits then keep where hour([at]) > 8").contains("so `hour([at])` is worked out in UTC"));
    assert!(note("visits then summarize [first] as smallest(to_date([at])) by [place]").contains("so `to_date([at])` is"));
}

#[test]
fn a_moment_is_the_same_on_every_clock() {
    for sentence in [
        "visits then sort [at]",
        "visits then sort [at] then take 2",
        "visits then summarize [n] as row_count() by [at]",
        "visits then keep where [at] > [end]",
        "visits then keep where [at] is missing",
        "visits then summarize [last] as largest([at]) by [place]",
        "visits then pick [at] then drop_duplicates",
        // Written in UTC, as R's own times are.
        "visits then keep where [at] > to_datetime(\"2026-01-15 12:00:00Z\")",
        "visits then keep where [at] > to_datetime(\"2026-01-15 12:00 UTC\")",
        "visits then keep where between([at], to_datetime(\"2026-01-15 12:00Z\"), to_datetime(\"2026-01-16 12:00Z\"))",
    ] {
        assert_eq!(notes(sentence), vec![], "{sentence}");
    }
}

#[test]
fn a_time_written_without_a_zone_is_one_on_a_clock() {
    for asked in [
        "[at] > to_datetime(\"2026-01-15 12:00\")",
        "[at] > to_date(\"2026-01-15\")",
        "to_datetime(\"2026-01-15 12:00\") < [at]",
        "between([at], to_datetime(\"2026-01-15 12:00\"), to_datetime(\"2026-01-16 12:00\"))",
    ] {
        let said = note(&format!("visits then keep where {asked}"));
        assert!(said.contains(&format!("so `{asked}` is worked out in UTC")), "{asked}\n{said}");
    }
}

#[test]
fn a_column_keeps_its_clock_through_the_steps() {
    for (sentence, asked) in [
        ("visits then rename [began] as [at] then add [h] as hour([began])", "hour([began])"),
        ("visits then add [began] as [at] then add [h] as hour([began])", "hour([began])"),
        ("visits then summarize [last] as largest([at]) by [place] then add [h] as hour([last])", "hour([last])"),
        ("visits then add [t] as when([id] > 1, [at], otherwise [end]) then add [h] as hour([t])", "hour([t])"),
        ("visits then pick [at], all_but [at] then sort [at] then take 2 then add [d] as day([at])", "day([at])"),
        ("visits then add [t] as first_present([end], [at]) then add [h] as hour([t])", "hour([t])"),
    ] {
        let said = note(sentence);
        assert!(said.starts_with("`[at]` is kept in the time zone America/Chicago"), "{sentence}\n{said}");
        assert!(said.contains(&format!("so `{asked}` is worked out in UTC")), "{sentence}\n{said}");
    }
    // Written over, it is another column.
    assert_eq!(notes("visits then add [at] as [end] then add [h] as hour([at])"), vec![]);
    assert_eq!(notes("visits then pick [end, id] then rename [at] as [end] then add [h] as hour([at])"), vec![]);
}

#[test]
fn another_table_brings_its_own_clock() {
    let joined = notes("visits then join places by [place] then add [h] as hour([opened])");
    assert_eq!(joined.len(), 1);
    assert_eq!(joined[0].1, "places.opened");
    assert!(joined[0].0.starts_with("`[opened]` is kept in the time zone America/Chicago"));
    // Rows from a table with the same column: the note names this table's.
    let added = notes("visits then add_rows late then add [h] as hour([at])");
    assert_eq!(added.iter().map(|(_, from)| from.as_str()).collect::<Vec<_>>(), ["visits.at"]);
}

#[test]
fn a_column_is_said_once_with_everything_that_reads_its_clock() {
    let said = note("visits then add [h] as hour([at]), [d] as to_date([at]) then keep where hour([at]) > 8 then add [y] as year([at])");
    assert!(said.contains("so `hour([at])`, `to_date([at])` and `year([at])` are worked out in UTC"), "{said}");
    let two = notes("visits then join places by [place] then add [h] as hour([at]), [o] as hour([opened])");
    assert_eq!(two.iter().map(|(_, from)| from.as_str()).collect::<Vec<_>>(), ["visits.at", "places.opened"]);
}
