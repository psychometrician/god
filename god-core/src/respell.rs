//! A refusal's examples, written in the language its reader wrote.
//!
//! **A refusal says what to write instead, and it says it in the text form.**
//! `then sort [when] then summarize [f] as first([product])` is right, and a
//! reader who wrote `sales |> summarize(f = first(product))` has to translate
//! it back before they can use it. Each binding tells the engine which language
//! it was written in, and the engine respells every example in the message
//! that is a step, a run of steps, a value or a column, in that language:
//! `|> sort(when) |> summarize(f = first(product))` in R, `>> sort(col.when) >>
//! summarize(f = first(col.product))` in Python, and that with R's pipe in
//! Julia.
//!
//! **What is not a whole sentence stays as it was.** A word of the grammar
//! (`first`, `pick`), a fragment (`value average(...)`, `[k] descending`) and
//! anything the language has no way to say keep the text form, because a
//! guess at them would be a sentence nobody can paste. The caret line under
//! the message points into the text form the binding built, so it stays in the
//! text form too.
//!
//! **The message's words are the engine's, in every language.** Only what is
//! between backticks changes, and only where the engine can read it whole.

use std::cell::Cell;

use crate::parse;
use crate::plan::Step;
use crate::spelling::{self, Language};
use crate::vocabulary;

thread_local! {
    /// The language the pipeline being compiled or drawn was written in, while
    /// [`speaking`] runs. Read where a message is written somewhere other than
    /// a diagnostic the caller renders: a refusal the query raises while it
    /// runs, and a refusal or note drawn under a step.
    ///
    /// **A slot rather than a parameter**, as the backends keep the step being
    /// written: those messages are made deep inside a backend and a drawing,
    /// and threading a language through every call that reaches them is a
    /// parameter on every one of them for three places that read it.
    static SPOKEN: Cell<Option<Language>> = const { Cell::new(None) };
}

/// Run `work` with every message it writes respelled in `language`, and put
/// the slot back as it was after.
pub fn speaking<T>(language: Option<Language>, work: impl FnOnce() -> T) -> T {
    let was = SPOKEN.with(|slot| slot.replace(language));
    let done = work();
    SPOKEN.with(|slot| slot.set(was));
    done
}

/// The message respelled in the language [`speaking`] was given, or as it is
/// outside one.
pub fn spoken(text: &str) -> String {
    match SPOKEN.with(|slot| slot.get()) {
        Some(language) => message(text, language),
        None => text.to_string(),
    }
}

/// The language [`speaking`] was given, where an example is not the same in all of them:
/// R's `substr` takes the last place, and SQL's how many characters.
pub(crate) fn language() -> Option<Language> {
    SPOKEN.with(|slot| slot.get())
}

/// The table a fragment is read against. Never shown: only the steps after it
/// are spelled.
const HEAD: &str = "t";

/// The message with each example in it respelled in `language`.
///
/// A message whose backticks do not pair is handed back as it was: there is no
/// telling which side of one is the example.
pub fn message(message: &str, language: Language) -> String {
    let pieces: Vec<&str> = message.split('`').collect();
    if pieces.len() % 2 == 0 {
        return message.to_string();
    }
    let mut out = String::with_capacity(message.len());
    for (i, piece) in pieces.iter().enumerate() {
        if i % 2 == 0 {
            out.push_str(piece);
            continue;
        }
        match example(piece, language) {
            // **An example that holds a backtick is set off with two**, the
            // way Markdown does: R quotes a name like `unit cost` in
            // backticks, and one more would end the example inside it.
            Some(spelled) if spelled.contains('`') => {
                out.push_str("`` ");
                out.push_str(&spelled);
                out.push_str(" ``");
            }
            Some(spelled) => {
                out.push('`');
                out.push_str(&spelled);
                out.push('`');
            }
            None => {
                out.push('`');
                out.push_str(piece);
                out.push('`');
            }
        }
    }
    out
}

