//! Turning a checked plan into something else.
//!
//! **Every backend produces text, and that is the whole interface.** What
//! differs is who reads it. An *executing* backend writes a query for an engine
//! to run, and the answers come back. A *printing* backend writes the same
//! pipeline in a language someone already knows, and a person reads it.
//!
//! The printing backends are not documentation and they are not a nicety. A
//! small grammar covers most of what people do and never all of it, so anyone
//! who adopts one needs a way out the day they hit the edge. Being able to ask
//! *"what would this be in dplyr?"* means learning this grammar makes the tools
//! you already use easier rather than becoming one more thing to keep in your
//! head. The escape hatch is the point rather than an admission.
//!
//! They cost almost nothing, too, which is the argument for having several: once
//! the plan exists, a backend is a walk over it.

use std::cell::{Cell, RefCell};

use crate::check::{type_of, Schema, Type};
use crate::diagnostic::Diagnostic;
use crate::plan::{Expr, Name, Pattern, Plan, SortKey, Span, Step};

thread_local! {
    /// The columns the step being written receives, kept for the one function
    /// whose spelling depends on what its argument holds: `to_text` of a
    /// number. Each backend sets it at the top of each step and clears it when
    /// it is done, so nothing outside one `render` call can see it.
    ///
    /// **A slot rather than a parameter, and that is a measured trade.** The
    /// only other way to reach a call's argument with its type is to thread a
    /// schema through every expression writer, which is some forty call sites
    /// per backend for one function, and every one of them a place to pass the
    /// wrong schema. It is shared because all five writers ask the same
    /// question, and two copies of it would be two answers.
    static ENTERING: RefCell<Option<Schema>> = const { RefCell::new(None) };

    /// Whether the step being written has no `sort` in force, so that
    /// `join_rows` in it joins the values in their own order. Set beside
    /// [`ENTERING`], for the same reason: one word's spelling depends on it,
    /// and the expression writers cannot see the plan.
    static OWN_ORDER: Cell<bool> = const { Cell::new(false) };

    /// Whether the step being written or a later one does arithmetic.
    static RECKONED: Cell<bool> = const { Cell::new(false) };
}

/// Say which step is being written, for the three questions an expression
/// cannot answer from itself: what its columns hold, whether a `sort` still
/// orders its rows, and whether arithmetic is still to come. `None` when the
/// steps are done.
pub(crate) fn writing(plan: &Plan, entering: &[Schema], step: Option<usize>) {
    self::entering(step.and_then(|i| entering.get(i)));
    let own = step.is_some_and(|i| order_in_force(plan, entering, i).is_none());
    OWN_ORDER.with(|slot| slot.set(own));
    RECKONED.set(step.is_some_and(|i| plan.steps[i..].iter().any(reckons)));
}

/// Whether the step being written or a later one does arithmetic, which is
/// when the width of a whole number a library makes starts to matter.
///
/// **polars counts in 32 bits with no sign and pandas ranks a nullable column
/// in 64 with none** (2026-12-21), and going below nought there wraps round and
/// says nothing. The printer widens such a number where arithmetic is coming,
/// and leaves a pipeline that only counts as a reader would write it.
pub(crate) fn reckoned() -> bool {
    RECKONED.get()
}

/// Whether a step does arithmetic that can leave the range of a small whole
/// number. A division cannot: its answer is a fraction in both libraries.
fn reckons(step: &crate::plan::Step) -> bool {
    use crate::plan::{Arith, Step};
    let mut found = false;
    let mut look = |e: &Expr| {
        e.walk(&mut |x| {
            found |= match x {
                Expr::Arithmetic { op, .. } => *op != Arith::Divide,
                Expr::Rolling { .. } => true,
                Expr::Call { name, .. } => matches!(name.as_str(), "power" | "round_to" | "remainder"),
                _ => false,
            }
        })
    };
    match step {
        Step::Keep { condition, .. } => look(condition),
        Step::Add { values, .. } | Step::Summarize { values, .. } | Step::FillMissing { values, .. } => {
            values.iter().for_each(|v| look(&v.value))
        }
        Step::Widen { value, .. } => look(value),
        _ => {}
    }
    found
}

/// Whether `join_rows` in the step being written joins the values in their
/// own order, there being no `sort` for it to follow.
///
/// **With no sort, the values go in their own order** (2026-12-08). Joined
/// in the order the rows arrived, the answer depended on the engine: a table
/// past one of DuckDB's row groups gave a different text on every run. Each
/// printer sorts the values before it joins them, byte by byte as the query
/// does, so R is told `method = "radix"`, which leaves the locale out of it.
pub(crate) fn in_own_order() -> bool {
    OWN_ORDER.with(|slot| slot.get())
}

/// The keys of the most recent `sort` before this step, and where it put the
/// missing values: the order the step's rows are in.
///
/// **Both halves travel together, and that is the whole of the fix.** The keys
/// have ridden into every window since `take ... by` was built; the placement
/// did not, so a window framed by a pinned sort was itself unpinned. Measured
/// on both engines, `rank([x])` over `10, missing, 30, 20` answered `1, 4, 3,
/// 2` on DuckDB and `2, 1, 4, 3` on Spark — every rank different — and
/// `previous([x])` handed back different values in the same sentence.
///
/// **A sort whose columns are gone is no sort at all** (2026-12-06). Its keys
/// were restated by name in every later window and closing `ORDER BY`, so
/// `sort [date] then pick [region, revenue] then add ... by [region]`, and
/// `sort [date] then summarize ... then add [s] as [t] / total([t])`, asked
/// the engine for a `date` the step no longer had, and the reader was handed
/// DuckDB's binder error. The checker refuses what needs that order; what does
/// not need it is written as if nothing had been sorted.
///
/// **Nor is one whose column was written over** (2026-12-22): the name is there
/// and the values are other ones, so an `ORDER BY` put the rows in an order
/// nobody asked for.
pub(crate) fn sort_in_force<'p>(plan: &'p Plan, entering: &[Schema], before: usize) -> Option<(&'p [SortKey], bool)> {
    let (at, keys, missing_first) = plan.steps[..before].iter().enumerate().rev().find_map(|(at, step)| match step {
        Step::Sort { keys, missing_first, .. } => Some((at, keys.as_slice(), *missing_first)),
        _ => None,
    })?;
    let mut here: Vec<Option<String>> = keys.iter().map(|k| Some(k.column.text.clone())).collect();
    for i in at + 1..before {
        follow(&plan.steps[i], entering.get(i + 1), &mut here);
    }
    keys.iter().zip(&here).all(|(k, now)| now.as_ref() == Some(&k.column.text)).then_some((keys, missing_first))
}

/// What each of these columns is called after a step, which is nothing where the
/// step takes it away or writes other values into it.
///
/// Sets, because a `drop_duplicates` orders by every column, and a list asked
/// once for each takes the square of the table's width.
fn follow(step: &Step, leaving: Option<&Schema>, columns: &mut [Option<String>]) {
    let (mut renamed, mut written) = (std::collections::HashMap::new(), std::collections::HashSet::new());
    match step {
        Step::Rename { values, .. } => {
            for v in values {
                if let Expr::Column(old) = &v.value {
                    renamed.insert(old.text.as_str(), v.name.text.as_str());
                }
            }
        }
        Step::Add { values, .. } | Step::FillMissing { values, .. } | Step::Summarize { values, .. } => {
            written.extend(values.iter().map(|v| v.name.text.as_str()));
        }
        _ => {}
    }
    let held: Option<std::collections::HashSet<&str>> =
        leaving.map(|s| s.columns.iter().map(|(name, _)| name.as_str()).collect());
    for column in columns {
        *column = column.take().and_then(|name| {
            let now = renamed.get(name.as_str()).map_or(name.clone(), |new| new.to_string());
            let kept = !written.contains(name.as_str()) && held.as_ref().is_none_or(|h| h.contains(now.as_str()));
            kept.then_some(now)
        });
    }
}

/// Whether a step hands its rows back in an order of its own, or the engine's.
pub(crate) fn settles_an_order(step: &Step) -> bool {
    matches!(
        step,
        Step::Sort { .. }
            | Step::Summarize { .. }
            | Step::Join { .. }
            | Step::AddRows { .. }
            | Step::AddCombinations { .. }
            | Step::DropDuplicates { .. }
            | Step::Lengthen { .. }
            | Step::Widen { .. }
    )
}

