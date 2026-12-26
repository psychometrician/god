//! god-cli — a pipeline in, a query out.
//!
//! ```text
//! $ god --columns 'region:text,revenue:number' \
//!       'sales then keep where [region] is "West" then take 10'
//! WITH step0 AS (SELECT * FROM "sales"),
//!      step1 AS (SELECT * FROM step0 WHERE ("region" = 'West')),
//!      step2 AS (SELECT * FROM step1 LIMIT 10)
//! SELECT * FROM step2
//! ```
//!
//! **The data does not come through here, and that is the whole design.** The
//! host already holds the table; what it lacks is the query. So a pipeline and a
//! list of columns go in — kilobytes — and text comes out, and the host runs that
//! text against data that never moved. An earlier design had tables crossing this
//! boundary as Arrow files, which needed a bridge; there is nothing to bridge.
//!
//! **The schema is a flag rather than JSON**, and that is deliberate. `god-core`
//! has no dependencies, which is what makes it compile in under a second and
//! vendor without argument. Reaching for a serialization library to carry six
//! column names would trade that away for nothing: `region:text,revenue:number`
//! is twenty lines of parsing and keeps the property.
//!
//! Exit codes are the contract with whatever is calling:
//!
//! | | |
//! |---|---|
//! | 0 | the query is on stdout |
//! | 1 | the command line was wrong |
//! | 2 | the pipeline was refused, and the reason is on stderr |
//!
//! Exiting 0 with no output is how a tool teaches a caller to stop checking.

use std::io::Read;
use std::process::ExitCode;

use god_core::{backend, Held, Schema, Type};

const USAGE: &str = "\
god — a grammar of data

    god [options] <pipeline>
    god [options] < pipeline.god

Options
    --columns <list>   the table's columns, as name:type separated by commas.
                       Types: text, number, truth, date, timestamp. Anything
                       else is read as a type the grammar has no opinion about.
                       A timestamp is a date carrying a time. The two differ for
                       `hour` alone, and `kind` reports both as a date.
                       `empty-number`, `empty-text` and `empty-truth` describe a
                       column in which every value is missing: it fits wherever
                       any kind does, and `kind` reports the kind after the dash.
                       `narrow-number` is a whole number held in fewer than 64
                       bits, and is a number in every way: see `--wide`.
                       A name holding `,` `=` `:` `%` or a space writes it as
                       %XX (`%2C`, `%3D`, `%3A`, `%25`, `%20`), which is how
                       the bindings send any name whole.
                       Without a name in front, the list describes the table
                       at the head of the pipeline. Every other table the
                       pipeline reads, in `join`, `add_rows` or `matching`,
                       is described by its own `--columns`, its name first:
                       --columns 'products=product:text,maker:text'
    --columns-from <path>
                       the same descriptions, read from a file, one per line.
                       A table wide enough to pass the command line's limit
                       arrives this way.
    --exact-text       the tables are in a database that may call `West` and
                       `west` one value, as SQL Server does. The query is
                       written so that DuckDB compares the text, exactly. It
                       changes `--as sql` alone.
    --exact-kinds      the tables are in a database that may give text back as
                       bytes and a truth as 1 or 0, as MySQL does. The query is
                       written so that DuckDB makes both itself. It changes
                       `--as sql` alone.
    --wide             write the query so that every whole number is worked out
                       in 64 bits. A column described as `narrow-number` is
                       read as one. The bindings ask for this when DuckDB stops
                       at a number that did not fit, and the notes said the
                       first time are not said again. Spark's query is written
                       so by itself wherever a number could pass 32 bits.
    --as <backend>     what to write out. Default: sql
    --language <lang>  the language the pipeline was written in, `r` or
                       `python`, so a refusal's examples are written in it
                       too. The bindings pass it. Without it they are written
                       in the text form.
    --draw <way>       draw what the pipeline does to the table, step by step,
                       and run nothing. `text` for a terminal, `svg` for a page.
                       A sentence that will not check is drawn as far as it
                       checked, with the refusal under the words that stopped it.
    --needs            print every table this pipeline reads, one per line, the
                       head table first, and stop. A launcher asks this first,
                       so it knows which tables to describe without having to
                       read the pipeline itself.
    --names            print the columns the table has once the pipeline has
                       run, one per line, and stop. `%` is written `%25` in
                       one, and a newline `%0A`. R's binding asks it whether a
                       bare name is a column or a value the session holds.
    --carried          print the columns of the answer that no step made or
                       changed, one per line: its name, then the table and the
                       column it came from, with a tab between. Two tables where
                       both gave it rows. A binding asks it so that a column
                       with an order of its own, such as an R factor, comes back
                       as it was. `%`, a tab and a newline are written `%25`,
                       `%09` and `%0A`.
    --vocabulary       print every word the grammar has, one per line, tagged
                       with what kind of word it is. Nothing else should keep
                       its own copy of this list.
    --seats            print where each kind of function can stand, one cell
                       per line: seat, kind, stands or refused, and the note
                       the cell carries. The book's table is generated from
                       this, so it cannot drift from the checker.
    --read-csv <path>  print the query that reads a CSV file into a table, and
                       stop. Both bindings' `god_table` runs it, so one file is
                       one table in either language.
    --text <column>    with `--read-csv`, a column to keep as text, so `01`
                       stays `01`. Give it once per column.
    --version          print this engine's version, and stop. A launcher asks
                       it before bundling an engine, because an engine of
                       another version answers with another grammar.
    --help             this