/// One example, respelled, or `None` where it stays in the text form.
fn example(text: &str, language: Language) -> Option<String> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    // **An operator named on its own is named as the reader writes it**
    // (2026-12-08, found by a review): "join them with `or`" beside an example
    // written `|`, and "Compare it to something: `is`, `>`" for a reader whose
    // `is` is `==`.
    if let Some(word) = operator(text, language) {
        return Some(word.to_string());
    }
    // A word on its own is the grammar's word, named: `first`, `by`, `yes`.
    if text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    // `name "{name}_average"`, the shape of the names a rule gives, is an
    // argument in every language (2026-12-22).
    if let Some(shape) = text.strip_prefix("name \"").and_then(|t| t.strip_suffix('"')) {
        if shape.contains("{name}") {
            return Some(format!("name = \"{shape}\""));
        }
    }
    if let Some(argument) = clause(text, language) {
        return Some(argument);
    }
    // **Brackets around the whole of an example stay** (2026-12-27): the value stands inside another one, which needs them.
    if let Some(inside) = in_brackets(text) {
        let spelled = example(inside, language)?;
        return Some(if in_brackets(&spelled).is_some() { spelled } else { format!("({spelled})") });
    }
    // **A gap the reader fills, `...`, is carried through** (2026-12-08):
    // `then fill_missing [question] as ...` stayed in the text form beside
    // an example respelled in the same sentence. Each gap is read as a piece
    // of text, which stands anywhere a value can, and put back as `...` in
    // the spelling. A gap where a column's name goes, `[...]`, has no
    // spelling and keeps the text form; so does any spelling that loses one.
    let gaps = bare_gaps(text)?;
    if gaps == 0 {
        return whole(text, language);
    }
    let filled = fill_gaps(text);
    let spelled = whole(&filled, language)?;
    let back = spelled.replace(&format!("\"{GAP}\""), "...");
    (!back.contains(GAP) && back.matches("...").count() >= gaps).then_some(back)
}

/// A gap, as a piece of text no message holds.
const GAP: &str = "__god_gap__";

/// **A part of a step is an argument with a name in every language** (2026-12-26):
/// `otherwise [month]` is `otherwise = month`, and `giving [q1, q2]` is `giving = c(q1, q2)`.
/// Each stayed in the text form, in a message whose other examples were the reader's own
/// language. It is read inside a step that takes it, and cut back out of the spelling.
fn clause(text: &str, language: Language) -> Option<String> {
    let (word, rest) = text.split_once(' ')?;
    let (step, after) = match word {
        "otherwise" => (format!("add [a] as look_up([b], 1, 2, {text})"), "))"),
        "missing" if !matches!(rest, "first" | "last") => (format!("widen name [a], value [b] by [c] {text}"), ")"),
        "giving" => (format!("widen name [a], value [b] by [c] {text}"), ")"),
        "by" => (format!("summarize [a] as row_count() {text}"), ")"),
        "unmatched" => (format!("join u by [a] {text}"), ")"),
        "name" => (format!("lengthen [a, b] as {text}, value [c]"), ", value = "),
        _ => return None,
    };
    let plan = parse::parse(&format!("{HEAD} then {step}")).ok()?;
    let spelled = spelling::steps(&plan.steps, language).ok()?;
    let start = spelled.find(&format!(", {word} = "))? + 2;
    let end = spelled.rfind(after)?;
    spelled.get(start..end).map(str::to_string)
}

/// What stands inside brackets that hold the whole of a text, and `None` for `([a] - 1) * ([b] - 1)`.
fn in_brackets(text: &str) -> Option<&str> {
    let inside = text.strip_prefix('(')?.strip_suffix(')')?;
    let (mut open, mut quoted, mut named, mut skip) = (0, false, false, false);
    for c in inside.chars() {
        match c {
            _ if skip => skip = false,
            '\\' if quoted => skip = true,
            '"' if !named => quoted = !quoted,
            '[' | ']' if !quoted => named = c == '[',
            '(' if !quoted && !named => open += 1,
            ')' if !quoted && !named && open == 0 => return None,
            ')' if !quoted && !named => open -= 1,
            _ => {}
        }
    }
    Some(inside)
}

