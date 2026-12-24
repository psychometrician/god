//! Whole numbers worked out in 64 bits, whatever a table keeps them in.
//!
//! **A table's own kind decided whether a sentence answered** (2026-12-24). R
//! keeps a whole number in 32 bits and pandas in 64, so `[price] * [quantity]`
//! over 50,000 and 50,000 stopped in R and answered in Python. `[stock] - 10`
//! stopped over a column a database calls unsigned, and `1000 * 60 * 60 * 24 *
//! 30` stopped everywhere, because a number written in a query is 32 bits too.
//! On Spark without ANSI nothing stopped: the product came back as
//! -1,794,967,296. This grammar has one kind of number, and a number that fits
//! in it is answered.
//!
//! **A wide query reads the narrow columns as 64 bits and leaves the rest
//! alone.** They are cast once, where the table is read, so every step after
//! works in 64 bits and no kind has to be followed through the steps. Only a
//! column the sentence works with is cast: one it hands on comes back in the
//! kind it came in.
//!
//! **Most sentences never need one, so the plain query is written first.**
//! DuckDB always stops where a number does not fit. A binding that meets that
//! asks for the wide query with `--wide` and runs it, and a query that worked is
//! the query it always was, the same in R as in Python. Spark may not stop, and
//! its answer is not worked out until somebody reads it, so there the plan is
//! asked before anything runs whether a number could pass 32 bits ([`passes`]).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use crate::check::Schema;
use crate::plan::{Arith, Expr, Plan, Step};

/// A table's name, and its columns in order, each with whether it is narrow.
pub type Held = (String, Vec<(String, bool)>);

thread_local! {
    /// The tables as they were described, and whether a wide query was asked for.
    static DESCRIBED: RefCell<(Vec<Held>, bool)> = const { RefCell::new((Vec::new(), false)) };

    /// Whether the query being written is a wide one.
    static WIDE: Cell<bool> = const { Cell::new(false) };
}

/// Run `work` knowing which columns are narrower than 64 bits, the table at the
/// head first. `asked` is whether the query must be a wide one.
pub fn knowing<T>(tables: Vec<Held>, asked: bool, work: impl FnOnce() -> T) -> T {
    let was = DESCRIBED.replace((tables, asked));
    let done = work();
    DESCRIBED.set(was);
    done
}

pub(crate) fn is_writing() -> bool {
    WIDE.get()
}

pub(crate) fn writing(wide: bool) {
    WIDE.set(wide);
}

/// Whether to write a wide query. `spark` is whether it is for Spark, whose own
/// counts are 32 bits and whose answer may be wrong rather than missing.
pub(crate) fn needed(plan: &Plan, entering: &[Schema], spark: bool) -> bool {
    DESCRIBED.with_borrow(|(tables, asked)| *asked || passes(plan, entering, tables, spark))
}

/// Every table as it was described, each column with whether the query casts it.
///
/// **None is cast for DuckDB until a wide query is asked for.** What the sentence
/// wrote is reason enough for one, and then R's query over a narrow column and
/// Python's over a wide one would be two texts.
pub(crate) fn tables(plan: &Plan, spark: bool) -> Vec<Held> {
    // A step that makes columns out of others without naming them in a value
    // hands a narrow one on under another name.
    let every = plan.steps.iter().any(|step| {
        matches!(step, Step::Rename { .. } | Step::Lengthen { .. } | Step::Widen { .. } | Step::AddRows { .. })
    });
    let mut named: Vec<String> = Vec::new();
    for e in plan.steps.iter().flat_map(values) {
        e.walk(&mut |x| {
            if let Expr::Column(n) = x {
                named.push(n.text.clone());
            }
        });
    }
    DESCRIBED.with_borrow(|(tables, asked)| {
        tables
            .iter()
            .map(|(table, columns)| {
                let cast = columns.iter().map(|(c, narrow)| (c.clone(), *narrow && (*asked || spark) && (every || named.contains(c))));
                (table.clone(), cast.collect())
            })
            .collect()
    })
}

