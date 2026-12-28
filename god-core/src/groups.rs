//! Where a sentence passes over the groups that its table came in.
//!
//! **A step names its own groups, as `by`** (§6), so no table is in groups here. dplyr's `group_by` gives back one that is, and R
//! hands it over as it does any other: `orders |> summarize(t = total(price))` answered with one row for the whole of it, and said
//! nothing (2026-12-27). It is a note and not a refusal, because a table is often left in groups by work that came before, and the
//! answer is right for what the sentence says.

use crate::check::{bracketed, check_tables, names_of, said, values_in, Checked, Schema, Tables};
use crate::diagnostic::Diagnostic;
use crate::plan::{Expr, Name, Plan, Step};

/// A note at the first step that could have worked in those groups and names none, with the step that does.
///
/// A sentence that names groups of its own before that has said where groups go, and has no note.
pub(crate) fn passed_over(plan: &Plan, checked: &Checked, input: &Schema, others: &Tables, groups: &[String]) -> Option<Diagnostic> {
    if groups.is_empty() {
        return None;
    }
    let mut groups = groups.to_vec();
    for (at, step) in plan.steps.iter().enumerate() {
        if let Some(by) = groups_named(step) {
            if !by.is_empty() {
                return None;
            }
            // The line is one that runs, or it is not given.
            let named = in_groups(step, &groups);
            let steps = plan.steps[..at].iter().chain([&named]).cloned().collect();
            let runs = check_tables(&Plan { steps, ..plan.clone() }, input, others).is_ok();
            let differs = match step {
                // An `add` that reads one row at a time gives one answer in groups and out of them.
                Step::Add { .. } => values_in(step).iter().any(|value| value.aggregates() || value.windows()),
                Step::Summarize { .. } => true,
                // A `take` whose rows are in no order has no first ones in a group either.
                _ => runs,
            };
            if differs {
                let held = checked.entering[at].names();
                let gone: Vec<Name> = names_of(&groups).into_iter().filter(|name| !held.contains(&name.text)).collect();
                let how = if runs {
                    format!("Name the groups in the step itself: `{}`", said(&named))
                } else if gone.is_empty() {
                    "Name the groups in the step itself, with `by`".to_string()
                } else {
                    format!("Name the groups in the step itself, with `by`, and keep {} in the table until then", bracketed(gone.iter()))
                };
                let note = format!(
                    "the table is grouped by {}, and god does not use that grouping, so `{}` works on the whole table. {how}",
                    bracketed(names_of(&groups).iter()),
                    step.verb(),
                );
                return Some(Diagnostic::assumption(note, step.span()));
            }
        }
        if let Some(Step::Rename { values, .. }) = checked.plan.steps.get(at) {
            for group in &mut groups {
                let new = values.iter().find(|v| matches!(&v.value, Expr::Column(old) if old.text == *group));
                *group = new.map_or(group.clone(), |v| v.name.text.clone());
            }
        }
    }
    None
}

/// A refusal whose line is a whole step that makes one answer of many rows, with the groups that the table came in.
///
/// `t |> group_by(shop) |> summarize(mean(c(q1, q2)))` was told the step alone (2026-12-27), which is one row for the whole table.
pub(crate) fn named_in_the_line(refusal: Diagnostic, source: &str, groups: &[String]) -> Diagnostic {
    // A sentence that names groups of its own has said where they go.
    if groups.is_empty() || source.contains(" by [") {
        return refusal;
    }
    let parts: Vec<String> = refusal
        .message
        .split('`')
        .enumerate()
        .map(|(at, part)| {
            let then = if part.starts_with("then ") { "then " } else { "" };
            let steps = if at % 2 == 1 { crate::check::steps_in(part.strip_prefix("then ").unwrap_or(part)) } else { None };
            match steps.as_deref() {
                Some([step]) if groups_named(step).is_some_and(<[Name]>::is_empty) && of_many_rows(step) => format!("{then}{}", said(&in_groups(step, groups))),
                _ => part.to_string(),
            }
        })
        .collect();
    Diagnostic { message: parts.join("`"), ..refusal }
}

/// Whether a step makes one answer of many rows, which another set of rows would change.
fn of_many_rows(step: &Step) -> bool {
    let many = |value: &Expr| value.aggregates() || value.windows();
    match step {
        Step::Summarize { .. } => true,
        Step::Add { across, .. } => values_in(step).into_iter().any(many) || across.iter().any(|rule| many(&rule.value)),
        _ => false,
    }
}

/// The groups that a step names, where it is one that can work in groups.
fn groups_named(step: &Step) -> Option<&[Name]> {
    match step {
        Step::Add { by, .. } | Step::Summarize { by, .. } | Step::Take { by, .. } | Step::AddCombinations { by, .. } => Some(by),
        _ => None,
    }
}

/// The step, with these for its groups.
fn in_groups(step: &Step, groups: &[String]) -> Step {
    let mut step = step.clone();
    if let Step::Add { by, .. } | Step::Summarize { by, .. } | Step::Take { by, .. } | Step::AddCombinations { by, .. } = &mut step {
        *by = names_of(groups);
    }
    step
}