Examples
    god --columns 'region:text,revenue:number' \\
        'sales then keep where [region] is \"West\" then take 10'

    Wrap the pipeline in single quotes: a text value is written with double
    quotes, so single quotes around the whole thing keep the shell out of it.

    god --columns 'a:number' --as dplyr 't then sort [a] descending'

    god --columns 'product:text,revenue:number' \\
        --columns 'products=product:text,maker:text' \\
        'sales then join products by [product]'
";

fn main() -> ExitCode {
    match run() {
        Ok(out) => {
            print!("{out}");
            ExitCode::SUCCESS
        }
        Err(Failure::Usage(message)) => {
            eprintln!("god: {message}\n\n{USAGE}");
            ExitCode::from(1)
        }
        Err(Failure::Refused(rendered)) => {
            eprintln!("{rendered}");
            ExitCode::from(2)
        }
        Err(Failure::Help) => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        Err(Failure::Vocabulary) => {
            print!("{}", vocabulary());
            ExitCode::SUCCESS
        }
        Err(Failure::Seats) => {
            print!("{}", seats());
            ExitCode::SUCCESS
        }
        Err(Failure::Version) => {
            println!("god-cli {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
    }
}

enum Failure {
    Usage(String),
    Refused(String),
    Help,
    /// Not a failure, and it travels this way because `run` returns one string
    /// and this returns a list. Kept beside `Help` for the same reason.
    Vocabulary,
    /// The composition table, the same way: where each kind can stand.
    Seats,
    /// Which engine this is. **Until 0.2.4 nothing could ask**: an engine on
    /// `PATH` was bundled by its path alone, and a 0.0.1 engine went into a
    /// 0.2.3 package without a word.
    Version,
}

/// Where each kind of function can stand, cell by cell, from the table the
/// checker's own tests enforce. The book's grid is generated from this for
/// the reason `vocabulary` gives: a copy kept anywhere else goes stale the
/// day a cell moves.
fn seats() -> String {
    use god_core::seats::{note_for, rule_for, Admission, KINDS, SEATS};

    let mut lines = Vec::new();
    for &seat in SEATS {
        for &kind in KINDS {
            let answer = match rule_for(seat, kind) {
                Admission::Stands => "stands",
                Admission::Refused => "refused",
            };
            lines.push(format!(
                "{}\t{}\t{}\t{}\t{}",
                seat.word(),
                seat.shown_as(),
                format!("{kind:?}").to_lowercase(),
                answer,
                note_for(seat, kind),
            ));
        }
    }
    lines.join("\n") + "\n"
}

/// Every word the grammar has, tagged with its role.
///
/// **This exists so that nothing outside `god-core` keeps its own copy.** Two
/// bindings and a book already describe the vocabulary, and a list written down
/// in any of them goes stale the day a word is added, silently, which has
/// happened here more than once. Anything that wants to know what the grammar
/// contains asks the grammar.
fn vocabulary() -> String {
    use god_core::vocabulary::{Kind, FUNCTIONS, GRAMMAR_WORDS, VERBS};

    let mut lines = Vec::new();
    for v in VERBS {
        lines.push(format!("verb\t{v}"));
    }
    for f in FUNCTIONS {
        let kind = match f.kind {
            Kind::Aggregate => "aggregate",
            Kind::Scalar => "scalar",
            Kind::Window => "window",
        };
        lines.push(format!("{kind}\t{}", f.name));
    }
    for w in GRAMMAR_WORDS {
        lines.push(format!("word\t{w}"));
    }
    lines.push(String::new());
    lines.join("\n")
}

fn run() -> Result<String, Failure> {
    let mut columns: Option<String> = None;
    let mut named: Vec<(String, String)> = Vec::new();
    let mut wanted: Option<String> = None;
    let mut pipeline: Option<String> = None;
    let mut needs_only = false;
    let mut names_only = false;
    let mut carried_only = false;
    let mut exactly = false;
    let mut kinds = false;
    let mut wide = false;
    let mut drawing: Option<String> = None;
    let mut reading: Option<String> = None;
    let mut text: Vec<String> = Vec::new();
    let mut language: Option<god_core::spelling::Language> = None;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => return Err(Failure::Help),
            "--version" | "-V" => return Err(Failure::Version),
            "--read-csv" => {
                if reading.is_some() {
                    return Err(Failure::Usage(
                        "`--read-csv` was given twice, and this reads one file".into(),
                    ));
                }
                reading = Some(args.next().ok_or_else(|| {
                    Failure::Usage("`--read-csv` needs the path of a CSV file".into())
                })?)
            }
            "--text" => text.push(args.next().ok_or_else(|| {
                Failure::Usage("`--text` needs the name of a column to keep as text".into())
            })?),
            "--needs" => needs_only = true,
            "--names" => names_only = true,
            "--carried" => carried_only = true,
            "--exact-text" => exactly = true,
            "--exact-kinds" => kinds = true,
            "--wide" => wide = true,
            "--draw" => {
                if drawing.is_some() {
                    return Err(Failure::Usage(
                        "`--draw` was given twice, and this takes one".into(),
                    ));
                }
                drawing = Some(args.next().ok_or_else(|| {
                    Failure::Usage(format!(
                        "`--draw` needs a way of drawing. There is: {}",
                        god_core::draw::ways().join(", ")
                    ))
                })?)
            }
            "--vocabulary" => return Err(Failure::Vocabulary),
            "--seats" => return Err(Failure::Seats),
            "--columns" => {
                let value = args.next().ok_or_else(|| {
                    Failure::Usage("`--columns` needs a list, like \"region:text,revenue:number\"".into())
                })?;
                describe(value, &mut columns, &mut named)?;
            }
            // **The command line has a limit and a table's width does not.**
            // Sixty thousand columns of eleven-letter names pass macOS's
            // megabyte of arguments, and a launcher that sent them as flags
            // failed in its own plumbing before this saw a byte. So the same
            // descriptions can come from a file, one per line: a column's name
            // cannot break a line, because the launchers write a newline in a
            // name as `%0A`.
            "--columns-from" => {
                let path = args.next().ok_or_else(|| {
                    Failure::Usage("`--columns-from` needs the path of a file of column lists".into())
                })?;
                let text = std::fs::read_to_string(&path).map_err(|e| {
                    Failure::Usage(format!("could not read the column lists in `{path}`: {e}"))
                })?;
                for line in text.split_terminator('\n') {
                    describe(line.trim_end_matches('\r').to_string(), &mut columns, &mut named)?;
                }
            }
            "--as" => {
                if wanted.is_some() {
                    return Err(Failure::Usage(
                        "`--as` was given twice, and this takes one".into(),
                    ));
                }
                wanted = Some(args.next().ok_or_else(|| {
                    Failure::Usage(format!(
                        "`--as` needs a backend. There is: {}",
                        backend::names().join(", ")
                    ))
                })?)
            }
            "--language" => {
                if language.is_some() {
                    return Err(Failure::Usage(
                        "`--language` was given twice, and this takes one".into(),
                    ));
                }
                language = Some(match args.next().as_deref() {
                    Some("r") => god_core::spelling::Language::R,
                    Some("python") => god_core::spelling::Language::Python,
                    _ => {
                        return Err(Failure::Usage(
                            "`--language` needs the language the pipeline was written in: `r` or `python`".into(),
                        ))
                    }
                })
            }
            other if other.starts_with('-') => {
                return Err(Failure::Usage(format!("`{other}` is not an option")))
            }
            other => {
                if pipeline.is_some() {
                    return Err(Failure::Usage(
                        "two pipelines were given, and this takes one".into(),
                    ));
                }
                pipeline = Some(other.to_string())
            }
        }
    }

    // **Reading a file is a question of its own, answered before any pipeline
    // is asked for.** A binding's `god_table` wants the query that turns a CSV
    // into a table, and the options that query pins live here so the two
    // bindings cannot read one file two ways.
    if let Some(path) = reading {
        if pipeline.is_some() || columns.is_some() || !named.is_empty() {
            return Err(Failure::Usage(
                "`--read-csv` reads a file and takes no pipeline or `--columns`".into(),
            ));
        }
        return Ok(format!("{}\n", backend::sql::read_csv_query(&path, &text)));
    }
    if !text.is_empty() {
        return Err(Failure::Usage(
            "`--text` says which columns of a file to keep as text, so it goes with `--read-csv`".into(),
        ));
    }

    // No pipeline on the command line means it is arriving on stdin, which is
    // how a launcher will usually call this: a heredoc or a pipe keeps the text
    // out of the shell's quoting rules entirely.
    let pipeline = match pipeline {
        Some(p) => p,
        None => {
            let mut buffer = String::new();
            std::io::stdin()
                .read_to_string(&mut buffer)
                .map_err(|e| Failure::Usage(format!("could not read the pipeline from stdin: {e}")))?;
            // **A person at a terminal who typed nothing wants the usage; a
            // launcher that sent nothing wants a refusal.** Both bindings send
            // every sentence this way, and `run("")` used to answer with the
            // whole usage text, options and shell quoting included, to a reader
            // who has never seen a shell. Anything that described a table or
            // asked what a pipeline needs is a launcher, and the parser has a
            // message for an empty pipeline.
            let launched = needs_only || columns.is_some() || !named.is_empty();
            if buffer.trim().is_empty() && !launched {
                return Err(Failure::Usage("no pipeline was given".into()));
            }
            // R writes its input with a newline after it and Python does not,
            // so a refusal at the end of a sentence put its caret one column
            // further right in R. One line ending is the writer's, not the
            // sentence's.
            if buffer.ends_with('\n') {
                buffer.pop();
                if buffer.ends_with('\r') {
                    buffer.pop();
                }
            }
            buffer
        }
    };

    // Which table does this pipeline read? A launcher has to know before it can
    // describe anything, and the alternative is for every launcher to pick the
    // first word out of the text itself — which is parsing, in a host, twice
    // over, and the two would drift the first time a pipeline could name more
    // than one table. So the grammar answers it.
    if needs_only {
        let plan = god_core::parse::parse(&pipeline)
            .map_err(|d| Failure::Refused(d.render(&pipeline)))?;
        return Ok(format!("{}\n", plan.tables().join("\n")));
    }

    let columns = columns.ok_or_else(|| {
        Failure::Usage(
            "`--columns` is required. The grammar checks a pipeline against the table it will run on, and it cannot do that without knowing the columns".into(),
        )
    })?;
    // **A table with no columns is refused by name, in the grammar's words.**
    // It reached here as an empty `--columns` and was answered with the usage
    // text, which told an R reader to write `name:type` and to quote for a
    // shell. Python's binding refused it in words of its own; now neither does,
    // and both say this.
    let no_columns = |table: &str| {
        Failure::Refused(format!(
            "god: the table `{table}` has no columns, so a pipeline has nothing to read from it. Give it a column first"
        ))
    };
    // The head table's name is asked of the pipeline only when a refusal needs it.
    let head = || -> Result<String, Failure> {
        Ok(god_core::parse::parse(&pipeline)
            .map_err(|d| Failure::Refused(d.render(&pipeline)))?
            .tables()
            .first()
            .cloned()
            .unwrap_or_default())
    };
    let (schema, narrow) = read_schema(&columns, head)?;
    if schema.names().is_empty() {
        return Err(no_columns(&head()?));
    }
    // Which columns are narrower than 64 bits, the head's first. Its name is the
    // pipeline's own, and a pipeline that does not parse is refused below.
    let mut held = vec![(head().unwrap_or_default(), narrow)];

    let mut others = Vec::new();
    for (table, list) in &named {
        let (described, narrow) = read_schema(list, || Ok(table.clone()))?;
        if described.names().is_empty() {
            return Err(no_columns(table));
        }
        others.push((table.clone(), described));
        held.push((table.clone(), narrow));
    }
    let others = god_core::check::Tables::new(others);
    // **A refusal is answered in the language it was asked in.** The binding
    // says which; the examples in the message are respelled in it, and the
    // caret line stays under the text form the binding built.
    //
    // **A refusal from the parser is respelled too.** A binding builds a
    // sentence that will not parse only on purpose, as Python's does for
    // `drop_duplicates` given columns, so that the grammar refuses it in its
    // own words; those words are the reader's to copy.
    let said = |mut d: god_core::Diagnostic| {
        if let Some(language) = language {
            d.message = god_core::respell::message(&d.message, language);
        }
        d.render(&pipeline)
    };

    if names_only {
        let names = god_core::columns_after(&pipeline, &schema, &others).map_err(|d| Failure::Refused(said(d)))?;
        return Ok(names
            .iter()
            .map(|n| n.replace('%', "%25").replace('\n', "%0A").replace('\r', "%0D") + "\n")
            .collect());
    }

    if carried_only {
        let carried = god_core::carried_through(&pipeline, &schema, &others).map_err(|d| Failure::Refused(said(d)))?;
        let plain = |n: &str| n.replace('%', "%25").replace('\t', "%09").replace('\n', "%0A").replace('\r', "%0D");
        return Ok(carried
            .iter()
            .map(|(name, from)| {
                let from: String = from.iter().map(|o| format!("\t{}\t{}", plain(&o.table), plain(&o.column))).collect();
                plain(name) + &from + "\n"
            })
            .collect());
    }

    // **The drawing answers a different question and so it takes a different
    // route.** Every other path here ends in a refusal or a query; this one ends
    // in a picture either way, because a pipeline that will not run is exactly
    // when someone wants to see how far it got. The assumptions are not repeated
    // on stderr: they are drawn, on the band that made them.
    if let Some(way) = drawing {
        if wanted.is_some() {
            return Err(Failure::Usage(
                "`--draw` and `--as` answer different questions, so this takes one or the other. `--as` writes the pipeline out in another language; `--draw` shows what it does to the table".into(),
            ));
        }
        // The refusals and notes drawn under the steps are respelled where
        // the drawing writes them, which is inside `draw_tables`.
        return god_core::respell::speaking(language, || god_core::draw_tables(&pipeline, &schema, &others, &way))
            .map_err(|d| Failure::Refused(said(d)));
    }

    // A refusal the query raises while it runs is written into the query,
    // so it is respelled as the query is written.
    let compiled = god_core::respell::speaking(language, || {
        let write = || god_core::compile_tables(&pipeline, &schema, &others, wanted.as_deref().unwrap_or("sql"));
        let write = || if exactly { backend::exact::comparing_exactly(&schema, &others, write) } else { write() };
        let write = || if kinds { backend::exact::keeping_kinds(write) } else { write() };
        backend::wide::knowing(held, wide, write)
    })
    .map_err(|d| Failure::Refused(said(d)))?;

    // An assumption is not a failure and does not stop anything, but it is never
    // silent: the grammar chose something the caller did not say, and saying so
    // is the difference between a tool that is trusted and one that is worked
    // around.
    //
    // `--wide` asks a second time about a sentence whose notes were said the first.
    for note in compiled.assumptions.iter().filter(|_| !wide) {
        eprintln!("{}", said(note.clone()));
    }

    let mut out = compiled.text;
    if !out.ends_with('\n') {
        out.push('\n');
    }
    Ok(out)
}

