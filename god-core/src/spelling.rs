//! A plan spelled the way each binding writes it.
//!
//! **One sentence has four spellings.** The text form writes `sales then keep
//! where [region] is "West"`, R writes `sales |> keep(region == "West")`,
//! Python writes `sales >> keep(col.region == "West")`, and Julia writes `sales
//! |> keep(col.region == "West")`. They differ in the pipe and in how a column
//! is named (§2), and in the few operators each host spells its own way. A
//! reader who wrote one of the three languages is better answered in it than
//! in the text form's brackets.
//!
//! **The bindings decide every spelling here.** Each one printed is one the
//! binding reads back into the sentence it came from. `tests/spelling.rs`
//! holds the spellings to the parity corpus, which is written by hand in all
//! of them. `parity/spelled.py` runs them in each language and compares the
//! plans they build with the plan the text parsed to.
//!
//! **Where the grammar has a word, the word is printed, not the host's
//! idiom.** R reads `tolower(region)`, `abs(x)`, `x^2` and `x %% 7`, and Python
//! reads `abs(x)`, `x ** 2` and `x % 7`, as `lower`, `absolute`, `power` and
//! `remainder`. All of them read the words themselves too, and only the words
//! are the same in every language. There is one exception, inside R's
//! `where(...)`: there a name folded to one case is read only as
//! `tolower(name)`.
//!
//! **What a binding cannot write is an error, not a guess.** Some examples:
//! a column called `by` cannot be made by `add` in any language, because
//! `by =` is the grouping. Python and Julia work out `1 + 2` themselves before
//! god is handed anything. R reads a bare `value` inside `where(...)` as the
//! column being worked on. Each is an [`Unspellable`] that names the reason, so
//! a caller can fall back to the text form. Otherwise the reader would be shown
//! a sentence their language cannot say.
//!
//! **Some sentences come back as a different sentence with the same
//! meaning.** Those are printed, not refused:
//!
//! - A `not` in front of `in` or `is missing` comes back as `is not in` or
//!   `is not missing`, in every language. Each binding reads `!` and `~` there
//!   as the grammar's own negated form.
//! - In R, a decimal with nothing after the point, such as `2.0`, comes back
//!   whole, as `2`. R holds both as the same double.
//! - In Python, a comparison with the written value on the left is turned
//!   round: `5 < col.x` comes back as `[x] > 5`. Python asks the column for the
//!   comparison, from its side.
//! - In Python, `None` means an argument that was left out. So `otherwise =
//!   None` in `when`, `missing = None` in `widen` and a `1` for how far
//!   `previous` or `following` looks come back as the default each one
//!   already has.
//! - In Python and in Julia, `-0` comes back as `0` and `-0.0` as `0.0`. Each
//!   works out the minus before god is handed the number, and the two are
//!   equal. In Julia a `1` for how far `previous` or `following` looks is left
//!   out as well.
//!
//! This is not a backend. Nothing runs what it prints, and no flag asks for
//! it. It exists to answer a reader in the language they wrote.

use std::fmt;

use crate::backend::god;
use crate::habits::GIVEN_BY_NAME;
use crate::plan::*;
use crate::vocabulary;

/// Whether a call is an argument given by its name, `type = 7`, to a function that the
/// grammar does not have. A refusal's example hands the reader's own back.
fn by_name(name: &str, args: &[Expr]) -> bool {
    name.starts_with(GIVEN_BY_NAME) && args.len() == 1
}

/// Why no host can compare with a hole: `x == NA` and `col.x == None`
/// are each read back as the test for one, `[x] is missing`, which keeps
/// rows the comparison would not (2026-12-08, found by a review).
const COMPARED_TO_A_HOLE: &str = "a comparison with `missing` is read back as the test for it, `is missing`, which is a different question";

/// Whether a hole is written here, bare or in parentheses.
fn is_hole(e: &Expr) -> bool {
    matches!(e, Expr::Missing { .. })
}

/// Whether R reads these digits back as the number they were written from.
/// Measured rather than derived, so the line is drawn where every decimal on
/// the near side of it was read right.
fn r_reads_exactly(digits: &str) -> bool {
    let unsigned = digits.trim_start_matches('-');
    let after_point = unsigned.split_once('.').map_or(0, |(_, after)| after.len());
    let significant = unsigned.replace('.', "");
    let significant = significant.trim_start_matches('0').trim_end_matches('0');
    significant.len() <= 15 && after_point <= 22
}

/// Why R cannot name a column called `value` where each column is worked on.
const VALUE_IN_EACH: &str = "inside `where(...)`, `where_any` and `where_every`, R reads a bare `value` as the column being worked on, so a column called `value` cannot be named there";

/// Which binding's spelling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    R,
    Python,
    Julia,
}

impl Language {
    /// Each of them, in the order that everything here lists them.
    pub const ALL: [Language; 3] = [Language::R, Language::Python, Language::Julia];

    /// What joins two steps.
    pub fn pipe(self) -> &'static str {
        match self {
            Language::R | Language::Julia => "|>",
            Language::Python => ">>",
        }
    }
}

impl fmt::Display for Language {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Language::R => "R",
            Language::Python => "Python",
            Language::Julia => "Julia",
        })
    }
}

/// A sentence one binding has no way to write, and the reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unspellable {
    pub language: Language,
    /// Why, in a sentence that can stand in a message on its own.
    pub reason: String,
}

impl fmt::Display for Unspellable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} cannot write this: {}", self.language, self.reason)
    }
}

impl std::error::Error for Unspellable {}

/// A spelling, or the reason there is none.
pub type Spelled = Result<String, Unspellable>;

/// The whole pipeline on one line: `sales |> keep(region == "West") |> take(3)`.
pub fn pipeline(plan: &Plan, language: Language) -> Spelled {
    let head = table(&plan.source, language)?;
    if plan.steps.is_empty() {
        return Ok(head);
    }
    Ok(format!("{head} {} {}", language.pipe(), steps(&plan.steps, language)?))
}

/// Steps with no table in front of them: `keep(region == "West") |> take(3)`.
pub fn steps(steps: &[Step], language: Language) -> Spelled {
    let mut written = Vec::with_capacity(steps.len());
    for one in steps {
        written.push(step(one, language)?);
    }
    Ok(written.join(&format!(" {} ", language.pipe())))
}

/// One step: `sort(revenue, desc = TRUE)`.
pub fn step(step: &Step, language: Language) -> Spelled {
    match language {
        Language::R => verb::<R>(step),
        Language::Python => verb::<Python>(step),
        Language::Julia => verb::<Julia>(step),
    }
}

/// An expression where a row's value goes, as in `keep` or `add`: `revenue >
/// 100`, or `col.revenue > 100`.
///
/// **`name`, `kind` and `value` are not read here in R.** R reads them as the
/// grammar's words only inside `where(...)` and a quantifier, and as columns
/// everywhere else. So a selector goes through [`selector`], and an
/// expression holding one of them is refused for R.
pub fn expression(expr: &Expr, language: Language) -> Spelled {
    match language {
        Language::R => R::argument(expr, Place::Row),
        Language::Python => Python::argument(expr, Place::Row),
        Language::Julia => Julia::argument(expr, Place::Row),
    }
}

/// The question inside `where(...)`, about a column's name or kind:
/// `starts_with(name, "q")`, in every language.
pub fn selector(expr: &Expr, language: Language) -> Spelled {
    match language {
        Language::R => R::selector(expr),
        Language::Python => Python::selector(expr),
        Language::Julia => Julia::selector(expr),
    }
}

