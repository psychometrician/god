//! A refusal's examples, written in the language its reader wrote.
//!
//! **A refusal says what to write instead, and it says it in the text form.**
//! `then sort [when] then summarize [f] as first([product])` is right, and a
//! reader who wrote `sales |> summarize(f = first(product))` has to translate
//! it back before they can use it. Each binding tells the engine which language
//! it was written in, and the engine respells every example in the message
//! that is a step, a run of steps, a value or a column, in that language:
//! `|> sort(when) |> summarize(f = first(product))` in R, and `>>
//! sort(col.when) >> summarize(f = first(col.product))` in Python.
//!
//! **What is not a whole sentence stays as it was.** A word of the grammar
//! (`first`, `pick`), a fragment (`value average(...)`, `[k] descending`) and
//! anything the language has no way to say keep the text form, because a
//! guess at them would be a sentence nobody can paste. The caret line under
//! the message points into the text form the binding built, so it stays in the
//! text form too.
//!
//! **The message's words are the engine's, in either language.** Only what is
//! between backticks changes, and only where the engine can read it whole.

use crate::parse;
use crate::plan::Step;
use crate::spelling::{self, Language};
use crate::vocabulary;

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
    // A word on its own is the grammar's word, named: `first`, `by`, `yes`.
    // So is anything with a gap in it for the reader to fill.
    if text.is_empty() || text.contains("...") || text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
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
    // `revenue = total(revenue)`, which is how both languages name a value.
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
    // It is read as the value of an `add`, which takes any value at all.
    let plan = parse::parse(&format!("{HEAD} then add [__example] as {text}")).ok()?;
    match plan.steps.as_slice() {
        [Step::Add { values, .. }] if values.len() == 1 => spelling::expression(&values[0].value, language).ok(),
        _ => None,
    }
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
            assert_eq!(message(said, Language::R), said);
            assert_eq!(message(said, Language::Python), said);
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
    fn a_step_standing_alone_is_respelled_without_a_pipe() {
        assert_eq!(
            message("`pick [region, j] then drop_duplicates`", Language::R),
            "`pick(region, j) |> drop_duplicates()`"
        );
    }
}
