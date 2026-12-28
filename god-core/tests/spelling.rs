//! Each binding's spelling of a plan, held to the parity corpus.
//!
//! **The corpus is the authority, because nobody generated it.** Every
//! sentence in `parity/corpus.god` is written by hand in `corpus.R`,
//! `corpus.py` and `corpus.jl` too, and `parity/check.py` and `parity/julia.py`
//! prove that each binding builds the same plan from its line. So a printer that
//! matches those lines prints what the bindings read. `parity/spelled.py` goes
//! the rest of the way: it hands the printed lines to the bindings themselves
//! and compares plans.
//!
//! Whitespace is not compared. Neither are the parentheses that the corpus puts
//! around a pipeline that runs over several lines, in Python and in Julia.

use god_core::parse;
use god_core::plan::{Expr, Name, Span};
use god_core::spelling::{self, Language};

const GOD: &str = include_str!("../../parity/corpus.god");
const R: &str = include_str!("../../parity/corpus.R");
const PY: &str = include_str!("../../parity/corpus.py");
const JL: &str = include_str!("../../parity/corpus.jl");

/// The sentences in a corpus file, without its comments, split the way
/// `parity/check.py` splits them.
fn sentences(text: &str) -> Vec<String> {
    text.split("\n---\n")
        .map(|chunk| {
            chunk
                .lines()
                .filter(|line| !line.trim_start().starts_with('#'))
                .collect::<Vec<_>>()
                .join("\n")
                .trim()
                .to_string()
        })
        .filter(|s| !s.is_empty())
        .collect()
}

/// One line with single spaces, no space inside a bracket or before a comma,
/// and without a pair of parentheses around the whole of it.
fn squeezed(text: &str) -> String {
    let mut line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    for (from, to) in [("( ", "("), (" )", ")"), ("[ ", "["), (" ]", "]"), (" ,", ",")] {
        line = line.replace(from, to);
    }
    if line.starts_with('(') && line.ends_with(')') && encloses(&line) {
        line = line[1..line.len() - 1].to_string();
    }
    line
}

/// Whether the first parenthesis closes at the end, and not before it.
fn encloses(line: &str) -> bool {
    let mut depth = 0;
    let mut quoted = false;
    for (i, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted => {
                depth -= 1;
                if depth == 0 {
                    return i == line.len() - 1;
                }
            }
            _ => {}
        }
    }
    false
}

/// **Sentences where the corpus writes a host's own idiom.** The printer
/// writes the grammar's word instead, because only the word is the same in
/// both languages. Each binding reads the idiom as that word, and the corpus
/// keeps the idiom to prove it does.
///
/// Each entry is a piece of the corpus line it covers, so it holds up when
/// the corpus grows. The test fails if an entry covers no line, or covers a
/// line the printer already matches.
const IDIOMS: &[(Language, &str, &str)] = &[
    (Language::R, "tolower(region)", "R's `tolower`, which the binding reads as `lower`"),
    (Language::R, "toupper(product)", "R's `toupper`, which the binding reads as `upper`"),
    (Language::R, "abs(cost - revenue)", "R's `abs`, which the binding reads as `absolute`"),
    (
        Language::R,
        "sqrt(revenue), p = cost^2",
        "R's `sqrt` and `^`, and `log`'s base given by name, which the binding reads as `square_root`, `power` and `log`'s second argument",
    ),
    (
        Language::R,
        "(cost - revenue) %% 7",
        "R's `%%` and `%/%`, which the binding reads as `remainder` and `round_below` of a division",
    ),
    (
        Language::R,
        "region %in% c(\"West\", \"East\") & !is.na(cost)",
        "R's `%in%`, `is.na`, `startsWith`, `endsWith` and `grepl`, which the binding reads as `is_in`, `is_missing`, `starts_with`, `ends_with` and `contains`",
    ),
    (Language::Python, "abs(col.cost - col.revenue)", "Python's `abs`, which the binding reads as `absolute`"),
    (Language::Python, "col.cost ** 2", "Python's `**`, which the binding reads as `power`"),
    (
        Language::Python,
        "(col.cost - col.revenue) % 7",
        "Python's `%` and `//`, which the binding reads as `remainder` and `round_below` of a division",
    ),
    (Language::R, "wanted <- c(", "two values the session holds, which the binding writes into the sentence"),
    (Language::Python, "lambda limit, wanted:", "two values the session holds, which Python has already read"),
    (Language::Julia, "abs(col.cost - col.revenue)", "Julia's `abs`, which the binding reads as `absolute`"),
    (Language::Julia, "col.cost ^ 2", "Julia's `^`, which the binding reads as `power`"),
    (Language::Julia, "mod(col.cost - col.revenue, 7)", "Julia's `mod`, which the binding reads as `remainder`"),
    (Language::Julia, "(limit, wanted) ->", "two values the session holds, which Julia has already read"),
];

