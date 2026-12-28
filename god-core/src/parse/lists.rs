//! A list of columns written as another library writes one, and the refusal that has the whole of it in the grammar's words.
//!
//! **Every part of the list goes into the line** (2026-12-27). Each package told the first part it could not
//! read, and the line it gave ran: `pick(-day, -cost)` was told `pick(all_but(day))`, which keeps `cost`,
//! `pick(id, starts_with("q"))` lost `id`, and `by = c(shop, year(day))` lost `shop`. A line that answers
//! another question is worse than none, because nothing says that it does.
//!
//! **A list is read as dplyr's `select` reads it**: one that begins with a column taken away begins with all the
//! others, and one that begins with a column holds that column and what is named after it.
//!
//! A package hands its reader's list on with these marks, and the text form is read the same way:
//!
//! | | |
//! |---|---|
//! | `-[cost]`, `not [cost]`, `-([cost, list])` | taken away |
//! | `([cost, list])` | a list inside the list: R's `c()`, and Python's and Julia's `[ ]` |
//! | `run ([q1, q2, q3])` | R's `q1:q3`, with the columns that stand between the two |
//! | `name starts with "q"` | a question with no `where` around it: dplyr's `starts_with("q")` |
//! | `everything` | dplyr's `everything()` |

use super::*;
use crate::check::{Type, holds_for, written};
use crate::habits;
use crate::spelling::Language;

/// What a part of the list names.
#[derive(Clone)]
enum What {
    Columns(Vec<Name>),
    Asked(Expr),
    Everything,
}

/// How another library wrote a part that the grammar writes another way.
#[derive(Clone, Copy, PartialEq)]
enum Theirs {
    Sign,
    List,
    Run,
    Question,
    Everything,
}

#[derive(Clone)]
struct Part {
    what: What,
    /// Whether it is taken away.
    out: bool,
    theirs: Option<Theirs>,
}

/// What a list written another library's way comes to.
pub(super) enum Listed {
    /// Columns that the step's own message has more to say of, knowing the table.
    Columns { names: Vec<Name>, all_but: bool },
    Refused(Diagnostic),
}