/// Whether a step reads the first or the last of all its rows: `summarize [newest] as last([price])`.
pub(crate) fn reads_an_end(step: &Step) -> bool {
    match step {
        Step::Add { values, by, .. } | Step::Summarize { values, by, .. } => by.is_empty() && values.iter().any(|v| reads_first_or_last(&v.value)),
        _ => false,
    }
}

/// Whether the step at `at` reads the first or the last of the rows as they stand, because no `sort` says
/// which those are, or because a step since the `sort` put them in an order of its own.
///
/// **The query says that order, as it does a `sort`'s** (2026-12-27). It was left to the engine, which hands
/// the rows of a group on in any order, and reads a table from several places at once. So `summarize [spent]
/// as total([price]) by [month] then add [index] as [spent] / first([spent])` divided by another month, and
/// `summarize [newest] as last([price])` gave a row from the middle of 200,000.
pub(crate) fn as_they_stand(plan: &Plan, entering: &[Schema], at: usize) -> bool {
    reads_an_end(&plan.steps[at]) && order_in_force(plan, entering, at).is_none()
}

/// Whether an engine moves the rows to work a step out, so that the order they
/// were in has to be said again after it: a window, a group's answer handed to
/// every row, and a question asked of another table.
pub(crate) fn moves_the_rows(step: &Step) -> bool {
    match step {
        Step::Add { values, .. } => values.iter().any(|v| v.value.windows() || v.value.aggregates()),
        Step::Keep { condition, .. } => asks_a_table(condition),
        _ => false,
    }
}

/// What the host that holds the tables does with them, while a query for it is written.
#[derive(Debug, Clone, Default)]
pub(crate) struct Host {
    /// The columns that hold each row's place in a table of the host's: the first table's, then
    /// those of the tables joined on.
    pub(crate) places: Vec<Places>,
    /// Whether the host puts the answer in the order of the places, so that the query need not.
    pub(crate) orders: bool,
    /// Each table whose rows the host numbers, and what it calls the column of numbers there.
    pub(crate) numbered: Vec<(String, String)>,
}

/// A column of places, and the first and the last step that receive it: a row of the answer to a
/// group or a reshape has no place in any table.
#[derive(Debug, Clone)]
pub(crate) struct Places {
    pub(crate) name: String,
    pub(crate) from: usize,
    pub(crate) last: usize,
    pub(crate) of: Rows,
}

/// Which rows a column of places numbers, and so who numbers them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Rows {
    /// Those of a table, as they stand in it. The host does.
    Table,
    /// Those a step is handed, as they stand there: before it adds others to them, or takes away a
    /// column that says where they stand. The query does.
    Handed,
    /// The combinations that a step adds, the smallest first. The query does.
    Added,
}

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
}

/// Write a query over tables whose rows the host numbered.
pub(crate) fn numbered_by_the_host<T>(host: Host, write: impl FnOnce() -> T) -> T {
    HOST.set(Some(host));
    let written = write();
    HOST.set(None);
    written
}

/// Whether the query is over tables that a host holds, rather than a database's own.
pub(crate) fn for_a_host() -> bool {
    HOST.with_borrow(Option::is_some)
}

/// The columns that say where each row came from, where the rows the step at `at` receives still
/// have them.
pub(crate) fn host_places(at: usize) -> Vec<String> {
    HOST.with_borrow(|host| match host {
        Some(host) => host.places.iter().filter(|p| p.from <= at && at <= p.last).map(|p| p.name.clone()).collect(),
        None => Vec::new(),
    })
}

/// Whether a column is the one that holds each row's place in the first table.
pub(crate) fn is_the_place(column: &str) -> bool {
    HOST.with_borrow(|host| host.as_ref().is_some_and(|host| host.places.first().is_some_and(|p| p.from == 0 && p.name == column)))
}

/// What the host calls the column of numbers in this table, where it numbers its rows.
pub(crate) fn number_in(table: &str) -> Option<String> {
    HOST.with_borrow(|host| host.as_ref()?.numbered.iter().find(|(held, _)| held == table).map(|(_, name)| name.clone()))
}

/// Whether the step at `at` brings the rows of a table that has come in before. It is numbered once, so
/// its places are carried under another name than the host's.
pub(crate) fn comes_again(plan: &Plan, at: usize) -> bool {
    let (Step::Join { other, .. } | Step::AddRows { other, .. }) = &plan.steps[at] else { return false };
    let held = number_in(&other.text);
    held.is_some() && !places_begun(at).iter().any(|(name, of)| *of == Rows::Table && Some(name) == held.as_ref())
}

/// The columns of places that begin with the step at `at`, each with the rows it numbers.
pub(crate) fn places_begun(at: usize) -> Vec<(String, Rows)> {
    HOST.with_borrow(|host| {
        host.iter().flat_map(|host| &host.places).filter(|p| p.from == at + 1).map(|p| (p.name.clone(), p.of)).collect()
    })
}

/// Whether the step at `at` hands on the order it was handed, by the places its rows have, with
/// those of the rows it brought behind them: a `join`, or a step that adds rows.
pub(crate) fn brought_places(at: usize) -> bool {
    let begun = places_begun(at);
    !begun.is_empty() && begun.iter().all(|(_, of)| *of != Rows::Handed)
}

/// Whether the step at `at` numbered the rows it was handed, so that all it hands on stands in the
/// order of its places alone.
fn numbered_its_rows(at: usize) -> bool {
    places_begun(at).iter().any(|(_, of)| *of == Rows::Handed)
}

/// The places that say where the rows the step at `at` receives stand: from the last number the query
/// gave them, which tells apart every two rows there were by then.
fn places_in_order(at: usize) -> Vec<String> {
    HOST.with_borrow(|host| {
        let held: Vec<&Places> = host.iter().flat_map(|host| &host.places).filter(|p| p.from <= at && at <= p.last).collect();
        let since = held.iter().rposition(|p| p.of == Rows::Handed).unwrap_or(0);
        held[since..].iter().map(|p| p.name.clone()).collect()
    })
}

/// The order the step at `before` receives its rows in, said whole, so that no two rows share
/// every key: in the names they have at the step at `at`, and with missing values at the end the
/// second half says. Only where a host holds the tables.
///
/// Back through each step that settled an order: a `sort`, whose ties the one before it settles, a
/// group or a reshape, which has a row for each, a step that numbered its rows, or the first table,
/// and at last the places. No keys where there is one row. `None` where it can no longer be said: the
/// engine alone knows where the rows of a table joined twice stand, or a column that ordered them is gone.
pub(crate) fn stood(plan: &Plan, entering: &[Schema], before: usize, at: usize, mut end: Option<bool>) -> Option<(Vec<SortKey>, bool)> {
    HOST.with_borrow(Option::is_some).then_some(())?;
    let mut found = Vec::new();
    let mut grouped = false;
    for i in (0..before).rev() {
        grouped = numbered_its_rows(i);
        if grouped {
            break;
        }
        if !settles_an_order(&plan.steps[i]) || brought_places(i) {
            continue;
        }
        // **One row is in order, with nothing to say it by** (2026-12-27). `summarize [day] as largest([day]) then join sales by [day]`
        // has the rows of that day where `sales` has them, and was taken for a table whose order is lost.
        let one_row = matches!(&plan.steps[i], Step::Summarize { by, .. } | Step::Widen { by, .. } if by.is_empty());
        let (keys, missing_first) = if one_row { (Vec::new(), end.unwrap_or(false)) } else { order_settled_by(&plan.steps[i], entering.get(i))? };
        let elsewhere = (*end.get_or_insert(missing_first) != missing_first).then_some(missing_first);
        let mut here: Vec<Option<String>> = keys.iter().map(|k| Some(k.column.text.clone())).collect();
        for between in i + 1..at {
            follow(&plan.steps[between], entering.get(between + 1), &mut here);
        }
        for (key, now) in keys.iter().zip(here) {
            found.push(SortKey { column: Name { text: now?, span: key.column.span }, missing_first: elsewhere, ..key.clone() });
        }
        grouped = !matches!(plan.steps[i], Step::Sort { .. });
        if grouped {
            break;
        }
    }
    // The first table's among them, or those of the tables joined to the groups.
    let places = places_in_order(at);
    found.extend(places.iter().map(|name| held_place(name)));
    (grouped || !places.is_empty()).then_some((found, end.unwrap_or(false)))
}

