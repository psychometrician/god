//! The printer behind `parity/spelled.py`, reached without a flag on `god-cli`.
//!
//! **It is a harness's door, not a tool.** `god-cli`'s flags are a public
//! surface, and how many backends it has is a number the manual states. A
//! printer that answers a reader in their own language is neither, so the
//! round trip reaches it here and nothing lists it.
//!
//! Sentences arrive on standard input, separated by lines holding `---`, the
//! way the parity corpus writes them. Answers go out in the same order with
//! the same separator:
//!
//! ```text
//! cargo run --release -q -p god-core --example spelled -- spell < sentences
//! cargo run --release -q -p god-core --example spelled -- plan  < sentences
//! ```
//!
//! `spell` answers each sentence with two lines, R's spelling and then
//! Python's. `plan` answers with the plan it parses to, spans flattened, on
//! one line. That one line is what two spellings are compared by. Either
//! answer is `! ` and the reason where there is none. `respell` takes the text
//! of a message rather than a sentence, and answers with the message as R and
//! then as Python are told it.

use std::io::Read;

use god_core::parse;
use god_core::respell;
use god_core::spelling::{self, Language};

fn main() {
    let mode = std::env::args().nth(1).unwrap_or_default();
    if mode != "spell" && mode != "plan" && mode != "respell" {
        eprintln!("spelled: say `spell`, `plan` or `respell`, and hand the sentences on standard input");
        std::process::exit(2);
    }
    let mut input = String::new();
    if let Err(e) = std::io::stdin().read_to_string(&mut input) {
        eprintln!("spelled: {e}");
        std::process::exit(2);
    }
    let answers: Vec<String> = input
        .split("\n---\n")
        .map(|sentence| match (mode.as_str(), parse::parse(sentence.trim())) {
            ("respell", _) => [Language::R, Language::Python]
                .map(|language| respell::message(sentence.trim_end_matches('\n'), language))
                .join("\n"),
            (_, Err(d)) => {
                let said = format!("! {}", one_line(&d.message));
                if mode == "spell" {
                    format!("{said}\n{said}")
                } else {
                    said
                }
            }
            ("spell", Ok(plan)) => [Language::R, Language::Python]
                .map(|language| {
                    spelling::pipeline(&plan, language).unwrap_or_else(|u| format!("! {}", one_line(&u.reason)))
                })
                .join("\n"),
            (_, Ok(plan)) => format!("{:?}", plan.without_spans()),
        })
        .collect();
    println!("{}", answers.join("\n---\n"));
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
