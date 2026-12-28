//! What passes between a query and the host that holds the tables: R, Python or Julia.
//!
//! A database reads its own tables and hands back an answer. A host has to hand its tables
//! over and make the answer into a table of its own, and that took longer than the question
//! did. So the query says how little of each is needed.
//!
//! - **Which columns it reads.** Nothing else has to be handed over. Of a text column it may read
//!   only which rows are alike and which come first ([`crate::keys`]), and numbers say that sooner.
//! - **Which rows of the reader's own tables the answer is made of.** `keep`, `sort` and `add`
//!   give back rows the host already holds. To send a million regions out of the engine and make
//!   each one again in R or Python cost more than the whole question (measured 2026-12-25: in R
//!   a column added to a million rows took 69 ms, and 13 this way). So the query can answer with
//!   where each row came from, a number, and with the columns the sentence made, and the host
//!   takes the rest out of its own table, at those places.
//! - **What puts the answer in order.** A table is read by several cores at once only where its
//!   rows may arrive in any order, and then the host is told whether the query orders the answer
//!   or the places do.
//! - **What the first `sort` goes by.** A table with days in it mostly stands in the order of its
//!   days already. A look along the column says so in a hundredth of the time a sort takes, and
//!   a query told so sorts nothing: it has the places ([`Host::sorted`]).
//!
//! **All of it is decided here, so no binding has a rule about it.** A binding says which columns
//! it can give back as an answer would have given them, puts a number on each row under the name
//! it is told, and does what it is told with what comes back.

use std::collections::{HashMap, HashSet};

use crate::backend::{
    brought_places, comes_again, keeps_the_order, leaves_its_places, moves_the_rows, numbered_by_the_host, reads_an_end, reads_the_order, says_the_order, settles_an_order, stand_in_places,
    still_settled, stood, ties_settled, Places, Rows,
};
use crate::carried::{carried, followed, Origin};
use crate::check::{Checked, Schema, Tables, Type};
use crate::keys::Key;
use crate::plan::{Expr, Name, Plan, Step, Unmatched};

/// What a column of places is called, unless the reader has one called that.
const FROM: &str = "__god_from";

/// And one that the query makes: for the rows a step is handed, and for those it adds.
const STOOD: &str = "__god_stood";
const ADDED: &str = "__god_added";

/// What a host can do for the query it is about to run.
#[derive(Debug, Clone, Default)]
pub struct Host {
    /// The columns of each table it can give back itself, as an answer would have given them.
    pub own: Vec<(String, Vec<String>)>,
    /// Whether it would hand the first table's rows over in any order, several at once.
    pub any_order: bool,
    /// Whether it found the first table's rows where [`Handed::sorted`] would put them.
    pub sorted: bool,
}

/// What the query asks of its host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Handed {
    /// Each table the query reads and the columns it reads there.
    pub read: Vec<(String, Vec<String>)>,
    /// Those of them whose letters it never reads. See [`crate::keys`].
    pub keys: Vec<Key>,
    /// Each column of the answer that is one of those, where the query holds it: its name, and
    /// whose it is.
    pub said: Vec<(String, Origin)>,
    /// Those of no known kind that it names and never looks into. See [`only_named`].
    pub named: Vec<Origin>,
    /// Each table whose rows the host numbers, from nought, and what the column of numbers is
    /// called.
    pub numbered: Vec<(String, String)>,
    /// Each column of the answer, in order, and the column of a host's table it is, at the
    /// places that table's numbers say; `None` where the query holds it. No list where the
    /// query holds the whole answer.
    pub columns: Option<Vec<(String, Option<Origin>)>>,
    /// What puts the answer in order where the rows arrived in any. `None` where they have to
    /// arrive as they stand in the table.
    pub order: Option<Order>,
    /// The first table's columns that the first `sort` goes by, and whether each is descending,
    /// where a query told that its rows stand so already is a shorter one.
    pub sorted: Vec<(String, bool)>,
}

/// What puts an answer in order, where the rows it was made of arrived in none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// The host does, by the first table's places: the order its rows had.
    Place,
    /// The query did, so the host takes the rows as they come. DuckDB told that it may give up the
    /// order it met them in gives up this one too, past one block of an answer (2.0.1), so a host
    /// tells it that for `Place` alone.
    Query,
}