/// **Rows that tie on every key of a `sort` stay where they were** (2026-12-26): the keys the
/// `sort` at `at` ends with, and none where they were cannot be said.
///
/// A host's table is read by several cores at once, so without them two rows of one fare
/// changed places from one run to the next. A table in a database is left as it is: it has
/// no order to go back to.
pub(crate) fn ties_settled(plan: &Plan, entering: &[Schema], at: usize) -> Vec<SortKey> {
    behind(plan, entering, at, at)
}

/// The order the rows were in before the `sort` at `sort`, for those the step at `at` receives. Or the
/// number they were given since, as they stood after it.
fn behind(plan: &Plan, entering: &[Schema], sort: usize, at: usize) -> Vec<SortKey> {
    let Step::Sort { keys: own, missing_first, .. } = &plan.steps[sort] else { return Vec::new() };
    if (sort + 1..at).any(numbered_its_rows) {
        return places_in_order(at).iter().map(|name| held_place(name)).collect();
    }
    let mut said: std::collections::HashSet<String> = own.iter().map(|k| k.column.text.clone()).collect();
    let (mut keys, _) = stood(plan, entering, sort, at, Some(*missing_first)).unwrap_or_default();
    keys.retain(|k| said.insert(k.column.text.clone()));
    keys
}

/// The keys that settle the ties of the `sort` whose order the rows the step at `at` receives are
/// in. No two rows share them all. None where a step since settled another order; a `join` that
/// brought its places keeps the one it was handed.
pub(crate) fn still_settled(plan: &Plan, entering: &[Schema], at: usize) -> Vec<SortKey> {
    let last = (0..at).rev().find(|i| settles_an_order(&plan.steps[*i]) && !brought_places(*i));
    last.map_or_else(Vec::new, |last| behind(plan, entering, last, at))
}

/// Whether the step at `at` can say the whole order of the rows it receives, where it reads that
/// order or moves the rows and has to put them back. True of a step that does neither.
///
/// A column that a group or the last `sort` ordered by is held on to past the step that takes it
/// away ([`Numbered`]). Where one that only settled a tie goes, the rows are numbered as they stand.
pub(crate) fn says_the_order(plan: &Plan, entering: &[Schema], at: usize) -> bool {
    let step = &plan.steps[at];
    if !moves_the_rows(step) && reads_the_order(step) == 0 {
        return true;
    }
    match (0..at).rev().find(|i| settles_an_order(&plan.steps[*i])).map(|last| &plan.steps[last]) {
        Some(Step::Sort { .. }) => !still_settled(plan, entering, at).is_empty(),
        Some(Step::Join { .. } | Step::AddRows { .. } | Step::AddCombinations { .. }) => stood(plan, entering, at, at, None).is_some(),
        _ => true,
    }
}

/// The one column that tells every two rows apart, where there is one: the first table's places,
/// before any `join`.
///
/// **And no other's** (2026-12-27). Two groups joined to one row of a table share its place, so
/// `summarize ... by [zone, day] then join zones by [zone] then sort [n] then take 1 by [day]` took
/// every day of the zones it wanted, by the places of `zones`.
pub(crate) fn host_number(at: usize) -> Option<String> {
    let mut places = host_places(at);
    if places.len() == 1 && is_the_place(&places[0]) { places.pop() } else { None }
}

/// Whether the rows the step at `at` receives stand where the first table has them, and the host
/// numbered them. Rows that a step added stand behind those.
pub(crate) fn stand_in_places(plan: &Plan, at: usize) -> bool {
    let firsts = |host: &Host| host.places.first().is_some_and(|p| p.from == 0 && at <= p.last);
    HOST.with_borrow(|host| host.as_ref().is_some_and(firsts)) && !plan.steps[..at].iter().any(|step| matches!(step, Step::Sort { .. }))
}

/// The order of the first table, where no `sort` before the step at `step` gave the rows another
/// and the host numbered them: `at` is where the rows to be ordered stand, that step or the next.
///
/// **A row stays where the reader's table has it until a sentence sorts** (2026-12-25).
/// `add [usual] as average([revenue]) by [region]` handed seven rows back as 5, 6, 7, 1, 2,
/// 3, 4, because an engine works a group out by putting its rows together. dplyr, pandas
/// and polars each leave them where they were, and no word of the sentence asks for more. A
/// table in a database has no order to go back to, so there it is still the engine's.
///
/// **A host that puts the answer in that order itself is not asked to be handed it so**: it
/// has only to count, where the engine sorts.
fn in_their_places(plan: &Plan, step: usize, at: usize) -> Option<(Vec<SortKey>, bool)> {
    let orders = HOST.with_borrow(|host| host.as_ref().is_some_and(|host| host.orders));
    if orders || !stand_in_places(plan, step) {
        return None;
    }
    let keys: Vec<SortKey> = host_places(at).iter().map(|name| held_place(name)).collect();
    (!keys.is_empty()).then_some((keys, false))
}

/// Whether one of these steps hands the rows back in another order than the first table's, with no
/// `sort` to say which: what [`in_their_places`] puts right.
pub(crate) fn leaves_its_places(steps: &[Step]) -> bool {
    let sort = steps.iter().position(|s| matches!(s, Step::Sort { .. })).unwrap_or(steps.len());
    steps[..sort].iter().any(|s| moves_the_rows(s) || matches!(s, Step::Join { .. }))
}

/// The order a `join`, an `add_rows` or an `add_combinations` puts its rows back in, where a host
/// numbered them: the one it was handed. `None` where no step reads it.
///
/// **Rows that one row became stand together, as the other table has them** (2026-12-26), as
/// dplyr and pandas leave them. DuckDB joins on several cores, so past some 100,000 rows a table
/// sorted before a `join` came back in pieces, each in order and the whole of it not.
///
/// **Rows that a step adds stand behind every row it was handed** (2026-12-27): those of the other
/// table as that has them, and combinations the smallest first. `join ... unmatched "both"` handed
/// six rows back as 2, 3, 4, 6, 1, 5.
///
/// A `take` after a `join` is still refused: a table in a database has no such place, and which
/// of a Widget's three restocks comes first is nobody's to say there.
pub(crate) fn joined_in_order(plan: &Plan, entering: &[Schema], at: usize) -> Option<(Vec<SortKey>, bool)> {
    if !order_is_read(plan, entering, at) {
        return None;
    }
    if stand_in_places(plan, at) {
        return in_their_places(plan, at, at + 1);
    }
    if numbered_its_rows(at) {
        return Some((places_in_order(at + 1).iter().map(|name| held_place(name)).collect(), false));
    }
    let (mut keys, missing_first) = stood(plan, entering, at, at, None).filter(|_| brought_places(at))?;
    // The other table's places come after those the rows had already.
    keys.extend(host_places(at + 1).iter().filter(|name| !host_places(at).contains(name)).map(|name| held_place(name)));
    Some((keys, missing_first))
}

/// Whether the step at `at`, a `join` or one that adds rows, can say again the order it was handed.
pub(crate) fn keeps_the_order(plan: &Plan, entering: &[Schema], at: usize) -> bool {
    numbered_its_rows(at) || (brought_places(at) && stood(plan, entering, at, at, None).is_some())
}

/// Whether any step reads where the rows the step at `at` hands on stand, so that the engine
/// has to put them there.
///
/// **A step that says the order again does not read it** (2026-12-25). `sort [fare]
/// descending then take 2 by [zone]` sorted the whole table, and then again inside each
/// zone, by the keys its window is written with: 89 ms on five million rows, and 22
/// without the first. A window, a group and a pivot are all written with the keys inside
/// them, because an engine promises nothing about rows it is handed in order. So of two steps
/// that move the rows only the last puts them back (2026-12-26).
///
/// **What still reads it is the answer itself, a plain `take`, and any step whose rows
/// come out as the engine likes**: a join, `add_rows`, `add_combinations`. A second `sort`
/// does too, where two rows tie on it: they stay as the first one left them in a small
/// table, and nobody should see that change. Where the host numbered the rows, each of these
/// says the order it was handed again, down to the places.
pub(crate) fn order_is_read(plan: &Plan, entering: &[Schema], at: usize) -> bool {
    for (i, step) in plan.steps.iter().enumerate().skip(at + 1) {
        match step {
            _ if moves_the_rows(step) => return false,
            // Each row by itself, wherever it stands.
            Step::Keep { .. }
            | Step::Pick { .. }
            | Step::Add { .. }
            | Step::Rename { .. }
            | Step::DropMissing { .. }
            | Step::FillMissing { .. } => {}
            Step::Take { by, last, ties, .. } => return by.is_empty() && !last && !ties,
            Step::Summarize { .. } | Step::Widen { .. } | Step::Lengthen { .. } | Step::DropDuplicates { .. } => return false,
            Step::Sort { .. } => return ties_settled(plan, entering, i).is_empty(),
            Step::Join { .. } | Step::AddRows { .. } | Step::AddCombinations { .. } => return !keeps_the_order(plan, entering, i),
        }
    }
    // The answer does, unless the host puts it in order.
    !HOST.with_borrow(|host| host.as_ref().is_some_and(|host| host.orders))
}

