//! **A choice of columns that stands in a place of the reader's own** (2026-12-27).
//!
//! One `where` chooses columns for `pick`, `add`, `summarize`, `keep`, `rename` and `lengthen`, and what is made of each column
//! stands inside it. A reader who has met `summarize where kind is "number" as average(value)` tries the same words in another order,
//! and was told of the first sign that was wrong: a parenthesis that was never closed, a new column with no name, no column `value`.
//!
//! | what they wrote | what it is |
//! |---|---|
//! | `summarize average(where Q)`, `add round_to(where Q, 1)`, `add (where Q) * 2` | `where Q as average(value)` |
//! | `summarize where Q as average` | the same |
//! | `where [q1, q2] as V`, `summarize average([q1], [q2])` | `where name is in {"q1", "q2"} as V` |
//! | `keep where any(where Q as T)`, `any(where Q) > 3`, `any([q1, q2] > 3)`, `(where Q) > 3` | `any Q as T` |
//! | `rename upper(where Q)`, `rename where Q, upper(name)` | `rename where Q as upper(name)` |
//!
//! **The step is read more loosely than the parser reads one**, put right, and tried. Where nothing of this kind stands in it, or
//! the line would be refused in turn, the refusal stays as it was.

use super::*;
use crate::check::{written, Schema, Type};
use crate::habits;

/// A `where` that stands for a value, with its question and what is made of each column.
const CHOSEN: &str = " where";
/// Several columns in one bracket, where one value belongs.
const SEVERAL: &str = " several";
/// `all_but [a, b]`, which a `pick` takes and a `where` does not.
const BUT: &str = " all_but";
/// `any Q as T`, as the grammar writes it. `any(Q, T)` is a call of `any`.
const ANY: &str = " any";
const EVERY: &str = " every";

/// A step put right, and why it was not.
pub(crate) struct Chosen {
    pub(crate) why: String,
    pub(crate) line: String,
}

/// The step that holds `at`, and what stands in front of it. `None` where `at` is in no step.
pub(crate) fn step_at(source: &str, at: Span) -> Option<(&str, &str)> {
    let tokens = lex(source).ok()?;
    let flows: Vec<Span> = tokens.iter().filter(|t| matches!(&t.tok, Tok::Word(w) if w == FLOW_WORD)).map(|t| t.span).collect();
    let from = flows.iter().rfind(|then| then.start <= at.start)?;
    let to = flows.iter().find(|then| then.start > at.start).map_or(source.len(), |then| then.start);
    Some((source.get(..from.start)?.trim_end(), source.get(from.start + from.len..to)?.trim()))
}

/// The step put right, where it chooses columns in a place of the reader's own. `schema` is the table at that step.
pub(crate) fn read(step: &str, schema: &Schema) -> Option<Chosen> {
    let tokens = lex(step).ok()?;
    let Some(Tok::Word(verb)) = tokens.first().map(|t| t.tok.clone()) else { return None };
    let mut loose = Parser { tokens, at: 1, source: step, loose: true, unfinished: false };
    let (why, line) = match verb.as_str() {
        "add" | "summarize" => loose.made_of_each(&verb, schema)?,
        "keep" => loose.asked_of_each(schema)?,
        "rename" => loose.named_from_each(schema)?,
        "pick" | "lengthen" | "drop_missing" => loose.chosen_by_name(schema)?,
        _ => return None,
    };
    Some(Chosen { why, line })
}

/// What is said of each kind.
const INSIDE: &str = "what to make of each column belongs to the `where` that chooses them, with `value` for what the column holds";
const NEW_NAME: &str = "the new name goes inside the `where` that chooses the columns, with `name` for the old one";
/// Several names, by the word that the reader's language has for them.
fn by_name() -> String {
    let word = if crate::respell::language().is_some() { "is_in" } else { "is in" };
    format!("columns are chosen by a question about their `name` or `kind`, and `{word}` takes several names")
}
const NO_WHERE: &str = "columns that you name need no `where`";
const NO_FUNCTION: &str = "a rule needs no function of its own, as `value` is what each column holds";
const QUESTION_ALONE: &str = "the question stands alone here, with no `where` around it";
const BY_A_QUESTION: &str = "columns are chosen by a question about their `name` or `kind`";
const NOT_ALL_BUT: &str = "`all_but` names columns in a `pick`, and a `where` asks about each column's `name`";

fn each_row() -> String {
    let word = crate::check::quantifier_word;
    format!("a question about several columns of a row begins with `{}`, or with `{}` where each of them has to answer yes", word(false), word(true))
}

fn looks_in(word: &str) -> String {
    format!("`{word}` takes what it looks in first, and here that is the column's `name`")
}

/// One value of a step: `[name] as value`, or a value with no name, and the `name "..."` behind a `where`.
struct Item {
    name: Option<String>,
    value: Expr,
    called: String,
    /// As the reader wrote it.
    text: String,
}

