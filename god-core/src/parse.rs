//! Text to a plan.
//!
//! **There is one parser, and that is the point.** A grammar spelled natively in
//! each host needs machinery to prove the hosts still agree; a grammar that is
//! one text read by one parser cannot disagree with itself, so the machinery has
//! nothing to do. Every host hands the same characters to this function.
//!
//! The delimiters each do exactly one job, and between them they remove every
//! collision a grammar of this kind normally has to legislate around:
//!
//! | | Means |
//! |---|---|
//! | `[ … ]` | a column, or a list of columns |
//! | `" … "` | a text value |
//! | `( … )` | a group, and a name in front of one applies that name to it |
//! | `{ … }` | a set of values to match |
//!
//! **Inside `[ ]` it is a column, always. Outside, it is grammar.** That single
//! rule is why a column may be called `sort`, or `then`, or `total`, with no
//! backtick, no escape word, and no list of names anyone is forbidden to use.
//!
//! `( )` grouping and `( )` around a function's arguments are one job rather than
//! two: the brackets delimit a sub-expression, and a name written in front of
//! them applies that name to what is inside.

pub(crate) mod chosen;
mod lists;

use crate::diagnostic::{nearest, Diagnostic};
use crate::plan::*;
use crate::vocabulary::{self, FLOW_WORD};
use lists::Listed;

pub fn parse(source: &str) -> Result<Plan, Diagnostic> {
    let tokens = lex(source)?;
    Parser { tokens, at: 0, source, loose: false, unfinished: false }.plan()
}

/// The steps behind the one that `at` is in, with the `then` in front of them. `None` where it is the last.
pub(crate) fn steps_behind(source: &str, at: Span) -> Option<&str> {
    let tokens = lex(source).ok()?;
    let then = tokens.iter().find(|t| t.span.start > at.start && matches!(&t.tok, Tok::Word(w) if w == FLOW_WORD))?;
    source.get(then.span.start..)
}

/// The step whose verb stands at `at`, with `verb` in its place. `None` where nothing stands behind the verb.
pub(crate) fn step_from(source: &str, at: Span, verb: &str) -> Option<String> {
    let tokens = lex(source).ok()?;
    let first = tokens.iter().position(|t| t.span.start == at.start)?;
    let behind = tokens[first + 1..].iter().take_while(|t| !matches!(&t.tok, Tok::Word(w) if w == FLOW_WORD)).last()?.span;
    Some(format!("{verb}{}", &source[at.start + at.len..behind.start + behind.len]))
}

/// A `transmute` at `at`, as the step that makes its values and all its columns in their order: `[id], [x] as [price] * 2` is
/// `add [x] as [price] * 2` and `[id, x]`. `None` where a value has no name.
pub(crate) fn kept_and_made(source: &str, at: Span) -> Option<(String, String)> {
    let tokens = lex(source).ok()?;
    let at = tokens.iter().position(|t| t.span.start == at.start)?;
    let behind = Parser { tokens, at, source, loose: false, unfinished: false }.behind();
    let columns = behind.columns.filter(|columns| lex(columns).is_ok_and(|read| read.len() == 1))?;
    let by = behind.by.map(|keys| format!(" by {keys}")).unwrap_or_default();
    let step = behind.made.map_or_else(|| format!("pick {columns}"), |made| format!("add {made}{by}"));
    Some((step, columns))
}

/// The value that an example writes, read back.
pub(crate) fn value_in(example: &str) -> Option<Expr> {
    let mut parser = Parser { tokens: lex(example).ok()?, at: 0, source: example, loose: false, unfinished: false };
    let value = parser.expression().ok()?;
    (parser.at == parser.tokens.len()).then_some(value)
}

// ---------------------------------------------------------------------------
// Words and marks
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Word(String),
    /// `[a]` or `[a, b]`. Read whole by the lexer, because what is inside the
    /// brackets is a name exactly as written and must not be tokenized as
    /// grammar — that is what lets a column be called `then`.
    Columns(Vec<Name>),
    Text(String),
    Whole(i64),
    Decimal(f64),
    Plus,
    Minus,
    Star,
    Slash,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
    OpenParen,
    CloseParen,
    OpenBrace,
    CloseBrace,
    Comma,
    /// The separator between the parts of a qualified table name.
    ///
    /// **It is a token rather than part of a word, and that is the whole
    /// design.** A dot joins names only where a *table* is named: the head of a
    /// pipeline, `join`, `add_rows` and `matching`. Those four positions read a
    /// name rather than an expression, so nothing about `.` leaks into the
    /// expression grammar, and `[a.b]` or `total(x.y)` is refused exactly as it
    /// was before. Lexing `a.b` as one word would have given the dot a meaning
    /// everywhere.
    Dot,
    /// Between a name and a value in a call of another library's function, and nowhere else.
    Equals,
}

#[derive(Debug, Clone)]
struct Token {
    tok: Tok,
    span: Span,
}

/// What stands where a value belongs, and is none.
const A_VALUE_BELONGS: &str = "a value belongs here: a column in brackets, a number, or text in double quotes";

fn lex(source: &str) -> Result<Vec<Token>, Diagnostic> {
    let bytes: Vec<char> = source.chars().collect();
    // Byte offset of each character, so a span is a byte range into the original
    // string and non-ASCII column names do not shift the caret.
    let offsets: Vec<usize> = source.char_indices().map(|(i, _)| i).collect();
    let byte_at = |i: usize| offsets.get(i).copied().unwrap_or(source.len());

    let mut out: Vec<Token> = Vec::new();
    let mut i = 0;
    // For each `(` still open, whether it belongs to a function the grammar has not.
    let mut theirs: Vec<bool> = Vec::new();

    while i < bytes.len() {
        let c = bytes[i];

        if c.is_whitespace() {
            i += 1;
            continue;
        }

        // A comment runs to the end of the line. `#` is the one host-neutral
        // comment mark: R and Python already agree on it, and SQL's `--` would
        // collide with a minus.
        if c == '#' {
            while i < bytes.len() && bytes[i] != '\n' {
                i += 1;
            }
            continue;
        }

        let start = byte_at(i);

        if c == '[' {
            let open = i;
            i += 1;
            let mut names = Vec::new();
            let mut piece_start = i;
            let mut closed = false;
            while i < bytes.len() {
                match bytes[i] {
                    // **A quoted piece is a name exactly as written** (§2.3):
                    // spaces, commas and brackets inside the quotes are the
                    // name's own, so `["price (USD, net)"]` is one column.
                    // Only a piece that *begins* with a quote is one, which
                    // leaves `[say "hi"]` the column it always was.
                    '"' if bytes[piece_start..i].iter().all(|c| c.is_whitespace()) => {
                        let quote = i;
                        i += 1;
                        while i < bytes.len() && bytes[i] != '"' {
                            i += 1;
                        }
                        if i == bytes.len() {
                            return Err(Diagnostic::illegal(
                                "this quoted name is never closed. Add a `\"` after the column's name, before the `]`",
                                Span::new(byte_at(quote), 1),
                            ));
                        }
                        let text = source[byte_at(quote + 1)..byte_at(i)].to_string();
                        let span = Span::new(byte_at(quote), byte_at(i + 1) - byte_at(quote));
                        i += 1;
                        while i < bytes.len() && bytes[i].is_whitespace() {
                            i += 1;
                        }
                        match bytes.get(i) {
                            Some(',') | Some(']') => {}
                            Some(_) => {
                                return Err(Diagnostic::illegal(
                                    "a quoted name ends at its second `\"`, and is the whole of its place in the bracket. Follow it with `]`, or with `,` and the next name. A name that needs quotes and holds a `\"` of its own cannot be written in a bracket at all: rename that column in R, Python or Julia before the pipeline",
                                    Span::new(byte_at(i), 1),
                                ));
                            }
                            None => break,
                        }
                        names.push(Name { text, span });
                        let last = bytes[i] == ']';
                        i += 1;
                        if last {
                            closed = true;
                            break;
                        }
                        piece_start = i;
                    }
                    ']' => {
                        push_name(&bytes, &offsets, source, piece_start, i, &mut names);
                        closed = true;
                        i += 1;
                        break;
                    }
                    ',' => {
                        push_name(&bytes, &offsets, source, piece_start, i, &mut names);
                        i += 1;
                        piece_start = i;
                    }
                    '[' => {
                        return Err(Diagnostic::illegal(
                            "a column bracket cannot contain another one. Write `[name]`, and separate several names with commas: `[a, b]`",
                            Span::new(byte_at(i), 1),
                        ));
                    }
                    _ => i += 1,
                }
            }
            if !closed {
                return Err(Diagnostic::illegal(
                    "this column bracket is never closed. Add a `]` after the column name",
                    Span::new(byte_at(open), 1),
                ));
            }
            if names.iter().any(|n| n.text.is_empty()) {
                return Err(Diagnostic::illegal(
                    "a column bracket is empty. Write the column's name between the brackets",
                    Span::new(start, byte_at(i) - start),
                ));
            }
            out.push(Token { tok: Tok::Columns(names), span: Span::new(start, byte_at(i) - start) });
            continue;
        }

        if c == '"' {
            i += 1;
            let mut value = String::new();
            let mut closed = false;
            while i < bytes.len() {
                if bytes[i] == '"' {
                    closed = true;
                    i += 1;
                    break;
                }
                value.push(bytes[i]);
                i += 1;
            }
            if !closed {
                return Err(Diagnostic::illegal(
                    "this text value is never closed. Add a `\"` at the end of it",
                    Span::new(start, 1),
                ));
            }
            out.push(Token { tok: Tok::Text(value), span: Span::new(start, byte_at(i) - start) });
            continue;
        }

        if c.is_ascii_digit() {
            let mut seen_dot = false;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || (bytes[i] == '.' && !seen_dot)) {
                if bytes[i] == '.' {
                    seen_dot = true;
                }
                i += 1;
            }
            let raw = &source[start..byte_at(i)];
            let tok = if seen_dot {
                Tok::Decimal(raw.parse::<f64>().map_err(|_| {
                    Diagnostic::illegal(
                        format!("`{raw}` is not a number the grammar can read. Write digits and at most one point: `10`, or `10.5`"),
                        Span::new(start, byte_at(i) - start),
                    )
                })?)
            } else {
                Tok::Whole(raw.parse::<i64>().map_err(|_| {
                    Diagnostic::illegal(
                        format!("`{raw}` is too large a whole number to read"),
                        Span::new(start, byte_at(i) - start),
                    )
                })?)
            };
            out.push(Token { tok, span: Span::new(start, byte_at(i) - start) });
            continue;
        }

        if c.is_alphabetic() || c == '_' {
            while i < bytes.len() && (bytes[i].is_alphanumeric() || bytes[i] == '_') {
                i += 1;
            }
            let word = source[start..byte_at(i)].to_string();
            out.push(Token { tok: Tok::Word(word), span: Span::new(start, byte_at(i) - start) });
            continue;
        }

        match c {
            '(' => theirs.push(match out.as_slice() {
                // Behind a dot the word is another library's, whatever it says: `np.median(`.
                [.., Token { tok: Tok::Dot, .. }, Token { tok: Tok::Word(_), .. }] => true,
                // `names(sort(table(shop), decreasing = TRUE))`: a verb's name inside another library's call is that library's.
                // R's `any(sky == "fog", na.rm = TRUE)` is a call, and the grammar's own `any` is none.
                [.., Token { tok: Tok::Word(w), .. }] => w == "any" || !vocabulary::is_ours(w) || (vocabulary::VERBS.contains(&w.as_str()) && theirs.last() == Some(&true)),
                _ => false,
            }),
            ')' => {
                theirs.pop();
            }
            _ => {}
        }
        let (tok, width) = match c {
            '+' => (Tok::Plus, 1),
            '-' => (Tok::Minus, 1),
            '*' => (Tok::Star, 1),
            '/' => (Tok::Slash, 1),
            '(' => (Tok::OpenParen, 1),
            ')' => (Tok::CloseParen, 1),
            '{' => (Tok::OpenBrace, 1),
            '}' => (Tok::CloseBrace, 1),
            ',' => (Tok::Comma, 1),
            // Only the four places that name a table join across one. Anywhere
            // else the parser reports it, and it says the same thing the lexer
            // used to.
            '.' => (Tok::Dot, 1),
            '<' if bytes.get(i + 1) == Some(&'>') => {
                return Err(Diagnostic::illegal(
                    "the grammar writes this as the words `is not`, so that one spelling works in every language. Write `is not` instead of `<>`",
                    Span::new(start, 2),
                ));
            }
            '<' if bytes.get(i + 1) == Some(&'=') => (Tok::LessOrEqual, 2),
            '>' if bytes.get(i + 1) == Some(&'=') => (Tok::GreaterOrEqual, 2),
            '<' => (Tok::Less, 1),
            '>' => (Tok::Greater, 1),
            // **Another library's function gives an argument by name** (2026-12-26),
            // `lag([price], default = 0)`. It is read, so that the message about `lag` can
            // hold the reader's `0`. Everywhere else `=` is the reader's `is`.
            '=' if theirs.last() == Some(&true) && bytes.get(i + 1) != Some(&'=') && names_an_argument(&out) => (Tok::Equals, 1),
            '=' if bytes.get(i + 1) != Some(&'=') && gives_a_value(&out) => {
                return Err(Diagnostic::illegal("a column is given its value with the word `as`. Write `as` instead of `=`", Span::new(start, 1)));
            }
            '=' => {
                return Err(Diagnostic::illegal(
                    "the grammar writes equality as the word `is`, so that one spelling works in every language. Write `is` instead of `=`",
                    Span::new(start, 1),
                ));
            }
            '!' => {
                return Err(Diagnostic::illegal(
                    "the grammar writes negation as the word `not`. Write `is not` instead of `!=`, and `not` instead of `!`",
                    Span::new(start, 1),
                ));
            }
            '&' | '|' => {
                let word = if c == '&' { "and" } else { "or" };
                return Err(Diagnostic::illegal(
                    format!("the grammar writes this as the word `{word}`, so that one spelling works in every language"),
                    Span::new(start, 1),
                ));
            }
            // SQL writes text in single quotes and Python accepts either, so
            // this is the habit most likely to arrive from somewhere else. The
            // grammar takes one spelling and only one — two ways to write a text
            // value is exactly what Law 2 refuses — so the message names the one
            // it takes and, where it can, hands back the same value spelled
            // correctly.
            '\'' => {
                let closing = bytes[i + 1..].iter().position(|&b| b == '\'');
                let suggestion = match closing {
                    Some(n) => {
                        let value: String = bytes[i + 1..i + 1 + n].iter().collect();
                        format!(" Write `\"{value}\"`")
                    }
                    None => " Write `\"…\"`".to_string(),
                };
                // **Under the whole value, both quotes included**, because the
                // example is the whole value: under the first quote alone,
                // `'West'` followed read `"West"West'`.
                let reach = match closing {
                    Some(n) => byte_at(i + n + 2) - start,
                    None => 1,
                };
                return Err(Diagnostic::illegal(
                    format!(
                        "the grammar writes a text value with double quotes, and only double quotes, so there is one spelling rather than two.{suggestion}"
                    ),
                    Span::new(start, reach),
                ));
            }
            _ => {
                return Err(Diagnostic::illegal(
                    format!("`{c}` means nothing in the grammar. A column goes in brackets, a text value in double quotes, and a set in braces"),
                    Span::new(start, c.len_utf8()),
                ));
            }
        };
        i += width;
        out.push(Token { tok, span: Span::new(start, byte_at(i) - start) });
    }

    Ok(out)
}

/// The spelling a person arrived with, and the one word the grammar takes.
///
/// R writes `TRUE` and `NA`, Python writes `True` and `None`, SQL writes `TRUE`
/// and `NULL`. **The grammar takes one of each**, because a value that can be
/// written three ways is three things to read. This table is what turns "unknown
/// word" into "write this instead".
fn neutral_word_for(word: &str) -> Option<&'static str> {
    match word.to_ascii_lowercase().as_str() {
        "true" | "t" => Some("yes"),
        "false" | "f" => Some("no"),
        "null" | "na" | "none" | "nan" | "nil" | "nothing" => Some("missing"),
        _ => None,
    }
}

/// Whether an `=` here stands between a new column and its value, `add [margin] = [price] - [cost]`, which
/// is how R and Python write one (2026-12-27). It was told `is`, and `add [margin] is ...` was then told `as`.
fn gives_a_value(tokens: &[Token]) -> bool {
    let Some((Token { tok: Tok::Columns(names), .. }, before)) = tokens.split_last() else { return false };
    let from = before.iter().rposition(|t| matches!(&t.tok, Tok::Word(w) if w == FLOW_WORD)).map_or(0, |at| at + 1);
    let Some(Tok::Word(verb)) = before.get(from).map(|t| &t.tok) else { return false };
    let open: i32 = before[from..].iter().map(|t| match t.tok {
        Tok::OpenParen => 1,
        Tok::CloseParen => -1,
        _ => 0,
    }).sum();
    names.len() == 1
        && open == 0
        && matches!(verb.as_str(), "add" | "summarize" | "fill_missing" | "rename" | "mutate" | "transmute" | "assign" | "with_columns" | "summarise" | "agg")
        && (before.len() == from + 1 || matches!(before.last().map(|t| &t.tok), Some(Tok::Comma)))
}

/// Whether what was read last is a name straight after a `(` or a `,`: `default`, `na.rm`,
/// or dplyr's `.default`.
fn names_an_argument(out: &[Token]) -> bool {
    let named = out.iter().rev().take_while(|t| matches!(t.tok, Tok::Word(_) | Tok::Dot)).count();
    named > 0
        && matches!(out[out.len() - 1].tok, Tok::Word(_))
        && matches!(out.get(out.len().wrapping_sub(named + 1)).map(|t| &t.tok), Some(Tok::OpenParen | Tok::Comma))
}

fn push_name(
    bytes: &[char],
    offsets: &[usize],
    source: &str,
    from: usize,
    to: usize,
    into: &mut Vec<Name>,
) {
    let byte_at = |i: usize| offsets.get(i).copied().unwrap_or(source.len());
    // Trim by character so the span still points at the name itself and not at
    // the whitespace someone left around it.
    let mut a = from;
    let mut b = to;
    while a < b && bytes[a].is_whitespace() {
        a += 1;
    }
    while b > a && bytes[b - 1].is_whitespace() {
        b -= 1;
    }
    let text = source[byte_at(a)..byte_at(b)].to_string();
    into.push(Name { text, span: Span::new(byte_at(a), byte_at(b) - byte_at(a)) });
}

/// Whether a bare piece of a bracket would read `name` back as something else.
///
/// A bare piece is trimmed, ends at a `,` or a `]`, refuses a `[`, and is a
/// quoted name when it begins with `"`, so a name that meets any of those has
/// to be written in quotes (§2.3).
pub fn needs_quotes(name: &str) -> bool {
    name != name.trim() || name.contains([',', '[', ']']) || name.starts_with('"')
}

/// A name as one piece of a bracket: bare where that reads back as the name,
/// quoted where it does not. Every place the engine writes a column goes
/// through this, so a sentence it prints is one it can read.
pub fn piece(name: &str) -> String {
    if needs_quotes(name) {
        format!("\"{name}\"")
    } else {
        name.to_string()
    }
}

// ---------------------------------------------------------------------------
// Sentences
// ---------------------------------------------------------------------------

/// A placeholder answer of the kind the reader's own answers are, so that an
/// example filling one in is not refused for mixing text with numbers.
fn answer_like(model: Option<&Expr>, text: &str, number: &str) -> String {
    match model {
        Some(Expr::Whole { .. } | Expr::Decimal { .. }) => number.to_string(),
        _ => format!("\"{text}\""),
    }
}

/// What a step is told that names a column and no value for it.
fn says_what(word: &str, name: &Name) -> String {
    let column = piece(&name.text);
    format!("`{word}` has to say what `[{column}]` is: `{word} [{column}] as ...`")
}

/// What stands for the value of a `where` that says none, `summarize where kind is "number"`: a call
/// of a name no reader can write. The checker knows which columns it reaches, so the refusal is
/// the checker's.
pub(crate) const NOTHING_MADE: &str = " nothing";

/// What is said of a `drop_missing` that asks its question of the columns, with the step that does it.
fn columns_with_a_value(question: &str) -> String {
    format!(
        "`drop_missing` takes columns by name. To look in every column that a `where` chooses, keep the rows with a value in each: `keep where every {question} as not (value is missing)`"
    )
}

struct Parser<'a> {
    tokens: Vec<Token>,
    at: usize,
    source: &'a str,
    /// Whether a choice of columns is read wherever it stands, for a refusal to put right. See [`chosen`].
    loose: bool,
    /// Whether a `when` with no `otherwise` is read, for a refusal that shows the value and says something else of it. See [`Parser::to_show`].
    unfinished: bool,
}

impl<'a> Parser<'a> {
    /// A value that a refusal shows with the rest of its line, where the step takes none.
    ///
    /// **A `when` without its `otherwise` stopped the reading** (2026-12-28), and `sort(when(kind == "dog", 1))` was told `sort(when)`. It is
    /// read here as the `when` that the line then has whole.
    fn to_show(&mut self) -> Option<Expr> {
        let before = std::mem::replace(&mut self.unfinished, true);
        let value = self.expression().ok();
        self.unfinished = before;
        value
    }

    // **An expression built from operands runs from its first token to the
    // last token read**, in `or`, `and`, `comparison`, `additive` and
    // `multiplicative`, as `not` already did. A column's own span is its name,
    // inside the brackets, which is what a refusal about the column itself
    // underlines; an expression built from it starts at its `[` (`[n] is "a"`
    // was underlined from the `n`), and at a `(` the reader wrote around it.
    // Built from the two operands' spans, it stopped inside the reader's
    // parentheses, and an example put under it kept a stray `)`.

    fn peek(&self) -> Option<&Tok> {
        self.tokens.get(self.at).map(|t| &t.tok)
    }

    /// From a call's word to the `)` that closes the `(` at token `open`, or
    /// to the end of the sentence when nothing does.
    ///
    /// **Where a refusal's example is the whole call, this is what its caret
    /// goes under.** `rolling(average([revenue]))` was told
    /// `rolling(average([revenue]), 7)` with the caret under the last `)`, so
    /// the example, put where the caret pointed, was refused again.
    fn call_through(&self, word: Span, open: usize) -> Span {
        let mut depth = 0usize;
        for t in self.tokens.iter().skip(open) {
            match t.tok {
                Tok::OpenParen => depth += 1,
                Tok::CloseParen if depth <= 1 => return word.to(t.span),
                Tok::CloseParen => depth -= 1,
                _ => {}
            }
        }
        self.tokens.last().map_or(word, |t| word.to(t.span))
    }

