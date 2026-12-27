//! Where a sentence reads the clock of a time that its table keeps in a zone of its own.
//!
//! **A time is worked with in UTC on every engine** (2026-12-22), so that one moment is one time everywhere. A host's table can
//! show that moment on another clock: R writes 08:30 in Chicago for what is 14:30 in UTC. To compare two moments, or to put them
//! in order, gives one answer on every clock. The hour, the day, the text of a time, and a time that is written without a zone do
//! not (2026-12-27), so each of those is said once, with the way its own language takes the zone away.

use std::collections::HashMap;

use crate::carried::Origin;
use crate::check::{Checked, Schema, Tables, Type};
use crate::diagnostic::Diagnostic;
use crate::plan::{Expr, Step};

/// A column of times that its table keeps in a zone other than UTC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clock {
    pub origin: Origin,
    /// The zone as its host names it: `America/Chicago`.
    pub zone: String,
}

/// The functions that answer with what a clock says, and not with a moment.
const READS: &[&str] = &["hour", "day", "weekday", "month", "year", "to_date", "to_text"];

/// A note for each such column whose clock the sentence reads, and which one it is: only the host knows how its table takes a
/// zone away, so it puts that behind the note.
pub(crate) fn read(checked: &Checked, input: &Schema, others: &Tables, clocks: &[Clock]) -> Vec<(Diagnostic, Clock)> {
    let zoned = |table: &str, column: &str| clocks.iter().position(|c| c.origin.table == table && c.origin.column == column);
    let mut held: HashMap<String, usize> =
        input.names().into_iter().filter_map(|name| Some((name.clone(), zoned(&checked.plan.source, &name)?))).collect();
    let mut found: Vec<(usize, Vec<String>, crate::plan::Span)> = Vec::new();

    for (i, step) in checked.plan.steps.iter().enumerate() {
        let entering = &checked.entering[i];
        let after = checked.entering.get(i + 1).unwrap_or(&checked.schema);
        for value in crate::check::values_in(step) {
            value.walk(&mut |e| {
                let Some((clock, span)) = asked(e, &held, entering) else { return };
                let said = crate::check::written(e);
                match found.iter_mut().find(|(at, _, _)| *at == clock) {
                    Some((_, list, _)) if list.contains(&said) => {}
                    Some((_, list, _)) => list.push(said),
                    None => found.push((clock, vec![said], span)),
                }
            });
        }
        // What each column the step leaves holds now.
        let made = |name: &str| match step {
            Step::Add { values, .. } | Step::Rename { values, .. } | Step::Summarize { values, .. } => values.iter().find(|v| v.name.text == name).map(|v| &v.value),
            _ => None,
        };
        let theirs = |name: &str| match step {
            Step::Join { other, .. } if others.get(&other.text).is_some_and(|s| s.names().iter().any(|n| n == name)) => zoned(&other.text, name),
            Step::AddRows { other, .. } => zoned(&other.text, name),
            _ => None,
        };
        let widened = match step {
            Step::Widen { value, .. } => moment(value, &held),
            _ => None,
        };
        held = after
            .columns
            .iter()
            .filter(|(_, kind)| matches!(kind, Type::Timestamp))
            .filter_map(|(name, _)| {
                let clock = match made(name) {
                    Some(value) => moment(value, &held),
                    None => held.get(name).copied().or_else(|| theirs(name)).or(widened),
                };
                Some((name.clone(), clock?))
            })
            .collect();
    }

    found
        .into_iter()
        .map(|(clock, said, span)| {
            let Clock { origin, zone } = &clocks[clock];
            let said: Vec<String> = said.iter().map(|one| format!("`{one}`")).collect();
            let (are, column) = (if said.len() == 1 { "is" } else { "are" }, format!("[{}]", crate::parse::piece(&origin.column)));
            let note = format!(
                "`{column}` is kept in the time zone {zone}, and god reads a time in UTC, so {} {are} worked out in UTC. To read the clock that `{column}` shows, take its zone away first",
                crate::check::one_after_another(&said),
            );
            (Diagnostic::assumption(note, span), clocks[clock].clone())
        })
        .collect()
}

/// The column whose clock an expression asks, where it asks one.
fn asked(e: &Expr, held: &HashMap<String, usize>, schema: &Schema) -> Option<(usize, crate::plan::Span)> {
    let on_a_clock = |side: &Expr| match side {
        // `Z` says that the time is one in UTC, and so does how R's own times are written here.
        Expr::Call { name, args, .. } if name == "to_datetime" => {
            !matches!(args.first(), Some(Expr::Text { value, .. }) if ["Z", "UTC", "+00", "+00:00", "+0000"].iter().any(|end| value.trim().ends_with(end)))
        }
        other => matches!(crate::check::check_expr(other, schema), Ok(Type::Date)),
    };
    match e {
        Expr::Call { name, args, span } if READS.contains(&name.as_str()) => Some((moment(args.first()?, held)?, *span)),
        Expr::Call { name, args, span } if name == "between" => {
            let clock = moment(args.first()?, held)?;
            args[1..].iter().any(on_a_clock).then_some((clock, *span))
        }
        Expr::Compare { left, right, span, .. } => match (moment(left, held), moment(right, held)) {
            (Some(clock), None) if on_a_clock(right) => Some((clock, *span)),
            (None, Some(clock)) if on_a_clock(left) => Some((clock, *span)),
            _ => None,
        },
        Expr::In { left, set, span, .. } => {
            let clock = moment(left, held)?;
            set.iter().any(on_a_clock).then_some((clock, *span))
        }
        _ => None,
    }
}

/// The column whose moments a value holds: the column itself, or one of its values.
fn moment(e: &Expr, held: &HashMap<String, usize>) -> Option<usize> {
    match e {
        Expr::Column(name) => held.get(&name.text).copied(),
        Expr::Call { name, args, .. } if !READS.contains(&name.as_str()) => args.iter().find_map(|a| moment(a, held)),
        Expr::When { arms, otherwise, .. } => arms.iter().map(|(_, value)| value).chain(otherwise.as_deref()).find_map(|v| moment(v, held)),
        Expr::Lookup { pairs, otherwise, .. } => pairs.iter().map(|(_, to)| to).chain(std::iter::once(&**otherwise)).find_map(|v| moment(v, held)),
        _ => None,
    }
}