/// The values and conditions a step holds.
fn values(step: &Step) -> Vec<&Expr> {
    match step {
        Step::Keep { condition, .. } => vec![condition],
        Step::Add { values, .. } | Step::Summarize { values, .. } | Step::FillMissing { values, .. } => {
            values.iter().map(|v| &v.value).collect()
        }
        Step::Widen { value, .. } => vec![value],
        _ => Vec::new(),
    }
}

/// The functions Spark answers in 32 bits, where DuckDB answers in 64, and the
/// most each can be. Nothing in a table holds a thousand million characters.
fn count_of(name: &str) -> Option<i128> {
    Some(match name {
        "year" => 9_999,
        "month" => 12,
        "day" => 31,
        "hour" => 23,
        "weekday" => 7,
        "days_between" => 3_700_000,
        "characters" | "unique_count" => A_COUNT,
        _ => return None,
    })
}

const A_COUNT: i128 = 1_000_000_000;

/// Whether Spark answers this in 32 bits by itself.
pub(crate) fn is_a_count(e: &Expr) -> bool {
    match e {
        Expr::Window { .. } => true,
        Expr::Call { name, .. } => count_of(name).is_some(),
        _ => false,
    }
}

/// Whether a number in the plan could pass 32 bits where the engine would work
/// it out in 32.
///
/// On Spark a narrow column counts, at the largest a narrow one can be. On
/// DuckDB it does not, because DuckDB stops and is asked again, and what is left
/// is what the sentence itself wrote: `1000 * 60 * 60 * 24 * 30`.
fn passes(plan: &Plan, entering: &[Schema], tables: &[Held], spark: bool) -> bool {
    let mut sizes = Sizes { columns: HashMap::new(), spark, passed: false };
    let narrow = |sizes: &mut Sizes, columns: &[(String, bool)]| {
        for (column, _) in columns.iter().filter(|(_, narrow)| *narrow && spark) {
            sizes.columns.insert(column.clone(), MOST);
        }
    };
    if let Some((_, columns)) = tables.first() {
        narrow(&mut sizes, columns);
    }
    for (i, step) in plan.steps.iter().enumerate() {
        let found: Vec<Option<i128>> = values(step).into_iter().map(|e| sizes.of(e)).collect();
        match step {
            Step::Add { values, .. } | Step::Summarize { values, .. } => {
                for (v, size) in values.iter().zip(found) {
                    sizes.set(&v.name.text, size);
                }
            }
            Step::FillMissing { values, .. } => {
                for (v, size) in values.iter().zip(found) {
                    let held = sizes.columns.get(&v.name.text).copied();
                    sizes.set(&v.name.text, held.zip(size).map(|(a, b)| a.max(b)));
                }
            }
            Step::Join { other, .. } | Step::AddRows { other, .. } => {
                if let Some((_, columns)) = tables.iter().find(|(name, _)| *name == other.text) {
                    narrow(&mut sizes, columns);
                }
            }
            // The columns these make come from ones already here, so each is
            // taken to be as large as the largest.
            Step::Rename { .. } | Step::Lengthen { .. } | Step::Widen { .. } => {
                let largest = sizes.columns.values().copied().chain(found.into_iter().flatten()).max();
                if let (Some(largest), Some(after)) = (largest, entering.get(i + 1)) {
                    let before = entering[i].names();
                    for name in after.names().into_iter().filter(|name| !before.contains(name)) {
                        sizes.columns.insert(name, largest);
                    }
                }
            }
            _ => {}
        }
    }
    sizes.passed
}

/// The most a 32-bit number can be.
const MOST: i128 = i32::MAX as i128;

/// How large each number held in 32 bits can be, as the plan is read.
struct Sizes {
    /// The columns held in 32 bits. One that is not here is wider, or is not a
    /// whole number, and nothing made with it can pass 32 bits.
    columns: HashMap<String, i128>,
    spark: bool,
    passed: bool,
}

