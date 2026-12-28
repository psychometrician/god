//! god — a grammar of data.
//!
//! One sentence, written once, meaning the same thing wherever it is read.
//!
//! ```text
//! sales
//!   then keep where [region] is "West"
//!   then add [margin] as [revenue] - [cost]
//!   then summarize [margin] as total([margin]), [orders] as row_count() by [product]
//!   then sort [margin] descending
//!   then take 10
//! ```
//!
//! **Data manipulation has many flavors and one core.** Every tool in common use
//! can filter rows, derive a column, group and total, order and truncate; what
//! differs between them is spelling, and the spellings do not agree. This crate
//! is one small vocabulary for that core, with the property that matters more
//! than the words themselves: **the parts combine without exceptions.** A
//! vocabulary is easy to learn because its rules for joining are regular, not
//! because it is short.
//!
//! The path a sentence takes:
//!
//! ```text
//!   text ──▶ parse ──▶ plan ──▶ check ──▶ backend
//!                                 │
//!                        every refusal, before
//!                        anything is executed
//! ```
//!
//! **There is one parser and one checker**, so there is nothing for two
//! implementations to disagree about. A host language — R, Python, a SQL cell —
//! carries the text in and the table back, and decides nothing.
//!
//! A backend turns the checked plan into text. Some of that text is for an
//! engine to run; some is the same pipeline written in a language the reader
//! already knows, which is how a small grammar stays a door rather than a wall.

pub mod backend;
pub mod carried;
pub mod check;
pub mod clock;
pub mod diagnostic;
pub mod draw;
mod groups;
mod habits;
pub mod keys;
pub mod parse;
pub mod places;
pub mod plan;
pub mod respell;
pub mod seats;
pub mod spelling;
mod theirs;
pub mod vocabulary;

use std::collections::HashSet;

pub use check::{Held, Schema, Type};
pub use diagnostic::Diagnostic;
pub use plan::Plan;

/// A pipeline that has been read, checked, and written out for a backend.
pub struct Compiled {
    /// What the backend produced. A query, or a pipeline in another language.
    pub text: String,
    /// The columns the pipeline ends with, in order.
    pub schema: Schema,
    /// Anything the grammar decided that the caller did not say. Never fatal,
    /// and never silent: an unreported choice is the same defect as a dropped
    /// clause.
    pub assumptions: Vec<Diagnostic>,
    /// What the query asks of the host that holds the tables, where one was described. See
    /// [`places`].
    pub handed: Option<places::Handed>,
}

/// The plan that a pipeline's text means. A step that begins with another library's verb is refused with the reader's own step in the
/// grammar's words. See [`theirs`].
///
/// **A sentence that is refused is read a second time, with what its columns hold in reach**, so that a line in the refusal fits them.
/// The parser asks nothing else of them, and a sentence that reads well has no need of it.
fn read(source: &str, schema: &Schema, others: &check::Tables) -> Result<Plan, Diagnostic> {
    habits::begin_reading();
    parse::parse(source).or_else(|_| {
        habits::begin("", schema);
        parse::parse(source).map_err(|refusal| {
            let told = theirs::told(source, refusal.clone(), schema, others);
            if told.message == refusal.message { with_its_choice(source, refusal, schema, others) } else { told }
        })
    })
}

/// The sentence read, and checked against its tables.
fn checked(source: &str, schema: &Schema, others: &check::Tables) -> Result<check::Checked, Diagnostic> {
    let plan = read(source, schema, others)?;
    check::check_tables(&plan, schema, others).map_err(|refusal| with_its_choice(source, refusal, schema, others))
}

/// The refusal of a step that chooses its columns in a place of the reader's own, with that step put right where it runs. See
/// [`parse::chosen`].
fn with_its_choice(source: &str, refusal: Diagnostic, schema: &Schema, others: &check::Tables) -> Diagnostic {
    let put_right = || {
        let (before, step) = parse::chosen::step_at(source, refusal.span?)?;
        let front = check::check_tables(&parse::parse(before).ok()?, schema, others).ok()?.schema;
        let put = parse::chosen::read(step, &front)?;
        let plan = parse::parse(&format!("{before} then {}", put.line)).ok()?;
        check::check_tables(&plan, schema, others).ok()?;
        Some(format!("{}: `{}`", put.why, put.line))
    };
    match put_right() {
        Some(message) => Diagnostic { message, ..refusal },
        None => refusal,
    }
}

/// A refusal with what a reader does whose table stands in R, Python or Julia and has no column that says which row came first.
pub fn held_here(refusal: Diagnostic, source: &str, schema: &Schema) -> Diagnostic {
    check::with_a_number_for_each_row(refusal, source.split_whitespace().next().unwrap_or_default(), schema)
}

