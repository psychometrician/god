//! A plan written back out as the grammar itself.
//!
//! **This is the backend that checks the other end of the pipe.** Reading text
//! into a plan and writing a plan back into text are inverses, so a pipeline put
//! through both has to come out as the same pipeline. That is a property a test
//! can hold the parser to on any sentence at all, rather than on the handful
//! someone thought to write down — and it fails loudly when the parser quietly
//! drops a clause, which is the failure that is otherwise invisible.
//!
//! It earns its place twice over: a plan that prints as text is a plan that can
//! be saved in a config file, stored in a column, or handed between machines.

use super::Backend;
use crate::check::Schema;
use crate::parse::piece;
use crate::plan::*;

pub struct God;

impl Backend for God {
    fn name(&self) -> &'static str {
        "god"
    }

    fn render(&self, plan: &Plan, _entering: &[Schema]) -> String {
        let mut lines = vec![plan.source.clone()];
        for step in &plan.steps {
            lines.push(format!("  then {}", step_text(step)));
        }
        lines.join("\n")
    }
}

/// One step, in the words it is written with.
///
/// **The ladder drawing labels its bands with this, rather than with a spelling
/// of its own.** Two renderings of the same step is two things to keep in step,
/// and the one that drifts is the one nobody runs the round trip against.
pub(crate) fn step_text(step: &Step) -> String {
    step_written(step, expr)
}

/// [`step_text`] with each value written by `value`, so that a refusal can
/// hand a step back bracketed the way a reader writes it, rather than around
/// every part the way this backend must.
pub(crate) fn step_written(step: &Step, value: fn(&Expr) -> String) -> String {
    let expr = value;
    let assignments = |values: &[Named]| assignments(values, value);
    // **A step is written as it was asked, rules and all** (2026-12-06, and
    // several of them since 2026-12-22). A checked step holds none, because the
    // checker has made one value for each column; a refusal shows the reader's.
    let made = |values: &[Named], across: &[Across]| {
        let mut parts = Vec::new();
        for at in 0..=values.len() {
            for rule in across.iter().filter(|r| r.at == at) {
                let name = rule.name.as_ref().map(|t| format!(" name \"{}\"", t.text)).unwrap_or_default();
                parts.push(format!("where {} as {}{name}", expr(&rule.selector), expr(&rule.value)));
            }
            if let Some(named) = values.get(at) {
                parts.push(assignments(std::slice::from_ref(named)));
            }
        }
        parts.join(", ")
    };
    match step {
        Step::Keep { condition, .. } => format!("keep where {}", expr(condition)),

        Step::Pick { parts, .. } if !parts.is_empty() => {
            let parts: Vec<String> = parts
                .iter()
                .map(|part| match part {
                    Choice::Named(names) => columns(names),
                    Choice::AllBut(names) => format!("all_but {}", columns(names)),
                    Choice::Where(question) => format!("where {}", expr(question)),
                })
                .collect();
            format!("pick {}", parts.join(", "))
        }
        Step::Pick { condition: Some(question), .. } => format!("pick where {}", expr(question)),
        Step::Pick { names, all_but, .. } => format!(
            "pick {}{}",
            if *all_but { "all_but " } else { "" },
            columns(names)
        ),

        Step::Add { values, by, across, .. } => {
            format!("add {}{}", made(values, across), grouping(by))
        }

        Step::Summarize { values, by, across, .. } => {
            format!("summarize {}{}", made(values, across), grouping(by))
        }

        Step::Sort { keys, missing_first, .. } => {
            let written: Vec<String> = keys
                .iter()
                .map(|k| {
                    format!(
                        "[{}]{}",
                        piece(&k.column.text),
                        if k.descending { " descending" } else { "" }
                    )
                })
                .collect();
            // Only the clause that was written comes back. `missing last` is
            // what a bare sort already means, so printing it would put a word
            // in the reader's sentence that they did not write.
            format!(
                "sort {}{}",
                written.join(", "),
                if *missing_first { " missing first" } else { "" }
            )
        }

        Step::Take { count, by, last, ties, .. } => {
            format!(
                "take{} {count}{}{}",
                if *last { "_last" } else { "" },
                grouping(by),
                if *ties { " with ties" } else { "" }
            )
        }

        Step::AddRows { other, .. } => format!("add_rows {}", other.text),

        Step::AddCombinations { names, by, .. } => {
            format!("add_combinations {}{}", columns(names), grouping(by))
        }

        Step::DropDuplicates { .. } => "drop_duplicates".to_string(),

        Step::Rename { rule: Some(rule), .. } => {
            let which = rule.selector.as_ref().map(|q| format!(" where {}", expr(q))).unwrap_or_default();
            format!("rename{which} as {}", expr(&rule.value))
        }
        Step::Rename { values, .. } => format!("rename {}", assignments(values)),

        Step::DropMissing { names, .. } => {
            if names.is_empty() {
                "drop_missing".to_string()
            } else {
                format!("drop_missing {}", columns(names))
            }
        }

        Step::FillMissing { values, .. } => {
            format!("fill_missing {}", assignments(values))
        }

        Step::Lengthen { names, all_but, condition, name, value, .. } => {
            let chosen = match condition {
                Some(c) => format!("where {}", expr(c)),
                None => format!(
                    "{}{}",
                    if *all_but { "all_but " } else { "" },
                    columns(names)
                ),
            };
            // The naming clause is printed only where it says something
            // the default does not, so a sentence that took the defaults
            // comes back out as the sentence that was written.
            let mut said = Vec::new();
            if name.quoted || name.named_parts() != ["name"] {
                said.push(format!("name {}", name.text()));
            }
            if let Some(v) = value {
                said.push(format!("value [{}]", piece(&v.text)));
            }
            if said.is_empty() {
                format!("lengthen {chosen}")
            } else {
                format!("lengthen {chosen} as {}", said.join(", "))
            }
        }

        Step::Widen { name, value, by, missing, giving, .. } => {
            // `by` is always printed, even where the caller left it out,
            // because the checker has settled it by then and what was
            // assumed on someone's behalf is worth their seeing. Same
            // reason `join` prints the key it worked out.
            let mut out = format!("widen name {}, value {}", name.text(), expr(value));
            if !by.is_empty() {
                out.push_str(&format!(" by {}", columns(by)));
            }
            if let Some(filler) = missing {
                out.push_str(&format!(" missing {}", expr(filler)));
            }
            if !giving.is_empty() {
                out.push_str(&format!(" giving {}", columns(giving)));
            }
            out
        }

        Step::Join { other, by, unmatched, .. } => {
            // The key is always printed, even where the caller left it
            // out, because by the time a plan reaches a backend the
            // checker has settled it. Printing the settled sentence is
            // how someone sees what was assumed on their behalf.
            let matched = if by.is_empty() {
                String::new()
            } else {
                format!(" by {}", join_keys(by))
            };
            let survivors = if *unmatched == Unmatched::This {
                String::new()
            } else {
                format!(" unmatched \"{}\"", unmatched.word())
            };
            format!("join {}{matched}{survivors}", other.text)
        }
    }
}