/// A column named on its own: `[unit cost]` is `` `unit cost` `` in R and
/// `col["unit cost"]` in Python and in Julia.
pub fn column(name: &str, language: Language) -> Spelled {
    match language {
        Language::R => R::column(name),
        Language::Python => Python::column(name),
        Language::Julia => Julia::column(name),
    }
}

/// A table, named the way that language names it: by the variable that holds
/// it.
pub fn table(name: &str, language: Language) -> Spelled {
    match language {
        Language::R => R::table(name),
        Language::Python => Python::table(name),
        Language::Julia => Julia::table(name),
    }
}

/// Where an expression stands. This matters for one thing only. R reads a
/// bare `value` as the column being worked on inside `add(where(...))`,
/// `summarize(where(...))` and a quantifier's test. Everywhere else R reads it
/// as a column called `value`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Row,
    Each,
}

/// What differs between the bindings. The shape of each step is written
/// once, in [`verb`], and asks a language only for these pieces.
trait Host {
    const LANGUAGE: Language;
    /// A column where a verb takes names: `region`, or `col.region`.
    fn column(name: &str) -> Spelled;
    /// One of something bare, or several in that language's list.
    fn several(items: Vec<String>) -> String;
    fn truth(value: bool) -> &'static str;
    /// A written text value.
    fn text(value: &str) -> Spelled;
    fn table(name: &str) -> Spelled;
    /// An expression standing alone between a call's parentheses or after
    /// `=`, with no parentheses of its own.
    fn argument(e: &Expr, place: Place) -> Spelled;
    fn selector(e: &Expr) -> Spelled;
    /// An expression a verb is handed whole as a question: `keep`'s
    /// condition, or what `where` makes of each column.
    fn question(e: &Expr, place: Place) -> Spelled {
        Self::argument(e, place)
    }
    /// `new = value` pairs, as `add`, `summarize`, `rename` and
    /// `fill_missing` take them.
    fn named(verb: &str, pairs: Vec<(&str, String)>) -> Spelled;
    /// How many rows `take` keeps.
    fn count(n: u64) -> Spelled;
}

fn refuse<T>(language: Language, reason: impl Into<String>) -> Result<T, Unspellable> {
    Err(Unspellable { language, reason: reason.into() })
}

/// What `desc` says of these keys, or nothing where every one of them runs
/// smallest first: `desc = TRUE` for a sort by one column, and the names of the
/// columns that run largest first in a sort by several.
///
/// **The text form marks a key and the bindings name a column**, so a column
/// written twice and turned round once has no spelling in any of them.
fn turned<H: Host>(keys: &[SortKey]) -> Result<Option<String>, Unspellable> {
    let down: Vec<&SortKey> = keys.iter().filter(|k| k.descending).collect();
    if down.is_empty() {
        return Ok(None);
    }
    if keys.len() == 1 {
        return Ok(Some(format!("desc = {}", H::truth(true))));
    }
    if keys.iter().any(|k| !k.descending && down.iter().any(|d| d.column.text == k.column.text)) {
        return refuse(H::LANGUAGE, "`desc` names a column, so it cannot turn round one of two keys on the same column");
    }
    let names = down.iter().map(|k| H::column(&k.column.text)).collect::<Result<Vec<_>, _>>()?;
    Ok(Some(format!("desc = {}", H::several(names))))
}

/// `rank(revenue)`, or `rank(revenue, desc = TRUE)`. Its key turns round the
/// way a sort's does.
fn ranked<H: Host>(key: &SortKey) -> Spelled {
    let mut parts = vec![H::column(&key.column.text)?];
    parts.extend(turned::<H>(std::slice::from_ref(key))?);
    Ok(format!("rank({})", parts.join(", ")))
}

fn verb<H: Host>(step: &Step) -> Spelled {
    let call = |name: &str, parts: Vec<String>| format!("{name}({})", parts.join(", "));
    let columns = |names: &[Name]| names.iter().map(|n| H::column(&n.text)).collect::<Result<Vec<_>, _>>();
    let grouped = |parts: &mut Vec<String>, names: &[Name]| -> Result<(), Unspellable> {
        if !names.is_empty() {
            parts.push(format!("by = {}", H::several(columns(names)?)));
        }
        Ok(())
    };
    fn named<H: Host>(values: &[Named]) -> Result<Vec<(&str, String)>, Unspellable> {
        values
            .iter()
            .map(|v| Ok((v.name.text.as_str(), H::argument(&v.value, Place::Row)?)))
            .collect()
    }

    Ok(match step {
        Step::Keep { condition, .. } => call("keep", vec![H::question(condition, Place::Row)?]),

        Step::Pick { parts, .. } if !parts.is_empty() => {
            let parts = parts
                .iter()
                .map(|part| match part {
                    Choice::Named(names) => chosen::<H>(names, false, None),
                    Choice::AllBut(names) => chosen::<H>(names, true, None),
                    Choice::Where(question) => chosen::<H>(&[], false, Some(question)),
                })
                .collect::<Result<Vec<_>, _>>()?;
            call("pick", parts)
        }
        Step::Pick { names, all_but, condition, .. } => {
            call("pick", vec![chosen::<H>(names, *all_but, condition.as_ref())?])
        }

        Step::Add { values, by, across, .. } | Step::Summarize { values, by, across, .. } => {
            let word = step.verb();
            // Python takes its rules before its named values, because a call's
            // unnamed arguments come first, so a rule after a named value has
            // no spelling there that keeps the order. Julia lets one be written
            // there, and hands both over without saying which came first.
            if H::LANGUAGE != Language::R && across.iter().any(|r| r.at > 0) {
                return refuse(H::LANGUAGE, format!("{} takes a `where(...)` before the values that are named, so a rule after one cannot be written in that order", H::LANGUAGE));
            }
            let mut parts = Vec::new();
            // The named values between one rule and the next are one list, so
            // a name written twice in it is seen.
            let mut from = 0;
            for at in 0..=values.len() {
                if at > from && (at == values.len() || across.iter().any(|r| r.at == at)) {
                    parts.push(H::named(word, named::<H>(&values[from..at])?)?);
                    from = at;
                }
                for rule in across.iter().filter(|r| r.at == at) {
                    let name = match &rule.name {
                        Some(template) => format!(", name = {}", H::text(&template.text)?),
                        None => String::new(),
                    };
                    parts.push(format!("where({}, {}{name})", H::selector(&rule.selector)?, H::question(&rule.value, Place::Each)?));
                }
            }
            grouped(&mut parts, by)?;
            call(word, parts)
        }

        Step::Sort { keys, missing_first, all_but, .. } => {
            if *all_but {
                return refuse(
                    H::LANGUAGE,
                    "`sort` names the columns it orders by, and `all_but` chooses columns, so `sort` has no way to take it",
                );
            }
            let mut parts = Vec::new();
            for key in keys {
                parts.push(H::column(&key.column.text)?);
            }
            if let Some(turned) = turned::<H>(keys)? {
                parts.push(turned);
            }
            if *missing_first {
                parts.push(format!("missing = {}", H::text("first")?));
            }
            call("sort", parts)
        }

        Step::Take { count, by, ties, .. } => {
            let mut parts = vec![H::count(*count)?];
            grouped(&mut parts, by)?;
            if *ties {
                parts.push(format!("ties = {}", H::truth(true)));
            }
            call(step.verb(), parts)
        }

        Step::AddRows { other, .. } => call("add_rows", vec![H::table(&other.text)?]),

        Step::AddCombinations { names, by, .. } => {
            let mut parts = columns(names)?;
            grouped(&mut parts, by)?;
            call("add_combinations", parts)
        }

        Step::DropDuplicates { .. } => "drop_duplicates()".to_string(),

        Step::Rename { rule: Some(rule), .. } => {
            let new = H::argument(&rule.value, Place::Each)?;
            let part = match &rule.selector {
                Some(question) => format!("where({}, {new})", H::selector(question)?),
                None => new,
            };
            call("rename", vec![part])
        }
        Step::Rename { values, .. } => {
            let mut pairs = Vec::new();
            for v in values {
                let Expr::Column(old) = &v.value else {
                    return refuse(H::LANGUAGE, "`rename` takes a column for each new name, and nothing else");
                };
                pairs.push((v.name.text.as_str(), H::column(&old.text)?));
            }
            call("rename", vec![H::named("rename", pairs)?])
        }

        Step::DropMissing { names, all_but, .. } => {
            if *all_but {
                return refuse(
                    H::LANGUAGE,
                    "`drop_missing` names the columns it looks in, and `all_but` chooses columns, so `drop_missing` has no way to take it",
                );
            }
            call("drop_missing", columns(names)?)
        }

        Step::FillMissing { values, .. } => call("fill_missing", vec![H::named("fill_missing", named::<H>(values)?)?]),

        Step::Lengthen { names, all_but, condition, name, value, .. } => {
            let mut parts = vec![chosen::<H>(names, *all_but, condition.as_ref())?];
            // Only what the default does not already say, as the text form
            // prints it, so a sentence that took the defaults reads as written.
            if name.quoted || name.named_parts() != ["name"] {
                parts.push(format!("name = {}", pattern::<H>(name)?));
            }
            if let Some(v) = value {
                parts.push(format!("value = {}", H::column(&v.text)?));
            }
            call("lengthen", parts)
        }

        Step::Widen { name, value, by, missing, giving, .. } => {
            let mut parts = Vec::new();
            if name.quoted || name.named_parts() != ["name"] {
                parts.push(format!("name = {}", pattern::<H>(name)?));
            }
            if !matches!(value, Expr::Column(c) if c.text == "value") {
                // **Python's `value=None` is `value` left out**, which is the
                // column called `value`, so the absent value cannot fill
                // the cells there.
                if H::LANGUAGE == Language::Python && matches!(value, Expr::Missing { .. }) {
                    return refuse(
                        H::LANGUAGE,
                        "`widen(value = None)` is `value` left out in Python, so the cells cannot be filled with the absent value",
                    );
                }
                parts.push(format!("value = {}", H::argument(value, Place::Row)?));
            }
            grouped(&mut parts, by)?;
            if let Some(filler) = missing {
                parts.push(format!("missing = {}", H::argument(filler, Place::Row)?));
            }
            if !giving.is_empty() {
                parts.push(format!("giving = {}", H::several(columns(giving)?)));
            }
            call("widen", parts)
        }

        Step::Join { other, by, unmatched, .. } => {
            let mut parts = vec![H::table(&other.text)?];
            if !by.is_empty() {
                parts.push(format!("by = {}", keys::<H>(by)?));
            }
            if *unmatched != Unmatched::This {
                parts.push(format!("unmatched = {}", H::text(unmatched.word())?));
            }
            call("join", parts)
        }
    })
}

