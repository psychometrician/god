//! Which columns of an answer are a table's own, brought through untouched.
//!
//! A host's table can say more about a column than its values do: R's factor and
//! pandas' categorical hold an order of their own, Monday before Tuesday. The
//! grammar has no word for such an order. It reads the values and sorts them as
//! text, on every engine alike, and that stays so. But a column the pipeline only
//! carried is still the reader's column, and the host may give it back as it was.
//!
//! **Which columns those are is a fact about the sentence**, so it is worked out
//! here once rather than guessed at in each binding: `add [day] as ...` makes a new
//! `day`, `rename [weekday] as [day]` keeps the old one under another name, and
//! after `add_rows` a column holds values from two tables.

use std::collections::{HashMap, HashSet};

use crate::check::{Checked, Schema};
use crate::plan::{Expr, Step, Unmatched};

/// A column as one of the tables described has it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Origin {
    pub table: String,
    pub column: String,
}

/// A column of the answer, and every table's column its values came from.
pub type Carried = (String, Vec<Origin>);

/// The columns of the answer that no step made or changed, in the answer's order.
pub fn carried(checked: &Checked, input: &Schema) -> Vec<Carried> {
    followed(checked, input, |_, _| {})
}

/// [`carried`], and on the way, for each step, the same of the table it is handed.
pub(crate) fn followed(checked: &Checked, input: &Schema, mut each: impl FnMut(usize, &[Carried])) -> Vec<Carried> {
    let origin = |table: &str, column: &str| Origin { table: table.to_string(), column: column.to_string() };
    let mut held: Vec<Carried> =
        input.names().into_iter().map(|name| (name.clone(), vec![origin(&checked.plan.source, &name)])).collect();

    for (i, step) in checked.plan.steps.iter().enumerate() {
        each(i, &held);
        // Where each name stands, so that a table of 20,000 columns is not gone through once for each of them (2026-12-28).
        let mut stands: HashMap<&str, usize> = HashMap::with_capacity(held.len());
        held.iter().enumerate().for_each(|(at, (name, _))| {
            stands.entry(name).or_insert(at);
        });
        let entering: HashSet<String> = match step {
            Step::Join { .. } => checked.entering[i].names().into_iter().collect(),
            _ => HashSet::new(),
        };
        let kept: HashSet<&str> = match step {
            Step::Lengthen { resolved: Some(resolved), .. } => resolved.keep.iter().map(|name| name.as_ref()).collect(),
            _ => HashSet::new(),
        };
        let of = |name: &str| stands.get(name).map(|&at| held[at].1.clone());
        let after = checked.entering.get(i + 1).unwrap_or(&checked.schema).names();
        // What each column the step leaves was before it, where it was anything.
        let before = |name: &str| -> Option<Vec<Origin>> {
            match step {
                Step::Keep { .. }
                | Step::Pick { .. }
                | Step::Sort { .. }
                | Step::Take { .. }
                | Step::DropDuplicates { .. }
                | Step::DropMissing { .. }
                | Step::AddCombinations { .. } => of(name),
                // `add [weekday] as [day]` is the column again, under a second name.
                Step::Add { values, .. } | Step::Rename { values, .. } => {
                    match values.iter().find(|v| v.name.text == name) {
                        None => of(name),
                        Some(made) => match &made.value {
                            Expr::Column(old) => of(&old.text),
                            _ => None,
                        },
                    }
                }
                Step::FillMissing { values, .. } => {
                    if values.iter().any(|v| v.name.text == name) { None } else { of(name) }
                }
                Step::Summarize { by, .. } | Step::Widen { by, .. } => {
                    if by.iter().any(|b| b.text == name) { of(name) } else { None }
                }
                Step::Lengthen { .. } => {
                    if kept.contains(name) { of(name) } else { None }
                }
                Step::AddRows { other, .. } => {
                    let mut from = of(name)?;
                    from.push(origin(&other.text, name));
                    Some(from)
                }
                Step::Join { other, by, unmatched, .. } => {
                    let key = by.iter().find(|k| k.this.text == name);
                    if !stands.contains_key(name) {
                        // The checker refuses a name both tables have, so a column the
                        // step brought is the other table's, unless a step made one.
                        return if entering.contains(name) { None } else { Some(vec![origin(&other.text, name)]) };
                    }
                    let mut from = of(name)?;
                    // A row only the other table has brings its own key.
                    if let (Some(key), Unmatched::Both) = (key, unmatched) {
                        from.push(origin(&other.text, &key.other.text));
                    }
                    Some(from)
                }
            }
        };
        held = after.into_iter().filter_map(|name| before(&name).map(|from| (name, from))).collect();
    }
    held
}