impl Parser<'_> {
    /// `name "k"` behind a list, as tidyr's `names_to = "k"` has it: where the text stands, and the column it means, `[k]`.
    fn a_name_in_quotes(&self, from: usize) -> Option<(Span, String)> {
        let (_, last) = self.step_tokens()?;
        let step = self.tokens.get(from..last)?;
        let at = step.windows(2).position(|pair| matches!((&pair[0].tok, &pair[1].tok), (Tok::Word(w), Tok::Text(t)) if w == "name" && !t.contains(['{', '}'])))?;
        let Tok::Text(text) = &step[at + 1].tok else { return None };
        (!text.is_empty()).then(|| (step[at + 1].span, format!("[{}]", piece(text))))
    }

    /// The columns of a step written another library's way, or `None` where they are the grammar's own, with the parser where it was.
    pub(super) fn listed_elsewhere(&mut self, verb: &str, start: Span) -> Option<Listed> {
        let from = self.at;
        let parts = self.parts();
        let end = self.at;
        self.at = from;
        let parts = parts?;
        let named = |p: &Part| matches!(p.what, What::Columns(_));
        // Two ways of choosing stand side by side in a `pick` alone. A column behind `all_but [a]` was to be in its bracket.
        let one_bracket = parts[0].out && parts[0].theirs.is_none() && parts[1..].iter().all(|p| !p.out && named(p) && p.theirs.is_none());
        let mixed = verb != "pick" && parts.len() > 1 && !one_bracket && parts.iter().any(|p| p.out || !named(p));
        let first = if parts.iter().any(|p| p.out && named(p)) { Theirs::Sign } else { Theirs::Question };
        let theirs = parts.iter().find_map(|p| p.theirs).or(mixed.then_some(first))?;
        let at = self.tokens[from].span.to(self.tokens[end - 1].span);
        let way = way(&parts)?;
        let quoted = self.a_name_in_quotes(end);
        let step = |list: &str| match &quoted {
            Some((there, name)) => self.step_edited(&[(at, list), (*there, name)]),
            None => self.step_with(at, list),
        };

        let (message, whole) = match verb {
            "pick" => {
                let line = step(&listed(&way.choices))?;
                match &way.alone {
                    // `pick(id, -cost)` holds `id` alone in dplyr, and more was meant as often as not.
                    Some(alone) => {
                        let left: Vec<Name> = parts.iter().filter(|p| p.out).flat_map(columns).collect();
                        let kept: Vec<Name> = parts.iter().filter(|p| !p.out).flat_map(columns).collect();
                        let asked = parts.iter().any(|p| p.out && !named(p));
                        let (gone, alone_gone) = match (asked, left.len()) {
                            (true, _) => ("every other column is".to_string(), "only the ones that you took away".to_string()),
                            (false, 1) => (format!("{} is", each(&left)), format!("{} alone", each(&left))),
                            (false, _) => (format!("{} are", each(&left)), format!("{} alone", each(&left))),
                        };
                        (
                            format!(
                                "`pick` keeps the columns that it names and no others, so {gone} left out already: `{}`. To put {} first and leave out {alone_gone}: `{line}`",
                                step(&listed(alone))?,
                                each(&kept),
                            ),
                            true,
                        )
                    }
                    None => (because(theirs, "`pick` names the columns to keep", &way.choices, &line), true),
                }
            }
            "lengthen" => {
                let one = vec![one_way(way)?];
                (because(theirs, "`lengthen` names the columns that become rows", &one, &step(&listed(&one))?), true)
            }
            "drop_missing" | "add_combinations" | "drop_duplicates" if parts.iter().all(|p| named(p) && !p.out) => {
                let names: Vec<Name> = unique(parts.iter().flat_map(columns));
                if verb == "drop_duplicates" {
                    self.at = end;
                    return Some(Listed::Columns { names, all_but: false });
                }
                let one = vec![Choice::Named(names)];
                (because(theirs, "", &one, &step(&listed(&one))?), true)
            }
            "drop_missing" if parts.iter().all(|p| named(p) && p.out) => {
                self.at = end;
                return Some(Listed::Columns { names: unique(parts.iter().flat_map(columns)), all_but: true });
            }
            "drop_missing" => {
                let question = match one_way(way)? {
                    Choice::Where(question) => question,
                    Choice::Named(names) => is_one_of(&names),
                    Choice::AllBut(names) => negated(is_one_of(&names)),
                };
                (super::columns_with_a_value(&written(&question)), true)
            }
            "drop_duplicates" => (
                format!(
                    "`drop_duplicates` compares whole rows. To compare some of the columns, choose them first: `pick {} then drop_duplicates`",
                    listed(way.alone.as_ref().unwrap_or(&way.choices))
                ),
                true,
            ),
            _ => return None,
        };
        let span = if whole { start.to(self.tokens[end - 1].span) } else { at };
        Some(Listed::Refused(Diagnostic::illegal(message, span)))
    }

    /// The refusal for a step that orders or groups its rows by a computed value, `by year([day])`, with the step
    /// that makes it a column in front of the reader's own. `None` where every one of them is a column.
    ///
    /// `what` is `sort` or `by`, and the parser stands behind it.
    pub(super) fn a_column_first(&mut self, what: &str) -> Option<Diagnostic> {
        let from = self.at;
        let mut keys: Vec<(What, bool)> = Vec::new();
        // What the reader calls each of them, `by [month] as month([day])`, which is how R's `by = c(month = month(day))` arrives.
        let mut called: Vec<Option<String>> = Vec::new();
        let mut list = false;
        // `by = -shop` and `by = all_but(shop)`, which `by` has no word for.
        let mut but: Vec<Name> = Vec::new();
        let read = loop {
            let away = what == "by" && (matches!(self.peek(), Some(Tok::Minus)) || self.at_word("not") || self.at_word("all_but"));
            if let (true, Some(Tok::Columns(names))) = (away, self.tokens.get(self.at + 1).map(|t| t.tok.clone())) {
                if self.key_ends(self.at + 2) {
                    but.extend(names);
                    self.at += 2;
                    if !matches!(self.peek(), Some(Tok::Comma)) {
                        break true;
                    }
                    self.at += 1;
                    continue;
                }
            }
            let name = match (self.peek(), self.tokens.get(self.at + 1).map(|t| &t.tok)) {
                (Some(Tok::Columns(names)), Some(Tok::Word(word))) if what == "by" && word == "as" && names.len() == 1 => Some(names[0].text.clone()),
                _ => None,
            };
            self.at += if name.is_some() { 2 } else { 0 };
            let part = match self.peek() {
                Some(Tok::Columns(names)) if name.is_none() && self.key_ends(self.at + 1) => {
                    let names = names.clone();
                    self.at += 1;
                    Some(What::Columns(names))
                }
                // Told where they stand, each with the word for it.
                Some(Tok::Minus) => None,
                Some(Tok::Word(w)) if w.eq_ignore_ascii_case("desc") => None,
                // `sort(id, c(shop, price))`.
                Some(Tok::OpenParen) if matches!(self.tokens.get(self.at + 2).map(|t| &t.tok), Some(Tok::CloseParen)) => {
                    let Some(Tok::Columns(names)) = self.tokens.get(self.at + 1).map(|t| t.tok.clone()) else { break false };
                    list = true;
                    self.at += 3;
                    Some(What::Columns(names))
                }
                _ => self.expression().ok().filter(is_computed).map(What::Asked),
            };
            let Some(part) = part else { break false };
            keys.push((part, self.eat_word("descending")));
            called.push(name);
            if !matches!(self.peek(), Some(Tok::Comma)) {
                break self.key_ends(self.at);
            }
            self.at += 1;
        };
        let end = self.at;
        self.at = from;
        if read && !but.is_empty() {
            let at = self.tokens[from].span.to(self.tokens[end - 1].span);
            return Some(Diagnostic::illegal(
                format!("`by` takes the columns that say which rows go together, one after another, and has no word for every column but {}. Name each one that it goes by", each(&but)),
                at,
            ));
        }
        let computed: Vec<&Expr> = keys.iter().filter_map(|(key, _)| if let What::Asked(value) = key { Some(value) } else { None }).collect();
        if !read || (computed.is_empty() && !list) {
            return None;
        }
        let at = self.tokens[from].span.to(self.tokens[end - 1].span);
        // Each computed value a column of its own, and the list with their names in it.
        let mut made: Vec<String> = Vec::new();
        let mut names: Vec<String> = Vec::new();
        let mut unknown = false;
        let mut week = String::new();
        let mut first: Option<String> = None;
        for ((key, descending), called) in keys.iter().zip(called) {
            let columns: Vec<String> = match key {
                What::Columns(held) => held.iter().map(|n| piece(&n.text)).collect(),
                What::Asked(value) => {
                    let name = called.map_or_else(|| if made.is_empty() { "key".to_string() } else { format!("key_{}", made.len() + 1) }, |name| piece(&name));
                    let theirs = value.clone();
                    let mut value = theirs.clone();
                    if habits::holds_another_librarys(&value) {
                        unknown |= habits::put_in_ours(vec![&mut value], &habits::known_but(&self.made_so_far())).is_none();
                        week = habits::note_on_the_week(&[theirs], std::slice::from_ref(&value));
                    }
                    let value = written(&value);
                    made.push(format!("[{name}] as {value}"));
                    first.get_or_insert(value);
                    vec![name]
                }
                What::Everything => return None,
            };
            names.extend(columns.into_iter().map(|c| if what == "sort" { format!("[{c}]{}", if *descending { " descending" } else { "" }) } else { c }));
        }
        let names = if what == "sort" { names.join(", ") } else { format!("[{}]", names.join(", ")) };
        let line = self.step_with(at, &names)?;
        if made.is_empty() {
            return Some(Diagnostic::illegal(because(Theirs::List, "", &[], &line), at));
        }
        let (line, note) = crate::check::line_in_our_words(line, &habits::known_but(&self.made_so_far()));
        // In the grammar's words where it has them: `.abs([price])` is in no language that a reader writes.
        let value = first.filter(|_| !unknown).or_else(|| computed.first().map(|value| written(value)))?;
        // Another library's function has a line of its own where it stands in an `add`.
        let steps = if unknown { " with an `add`, and name that here".to_string() } else { format!(": `then add {} then {line}`{week}{note}", made.join(", ")) };
        Some(Diagnostic::illegal(format!("`{what}` takes columns, and `{value}` is a computed value. Make it a column first{steps}"), at))
    }

    /// The columns that the sentence has made so far, `[day] as ...`, which may not hold what the table's own of that name does.
    fn made_so_far(&self) -> Vec<String> {
        self.tokens[..self.at]
            .windows(2)
            .filter_map(|two| match (&two[0].tok, &two[1].tok) {
                (Tok::Columns(names), Tok::Word(word)) if word == "as" => Some(names),
                _ => None,
            })
            .flatten()
            .map(|name| name.text.clone())
            .collect()
    }

    /// `rank([price] / [list])`, with the parser after its `(`: the value a column of its own first.
    pub(super) fn rank_of_a_value(&mut self, word: Span, open: usize) -> Option<Diagnostic> {
        let from = self.at;
        let value = self.expression().ok().filter(is_computed);
        let descending = self.eat_word("descending");
        let closed = matches!(self.peek(), Some(Tok::CloseParen));
        self.at = from;
        let mut value = value.filter(|_| closed)?;
        let at = self.call_through(word, open);
        if habits::holds_another_librarys(&value) {
            habits::put_in_ours(vec![&mut value], &habits::known_but(&self.made_so_far()))?;
        }
        let line = self.step_with(at, if descending { "rank([key] descending)" } else { "rank([key])" })?;
        let value = written(&value);
        Some(Diagnostic::illegal(
            format!("`rank` goes by a column, and `{value}` is a computed value. Make it a column first: `then add [key] as {value} then {line}`"),
            at,
        ))
    }

    /// `drop missing` where the grammar has `drop_missing`, with the parser on the first of the two: where they stand,
    /// and the word.
    pub(super) fn two_words_for_one(&self, first: &str, ours: impl Fn(&str) -> bool) -> Option<(Span, String)> {
        let Some(Token { tok: Tok::Word(second), span }) = self.tokens.get(self.at + 1) else { return None };
        let joined = format!("{first}_{second}");
        ours(&joined).then(|| (self.tokens[self.at].span.to(*span), joined))
    }

    /// Whether the token at `at` ends a column to order or to group by.
    fn key_ends(&self, at: usize) -> bool {
        match self.tokens.get(at).map(|t| &t.tok) {
            None | Some(Tok::Comma) => true,
            Some(Tok::Word(w)) => ["then", "descending", "missing", "giving", "with", "by"].contains(&w.as_str()),
            _ => false,
        }
    }

    fn parts(&mut self) -> Option<Vec<Part>> {
        let mut parts = self.part()?;
        while matches!(self.peek(), Some(Tok::Comma)) {
            self.at += 1;
            parts.extend(self.part()?);
        }
        let ends = match self.peek() {
            None | Some(Tok::CloseParen) => true,
            Some(Tok::Word(w)) => ["then", "as", "by", "keep", "keep_all"].contains(&w.as_str()),
            _ => false,
        };
        ends.then_some(parts)
    }

    fn part(&mut self) -> Option<Vec<Part>> {
        let next = self.tokens.get(self.at + 1).map(|t| t.tok.clone());
        let signed = match self.peek() {
            Some(Tok::Minus) => true,
            Some(Tok::Word(w)) if w == "not" => matches!(next, Some(Tok::Columns(_))),
            _ => false,
        };
        if signed {
            self.at += 1;
            let mut inside = self.part()?;
            for part in &mut inside {
                part.out = !part.out;
                part.theirs = Some(Theirs::Sign);
            }
            return Some(inside);
        }
        if self.eat_word("all_but") {
            let inside = self.part()?;
            let theirs = inside.iter().find_map(|p| p.theirs);
            let named = inside.iter().all(|p| matches!(p.what, What::Columns(_)));
            let names = inside.iter().flat_map(columns).collect();
            return named.then(|| vec![Part { what: What::Columns(names), out: true, theirs }]);
        }
        let one = |what: What, theirs: Option<Theirs>| Some(vec![Part { what, out: false, theirs }]);
        if self.eat_word("everything") {
            return one(What::Everything, Some(Theirs::Everything));
        }
        if self.eat_word("where") {
            return one(What::Asked(self.expression().ok()?), None);
        }
        let run = self.at_word("run") && matches!(next, Some(Tok::OpenParen));
        self.at += usize::from(run);
        if let Some(Tok::Columns(names)) = self.peek().cloned() {
            self.at += 1;
            return one(What::Columns(names), None);
        }
        if matches!(self.peek(), Some(Tok::OpenParen)) {
            let from = self.at;
            self.at += 1;
            if let Some(mut inside) = self.parts() {
                if matches!(self.peek(), Some(Tok::CloseParen)) {
                    self.at += 1;
                    if matches!(self.peek(), None | Some(Tok::Comma | Tok::CloseParen)) || matches!(self.peek(), Some(Tok::Word(w)) if w != "and" && w != "or") {
                        for part in &mut inside {
                            part.theirs = part.theirs.or(Some(if run { Theirs::Run } else { Theirs::List }));
                        }
                        return Some(inside);
                    }
                }
            }
            self.at = from;
        }
        let asked = self.expression().ok()?;
        asks_of_columns(&asked).then_some(())?;
        one(What::Asked(asked), Some(Theirs::Question))
    }
}

