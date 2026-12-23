//! A checked pipeline, laid out as a ladder.
//!
//! **The one thing this shows that nothing else does is the table between the
//! steps.** A sentence says what to do; the query says how; neither says what
//! the table holds by the time step four reads it. The checker works that out
//! on every run — it has to, or it could not refuse a column that is not there —
//! and then throws it away. This picks it up.
//!
//! Every band is one step: the words it was written with, and the columns the
//! table has once it has run. A column this step makes is marked, a column it
//! takes away is marked, and a reader can stop on any line and read the table as
//! it stands there.
//!
//! **Where the sentence is wrong the ladder is still drawn**, as far as the
//! checker got, with the refusal under the words that caused it. That is the
//! view worth having and it is not available anywhere else: a query planner has
//! nothing to show for a query that does not plan.

use super::scene::{cells, Ink, RowBuilder, Scene};
use crate::backend::god::step_text;
use crate::check::{self, Schema, Tables};
use crate::diagnostic::Diagnostic;
use crate::plan::{Expr, Plan, Span, Step, Unmatched};

/// The spine.
const RAIL: u16 = 0;
/// Where a step's words start.
const LABEL: u16 = 2;
/// Where a line hanging under a step starts.
const NOTE: u16 = 4;
/// Where the elbow of an arriving table sits.
const ELBOW: u16 = 4;
/// Where that table's name starts.
const TRIBUTARY: u16 = 6;
/// How far right the column strip is allowed to be pushed. A step written out
/// longer than this keeps its strip on the line below rather than shoving every
/// other strip across the page.
///
/// **Every strip starting at one column is what makes the drawing readable
/// downward** — a reader scans the same place on every line to see what the
/// table holds — and the cap is what stops one long `summarize` from buying that
/// alignment with a page of white space.
const LABEL_CAP: u16 = 40;
/// How many columns go on one line before the strip wraps.
///
/// **Wrapping rather than counting** is what lets a wide table be drawn whole:
/// nothing is hidden and the width stops growing with the table.
///
/// **Eight here and five in the picture, and the difference is the medium.** A
/// terminal line is wider than a row of drawn chips, and five wrapped the
/// book's own six-column table, orphaning the one column a reader came to see
/// onto a line of its own. Measured against the corpus rather than picked.
const WRAP: usize = 8;

/// One column, as it is about to be drawn.
///
/// The kind is kept apart from the name rather than written into it, because a
/// picture wants to draw them differently: the name is what a reader is looking
/// for and the kind is what they check once. Set side by side with no gap, the
/// text ladder shows `revenue:number` either way.
pub(crate) struct Chip {
    pub text: String,
    pub kind: Option<String>,
    pub ink: Ink,
}

impl Chip {
    pub(crate) fn plain(text: impl Into<String>, ink: Ink) -> Self {
        Chip { text: text.into(), kind: None, ink }
    }

    pub(crate) fn holding(text: impl Into<String>, kind: crate::check::Type, ink: Ink) -> Self {
        Chip {
            text: text.into(),
            kind: match kind.word() {
                "" => None,
                word => Some(format!(":{word}")),
            },
            ink,
        }
    }
}

/// A pipeline read once, for whoever is going to draw it.
///
/// **The two drawings share this and share nothing else.** What a step makes,
/// what it takes away, which table arrives and what became of the rows are
/// facts about the sentence; where they sit on a page is a layout. Working the
/// facts out twice is how a ladder and a picture start disagreeing about the
/// same pipeline, so they are worked out here and each emitter lays them out
/// its own way.
pub(crate) struct Reading<'a> {
    /// The plan the checker approved, which is not always the one parsed: a
    /// `join` written without a key has one filled in.
    pub plan: Plan,
    pub source: &'a str,
    /// What the table holds before each step, and once more for what the last
    /// one leaves. Empty when nothing checked at all.
    pub states: Vec<Schema>,
    pub assumptions: Vec<Diagnostic>,
    /// The words that were refused and why, where the sentence did not check.
    pub refusal: Option<(Option<Span>, Diagnostic)>,
}

