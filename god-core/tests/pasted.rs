//! The line a refusal gives back, pasted and run.
//!
//! **A line that answers another question is worse than no line**, because nothing says
//! that it does. `lag([price], 2)` was told `previous([price])`, which runs, and looks back
//! one row (2026-12-26). So every case here is followed as a reader would follow it: the
//! refusal's own line is put where the reader's words were, run, and its rows are held to
//! the rows that SQL, written by hand, gives for what the reader asked.
//!
//! The table has a hole in each of two columns, because that is where two libraries that
//! agree on every number still differ.

use duckdb::Connection;
use god_core::check::Tables;
use god_core::diagnostic::Diagnostic;
use god_core::respell::{speaking, spoken};
use god_core::spelling::Language;
use god_core::{compile_tables, Schema, Type};

fn orders() -> Connection {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE TABLE orders (id DOUBLE, customer VARCHAR, shop VARCHAR, day DATE, price DOUBLE, list DOUBLE, code VARCHAR);
         INSERT INTO orders VALUES
             (1, 'Ana', 'a', '2026-01-30', 10, 12, 'AB-10'),
             (2, 'Ben', 'a', '2026-02-02', 40, 45, 'CD-20'),
             (3, 'Ana', 'b', '2026-02-08', NULL, 22, 'EF-30'),
             (4, 'Ana', 'a', '2026-02-19', 50, 55, 'GH-40'),
             (5, 'Ben', 'b', '2026-03-11', 30, NULL, 'IJ-50'),
             (6, 'Cem', 'a', '2026-03-12', 60, 70, 'KL-60');
         CREATE TABLE vip (customer VARCHAR);
         INSERT INTO vip VALUES ('Ana');",
    )
    .expect("the fixture table");
    conn
}

/// Dates and times, with a hole in two of them.
fn trips(conn: &Connection) -> Schema {
    conn.execute_batch(
        "CREATE TABLE trips (id DOUBLE, n DOUBLE, day DATE, due DATE, began TIMESTAMP, until TIMESTAMP);
         INSERT INTO trips VALUES
             (1, 2, '2026-01-30', '2026-02-07', '2026-01-30 23:10:00', '2026-02-02 01:05:00'),
             (2, 5, '2026-02-27', '2026-03-01', '2026-02-27 06:00:00', '2026-02-27 18:00:00'),
             (3, 0, '2026-05-05', NULL, NULL, '2026-05-06 00:00:00');",
    )
    .expect("the table of trips");
    Schema::new([
        ("id", Type::Number),
        ("n", Type::Number),
        ("day", Type::Date),
        ("due", Type::Date),
        ("began", Type::Timestamp),
        ("until", Type::Timestamp),
    ])
}

fn schema() -> Schema {
    Schema::new([
        ("id", Type::Number),
        ("customer", Type::Text),
        ("shop", Type::Text),
        ("day", Type::Date),
        ("price", Type::Number),
        ("list", Type::Number),
        ("code", Type::Text),
    ])
}

/// The second table, for `matching`.
fn others() -> Tables {
    Tables::new([("vip", Schema::new([("customer", Type::Text)]))])
}

fn answers(sentence: &str) -> Result<String, Diagnostic> {
    compile_tables(sentence, &schema(), &others(), "sql").map(|compiled| compiled.text)
}

fn refusal(sentence: &str) -> String {
    match answers(sentence) {
        Ok(_) => panic!("this was accepted, and should not have been:\n{sentence}"),
        Err(d) => d.message,
    }
}

/// The line a message gives: what stands in backticks after its first colon, because a
/// sentence can follow it, or after "is written". Where that is a part of a step, and the whole
/// steps come after it, those.
fn line(message: &str) -> String {
    let quoted = |start: usize| message[start..start + message[start..].find('`').expect("the line's end")].to_string();
    let after = [": `", " is written `"].iter().find_map(|mark| message.find(mark).map(|at| at + mark.len()));
    let first = quoted(after.unwrap_or_else(|| panic!("no line in: {message}")));
    match message.find(": `then ") {
        Some(steps) if !first.starts_with("then ") => quoted(steps + 3),
        _ => first,
    }
}

/// A query's rows as text, the columns in the order asked for.
fn rows(conn: &Connection, query: &str) -> Vec<String> {
    let mut stmt = conn.prepare(query).unwrap_or_else(|e| panic!("{e}\n{query}"));
    let mut found = stmt.query([]).unwrap_or_else(|e| panic!("{e}\n{query}"));
    let mut out = Vec::new();
    while let Some(row) = found.next().unwrap_or_else(|e| panic!("{e}\n{query}")) {
        out.push(row.get::<_, Option<String>>(0).expect("text").unwrap_or_else(|| "missing".to_string()));
    }
    out
}

/// The reader's sentence with the line in its place: a line of whole steps takes the
/// place of the last step, and any other line that of `called`.
fn mended(sentence: &str, called: &str, line: &str) -> String {
    match line.strip_prefix("then ") {
        Some(steps) => format!("{} then {steps}", &sentence[..sentence.rfind(" then ").expect("a step")]),
        None => sentence.replacen(called, line, 1),
    }
}

/// `called`, refused, and its line put in its place: the column `x` it makes, held to `sql`.
fn followed(conn: &Connection, sentence: &str, called: &str, sql: &str) {
    let message = refusal(sentence);
    let mended = mended(sentence, called, &line(&message));
    let query = answers(&mended).unwrap_or_else(|d| panic!("{sentence}\n  {message}\n  became {mended}\n  {}", d.message));
    // Rounded, because two ways to add the same numbers end in different last digits.
    let shown = "CASE WHEN try_cast(x::VARCHAR AS DOUBLE) IS NULL THEN x::VARCHAR ELSE round(x::VARCHAR::DOUBLE, 9)::VARCHAR END";
    let ours = rows(conn, &format!("SELECT {shown} FROM ({query})"));
    let theirs = rows(conn, &format!("SELECT {shown} FROM ({sql})"));
    assert_eq!(ours, theirs, "{sentence}\n  {message}\n  became {mended}");
}