/// How the query is to be written for a host, and what it will ask of it.
pub(crate) struct Asked {
    pub(crate) checked: Checked,
    pub(crate) host: crate::backend::Host,
    pub(crate) columns: Option<Vec<(String, Option<Origin>)>>,
    pub(crate) order: Option<Order>,
    pub(crate) sorted: Vec<(String, bool)>,
    /// The columns to answer with, where that is not every column the last step leaves.
    pub(crate) answer: Option<Vec<String>>,
}

/// The sentence with each row's place carried through it, as far as a row still has one.
///
/// The place is an ordinary column to every step, so a step needs no rule about it: what is
/// changed is the table the sentence starts from, and a `pick`, which names what it keeps.
pub(crate) fn asked(checked: &Checked, input: &Schema, others: &Tables, host: &Host) -> Asked {
    let sort = sorts_the_table(checked, input).filter(|_| host.any_order);
    // **A `sort` that would move no row sorts by nothing.** Every row then ties with every other,
    // and rows that tie stay where they were: by their places, as every step after it is told.
    let stand;
    let (checked, sorted) = match sort {
        Some((at, _)) if host.sorted => {
            let mut held = checked.clone();
            if let Step::Sort { keys, .. } = &mut held.plan.steps[at] {
                keys.clear();
            }
            stand = held;
            (&stand, Vec::new())
        }
        found => (checked, found.map(|(_, columns)| columns).unwrap_or_default()),
    };
    let plan = &checked.plan;
    let count = plan.steps.len();
    // The first step past which a row of the table is no longer a row of the answer.
    let lost = plan.steps.iter().position(|step| !each_row_stays(step)).unwrap_or(count);
    let whole_rows = lost == count;
    let sorts = plan.steps[..lost].iter().any(|step| matches!(step, Step::Sort { .. }));

    // The first table's rows can be numbered, and those of every table that comes in after it.
    let mut taken: Vec<String> = checked.entering.iter().chain([&checked.schema]).flat_map(|s| s.names()).collect();
    taken.extend(others.tables.iter().flat_map(|(_, columns)| columns.names()));
    for step in &plan.steps {
        if let Step::Add { values, .. } = step {
            taken.extend(values.iter().map(|v| v.name.text.clone()));
        }
    }
    let held_by_host = numbers(checked, &mut taken);
    // Whether the first step to add rows hands on the places of those it was handed.
    let goes_on = held_by_host.places.iter().any(|p| p.from == lost + 1);
    let order = if host.any_order { numbered_by_the_host(held_by_host.clone(), || settled(checked, lost)) } else { None };

    let given = given_back(plan, host);
    let held: HashMap<String, Vec<Origin>> = carried(checked, input).into_iter().collect();
    let columns: Vec<(String, Option<Origin>)> = checked
        .schema
        .names()
        .into_iter()
        .map(|name| {
            let own = match held.get(&name).map(Vec::as_slice) {
                Some([one]) if given.contains(&(one.table.as_str(), one.column.as_str())) => Some(one.clone()),
                _ => None,
            };
            (name, own)
        })
        .collect();
    // With no column to give back, the places are still what puts the rows in order again.
    let placed = whole_rows && (columns.iter().any(|(_, own)| own.is_some()) || order == Some(Order::Place));
    // And with the query to do that, they are what it goes by. Rows that another table's are put
    // behind stand by them too, where a step before has moved them. **And so do the ones that a `take`
    // takes before a group or a reshape** (2026-12-27): `keep where matching(vip, by [customer]) then
    // take 5 then summarize [n] as total([price])` added up five others.
    let stand = whole_rows || matches!(plan.steps[lost], Step::AddRows { .. });
    let moved = |until: usize| leaves_its_places(&plan.steps[..until]);
    let taken = plan.steps[..lost].iter().rposition(|step| matches!(step, Step::Take { .. }));
    // And the first and the last of all the rows are found by them.
    let end = plan.steps.iter().take(lost + 1).any(reads_an_end);
    let first = placed || goes_on || sorts || end || (stand && moved(lost)) || taken.is_some_and(moved);

    let mut asked = Asked { checked: checked.clone(), host: held_by_host, columns: None, order, sorted, answer: None };
    if !first {
        // A table that comes in again after that goes by the number it had before.
        let host = &mut asked.host;
        let later: Vec<String> = plan.steps[lost..].iter().filter_map(brings).map(|table| table.to_string()).collect();
        let again = |table: &str| later.iter().any(|name| name == table);
        host.numbered.retain(|(table, name)| again(table) || host.places.iter().any(|p| p.from > lost && p.name == *name));
        host.places.retain(|p| p.from > lost || host.numbered.iter().any(|(_, name)| *name == p.name));
    }
    asked.host.orders = order == Some(Order::Place);
    for places in &asked.host.places {
        bring(&mut asked.checked, places);
    }
    if placed {
        // The first table's place is what the host orders by, and another's where it gives back
        // columns of it or has to tell the rows of one apart.
        let gives = |table: &String| columns.iter().any(|(_, own)| own.as_ref().is_some_and(|own| own.table == *table));
        let wanted = |table: &String| *table == plan.source || order == Some(Order::Place) || gives(table);
        let numbers = asked.host.numbered.iter().filter(|(table, _)| wanted(table)).map(|(_, name)| name.clone());
        let made = columns.iter().filter(|(_, own)| own.is_none()).map(|(name, _)| name.clone());
        asked.answer = Some(numbers.chain(made).collect());
        asked.columns = Some(columns);
    } else if asked.host.places.iter().any(|p| p.last == count) {
        // The place is no column of the answer.
        asked.answer = Some(checked.schema.names());
    }
    asked
}