/// The `sort` that still orders the rows a step receives, as the checker
/// counts it: [`sort_in_force`], unless a step between the two settles an
/// order of its own.
///
/// **`join_rows` follows this one, and nothing else does yet** (2026-12-08,
/// found by a review). `sort [k] then add_rows u then summarize ...
/// join_rows([v], ",") by [g]` joined by `[k]` in the query, which a
/// `summarize`, a `join`, an `add_rows` or a reshape had left behind, and in
/// row order in the printers: three answers, and the rule said a fourth, the
/// values' own order. The checker reads no order past those steps, so neither
/// does `join_rows`. `first`, `last` and the windows still ask
/// [`sort_in_force`], because the checker refuses them wherever the two differ.
pub(crate) fn order_in_force<'p>(plan: &'p Plan, entering: &[Schema], before: usize) -> Option<(&'p [SortKey], bool)> {
    let at = plan.steps[..before].iter().rposition(|step| matches!(step, Step::Sort { .. }))?;
    let settled = plan.steps[at + 1..before].iter().any(settles_an_order);
    if settled {
        return None;
    }
    sort_in_force(plan, entering, before)
}

/// The name a row's number is held under between the step that numbers it and
/// the last one that reads it. Made fresh, and never in the answer.
const PLACE: &str = "__god_place";

/// What the name of a column kept past the step that takes it away begins with.
const KEY: &str = "__god_key_";

/// **Rows that tie on every key of a `sort` stand in one order for every step
/// after it** (ruled 2026-12-22).
///
/// Each step that reads the rows in order says the sort's keys again, and an
/// engine asked twice for the same order may break one tie two ways. So
/// `sort [day] then add [p] as previous([x])` and an `add` after it saw two
/// orders of one day differently, and a streak came out holding both kinds of
/// row: an answer no order of the rows gives. Measured on DuckDB with 8
/// threads, from about 3,000 rows.
///
/// So where the order is read more than once, the rows are numbered once, at the
/// `sort`, and that number is one more key, after the reader's own, in every
/// place the order is said. No two rows share it, so no tie is left to break.
/// Where the order is read once there is nothing to disagree with, and the
/// query stays the short one.
///
/// **A `keep` between the `sort` and the first step that reads the order is let
/// through first**, and the rows it leaves are the ones numbered. An engine
/// reads only the rows a filter wants where the filter reaches the table, and it
/// cannot pass a number: with one at the `sort`, a query keeping 200,000 rows of
/// 20,000,000 took 0.45 seconds where it had taken 0.02.
///
/// **The number breaks ties and does not replace the keys**, though `ORDER BY`
/// one number is shorter: numbering rows in a sort's order hands Spark's whole
/// table to one machine, and a number that breaks ties can be made where each
/// row already is. It also needs only to be different for every row to be
/// right, whatever order an engine makes it in.
///
/// **A column the rows are ordered by outlives the step that takes it away**
/// (2026-12-22), where a later step moves the rows. `sort [day] then pick
/// [region, revenue] then add [share] as [revenue] / total([revenue]) by
/// [region]` had no `day` left to put the rows back by, so they came back in
/// the engine's order, and a `take 5` after it took another five, on fifty rows.
/// The column travels on under a name of its own, to the last step that puts
/// rows back by it. So does one an `add` or a `fill_missing` writes over, and one
/// a `rename` renames is followed to its new name. A word that *reads* the order
/// is still refused there; this is only where the rows stand.
pub(crate) struct Numbered {
    /// The step that numbers the rows, the last one that reads the number, and
    /// the name it is held under.
    spans: Vec<(usize, usize, String)>,
    /// The columns kept past the step that takes them away.
    kept: Vec<Kept>,
    /// For a step that moves its rows, the order it puts them back in, by the
    /// names its table holds.
    standing: Vec<Option<(Vec<SortKey>, bool)>>,
}

/// A column the rows are ordered by, held under another name from the step that
/// takes it away to the last one that puts rows back by it.
struct Kept {
    column: String,
    at: usize,
    last: usize,
    name: String,
}

impl Numbered {
    pub(crate) fn new(plan: &Plan, entering: &[Schema]) -> Numbered {
        let mut numbered = Numbered { spans: Vec::new(), kept: Vec::new(), standing: vec![None; plan.steps.len()] };
        for (at, step) in plan.steps.iter().enumerate() {
            let Some((keys, missing_first)) = order_settled_by(step, entering.get(at)) else { continue };
            // To the next step with an order of its own, which reads this one.
            let end = (at + 1..plan.steps.len()).find(|i| settles_an_order(&plan.steps[*i])).unwrap_or(plan.steps.len());
            if matches!(step, Step::Sort { .. }) {
                numbered.number(plan, entering, at, end);
            }
            numbered.keep(plan, entering, (at, end), keys, missing_first);
        }
        numbered
    }

    /// Number the rows of the `sort` at `at`, where its order is said more than
    /// once before the step at `end` has read it.
    fn number(&mut self, plan: &Plan, entering: &[Schema], at: usize, end: usize) {
        let (mut read, mut made, mut last) = (0, at, at);
        for (i, step) in plan.steps.iter().enumerate().take(end + 1).skip(at + 1) {
            let times = if order_in_force(plan, entering, i).is_some() {
                reads_the_order(step)
            } else {
                usize::from(i < end && moves_the_rows(step))
            };
            if read == 0 && matches!(step, Step::Keep { .. } | Step::DropMissing { .. }) {
                made = i;
            }
            if times > 0 {
                read += times;
                last = i;
            }
        }
        if read < 2 || !ties_settled(plan, entering, at).is_empty() {
            return;
        }
        let place = fresh(PLACE, &beside(plan, entering, made, last));
        self.spans.push((made, last, place));
    }

    /// Follow the columns an order goes by to each step that puts rows back in
    /// it, and hold on to one that a step on the way takes away.
    fn keep(&mut self, plan: &Plan, entering: &[Schema], (at, end): (usize, usize), mut keys: Vec<SortKey>, missing_first: bool) {
        // The step with an order of its own asks where the rows stood, where it reads the first of them.
        let asked = !matches!(plan.steps[at], Step::Sort { .. }) && plan.steps.get(end).is_some_and(reads_an_end);
        // Past a step that numbered them, the rows go back by that number.
        let end = (at + 1..end).find(|i| numbered_its_rows(*i)).map_or(end + usize::from(asked), |i| i + 1);
        let says = |i: usize| moves_the_rows(&plan.steps[i]) || reads_an_end(&plan.steps[i]);
        let Some(last) = (at + 1..end).rev().find(|i| says(*i)) else { return };
        let mut taken: std::collections::HashSet<String> =
            beside(plan, entering, at + 1, last).iter().map(|name| name.to_lowercase()).collect();
        // Under its own name still, and nowhere once it is held.
        let mut here: Vec<Option<String>> = keys.iter().map(|k| Some(k.column.text.clone())).collect();
        for i in at + 1..=last {
            if says(i) {
                self.standing[i] = Some((keys.clone(), missing_first));
            }
            if i == last {
                break;
            }
            let before = here.clone();
            follow(&plan.steps[i], entering.get(i + 1), &mut here);
            for ((key, was), now) in keys.iter_mut().zip(before).zip(&here) {
                match (was, now) {
                    (Some(_), Some(now)) => key.column.text = now.clone(),
                    (Some(column), None) => {
                        let name = fresh_among(&format!("{KEY}{column}"), &taken);
                        taken.insert(name.to_lowercase());
                        key.column.text = name.clone();
                        self.kept.push(Kept { column, at: i, last, name });
                    }
                    (None, _) => {}
                }
            }
        }
    }

