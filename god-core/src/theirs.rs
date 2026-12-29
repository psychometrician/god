//! A step that begins with another library's verb, told in one refusal.
//!
//! `filter where [price] > mean([price])` was told that the grammar's word is `keep`. Its reader wrote `keep`, and was told of
//! `mean`, and then that a `keep` decides one row at a time. So the step is read with the grammar's verb in front and tried, as the
//! line of any refusal is. What is wrong in it stands behind the word, and where nothing is, the step itself does (2026-12-27).

use crate::check::{self, Schema, Tables};
use crate::diagnostic::Diagnostic;
use crate::plan::{Choice, Expr, Name, Plan, Step, Unmatched};
use crate::{habits, parse};

/// The plan with the reader's step in the grammar's words, for a sentence whose last step begins with a verb that is another's.
pub(crate) struct Mended {
    /// The verb that stood there.
    word: String,
    pub(crate) plan: Plan,
    /// How many of the plan's last steps are the reader's one.
    own: usize,
    /// All the columns of a `transmute`, in the order that they were written.
    all: Option<String>,
    /// What is told of the word, without the line where the refusal had one already.
    refusal: Diagnostic,
    /// The same where something else is said behind it. `To leave columns out` is no sentence alone.
    aside: Diagnostic,
    /// The refusal as it is where these steps do not run. The parser had a line for one step of several, and these are all of them.
    otherwise: Option<Diagnostic>,
}

/// The sentence with that step in the grammar's words: with the grammar's verb in front of what they wrote where one verb does it,
/// and the steps that the refusal has where several do.
///
/// `None` where the refusal is about something else, and where nothing stands behind the verb. Where the step cannot be read either
/// way, the refusal has that too.
pub(crate) fn read(source: &str, refusal: &Diagnostic) -> Result<Option<Mended>, Diagnostic> {
    let Some((word, at)) = refusal.message.strip_prefix('`').and_then(|m| m.split_once("` is not one of the verbs. ")).zip(refusal.span) else {
        return Ok(None);
    };
    let word = word.0.to_string();
    let mut refusal = refusal.clone();
    let mut aside = refusal.clone();
    // `transmute(id, x = price * 2)` keeps the first column as it is, and an `add` has to say what a column is.
    let (made, all) = Some(()).filter(|()| word == "transmute").and_then(|()| parse::kept_and_made(source, at)).unzip();
    let step = match habits::verb_for(&word) {
        Some(verb) => made.or_else(|| parse::step_from(source, at, verb)),
        None => {
            let message = refusal.message.clone();
            let line = message.strip_suffix('`').and_then(|m| m.rsplit_once(": `"));
            // One that was written for any table holds none of the reader's own words.
            let any = ["[group]", "[column]", "[when]", "other_table"];
            let line = line.filter(|(_, line)| !any.iter().any(|any| line.contains(any) && !source.contains(any)));
            refusal.message = line.map_or(message.clone(), |(head, _)| head.to_string());
            if let Some((_, line)) = line.filter(|(head, _)| head.contains(". To ") && !head.contains(", use `")) {
                let words = ["latest", "matching", "all_but"];
                let used = words.into_iter().find(|word| line.contains(word)).or_else(|| line.split(' ').next()).unwrap_or(line);
                aside.message = format!("{}, use `{used}`", refusal.message);
            } else {
                aside.message = refusal.message.clone();
            }
            line.map(|(_, line)| line.to_string())
        }
    };
    let Some(step) = step else { return Ok(None) };
    let sentence = |step: &str| format!("{}{step}", &source[..at.start]);
    let own = |step: &str| check::steps_in(step).map_or(1, |steps| steps.len());
    let next = match parse::parse(&sentence(&step)) {
        Ok(plan) => return Ok(Some(Mended { word, plan, own: own(&step), all, refusal, aside, otherwise: None })),
        Err(next) => next,
    };
    let told = behind(&aside, &next.message);
    let followed = || {
        let (head, line) = told.message.strip_suffix('`')?.rsplit_once(": `then ")?;
        let step = format!("{line} {}", parse::steps_behind(&sentence(&step), next.span?)?);
        let plan = parse::parse(&sentence(&step)).ok()?;
        let refusal = Diagnostic { message: head.to_string(), ..told.clone() };
        Some(Mended { word: word.clone(), plan, own: own(&step), all: all.clone(), aside: refusal.clone(), refusal, otherwise: Some(told.clone()) })
    };
    followed().map(Some).ok_or(told.clone())
}