/// Whether a value is worked out, and so can be made a column first: not a column, a number or a text by itself.
fn is_computed(e: &Expr) -> bool {
    let mut reads = false;
    e.walk(&mut |e| reads |= matches!(e, Expr::Column(_)));
    reads && !matches!(e, Expr::Column(_))
}

/// Whether it asks about the columns, and about no value in them.
fn asks_of_columns(e: &Expr) -> bool {
    let (mut asks, mut reads) = (false, false);
    e.walk(&mut |e| {
        asks |= matches!(e, Expr::ColumnName { .. } | Expr::ColumnKind { .. });
        reads |= matches!(e, Expr::Column(_) | Expr::ColumnValue { .. });
    });
    asks && !reads
}

/// The way a list chooses, in the grammar's own.
struct Way {
    choices: Vec<Choice>,
    /// The columns named by a list that names some and takes away others, which dplyr holds alone.
    alone: Option<Vec<Choice>>,
}

fn way(parts: &[Part]) -> Option<Way> {
    let left = unique(parts.iter().filter(|p| p.out).flat_map(columns));
    let asked_out: Vec<Expr> = parts.iter().filter(|p| p.out).filter_map(question).collect();
    // Each part has its say after the one before it: `select(-starts_with("d"), distance)` puts `distance` back (2026-12-27).
    let taken = |some: &[Part], n: &Name| some.iter().any(|p| p.out && holds(p, n));
    // A question that none of what is taken away answers.
    let without = |mut questions: Vec<Expr>| {
        questions.extend(asked_out.iter().cloned().map(negated));
        if !left.is_empty() {
            questions.push(negated(is_one_of(&left)));
        }
        questions.into_iter().reduce(|a, b| joined(a, Logic::And, b)).map(Choice::Where)
    };
    let the_others = || if asked_out.is_empty() { (!left.is_empty()).then(|| Choice::AllBut(left.clone())) } else { without(Vec::new()) };

    let mut choices: Vec<Choice> = Vec::new();
    let first = &parts[0];
    // `everything(), price` takes nothing away, and `price` was asked for last.
    if matches!(first.what, What::Everything) && left.is_empty() && asked_out.is_empty() {
        let named: Vec<Name> = unique(parts.iter().flat_map(columns));
        let asked: Option<Expr> = parts.iter().filter_map(question).reduce(|a, b| joined(a, Logic::Or, b));
        let choices = match (named.is_empty(), asked) {
            (false, None) => vec![Choice::AllBut(named.clone()), Choice::Named(named)],
            (true, Some(asked)) => vec![Choice::Where(negated(asked.clone())), Choice::Where(asked)],
            _ => return None,
        };
        return Some(Way { choices, alone: None });
    }
    if first.out || matches!(first.what, What::Everything) {
        choices.push(the_others()?);
        // What a later part puts back stands last: `select(-cost, everything())` moves `cost` to the end.
        let mut gone = false;
        for (at, part) in parts.iter().enumerate() {
            gone |= part.out;
            match &part.what {
                _ if part.out || !gone => {}
                What::Everything => {
                    if !left.is_empty() {
                        choices.push(Choice::Named(left.clone()));
                    }
                    choices.extend(asked_out.iter().cloned().map(Choice::Where));
                }
                What::Columns(names) => {
                    let back: Vec<Name> = names.iter().filter(|n| taken(&parts[..at], n)).cloned().collect();
                    if !back.is_empty() {
                        choices.push(Choice::Named(back));
                    }
                }
                What::Asked(question) => choices.push(Choice::Where(question.clone())),
            }
        }
        return Some(Way { choices: side_by_side(choices), alone: None });
    }

    let gone = !left.is_empty() || !asked_out.is_empty();
    let mut named: Vec<Name> = Vec::new();
    let mut asked: Vec<Expr> = Vec::new();
    let mut every = false;
    for (at, part) in parts.iter().enumerate().filter(|(_, p)| !p.out) {
        match &part.what {
            What::Columns(names) => {
                let kept: Vec<Name> = names.iter().filter(|n| !taken(&parts[at + 1..], n)).cloned().collect();
                named.extend(kept.iter().cloned());
                if !kept.is_empty() {
                    choices.push(Choice::Named(kept));
                }
            }
            What::Asked(question) => {
                asked.push(question.clone());
                choices.push(without(vec![question.clone()])?);
            }
            What::Everything => {
                every = true;
                choices.push(match the_others() {
                    Some(others) => others,
                    None if asked.is_empty() => Choice::AllBut(unique(named.iter().cloned())),
                    None => Choice::Where(negated(asked.iter().cloned().reduce(|a, b| joined(a, Logic::Or, b))?)),
                });
            }
        }
    }
    let mut choices = side_by_side(choices);
    if gone && !every && asked.is_empty() {
        let alone = choices.clone();
        choices.push(the_others()?);
        return Some(Way { choices, alone: Some(alone) });
    }
    (!choices.is_empty()).then_some(Way { choices, alone: None })
}