pub(crate) fn read<'a>(
    plan: &Plan,
    source: &'a str,
    schema: &Schema,
    others: &Tables,
) -> Reading<'a> {
    let carry = |checked: check::Checked, refusal| {
        let mut states: Vec<Schema> = checked.entering;
        states.push(checked.schema);
        Reading { plan: checked.plan, source, states, assumptions: checked.assumptions, refusal }
    };

    match check::check_tables(plan, schema, others) {
        Ok(checked) => carry(checked, None),
        Err(refusal) => {
            // **How far did it get?** The step whose words contain the refusal
            // is the one that could not be checked, so everything before it
            // checked cleanly and can be drawn. Running the checker again over
            // that prefix is how those columns are recovered.
            let stop = refused_step(plan, &refusal);
            // **The span is carried, not the index.** The prefix stops short of
            // the step that failed, so an index into it would point past the
            // end, and the words a caret goes under come from the sentence
            // somebody wrote either way.
            let blame = plan.steps.get(stop).map(|s| s.span());
            let prefix = Plan {
                source: plan.source.clone(),
                source_span: plan.source_span,
                steps: plan.steps[..stop].to_vec(),
            };
            match check::check_tables(&prefix, schema, others) {
                Ok(checked) => carry(checked, Some((blame, refusal))),
                // The prefix will not check either, so nothing can be said
                // about the columns. `states` is empty and the drawing says
                // only what was refused.
                Err(_) => Reading {
                    plan: Plan {
                        source: plan.source.clone(),
                        source_span: plan.source_span,
                        steps: Vec::new(),
                    },
                    source,
                    states: Vec::new(),
                    assumptions: Vec::new(),
                    refusal: Some((blame, refusal)),
                },
            }
        }
    }
}

pub fn build(plan: &Plan, source: &str, schema: &Schema, others: &Tables) -> Scene {
    let seen = read(plan, source, schema, others);
    if seen.states.is_empty() {
        let mut scene = Scene::new();
        scene.push(RowBuilder::new(0).at(RAIL).put(&seen.plan.source, Ink::Source).done());
        let (blame, refusal) = seen.refusal.as_ref().expect("nothing checked, so something refused");
        refusal_band(&mut scene, 1, source, *blame, refusal);
        return scene;
    }
    draw(
        &seen.plan,
        seen.source,
        &seen.states[..seen.states.len() - 1],
        &seen.states[seen.states.len() - 1],
        &seen.assumptions,
        others,
        seen.refusal.as_ref().map(|(b, d)| (*b, d)),
    )
}

/// Which step could not be checked.
///
/// The refusal carries the exact characters that caused it, and a step carries
/// the characters it was written with, so the step that owns those characters is
/// the one that failed. Where the refusal names no place — which the checker
/// avoids but the type allows — the blame goes to the first step, because a
/// picture that stops early is honest and one that draws a step that never
/// checked is not.
fn refused_step(plan: &Plan, refusal: &Diagnostic) -> usize {
    let Some(at) = refusal.span else {
        return 0;
    };
    for (i, step) in plan.steps.iter().enumerate() {
        if holds(step.span(), at) {
            return i;
        }
    }
    plan.steps.len()
}

pub(crate) fn holds(outer: Span, inner: Span) -> bool {
    inner.start >= outer.start && inner.start + inner.len <= outer.start + outer.len
}