/// The refusal with the reader's own step in the grammar's words, where that runs, or with what is wrong in it.
///
/// **No line is shown that was not tried.** `count [price] > 3` was told to count the rows of each `price`.
pub(crate) fn told(source: &str, refusal: Diagnostic, input: &Schema, others: &Tables) -> Diagnostic {
    let Mended { word, plan, own, all, refusal, aside, otherwise } = match read(source, &refusal) {
        Ok(Some(mended)) => mended,
        Ok(None) => return refusal,
        Err(told) => return told,
    };
    let (before, theirs) = plan.steps.split_at(plan.steps.len().saturating_sub(own));
    let runs = |line: &String| {
        let steps = check::steps_in(line).map(|steps| before.iter().cloned().chain(steps).collect());
        steps.is_some_and(|steps| check::check_tables(&Plan { steps, ..plan.clone() }, input, others).is_ok())
    };
    // The steps in the reader's place, where they do what theirs does.
    let same = |steps: &[Step]| {
        let line = match steps {
            [step] if own == 1 => {
                // Each value of a `mutate` reads the ones in front of it, and an `add` reads the table as it arrives.
                let parted = matches!(word.as_str(), "mutate" | "transmute").then(|| {
                    let steps = before.iter().chain([step]).cloned().collect();
                    check::one_after_another_step(&Plan { steps, ..plan.clone() }, input, others)
                });
                doing_the_same(&word, step, parted.flatten(), all.as_deref())
            }
            _ => Some(steps.iter().map(check::said).collect::<Vec<_>>().join(" then ")),
        };
        line.filter(runs)
    };
    // The rows that a `filter` of theirs keeps and the line would not: the ones with no value where a `not` asks about it.
    let with_theirs = |steps: &[Step]| {
        let mut said = String::new();
        let kept = steps
            .iter()
            .map(|step| match step {
                Step::Keep { condition, span } => match habits::with_the_rows_theirs_keeps(&word, condition) {
                    Some((condition, note)) => {
                        said = note;
                        Step::Keep { condition, span: *span }
                    }
                    None => step.clone(),
                },
                // A new column of yes and no, and a value that hangs on a question.
                Step::Add { values, .. } => match habits::with_the_answers_theirs_has(values) {
                    Some((values, note)) => {
                        said.push_str(&note);
                        let mut step = step.clone();
                        if let Step::Add { values: held, .. } = &mut step {
                            *held = values;
                        }
                        step
                    }
                    None => step.clone(),
                },
                _ => step.clone(),
            })
            .collect::<Vec<_>>();
        (kept, said)
    };
    let next = match check::check_tables(&plan, input, others) {
        Ok(_) => {
            let lead = if otherwise.is_some() { "then " } else { "" };
            let (steps, holes) = with_theirs(theirs);
            if let Some(line) = same(&steps) {
                return Diagnostic { message: format!("{}: `{lead}{line}`{holes}", refusal.message), ..refusal };
            }
            // A column that a `transmute` keeps can be one that is not there.
            let kept = all.and_then(|all| check::steps_in(&format!("pick {all}"))).map(|pick| Plan { steps: [plan.steps.clone(), pick].concat(), ..plan.clone() });
            return match kept.map(|plan| check::check_tables(&plan, input, others)) {
                Some(Err(next)) => behind(&aside, &next.message),
                _ => refusal,
            };
        }
        Err(next) => next,
    };
    if let Some(told) = otherwise {
        return told;
    }
    // A step before this one is wrong as well, and is told once the verb is right.
    let starts = |step: &Step| next.span.map_or(true, |at| step.span().start <= at.start);
    let Some(place) = theirs.iter().rposition(starts) else { return refusal };
    // The refusal has a line for the one step that is wrong, and the rest of theirs stands round it.
    let whole = check::line_of(&next, &theirs[place]).and_then(|line| {
        let (steps, holes) = with_theirs(&[&theirs[..place], &line.steps, &theirs[place + 1..]].concat());
        Some((same(&steps)?, line, holes))
    });
    let text = match whole {
        Some((whole, line, holes)) if line.is_a_value => {
            // What the value's own line says already is not said twice.
            let holes = if next.message.contains(holes.as_str()) { String::new() } else { holes };
            format!("{}. The whole of it: `{whole}`{holes}", next.message)
        }
        Some((whole, line, _)) => {
            let lead = if line.text.starts_with("then ") { "then " } else { "" };
            next.message.replacen(&format!("`{}`", line.text), &format!("`{lead}{whole}`"), 1)
        }
        None => next.message,
    };
    behind(&aside, &text)
}