/// The same where a step chooses in one way alone, as `lengthen` does.
fn one_way(way: Way) -> Option<Choice> {
    let mut choices = way.alone.unwrap_or(way.choices);
    if choices.len() == 1 {
        return choices.pop();
    }
    choices
        .into_iter()
        .map(|choice| match choice {
            Choice::Named(names) => Some(is_one_of(&names)),
            Choice::Where(question) => Some(question),
            // Every column but some, and then some of those: none is left out.
            Choice::AllBut(_) => None,
        })
        .collect::<Option<Vec<Expr>>>()?
        .into_iter()
        .reduce(|a, b| joined(a, Logic::Or, b))
        .map(Choice::Where)
}

/// Whether a part of a list holds this column. What a column holds is not known here, and one that is named beside a question about
/// that was meant to be there.
fn holds(part: &Part, name: &Name) -> bool {
    match &part.what {
        What::Columns(names) => names.iter().any(|n| n.text == name.text),
        What::Asked(question) => {
            let kinds = [Type::Number, Type::Text, Type::Truth, Type::Date];
            kinds.into_iter().any(|kind| holds_for(question, &name.text, kind).unwrap_or(false))
        }
        What::Everything => true,
    }
}

fn columns(part: &Part) -> Vec<Name> {
    if let What::Columns(names) = &part.what { names.clone() } else { Vec::new() }
}