fn draw(
    plan: &Plan,
    source: &str,
    entering: &[Schema],
    final_schema: &Schema,
    assumptions: &[Diagnostic],
    others: &Tables,
    refused: Option<(Option<Span>, &Diagnostic)>,
) -> Scene {
    // The table as it stands before each step, and once more for what the last
    // step leaves. `states[i]` is what step `i` is handed; `states[i + 1]` is
    // what it hands on.
    let mut states: Vec<&Schema> = entering.iter().collect();
    states.push(final_schema);

    let labels: Vec<String> = plan.steps.iter().map(step_text).collect();

    let mut widest = cells(&plan.source);
    for label in &labels {
        widest = widest.max(LABEL + cells(label));
    }
    let strip_col = (widest + 2).min(LABEL_CAP);

    let mut scene = Scene::new();

    // The table the sentence starts from, at the root of the rail and with
    // nothing marked: nothing has happened to it yet. This is the one band that
    // says what each column holds, because it is the one place a reader has not
    // been told yet.
    let head = RowBuilder::new(0).at(RAIL).put(&plan.source, Ink::Source);
    put_strip(&mut scene, head, strip_col, chips_of(states[0]), 0, " ");

    let last = plan.steps.len().saturating_sub(1);
    for (i, step) in plan.steps.iter().enumerate() {
        let band = i as u16 + 1;
        let is_last = i == last && refused.is_none();
        let rail = if is_last { " " } else { "│" };

        let arrivals = tributaries(step);
        let keys: Vec<String> = arrivals.iter().flat_map(|t| t.keys.clone()).collect();

        let (kept, gone) = chips_between(states[i], states[i + 1], &keys);
        let row = RowBuilder::new(band)
            .at(RAIL)
            .put(if is_last { "└" } else { "├" }, Ink::Rail)
            .at(LABEL)
            .put(&labels[i], Ink::Step);
        put_strip(&mut scene, row, strip_col, kept, band, rail);

        // **A table arriving is drawn, not described.** It hangs under the step
        // that reads it, carrying its own columns, so the ones that cross appear
        // twice — once where they came from and once where they landed — and the
        // key appears in both marked as the thing that matched.
        for arrival in &arrivals {
            let head = RowBuilder::new(band)
                .at(RAIL)
                .put(rail, Ink::Rail)
                .at(ELBOW)
                .put("└", Ink::Rail)
                .at(TRIBUTARY)
                .put(&arrival.other, Ink::Table);
            match others.get(&arrival.other) {
                Some(their) => {
                    put_strip(&mut scene, head, strip_col, chips_from(their, &arrival.keys), band, rail)
                }
                None => scene.push(head.done()),
            }
            scene.push(
                RowBuilder::new(band)
                    .at(RAIL)
                    .put(rail, Ink::Rail)
                    .at(TRIBUTARY)
                    .put(arrival.crossing(others.get(&arrival.other)), Ink::Note)
                    .done(),
            );
        }

        if !gone.is_empty() {
            let row = RowBuilder::new(band).at(RAIL).put(rail, Ink::Rail).at(strip_col);
            put_chips(&mut scene, row, gone, strip_col, band, rail);
        }

        for note in assumptions.iter().filter(|a| a.span == Some(step.span())) {
            scene.push(
                RowBuilder::new(band)
                    .at(RAIL)
                    .put(rail, Ink::Rail)
                    .at(NOTE)
                    .put(&crate::respell::spoken(&note.message), Ink::Note)
                    .done(),
            );
        }

        for (text, ink) in rows_notes(step, &arrivals) {
            scene.push(
                RowBuilder::new(band).at(RAIL).put(rail, Ink::Rail).at(NOTE).put(text, ink).done(),
            );
        }
    }

    if let Some((blame, refusal)) = refused {
        refusal_band(&mut scene, plan.steps.len() as u16 + 1, source, blame, refusal);
    }

    scene
}

/// The step that would not check, drawn with the caret under the words.
///
/// The words come from the sentence itself rather than from the plan, because
/// there is no plan for a step that did not check — and because a caret has to
/// point at what the person actually typed to be worth anything.
fn refusal_band(
    scene: &mut Scene,
    band: u16,
    source: &str,
    step_span: Option<Span>,
    refusal: &Diagnostic,
) {
    scene.push(RowBuilder::new(band).at(RAIL).put("│", Ink::Rail).done());

    let words = step_span.and_then(|s| slice(source, s)).unwrap_or("").trim().to_string();

    scene.push(
        RowBuilder::new(band)
            .at(RAIL)
            .put("╳", Ink::Caret)
            .at(LABEL)
            .put(if words.is_empty() { "this sentence" } else { &words }, Ink::Step)
            .done(),
    );

    // The caret, under the part of those words the refusal named. Both spans are
    // byte offsets into the same string, so the distance between them is a
    // slice, and the width of that slice in cells is where the mark goes.
    if let (Some(step_span), Some(at)) = (step_span, refusal.span) {
        if holds(step_span, at) && at.len > 0 {
            let lead = at.start - step_span.start;
            let raw = slice(source, step_span).unwrap_or("");
            let trimmed = raw.len() - raw.trim_start().len();
            if lead >= trimmed && raw.is_char_boundary(lead) {
                let indent = cells(&raw[trimmed..lead]);
                let width = slice(source, at).map(cells).unwrap_or(1).max(1);
                scene.push(
                    RowBuilder::new(band)
                        .at(LABEL + indent)
                        .put("^".repeat(width as usize), Ink::Caret)
                        .done(),
                );
            }
        }
    }

    scene.push(
        RowBuilder::new(band).at(NOTE).put(&crate::respell::spoken(&refusal.message), Ink::Warn).done(),
    );
}