/// The columns `pick` and `lengthen` take, chosen in one of the three ways:
/// listed, `all_but` the listed ones, or by a question about the name.
fn chosen<H: Host>(names: &[Name], all_but: bool, condition: Option<&Expr>) -> Spelled {
    if let Some(question) = condition {
        return Ok(format!("where({})", H::selector(question)?));
    }
    let listed = names.iter().map(|n| H::column(&n.text)).collect::<Result<Vec<_>, _>>()?.join(", ");
    Ok(if all_but { format!("all_but({listed})") } else { listed })
}

/// A reshaping verb's `name`. One part and no quotes is a column. Anything
/// else is the pattern, in quotes, because every binding reads a written text
/// there as the shape of the names.
fn pattern<H: Host>(p: &Pattern) -> Spelled {
    if !p.quoted {
        if let [PatternPart::Named(one)] = p.parts.as_slice() {
            return H::column(one);
        }
    }
    let mut inner = String::new();
    for (i, part) in p.parts.iter().enumerate() {
        inner.push_str(&p.literals[i]);
        match part {
            PatternPart::Named(n) => inner.push_str(&format!("{{{n}}}")),
            PatternPart::Value => inner.push_str("{value}"),
        }
    }
    inner.push_str(p.literals.last().map(String::as_str).unwrap_or(""));
    H::text(&inner)
}

/// The keys of a `join` or a `matching`. A pair named differently on the two
/// sides is written with `==`, because no host can write `is` there.
fn keys<H: Host>(keys: &[JoinKey]) -> Spelled {
    let mut parts = Vec::new();
    for key in keys {
        let this = H::column(&key.this.text)?;
        parts.push(if key.is_same() { this } else { format!("{this} == {}", H::column(&key.other.text)?) });
    }
    Ok(H::several(parts))
}

/// The `where(...)` a word reading across a row is handed.
fn across<H: Host>(selector: &Expr, value: Option<&Expr>) -> Result<String, Unspellable> {
    let read = match value {
        Some(value) => format!(", {}", H::question(value, Place::Each)?),
        None => String::new(),
    };
    Ok(format!("where({}{read})", H::selector(selector)?))
}


fn matching<H: Host>(other: &Name, by: &[JoinKey]) -> Spelled {
    let table = H::table(&other.text)?;
    if by.is_empty() {
        return Ok(format!("matching({table})"));
    }
    Ok(format!("matching({table}, by = {})", keys::<H>(by)?))
}

/// A written text value. The grammar's text has no escapes and ends at the
/// first `"`. A host's string literal reads `\` as an escape, so a backslash or
/// a control character the text holds is escaped here, and the value reaches
/// the binding as it was written.
fn quoted(value: &str) -> String {
    delimited(value, '"')
}