fn question(part: &Part) -> Option<Expr> {
    if let What::Asked(question) = &part.what { Some(question.clone()) } else { None }
}

fn unique(names: impl Iterator<Item = Name>) -> Vec<Name> {
    let mut found: Vec<Name> = Vec::new();
    for name in names {
        if !found.iter().any(|n| n.text == name.text) {
            found.push(name);
        }
    }
    found
}

/// Names that stand one after another, in one bracket.
fn side_by_side(choices: Vec<Choice>) -> Vec<Choice> {
    let mut out: Vec<Choice> = Vec::new();
    for choice in choices {
        match (out.last_mut(), choice) {
            (Some(Choice::Named(held)), Choice::Named(more)) => *held = unique(held.iter().cloned().chain(more)),
            (_, choice) => out.push(choice),
        }
    }
    out
}

fn listed(choices: &[Choice]) -> String {
    let bracket = |names: &[Name]| format!("[{}]", names.iter().map(|n| piece(&n.text)).collect::<Vec<_>>().join(", "));
    let each = choices.iter().map(|choice| match choice {
        Choice::Named(names) => bracket(names),
        Choice::AllBut(names) => format!("all_but {}", bracket(names)),
        Choice::Where(question) => format!("where {}", written(question)),
    });
    each.collect::<Vec<_>>().join(", ")
}