/// **A call keeps every argument the reader gave it.**
#[test]
fn another_librarys_call_keeps_its_arguments() {
    let conn = orders();
    let along = "OVER (ORDER BY id)";
    for (called, sql) in [
        ("lag([price], 2)", format!("lag(price, 2) {along}")),
        ("lag([price], default = 0)", format!("lag(price, 1, 0) {along}")),
        ("lag([price], n = 2, default = 0)", format!("lag(price, 2, 0) {along}")),
        ("lag([price], 2, 0)", format!("lag(price, 2, 0) {along}")),
        ("lead([price], 2)", format!("lead(price, 2) {along}")),
        ("lead([price], default = 0)", format!("lead(price, 1, 0) {along}")),
        ("lead([price], 2, 0)", format!("lead(price, 2, 0) {along}")),
        ("shift([price], -1)", format!("lead(price) {along}")),
        ("diff([price], 2)", format!("price - lag(price, 2) {along}")),
        ("diff([price], lag = 2)", format!("price - lag(price, 2) {along}")),
        ("pct_change([price], 2)", format!("price / lag(price, 2) {along} - 1")),
        // A running answer is missing where its own row is.
        ("cummean([price])", format!("CASE WHEN price IS NOT NULL THEN avg(price) {along} END")),
        ("str_sub([code], 4, 5)", "substr(code, 4, 2)".to_string()),
        ("str_sub([code], end = 2)", "substr(code, 1, 2)".to_string()),
        ("str_sub([code], -2)", "right(code, 2)".to_string()),
        ("str_sub([code], -2, -1)", "right(code, 2)".to_string()),
        ("substr([code], 4, 1)", "substr(code, 4, 1)".to_string()),
        // Julia's names for the last place, for a value held between two, and for one end of a text.
        ("SubString([code], 4, 5)", "substr(code, 4, 2)".to_string()),
        ("clamp([price], 20, 40)", "CASE WHEN price IS NOT NULL THEN least(greatest(price, 20), 40) END".to_string()),
        ("lstrip([code])", "trim(code)".to_string()),
        ("first([code], 2)", "left(code, 2)".to_string()),
        ("last([code], 2)", "right(code, 2)".to_string()),
        // R's `strsplit(code, "-")[[1]][2]`, which the binding hands over with the piece in it.
        (r#"strsplit([code], "-", 2)"#, "split_part(code, '-', 2)".to_string()),
        ("pmax([price], 20)", "CASE WHEN price IS NOT NULL THEN greatest(price, 20) END".to_string()),
        ("pmax(20, [price])", "CASE WHEN price IS NOT NULL THEN greatest(price, 20) END".to_string()),
        ("pmin([price], 35)", "CASE WHEN price IS NOT NULL THEN least(price, 35) END".to_string()),
        ("pmax([price], 20, na.rm = yes)", "greatest(price, 20)".to_string()),
        ("greatest([price], 20)", "greatest(price, 20)".to_string()),
        ("least([price], 35)", "least(price, 35)".to_string()),
        ("greatest([price], [list])", "greatest(price, list)".to_string()),
        ("pmin([price] * 2, [list])", "CASE WHEN price IS NOT NULL AND list IS NOT NULL THEN least(price * 2, list) END".to_string()),
        ("clip([price], 20, 45)", "CASE WHEN price IS NOT NULL THEN least(greatest(price, 20), 45) END".to_string()),
        ("round([price] / 7, 1)", "round(price / 7, 1)".to_string()),
        ("round([price] / 7, digits = 1)", "round(price / 7, 1)".to_string()),
        ("trunc(([price] - 35) / 7)", "trunc((price - 35) / 7) + 0".to_string()),
        ("sign([price] - 40)", "sign(price - 40)".to_string()),
        ("na_if([price], 10)", "nullif(price, 10)".to_string()),
        ("nvl([price], [list])", "coalesce(price, list)".to_string()),
        ("coalesce([price], [list], 0)", "coalesce(price, list, 0)".to_string()),
        (r#"if_else([price] > 35, "big", "small", missing = "none")"#, "CASE WHEN price IS NULL THEN 'none' WHEN price > 35 THEN 'big' ELSE 'small' END".to_string()),
        (r#"cut([price], c(0, 20, 50), labels = c("low", "high"))"#, "CASE WHEN price > 50 THEN NULL WHEN price > 20 THEN 'high' WHEN price > 0 THEN 'low' END".to_string()),
        ("cut([price], c(0, 20, 50))", "CASE WHEN price > 50 THEN NULL WHEN price > 20 THEN '(20,50]' WHEN price > 0 THEN '(0,20]' END".to_string()),
        (r#"paste([customer], [shop])"#, "customer || ' ' || shop".to_string()),
        (r#"paste([customer], [shop], sep = "-")"#, "customer || '-' || shop".to_string()),
        (r#"paste0([customer], [shop])"#, "customer || shop".to_string()),
        (r#"paste0([customer], [id])"#, "customer || id::INTEGER".to_string()),
        (r#"gsub("-", "", [code])"#, "replace(code, '-', '')".to_string()),
        (r#"str_split_i([code], "-", 2)"#, "split_part(code, '-', 2)".to_string()),
        (r#"difftime([day], to_date("2026-01-01"), units = "days")"#, "day - DATE '2026-01-01'".to_string()),
        (r#"datediff([day], to_date("2026-01-01"))"#, "day - DATE '2026-01-01'".to_string()),
        (r#"datediff("day", to_date("2026-01-01"), [day])"#, "day - DATE '2026-01-01'".to_string()),
        ("date_add([day], 30)", "day + 30".to_string()),
        ("date_sub([day], 30)", "day - 30".to_string()),
        ("[day] + days(30)", "day + 30".to_string()),
        ("[day] - weeks(2)", "day - 14".to_string()),
        (r#"floor_date([day], "month")"#, "date_trunc('month', day)::DATE".to_string()),
        (r#"date_trunc("week", [day])"#, "date_trunc('week', day)::DATE".to_string()),
        (r#"format([day], "%Y-%m")"#, "strftime(day, '%Y-%m')".to_string()),
        (r#"format([day], "%m")"#, "month(day)".to_string()),
        // A name is a `look_up` of the number, since 2026-12-27.
        (r#"format([day], "%A")"#, "strftime(day, '%A')".to_string()),
        (r#"format([day], "%a")"#, "strftime(day, '%a')".to_string()),
        (r#"format([day], "%B")"#, "strftime(day, '%B')".to_string()),
        ("weekdays([day])", "dayname(day)".to_string()),
        ("months([day])", "monthname(day)".to_string()),
        (".dt.day_name([day])", "dayname(day)".to_string()),
        (".dt.month_name([day])", "monthname(day)".to_string()),
        (r#"extract("year", [day])"#, "year(day)".to_string()),
        (r#"date_part("quarter", [day])"#, "quarter(day)".to_string()),
        // A name given inside a sum, which is written another way there than alone.
        ("round(mean([price], na.rm = yes) * 100, 1)", "round(avg(price) OVER () * 100, 1)".to_string()),
        ("round(100 * mean([price], na.rm = yes) / 7)", "round(100 * avg(price) OVER () / 7)".to_string()),
        ("scale([price])", "(price - avg(price) OVER ()) / stddev_samp(price) OVER ()".to_string()),
        ("seq_along([price])", format!("row_number() {along}")),
        (".cumcount([price])", format!("row_number() {along} - 1")),
        (r#"str_remove_all([code], "-")"#, "replace(code, '-', '')".to_string()),
        (r#"recode([customer], "Ana", "A", "Ben", "B")"#, "CASE customer WHEN 'Ana' THEN 'A' WHEN 'Ben' THEN 'B' ELSE customer END".to_string()),
        (r#"recode([customer], "Ana", "A", .default = "other")"#, "CASE customer WHEN 'Ana' THEN 'A' ELSE 'other' END".to_string()),
        (r#"case_match([customer], "Ana", "A")"#, "CASE customer WHEN 'Ana' THEN 'A' END".to_string()),
        // The signs, and the choice among a column's values, spelled as methods.
        (".add([price], 2)", "price + 2".to_string()),
        (".sub([price], [list])", "price - list".to_string()),
        (".div([price] + 1, 4)", "(price + 1) / 4".to_string()),
        (".floordiv([price], 7)", "floor(price / 7)".to_string()),
        (".gt([price], 35)", "price > 35".to_string()),
        (".where([price], [price] > 20)", "CASE WHEN price > 20 THEN price END".to_string()),
        (".where([price], [price] > 20, 0)", "CASE WHEN price > 20 THEN price ELSE 0 END".to_string()),
        (".mask([price], [price] > 20)", "CASE WHEN price <= 20 THEN price END".to_string()),
        (r#".between([price], 30, 50, inclusive = "both")"#, "price BETWEEN 30 AND 50".to_string()),
        (r#".is_between([price], 30, 50, closed = "none")"#, "price > 30 AND price < 50".to_string()),
        (".is_nan([price])", "price IS NULL".to_string()),
        (".notna([price])", "price IS NOT NULL".to_string()),
        // The grammar's own words, asked of the column.
        (".year([day])", "year(day)".to_string()),
        (r#".days_between([day], to_date("2026-03-20"))"#, "DATE '2026-03-20' - day".to_string()),
        (".characters([code])", "length(code)".to_string()),
        (r#".contains([code], "A")"#, "contains(code, 'A')".to_string()),
        (".startswith([code], first_characters([customer], 1))", "starts_with(code, left(customer, 1))".to_string()),
        (r#".isin([price], 10, 40)"#, "price IN (10, 40)".to_string()),
        (".row_number([price])", format!("row_number() {along}")),
        (".mask([price], [price] > 20, 0)", "CASE WHEN price > 20 THEN 0 ELSE price END".to_string()),
        ("rolling_mean([list], 2)", "CASE WHEN count(list) OVER two = 2 THEN avg(list) OVER two END".to_string()),
        (".mean(.rolling([list], window = 2))", "CASE WHEN count(list) OVER two = 2 THEN avg(list) OVER two END".to_string()),
        ("duplicated([customer])", "row_number() OVER (PARTITION BY customer ORDER BY id) > 1".to_string()),
        ("not duplicated([customer])", "row_number() OVER (PARTITION BY customer ORDER BY id) = 1".to_string()),
        (r#".duplicated([customer], keep = "last")"#, "row_number() OVER (PARTITION BY customer ORDER BY id DESC) > 1".to_string()),
        (".is_duplicated([customer])", "count(*) OVER (PARTITION BY customer) > 1".to_string()),
    ] {
        let two = "WINDOW two AS (ORDER BY id ROWS 1 PRECEDING)";
        followed(&conn, &format!("orders then sort [id] then add [x] as {called}"), called, &format!("SELECT {sql} AS x FROM orders {two} ORDER BY id"));
    }
}

/// **The words that dplyr, stringr, lubridate, pandas and polars have and the grammar has not**
/// (2026-12-27), each said with the words it has. They were told the list of every function.
#[test]
fn a_word_of_another_library_is_said_in_the_grammars_own() {
    let conn = orders();
    let along = "OVER (ORDER BY id)";
    let held = "OVER (PARTITION BY price IS NULL ORDER BY price)";
    for (called, sql) in [
        ("replace_na([price], 0)", "coalesce(price, 0)".to_string()),
        (".combine_first([price], [list])", "coalesce(price, list)".to_string()),
        ("mday([day])", "day(day)".to_string()),
        ("near([price], 40)", "abs(price - 40) < 0.000000015".to_string()),
        ("casefold([customer], upper = yes)", "upper(customer)".to_string()),
        ("percent_rank([price])", format!("CASE WHEN price IS NOT NULL THEN percent_rank() {held} END")),
        ("cume_dist([price])", format!("CASE WHEN price IS NOT NULL THEN cume_dist() {held} END")),
        ("ntile([price], 2)", format!("CASE WHEN price IS NOT NULL THEN ntile(2) {held} END")),
        ("ntile([price], 4)", format!("CASE WHEN price IS NOT NULL THEN ntile(4) {held} END")),
        // One row that says yes is enough, and a row with no answer counts as a no.
        ("cumany([price] > 35)", format!("max(CASE WHEN price > 35 THEN 1 ELSE 0 END) {along} = 1")),
        ("cumall([price] < 45)", format!("min(CASE WHEN price < 45 THEN 1 ELSE 0 END) {along} = 1")),
        ("consecutive_id([customer])", "CASE id WHEN 1 THEN 1 WHEN 2 THEN 2 WHEN 3 THEN 3 WHEN 4 THEN 3 WHEN 5 THEN 4 ELSE 5 END".to_string()),
        (r#"str_extract([code], "\d+")"#, "regexp_extract(code, '[0-9]+')".to_string()),
        (r#"str_remove([code], "^AB-")"#, "CASE WHEN starts_with(code, 'AB-') THEN substr(code, 4) ELSE code END".to_string()),
        (r#"gsub("[^0-9]", "", [code])"#, "regexp_replace(code, '[^0-9]', '', 'g')".to_string()),
        (r#"str_squish(join_text(" ", [customer], "  ", [shop]))"#, "customer || ' ' || shop".to_string()),
        (r#"str_pad([id], 3, pad = "0")"#, "lpad(id::INTEGER::VARCHAR, 3, '0')".to_string()),
        (r#"str_pad([customer], 8, "right")"#, "rpad(customer, 8, ' ')".to_string()),
        (".str.zfill([shop], 4)", "lpad(shop, 4, '0')".to_string()),
        (r#"sprintf("%s-%03d", [customer], [id])"#, "customer || '-' || lpad(id::INTEGER::VARCHAR, 3, '0')".to_string()),
        (r#"formatC([id], width = 3, flag = "0")"#, "lpad(id::INTEGER::VARCHAR, 3, '0')".to_string()),
        (r#"format([day], "%d/%m/%Y")"#, "strftime(day, '%d/%m/%Y')".to_string()),
        (r#"format([day], "dd.MM.yyyy")"#, "strftime(day, '%d.%m.%Y')".to_string()),
        ("str_to_sentence([code])", "upper(left(code, 1)) || lower(substr(code, 2))".to_string()),
        ("uppercasefirst([shop])", "upper(shop)".to_string()),
        (r#"str_count([customer], "n")"#, "length(customer) - length(replace(customer, 'n', ''))".to_string()),
        (r#"str_count([code], "-1")"#, "CASE WHEN contains(code, '-1') THEN 1 ELSE 0 END".to_string()),
        ("yday([day])", "dayofyear(day)".to_string()),
        ("semester([day])", "CASE WHEN month(day) <= 6 THEN 1 ELSE 2 END".to_string()),
        ("make_date(year([day]), month([day]), 1)", "date_trunc('month', day)::DATE".to_string()),
        ("log1p([price])", "ln(1 + price)".to_string()),
        ("prop.table([price])", "price / sum(price) OVER ()".to_string()),
        ("xor([price] > 35, [list] > 50)", "(price > 35) != (list > 50)".to_string()),
        (r#"switch([customer], Ana = "A", Ben = "B", "other")"#, "CASE customer WHEN 'Ana' THEN 'A' WHEN 'Ben' THEN 'B' ELSE 'other' END".to_string()),
        (r#"factor([customer], levels = c("Ben", "Ana"))"#, "CASE customer WHEN 'Ben' THEN 1 WHEN 'Ana' THEN 2 END".to_string()),
        ("ave([price], [customer])", "avg(price) OVER (PARTITION BY customer)".to_string()),
        // pandas' and polars' methods behind `.str`, `.dt` and `.list`.
        (".str.get([code], 0)", "left(code, 1)".to_string()),
        (".str.slice([code], 0, 2)", "left(code, 2)".to_string()),
        (".str.slice([code], 3)", "substr(code, 4)".to_string()),
        (".str.slice([code], -2)", "right(code, 2)".to_string()),
        (r#".str.get(.str.split([code], "-"), 1)"#, "split_part(code, '-', 2)".to_string()),
        (r#".list.last(.str.split([code], "-"))"#, "split_part(code, '-', 2)".to_string()),
        (r#".str.replace([code], "-", "", regex = no)"#, "replace(code, '-', '')".to_string()),
        (r#".str.removeprefix([code], "AB-")"#, "CASE WHEN starts_with(code, 'AB-') THEN substr(code, 4) ELSE code END".to_string()),
        (r#".str.cat([customer], [shop], sep = "-")"#, "customer || '-' || shop".to_string()),
        (".str.len([customer])", "length(customer)".to_string()),
        (".dt.year([day])", "year(day)".to_string()),
        // The note says that the grammar's Monday is 1, where pandas counts it as 0.
        (".dt.dayofweek([day])", "isodow(day)".to_string()),
        (r#".dt.strftime([day], "%Y-%m")"#, "strftime(day, '%Y-%m')".to_string()),
        (r#".dt.days(to_date("2026-03-20") - [day])"#, "DATE '2026-03-20' - day".to_string()),
        (r#".transform(.groupby([price], "customer"), "mean")"#, "avg(price) OVER (PARTITION BY customer)".to_string()),
        (".shift(.groupby([price], [customer]), 1)", "lag(price) OVER (PARTITION BY customer ORDER BY id)".to_string()),
        (r#".over(.sum([price]), "customer")"#, "sum(price) OVER (PARTITION BY customer)".to_string()),
        (".sum(.expanding([list]))", format!("CASE WHEN list IS NOT NULL THEN sum(list) {along} END")),
        // R's `sapply(price, function(x) round(x / 7, 1))`, which the binding hands on with what it makes.
        ("sapply([price], round([price] / 7, 1))", "round(price / 7, 1)".to_string()),
        // pandas' `.transform(lambda s: s - s.mean())` and `.agg(lambda s: s.max() - s.min())`, handed on in the same way.
        (".transform([price], [price] - .mean([price]))", "price - avg(price) OVER ()".to_string()),
        (".transform([price], [price] / .sum([price]))", "price / sum(price) OVER ()".to_string()),
        (".agg([price], .max([price]) - .min([price]))", "max(price) OVER () - min(price) OVER ()".to_string()),
        (".pipe([price], np.sqrt([price]))", "sqrt(price)".to_string()),
        ("cumcount()", "row_number() OVER (ORDER BY id) - 1".to_string()),
        ("rescale([price])", "(price - min(price) OVER ()) / (max(price) OVER () - min(price) OVER ())".to_string()),
        (r#"glue([customer], " paid ", [price])"#, "customer || ' paid ' || price::INT::VARCHAR".to_string()),
        (".multiply([price], 2)", "price * 2".to_string()),
        (".divide([price], [list])", "price / nullif(list, 0)".to_string()),
    ] {
        followed(&conn, &format!("orders then sort [id] then add [x] as {called}"), called, &format!("SELECT {sql} AS x FROM orders ORDER BY id"));
    }
    // The ones that say what they leave out, and the ones whose pattern no word reads.
    for (called, says) in [
        ("cumany([price] > 35)", "running_total(when([price] > 35, 1, otherwise 0)) > 0"),
        ("sapply([price], [mine])", "`sapply` runs a function on each value, and god runs none"),
        (r#".str.replace([code], "[A-Z]+", "", regex = yes)"#, r#"`replace_text([code], "...", "")`. `replace_text` takes plain text, not a pattern"#),
        (r#"format([day], "%d %B %Y")"#, r#"The grammar has no names of months, and writes the day as "2026-12-05""#),
        (".str.isdigit([code])", "no word here asks whether a text is a number, and `to_number` stops at the first one that is not"),
        (".dt.isocalendar([day])", "For a date the grammar has: year, month, day"),
    ] {
        let message = refusal(&format!("orders then sort [id] then add [x] as {called}"));
        assert!(message.contains(says), "{called}: {message}");
    }
    assert!(!refusal("orders then add [x] as .str.isdigit([code])").contains("standard_deviation"), "a method of a text is told every function");
}

/// **A conversion stands inside the call that needs it** (2026-12-27). `mutate(len = nchar(id))` over a number was told
/// `add(len = to_text(id))`, whole, and the count was gone.
#[test]
fn a_conversion_stands_inside_the_call() {
    for (kind, value, whole) in [
        (Type::Number, "nchar([id])", "characters(to_text([id]))"),
        (Type::Number, "toupper(trimws([id]))", "upper(trim(to_text([id])))"),
        (Type::Number, "mean(nchar([id])) + 1", "average(characters(to_text([id]))) + 1"),
        (Type::Number, r#"gsub("a", "b", [id])"#, r#"replace_text(to_text([id]), "a", "b")"#),
        (Type::Text, "mean(log([id]))", "average(log(to_number([id])))"),
        (Type::Text, "mean(round([id], 1))", "average(round_to(to_number([id]), 1))"),
        (Type::Text, "sum([id] * 2)", "total(to_number([id]) * 2)"),
        (Type::Text, "sum(between([id], 1, 9))", "total(to_number(between(to_number([id]), 1, 9)))"),
        (Type::Text, "max([id]) - min([id])", "largest(to_number([id])) - smallest(to_number([id]))"),
        (Type::Text, "trunc([id])", "when([id] < 0, round_above([id]), otherwise round_below([id]))"),
        (Type::Text, "ifelse([id] > 5, 1, 2)", "when([id] > 5, 1, otherwise 2)"),
    ] {
        let table = Schema::new([("id", kind)]);
        for verb in ["add", "mutate"] {
            let sentence = format!("t then {verb} [x] as {value}");
            let message = compile_tables(&sentence, &table, &others(), "sql").map(|compiled| compiled.text).expect_err(&sentence).message;
            let told = message.rsplit_once("The whole of it: `").map(|(_, line)| line.trim_end_matches('`').trim_start_matches("then ").to_string());
            let expected = format!("add [x] as {}", if whole.starts_with("when") { whole.replace("[id]", "to_number([id])") } else { whole.to_string() });
            assert_eq!(told.as_deref(), Some(expected.as_str()), "{sentence}\n  {message}");
            compile_tables(&format!("t then {expected}"), &table, &others(), "sql").unwrap_or_else(|d| panic!("{expected}\n  {}", d.message));
        }
    }
    // Arithmetic over a column of text, which a file often gives.
    let table = Schema::new([("id", Type::Text), ("n", Type::Number)]);
    let said = |sentence: &str| compile_tables(sentence, &table, &others(), "sql").map(|compiled| compiled.text).expect_err(sentence).message;
    assert_eq!(said("t then add [x] as [id] * 2"), "`*` works on numbers, and this is text. Convert it first: `to_number([id])`");
    assert_eq!(said(r#"t then add [x] as "3" + [n]"#), "`+` works on numbers, and this is text. Convert it first: `3`");
    assert_eq!(said(r#"t then add [x] as "no " + [n]"#), r#"`+` works on numbers, and this is text. To put text together: `join_text("no ", to_text([n]))`"#);
    assert_eq!(
        said("t then add [x] as [id] + [n]"),
        "`+` works on numbers, and this is text. Convert it first: `to_number([id])`. To put text together: `join_text([id], to_text([n]))`"
    );
    assert!(said("t then sort [n] then add [x] as running_total([id])").ends_with("Convert it first: `to_number([id])`"));
    assert!(said("t then add [x] as remainder([id], 2)").ends_with("Convert it first: `to_number([id])`"));
    assert!(said(r#"t then add [x] as look_up([id], 1, "North", 2, "South", otherwise [id])"#).ends_with(r#": `look_up([id], "1", "North", "2", "South", otherwise [id])`"#));
    assert!(said(r#"t then add [x] as look_up([n], "1", "North", otherwise "South")"#).ends_with(r#": `look_up([n], 1, "North", otherwise "South")`"#));
    let whole = said("t then keep where trunc([id]) > 3");
    assert!(!whole.contains("`("), "brackets around a part that stands alone in its place: {whole}");
    assert_eq!(whole.matches("The whole of it").count(), 1, "{whole}");
    let both = said("t then add [x] as [id] - [id]");
    assert!(both.ends_with("The whole of it: `then add [x] as to_number([id]) - to_number([id])`"), "{both}");
    let dated = compile_tables("t then mutate [x] as mean(log([day]))", &Schema::new([("day", Type::Date)]), &others(), "sql");
    assert!(!dated.map(|compiled| compiled.text).expect_err("a date").message.contains("The whole of it"), "one of a date's three parts is chosen for the reader");
}

/// **The number of a week**, held to DuckDB's own answer on every day of 32 years (2026-12-27): the first days of January can be in the
/// last week of the year before, and the last of December in the first of the next.
#[test]
fn a_weeks_number_is_right_on_every_day() {
    let conn = orders();
    conn.execute_batch("CREATE TABLE days AS SELECT unnest(generate_series(DATE '2000-01-01', DATE '2031-12-31', INTERVAL 1 DAY))::DATE AS day")
        .expect("the days");
    let days = Schema::new([("day", Type::Date)]);
    let asked = |sentence: &str| compile_tables(sentence, &days, &others(), "sql").map(|compiled| compiled.text);
    let sunday = "(dayofyear(day + (3 - dayofweek(day))::INT) - 1) // 7 + 1";
    for (called, sql) in [
        ("isoweek([day])", "weekofyear(day)"),
        ("week([day])", "weekofyear(day)"),
        (".dt.isoweek([day])", "weekofyear(day)"),
        ("isoyear([day])", "isoyear(day)"),
        ("epiweek([day])", sunday),
        (r#"format([day], "%V")"#, "strftime(day, '%V')::INT"),
        (r#"format([day], "%U")"#, "strftime(day, '%U')::INT"),
        (r#"format([day], "%W")"#, "strftime(day, '%W')::INT"),
        ("weekdays([day])", "dayname(day)"),
        ("months([day])", "monthname(day)"),
    ] {
        let sentence = format!("days then add [x] as {called}");
        let message = asked(&sentence).expect_err(&sentence).message;
        let mended = mended(&sentence, called, &line(&message));
        let query = asked(&mended).unwrap_or_else(|d| panic!("{sentence}\n  {message}\n  became {mended}\n  {}", d.message));
        let number = "CASE WHEN try_cast(x::VARCHAR AS DOUBLE) IS NULL THEN x::VARCHAR ELSE (x::VARCHAR::DOUBLE)::INT::VARCHAR END";
        let apart = rows(&conn, &format!("SELECT day::VARCHAR || ' ' || {number} || ' ' || ({sql})::VARCHAR FROM ({query}) WHERE {number} IS DISTINCT FROM ({sql})::VARCHAR"));
        assert!(apart.is_empty(), "{called}: {} days differ, as {:?}\n  {mended}", apart.len(), apart.first());
        assert_eq!(rows(&conn, &format!("SELECT count(*)::VARCHAR FROM ({query})")), ["11688"], "{called}");
    }
}

/// The same for a word that answers for many rows, and for two that take several steps.
#[test]
fn another_librarys_summary_keeps_its_arguments() {
    let conn = orders();
    for (called, sql) in [
        ("count([price])", "count(price)"),
        ("count([price] > 35)", "count(price > 35)"),
        ("n_distinct([customer], [shop])", "count(DISTINCT customer || shop)"),
        ("n_distinct([customer])", "count(DISTINCT customer)"),
        ("mean([price], na.rm = yes)", "avg(price)"),
        ("round(mean([price], na.rm = yes), 1)", "round(avg(price), 1)"),
        ("sum([price] > 35)", "count(*) FILTER (price > 35)"),
        ("mean([price] > 35)", "avg((price > 35)::INTEGER)"),
        ("any([price] > 55)", "bool_or(price > 55)"),
        ("all([price] > 20)", "bool_and(coalesce(price > 20, false))"),
        ("weighted.mean([price], [id])", "sum(price * id) / sum(id) FILTER (price IS NOT NULL)"),
        ("quantile([price], 0.25)", "quantile_cont(price, 0.25)"),
        ("quantile([price], probs = 0.25)", "quantile_cont(price, 0.25)"),
        (r#"paste([customer], collapse = ", ")"#, "string_agg(customer, ', ' ORDER BY id)"),
        (r#"toString([customer])"#, "string_agg(customer, ', ' ORDER BY id)"),
        (r#"str_flatten([customer], "/")"#, "string_agg(customer, '/' ORDER BY id)"),
        // Each value once is a step before the answer.
        (r#"paste(unique([customer]), collapse = ", ")"#, "string_agg(DISTINCT customer, ', ' ORDER BY customer)"),
        ("toString(sort(unique([customer])))", "string_agg(DISTINCT customer, ', ' ORDER BY customer)"),
        // Some of a column's values. No rows add up to 0 in R, and to a missing value in SQL.
        (r#"sum(some_of([price], [customer] is "Cem"))"#, "coalesce(sum(price) FILTER (customer = 'Cem'), 0)"),
        (r#"mean(some_of([price], [customer] is "Ana"), na.rm = yes)"#, "avg(price) FILTER (customer = 'Ana')"),
        (r#".sum(.filter([price], [customer] is "Ana"))"#, "coalesce(sum(price) FILTER (customer = 'Ana'), 0)"),
        ("n_distinct(some_of([customer], [price] > 35))", "count(DISTINCT customer) FILTER (price > 35)"),
        ("some_of([price], 1)", "first(price ORDER BY id)"),
        ("some_of([price], n())", "last(price ORDER BY id)"),
        ("tail([price], 1)", "last(price ORDER BY id)"),
        // R's `length` counts the rows, and SQL's the characters of a text.
        ("length(unique([customer]))", "count(DISTINCT customer)"),
        ("length(which([price] > 35))", "count(*) FILTER (price > 35)"),
        ("length(some_of([customer], [price] > 35))", "count(*) FILTER (price > 35)"),
        ("length([price])", "count(*)"),
        // The value beside the largest one.
        ("some_of([customer], which.max([price]))", "arg_max(customer, price)"),
        ("some_of([customer], [price] is min([price], na.rm = yes))", "arg_min(customer, price)"),
        ("arg_max([customer], [price])", "arg_max(customer, price)"),
        ("mean(skipmissing([price]))", "avg(price)"),
        ("mean(na.omit([price]))", "avg(price)"),
        ("IQR([price])", "quantile_cont(price, 0.75) - quantile_cont(price, 0.25)"),
        ("range([price])", "max(price) - min(price)"),
    ] {
        followed(
            &conn,
            &format!("orders then sort [id] then summarize [x] as {called} by [shop]"),
            called,
            &format!("SELECT {sql} AS x FROM orders GROUP BY shop ORDER BY shop"),
        );
    }
}

/// **What only Julia writes, told in Julia's spelling**: `*` puts two texts together there, `count`
/// counts the rows that answer yes, and `mm` is a month.
#[test]
fn julias_own_calls_are_told_in_julias_words() {
    for (called, said) in [
        ("count([price] > 20)", "`total(to_number(col.price > 20))`"),
        (r#"[customer] * "-" * [code]"#, r#"`*` works on numbers, and this is text. To put text together: `join_text(col.customer, "-", col.code)`"#),
        (r#"format([day], "yyyy-mm")"#, "`first_characters(to_text(col.day), 7)`"),
        (r#"format([day], "mm")"#, "`month(col.day)`"),
        (r#"Regex([code], "^ab")"#, r#"a `Regex` is a pattern, and the grammar reads none, so the text is read as itself: `starts_with(col.code, "ab")`"#),
        ("first([price], 3)", "`first` takes one column, and 2 were written. For the first 3 rows, a step of its own: `|> take(3)`"),
    ] {
        let message = speaking(Some(Language::Julia), || spoken(&refusal(&format!("orders then add [x] as {called}"))));
        assert!(message.contains(said), "{called}\n{message}");
    }
    // In Julia `MM` is the minute, which god has no word for.
    let minute = r#"orders then add [x] as format([day], "MM")"#;
    assert!(speaking(Some(Language::Julia), || refusal(minute)).contains("there is no function called `format`"));
}

/// What the line cannot hold is named, and so is where the two answers differ.
#[test]
fn a_call_that_does_more_says_what_is_left_out() {
    for (called, said) in [
        ("mean([price], trim = 0.1)", "The example leaves out `0.1`, because `average` takes nothing like it"),
        ("round([price], [id])", "The number there is written out, so `[id]` cannot stand in its place"),
        (r#"gsub("[aeiou]", "", [customer])"#, "`replace_text` takes plain text, not a pattern"),
        (r#"sub("-", "", [code])"#, "It changes every match. `sub` changes only the first"),
        (r#"ifelse([price] > 35, "big", "small")"#, "`when` gives the `otherwise` value, and `ifelse` gives a missing one"),
        ("pmax([price], [list])", "It leaves a missing value out. `pmax` gives a missing answer"),
        ("dense_rank([price])", "the places after them are passed over. `dense_rank` goes on with the next place"),
        (r#"difftime([day], [day], units = "hours")"#, "The grammar counts in days: `days_between([day], [day]) * 24`"),
        (r#"dateadd("month", 1, [day])"#, "It counts days, and yours counts in `month`"),
        ("lag([price], order_by = [day])", "It reads the rows in the order they are in, so `sort [day]` goes before it"),
        ("quantile([price], c(0.25, 0.5))", "Each share is a column of its own, with a `percentile` for each"),
        ("n_distinct([customer])", "A missing value is not counted"),
        ("count([price])", "`row_count()` counts every row"),
    ] {
        let message = refusal(&format!("orders then add [x] as {called}"));
        assert!(message.contains(said), "{called}\n{message}");
    }
}

/// The grammar's clock is UTC, so `tz = "UTC"` is what it does anyway (2026-12-27).
#[test]
fn a_time_zone_that_would_move_the_hours_is_said_to_be_left_out() {
    let told = |zone: &str| refusal(&format!("orders then add [x] as as.POSIXct([customer], tz = \"{zone}\")"));
    assert!(!told("UTC").contains("leaves out"), "{}", told("UTC"));
    assert!(told("America/New_York").contains("The example leaves out `tz`, because `to_datetime` takes nothing like it"), "{}", told("America/New_York"));
}

/// **A line for one part has the brackets that its place needs** (2026-12-27), and none where it needs none.
#[test]
fn a_part_of_a_sum_keeps_its_brackets() {
    let conn = orders();
    for (whole, called, sql) in [
        (".sub([price], 5) * 2", ".sub([price], 5)", "(price - 5) * 2"),
        ("100 - .sub([price], 5)", ".sub([price], 5)", "100 - (price - 5)"),
        (".add([price], 5) / 2", ".add([price], 5)", "(price + 5) / 2"),
        ("-.sub([price], 5)", ".sub([price], 5)", "-(price - 5)"),
        (".sub([price], 5) + 2", ".sub([price], 5)", "(price - 5) + 2"),
        (".mul([price], 5) * 2", ".mul([price], 5)", "(price * 5) * 2"),
        ("yday([day]) * 2", "yday([day])", "dayofyear(day) * 2"),
        ("round_to(.sub([price], 5), 1)", ".sub([price], 5)", "price - 5"),
    ] {
        followed(&conn, &format!("orders then add [x] as {whole}"), called, &format!("SELECT {sql} AS x FROM orders"));
    }
    for (whole, called, sql) in [
        ("IQR([price]) / 2", "IQR([price])", "(quantile_cont(price, 0.75) - quantile_cont(price, 0.25)) / 2"),
        ("2 * range([price])", "range([price])", "2 * (max(price) - min(price))"),
    ] {
        followed(&conn, &format!("orders then summarize [x] as {whole}"), called, &format!("SELECT {sql} AS x FROM orders"));
    }
    // Python and Julia read `&` before `>`, and R after it.
    let said = |language, sentence: &str| line(&speaking(language, || match language {
        Some(_) => spoken(&refusal(sentence)),
        None => refusal(sentence),
    }));
    let both = "orders then keep where .gt([price], 5) and [list] is missing";
    assert_eq!(said(None, both), "[price] > 5");
    assert_eq!(said(Some(Language::R), both), "price > 5");
    assert_eq!(said(Some(Language::Python), both), "(col.price > 5)");
    assert_eq!(said(Some(Language::Julia), both), "(col.price > 5)");
    assert_eq!(said(Some(Language::Python), "orders then keep where .gt([price], 5)"), "col.price > 5");
    // The line that keeps the rows with a missing value holds an `or`.
    let wanted = "orders then keep where not .isin([shop], c(\"a\")) and [price] > 5";
    assert!(refusal(wanted).ends_with("To keep it too: `(not ([shop] is in {\"a\"}) or [shop] is missing)`"), "{}", refusal(wanted));
    assert!(refusal(&wanted.replace(" and [price] > 5", "")).ends_with("`not ([shop] is in {\"a\"}) or [shop] is missing`"));
    // pandas keeps a row with no price in these two, and leaves it out in the others.
    for (asked, kept) in [("not .gt([price], 5)", "not ([price] > 5) or [price] is missing"), (".ne([price], 5)", "[price] is not 5 or [price] is missing")] {
        assert!(refusal(&format!("orders then keep where {asked}")).ends_with(&format!("To keep it too: `{kept}`")), "{asked}");
    }
    assert!(said(Some(Language::Python), "orders then keep where .ne([price], 5) and [id] > 1").starts_with("(col.price != 5)"));
    for asked in ["not .ne([price], 5)", ".gt([price], 5)", ".eq([price], 5)", "[id] > 1 and .le([price], 5)"] {
        assert!(!refusal(&format!("orders then keep where {asked}")).contains("To keep it too"), "{asked}");
    }
    assert_eq!(said(Some(Language::Python), "orders then add [x] as .sub([price], 5) * 2"), "(col.price - 5)");
    // `**` and `%` arrive as `power` and `remainder`, so in the languages that have the signs the part needs its brackets (2026-12-27).
    for word in ["power", "remainder"] {
        let sentence = format!("orders then add [x] as {word}(.sub([price], 5), 2)");
        assert_eq!(said(Some(Language::Python), &sentence), "(col.price - 5)", "{word}");
        assert_eq!(said(None, &sentence), "[price] - 5", "{word}");
        assert!(said(Some(Language::R), &format!("orders then add [x] as {word}(scale([price]), 2)")).starts_with("((price - average(price))"), "{word}");
    }
}

/// What base R has a function for and dplyr has none (2026-12-27).
#[test]
fn base_rs_own_questions_and_ends() {
    let conn = orders();
    for (sentence, told) in [
        ("orders then keep where complete.cases([price], [list])", "[price] is not missing and [list] is not missing"),
        ("orders then keep where is.element([shop], c(\"a\", \"c\"))", "[shop] is in {\"a\", \"c\"}"),
    ] {
        assert_eq!(line(&refusal(sentence)), told);
    }
    assert_eq!(line(&refusal("orders then keep where complete.cases()")), "then drop_missing");
    assert_eq!(line(&refusal("orders then keep where complete.cases() and [price] > 15")), "then drop_missing then keep where [price] > 15");
    let called = "diff(range([price]))";
    followed(&conn, &format!("orders then summarize [x] as {called}"), called, "SELECT max(price) - min(price) AS x FROM orders");
    followed(&conn, &format!("orders then summarize [x] as {called} / 2"), called, "SELECT (max(price) - min(price)) / 2 AS x FROM orders");
}

/// One part of a question, and then the whole of it, where two parts are another library's (2026-12-27).
#[test]
fn a_part_is_shown_alone_where_another_stands_beside_it() {
    let said = refusal("d then keep where any([price] is missing) and any([customer] is missing)");
    // It has two readings, and is told both.
    assert!(said.contains("Of each row alone, it needs no `any`: `[price] is missing and [customer] is missing`."), "{said}");
    assert!(said.contains("`then add [result1] as total(to_number([price] is missing)), [result2] as total(to_number([customer] is missing)) then keep where [result1] > 0 and [result2] > 0`"), "{said}");
    let said = refusal("d then keep where any([price] is missing, [day] is missing) and [id] > 1");
    assert!(said.contains(": `([price] is missing or [day] is missing) and [id] > 1`"), "{said}");
}

/// **`any` and `all` as R, Python and Julia have them**: several questions are joined with
/// a word, and one question of many rows is counted.
#[test]
fn a_question_of_many_columns_names_them_in_a_set() {
    // The brackets are what a binding writes, and the set's comma is not one between two values.
    for (written, plain) in [
        (r#"any (name is in {"price", "list"}) as (value > 50)"#, r#"any name is in {"price", "list"} as value > 50"#),
        (r#"every (name is not in {"id", "price"} and kind is "number") as (value > 50)"#, r#"every name is not in {"id", "price"} and kind is "number" as value > 50"#),
    ] {
        let one = answers(&format!("orders then keep where {written}")).unwrap_or_else(|d| panic!("{written}\n  {}", d.message));
        assert_eq!(one, answers(&format!("orders then keep where {plain}")).expect("the same with no brackets"));
    }
    // And the line for dplyr's `if_any(c(price, list), ~ .x > 50)` is the reader's columns in a set.
    let conn = orders();
    let sentence = r#"orders then keep where if_any(name is in {"price", "list"}, value > 50)"#;
    let mended = sentence.replace(&sentence[sentence.find("if_any").expect("the call")..], &line(&refusal(sentence)));
    let query = answers(&mended).unwrap_or_else(|d| panic!("{mended}\n  {}", d.message));
    assert_eq!(rows(&conn, &format!("SELECT id::VARCHAR FROM ({query}) ORDER BY id")), ["4.0", "6.0"]);
}

#[test]
fn any_and_all_are_told_the_words_that_join_questions() {
    let conn = orders();
    for (asked, kept) in [
        (r#"any([price] > 55, [customer] is "Ana")"#, "price > 55 OR customer = 'Ana'"),
        (r#"all([price] > 20, [customer] is "Ana")"#, "price > 20 AND customer = 'Ana'"),
        (r#"every([price] > 20, [shop] is "a")"#, "price > 20 AND shop = 'a'"),
        // Beside another question the example is the whole of it, parentheses and all.
        (r#"any([price] > 55, [customer] is "Ana") and [shop] is "a""#, "(price > 55 OR customer = 'Ana') AND shop = 'a'"),
        (r#"not any([price] > 55, [customer] is "Ana")"#, "NOT (price > 55 OR customer = 'Ana')"),
    ] {
        let sentence = format!("orders then keep where {asked}");
        let example = line(&refusal(&sentence));
        let query = answers(&format!("orders then keep where {example}")).unwrap_or_else(|d| panic!("{example}\n{}", d.message));
        assert_eq!(
            rows(&conn, &format!("SELECT id::VARCHAR FROM ({query}) ORDER BY id")),
            rows(&conn, &format!("SELECT id::VARCHAR FROM orders WHERE {kept} ORDER BY id")),
            "{sentence}\n  {example}"
        );
    }
    // A `keep` asks each row by itself, so the word is not needed at all, and the other reading asks all the rows once.
    assert!(refusal("orders then keep where any([price] > 35)").contains("Of each row alone, it needs no `any`: `[price] > 35`. `any` asks one question of all the rows"));
    step_followed(&conn, "orders then keep where any([price] > 35)", "SELECT * FROM orders");
    step_followed(&conn, "orders then keep where any([price] > 95)", "SELECT * FROM orders WHERE false");
    // The grammar's own `any` with a comma for its `as`, and `where` for `any`.
    assert!(refusal(r#"orders then keep where any(name starts with "p", value > 4)"#).ends_with(r#"`keep where any name starts with "p" as value > 4`"#));
    assert!(refusal(r#"orders then keep where where([name] starts with "p", [value] > 4)"#).ends_with(r#"`keep where any name starts with "p" as value > 4`"#));
    // With a `by`, the count is a column first.
    let steps = "`then add [result] as total(to_number([price] > 55)) by [customer] then keep where [result] > 0`";
    assert!(refusal("orders then keep where any([price] > 55) by [customer]").ends_with(steps));
}

/// The reader's sentence with the line in place of its last step, run, and held to `sql`: the
/// same columns by name, and the same rows, in any order.
fn step_followed(conn: &Connection, sentence: &str, sql: &str) {
    let message = refusal(sentence);
    let steps = line(&message);
    let mended = format!("{} then {}", &sentence[..sentence.rfind(" then ").expect("a step")], steps.trim_start_matches("then "));
    let query = answers(&mended).unwrap_or_else(|d| panic!("{sentence}\n  {message}\n  became {mended}\n  {}", d.message));
    let columns = rows(conn, &format!("SELECT column_name FROM (DESCRIBE {sql})"));
    let one = |column: &String| format!("coalesce(CASE WHEN try_cast(\"{column}\"::VARCHAR AS DOUBLE) IS NULL THEN \"{column}\"::VARCHAR ELSE round(\"{column}\"::VARCHAR::DOUBLE, 9)::VARCHAR END, 'missing')");
    let shown = columns.iter().map(one).collect::<Vec<_>>().join(" || '|' || ");
    let all = |from: &str| rows(conn, &format!("SELECT {shown} AS x FROM ({from}) ORDER BY x"));
    assert_eq!(all(&query), all(sql), "{sentence}\n  {message}\n  became {mended}");
}

/// **Every `any` and `all` in a question is counted in one `add`, with the groups behind it** (2026-12-28).
///
/// `any(...) and any(...) by [customer]` was told the first of them alone, and a second value of the `add` had no `by`, so it was worked out over the
/// whole table. A row with no answer is a no to `all`, as it is where dplyr's stands in a `filter`.
#[test]
fn a_question_of_many_rows_keeps_every_part_and_its_groups() {
    let conn = orders();
    let any = |of: &str| format!("coalesce(bool_or({of}) OVER (PARTITION BY customer), false)");
    let all = |of: &str| format!("bool_and(coalesce({of}, false)) OVER (PARTITION BY customer)");
    let rows = "count(*) OVER (PARTITION BY customer)";
    for (asked, kept) in [
        (r#"any([shop] is "b")"#, any("shop = 'b'")),
        (r#"any([shop] is "b") and any([price] > 45)"#, format!("{} AND {}", any("shop = 'b'"), any("price > 45"))),
        (r#"any([shop] is "b") and n() > 2"#, format!("{} AND {rows} > 2", any("shop = 'b'"))),
        (r#"n() > 2 and any([shop] is "b")"#, format!("{} AND {rows} > 2", any("shop = 'b'"))),
        (r#"n() > 1 and not any([shop] is "b")"#, format!("NOT {} AND {rows} > 1", any("shop = 'b'"))),
        (r#"any([shop] is "b") and max([price]) < 45"#, format!("{} AND max(price) OVER (PARTITION BY customer) < 45", any("shop = 'b'"))),
        (r#"any([shop] is "b") and [price] > mean([price])"#, format!("{} AND price > avg(price) OVER (PARTITION BY customer)", any("shop = 'b'"))),
        ("all([price] > 5)", all("price > 5")),
        ("all([price] > 5) and n() > 1", format!("{} AND {rows} > 1", all("price > 5"))),
        ("not any(is.na([price]))", format!("NOT {}", any("price IS NULL"))),
        // pandas' and polars' way to write the same.
        (r#".any([shop] is "b") and .any([price] > 45)"#, format!("{} AND {}", any("shop = 'b'"), any("price > 45"))),
        (r#"n() > 2 and .all([price] > 5)"#, format!("{} AND {rows} > 2", all("price > 5"))),
    ] {
        step_followed(&conn, &format!("orders then keep where {asked} by [customer]"), &format!("SELECT * FROM orders QUALIFY {kept}"));
    }
}

/// **A row with a missing value is not one thing to the libraries** (2026-12-28): dplyr leaves the answer open, pandas says no, and yes to a `!=`, and
/// polars passes over it, as R does with `na.rm = TRUE`. Each line is held to what the reader's own does, with a `not` in front of it and without.
#[test]
fn a_question_of_many_rows_answers_for_a_gap_as_its_library_does() {
    let conn = orders();
    let over = "OVER (PARTITION BY customer)";
    let open = |of: &str, _: &str| (format!("coalesce(bool_or({of}) {over}, false)"), format!("bool_and(({of}) IS FALSE) {over}"), format!("bool_and(({of}) IS TRUE) {over}"), format!("bool_or(({of}) IS FALSE) {over}"));
    let a_no = |of: &str, no: &str| (format!("bool_or(coalesce({of}, {no})) {over}"), format!("NOT bool_or(coalesce({of}, {no})) {over}"), format!("bool_and(coalesce({of}, {no})) {over}"), format!("NOT bool_and(coalesce({of}, {no})) {over}"));
    let past = |of: &str, _: &str| (format!("coalesce(bool_or({of}) {over}, false)"), format!("NOT coalesce(bool_or({of}) {over}, false)"), format!("coalesce(bool_and({of}) {over}, true)"), format!("NOT coalesce(bool_and({of}) {over}, true)"));
    for (asked, of, no) in [("[price] > 45", "price > 45", "false"), ("[price] is not 45", "price <> 45", "true"), ("[price] < 0", "price < 0", "false")] {
        for (language, polars, given, answers_so) in [
            (Language::R, false, "", &open as &dyn Fn(&str, &str) -> (String, String, String, String)),
            (Language::R, false, ", na.rm = yes", &past),
            (Language::Python, false, "", &a_no),
            (Language::Python, true, "", &past),
        ] {
            let (any, not_any, all, not_all) = answers_so(of, no);
            for (word, kept) in [("any", any), ("not any", not_any), ("all", all), ("not all", not_all)] {
                god_core::check::gaps_in(vec!["price".to_string()]);
                god_core::check::passes_over_gaps(polars);
                speaking(Some(language), || step_followed(&conn, &format!("orders then keep where {word}({asked}{given}) by [customer]"), &format!("SELECT * FROM orders QUALIFY {kept}")));
            }
        }
    }
    god_core::check::gaps_in(Vec::new());
    god_core::check::passes_over_gaps(false);
}

/// **A `first` that passes over the missing values is told the step that takes them out** (2026-12-28). `first(na.omit([price]))` was told
/// `first([price])`, which gives the missing value where one stands first.
#[test]
fn the_first_value_that_is_there_takes_the_others_out_before() {
    let conn = orders();
    let line = "`then drop_missing [price] then sort [day] then summarize [x] as first([price]) by [customer]`";
    for called in ["first(na.omit([price]))", "first(some_of([price], not is.na([price])))", ".first(.drop_nulls([price]))"] {
        let said = refusal(&format!("orders then summarize [x] as {called} by [customer]"));
        assert!(said.contains(line), "{called}: {said}");
        assert!(said.contains("`first` gives a missing value where one stands first"), "{called}: {said}");
        assert!(!said.contains("Every word that summarizes"), "{called}: {said}");
    }
    step_followed(&conn, "orders then summarize [x] as last(na.omit([price])) by [customer]", "SELECT customer, arg_max(price, day) AS x FROM orders WHERE price IS NOT NULL GROUP BY customer");
    // Another value of the same step counts the rows that would be gone, so the line leaves them and the message says it.
    let said = refusal("orders then summarize [x] as first(na.omit([price])), [n] as n() by [customer]");
    assert!(said.contains("`then sort [day] then summarize [x] as first([price]), [n] as row_count() by [customer]`"), "{said}");
    assert!(said.contains("`drop_missing [price]` in a step before takes those rows out"), "{said}");
}

/// **The minutes between two times are no days** (2026-12-28). A length of time shorter than a day beside a stretch was told `days_between`,
/// which answers with 0 for an afternoon.
#[test]
fn hours_and_minutes_between_two_times_are_made_before_the_pipeline() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    let schema = trips(&conn);
    let told = |sentence: &str| compile_tables(sentence, &schema, &others(), "sql").map(|_| ()).expect_err(sentence).message;
    let python = |sentence: &str| speaking(Some(Language::Python), || spoken(&told(sentence)));
    let made = |unit: &str, by: &str| format!("`trips[\"{unit}\"] = (trips[\"until\"] - trips[\"began\"]).dt.total_seconds(){by}`");
    for (asked, unit, by, then) in [
        ("add [x] as ([until] - [began]) / pd.Timedelta(minutes = 1)", "minutes", " / 60", None),
        ("add [x] as ([until] - [began]) / pd.Timedelta(minutes = 15)", "minutes", " / 60", Some("col.minutes / 15")),
        ("add [x] as round_below(([until] - [began]) / pd.Timedelta(hours = 2))", "hours", " / 3600", Some("round_below(col.hours / 2)")),
        ("keep where [until] - [began] > pd.Timedelta(hours = 3)", "hours", " / 3600", Some("col.hours > 3")),
    ] {
        let said = python(&format!("trips then {asked}"));
        assert!(said.contains(&made(unit, by)) && !said.contains("days_between("), "{asked}: {said}");
        assert_eq!(said.split_once("The step then has `").map(|(_, rest)| rest.split('`').next().unwrap_or("")), then, "{asked}: {said}");
    }
    let said = speaking(Some(Language::R), || spoken(&told("trips then keep where [until] - [began] > hours(3)")));
    assert!(said.contains(r#"`trips$hours <- as.numeric(difftime(trips$until, trips$began, units = "hours"))`. The step then has `hours > 3`"#), "{said}");
    // Two dates with no time of day are whole days apart.
    assert!(python("trips then keep where [due] - [day] > pd.Timedelta(hours = 48)").contains("`days_between(col.day, col.due) * 24 > 48`"));
}

/// **A question about many rows in another library's words is answered in one refusal**
/// (2026-12-26): the word, and the column that has to be made first. The two were told one after
/// the other, so `[price] > mean([price])`, which every reader writes, was refused twice.
#[test]
fn a_question_of_many_rows_in_another_librarys_words_takes_one_refusal() {
    let conn = orders();
    let each = "OVER (PARTITION BY customer)";
    for (step, sql) in [
        ("keep where [price] > mean([price])", "WHERE price > (SELECT avg(price) FROM orders)".to_string()),
        (r#"keep where [price] > mean([price]) and [shop] is "a""#, "WHERE price > (SELECT avg(price) FROM orders) AND shop = 'a'".to_string()),
        ("keep where [price] > mean([price]) by [customer]", format!("QUALIFY price > avg(price) {each}")),
        ("keep where [price] is max([price])", "WHERE price = (SELECT max(price) FROM orders)".to_string()),
        ("keep where [price] is max([price]) by [customer]", format!("QUALIFY price = max(price) {each}")),
        ("keep where n() > 1 by [customer]", format!("QUALIFY count(*) {each} > 1")),
        ("keep where [price] - mean([price]) > sd([price])", "WHERE price - (SELECT avg(price) FROM orders) > (SELECT stddev_samp(price) FROM orders)".to_string()),
        ("keep where round([price]) > round(mean([price]))", "WHERE round(price) > (SELECT round(avg(price)) FROM orders)".to_string()),
        ("keep where [price] > .mean([price])", "WHERE price > (SELECT avg(price) FROM orders)".to_string()),
    ] {
        let sentence = format!("orders then {step}");
        let message = refusal(&sentence);
        assert!(message.contains(" decides one row at a time"), "{message}");
        step_followed(&conn, &format!("{sentence}"), &format!("SELECT * FROM orders {sql}"));
    }
    for (step, price, list) in [
        ("fill_missing [price] as mean([price])", "coalesce(price, avg(price) OVER ())".to_string(), "list".to_string()),
        ("fill_missing [price] as mean([price]) by [customer]", format!("coalesce(price, avg(price) {each})"), "list".to_string()),
        ("fill_missing [price] as mean([price]), [list] as median([list])", "coalesce(price, avg(price) OVER ())".to_string(), "coalesce(list, median(list) OVER ())".to_string()),
    ] {
        step_followed(&conn, &format!("orders then {step}"), &format!("SELECT id, {price} AS price, {list} AS list FROM orders"));
    }
    // A misspelled column is told first, and alone.
    assert!(refusal("orders then keep where [prce] > mean([prce])").starts_with("there is no column called `prce`"));
    // A word for one row keeps its own short line.
    assert!(refusal("orders then keep where round([price]) > 3").ends_with("the grammar's word for it is `round_to`: `round_to([price], 0)`"));
}

/// **Every word of another library's in a step is told in one refusal** (2026-12-26). Each was told
/// alone, so `summarize(m = mean(price), s = sd(price), n = n())` was refused three times, and a
/// `cumsum` a second time for the order it needs.
#[test]
fn a_step_in_another_librarys_words_takes_one_refusal() {
    let conn = orders();
    for (step, sql) in [
        (
            "summarize [m] as mean([price], na.rm = yes), [s] as sd([price], na.rm = yes), [n] as n() by [customer]",
            "SELECT customer, avg(price) AS m, stddev_samp(price) AS s, count(*) AS n FROM orders GROUP BY customer",
        ),
        (
            "summarize [x] as sum([price] * [id], na.rm = yes) / sum([id], na.rm = yes)",
            "SELECT sum(price * id) / sum(id) AS x FROM orders",
        ),
        ("summarize [x] as max([price]) - min([price]) by [shop]", "SELECT shop, max(price) - min(price) AS x FROM orders GROUP BY shop"),
        (
            r#"summarize where kind is "number" as round(mean(value), 1) name "{name}_mean", [n] as n() by [customer]"#,
            "SELECT customer, round(avg(price), 1) AS price_mean, round(avg(list), 1) AS list_mean, count(*) AS n FROM orders GROUP BY customer",
        ),
        (r#"keep where round([price]) > 35 and toupper([customer]) is "ANA""#, "SELECT * FROM orders WHERE round(price) > 35 AND upper(customer) = 'ANA'"),
        ("add [z] as ([price] - mean([price])) / sd([price]) by [shop]", "SELECT id, (price - avg(price) OVER s) / stddev_samp(price) OVER s AS z FROM orders WINDOW s AS (PARTITION BY shop)"),
        ("add [x] as [day] + days(30), [y] as round([price] / 7, 1)", "SELECT id, day + 30 AS x, round(price / 7, 1) AS y FROM orders"),
        // The order that a word needs is told with it.
        ("add [x] as cumsum([price])", "SELECT id, CASE WHEN price IS NOT NULL THEN sum(price) OVER (ORDER BY day) END AS x FROM orders"),
        ("add [x] as lag([price], 2) by [customer]", "SELECT id, lag(price, 2) OVER (PARTITION BY customer ORDER BY day) AS x FROM orders"),
        // Two questions of one kind, and each of them is a part of the line.
        ("keep where any(is.na([price])) and any(is.na([list]))", "SELECT * FROM orders"),
        ("keep where any([price] > 35) and all([list] > 50) and [id] > 1", "SELECT * FROM orders WHERE false"),
        ("keep where any([price] > 35) and all([id] > 0) and [id] > 1", "SELECT * FROM orders WHERE id > 1"),
        // One row of each, and the rows that have another like them.
        ("keep where not duplicated([customer])", "SELECT * FROM orders QUALIFY row_number() OVER (PARTITION BY customer ORDER BY day) = 1"),
        ("keep where duplicated([customer]) and [price] > 35", "SELECT * FROM orders WHERE customer IN ('Ana', 'Ben') AND price > 35"),
        ("keep where .is_unique([customer])", "SELECT * FROM orders WHERE customer = 'Cem'"),
        // `duplicated` asks which of them comes first, and `keep = "last"` which comes last.
        (r#"keep where not .duplicated([customer], keep = "last")"#, "SELECT * FROM orders QUALIFY row_number() OVER (PARTITION BY customer ORDER BY day DESC) = 1"),
        ("keep where not duplicated([customer], fromLast = yes)", "SELECT * FROM orders QUALIFY row_number() OVER (PARTITION BY customer ORDER BY day DESC) = 1"),
        ("keep where .is_last_distinct([customer])", "SELECT * FROM orders QUALIFY row_number() OVER (PARTITION BY customer ORDER BY day DESC) = 1"),
        ("keep where not .duplicated([customer], keep = no)", "SELECT * FROM orders WHERE customer = 'Cem'"),
        (
            "keep where not duplicated([customer]) and [price] > 35",
            "SELECT * FROM (SELECT *, row_number() OVER (PARTITION BY customer ORDER BY day) AS place FROM orders) WHERE place = 1 AND price > 35",
        ),
        (
            r#"keep where not .duplicated([customer], keep = "last") and [price] > 35"#,
            "SELECT * FROM (SELECT *, count(*) OVER (PARTITION BY customer) - row_number() OVER (PARTITION BY customer ORDER BY day) AS place FROM orders) WHERE place = 0 AND price > 35",
        ),
        ("add [first] as not duplicated([customer])", "SELECT id, row_number() OVER (PARTITION BY customer ORDER BY day) = 1 AS first FROM orders"),
        ("add [again] as duplicated([customer])", "SELECT id, row_number() OVER (PARTITION BY customer ORDER BY day) > 1 AS again FROM orders"),
        (r#"add [again] as .duplicated([customer], keep = "last")"#, "SELECT id, row_number() OVER (PARTITION BY customer ORDER BY day DESC) > 1 AS again FROM orders"),
        ("add [again] as .duplicated([customer], keep = no)", "SELECT id, count(*) OVER (PARTITION BY customer) > 1 AS again FROM orders"),
        ("add [again] as duplicated([shop]) by [customer]", "SELECT id, row_number() OVER (PARTITION BY customer, shop ORDER BY day) > 1 AS again FROM orders"),
        // What stands beside it is worked out over all the rows, as it was asked.
        (
            "add [m] as mean([price]), [again] as duplicated([customer]), [top] as max([price])",
            "SELECT id, avg(price) OVER () AS m, row_number() OVER (PARTITION BY customer ORDER BY day) > 1 AS again, max(price) OVER () AS top FROM orders",
        ),
        // How many repeat, asked of the whole table or of each group.
        ("summarize [n] as sum(duplicated([customer]))", "SELECT count(*) - count(DISTINCT customer) AS n FROM orders"),
        ("summarize [n] as total(duplicated([customer])), [m] as mean([price]) by [shop]", "SELECT shop, count(*) - count(DISTINCT customer) AS n, avg(price) AS m FROM orders GROUP BY shop"),
        ("summarize [n] as mean(duplicated([customer]))", "SELECT (count(*) - count(DISTINCT customer)) / count(*) AS n FROM orders"),
        (
            "summarize [n] as sum(duplicated([customer])), [some] as any(duplicated([customer])), [shops] as any(duplicated([shop]))",
            "SELECT count(*) - count(DISTINCT customer) AS n, count(*) > count(DISTINCT customer) AS some, count(*) > count(DISTINCT shop) AS shops FROM orders",
        ),
        ("summarize [some] as anyDuplicated([customer]) > 0", "SELECT count(*) > count(DISTINCT customer) AS some FROM orders"),
        (
            "keep where not duplicated(data.frame([customer], [shop]))",
            "SELECT * FROM orders QUALIFY row_number() OVER (PARTITION BY customer, shop ORDER BY day) = 1",
        ),
        ("summarize [some] as any(duplicated([customer]))", "SELECT count(*) > count(DISTINCT customer) AS some FROM orders"),
        ("summarize [own] as .is_unique([id]), [one] as .is_unique([customer])", "SELECT count(*) = count(DISTINCT id) AS own, count(*) = count(DISTINCT customer) AS one FROM orders"),
        ("add [n] as sum(duplicated([customer]))", "SELECT id, count(*) OVER () - (SELECT count(DISTINCT customer) FROM orders) AS n FROM orders"),
        (
            "summarize [top] as some_of([customer], which.max([price])), [n] as n() by [shop]",
            "SELECT shop, arg_max(customer, price) AS top, count(*) AS n FROM orders GROUP BY shop",
        ),
    ] {
        step_followed(&conn, &format!("orders then {step}"), sql);
    }
    let several = refusal("orders then summarize [m] as mean([price]), [s] as sd([price]), [n] as n()");
    assert!(several.starts_with("there is no function called `mean`, `sd` or `n`. The step in the grammar's words: `summarize [m] as "), "{several}");
    // Square brackets are what R's reader wrote, and `some_of` is not.
    let brackets = refusal(r#"orders then summarize [x] as total(some_of([price], [customer] is "Ana"))"#);
    assert!(brackets.starts_with("square brackets take no part of a column here; the grammar's word for it is `when`: "), "{brackets}");
    assert!(!refusal(r#"orders then summarize [x] as some_of([price], "a")"#).contains("some_of"));
}

/// **A line is followed past the `[when]` that stands for the order** (2026-12-28). A table with no such column was told of the `n()` alone,
/// and beside a `row_number()` the brackets were shown by the engine's own name for them, which runs nowhere.
#[test]
fn a_line_is_whole_where_no_column_holds_the_order() {
    let conn = Connection::open_in_memory().expect("duckdb");
    conn.execute_batch(
        "CREATE TABLE orders AS SELECT * FROM (VALUES (1, 'x', 'dog', 'Bo', 3), (2, 'x', 'cat', 'Kim', 1), (3, 'x', 'dog', 'Ada', 2), (4, 'y', 'cat', 'Rex', 4)) AS t(\"when\", vet, kind, pet, kg)",
    )
    .expect("a table");
    let bare = Schema::new([("vet", Type::Text), ("kind", Type::Text), ("pet", Type::Text), ("kg", Type::Number)]);
    let numbered = Schema::new([("when", Type::Number), ("vet", Type::Text), ("kind", Type::Text), ("pet", Type::Text), ("kg", Type::Number)]);
    let rows = |query: &str, columns: &str| -> String {
        conn.query_row(&format!("SELECT string_agg(concat_ws(' ', {columns}), '; ' ORDER BY vet) FROM ({query})"), [], |row| row.get(0)).expect("runs")
    };
    for (theirs, columns, answer) in [
        (r#"summarize [n] as n(), [dog] as first(some_of([pet], [kind] is "dog")) by [vet]"#, "vet, n, dog", "x 3 Bo; y 1"),
        (r#"summarize [top] as max([kg]), [n] as n(), [dog] as last(some_of([pet], [kind] is "dog")) by [vet]"#, "vet, top, n, dog", "x 3 3 Ada; y 4 1"),
        (r#"summarize [n] as n(), [a] as first(some_of([pet], [kind] is "dog")), [z] as last(some_of([pet], [kind] is "dog")) by [vet]"#, "vet, n, a, z", "x 3 Bo Ada; y 1"),
    ] {
        let said = god_core::compile(&format!("orders then {theirs}"), &bare, "sql").err().expect(theirs).message;
        assert!(said.contains("`[when]` stands for the column that says which row came first") && !said.contains("some_of"), "{said}");
        let line = said.split("`then ").nth(1).and_then(|rest| rest.split('`').next()).expect("a whole line");
        let sql = god_core::compile(&format!("orders then {line}"), &numbered, "sql").unwrap_or_else(|d| panic!("{line}: {}", d.message)).text;
        assert_eq!(rows(&sql, columns), answer, "{line}");
    }
    for beside in ["row_number()", "cumsum([kg])", "lag([kg])"] {
        let said = god_core::compile(&format!(r#"orders then add [n] as {beside}, [dog] as first(some_of([pet], [kind] is "dog")) by [vet]"#), &bare, "sql").err().expect(beside).message;
        assert!(!said.contains("some_of"), "{said}");
        let line = said.split("`then ").nth(1).and_then(|rest| rest.split('`').next()).expect("a whole line");
        assert!(god_core::compile(&format!("orders then {line}"), &numbered, "sql").is_ok(), "{line}");
    }
    // A reader who wrote `[when]` is told that there is none.
    let own = god_core::compile("orders then summarize [n] as n(), [first] as first([when]) by [vet]", &bare, "sql").err().expect("no such column").message;
    assert!(!own.contains("stands for"), "{own}");
}

/// **Two values beside two ends are read from the rows that their places name**, in Python as in R and Julia (2026-12-28). Python was told two
/// `sort`s, and the second undid the first. And `group = [vet, kind]` is the groups.
#[test]
fn two_ends_in_one_step_share_no_sort() {
    let conn = Connection::open_in_memory().expect("duckdb");
    conn.execute_batch("CREATE TABLE visits AS SELECT * FROM (VALUES (1, 'x', 'Bo', 3), (2, 'x', 'Kim', 9), (3, 'x', 'Ada', 5), (4, 'y', 'Rex', 4)) AS t(id, vet, pet, kg)").expect("a table");
    let schema = Schema::new([("id", Type::Number), ("vet", Type::Text), ("pet", Type::Text), ("kg", Type::Number)]);
    for theirs in ["some_of([pet], .idxmax([kg]))", "some_of([pet], .argmax([kg]))", "some_of([pet], [kg] is .max([kg]))"] {
        let sentence = format!("visits then summarize [a] as {theirs}, [b] as some_of([pet], .idxmin([id])) by [vet]");
        let said = speaking(Some(Language::Python), || god_core::compile(&sentence, &schema, "sql").err().expect("refused").message);
        assert!(said.contains("and not by the order that the rows stand in"), "{said}");
        let line = said.split("`then ").nth(1).and_then(|rest| rest.split('`').next()).expect("a line");
        let sql = god_core::compile(&format!("visits then {line}"), &schema, "sql").unwrap_or_else(|d| panic!("{line}: {}", d.message)).text;
        let got: String = conn.query_row(&format!("SELECT string_agg(concat_ws(' ', vet, a, b), '; ' ORDER BY vet) FROM ({sql})"), [], |row| row.get(0)).expect("runs");
        assert_eq!(got, "x Kim Bo; y Rex Rex", "{line}");
    }
    let said = god_core::compile("visits then add [most] as largest([kg]), [group] as [vet, pet]", &schema, "sql").err().expect("refused").message;
    assert!(said.contains("The groups go in `by`: `add [most] as largest([kg]) by [vet, pet]`"), "{said}");
}

/// `split_text` counts from 1, and a piece 0 was a column with nothing in it.
#[test]
fn there_is_no_piece_0() {
    let said = refusal(r#"orders then add [p] as split_text([customer], "-", 0)"#);
    assert!(said.contains(r#"The first one is `split_text([customer], "-", 1)`, and the last one `split_text([customer], "-", -1)`"#), "{said}");
}

/// **An answer about the group inside another one** (2026-12-26): `price[price > mean(price)]` in
/// R. The inner answer was taken away and a column held against itself, `when(price > price,
/// price)`, which runs and keeps nothing.
#[test]
fn an_answer_inside_another_is_a_column_first() {
    let conn = orders();
    for (step, sql) in [
        (
            "summarize [x] as average(when([price] > average([price]), [price], otherwise missing))",
            "SELECT avg(price) AS x FROM orders WHERE price > (SELECT avg(price) FROM orders)",
        ),
        (
            "summarize [x] as average(when([price] > average([price]), [price], otherwise missing)) by [shop]",
            "SELECT shop, avg(price) FILTER (price > usual) AS x FROM (SELECT *, avg(price) OVER (PARTITION BY shop) AS usual FROM orders) GROUP BY shop",
        ),
        ("summarize [x] as mean(some_of([price], [price] > mean([price])))", "SELECT avg(price) AS x FROM orders WHERE price > (SELECT avg(price) FROM orders)"),
        ("add [x] as total([price] / total([price]))", "SELECT id, 1 AS x FROM orders"),
        (
            "keep where [price] > average(when([price] > average([price]), [price], otherwise missing))",
            "SELECT * FROM orders WHERE price > (SELECT avg(price) FROM orders WHERE price > (SELECT avg(price) FROM orders))",
        ),
    ] {
        step_followed(&conn, &format!("orders then {step}"), sql);
    }
    // A rule over many columns has no one name to give the inner answer, so it says where it goes.
    let rule = refusal(r#"orders then summarize where kind is "number" as average(value - average(value))"#);
    assert!(rule.ends_with("Make the inner one a column first, in an `add` before this step"), "{rule}");
}

/// **The last days of a table take one refusal** (2026-12-26). `[day] > largest([day]) - 21` was
/// told `days_after`, and then refused again, because `keep` reads one row at a time.
#[test]
fn a_date_held_to_the_last_of_them_takes_one_refusal() {
    let conn = orders();
    for (step, sql) in [
        ("keep where [day] > largest([day]) - 21", "SELECT * FROM orders WHERE day > (SELECT max(day) - 21 FROM orders)"),
        ("keep where [day] > max([day]) - 21", "SELECT * FROM orders WHERE day > (SELECT max(day) - 21 FROM orders)"),
        (
            r#"keep where [day] >= largest([day]) - 21 and [shop] is "a""#,
            "SELECT * FROM orders WHERE day >= (SELECT max(day) - 21 FROM orders) AND shop = 'a'",
        ),
        (
            "keep where [day] > largest([day]) - 21 by [customer]",
            "SELECT * FROM orders QUALIFY day > max(day) OVER (PARTITION BY customer) - 21",
        ),
        ("keep where [day] - smallest([day]) < 10", "SELECT * FROM orders WHERE day - (SELECT min(day) FROM orders) < 10"),
    ] {
        step_followed(&conn, &format!("orders then {step}"), sql);
    }
    // Where the subtraction is all that was wrong, nothing more is said.
    let alone = refusal(r#"orders then keep where [day] - 1 > to_date("2026-02-01")"#);
    assert!(alone.ends_with("The date so many days before: `days_after([day], -1)`"), "{alone}");
}

/// **A value with no name is given one, in the reader's whole step** (2026-12-26). The example
/// was an `add` over columns that the table did not have, and `summarize` refused it.
#[test]
fn a_value_with_no_name_is_given_one() {
    let conn = orders();
    for (step, sql) in [
        ("summarize average([price])", "SELECT avg(price) AS average_price FROM orders"),
        ("summarize average([price]) by [customer]", "SELECT customer, avg(price) AS average_price FROM orders GROUP BY customer"),
        ("summarize mean([price]) by [customer]", "SELECT customer, avg(price) AS average_price FROM orders GROUP BY customer"),
        ("summarize n() by [customer]", "SELECT customer, count(*) AS rows FROM orders GROUP BY customer"),
        ("summarize row_count(), [most] as largest([price]) by [shop]", "SELECT shop, count(*) AS rows, max(price) AS most FROM orders GROUP BY shop"),
        ("summarize average([price]), total([list]) by [customer]", "SELECT customer, avg(price) AS average_price, sum(list) AS total_list FROM orders GROUP BY customer"),
        ("add [price] - [list]", "SELECT *, price - list AS result FROM orders"),
        ("add [margin] is [price] - [list]", "SELECT *, price - list AS margin FROM orders"),
        ("add total([price]) by [customer]", "SELECT *, sum(price) OVER (PARTITION BY customer) AS total_price FROM orders"),
        (r#"summarize where kind is "number" by [customer]"#, "SELECT customer, avg(id) AS id, avg(price) AS price, avg(list) AS list FROM orders GROUP BY customer"),
        (r#"summarize where kind is "number", [n] as row_count() by [customer]"#, "SELECT customer, avg(id) AS id, avg(price) AS price, avg(list) AS list, count(*) AS n FROM orders GROUP BY customer"),
        // The value that belongs to the `where`, written beside it, and one that is a column of its own.
        (r#"summarize where kind is "number", largest(value)"#, "SELECT max(id) AS id, max(price) AS price, max(list) AS list FROM orders"),
        (r#"summarize where kind is "number", total([price])"#, "SELECT avg(id) AS id, avg(price) AS price, avg(list) AS list, sum(price) AS total_price FROM orders"),
        ("fill_missing [price]", "SELECT id, coalesce(price, 0) AS price, list FROM orders"),
        (r#"fill_missing [price], [customer] as "nobody""#, "SELECT id, coalesce(price, 0) AS price, list FROM orders"),
        // A call that takes a step of its own, where a name mends nothing (2026-12-27).
        (r#"summarize .agg([price], c("min", "max")) by [customer]"#, "SELECT customer, min(price) AS smallest_price, max(price) AS largest_price FROM orders GROUP BY customer"),
        ("summarize .value_counts([customer])", "SELECT customer, count(*) AS rows FROM orders GROUP BY customer"),
        (r#"add .transform(.groupby([price], "customer"), "mean")"#, "SELECT *, avg(price) OVER (PARTITION BY customer) AS result FROM orders"),
    ] {
        step_followed(&conn, &format!("orders then {step}"), sql);
    }
    // The name is one that the table does not have.
    let taken = "orders then add [average_price] as 1 then summarize average([price])";
    assert!(refusal(taken).ends_with("`summarize [average_price_2] as average([price])`"), "{}", refusal(taken));
    // A function that nobody has is told before the want of a name, which would not have mended it.
    assert!(refusal("orders then summarize foo([price])").starts_with("there is no function called `foo`. The grammar has: "));
    // What is no value at all is still told what the step takes.
    assert!(refusal("orders then summarize [prce]").contains("prce"));
}

/// **Some steps take a `where`, and the others are told the step that asks it** (2026-12-27). Whoever knows it from
/// `add` tries it in these, and was told that a step or a column is missing.
#[test]
fn a_where_in_a_step_that_takes_names_is_told_the_step_that_asks_it() {
    let conn = orders();
    let filled = |with: &str| format!("SELECT * REPLACE (coalesce(id, {with}) AS id, coalesce(price, {with}) AS price, coalesce(list, {with}) AS list) FROM orders");
    for (step, sql) in [
        (r#"drop_missing where name starts with "pri""#, "SELECT * FROM orders WHERE price IS NOT NULL".to_string()),
        (r#"drop_missing where kind is "number" and not (name is "list")"#, "SELECT * FROM orders WHERE id IS NOT NULL AND price IS NOT NULL".to_string()),
        (r#"fill_missing where kind is "number" as 5"#, filled("5")),
        (r#"fill_missing where kind is "number", 5"#, filled("5")),
        (r#"fill_missing where kind is "number""#, filled("0")),
        (r#"fill_missing where name is "price" as average(value)"#, "SELECT * REPLACE (coalesce(price, avg(price) OVER ()) AS price) FROM orders".to_string()),
        (r#"drop_duplicates where name is "customer""#, "SELECT DISTINCT customer FROM orders".to_string()),
    ] {
        step_followed(&conn, &format!("orders then {step}"), &sql);
    }
    // No step does it for these, and the message says where a `where` goes.
    for step in [r#"sort where kind is "text""#, r#"sort [price], where kind is "text""#, r#"summarize [n] as row_count() by where kind is "text""#] {
        let message = refusal(&format!("orders then {step}"));
        assert!(message.ends_with("takes columns by name, one after another. A `where` chooses columns in `pick`, `add`, `summarize`, `keep`, `rename` and `lengthen`"), "{message}");
    }
}

/// **Another library's verb is told the grammar's** (2026-12-27), and not the list of every verb there is.
#[test]
fn a_verb_of_another_library_is_told_the_grammars() {
    for (theirs, ours) in [
        ("filter", "keep"), ("select", "pick"), ("mutate", "add"), ("with_columns", "add"), ("arrange", "sort"), ("order_by", "sort"),
        ("sort_values", "sort"), ("summarise", "summarize"), ("agg", "summarize"), ("distinct", "drop_duplicates"), ("limit", "take"),
        ("head", "take"), ("tail", "take_last"), ("left_join", "join"), ("merge", "join"), ("union", "add_rows"), ("bind_rows", "add_rows"),
        ("pivot_longer", "lengthen"), ("melt", "lengthen"), ("pivot_wider", "widen"), ("fillna", "fill_missing"), ("drop_na", "drop_missing"),
        ("complete", "add_combinations"), ("rename_with", "rename"),
    ] {
        let told = format!("`{theirs}` is not one of the verbs. The grammar's word for it is `{ours}`");
        assert!(refusal(&format!("orders then {theirs} [price]")).starts_with(&told), "{theirs}");
        // A verb with nothing behind it is told the word alone.
        assert!(refusal(&format!("orders then {theirs}")).starts_with(&told), "{theirs}");
        assert!(god_core::vocabulary::VERBS.contains(&ours), "{ours}");
    }
    // Where no one verb does it, a line of the grammar's, which the engine takes once the names are the reader's.
    assert_eq!(
        refusal("orders then ungroup"),
        "`ungroup` is not one of the verbs. The groups are named in the step that works on them, so there is nothing to undo. Leave it out"
    );
    assert_eq!(refusal("orders then rowwise"), "`rowwise` is not one of the verbs. `add` works on each row by itself, so it is not needed. Leave it out");
    for theirs in ["group_by", "count", "add_count", "drop", "semi_join", "anti_join", "slice_max", "slice_min"] {
        let message = refusal(&format!("orders then {theirs} [price]"));
        let steps = line(&message).replace("[group]", "[customer]").replace("[column]", "[price]").replace("other_table", "vip");
        assert!(answers(&format!("orders then {steps}")).is_ok(), "{message}");
    }
    // A new column and its value have `as` between them, where R and Python write `=`.
    for step in ["add [x] = [price] * 2", "add [x] as 1, [y] = [price] * 2", "mutate [x] = [price] * 2", "summarize [n] = row_count()", "fill_missing [price] = 0", "rename [cost] = [price]"] {
        assert_eq!(refusal(&format!("orders then {step}")), "a column is given its value with the word `as`. Write `as` instead of `=`", "{step}");
    }
    for step in ["keep where [price] = 5", "add [x] as [price] = 5", "add [x] as when([price] > 1, 2, [list] = 5, 3)", "add [x] == 5", "join vip by [customer] = [customer]"] {
        assert!(refusal(&format!("orders then {step}")).ends_with("Write `is` instead of `=`"), "{step}");
    }
    // A word that nobody has is told them all, and a slip of the hand the nearest.
    assert!(refusal("orders then frobnicate [price]").starts_with("`frobnicate` is not one of the verbs. The verbs are: "));
    assert!(refusal("orders then sumarize [price]").contains("Did you mean `summarize`?"));
}

/// **The reader's own step comes with the word, and it does what theirs does** (2026-12-27). `filter where [price] > mean([price])` was
/// told `keep`, then of `mean`, and then that a `keep` decides one row at a time. And `inner_join` was told `join`, which keeps every row.
#[test]
fn a_step_in_another_librarys_words_is_told_whole() {
    let conn = orders();
    let each = "OVER (PARTITION BY shop)";
    for (step, sql) in [
        ("filter where [price] > 30", "SELECT * FROM orders WHERE price > 30".to_string()),
        ("filter [price] > 30", "SELECT * FROM orders WHERE price > 30".to_string()),
        ("filter where [price] > mean([price])", "SELECT * FROM orders QUALIFY price > avg(price) OVER ()".to_string()),
        ("mutate [x] as [price] * 2", "SELECT *, price * 2 AS x FROM orders".to_string()),
        ("transmute [x] as [price] * 2, [id] as [id]", "SELECT price * 2 AS x, id FROM orders".to_string()),
        ("select [id, price]", "SELECT id, price FROM orders".to_string()),
        ("select -[id]", "SELECT * EXCLUDE (id) FROM orders".to_string()),
        ("relocate [price]", "SELECT price, * EXCLUDE (price) FROM orders".to_string()),
        ("relocate [price, day]", "SELECT price, day, * EXCLUDE (price, day) FROM orders".to_string()),
        ("arrange [price] descending", "SELECT * FROM orders".to_string()),
        ("left_join vip by [customer]", "SELECT * FROM orders".to_string()),
        ("inner_join vip by [customer]", "SELECT * FROM orders WHERE customer = 'Ana'".to_string()),
        ("merge vip by [customer]", "SELECT * FROM orders WHERE customer = 'Ana'".to_string()),
        ("full_join vip by [customer]", "SELECT * FROM orders".to_string()),
        ("semi_join vip by [customer]", "SELECT * FROM orders WHERE customer = 'Ana'".to_string()),
        ("anti_join vip by [customer]", "SELECT * FROM orders WHERE customer <> 'Ana'".to_string()),
        ("semi_join vip", "SELECT * FROM orders WHERE customer = 'Ana'".to_string()),
        ("union_all orders", "SELECT * FROM orders UNION ALL SELECT * FROM orders".to_string()),
        ("count [shop]", "SELECT shop, count(*) AS rows FROM orders GROUP BY shop".to_string()),
        ("count [shop, customer]", "SELECT shop, customer, count(*) AS rows FROM orders GROUP BY shop, customer".to_string()),
        ("add_count [shop]", format!("SELECT *, count(*) {each} AS rows FROM orders")),
        ("slice_max [price], 2", "SELECT * FROM orders ORDER BY price DESC NULLS LAST LIMIT 2".to_string()),
        ("slice_max [price], 1 by [shop]", format!("SELECT * FROM orders QUALIFY rank() {} = 1", each.replace(')', " ORDER BY price DESC NULLS LAST)"))),
        ("slice_min [price], 2 without ties", "SELECT * FROM orders ORDER BY price NULLS LAST LIMIT 2".to_string()),
        ("nlargest 2, [price]", "SELECT * FROM orders ORDER BY price DESC NULLS LAST LIMIT 2".to_string()),
        ("nlargest [shop, price], 3", "SELECT * FROM orders ORDER BY shop DESC, price DESC NULLS LAST LIMIT 3".to_string()),
        ("nsmallest [shop, price], 3", "SELECT * FROM orders ORDER BY shop, price NULLS LAST LIMIT 3".to_string()),
        // dplyr reads each new column in the one behind it, and a `pick` leaves the others out.
        ("mutate [double] as [price] * 2, [more] as [double] + 1", "SELECT *, price * 2 AS double, price * 2 + 1 AS more FROM orders".to_string()),
        ("mutate [price] as [price] * 2, [more] as [price] + 1", "SELECT * REPLACE (price * 2 AS price), price * 2 + 1 AS more FROM orders".to_string()),
        ("transmute [id], [double] as [price] * 2", "SELECT id, price * 2 AS double FROM orders".to_string()),
        ("transmute [price] as [price] * 2, [more] as [price] + 1", "SELECT price * 2 AS price, price * 2 + 1 AS more FROM orders".to_string()),
        ("drop [price, list]", "SELECT * EXCLUDE (price, list) FROM orders".to_string()),
        ("drop_na [price]", "SELECT * FROM orders WHERE price IS NOT NULL".to_string()),
        ("replace_na [price] as 0", "SELECT * REPLACE (coalesce(price, 0) AS price) FROM orders".to_string()),
        ("head 3", "SELECT * FROM orders ORDER BY id LIMIT 3".to_string()),
        // A group that is worked out is a column first, and one that was given its name keeps it.
        ("count [price] > 30", "SELECT price > 30 AS key, count(*) AS rows FROM orders GROUP BY price > 30".to_string()),
        ("count [shop], [price] > 30", "SELECT shop, price > 30 AS key, count(*) AS rows FROM orders GROUP BY shop, price > 30".to_string()),
        ("group_by [shop], [dear] as [price] > 30", "SELECT shop, price > 30 AS dear, count(*) AS rows FROM orders GROUP BY shop, price > 30".to_string()),
        ("count [shop] name [orders]", "SELECT shop, count(*) AS orders FROM orders GROUP BY shop".to_string()),
        ("count [shop] value [price] descending", "SELECT shop, sum(price) AS rows FROM orders GROUP BY shop".to_string()),
        ("count [shop] value ([price] * [id])", "SELECT shop, sum(price * id) AS rows FROM orders GROUP BY shop".to_string()),
        ("slice_max [price] * [id], 2", "SELECT *, price * id AS key FROM orders ORDER BY price * id DESC NULLS LAST LIMIT 2".to_string()),
        ("slice_max [price], 1 by [shop], [customer]", "SELECT * FROM orders QUALIFY rank() OVER (PARTITION BY shop, customer ORDER BY price DESC NULLS LAST) = 1".to_string()),
    ] {
        step_followed(&conn, &format!("orders then {step}"), &sql);
        // The step stands behind another one, and one that is wrong comes after it.
        step_followed(&conn, &format!("orders then keep where [id] > 0 then {step}"), &sql);
    }
    // A value keeps what is said of it, and the whole step comes behind.
    for (step, sql) in [
        ("mutate [x] as mean([price]) by [shop]", format!("SELECT *, avg(price) {each} AS x FROM orders")),
        ("transmute [x] as mean([price])", "SELECT avg(price) OVER () AS x FROM orders".to_string()),
        ("summarise [x] as sum([price]) by [shop]", "SELECT shop, sum(price) AS x FROM orders GROUP BY shop".to_string()),
        (r#"mutate [x] as if_else([price] > 30, "big", "small")"#, "SELECT *, CASE WHEN price > 30 THEN 'big' ELSE 'small' END AS x FROM orders".to_string()),
    ] {
        let message = refusal(&format!("orders then {step}"));
        let whole = message.rsplit_once("The whole of it: `").unwrap_or_else(|| panic!("{message}")).1.trim_end_matches('`');
        let query = answers(&format!("orders then {whole}")).unwrap_or_else(|d| panic!("{message}\n{}", d.message));
        let shown = |from: &str| rows(&conn, &format!("SELECT (x)::VARCHAR FROM ({from}) ORDER BY 1"));
        assert_eq!(shown(&query), shown(&sql), "{message}");
    }
    // A rule for every name, and several columns that are filled.
    let made = |step: &str| refusal(&format!("orders then sort [id] then {step}"));
    assert!(made(r#"rename_with as paste0("x_", name)"#).ends_with(r#"The whole of it: `rename as join_text("x_", name)`"#), "{}", made(r#"rename_with as paste0("x_", name)"#));
    assert!(made("fill [price, day]").ends_with("the value above it, use `latest`: `add [price] as latest([price]), [day] as latest([day])`"), "{}", made("fill [price, day]"));
    // What the one verb leaves out is said beside it.
    for (theirs, beside) in [
        ("inner_join vip by [customer]", "is `join`, and `unmatched \"none\"` keeps only the rows with a partner: `join vip by [customer] unmatched \"none\"`"),
        ("full_join vip by [customer]", "is `join`, and `unmatched \"both\"` keeps every row of both tables: `join vip by [customer] unmatched \"both\"`"),
        ("right_join vip by [customer]", "is `join`. Keeping every row of the other table is the same join, starting from the other table"),
        ("union orders", "is `add_rows`, and `drop_duplicates` after it keeps each row once"),
        ("expand [shop, customer]", "is `add_combinations`, which keeps the table's own rows too"),
    ] {
        assert!(refusal(&format!("orders then {theirs}")).ends_with(beside), "{theirs}: {}", refusal(&format!("orders then {theirs}")));
    }
    // What is wrong in the step beside the word is told with it, and a line that would be refused is not shown.
    assert_eq!(
        refusal("orders then filter where [prce] > 30"),
        "`filter` is not one of the verbs. The grammar's word for it is `keep`. There is no column called `prce`. Did you mean `price`? The table has: id, \
         customer, shop, day, price, list, code"
    );
    assert_eq!(refusal("orders then keep where [prce] > 30 then mutate [x] as [price] * 2"), "`mutate` is not one of the verbs. The grammar's word for it is `add`");
    // The line was written for any table before it was tried: a column or a key that is not there was in it.
    for (theirs, says) in [
        ("count [shp]", "To count the rows of each group, use `summarize`. There is no column called `shp`. Did you mean `shop`?"),
        ("slice_max [prce], 3", "The largest come first after a `sort`. There is no column called `prce`. Did you mean `price`?"),
        ("drop [prce]", "To leave columns out, use `all_but`. There is no column called `prce`. Did you mean `price`?"),
        ("semi_join vip by [custmer]", "To keep the rows that have a match, use `matching`. "),
        ("fill [price]", "To give an empty cell the value above it, use `latest`. `latest(...)` reads the rows in the order they are in, and nothing has said what that order is."),
    ] {
        let message = refusal(&format!("orders then {theirs}"));
        assert!(message.contains(says), "{theirs}: {message}");
    }
    // With nothing behind it, the line shows where the reader's own columns go.
    for (theirs, line) in [
        ("group_by", "`summarize [rows] as row_count() by [group]`"),
        ("slice_max", "`sort [column] descending then take 5 with ties`"),
        ("semi_join", "`keep where matching(other_table)`"),
        ("count", "`summarize [rows] as row_count()`, with a `by` for the ones of each group"),
        ("fill", "`add [column] as latest([column])`"),
        ("fill [price] up", "For the one below, the order is turned round first: `sort [when] descending then add [price] as latest([price])`"),
        ("bfill [price]", "For the one below, the order is turned round first: `sort [when] descending then add [price] as latest([price])`"),
    ] {
        assert!(refusal(&format!("orders then {theirs}")).ends_with(line), "{theirs}: {}", refusal(&format!("orders then {theirs}")));
    }
    // A later step in their words waits for its turn.
    assert_eq!(
        refusal("orders then mutate [x] as [price] * 2 then filter where [x] > 3"),
        "`mutate` is not one of the verbs. The grammar's word for it is `add`: `add [x] as [price] * 2`"
    );
    // A host asks which tables to describe before it has their columns.
    let named = |sentence: &str| god_core::tables_named(sentence).map_err(|d| d.message);
    assert_eq!(named("orders then inner_join vip by [customer]"), Ok(vec!["orders".to_string(), "vip".to_string()]));
    assert!(named("orders then filter [price] > 30").unwrap_err().ends_with("`keep where [price] > 30`"));
    assert!(named("orders then mutate").unwrap_err().ends_with("`add`"));
}

/// **A column and what goes in its holes, one after the other** (2026-12-27): `fill_missing(price, 5)` gave the 5 to
/// another column, beside `price = price`. And pandas' `fillna(0)`, which fills every column, was told of one.
#[test]
fn a_filler_belongs_to_the_column_before_it() {
    let conn = orders();
    for (step, sql) in [
        ("fill_missing [price], 5", "SELECT * REPLACE (coalesce(price, 5) AS price) FROM orders"),
        (r#"fill_missing "price", 5"#, "SELECT * REPLACE (coalesce(price, 5) AS price) FROM orders"),
        (r#"fill_missing "price""#, "SELECT * REPLACE (coalesce(price, 0) AS price) FROM orders"),
        ("fill_missing [price], 5, [list], 7", "SELECT * REPLACE (coalesce(price, 5) AS price, coalesce(list, 7) AS list) FROM orders"),
        ("fill_missing [price], [list], 7", "SELECT * REPLACE (coalesce(price, 0) AS price, coalesce(list, 7) AS list) FROM orders"),
        ("fill_missing 5, [price]", "SELECT * REPLACE (coalesce(id, 5) AS id, coalesce(price, 0) AS price) FROM orders"),
    ] {
        step_followed(&conn, &format!("orders then {step}"), sql);
    }
    // One value and no column: a line for one column, and a line for all of its kind.
    for (step, one, every, sql) in [
        (
            "fill_missing 5",
            "fill_missing [id] as 5",
            r#"To fill every column that holds numbers: `add where kind is "number" as first_present(value, 5)`"#,
            "SELECT * REPLACE (coalesce(id, 5) AS id, coalesce(price, 5) AS price, coalesce(list, 5) AS list) FROM orders",
        ),
        (
            r#"fill_missing "nobody""#,
            r#"fill_missing [customer] as "nobody""#,
            r#"To fill every column that holds text: `add where kind is "text" as first_present(value, "nobody")`"#,
            "SELECT * REPLACE (coalesce(customer, 'nobody') AS customer, coalesce(shop, 'nobody') AS shop, coalesce(code, 'nobody') AS code) FROM orders",
        ),
    ] {
        let message = refusal(&format!("orders then {step}"));
        assert!(message.ends_with(&format!(": `{one}`. {every}")), "{message}");
        let query = answers(&format!("orders then {}", every.split('`').nth(1).expect("a line"))).expect("the line runs");
        let sorted = |from: &str| rows(&conn, &format!("SELECT x::VARCHAR FROM ({from}) AS x ORDER BY 1"));
        assert_eq!(sorted(&query), sorted(sql), "{message}");
    }
    // With one column of that kind there is nothing more to say.
    assert!(refusal("orders then pick [customer, price] then fill_missing 5").ends_with(": `fill_missing [price] as 5`"));
}

/// **How many rows each value has is a step of its own** (2026-12-26): pandas' `value_counts`.
#[test]
fn a_count_of_each_value_is_told_its_step() {
    let conn = orders();
    for (step, sql) in [
        ("summarize [x] as .value_counts([customer])", "SELECT customer, count(*) AS rows FROM orders GROUP BY customer ORDER BY rows DESC"),
        ("summarize [x] as .value_counts([customer]) by [shop]", "SELECT shop, customer, count(*) AS rows FROM orders GROUP BY shop, customer ORDER BY rows DESC"),
    ] {
        step_followed(&conn, &format!("orders then {step}"), sql);
    }
}

/// **A column's name is asked in the same words as a column** (2026-12-26): `name.startswith("q")`
/// inside a `where`, and `name.lower()` in a `rename`.
#[test]
fn a_question_of_a_name_in_another_librarys_words_is_told_the_grammars() {
    for (step, called, wanted) in [
        ("pick where .startswith(name, \"pri\")", ".startswith(name, \"pri\")", "price"),
        ("pick where .isin(name, c(\"price\", \"list\"))", ".isin(name, c(\"price\", \"list\"))", "price, list"),
        ("pick where grepl(\"^pri\", name)", "grepl(\"^pri\", name)", "price"),
        ("pick [price] then rename as .upper(name)", ".upper(name)", "PRICE"),
        ("pick [price] then rename as toupper(name)", "toupper(name)", "PRICE"),
        ("pick [price] then rename as .replace(name, \"pri\", \"spi\")", ".replace(name, \"pri\", \"spi\")", "spice"),
    ] {
        let sentence = format!("orders then {step}");
        let message = refusal(&sentence);
        let mended = sentence.replace(called, &line(&message));
        let columns = god_core::compile_tables(&mended, &schema(), &others(), "sql").unwrap_or_else(|d| panic!("{mended}\n  {}", d.message)).schema.names();
        assert_eq!(columns.join(", "), wanted, "{sentence}\n  {message}\n  became {mended}");
    }
}

/// A method with too few values in it is told what the word takes, and not its own words again.
#[test]
fn a_method_with_too_few_values_is_told_what_it_takes() {
    for (called, said) in [
        (".days_between([day])", "`days_between` is a function, not a method of a column. It takes the date it starts, and the date it ends"),
        (".row_count([price])", "`row_count` is a function of its own, not a method of a column: `row_count()`"),
    ] {
        assert_eq!(refusal(&format!("orders then add [x] as {called}")), said);
    }
}

/// **dplyr's `across`, `if_any` and `if_all` are told `where` and its two questions, with the
/// columns that the reader chose** (2026-12-26). R's binding hands them on in this form.
#[test]
fn a_rule_over_many_columns_keeps_the_readers_columns() {
    let conn = orders();
    for (step, sql) in [
        (r#"summarize across(name is in {"price", "list"}, average(value)) by [customer]"#, "SELECT customer, avg(price) AS price, avg(list) AS list FROM orders GROUP BY customer"),
        (r#"summarize across(name is in {"price", "list"}, mean(value), name = "{name}_mean") by [customer]"#, "SELECT customer, avg(price) AS price_mean, avg(list) AS list_mean FROM orders GROUP BY customer"),
        (r#"add across(name is in {"price", "list"}, round(value, 0))"#, "SELECT id, round(price, 0) AS price, round(list, 0) AS list FROM orders"),
    ] {
        step_followed(&conn, &format!("orders then {step}"), sql);
    }
    for (asked, kept) in [
        (r#"if_any(name is in {"price", "list"}, value > 50)"#, "price > 50 OR list > 50"),
        (r#"if_all(name is in {"price", "list"}, value > 20)"#, "price > 20 AND list > 20"),
        (r#"if_any(name is in {"price", "list"}, value is missing)"#, "price IS NULL OR list IS NULL"),
    ] {
        let sentence = format!("orders then keep where {asked}");
        let example = line(&refusal(&sentence));
        let query = answers(&format!("orders then keep where {example}")).unwrap_or_else(|d| panic!("{example}\n{}", d.message));
        assert_eq!(
            rows(&conn, &format!("SELECT id::VARCHAR FROM ({query}) ORDER BY id")),
            rows(&conn, &format!("SELECT id::VARCHAR FROM orders WHERE {kept} ORDER BY id")),
            "{sentence}\n  {example}"
        );
    }
}

/// The steps that keep one row of each value, as dplyr's `distinct(.keep_all = TRUE)` and pandas'
/// `drop_duplicates(keep=)` do, each run.
#[test]
fn one_row_of_each_value_is_told_the_steps_that_keep_it() {
    let conn = orders();
    let first = "QUALIFY row_number() OVER (PARTITION BY customer ORDER BY day) = 1";
    let last = "QUALIFY row_number() OVER (PARTITION BY customer ORDER BY day DESC) = 1";
    for (called, sql) in [
        ("drop_duplicates [customer]", first),
        ("drop_duplicates [customer] keep_all yes", first),
        (r#"drop_duplicates [customer] keep "last""#, last),
        ("drop_duplicates [customer] keep no", "QUALIFY count(*) OVER (PARTITION BY customer) = 1"),
    ] {
        step_followed(&conn, &format!("orders then sort [day] then {called}"), &format!("SELECT * FROM orders {sql}"));
    }
}

/// **A line keeps the reader's own `by`, and says no other** (2026-12-26). It wrote `by [g]`
/// for the reader to fill in, or left the `by` out, and then each row was asked against the
/// whole table.
#[test]
fn a_line_asks_the_readers_own_group() {
    let conn = orders();
    let own = "OVER (PARTITION BY customer)";
    for (step, kept) in [
        ("keep where [price] > average([price])", "price > avg(price) OVER ()".to_string()),
        ("keep where [price] > average([price]) by [customer]", format!("price > avg(price) {own}")),
        ("keep where [price] is largest([price]) by [customer]", format!("price = max(price) {own}")),
        ("keep where row_count() > 1 by [customer]", format!("count(*) {own} > 1")),
        ("keep where [price] >= average([price]) and [list] < largest([list]) by [customer]", format!("price >= avg(price) {own} AND list < max(list) {own}")),
        ("keep where rank([price] descending) <= 1 by [customer]", format!("price = max(price) {own}")),
        ("keep where rank([price] descending) <= 2", "price >= 50".to_string()),
        ("keep where any([price] > 45) by [customer]", format!("max(price) {own} > 45")),
        ("keep where all([price] > 20) by [customer]", format!("min(price) {own} > 20")),
    ] {
        let sentence = format!("orders then {step}");
        let message = refusal(&sentence);
        let mended = mended(&sentence, "", &line(&message));
        assert!(mended.contains(" by [customer]") == step.contains(" by [customer]"), "{sentence}\n  {message}");
        let query = answers(&mended).unwrap_or_else(|d| panic!("{sentence}\n  became {mended}\n  {}", d.message));
        assert_eq!(
            rows(&conn, &format!("SELECT id::VARCHAR FROM ({query}) ORDER BY id")),
            rows(&conn, &format!("SELECT id::VARCHAR FROM (SELECT id, ({kept}) AS keep FROM orders) WHERE keep ORDER BY id")),
            "{sentence}\n  became {mended}"
        );
    }
    // A hole filled from its own group, and the last value carried down it.
    for (step, price) in [
        ("fill_missing [price] as average([price]) by [customer]", "coalesce(price, avg(price) OVER (PARTITION BY customer))"),
        ("fill_missing [price] as average([price])", "coalesce(price, avg(price) OVER ())"),
        ("fill_missing [price] as previous([price]) by [customer]", "coalesce(price, last_value(price IGNORE NULLS) OVER (PARTITION BY customer ORDER BY day))"),
        ("fill_missing [price] as previous([list])", "coalesce(price, lag(list) OVER (ORDER BY day))"),
        ("fill_missing [price] as following([price])", "coalesce(price, lead(price) OVER (ORDER BY day))"),
    ] {
        let sentence = format!("orders then {step}");
        let mended = mended(&sentence, "", &line(&refusal(&sentence)));
        let query = answers(&mended).unwrap_or_else(|d| panic!("{sentence}\n  became {mended}\n  {}", d.message));
        assert_eq!(
            rows(&conn, &format!("SELECT price::VARCHAR FROM ({query}) ORDER BY id")),
            rows(&conn, &format!("SELECT ({price})::DOUBLE::VARCHAR FROM orders ORDER BY id")),
            "{sentence}\n  became {mended}"
        );
    }
}

/// **A line makes no column that the table has already** (2026-12-26). `[n]` in the line
/// took the place of the reader's own `[n]`, and the answer held a count under its name.
#[test]
fn a_line_makes_a_column_of_a_new_name() {
    let columns = [("n", Type::Number), ("v", Type::Number), ("t", Type::Number), ("place", Type::Number), ("before", Type::Number), ("day", Type::Date), ("g", Type::Text)];
    let table = Schema::new(columns);
    for sentence in [
        "taken then keep where [n] > average([n])",
        "taken then keep where rank([place]) <= 2",
        "taken then sort [day] then keep where [n] > previous([n])",
        "taken then fill_missing [v] as average([v])",
        "taken then summarize [x] as total(rank([t]))",
        "taken then sort [day] then summarize [x] as average([t] - previous([t])) by [g]",
        "taken then add [x] as rolling(average([v] * 2), 3)",
        "taken then widen name [g], value rank([n])",
        "taken then keep where any([n] > 3) by [g]",
    ] {
        let Err(refused) = compile_tables(sentence, &table, &Tables::default(), "sql") else { panic!("{sentence} answered") };
        let line = line(&refused.message);
        for made in line.split("add [").skip(1).map(|rest| &rest[..rest.find(']').expect("a name")]) {
            assert!(!columns.iter().any(|(name, _)| *name == made), "{sentence}\n  {}", refused.message);
        }
        let mended = mended(sentence, "", &line);
        assert!(compile_tables(&mended, &table, &Tables::default(), "sql").is_ok(), "{sentence}\n  became {mended}");
    }
}

/// **`take 1` takes the first row**, and the line sorts from the first (2026-12-26). It
/// sorted from the last, and gave each customer's latest order for the reader's first.
#[test]
fn a_take_is_told_the_order_it_reads() {
    let conn = orders();
    for (step, id) in [("take 1 by [customer]", "arg_min(id, day)"), ("take_last 1 by [customer]", "arg_max(id, day)")] {
        let sentence = format!("orders then {step}");
        let query = answers(&mended(&sentence, "", &line(&refusal(&sentence)))).expect("answers");
        assert_eq!(
            rows(&conn, &format!("SELECT id::VARCHAR FROM ({query}) ORDER BY id")),
            rows(&conn, &format!("SELECT {id}::VARCHAR FROM orders GROUP BY customer ORDER BY {id}")),
        );
    }
}

/// **A `matching` beside another question keeps its `not`** (2026-12-26), and a value beside
/// `or` is one more value of the question before it.
#[test]
fn a_condition_split_in_two_keeps_what_it_asked() {
    let conn = orders();
    for (condition, kept) in [
        ("matching(vip, by [customer]) and [price] > 35", "customer = 'Ana' AND price > 35"),
        ("not matching(vip, by [customer]) and [price] > 35", "customer <> 'Ana' AND price > 35"),
        ("[price] > 35 and not matching(vip, by [customer])", "customer <> 'Ana' AND price > 35"),
        (r#"[customer] is "Ana" or "Ben""#, "customer IN ('Ana', 'Ben')"),
        (r#"[customer] is "Ana" or "Ben" or "Cem""#, "customer IN ('Ana', 'Ben', 'Cem')"),
        (r#"[customer] is not "Ana" and "Ben""#, "customer NOT IN ('Ana', 'Ben')"),
        (r#"[price] > 35 and [customer] is "Ana" or "Ben""#, "price > 35 AND customer IN ('Ana', 'Ben')"),
        (r#"[customer] is in {"Ana"} or "Ben""#, "customer IN ('Ana', 'Ben')"),
        (r#"[code] contains "A" or "K""#, "code LIKE '%A%' OR code LIKE '%K%'"),
        (r#"[price] is 10 or missing"#, "price = 10 OR price IS NULL"),
        ("[price] or [list] > 50", "price > 50 OR list > 50"),
        ("[price] and [list] > 50", "price > 50 AND list > 50"),
    ] {
        let sentence = format!("orders then keep where {condition}");
        let mended = mended(&sentence, condition, &line(&refusal(&sentence)));
        let query = answers(&mended).unwrap_or_else(|d| panic!("{sentence}\n  became {mended}\n  {}", d.message));
        assert_eq!(
            rows(&conn, &format!("SELECT id::VARCHAR FROM ({query}) ORDER BY id")),
            rows(&conn, &format!("SELECT id::VARCHAR FROM orders WHERE {kept} ORDER BY id")),
            "{sentence}\n  became {mended}"
        );
    }
}

/// **A column given two names keeps both** (2026-12-26). It was a panic: the engine stopped
/// with its own words, and a package showed the reader a line of Rust.
#[test]
fn a_column_named_twice_is_told_how_to_have_two() {
    let conn = orders();
    let sentence = "orders then rename [net] as [price], [gross] as [price]";
    let query = answers(&mended(sentence, "", &line(&refusal(sentence)))).expect("answers");
    assert_eq!(rows(&conn, &format!("SELECT net::VARCHAR FROM ({query}) ORDER BY id")), rows(&conn, "SELECT price::VARCHAR FROM orders ORDER BY id"));
    assert_eq!(rows(&conn, &format!("SELECT gross::VARCHAR FROM ({query}) ORDER BY id")), rows(&conn, "SELECT price::VARCHAR FROM orders ORDER BY id"));
}

/// The names of a query's columns, in their order.
fn columns_of(conn: &Connection, query: &str) -> String {
    rows(conn, &format!("SELECT column_name FROM (DESCRIBE {query})")).join(" ")
}

/// The reader's sentence with the line in place of its last step, as SQL.
fn last_step_mended(sentence: &str) -> String {
    let message = refusal(sentence);
    let mended = format!("{} then {}", &sentence[..sentence.rfind(" then ").expect("a step")], line(&message).trim_start_matches("then "));
    answers(&mended).unwrap_or_else(|d| panic!("{sentence}\n  {message}\n  became {mended}\n  {}", d.message))
}

/// **A line holds every part of the list that it answers** (2026-12-27). Each part was told where it stood, so
/// `pick(-day, -list)` was told `pick(all_but(day))`, which keeps `list`. Beside each is what dplyr's `select` gives.
#[test]
fn a_line_holds_every_part_of_a_list() {
    let conn = orders();
    for (step, kept) in [
        ("pick -[day], -[list]", "id customer shop price code"),
        ("pick not [day], not [list]", "id customer shop price code"),
        ("pick -([day, list])", "id customer shop price code"),
        ("pick all_but ([day, list])", "id customer shop price code"),
        ("pick ([price, list])", "price list"),
        ("pick [id], ([price, list])", "id price list"),
        ("pick ([price, list]), [id]", "price list id"),
        (r#"pick [id], name starts with "c""#, "id customer code"),
        (r#"pick name starts with "c", [id]"#, "customer code id"),
        (r#"pick name starts with "c", -[code]"#, "customer"),
        (r#"pick -(name starts with "c")"#, "id shop day price list"),
        (r#"pick name starts with "c", name ends with "t""#, "customer code list"),
        (r#"pick [id], kind is "number", -[price]"#, "id list"),
        ("pick run ([shop, day, price])", "shop day price"),
        ("pick -run ([shop, day, price])", "id customer list code"),
        ("pick [price], everything", "price id customer shop day list code"),
        ("pick everything, -[day]", "id customer shop price list code"),
        ("pick everything, [price]", "id customer shop day list code price"),
        // `pick` keeps what it names, so there is nothing to leave out.
        (r#"pick [id], -(name starts with "c")"#, "id"),
        // Each part has its say after the one before it.
        (r#"pick -(name starts with "c"), [code]"#, "id shop day price list code"),
        (r#"pick -(name starts with "c"), [shop]"#, "id shop day price list"),
        (r#"pick -(kind is "number"), [price]"#, "customer shop day code price"),
        (r#"pick [id], [code], -(name starts with "c")"#, "id"),
        (r#"pick [id], -(name starts with "c"), [code]"#, "id code"),
    ] {
        let sentence = format!("orders then {step}");
        assert_eq!(columns_of(&conn, &last_step_mended(&sentence)), kept, "{step}: {}", refusal(&sentence));
    }
    let long = |name: &str, value: &str| format!("SELECT id, 'price' AS {name}, price AS {value} FROM orders UNION ALL SELECT id, 'list', list FROM orders");
    for (step, sql) in [
        ("lengthen ([price, list])", long("name", "value")),
        ("lengthen [price], ([list])", long("name", "value")),
        ("lengthen -[id], -[customer], -[shop], -[day], -[code]", long("name", "value")),
        ("lengthen all_but ([id, customer, shop, day, code])", long("name", "value")),
        (r#"lengthen [price], name starts with "l""#, long("name", "value")),
        (r#"lengthen kind is "number", -[id]"#, long("name", "value")),
        (r#"lengthen ([price, list]) as name "what", value [much]"#, long("what", "much")),
        ("drop_missing ([price, list])", "SELECT * FROM orders WHERE price IS NOT NULL AND list IS NOT NULL".to_string()),
        ("drop_missing [price], ([list])", "SELECT * FROM orders WHERE price IS NOT NULL AND list IS NOT NULL".to_string()),
        (r#"drop_missing [price], name starts with "l""#, "SELECT * FROM orders WHERE price IS NOT NULL AND list IS NOT NULL".to_string()),
        ("drop_missing -[price]", "SELECT * FROM orders WHERE list IS NOT NULL".to_string()),
        ("add_combinations ([customer, shop])", "SELECT customer, shop, id FROM (FROM (SELECT DISTINCT customer FROM orders) CROSS JOIN (SELECT DISTINCT shop FROM orders)) LEFT JOIN orders USING (customer, shop)".to_string()),
        ("drop_duplicates ([customer], [shop])", "SELECT * FROM orders WHERE id IN (SELECT arg_min(id, day) FROM orders GROUP BY customer, shop)".to_string()),
        ("drop_duplicates -[id], -[day], -[price], -[list], -[code]", "SELECT DISTINCT customer, shop FROM orders".to_string()),
    ] {
        step_followed(&conn, &format!("orders then {step}"), &sql);
    }
}

/// **A key that is worked out is a column first, and every other key stays** (2026-12-27): `by = c(shop, month(day))` was told
/// to group by the month alone, and `sort(price / list, desc = TRUE)` to put the smallest first.
#[test]
fn a_computed_key_keeps_the_keys_beside_it() {
    let conn = orders();
    for (step, order) in [
        ("sort [price] / [list]", "price / list NULLS LAST"),
        ("sort [price] / [list] descending", "price / list DESC NULLS LAST"),
        ("sort [price] / [list] missing first", "price / list NULLS FIRST"),
        ("sort [customer], [price] / [list] descending missing first", "customer NULLS FIRST, price / list DESC NULLS FIRST, id"),
        ("sort [shop] descending, month([day]), [price]", "shop DESC, month(day), price NULLS LAST"),
        ("sort ([shop]) descending, ([price])", "shop DESC, price NULLS LAST"),
    ] {
        let query = last_step_mended(&format!("orders then {step}"));
        assert_eq!(rows(&conn, &format!("SELECT id::VARCHAR FROM ({query})")), rows(&conn, &format!("SELECT id::VARCHAR FROM orders ORDER BY {order}")), "{step}");
    }
    for (sentence, sql) in [
        ("orders then summarize [n] as row_count() by [shop], month([day])", "SELECT shop, count(*) AS n FROM orders GROUP BY shop, month(day)"),
        ("orders then summarize [n] as row_count() by month([day])", "SELECT count(*) AS n FROM orders GROUP BY month(day)"),
        ("orders then summarize [n] as row_count() by [shop], [when] as month([day])", "SELECT shop, count(*) AS n FROM orders GROUP BY shop, month(day)"),
        ("orders then summarize [n] as row_count() by month([day]), weekday([day]), [shop]", "SELECT shop, count(*) AS n FROM orders GROUP BY month(day), isodow(day), shop"),
        ("orders then add [t] as total([price]) by [shop], month([day])", "SELECT id, sum(price) OVER (PARTITION BY shop, month(day)) AS t FROM orders"),
        ("orders then sort [price] then take 1 by month([day])", "SELECT arg_min(id, price) AS id FROM orders GROUP BY month(day)"),
        ("orders then summarize [n] as row_count() by .dt.month([day]), [shop]", "SELECT shop, count(*) AS n FROM orders GROUP BY month(day), shop"),
        ("orders then add [r] as rank([price] - [list] descending)", "SELECT id, CASE WHEN price - list IS NOT NULL THEN rank() OVER (ORDER BY price - list DESC NULLS LAST) END AS r FROM orders"),
        ("orders then add [r] as min_rank([list] - [price])", "SELECT id, CASE WHEN list - price IS NOT NULL THEN rank() OVER (ORDER BY list - price NULLS LAST) END AS r FROM orders"),
    ] {
        step_followed(&conn, sentence, sql);
    }
    for (step, but) in [("summarize [n] as row_count() by -[shop]", "`[shop]`"), ("take 1 by [day], all_but [shop, code]", "`[shop]` and `[code]`")] {
        assert!(refusal(&format!("orders then {step}")).contains(&format!("has no word for every column but {but}")), "{step}");
    }
}

/// **One refusal for what one step cannot hold** (2026-12-27): a value made in the step that reads it, a question beside a
/// group's answer, and a `matching` beside one. The line kept a part of each, and ran.
#[test]
fn a_line_keeps_every_question_and_every_value() {
    let conn = orders();
    for (sentence, sql) in [
        ("orders then summarize [t] as total([price]), [avg] as [t] / row_count() by [shop]", "SELECT shop, sum(price) AS t, sum(price) / count(*) AS avg FROM orders GROUP BY shop"),
        ("orders then summarize [hi] as largest([price]), [gap] as [hi] - smallest([price]) by [shop]", "SELECT shop, max(price) AS hi, max(price) - min(price) AS gap FROM orders GROUP BY shop"),
        ("orders then summarize [a] as total([price]), [b] as [a] / 2, [c] as [b] + unique_count([customer]) by [shop]", "SELECT shop, sum(price) AS a, sum(price) / 2 AS b, sum(price) / 2 + count(DISTINCT customer) AS c FROM orders GROUP BY shop"),
        ("orders then add [t] as total([price]), [avg] as [t] / row_count() by [shop]", "SELECT id, sum(price) OVER w AS t, sum(price) OVER w / count(*) OVER w AS avg FROM orders WINDOW w AS (PARTITION BY shop)"),
        ("orders then add [t] as [price] * 2, [share] as [t] / total([t]) by [shop]", "SELECT id, price * 2 AS t, price / sum(price) OVER (PARTITION BY shop) AS share FROM orders"),
        ("orders then keep where [price] > average([price]) and [list] > 60 by [shop]", "SELECT * FROM (FROM orders QUALIFY price > avg(price) OVER (PARTITION BY shop)) WHERE list > 60"),
        ("orders then keep where matching(vip, by [customer]) and [price] > average([price])", "SELECT * FROM orders WHERE customer = 'Ana' AND price > (SELECT avg(price) FROM orders)"),
        ("orders then keep where [price] > average([price]) and not matching(vip, by [customer])", "SELECT * FROM orders WHERE customer <> 'Ana' AND price > (SELECT avg(price) FROM orders)"),
        ("orders then summarize [t] as total([price]), [group_by] as [shop]", "SELECT shop, sum(price) AS t FROM orders GROUP BY shop"),
        ("orders then summarize [t] as total([price]), [group_by] as c([shop], [customer])", "SELECT shop, customer, sum(price) AS t FROM orders GROUP BY shop, customer"),
        ("orders then sort [day] then add [gap] as [day] - previous([day])", "SELECT id, day - lag(day) OVER (ORDER BY day) AS gap FROM orders"),
        ("orders then sort [day] then add [gap] as as.numeric([day] - lag([day])) by [shop]", "SELECT id, day - lag(day) OVER (PARTITION BY shop ORDER BY day) AS gap FROM orders"),
        ("orders then summarize [shops] as unique([shop])", "SELECT DISTINCT shop FROM orders"),
    ] {
        step_followed(&conn, sentence, sql);
    }
}

/// **A question is 1 or 0 in a sum, and stays in its own parentheses** (2026-12-27): pandas' `(price > 35).mul(list)` was told
/// `price > 35 * list`, which asks another question of each row.
#[test]
fn a_question_in_a_sum_stays_a_question() {
    let conn = orders();
    for (called, sql) in [
        (".mul(([price] > 35), [list])", "(price > 35)::INT * list"),
        (".mul([list], ([price] > 35))", "(price > 35)::INT * list"),
        (".add([list], ([price] > 35))", "(price > 35)::INT + list"),
        (".mul(.gt([price], 35), [list])", "(price > 35)::INT * list"),
        (".mul((([price] > 35) or ([list] > 20)), [id])", "(price > 35 OR list > 20)::INT * id"),
        (".sum(.mul(([price] > 35), [list]))", "sum((price > 35)::INT * list) OVER ()"),
        ("weighted.mean(([price] > 35), [id])", "sum((price > 35)::INT * id) OVER () / sum(CASE WHEN price IS NOT NULL THEN id END) OVER ()"),
        ("replace([price], is.na([price]), 0)", "coalesce(price, 0)"),
        ("replace([price], [price] > 35, 35)", "CASE WHEN price > 35 THEN 35 ELSE price END"),
        ("as.integer([price] / 7)", "CASE WHEN price < 0 THEN ceil(price / 7) ELSE floor(price / 7) END"),
        ("max(unique([list]))", "max(list) OVER ()"),
    ] {
        let sentence = format!("orders then add [x] as {called}");
        if ["then ", "add "].iter().any(|step| line(&refusal(&sentence)).starts_with(step)) {
            step_followed(&conn, &sentence, &format!("SELECT id, {sql} AS x FROM orders"));
        } else {
            followed(&conn, &sentence, called, &format!("SELECT {sql} AS x FROM orders ORDER BY id"));
        }
    }
}

/// **A comparison beside a question, with no parentheses of its own** (2026-12-27). Python and Julia read `&` before `>`, so
/// `price > 20 & list < 60` arrives as `price > (20 & list) < 60`, and each half was told a question that was not asked.
#[test]
fn a_comparison_beside_a_question_is_told_its_parentheses() {
    let conn = orders();
    for (asked, sql) in [
        ("[price] > (20 and [list] < 60)", "price > 20 AND list < 60"),
        ("[price] > (45 or [customer] is \"Cem\")", "price > 45 OR customer = 'Cem'"),
        ("([price] is missing and [list]) > 20", "price IS NULL AND list > 20"),
        ("([customer] is \"Ana\" or [price] is missing and [list]) > 20", "customer = 'Ana' OR (price IS NULL AND list > 20)"),
        ("[price] > ([id] and not ([list] is missing))", "price > id AND list IS NOT NULL"),
        // What is left beside the sign is no question either.
        ("[price] > (20 and [list])", "price > 20 AND list > 20"),
        (r#"[customer] is ("Ana" or "Cem")"#, "customer IN ('Ana', 'Cem')"),
    ] {
        followed(&conn, &format!("orders then sort [id] then add [x] as {asked}"), asked, &format!("SELECT {sql} AS x FROM orders ORDER BY id"));
    }
    assert!(refusal("orders then keep where [price] > (20 and [list] < 60)").starts_with("`and` is read before `>`, so each comparison needs its own parentheses"));
}

/// **Two kinds that do not meet are told the line that makes them one** (2026-12-27), where they were told to convert one.
#[test]
fn two_kinds_are_told_the_line_that_makes_them_one() {
    let conn = orders();
    for (called, sql) in [
        (r#"[price] is "10""#, "price = 10"),
        ("[code] is 3", "code = '3'"),
        (r#"[price] is in {"10", "40"}"#, "price IN (10, 40)"),
        (r#"when([price] > 35, [price], otherwise "low")"#, "CASE WHEN price > 35 THEN price::INT::VARCHAR ELSE 'low' END"),
        (r#"when([price] > 35, "high", otherwise 0)"#, "CASE WHEN price > 35 THEN 'high' ELSE '0' END"),
        (r#"first_present([price], "none")"#, "coalesce(price::INT::VARCHAR, 'none')"),
    ] {
        followed(&conn, &format!("orders then sort [id] then add [x] as {called}"), called, &format!("SELECT {sql} AS x FROM orders ORDER BY id"));
    }
    step_followed(&conn, r#"orders then fill_missing [price] as "none""#, "SELECT * REPLACE (coalesce(price::INT::VARCHAR, 'none') AS price) FROM orders");
}

/// **A length of time beside a date is a number of days** (2026-12-27), and so is what stands between two dates. A date and a
/// time was told `days_after([at], 30)`, which was refused when it was pasted.
#[test]
fn a_length_of_time_is_told_in_days() {
    let conn = orders();
    let trips = trips(&conn);
    let asked = |sentence: &str| compile_tables(sentence, &trips, &others(), "sql").map(|compiled| compiled.text);
    let told = |sentence: &str| asked(sentence).expect_err(sentence).message;
    for (called, sql) in [
        ("[day] + days(30)", "day + 30"),
        ("days(3) + [day]", "day + 3"),
        ("[day] - weeks(2)", "day - 14"),
        ("[day] + days([n])", "day + n::INT"),
        ("[day] + pd.Timedelta(days = 30)", "day + 30"),
        ("[day] + [n] * pd.Timedelta(days = 1)", "day + n::INT"),
        ("[began] + days(30)", "began::DATE + 30"),
        ("[began] + 7", "began::DATE + 7"),
        // A month has no fixed number of days, and the message says so.
        ("[day] + months(1)", "day + 30"),
        ("[day] - years(1)", "day - 365"),
        ("[due] - [day]", "due - day"),
        ("[due] - [day] > 5", "due - day > 5"),
        ("[due] - [day] > days(5)", "due - day > 5"),
        ("([until] - [began]) / pd.Timedelta(days = 1)", "until::DATE - began::DATE"),
        ("mean([due] - [day])", "avg(due - day) OVER ()"),
        (r#"ifelse([due] - [day] > 5, "late", "on time")"#, "CASE WHEN due - day > 5 THEN 'late' ELSE 'on time' END"),
        (".dt.days([due] - [day])", "due - day"),
        (r#".dt.to_period([day], "M")"#, "date_trunc('month', day)::DATE"),
        ("yearmonth([day])", "date_trunc('month', day)::DATE"),
        (r#"floor([day], "month")"#, "date_trunc('month', day)::DATE"),
        ("firstdayofweek([day])", "date_trunc('week', day)::DATE"),
        (r#"floor_date([day], "quarter")"#, "date_trunc('quarter', day)::DATE"),
    ] {
        let sentence = format!("trips then sort [id] then add [x] as {called}");
        let message = told(&sentence);
        let mended = mended(&sentence, called, &line(&message));
        let query = asked(&mended).unwrap_or_else(|d| panic!("{sentence}\n  {message}\n  became {mended}\n  {}", d.message));
        let shown = |from: &str| rows(&conn, &format!("SELECT x::VARCHAR FROM ({from})"));
        assert_eq!(shown(&query), shown(&format!("SELECT {sql} AS x FROM trips ORDER BY id")), "{sentence}\n  {message}\n  became {mended}");
    }
    for (called, says) in [
        ("[day] + months(1)", "a month has 28 to 31 of them"),
        ("[began] + days(30)", "with the time of day left out"),
        ("[until] - [began]", "For the calendar days between them, with the time of day dropped"),
        (".dt.total_seconds([until] - [began])", "The grammar counts whole days, with `days_between`, and has no word for seconds"),
        (r#"difftime([until], [began], units = "hours")"#, "The grammar counts whole days, with `days_between`, and has no word for hours"),
        ("[began] + hours(2)", "The grammar counts time in whole days"),
    ] {
        let message = told(&format!("trips then add [x] as {called}"));
        assert!(message.contains(says), "{called}: {message}");
    }
}

/// **Columns as a bank, a spreadsheet or a timing system writes them** (2026-12-27). Each line here ran and answered something else:
/// three dots for one, a time with its clock where the day was asked for, the whole title for its first word.
/// **What a column holds is known while `by` is read** (2026-12-27): with nothing known, a time was grouped by its minute, and
/// `days_after` was told of a time, which it refuses. A column that the sentence makes over holds what it was made.
#[test]
fn a_value_in_by_fits_its_column() {
    let schema = Schema::new([("id", Type::Number), ("at", Type::Timestamp), ("day", Type::Date)]);
    for (asked, line) in [
        (r#"d then summarize [n] as row_count() by format([at], "%Y-%m-%d")"#, "then add [key] as to_text(to_date([at])) then summarize [n] as row_count() by [key]"),
        (r#"d then summarize [n] as row_count() by format([day], "%Y-%m-%d")"#, "then add [key] as to_text([day]) then summarize [n] as row_count() by [key]"),
        (r#"d then summarize [n] as row_count() by floor_date([at], "month")"#, "then add [key] as days_after(to_date([at]), 1 - day(to_date([at]))) then summarize [n] as row_count() by [key]"),
        (r#"d then summarize [n] as row_count() by floor_date([day], "month")"#, "then add [key] as days_after([day], 1 - day([day])) then summarize [n] as row_count() by [key]"),
        (r#"d then add [at] as to_date([at]) then summarize [n] as row_count() by format([at], "%Y-%m-%d")"#, "then add [key] as to_text(to_date([at])) then summarize [n] as row_count() by [key]"),
    ] {
        let message = god_core::compile(asked, &schema, "god").map(|compiled| compiled.text).expect_err(asked).message;
        assert!(message.contains(&format!("`{line}`")), "{asked}: {message}");
        let steps = &asked[..asked.rfind(" then summarize").expect("its last step")];
        assert!(god_core::compile(&format!("{steps} {line}"), &schema, "sql").is_ok(), "{steps} {line}");
    }
}

#[test]
fn texts_and_dates_as_a_bank_writes_them() {
    let conn = Connection::open_in_memory().expect("an in-memory database");
    conn.execute_batch(
        "CREATE TABLE bank (id DOUBLE, height VARCHAR, note VARCHAR, flat VARCHAR, \"at\" TIMESTAMP, day DATE, amount DOUBLE, open BOOLEAN);
         INSERT INTO bank VALUES
             (1, '1,72', 'the old River', '20261203', '2026-12-04 08:15:00', '2026-12-04', 3, true),
             (2, '1.8', 'x-y', '20270115', '2026-12-05 09:15:00', '2026-12-05', 150, false),
             (3, '2', 'a b-c d', '20260201', '2026-12-06 08:15:00', '2026-12-06', 100, true),
             (4, '1,5', 'River', '20260228', '2027-02-01 00:00:00', '2027-02-01', -4, NULL),
             (5, NULL, NULL, NULL, NULL, NULL, NULL, true);",
    )
    .expect("the bank's table");
    let bank = Schema::new([
        ("id", Type::Number),
        ("height", Type::Text),
        ("note", Type::Text),
        ("flat", Type::Text),
        ("at", Type::Timestamp),
        ("day", Type::Date),
        ("amount", Type::Number),
        ("open", Type::Truth),
    ]);
    let asked = |sentence: &str| compile_tables(sentence, &bank, &others(), "sql").map(|compiled| compiled.text);
    let told = |sentence: &str| asked(sentence).expect_err(sentence).message;
    let last_day = "last_day(day)";
    for (called, sql) in [
        (r#"sub(",", ".", [height])"#, "replace(height, ',', '.')"),
        (r#"gsub("-", ".", [note])"#, "replace(note, '-', '.')"),
        (r#"gsub("-", " + ", [note])"#, "replace(note, '-', ' + ')"),
        (r#"gsub("[.]", "-", [height])"#, "replace(height, '.', '-')"),
        (r#"gsub("[[:space:]]", "", [note])"#, "replace(note, ' ', '')"),
        (r#"gsub("\s+", "", [note])"#, "replace(note, ' ', '')"),
        (r#"gsub("\s+", " ", [note])"#, "regexp_replace(note, ' +', ' ', 'g')"),
        (r#"str_replace_all([note], "[[:space:]]+", " ")"#, "regexp_replace(note, ' +', ' ', 'g')"),
        (r#"str_split_i([note], "-", -1)"#, "split_part(note, '-', -1)"),
        ("word([note], 1)", "split_part(note, ' ', 1)"),
        (".str.get(.str.split([note]), 0)", "split_part(note, ' ', 1)"),
        (".str.len(.str.split([note]))", "length(note) - length(replace(note, ' ', '')) + 1"),
        (".str.slice([note], stop = 3)", "left(note, 3)"),
        (r#"format([at], "%Y-%m-%d")"#, "strftime(\"at\", '%Y-%m-%d')"),
        (r#".dt.strftime([at], "%F")"#, "strftime(\"at\", '%Y-%m-%d')"),
        (r#"format([day], "%u")"#, "isodow(day)"),
        (r#"format([day], "%j")"#, "dayofyear(day)"),
        (r#"as.Date([flat], "%Y%m%d")"#, "strptime(flat, '%Y%m%d')::DATE"),
        ("wday([day], week_start = 1)", "isodow(day)"),
        ("days_in_month([day])", "day(last_day(day))"),
        ("rollback([day])", "date_trunc('month', day)::DATE - 1"),
        ("rollforward([day])", last_day),
        (r#"ceiling_date([day], "month")"#, "last_day(day) + 1"),
        (r#"ceiling_date([day], "month") - 1"#, last_day),
        (r#"ceiling_date([day], "year")"#, "make_date(year(day) + 1, 1, 1)"),
        (r#"ceiling_date([day], "week")"#, "day + 7 - (isodow(day) % 7)::INT"),
        (r#"ceiling_date([day], "week", week_start = 1)"#, "day + 8 - isodow(day)::INT"),
        (r#"trunc([day], "month")"#, "date_trunc('month', day)::DATE"),
        (r#"trunc([day], units = "years")"#, "date_trunc('year', day)::DATE"),
        (r#"trunc([at], "days")"#, "\"at\"::DATE"),
        // lubridate's week starts on a Sunday, and everybody else's on a Monday.
        (r#"floor_date([day], "week")"#, "day - (isodow(day) % 7)::INT"),
        (r#"floor_date([at], "week")"#, "\"at\"::DATE - (isodow(\"at\") % 7)::INT"),
        (r#"floor_date([day], "week", week_start = 1)"#, "date_trunc('week', day)::DATE"),
        (r#"floor_date([day], "week", week_start = "Saturday")"#, "day - ((isodow(day) + 1) % 7)::INT"),
        (r#"date_trunc("week", [day])"#, "date_trunc('week', day)::DATE"),
        (r#".dt.truncate([day], "1w")"#, "date_trunc('week', day)::DATE"),
        (r#"cut([day], "week")"#, "date_trunc('week', day)::DATE"),
        ("cut([amount], c(0, 100, [Inf]))", "CASE WHEN amount > 100 THEN '(100,Inf]' WHEN amount > 0 THEN '(0,100]' END"),
        ("cut([amount], c(0, 5, 100), labels = no)", "CASE WHEN amount > 100 THEN NULL WHEN amount > 5 THEN 2 WHEN amount > 0 THEN 1 END"),
        ("findInterval([amount], c(0, 100))", "CASE WHEN amount >= 100 THEN 2 WHEN amount >= 0 THEN 1 WHEN amount IS NOT NULL THEN 0 END"),
        (r#".replace([open], yes, "a", no, "b")"#, "CASE WHEN open THEN 'a' WHEN NOT open THEN 'b' END"),
        (r#".replace([id], 1, "one")"#, "CASE WHEN id = 1 THEN 'one' WHEN id IS NOT NULL THEN id::INT::VARCHAR END"),
    ] {
        let sentence = format!("bank then sort [id] then add [x] as {called}");
        let message = told(&sentence);
        let mended = mended(&sentence, called, &line(&message));
        let query = asked(&mended).unwrap_or_else(|d| panic!("{sentence}\n  {message}\n  became {mended}\n  {}", d.message));
        let shown = |from: &str| rows(&conn, &format!("SELECT CASE WHEN try_cast(x::VARCHAR AS DOUBLE) IS NULL THEN x::VARCHAR ELSE round(x::VARCHAR::DOUBLE, 9)::VARCHAR END FROM ({from})"));
        assert_eq!(shown(&query), shown(&format!("SELECT {sql} AS x FROM bank ORDER BY id")), "{sentence}\n  {message}\n  became {mended}");
    }
    // The days of the week are counted from Monday here, which is 1, and the reader's own numbers are put into that count.
    for (called, sql) in [
        (".dt.is_month_start([day])", "day(day) = 1"),
        (".dt.is_month_end([day])", "day(day + 1) = 1"),
        ("wday([day]) is in {1, 7}", "isodow(day) IN (7, 6)"),
        ("wday([day]) is 1", "isodow(day) = 7"),
        (r#"str_detect([note], regex("river", ignore_case = yes))"#, "contains(lower(note), 'river')"),
        ("leap_year([day])", "day(last_day(make_date(year(day), 2, 1))) = 29"),
        ("am([at])", "hour(\"at\") < 12"),
    ] {
        let sentence = format!("bank then sort [id] then keep where {called}");
        let message = told(&sentence);
        let mended = mended(&sentence, called, &line(&message));
        let query = asked(&mended).unwrap_or_else(|d| panic!("{sentence}\n  {message}\n  became {mended}\n  {}", d.message));
        let shown = |from: &str| rows(&conn, &format!("SELECT id::INT::VARCHAR FROM ({from})"));
        assert_eq!(shown(&query), shown(&format!("SELECT * FROM bank WHERE {sql} ORDER BY id")), "{sentence}\n  {message}\n  became {mended}");
    }
    // pandas counts them from 0, and polars as the grammar does. Python's binding says which of the two was asked.
    for (called, line_of) in [
        (".isin(.dt.weekday([day]), 5, 6)", "is_in(weekday(col.day), 6, 7)"),
        (".isin(.dt.weekday([day], week_start = 1), 6, 7)", "is_in(weekday(col.day), 6, 7)"),
        (".dt.dayofweek([day]) is 6", "weekday(col.day) == 7"),
        (".between(.dt.dayofweek([day]), 5, 6)", "between(weekday(col.day), 6, 7)"),
    ] {
        let message = speaking(Some(Language::Python), || spoken(&told(&format!("bank then keep where {called}"))));
        assert_eq!(line(&message), line_of, "{message}");
    }
    for (called, says) in [
        (r#"ceiling_date([day], "months") - days(1)"#, "`add [x] as days_after(days_after([day], 32 - day([day])), 0 - day(days_after([day], 32 - day([day]))))`. It is the last day of that month"),
        (r#"format([at], "%b %Y")"#, "writes this one as \"2026-12\", which sorts as the months do"),
        (r#"parse_number([height], locale = locale(decimal_mark = ","))"#, "It leaves a minus sign out"),
        (r#"as.Date([height], "%d-%b-%y")"#, "`to_date` does not read a month's name or a year in two digits"),
    ] {
        let message = told(&format!("bank then add [x] as {called}"));
        assert!(message.contains(says), "{called}: {message}");
    }
}

/// **The column that gives the order is never the one with the gaps, nor one of text** (2026-12-27). `latest([date])` was told
/// `sort [date]`, which puts the missing ones last, so every gap got the last date of all.
#[test]
fn an_order_is_not_taken_from_the_column_that_is_filled() {
    let asked = |sentence: &str, columns: Schema| {
        compile_tables(sentence, &columns, &Tables::empty(), "sql").map(|compiled| compiled.text).expect_err(sentence).message
    };
    let page = || Schema::new([("text", Type::Text), ("date", Type::Date)]);
    for sentence in ["page then add [date] as latest([date])", "page then add [date] as .ffill([date])", "page then fill [date]"] {
        let message = asked(sentence, page());
        assert!(!message.contains("sort [date]") && message.contains("sort [when]"), "{sentence}: {message}");
    }
    let beside = Schema::new([("nr", Type::Number), ("date", Type::Date), ("seen", Type::Date)]);
    let message = asked("page then add [date] as latest([date])", beside);
    assert!(message.contains("sort [seen]") || message.contains("sort [nr]"), "{message}");
    let months = Schema::new([("month", Type::Text), ("sold", Type::Number)]);
    let message = asked("sold then add [so_far] as cumsum([sold])", months);
    assert!(!message.contains("sort [month]"), "{message}");
}

/// **A call with nothing in it** (2026-12-27). It was read again as the example of its own message, whose column the table has not.
#[test]
fn a_call_with_nothing_in_it_is_told_its_own_word() {
    for (sentence, says) in [
        ("orders then add sd()", "standard_deviation"),
        ("orders then summarize sd()", "standard_deviation"),
        ("orders then add list()", "`list`"),
        ("orders then add yday()", "`yday`"),
        ("orders then add sqrt()", "square_root"),
    ] {
        let said = answers(sentence).expect_err(sentence);
        assert!(said.message.contains(says) && !said.message.contains("no column called"), "{sentence}: {}", said.message);
        // The words and the place it points at go together, wherever the place is.
        assert!(said.render(sentence).contains(&said.message), "{sentence}");
    }
}

/// **The rows numbered in the order of a column, and the value that comes most often** (2026-12-27), each in its steps.
#[test]
fn a_rank_that_numbers_ties_and_a_mode_are_steps() {
    let conn = orders();
    for (sentence, sql) in [
        (r#"orders then add [x] as .rank([price], method = "first")"#, "SELECT id, row_number() OVER (ORDER BY price NULLS LAST, id) AS x FROM orders"),
        (r#"orders then add [x] as .rank([price], method = "first", ascending = no)"#, "SELECT id, row_number() OVER (ORDER BY price DESC NULLS LAST, id) AS x FROM orders"),
        ("orders then summarize [x] as mode([customer])", "SELECT 'Ana' AS customer, 3 AS rows"),
        ("orders then summarize [x] as mode([customer]) by [shop]", "SELECT * FROM (VALUES ('a', 'Ana', 2), ('b', 'Ana', 1)) AS t(shop, customer, rows)"),
        // A value that is no column is made one first.
        ("orders then summarize [x] as mode(first_characters([customer], 1))", "SELECT 'A' AS x, 3 AS rows"),
        ("orders then add [x] as mode(first_characters([customer], 1))", "SELECT 'A' AS x, 3 AS rows"),
    ] {
        step_followed(&conn, sentence, sql);
    }
}

/// **pandas' `rolling(3, min_periods = 1)` answers from the first row** (2026-12-27). Its option was passed over, so the first
/// rows were missing. A hole in the middle of the table is missing here, and never what the rows so far come to.
#[test]
fn a_window_that_may_be_short_answers_from_the_first_row() {
    let conn = orders();
    let along = "OVER (PARTITION BY true ORDER BY id";
    for (called, short) in [("sum", "sum(price)"), ("mean", "avg(price)")] {
        let called = format!(".{called}(.rolling([price], 2, min_periods = 1))");
        let sql = format!("SELECT CASE WHEN id = 1 THEN {short} {along}) WHEN count(price) {along} ROWS 1 PRECEDING) = 2 THEN {short} {along} ROWS 1 PRECEDING) END AS x FROM orders ORDER BY id");
        followed(&conn, &format!("orders then sort [id] then add [x] as {called}"), &called, &sql);
    }
    for (called, option) in [(".sum(.rolling([price], 3, center = yes))", "center"), (r#".sum(.rolling([price], 3, closed = "left"))"#, "closed"), (".sum(.rolling([price], 3, min_periods = 2))", "min_periods")] {
        let message = refusal(&format!("orders then sort [id] then add [x] as {called}"));
        assert!(message.contains("`rolling(total([price]), 3)`") && message.contains(&format!("leaves out `{option}`")), "{message}");
    }
}

/// **A column remade and read again in one step** (2026-12-27) is read as it was, and a note says so with the steps that read
/// the new one. The answer is the one that the rule gives.
#[test]
fn a_column_remade_and_read_again_is_noted() {
    let noted = |sentence: &str| {
        compile_tables(sentence, &schema(), &others(), "sql").expect("answers").assumptions.iter().map(|n| n.message.clone()).collect::<Vec<_>>().join("\n")
    };
    let said = noted("orders then add [price] as first_present([price], 0), [twice] as [price] * 2");
    assert!(said.contains("`then add [price] as first_present([price], 0) then add [twice] as [price] * 2`"), "{said}");
    // Two columns that change places read the table as it arrives, and that is what was meant.
    assert_eq!(noted("orders then add [price] as [list], [list] as [price]"), "");
    // And one that takes itself is not made anew.
    assert_eq!(noted("orders then add [price] as [price], [twice] as [price] * 2"), "");
    let grouped = noted("orders then add [share] as [price] / total([price]), [group_by] as [shop]");
    assert!(grouped.contains("`add [share] as [price] / total([price]) by [shop]`"), "{grouped}");
    // `group` is the word of somebody who has forgotten `by`, and a column of that name beside nothing about a group is only a column.
    assert!(noted("orders then add [most] as largest([price]), [group] as [shop]").contains("`add [most] as largest([price]) by [shop]`"));
    assert_eq!(noted("orders then add [twice] as [price] * 2, [group] as [shop]"), "");
}

/// **A choice of columns in a place of the reader's own** (2026-12-27), `summarize(average(where(kind == "number")))`,
/// `where(starts_with("q"), ...)` or `keep([q1, q2] > 3)`. Each is told the reader's own step put right, and that step is run.
#[test]
fn a_choice_of_columns_in_another_place_is_put_right() {
    let conn = Connection::open_in_memory().expect("duckdb");
    conn.execute_batch("CREATE TABLE survey AS SELECT * FROM (VALUES (1, 1.0, 2.0, 'a'), (2, NULL, NULL, NULL), (3, 5.0, NULL, NULL), (4, NULL, 9.0, 'b')) AS t(id, q1, q2, note)")
        .expect("a table");
    let survey = Schema::new([("id", Type::Number), ("q1", Type::Number), ("q2", Type::Number), ("note", Type::Text)]);
    let asked = |sentence: &str| god_core::compile(sentence, &survey, "sql").map(|compiled| compiled.text);
    let ids = "SELECT string_agg(id::INTEGER, ' ' ORDER BY id) FROM";
    for (put_right, shown, answer, ways) in [
        (r#"summarize where kind is "number" as average(value)"#, "SELECT concat_ws(' ', id, q1, q2) FROM", "2.5 3.0 5.5",
         &["summarize average(where kind is \"number\")", "summarize where kind is \"number\", average(value)", "summarize where kind is \"number\" as average",
           "summarize where kind is \"number\" as mean", "summarize where kind is \"number\" as function(mean(value))"][..]),
        (r#"summarize where name is in {"q1", "q2"} as average(value)"#, "SELECT concat_ws(' ', q1, q2) FROM", "3.0 5.5",
         &["summarize average([q1], [q2])", "summarize average([q1, q2])", "summarize where [q1, q2] as average(value)", "summarize where [q1, q2] as mean"]),
        (r#"summarize where name starts with "q" as average(value)"#, "SELECT concat_ws(' ', q1, q2) FROM", "3.0 5.5",
         &["summarize where starts_with(\"q\") as average(value)", "summarize average(name starts with \"q\")", "summarize average(starts_with(\"q\"))"]),
        ("summarize [t] as total([q1]) + total([q2])", "SELECT concat_ws(' ', t) FROM", "17.0", &["summarize [t] as total([q1], [q2])", "summarize [t] as total([q1, q2])"]),
        (r#"summarize [t] as largest(largest(where name is in {"q1", "q2"}))"#, "SELECT concat_ws(' ', t) FROM", "9.0",
         &["summarize [t] as largest([q1], [q2])", "summarize [t] as max([q1], [q2])", "summarize [t] as max([q1, q2])"]),
        // One name is one number, as dplyr's `t = sum(across(starts_with("q")))` is. With no name, each column keeps its own.
        (r#"summarize [t] as total(total(where name starts with "q"))"#, "SELECT concat_ws(' ', t) FROM", "17.0",
         &["summarize [t] as total(where name starts with \"q\")", "summarize [t] as sum(where name starts with \"q\")", "summarize [t] as total(where starts_with(\"q\"))"]),
        (r#"summarize where name starts with "q" as total(value)"#, "SELECT concat_ws(' ', q1, q2) FROM", "6.0 11.0", &["summarize total(where name starts with \"q\")"]),
        ("summarize [result] as total([q1]) + total([q2])", "SELECT concat_ws(' ', result) FROM", "17.0", &["summarize sum([q1], [q2])"]),
        (r#"add where kind is "number" as value * 2"#, "SELECT concat_ws(' ', sum(id), sum(q1), sum(q2)) FROM", "20 12.0 22.0",
         &["add (where kind is \"number\") * 2", "add where kind is \"number\", value * 2", "add where kind is \"number\" as function(value * 2)"]),
        (r#"add [m] as average(where name is in {"q1", "q2"})"#, "SELECT concat_ws(' ', sum(m)) FROM", "15.5", &["add [m] as average([q1, q2])"]),
        (r#"add [m] as average(where name starts with "q")"#, "SELECT concat_ws(' ', sum(m)) FROM", "15.5",
         &["add [m] as average(name starts with \"q\")", "add [m] as average(starts_with(\"q\"))"]),
        (r#"rename where name starts with "q" as upper(name)"#, "SELECT string_agg(column_name, ' ') FROM (DESCRIBE", "id Q1 Q2 note",
         &["rename where name starts with \"q\", upper(name)", "rename where name starts with \"q\" as upper", "rename upper(where name starts with \"q\")",
           "rename where name starts with \"q\" as [toupper]", "rename where starts_with(\"q\") as upper(name)"]),
        (r#"keep where any name starts with "q" as value > 3"#, ids, "3 4",
         &["keep where where name starts with \"q\" as value > 3", "keep where (where name starts with \"q\") > 3", "keep where any(where name starts with \"q\") > 3",
           "keep where any(where name starts with \"q\" as value > 3)", "keep where any starts_with(\"q\") as value > 3", "keep where any name starts with \"q\" as function(value > 3)"]),
        (r#"keep where every name starts with "q" as value < 3"#, ids, "1", &["keep where every(where name starts with \"q\" as value < 3)", "keep where all(where name starts with \"q\") < 3"]),
        (r#"keep where any name is in {"q1", "q2"} as value > 3"#, ids, "3 4", &["keep where [q1, q2] > 3", "keep where any [q1, q2] as value > 3", "keep where any([q1, q2]) > 3"]),
        (r#"keep where any name is in {"q1", "q2"} as value is missing"#, ids, "2 3 4", &["keep where [q1, q2] is missing"]),
        (r#"keep where average(where name is in {"q1", "q2"}) > 3"#, ids, "3 4", &["keep where average([q1, q2]) > 3"]),
        (r#"keep where every name starts with "q" as not (value is missing)"#, ids, "1", &["drop_missing where name starts with \"q\""]),
        (r#"keep where any kind is "number" as value > 3"#, ids, "3 4", &["keep where value > 3"]),
        ("pick [q1, q2]", "SELECT string_agg(column_name, ' ') FROM (DESCRIBE", "q1 q2", &["pick where [q1, q2]"]),
        (r#"pick where name starts with "q""#, "SELECT string_agg(column_name, ' ') FROM (DESCRIBE", "q1 q2", &["pick where starts_with(\"q\")", "pick where (where name starts with \"q\")"]),
        ("lengthen [q1, q2] as name [item], value [answer]", "SELECT string_agg(DISTINCT item, ' ' ORDER BY item) FROM", "q1 q2", &["lengthen where [q1, q2] as name [item], value [answer]"]),
        (r#"lengthen where name starts with "q" as name [item], value [answer]"#, "SELECT string_agg(DISTINCT item, ' ' ORDER BY item) FROM", "q1 q2",
         &["lengthen where starts_with(\"q\") as name [item], value [answer]"]),
    ] {
        let query = asked(&format!("survey then {put_right}")).unwrap_or_else(|d| panic!("{put_right}: {}", d.message));
        let query = if shown.ends_with("DESCRIBE") { format!("{shown} {query})") } else { format!("{shown} ({query})") };
        assert_eq!(rows(&conn, &query), [answer], "{put_right}");
        for way in ways {
            let said = asked(&format!("survey then {way}")).err().unwrap_or_else(|| panic!("this was accepted: {way}"));
            assert!(said.message.contains(&format!("`{put_right}`")), "{way}\n  was told {}\n  and not {put_right}", said.message);
            // The steps in front are read too, and the columns are the ones that the step receives.
            let behind = asked(&format!("survey then keep where [id] > 0 then {way}")).err().expect("refused behind a step too");
            assert_eq!(behind.message, said.message, "{way}");
        }
    }
    // What has no line of its own keeps its message: no line is shown that would be refused.
    for (way, says) in [
        ("sort where name starts with \"q\"", "`sort` takes columns by name"),
        // The second column of these is no second column to do the same with.
        ("summarize [t] as n_distinct([q1], [q2])", "`then pick [q1, q2] then drop_duplicates then summarize [t] as row_count()`"),
        ("summarize [t] as unique_count([q1], [note]) by [id]", "`then pick [id, q1, note] then drop_duplicates then summarize [t] as row_count() by [id]`"),
        ("summarize [t] as np.average([q1], [q2])", "`total([q1] * [q2]) / total(when([q1] is not missing, [q2], otherwise missing))`"),
        ("summarize [t] as first([q1], [q2])", "`first` takes one column, and 2 were written"),
        // What stands beside a `where` and does not read `value` is a column of its own.
        ("summarize where kind is \"number\", total([q1])", "`summarize where kind is \"number\" as average(value), [total_q1] as total([q1])`"),
        ("add [t] as sum(where name starts with \"q\")", "`add [t] as total(where name starts with \"q\")`"),
        ("add [t] as median(where name starts with \"q\")", "The words that do are `total`, `average`, `largest` and `smallest`"),
        ("summarize where another_way((name is not \"\")) as average(value)", "columns are chosen by a question"),
    ] {
        let said = asked(&format!("survey then {way}")).err().unwrap_or_else(|| panic!("this was accepted: {way}")).message;
        assert!(said.contains(says) || way.contains("another_way") && !said.contains("average(value)`"), "{way}: {said}");
    }
}