/// `value` between two `around`s, escaped the way every host reads inside a
/// string, and inside an R name in backticks.
fn delimited(value: &str, around: char) -> String {
    let mut out = String::from(around);
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            c if c == around => {
                out.push('\\');
                out.push(c);
            }
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 || c == '\u{7f}' => out.push_str(&format!("\\x{:02x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push(around);
    out
}

/// A decimal in plain digits, keeping its point. Rust writes the shortest
/// digits that read back as the same number, and never an exponent. The
/// grammar and every host read those digits.
fn decimal(value: f64) -> Option<String> {
    if !value.is_finite() {
        return None;
    }
    let written = format!("{value}");
    Some(if written.contains('.') { written } else { format!("{written}.0") })
}

fn parenthesized(text: String, needed: bool) -> String {
    if needed {
        format!("({text})")
    } else {
        text
    }
}

/// An ASCII name that starts with a letter or `_` and holds only letters,
/// digits and `_`.
fn identifier(name: &str) -> bool {
    let mut bytes = name.bytes();
    matches!(bytes.next(), Some(b) if b.is_ascii_alphabetic() || b == b'_')
        && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

// ---------------------------------------------------------------------------
// R
// ---------------------------------------------------------------------------

struct R;

/// The words R reserves, which a backtick turns back into names.
const R_RESERVED: &[&str] = &[
    "if", "else", "repeat", "while", "function", "for", "in", "next", "break", "TRUE", "FALSE",
    "NULL", "Inf", "NaN", "NA", "NA_integer_", "NA_real_", "NA_character_", "NA_complex_",
];

/// Calls R's binding reads as something other than a function of that name.
/// It reads its own spellings of the grammar's words, and a handful of
/// constructs with their own shape. A call by one of these names would come
/// back as a different sentence.
const R_READS: &[&str] = &[
    "tolower", "toupper", "abs", "sqrt", "startsWith", "endsWith", "grepl", "case_when", "when",
    "look_up", "rank", "matching", "where_any", "where_every",
    "starts_with", "ends_with", "contains", "is_in", "is_missing",
];

/// The names that Python's and Julia's printers write beyond the vocabulary's
/// verbs and functions. A table cannot be held in a variable by one of these.
/// `tests/spelling.rs` gathers every name the printers write across the
/// corpus and fails if one reaches a table.
const WRITTEN_TOO: &[&str] =
    &["col", "where", "where_any", "where_every", "name", "kind", "value", "all_but", "matching", "when", "look_up",
      "starts_with", "ends_with", "contains", "is_in", "is_missing"];

/// How tightly each of R's operators holds what stands beside it. A unary `!`
/// sits below the comparisons, so `!a == b` is `!(a == b)` in R.
const R_OR: u8 = 2;
const R_AND: u8 = 3;
const R_NOT: u8 = 4;
const R_COMPARED: u8 = 5;
const R_SUM: u8 = 6;
const R_PRODUCT: u8 = 7;
const R_SIGN: u8 = 9;
const R_WHOLE: u8 = 11;

impl R {
    /// A name as R writes a symbol: bare where R would read it as one, in
    /// backticks everywhere else.
    fn symbol(name: &str) -> Spelled {
        if name.is_empty() {
            return refuse(Language::R, "R has no symbol for an empty name");
        }
        // `...` and `..1` are R's own, backticks or not.
        if name == "..." || (name.len() > 2 && name.starts_with("..") && name[2..].bytes().all(|b| b.is_ascii_digit())) {
            return refuse(Language::R, format!("R reads `{name}` as the arguments of a call, with or without backticks"));
        }
        let bytes = name.as_bytes();
        let starts = bytes[0].is_ascii_alphabetic() || (bytes[0] == b'.' && !bytes.get(1).is_some_and(u8::is_ascii_digit));
        let syntactic = starts
            && bytes.iter().all(|&b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_')
            && !R_RESERVED.contains(&name);
        Ok(if syntactic { name.to_string() } else { delimited(name, '`') })
    }

    fn expr(e: &Expr, place: Place) -> Result<(String, u8), Unspellable> {
        Ok(match e {
            Expr::Column(n) => {
                if place == Place::Each && n.text == "value" {
                    return refuse(Language::R, VALUE_IN_EACH);
                }
                (Self::symbol(&n.text)?, R_WHOLE)
            }
            Expr::ColumnValue { .. } if place == Place::Each => ("value".to_string(), R_WHOLE),
            Expr::ColumnValue { .. } => {
                return refuse(
                    Language::R,
                    "R reads `value` as the column being worked on only inside `where(...)`, `where_any` and `where_every`, and as a column called `value` anywhere else",
                )
            }
            Expr::ColumnName { .. } if place == Place::Each => ("name".to_string(), R_WHOLE),
            Expr::ColumnName { .. } | Expr::ColumnKind { .. } => {
                return refuse(
                    Language::R,
                    "R reads `name` and `kind` as the grammar's words only where a question inside `where(...)` asks about them, and as columns anywhere else",
                )
            }
            Expr::Text { value, .. } => (Self::text(value)?, R_WHOLE),
            Expr::Whole { value, .. } => {
                if value.unsigned_abs() > 1 << 53 {
                    return refuse(Language::R, format!("R holds {value} as a double, which is exact for whole numbers only up to 9007199254740992"));
                }
                (value.to_string(), if *value < 0 { R_SIGN } else { R_WHOLE })
            }
            Expr::Decimal { value, .. } => match decimal(*value) {
                // **R's reader does not round every decimal correctly**
                // (2026-12-08, found by a review). Measured on 40,000 decimals
                // written as this printer writes them: none of at most 15
                // significant digits and at most 22 after the point was read
                // wrong, and 3,414 of the rest were, by a unit in the last place.
                Some(d) if !r_reads_exactly(&d) => {
                    return refuse(
                        Language::R,
                        format!("R does not read {d} as the same number: its reader is exact to 15 significant digits"),
                    )
                }
                Some(d) => (d, if *value < 0.0 { R_SIGN } else { R_WHOLE }),
                None => return refuse(Language::R, "the grammar has no digits for a number that is not finite"),
            },
            Expr::Truth { value, .. } => (if *value { "TRUE" } else { "FALSE" }.to_string(), R_WHOLE),
            Expr::Missing { .. } => ("NA".to_string(), R_WHOLE),

            // A minus sign in front of something is read as nought minus it,
            // and is written back as the sign.
            Expr::Arithmetic { op: Arith::Subtract, left, right, .. } if matches!(**left, Expr::Whole { value: 0, .. }) => {
                let (inner, holds) = Self::expr(right, place)?;
                (format!("-{}", parenthesized(inner, holds < R_WHOLE)), R_SIGN)
            }
            Expr::Arithmetic { op, left, right, .. } => {
                let holds = match op {
                    Arith::Add | Arith::Subtract => R_SUM,
                    Arith::Multiply | Arith::Divide => R_PRODUCT,
                };
                Self::binary(left, &op.to_string(), right, holds, false, place)?
            }
            Expr::Compare { left, right, .. } if is_hole(left) || is_hole(right) => return refuse(Language::R, COMPARED_TO_A_HOLE),
            Expr::Compare { op, left, right, .. } => Self::binary(left, compared(*op), right, R_COMPARED, true, place)?,
            Expr::Logic { op, left, right, .. } => match op {
                Logic::And => Self::binary(left, "&", right, R_AND, false, place)?,
                Logic::Or => Self::binary(left, "|", right, R_OR, false, place)?,
            },
            // **The operand keeps its parentheses unless it is one piece.**
            // This is not only for reading. `!!x` is rlang's, and the binding
            // refuses it, so `not not [x]` has to be `!(!x)`.
            Expr::Not { inner, .. } => {
                let (inner, holds) = Self::expr(inner, place)?;
                (format!("!{}", parenthesized(inner, holds < R_WHOLE)), R_NOT)
            }
            Expr::In { left, set, negated, .. } => {
                let values = set.iter().map(|v| Self::argument(v, place)).collect::<Result<Vec<_>, _>>()?;
                let asked = is_in(Self::argument(left, place)?, values);
                if *negated {
                    (format!("!{asked}"), R_NOT)
                } else {
                    (asked, R_WHOLE)
                }
            }
            Expr::IsMissing { inner, negated, .. } => {
                let asked = format!("is_missing({})", Self::argument(inner, place)?);
                if *negated {
                    (format!("!{asked}"), R_NOT)
                } else {
                    (asked, R_WHOLE)
                }
            }
            Expr::TextTest { op, left, value, .. } => {
                (text_test(*op, Self::argument(left, place)?, Self::argument(value, place)?), R_WHOLE)
            }
            Expr::Call { name, args, .. } if by_name(name, args) => {
                (format!("{} = {}", name.trim_start_matches(GIVEN_BY_NAME), Self::argument(&args[0], place)?), R_WHOLE)
            }
            Expr::Call { name, args, .. } => (Self::call(name, args, place)?, R_WHOLE),
            // **A key is a column named bare too** (2026-12-08, found by a
            // review): `rank([value])` and `matching(products, by [value])`
            // inside `where(...)` were written `value`, which R reads there
            // as the column being worked on.
            Expr::Window { key: Some(k), .. } if place == Place::Each && k.column.text == "value" => {
                return refuse(Language::R, VALUE_IN_EACH);
            }
            Expr::Matching { by, .. }
                if place == Place::Each && by.iter().any(|k| k.this.text == "value" || k.other.text == "value") =>
            {
                return refuse(Language::R, VALUE_IN_EACH);
            }
            Expr::Window { kind, key, .. } => (Self::window(*kind, key.as_ref())?, R_WHOLE),
            Expr::When { arms, otherwise, .. } => {
                let mut parts = Vec::new();
                for (test, answer) in arms {
                    parts.push(Self::argument(test, place)?);
                    parts.push(Self::argument(answer, place)?);
                }
                parts.push(match otherwise {
                    Some(fallback) => format!("otherwise = {}", Self::argument(fallback, place)?),
                    None => "otherwise = NA".to_string(),
                });
                (format!("when({})", parts.join(", ")), R_WHOLE)
            }
            Expr::Lookup { subject, pairs, otherwise, .. } => {
                let mut parts = vec![Self::argument(subject, place)?];
                for (from, to) in pairs {
                    parts.push(Self::argument(from, place)?);
                    parts.push(Self::argument(to, place)?);
                }
                parts.push(format!("otherwise = {}", Self::argument(otherwise, place)?));
                (format!("look_up({})", parts.join(", ")), R_WHOLE)
            }
            Expr::AcrossRow { agg, selector, value, .. } => (format!("{agg}({})", across::<R>(selector, value.as_deref())?), R_WHOLE),
            Expr::Rolling { agg, args, count, .. } => (
                format!("rolling({}, {})", Self::call(agg, args, place)?, Self::argument(count, place)?),
                R_WHOLE,
            ),
            Expr::Matching { other, by, .. } => (matching::<R>(other, by)?, R_WHOLE),
            Expr::Quantified { every, selector, test, .. } => (
                format!(
                    "{}({}, {})",
                    if *every { "where_every" } else { "where_any" },
                    Self::selector(selector)?,
                    Self::argument(test, Place::Each)?
                ),
                R_WHOLE,
            ),
        })
    }

    /// Two operands and the operator between them. The left one keeps its
    /// parentheses where it holds less tightly. The right one also keeps them
    /// where it holds the same, so `a - (b - c)` keeps its pair. R reads `a <
    /// b < c` as an error, so a comparison on either side of another keeps its
    /// pair as well.
    fn binary(left: &Expr, word: &str, right: &Expr, holds: u8, chained: bool, place: Place) -> Result<(String, u8), Unspellable> {
        let (l, lh) = Self::expr(left, place)?;
        let (r, rh) = Self::expr(right, place)?;
        let l = parenthesized(l, lh < holds || (chained && lh == holds));
        let r = parenthesized(r, rh <= holds);
        Ok((format!("{l} {word} {r}"), holds))
    }

    fn call(name: &str, args: &[Expr], place: Place) -> Spelled {
        if R_READS.contains(&name) {
            return refuse(
                Language::R,
                format!("R's binding reads a call to `{name}` as one of its own spellings, so a function of that name cannot be called"),
            );
        }
        let args = args.iter().map(|a| Self::argument(a, place)).collect::<Result<Vec<_>, _>>()?;
        Ok(format!("{}({})", Self::symbol(name)?, args.join(", ")))
    }

    fn window(kind: Window, key: Option<&SortKey>) -> Spelled {
        match (kind, key) {
            (Window::Rank, Some(k)) => ranked::<R>(k),
            (Window::RowNumber, None) => Ok("row_number()".to_string()),
            _ => refuse(Language::R, "`rank` takes the column to rank by, and `row_number` takes nothing"),
        }
    }

    fn selector_expr(e: &Expr) -> Result<(String, u8), Unspellable> {
        Ok(match e {
            Expr::Logic { op, left, right, .. } => {
                let (word, holds) = match op {
                    Logic::And => ("&", R_AND),
                    Logic::Or => ("|", R_OR),
                };
                let (l, lh) = Self::selector_expr(left)?;
                let (r, rh) = Self::selector_expr(right)?;
                (format!("{} {word} {}", parenthesized(l, lh < holds), parenthesized(r, rh <= holds)), holds)
            }
            Expr::Not { inner, .. } => {
                let (inner, holds) = Self::selector_expr(inner)?;
                (format!("!{}", parenthesized(inner, holds < R_WHOLE)), R_NOT)
            }
            Expr::TextTest { op, left, value, .. } => {
                (text_test(*op, Self::subject(left)?, Self::argument(value, Place::Row)?), R_WHOLE)
            }
            Expr::Compare { op: op @ (Compare::Is | Compare::IsNot), left, right, .. } => {
                let subject = Self::subject(left)?;
                let (value, holds) = Self::expr(right, Place::Row)?;
                (format!("{subject} {} {}", compared(*op), parenthesized(value, holds <= R_COMPARED)), R_COMPARED)
            }
            Expr::In { left, set, negated, .. } => {
                let values = set.iter().map(|v| Self::argument(v, Place::Row)).collect::<Result<Vec<_>, _>>()?;
                let asked = is_in(Self::subject(left)?, values);
                if *negated { (format!("!{asked}"), R_NOT) } else { (asked, R_WHOLE) }
            }
            _ => {
                return refuse(
                    Language::R,
                    "R's `where(...)` asks about a column's name or kind with `starts_with`, `ends_with`, `contains`, `is_in`, `==` and `!=`, joined by `&`, `|` and `!`, and reads nothing else there",
                )
            }
        })
    }

    /// What a question inside `where(...)` asks about. R reads only these:
    /// `name` or `kind`, or either one folded with `lower` or `upper`.
    fn subject(e: &Expr) -> Spelled {
        let word = |e: &Expr| match e {
            Expr::ColumnName { .. } => Some("name"),
            Expr::ColumnKind { .. } => Some("kind"),
            _ => None,
        };
        if let Some(w) = word(e) {
            return Ok(w.to_string());
        }
        if let Expr::Call { name, args, .. } = e {
            if let ("lower" | "upper", [inner]) = (name.as_str(), args.as_slice()) {
                if let Some(w) = word(inner) {
                    return Ok(format!("{name}({w})"));
                }
            }
        }
        refuse(
            Language::R,
            "R's `where(...)` asks its question of `name` or `kind`, or of either folded by `lower` or `upper`, written first",
        )
    }
}

impl Host for R {
    const LANGUAGE: Language = Language::R;

    fn column(name: &str) -> Spelled {
        Self::symbol(name)
    }

    fn several(mut items: Vec<String>) -> String {
        if items.len() == 1 {
            items.remove(0)
        } else {
            format!("c({})", items.join(", "))
        }
    }

    fn truth(value: bool) -> &'static str {
        if value {
            "TRUE"
        } else {
            "FALSE"
        }
    }

    fn text(value: &str) -> Spelled {
        if value.contains('\0') {
            return refuse(Language::R, "an R string cannot hold the character nought");
        }
        Ok(quoted(value))
    }

    /// **The binding names a table by the variable that holds it**, after
    /// turning every character the grammar cannot hold in a name into `_`.
    /// A name the parser read is made only of letters, digits and `_`, so it
    /// names itself. A name in parts, `shop.orders`, cannot be a variable.
    fn table(name: &str) -> Spelled {
        if name.contains('.') {
            return refuse(
                Language::R,
                format!("R names a table by the variable that holds it, and the binding reads a dot in a variable's name as `_`, so `{name}` cannot be named"),
            );
        }
        Self::symbol(name)
    }

    fn argument(e: &Expr, place: Place) -> Spelled {
        Ok(Self::expr(e, place)?.0)
    }

    fn selector(e: &Expr) -> Spelled {
        Ok(Self::selector_expr(e)?.0)
    }

    fn named(verb: &str, pairs: Vec<(&str, String)>) -> Spelled {
        let mut written = Vec::new();
        for (name, value) in pairs {
            if matches!(verb, "add" | "summarize") && name == "by" {
                return refuse(
                    Language::R,
                    format!("`by =` is where `{verb}` takes its groups, so a column it makes cannot be called `by`"),
                );
            }
            // **R matches an argument's name to the start of `.data`**, the
            // table's own argument, before anything reaches `...`. So `.d = 1`
            // is the table.
            if !name.is_empty() && ".data".starts_with(name) {
                return refuse(
                    Language::R,
                    format!("R matches `{name} =` to the table's own argument, `.data`, so a column cannot be called `{name}` in `{verb}`"),
                );
            }
            written.push(format!("{} = {value}", Self::symbol(name)?));
        }
        Ok(written.join(", "))
    }

    fn count(n: u64) -> Spelled {
        if n > 1 << 53 {
            return refuse(Language::R, format!("R holds {n} as a double, which is exact for whole numbers only up to 9007199254740992"));
        }
        Ok(n.to_string())
    }
}

// ---------------------------------------------------------------------------
// Python and Julia
// ---------------------------------------------------------------------------

struct Python;
struct Julia;

/// A language that names a column `col.revenue`, and works out what it is told
/// of two written values itself. **Python and Julia write one expression
/// alike**, but for the words here.
trait Dotted: Host {
    const NOT: char;
    /// The written absent value.
    const MISSING: &'static str;
    /// Whether that value, handed to an argument that may be left out, says that
    /// it was.
    const LEFT_OUT: bool;
    /// How tightly `|` and `&` hold what stands beside them, among the levels
    /// below.
    const OR: u8;
    const AND: u8;
    /// What no variable can be called.
    const KEYWORDS: &'static [&'static str];
}

impl Dotted for Python {
    const NOT: char = '~';
    const MISSING: &'static str = "None";
    const LEFT_OUT: bool = true;
    const OR: u8 = 2;
    const AND: u8 = 3;
    const KEYWORDS: &'static [&'static str] = PYTHON_KEYWORDS;
}

/// Julia reads `|` as it reads `+`, and `&` as it reads `*`.
impl Dotted for Julia {
    const NOT: char = '!';
    const MISSING: &'static str = "missing";
    const LEFT_OUT: bool = false;
    const OR: u8 = SUM;
    const AND: u8 = PRODUCT;
    const KEYWORDS: &'static [&'static str] = JULIA_KEYWORDS;
}