/// The columns of places the query carries, and which table's rows the host numbers under each name.
///
/// The first table's rows have places, and so have those of each table that comes in after it. **One
/// that comes in twice brings them each time under a name of their own** (2026-12-27): `sort [delay] then
/// join airports by [origin] is [code] then join airports by [dest] is [code]` lost the order of the
/// `sort`. **A step that
/// adds rows leaves the ones it was handed where they stood, and puts its own behind them**
/// (2026-12-27): so the rows it adds have places in a column of their own, and none in the others,
/// and a row with no place stands after every row with one. Where a `sort` or a group has moved the
/// rows since the table, the step numbers them first, as they stand.
///
/// **So does a step that takes away a column the order is said by**, where a later one has to say it
/// again: `sort [day] then pick [customer, price] then join customers by [customer]` came back in the
/// engine's order, wherever `customers` was the larger table. **The column that only settles the ties of
/// a `sort` counts too**: `summarize [n] as row_count() by [shop] then sort [n] descending then
/// fill_missing [shop] as "none" then add [share] as [n] / total([n]) then take 3` had no `shop` left to
/// say which of two shops with one count came first, and took other shops on every run.
///
/// A group or a reshape ends the places of all of them.
fn numbers(checked: &Checked, taken: &mut Vec<String>) -> crate::backend::Host {
    let Checked { plan, entering, .. } = checked;
    let count = plan.steps.len();
    let mut host = crate::backend::Host::default();
    let mut begin = |places: &mut Vec<Places>, base: &str, from: usize, of: Rows| {
        let name = crate::backend::fresh(base, taken);
        taken.push(name.clone());
        places.push(Places { name: name.clone(), from, last: count, of });
        name
    };
    host.numbered.push((plan.source.clone(), begin(&mut host.places, FROM, 0, Rows::Table)));
    for (at, step) in plan.steps.iter().enumerate() {
        // Whose rows the step brings, or none's where it makes them.
        let brings = brings(step).map(Some).or(matches!(step, Step::AddCombinations { .. }).then_some(None));
        // The rows of two tables one after the other stand as they arrive, until a step moves them.
        let brings = brings.filter(|_| !matches!(step, Step::AddRows { .. }) || said_after(plan, at, true));
        let stays = each_row_stays(step);
        if takes_away(step) && said_after(plan, at, true) {
            // Past a `join` or a step that adds rows, no column is held on to for one that moves them.
            let brought = |step: &Step| matches!(step, Step::Join { .. } | Step::AddRows { .. } | Step::AddCombinations { .. });
            let let_go = plan.steps[..at].iter().rfind(|step| settles_an_order(step)).is_some_and(brought);
            let whole = said_after(plan, at, let_go);
            let said = |at: usize| stood(plan, entering, at, at, None).is_some();
            let settled = |at: usize| !still_settled(plan, entering, at).is_empty();
            // Where the ties can no longer be settled, for a step that comes after.
            let level = |at: usize| settled(at) && !settled(at + 1);
            // **And where a later step takes that column away, once this one has taken the `sort`'s own**
            // (2026-12-27), with which nothing could number them there any more.
            let next = plan.steps[at + 1..].iter().position(settles_an_order).map_or(count, |next| at + 1 + next);
            let later = |level: &dyn Fn(usize) -> bool| (at + 1..next).any(|k| takes_away(&plan.steps[k]) && said_after(plan, k, true) && level(k));
            if numbered_by_the_host(host.clone(), || said(at) && (level(at) || (!said(at + 1) && (whole || later(&level))))) {
                begin(&mut host.places, STOOD, at + 1, Rows::Handed);
            }
        }
        if !stays {
            let (in_places, said) = numbered_by_the_host(host.clone(), || (stand_in_places(plan, at), stood(plan, entering, at, at, None).is_some()));
            let goes_on = adds_rows(step) && brings.is_some();
            if !(goes_on && in_places) {
                host.places.iter_mut().for_each(|p| p.last = p.last.min(at));
            }
            if !goes_on || !(in_places || said) {
                continue;
            }
            if !in_places {
                begin(&mut host.places, STOOD, at + 1, Rows::Handed);
            }
        }
        match brings {
            Some(Some(table)) => {
                let name = begin(&mut host.places, FROM, at + 1, Rows::Table);
                if !host.numbered.iter().any(|(held, _)| held == table) {
                    host.numbered.push((table.to_string(), name));
                }
            }
            Some(None) => drop(begin(&mut host.places, ADDED, at + 1, Rows::Added)),
            None => {}
        }
    }
    host
}