/// The tables that a pipeline names, the one it begins with first, for a host that has to describe them.
///
/// **A step that begins with another library's verb names its tables as well**: the refusal has the step in the grammar's words, and
/// it is tried on the columns that the host describes next.
pub fn tables_named(source: &str) -> Result<Vec<String>, Diagnostic> {
    let plan = match parse::parse(source) {
        Ok(plan) => plan,
        Err(refusal) => match theirs::read(source, &refusal)? {
            Some(mended) => mended.plan,
            None => return Err(refusal),
        },
    };
    Ok(plan.tables())
}

/// Read a pipeline, check it against the table it will run on, and write it out.
///
/// **Checking is not optional and there is no way past it.** A backend is only
/// ever handed a plan that has already been found to mean something, which is
/// what makes a refusal fatal rather than advisory: nothing has run yet, so
/// stopping costs nothing and produces no half-answer.
pub fn compile(source: &str, schema: &Schema, backend_name: &str) -> Result<Compiled, Diagnostic> {
    compile_tables(source, schema, &check::Tables::empty(), backend_name)
}

/// The same, for a pipeline that names more than one table.
///
/// Only `join` does, and it is the first verb that can. The other tables are
/// passed separately from the head table because the head is not optional and
/// these are: a pipeline without a join needs none of this and should not have
/// to say so.
pub fn compile_tables(
    source: &str,
    schema: &Schema,
    others: &check::Tables,
    backend_name: &str,
) -> Result<Compiled, Diagnostic> {
    compile_for_host(source, schema, others, backend_name, None)
}

/// [`compile_tables`], for a host that holds the tables and hands them over: the query then
/// says which columns it reads, and it may answer with places in the tables and with the columns
/// the sentence made. `handed` says how to put the answer together.
///
/// Only DuckDB's query is written so, because only there does the host hold the tables.
pub fn compile_for_host(
    source: &str,
    schema: &Schema,
    others: &check::Tables,
    backend_name: &str,
    host: Option<&places::Host>,
) -> Result<Compiled, Diagnostic> {
    let checked = checked(source, schema, others).map_err(|refusal| if host.is_some() { held_here(refusal, source, schema) } else { refusal })?;

    let Some(backend) = backend::find(backend_name) else {
        let suggestion = diagnostic::nearest(backend_name, backend::names())
            .map(|s| format!(" Did you mean `{s}`?"))
            .unwrap_or_default();
        return Err(Diagnostic::of_no_part(format!(
            "there is no backend called `{backend_name}`.{suggestion} There is: {}",
            backend::names().join(", ")
        )));
    };

    // **Asked after the checker and before anything is written.** A sentence the
    // grammar accepts should be one every target can express, and where one
    // cannot, the answer is a refusal rather than a query that says something
    // close. Reaching this point means the sentence is legal; what it means here
    // is that this engine cannot say it.
    if let Some(refusal) = backend.refuses(&checked.plan) {
        return Err(refusal);
    }

    let whole = |checked: &check::Checked| {
        backend::exact::answering(&checked.schema, || backend.render(&checked.plan, &checked.entering))
    };
    let Some(host) = host.filter(|_| backend_name == "sql") else {
        return Ok(Compiled {
            text: whole(&checked),
            schema: checked.schema,
            assumptions: checked.assumptions,
            handed: None,
        });
    };

    let asked = places::asked(&checked, schema, others, host);
    let write = || match &asked.answer {
        Some(answer) => backend::sql::columns_of(&backend.render(&asked.checked.plan, &asked.checked.entering), answer),
        None => whole(&asked.checked),
    };
    let numbered = asked.host.numbered.clone();
    let text = backend::numbered_by_the_host(asked.host, write);
    let named = backend::sql::names_said(&text);
    let numbered: Vec<(String, String)> = numbered.into_iter().filter(|(_, name)| named.contains(name)).collect();
    // Where the query answers with places, what it reads is what it names. Where it answers with
    // whole rows, a column can also reach the answer through a `*`.
    let answered: HashSet<String> =
        if asked.columns.is_some() { Default::default() } else { checked.schema.names().into_iter().collect() };
    let read: Vec<(String, Vec<String>)> = checked
        .plan
        .tables()
        .into_iter()
        .map(|table| {
            let held = if table == checked.plan.source { schema } else { others.get(&table).unwrap_or(schema) };
            let mut columns: Vec<String> =
                held.names().into_iter().filter(|name| named.contains(name) || answered.contains(name)).collect();
            // Rows are counted by a column, so a table hands over one at least.
            if columns.is_empty() && !numbered.iter().any(|(t, _)| *t == table) {
                let number = held.columns.iter().find(|(_, kind)| *kind != Type::Text && *kind != Type::Unknown);
                columns.extend(number.or(held.columns.first()).map(|(name, _)| name.clone()));
            }
            (table, columns)
        })
        .collect();
    // Each of these is asked once for every column, so none of them goes through the columns to answer (2026-12-28).
    let reads: HashSet<(&str, &str)> = read.iter().flat_map(|(table, columns)| columns.iter().map(|column| (table.as_str(), column.as_str()))).collect();
    let is_read = |own: &carried::Origin| reads.contains(&(own.table.as_str(), own.column.as_str()));
    let mut keys = keys::keys(&checked, schema, others);
    keys.retain(|key| is_read(&key.origin));
    let given: HashSet<&String> = asked.columns.iter().flatten().filter(|(_, own)| own.is_some()).map(|(column, _)| column).collect();
    // The columns of the answer that are a table's own and that the query holds.
    let held: Vec<carried::Carried> = carried::carried(&checked, schema).into_iter().filter(|(name, _)| !given.contains(name)).collect();
    let holds: HashSet<&carried::Origin> = held.iter().flat_map(|(_, from)| from).collect();
    let mut named_only = places::only_named(&checked, schema, others);
    named_only.retain(|own| is_read(own) && !holds.contains(own));
    let known: HashSet<&carried::Origin> = keys.iter().map(|key| &key.origin).collect();
    let said = held
        .iter()
        .filter_map(|(name, from)| match from.as_slice() {
            [one] if known.contains(one) => Some((name.clone(), one.clone())),
            _ => None,
        })
        .collect();
    Ok(Compiled {
        text,
        schema: checked.schema,
        assumptions: checked.assumptions,
        handed: Some(places::Handed {
            read,
            keys,
            said,
            named: named_only,
            numbered,
            columns: asked.columns,
            order: asked.order,
            sorted: asked.sorted,
        }),
    })
}