pub(crate) fn columns(names: &[Name]) -> String {
    format!(
        "[{}]",
        names.iter().map(|n| piece(&n.text)).collect::<Vec<_>>().join(", ")
    )
}

/// The keys of a `join` or a `matching`, written the way they were said.
///
/// **A run of same-named keys collapses back into one bracket group**, so
/// `by [region, product]` round-trips as itself rather than as `by [region],
/// [product]`. The two mean the same thing and only one of them is what the
/// caller typed, and this backend's whole job is handing back the sentence.
fn join_keys(keys: &[JoinKey]) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut same: Vec<String> = Vec::new();
    let flush = |same: &mut Vec<String>, parts: &mut Vec<String>| {
        if !same.is_empty() {
            parts.push(format!("[{}]", same.join(", ")));
            same.clear();
        }
    };
    for key in keys {
        if key.is_same() {
            same.push(piece(&key.this.text));
        } else {
            flush(&mut same, &mut parts);
            parts.push(format!("[{}] is [{}]", piece(&key.this.text), piece(&key.other.text)));
        }
    }
    flush(&mut same, &mut parts);
    parts.join(", ")
}

fn assignments(values: &[Named], expr: fn(&Expr) -> String) -> String {
    values
        .iter()
        .map(|v| format!("[{}] as {}", piece(&v.name.text), expr(&v.value)))
        .collect::<Vec<_>>()
        .join(", ")
}

fn grouping(by: &[Name]) -> String {
    if by.is_empty() {
        String::new()
    } else {
        format!(" by {}", columns(by))
    }
}