/// **Sentences that a language's binding refuses, and its printer with it.** In
/// Julia `:region == "West"` is `false` before god sees it, so a question with
/// no column in it is taken for one whose column was not named.
const CANNOT: &[(Language, &str)] = &[(Language::Julia, "keep(true)"), (Language::Julia, "when(false,")];

#[test]
fn every_corpus_sentence_is_spelled_the_way_the_corpus_spells_it() {
    let god = sentences(GOD);
    let r = sentences(R);
    let py = sentences(PY);
    let jl = sentences(JL);
    assert_eq!(god.len(), r.len(), "corpus.god and corpus.R hold different numbers of sentences");
    assert_eq!(god.len(), py.len(), "corpus.god and corpus.py hold different numbers of sentences");
    assert_eq!(god.len(), jl.len(), "corpus.god and corpus.jl hold different numbers of sentences");

    let mut wrong = Vec::new();
    let mut covered = vec![0usize; IDIOMS.len()];
    for (i, sentence) in god.iter().enumerate() {
        let plan = parse::parse(sentence).unwrap_or_else(|d| panic!("sentence {} does not parse: {}", i + 1, d.message));
        for (language, corpus) in [(Language::R, &r[i]), (Language::Python, &py[i]), (Language::Julia, &jl[i])] {
            let want = squeezed(corpus);
            let cannot = CANNOT.iter().any(|(l, piece)| *l == language && want.contains(piece));
            let got = match spelling::pipeline(&plan, language) {
                Ok(text) if cannot => {
                    wrong.push(format!("{:3}. {language} is listed as unable to write this, and wrote {text}", i + 1));
                    continue;
                }
                Ok(text) => text,
                Err(_) if cannot => continue,
                Err(u) => {
                    wrong.push(format!("{:3}. {language} refused it: {}\n     corpus | {want}", i + 1, u.reason));
                    continue;
                }
            };
            let idiom = IDIOMS.iter().position(|(l, piece, _)| *l == language && want.contains(piece));
            match idiom {
                Some(k) => {
                    covered[k] += 1;
                    if got == want {
                        wrong.push(format!(
                            "{:3}. {language} is listed as a host idiom, and the printer matches it: drop `{}`",
                            i + 1,
                            IDIOMS[k].1
                        ));
                    }
                }
                None if got != want => {
                    wrong.push(format!("{:3}. {language}\n     corpus | {want}\n    printed | {got}", i + 1))
                }
                None => {}
            }
        }
    }
    for (k, (language, piece, _)) in IDIOMS.iter().enumerate() {
        if covered[k] != 1 {
            wrong.push(format!("the idiom `{piece}` ({language}) covers {} corpus lines, not one", covered[k]));
        }
    }
    assert!(wrong.is_empty(), "{} spellings disagree with the corpus:\n{}", wrong.len(), wrong.join("\n"));
}

fn spelled(sentence: &str, language: Language) -> String {
    let plan = parse::parse(sentence).unwrap_or_else(|d| panic!("{sentence}\n{}", d.message));
    spelling::pipeline(&plan, language).unwrap_or_else(|u| panic!("{sentence}\n{u}"))
}

fn refused(sentence: &str, language: Language) -> String {
    let plan = parse::parse(sentence).unwrap_or_else(|d| panic!("{sentence}\n{}", d.message));
    match spelling::pipeline(&plan, language) {
        Ok(text) => panic!("{language} spelled this, and has no way to:\n{sentence}\n{text}"),
        Err(u) => u.reason,
    }
}