/// The table whose rows a step brings in.
fn brings(step: &Step) -> Option<&str> {
    match step {
        Step::Join { other, .. } | Step::AddRows { other, .. } => Some(&other.text),
        _ => None,
    }
}

/// Whether a step can take a column away, or write over one.
fn takes_away(step: &Step) -> bool {
    matches!(step, Step::Pick { .. } | Step::Add { .. } | Step::FillMissing { .. })
}

/// Whether a step adds rows of its own to those it is handed, each of which stays.
fn adds_rows(step: &Step) -> bool {
    match step {
        Step::Join { unmatched, .. } => *unmatched == Unmatched::Both,
        Step::AddRows { .. } | Step::AddCombinations { .. } => true,
        _ => false,
    }
}

/// Whether a step after the one at `at` has to say again where the rows stood: a `sort`, which can
/// leave some of them level, a `join`, or one that adds rows. And with `moves`, one that moves them to
/// work something out or asks which comes first. That one otherwise holds on to the columns it needs
/// ([`crate::backend::Numbered`]).
fn said_after(plan: &Plan, at: usize, mut moves: bool) -> bool {
    for step in &plan.steps[at + 1..] {
        match step {
            _ if moves && (moves_the_rows(step) || reads_the_order(step) > 0) => return true,
            _ if moves_the_rows(step) => {}
            Step::Sort { .. } | Step::Join { .. } | Step::AddCombinations { .. } => return true,
            Step::Summarize { .. } | Step::Widen { .. } | Step::Lengthen { .. } | Step::DropDuplicates { .. } => return false,
            // They stand as they arrive, until a step moves them.
            Step::AddRows { .. } => moves = true,
            _ => {}
        }
    }
    false
}

/// The first `sort`, and the columns of the first table it goes by, where it is handed that table's
/// rows in the order they stand and nothing after it asks for those columns again.
///
/// A `take ... with ties` does, which asks which rows are level on them, and so does a step whose
/// rows have no place in the first table: the order is said after it by the columns alone.
fn sorts_the_table(checked: &Checked, input: &Schema) -> Option<(usize, Vec<(String, bool)>)> {
    let plan = &checked.plan;
    let at = plan.steps.iter().position(|step| matches!(step, Step::Sort { .. }))?;
    let Step::Sort { keys, .. } = &plan.steps[at] else { return None };
    let stands = |step: &Step| each_row_stays(step) && !matches!(step, Step::Take { .. });
    let placed = |step: &Step| match step {
        Step::AddRows { .. } | Step::AddCombinations { .. } => false,
        Step::Join { other, unmatched, .. } => *unmatched != Unmatched::Both && other.text != plan.source && times_joined(plan, &other.text) == 1,
        Step::Take { ties, .. } => !ties,
        _ => true,
    };
    if !plan.steps[..at].iter().all(stands) || !plan.steps.iter().all(placed) {
        return None;
    }
    let mut columns = None;
    followed(checked, input, |i, held| {
        if i == at {
            let own = |name: &str| match held.iter().find(|(held, _)| held == name)?.1.as_slice() {
                [one] if one.table == plan.source => Some(one.column.clone()),
                _ => None,
            };
            columns = keys.iter().map(|key| Some((own(&key.column.text)?, key.descending))).collect();
        }
    });
    Some((at, columns?))
}