pub(crate) fn expr(e: &Expr) -> String {
    match e {
        Expr::Column(n) => format!("[{}]", piece(&n.text)),
        Expr::Text { value, .. } => format!("\"{value}\""),
        Expr::Whole { value, .. } => value.to_string(),
        Expr::Decimal { value, .. } => {
            let s = format!("{value}");
            if s.contains('.') {
                s
            } else {
                format!("{s}.0")
            }
        }
        Expr::Truth { value, .. } => if *value { "yes" } else { "no" }.to_string(),
        Expr::Missing { .. } => "missing".to_string(),

        // A number below zero is written the way a reader writes one.
        Expr::Arithmetic { op: Arith::Subtract, left, right, .. }
            if matches!((&**left, &**right), (Expr::Whole { value: 0, .. }, Expr::Whole { value: 1.., .. }))
                || matches!((&**left, &**right), (Expr::Whole { value: 0, .. }, Expr::Decimal { value, .. }) if *value > 0.0) =>
        {
            format!("-{}", expr(right))
        }
        Expr::Arithmetic { op, left, right, .. } => {
            format!("({} {} {})", expr(left), op, expr(right))
        }
        Expr::Compare { op, left, right, .. } => {
            let word = match op {
                Compare::Is => "is",
                Compare::IsNot => "is not",
                Compare::Less => "<",
                Compare::LessOrEqual => "<=",
                Compare::Greater => ">",
                Compare::GreaterOrEqual => ">=",
            };
            format!("({} {word} {})", expr(left), expr(right))
        }
        Expr::Logic { op, left, right, .. } => {
            let word = match op {
                Logic::And => "and",
                Logic::Or => "or",
            };
            format!("({} {word} {})", expr(left), expr(right))
        }
        Expr::Not { inner, .. } => format!("(not {})", expr(inner)),
        Expr::In { left, set, negated, .. } => format!(
            "({} is {}in {{{}}})",
            expr(left),
            if *negated { "not " } else { "" },
            set.iter().map(expr).collect::<Vec<_>>().join(", ")
        ),
        Expr::IsMissing { inner, negated, .. } => format!(
            "({} is {}missing)",
            expr(inner),
            if *negated { "not " } else { "" }
        ),
        Expr::TextTest { op, left, value, .. } => {
            format!("({} {} {})", expr(left), op.words(), expr(value))
        }
        Expr::When { arms, otherwise, .. } => {
            let mut parts: Vec<String> = arms
                .iter()
                .flat_map(|(test, value)| [argument(test), argument(value)])
                .collect();
            if let Some(fallback) = otherwise {
                parts.push(format!("otherwise {}", argument(fallback)));
            }
            format!("when({})", parts.join(", "))
        }
        Expr::ColumnName { .. } => "name".to_string(),
        Expr::ColumnValue { .. } => "value".to_string(),
        Expr::ColumnKind { .. } => "kind".to_string(),
        Expr::Window { kind, key, .. } => match key {
            Some(k) => format!(
                "{}([{}]{})",
                kind.word(),
                piece(&k.column.text),
                if k.descending { " descending" } else { "" }
            ),
            None => format!("{}()", kind.word()),
        },
        // An argument given by its name, to a function that the grammar does not have.
        Expr::Call { name, args, .. } if name.starts_with(crate::habits::GIVEN_BY_NAME) && args.len() == 1 => {
            format!("{} = {}", name.trim_start_matches(crate::habits::GIVEN_BY_NAME), argument(&args[0]))
        }
        Expr::Call { name, args, .. } => {
            format!("{name}({})", args.iter().map(argument).collect::<Vec<_>>().join(", "))
        }
        Expr::Lookup { subject, pairs, otherwise, .. } => {
            let mut parts = vec![argument(subject)];
            for (from, to) in pairs {
                parts.push(argument(from));
                parts.push(argument(to));
            }
            format!("look_up({}, otherwise {})", parts.join(", "), argument(otherwise))
        }
        Expr::AcrossRow { agg, selector, value, .. } => {
            let read = value.as_deref().map(|v| format!(" as {}", argument(v))).unwrap_or_default();
            format!("{agg}(where {}{read})", argument(selector))
        }
        Expr::Rolling { agg, args, count, .. } => format!(
            "rolling({agg}({}), {})",
            args.iter().map(argument).collect::<Vec<_>>().join(", "),
            argument(count)
        ),
        // The key is always printed, even where the caller left it out, because
        // by the time a plan reaches a backend the checker has settled it.
        // Printing the settled sentence is how someone sees what was assumed on
        // their behalf, which is the same reason `join` prints its own.
        Expr::Matching { other, by, .. } => {
            if by.is_empty() {
                format!("matching({})", other.text)
            } else {
                format!("matching({}, by {})", other.text, join_keys(by))
            }
        }

        // **Printed back as it was written**, which is what this backend is
        // for. A checked plan has none of these left — the checker expands one
        // into ordinary conditions — so this is reached only when drawing a
        // sentence that did not check, and that is exactly the reader who needs
        // to see their own words rather than a rewrite of them.
        Expr::Quantified { every, selector, test, .. } => format!(
            "{} {} as {}",
            if *every { "every" } else { "any" },
            expr(selector),
            expr(test)
        ),
    }
}

/// An expression in an argument's place, between a function's own
/// parentheses or a comma, which need no pair of its own around it:
/// `round_below([revenue] / 7)`, not `round_below(([revenue] / 7))`. Both
/// bindings write an argument so (2026-12-06), and this is the same sentence.
/// Inside it, every part keeps its pair.
fn argument(e: &Expr) -> String {
    let written = expr(e);
    match e {
        Expr::Arithmetic { .. }
        | Expr::Compare { .. }
        | Expr::Logic { .. }
        | Expr::Not { .. }
        | Expr::In { .. }
        | Expr::IsMissing { .. }
        | Expr::TextTest { .. } if written.starts_with('(') => written[1..written.len() - 1].to_string(),
        _ => written,
    }
}