    fn at(&self, holds: impl Fn(usize, usize) -> bool) -> Option<&str> {
        self.spans.iter().find(|(made, last, _)| holds(*made, *last)).map(|(_, _, place)| place.as_str())
    }

    /// The name this step numbers its rows under, where it is the one that does.
    pub(crate) fn made(&self, step: usize) -> Option<&str> {
        self.at(|made, _| made == step)
    }

    /// The columns this step takes away and has to hand on, each with the name
    /// it is handed on under.
    pub(crate) fn kept(&self, step: usize) -> Vec<(&str, &str)> {
        self.kept.iter().filter(|k| k.at == step).map(|k| (k.column.as_str(), k.name.as_str())).collect()
    }

    /// The columns of god's own this step was handed and has to hand on, where
    /// a later one reads them.
    pub(crate) fn carried(&self, step: usize) -> Vec<&str> {
        let place = self.at(|made, last| made < step && step < last);
        place.into_iter().chain(self.kept.iter().filter(|k| k.at < step && step < k.last).map(|k| k.name.as_str())).collect()
    }

    /// The columns of god's own this step is the last to read, and so leaves
    /// out.
    pub(crate) fn dropped(&self, step: usize) -> Vec<&str> {
        let place = self.at(|made, last| made < step && last == step);
        place.into_iter().chain(self.kept.iter().filter(|k| k.last == step).map(|k| k.name.as_str())).collect()
    }

    /// Whether the rows this step receives are numbered, so that a `take`
    /// hands them back by their number: for a printer whose library keeps rows
    /// where they are, in the order they came.
    pub(crate) fn settles(&self, step: usize) -> bool {
        self.at(|made, last| made < step && step <= last).is_some()
    }

    /// The order the rows a step receives are in, with the number as its last
    /// key where they have one: [`sort_in_force`], settled.
    ///
    /// For a step that reads the first or the last of them [`as_they_stand`], it is the one that the step
    /// before left them in: a group's or a reshape's, or the places of a host's table. `None` where only the
    /// engine knows, which is so of a table in a database.
    pub(crate) fn order(&self, plan: &Plan, entering: &[Schema], step: usize) -> Option<(Vec<SortKey>, bool)> {
        if as_they_stand(plan, entering, step) {
            return self.standing[step].clone().or_else(|| stood(plan, entering, step, step, None)).filter(|(keys, _)| !keys.is_empty());
        }
        let (keys, missing_first) = sort_in_force(plan, entering, step)?;
        let mut keys = keys.to_vec();
        keys.extend(self.numbers(plan, entering, step));
        Some((keys, missing_first))
    }

    /// Whether the order that a step reads its rows in tells every two of them apart. The first of them is then
    /// the least and the last the most, which one pass finds. Only where a host holds the tables.
    pub(crate) fn tells_apart(&self, plan: &Plan, entering: &[Schema], step: usize) -> bool {
        !still_settled(plan, entering, step).is_empty() || (for_a_host() && as_they_stand(plan, entering, step))
    }

    /// The keys that settle the ties of the `sort` a step's rows are in: [`still_settled`], or the
    /// number a `sort` gave each row.
    pub(crate) fn numbers(&self, plan: &Plan, entering: &[Schema], step: usize) -> Vec<SortKey> {
        let mut keys = still_settled(plan, entering, step);
        keys.extend(self.at(|made, last| made < step && step <= last).map(place_key));
        keys
    }

    /// The order a step that moves rows has to put them back in, which is the
    /// last one settled before it.
    ///
    /// **Not only a `sort`'s** (2026-12-22). A grouped `summarize`, a
    /// `drop_duplicates`, a `lengthen` and a `widen` each hand their rows back
    /// in an order of their own, and only a `sort` was ever said again: so
    /// `summarize [t] as total([x]) by [region, product] then add [share] as
    /// [t] / total([t]) by [region]` came back in the engine's order, on sixty
    /// rows, where every printer kept the groups sorted.
    ///
    /// After a `join`, an `add_rows` or an `add_combinations`, whose rows come
    /// back in the engine's order, a `sort` before it is said again.
    pub(crate) fn standing(&self, plan: &Plan, entering: &[Schema], step: usize) -> Option<(Vec<SortKey>, bool)> {
        let places = still_settled(plan, entering, step);
        let (mut keys, missing_first) = match self.standing.get(step).cloned().flatten() {
            Some(settled) => settled,
            // The host's places, or the order a `join` kept.
            None if stand_in_places(plan, step) => return in_their_places(plan, step, step),
            None => {
                let again = || sorted_again(plan, entering, step).map(|(keys, missing_first)| (keys.to_vec(), missing_first));
                return stood(plan, entering, step, step, None).or_else(again);
            }
        };
        keys.extend(places);
        keys.extend(self.at(|made, last| made <= step && step <= last).map(place_key));
        Some((keys, missing_first))
    }
}

/// The columns a step hands its rows back in the order of, and where a missing
/// one goes. `None` where it settles no order that a reader could name.
fn order_settled_by(step: &Step, entering: Option<&Schema>) -> Option<(Vec<SortKey>, bool)> {
    let names: Vec<String> = match step {
        Step::Sort { keys, missing_first, .. } => return Some((keys.clone(), *missing_first)),
        Step::Summarize { by, .. } | Step::Widen { by, .. } => by.iter().map(|n| n.text.clone()).collect(),
        Step::DropDuplicates { .. } => entering?.names(),
        Step::Lengthen { resolved: Some(shape), .. } => {
            [&shape.keep, &shape.name_columns, &shape.value_columns].into_iter().flatten().cloned().collect()
        }
        _ => return None,
    };
    (!names.is_empty()).then(|| (names.iter().map(|n| place_key(n)).collect(), false))
}

/// The `sort` a step says again because a `join`, an `add_rows` or an
/// `add_combinations` since it handed the rows back in the engine's order.
pub(crate) fn sorted_again<'p>(plan: &'p Plan, entering: &[Schema], step: usize) -> Option<(&'p [SortKey], bool)> {
    match plan.steps[..step].iter().rfind(|s| settles_an_order(s))? {
        Step::Join { .. } | Step::AddRows { .. } | Step::AddCombinations { .. } => sort_in_force(plan, entering, step),
        _ => None,
    }
}

/// Every name the rows hold from one step to another, with what the last of them
/// makes, which its `ORDER BY` would read before a column of the table.
fn beside(plan: &Plan, entering: &[Schema], first: usize, last: usize) -> Vec<String> {
    let mut names: Vec<String> = entering[first..=last].iter().flat_map(|s| s.names()).collect();
    if let Step::Add { values, .. } = &plan.steps[last] {
        names.extend(values.iter().map(|v| v.name.text.clone()));
    }
    names
}

/// Whether a library that puts the keys of the step `at` first has moved a column that the answer
/// shows. **No step of the grammar moves a column**, so a printer that finds one moved puts the
/// columns back where they stand `after` the step. Spark's `join` on names does it, and tidyr's
/// `complete`. A later step that lists its own columns, as a `summarize` does, leaves nothing to put back.
pub(crate) fn keys_moved(plan: &Plan, at: usize, keys: &[Name], after: &[String]) -> bool {
    let lists_its_own = |step: &Step| {
        matches!(step, Step::Summarize { .. } | Step::Widen { .. } | Step::Pick { all_but: false, .. })
    };
    let first = keys.iter().map(|k| k.text.as_str());
    let rest = after.iter().map(String::as_str).filter(|name| !keys.iter().any(|k| k.text == *name));
    let moved = !after.is_empty() && !first.chain(rest).eq(after.iter().map(String::as_str));
    moved && !plan.steps[at + 1..].iter().any(lists_its_own)
}

/// The columns on which two rows are level for a `take ... with ties`: the
/// groups, then every key of the `sort`.
///
/// **Every key, and not the first one** (2026-12-22). Three printers ranked the
/// first key alone, so `sort [cost], [day] then take 3 with ties` handed back
/// each row of the lowest cost, 14 rows where the answer is 4, and `sort
/// [region], [revenue] then take 1 by [region] with ties` handed back the table.
/// Rows level on all of them stand together after the `sort`, so a row is kept
/// where the first of its level rows stands inside the cut.
pub(crate) fn level_on(by: &[Name], sorted: &[SortKey]) -> Vec<Name> {
    let mut names = by.to_vec();
    for key in sorted {
        if !names.iter().any(|n| n.text == key.column.text) {
            names.push(key.column.clone());
        }
    }
    names
}