/// The refusal, and a second thing to say behind it. `god` keeps its small letter.
fn behind(refusal: &Diagnostic, text: &str) -> Diagnostic {
    let mut letters = text.chars();
    let first: String = match letters.next() {
        Some(letter) if text.starts_with("god ") => letter.to_string(),
        Some(letter) => letter.to_uppercase().collect(),
        None => String::new(),
    };
    Diagnostic { message: format!("{}. {first}{}", refusal.message, letters.as_str()), ..refusal.clone() }
}

/// The step that does what theirs does, where `step` is what they wrote with the grammar's verb in front. `None` where no one line
/// does, and [`habits::told_a_verb`] says what is different.
///
/// **A line that runs and answers something else is worse than no line.** `inner_join(vip, by = customer)` keeps the rows with a
/// partner alone, and `join(vip, by = customer)` keeps every row.
///
/// `parted` is the step as several of them, for a `mutate` in which a value reads another that it makes.
fn doing_the_same(word: &str, step: &Step, parted: Option<String>, all: Option<&str>) -> Option<String> {
    let line = parted.unwrap_or_else(|| check::said(step));
    let bracket = |names: &[Name]| format!("[{}]", names.iter().map(|n| parse::piece(&n.text)).collect::<Vec<_>>().join(", "));
    match (word, step) {
        ("inner_join" | "innerjoin" | "merge", Step::Join { unmatched: Unmatched::This, .. }) => Some(line + " unmatched \"none\""),
        ("full_join" | "outer_join" | "outerjoin", Step::Join { unmatched: Unmatched::This, .. }) => Some(line + " unmatched \"both\""),
        ("transmute", Step::Add { values, across, .. }) => {
            let names: Vec<Name> = values.iter().map(|value| value.name.clone()).collect();
            across.is_empty().then(|| format!("{line} then pick {}", all.map_or_else(|| bracket(&names), str::to_string)))
        }
        ("relocate", Step::Pick { names, all_but: false, condition: None, parts, .. }) if parts.is_empty() => {
            Some(format!("{line}, all_but {}", bracket(names)))
        }
        // `relocate(starts_with("q"))` was told a `pick` of those columns alone (2026-12-27). Each column is taken once, by the first
        // part that names it, so the columns behind them are the ones that the question does not choose.
        ("relocate", Step::Pick { all_but: false, condition, parts, span, .. }) => {
            let questions = parts.iter().filter_map(|part| if let Choice::Where(asked) = part { Some(asked) } else { None }).chain(condition);
            let [asked] = questions.collect::<Vec<_>>()[..] else { return None };
            let rest = Expr::Not { inner: Box::new(asked.clone()), span: *span };
            let rest = Step::Pick { names: Vec::new(), all_but: false, condition: Some(rest), parts: Vec::new(), span: *span };
            Some(format!("{line}, {}", check::said(&rest).strip_prefix("pick ")?))
        }
        ("relocate" | "right_join" | "rightjoin" | "union" | "expand" | "crossing", _) => None,
        _ => Some(line),
    }
}