const PYTHON_KEYWORDS: &[&str] = &[
    "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class", "continue",
    "def", "del", "elif", "else", "except", "finally", "for", "from", "global", "if", "import",
    "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while",
    "with", "yield",
];

const JULIA_KEYWORDS: &[&str] = &[
    "baremodule", "begin", "break", "catch", "const", "continue", "do", "else", "elseif", "end",
    "export", "false", "finally", "for", "function", "global", "if", "import", "let", "local",
    "macro", "module", "public", "quote", "return", "struct", "true", "try", "using", "while",
];

/// How tightly each operator holds what stands beside it. `&` and `|` sit above
/// the comparisons in both languages, so a comparison joined by them keeps its
/// parentheses.
const COMPARED: u8 = 1;
const SUM: u8 = 4;
const PRODUCT: u8 = 5;
const SIGN: u8 = 6;
const WHOLE: u8 = 9;

/// A value the language holds itself, and works out itself. It computes any
/// operator between two of these before god is handed anything.
fn plain(e: &Expr) -> bool {
    match e {
        Expr::Text { .. } | Expr::Whole { .. } | Expr::Decimal { .. } | Expr::Truth { .. } | Expr::Missing { .. } => true,
        Expr::Arithmetic { left, right, .. } | Expr::Compare { left, right, .. } | Expr::Logic { left, right, .. } => {
            plain(left) && plain(right)
        }
        Expr::Not { inner, .. } => plain(inner),
        _ => false,
    }
}