impl Sizes {
    fn set(&mut self, column: &str, size: Option<i128>) {
        match size {
            Some(size) => self.columns.insert(column.to_string(), size),
            None => self.columns.remove(column),
        };
    }

    /// The size a sum or a product reaches, noted where it passes.
    fn reached(&mut self, size: i128) -> Option<i128> {
        self.passed |= size > MOST;
        (size <= MOST).then_some(size)
    }

    /// The largest of several values, where every one of them is in 32 bits.
    fn largest<'a>(&mut self, of: impl Iterator<Item = &'a Expr>) -> Option<i128> {
        let sizes: Vec<Option<i128>> = of.map(|e| self.of(e)).collect();
        sizes.into_iter().try_fold(0, |most, size| size.map(|s| most.max(s)))
    }

    /// The size of a value held in 32 bits, and nothing for any other.
    fn of(&mut self, e: &Expr) -> Option<i128> {
        match e {
            Expr::Whole { value, .. } => {
                let size = i128::from(*value).abs();
                (size <= MOST).then_some(size)
            }
            Expr::Missing { .. } => Some(0),
            Expr::Column(n) => self.columns.get(&n.text).copied(),
            Expr::Window { .. } => self.spark.then_some(A_COUNT),
            Expr::Arithmetic { op, left, right, .. } => {
                let (left, right) = (self.of(left), self.of(right));
                let (left, right) = left.zip(right)?;
                match op {
                    Arith::Add | Arith::Subtract => self.reached(left + right),
                    Arith::Multiply => self.reached(left * right),
                    _ => None,
                }
            }
            Expr::When { arms, otherwise, .. } => {
                for (test, _) in arms {
                    self.of(test);
                }
                self.largest(arms.iter().map(|(_, value)| value).chain(otherwise.as_deref()))
            }
            Expr::Lookup { subject, pairs, otherwise, .. } => {
                self.of(subject);
                self.largest(pairs.iter().map(|(_, to)| to).chain([&**otherwise]))
            }
            Expr::AcrossRow { agg, parts, .. } if matches!(agg.as_str(), "largest" | "smallest") => {
                self.largest(parts.iter())
            }
            Expr::AcrossRow { agg, parts, span, .. } => self.of(&super::across_the_row(agg, parts, *span)),
            Expr::Rolling { agg, args, .. } => {
                let size = self.largest(args.iter());
                size.filter(|_| matches!(agg.as_str(), "largest" | "smallest"))
            }
            Expr::Call { name, args, .. } => {
                let first = args.first().and_then(|e| self.of(e));
                let rest: Vec<Option<i128>> = args.iter().skip(1).map(|e| self.of(e)).collect();
                match name.as_str() {
                    "first" | "last" | "smallest" | "largest" | "previous" | "following" | "latest" => first,
                    "first_present" => rest.into_iter().fold(first, |most, size| most.zip(size).map(|(a, b)| a.max(b))),
                    // The smallest 32-bit number has no positive twin in 32 bits.
                    "absolute" => first.and_then(|size| self.reached(if size == MOST { size + 1 } else { size })),
                    // Written `((a % b) + b) % b`.
                    "remainder" => {
                        let by = first.and(rest.first().copied().flatten())?;
                        self.reached(by * 2)
                    }
                    _ => count_of(name).filter(|_| self.spark),
                }
            }
            // A truth, or a text. What is worked out inside it still counts.
            Expr::Compare { left, right, .. }
            | Expr::Logic { left, right, .. }
            | Expr::TextTest { left, value: right, .. } => {
                self.of(left);
                self.of(right);
                None
            }
            Expr::Not { inner, .. } | Expr::IsMissing { inner, .. } => {
                self.of(inner);
                None
            }
            Expr::In { left, set, .. } => {
                self.of(left);
                self.largest(set.iter());
                None
            }
            _ => None,
        }
    }
}