/// Whether a `keep` asks about another table, which every engine answers with a
/// join, and a join hands rows back in an order of its own.
pub(crate) fn asks_a_table(condition: &Expr) -> bool {
    match condition {
        Expr::Matching { .. } => true,
        Expr::Not { inner, .. } => asks_a_table(inner),
        _ => false,
    }
}

/// A column as a sort key, ascending: a row's number, or a group's name.
pub(crate) fn place_key(column: &str) -> SortKey {
    SortKey::new(Name { text: column.to_string(), span: Span::new(0, 0) }, false)
}

/// A column of places as a sort key. **A row that has none in it stands behind every row that has**, and
/// no `sort` changes that (2026-12-27): rows that `add_rows` had added came before those they tied with
/// in a `sort ... missing first`, whose word is about the columns it names.
fn held_place(column: &str) -> SortKey {
    SortKey { missing_first: Some(false), ..place_key(column) }
}

/// How many times a step says the order its rows are in.
///
/// Windows of one step share one `OVER`, which the SQL standard has an engine
/// work out in one order, so they count once. An `add` with a window in it says
/// the order again round the whole step, and each `join_rows` that collapses a
/// group sorts for itself. A `take` that says it twice, to choose rows and to
/// hand them back, settles the second by every column and shows no tie broken
/// two ways, so it counts once; a plain `take` says nothing. A `keep` says it
/// where it asks another table, to put back the rows that moved.
pub(crate) fn reads_the_order(step: &Step) -> usize {
    let along = |e: &Expr| {
        let mut found = false;
        e.walk(&mut |x| {
            found |= match x {
                Expr::Window { key, .. } => key.is_none(),
                Expr::Rolling { .. } => true,
                Expr::Call { name, .. } => crate::vocabulary::is_window(name),
                _ => false,
            }
        });
        found || reads_order(e)
    };
    let collapsed = |values: Vec<&Expr>| {
        let mut joins = 0;
        for value in &values {
            value.walk(&mut |x| joins += usize::from(matches!(x, Expr::Call { name, .. } if name == "join_rows")));
        }
        joins + usize::from(values.iter().any(|v| reads_first_or_last(v)))
    };
    match step {
        Step::Add { values, .. } => {
            usize::from(values.iter().any(|v| along(&v.value)))
                + usize::from(values.iter().any(|v| v.value.windows() || v.value.aggregates()))
        }
        Step::Summarize { values, .. } => collapsed(values.iter().map(|v| &v.value).collect()),
        Step::Widen { value, .. } => collapsed(vec![value]),
        Step::Take { by, last, ties, .. } => usize::from(!by.is_empty() || *last || *ties),
        Step::Keep { condition, .. } => usize::from(asks_a_table(condition)),
        _ => 0,
    }
}

/// Say which columns the step being written receives, or `None` when done.
pub(crate) fn entering(schema: Option<&Schema>) {
    ENTERING.with(|slot| *slot.borrow_mut() = schema.cloned());
}

/// Whether a value holds a number, read against the step being written.
pub(crate) fn holds_number(e: &Expr) -> bool {
    holds(e, Type::Number)
}

/// Whether a value holds a truth, read against the step being written: dplyr's
/// `min` of one is a number.
pub(crate) fn holds_truth(e: &Expr) -> bool {
    holds(e, Type::Truth)
}

/// Whether a value holds text, read against the step being written: `to_date`
/// reads text by a rule of its own, and a date it is handed is already one.
pub(crate) fn holds_text(e: &Expr) -> bool {
    holds(e, Type::Text)
}

/// Whether a value holds a date, with a time of day or without.
pub(crate) fn holds_date(e: &Expr) -> bool {
    holds(e, Type::Date) || holds(e, Type::Timestamp)
}

/// Whether a value holds a date and a time, whose text every library but the
/// engines writes its own way: R and pandas leave a midnight's time out, and
/// polars writes six places of a second.
pub(crate) fn holds_moment(e: &Expr) -> bool {
    holds(e, Type::Timestamp)
}

fn holds(e: &Expr, kind: Type) -> bool {
    ENTERING.with(|slot| {
        slot.borrow()
            .as_ref()
            .is_some_and(|schema| type_of(e, schema).is_ok_and(|t| t == kind))
    })
}

/// Whether a `widen` cell is a value a pivot cannot be handed as one column
/// and one function: anything but a column, `row_count()`, or an aggregate of
/// a column.
///
/// **dplyr, pandas and polars each pivot one named column**, so `value
/// total([revenue] - [cost])` was written with the arithmetic where a column's
/// name belongs, and none of the three could run it. Such a cell is worked out
/// first, one row per cell, and the pivot is handed that: the order a reader of
/// any of the three would write it in.
pub(crate) fn computed_cell(value: &Expr) -> bool {
    match value {
        Expr::Column(_) => false,
        Expr::Call { name, args, .. } if crate::vocabulary::is_aggregate(name) => {
            !(name == "row_count" || matches!(args.first(), Some(Expr::Column(_))))
        }
        _ => true,
    }
}

/// The columns a computed cell's rows go together by: the reader's `by`, or,
/// without one, every column the step receives but the names and what the
/// value reads, which is the query's rule.
pub(crate) fn cell_index(pieces: &[&str], by: &[crate::plan::Name], value: &Expr, entering: Option<&Schema>) -> Vec<String> {
    if !by.is_empty() {
        return by.iter().map(|n| n.text.clone()).collect();
    }
    let mut read: Vec<String> = Vec::new();
    value.walk(&mut |e| {
        if let Expr::Column(n) = e {
            read.push(n.text.clone());
        }
    });
    entering
        .map(|schema| {
            schema
                .columns
                .iter()
                .map(|(c, _)| c.clone())
                .filter(|c| !pieces.contains(&c.as_str()) && !read.contains(c))
                .collect()
        })
        .unwrap_or_default()
}

/// A name for a computed cell's column that none of `taken` has: `value`,
/// which is the word the sentence fills its cells with.
pub(crate) fn cell_column(taken: &[String]) -> String {
    fresh("value", taken)
}

/// **A name a backend parks something under, that no column it stands beside
/// has** (2026-12-06): `wanted` itself, or `wanted_1`, `wanted_2` and on.
///
/// Every backend works some things out under names of its own, a window's
/// answer or a row's place, and drops them again. Each was a fixed name, so a
/// table that really had a column called `__god_in_order0` had its own column
/// read back in place of the parked window, a wrong answer without a word, and
/// one with `__god_row` made a grouped `take` keep no rows at all.
/// The names are compared without regard to case, because DuckDB and Spark both
/// read `__God_Row` and `__god_row` as one column.
pub(crate) fn fresh(wanted: &str, taken: &[String]) -> String {
    fresh_among(wanted, &taken.iter().map(|t| t.to_lowercase()).collect())
}

/// [`fresh`], for a caller with a name to make for each of many columns, who
/// has the names taken in lower case already.
fn fresh_among(wanted: &str, taken: &std::collections::HashSet<String>) -> String {
    let mut held = wanted.to_string();
    let mut n = 1;
    while taken.contains(&held.to_lowercase()) {
        held = format!("{wanted}_{n}");
        n += 1;
    }
    held
}

/// **Which values of one `add` remake a column that a later value of it reads**
/// (2026-12-06), by their place: every value of one `add` is computed from the
/// table as it arrives, and pandas' `assign`, PySpark's chain of `withColumn`
/// and dplyr's `mutate` each work their values out in turn, so a later one read
/// the earlier one's answer. `add [region] as lower([region]), [f] as
/// total([t]) by [region]` grouped pandas' total by the lowered names, and
/// `add [a] as [b], [b] as [a]` swapped nothing in any of the three.
///
/// A later value reads what it names and the column a `rank` ranks by; `also`
/// is what every later value reads besides, the `by` for a printer that groups
/// again for each value.
pub(crate) fn remade_then_read(values: &[crate::plan::Named], entering: &Schema, also: &[String]) -> Vec<usize> {
    let held = entering.names();
    let read: Vec<Vec<String>> = values
        .iter()
        .map(|v| {
            let mut names = also.to_vec();
            v.value.walk(&mut |e| match e {
                Expr::Column(n) => names.push(n.text.clone()),
                Expr::Window { key: Some(k), .. } => names.push(k.column.text.clone()),
                _ => {}
            });
            names
        })
        .collect();
    (0..values.len())
        .filter(|&k| {
            let remade = &values[k].name.text;
            held.contains(remade) && read[k + 1..].iter().any(|names| names.contains(remade))
        })
        .collect()
}