fn worked_out(language: Language, e: &Expr) -> Unspellable {
    Unspellable {
        language,
        reason: format!(
            "{language} works out `{}` itself, from values written in it, before god is handed anything, so the grammar is handed only the answer",
            god::expr(e)
        ),
    }
}

/// Whether this asks something of its two sides, as `a > b` and `a & b` do.
fn asks(e: &Expr) -> bool {
    matches!(e, Expr::Compare { .. } | Expr::Logic { .. })
}

/// An expression as Python and Julia write one, and how tightly it holds.
struct Written<H>(std::marker::PhantomData<H>);

impl<H: Dotted> Written<H> {
    fn expr(e: &Expr) -> Result<(String, u8), Unspellable> {
        Ok(match e {
            Expr::Column(n) => (H::column(&n.text)?, WHOLE),
            Expr::ColumnValue { .. } => ("value".to_string(), WHOLE),
            Expr::ColumnName { .. } => ("name".to_string(), WHOLE),
            Expr::ColumnKind { .. } => ("kind".to_string(), WHOLE),
            Expr::Text { value, .. } => (H::text(value)?, WHOLE),
            Expr::Whole { value, .. } => (value.to_string(), if *value < 0 { SIGN } else { WHOLE }),
            Expr::Decimal { value, .. } => match decimal(*value) {
                Some(d) => (d, if *value < 0.0 { SIGN } else { WHOLE }),
                None => return refuse(H::LANGUAGE, "the grammar has no digits for a number that is not finite"),
            },
            Expr::Truth { value, .. } => (H::truth(*value).to_string(), WHOLE),
            Expr::Missing { .. } => (H::MISSING.to_string(), WHOLE),

            // **A minus sign before a written number is the one sum the
            // language works out that comes back as written.** `-5` is the
            // number -5 to it, and the binding writes it `-5`, which the
            // grammar reads as the sign again.
            Expr::Arithmetic { op: Arith::Subtract, left, right, .. } if matches!(**left, Expr::Whole { value: 0, .. }) => {
                let number = matches!(**right, Expr::Whole { value, .. } if value >= 0)
                    || matches!(**right, Expr::Decimal { value, .. } if value >= 0.0);
                if plain(right) && !number {
                    return Err(worked_out(H::LANGUAGE, e));
                }
                let (inner, holds) = Self::expr(right)?;
                (format!("-{}", parenthesized(inner, holds < WHOLE)), SIGN)
            }
            Expr::Arithmetic { op, left, right, .. } => {
                if plain(left) && plain(right) {
                    return Err(worked_out(H::LANGUAGE, e));
                }
                let holds = match op {
                    Arith::Add | Arith::Subtract => SUM,
                    Arith::Multiply | Arith::Divide => PRODUCT,
                };
                Self::binary(left, &op.to_string(), right, holds)?
            }
            // **A comparison keeps its parentheses beside another and beside
            // `&` or `|`.** Both languages read `a < b < c` as two comparisons,
            // and `a & b == c` as `(a & b) == c`, which is right, but a reader
            // takes it the other way.
            Expr::Compare { left, right, .. } if is_hole(left) || is_hole(right) => {
                return refuse(H::LANGUAGE, COMPARED_TO_A_HOLE)
            }
            Expr::Compare { op, left, right, .. } => {
                if plain(left) && plain(right) {
                    return Err(worked_out(H::LANGUAGE, e));
                }
                let (l, _) = Self::expr(left)?;
                let (r, _) = Self::expr(right)?;
                (format!("{} {} {}", parenthesized(l, asks(left)), compared(*op), parenthesized(r, asks(right))), COMPARED)
            }
            Expr::Logic { op, left, right, .. } => {
                if plain(left) && plain(right) {
                    return Err(worked_out(H::LANGUAGE, e));
                }
                match op {
                    Logic::And => Self::binary(left, "&", right, H::AND)?,
                    Logic::Or => Self::binary(left, "|", right, H::OR)?,
                }
            }
            // `~True` is -2 to Python and `!true` is `false` to Julia, so a
            // written value has no `not` here.
            Expr::Not { inner, .. } => {
                if plain(inner) {
                    return Err(worked_out(H::LANGUAGE, e));
                }
                let (inner, holds) = Self::expr(inner)?;
                (format!("{}{}", H::NOT, parenthesized(inner, holds < WHOLE)), SIGN)
            }
            Expr::In { left, set, negated, .. } => {
                let values = set.iter().map(|v| Self::argument(v)).collect::<Result<Vec<_>, _>>()?;
                let asked = is_in(Self::argument(left)?, values);
                if *negated {
                    (format!("{}{asked}", H::NOT), SIGN)
                } else {
                    (asked, WHOLE)
                }
            }
            Expr::IsMissing { inner, negated, .. } => {
                let asked = format!("is_missing({})", Self::argument(inner)?);
                if *negated {
                    (format!("{}{asked}", H::NOT), SIGN)
                } else {
                    (asked, WHOLE)
                }
            }
            Expr::TextTest { op, left, value, .. } => {
                (text_test(*op, Self::argument(left)?, Self::argument(value)?), WHOLE)
            }
            Expr::Call { name, args, .. } if by_name(name, args) => {
                (format!("{} = {}", name.trim_start_matches(GIVEN_BY_NAME), Self::argument(&args[0])?), WHOLE)
            }
            Expr::Call { name, args, .. } => (Self::call(name, args)?, WHOLE),
            Expr::Window { kind, key, .. } => (
                match (kind, key) {
                    (Window::Rank, Some(k)) => ranked::<H>(k)?,
                    (Window::RowNumber, None) => "row_number()".to_string(),
                    _ => return refuse(H::LANGUAGE, "`rank` takes the column to rank by, and `row_number` takes nothing"),
                },
                WHOLE,
            ),
            Expr::When { arms, otherwise, .. } => {
                let mut parts = Vec::new();
                for (test, answer) in arms {
                    // The binding takes a question, and Python's a truth written
                    // out. In Julia `:a == 1` is `false` before god sees it, so a
                    // truth is taken for a column that was not named.
                    if plain(test) && !(H::LANGUAGE == Language::Python && matches!(test, Expr::Truth { .. })) {
                        return refuse(
                            H::LANGUAGE,
                            format!("{}'s `when` asks a question first, and `{}` is a value rather than a question", H::LANGUAGE, god::expr(test)),
                        );
                    }
                    parts.push(Self::argument(test)?);
                    parts.push(Self::argument(answer)?);
                }
                let missing = Expr::Missing { span: e.span() };
                parts.push(format!("otherwise = {}", Self::argument(otherwise.as_deref().unwrap_or(&missing))?));
                (format!("when({})", parts.join(", ")), WHOLE)
            }
            Expr::Lookup { subject, pairs, otherwise, .. } => {
                let mut parts = vec![Self::argument(subject)?];
                for (from, to) in pairs {
                    parts.push(Self::argument(from)?);
                    parts.push(Self::argument(to)?);
                }
                parts.push(format!("otherwise = {}", Self::argument(otherwise)?));
                (format!("look_up({})", parts.join(", ")), WHOLE)
            }
            Expr::AcrossRow { agg, selector, value, .. } => (format!("{agg}({})", across::<H>(selector, value.as_deref())?), WHOLE),
            Expr::Rolling { agg, args, count, .. } => (
                format!("rolling({}, {})", Self::call(agg, args)?, Self::argument(count)?),
                WHOLE,
            ),
            Expr::Matching { other, by, .. } => (matching::<H>(other, by)?, WHOLE),
            Expr::Quantified { every, selector, test, .. } => {
                if plain(test) {
                    return refuse(
                        H::LANGUAGE,
                        "`where_any` and `where_every` take the question to ask of each column as an expression of god's, with `value` in it",
                    );
                }
                (
                    format!(
                        "{}({}, {})",
                        if *every { "where_every" } else { "where_any" },
                        H::selector(selector)?,
                        Self::argument(test)?
                    ),
                    WHOLE,
                )
            }
        })
    }