/// A column's name as `--columns` carries it: `%XX` stands for the byte `XX`.
/// A `%` not followed by two hex digits is kept as it is, so a name a person
/// types by hand, `growth%`, means what it says.
fn decode(name: &str) -> String {
    let bytes = name.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && bytes[i + 1].is_ascii_hexdigit()
            && bytes[i + 2].is_ascii_hexdigit()
        {
            let pair = std::str::from_utf8(&bytes[i + 1..i + 3]).expect("two ASCII digits");
            out.push(u8::from_str_radix(pair, 16).expect("two hex digits"));
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Split `products=id:number` into the table and its columns.
///
/// The `=` has to come before the first `:`, or `region:text` would read as a
/// table called `region`. A column list always has a `:` in it and a table name
/// never does, which makes the test exact rather than a guess.
fn split_named(value: &str) -> Option<(String, String)> {
    let equals = value.find('=')?;
    if let Some(colon) = value.find(':') {
        if colon < equals {
            return None;
        }
    }
    Some((value[..equals].to_string(), value[equals + 1..].to_string()))
}

/// `region:text,revenue:number` into a schema.
///
/// A type the grammar does not recognize is read as one it has no opinion about
/// rather than refused. The host knows its own type system and this list does
/// not, so refusing an unfamiliar word would refuse working pipelines over
/// columns the grammar has simply never met.
///
/// Beside the schema, each column with whether it is a whole number of fewer than
/// 64 bits. **The grammar has one kind of number, so that is no part of the
/// schema**: only the query needs it.
fn read_schema(list: &str, table: impl Fn() -> Result<String, Failure>) -> Result<(Schema, Vec<(String, bool)>), Failure> {
    let mut columns: Vec<(String, Type)> = Vec::new();
    let mut narrow: Vec<(String, bool)> = Vec::new();
    // Asked of a set, not of the list: each column was compared with every one
    // before it, which is the square of the width, 2.7 s at sixty thousand
    // columns and 13 s at twice that, measured 2026-10-28.
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    for piece in list.split(',') {
        let piece = piece.trim_matches(|c: char| c.is_ascii_whitespace());
        if piece.is_empty() {
            continue;
        }
        let (name, kind) = match piece.rsplit_once(':') {
            Some((name, kind)) => (
                name.trim_matches(|c: char| c.is_ascii_whitespace()),
                kind.trim_matches(|c: char| c.is_ascii_whitespace()),
            ),
            None => {
                return Err(Failure::Usage(format!(
                    "`{piece}` has no type. Write each column as name:type, like `revenue:number`"
                )))
            }
        };
        // **A name comes through whole, whatever it holds.** The list is built
        // from `,`, `=` and `:`, and the spaces a person types around them are
        // trimmed, so a column called `price (USD, net)` was cut at its comma
        // and one called ` revenue` lost its space: that one then passed the
        // check as `revenue` and failed in the engine, a sentence that checked
        // and did not run. The bindings write those characters, `%` and every
        // space as `%XX`, and the name is decoded after the trimming.
        let name = decode(name);
        if name.is_empty() {
            return Err(Failure::Refused(format!(
                "god: the table `{}` has a column with no name, so no sentence can name it. Give it one first",
                table()?
            )));
        }
        // One name, one column: a sentence naming `x` over a table with two
        // columns called `x` would mean whichever the engine found first.
        if !seen.insert(name.clone()) {
            return Err(Failure::Refused(format!(
                "god: the table `{}` has two columns called `{name}`, so a sentence naming `{name}` could mean either. Rename one first",
                table()?
            )));
        }
        narrow.push((name.clone(), kind.eq_ignore_ascii_case("narrow-number")));
        let kind = match kind.to_ascii_lowercase().as_str() {
            "text" | "string" | "character" | "varchar" => Type::Text,
            "number" | "narrow-number" | "numeric" | "double" | "integer" | "int" | "float" => Type::Number,
            "truth" | "boolean" | "bool" | "logical" => Type::Truth,
            "date" => Type::Date,
            // **Told apart from a plain date for one word's sake, `hour`.**
            // Everything else treats the two as one kind, and `kind` reports
            // both as "date".
            "timestamp" | "datetime" | "posixct" => Type::Timestamp,
            "empty-number" => Type::Empty(Held::Number),
            "empty-text" => Type::Empty(Held::Text),
            "empty-truth" => Type::Empty(Held::Truth),
            _ => Type::Unknown,
        };
        columns.push((name.to_string(), kind));
    }
    Ok((Schema::new(columns), narrow))
}

/// One table's description, from `--columns` or a line of `--columns-from`.
///
/// `products=id:number,name:text` describes a table by name, for a pipeline that
/// joins. Without a name it is the table at the head, which is the only one most
/// pipelines have.
///
/// Given twice is refused rather than last-one-wins: a flag this tool quietly
/// dropped would be the same defect as a clause the grammar quietly dropped, and
/// the grammar refuses those.
fn describe(
    value: String,
    columns: &mut Option<String>,
    named: &mut Vec<(String, String)>,
) -> Result<(), Failure> {
    match split_named(&value) {
        Some((table, list)) => {
            if named.iter().any(|(t, _)| *t == table) {
                return Err(Failure::Usage(format!(
                    "`--columns` described `{table}` twice, and a table takes one description"
                )));
            }
            named.push((table, list));
        }
        None => {
            if columns.is_some() {
                return Err(Failure::Usage(
                    "`--columns` described the head table twice, and it takes one description".into(),
                ));
            }
            *columns = Some(value);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A name the bindings send as `%XX` arrives whole, and a `%` a person
    /// typed by hand keeps meaning `%`.
    #[test]
    fn a_column_name_is_decoded_whole() {
        assert_eq!(decode("%20revenue"), " revenue");
        assert_eq!(decode("price%20(USD%2C%20net)"), "price (USD, net)");
        assert_eq!(decode("a%3Db%3Ac%25"), "a=b:c%");
        assert_eq!(decode("%E2%82%AC"), "€", "a byte at a time, so UTF-8 survives");
        assert_eq!(decode("growth%"), "growth%");
        assert_eq!(decode("%zz%2"), "%zz%2", "not two hex digits, so not an escape");
    }

    /// `--columns` keeps a name's own spaces, trims the ones typed around it,
    /// and refuses an empty name and a name given twice.
    #[test]
    fn a_column_list_keeps_names_and_refuses_the_two_it_cannot_use() {
        let schema = read_schema("id:number, %20revenue:number ,a%2Cb:text", || Ok("t".into())).ok().expect("a schema").0;
        assert_eq!(schema.names(), ["id", " revenue", "a,b"]);
        assert!(matches!(read_schema("x:number,x:text", || Ok("t".into())), Err(Failure::Refused(m)) if m.contains("the table `t` has two columns called `x`")));
        assert!(matches!(read_schema("id:number,:text", || Ok("t".into())), Err(Failure::Refused(m)) if m.contains("the table `t` has a column with no name")));
    }
}