/// Columns named in a sentence: `[a]`, or `[a] and [b]`.
fn each(names: &[Name]) -> String {
    let names: Vec<String> = names.iter().map(|n| format!("`[{}]`", piece(&n.text))).collect();
    match names.split_last() {
        Some((last, before)) if !before.is_empty() => format!("{} and {last}", before.join(", ")),
        _ => names.concat(),
    }
}

/// What is said of a list, and the line with all of it.
fn because(theirs: Theirs, names: &str, choices: &[Choice], line: &str) -> String {
    let signs = matches!(theirs, Theirs::Sign) && !names.is_empty();
    match theirs {
        _ if signs && choices.iter().any(|c| matches!(c, Choice::AllBut(_))) => {
            format!("{names}, and god's word for every column but these is `all_but`: `{line}`")
        }
        _ if signs => format!("{names}, and a question in `where` leaves the others out: `{line}`"),
        Theirs::Everything if choices.iter().any(|c| matches!(c, Choice::AllBut(_))) => {
            let last = match choices {
                [Choice::AllBut(_), Choice::Named(names)] => format!(". It puts {} last", each(names)),
                _ => String::new(),
            };
            format!("`everything()` is dplyr's word for all the other columns, and god's is `all_but`: `{line}`{last}")
        }
        Theirs::Question | Theirs::Sign | Theirs::Everything => format!("a question about the columns goes inside `where`: `{line}`"),
        Theirs::Run => {
            format!("the grammar has no way to say \"from this column to that one\". Write each column: `{line}`")
        }
        Theirs::List => match crate::respell::language() {
            Some(Language::R) => format!("the columns go in one after another, with no `c()`: `{line}`"),
            // One kept by a name goes in whole, by the language's own mark, where the verb takes its columns so.
            Some(language) => {
                let verb = line.split(' ').next().filter(|v| matches!(*v, "pick" | "lengthen" | "drop_missing" | "add_combinations" | "sort"));
                let mark = if language == Language::Julia { "names..." } else { "*names" };
                let inside = match choices {
                    [] | [Choice::Named(_)] => Some(mark.to_string()),
                    [Choice::AllBut(_)] => Some(format!("all_but({mark})")),
                    _ => None,
                };
                let kept = verb.zip(inside).map(|(verb, inside)| format!(". A list that you keep as `names` goes in as `{verb}({inside})`")).unwrap_or_default();
                format!("the columns go in one after another and not in a list: `{line}`{kept}")
            }
            None => format!("the columns go in with no parentheses around them: `{line}`"),
        },
    }
}