pub(crate) fn slice(source: &str, span: Span) -> Option<&str> {
    source.get(span.start..span.start + span.len)
}

/// Every column of a table, with nothing marked, and what each one holds.
///
/// **The kind is said where it is news and nowhere else.** On every chip of
/// every band it would double the width of the drawing to repeat something that
/// has not changed since the line above. It belongs on the table you start from,
/// and on a column a step has just made, because those are the two places a
/// reader has not been told.
pub(crate) fn chips_of(schema: &Schema) -> Vec<Chip> {
    schema
        .columns
        .iter()
        .map(|(name, kind)| Chip::holding(name, *kind, Ink::Column))
        .collect()
}

/// The columns of a table that is arriving, with the ones that matched marked.
///
/// **A key is drawn in both strips.** It is on both tables and it arrives once,
/// which is a thing every join does and almost no tool says out loud — pandas
/// hands back two columns with suffixes nobody asked for. Marking it in both
/// places is that rule, drawn.
pub(crate) fn chips_from(their: &Schema, keys: &[String]) -> Vec<Chip> {
    their
        .columns
        .iter()
        .map(|(name, kind)| {
            if keys.iter().any(|k| k == name) {
                Chip::plain(format!("={name}"), Ink::Key)
            } else {
                Chip::holding(name, *kind, Ink::Column)
            }
        })
        .collect()
}

/// What one step did to the table: the columns it hands on, and the ones it
/// does not.
pub(crate) fn chips_between(before: &Schema, after: &Schema, keys: &[String]) -> (Vec<Chip>, Vec<Chip>) {
    let kept = after
        .columns
        .iter()
        .map(|(name, kind)| {
            if before.get(name).is_none() {
                Chip::holding(format!("+{name}"), *kind, Ink::Added)
            } else if keys.iter().any(|k| k == name) {
                Chip::plain(format!("={name}"), Ink::Key)
            } else {
                Chip::plain(name.clone(), Ink::Column)
            }
        })
        .collect();

    let gone = before
        .columns
        .iter()
        .filter(|(name, _)| after.get(name).is_none())
        .map(|(name, _)| Chip::plain(format!("-{name}"), Ink::Dropped))
        .collect();

    (kept, gone)
}

/// Put a strip beside a step, or under it where the step ran long.
///
/// **A label wider than the cap does not push everybody else's strip across the
/// page.** One long `summarize` would otherwise set the column for the whole
/// drawing, and every other band would be mostly blank.
fn put_strip(
    scene: &mut Scene,
    row: RowBuilder,
    strip_col: u16,
    chips: Vec<Chip>,
    band: u16,
    rail: &str,
) {
    if row.end() + 2 > strip_col {
        scene.push(row.done());
        // The rail carries on down the wrapped line. Without it the ladder
        // appears to stop and start again at the next step.
        let next = RowBuilder::new(band).at(RAIL).put(rail, Ink::Rail).at(strip_col);
        put_chips(scene, next, chips, strip_col, band, rail);
    } else {
        put_chips(scene, row.at(strip_col), chips, strip_col, band, rail);
    }
}

/// Lay the columns out, **wrapping rather than counting**.
///
/// A forty-column table used to come out as one line reaching off the page, or,
/// once that was capped, as a dozen names and a tally. Both are worse than the
/// obvious thing: put a few on each line and keep going. Nothing is hidden, the
/// width stops growing, and a reader can still find any column by eye.
///
/// **The same treatment goes to the columns that left**, because a step that
/// takes thirty away should not report that in a different shape from the one
/// that reports what it kept.
fn put_chips(
    scene: &mut Scene,
    mut row: RowBuilder,
    chips: Vec<Chip>,
    strip_col: u16,
    band: u16,
    rail: &str,
) {
    let mut on_this_line = 0usize;
    for chip in chips {
        if on_this_line == WRAP {
            scene.push(row.done());
            row = RowBuilder::new(band).at(RAIL).put(rail, Ink::Rail).at(strip_col);
            on_this_line = 0;
        } else if on_this_line > 0 {
            row = row.gap(2);
        }
        on_this_line += 1;
        row = row.put(chip.text, chip.ink);
        // No gap: the kind sits against the name, so the two cells read as
        // `revenue:number` in text and can be drawn apart in a picture.
        if let Some(kind) = chip.kind {
            row = row.put(kind, Ink::Kind);
        }
    }
    if !row.is_empty() {
        scene.push(row.done());
    }
}