impl Parser<'_> {
    /// What the looser grammar reads where one value belongs, and the parser refuses.
    pub(super) fn loosely(&mut self) -> Option<Result<Expr, Diagnostic>> {
        let span = self.peek_span();
        match self.peek()?.clone() {
            Tok::Columns(names) if names.len() != 1 => {
                self.at += 1;
                Some(Ok(Expr::Call { name: SEVERAL.to_string(), args: names.into_iter().map(Expr::Column).collect(), span }))
            }
            Tok::Word(word) if word == "where" => Some(self.a_choice(CHOSEN, CHOSEN)),
            Tok::Word(word) if word == "all_but" => {
                let Some(Tok::Columns(names)) = self.tokens.get(self.at + 1).map(|t| t.tok.clone()) else { return None };
                self.at += 2;
                Some(Ok(Expr::Call { name: BUT.to_string(), args: names.into_iter().map(Expr::Column).collect(), span }))
            }
            Tok::Word(word) if word == "any" => Some(self.a_choice(ANY, "any")),
            Tok::Word(word) if word == "every" => Some(self.a_choice(EVERY, "every")),
            // `where kind is "number" as average`, or `as mean`: the word with nothing behind it.
            Tok::Word(word) if !vocabulary::GRAMMAR_WORDS.contains(&word.as_str()) && self.ends_a_value() => {
                self.at += 1;
                Some(Ok(of_each_value(&word, span)))
            }
            _ => None,
        }
    }

    /// Whether the value ends with the word that comes next.
    fn ends_a_value(&self) -> bool {
        match self.tokens.get(self.at + 1).map(|t| &t.tok) {
            None | Some(Tok::Comma | Tok::CloseParen) => true,
            Some(Tok::Word(word)) => word == "by" || word == "name",
            _ => false,
        }
    }

    /// `where Q as V`, `where Q`, and `where(Q, V)` as a call. `called` is the name of the call.
    fn a_choice(&mut self, said: &str, called: &str) -> Result<Expr, Diagnostic> {
        let from = self.peek_span();
        self.at += 1;
        let as_a_call = matches!(self.peek(), Some(Tok::OpenParen)) && {
            let mut depth = 0usize;
            let mut end = None;
            for (at, t) in self.tokens.iter().enumerate().skip(self.at) {
                match t.tok {
                    Tok::OpenParen => depth += 1,
                    Tok::CloseParen => {
                        depth -= 1;
                        if depth == 0 {
                            end = Some(at);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            // `any (name is in {"a", "b"}) as value > 3` has a group in front of its `as`.
            end.is_some_and(|end| !matches!(self.tokens.get(end + 1).map(|t| &t.tok), Some(Tok::Word(w)) if w == "as"))
        };
        let mut args = Vec::new();
        let name = if as_a_call {
            self.at += 1;
            loop {
                args.push(self.expression()?);
                if !matches!(self.peek(), Some(Tok::Comma)) {
                    break;
                }
                self.at += 1;
            }
            if !matches!(self.peek(), Some(Tok::CloseParen)) {
                return Err(Diagnostic::illegal("", self.peek_span()));
            }
            self.at += 1;
            called
        } else {
            args.push(self.expression()?);
            if self.eat_word("as") {
                args.push(self.expression()?);
            }
            said
        };
        Ok(Expr::Call { name: name.to_string(), args, span: from.to(self.tokens[self.at - 1].span) })
    }

    /// The values of the step up to its `by`, and the rest of it.
    fn items(&mut self) -> Option<(Vec<Item>, String)> {
        let mut items = Vec::new();
        loop {
            let from = self.peek_span();
            let named = match (self.peek(), self.tokens.get(self.at + 1).map(|t| &t.tok)) {
                (Some(Tok::Columns(names)), Some(Tok::Word(w))) if names.len() == 1 && w == "as" => Some(piece(&names[0].text)),
                _ => None,
            };
            self.at += if named.is_some() { 2 } else { 0 };
            let value = self.expression().ok()?;
            let mut called = String::new();
            if let (true, Some(Tok::Text(template))) = (self.at_word("name"), self.tokens.get(self.at + 1).map(|t| &t.tok)) {
                called = format!(" name \"{template}\"");
                self.at += 2;
            }
            let to = self.tokens.get(self.at.checked_sub(1)?)?.span;
            items.push(Item { name: named, value, called, text: self.source.get(from.start..to.start + to.len)?.to_string() });
            if !matches!(self.peek(), Some(Tok::Comma)) {
                break;
            }
            self.at += 1;
        }
        let rest = match self.tokens.get(self.at) {
            None => String::new(),
            Some(t) if matches!(&t.tok, Tok::Word(w) if w == "by") => format!(" {}", self.source.get(t.span.start..)?),
            Some(_) => return None,
        };
        Some((items, rest))
    }

    /// `summarize average(where Q)`, `add (where Q) * 2`, `summarize where Q as average`.
    fn made_of_each(&mut self, verb: &str, schema: &Schema) -> Option<(String, String)> {
        let (mut items, mut rest) = self.items()?;
        let mut why: Option<String> = None;
        let mut say = |reason: String| {
            why.get_or_insert(reason);
        };
        // **`group = c(vet, kind)` is the groups, and no column** (2026-12-28). It was told a `where` that makes the same of each, which runs
        // and gives the largest of the whole table on every row.
        if let Some((called, groups, at)) = groups_by_another_word(&items, schema).filter(|_| rest.is_empty()) {
            items.remove(at);
            rest = format!(" by [{}]", groups.join(", "));
            say(format!("`[{called}]` names a new column here, and one value belongs in it. The groups go in `by`"));
        }
        let mut out = Vec::new();
        let mut items = items.iter().peekable();
        while let Some(item) = items.next() {
            let own = |e: &Expr| in_its_words(e, schema);
            match (&item.name, &item.value) {
                (None, Expr::Call { name, args, .. }) if name == CHOSEN => {
                    let (asked, wrong) = question(args.first()?, schema)?;
                    let mut called = item.called.clone();
                    let rule = match args.get(1) {
                        Some(rule) => own(rule),
                        // `where Q, average(value)`: what is made stands beside it, and `total(price)` there is a column of its own.
                        None => {
                            let rule = items.next().filter(|next| next.name.is_none() && makes_of_each(&own(&next.value), schema))?;
                            called = format!("{called}{}", rule.called);
                            say(INSIDE.to_string());
                            own(&rule.value)
                        }
                    };
                    wrong.map(&mut say);
                    let (rule, needless) = without_a_function(rule);
                    needless.map(&mut say);
                    // `[average]`, a function with no parentheses, which R writes as a column.
                    let rule = match rule {
                        Expr::Column(word) if schema.get(&word.text).is_none() => of_each_value(&word.text, word.span),
                        other => other,
                    };
                    let rule = if habits::holds_theirs(&rule) { habits::in_words_of_ours(&rule, schema)?.0 } else { rule };
                    let mut of_each = false;
                    rule.walk(&mut |e| of_each |= matches!(e, Expr::ColumnValue { .. }));
                    if of_each && !item.text.contains("value") {
                        say(INSIDE.to_string());
                    }
                    out.push(format!("where {} as {}{called}", tight(&asked)?, tight(&rule)?));
                }
                (None, value) => {
                    let value = own(value);
                    // R's `sum(q1, q2)` is one number, and it has no name.
                    if let Some((one, reason)) = one_of_all(&value, schema).filter(|_| verb == "summarize" && !is_ours(&value)) {
                        say(reason);
                        out.push(format!("[result] as {}", tight(&one)?));
                        continue;
                    }
                    let Some((asked, rule, reason)) = of_one_choice(&value, schema, verb == "summarize") else {
                        out.push(item.text.clone());
                        continue;
                    };
                    say(reason);
                    out.push(format!("where {} as {}{}", tight(&asked)?, tight(&rule)?, item.called));
                }
                (Some(name), value) => {
                    let value = own(value);
                    let mut too_many = false;
                    let across = if verb == "add" {
                        each_written_out(&value, schema, &mut too_many).or_else(|| across_a_row(&value, schema))
                    } else {
                        None
                    };
                    if too_many {
                        return None;
                    }
                    if let Some((asked, reason)) = across.or_else(|| if of_one_choice(&value, schema, verb == "summarize").is_some() { None } else { of_a_text(&value, schema) }) {
                        say(reason);
                        out.push(format!("[{name}] as {}", tight(&asked)?));
                        continue;
                    }
                    // A group has one value in a column of its own, and not one for each row.
                    if verb == "summarize" {
                        if let Some((one, reason)) = one_of_all(&value, schema) {
                            say(reason);
                            out.push(format!("[{name}] as {}", tight(&one)?));
                            continue;
                        }
                        match of_one_choice(&value, schema, true) {
                            Some((asked, rule, reason)) => {
                                say(reason);
                                out.push(format!("where {} as {}", tight(&asked)?, tight(&rule)?));
                            }
                            None => out.push(item.text.clone()),
                        }
                    } else if let Some((asked, rule, reason)) = of_one_choice(&value, schema, false) {
                        say(reason);
                        out.push(format!("where {} as {}", tight(&asked)?, tight(&rule)?));
                    } else {
                        out.push(item.text.clone());
                    }
                }
            }
        }
        Some((why?, format!("{verb} {}{rest}", out.join(", "))))
    }

    /// `keep where any(where Q as T)`, `any([q1, q2] > 3)`, `(where Q) > 3`.
    fn asked_of_each(&mut self, schema: &Schema) -> Option<(String, String)> {
        self.eat_word("where").then_some(())?;
        let asked = self.expression().ok()?;
        if self.at != self.tokens.len() {
            return None;
        }
        let asked = in_its_words(&asked, schema);
        let one = |every: &str, chosen: &Expr, test: &Expr, why: String| {
            let (question, wrong) = question(chosen, schema)?;
            Some((wrong.unwrap_or(why), format!("keep where {every} {} as {}", tight(&question)?, tight(test)?)))
        };
        let why = each_row();
        if let Expr::Call { name, args, .. } = &asked {
            match (quantifier(name), without_beside(args).as_slice()) {
                // As the grammar writes it, and the question may still name its columns in a way of its own.
                (Some(every), [chosen, test]) if name.starts_with(' ') => {
                    let (question, wrong) = question(chosen, schema)?;
                    let (test, needless) = without_a_function(test.clone());
                    return Some((wrong.or(needless)?, format!("keep where {every} {} as {}", tight(&question)?, tight(&test)?)));
                }
                (Some(every), [chosen, test]) if is_choice(chosen, SEVERAL) || asks_about_columns(chosen) => return one(every, chosen, test, why),
                (Some(every), [Expr::Call { name, args, .. }, test]) if name == CHOSEN && args.len() == 1 => return one(every, &args[0], test, why),
                (Some(every), [Expr::Call { name, args, .. }]) if name == CHOSEN && args.len() == 2 => return one(every, &args[0], &args[1], why),
                (Some(every), [test]) => {
                    if let Some((chosen, test, _)) = of_one_choice(test, schema, false) {
                        return one(every, &chosen, &test, why);
                    }
                    // `where_any(is_missing(value))` says what is asked, and not of which columns.
                    let mut others = false;
                    test.walk(&mut |e| others |= matches!(e, Expr::Column(_)));
                    if others || !makes_of_each(test, schema) {
                        return None;
                    }
                    let word = crate::check::quantifier_word(every == "every");
                    let why = format!("`{word}` says which columns it asks, and then the question, with `value` for what each of them holds");
                    return Some((why, format!("keep where {every} {} as {}", crate::check::columns_it_suits(test, schema), tight(test)?)));
                }
                (None, [chosen, test]) if name == CHOSEN => return one("any", chosen, test, why),
                // `keep where(where Q)`: nothing says what is asked of them.
                (None, [chosen]) if name == CHOSEN => {
                    let (question, _) = question(chosen, schema)?;
                    let why = "`where` chooses columns, and a `keep` also says what to ask of each of them, such as whether it is missing".to_string();
                    return Some((why, format!("keep where any {} as value is missing", tight(&question)?)));
                }
                _ => {}
            }
        }
        if let Some((held, reason)) = across_a_row(&asked, schema).or_else(|| of_a_text(&asked, schema)) {
            return Some((reason, format!("keep where {}", tight(&held)?)));
        }
        // `any(where Q) > 3`: the question stands behind the word that holds the columns.
        let mut found = None;
        let test = replaced(&asked, &mut |e| {
            let Expr::Call { name, args, span } = e else { return None };
            let every = quantifier(name)?;
            let chosen = match without_beside(args).as_slice() {
                [Expr::Call { name, args, .. }] if name == CHOSEN && args.len() == 1 => args[0].clone(),
                [one] if is_choice(one, SEVERAL) || asks_about_columns(one) => one.clone(),
                several if several.len() > 1 && several.iter().all(|arg| matches!(arg, Expr::Column(_))) => {
                    Expr::Call { name: SEVERAL.to_string(), args: several.to_vec(), span: *span }
                }
                _ => return None,
            };
            found.is_none().then(|| found = Some((every, chosen)))?;
            Some(Expr::ColumnValue { span: *span })
        });
        if let Some((every, chosen)) = found {
            return one(every, &chosen, &test, why);
        }
        let (chosen, test, _) = of_one_choice(&asked, schema, false)?;
        one("any", &chosen, &test, why)
    }

    /// `rename upper(where Q)` and `rename where Q, upper(name)`.
    fn named_from_each(&mut self, schema: &Schema) -> Option<(String, String)> {
        self.eat_word("as");
        let first = in_its_words(&self.expression().ok()?, schema);
        let beside = if matches!(self.peek(), Some(Tok::Comma)) {
            self.at += 1;
            Some(in_its_words(&self.expression().ok()?, schema))
        } else {
            None
        };
        if self.at != self.tokens.len() {
            return None;
        }
        let of_the_name = |e: &Expr| {
            let mut asks = false;
            e.walk(&mut |e| asks |= matches!(e, Expr::ColumnName { .. } | Expr::ColumnValue { .. }));
            asks
        };
        let (asked, rule, why) = match (&first, beside) {
            (Expr::Call { name, args, .. }, Some(rule)) if name == CHOSEN && args.len() == 1 && (of_the_name(&rule) || matches!(rule, Expr::Column(_)) || is_choice(&rule, "function")) => (args[0].clone(), rule, Some(NEW_NAME.to_string())),
            (Expr::Call { name, args, .. }, None) if name == CHOSEN && args.len() == 2 => (args[0].clone(), args[1].clone(), None),
            (Expr::Call { name, .. }, _) if name == CHOSEN => return None,
            (rule, None) if is_choice(rule, "function") => {
                let why = "a rule makes each new name from the old one, `name`, and needs no function of its own".to_string();
                let (rule, _) = without_a_function(of_names(rule));
                let rule = if habits::holds_theirs(&rule) { habits::in_words_of_ours(&rule, schema)?.0 } else { rule };
                return Some((why, format!("rename as {}", tight(&rule)?)));
            }
            (_, None) => {
                let mut found = None;
                let rule = replaced(&first, &mut |e| {
                    let Expr::Call { name, args, span } = e else { return None };
                    let asked = if name == CHOSEN && args.len() == 1 { args[0].clone() } else if name == SEVERAL { e.clone() } else { return None };
                    found.is_none().then(|| found = Some(asked))?;
                    Some(Expr::ColumnName { span: *span })
                });
                (found?, rule, Some(NEW_NAME.to_string()))
            }
            _ => return None,
        };
        let (question, wrong) = question(&asked, schema)?;
        // `rename(where(Q), toupper)`, the word with nothing behind it.
        let (rule, alone) = match rule {
            Expr::Column(word) if schema.get(&word.text).is_none() => {
                let of_the_name = Expr::Call { name: word.text.clone(), args: vec![Expr::ColumnName { span: word.span }], span: word.span };
                (of_the_name, Some("a rule makes each new name from the old one, `name`".to_string()))
            }
            other => without_a_function(other),
        };
        // What a function works on here is the name, and so is what a word with nothing behind it does, `upper`.
        let mut of_the_value = false;
        let rule = replaced(&rule, &mut |e| {
            let Expr::ColumnValue { span } = e else { return None };
            of_the_value = true;
            Some(Expr::ColumnName { span: *span })
        });
        let alone = alone.or_else(|| of_the_value.then(|| "a rule makes each new name from the old one, `name`".to_string()));
        let rule = if habits::holds_theirs(&rule) { habits::in_words_of_ours(&rule, schema)?.0 } else { rule };
        Some((why.or(wrong).or(alone)?, format!("rename where {} as {}", tight(&question)?, tight(&rule)?)))
    }

    /// `pick where [q1, q2]`, and `lengthen where starts_with("q") name [item], value [answer]`: the question is put right where it stands.
    fn chosen_by_name(&mut self, schema: &Schema) -> Option<(String, String)> {
        let mut line = String::new();
        let mut why = None;
        let mut from = 0;
        while self.at < self.tokens.len() {
            if !self.at_word("where") {
                self.at += 1;
                continue;
            }
            let start = self.peek_span().start;
            self.at += 1;
            let asked = in_its_words(&self.expression().ok()?, schema);
            let to = self.tokens[self.at - 1].span;
            let (question, wrong) = question(&asked, schema)?;
            let Some(wrong) = wrong else { continue };
            let names = names_in(&asked);
            let (reason, put) = match names {
                Some(names) => (NO_WHERE.to_string(), format!("{}[{}]", if is_choice(&asked, BUT) { "all_but " } else { "" }, names.join(", "))),
                None => (wrong, format!("where {}", tight(&question)?)),
            };
            why.get_or_insert(reason);
            line += &format!("{}{put}", self.source.get(from..start)?);
            from = to.start + to.len;
        }
        Some((why?, line + self.source.get(from..)?))
    }
}

/// What a function makes of a name: its `value` is the `name`, and a `+` puts two texts together.
fn of_names(rule: &Expr) -> Expr {
    replaced(rule, &mut |e| match e {
        Expr::ColumnValue { span } => Some(Expr::ColumnName { span: *span }),
        Expr::Arithmetic { op: Arith::Add, left, right, span } => {
            Some(Expr::Call { name: "join_text".to_string(), args: vec![of_names(left), of_names(right)], span: *span })
        }
        _ => None,
    })
}

/// What `largest(largest(where Q))` does.
const TWICE: &str = "The inner one gives a value for each row, and the outer one works on those values";

/// Whether a value says what to make of each column that a `where` chooses.
fn makes_of_each(value: &Expr, schema: &Schema) -> bool {
    let mut reads = matches!(value, Expr::Column(word) if schema.get(&word.text).is_none());
    value.walk(&mut |e| reads |= matches!(e, Expr::ColumnValue { .. }) || matches!(e, Expr::Call { name, .. } if name == "function"));
    reads
}

/// Whether every function in a value is one of the grammar's.
fn is_ours(value: &Expr) -> bool {
    let mut ours = true;
    value.walk(&mut |e| ours &= !matches!(e, Expr::Call { name, .. } if !name.starts_with(' ') && !vocabulary::is_function(name)));
    ours
}

/// Whether a word with several columns behind it asks for the same of each, or for one of them all. The second column of
/// `weighted.mean(a, b)` is a weight, `n_distinct(a, b)` counts pairs, and dplyr's `first(a, b)` reads `a` in the order of `b`.
fn of_several(word: &str) -> bool {
    ["total", "average", "median", "smallest", "largest", "standard_deviation", "sum", "mean", "max", "min", "maximum", "minimum", "sd", "std"].contains(&word)
}

/// The functions that read a choice of columns across each row.
const READ_ACROSS: [&str; 4] = ["total", "average", "smallest", "largest"];

/// The word that asks a question of several columns, in the grammar's spelling and in others.
fn quantifier(name: &str) -> Option<&'static str> {
    match name {
        "any" | ".any" | ANY => Some("any"),
        "every" | "all" | ".all" | EVERY => Some("every"),
        _ => None,
    }
}

/// What was given to a word without what another library says beside it and the grammar has no need of: `na.rm = TRUE` and pandas'
/// `axis = 1` (2026-12-27). `axis = 0` reads down the column, and is another question.
fn without_beside(args: &[Expr]) -> Vec<Expr> {
    let needless = |part: &Expr| {
        let Expr::Call { name, args, .. } = part else { return false };
        match name.strip_prefix(habits::GIVEN_BY_NAME) {
            Some("na.rm" | "skipna" | "numeric_only") => true,
            Some("axis") => matches!(args.as_slice(), [Expr::Whole { value: 1, .. }]) || matches!(args.as_slice(), [Expr::Text { value, .. }] if value == "columns"),
            _ => false,
        }
    };
    args.iter().filter(|part| !needless(part)).cloned().collect()
}

/// `(where(Q) > 4).any(axis = 1)` in an `add`, with the question asked of each column by its name (2026-12-27): `where_any` belongs to a
/// `keep`. It was told a `where` with the question in it, which writes over the columns. `too_many` where a line would be too long.
fn each_written_out(value: &Expr, schema: &Schema, too_many: &mut bool) -> Option<(Expr, String)> {
    let mut why = None;
    let held = replaced(value, &mut |e| {
        let Expr::Call { name, args, span } = e else { return None };
        let every = quantifier(name)?;
        let args = without_beside(args);
        let [test] = args.as_slice() else { return None };
        let (asked, test, _) = of_one_choice(test, schema, false)?;
        let test = if habits::holds_theirs(&test) { habits::in_words_of_ours(&test, schema)?.0 } else { test };
        let chosen: Vec<String> =
            schema.columns.iter().filter(|(name, kind)| crate::check::holds_for(&asked, name, *kind) == Ok(true)).map(|(name, _)| name.clone()).collect();
        *too_many |= chosen.len() > crate::check::SPELL_OUT_AT_MOST;
        if chosen.is_empty() || *too_many {
            return None;
        }
        why.get_or_insert("only `keep` can ask several columns at once. In an `add` each column is asked by its name".to_string());
        Some(crate::check::ask_each(every == "every", chosen, &test, *span))
    });
    Some((held, why?))
}

/// `average([q1, q2])` and `average(name starts with "q")` with the `where` that each lacks, and why.
fn across_a_row(value: &Expr, schema: &Schema) -> Option<(Expr, String)> {
    let mut why = None;
    let held = replaced(value, &mut |e| {
        let Expr::Call { name: word, args, span } = e else { return None };
        let args = without_beside(args);
        let [one] = args.as_slice() else { return None };
        let agg = our_aggregate(word)?;
        if !READ_ACROSS.contains(&agg.as_str()) {
            return None;
        }
        // `(where(Q) * 2).sum(axis = 1)`, with what is made of each beside the question.
        if !is_choice(one, SEVERAL) {
            if let Some((asked, rule, _)) = of_one_choice(one, schema, false) {
                let plain = matches!(rule, Expr::ColumnValue { .. });
                let rule = if habits::holds_theirs(&rule) { habits::in_words_of_ours(&rule, schema)?.0 } else { rule };
                why.get_or_insert(format!(
                    "{} reads several columns of the row in a `where`{}, and leaves a missing value out",
                    if agg == *word { format!("`{agg}`") } else { format!("the grammar's word for `{}` is `{agg}`, which", word.trim_start_matches('.')) },
                    if plain { "" } else { ", with what to make of each beside the question" }
                ));
                let inside = if plain { vec![asked] } else { vec![asked, rule] };
                return Some(Expr::Call { name: agg.clone(), args: vec![Expr::Call { name: CHOSEN.to_string(), args: inside, span: *span }], span: *span });
            }
            if agg != *word {
                return None;
            }
        }
        let (asked, reason) = if is_choice(one, SEVERAL) {
            let ours = if agg == *word { format!("`{agg}`") } else { format!("the grammar's word for `{word}` is `{agg}`, which") };
            (question(one, schema)?.0, format!("{ours} takes one column, or a `where` that chooses several of the row, and leaves a missing value out"))
        } else if asks_about_columns(one) || looks_for_a_text(one) {
            (question(one, schema)?.0, format!("a question about the columns goes inside `where`, and `{agg}` reads the ones that it chooses across each row"))
        } else {
            return None;
        };
        why.get_or_insert(reason);
        Some(Expr::Call { name: agg.clone(), args: vec![Expr::Call { name: CHOSEN.to_string(), args: vec![asked], span: *span }], span: *span })
    });
    Some((held, why?))
}

/// R's `t = sum(q1, q2)` and `max(q1, q2)`, which are one number for all the columns together, and why it is written another way. A
/// choice with one name in front, `t = total(where(starts_with(name, "q")))`, is one number too.
fn one_of_all(value: &Expr, schema: &Schema) -> Option<(Expr, String)> {
    let mut why = None;
    let made = replaced(value, &mut |e| {
        let Expr::Call { name: word, args, span } = e else { return None };
        let agg = our_aggregate(word)?;
        let of = |e: Expr| Expr::Call { name: agg.clone(), args: vec![e], span: *span };
        let ours = if *word == agg { format!("`{agg}`") } else { format!("the grammar's word for `{word}` is `{agg}`, which") };
        let several = match args.as_slice() {
            [Expr::Call { name, args, .. }] if name == SEVERAL => args,
            [Expr::Call { name, args: asked, .. }] if name == CHOSEN && asked.len() == 1 && matches!(agg.as_str(), "total" | "smallest" | "largest") => {
                let (asked, _) = question(&asked[0], schema)?;
                let across = if *word == agg { format!("`{agg}` of a `where` reads") } else { format!("{ours} reads a `where` across") };
                why.get_or_insert(format!("{across} the columns of each row, and a `summarize` makes one number of all the rows. {TWICE}"));
                return Some(of(of(Expr::Call { name: CHOSEN.to_string(), args: vec![asked], span: *span })));
            }
            [_, _, ..] if of_several(word) => args,
            _ => return None,
        };
        let columns: Vec<Name> = several
            .iter()
            .map(|c| if let Expr::Column(name) = c { schema.get(&name.text).map(|_| name.clone()) } else { None })
            .collect::<Option<_>>()?;
        let (one, reason) = match agg.as_str() {
            "total" => (
                columns
                    .into_iter()
                    .map(|c| of(Expr::Column(c)))
                    .reduce(|left, right| Expr::Arithmetic { op: Arith::Add, left: Box::new(left), right: Box::new(right), span: *span })?,
                format!("{ours} adds up one column, so the sum of several is written out"),
            ),
            "smallest" | "largest" => (
                of(of(Expr::Call { name: CHOSEN.to_string(), args: vec![lists::is_one_of(&columns)], span: *span })),
                format!("{ours} takes one column, or a `where` that chooses several of the row. {TWICE}"),
            ),
            _ => return None,
        };
        why.get_or_insert(reason);
        Some(one)
    });
    Some((made, why?))
}

/// R's `\(x) mean(x)` and Python's `lambda x: x.mean()`, which the packages hand on as `function(mean(value))`, as what it makes.
fn without_a_function(rule: Expr) -> (Expr, Option<String>) {
    match rule {
        Expr::Call { name, mut args, .. } if name == "function" && args.len() == 1 => (args.remove(0), Some(NO_FUNCTION.to_string())),
        other => (other, None),
    }
}

/// `starts_with("q")`, a text and nothing to look in.
fn looks_for_a_text(e: &Expr) -> bool {
    matches!(e, Expr::Call { name, args, .. } if text_op(name).is_some() && matches!(args.as_slice(), [Expr::Text { .. }]))
}

/// The grammar's aggregate for a word, another library's `sum` and `n_distinct` among them.
fn our_aggregate(word: &str) -> Option<String> {
    if vocabulary::is_function(word) || word.starts_with(' ') {
        return vocabulary::is_aggregate(word).then(|| word.to_string());
    }
    let asked = of_each_value(word, Span::new(0, 0));
    match habits::in_words_of_ours(&asked, &Schema::new(Vec::<(String, Type)>::new()))?.0 {
        Expr::Call { name, .. } if vocabulary::is_aggregate(&name) => Some(name),
        _ => None,
    }
}

fn is_an_aggregate(word: &str) -> bool {
    our_aggregate(word).is_some()
}

fn text_op(word: &str) -> Option<TextOp> {
    Some(match word {
        "starts_with" => TextOp::Starts,
        "ends_with" => TextOp::Ends,
        "contains" => TextOp::Contains,
        _ => return None,
    })
}

/// `starts_with("q")` where a value belongs, asked of the table's first column of text.
fn of_a_text(value: &Expr, schema: &Schema) -> Option<(Expr, String)> {
    let (column, _) = schema.columns.iter().find(|(_, kind)| *kind == Type::Text)?;
    let mut why = None;
    let asked = replaced(value, &mut |e| {
        let Expr::Call { name, args, span } = e else { return None };
        let op = text_op(name)?;
        let [text @ Expr::Text { .. }] = args.as_slice() else { return None };
        why.get_or_insert(format!("`{name}` takes what it looks in first, and then the text"));
        let left = Box::new(Expr::Column(Name { text: column.clone(), span: *span }));
        Some(Expr::TextTest { op, left, value: Box::new(text.clone()), span: *span })
    });
    Some((asked, why?))
}

/// `average(value)`, for the word alone.
fn of_each_value(word: &str, span: Span) -> Expr {
    Expr::Call { name: word.to_string(), args: vec![Expr::ColumnValue { span }], span }
}

fn is_choice(e: &Expr, wanted: &str) -> bool {
    matches!(e, Expr::Call { name, .. } if name == wanted)
}

fn asks_about_columns(e: &Expr) -> bool {
    let mut asks = false;
    e.walk(&mut |inner| asks |= matches!(inner, Expr::ColumnName { .. } | Expr::ColumnKind { .. }));
    asks && matches!(e, Expr::Compare { .. } | Expr::Logic { .. } | Expr::Not { .. } | Expr::In { .. } | Expr::TextTest { .. })
}

/// The value with each part that `put` has an answer for replaced, from the outside in.
fn replaced(e: &Expr, put: &mut dyn FnMut(&Expr) -> Option<Expr>) -> Expr {
    if let Some(instead) = put(e) {
        return instead;
    }
    let mut out = e.clone();
    out.children_mut().into_iter().for_each(|part| *part = replaced(part, put));
    out
}

/// The value with the grammar's `name`, `kind` and `value` for columns of those names that the table does not have, which is how R
/// writes the words where it met no `where`, and with R's `where(Q)` as the choice that it is.
pub(crate) fn in_its_words(e: &Expr, schema: &Schema) -> Expr {
    replaced(e, &mut |e| match e {
        Expr::Column(c) if schema.get(&c.text).is_none() => match c.text.as_str() {
            "name" => Some(Expr::ColumnName { span: c.span }),
            "kind" => Some(Expr::ColumnKind { span: c.span }),
            "value" => Some(Expr::ColumnValue { span: c.span }),
            _ => None,
        },
        _ => None,
    })
}

/// The question of `where(is.numeric)` in a verb that takes no `where`, as the grammar writes it.
///
/// `fill_missing(where(is.numeric), 0)` was told the mark that R puts around it, `another_way(kind is "number")` (2026-12-27).
pub(crate) fn as_a_question(asked: &Expr, schema: &Schema) -> Expr {
    question(asked, schema).map_or_else(|| asked.clone(), |(asked, _)| asked)
}

/// The question that chooses the columns, and what was wrong with it.
fn question(e: &Expr, schema: &Schema) -> Option<(Expr, Option<String>)> {
    let names = |columns: &[Expr]| -> Option<Vec<Name>> {
        columns.iter().map(|c| if let Expr::Column(name) = c { Some(name.clone()) } else { None }).collect()
    };
    match e {
        Expr::Call { name, args, .. } if name == SEVERAL => Some((lists::is_one_of(&names(args)?), Some(by_name()))),
        Expr::Call { name, args, .. } if name == BUT => Some((lists::negated(lists::is_one_of(&names(args)?)), Some(NOT_ALL_BUT.to_string()))),
        Expr::Call { name, args, .. } if name == CHOSEN && args.len() == 1 => {
            let (inner, wrong) = question(&args[0], schema)?;
            Some((inner, wrong.or(Some(QUESTION_ALONE.to_string()))))
        }
        Expr::Column(name) if schema.get(&name.text).is_some() => Some((lists::is_one_of(std::slice::from_ref(name)), Some(BY_A_QUESTION.to_string()))),
        // dplyr's `-id`, `everything()` and `where(is.numeric)`, as the question that R reads in each of them.
        Expr::Call { name, args, .. } if name == "another_way" && args.len() == 1 => {
            let (asked, _) = question(&args[0], schema)?;
            let asked = match asked {
                Expr::Not { inner, .. } if matches!(*inner, Expr::Compare { .. } | Expr::In { .. }) => lists::negated(*inner),
                other => other,
            };
            Some((asked, Some(BY_A_QUESTION.to_string())))
        }
        // dplyr's `starts_with("q")`.
        Expr::Call { name, args, span } => {
            let op = text_op(name)?;
            let [text @ Expr::Text { .. }] = args.as_slice() else { return None };
            let left = Box::new(Expr::ColumnName { span: *span });
            Some((Expr::TextTest { op, left, value: Box::new(text.clone()), span: *span }, Some(looks_in(name))))
        }
        // `name is [q1, q2]`
        Expr::Compare { op: op @ (Compare::Is | Compare::IsNot), left, right, span } if matches!(**left, Expr::ColumnName { .. }) && is_choice(right, SEVERAL) => {
            let Expr::Call { args, .. } = &**right else { return None };
            let set = names(args)?.iter().map(|n| Expr::Text { value: n.text.clone(), span: n.span }).collect();
            Some((Expr::In { left: left.clone(), set, negated: *op == Compare::IsNot, span: *span }, Some(by_name())))
        }
        Expr::Logic { op, left, right, span } => {
            let ((left, one), (right, two)) = (question(left, schema)?, question(right, schema)?);
            Some((Expr::Logic { op: *op, left: Box::new(left), right: Box::new(right), span: *span }, one.or(two)))
        }
        Expr::Not { inner, span } => question(inner, schema).map(|(inner, wrong)| (Expr::Not { inner: Box::new(inner), span: *span }, wrong)),
        other => asks_about_columns(other).then(|| (other.clone(), None)),
    }
}

/// Several columns under another library's word for the groups, beside an answer about many rows: the word, the columns, and which item it is.
fn groups_by_another_word(items: &[Item], schema: &Schema) -> Option<(String, Vec<String>, usize)> {
    let word = |item: &Item| item.name.as_deref().is_some_and(|name| crate::check::GROUPS_ELSEWHERE.contains(&name));
    let at = items.iter().position(|item| word(item) && is_choice(&item.value, SEVERAL))?;
    let Expr::Call { args, .. } = &items[at].value else { return None };
    let groups = args.iter().map(|c| if let Expr::Column(n) = c { schema.get(&n.text).map(|_| piece(&n.text)) } else { None }).collect::<Option<Vec<_>>>()?;
    let of_many = items.iter().enumerate().any(|(i, item)| i != at && (item.value.aggregates() || item.value.windows() || habits::holds_theirs(&item.value)));
    of_many.then(|| (items[at].name.clone().unwrap_or_default(), groups, at))
}

/// The columns that a `where` named, where it asked nothing else.
fn names_in(asked: &Expr) -> Option<Vec<String>> {
    match asked {
        Expr::Call { name, args, .. } if name == SEVERAL || name == BUT => args.iter().map(|c| if let Expr::Column(n) = c { Some(piece(&n.text)) } else { None }).collect(),
        Expr::Column(name) => Some(vec![piece(&name.text)]),
        _ => None,
    }
}

/// A value that holds one choice of columns, as the choice and what is made of each. `each` is whether an aggregate reads down its
/// column, as in a `summarize`. In an `add` it reads the choice across each row, and the value has only no name.
fn of_one_choice(value: &Expr, schema: &Schema, each: bool) -> Option<(Expr, Expr, String)> {
    let mut found: Option<(Expr, String)> = None;
    let mut more = false;
    let mut across = false;
    let rule = replaced(value, &mut |e| {
        let Expr::Call { name, args, span } = e else { return None };
        if !each && is_an_aggregate(name) && matches!(args.as_slice(), [one] if is_choice(one, CHOSEN)) {
            across = true;
        }
        let (asked, why) = match args.as_slice() {
            [asked] if name == CHOSEN => (asked.clone(), INSIDE.to_string()),
            _ if name == BUT => (e.clone(), INSIDE.to_string()),
            _ if name == SEVERAL => (e.clone(), "one value belongs here. For several columns, a `where` makes the same of each".to_string()),
            // `average(starts_with("q"))` and `average(name starts with "q")`, down each of the columns.
            [one] if each && is_an_aggregate(name) && (asks_about_columns(one) || looks_for_a_text(one)) => {
                more |= found.is_some();
                found = Some((one.clone(), INSIDE.to_string()));
                return Some(Expr::Call { name: name.clone(), args: vec![Expr::ColumnValue { span: *span }], span: *span });
            }
            [_, _, ..] if each && of_several(name) && args.iter().all(|arg| matches!(arg, Expr::Column(c) if schema.get(&c.text).is_some())) => {
                more |= found.is_some();
                let several = Expr::Call { name: SEVERAL.to_string(), args: args.clone(), span: *span };
                found = Some((several, format!("`{name}` takes one column. For several, a `where` makes the same of each")));
                return Some(Expr::Call { name: name.clone(), args: vec![Expr::ColumnValue { span: *span }], span: *span });
            }
            _ => return None,
        };
        more |= found.is_some();
        found = Some((asked, why));
        Some(Expr::ColumnValue { span: *span })
    });
    let (asked, why) = found.filter(|_| !more && !across)?;
    let (question, wrong) = question(&asked, schema)?;
    // A list of names is said by its own reason, which holds the `where`.
    Some((question, rule, if is_choice(&asked, SEVERAL) { why } else { wrong.unwrap_or(why) }))
}

/// The value as the grammar writes it. `None` where something of the looser grammar is left in it.
fn tight(e: &Expr) -> Option<String> {
    let ours = if habits::holds_theirs(e) { habits::in_words_of_ours(e, &Schema::new(Vec::<(String, Type)>::new()))?.0 } else { e.clone() };
    let ours = replaced(&ours, &mut |e| {
        let Expr::Call { name: agg, args, span } = e else { return None };
        let [Expr::Call { name, args, .. }] = args.as_slice() else { return None };
        if name != CHOSEN || !READ_ACROSS.contains(&agg.as_str()) {
            return None;
        }
        Some(Expr::AcrossRow { agg: agg.clone(), selector: Box::new(args.first()?.clone()), value: args.get(1).cloned().map(Box::new), parts: Vec::new(), span: *span })
    });
    let mut left = false;
    ours.walk(&mut |e| left |= matches!(e, Expr::Call { name, .. } if [CHOSEN, SEVERAL, BUT, ANY, EVERY].contains(&name.as_str())));
    (!left).then(|| written(&ours))
}