/// The columns the table has once the pipeline has run, in order.
///
/// A host asks this when a word of its own could be a column or could be
/// something else, and only the grammar knows which: R reads `limit` in
/// `keep(revenue > limit)` as the value its session holds, unless a step before
/// it made a column of that name.
pub fn columns_after(source: &str, schema: &Schema, others: &check::Tables) -> Result<Vec<String>, Diagnostic> {
    Ok(checked(source, schema, others)?.schema.names())
}

/// The columns of the answer that are a table's own, untouched, and whose they were.
/// See [`carried`].
pub fn carried_through(
    source: &str,
    schema: &Schema,
    others: &check::Tables,
) -> Result<Vec<carried::Carried>, Diagnostic> {
    Ok(carried::carried(&check::check_tables(&read(source, schema, others)?, schema, others)?, schema))
}

/// Where the pipeline reads the clock of a time that its table keeps in a zone of its own: a note for each such column.
/// See [`clock`].
pub fn clocks_read(
    source: &str,
    schema: &Schema,
    others: &check::Tables,
    clocks: &[clock::Clock],
) -> Result<Vec<(Diagnostic, clock::Clock)>, Diagnostic> {
    Ok(clock::read(&check::check_tables(&read(source, schema, others)?, schema, others)?, schema, others, clocks))
}

/// A refusal with the groups that the table came in named in its line. See [`groups`].
pub fn in_its_groups(refusal: Diagnostic, source: &str, groups: &[String]) -> Diagnostic {
    groups::named_in_the_line(refusal, source, groups)
}

/// Where the pipeline passes over the groups that its table came in: a note, with the step that works in them.
/// See [`groups`].
pub fn groups_passed_over(
    source: &str,
    schema: &Schema,
    others: &check::Tables,
    groups: &[String],
) -> Result<Option<Diagnostic>, Diagnostic> {
    let plan = read(source, schema, others)?;
    let checked = check::check_tables(&plan, schema, others)?;
    Ok(groups::passed_over(&plan, &checked, schema, others, groups))
}

/// Read a pipeline and draw what it does to the table, without running it.
///
/// **The only failure here is a sentence that cannot be read at all.** Where the
/// words parse but the pipeline does not check, the drawing is the answer rather
/// than the error: it shows the steps that did check, the columns they leave, and
/// the refusal under the words that stopped it. A person looking at a pipeline
/// that will not run wants to know how far it got, and that is the one question
/// a message on its own cannot answer.
pub fn draw_tables(
    source: &str,
    schema: &Schema,
    others: &check::Tables,
    way: &str,
) -> Result<String, Diagnostic> {
    let plan = read(source, schema, others)?;
    match way {
        "text" => Ok(draw::ladder(&plan, source, schema, others)),
        "svg" => Ok(draw::picture(&plan, source, schema, others)),
        other => {
            let suggestion = diagnostic::nearest(other, draw::ways().to_vec())
                .map(|s| format!(" Did you mean `{s}`?"))
                .unwrap_or_default();
            Err(Diagnostic::of_no_part(format!(
                "there is no way of drawing called `{other}`.{suggestion} There is: {}",
                draw::ways().join(", ")
            )))
        }
    }
}
