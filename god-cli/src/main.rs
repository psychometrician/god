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

use std::io::Write;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let answer = god_engine::answer(&args, god_engine::stdin);
    eprint!("{}", answer.err);
    print!("{}", answer.out);
    // What a reader of a closed pipe misses is theirs to miss.
    let _ = std::io::stdout().flush();
    ExitCode::from(answer.status)
}