    /// Whether the `(` at `open` has its `)` further on in the same step.
    ///
    /// **A call that is closed is never told to add a `)`.** It is told what
    /// it takes instead: `rank([revenue], [cost])` was told "`rank(` is never
    /// closed", and the reader looked for a parenthesis that was already there.
    fn closes_later(&self, open: usize) -> bool {
        let mut depth = 0usize;
        for t in self.tokens.iter().skip(open) {
            match &t.tok {
                Tok::OpenParen => depth += 1,
                Tok::CloseParen if depth <= 1 => return true,
                Tok::CloseParen => depth -= 1,
                Tok::Word(w) if w == FLOW_WORD => return false,
                _ => {}
            }
        }
        false
    }

    /// Whether a call the parser is inside, one level deep, has its `)` from
    /// the token at `from` on, in the same step.
    fn closes_inside(&self, from: usize) -> bool {
        let mut depth = 1usize;
        for t in self.tokens.iter().skip(from) {
            match &t.tok {
                Tok::OpenParen => depth += 1,
                Tok::CloseParen if depth == 1 => return true,
                Tok::CloseParen => depth -= 1,
                Tok::Word(w) if w == FLOW_WORD => return false,
                _ => {}
            }
        }
        false
    }

    /// Whether the step ends at the parser: nothing more, or the `then` that
    /// starts the next one.
    fn step_ends_here(&self) -> bool {
        match self.peek() {
            None => true,
            Some(Tok::Word(w)) => w == FLOW_WORD,
            _ => false,
        }
    }

    /// How many arguments the call opened at `open` holds: its commas at its
    /// own depth, and one.
    fn arguments_in(&self, open: usize) -> usize {
        let mut depth = 0usize;
        let mut commas = 0;
        for t in self.tokens.iter().skip(open) {
            match &t.tok {
                Tok::OpenParen => depth += 1,
                Tok::CloseParen if depth <= 1 => break,
                Tok::CloseParen => depth -= 1,
                Tok::Comma if depth == 1 => commas += 1,
                Tok::Word(w) if w == FLOW_WORD => break,
                _ => {}
            }
        }
        commas + 1
    }

    /// The reader's call from its word through `upto`, closed: what a call
    /// that holds more than it takes is shown, with the rest left out.
    fn closed_through(&self, word: Span, upto: Span) -> String {
        format!("{})", &self.source[word.start..upto.start + upto.len])
    }

    /// What a call that has its `)` but holds more than it takes is told:
    /// what it takes, how many were written where the extra is an argument,
    /// and the reader's call with the rest left out.
    fn holds_more(&self, takes: &str, word: Span, open: usize, upto: Span) -> Diagnostic {
        let counted = if matches!(self.peek(), Some(Tok::Comma)) {
            format!(", and {} were written", self.arguments_in(open))
        } else {
            ", and nothing else before its `)`".to_string()
        };
        Diagnostic::illegal(
            format!("{takes}{counted}: `{}`", self.closed_through(word, upto)),
            self.call_through(word, open),
        )
    }

    /// What a table's place is told when the word there has a `(` after it,
    /// with the parser on that `(`: the reader's step with the lone word
    /// inside the parentheses made the table, or `fallback` where there is
    /// none. `None` where the step cannot be written back, at the head.
    ///
    /// **`join upper(products) by [product]` was told a `then` was missing**,
    /// under the `(`, which names a cause the sentence does not have. The same
    /// came for `add_rows` and for the head of a pipeline; `matching` had been
    /// mended alone, on the path the shape was first found on.
    fn table_in_parentheses(&self, word: Span, fallback: &str) -> (Span, String, Option<String>) {
        let open = self.at;
        let whole = self.call_through(word, open);
        let lone = match (self.tokens.get(open + 1), self.tokens.get(open + 2)) {
            (Some(Token { tok: Tok::Word(table), .. }), Some(Token { tok: Tok::CloseParen, .. }))
                if table != FLOW_WORD && !vocabulary::GRAMMAR_WORDS.contains(&table.as_str()) =>
            {
                table.clone()
            }
            _ => fallback.to_string(),
        };
        let step = self.step_with(whole, &lone);
        (whole, lone, step)
    }

    /// What `matching` is told when a word of the grammar stands where its
    /// table belongs, with the parser just past that word: the call with the
    /// table there, and `not` moved before `matching`.
    ///
    /// **`matching(not by [product])` was shown `matching(not, by [product])`**,
    /// which mended the comma and kept a table called `not`, and every word of
    /// the grammar was given the same. A word the grammar owns cannot name a
    /// table, so the table is the reader's next word where it is one, and
    /// `products` where there is none.
    fn grammar_word_as_table(&self, word: &str, at: Span, matching: Span, open: usize, shape: &str) -> Diagnostic {
        // A `then` where the table goes would end the search for the `)` at
        // itself, so for that word the search starts after it.
        let closed = if word == FLOW_WORD { self.closes_inside(self.at) } else { self.closes_later(open) };
        if !closed {
            return Diagnostic::illegal(shape, matching);
        }
        let whole = self.call_through(matching, open);
        let end = whole.start + whole.len;
        let next = self.tokens.get(self.at);
        let theirs = matches!(next.map(|t| &t.tok),
            Some(Tok::Word(w)) if w != FLOW_WORD && !vocabulary::GRAMMAR_WORDS.contains(&w.as_str()));
        let (before, rest_from) = (&self.source[whole.start..at.start], next.map_or(end, |t| t.span.start));
        let rest = &self.source[rest_from..end];
        // **`then (products)` is the table once** (round 14): its `(products)`
        // was kept as what followed, and the example read
        // `matching(products(products), …)`. **A `by` standing alone where the
        // table goes is the reader's stray**, and kept it gave `matching(
        // products, by, by [product])`, a chain of three.
        let parenthesized = if word == FLOW_WORD { self.then_parenthesized() } else { None };
        let mended = if let Some((table, parens)) = parenthesized {
            format!("{before}{table}{}", &self.source[parens.start + parens.len..end])
        } else if word == "by" && matches!(next.map(|t| &t.tok), Some(Tok::Comma)) {
            format!("{before}products{rest}")
        } else if word == "by" && matches!(next.map(|t| &t.tok), Some(Tok::Word(w)) if w == "by") {
            // **The reader's own `by` follows the stray** (round 15):
            // `matching(by by [product])` was shown `by` twice.
            format!("{before}products, {rest}")
        } else if word == "by" {
            format!("{before}products, {}", &self.source[at.start..end])
        } else if theirs {
            format!("{before}{rest}")
        } else if matches!(next.map(|t| &t.tok), Some(Tok::Word(w)) if w == "by") {
            format!("{before}products, {rest}")
        } else {
            format!("{before}products{rest}")
        };
        let message = match (word, theirs) {
            ("not", true) => format!("`not` turns the whole of `matching` around, so it goes before it: `not {mended}`"),
            ("not", false) => format!("`not` turns the whole of `matching` around, so it goes before it, and `matching` takes the other table by its name: `not {mended}`"),
            ("by", _) => format!("`matching` takes the other table by its name, before `by`: `{mended}`"),
            (_, true) => format!("`{word}` is a word of the grammar, and `matching` takes the other table by its name alone: `{mended}`"),
            (_, false) => format!("`{word}` is a word of the grammar, so it cannot name a table. `matching` takes the other table by its name: `{mended}`"),
        };
        Diagnostic::illegal(message, whole)
    }

    /// What `matching` is told when the word where its table belongs has a
    /// `(` after it, with the parser on that `(`: the reader's call with the
    /// lone word inside made the table, and `not` moved before `matching`.
    /// Anything else inside is the general shape, under the whole call.
    fn not_a_table(&self, word: &str, at: Span, matching: Span, open: usize, shape: &str) -> Diagnostic {
        let whole = self.call_through(matching, open);
        let inner = self.at;
        let lone = match (self.tokens.get(inner + 1), self.tokens.get(inner + 2)) {
            (Some(Token { tok: Tok::Word(table), .. }), Some(Token { tok: Tok::CloseParen, span: close }))
                if table != FLOW_WORD =>
            {
                Some((table.clone(), *close))
            }
            _ => None,
        };
        let Some((table, close)) = lone else {
            return Diagnostic::illegal(shape, whole);
        };
        let group = at.to(close);
        let mended = format!(
            "{}{table}{}",
            &self.source[whole.start..group.start],
            &self.source[group.start + group.len..whole.start + whole.len]
        );
        if word == "not" {
            Diagnostic::illegal(
                format!("`not` turns the whole of `matching` around, so it goes before it: `not {mended}`"),
                whole,
            )
        } else {
            Diagnostic::illegal(
                format!("`matching` takes the other table by its name, written as it stands: `{mended}`"),
                whole,
            )
        }
    }

    /// What a closed call is told when something stands before its `)` that
    /// is neither an argument nor a comma.
    fn stands_before_close(&self, word: &str) -> Diagnostic {
        let at = self.peek_span();
        let text = &self.source[at.start..at.start + at.len];
        Diagnostic::illegal(
            format!("`{word}(` has its `)`, and `{text}` stands before it where a `,` or the `)` belongs"),
            at,
        )
    }

    /// The step the parser is in, in the reader's own words, with the text at
    /// `at` replaced by `with`: for an example that changes one part of a
    /// step and hands back the whole of it. `None` where `at` is not inside
    /// the step.
    ///
    /// `then` is only ever a word here, because a column of that name is
    /// read whole inside its brackets, so the step runs from the last `then`
    /// before the parser to the next one after it.
    fn step_with(&self, at: Span, with: &str) -> Option<String> {
        self.step_edited(&[(at, with)])
    }

    /// The reader's words from `from` to the end of the step after `at`, with
    /// `at` replaced by `with`: for a `then` written where a name goes, which
    /// ends the step it stands in, so what the reader wrote for that step is
    /// read as the next one.
    fn across_then(&self, from: Span, at: Span, with: &str) -> Option<String> {
        let after = self.tokens.iter().position(|t| t.span.start > at.start)?;
        let next_then = self.tokens[after..]
            .iter()
            .position(|t| matches!(&t.tok, Tok::Word(w) if w == FLOW_WORD))
            .map_or(self.tokens.len(), |i| after + i);
        let end = self.tokens[..next_then].last()?.span;
        Some(format!(
            "{}{with}{}",
            &self.source[from.start..at.start],
            &self.source[at.start + at.len..end.start + end.len]
        ))
    }

    /// A table's name in parentheses at the parser, `(products)`: the name,
    /// and the span from the `(` to the `)`. For a `then` written before one
    /// where a table goes, whose example is that table, once (round 14).
    fn then_parenthesized(&self) -> Option<(String, Span)> {
        self.parenthesized_at(self.at)
    }

    /// A table's name in parentheses starting at token `i`, `(products)`:
    /// the name, and the span from the `(` to the `)`.
    fn parenthesized_at(&self, i: usize) -> Option<(String, Span)> {
        let (open, word, close) = (self.tokens.get(i)?, self.tokens.get(i + 1)?, self.tokens.get(i + 2)?);
        match (&open.tok, &word.tok, &close.tok) {
            (Tok::OpenParen, Tok::Word(w), Tok::CloseParen)
                if w != FLOW_WORD && !vocabulary::GRAMMAR_WORDS.contains(&w.as_str()) =>
            {
                Some((w.clone(), open.span.to(close.span)))
            }
            _ => None,
        }
    }

    /// The same with several parts replaced, given in the order they stand.
    fn step_edited(&self, edits: &[(Span, &str)]) -> Option<String> {
        let (first, last) = self.step_tokens()?;
        let start = self.tokens.get(first)?.span.start;
        let end = self.tokens[..last].last().map(|t| t.span.start + t.span.len)?;
        let mut out = String::new();
        let mut from = start;
        for (at, with) in edits {
            if at.start < from || at.start + at.len > end {
                return None;
            }
            out.push_str(&self.source[from..at.start]);
            out.push_str(with);
            from = at.start + at.len;
        }
        out.push_str(&self.source[from..end]);
        Some(out)
    }

    /// The step with `with` where the parser stands: in place of the word
    /// there, or after the step's last word where the step has ended, as in
    /// `sort [revenue] missing` with nothing after it.
    fn step_mended(&self, with: &str) -> Option<String> {
        let (_, last) = self.step_tokens()?;
        if self.at < last {
            self.step_with(self.peek_span(), with)
        } else {
            let end = self.tokens[..last].last()?.span;
            self.step_with(Span::new(end.start + end.len, 0), &format!(" {with}"))
        }
    }

    /// What stands behind another library's verb, for an answer with the reader's own columns, table and number in it.
    fn behind(&self) -> crate::habits::Behind {
        let Some((_, last)) = self.step_tokens() else { return Default::default() };
        let rest = &self.tokens[(self.at + 1).min(last)..last];
        let text = |part: &[Token]| {
            let (first, last) = (part.first()?.span, part.last()?.span);
            Some(self.source[first.start..last.start + last.len].to_string())
        };
        let is = |t: &Token, word: &str| matches!(&t.tok, Tok::Word(w) if w == word);
        // Where each word that says more of the step begins, and the columns before the first of them.
        const MORE: [&str; 6] = ["by", "name", "value", "descending", "without", "up"];
        let begins = |from: usize| rest[from..].iter().position(|t| MORE.iter().any(|word| is(t, word))).map_or(rest.len(), |at| from + at);
        let after = |word: &str| rest.iter().position(|t| is(t, word)).map(|at| &rest[at + 1..begins(at + 1)]);
        let inside = |t: &Token| self.source[t.span.start + 1..t.span.start + t.span.len - 1].to_string();
        // `[shop], [customer]` is one list, and a `by` takes it in one bracket.
        let keys = |part: &[Token]| match part.iter().all(|t| matches!(t.tok, Tok::Columns(_) | Tok::Comma)) {
            true => Some(part.iter().filter(|t| matches!(t.tok, Tok::Columns(_))).map(inside).collect::<Vec<_>>())
                .filter(|names| !names.is_empty())
                .map(|names| format!("[{}]", names.join(", "))),
            false => text(part),
        };
        let said = |word: &str| rest.iter().any(|t| is(t, word));
        let mut found = crate::habits::Behind {
            by: after("by").and_then(keys),
            called: after("name").and_then(text),
            value: after("value").and_then(text),
            descending: said("descending"),
            no_ties: said("without"),
            up: said("up"),
            ..Default::default()
        };
        let mut depth = 0;
        let parts = rest[..begins(0)].split(|t| {
            depth += matches!(t.tok, Tok::OpenParen | Tok::OpenBrace) as i32 - matches!(t.tok, Tok::CloseParen | Tok::CloseBrace) as i32;
            depth == 0 && matches!(t.tok, Tok::Comma)
        });
        let (mut names, mut worked, mut made) = (Vec::new(), Vec::new(), Vec::new());
        for part in parts {
            match part {
                [] => {}
                [t] if matches!(t.tok, Tok::Whole(_)) => found.number = text(part),
                [t] if matches!(t.tok, Tok::Word(_)) => found.table = text(part),
                [t] if matches!(t.tok, Tok::Columns(_)) => names.push(inside(t)),
                [t, said, ..] if matches!(&t.tok, Tok::Columns(names) if names.len() == 1) && is(said, "as") => {
                    names.push(inside(t));
                    made.extend(text(part));
                }
                _ => worked.extend(text(part)),
            }
        }
        found.several = names.len() + worked.len() > 1 || names.iter().any(|names| names.contains(','));
        let named = (!names.is_empty()).then(|| format!("[{}]", names.join(", ")));
        let columns: Vec<String> = named.into_iter().chain(worked).collect();
        found.columns = (!columns.is_empty()).then(|| columns.join(", "));
        found.made = (!made.is_empty()).then(|| made.join(", "));
        found
    }

    /// The tokens of the step the parser is in, from the one after the last
    /// `then` before it up to the next `then`.
    fn step_tokens(&self) -> Option<(usize, usize)> {
        let then = |t: &Token| matches!(&t.tok, Tok::Word(w) if w == "then");
        let here = self.at.min(self.tokens.len());
        let first = self.tokens[..here].iter().rposition(then)? + 1;
        let last = self.tokens.iter().skip(here).position(then).map_or(self.tokens.len(), |i| here + i);
        Some((first, last))
    }

    /// `through`, taken on over a `descending` at token `i`, the place after
    /// it: a key written the other way round and then turned in full as
    /// well is replaced whole, or the example said `descending` twice.
    fn through_descending(&self, through: Span, i: usize) -> Span {
        match self.tokens.get(i) {
            Some(Token { tok: Tok::Word(w), span }) if w == "descending" => through.to(*span),
            _ => through,
        }
    }

    fn peek_span(&self) -> Span {
        self.tokens
            .get(self.at)
            .map(|t| t.span)
            .unwrap_or_else(|| Span::new(self.source.len().saturating_sub(1), 1))
    }

    fn next(&mut self) -> Option<Token> {
        let t = self.tokens.get(self.at).cloned();
        if t.is_some() {
            self.at += 1;
        }
        t
    }

    fn at_word(&self, word: &str) -> bool {
        matches!(self.peek(), Some(Tok::Word(w)) if w == word)
    }

    /// A table name that has already had its first part read, plus any `.part`
    /// that follows it.
    ///
    /// **A catalog names a table in more than one piece and the grammar has to
    /// be able to say so**, or a warehouse table is unreachable and the answer
    /// is a quoted string, which is the escape hatch this grammar exists to
    /// avoid. `main.sales.orders` is one name with three parts, not an
    /// expression, so nothing here reaches the value grammar.
    ///
    /// Each part is an ordinary word, which is what keeps the rule small: a
    /// backend quotes the parts separately, and a dot inside a part is not
    /// something any catalog allows anyway.
    fn qualified(&mut self, first: String, first_span: Span) -> Result<(String, Span), Diagnostic> {
        let mut name = first;
        let mut span = first_span;
        while matches!(self.peek(), Some(Tok::Dot)) {
            let dot = self.peek_span();
            // **The word after the dot is looked at before the dot is taken.**
            // `then` is an ordinary word to the lexer, so `sales. then take 3`
            // would otherwise be read as a table called `sales.then`, and the
            // error would land on the next step complaining that `then` is
            // missing. The grammar's own words can never be part of a name.
            let following = match self.tokens.get(self.at + 1).map(|t| &t.tok) {
                Some(Tok::Word(w))
                    if w != FLOW_WORD && !vocabulary::GRAMMAR_WORDS.contains(&w.as_str()) =>
                {
                    w.clone()
                }
                _ => {
                    return Err(Diagnostic::illegal(
                        format!("`{name}.` names a table in parts, so a part has to follow the dot: `{name}.orders`"),
                        dot,
                    ));
                }
            };
            self.at += 2;
            let part_span = self.tokens[self.at - 1].span;
            name.push('.');
            name.push_str(&following);
            span = span.to(part_span);
        }
        Ok((name, span))
    }