#[test]
fn a_name_neither_host_reads_bare_is_quoted_its_way() {
    let sentence = r#"sales then add ["unit cost"] as [a`b] * 2, [if] as [_x] then sort ["unit cost"] descending"#;
    assert_eq!(
        spelled(sentence, Language::R),
        r#"sales |> add(`unit cost` = `a\`b` * 2, `if` = `_x`) |> sort(`unit cost`, desc = TRUE)"#
    );
    assert_eq!(
        spelled(sentence, Language::Python),
        r#"sales >> add(**{"unit cost": col["a`b"] * 2, "if": col._x}) >> sort(col["unit cost"], desc = True)"#
    );
    assert_eq!(
        spelled(sentence, Language::Julia),
        r#"sales |> add(var"unit cost" = col["a`b"] * 2, var"if" = col._x) |> sort(col["unit cost"], desc = true)"#
    );
    // A name Python can write as a keyword goes beside the unpacked ones, in
    // the order the sentence gave them.
    assert_eq!(
        spelled(r#"sales then add [a] as 1, ["b c"] as 2, [d] as 3"#, Language::Python),
        r#"sales >> add(a = 1, **{"b c": 2}, d = 3)"#
    );
    // Julia reads nothing in `var"..."` but a quote, and a backslash before one.
    assert_eq!(
        spelled(r#"sales then add [a\b] as 1, [ends\] as 2, [tot$al] as [cost$]"#, Language::Julia),
        r#"sales |> add(var"a\b" = 1, var"ends\\" = 2, var"tot$al" = col["cost\$"])"#
    );
}

#[test]
fn the_column_on_its_own() {
    assert_eq!(spelling::column("unit cost", Language::R).unwrap(), "`unit cost`");
    assert_eq!(spelling::column("unit cost", Language::Python).unwrap(), r#"col["unit cost"]"#);
    assert_eq!(spelling::column("revenue", Language::R).unwrap(), "revenue");
    assert_eq!(spelling::column("revenue", Language::Python).unwrap(), "col.revenue");
    // A probe a notebook frontend sends is refused after `col.`, so a column
    // named like one is reached the other way.
    assert_eq!(spelling::column("__len__", Language::Python).unwrap(), r#"col["__len__"]"#);
    assert_eq!(spelling::column("TRUE", Language::R).unwrap(), "`TRUE`");
    // Julia reads any word after `col.`, one of its own among them, but for the
    // two that are values.
    for (name, julia) in [
        ("revenue", "col.revenue"),
        ("__len__", "col.__len__"),
        ("end", "col.end"),
        ("true", r#"col["true"]"#),
        ("unit cost", r#"col["unit cost"]"#),
        ("cost$", r#"col["cost\$"]"#),
    ] {
        assert_eq!(spelling::column(name, Language::Julia).unwrap(), julia);
    }
}

#[test]
fn the_parts_without_the_table() {
    let plan = parse::parse(r#"sales then keep where [revenue] > 100 then sort [revenue] descending"#).unwrap();
    assert_eq!(spelling::steps(&plan.steps, Language::R).unwrap(), "keep(revenue > 100) |> sort(revenue, desc = TRUE)");
    assert_eq!(
        spelling::steps(&plan.steps, Language::Python).unwrap(),
        "keep(col.revenue > 100) >> sort(col.revenue, desc = True)"
    );
    assert_eq!(
        spelling::steps(&plan.steps, Language::Julia).unwrap(),
        "keep(col.revenue > 100) |> sort(col.revenue, desc = true)"
    );
    assert_eq!(spelling::step(&plan.steps[1], Language::R).unwrap(), "sort(revenue, desc = TRUE)");
    let Some(god_core::plan::Step::Keep { condition, .. }) = plan.steps.first() else { unreachable!() };
    assert_eq!(spelling::expression(condition, Language::R).unwrap(), "revenue > 100");
    assert_eq!(spelling::expression(condition, Language::Python).unwrap(), "col.revenue > 100");
}

/// The text form marks each key with `descending`, and the bindings say it once,
/// in `desc`: true for one column, and the columns by name for several.
#[test]
fn desc_is_true_for_one_column_and_names_the_columns_of_several() {
    for (sentence, r, python) in [
        ("t then sort [a]", "sort(a)", "sort(col.a)"),
        ("t then sort [a] descending", "sort(a, desc = TRUE)", "sort(col.a, desc = True)"),
        ("t then sort [a], [b] descending", "sort(a, b, desc = b)", "sort(col.a, col.b, desc = col.b)"),
        (
            "t then sort [a] descending, [b] descending, [c] missing first",
            r#"sort(a, b, c, desc = c(a, b), missing = "first")"#,
            r#"sort(col.a, col.b, col.c, desc = [col.a, col.b], missing = "first")"#,
        ),
        (
            "t then sort [unit cost], [b] descending",
            "sort(`unit cost`, b, desc = b)",
            r#"sort(col["unit cost"], col.b, desc = col.b)"#,
        ),
        ("t then add [r] as rank([a] descending)", "add(r = rank(a, desc = TRUE))", "add(r = rank(col.a, desc = True))"),
        ("t then add [r] as rank([a])", "add(r = rank(a))", "add(r = rank(col.a))"),
    ] {
        let plan = parse::parse(sentence).unwrap();
        assert_eq!(spelling::steps(&plan.steps, Language::R).unwrap(), r, "{sentence}");
        assert_eq!(spelling::steps(&plan.steps, Language::Python).unwrap(), python, "{sentence}");
        let julia = python.replace("True", "true");
        assert_eq!(spelling::steps(&plan.steps, Language::Julia).unwrap(), julia, "{sentence}");
    }
    // One column twice, turned round once: `desc` names a column, so no
    // language can say which of the two it means.
    let plan = parse::parse("t then sort [a] descending, [a]").unwrap();
    for language in Language::ALL {
        assert!(spelling::steps(&plan.steps, language).unwrap_err().reason.starts_with("`desc` names a column"));
    }
}

/// Parentheses go where the host needs them to read the sentence's shape,
/// and in one place more for the reader.
#[test]
fn parentheses_follow_each_hosts_precedence() {
    let cases = [
        (
            "sales then keep where ([revenue] > 1 or [cost] > 2) and not [b]",
            "sales |> keep((revenue > 1 | cost > 2) & !b)",
            "sales >> keep(((col.revenue > 1) | (col.cost > 2)) & ~col.b)",
        ),
        (
            "sales then add [x] as [a] - ([b] - [c]), [y] as -([a] + [b]) * 2, [z] as [c] - -1",
            "sales |> add(x = a - (b - c), y = -(a + b) * 2, z = c - -1)",
            "sales >> add(x = col.a - (col.b - col.c), y = -(col.a + col.b) * 2, z = col.c - -1)",
        ),
        (
            // `!` sits below a comparison in R, so the `not` keeps its pair.
            "sales then keep where (not [b]) is yes",
            "sales |> keep((!b) == TRUE)",
            "sales >> keep(~col.b == True)",
        ),
        (
            "sales then keep where not (not [b])",
            "sales |> keep(!(!b))",
            "sales >> keep(~(~col.b))",
        ),
        (
            "sales then keep where ([a] + 1) is in {2, 3} and [c] is not missing",
            "sales |> keep(is_in(a + 1, 2, 3) & !is_missing(c))",
            "sales >> keep(is_in(col.a + 1, 2, 3) & ~is_missing(col.c))",
        ),
        (
            // A comparison Python joins with `&` keeps its pair on both sides
            // of another comparison, for the reader.
            "sales then keep where ([a] and [b]) is yes",
            "sales |> keep((a & b) == TRUE)",
            "sales >> keep((col.a & col.b) == True)",
        ),
    ];
    for (sentence, r, py) in cases {
        assert_eq!(spelled(sentence, Language::R), r, "{sentence}");
        assert_eq!(spelled(sentence, Language::Python), py, "{sentence}");
        // Julia holds `&` and `|` as tightly as `*` and `+`, and each of these
        // reads the same with Python's parentheses.
        let julia = py.replace('~', "!").replace(">>", "|>").replace("True", "true");
        assert_eq!(spelled(sentence, Language::Julia), julia, "{sentence}");
    }
    // Where that matters, the pair is there: `a + b & c` is `a + (b & c)` in
    // Julia, and `(a + b) & c` in Python.
    let sentence = "sales then keep where [a] + [b] and [c] or [d] * [e]";
    assert_eq!(spelled(sentence, Language::Python), "sales >> keep(col.a + col.b & col.c | col.d * col.e)");
    assert_eq!(spelled(sentence, Language::Julia), "sales |> keep((col.a + col.b) & col.c | col.d * col.e)");
}

#[test]
fn a_text_value_reaches_the_host_as_written() {
    let sentence = "sales then keep where [region] is \"a\\b\tc\"";
    assert_eq!(spelled(sentence, Language::R), r#"sales |> keep(region == "a\\b\tc")"#);
    assert_eq!(spelled(sentence, Language::Python), r#"sales >> keep(col.region == "a\\b\tc")"#);
    // A `$` begins a value to put in a Julia text.
    assert_eq!(
        spelled(r#"sales then keep where [price] starts with "$5""#, Language::Julia),
        r#"sales |> keep(starts_with(col.price, "\$5"))"#
    );
}

#[test]
fn a_reshape_prints_only_what_the_defaults_do_not_say() {
    assert_eq!(spelled("sales then lengthen [a, b] then widen", Language::R), "sales |> lengthen(a, b) |> widen()");
    assert_eq!(
        spelled(r#"sales then lengthen all_but [id] as name "{q}_{year}", value [answer]"#, Language::Python),
        r#"sales >> lengthen(all_but(col.id), name = "{q}_{year}", value = col.answer)"#
    );
    assert_eq!(
        spelled(r#"sales then widen name [q], value total([x]) missing 0"#, Language::R),
        "sales |> widen(name = q, value = total(x), missing = 0)"
    );
}

/// **The five questions are the same words in all of them, with the column
/// first**, so the lines of each case differ in how a column is written, in the
/// pipe and in what "not" is, and in nothing else.
#[test]
fn the_five_questions_differ_only_in_the_column() {
    let cases = [
        (r#"[product] contains "dge""#, r#"contains(product, "dge")"#),
        (r#"[product] starts with "S""#, r#"starts_with(product, "S")"#),
        (r#"[product] ends with [region]"#, "ends_with(product, region)"),
        (r#"[region] is in {"West", "East"}"#, r#"is_in(region, "West", "East")"#),
        (r#"[region] is not in {"West"}"#, r#"!is_in(region, "West")"#),
        ("[cost] is missing", "is_missing(cost)"),
        ("[cost] is not missing", "!is_missing(cost)"),
        ("between([cost], 1, 2)", "between(cost, 1, 2)"),
        // A value rather than a column can be the one asked about.
        (r#""West" starts with [region]"#, r#"starts_with("West", region)"#),
        ("5 is in {5}", "is_in(5, 5)"),
    ];
    for (question, r) in cases {
        let sentence = format!("sales then keep where {question}");
        assert_eq!(spelled(&sentence, Language::R), format!("sales |> keep({r})"));
        let mut python = r.replace('!', "~");
        for column in ["product", "region", "cost"] {
            python = python.replace(column, &format!("col.{column}"));
        }
        assert_eq!(spelled(&sentence, Language::Python), format!("sales >> keep({python})"));
        assert_eq!(spelled(&sentence, Language::Julia), format!("sales |> keep({})", python.replace('~', "!")));
    }
}

/// Each of these is a sentence the grammar reads and one binding cannot
/// write, so the printer says so rather than print something else.
#[test]
fn what_a_binding_cannot_write_is_refused_with_the_reason() {
    let every = [
        ("sales then add [by] as 1", "by"),
        ("shop.orders then take 1", "variable"),
        ("sales then join shop.products", "variable"),
        ("sales then sort all_but [a]", "all_but"),
        ("sales then drop_missing all_but [a]", "all_but"),
        // Each binding reads its host's `abs` as the grammar's `absolute`.
        ("sales then add [x] as abs([a])", "abs"),
    ];
    for (sentence, said) in every {
        for language in Language::ALL {
            let reason = refused(sentence, language);
            assert!(reason.contains(said), "{language}: {sentence}\n{reason}");
        }
    }

    let r_only = [
        ("sales then add [.d] as 1", ".data"),
        ("sales then keep where name is \"x\"", "where(...)"),
        ("sales then add where name starts with \"q\" as [value] * 2", "column called `value`"),
        ("sales then pick where \"a\" is name", "written first"),
        ("sales then keep where [a] > 9007199254740993", "exact"),
    ];
    for (sentence, said) in r_only {
        let reason = refused(sentence, Language::R);
        assert!(reason.contains(said), "R: {sentence}\n{reason}");
        spelled(sentence, Language::Python);
        spelled(sentence, Language::Julia);
    }

    let not_r = [
        ("sales then add [x] as 1 + 2", "works out"),
        ("sales then keep where 1 is 1", "works out"),
        ("sales then add [x] as not yes", "works out"),
        ("sales then add [x] as -(-1)", "works out"),
        ("sales then keep where 5", "keep"),
        ("sales then keep where missing", "keep"),
        ("sales then add [a] as 1, [a] as 2", "twice"),
        ("sales then add [x] as mean([a])", "no function"),
        ("sales then add [x] as total([a], [b])", "refuses"),
        ("sales then add [x] as when(5, 1, otherwise missing)", "question"),
        ("sales then add where name starts with \"q\" as 2", "`value`"),
        ("sales then add [x] as 1, where name starts with \"q\" as value", "before the values that are named"),
        ("if then take 1", "keyword"),
    ];
    for (sentence, said) in not_r {
        for language in [Language::Python, Language::Julia] {
            let reason = refused(sentence, language);
            assert!(reason.contains(said), "{language}: {sentence}\n{reason}");
        }
        spelled(sentence, Language::R);
    }

    // Python leaves an argument out where it is handed `None`, and takes a truth
    // written out for a question. Julia has `nothing` for the first, and does
    // not take the second.
    for sentence in ["sales then add [x] as log([a], missing)", "sales then widen name [q], value missing"] {
        assert!(refused(sentence, Language::Python).contains("left out"), "{sentence}");
        assert!(spelled(sentence, Language::Julia).contains("missing)"), "{sentence}");
    }
    for sentence in ["sales then keep where yes", "sales then add [x] as when(no, 1, otherwise missing)"] {
        assert!(refused(sentence, Language::Julia).contains("rather than a question"), "{sentence}");
        spelled(sentence, Language::Python);
    }
}

/// The selector words are spellable in Python and in Julia anywhere, and in R
/// only where R reads them as words.
#[test]
fn the_selector_words_stand_where_each_host_reads_them() {
    let name = Expr::ColumnName { span: Span::new(0, 0) };
    assert!(spelling::expression(&name, Language::R).is_err());
    assert_eq!(spelling::expression(&name, Language::Python).unwrap(), "name");
    assert_eq!(spelling::expression(&name, Language::Julia).unwrap(), "name");
    let plan = parse::parse(r#"sales then pick where lower(name) starts with "q" and kind is not "number""#).unwrap();
    let god_core::plan::Step::Pick { condition: Some(question), .. } = &plan.steps[0] else { unreachable!() };
    assert_eq!(
        spelling::selector(question, Language::R).unwrap(),
        r#"starts_with(lower(name), "q") & kind != "number""#
    );
    assert_eq!(
        spelling::selector(question, Language::Python).unwrap(),
        r#"starts_with(lower(name), "q") & (kind != "number")"#
    );
    // A column really called `name` is a column in both.
    let column = Expr::Column(Name { text: "name".into(), span: Span::new(0, 0) });
    assert_eq!(spelling::expression(&column, Language::R).unwrap(), "name");
    assert_eq!(spelling::expression(&column, Language::Python).unwrap(), "col.name");
}

/// **No table can be held by a name Python's or Julia's printer writes itself**
/// (2026-12-08, found by a review). `total >> summarize(t = total(col.x))`
/// calls the table where god's `total` is meant, because each keeps one
/// namespace for both. Every name standing before `(` or `.` in a corpus
/// sentence's Python spelling is gathered here, with the three objects that
/// stand bare, and each must be refused as a table's name. R looks a call's
/// name up among functions only, and keeps every one of them.
#[test]
fn a_table_held_by_a_name_the_printer_writes_is_refused() {
    let mut written = std::collections::BTreeSet::from(["name".to_string(), "kind".to_string(), "value".to_string()]);
    for sentence in sentences(GOD) {
        let Ok(plan) = parse::parse(&sentence) else { continue };
        let Ok(text) = spelling::pipeline(&plan, Language::Python) else { continue };
        let chars: Vec<char> = text.chars().collect();
        let (mut i, mut quoted) = (0, false);
        while i < chars.len() {
            let c = chars[i];
            if quoted {
                i += if c == '\\' { 2 } else { 1 };
                quoted = c != '"';
                continue;
            }
            if c == '"' {
                quoted = true;
                i += 1;
                continue;
            }
            if c.is_ascii_alphabetic() || c == '_' {
                let start = i;
                while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
                let after_dot = start > 0 && chars[start - 1] == '.';
                if !after_dot && matches!(chars.get(i), Some('(' | '.')) {
                    written.insert(chars[start..i].iter().collect());
                }
                continue;
            }
            i += 1;
        }
    }
    assert!(written.contains("total") && written.contains("col") && written.contains("where"), "{written:?}");
    for language in [Language::Python, Language::Julia] {
        let kept: Vec<&String> = written.iter().filter(|name| spelling::table(name, language).is_ok()).collect();
        assert!(kept.is_empty(), "{language} would hold a table by these names, which its printer also writes: {kept:?}");
    }
    for name in &written {
        assert!(spelling::table(name, Language::R).is_ok(), "R refused a table called `{name}`");
    }
}