/// **The three names a printed `lengthen` holds its work under** (2026-12-06):
/// the stacked names before they are taken apart, the stacked values where a
/// pattern names more than one value column, and the piece that says which of
/// those a row belongs to. Each is the plain word where nothing else in the step
/// has it, `name`, `value` and `__value`, and fresh where something does: a
/// table that kept a column called `name` had it stacked over, and a pattern
/// with a piece called `name` overwrote the names before the next piece was
/// read from them.
pub(crate) fn lengthen_names(shape: &crate::plan::Lengthened) -> (String, String, String) {
    let mut taken: Vec<String> = shape
        .keep
        .iter()
        .chain(shape.name_columns.iter())
        .chain(shape.value_columns.iter())
        .cloned()
        .collect();
    let simple = shape.name_columns.len() == 1 && shape.value_columns.len() == 1;
    let held = if shape.value_columns.len() == 1 {
        shape.value_columns[0].clone()
    } else {
        fresh("value", &taken)
    };
    taken.push(held.clone());
    let holding = if simple { shape.name_columns[0].clone() } else { fresh("name", &taken) };
    taken.push(holding.clone());
    let piece = fresh("__value", &taken);
    (holding, held, piece)
}

/// Whether a value reads the rows in the order they are in: `first`, `last` and
/// `join_rows`, anywhere inside it.
pub(crate) fn reads_order(value: &Expr) -> bool {
    let mut found = false;
    value.walk(&mut |e| {
        if let Expr::Call { name, .. } = e {
            found |= matches!(name.as_str(), "first" | "last" | "join_rows");
        }
    });
    found
}

/// Whether a value reads a group's first or last row, anywhere inside it: the
/// two words that read the rows' order and not only the values.
pub(crate) fn reads_first_or_last(value: &Expr) -> bool {
    let mut found = false;
    value.walk(&mut |e| {
        found |= matches!(e, Expr::Call { name, .. } if name == "first" || name == "last");
    });
    found
}

/// Whether a value runs a group's rows together with `join_rows`, anywhere
/// inside it.
///
/// **Such a value is collapsed in order rather than worked out as a window**
/// (2026-12-06). A window hands every row of a group the group's whole joined
/// text, so its size grows with the square of the group: after a `sort`,
/// `join_rows` over 4,000,000 rows took 343 seconds on DuckDB where an ordered
/// aggregate takes 0.14, and printed PySpark took 83 seconds over 160,000
/// where the numbered form takes about one. `first` and `last` hand every row
/// one value and stay windows.
pub(crate) fn joins_rows(value: &Expr) -> bool {
    let mut found = false;
    value.walk(&mut |e| {
        found |= matches!(e, Expr::Call { name, .. } if name == "join_rows");
    });
    found
}

/// **What a `widen`'s column names are worked out by, where they are more than
/// one text column's values** (2026-12-06): the pattern's own text round each
/// part, and a number written whole by `to_text`'s rule, which is how the query
/// writes them. `None` where a text column alone names the columns, which every
/// printer pivots on as it stands.
///
/// **A truth or a date alone is worked out too where `named` says so**
/// (2026-12-06, and dates 2026-12-21), into the text the query writes: pandas
/// pivoted on the column as it stood, and named its columns Python's `True` and
/// `False`, and `2026-01-02 00:00:00` for a day. polars and Spark already name
/// them as the query does, so they pivot on the column as before.
///
/// pandas, polars and PySpark each pivot on one column's values, so `widen name
/// "wk{week}"` was pivoted on `week` and named its columns `1` and `2`: the `wk`
/// was dropped, `giving [wk1, wk2]` then asked for columns nothing had made, and
/// a week stored as a double named them `1.0`. Worked out into a column of its
/// own first, the pivot is handed exactly the names the query makes.
pub(crate) fn widen_name(pattern: &Pattern, named: bool) -> Option<Expr> {
    let zero = Span::new(0, 0);
    let column = |c: &str| Expr::Column(Name { text: c.to_string(), span: zero });
    let parts = pattern.named_parts();
    let alone = parts.len() == 1 && pattern.literals.iter().all(|l| l.is_empty());
    let held = |c: &str| holds_truth(&column(c)) || holds_date(&column(c));
    if alone && !holds_number(&column(parts[0])) && !(named && held(parts[0])) {
        return None;
    }
    let mut pieces = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        if !pattern.literals[i].is_empty() {
            pieces.push(Expr::Text { value: pattern.literals[i].clone(), span: zero });
        }
        let read = column(part);
        pieces.push(if holds_text(&read) {
            read
        } else {
            Expr::Call { name: "to_text".to_string(), args: vec![read], span: zero }
        });
    }
    if let Some(tail) = pattern.literals.last().filter(|t| !t.is_empty()) {
        pieces.push(Expr::Text { value: tail.clone(), span: zero });
    }
    Some(if pieces.len() == 1 {
        pieces.remove(0)
    } else {
        Expr::Call { name: "join_text".to_string(), args: pieces, span: zero }
    })
}

/// A name for the column `widen_name` is worked out into, that none of `taken`
/// has: `name`, which is the word the sentence names the columns with.
pub(crate) fn name_column(taken: &[String]) -> String {
    fresh("name", taken)
}

/// **`round_to`'s arithmetic, written the same for every target**: halves go
/// away from zero, as DuckDB's own `round` does, where R and Python round a
/// half to the even neighbour and Spark the decimal it prints. `x` is the
/// value as the target writes it, and `sign`, `floor` and `abs` its names for
/// the three. How many places is written out, so its power of ten is too, and
/// a negative count divides by it rather than multiplying by a fraction no
/// double holds exactly. `+ 0` makes the -0 of a small negative 0.
pub(crate) fn round_to(x: &str, places: &Expr, sign: &str, floor: &str, abs: &str) -> String {
    let p = places.written_whole().unwrap_or(0);
    let scale = 10_i64.pow(p.unsigned_abs() as u32);
    if p >= 0 {
        format!("({sign}({x}) * {floor}({abs}({x}) * {scale} + 0.5) / {scale} + 0)")
    } else {
        format!("({sign}({x}) * {floor}({abs}({x}) / {scale} + 0.5) * {scale} + 0)")
    }
}

/// The order a date's text is written in, where it is not year first.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DateOrder {
    MonthFirst,
    DayFirst,
}

/// The order `to_date` and `to_datetime` are told, or `None` for year first.
/// The checker has already refused any other words.
pub(crate) fn date_order(args: &[Expr]) -> Option<DateOrder> {
    match args.get(1) {
        Some(Expr::Text { value, .. }) if value == "month first" => Some(DateOrder::MonthFirst),
        Some(Expr::Text { value, .. }) if value == "day first" => Some(DateOrder::DayFirst),
        _ => None,
    }
}

/// How far up the values a `percentile` looks, out of 1 as every target counts
/// it: 90 is `0.9`, and 2.5 is `0.025`, with no digits a division by a hundred
/// would leave behind it.
pub(crate) fn out_of_one(asked: Option<&Expr>) -> String {
    let share = asked.and_then(Expr::written_number).unwrap_or(50.0);
    format!("{}", (share * 1e10).round() / 1e12)
}

/// `total` and `average` read across a row, in words every target already has
/// (2026-12-22): the columns with a value are added, a hole counting as 0, and
/// a row with none answers `missing`. The average divides by how many had one.
///
/// A target with a word of its own for it writes that instead, and SQL and
/// Spark's frames, which have none, write this.
pub(crate) fn across_the_row(agg: &str, parts: &[Expr], span: crate::plan::Span) -> Expr {
    use crate::plan::Arith;
    let whole = |value| Expr::Whole { value, span };
    let added = |each: Vec<Expr>| {
        each.into_iter()
            .reduce(|left, right| Expr::Arithmetic { op: Arith::Add, left: Box::new(left), right: Box::new(right), span })
            .expect("a question that reaches no column was refused")
    };
    if let [only] = parts {
        return only.clone();
    }
    let present = |args| Expr::Call { name: "first_present".into(), args, span };
    let mut answer = added(parts.iter().map(|p| present(vec![p.clone(), whole(0)])).collect());
    if agg == "average" {
        let counted = added(
            parts
                .iter()
                .map(|p| Expr::When {
                    arms: vec![(Expr::IsMissing { inner: Box::new(p.clone()), negated: false, span }, whole(0))],
                    otherwise: Some(Box::new(whole(1))),
                    span,
                })
                .collect(),
        );
        answer = Expr::Arithmetic { op: Arith::Divide, left: Box::new(answer), right: Box::new(counted), span };
    }
    let any = Expr::IsMissing { inner: Box::new(present(parts.to_vec())), negated: true, span };
    Expr::When { arms: vec![(any, answer)], otherwise: None, span }
}