fn nowhere() -> Span {
    Span::new(0, 0)
}

/// `name is "a"`, or `name is in {"a", "b"}`.
pub(super) fn is_one_of(names: &[Name]) -> Expr {
    let text = |n: &Name| Expr::Text { value: n.text.clone(), span: nowhere() };
    let name = Box::new(Expr::ColumnName { span: nowhere() });
    match names {
        [only] => Expr::Compare { op: Compare::Is, left: name, right: Box::new(text(only)), span: nowhere() },
        _ => Expr::In { left: name, set: names.iter().map(text).collect(), negated: false, span: nowhere() },
    }
}

pub(super) fn negated(e: Expr) -> Expr {
    match e {
        Expr::Not { inner, .. } => *inner,
        Expr::Compare { op: Compare::Is, left, right, span } => Expr::Compare { op: Compare::IsNot, left, right, span },
        Expr::Compare { op: Compare::IsNot, left, right, span } => Expr::Compare { op: Compare::Is, left, right, span },
        Expr::In { left, set, negated, span } => Expr::In { left, set, negated: !negated, span },
        other => Expr::Not { inner: Box::new(other), span: nowhere() },
    }
}

fn joined(a: Expr, op: Logic, b: Expr) -> Expr {
    Expr::Logic { op, left: Box::new(a), right: Box::new(b), span: nowhere() }
}