/// Whether each row a step hands on is one row it was handed.
fn each_row_stays(step: &Step) -> bool {
    match step {
        Step::Keep { .. }
        | Step::Pick { .. }
        | Step::Add { .. }
        | Step::Rename { .. }
        | Step::Sort { .. }
        | Step::Take { .. }
        | Step::DropMissing { .. }
        | Step::FillMissing { .. } => true,
        // The other table's own rows came from no place in the first.
        Step::Join { unmatched, .. } => *unmatched != Unmatched::Both,
        Step::Summarize { .. }
        | Step::Widen { .. }
        | Step::Lengthen { .. }
        | Step::AddRows { .. }
        | Step::AddCombinations { .. }
        | Step::DropDuplicates { .. } => false,
    }
}

fn times_joined(plan: &Plan, table: &str) -> usize {
    plan.steps.iter().filter(|step| matches!(step, Step::Join { other, .. } if other.text == table)).count()
}

/// The columns the host gives back itself, each with its table. A table joined twice would bring
/// its places twice, so there the query holds what came of it.
fn given_back<'h>(plan: &Plan, host: &'h Host) -> HashSet<(&'h str, &'h str)> {
    host.own
        .iter()
        .filter(|(table, _)| times_joined(plan, table) == usize::from(*table != plan.source))
        .flat_map(|(table, columns)| columns.iter().map(|column| (table.as_str(), column.as_str())))
        .collect()
}

/// The columns of no known kind whose values no step looks at.
///
/// A `pick` names every column it keeps, and what the answer holds of one comes out of the host's
/// own table. So a host may hand anything over in the place of one, and a table with a column that
/// DuckDB cannot be handed, such as Julia's lists, is a table to pick from like any other.
pub(crate) fn only_named(checked: &Checked, input: &Schema, others: &Tables) -> Vec<Origin> {
    let plan = &checked.plan;
    let mut looked = HashSet::<Origin>::new();
    let of_table = |table: &str, column: &str| Origin { table: table.to_string(), column: column.to_string() };
    followed(checked, input, |i, held| {
        let mut names: Vec<String> = Vec::new();
        let inside = |value: &Expr, names: &mut Vec<String>, looked: &mut HashSet<Origin>| {
            value.walk(&mut |e| match e {
                Expr::Column(name) => names.push(name.text.clone()),
                Expr::Window { key: Some(key), .. } => names.push(key.column.text.clone()),
                Expr::Matching { other, by, .. } => {
                    names.extend(by.iter().map(|key| key.this.text.clone()));
                    looked.extend(by.iter().map(|key| of_table(&other.text, &key.other.text)));
                }
                _ => {}
            });
        };
        match &plan.steps[i] {
            Step::Pick { .. } | Step::Rename { .. } => {}
            Step::Keep { condition, .. } => inside(condition, &mut names, &mut looked),
            Step::Add { values, by, .. } => {
                // `add [area] as [region]` is the column again, under a second name.
                values.iter().filter(|v| !matches!(v.value, Expr::Column(_))).for_each(|v| inside(&v.value, &mut names, &mut looked));
                names.extend(by.iter().map(|b| b.text.clone()));
            }
            Step::Sort { keys, .. } => names.extend(keys.iter().map(|key| key.column.text.clone())),
            Step::Take { by, .. } => names.extend(by.iter().map(|b| b.text.clone())),
            Step::Join { other, by, .. } => {
                names.extend(by.iter().map(|key| key.this.text.clone()));
                looked.extend(by.iter().map(|key| of_table(&other.text, &key.other.text)));
            }
            // Every other step looks into the columns it is handed, or makes a table without them.
            _ => names.extend(held.iter().map(|(name, _)| name.clone())),
        }
        let names: HashSet<String> = names.into_iter().collect();
        looked.extend(held.iter().filter(|(name, _)| names.contains(name)).flat_map(|(_, from)| from.iter().cloned()));
    });
    let described = |table: &String| if *table == plan.source { Some(input) } else { others.get(table) };
    plan.tables()
        .iter()
        .filter_map(|table| Some((table, described(table)?)))
        .flat_map(|(table, schema)| schema.columns.iter().filter(|(_, kind)| *kind == Type::Unknown).map(|(column, _)| of_table(table, column)))
        .filter(|origin| !looked.contains(origin))
        .collect()
}