/// Whether a value reads no row at all: written values, and functions and
/// operators over them alone. A group's answer or a place along the rows does
/// read them, though it names no column.
pub(crate) fn reads_no_row(e: &Expr) -> bool {
    let mut reads = false;
    e.walk(&mut |x| {
        reads |= matches!(x, Expr::Column(_) | Expr::Window { .. } | Expr::Rolling { .. })
            || matches!(x, Expr::Call { name, .. } if crate::vocabulary::is_aggregate(name) || crate::vocabulary::is_window(name));
    });
    !reads
}

/// Whether a set's member is a value as written: text, a number, a truth, or
/// a date written as its text. Anything else a set holds is worked out from
/// written values, since the checker refuses a member that reads a row.
pub(crate) fn written_member(v: &Expr) -> bool {
    match v {
        Expr::Text { .. } | Expr::Whole { .. } | Expr::Decimal { .. } | Expr::Truth { .. } => true,
        Expr::Call { name, args, .. } => matches!(name.as_str(), "to_date" | "to_datetime") && matches!(args.as_slice(), [Expr::Text { .. }]),
        _ => false,
    }
}

/// **A set holding a value worked out from written ones is asked member by
/// member** (round 16): the query's `IN` is `is` asked of each member with the
/// answers joined by `or`, and that is what this writes for a printer whose
/// own word for a set takes values. pandas' `isin` and polars' `is_in` were
/// handed `to_number("100")` as an expression inside their list, a column of
/// the rows, and answered no for the row of 100 or would not run.
pub(crate) fn in_as_is(left: &Expr, set: &[Expr], span: crate::plan::Span) -> Expr {
    use crate::plan::{Compare, Logic};
    set.iter()
        .map(|m| Expr::Compare { op: Compare::Is, left: Box::new(left.clone()), right: Box::new(m.clone()), span })
        .reduce(|a, b| Expr::Logic { op: Logic::Or, left: Box::new(a), right: Box::new(b), span })
        .unwrap_or(Expr::Truth { value: false, span })
}

/// What is known of a divisor before a row is read.
///
/// **A division by 0 has no answer, so it answers missing** (ruled 2026-12-21),
/// as a logarithm of 0 does. DuckDB answered infinity, or `NaN` for 0 over 0,
/// Spark stopped the whole query, and the libraries parted the same ways, so a
/// growth rate was `inf` on one engine and nothing at all on the other as soon
/// as one earlier value was 0. Every writer turns a 0 in the divisor into a
/// missing value first, the way each says it, and leaves alone a divisor that
/// is never 0, so `[revenue] / 1000` is written as anybody would write it.
pub(crate) enum Divisor {
    /// A number written out that is not 0, or a row's place, which starts at 1.
    Safe,
    /// 0, written out.
    Nought,
    /// Read from the rows.
    Read,
}

pub(crate) fn divisor(e: &Expr) -> Divisor {
    match worked_out(e) {
        Some(n) if n == 0.0 => Divisor::Nought,
        Some(_) => Divisor::Safe,
        None if matches!(e, Expr::Window { .. }) => Divisor::Safe,
        None => Divisor::Read,
    }
}

/// The number that arithmetic over written numbers comes to.
fn worked_out(e: &Expr) -> Option<f64> {
    use crate::plan::Arith;
    match e {
        Expr::Arithmetic { op, left, right, .. } => {
            let (a, b) = (worked_out(left)?, worked_out(right)?);
            Some(match op {
                Arith::Add => a + b,
                Arith::Subtract => a - b,
                Arith::Multiply => a * b,
                Arith::Divide => a / b,
            })
        }
        _ => e.written_number(),
    }
}

/// Whether a written power is below 0, which divides by what it is raised of:
/// `power([x], -1)` is one over `[x]`.
pub(crate) fn divides(power: &Expr) -> bool {
    power.written_number().is_some_and(|n| n < 0.0)
}

/// Whether a value reads nothing at all: a written value, or arithmetic,
/// comparison and logic over written values alone.
///
/// **polars and PySpark build a column from an expression, and a written value
/// is not one there.** `add [g] as 1` was printed `.with_columns(1.alias("g"))`
/// and `.withColumn("g", 1)`, which neither library can run, and `upper("x")`
/// was `"x".str.to_uppercase()`. A value like this is put in the library's own
/// wrapper where it stands as a column or as the thing a method is called on.
pub(crate) fn constant(e: &Expr) -> bool {
    match e {
        Expr::Text { .. }
        | Expr::Whole { .. }
        | Expr::Decimal { .. }
        | Expr::Truth { .. }
        | Expr::Missing { .. } => true,
        Expr::Arithmetic { left, right, .. }
        | Expr::Compare { left, right, .. }
        | Expr::Logic { left, right, .. } => constant(left) && constant(right),
        Expr::Not { inner, .. } => constant(inner),
        _ => false,
    }
}

pub mod exact;
pub mod dplyr;
pub mod god;
pub mod pandas;
pub mod polars;
pub mod pyspark;
pub mod sql;
pub mod wide;

pub trait Backend {
    /// The word a caller writes to ask for this one.
    fn name(&self) -> &'static str;

    /// What this backend cannot write, and why.
    ///
    /// **Almost every backend refuses nothing, which is why this has an answer
    /// by default.** A sentence the grammar accepts is a sentence every target
    /// should be able to express, and where one cannot, §3.1 has already
    /// settled what to do: refuse, and name what to write instead. A quiet
    /// difference between engines is the one outcome the whole design is
    /// against, because it is the one nobody notices.
    ///
    /// It runs after the checker and before anything is rendered, so a refusal
    /// here reads exactly like a refusal from the gate.
    fn refuses(&self, _plan: &Plan) -> Option<Diagnostic> {
        None
    }

    /// `entering` holds the columns each step is handed, which a backend needs
    /// when the grammar says one thing and the target spells it two ways. Most
    /// backends ignore it.
    fn render(&self, plan: &Plan, entering: &[Schema]) -> String;
}

/// Every backend the grammar has.
pub fn all() -> Vec<Box<dyn Backend>> {
    vec![
        Box::new(sql::Sql),
        Box::new(sql::SparkSql),
        Box::new(dplyr::Dplyr),
        Box::new(pandas::Pandas),
        Box::new(polars::Polars),
        Box::new(pyspark::PySpark),
        Box::new(god::God),
    ]
}

pub fn find(name: &str) -> Option<Box<dyn Backend>> {
    all().into_iter().find(|b| b.name() == name)
}

pub fn names() -> Vec<&'static str> {
    all().iter().map(|b| b.name()).collect()
}

/// How far `previous` or `following` was told to look, as a target writes it.
///
/// **Every one of the five spells the offset as a plain trailing number** —
/// `lag(x, 12)`, `shift(12)`, `F.lag(x, 12)` — so what differs between them is
/// the punctuation around it and not the thing itself. It lives here rather
/// than five times over because a default that drifts between backends is the
/// quiet disagreement §3.1 exists to refuse.
///
/// Empty when nobody asked, so the common sentence keeps rendering as the short
/// call it already did. The checker has already refused anything but a whole
/// number of at least one, so this never has to decide what a bad one means.
pub fn step(args: &[Expr]) -> String {
    match args.get(1) {
        Some(Expr::Whole { value, .. }) => format!(", {value}"),
        _ => String::new(),
    }
}

/// The same, for a target that writes the offset on its own: `.shift(12)`.
///
/// `sign` is what a backward step looks like there — polars and pandas both
/// walk the other way on a negative — so `following` passes `-`.
pub fn step_alone(args: &[Expr], sign: &str) -> String {
    match args.get(1) {
        Some(Expr::Whole { value, .. }) => format!("{sign}{value}"),
        _ => format!("{sign}1"),
    }
}