/// Keep a strip readable on a wide table.
///
/// **Truncation never hides a change.** The columns dropped from the picture are
/// always ones this step left alone, so a `+` or a `=` is never the thing that
/// went missing — otherwise the one line a reader came for is the one the cap
/// would take.
/// A second table, arriving partway down the pipeline.
pub(crate) struct Arrival {
    pub other: String,
    /// The keys as they read: `region` where both tables agree, `region is area`
    /// where they do not.
    pub keys: Vec<String>,
    /// **What the *other* table calls each key**, which is a separate field
    /// because the two jobs stopped being the same job on 2026-08-16. `keys` is
    /// for showing and may hold `region is area`; this is for asking which of
    /// the other table's columns are keys, and a match against the display
    /// string would never find `area`. It did not, and the drawing said `area`
    /// crossed over when it is dropped.
    pub theirs: Vec<String>,
    pub kind: Arriving,
}

/// **There are exactly three things a second table can send across, and telling
/// them apart is most of why this drawing is worth having.** A `join` sends
/// columns and can multiply the rows. A `matching` sends nothing at all and can
/// only ever remove rows. `add_rows` sends rows and leaves the columns alone.
///
/// The middle one is the whole point. Confusing a filtering join with an inner
/// join is the most common mistake anybody makes with two tables, and the
/// difference is invisible in every spelling of it: the sentences look alike, and
/// so do the answers, until a key repeats.
pub(crate) enum Arriving {
    Columns(Unmatched),
    Nothing { negated: bool },
    Rows,
}

impl Arrival {
    /// The line under the arriving table, saying what actually crossed.
    pub(crate) fn crossing(&self, their: Option<&Schema>) -> String {
        let on = if self.keys.is_empty() {
            "matched".to_string()
        } else {
            format!("matched on {}", self.keys.join(", "))
        };
        match &self.kind {
            Arriving::Columns(_) => {
                let crossing: Vec<String> = their
                    .map(|s| {
                        s.names()
                            .into_iter()
                            .filter(|n| !self.theirs.iter().any(|k| k == n))
                            .collect()
                    })
                    .unwrap_or_default();
                match crossing.len() {
                    0 => format!("{on} · nothing else crosses"),
                    1 => format!("{on} · {} crosses over", crossing[0]),
                    _ => format!("{on} · {} cross over", crossing.join(", ")),
                }
            }
            Arriving::Nothing { .. } => format!("{on} · no columns cross, only rows go"),
            Arriving::Rows => "the same columns · its rows are added underneath".to_string(),
        }
    }
}

pub(crate) fn tributaries(step: &Step) -> Vec<Arrival> {
    match step {
        Step::Join { other, by, unmatched, .. } => vec![Arrival {
            other: other.text.clone(),
            // Drawn the way it was written, so a pair shows both names.
            // A drawing that said only `customer_id` would hide exactly the
            // fact the reader opened it to check.
            keys: by
                .iter()
                .map(|k| {
                    if k.is_same() {
                        k.this.text.clone()
                    } else {
                        format!("{} is {}", k.this.text, k.other.text)
                    }
                })
                .collect(),
            theirs: by.iter().map(|k| k.other.text.clone()).collect(),
            kind: Arriving::Columns(*unmatched),
        }],
        Step::AddRows { other, .. } => {
            vec![Arrival {
                other: other.text.clone(),
                keys: Vec::new(),
                theirs: Vec::new(),
                kind: Arriving::Rows,
            }]
        }
        Step::Keep { condition, .. } => {
            let mut found = Vec::new();
            find_matching(condition, false, &mut found);
            found
        }
        _ => Vec::new(),
    }
}