/// Carry a column of places from the first step that receives it to the last, which does not hand
/// it on.
fn bring(checked: &mut Checked, places: &crate::backend::Places) {
    let count = checked.plan.steps.len();
    for step in &mut checked.plan.steps[places.from..places.last] {
        if let Step::Pick { names, all_but: false, span, .. } = step {
            names.push(Name { text: places.name.clone(), span: *span });
        }
    }
    let answer = (places.last == count).then_some(&mut checked.schema);
    for schema in checked.entering[places.from..places.last].iter_mut().chain(answer) {
        schema.columns.push((places.name.clone(), Type::Number));
    }
}

/// What puts the answer in order if the first table's rows arrive in any, or `None` where they
/// have to arrive in their own.
///
/// Read off the sentence a step at a time: the rows stand in the order of their places until a
/// step settles an order that the query says itself, a `sort`, a step that answers with groups, or
/// one that adds rows, some of which have no place in the first table.
/// **Whatever the arrival decides, the rows have to arrive in order for**: which rows a `take`
/// takes with no `sort` before it, and where the rows of two tables stand after `add_rows`, where
/// nothing moves them again.
fn settled(checked: &Checked, lost: usize) -> Option<Order> {
    let Checked { plan, entering, .. } = checked;
    let mut stand = Stand::Placed;
    for (i, step) in plan.steps.iter().enumerate() {
        stand = match (step, stand) {
            // Which rows are taken, and which of two that tie comes first, the arrival decided.
            (_, Stand::Lost) => return None,
            (_, Stand::Said) if !says_the_order(plan, entering, i) => return None,
            (_, Stand::Arrived) if reads_an_end(step) => return None,
            (
                Step::Keep { .. }
                | Step::Pick { .. }
                | Step::Add { .. }
                | Step::Rename { .. }
                | Step::DropMissing { .. }
                | Step::FillMissing { .. },
                _,
            ) => stand,
            // A `sort` they stood in the order of already, and what it says of that to a `take`.
            (Step::Sort { keys, .. }, Stand::Placed) if keys.is_empty() => Stand::Placed,
            (Step::Take { .. }, Stand::Placed) if plan.steps[..i].iter().any(|step| matches!(step, Step::Sort { .. })) => Stand::Placed,
            (Step::Take { .. }, Stand::Said) => Stand::Said,
            (Step::Take { .. }, _) => Stand::Lost,
            // Its ties stand as the rows did, where that can be said.
            (Step::Sort { .. }, Stand::Placed | Stand::Said) if !ties_settled(plan, entering, i).is_empty() => Stand::Said,
            (Step::Sort { .. }, _) => Stand::Lost,
            (Step::Summarize { .. } | Step::Widen { .. } | Step::Lengthen { .. } | Step::DropDuplicates { .. }, _) => Stand::Said,
            // The host has one number for a table's rows, however often they come.
            (Step::Join { .. }, Stand::Placed) if brought_places(i) && !adds_rows(step) && !comes_again(plan, i) => Stand::Placed,
            (Step::Join { .. } | Step::AddRows { .. } | Step::AddCombinations { .. }, Stand::Placed | Stand::Said) if keeps_the_order(plan, entering, i) => Stand::Said,
            (Step::Join { .. } | Step::AddRows { .. } | Step::AddCombinations { .. }, _) => Stand::Arrived,
        };
    }
    match stand {
        // The places order an answer only where each of its rows has one.
        Stand::Placed if lost == plan.steps.len() => Some(Order::Place),
        Stand::Said => Some(Order::Query),
        _ => None,
    }
}

/// How the rows stand between two steps, where the first table's arrived in any order.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stand {
    /// As their places say.
    Placed,
    /// As the query put them.
    Said,
    /// As they arrived, and nothing yet has read that.
    Arrived,
    /// As they arrived, and a step has read it.
    Lost,
}