    fn binary(left: &Expr, word: &str, right: &Expr, holds: u8) -> Result<(String, u8), Unspellable> {
        let (l, lh) = Self::expr(left)?;
        let (r, rh) = Self::expr(right)?;
        Ok((format!("{} {word} {}", parenthesized(l, lh < holds), parenthesized(r, rh <= holds)), holds))
    }

    /// **The language calls the function by its name, so the name has to be one
    /// of god's.** The count of arguments has to be one it takes, too, because
    /// any other count is refused before god is handed the call.
    fn call(name: &str, args: &[Expr]) -> Spelled {
        let language = H::LANGUAGE;
        let Some(function) = vocabulary::lookup(name) else {
            return refuse(language, format!("god has no function called `{name}` for {language} to call"));
        };
        if !function.arity.accepts(args.len()) {
            return refuse(
                language,
                format!("{language} refuses a call to `{name}` with {} arguments before god is handed it", args.len()),
            );
        }
        // `log(x, None)` and `characters_from(x, 2, None)` are the last argument
        // left out, in Python, which is another sentence.
        if H::LEFT_OUT
            && matches!((name, args.len()), ("log", 2) | ("characters_from", 3))
            && matches!(args.last(), Some(Expr::Missing { .. }))
        {
            return refuse(
                language,
                format!("`{}` as the last argument of `{name}` is that argument left out in {language}, which is another sentence", H::MISSING),
            );
        }
        let args = args.iter().map(Self::argument).collect::<Result<Vec<_>, _>>()?;
        Ok(format!("{name}({})", args.join(", ")))
    }

    fn argument(e: &Expr) -> Spelled {
        Ok(Self::expr(e)?.0)
    }

    /// **The binding names a table by the variable that holds it**, looked up
    /// where the caller is. So a table's name has to be one a variable can have.
    fn table(name: &str) -> Spelled {
        let language = H::LANGUAGE;
        if name.contains('.') {
            return refuse(
                language,
                format!("{language} names a table by the variable that holds it, and `{name}` is not a variable's name"),
            );
        }
        if H::KEYWORDS.contains(&name) {
            return refuse(language, format!("`{name}` is a {language} keyword, so no variable can hold a table by that name"));
        }
        // **The binding skips a name with a leading underscore** when it looks
        // for the variable holding a table, as Python's own tools do, so
        // `_sales` came back as `table` (2026-12-08, found by a review).
        if name.starts_with('_') {
            return refuse(
                language,
                format!("god finds a table by the variable that holds it and passes over a name starting with `_`, so `{name}` would come back as `table`"),
            );
        }
        // **A table held by one of god's own names stands where god's is
        // meant** (2026-12-08, found by a review): `total >> summarize(t =
        // total(col.x))` calls the table. Both languages have one namespace for
        // the two, so every name this printer writes is refused. R looks a
        // call's name up among functions only, and keeps it.
        if vocabulary::VERBS.contains(&name) || vocabulary::lookup(name).is_some() || WRITTEN_TOO.contains(&name) {
            return refuse(
                language,
                format!("`{name}` is one of god's names in {language}, so a table held in a variable by that name would stand where god's `{name}` is meant"),
            );
        }
        Ok(name.to_string())
    }

    /// **`where(...)` takes one of god's expressions.** `name`, `kind` and
    /// `value` are objects of the binding's own, so any question can be
    /// written with them. A value the language holds itself cannot.
    fn selector(e: &Expr) -> Spelled {
        if plain(e) {
            return refuse(
                H::LANGUAGE,
                "`where(...)` takes a question about a column's name, like `starts_with(name, \"q\")`, and a written value is not one",
            );
        }
        Self::argument(e)
    }