/// **A table can be named inside a condition rather than by a step**, which is
/// the one place this is easy to miss: `keep where matching(vip, by [id])` reads
/// a second table without any step mentioning it. Missing one would draw a
/// pipeline with a table quietly absent, which is the worst kind of wrong — it
/// looks complete.
///
/// The grammar allows `matching` to stand alone or under a `not` and nowhere
/// else, so `and` and `or` cannot hold one today. They are walked anyway, so that
/// the day the restriction lifts the drawing does not have to be told.
fn find_matching(e: &Expr, negated: bool, out: &mut Vec<Arrival>) {
    match e {
        Expr::Matching { other, by, .. } => out.push(Arrival {
            other: other.text.clone(),
            // Drawn the way it was written, so a pair shows both names.
            // A drawing that said only `customer_id` would hide exactly the
            // fact the reader opened it to check.
            keys: by
                .iter()
                .map(|k| {
                    if k.is_same() {
                        k.this.text.clone()
                    } else {
                        format!("{} is {}", k.this.text, k.other.text)
                    }
                })
                .collect(),
            theirs: by.iter().map(|k| k.other.text.clone()).collect(),
            kind: Arriving::Nothing { negated },
        }),
        Expr::Not { inner, .. } => find_matching(inner, !negated, out),
        Expr::Logic { left, right, .. } => {
            find_matching(left, negated, out);
            find_matching(right, negated, out);
        }
        _ => {}
    }
}

/// What became of the rows, where a reader could not have guessed.
///
/// **Deliberately quiet.** That `keep` returns fewer rows is not news to anybody,
/// and a note on every band trains the eye to skip all of them. What earns a line
/// is a step whose effect on the rows is not written on its face.
pub(crate) fn rows_notes(step: &Step, arrivals: &[Arrival]) -> Vec<(String, Ink)> {
    let mut said = Vec::new();

    match step {
        Step::Summarize { by, .. } => said.push((
            if by.is_empty() {
                "one row, for the whole table".to_string()
            } else {
                "one row per group".to_string()
            },
            Ink::Note,
        )),
        Step::Take { count, by, last, ties, .. } => said.push((
            {
                let rows = if *count == 1 { "row" } else { "rows" };
                let each = if by.is_empty() { "" } else { " per group" };
                let end = if *last { ", from the far end" } else { "" };
                // `with ties` is asked for to get more than the count, so
                // `at most` was untrue of it.
                if *ties {
                    format!("{count} {rows}{each}{end}, and any that tie with the last")
                } else {
                    format!("at most {count} {rows}{each}{end}")
                }
            },
            Ink::Note,
        )),
        Step::DropDuplicates { .. } => {
            said.push(("one row per distinct combination".to_string(), Ink::Note))
        }
        Step::Lengthen { .. } => {
            said.push(("more rows — one per column stacked".to_string(), Ink::Note))
        }
        // **The second half of this line is the half worth drawing.** That a
        // verb spelled `add_combinations` adds rows is written on its face; that
        // the rows it adds are empty in every other column is the thing a reader
        // finds out from their answer otherwise.
        Step::AddCombinations { .. } => said.push((
            "more rows — one per absent combination, missing everywhere else".to_string(),
            Ink::Note,
        )),
        Step::Widen { .. } => said.push(("fewer rows — one per group".to_string(), Ink::Note)),
        _ => {}
    }

    for arrival in arrivals {
        match &arrival.kind {
            Arriving::Columns(unmatched) => {
                said.push((
                    match unmatched {
                        Unmatched::This => "every row of this table is kept".to_string(),
                        Unmatched::None => "only the rows that matched".to_string(),
                        Unmatched::Both => "every row of both tables is kept".to_string(),
                    },
                    Ink::Note,
                ));
                // **The one thing the grammar cannot promise here.** The checker
                // is handed column names and never sees a row, so whether a key
                // repeats in the other table is not knowable until the query
                // runs. Saying so is better than a picture that implies a count.
                said.push((
                    format!(
                        "rows may multiply — one for each time {} repeats a key",
                        arrival.other
                    ),
                    Ink::Warn,
                ));
            }
            Arriving::Nothing { negated } => said.push((
                format!(
                    "only the rows that {}match {} — never more than it started with",
                    if *negated { "do not " } else { "" },
                    arrival.other
                ),
                Ink::Note,
            )),
            Arriving::Rows => {
                said.push((format!("more rows — however many {} has", arrival.other), Ink::Note))
            }
        }
    }

    said
}