    fn eat_word(&mut self, word: &str) -> bool {
        if self.at_word(word) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn expect_word(&mut self, word: &str, why: &str) -> Result<Span, Diagnostic> {
        if self.at_word(word) {
            let span = self.peek_span();
            self.at += 1;
            Ok(span)
        } else {
            Err(Diagnostic::illegal(why.to_string(), self.peek_span()))
        }
    }

    fn expect_columns(&mut self, why: &str) -> Result<Vec<Name>, Diagnostic> {
        match self.peek() {
            Some(Tok::Columns(_)) => {
                let Some(Token { tok: Tok::Columns(names), .. }) = self.next() else {
                    unreachable!()
                };
                Ok(names)
            }
            _ => Err(Diagnostic::illegal(why.to_string(), self.peek_span())),
        }
    }

    /// The columns a marker takes, `by`, `giving` or `is`, with the parser
    /// just past the marker.
    ///
    /// **Refused, the example is the reader's own names in brackets, under a
    /// caret on the marker and them.** `by region` was shown a fixed `by
    /// [product]` under `region`, which on the manual's table answered a
    /// question about products, and put where its caret pointed read `by by
    /// [product]`. A name written bare or in quotes is the reader's; with none,
    /// `fallback` is the whole message, under the marker and what follows it.
    fn columns_after(&mut self, why: &str, fallback: &str) -> Result<Vec<Name>, Diagnostic> {
        if matches!(self.peek(), Some(Tok::Columns(_))) {
            return self.expect_columns(why);
        }
        let marker = self.tokens[self.at - 1].span;
        let said = self.source[marker.start..marker.start + marker.len].to_string();
        if self.at_word("where") {
            return Err(self.columns_by_a_question(&said, marker));
        }
        let Some((names, reach)) = self.names_written() else {
            // **The reader's `)` is not the marker's**: under `by)`, the
            // example put in place left the call it closed with no `)` and
            // was told "never closed" (round 13).
            let reach = match self.peek() {
                Some(Tok::Word(w)) if w == FLOW_WORD => marker,
                Some(Tok::CloseParen) => marker,
                Some(_) => marker.to(self.peek_span()),
                None => marker,
            };
            return Err(Diagnostic::illegal(fallback.to_string(), reach));
        };
        let names: Vec<String> = names.iter().map(|n| piece(n)).collect();
        Err(Diagnostic::illegal(
            format!("{why}: `{said} [{}]`", names.join(", ")),
            marker.to(reach),
        ))
    }

    /// The columns in the `by` of a step, which is the last thing in it, or the steps that say the same where one of
    /// them is a computed value.
    fn by_of_a_step(&mut self, why: &str, fallback: &str) -> Result<Vec<Name>, Diagnostic> {
        match self.a_column_first("by") {
            Some(refusal) => Err(refusal),
            None => self.columns_after(why, fallback),
        }
    }

    /// The names a reader wrote where a column goes, read without moving:
    /// bare or in quotes, joined by `,` or held in parentheses, with the span
    /// from the first token to the last. A word of the grammar ends them, so
    /// `name measure, value [amount]` reads one name and leaves `value` alone.
    ///
    /// **A list in parentheses is the reader's names too** (round 13). `by
    /// (region, product)` was shown the manual's `by [product]` under the
    /// marker and `(` alone, which put there read `by [product]region,
    /// product)` and answered by product alone. Inside parentheses a name in
    /// brackets counts as well, and the span reaches the `)`.
    fn names_written(&self) -> Option<(Vec<String>, Span)> {
        let named = |t: Option<&Token>| match t.map(|t| &t.tok) {
            Some(Tok::Word(w)) if w != FLOW_WORD && !vocabulary::GRAMMAR_WORDS.contains(&w.as_str()) => {
                Some(w.clone())
            }
            Some(Tok::Text(s)) if !s.is_empty() => Some(s.clone()),
            _ => None,
        };
        let first = self.tokens.get(self.at)?.span;
        let mut names = Vec::new();
        if matches!(self.peek(), Some(Tok::OpenParen)) {
            let mut j = self.at + 1;
            loop {
                match self.tokens.get(j).map(|t| &t.tok) {
                    Some(Tok::Columns(ns)) => names.extend(ns.iter().map(|n| n.text.clone())),
                    _ => names.push(named(self.tokens.get(j))?),
                }
                match self.tokens.get(j + 1).map(|t| &t.tok) {
                    Some(Tok::Comma) => j += 2,
                    Some(Tok::CloseParen) => return Some((names, first.to(self.tokens[j + 1].span))),
                    _ => return None,
                }
            }
        }
        let mut last = first;
        let mut i = self.at;
        while let Some(name) = named(self.tokens.get(i)) {
            // A word before `(` is a call the reader wrote, not a name.
            if matches!(self.tokens.get(i + 1).map(|t| &t.tok), Some(Tok::OpenParen)) {
                return None;
            }
            names.push(name);
            last = self.tokens[i].span;
            let comma = matches!(self.tokens.get(i + 1).map(|t| &t.tok), Some(Tok::Comma));
            if !comma || named(self.tokens.get(i + 2)).is_none() {
                break;
            }
            i += 2;
        }
        (!names.is_empty()).then_some((names, first.to(last)))
    }

    /// The columns that say which rows of two tables correspond.
    ///
    /// **One parser for `join` and for `matching`**, because it is one question
    /// and a grammar that answered it two ways would have the exception §4.4
    /// spends a paragraph refusing.
    ///
    /// Three shapes, and the third is what was added on 2026-08-16:
    ///
    /// ```text
    /// by [id]                          one key, the same word on both sides
    /// by [region, product]             several, all the same word
    /// by [customer_id] is [id]         one key, named differently on each side
    /// by [region], [customer_id] is [id]      and the two mixed
    /// ```
    ///
    /// `is` is the grammar's equality word everywhere else (§2.4), so nothing
    /// was added to the vocabulary to reach this.
    fn join_keys(&mut self, why: &str, fallback: &str) -> Result<Vec<JoinKey>, Diagnostic> {
        let mut keys = Vec::new();
        loop {
            let span = self.peek_span();
            let names = if keys.is_empty() {
                self.columns_after(why, fallback)?
            } else {
                self.expect_columns(fallback)?
            };
            if self.eat_word("is") {
                // **The pair is one column against one column.** `by [a, b] is
                // [c, d]` would be two keys wearing one `is`, and which pairs
                // with which is exactly the thing a reader should not have to
                // work out by counting.
                let others = self.columns_after(
                    "`is` needs the other table's column, in brackets",
                    "`is` needs the other table's column, in brackets: `is [id]`",
                )?;
                if names.len() != 1 || others.len() != 1 {
                    // Paired in the order written where the two lists are one
                    // length, which is the reading the reader can check by eye.
                    let example = if names.len() == others.len() {
                        names
                            .iter()
                            .zip(&others)
                            .map(|(a, b)| format!("[{}] is [{}]", piece(&a.text), piece(&b.text)))
                            .collect::<Vec<_>>()
                            .join(", ")
                    } else {
                        "[customer_id] is [id]".to_string()
                    };
                    return Err(Diagnostic::illegal(
                        format!("a key named differently on each side is one column against one column, so each side gets its own brackets: `{example}`. For several, separate them with commas"),
                        span.to(self.tokens[self.at - 1].span),
                    ));
                }
                keys.push(JoinKey {
                    this: names.into_iter().next().unwrap(),
                    other: others.into_iter().next().unwrap(),
                });
            } else if matches!(self.peek(), Some(Tok::Less | Tok::LessOrEqual | Tok::Greater | Tok::GreaterOrEqual)) {
                // **A key compared any other way was told a `then` is missing**
                // (2026-12-22), which is about the step and not about the key.
                return Err(Diagnostic::illegal(
                    "the rows of two tables correspond where their keys are equal, so a key is paired with `is` and with nothing else: `by [customer_id] is [id]`",
                    span.to(self.peek_span()),
                ));
            } else {
                keys.extend(names.into_iter().map(JoinKey::same));
            }
            if !matches!(self.peek(), Some(Tok::Comma)) {
                break;
            }
            self.at += 1;
        }
        Ok(keys)
    }

    /// One column in its own brackets, where `word` takes one at a time.
    ///
    /// **A list here is told what `word` does with one column**, not `sort`'s
    /// reason (round 17). `fill_missing [cost, revenue] as 0` was told each
    /// key needs its own brackets "so that each can have its own direction",
    /// and a filler has no direction; followed, it was refused again for its
    /// missing `as`. The example now writes each column with its own `as`,
    /// carrying the reader's value where it is one word.
    fn one_column(&mut self, word: &str, why: &str) -> Result<Name, Diagnostic> {
        let span = self.peek_span();
        let names = self.expect_columns(why)?;
        if names.len() != 1 {
            let bracketed: Vec<String> =
                names.iter().map(|n| format!("[{}]", piece(&n.text))).collect();
            let message = match word {
                "sort" => format!(
                    "each key gets its own brackets here, so that each can have its own direction. Write `{}`",
                    bracketed.join(", ")
                ),
                "add" | "summarize" | "rename" | "fill_missing" => {
                    // With the reader's value in hand, the caret takes it in
                    // too, so the example stands where the caret points.
                    let known = if word == "rename" { None } else { self.one_word_after_as() };
                    let (value, through) = match known {
                        Some((value, end)) => (value, span.to(end)),
                        None => ("...".to_string(), span),
                    };
                    let each: Vec<String> = bracketed.iter().map(|b| format!("{b} as {value}")).collect();
                    return Err(Diagnostic::illegal(
                        format!("`{word}` takes one column at a time, each with its own `as`. Write `{}`", each.join(", ")),
                        through,
                    ));
                }
                _ => format!("one column goes here, in brackets of its own: `{}`", bracketed[0]),
            };
            return Err(Diagnostic::illegal(message, span));
        }
        Ok(names.into_iter().next().unwrap())
    }

    /// The refusal for a `where` in a step that takes columns by name, `drop_missing where name starts with "q"`,
    /// with the step that asks the question of each column. Called with the `where` next.
    ///
    /// **Whoever knows `where` from `add` and `pick` tries it here** (2026-12-27), as tidyr's
    /// `drop_na(starts_with("q"))` and pandas' `fillna(0)` do. A step was said to be missing, or a column.
    fn columns_by_a_question(&mut self, verb: &str, start: Span) -> Diagnostic {
        let at = self.peek_span();
        self.at += 1;
        let asked = match self.expression() {
            Ok(asked) => asked,
            Err(refusal) => return refusal,
        };
        let question = crate::check::written(&chosen::as_a_question(&asked, &crate::habits::known_but(&[])));
        let message = match verb {
            "drop_missing" => columns_with_a_value(&question),
            "fill_missing" => {
                // `fill_missing(where(kind == "number", 0))`, and with the value beside the `where`.
                let beside = self.at_word("as") || matches!(self.peek(), Some(Tok::Comma));
                let value = beside.then(|| {
                    self.at += 1;
                    self.expression().map_or_else(|_| "0".to_string(), |value| crate::check::written(&value))
                });
                format!(
                    "`fill_missing` takes columns by name. To fill every column that a `where` chooses: `add where {question} as first_present(value, {})`",
                    value.unwrap_or_else(|| "0".to_string())
                )
            }
            "drop_duplicates" => format!(
                "`drop_duplicates` compares whole rows. To compare some of the columns, choose them first: `pick where {question} then drop_duplicates`"
            ),
            _ => format!(
                "`{verb}` takes columns by name, one after another. A `where` chooses columns in `pick`, `add`, `summarize`, `keep`, `rename` and `lengthen`"
            ),
        };
        let whole = matches!(verb, "drop_missing" | "fill_missing" | "drop_duplicates");
        Diagnostic::illegal(message, if whole { start } else { at }.to(self.tokens[self.at - 1].span))
    }

    /// What is written after a `where` and a comma, where it reads `value` and so was meant for that
    /// `where`: `summarize where kind is "number", average(value)`. Nothing is read otherwise.
    fn value_beside(&mut self) -> Option<Expr> {
        let from = self.at;
        if matches!(self.peek(), Some(Tok::Comma)) {
            self.at += 1;
            if let Ok(value) = self.expression() {
                let mut of_each = false;
                value.walk(&mut |e| of_each |= matches!(e, Expr::ColumnValue { .. }));
                if of_each {
                    return Some(value);
                }
            }
        }
        self.at = from;
        None
    }

    /// A value where a column and its `as` belong, `summarize average([price])`, for the
    /// checker to refuse: its example gives the value a name that the table does not have.
    /// The name it carries meanwhile is empty, which no column can be called.
    ///
    /// `None` where anything else is written, which the step's own messages speak to.
    fn unnamed_value(&mut self) -> Option<Named> {
        let at = self.at;
        let named = matches!(self.peek(), Some(Tok::Columns(_)))
            && (self.value_ends(at + 1) || matches!(self.tokens.get(at + 1).map(|t| &t.tok), Some(Tok::Word(w)) if w == "as"));
        if !named {
            if let Some(value) = self.to_show() {
                if self.value_ends(self.at) {
                    return Some(Named { name: Name { text: String::new(), span: value.span() }, value });
                }
            }
        }
        self.at = at;
        None
    }

    /// Whether the token at `at` is one that ends a value in a list of them.
    fn value_ends(&self, at: usize) -> bool {
        match self.tokens.get(at).map(|t| &t.tok) {
            None | Some(Tok::Comma) => true,
            Some(Tok::Word(w)) => w == "by" || w == "then",
            _ => false,
        }
    }

    /// The value after the `as` that follows, when it is one token and the
    /// step ends there: `0` in `fill_missing [cost, revenue] as 0`.
    fn one_word_after_as(&self) -> Option<(String, Span)> {
        if !matches!(self.tokens.get(self.at).map(|t| &t.tok), Some(Tok::Word(w)) if w == "as") {
            return None;
        }
        let value = self.tokens.get(self.at + 1)?;
        if !matches!(value.tok, Tok::Whole(_) | Tok::Decimal(_) | Tok::Text(_) | Tok::Columns(_) | Tok::Word(_)) {
            return None;
        }
        match self.tokens.get(self.at + 2).map(|t| &t.tok) {
            None | Some(Tok::Comma) => {}
            Some(Tok::Word(w)) if w == FLOW_WORD => {}
            _ => return None,
        }
        let text = self.source.get(value.span.start..value.span.start + value.span.len)?;
        Some((text.to_string(), value.span))
    }

    /// `by [region], [product]`: one list written as several brackets.
    ///
    /// **Told as `pick` already was** (round 17). The parser read the first
    /// bracket as the whole list and the comma as the start of the next step,
    /// so `summarize … by [region], [product]` was told a `then` was missing,
    /// and the `then` it asked for was refused next, a chain that never named
    /// `by [region, product]`. Only the words that take a list are read here,
    /// so `keep where [a] is [b], [c]` keeps its own refusal.
    fn a_list_in_several_brackets(&self) -> Option<Diagnostic> {
        if !matches!(self.peek(), Some(Tok::Comma)) {
            return None;
        }
        let first = self.at.checked_sub(1)?;
        let Tok::Columns(names) = &self.tokens.get(first)?.tok else { return None };
        let lead_at = first.checked_sub(1)?;
        let Tok::Word(lead) = &self.tokens[lead_at].tok else { return None };
        if !matches!(lead.as_str(), "by" | "drop_missing" | "add_combinations" | "lengthen" | "all_but") {
            return None;
        }
        let mut words = lead.clone();
        let mut from = self.tokens[lead_at].span;
        if lead == "all_but" {
            let verb = lead_at.checked_sub(1).and_then(|i| self.tokens.get(i))?;
            let Tok::Word(v) = &verb.tok else { return None };
            words = format!("{v} all_but");
            from = verb.span;
        }
        let mut listed: Vec<String> = names.iter().map(|n| piece(&n.text)).collect();
        let mut last = self.tokens[first].span;
        let mut i = self.at;
        while matches!(self.tokens.get(i).map(|t| &t.tok), Some(Tok::Comma)) {
            match self.tokens.get(i + 1) {
                Some(Token { tok: Tok::Columns(more), span }) => {
                    listed.extend(more.iter().map(|n| piece(&n.text)));
                    last = *span;
                }
                _ => break,
            }
            i += 2;
        }
        if listed.len() == names.len() {
            return None;
        }
        Some(Diagnostic::illegal(
            format!("`{words}` takes one list of columns in one bracket. Write `{words} [{}]`", listed.join(", ")),
            from.to(last),
        ))
    }

    /// `name <pattern>, value <thing>` — the pair both reshaping verbs take.
    ///
    /// **One reader, because the two verbs read the same two words and differ
    /// only in which way they flow.** `name` always points at the column holding
    /// column names and `value` at the column holding values; `lengthen` makes
    /// that pair and `widen` consumes it, and the verb is what says which.
    ///
    /// `widen`'s value is a whole expression, because an aggregate there is what
    /// answers "two rows want the same cell" without spending a word on it.
    /// `lengthen`'s is a column being created, so it is only ever a name.
    fn naming(
        &mut self,
        verb: &str,
        value_is_expression: bool,
    ) -> Result<(Option<Pattern>, Option<Expr>, Span), Diagnostic> {
        let mut name = None;
        let mut value = None;
        // Every path through the loop below either sets this or returns, which
        // is what lets it have no initial value to be mistaken for one.
        let mut end;
        loop {
            let at = self.peek_span();
            if self.eat_word("name") {
                if name.is_some() {
                    return Err(Diagnostic::illegal("`name` is already here once", at));
                }
                let p = self.pattern(verb, value.is_some())?;
                end = p.span;
                name = Some(p);
            } else if self.eat_word("value") {
                if value.is_some() {
                    return Err(Diagnostic::illegal("`value` is already here once", at));
                }
                // `lengthen`'s value is a column it makes, so what the reader
                // wrote there is named as one, in their own step.
                // **`widen`'s value is one value for each cell**: `value
                // revenue, cost` was told `[revenue]` for the first, then
                // that `, cost` was neither `name` nor `value`, then that
                // `name` was already there (round 13).
                if value_is_expression {
                    if let Some((names, reach)) = self.names_written().filter(|(n, _)| n.len() > 1) {
                        let with = format!("[{}]", piece(&names[0]));
                        let example = self.step_with(reach, &with).unwrap_or_else(|| format!("{verb} ... value {with}"));
                        return Err(Diagnostic::illegal(
                            format!("`value` is what goes in each cell, one value, and {} were written: `{example}`", names.len()),
                            reach,
                        ));
                    }
                }
                if !value_is_expression
                    && !matches!(self.peek(), Some(Tok::Columns(names)) if names.len() == 1)
                {
                    // **The reader's own name, in brackets** (round 13): `value
                    // amount` was shown a fixed `value [answer]`, which pasted
                    // made a column called `answer`, and `value amount, other`
                    // began a chain of three. One column goes here, so the
                    // first name is it, under a caret on all of them.
                    if let Some((names, reach)) = self.names_written() {
                        let with = format!("[{}]", piece(&names[0]));
                        let example = self.step_with(reach, &with).unwrap_or_else(|| format!("{verb} ... value {with}"));
                        let said = if names.len() == 1 {
                            format!("`value` names the column that will hold the values, in brackets: `{example}`")
                        } else {
                            format!("`value` names the one column that will hold the values, and {} were written: `{example}`", names.len())
                        };
                        return Err(Diagnostic::illegal(said, reach));
                    }
                    // With nothing after `value`, the column goes after it,
                    // and the reader's `,` stays.
                    let nothing = match self.peek() {
                        Some(Tok::Comma) | None => true,
                        Some(Tok::Word(w)) => w == FLOW_WORD,
                        _ => false,
                    };
                    if nothing {
                        let after = Span::new(at.start + at.len, 0);
                        let example = self
                            .step_with(after, " [answer]")
                            .unwrap_or_else(|| format!("{verb} ... value [answer]"));
                        return Err(Diagnostic::illegal(
                            format!("`value` names the column that will hold the values, in brackets: `{example}`"),
                            at,
                        ));
                    }
                    // **What the reader wrote, whole**, from the first token to
                    // the last the value read: an expression's own span stops
                    // inside its parentheses and its brackets, so `value (3)`
                    // was told `value ([answer])`, and that `value
                    // ([[answer]])`, one bracket deeper every time.
                    let saved = self.at;
                    let from = self.peek_span();
                    let theirs = self
                        .expression()
                        .ok()
                        .and_then(|_| self.tokens.get(self.at.wrapping_sub(1)))
                        .map(|t| from.to(t.span));
                    self.at = saved;
                    let (example, caret) = match theirs {
                        Some(span) => (self.step_with(span, "[answer]"), span),
                        None => (self.step_mended("[answer]"), self.peek_span()),
                    };
                    let example = example.unwrap_or_else(|| format!("{verb} ... value [answer]"));
                    return Err(Diagnostic::illegal(
                        format!("`value` names the column that will hold the values, in brackets: `{example}`"),
                        caret,
                    ));
                }
                let e = if value_is_expression {
                    self.expression()?
                } else {
                    Expr::Column(self.one_column("value", "")?)
                };
                end = e.span();
                value = Some(e);
            } else {
                // **Two columns written bare are the reader's two names**, so
                // they are what the example names, and the caret covers both:
                // `as [a], [b]` told `name [question], value [answer]` under
                // `[a]` alone read, put in its place, as a third column.
                let bare = |i: usize| match self.tokens.get(self.at + i).map(|t| &t.tok) {
                    Some(Tok::Columns(names)) if names.len() == 1 => Some(piece(&names[0].text)),
                    _ => None,
                };
                if let (Some(n), Some(Tok::Comma), Some(v)) =
                    (bare(0), self.tokens.get(self.at + 1).map(|t| &t.tok), bare(2))
                {
                    // **And every one after them**: under `[a], [b]` of `[a],
                    // [b], [c]`, the example put there left `, [c]` to be
                    // refused for the same cause again.
                    let mut last = 2;
                    while matches!(self.tokens.get(self.at + last + 1).map(|t| &t.tok), Some(Tok::Comma))
                        && bare(last + 2).is_some()
                    {
                        last += 2;
                    }
                    let message = if last == 2 {
                        format!("`{verb}` names its two columns with `name` and `value`: `name [{n}], value [{v}]`")
                    } else {
                        format!("`{verb}` makes two columns, one holding the names and one the values, and {} were written. It names the two with `name` and `value`: `name [{n}], value [{v}]`", last / 2 + 1)
                    };
                    return Err(Diagnostic::illegal(message, at.to(self.tokens[self.at + last].span)));
                }
                return Err(Diagnostic::illegal(
                    format!(
                        "`{verb}` names its two columns with `name` and `value`: `name [question], value [answer]`"
                    ),
                    at,
                ));
            }
            if !matches!(self.peek(), Some(Tok::Comma)) {
                break;
            }
            self.at += 1;
        }
        Ok((name, value, end))
    }

    /// `name "{name}_average"`, after what a `where` makes of each column.
    ///
    /// The same word `lengthen` and `widen` say a name's shape after. `{name}`
    /// has to be in it, because without it every column's answer would be
    /// called the same.
    fn template(&mut self) -> Result<Template, Diagnostic> {
        let marker = self.peek_span();
        self.at += 1;
        let at = self.peek_span();
        let Some(Tok::Text(text)) = self.peek().cloned() else {
            return Err(Diagnostic::illegal(
                "`name` says what to call each answer, in quotes, with `{name}` standing for the column's own name: `name \"{name}_average\"`",
                marker,
            ));
        };
        self.at += 1;
        let mut rest = text.as_str();
        let mut found = false;
        while let Some(open) = rest.find('{') {
            let Some(close) = rest[open..].find('}') else { break };
            let inside = &rest[open + 1..open + close];
            if inside != "name" {
                let mended = text.replacen(&format!("{{{inside}}}"), "{name}", 1);
                return Err(Diagnostic::illegal(
                    format!("`{{name}}` stands for the column's own name here, and `{{{inside}}}` stands for nothing: `name \"{mended}\"`"),
                    at,
                ));
            }
            found = true;
            rest = &rest[open + close + 1..];
        }
        if !found {
            return Err(Diagnostic::illegal(
                format!("every column's answer would be called `{text}`. Say where the column's own name goes: `name \"{{name}}_{text}\"`"),
                at,
            ));
        }
        Ok(Template { text, span: at })
    }

    /// Either `[question]` or `"{question}_{year}"`.
    ///
    /// The bracketed form is the one-part case of the quoted one rather than a
    /// second shape, so there is one idea here and a shorthand for the common
    /// use of it.
    ///
    /// Refused, the example is the reader's step with the column there, and a
    /// `widen` the reader gave no value is given one too: its value would
    /// otherwise be read from `[value]`, which few tables have.
    fn pattern(&mut self, verb: &str, value_read: bool) -> Result<Pattern, Diagnostic> {
        let (_, last) = self.step_tokens().unwrap_or((0, self.tokens.len()));
        let value_later = self.tokens[self.at.min(last)..last]
            .iter()
            .any(|t| matches!(&t.tok, Tok::Word(w) if w == "value"));
        let and_value = if verb == "widen" && !value_read && !value_later { ", value [answer]" } else { "" };
        let several_why = if verb == "widen" {
            "To make each new name from several columns, say how their values are put together"
        } else {
            "To split an old name into several, say what the old names look like"
        };

        // **The reader's own names, in the example** (round 13): `name
        // measure` was shown a fixed `name [question]`, which pasted answered
        // with a column called `question`; `name (measure, label)` was shown
        // `name [question]measure, label)`, and `name measure, label` a chain
        // of three. One name is that column, in brackets, and several are the
        // pieces of a pattern, under a caret on all of them. Text in quotes
        // is the pattern's own form, so it is read as one.
        let quoted = matches!(self.peek(), Some(Tok::Text(_) | Tok::Columns(_)));
        if let Some((names, reach)) = self.names_written().filter(|_| !quoted) {
            if names.len() == 1 {
                let with = format!("[{}]{and_value}", piece(&names[0]));
                let example = self.step_with(reach, &with).unwrap_or_else(|| format!("name {with}"));
                return Err(Diagnostic::illegal(
                    format!("`name` takes the column, in brackets, or the shape of the old names in quotes: `{example}`"),
                    reach,
                ));
            }
            let pieces = names.iter().map(|n| format!("{{{n}}}")).collect::<Vec<_>>().join("_");
            let with = format!("\"{pieces}\"{and_value}");
            let example = self.step_with(reach, &with).unwrap_or_else(|| format!("name {with}"));
            return Err(Diagnostic::illegal(format!("`name` takes one column. {several_why}: `{example}`"), reach));
        }

        // **With nothing after `name`, the column goes after it**, and the
        // reader's `,` stays: `name, value [amount]` was shown `name[question]
        // value [amount]`.
        let marker = self.tokens[self.at - 1].span;
        let nothing = match self.peek() {
            Some(Tok::Comma) | None => true,
            Some(Tok::Word(w)) => w == FLOW_WORD,
            _ => false,
        };
        let fixed = format!("[question]{and_value}");
        let (mended, caret) = if nothing {
            let after = Span::new(marker.start + marker.len, 0);
            (self.step_with(after, &format!(" {fixed}")), marker)
        } else {
            (self.step_mended(&fixed), self.peek_span())
        };
        let why = format!(
            "`name` takes the column, in brackets, or the shape of the old names in quotes: `{}` or `\"{{question}}_{{year}}\"`",
            mended.unwrap_or_else(|| format!("{verb} ... name [question]"))
        );
        match self.next() {
            Some(Token { tok: Tok::Columns(names), span }) => {
                if names.len() != 1 {
                    // **The reader's own columns, as the pieces of the pattern,
                    // in the reader's step**, and in the verb's own words: a
                    // `widen` makes new names rather than splitting old ones,
                    // and `widen name [product, region]` was told how to split
                    // an old name, shown `"{question}_{year}"`.
                    let pieces = names.iter().map(|n| format!("{{{}}}", n.text)).collect::<Vec<_>>().join("_");
                    let pattern = format!("\"{pieces}\"");
                    let example = self.step_with(span, &pattern).unwrap_or_else(|| format!("name {pattern}"));
                    return Err(Diagnostic::illegal(format!("`name` takes one column. {several_why}: `{example}`"), span));
                }
                Ok(Pattern::single(names.into_iter().next().unwrap().text, span))
            }
            Some(Token { tok: Tok::Text(text), span }) => read_pattern(&text, span),
            Some(_) | None => Err(Diagnostic::illegal(why, caret)),
        }
    }

    // -- the pipeline ------------------------------------------------------

    /// The reader's sentence with the head at `span` written as a name a
    /// table can have, on one line, for a refusal to hand back.
    fn head_rewritten(&self, span: Span, name: &str) -> String {
        let word = |c: char| c.is_alphanumeric() || c == '_';
        let mut bare: String = name.chars().map(|c| if word(c) { c } else { '_' }).collect();
        if bare.starts_with(|c: char| c.is_ascii_digit()) {
            bare.insert_str(0, "table_");
        }
        if bare.is_empty() {
            bare.push_str("sales");
        }
        let end = span.start + span.len;
        let written = format!("{}{bare}{}", &self.source[..span.start], &self.source[end..]);
        written.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ")
    }

    fn plan(&mut self) -> Result<Plan, Diagnostic> {
        let (source, source_span) = match self.next() {
            Some(Token { tok: Tok::Word(w), span }) if w != FLOW_WORD && matches!(self.peek(), Some(Tok::OpenParen)) => {
                let (whole, table, _) = self.table_in_parentheses(span, "sales");
                return Err(Diagnostic::illegal(
                    format!(
                        "a pipeline starts with the name of a table, written as it stands: `{}`",
                        self.head_rewritten(whole, &table)
                    ),
                    whole,
                ));
            }
            Some(Token { tok: Tok::Word(w), span }) if w != FLOW_WORD => {
                self.qualified(w, span)?
            }
            Some(Token { tok: Tok::Columns(_), span }) => {
                return Err(Diagnostic::illegal(
                    "a pipeline starts with the name of a table, written plainly. Brackets are for columns",
                    span,
                ));
            }
            // Quotes make a piece of text, and a table is named, not quoted.
            //
            // **The example is the reader's own sentence with the quotes off**,
            // so following it answers what they asked: a fixed `take 10` gave
            // ten rows to a reader who wrote `take 1`. A name that cannot be
            // written plainly is told so, with one that can, since taking the
            // quotes off `"sales data"` leaves two words.
            Some(Token { tok: Tok::Text(name), span }) => {
                let word = |c: char| c.is_alphanumeric() || c == '_';
                let plain = name.chars().all(word) && name.chars().next().is_some_and(|c| !c.is_ascii_digit());
                let written = self.head_rewritten(span, &name);
                let message = if name.is_empty() {
                    format!("a pipeline starts with the name of a table, written plainly, and these quotes hold none: `{written}`")
                } else if plain {
                    format!("a pipeline starts with the name of a table, written plainly. Quotes are for text: `{written}`")
                } else {
                    format!("a pipeline starts with the name of a table, written plainly, and `{name}` cannot be: a table's name is letters, digits and `_`, and does not start with a digit. Pass the table under a name that is, and write that: `{written}`")
                };
                return Err(Diagnostic::illegal(message, span));
            }
            // A number is told the same as a quoted name that starts with a
            // digit, with the reader's own sentence: `3 then take 1` was given
            // a fixed `sales then take 10`.
            Some(Token { tok: Tok::Whole(_) | Tok::Decimal(_), span }) => {
                let number = self.source[span.start..span.start + span.len].to_string();
                let written = self.head_rewritten(span, &number);
                return Err(Diagnostic::illegal(
                    format!("a pipeline starts with the name of a table, and `{number}` cannot be one: a table's name is letters, digits and `_`, and does not start with a digit. Pass the table under a name that is, and write that: `{written}`"),
                    span,
                ));
            }
            // A name in parentheses is told the same sentence without them:
            // `(sales) then take 1` was given a fixed `take 10`.
            Some(Token { tok: Tok::OpenParen, span }) => {
                if let (Some(Token { tok: Tok::Word(name), .. }), Some(Token { tok: Tok::CloseParen, span: close })) =
                    (self.tokens.get(self.at).filter(|t| !matches!(&t.tok, Tok::Word(w) if w == FLOW_WORD)), self.tokens.get(self.at + 1))
                {
                    let whole = Span::new(span.start, close.start + close.len - span.start);
                    return Err(Diagnostic::illegal(
                        format!(
                            "a pipeline starts with the name of a table, written plainly. Parentheses group the parts of a value: `{}`",
                            self.head_rewritten(whole, name)
                        ),
                        whole,
                    ));
                }
                return Err(Diagnostic::illegal(
                    "a pipeline starts with the name of a table, then what happens to it: `sales then take 10`",
                    span,
                ));
            }
            // **The reader's steps, with a table before them** (round 13):
            // `then then take 3` was shown a fixed `sales then take 10`. A
            // `then` before another stands where the table goes, and one
            // before a verb is the reader's first `then`.
            Some(Token { tok: Tok::Word(w), span }) if w == FLOW_WORD => {
                // A table in parentheses after it is the one the reader meant.
                let (with, end) = match self.then_parenthesized() {
                    Some((table, parens)) => (table, parens.start + parens.len),
                    None if self.at_word(FLOW_WORD) => ("sales".to_string(), span.start + span.len),
                    None => ("sales then".to_string(), span.start + span.len),
                };
                let written = format!("{}{with}{}", &self.source[..span.start], &self.source[end..]);
                let written = written.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ");
                return Err(Diagnostic::illegal(
                    format!("a pipeline starts with the name of a table, then what happens to it: `{written}`"),
                    span,
                ));
            }
            Some(Token { span, .. }) => {
                return Err(Diagnostic::illegal(
                    "a pipeline starts with the name of a table, then what happens to it: `sales then take 10`",
                    span,
                ));
            }
            None => {
                return Err(Diagnostic::illegal(
                    "a pipeline starts with the name of a table, and this one is empty. Write one: `sales then take 10`",
                    Span::new(0, 1),
                ));
            }
        };

        let mut steps = Vec::new();
        while self.at < self.tokens.len() {
            let then_span = self.peek_span();
            if !self.eat_word(FLOW_WORD) {
                // A word that is the grammar's own, shouted. SQL is written in
                // capitals by habit, so `IS` and `AND` arrive often, and blaming
                // a missing `then` sends the reader to the wrong end of the line.
                if let Some(Tok::Word(w)) = self.peek() {
                    let lower = w.to_ascii_lowercase();
                    if *w != lower && vocabulary::GRAMMAR_WORDS.contains(&lower.as_str()) {
                        return Err(Diagnostic::illegal(
                            format!("the grammar's words are lowercase. Write `{lower}` instead of `{w}`"),
                            then_span,
                        ));
                    }
                }
                if let Some(list) = self.a_list_in_several_brackets() {
                    return Err(list);
                }
                return Err(Diagnostic::illegal(
                    format!("steps are joined by the word `{FLOW_WORD}`, and one is missing here"),
                    then_span,
                ));
            }
            // **A step runs to the last token it read.** Each arm ends its span
            // on the last part it names, and a bracketed column's span stops
            // inside its `]`, so a caret under a whole step, `take 1 by
            // [region]`, stopped one character short of it.
            let mut step = self.step()?;
            let end = self.tokens[self.at - 1].span;
            let span = step.span_mut();
            *span = span.to(end);
            steps.push(step);
        }

        Ok(Plan { source, source_span, steps })
    }

    fn step(&mut self) -> Result<Step, Diagnostic> {
        let start = self.peek_span();
        let Some(Tok::Word(word)) = self.peek().cloned() else {
            return Err(Diagnostic::illegal(
                format!("`{FLOW_WORD}` has to be followed by a verb: {}", vocabulary::VERBS.join(", ")),
                start,
            ));
        };

        // `drop missing` and `take last 3` (2026-12-27): the words are the grammar's, and one of them is `drop_missing`.
        if let Some((whole, joined)) = self.two_words_for_one(&word, |w| vocabulary::VERBS.contains(&w)) {
            let step = self.step_with(whole, &joined).unwrap_or_else(|| joined.clone());
            return Err(Diagnostic::illegal(format!("`{}` is one word here: `{step}`", joined.replacen('_', " ", 1)), whole));
        }
        if !vocabulary::VERBS.contains(&word.as_str()) {
            if let Some(ours) = crate::habits::told_a_verb(&word, &self.behind()) {
                return Err(Diagnostic::illegal(format!("`{word}` is not one of the verbs. {ours}"), start));
            }
            let suggestion = nearest(&word, vocabulary::VERBS.iter().copied())
                .map(|s| format!(" Did you mean `{s}`?"))
                .unwrap_or_default();
            return Err(Diagnostic::illegal(
                format!(
                    "`{word}` is not one of the verbs.{suggestion} The verbs are: {}",
                    vocabulary::VERBS.join(", ")
                ),
                start,
            ));
        }
        self.at += 1;

        match word.as_str() {
            "keep" => {
                if !self.at_word("where") {
                    // The reader's own condition, read for the example, with
                    // the caret from `keep` to its end, which is what it
                    // replaces. Unreadable, the general one stands.
                    let missing = self.peek_span();
                    let theirs = if self.at_quantifier() {
                        self.quantified()
                    } else {
                        self.expression()
                    };
                    let (example, caret) = match theirs {
                        Ok(condition) => (
                            format!("keep where {}", crate::check::written(&condition)),
                            start.to(condition.span()),
                        ),
                        Err(_) => ("keep where [column] is \"value\"".to_string(), missing),
                    };
                    return Err(Diagnostic::illegal(
                        format!("`keep` reads as a sentence, and the word `where` is missing: `{example}`"),
                        caret,
                    ));
                }
                self.at += 1;
                // **`any` and `every` ask one question of many columns**, so
                // they are read here rather than inside `expression`: what
                // follows is a column *selector* and then a test, which is the
                // shape `add where ... as ...` takes, not the shape an ordinary
                // condition takes.
                let condition = if self.at_quantifier() {
                    self.quantified()?
                } else {
                    self.expression()?
                };
                // **A `by` here is read, and refused by the checker** (2026-12-26),
                // which can say where the group goes: "a `then` is missing" sent the
                // reader to look for a step they never left out.
                if let Some(by) = self.stray_by()? {
                    let span = by.span();
                    let Expr::Call { name, args, .. } = by else { unreachable!("made as a call") };
                    let args = std::iter::once(condition).chain(args).collect();
                    return Ok(Step::Keep { condition: Expr::Call { name, args, span }, span: start.to(span) });
                }
                let span = start.to(condition.span());
                Ok(Step::Keep { condition, span })
            }

            "pick" => {
                // The words someone arrives with for this. `except` was the
                // grammar's own until 2026-08-07, and SQL and dplyr supply the
                // rest, so all of them reach for the same slot and all of them
                // get told the one word that works.
                // The example is the reader's own columns after the right word.
                for habit in ["except", "exclude", "excluding", "drop", "omit", "without"] {
                    if self.at_word(habit) {
                        let listed = match self.tokens.get(self.at + 1).map(|t| &t.tok) {
                            Some(Tok::Columns(names)) => {
                                names.iter().map(|n| piece(&n.text)).collect::<Vec<_>>().join(", ")
                            }
                            _ => "a, b".to_string(),
                        };
                        return Err(Diagnostic::illegal(
                            format!(
                                "the grammar writes this as `all_but`, so there is one spelling rather than one per language: `pick all_but [{listed}]`"
                            ),
                            self.peek_span(),
                        ));
                    }
                }

                if let Some(Listed::Refused(refusal)) = self.listed_elsewhere("pick", start) {
                    return Err(refusal);
                }

                // `pick where …` chooses by the shape of a name instead of by
                // listing them. `where` is already the word that introduces a
                // condition, so this adds no construct.
                //
                // **Several ways of choosing stand one after another**
                // (2026-12-22): `pick [date], all_but [date]` puts `date`
                // first and the rest behind it.
                let mut parts: Vec<Choice> = Vec::new();
                let mut end;
                loop {
                    let at = self.peek_span();
                    if self.eat_word("where") {
                        let condition = self.expression()?;
                        end = condition.span();
                        parts.push(Choice::Where(condition));
                    } else {
                        let all_but = self.eat_word("all_but");
                        let names = self.expect_columns(
                            "`pick` needs the columns to choose, in brackets: `pick [a, b]`. A `where` after it chooses them by the shape of their names instead",
                        )?;
                        end = names.last().map(|n| n.span).unwrap_or(at);
                        // **`all_but [cost], [region]` has two readings**, both
                        // dropped or `region` last, so it is told how each is
                        // written. A column `all_but` names may stand after it.
                        if let (false, Some(Choice::AllBut(left))) = (all_but, parts.last()) {
                            if let Some(more) = names.iter().find(|n| !left.iter().any(|l| l.text == n.text)) {
                                let list = |names: &mut dyn Iterator<Item = &Name>| names.map(|n| piece(&n.text)).collect::<Vec<_>>().join(", ");
                                let both = list(&mut left.iter().chain(names.iter().filter(|n| !left.iter().any(|l| l.text == n.text))));
                                return Err(Diagnostic::illegal(
                                    format!(
                                        "`[{}]` after `all_but` could mean one more column to leave out, or one to put last. To leave them all out: `pick all_but [{both}]`. To put it last: `pick all_but [{both}], [{}]`",
                                        piece(&more.text),
                                        list(&mut names.iter()),
                                    ),
                                    at,
                                ));
                            }
                        }
                        parts.push(if all_but { Choice::AllBut(names) } else { Choice::Named(names) });
                    }
                    if !matches!(self.peek(), Some(Tok::Comma)) {
                        break;
                    }
                    let next = self.tokens.get(self.at + 1).map(|t| &t.tok);
                    let chooses = matches!(next, Some(Tok::Word(w)) if w == "where" || w == "all_but");
                    let bracket = matches!(next, Some(Tok::Columns(_)));
                    if let (false, Some(Choice::Named(names))) = (chooses, parts.last()) {
                        // Every bracket the reader wrote, and a bare name
                        // among them, goes into the one list.
                        let mut listed: Vec<String> = names.iter().map(|n| piece(&n.text)).collect();
                        let mut i = self.at;
                        while matches!(self.tokens.get(i).map(|t| &t.tok), Some(Tok::Comma)) {
                            match self.tokens.get(i + 1).map(|t| &t.tok) {
                                Some(Tok::Columns(more)) => listed.extend(more.iter().map(|n| piece(&n.text))),
                                Some(Tok::Word(w)) if !vocabulary::GRAMMAR_WORDS.contains(&w.as_str()) => {
                                    listed.push(piece(w))
                                }
                                _ => break,
                            }
                            i += 2;
                        }
                        return Err(Diagnostic::illegal(
                            format!("`pick` takes one list of columns in one bracket. Write `pick [{}]`", listed.join(", ")),
                            self.peek_span(),
                        ));
                    }
                    if !chooses && !bracket {
                        break;
                    }
                    self.at += 1;
                }
                let span = start.to(end);
                if parts.len() > 1 {
                    return Ok(Step::Pick { names: Vec::new(), all_but: false, condition: None, parts, span });
                }
                Ok(match parts.remove(0) {
                    Choice::Where(condition) => Step::Pick {
                        names: Vec::new(),
                        all_but: false,
                        condition: Some(condition),
                        parts,
                        span,
                    },
                    Choice::Named(names) => Step::Pick { names, all_but: false, condition: None, parts, span },
                    Choice::AllBut(names) => Step::Pick { names, all_but: true, condition: None, parts, span },
                })
            }

            "rename" | "fill_missing" => {
                // The same `[name] as <value>` shape `add` uses, which is the
                // whole reason these two verbs need no syntax of their own.
                //
                // **`rename where name starts with "q" as ...` is one rule for many
                // columns** (2026-12-22), and `rename as ...` is one for all.
                if word == "rename" && (self.at_word("where") || self.at_word("as")) {
                    let selector = if self.eat_word("where") { Some(self.expression()?) } else { None };
                    self.expect_word(
                        "as",
                        "`rename where ...` has to say what each column is called now: write `as` and then the new name, with `name` standing for the old one, as in `rename where name starts with \"q\" as join_text(\"old_\", name)`",
                    )?;
                    let value = self.expression()?;
                    let span = start.to(value.span());
                    if matches!(self.peek(), Some(Tok::Comma)) {
                        return Err(Diagnostic::illegal(
                            "a `rename` takes one rule and nothing beside it. Rename the rest in a step of its own: `then rename [new] as [old]`",
                            self.peek_span(),
                        ));
                    }
                    return Ok(Step::Rename { values: Vec::new(), rule: Some(Renaming { selector, value }), span });
                }
                let mut values = Vec::new();
                loop {
                    if word == "fill_missing" && self.at_word("where") {
                        return Err(self.columns_by_a_question("fill_missing", start));
                    }
                    let unnamed = if word == "fill_missing" { self.unnamed_value() } else { None };
                    if let Some(value) = unnamed {
                        values.push(value);
                    } else {
                        let bracket = self.peek_span();
                        let name = self.one_column(&word, &format!(
                            "`{word}` names the column, in brackets: `{word} [name] as ...`"
                        ))?;
                        if word == "fill_missing" && self.value_ends(self.at) {
                            // The checker says it, which knows what goes in this column's holes.
                            let held = Name { text: name.text, span: bracket };
                            values.push(Named { name: held.clone(), value: Expr::Column(held) });
                        } else {
                            self.expect_word("as", &says_what(&word, &name))?;
                            let value = self.expression()?;
                            values.push(Named { name, value });
                        }
                    }
                    if !matches!(self.peek(), Some(Tok::Comma)) {
                        break;
                    }
                    self.at += 1;
                }
                if word == "fill_missing" {
                    if let Some(by) = self.stray_by()? {
                        values.push(Named { name: Name { text: "by".to_string(), span: by.span() }, value: by });
                    }
                }
                let end = values.last().map(|v| v.value.span()).unwrap_or(start);
                let span = start.to(end);
                if word == "rename" {
                    Ok(Step::Rename { values, rule: None, span })
                } else {
                    Ok(Step::FillMissing { values, span })
                }
            }

            "drop_duplicates" => {
                // **Naming some columns is the commonest thing anyone will try
                // here**, because both pandas and dplyr let them. They are read
                // for the checker to refuse, which knows the table's columns and
                // whether the rows are sorted already.
                let mut of = Vec::new();
                let mut kept = None;
                let mut span = start;
                let columns = self.peek_span();
                match self.listed_elsewhere("drop_duplicates", start) {
                    Some(Listed::Refused(refusal)) => return Err(refusal),
                    Some(Listed::Columns { names, .. }) => {
                        of = names;
                        span = columns.to(self.tokens[self.at - 1].span);
                    }
                    None => {}
                }
                if self.at_word("where") {
                    return Err(self.columns_by_a_question("drop_duplicates", start));
                }
                if let Some(Tok::Columns(names)) = self.peek() {
                    of = names.clone();
                    span = self.peek_span();
                    self.at += 1;
                }
                // pandas' `keep="last"` and `keep=False`, and dplyr's `.keep_all`.
                let next = self.tokens.get(self.at + 1).map(|t| t.tok.clone());
                if self.at_word("keep") {
                    let which = match &next {
                        Some(Tok::Text(which)) if which == "last" => Some(Kept::Last),
                        Some(Tok::Text(_)) => Some(Kept::First),
                        Some(Tok::Word(w)) if w == "no" => Some(Kept::Neither),
                        _ => None,
                    };
                    if which.is_some() {
                        kept = which;
                        span = span.to(self.tokens[self.at + 1].span);
                        self.at += 2;
                    }
                } else if self.at_word("keep_all") && matches!(next, Some(Tok::Word(_))) {
                    kept = Some(Kept::First);
                    span = span.to(self.tokens[self.at + 1].span);
                    self.at += 2;
                }
                Ok(Step::DropDuplicates { of, kept, span })
            }

            "drop_missing" => {
                // Bare means every column, which is the common case and reads as
                // what it does. Named columns narrow it.
                //
                // **`all_but` is not one of its words** (2026-12-05): it was
                // told a `then` is missing, under the `all_but`. It is read,
                // and the checker refuses it with the table's other columns,
                // which the parser cannot name (2026-12-06).
                //
                // **The caret is under the verb and its `all_but`**
                // (2026-12-06), which the example replaces: it was under
                // whatever came next, a `then` or the end of the sentence.
                let but = self.peek_span();
                match self.listed_elsewhere("drop_missing", start) {
                    Some(Listed::Refused(refusal)) => return Err(refusal),
                    Some(Listed::Columns { names, all_but }) => {
                        return Ok(Step::DropMissing { names, all_but, span: start.to(self.tokens[self.at - 1].span) });
                    }
                    None => {}
                }
                if self.at_word("where") {
                    return Err(self.columns_by_a_question("drop_missing", start));
                }
                let all_but = self.eat_word("all_but");
                if all_but && !matches!(self.peek(), Some(Tok::Columns(_))) {
                    return Err(Diagnostic::illegal(
                        "`drop_missing` takes the columns to look in, named in brackets, or none at all to look in every column. It takes no `all_but`: `drop_missing`",
                        start.to(but),
                    ));
                }
                let names = if all_but || matches!(self.peek(), Some(Tok::Columns(_))) {
                    self.expect_columns("")?
                } else {
                    Vec::new()
                };
                let end = names.last().map(|n| n.span).unwrap_or(start);
                Ok(Step::DropMissing { names, all_but, span: start.to(end) })
            }

            "add_rows" => {
                let (other, other_span) = match self.next() {
                    Some(Token { tok: Tok::Word(_), span }) if matches!(self.peek(), Some(Tok::OpenParen)) => {
                        let (whole, _, step) = self.table_in_parentheses(span, "more_sales");
                        return Err(Diagnostic::illegal(
                            format!(
                                "`add_rows` takes the table whose rows to add by its name, written as it stands: `{}`",
                                step.unwrap_or_else(|| "add_rows more_sales".to_string())
                            ),
                            whole,
                        ));
                    }
                    Some(Token { tok: Tok::Word(name), span })
                        if !vocabulary::GRAMMAR_WORDS.contains(&name.as_str()) =>
                    {
                        self.qualified(name, span)?
                    }
                    Some(Token { span, .. }) => {
                        return Err(Diagnostic::illegal(
                            "`add_rows` needs the table whose rows to add, by name: `add_rows more_sales`",
                            span,
                        ))
                    }
                    None => {
                        return Err(Diagnostic::illegal(
                            "`add_rows` needs the table whose rows to add, by name: `add_rows more_sales`",
                            start,
                        ))
                    }
                };
                Ok(Step::AddRows {
                    other: Name { text: other, span: other_span },
                    span: start.to(other_span),
                })
            }

            "add_combinations" => {
                // **A table's name is the mistake worth naming here**, because
                // the verb beside this one in the vocabulary takes one and the
                // two words start alike. Left to the general message, a reader
                // would be told a word was unexpected rather than that they had
                // reached for the neighbour. The neighbour is named and not
                // written out: `add_rows` with their table answers only where
                // the two tables have the same columns, which a sentence that
                // has not been checked cannot know.
                if let Some(Tok::Word(name)) = self.peek() {
                    if !vocabulary::GRAMMAR_WORDS.contains(&name.as_str()) {
                        return Err(Diagnostic::illegal(
                            format!(
                                "`add_combinations` works on this table's own values, so it takes columns rather than a table: `add_combinations [a, b]`. To put the rows of `{name}` underneath this table's, the verb is `add_rows`"
                            ),
                            self.peek_span(),
                        ));
                    }
                }

                if let Some(Listed::Refused(refusal)) = self.listed_elsewhere("add_combinations", start) {
                    return Err(refusal);
                }
                let names = self.expect_columns(
                    "`add_combinations` needs the columns whose combinations to make, in brackets: `add_combinations [a, b]`",
                )?;

                // `by` holds its usual meaning — the columns that say which rows
                // correspond — and here it decides where the crossing happens.
                // Without it the whole table is one group.
                let by = if self.eat_word("by") {
                    self.by_of_a_step(
                        "`by` needs the columns to make the combinations inside, in brackets",
                        "`by` needs the columns to make the combinations inside, in brackets: `by [store]`",
                    )?
                } else {
                    Vec::new()
                };

                let end = by
                    .last()
                    .or_else(|| names.last())
                    .map(|n| n.span)
                    .unwrap_or(start);
                Ok(Step::AddCombinations { names, by, span: start.to(end) })
            }

            "add" | "summarize" => {
                // `add where name starts with "q" as value * 2`: one value for every
                // column whose name matches, instead of a list written out. A
                // step may hold several, beside the values it names.
                let mut across: Vec<Across> = Vec::new();
                let mut reached;
                let mut values = Vec::new();
                loop {
                    if self.eat_word("where") {
                        let selector = self.expression()?;
                        let at = self.peek_span();
                        let value = if self.eat_word("as") {
                            self.expression()?
                        } else if let Some(value) = self.value_beside() {
                            return Err(Diagnostic::illegal(
                                format!(
                                    "what to make of each column belongs to the `where` that chooses them: `{word} where {} as {}`",
                                    crate::check::written(&selector),
                                    crate::check::written(&value)
                                ),
                                value.span(),
                            ));
                        } else if matches!(self.peek(), None | Some(Tok::Comma)) || ["by", "then", "name"].iter().any(|w| self.at_word(w)) {
                            Expr::Call { name: NOTHING_MADE.to_string(), args: Vec::new(), span: selector.span() }
                        } else {
                            let value = self.expression()?;
                            return Err(Diagnostic::illegal(
                                format!(
                                    "what to make of each column goes after `as`: `{word} where {} as {}`",
                                    crate::check::written(&selector),
                                    crate::check::written(&value)
                                ),
                                at,
                            ));
                        };
                        reached = value.span();
                        let name = if self.at_word("name") { Some(self.template()?) } else { None };
                        if let Some(name) = &name {
                            reached = name.span;
                        }
                        across.push(Across { at: values.len(), selector, value, name });
                        if !matches!(self.peek(), Some(Tok::Comma)) {
                            break;
                        }
                        self.at += 1;
                        continue;
                    }
                    if let Some(value) = self.unnamed_value() {
                        reached = value.value.span();
                        values.push(value);
                        if !matches!(self.peek(), Some(Tok::Comma)) {
                            break;
                        }
                        self.at += 1;
                        continue;
                    }
                    let bracket = self.peek_span();
                    let name = self.one_column(&word, &format!(
                        "`{word}` names the column it is making, in brackets: `{word} [name] as ...`"
                    ))?;
                    // **A column kept as it is, beside a group's aggregate**
                    // (2026-12-05), as SQL's `SELECT revenue, sum(revenue)`
                    // would write it, is most often a reader who wants every
                    // row with its group's value beside it, which is `add`'s.
                    let bare = word == "summarize"
                        && !self.at_word("as")
                        && (matches!(self.peek(), None | Some(Tok::Comma)) || self.at_word("by") || self.at_word("then"));
                    if bare {
                        let column = crate::parse::piece(&name.text);
                        let by: Option<Vec<String>> = self.tokens[self.at..]
                            .windows(2)
                            .take_while(|pair| !matches!(&pair[0].tok, Tok::Word(w) if w == "then"))
                            .find_map(|pair| match (&pair[0].tok, &pair[1].tok) {
                                (Tok::Word(w), Tok::Columns(names)) if w == "by" => Some(names.iter().map(|n| n.text.clone()).collect()),
                                _ => None,
                            });
                        if by.as_ref().is_some_and(|by| by.contains(&name.text)) {
                            return Err(Diagnostic::illegal(
                                format!("`[{column}]` is one of the columns in `by`, so each row of the answer already holds it. Leave it out here, and name only the values `summarize` computes"),
                                bracket,
                            ));
                        }
                        // **What it is told depends on what kind of column it
                        // is** (2026-12-06), which only the checker knows: told
                        // `total` here, a text or a date column was refused
                        // again when the reader pasted it. So it goes on as
                        // `[x] as [x]`, name and value on the bracket's one
                        // span, which no written value can share with its name,
                        // and the checker says it with the column's kind.
                        let held = Name { text: name.text.clone(), span: bracket };
                        reached = bracket;
                        values.push(Named { name: held.clone(), value: Expr::Column(held) });
                    } else {
                        self.expect_word("as", &says_what(&word, &name))?;
                        let value = self.expression()?;
                        reached = value.span();
                        values.push(Named { name, value });
                    }
                    if !matches!(self.peek(), Some(Tok::Comma)) {
                        break;
                    }
                    self.at += 1;
                }

                let by = if self.eat_word("by") {
                    self.by_of_a_step(
                        "`by` needs the columns that say which rows go together, in brackets",
                        "`by` needs the columns that say which rows go together, in brackets: `by [product]`",
                    )?
                } else {
                    Vec::new()
                };

                let end = by
                    .last()
                    .map(|n| n.span)
                    .unwrap_or(reached);
                let span = start.to(end);
                if word == "add" {
                    Ok(Step::Add { values, by, across, span })
                } else {
                    Ok(Step::Summarize { values, by, across, span })
                }
            }

            "sort" => {
                // `sort` deliberately does not take the word `by`. `by` names the
                // columns that say which rows go together, in `summarize` and in
                // `add`; a sort key says nothing about which rows correspond. One
                // word doing one job is worth more than the extra syllable.
                //
                // Each example below is the reader's own step mended, so it
                // sorts on what they named.
                if self.at_word("by") {
                    let by = self.peek_span();
                    // `by` goes, with the space after it, and a bare name
                    // after it gets its brackets.
                    let mut edits = Vec::new();
                    let mut bare = String::new();
                    if let Some(next) = self.tokens.get(self.at + 1) {
                        edits.push((Span::new(by.start, next.span.start - by.start), ""));
                        if let Tok::Word(w) = &next.tok {
                            if !vocabulary::GRAMMAR_WORDS.contains(&w.as_str()) {
                                bare = format!("[{}]", piece(w));
                            }
                        }
                        if !bare.is_empty() {
                            edits.push((next.span, bare.as_str()));
                        }
                    }
                    let mended = self.step_edited(&edits).filter(|s| s.contains('['));
                    let message = match mended {
                        Some(s) if s.contains(" descending") => format!("`sort` does not take the word `by`. Write `{s}`"),
                        Some(s) => format!("`sort` does not take the word `by`. Write `{s}`, and `descending` after it to run the other way"),
                        None => "`sort` does not take the word `by`. Write `sort [column]`, and `descending` after it to run the other way".to_string(),
                    };
                    return Err(Diagnostic::illegal(message, by));
                }
                if let Some(refusal) = self.a_column_first("sort") {
                    return Err(refusal);
                }
                let mut keys = Vec::new();
                // **`all_but` chooses columns, and `sort` names the ones it
                // orders by** (2026-12-05). It is read here and refused by
                // the checker, which can name the other columns: the parser
                // has no table, and its example sorted by the very column the
                // reader had left out (2026-12-06).
                //
                // **The caret is under the verb and its `all_but`**
                // (2026-12-06), as it is for `drop_missing`.
                let but = self.peek_span();
                let all_but = self.eat_word("all_but");
                if all_but && !matches!(self.peek(), Some(Tok::Columns(_))) {
                    return Err(Diagnostic::illegal(
                        "`all_but` chooses columns, and `sort` takes the columns it orders by, each in its own brackets, the first one deciding first: `sort [when]`",
                        start.to(but),
                    ));
                }
                loop {
                    if self.at_word("where") {
                        return Err(self.columns_by_a_question("sort", start));
                    }
                    // The columns `all_but` leaves out are one bracket, as
                    // `pick all_but` writes them.
                    //
                    // **A `descending` after them is read too** (2026-12-06):
                    // it was told a `then` is missing, under the word. It
                    // turns every column the checker's example names.
                    if all_but {
                        let columns = self.expect_columns("")?;
                        let descending = self.eat_word("descending");
                        keys = columns.into_iter().map(|column| SortKey::new(column, descending)).collect();
                        break;
                    }
                    // **A minus sign before a key**, pandas' and data.table's
                    // way round (2026-12-06), was told `sort` needs a column,
                    // with `sort [when]` for an example.
                    //
                    // **Every column in its bracket is turned, and a
                    // `descending` after it is taken in** (2026-12-06):
                    // `-[revenue, cost]` was shown `sort [when]`, and `-[revenue]
                    // descending` was shown `descending` twice.
                    if matches!(self.peek(), Some(Tok::Minus)) {
                        let minus = self.peek_span();
                        let key = match self.tokens.get(self.at + 1) {
                            Some(Token { tok: Tok::Columns(names), span }) if !names.is_empty() => Some((names.iter().map(|n| n.text.clone()).collect::<Vec<_>>(), *span)),
                            Some(Token { tok: Tok::Word(w), span }) if !vocabulary::GRAMMAR_WORDS.contains(&w.as_str()) => Some((vec![w.clone()], *span)),
                            _ => None,
                        };
                        if let Some((names, at)) = key {
                            let through = self.through_descending(minus.to(at), self.at + 2);
                            let written = names.iter().map(|n| format!("[{}] descending", piece(n))).collect::<Vec<_>>().join(", ");
                            let example = self.step_with(through, &written).unwrap_or_else(|| format!("sort {written}"));
                            return Err(Diagnostic::illegal(
                                format!("a minus sign does not turn the order round. The other direction is written after the column, in full: `{example}`"),
                                through,
                            ));
                        }
                    }
                    if let Some(Tok::Word(w)) = self.peek() {
                        // **dplyr's `desc([revenue])`**, a reader's first
                        // guess at the other direction (2026-12-05), is the
                        // key written the grammar's way round.
                        if w.eq_ignore_ascii_case("desc") {
                            let at = self.peek_span();
                            // The columns inside, bracketed or bare, up to
                            // the parenthesis that closes it. **Anything else
                            // inside is passed over** (2026-12-06): a `missing`
                            // there sent `desc` on to be read as a column, and
                            // it was shown `sort [desc]([revenue], missing)`.
                            let wrapped = (|| {
                                if !matches!(self.tokens.get(self.at + 1).map(|t| &t.tok), Some(Tok::OpenParen)) {
                                    return None;
                                }
                                let mut names = Vec::new();
                                let mut depth = 0;
                                for (i, token) in self.tokens.iter().enumerate().skip(self.at + 1) {
                                    match &token.tok {
                                        Tok::OpenParen => depth += 1,
                                        Tok::CloseParen => {
                                            depth -= 1;
                                            if depth == 0 {
                                                return Some((names, at.to(token.span), i + 1));
                                            }
                                        }
                                        Tok::Word(w) if w == FLOW_WORD => return None,
                                        Tok::Columns(ns) => names.extend(ns.iter().map(|n| n.text.clone())),
                                        // A bare name is a column, and a name
                                        // before a `(` a function around one.
                                        Tok::Word(w)
                                            if depth == 1
                                                && !vocabulary::GRAMMAR_WORDS.contains(&w.as_str())
                                                && !matches!(self.tokens.get(i + 1).map(|t| &t.tok), Some(Tok::OpenParen)) =>
                                        {
                                            names.push(w.clone())
                                        }
                                        _ => {}
                                    }
                                }
                                None
                            })();
                            // Every column inside it runs the other way, so
                            // `desc([revenue], [cost])` is two keys
                            // (2026-12-06); it was shown `sort [desc](...)`.
                            if let Some((names, through, after)) = wrapped {
                                let through = self.through_descending(through, after);
                                let key = if names.is_empty() {
                                    "[when] descending".to_string()
                                } else {
                                    names.iter().map(|n| format!("[{}] descending", piece(n))).collect::<Vec<_>>().join(", ")
                                };
                                let example = self.step_with(through, &key).unwrap_or_else(|| format!("sort {key}"));
                                return Err(Diagnostic::illegal(
                                    format!("there is no word `{w}`. The other direction is written after the column, in full: `{example}`"),
                                    through,
                                ));
                            }
                        }
                        if !vocabulary::GRAMMAR_WORDS.contains(&w.as_str()) {
                            let at = self.peek_span();
                            let example = self
                                .step_with(at, &format!("[{}]", piece(w)))
                                .unwrap_or_else(|| "sort [when]".to_string());
                            return Err(Diagnostic::illegal(
                                format!("`sort` needs the column to order by, in brackets: `{example}`"),
                                at,
                            ));
                        }
                    }
                    let column = self.one_column(
                        "sort",
                        "`sort` needs the column to order by, in brackets: `sort [when]`",
                    )?;
                    let descending = self.eat_word("descending");
                    // **SQL's `DESC` and dplyr's `desc`**, written after the
                    // key (2026-12-05), were told a `then` is missing, which
                    // sent the reader to the wrong end of the step.
                    if !descending {
                        if let Some(Tok::Word(w)) = self.peek() {
                            if w.eq_ignore_ascii_case("desc") || w == "decreasing" {
                                let w = w.clone();
                                let word = self.peek_span();
                                let example = self
                                    .step_with(word, "descending")
                                    .unwrap_or_else(|| "sort [column] descending".to_string());
                                return Err(Diagnostic::illegal(
                                    format!("there is no word `{w}`. The other direction is written in full: `{example}`"),
                                    word,
                                ));
                            }
                        }
                    }
                    let up = match self.peek() {
                        Some(Tok::Word(w)) if w == "ascending" || w.eq_ignore_ascii_case("asc") || w == "increasing" => Some(w.clone()),
                        _ => None,
                    };
                    if let Some(w) = up {
                        // The word goes, with the space before it.
                        let word = self.peek_span();
                        let before = self.tokens[self.at - 1].span;
                        let gap = before.start + before.len;
                        let example = self
                            .step_with(Span::new(gap, word.start + word.len - gap), "")
                            .unwrap_or_else(|| "sort [column]".to_string());
                        return Err(Diagnostic::illegal(
                            format!("there is no word `{w}`, because ascending is what `sort` does when nothing is asked of it. Write `{example}`"),
                            word,
                        ));
                    }
                    keys.push(SortKey::new(column, descending));
                    if !matches!(self.peek(), Some(Tok::Comma)) {
                        break;
                    }
                    self.at += 1;
                }
                // `missing first` / `missing last`, once, after every key.
                //
                // **It follows the keys rather than attaching to one**, because
                // one backend cannot write it per key: pandas' `na_position`
                // takes a single value for the whole call. Reading it as a
                // trailing clause is also what the sentence sounds like — the
                // keys say what to order by, and this says what to do with the
                // rows that cannot answer.
                let mut missing_first = false;
                if self.eat_word("missing") {
                    if self.eat_word("first") {
                        missing_first = true;
                    } else if !self.eat_word("last") {
                        let example =
                            self.step_mended("first").unwrap_or_else(|| "sort [when] missing first".to_string());
                        return Err(Diagnostic::illegal(
                            format!("`missing` says where the rows with no value go, and takes `first` or `last`: `{example}`. Without it they go last"),
                            self.peek_span(),
                        ));
                    }
                }
                let span = start.to(keys.last().map(|k| k.column.span).unwrap_or(start));
                Ok(Step::Sort { keys, missing_first, all_but, span })
            }

            // One arm for both ends. They differ in which rows survive and in
            // nothing else, so the shape, the `by` clause and the two messages
            // are shared rather than written twice with one word changed.
            "take" | "take_last" => match self.next() {
                Some(Token { tok: Tok::Whole(n), span }) if n >= 0 => {
                    let by = if self.eat_word("by") {
                        self.by_of_a_step(
                            "`by` needs the columns that say which rows go together, in brackets",
                            "`by` needs the columns that say which rows go together, in brackets: `by [id]`",
                        )?
                    } else {
                        Vec::new()
                    };
                    // `with ties` reads as two words and is one marker. `with`
                    // introduces it and `ties` is the only thing it introduces,
                    // so a `with` followed by anything else is a mistake worth
                    // naming here rather than letting it reach the next step.
                    let mut end = by.last().map(|n| n.span).unwrap_or(span);
                    let mut ties = false;
                    if self.eat_word("with") {
                        let where_ties = self.peek_span();
                        if !self.eat_word("ties") {
                            let example = self
                                .step_mended("ties")
                                .unwrap_or_else(|| format!("{word} {n} with ties"));
                            return Err(Diagnostic::illegal(
                                format!("the only thing `{word}` takes after `with` is `ties`: `{example}`"),
                                where_ties,
                            ));
                        }
                        ties = true;
                        end = where_ties;
                    }
                    Ok(Step::Take {
                        count: n as u64,
                        by,
                        last: word == "take_last",
                        ties,
                        span: start.to(end),
                    })
                }
                // Python's `[-1]` counts from the end, and so does a reader who writes `take(-1)`.
                Some(Token { tok: Tok::Minus, span }) if matches!(self.peek(), Some(Tok::Whole(_))) => {
                    let Some(Token { tok: Tok::Whole(n), span: number }) = self.next() else { unreachable!() };
                    let (end, other, from) = if word == "take" { ("last", "take_last", "top") } else { ("first", "take", "bottom") };
                    let rows = if n == 1 { format!("The {end} row is") } else { format!("The {end} {n} rows are") };
                    Err(Diagnostic::illegal(
                        format!("`{word}` counts rows from the {from}, so its number is not below 0. {rows} `{other} {n}`"),
                        span.to(number),
                    ))
                }
                Some(Token { span, .. }) => Err(Diagnostic::illegal(
                    format!("`{word}` needs a whole number of rows: `{word} 10`"),
                    span,
                )),
                None => Err(Diagnostic::illegal(
                    format!("`{word}` needs a whole number of rows: `{word} 10`"),
                    start,
                )),
            },

            "lengthen" => {
                if let Some(Listed::Refused(refusal)) = self.listed_elsewhere("lengthen", start) {
                    return Err(refusal);
                }
                // **The columns are chosen exactly the way `pick` chooses
                // them**, which is why the commonest reshaping of all — every
                // column except the identifier — is `all_but [id]` and cost
                // nothing to build. tidyr spends an argument and a family of
                // selector helpers on this.
                let mut names = Vec::new();
                let mut all_but = false;
                let mut condition = None;
                let mut end = start;
                if self.eat_word("where") {
                    let e = self.expression()?;
                    end = e.span();
                    condition = Some(e);
                } else {
                    all_but = self.eat_word("all_but");
                    names = self.expect_columns(if all_but {
                        "`all_but` needs the columns to leave where they are, in brackets: `lengthen all_but [id]`"
                    } else {
                        "`lengthen` needs the columns that become rows, in brackets: `lengthen [q1, q2, q3]`. `all_but` before the brackets names the ones to leave instead, and a `where` chooses them by the shape of their names"
                    })?;
                    if let Some(last) = names.last() {
                        end = last.span;
                    }
                }

                // **The two new columns default to `name` and `value`**, which
                // are the grammar's own words for what a column is called and
                // what it holds. So the sentence with no naming clause teaches
                // the vocabulary that the next sentence needs, and `lengthen
                // [a, b] then widen` is the round trip spelled with nothing at
                // all.
                let mut name = Pattern::single("name", start);
                let mut value = None;
                if self.eat_word("as") {
                    let (n, v, at) = self.naming("lengthen", false)?;
                    if let Some(n) = n {
                        name = n;
                    }
                    // `naming` hands back an expression because `widen`'s value
                    // is one. `lengthen`'s is a column being created, and the
                    // reader was already held to brackets when it was read.
                    value = match v {
                        Some(Expr::Column(c)) => Some(c),
                        Some(other) => {
                            return Err(Diagnostic::illegal(
                                "`value` names the column that will hold the values, so it is a name rather than a value: `value [answer]`",
                                other.span(),
                            ))
                        }
                        None => None,
                    };
                    end = at;
                }

                if name.has_value() && value.is_some() {
                    return Err(Diagnostic::illegal(
                        "the pattern already says where the value columns are named, with `{value}`, so there is nothing for `value` to name. Drop one of the two",
                        name.span,
                    ));
                }

                Ok(Step::Lengthen {
                    names,
                    all_but,
                    condition,
                    name,
                    value,
                    resolved: None,
                    span: start.to(end),
                })
            }

            "widen" => {
                // **The defaults are the same two words `lengthen` makes**, so
                // `lengthen [a, b] then widen` is the round trip written with
                // nothing at all. That is not a trick: these two verbs are
                // inverses, and a reader who sees that in one line has learned
                // what both of them do.
                let mut end = start;
                let (name, value) = if self.at_word("name") || self.at_word("value") {
                    let (n, v, at) = self.naming("widen", true)?;
                    end = at;
                    (n, v)
                } else {
                    (None, None)
                };
                let name = name.unwrap_or_else(|| Pattern::single("name", start));
                let value = value.unwrap_or_else(|| {
                    Expr::Column(Name { text: "value".into(), span: start })
                });
                if name.has_value() {
                    // The example is the reader's step with the `{value}`
                    // piece taken out of their pattern, with the text that
                    // joined it to the piece before it, or after it where it
                    // came first.
                    let mut kept = name.clone();
                    while let Some(i) = kept.parts.iter().position(|p| *p == PatternPart::Value) {
                        kept.parts.remove(i);
                        kept.literals.remove(if i > 0 { i } else { i + 1 });
                    }
                    if kept.literals.iter().all(String::is_empty) && kept.parts.len() == 1 {
                        kept.quoted = false;
                    }
                    let example = Some(kept)
                        .filter(|k| k.parts.iter().any(|p| matches!(p, PatternPart::Named(_))))
                        .and_then(|k| self.step_with(name.span, &k.text()))
                        .unwrap_or_else(|| "widen name [question], value [answer]".to_string());
                    return Err(Diagnostic::illegal(
                        format!("`{{value}}` says a piece of the name picks which value column a row belongs to, which is a question for `lengthen`. Here `value` says what fills the cells, and it takes one value: `{example}`"),
                        name.span,
                    ));
                }

                // `by`, `missing` and `giving` are markers on the step, the way
                // `join` carries `by` and `unmatched`. They are read in any
                // order, because there is no reading in which one has to come
                // before another and refusing an order nobody could predict is
                // a rule to memorize for nothing.
                let mut by = Vec::new();
                let mut missing = None;
                let mut giving = Vec::new();
                loop {
                    let at = self.peek_span();
                    if self.eat_word("by") {
                        if !by.is_empty() {
                            return Err(Diagnostic::illegal("`by` is already here once", at));
                        }
                        by = self.by_of_a_step(
                            "`by` needs the columns that say which rows go together, in brackets",
                            // `[id]`, as `widen`'s note writes it where no column
                            // is left to name: `[student]` was the manual's own
                            // column, shown to a reader whose table has none
                            // (owed since round 17).
                            "`by` needs the columns that say which rows go together, in brackets: `by [id]`",
                        )?;
                        end = by.last().map(|n| n.span).unwrap_or(end);
                    } else if self.eat_word("missing") {
                        if missing.is_some() {
                            return Err(Diagnostic::illegal("`missing` is already here once", at));
                        }
                        let e = self.expression()?;
                        end = e.span();
                        missing = Some(e);
                    } else if self.eat_word("giving") {
                        if !giving.is_empty() {
                            return Err(Diagnostic::illegal("`giving` is already here once", at));
                        }
                        giving = self.columns_after(
                            "`giving` needs the columns this makes, in brackets",
                            "`giving` needs the columns this makes, in brackets: `giving [q1, q2, q3]`",
                        )?;
                        end = giving.last().map(|n| n.span).unwrap_or(end);
                    } else {
                        break;
                    }
                }

                Ok(Step::Widen { name, value, by, missing, giving, span: start.to(end) })
            }

            "join" => {
                // The other table is a bare name, the way the head of the
                // pipeline is. It is the only place in the grammar besides the
                // head where a table is named, and it is spelled the same way
                // there so that reading one teaches the other.
                let (other, other_span) = match self.next() {
                    // **`then (products)` keeps the reader's `by`** (round
                    // 14): it was read as a table in parentheses, whose
                    // example held none of the step's other words.
                    Some(Token { tok: Tok::Word(w), span }) if w == FLOW_WORD && self.then_parenthesized().is_some() => {
                        let (table, parens) = self.then_parenthesized().expect("asked just above");
                        let example = self
                            .across_then(start, span.to(parens), &table)
                            .unwrap_or_else(|| "join products by [id]".to_string());
                        return Err(Diagnostic::illegal(
                            format!("`join` needs the table to join to, by name: `{example}`"),
                            span.to(parens),
                        ));
                    }
                    // **A table in parentheses with no word before it is
                    // the table, and the reader's `by` stays** (round 15):
                    // `join (products) by [product]` was shown the fixed
                    // `join products by [id]` under its `(`.
                    Some(Token { tok: Tok::OpenParen, .. }) if self.parenthesized_at(self.at - 1).is_some() => {
                        let (table, parens) = self.parenthesized_at(self.at - 1).expect("asked just above");
                        let example = self.step_with(parens, &table).unwrap_or_else(|| "join products by [id]".to_string());
                        return Err(Diagnostic::illegal(
                            format!("`join` takes the table to join to by its name, written as it stands: `{example}`"),
                            parens,
                        ));
                    }
                    Some(Token { tok: Tok::Word(_), span }) if matches!(self.peek(), Some(Tok::OpenParen)) => {
                        let (whole, _, step) = self.table_in_parentheses(span, "products");
                        return Err(Diagnostic::illegal(
                            format!(
                                "`join` takes the table to join to by its name, written as it stands: `{}`",
                                step.unwrap_or_else(|| "join products by [id]".to_string())
                            ),
                            whole,
                        ));
                    }
                    Some(Token { tok: Tok::Word(name), span })
                        if !vocabulary::GRAMMAR_WORDS.contains(&name.as_str()) =>
                    {
                        let named = self.qualified(name, span)?;
                        // **No `,` goes before `join`'s `by`**, which `matching`
                        // has inside its parentheses: `join products, by
                        // [product]` was told a `then` was missing.
                        if matches!(self.peek(), Some(Tok::Comma))
                            && matches!(self.tokens.get(self.at + 1).map(|t| &t.tok), Some(Tok::Word(w)) if w == "by")
                        {
                            let comma = self.peek_span();
                            let example = self.step_with(comma, "").unwrap_or_else(|| "join products by [id]".to_string());
                            return Err(Diagnostic::illegal(
                                format!("`join` takes its table and `by` with nothing between them: `{example}`"),
                                comma,
                            ));
                        }
                        named
                    }
                    // A word of the grammar is no table's name, and the
                    // example keeps what the reader wrote after it. **`then`
                    // ends the step it stands in**, so the words the reader
                    // meant for this one are the next step's: `join then by
                    // [product]` was shown the fixed `join products by [id]`
                    // (round 13).
                    Some(Token { tok: Tok::Word(w), span }) => {
                        let example = if w == FLOW_WORD {
                            self.across_then(start, span, "products")
                        } else {
                            self.step_with(span, "products")
                        };
                        let example = example.unwrap_or_else(|| "join products by [id]".to_string());
                        return Err(Diagnostic::illegal(
                            format!("`join` needs the table to join to, by name: `{example}`"),
                            span,
                        ));
                    }
                    // Columns where the table goes are what the reader means
                    // to join by, so they are the example's key.
                    Some(Token { tok, span }) => {
                        let example = match &tok {
                            Tok::Columns(_) if self.at_word("by") => self.step_with(span, "products"),
                            Tok::Columns(names) => {
                                let keys = names.iter().map(|n| piece(&n.text)).collect::<Vec<_>>().join(", ");
                                self.step_with(span, &format!("products by [{keys}]"))
                            }
                            _ => None,
                        };
                        return Err(Diagnostic::illegal(
                            format!(
                                "`join` needs the table to join to, by name: `{}`",
                                example.unwrap_or_else(|| "join products by [id]".to_string())
                            ),
                            span,
                        ));
                    }
                    None => {
                        return Err(Diagnostic::illegal(
                            "`join` needs the table to join to, by name: `join products by [id]`",
                            start,
                        ))
                    }
                };

                // `by` is optional here and not in `summarize`, because two
                // tables can say for themselves which columns correspond and one
                // table cannot. Leaving it out is answered by an assumption
                // rather than a refusal (§10).
                let by = if self.eat_word("by") {
                    self.join_keys(
                        "`by` needs the columns that say which rows correspond, in brackets",
                        "`by` needs the columns that say which rows correspond, in brackets: `by [id]`, or `by [customer_id] is [id]` where the two tables name it differently",
                    )?
                } else {
                    Vec::new()
                };

                let mut unmatched = Unmatched::This;
                let mut end = other_span;
                if self.eat_word("unmatched") {
                    // **The caret is the marker's and the reader's**, because
                    // the example is the whole clause: under `both` alone it
                    // read `unmatched unmatched "both"`, and with nothing after
                    // the marker the caret stood on `join`.
                    let marker = self.tokens[self.at - 1].span;
                    match self.next() {
                        Some(Token { tok: Tok::Text(word), span }) => {
                            unmatched = Unmatched::read(&word).ok_or_else(|| {
                                Diagnostic::illegal(
                                    format!(
                                        "`unmatched` takes {}, and `\"{word}\"` is none of them. It says whose unmatched rows survive: `\"this\"` keeps this table's, `\"none\"` keeps neither, `\"both\"` keeps both",
                                        vocabulary::list_or(Unmatched::ALL)
                                    ),
                                    span,
                                )
                            })?;
                            end = span;
                        }
                        Some(Token { tok, span }) => {
                            // **The reader's choice, wherever they put it, and
                            // the caret over all of it** (round 13): `unmatched
                            // (both)` was shown `unmatched "both"` under
                            // `unmatched (`, which left `both)` behind, and
                            // `unmatched none, both` left `, both`. One choice
                            // goes there, so it is the first one written.
                            self.at -= 1;
                            let written = self.names_written();
                            self.at += 1;
                            let (choice, reach) = match (&tok, written) {
                                (Tok::Word(w), _) if w == FLOW_WORD => ("both".to_string(), marker),
                                (_, Some((names, reach))) => {
                                    let choice = names.iter().find(|n| Unmatched::read(n).is_some()).cloned();
                                    (choice.unwrap_or_else(|| "both".to_string()), marker.to(reach))
                                }
                                (Tok::Word(w), None) if Unmatched::read(w).is_some() => (w.clone(), marker.to(span)),
                                _ => ("both".to_string(), marker.to(span)),
                            };
                            return Err(Diagnostic::illegal(
                                format!(
                                    "`unmatched` takes {}, written in double quotes: `unmatched \"{choice}\"`",
                                    vocabulary::list_or(Unmatched::ALL)
                                ),
                                reach,
                            ));
                        }
                        None => {
                            return Err(Diagnostic::illegal(
                                format!(
                                    "`unmatched` takes {}, written in double quotes: `unmatched \"both\"`",
                                    vocabulary::list_or(Unmatched::ALL)
                                ),
                                marker,
                            ))
                        }
                    }
                }

                let span = start.to(end);
                Ok(Step::Join {
                    other: Name { text: other, span: other_span },
                    by,
                    unmatched,
                    span,
                })
            }

            _ => unreachable!("the verb list and this match are the same list"),
        }
    }

    // -- expressions -------------------------------------------------------

    fn expression(&mut self) -> Result<Expr, Diagnostic> {
        self.or()
    }

    fn or(&mut self) -> Result<Expr, Diagnostic> {
        let first = self.peek_span();
        let mut left = self.and()?;
        while self.at_word("or") {
            self.at += 1;
            let right = self.and()?;
            let span = first.to(self.tokens[self.at - 1].span);
            left = Expr::Logic { op: Logic::Or, left: Box::new(left), right: Box::new(right), span };
        }
        Ok(left)
    }

    fn and(&mut self) -> Result<Expr, Diagnostic> {
        let first = self.peek_span();
        let mut left = self.negation()?;
        while self.at_word("and") {
            self.at += 1;
            let right = self.negation()?;
            let span = first.to(self.tokens[self.at - 1].span);
            left = Expr::Logic { op: Logic::And, left: Box::new(left), right: Box::new(right), span };
        }
        Ok(left)
    }

    fn negation(&mut self) -> Result<Expr, Diagnostic> {
        if self.at_word("not") {
            let start = self.peek_span();
            self.at += 1;
            let inner = self.negation()?;
            // To the last token read, so `not (…)` is underlined to its `)`:
            // a group hands back what it holds, and that ends inside it.
            let span = start.to(self.tokens[self.at - 1].span);
            return Ok(Expr::Not { inner: Box::new(inner), span });
        }
        self.comparison()
    }

    fn comparison(&mut self) -> Result<Expr, Diagnostic> {
        // **From the first token to the last token read**, as `not` is: a
        // group hands back what it holds, so a span built from the two sides
        // stopped inside the reader's parentheses, and `name is ([region])`,
        // told `name is "region"` under it, kept a stray `)` when followed.
        let first = self.peek_span();
        let left = self.additive()?;

        // `is`, and everything that can follow it: a value, `not`, `missing`, or
        // `in` and a set.
        if self.at_word("is") {
            let is = self.peek_span();
            self.at += 1;
            let negated = self.eat_word("not");
            if self.eat_word("in") {
                let (set, end) = self.value_set(is, negated)?;
                return Ok(Expr::In { left: Box::new(left), set, negated, span: first.to(end) });
            }
            if self.at_word("missing") {
                let end = self.peek_span();
                self.at += 1;
                let span = first.to(end);
                return Ok(Expr::IsMissing { inner: Box::new(left), negated, span });
            }
            let right = self.additive()?;
            let span = first.to(self.tokens[self.at - 1].span);
            let op = if negated { Compare::IsNot } else { Compare::Is };
            return Ok(Expr::Compare { op, left: Box::new(left), right: Box::new(right), span });
        }

        // **`in { … }` and `not in { … }` need their `is`**, as `is missing` has
        // it: `[region] is in {"West"}` reads aloud as English, and the two
        // questions are asked the same way. The refusal holds the set as it was
        // written, so the example goes where the carets are.
        let bare = self.peek_span();
        let negated = self.at_word("not")
            && self.tokens.get(self.at + 1).map(|t| &t.tok) == Some(&Tok::Word("in".into()));
        if negated {
            self.at += 1;
        }
        if self.eat_word("in") {
            let open = self.peek_span();
            let (_, end) = self.value_set(bare, negated)?;
            let asked = if negated { "is not in" } else { "is in" };
            return Err(Diagnostic::illegal(
                format!("a set of values is asked about with `is`: `{asked} {}`", &self.source[open.start..end.start + end.len]),
                bare.to(end),
            ));
        }

        // `starts with`, `ends with` and `contains`, which sit between their
        // operands the way `is` does.
        for (word, op) in
            [("starts", TextOp::Starts), ("ends", TextOp::Ends), ("contains", TextOp::Contains)]
        {
            if self.at_word(word) {
                let asked = self.peek_span();
                self.at += 1;
                let whole = op == TextOp::Contains || self.eat_word("with");
                let from = self.at;
                let value = self.additive()?;
                if !whole {
                    let start = self.tokens[from].span.start;
                    let end = self.tokens[self.at - 1].span;
                    return Err(Diagnostic::illegal(
                        format!("`{word}` is followed by `with`: `{word} with {}`", &self.source[start..end.start + end.len]),
                        asked.to(end),
                    ));
                }
                let span = first.to(self.tokens[self.at - 1].span);
                return Ok(Expr::TextTest {
                    op,
                    left: Box::new(left),
                    value: Box::new(value),
                    span,
                });
            }
        }

        let op = match self.peek() {
            Some(Tok::Less) => Compare::Less,
            Some(Tok::LessOrEqual) => Compare::LessOrEqual,
            Some(Tok::Greater) => Compare::Greater,
            Some(Tok::GreaterOrEqual) => Compare::GreaterOrEqual,
            _ => return Ok(left),
        };
        self.at += 1;
        let right = self.additive()?;
        let span = first.to(self.tokens[self.at - 1].span);
        Ok(Expr::Compare { op, left: Box::new(left), right: Box::new(right), span })
    }

    /// The values in braces after `is in`. `marker` is where that began.
    fn value_set(&mut self, marker: Span, negated: bool) -> Result<(Vec<Expr>, Span), Diagnostic> {
        let open = self.peek_span();
        // **The examples are the whole `is in` clause, so the carets start at
        // its first word**: under the token after it, one put where it pointed
        // read `is in is in {...}`. Values the reader put in parentheses are
        // theirs, in braces.
        let asked = if negated { "is not in" } else { "is in" };
        if !matches!(self.peek(), Some(Tok::OpenBrace)) {
            if matches!(self.peek(), Some(Tok::OpenParen)) && self.closes_later(self.at) {
                let open_at = self.at;
                let whole = self.call_through(marker, open_at);
                let inside = &self.source[open.start + open.len..whole.start + whole.len - 1];
                return Err(Diagnostic::illegal(
                    format!("`{asked}` needs a set of values in braces, and parentheses group the parts of a value: `{asked} {{{}}}`", inside.trim()),
                    whole,
                ));
            }
            // **The reader's own values, in braces** (round 13): `in
            // "Central"` and `in Central` were shown the manual's `in {"West",
            // "East"}`, which followed answered all seven rows of a question
            // about Central, and `in Central, East` left `, East` behind. A
            // word written bare is the reader's text, so it is quoted; a
            // number stands as it was written.
            let value_of = |t: Option<&Token>| -> Option<String> {
                let t = t?;
                match &t.tok {
                    Tok::Word(w) if w != FLOW_WORD && !vocabulary::GRAMMAR_WORDS.contains(&w.as_str()) => {
                        Some(format!("\"{w}\""))
                    }
                    Tok::Text(_) | Tok::Whole(_) | Tok::Decimal(_) => {
                        Some(self.source[t.span.start..t.span.start + t.span.len].to_string())
                    }
                    _ => None,
                }
            };
            let mut values = Vec::new();
            let mut last = self.tokens[self.at - 1].span;
            let mut i = self.at;
            while let Some(v) = value_of(self.tokens.get(i)) {
                if matches!(self.tokens.get(i + 1).map(|t| &t.tok), Some(Tok::OpenParen)) {
                    values.clear();
                    break;
                }
                values.push(v);
                last = self.tokens[i].span;
                let comma = matches!(self.tokens.get(i + 1).map(|t| &t.tok), Some(Tok::Comma));
                if !comma || value_of(self.tokens.get(i + 2)).is_none() {
                    break;
                }
                i += 2;
            }
            if !values.is_empty() {
                return Err(Diagnostic::illegal(
                    format!("`{asked}` needs a set of values in braces: `{asked} {{{}}}`", values.join(", ")),
                    marker.to(last),
                ));
            }
            let reach = match self.peek() {
                Some(Tok::Word(w)) if w == FLOW_WORD => marker.to(last),
                Some(_) => marker.to(open),
                None => marker.to(last),
            };
            return Err(Diagnostic::illegal(
                format!("`{asked}` needs a set of values in braces: `{asked} {{\"West\", \"East\"}}`"),
                reach,
            ));
        }
        self.at += 1;
        let mut set = Vec::new();
        loop {
            if matches!(self.peek(), Some(Tok::CloseBrace)) {
                break;
            }
            set.push(self.primary()?);
            if matches!(self.peek(), Some(Tok::Comma)) {
                self.at += 1;
                continue;
            }
            break;
        }
        let close = self.peek_span();
        if !matches!(self.peek(), Some(Tok::CloseBrace)) {
            return Err(Diagnostic::illegal(
                "this set of values is never closed. Add a `}` after the last one",
                open,
            ));
        }
        self.at += 1;
        if set.is_empty() {
            return Err(Diagnostic::illegal(
                format!("this set has no values in it, so nothing could ever match it. Write the values between the braces: `{asked} {{\"West\", \"East\"}}`"),
                marker.to(close),
            ));
        }
        Ok((set, close))
    }

    fn additive(&mut self) -> Result<Expr, Diagnostic> {
        let first = self.peek_span();
        let mut left = self.multiplicative()?;
        loop {
            let op = match self.peek() {
                Some(Tok::Plus) => Arith::Add,
                Some(Tok::Minus) => Arith::Subtract,
                _ => break,
            };
            self.at += 1;
            let right = self.multiplicative()?;
            let span = first.to(self.tokens[self.at - 1].span);
            left = Expr::Arithmetic { op, left: Box::new(left), right: Box::new(right), span };
        }
        Ok(left)
    }

    fn multiplicative(&mut self) -> Result<Expr, Diagnostic> {
        let first = self.peek_span();
        let mut left = self.primary()?;
        loop {
            let op = match self.peek() {
                Some(Tok::Star) => Arith::Multiply,
                Some(Tok::Slash) => Arith::Divide,
                _ => break,
            };
            self.at += 1;
            let right = self.primary()?;
            let span = first.to(self.tokens[self.at - 1].span);
            left = Expr::Arithmetic { op, left: Box::new(left), right: Box::new(right), span };
        }
        Ok(left)
    }

    /// `by [customer]` after a step that takes none, as a call no reader can write, for
    /// the checker to take apart.
    fn stray_by(&mut self) -> Result<Option<Expr>, Diagnostic> {
        let at = self.peek_span();
        if !self.eat_word("by") {
            return Ok(None);
        }
        let columns = self.columns_after(
            "`by` names the columns that make the groups, in brackets",
            "`by` names the columns that make the groups, in brackets: `by [region]`",
        )?;
        Ok(Some(Expr::Call {
            name: crate::check::STRAY_BY.to_string(),
            args: columns.into_iter().map(Expr::Column).collect(),
            span: at.to(self.tokens[self.at - 1].span),
        }))
    }

    /// Whether `any` or `every` is next, asking its question of many columns.
    ///
    /// **`any([q1] > 4, [q2] > 4)` is R's, Python's and Julia's own function** (2026-12-26),
    /// and is read as a call for the checker to answer. Read as the grammar's word it was
    /// told that a parenthesis was never closed, and the parenthesis was there.
    fn at_quantifier(&self) -> bool {
        if !self.at_word("any") && !self.at_word("every") {
            return false;
        }
        if !matches!(self.tokens.get(self.at + 1).map(|t| &t.tok), Some(Tok::OpenParen)) {
            return true;
        }
        let mut depth = 0usize;
        let mut asks_the_name = false;
        let mut several = false;
        // The commas in `any (name is in {"price", "list"}) as …` are the set's.
        let mut in_a_set = false;
        for (at, t) in self.tokens.iter().enumerate().skip(self.at + 1) {
            match &t.tok {
                Tok::OpenBrace => in_a_set = true,
                Tok::CloseBrace => in_a_set = false,
                Tok::OpenParen => depth += 1,
                Tok::CloseParen if depth <= 1 => {
                    let as_next = matches!(self.tokens.get(at + 1).map(|t| &t.tok), Some(Tok::Word(w)) if w == "as");
                    return !several && (asks_the_name || as_next);
                }
                Tok::CloseParen => depth -= 1,
                Tok::Comma if depth == 1 && !in_a_set => several = true,
                Tok::Word(w) if w == "name" || w == "kind" => asks_the_name = true,
                Tok::Word(w) if w == FLOW_WORD => return true,
                _ => {}
            }
        }
        true
    }

    /// `any … as …` or `every … as …`, from its first word.
    fn quantified(&mut self) -> Result<Expr, Diagnostic> {
        let at = self.peek_span();
        let every = self.at_word("every");
        self.at += 1;
        let selector = self.expression()?;
        // The example is the reader's own step with the `as` put in.
        if !self.at_word("as") {
            let example = match self.step_tokens() {
                Some((_, last)) if self.at < last => {
                    let next = self.peek_span();
                    self.step_with(Span::new(next.start, 0), "as ")
                }
                _ => self.step_mended("as value > 3"),
            }
            .unwrap_or_else(|| "keep where any name starts with \"q\" as value > 3".to_string());
            return Err(Diagnostic::illegal(
                format!("a question about several columns also says what to ask of each of them, with `value` for what the column holds: `{example}`"),
                self.peek_span(),
            ));
        }
        self.at += 1;
        let test = self.expression()?;
        // **To the last token read**, as `and`, `or` and a comparison reach:
        // the test's own span stops inside the reader's `as (…)`, so an
        // example put where the caret pointed left their `)` standing alone.
        Ok(Expr::Quantified {
            every,
            span: at.to(self.tokens[self.at - 1].span),
            selector: Box::new(selector),
            test: Box::new(test),
        })
    }

    fn primary(&mut self) -> Result<Expr, Diagnostic> {
        let span = self.peek_span();
        // **A quantifier anywhere else is read, and then refused by the
        // checker** in words about where it may stand. Read only at the head of
        // a `keep`, `keep where not any …` fell through to the parser's general
        // shapes, and the reader was told to close a parenthesis that was
        // already closed.
        if self.loose {
            if let Some(read) = self.loosely() {
                return read;
            }
        } else if self.at_quantifier() {
            return self.quantified();
        }
        match self.peek().cloned() {
            Some(Tok::Columns(names)) => {
                self.at += 1;
                if names.len() != 1 {
                    return Err(Diagnostic::illegal(
                        "several columns were written where one value belongs. Write one column here",
                        span,
                    ));
                }
                Ok(Expr::Column(names.into_iter().next().unwrap()))
            }
            Some(Tok::Text(value)) => {
                self.at += 1;
                Ok(Expr::Text { value, span })
            }
            Some(Tok::Whole(value)) => {
                self.at += 1;
                Ok(Expr::Whole { value, span })
            }
            Some(Tok::Decimal(value)) => {
                self.at += 1;
                Ok(Expr::Decimal { value, span })
            }
            Some(Tok::Minus) => {
                self.at += 1;
                let inner = self.primary()?;
                let full = span.to(inner.span());
                Ok(Expr::Arithmetic {
                    op: Arith::Subtract,
                    left: Box::new(Expr::Whole { value: 0, span }),
                    right: Box::new(inner),
                    span: full,
                })
            }
            Some(Tok::OpenParen) => {
                self.at += 1;
                let inner = self.expression()?;
                if !matches!(self.peek(), Some(Tok::CloseParen)) {
                    return Err(Diagnostic::illegal(
                        "this group is never closed. Add a `)` after it",
                        span,
                    ));
                }
                self.at += 1;
                Ok(inner)
            }
            Some(Tok::Word(word)) => self.word_value(word, span),
            // **A method that another library gives a column** (2026-12-26). Python's binding
            // hands `col.price.rank(ascending=False)` on as `.rank([price], ascending = no)`,
            // and the grammar has none, so the checker tells its word.
            //
            // **One behind pandas' `.str` or `.dt` has both names**, `.str.len([product])`,
            // because a text's `len` counts its characters and a column's counts the rows.
            Some(Tok::Dot) => {
                let (mut look, mut method, mut whole) = (self.at, String::new(), span);
                while let (Some(Tok::Dot), Some(Token { tok: Tok::Word(part), span: at })) =
                    (self.tokens.get(look).map(|t| &t.tok), self.tokens.get(look + 1))
                {
                    method.push('.');
                    method.push_str(part);
                    whole = whole.to(*at);
                    look += 2;
                }
                if method.is_empty() || !matches!(self.tokens.get(look).map(|t| &t.tok), Some(Tok::OpenParen)) {
                    return Err(Diagnostic::illegal(A_VALUE_BELONGS, span));
                }
                self.at = look;
                self.called(method, whole)
            }
            _ => Err(Diagnostic::illegal(A_VALUE_BELONGS, span)),
        }
    }

    fn word_value(&mut self, word: String, span: Span) -> Result<Expr, Diagnostic> {
        // The flow word is structural and may never appear inside an expression.
        // Reaching it here means a clause was left unfinished, and saying so is
        // more use than reporting whatever the next step's verb turned out to be.
        if word == FLOW_WORD {
            return Err(Diagnostic::illegal(
                format!("`{FLOW_WORD}` separates steps and cannot appear inside a value. Something is missing before it"),
                span,
            ));
        }

        match word.as_str() {
            "yes" | "no" => {
                self.at += 1;
                return Ok(Expr::Truth { value: word == "yes", span });
            }
            "missing" => {
                self.at += 1;
                return Ok(Expr::Missing { span });
            }
            // The column's own name, which only `pick where` asks about. The
            // checker refuses it anywhere else, in its own words.
            "name" => {
                self.at += 1;
                return Ok(Expr::ColumnName { span });
            }
            // The column being worked on, inside `add where` / `summarize where`.
            "value" => {
                self.at += 1;
                return Ok(Expr::ColumnValue { span });
            }
            // What the column holds, inside a `where` that chooses columns.
            "kind" => {
                self.at += 1;
                return Ok(Expr::ColumnKind { span });
            }
            _ => {}
        }

        // The spellings a person arrives with. Each host writes truth and the
        // absent value its own way, and each of those ways is somebody's habit,
        // so the grammar names the one word it takes rather than reporting that
        // an unknown name appeared. Without this, `is TRUE` is told to write
        // `[TRUE]`, which invites making a column out of a typo.
        // `na.omit(...)` is a function's name, and no missing value.
        let named = matches!(self.tokens.get(self.at + 1).map(|t| &t.tok), Some(Tok::Dot));
        if let (false, Some(fix)) = (named, neutral_word_for(&word)) {
            return Err(Diagnostic::illegal(
                format!(
                    "the grammar writes this as `{fix}`, so there is one spelling rather than one per language. Write `{fix}` instead of `{word}`"
                ),
                span,
            ));
        }

        self.at += 1;

        // **Another library's dotted function name is read whole** (round
        // 18): `as.Date(…)`, `as.numeric(…)`, `np.sqrt(…)`. The word before
        // the dot was a bare word, so `as.Date` was told to write `[as]`, a
        // column nobody has, and the checker's list of other libraries' names
        // never met it. Read as one name it is a function the grammar does not
        // have, and is told the grammar's word. Only a chain that ends in `(`
        // is taken, so nothing the grammar reads otherwise is.
        let (word, span) = {
            let mut look = self.at;
            let mut parts = Vec::new();
            while let (Some(Tok::Dot), Some(Tok::Word(part))) = (
                self.tokens.get(look).map(|t| &t.tok),
                self.tokens.get(look + 1).map(|t| &t.tok),
            ) {
                parts.push((part.clone(), self.tokens[look + 1].span));
                look += 2;
            }
            if !parts.is_empty() && matches!(self.tokens.get(look).map(|t| &t.tok), Some(Tok::OpenParen)) {
                self.at = look;
                let mut name = word;
                let mut whole = span;
                for (part, at) in parts {
                    name.push('.');
                    name.push_str(&part);
                    whole = whole.to(at);
                }
                (name, whole)
            } else {
                (word, span)
            }
        };

        // `matching` is the one condition whose first argument is a table rather
        // than a value, so it is read here rather than by the argument loop
        // below, which parses values and would report a table name as a bare
        // word. Everything after the table is `join`'s own clause, spelled the
        // same way, because working out which columns correspond is one idea.
        if word == "matching" {
            return self.matching(span);
        }

        // `rank` takes a column in an *ordering* position, which is a sort key
        // and not a value, so it may carry `descending` exactly as `sort` does.
        // No other function takes one, which is why it is read here.
        if word == "rank" || word == "row_number" {
            return self.window(&word, span);
        }

        // `when` reads its arguments in pairs and may end with an `otherwise`,
        // so `name(value, value, ...)` is not the sentence it has. Same reason
        // `matching` is read here rather than looked up in the function table.
        if word == "when" {
            return self.conditional(span);
        }

        // `rolling` takes an aggregate call where every other function takes a
        // value, so it is read here for the reason `matching` is: the argument
        // loop below parses values, and would hand the checker a shape it
        // could only refuse with the wrong words.
        if word == "rolling" {
            return self.rolling(span);
        }

        // `look_up` reads its arguments in pairs and ends with an `otherwise`,
        // which is `when`'s shape, so it is read the way `when` is.
        if word == "look_up" {
            return self.lookup(span);
        }

        // A name in front of a group applies that name to what is inside.
        if !matches!(self.peek(), Some(Tok::OpenParen)) {
            // `row count()` and `unique count([shop])`.
            self.at -= 1;
            let one = self.two_words_for_one(&word, |w| vocabulary::is_ours(w));
            self.at += 1;
            if let Some((whole, joined)) = one {
                let step = self.step_with(whole, &joined).map(|step| format!(": `{step}`")).unwrap_or_else(|| format!(": `{joined}(...)`"));
                return Err(Diagnostic::illegal(format!("`{}` is one word here{step}", joined.replacen('_', " ", 1)), whole));
            }
            let suggestion = nearest(&word, vocabulary::FUNCTIONS.iter().map(|f| f.name))
                .map(|s| format!(" Did you mean `{s}(...)`?"))
                .unwrap_or_default();
            return Err(Diagnostic::illegal(
                format!(
                    "`{word}` is a bare word where a value belongs. A column is written in brackets, as `[{word}]`, and a function is written with parentheses.{suggestion}"
                ),
                span,
            ));
        }
        self.called(word, span)
    }

    /// A function's arguments, from its `(` to its `)`.
    fn called(&mut self, word: String, span: Span) -> Result<Expr, Diagnostic> {
        let open = self.at;
        self.at += 1;

        // `total(where name starts with "q")`: the columns are chosen by a question,
        // as `pick` chooses them, and are read across each row (2026-12-22).
        if self.at_word("where") && !self.loose {
            return self.across_row(word, span, open);
        }

        // **A call that takes nothing, with the step ending after its `(`, is
        // told to close it**, as a call with its arguments written is:
        // `row_count(` was told a value belongs there, and the reader who
        // wrote one was told next that `row_count` takes none.
        let takes_nothing = matches!(
            vocabulary::lookup(&word).map(|f| f.arity),
            Some(vocabulary::Arity::Exactly(0))
        );
        if takes_nothing && self.step_ends_here() {
            return Err(Diagnostic::illegal(format!("`{word}(` is never closed. Add a `)` after it"), span));
        }

        let mut args = Vec::new();
        if !matches!(self.peek(), Some(Tok::CloseParen)) {
            loop {
                args.push(self.argument()?);
                if matches!(self.peek(), Some(Tok::Comma)) {
                    self.at += 1;
                    continue;
                }
                break;
            }
        }
        let close = self.peek_span();
        if !matches!(self.peek(), Some(Tok::CloseParen)) {
            if self.closes_later(open) {
                return Err(self.stands_before_close(&word));
            }
            return Err(Diagnostic::illegal(
                format!("`{word}(` is never closed. Add a `)` after its arguments"),
                span,
            ));
        }
        self.at += 1;

        Ok(Expr::Call { name: word, args, span: span.to(close) })
    }

    /// One value in a call. One given by name, `default = 0`, which the lexer lets through
    /// only for a function the grammar has not, is a call of a name no reader can write.
    fn argument(&mut self) -> Result<Expr, Diagnostic> {
        let start = self.peek_span();
        let named = self.tokens[self.at..].iter().take_while(|t| matches!(t.tok, Tok::Word(_) | Tok::Dot)).count();
        if !matches!(self.tokens.get(self.at + named).map(|t| &t.tok), Some(Tok::Equals)) {
            return self.expression();
        }
        let name: String = self.tokens[self.at..self.at + named]
            .iter()
            .map(|t| if let Tok::Word(w) = &t.tok { w.as_str() } else { "." })
            .collect();
        self.at += named + 1;
        let value = self.expression()?;
        let span = start.to(value.span());
        Ok(Expr::Call { name: format!("{}{name}", crate::habits::GIVEN_BY_NAME), args: vec![value], span })
    }

    /// `where name starts with "q"`, and `as value * 2` after it where there is one,
    /// with `self.at` on the `where` inside a function's parentheses.
    fn across_row(&mut self, agg: String, span: Span, open: usize) -> Result<Expr, Diagnostic> {
        self.at += 1;
        let selector = Box::new(self.expression()?);
        let value = if self.at_word("as") {
            self.at += 1;
            Some(Box::new(self.expression()?))
        } else {
            None
        };
        let close = self.peek_span();
        if !matches!(self.peek(), Some(Tok::CloseParen)) {
            if self.closes_later(open) {
                return Err(self.stands_before_close(&agg));
            }
            return Err(Diagnostic::illegal(format!("`{agg}(` is never closed. Add a `)` after its `where`"), span));
        }
        self.at += 1;
        Ok(Expr::AcrossRow { agg, selector, value, parts: Vec::new(), span: span.to(close) })
    }

    /// `rank([delay])`, `rank([delay] descending)` and `row_number()`, with
    /// `self.at` sitting on the `(`.
    /// `when(test, value, test, value, …, otherwise value)`.
    ///
    /// **The arguments come in pairs and the first match wins**, which is the
    /// same reading `first_present` asks for: a list in priority order rather
    /// than a set. An odd count is the mistake this shape invites, so it is
    /// refused by naming the test that has no answer beside it rather than by
    /// counting arguments at the reader.
    ///
    /// `otherwise` is a word rather than a named argument because the text form
    /// has no `=`. It reads the way `unmatched "both"` and `by [id]` do, which
    /// is the shape the grammar already uses for a marker and its value.
    ///
    /// **It is always there, as it is in `look_up`** (2026-12-28). Without it a
    /// row that matched nothing was missing, and the sentence did not say so.
    /// `otherwise missing` says it, and is kept as no `otherwise` at all, which
    /// every writer prints as its own language does: SQL's `CASE` without an
    /// `ELSE`, and dplyr's `case_when` without a `.default`.
    fn conditional(&mut self, span: Span) -> Result<Expr, Diagnostic> {
        if !matches!(self.peek(), Some(Tok::OpenParen)) {
            return Err(Diagnostic::illegal(
                "`when` needs its questions and answers in parentheses: `when([score] >= 90, \"A\", otherwise \"C\")`",
                span,
            ));
        }
        let open = self.at;
        self.at += 1;

        // A question with no answer is shown the whole call, with the reader's
        // questions and answers so far and their `otherwise` where they wrote
        // one, so the caret is under the whole call. Only the answer nobody
        // wrote is a placeholder.
        let shown = |arms: &[(Expr, Expr)], test: &Expr, otherwise: Option<&Expr>| {
            let mut said: Vec<String> = arms
                .iter()
                .map(|(t, v)| format!("{}, {}", crate::check::written(t), crate::check::written(v)))
                .collect();
            let model = arms.first().map(|(_, v)| v).or(otherwise);
            said.push(format!("{}, {}", crate::check::written(test), answer_like(model, "yes", "1")));
            let otherwise = otherwise.map_or_else(|| answer_like(model, "no", "0"), crate::check::written);
            format!("when({}, otherwise {otherwise})", said.join(", "))
        };
        let mut arms: Vec<(Expr, Expr)> = Vec::new();
        let mut otherwise = None;
        loop {
            if matches!(self.peek(), Some(Tok::CloseParen)) {
                break;
            }
            if self.eat_word("otherwise") {
                let value = self.expression()?;
                otherwise = Some(Box::new(value));
                // Nothing may follow it: an answer written after the catch-all
                // could never be reached, and silently ignoring it would be the
                // sort of quiet wrongness the grammar refuses elsewhere.
                if matches!(self.peek(), Some(Tok::Comma)) {
                    return Err(Diagnostic::illegal(
                        "`otherwise` is the answer when nothing else matched, so it comes last. Anything written after it could never be reached",
                        self.peek_span(),
                    ));
                }
                break;
            }

            let test = self.expression()?;
            // `when([cost] > 90, "high", "low")`: the last answer is for the rest, and only its word is not there.
            if !arms.is_empty() && matches!(self.peek(), Some(Tok::CloseParen)) && !crate::habits::is_question(&test) {
                if self.unfinished {
                    otherwise = Some(Box::new(test));
                    break;
                }
                let said: Vec<String> = arms.iter().map(|(t, v)| format!("{}, {}", crate::check::written(t), crate::check::written(v))).collect();
                return Err(Diagnostic::illegal(
                    format!(
                        "`{0}` stands where `when` has its next question. If it is the answer for the rows that are left, `otherwise` says so: `when({1}, otherwise {0})`",
                        crate::check::written(&test),
                        said.join(", ")
                    ),
                    self.call_through(span, open),
                ));
            }
            if !matches!(self.peek(), Some(Tok::Comma)) {
                return Err(Diagnostic::illegal(
                    format!("each question `when` asks needs the answer that goes with it, right after it: `{}`", shown(&arms, &test, None)),
                    self.call_through(span, open),
                ));
            }
            self.at += 1;
            if self.at_word("otherwise") {
                let at = self.at;
                self.at += 1;
                let theirs = self.expression().ok();
                self.at = at;
                return Err(Diagnostic::illegal(
                    format!(
                        "`{}` has no answer beside it. Every question `when` asks is followed by what it gives: `{}`",
                        crate::check::written(&test),
                        shown(&arms, &test, theirs.as_ref())
                    ),
                    self.call_through(span, open),
                ));
            }
            let value = self.expression()?;
            arms.push((test, value));

            if matches!(self.peek(), Some(Tok::Comma)) {
                self.at += 1;
                continue;
            }
            break;
        }

        let close = self.peek_span();
        if !matches!(self.peek(), Some(Tok::CloseParen)) {
            if self.closes_later(open) {
                return Err(self.stands_before_close("when"));
            }
            return Err(Diagnostic::illegal(
                "`when(` is never closed. Add a `)` after its answers",
                span,
            ));
        }
        self.at += 1;

        // `case_when(kg > 20 ~ "big", TRUE ~ "small")` is an old habit, and what stands beside the `TRUE` is for the rows that are left (2026-12-28).
        let the_rest = otherwise.is_none() && arms.len() > 1 && matches!(arms.last(), Some((Expr::Truth { value: true, .. }, _)));
        let the_rest = if the_rest { arms.pop().map(|(_, rest)| Box::new(rest)) } else { None };
        if self.unfinished && otherwise.is_none() && !arms.is_empty() {
            return Ok(Expr::When { arms, otherwise: the_rest, span: span.to(close) });
        }
        let Some(otherwise) = otherwise else {
            if let Some(rest) = the_rest {
                let whole = Expr::When { arms, otherwise: Some(rest), span };
                return Err(Diagnostic::illegal(
                    format!("`when` says with `otherwise` what the rows that are left get: `{}`", crate::check::written(&whole)),
                    span.to(close),
                ));
            }
            let said: Vec<String> = arms.iter().map(|(t, v)| format!("{}, {}", crate::check::written(t), crate::check::written(v))).collect();
            let said = if said.is_empty() { "[score] >= 90, \"A\"".to_string() } else { said.join(", ") };
            return Err(Diagnostic::illegal(
                format!("`when` says what every row gets, so it ends with `otherwise`. To leave the rows that match nothing empty: `when({said}, otherwise missing)`. To give them an answer, write it after `otherwise`"),
                span.to(close),
            ));
        };
        let otherwise = Some(otherwise).filter(|rest| !matches!(**rest, Expr::Missing { .. }));
        Ok(Expr::When { arms, otherwise, span: span.to(close) })
    }

    fn window(&mut self, word: &str, span: Span) -> Result<Expr, Diagnostic> {
        let kind = if word == "rank" { Window::Rank } else { Window::RowNumber };
        // `[when]` is the word no table has that every sort message uses, so
        // the example pasted as it stands is refused: `[revenue]` ranked the
        // manual's table by revenue whatever had been asked.
        let shape = match kind {
            Window::Rank => "`rank` needs the column to rank by, in brackets: `rank([when] descending)`",
            Window::RowNumber => "`row_number()` takes nothing, because it numbers the rows in the order they are already in. To number by a column, `rank([when])` says what it goes by",
        };

        if !matches!(self.peek(), Some(Tok::OpenParen)) {
            return Err(Diagnostic::illegal(shape, span));
        }
        let open = self.at;
        self.at += 1;

        // **`rank([price] / [list])` was told `rank([price])`** (2026-12-27): the value that it goes by is worked out, so it
        // is a column first, as one that a `sort` goes by is.
        if kind == Window::Rank {
            if let Some(refusal) = self.rank_of_a_value(span, open) {
                return Err(refusal);
            }
        }
        let key = if kind == Window::Rank {
            // A column written as text is the reader's column, in quotes.
            if let Some(Tok::Text(text)) = self.peek() {
                return Err(Diagnostic::illegal(
                    format!("`rank` needs the column to rank by, in brackets: `rank([{}] descending)`", piece(text)),
                    self.call_through(span, open),
                ));
            }
            let Ok(columns) = self.expect_columns(shape) else {
                return Err(Diagnostic::illegal(shape, self.call_through(span, open)));
            };
            if columns.len() != 1 {
                return Err(Diagnostic::illegal(
                    "`rank` ranks by one column. Write one, and sort by the rest first if the order of ties matters",
                    span,
                ));
            }
            let column = columns.into_iter().next().unwrap();
            let descending = self.eat_word("descending");
            Some(SortKey::new(column, descending))
        } else {
            // Saying so beats reporting an unclosed parenthesis, because the
            // reader's mistake is about meaning rather than about punctuation.
            // The example replaces the whole call, so the caret is under it,
            // and a reader who gave one column is shown `rank` of theirs:
            // `rank([revenue])` for `row_number([cost])` answered on revenue.
            // A step that ends after the `(` holds nothing, and is told below
            // to close it.
            if !matches!(self.peek(), Some(Tok::CloseParen)) && !self.step_ends_here() {
                let call = self.call_through(span, open);
                // `row_number(desc([price]))`, which was told `rank([when])` (2026-12-27).
                let from = self.at;
                let value = self.expression().ok().filter(|_| matches!(self.peek(), Some(Tok::CloseParen)));
                self.at = from;
                if let Some(way) = value.and_then(|value| crate::habits::turned_round(&value)) {
                    return Err(Diagnostic::illegal(
                        format!("`row_number()` takes nothing, because it numbers the rows in the order they are already in. To number by a column, `rank({way})` says what it goes by"),
                        call,
                    ));
                }
                // **Several columns are an order, and an order is a sort**:
                // `row_number([revenue], [cost])` was told `rank([when])`,
                // which dropped both, and `rank` ranks by one column.
                let mut columns = Vec::new();
                while let Ok(names) = self.expect_columns(shape) {
                    columns.extend(names);
                    if !matches!(self.peek(), Some(Tok::Comma)) {
                        break;
                    }
                    self.at += 1;
                }
                let closed = matches!(self.peek(), Some(Tok::CloseParen));
                let theirs = match columns.as_slice() {
                    [one] if closed => Some(format!("`row_number()` takes nothing, because it numbers the rows in the order they are already in. To number by a column, `rank([{}])` says what it goes by", piece(&one.text))),
                    [_, _, ..] if closed => self.step_with(call, "row_number()").map(|step| {
                        let order = columns.iter().map(|c| format!("[{}]", piece(&c.text))).collect::<Vec<_>>().join(", ");
                        format!("`row_number()` takes nothing, because it numbers the rows in the order they are already in. To number them in the order of these columns, sort by them first: `then sort {order} then {step}`")
                    }),
                    _ => None,
                };
                return Err(Diagnostic::illegal(theirs.unwrap_or_else(|| shape.to_string()), call));
            }
            None
        };

        let close = self.peek_span();
        if !matches!(self.peek(), Some(Tok::CloseParen)) {
            if kind == Window::Rank && self.closes_later(open) {
                let upto = self.tokens[self.at - 1].span;
                return Err(self.holds_more("`rank` takes one column to rank by", span, open, upto));
            }
            return Err(Diagnostic::illegal(
                format!("`{word}(` is never closed. Add a `)` after it"),
                span,
            ));
        }
        self.at += 1;

        Ok(Expr::Window { kind, key, span: span.to(close) })
    }

    /// `look_up([code], "W", "West", …, otherwise [code])`, with `self.at`
    /// sitting on the `(`.
    ///
    /// **The `otherwise` is required, and the refusal is the design.** The
    /// neighbours split into two words over what happens to a value with no
    /// pair — left alone against sent missing — so a default either way would
    /// surprise half of everyone arriving. The sentence says where they go,
    /// the way `join`'s `unmatched` says it for rows.
    fn lookup(&mut self, span: Span) -> Result<Expr, Diagnostic> {
        const SHAPE: &str = "`look_up` maps written values to written values, pairs side by side, and says where the rest go: `look_up([code], \"W\", \"West\", otherwise [code])`";

        if !matches!(self.peek(), Some(Tok::OpenParen)) {
            return Err(Diagnostic::illegal(SHAPE, span));
        }
        let open = self.at;
        self.at += 1;

        let subject = self.expression()?;
        // Every example from here on is the reader's own call, so the caret is
        // under the whole of it.
        let theirs = crate::check::written(&subject);
        let example = |otherwise: &str| format!("`look_up({theirs}, \"W\", \"West\", otherwise {otherwise})`");
        // A value with no answer is shown the reader's call so far, their
        // `otherwise` where they wrote one, and a placeholder only for the
        // answer nobody wrote: the example dropped the other pairs and put
        // `otherwise` back to the subject, and pasted it answered.
        let unanswered = |pairs: &[(Expr, Expr)], from: &Expr, otherwise: Option<&Expr>| {
            let model = pairs.first().map(|(_, to)| to).or(otherwise);
            let mut said = vec![theirs.clone()];
            said.extend(pairs.iter().map(|(f, t)| format!("{}, {}", crate::check::written(f), crate::check::written(t))));
            said.push(format!("{}, {}", crate::check::written(from), answer_like(model, "answer", "0")));
            let otherwise = otherwise.map_or_else(|| theirs.clone(), crate::check::written);
            format!("`look_up({}, otherwise {otherwise})`", said.join(", "))
        };
        if !matches!(self.peek(), Some(Tok::Comma)) {
            return Err(Diagnostic::illegal(
                format!("`look_up` maps written values to written values, pairs side by side, and says where the rest go: {}", example(&theirs)),
                self.call_through(span, open),
            ));
        }
        self.at += 1;

        let mut pairs: Vec<(Expr, Expr)> = Vec::new();
        let mut otherwise = None;
        loop {
            if matches!(self.peek(), Some(Tok::CloseParen)) {
                break;
            }
            if self.eat_word("otherwise") {
                otherwise = Some(self.expression()?);
                // Nothing may follow it: a pair written after the catch-all
                // could never be reached, exactly as in `when`.
                if matches!(self.peek(), Some(Tok::Comma)) {
                    return Err(Diagnostic::illegal(
                        "`otherwise` is where the values with no pair go, so it comes last. Anything written after it could never be reached",
                        self.peek_span(),
                    ));
                }
                break;
            }

            let from = self.expression()?;
            if !matches!(self.peek(), Some(Tok::Comma)) {
                return Err(Diagnostic::illegal(
                    format!("each value `look_up` maps needs what it becomes, right after it: {}", unanswered(&pairs, &from, None)),
                    self.call_through(span, open),
                ));
            }
            self.at += 1;
            if self.at_word("otherwise") {
                let at = self.at;
                self.at += 1;
                let written_otherwise = self.expression().ok();
                self.at = at;
                return Err(Diagnostic::illegal(
                    format!(
                        "`{}` has nothing beside it to become. Every value looked up is followed by its answer: {}",
                        crate::check::written(&from),
                        unanswered(&pairs, &from, written_otherwise.as_ref())
                    ),
                    self.call_through(span, open),
                ));
            }
            let to = self.expression()?;
            pairs.push((from, to));

            if matches!(self.peek(), Some(Tok::Comma)) {
                self.at += 1;
                continue;
            }
            break;
        }

        let close = self.peek_span();
        if !matches!(self.peek(), Some(Tok::CloseParen)) {
            if self.closes_later(open) {
                return Err(self.stands_before_close("look_up"));
            }
            return Err(Diagnostic::illegal(
                "`look_up(` is never closed. Add a `)` after its `otherwise`",
                span,
            ));
        }
        self.at += 1;
        let whole = span.to(close);

        let Some(otherwise) = otherwise else {
            return Err(Diagnostic::illegal(
                format!("`look_up` says where a value with no pair goes, so it ends with `otherwise`: keep those values with `otherwise {theirs}`, leave them empty with `otherwise missing`, or write a default"),
                whole,
            ));
        };
        if pairs.is_empty() {
            return Err(Diagnostic::illegal(
                format!("`look_up` needs at least one pair to look up: {}", example(&crate::check::written(&otherwise))),
                whole,
            ));
        }

        Ok(Expr::Lookup {
            subject: Box::new(subject),
            pairs,
            otherwise: Box::new(otherwise),
            span: whole,
        })
    }

    /// `rolling(average([revenue]), 7)`, with `self.at` sitting on the `(`.
    ///
    /// **The aggregate call is taken apart here rather than kept whole**,
    /// because the plan holds the name and the arguments separately: the call
    /// inside is the window's parameter, not a live aggregate, and storing it
    /// as one would make the plan answer "this collapses a group" about a
    /// value that slides along it. What the name may be — and what the count
    /// may be — is the checker's question, asked there so the refusals can
    /// name what to write instead.
    fn rolling(&mut self, span: Span) -> Result<Expr, Diagnostic> {
        const SHAPE: &str = "`rolling` asks an aggregate of the last few rows, so it takes the aggregate and how many rows: `rolling(average([revenue]), 7)`";

        if !matches!(self.peek(), Some(Tok::OpenParen)) {
            return Err(Diagnostic::illegal(SHAPE, span));
        }
        let open = self.at;
        self.at += 1;

        let first = self.expression()?;
        let (agg, agg_span, args) = match first {
            Expr::Call { name, args, span } => (name, span, args),
            // `rank` and `row_number` parse to their own variant, so a reader
            // who reaches for one here is told the real difference rather than
            // shown the general shape.
            Expr::Window { span, .. } => {
                return Err(Diagnostic::illegal(
                    "`rolling` holds an aggregate — a value that spans rows — and this is already a value computed along them. The aggregates are `total`, `average`, `median`, `smallest`, `largest` and `standard_deviation`",
                    span,
                ));
            }
            // **The reader's own value, averaged, and their count where it is a
            // plain one**: `rolling([cost], 3)` was shown revenue's seven-row
            // average, which answered, on the wrong column, put in its place.
            other => {
                let count = if matches!(self.peek(), Some(Tok::Comma)) {
                    self.at += 1;
                    match self.expression() {
                        Ok(Expr::Whole { value, .. }) if value > 1 => value,
                        _ => 7,
                    }
                } else {
                    7
                };
                let call = self.call_through(span, open);
                // **A computed value is a column first**, the rule the
                // checker holds `rolling` to: `rolling(average([cost] * 2), 3)`
                // was shown here, and followed it was refused for that.
                if !matches!(other, Expr::Column(_)) {
                    if let Some(step) = self.step_with(call, &format!("rolling(average([v]), {count})")) {
                        return Err(Diagnostic::illegal(
                            format!(
                                "`rolling` asks an aggregate of a column over the last few rows, and `{}` is computed from one, so it is a column first: `then add [v] as {} then {step}`",
                                crate::check::written(&other),
                                crate::check::written(&other)
                            ),
                            call,
                        ));
                    }
                }
                return Err(Diagnostic::illegal(
                    format!("`rolling` asks an aggregate of the last few rows, so it takes the aggregate and how many rows: `rolling(average({}), {count})`", crate::check::written(&other)),
                    call,
                ));
            }
        };

        if !matches!(self.peek(), Some(Tok::Comma)) {
            let theirs = args.iter().map(crate::check::written).collect::<Vec<_>>().join(", ");
            return Err(Diagnostic::illegal(
                format!("`rolling` also needs how many rows the window holds, after the aggregate: `rolling({agg}({theirs}), 7)`"),
                self.call_through(span, open),
            ));
        }
        self.at += 1;
        let count = self.expression()?;

        let close = self.peek_span();
        if !matches!(self.peek(), Some(Tok::CloseParen)) {
            if self.closes_later(open) {
                let upto = self.tokens[self.at - 1].span;
                return Err(self.holds_more("`rolling` takes the aggregate and how many rows", span, open, upto));
            }
            return Err(Diagnostic::illegal(
                "`rolling(` is never closed. Add a `)` after how many rows",
                span,
            ));
        }
        self.at += 1;

        Ok(Expr::Rolling {
            agg,
            agg_span,
            args,
            count: Box::new(count),
            span: span.to(close),
        })
    }

    /// `matching(products)` or `matching(products, by [id])`, with `self.at`
    /// sitting on the `(`.
    fn matching(&mut self, span: Span) -> Result<Expr, Diagnostic> {
        const SHAPE: &str =
            "`matching` asks whether a row has a partner in another table, so it needs that table by name: `matching(products, by [id])`";

        if !matches!(self.peek(), Some(Tok::OpenParen)) {
            return Err(Diagnostic::illegal(SHAPE, span));
        }
        let open = self.at;
        self.at += 1;

        // The example is a whole call, so the caret is under the reader's
        // whole call: under the `3` of `matching(3)` it was refused pasted
        // where it pointed.
        let (other, other_span) = match self.next() {
            // **A word with a `(` after it is not a table's name**, and the
            // call was closed after that word: `matching(not (prodcts), by
            // [product])` was shown `matching(not)`, a table called `not`,
            // with the reader's `by` dropped. A lone word inside those
            // parentheses is the table they meant, and a `not` before it
            // belongs before `matching`.
            Some(Token { tok: Tok::Word(name), span: at })
                if name != FLOW_WORD && matches!(self.peek(), Some(Tok::OpenParen)) =>
            {
                return Err(self.not_a_table(&name, at, span, open, SHAPE));
            }
            // `then` too, with the reader's `by` kept: `matching(then, by
            // [product])` was shown the fixed `matching(products, by [id])`
            // (round 13).
            Some(Token { tok: Tok::Word(name), span: at }) if vocabulary::GRAMMAR_WORDS.contains(&name.as_str()) => {
                return Err(self.grammar_word_as_table(&name, at, span, open, SHAPE));
            }
            Some(Token { tok: Tok::Word(name), span }) if name != FLOW_WORD => {
                self.qualified(name, span)?
            }
            // **A table in parentheses with no word before it is the table,
            // and the reader's `by` stays** (round 15): `matching((products),
            // by [product])` was shown the fixed `matching(products, by
            // [id])`.
            Some(Token { tok: Tok::OpenParen, .. }) if self.parenthesized_at(self.at - 1).is_some() && self.closes_later(open) => {
                let (table, parens) = self.parenthesized_at(self.at - 1).expect("asked just above");
                let whole = self.call_through(span, open);
                let mended = format!(
                    "{}{table}{}",
                    &self.source[whole.start..parens.start],
                    &self.source[parens.start + parens.len..whole.start + whole.len]
                );
                return Err(Diagnostic::illegal(
                    format!("`matching` takes the other table by its name, written as it stands: `{mended}`"),
                    whole,
                ));
            }
            Some(_) => return Err(Diagnostic::illegal(SHAPE, self.call_through(span, open))),
            None => return Err(Diagnostic::illegal(SHAPE, span)),
        };

        // **The `,` before `by`, where it was left out**: `matching(products
        // by [product])` was shown `matching(products)`, which dropped the
        // reader's keys as something else before the `)`.
        if matches!(self.peek(), Some(Tok::Word(w)) if w == "by") && self.closes_later(open) {
            let whole = self.call_through(span, open);
            let by = self.peek_span();
            let mended = format!(
                "{}, {}",
                &self.source[whole.start..other_span.start + other_span.len],
                &self.source[by.start..whole.start + whole.len]
            );
            return Err(Diagnostic::illegal(format!("a `,` goes between the table and `by`: `{mended}`"), whole));
        }

        // `by` is optional for the same reason it is optional on `join`: two
        // tables can say for themselves which columns correspond, and leaving it
        // out is answered by an assumption rather than a refusal.
        let mut by = Vec::new();
        if matches!(self.peek(), Some(Tok::Comma)) {
            self.at += 1;
            if !self.eat_word("by") {
                // Their columns with the `by` they lack, under a caret on
                // exactly those columns, which is what the example replaces.
                let at = self.peek_span();
                return Err(match self.expect_columns("") {
                    Ok(names) => Diagnostic::illegal(
                        format!(
                            "the only thing `matching` takes after the table is the columns that say which rows correspond, after `by`: `by [{}]`",
                            names.iter().map(|n| piece(&n.text)).collect::<Vec<_>>().join(", ")
                        ),
                        at.to(self.tokens[self.at - 1].span),
                    ),
                    Err(_) => Diagnostic::illegal(
                        format!("the only thing `matching` takes after the table is the columns that say which rows correspond: `matching({other}, by [id])`"),
                        self.call_through(span, open),
                    ),
                });
            }
            let keys = self.at;
            // **The example is the clause the caret is under**, as `join`'s
            // is: the whole call, `matching(products, by [id])`, put under a
            // caret on `by 3` wrote `matching(products,` twice (round 13).
            by = match self.join_keys(
                "`by` needs the columns that say which rows correspond, in brackets",
                "`by` needs the columns that say which rows correspond, in brackets: `by [id]`, or `by [customer_id] is [id]` where the two tables name it differently",
            ) {
                Ok(by) => by,
                // **A comma after the keys and then no key is one argument
                // too many**, not a `by` without its brackets: `matching(
                // products, by [product], 3)` was told `by` needs the columns,
                // and shown an example without the reader's `[product]`.
                Err(e) => {
                    let after_comma = self.at > keys + 1
                        && matches!(self.tokens.get(self.at - 1).map(|t| &t.tok), Some(Tok::Comma));
                    if after_comma && self.closes_later(open) {
                        self.at -= 1;
                        let upto = self.tokens[self.at - 1].span;
                        return Err(self.holds_more(
                            "`matching` takes the other table and the columns after `by`",
                            span,
                            open,
                            upto,
                        ));
                    }
                    return Err(e);
                }
            };
        }

        let close = self.peek_span();
        if !matches!(self.peek(), Some(Tok::CloseParen)) {
            if self.closes_later(open) {
                let upto = self.tokens[self.at - 1].span;
                return Err(self.holds_more(
                    "`matching` takes the other table and the columns after `by`",
                    span,
                    open,
                    upto,
                ));
            }
            return Err(Diagnostic::illegal(
                "`matching(` is never closed. Add a `)` after the table it names",
                span,
            ));
        }
        self.at += 1;

        Ok(Expr::Matching {
            other: Name { text: other, span: other_span },
            by,
            span: span.to(close),
        })
    }
}

/// Read `"{question}_{year}"` into the literals and the pieces between them.
///
/// **This is the one place a pattern is read at all**, and it is deliberately
/// tiny: braces mark a piece, everything else is literal text, and there is no
/// third rule. A regex would cover more and would be unreadable after a
/// two-month gap, which is the failure this project is organized against
/// (§14.1).
fn read_pattern(text: &str, span: Span) -> Result<Pattern, Diagnostic> {
    let mut literals = Vec::new();
    let mut parts = Vec::new();
    let mut literal = String::new();
    let mut chars = text.chars().peekable();

    while let Some(c) = chars.next() {
        match c {
            '{' => {
                let mut inner = String::new();
                let mut closed = false;
                for c in chars.by_ref() {
                    if c == '}' {
                        closed = true;
                        break;
                    }
                    // **A brace inside a piece is refused, not kept.**
                    // `"{question_{year}"` was read as one piece called
                    // `question_{year`, a column nobody meant to make.
                    if c == '{' {
                        return Err(Diagnostic::illegal(
                            "a `{` opens inside another piece, so the first is never closed. Close each piece before the next begins: `\"{question}_{year}\"`",
                            span,
                        ));
                    }
                    inner.push(c);
                }
                if !closed {
                    return Err(Diagnostic::illegal(
                        "this `{` is never closed. Each piece of the name goes in a pair of braces: `\"{question}_{year}\"`",
                        span,
                    ));
                }
                if inner.trim().is_empty() {
                    return Err(Diagnostic::illegal(
                        "`{}` has nothing in it, so there is no column for that piece to become. Name it: `\"{question}_{year}\"`",
                        span,
                    ));
                }
                literals.push(std::mem::take(&mut literal));
                parts.push(if inner == "value" {
                    PatternPart::Value
                } else {
                    PatternPart::Named(inner)
                });
            }
            '}' => {
                return Err(Diagnostic::illegal(
                    "this `}` closes nothing. Each piece of the name goes in a pair of braces: `\"{question}_{year}\"`",
                    span,
                ))
            }
            _ => literal.push(c),
        }
    }
    literals.push(literal);

    if parts.is_empty() {
        // **A plain name in quotes is the reader's column** (round 14):
        // `name "measure"` was shown the manual's `"{question}_{year}"`,
        // which holds none of what they wrote. A name with no braces is
        // offered in brackets, which is how one column is named.
        let plain = !text.is_empty() && !text.contains(['{', '}', '"']);
        let example = if plain { format!("[{}]", piece(text)) } else { "\"{question}_{year}\"".to_string() };
        let said = if plain {
            format!("text in quotes here is a pattern for the names, and `\"{text}\"` has no part in braces. One column that holds them is written as a column: `{example}`")
        } else {
            format!("`\"{text}\"` has no pieces in braces, so it names nothing and every column would get the same name. Say what varies: `{example}`")
        };
        return Err(Diagnostic::illegal(said, span));
    }

    // **Two pieces with nothing between them cannot be told apart**, and the
    // failure is silent rather than loud: `"{a}{b}"` would match anywhere and
    // split in a place nobody chose. Refusing it here is the only place that
    // can, because by the time a name is being read there is nothing to say.
    for (i, _) in parts.iter().enumerate().skip(1) {
        if literals[i].is_empty() {
            return Err(Diagnostic::illegal(
                "two pieces sit against each other with nothing between them, so there is no way to tell where one ends. Put the text that separates them in between: `\"{question}_{year}\"`",
                span,
            ));
        }
    }

    let named = |p: &PatternPart| match p {
        PatternPart::Named(n) => Some(n.clone()),
        PatternPart::Value => None,
    };
    let names: Vec<String> = parts.iter().filter_map(named).collect();
    for (i, name) in names.iter().enumerate() {
        if names[..i].contains(name) {
            return Err(Diagnostic::illegal(
                format!("`{{{name}}}` is here twice, and two columns cannot share one name. Give the second piece its own"),
                span,
            ));
        }
    }
    if parts.iter().filter(|p| **p == PatternPart::Value).count() > 1 {
        return Err(Diagnostic::illegal(
            "`{value}` says which value column a piece belongs to, so there is only ever one of it",
            span,
        ));
    }

    Ok(Pattern { literals, parts, span, quoted: true })
}