    fn question(e: &Expr, place: Place) -> Spelled {
        if plain(e) {
            // Python's `keep(True)` is a sentence. Anything else written out is
            // refused by `keep`, and `where` takes only god's expressions. A sum
            // of written values is told as one: the language works it out first.
            if H::LANGUAGE == Language::Python && place == Place::Row && matches!(e, Expr::Truth { .. }) {
                return Self::argument(e);
            }
            Self::expr(e)?;
            return refuse(
                H::LANGUAGE,
                match place {
                    Place::Row => format!("`keep` takes a question about each row, and `{}` is a value rather than a question", god::expr(e)),
                    Place::Each => "`where(...)` takes what to make of each column as an expression of god's, with `value` in it".to_string(),
                },
            );
        }
        Self::argument(e)
    }

    /// Named arguments, joined by `write`, which writes some pairs that stand
    /// together. A name twice is refused, and so is one that means the grouping.
    fn named<'a>(verb: &str, pairs: &[(&'a str, String)], grouping: &str) -> Result<(), Unspellable> {
        let mut seen: Vec<&'a str> = Vec::new();
        for (name, _) in pairs {
            if matches!(verb, "add" | "summarize") && *name == "by" {
                return refuse(H::LANGUAGE, format!("{grouping} is where `{verb}` takes its groups, so a column it makes cannot be called `by`"));
            }
            if seen.contains(name) {
                return refuse(H::LANGUAGE, format!("{} takes each keyword once in a call, so `{verb}` cannot be handed `{name}` twice", H::LANGUAGE));
            }
            seen.push(name);
        }
        Ok(())
    }
}

impl Python {
    /// A name Python can write after `col.`. A real column whose name starts
    /// with `__`, `_ipython_` or `_repr_` is refused there. The binding lets
    /// those probes miss, so notebook frontends are not misled.
    fn attribute(name: &str) -> bool {
        identifier(name)
            && !PYTHON_KEYWORDS.contains(&name)
            && !name.starts_with("__")
            && !name.starts_with("_ipython_")
            && !name.starts_with("_repr_")
    }
}

impl Host for Python {
    const LANGUAGE: Language = Language::Python;

    fn column(name: &str) -> Spelled {
        Ok(if Self::attribute(name) { format!("col.{name}") } else { format!("col[{}]", quoted(name)) })
    }

    fn several(items: Vec<String>) -> String {
        listed(items)
    }

    fn truth(value: bool) -> &'static str {
        if value {
            "True"
        } else {
            "False"
        }
    }

    fn text(value: &str) -> Spelled {
        Ok(quoted(value))
    }

    fn table(name: &str) -> Spelled {
        Written::<Self>::table(name)
    }

    fn argument(e: &Expr, _place: Place) -> Spelled {
        Written::<Self>::argument(e)
    }

    fn selector(e: &Expr) -> Spelled {
        Written::<Self>::selector(e)
    }

    fn question(e: &Expr, place: Place) -> Spelled {
        Written::<Self>::question(e, place)
    }

    /// Keyword arguments. A name Python cannot write as a keyword goes in a
    /// `**{...}` beside the others, the way a reader writes one.
    fn named(verb: &str, pairs: Vec<(&str, String)>) -> Spelled {
        Written::<Self>::named(verb, &pairs, "`by=`, `**{\"by\": ...}` included,")?;
        let mut written = Vec::new();
        let mut unpacked: Vec<String> = Vec::new();
        for (name, value) in pairs {
            if identifier(name) && !PYTHON_KEYWORDS.contains(&name) {
                if !unpacked.is_empty() {
                    written.push(format!("**{{{}}}", unpacked.join(", ")));
                    unpacked.clear();
                }
                written.push(format!("{name} = {value}"));
            } else {
                unpacked.push(format!("{}: {value}", quoted(name)));
            }
        }
        if !unpacked.is_empty() {
            written.push(format!("**{{{}}}", unpacked.join(", ")));
        }
        Ok(written.join(", "))
    }

    fn count(n: u64) -> Spelled {
        Ok(n.to_string())
    }
}

impl Host for Julia {
    const LANGUAGE: Language = Language::Julia;

    /// Julia reads any word after `col.`, one of its own among them, but for the
    /// two that are values.
    fn column(name: &str) -> Spelled {
        Ok(if identifier(name) && !matches!(name, "true" | "false") {
            format!("col.{name}")
        } else {
            format!("col[{}]", Self::text(name)?)
        })
    }

    fn several(items: Vec<String>) -> String {
        listed(items)
    }

    fn truth(value: bool) -> &'static str {
        if value {
            "true"
        } else {
            "false"
        }
    }

    /// A `$` in a Julia text begins a value to put there.
    fn text(value: &str) -> Spelled {
        Ok(quoted(value).replace('$', "\\$"))
    }

    fn table(name: &str) -> Spelled {
        Written::<Self>::table(name)
    }

    fn argument(e: &Expr, _place: Place) -> Spelled {
        Written::<Self>::argument(e)
    }

    fn selector(e: &Expr) -> Spelled {
        Written::<Self>::selector(e)
    }

    fn question(e: &Expr, place: Place) -> Spelled {
        Written::<Self>::question(e, place)
    }

    /// Named arguments. A name that Julia cannot write bare is `var"unit cost"`.
    fn named(verb: &str, pairs: Vec<(&str, String)>) -> Spelled {
        Written::<Self>::named(verb, &pairs, "`by =`")?;
        let bare = |name: &str| identifier(name) && !JULIA_KEYWORDS.contains(&name);
        let written = pairs.iter().map(|(name, value)| {
            format!("{} = {value}", if bare(name) { name.to_string() } else { format!("var{}", raw(name)) })
        });
        Ok(written.collect::<Vec<_>>().join(", "))
    }

    fn count(n: u64) -> Spelled {
        Ok(n.to_string())
    }
}

/// One of something bare, or several in brackets.
fn listed(mut items: Vec<String>) -> String {
    if items.len() == 1 {
        items.remove(0)
    } else {
        format!("[{}]", items.join(", "))
    }
}

/// A name between quotes where Julia reads nothing in it but the quotes, as in
/// `var"unit cost"`. A backslash is itself there, unless a quote comes after it.
fn raw(name: &str) -> String {
    let mut out = String::from('"');
    let mut slashes = 0;
    for c in name.chars() {
        if c == '"' {
            out.push_str(&"\\".repeat(slashes + 1));
        }
        slashes = if c == '\\' { slashes + 1 } else { 0 };
        out.push(c);
    }
    out.push_str(&"\\".repeat(slashes));
    out.push('"');
    out
}

fn compared(op: Compare) -> &'static str {
    match op {
        Compare::Is => "==",
        Compare::IsNot => "!=",
        Compare::Less => "<",
        Compare::LessOrEqual => "<=",
        Compare::Greater => ">",
        Compare::GreaterOrEqual => ">=",
    }
}

// **The five questions are written one way in every language** (2026-12-22):
// `contains(product, "dge")` in R and `contains(col.product, "dge")` in Python,
// so the two differ in how a column is named and in nothing else. Until then R
// was written `grepl("dge", product, fixed = TRUE)` and Python
// `col.product.contains("dge")`, three shapes for one question.

/// A text test: `starts_with`, `ends_with` or `contains`.
fn text_test(op: TextOp, subject: String, value: String) -> String {
    format!("{}({subject}, {value})", op.function())
}

/// Whether a value is one of a set, whose values follow it.
fn is_in(subject: String, values: Vec<String>) -> String {
    format!("is_in({subject}, {})", values.join(", "))
}
