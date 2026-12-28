//! Whatever is written, the engine answers it or refuses it, and soon.
//!
//! **A step that is told by its own words can go round for ever** (2026-12-27). What a line holds beside the call that is refused
//! goes into the grammar's words too, and one such call asked for the step again: `summarize(n = sum(duplicated(id)), again =
//! any(duplicated(id)))` filled the stack. The engine is called as a library, so R went down with it, and what was in the session.
//! And a line that holds a whole question was put where a part of it stood, so `any(...) and any(...)` doubled its line six times.
//!
//! So sentences are made by chance here: two calls of other libraries in one step, whose names are every one that `habits.rs`
//! reads, and the corpus with a word or two out of place. `GOD_TRIED` asks more of them, and `GOD_SEED` others.

use std::time::{Duration, Instant};

use god_core::check::Tables;
use god_core::{compile_tables, vocabulary, Schema, Type};

/// Numbers by chance, the same ones every time.
struct Dice(u64);

impl Dice {
    fn new() -> Dice {
        Dice(given("GOD_SEED", 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    fn up_to(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
    fn one<'a, T>(&mut self, of: &'a [T]) -> &'a T {
        &of[self.up_to(of.len())]
    }
}

fn given(name: &str, none: u64) -> u64 {
    std::env::var(name).ok().and_then(|n| n.parse().ok()).unwrap_or(none)
}

/// What took longest, and what said most.
#[derive(Default)]
struct Worst {
    slowest: (Duration, String),
    longest: (usize, String),
    answered: usize,
    asked: usize,
}

impl Worst {
    fn ask(&mut self, sentence: String, schema: &Schema, others: &Tables, backends: &[&str]) {
        let start = Instant::now();
        let mut said = 0;
        for backend in backends {
            match compile_tables(&sentence, schema, others, backend) {
                Ok(_) => self.answered += usize::from(*backend == "sql"),
                Err(refusal) => {
                    said = refusal.message.len();
                    // What the first one refuses every one does, or it is the backend's own refusal, which is one line.
                    if *backend == "sql" {
                        break;
                    }
                }
            }
        }
        let took = start.elapsed();
        self.asked += 1;
        if said > self.longest.0 {
            self.longest = (said, sentence.clone());
        }
        if took > self.slowest.0 {
            self.slowest = (took, sentence);
        }
    }

    fn is_soon_and_short(self) {
        let Worst { slowest, longest, answered, asked } = self;
        if std::env::var("GOD_TRIED").is_ok() {
            println!("{asked} asked, {answered} of them answered\n  the slowest, {:?}: {}\n  the longest, {} characters: {}", slowest.0, slowest.1, longest.0, longest.1);
        }
        assert!(slowest.0 < Duration::from_secs(2), "{:?} for {}", slowest.0, slowest.1);
        // The list of every function is the longest thing that a message of these has to say.
        assert!(longest.0 < 3_000, "{} characters for {}", longest.0, longest.1);
    }
}

/// Every text in the engine's own source that could be the name of a function.
fn names() -> Vec<String> {
    let mut found: Vec<String> = include_str!("../src/habits.rs")
        .split('"')
        .skip(1)
        .step_by(2)
        .filter(|text| text.len() > 1 && text.len() < 24)
        .filter(|text| text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.'))
        .filter(|text| text.starts_with(|c: char| c.is_ascii_alphabetic()))
        .map(str::to_string)
        .collect();
    found.sort();
    found.dedup();
    found
}

fn a_call(names: &[String], dice: &mut Dice, depth: usize) -> String {
    let name = dice.one(names).clone();
    let columns = ["[price]", "[customer]", "[day]", "[id]"];
    let first = if depth > 0 && dice.up_to(3) == 0 { a_call(names, dice, depth - 1) } else { dice.one(&columns).to_string() };
    let more = *dice.one(&["", "", "", ", 2", ", \"a\"", ", \"a\", \"b\"", ", [id]", ", c(1, 2)", ", na.rm = yes", ", keep = \"last\"", ", 0.5"]);
    let dot = if dice.up_to(3) == 0 { "." } else { "" };
    let call = format!("{dot}{name}({first}{more})");
    match dice.up_to(12) {
        0 => format!("sum({call})"),
        1 => format!("any({call})"),
        2 => format!("mean({call} > 1)"),
        3 => format!("ifelse({call}, 1, 0)"),
        _ => call,
    }
}

#[test]
fn any_two_calls_of_other_libraries_are_told_in_the_end() {
    let schema = Schema::new([
        ("id", Type::Number),
        ("customer", Type::Text),
        ("shop", Type::Text),
        ("day", Type::Date),
        ("price", Type::Number),
        ("list", Type::Number),
    ]);
    let names = names();
    assert!(names.len() > 300, "only {} names were read from the source", names.len());
    let (mut dice, mut worst) = (Dice::new(), Worst::default());
    for _ in 0..given("GOD_TRIED", 6_000) {
        let (one, two) = (a_call(&names, &mut dice, 2), a_call(&names, &mut dice, 1));
        let step = match dice.up_to(6) {
            0 => format!("add [a] as {one}, [b] as {two}"),
            1 => format!("add [a] as {one}, [b] as {two} by [shop]"),
            2 => format!("summarize [a] as {one}, [b] as {two}"),
            3 => format!("summarize [a] as {one}, [b] as {two} by [shop]"),
            4 => format!("keep where {one} and {two}"),
            _ => format!("sort [day] then add [a] as {one}, [b] as {two}"),
        };
        worst.ask(format!("orders then {step}"), &schema, &Tables::empty(), &["sql"]);
    }
    worst.is_soon_and_short();
}

/// A sentence as its words and signs, a bracket and a text in quotes each as one, with the spaces that stand behind each.
fn pieces(sentence: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = sentence.trim_start();
    while let Some(first) = rest.chars().next() {
        let end = match first {
            '[' => rest.find(']').map_or(rest.len(), |at| at + 1),
            '"' => rest[1..].find('"').map_or(rest.len(), |at| at + 2),
            c if c.is_alphanumeric() || c == '_' || c == '.' => {
                rest.find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.')).unwrap_or(rest.len())
            }
            c => c.len_utf8(),
        };
        let behind = rest[end..].len() - rest[end..].trim_start().len();
        found.push(rest[..end + behind].to_string());
        rest = &rest[end + behind..];
    }
    found
}

#[test]
fn a_sentence_with_a_word_out_of_place_is_told_in_the_end() {
    let sales = || {
        Schema::new([
            ("region", Type::Text),
            ("product", Type::Text),
            ("revenue", Type::Number),
            ("cost", Type::Number),
            ("ordered_on", Type::Date),
        ])
    };
    let others = Tables::new([
        ("products", Schema::new([("product", Type::Text), ("maker", Type::Text)])),
        ("regions", Schema::new([("area", Type::Text), ("manager", Type::Text)])),
        ("archive", sales()),
    ]);
    let corpus: Vec<Vec<String>> = include_str!("../../parity/corpus.god").split("\n---\n").map(pieces).filter(|p| !p.is_empty()).collect();
    assert!(corpus.len() > 200, "only {} sentences were read", corpus.len());
    // What another word is taken from: the corpus's own, the grammar's, and what a binding hands on for a list.
    let mut pool: Vec<String> = corpus.iter().flatten().filter(|p| p.len() < 40).cloned().collect();
    pool.extend(vocabulary::all_names().into_iter().map(str::to_string));
    pool.extend(["-", "run", "NULL", "NA", "&", "|", "!", "==", "%", "^", "desc", "c", "everything()", "starts_with", "\"q\"", "0", "-1", "1.5"].map(str::to_string));
    let words = |dice: &mut Dice| format!("{} ", dice.one(&pool).trim());
    let (mut dice, mut worst) = (Dice::new(), Worst::default());
    for _ in 0..given("GOD_TRIED", 12_000) {
        let mut sentence = dice.one(&corpus).clone();
        for _ in 0..dice.up_to(3) {
            let at = 1 + dice.up_to(sentence.len().max(2) - 1);
            match dice.up_to(5) {
                0 if at < sentence.len() => drop(sentence.remove(at)),
                1 if at < sentence.len() => sentence.insert(at, sentence[at].clone()),
                2 if at + 1 < sentence.len() => sentence.swap(at, at + 1),
                3 if at < sentence.len() => sentence[at] = words(&mut dice),
                _ => sentence.insert(at.min(sentence.len()), words(&mut dice)),
            }
        }
        worst.ask(sentence.concat(), &sales(), &others, &["sql", "spark", "dplyr", "pandas", "polars", "pyspark", "god"]);
    }
    worst.is_soon_and_short();
}

/// The first example of a message, as `pasted.rs` reads it.
fn line(message: &str) -> Option<&str> {
    let after = |mark: &str| message.find(mark).map(|at| at + mark.len());
    let at = after(": `").or_else(|| after(" is written `"))?;
    message[at..].split('`').next()
}

/// **A line means the same where it is pasted as it does in brackets** (2026-12-27).
///
/// `.sub([price], 5) * 2` was told `[price] - 5`. Where the call stood, that is `[price] - 5 * 2`, another number, and nothing
/// says so. So every call that the engine has a line for stands in a sum, in a question and in another call here.
#[test]
fn a_line_means_the_same_with_brackets_around_it() {
    let schema = Schema::new([
        ("id", Type::Number),
        ("customer", Type::Text),
        ("day", Type::Date),
        ("due", Type::Date),
        ("price", Type::Number),
        ("list", Type::Number),
        ("paid", Type::Truth),
    ]);
    let query = |sentence: &str| compile_tables(sentence, &schema, &Tables::empty(), "sql").map(|c| c.text).map_err(|d| d.message);
    let given = [
        "[price]", "[customer]", "[day]", "[paid]", "[price], 2", "[price], [list]", "[price], 2, 3", "[customer], \"a\"", "[customer], 2",
        "[customer], \"a\", \"b\"", "[customer], c(\"a\", \"b\")", "[price], c(1, 2)", "[day], [due]", "[day], 2", "[price] > 2", "[price] > 2, 1, 0", "",
        "[price], [list], [id]", "[day], \"%Y\"", "2, [price]", "[price], c(1, NA)",
    ];
    let around = [
        "add [x] as {} * 2", "add [x] as 10 - {}", "add [x] as {} / 2", "add [x] as -{}", "add [x] as {} + 1", "add [x] as {} is 2",
        "add [x] as not {}", "add [x] as {} and [id] > 1", "add [x] as {} or [id] > 1", "keep where {} and [id] > 1", "keep where [id] > 1 and {}",
        "keep where not {}", "keep where {} is missing", "add [x] as when({}, 1, otherwise 0)", "add [x] as round_to({}, 1)",
        "summarize [x] as {} / 2", "summarize [x] as 100 * {} / row_count()", "sort [day] then add [x] as {} * 2",
    ];
    let (mut asked, mut wrong) = (0, Vec::new());
    let (mut dice, all) = (Dice::new(), std::env::var("GOD_TRIED").is_ok());
    for name in names() {
        for dot in ["", "."] {
            for args in given.iter().filter(|args| dot.is_empty() || args.starts_with('[')) {
                let call = format!("{dot}{name}({args})");
                for each in around {
                    if !all && dice.up_to(10) > 0 {
                        continue;
                    }
                    let sentence = format!("orders then {}", each.replace("{}", &call));
                    let Err(message) = query(&sentence) else { continue };
                    // This line stands for the `not` around the call too, and a line for a part of the call has the whole step behind it.
                    if message.contains("To keep it too") || message.contains("The whole of it: `") {
                        continue;
                    }
                    // A line that has the rest of the question in it takes the place of all of it.
                    let of_the_call = |line: &&str| !(line.starts_with("then ") || line.is_empty() || line.contains("[id] > 1"));
                    let Some(line) = line(&message).filter(of_the_call) else { continue };
                    // `x and (a and b)` is `x and a and b`, in other words for the same thing. No sentence asks whether a
                    // question is missing.
                    let same = each.ends_with(" and {}") && line.contains(" and ") && !line.contains(" or ");
                    if same || each.ends_with("{} is missing") && line.ends_with(" is missing") {
                        continue;
                    }
                    let put = |line: &str| query(&sentence.replacen(&call, line, 1));
                    let (bare, in_brackets) = (put(line), put(&format!("({line})")));
                    if in_brackets.is_ok() {
                        asked += 1;
                        if bare != in_brackets {
                            wrong.push(format!("{sentence}\n    {line}"));
                        }
                    }
                }
            }
        }
    }
    // One in ten is asked, by chance, of the 28,776 there were on 2026-12-27.
    assert!(asked > 2_500, "only {asked} lines were put where the call stood");
    assert!(wrong.is_empty(), "{} of {asked} mean something else without brackets:\n{}", wrong.len(), wrong[..wrong.len().min(40)].join("\n"));
}