/// How many gaps, `...`, stand outside a piece of text in quotes, or `None`
/// where one stands where a column's name goes.
fn bare_gaps(text: &str) -> Option<usize> {
    let mut gaps = 0;
    let mut quoted = false;
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '\\' if quoted => i += 1,
            '"' => quoted = !quoted,
            '.' if !quoted && chars[i..].starts_with(&['.', '.', '.']) => {
                if i > 0 && chars[i - 1] == '[' {
                    return None;
                }
                gaps += 1;
                i += 2;
            }
            _ => {}
        }
        i += 1;
    }
    Some(gaps)
}

/// The text with each gap outside quotes made a piece of text.
fn fill_gaps(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut quoted = false;
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if !quoted && rest.starts_with("...") {
            out.push_str(&format!("\"{GAP}\""));
            rest = &rest[3..];
            continue;
        }
        if c == '\\' && quoted {
            let skip = c.len_utf8() + rest[c.len_utf8()..].chars().next().map_or(0, char::len_utf8);
            out.push_str(&rest[..skip]);
            rest = &rest[skip..];
            continue;
        }
        if c == '"' {
            quoted = !quoted;
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// The grammar's operators, as each language writes them where a message
/// names one on its own.
fn operator(text: &str, language: Language) -> Option<&'static str> {
    Some(match (language, text) {
        (_, "is") => "==",
        (_, "is not") => "!=",
        (_, "and") => "&",
        (_, "or") => "|",
        (Language::R | Language::Julia, "not") => "!",
        (Language::Python, "not") => "~",
        (_, "is in") => "is_in",
        (_, "is in {...}") => "is_in(...)",
        (_, "starts with") => "starts_with",
        (_, "ends with") => "ends_with",
        (_, "is missing" | "is not missing") => "is_missing",
        _ => return None,
    })
}

/// An example with no gap in it, respelled, or `None` where it stays.
fn whole(text: &str, language: Language) -> Option<String> {
    // **Steps after the pipeline so far**: `then sort [when] then take 1`.
    // Respelled with the language's pipe in front, where the text had `then`.
    if let Some(rest) = text.strip_prefix("then ") {
        let plan = parse::parse(&format!("{HEAD} then {rest}")).ok()?;
        let steps = spelling::steps(&plan.steps, language).ok()?;
        return Some(format!("{} {steps}", language.pipe()));
    }
    // **A step, or a run of steps, standing on its own**: `sort [date]`, or
    // `pick [region, j] then drop_duplicates`.
    let first = text.split(|c: char| c.is_whitespace() || c == '(').next().unwrap_or("");
    if vocabulary::VERBS.contains(&first) {
        let plan = parse::parse(&format!("{HEAD} then {text}")).ok()?;
        return spelling::steps(&plan.steps, language).ok();
    }
    // **A whole pipeline, its table first**: `sales then take 3`.
    if text.contains(" then ") {
        let plan = parse::parse(text).ok()?;
        return spelling::pipeline(&plan, language).ok();
    }
    // **A value with its name**, as `add` and `summarize` take one:
    // `[revenue] as total([revenue])`. Spelled as the inside of an `add`,
    // `revenue = total(revenue)`, which is how every language names a value.
    if text.starts_with('[') && text.contains("] as ") {
        let plan = parse::parse(&format!("{HEAD} then add {text}")).ok()?;
        let [Step::Add { values, by, .. }] = plan.steps.as_slice() else { return None };
        if values.len() != 1 || !by.is_empty() {
            return None;
        }
        let whole = spelling::step(&plan.steps[0], language).ok()?;
        return whole.strip_prefix("add(")?.strip_suffix(')').map(str::to_string);
    }
    // **A value**: `first([product])`, `to_text([cost])`, and a column alone.
    // It is read as the value of an `add`, which takes any value at all, and
    // is respelled only where it reads a column or calls a function.
    // **What reads neither is the reader's own text quoted back** (2026-12-08,
    // found by a review): a missing column `1-2`, or a `giving` name
    // `2024-01-3`, parsed as arithmetic and came back as `1 - 2`.
    // **An `add` with a `by` is not one value** (2026-12-08): `total([x]) by
    // [g]` came back as `total(x)`, its group dropped.
    if let Ok(plan) = parse::parse(&format!("{HEAD} then add [__example] as {text}")) {
        if let [Step::Add { values, by, .. }] = plan.steps.as_slice() {
            if values.len() != 1 || !by.is_empty() || !reads_something(&values[0].value) {
                return None;
            }
            if let Ok(spelled) = spelling::expression(&values[0].value, language) {
                return Some(spelled);
            }
        }
    }
    // **A question about a column's name or kind** (2026-12-08, found by a
    // review): R writes one only inside `where(...)`, so it is read as `pick
    // where`'s condition and spelled as the inside of its `where`.
    let plan = parse::parse(&format!("{HEAD} then pick where {text}")).ok()?;
    let spelled = spelling::step(plan.steps.first()?, language).ok()?;
    spelled.strip_prefix("pick(where(")?.strip_suffix("))").map(str::to_string)
}

/// Whether a value reads a column, a column's name or kind, or calls a
/// function: what an example does and a quoted piece of the reader's text
/// does not.
fn reads_something(value: &crate::plan::Expr) -> bool {
    use crate::plan::Expr;
    let mut found = false;
    value.walk(&mut |e| {
        found |= !matches!(
            e,
            Expr::Text { .. } | Expr::Whole { .. } | Expr::Decimal { .. } | Expr::Truth { .. } | Expr::Missing { .. } | Expr::Arithmetic { .. }
        );
    });
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_of_steps_after_the_pipeline_keeps_its_pipe() {
        let said = "Sort before it: `then sort [when] then summarize [f] as first([product])`. Keep `[revenue]` in the `pick`";
        assert_eq!(
            message(said, Language::R),
            "Sort before it: `|> sort(when) |> summarize(f = first(product))`. Keep `revenue` in the `pick`"
        );
        assert_eq!(
            message(said, Language::Python),
            "Sort before it: `>> sort(col.when) >> summarize(f = first(col.product))`. Keep `col.revenue` in the `pick`"
        );
        assert_eq!(
            message(said, Language::Julia),
            "Sort before it: `|> sort(col.when) |> summarize(f = first(col.product))`. Keep `col.revenue` in the `pick`"
        );
    }

    #[test]
    fn words_and_fragments_stay_as_they_were() {
        for said in [
            "`first` reads the rows",
            "with `value average(...)`",
            "a `[k] descending` key",
            "`take 1 by`",
            "an odd ` backtick",
        ] {
            for language in Language::ALL {
                assert_eq!(message(said, language), said);
            }
        }
    }

    #[test]
    fn a_name_r_quotes_is_set_off_with_two_backticks() {
        assert_eq!(message("keep `[unit cost]`", Language::R), "keep `` `unit cost` ``");
        assert_eq!(message("keep `[unit cost]`", Language::Python), "keep `col[\"unit cost\"]`");
    }

    #[test]
    fn a_named_value_is_respelled_as_the_inside_of_an_add() {
        let said = "the row keeps: `[revenue] as total([revenue])`, or `average`";
        assert_eq!(message(said, Language::R), "the row keeps: `revenue = total(revenue)`, or `average`");
        assert_eq!(message(said, Language::Python), "the row keeps: `revenue = total(col.revenue)`, or `average`");
    }

    #[test]
    fn a_whole_pipeline_is_respelled_from_its_table() {
        assert_eq!(message("`sales then take 3`", Language::Python), "`sales >> take(3)`");
    }

    #[test]
    fn an_operator_named_alone_is_named_as_the_reader_writes_it() {
        let said = "join them with `or`, or turn it with `not`, or test it with `is`, `starts with` or `is in {...}`";
        assert_eq!(
            message(said, Language::R),
            "join them with `|`, or turn it with `!`, or test it with `==`, `starts_with` or `is_in(...)`"
        );
        assert_eq!(
            message(said, Language::Python),
            "join them with `|`, or turn it with `~`, or test it with `==`, `starts_with` or `is_in(...)`"
        );
        assert_eq!(message(said, Language::Julia), message(said, Language::R));
    }

    #[test]
    fn a_gap_is_carried_through_and_a_gap_for_a_name_is_not() {
        let said = "fill it with `then fill_missing [question] as ...`, or test `[region] contains \"...\"`";
        assert_eq!(
            message(said, Language::R),
            "fill it with `|> fill_missing(question = ...)`, or test `contains(region, \"...\")`"
        );
        assert_eq!(
            message(said, Language::Python),
            "fill it with `>> fill_missing(question = ...)`, or test `contains(col.region, \"...\")`"
        );
        let said = "`sort [...] then take 1 by [id]`";
        assert_eq!(message(said, Language::R), said);
    }

    #[test]
    fn the_readers_own_text_quoted_back_is_left_as_written() {
        for said in ["there is no column called `1-2`", "`2024-01-3` is not a date", "`3.5` is too many"] {
            assert_eq!(message(said, Language::R), said);
            assert_eq!(message(said, Language::Python), said);
        }
    }

    #[test]
    fn a_value_with_a_group_is_not_respelled_without_it() {
        let said = "as `total([revenue]) by [region]` does";
        assert_eq!(message(said, Language::R), said);
        assert_eq!(message(said, Language::Python), said);
    }

    #[test]
    fn brackets_around_the_whole_of_an_example_stay() {
        for (said, r, python) in [
            ("`([price] - 5)`", "`(price - 5)`", "`(col.price - 5)`"),
            ("`([a] - 1) * ([b] - 1)`", "`(a - 1) * (b - 1)`", "`(col.a - 1) * (col.b - 1)`"),
            ("`([a (b)] - 1)`", "`` (`a (b)` - 1) ``", "`(col[\"a (b)\"] - 1)`"),
            ("`([shop] is \")\")`", "`(shop == \")\")`", "`(col.shop == \")\")`"),
            ("`([a] is missing or [b] is 1)`", "`(is_missing(a) | b == 1)`", "`(is_missing(col.a) | (col.b == 1))`"),
        ] {
            assert_eq!(message(said, Language::R), r);
            assert_eq!(message(said, Language::Python), python);
        }
    }

    #[test]
    fn a_question_about_a_columns_name_is_respelled_as_rs_where_reads_it() {
        let said = "no column's name matches `name starts with \"q\" and not (kind is \"text\")`";
        assert_eq!(
            message(said, Language::R),
            "no column's name matches `starts_with(name, \"q\") & !(kind == \"text\")`"
        );
    }

    #[test]
    fn speaking_respells_only_while_it_runs() {
        let said = "fill it with `then fill_missing [question] as 0`";
        assert_eq!(speaking(Some(Language::Python), || spoken(said)), "fill it with `>> fill_missing(question = 0)`");
        assert_eq!(spoken(said), said);
        assert_eq!(speaking(None, || spoken(said)), said);
    }

    #[test]
    fn a_step_standing_alone_is_respelled_without_a_pipe() {
        assert_eq!(
            message("`pick [region, j] then drop_duplicates`", Language::R),
            "`pick(region, j) |> drop_duplicates()`"
        );
    }
}
