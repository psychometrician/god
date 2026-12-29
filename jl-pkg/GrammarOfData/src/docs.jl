# docs.jl: the help page of every word, each with an example that the tests run.

const SALES = """sales = DataFrame(region = ["West", "East", "West"], product = ["Widget", "Gadget", "Gizmo"],
                  revenue = [100, 120, 150], cost = [40, 80, missing])"""
const DAYS = """visits = DataFrame(day = Date.(["2026-01-02", "2026-01-05", "2026-01-09"]), wait = [5, 20, 60])"""
const SURVEY = """survey = DataFrame(person = ["ana", "ben"], q1 = [4, 5], q2 = [2, 5])"""
const DATED = "using GrammarOfData, DataFrames, Dates"
const PLAIN = "using GrammarOfData, DataFrames"

page(signature, said, example, table) = """
    $signature

$said

# Examples
```julia
$(occursin("Date", table) ? DATED : PLAIN)
$table
$example
```
"""

# How each word is written, for a call that does not fit it.
const SIGNATURES = Dict{Symbol, String}()

for (word, signature, said, example, table) in (
    # The verbs.
    (:keep, "keep(question)", "Keep the rows where the answer to a question is yes.\n\nTwo questions are joined with `&` or `|`, each in its own parentheses, and `!` turns one round.\n\nA row stays only where the answer is yes. A comparison with `missing` has no answer, so `keep(!is_in(col.region, \"West\"))` leaves out a row with no region as well. To keep that row too, ask for it: `keep(!is_in(col.region, \"West\") | is_missing(col.region))`.",
     "sales |> keep((col.region == \"West\") & (col.revenue > 100))", SALES),
    (:pick, "pick(columns...)", "Keep these columns and leave the rest out.\n\n`all_but` names the ones to leave out instead, and `where` chooses columns by their names or by what they hold.",
     "sales |> pick(col.region, col.revenue)\nsales |> pick(all_but(col.cost))", SALES),
    (:add, "add(; new = value, ..., by = nothing)", "Add a column, or replace one that is there.\n\nEvery value is worked out from the table as it comes in, so a column made here can be used from the next step on. Where a column is replaced, the other values of the step read it as it was before. With `by`, an answer such as `total` is worked out for each group.",
     "sales |> add(margin = col.revenue - col.cost)\nsales |> add(share = col.revenue / total(col.revenue), by = col.region)", SALES),
    (:summarize, "summarize(; new = answer, ..., by = nothing)", "Make one row from many: one for each group in `by`, or one for the whole table.",
     "sales |> summarize(sold = total(col.revenue), orders = row_count(), by = col.region)", SALES),
    (:(Base.sort), "sort(columns...; desc = false, missing = \"last\")", "Put the rows in order. The first column decides, and each one after it settles the ties.\n\n`desc = true` puts the largest first. Where there are several columns, `desc` names the ones that run that way. `missing` says where the rows with no value go, \"last\" or \"first\".\n\nJulia's own `sort` goes on sorting vectors.",
     "sales |> sort(col.revenue, desc = true)\nsales |> sort(col.region, col.revenue, desc = col.revenue)", SALES),
    (:take, "take(n; by = nothing, ties = false)", "Keep the first `n` rows, or the first `n` of each group.\n\nWith `by` it needs a `sort` before it. `ties = true` also keeps the rows that share the last place.",
     "sales |> sort(col.revenue, desc = true) |> take(1, by = col.region)", SALES),
    (:take_last, "take_last(n; by = nothing, ties = false)", "Keep the last `n` rows, or the last `n` of each group. It needs a `sort` before it.",
     "sales |> sort(col.revenue) |> take_last(2)", SALES),
    (:(Base.join), "join(other; by = nothing, unmatched = \"this\")", "Add the columns of another table.\n\n`by` names the columns that say which rows belong together. Where the two tables name one differently, write both with `==` and this table's first: `by = col.customer_id == col.id`. A row whose key is missing has no partner, also where the other table has a missing key.\n\n`unmatched` says whose rows stay when they have no partner: \"this\" table's, \"none\", or \"both\".\n\nJulia's own `join` goes on joining texts.",
     "makers = DataFrame(product = [\"Widget\", \"Gadget\"], maker = [\"Acme\", \"Globex\"])\nsales |> join(makers, by = col.product)", SALES),
    (:add_rows, "add_rows(other)", "Put the rows of another table under this one's. Both need the same columns.",
     "late = DataFrame(region = [\"North\"], product = [\"Widget\"], revenue = [80], cost = [30])\nsales |> add_rows(late)", SALES),
    (:add_combinations, "add_combinations(columns...; by = nothing)", "Add a row for each combination of the values in these columns that has none. Its other columns are missing.",
     "sales |> add_combinations(col.region, col.product) |> fill_missing(revenue = 0)", SALES),
    (:drop_duplicates, "drop_duplicates()", "Keep one row of each set of rows that are the same in every column.\n\nIt takes no columns. One row for each region is `sort` and then `take(1, by = col.region)`, and the regions alone are `pick(col.region)` and then this.",
     "sales |> pick(col.region) |> drop_duplicates()", SALES),
    (:(DataFrames.rename), "rename(; new = old, ...)\n    rename(rule)", "Give columns new names. The new name comes first.\n\nA rule renames many at once, with `name` for each column's old name.",
     "sales |> rename(area = col.region)\nsales |> rename(upper(name))", SALES),
    (:drop_missing, "drop_missing(columns...)", "Leave out the rows with a missing value in these columns, or in any column where none is named.",
     "sales |> drop_missing(col.cost)", SALES),
    (:fill_missing, "fill_missing(; column = value, ...)", "Put a value where one is missing.",
     "sales |> fill_missing(cost = 0)", SALES),
    (:lengthen, "lengthen(columns...; name = nothing, value = nothing)", "Turn columns into rows, so the table grows longer. `name` and `value` say what to call the two new columns.",
     "survey |> lengthen(col.q1, col.q2, name = col.question, value = col.answer)", SURVEY),
    (:(Base.widen), "widen(; name, value, by, missing, giving)", "Turn rows into columns, so the table grows wider.\n\n`name` is the column that holds the new names and `value` is what goes under them. `giving` says which columns that makes, and a step can follow only where it is said.",
     "sales |> widen(name = col.region, value = total(col.revenue), by = col.product)", SALES),
    (:(Base.collect), "collect(pipeline)", "Run a pipeline and give back its table, a `DataFrame`.\n\nShowing a pipeline runs it as well. `collect` is for keeping the answer.",
     "west = sales |> keep(col.region == \"West\") |> collect", SALES),
    # Words about the columns.
    (:all_but, "all_but(columns...)", "Every column but these, inside `pick` and `lengthen`.", "sales |> pick(all_but(col.cost))", SALES),
    (:where, "where(question, value = nothing; name = nothing)", "The columns for which the answer to a question is yes.\n\nThe question is about a column's `name` or its `kind`. In `add` and `summarize` a second argument says what to make of each one, with `value` for the column, and `name` says what to call each answer.",
     "survey |> pick(where(starts_with(name, \"q\")))\nsurvey |> summarize(where(kind == \"number\", average(value), name = \"{name}_average\"))", SURVEY),
    (:where_any, "where_any(question, test)", "Whether the test holds for any of the columns chosen, asked of each row.", "survey |> keep(where_any(starts_with(name, \"q\"), value > 4))", SURVEY),
    (:where_every, "where_every(question, test)", "Whether the test holds for every one of the columns chosen, asked of each row.", "survey |> keep(where_every(starts_with(name, \"q\"), value > 4))", SURVEY),
    (:name, "name", "Each column's own name, inside `where` and in a rule of `rename`.", "survey |> pick(where(starts_with(name, \"q\")))", SURVEY),
    (:value, "value", "The column being worked on, inside `where`.", "survey |> add(where(starts_with(name, \"q\"), value * 10))", SURVEY),
    (:kind, "kind", "What each column holds, inside `where`: \"number\", \"text\", \"date\" or \"truth\".", "survey |> pick(where(kind == \"number\"))", SURVEY),
    (:matching, "matching(other; by = nothing)", "Whether a row has a partner in another table. `!matching(...)` keeps the rows that have none. A row whose key is missing has no partner.",
     "stocked = DataFrame(product = [\"Widget\"])\nsales |> keep(matching(stocked, by = col.product))", SALES),
    (:descending, "descending(column)", "The word of the text form for largest first. In Julia it is the `desc` of `sort` and `rank`.", "sales |> sort(col.revenue, desc = true)", SALES),
    # One answer from many rows.
    (:total, "total(column)", "The sum.", "sales |> summarize(sold = total(col.revenue), by = col.region)", SALES),
    (:average, "average(column)", "The mean.", "sales |> summarize(typical = average(col.revenue))", SALES),
    (:(Statistics.median), "median(column)", "The middle value.", "sales |> summarize(middle = median(col.revenue))", SALES),
    (:percentile, "percentile(column, share)", "The value that so many in a hundred are at or below. `median` is the fiftieth.", "visits |> summarize(slow = percentile(col.wait, 90))", DAYS),
    (:smallest, "smallest(column)", "The lowest value.", "sales |> summarize(low = smallest(col.revenue))", SALES),
    (:largest, "largest(column)", "The highest value.", "sales |> summarize(high = largest(col.revenue))", SALES),
    (:standard_deviation, "standard_deviation(column)", "How far the values are spread, as a sample. One value alone has none, and answers missing.", "sales |> summarize(spread = standard_deviation(col.revenue))", SALES),
    (:(Base.first), "first(column)", "The value in the first row of a group. A `sort` before it says which row that is.", "sales |> sort(col.revenue) |> summarize(cheapest = first(col.product), by = col.region)", SALES),
    (:(Base.last), "last(column)", "The value in the last row of a group. A `sort` before it says which row that is.", "sales |> sort(col.revenue) |> summarize(dearest = last(col.product), by = col.region)", SALES),
    (:unique_count, "unique_count(column)", "How many different values there are.", "sales |> summarize(regions = unique_count(col.region))", SALES),
    (:row_count, "row_count()", "How many rows there are.", "sales |> summarize(orders = row_count(), by = col.region)", SALES),
    (:join_rows, "join_rows(column, separator)", "The texts of a group run together into one. A missing value is left out.", "sales |> summarize(products = join_rows(col.product, \", \"), by = col.region)", SALES),
    # A row beside its neighbors.
    (:(LinearAlgebra.rank), "rank(column; desc = false)", "A place in the order. Equal values share a place, and the next one is skipped: 1, 2, 2, 4.", "sales |> add(place = rank(col.revenue, desc = true))", SALES),
    (:row_number, "row_number()", "Which row this is: 1, 2, 3. It needs a `sort` before it.", "sales |> sort(col.revenue) |> add(place = row_number())", SALES),
    (:running_total, "running_total(column)", "The total so far, down the rows. It needs a `sort` before it.", "sales |> sort(col.revenue) |> add(so_far = running_total(col.revenue))", SALES),
    (:previous, "previous(column, how_far = 1)", "The value one row before, or `how_far` rows before. It needs a `sort` before it.", "sales |> sort(col.revenue) |> add(before = previous(col.revenue))", SALES),
    (:following, "following(column, how_far = 1)", "The value one row after, or `how_far` rows after. It needs a `sort` before it.", "sales |> sort(col.revenue) |> add(after = following(col.revenue))", SALES),
    (:latest, "latest(column)", "The last value that was not missing, reading down. It needs a `sort` before it.", "sales |> sort(col.revenue) |> add(cost = latest(col.cost))", SALES),
    (:rolling, "rolling(value, rows)", "An answer from the last few rows, for every row. It needs a `sort` before it, and is missing until there are enough rows.", "visits |> sort(col.day) |> add(typical = rolling(average(col.wait), 2))", DAYS),
    # A choice.
    (:when, "when(question, answer, ...; otherwise)", "The answer beside the first question that holds. `otherwise` says what the rest get, and `otherwise = missing` leaves them empty. Julia's `if` and `? :` cannot ask a question of every row.", "sales |> add(size = when(col.revenue >= 150, \"large\", col.revenue >= 110, \"medium\", otherwise = \"small\"))", SALES),
    (:look_up, "look_up(column, value, answer, ...; otherwise)", "Each value turned into the answer beside it. `otherwise` says what becomes of the rest.", "sales |> add(short = look_up(col.region, \"West\", \"W\", \"East\", \"E\", otherwise = col.region))", SALES),
    (:first_present, "first_present(columns...)", "The first of these that is not missing, from left to right.", "sales |> add(cost = first_present(col.cost, 0))", SALES),
    (:is_missing, "is_missing(column)", "Whether a value is missing. `!is_missing(...)` asks whether there is one.", "sales |> keep(!is_missing(col.cost))", SALES),
    (:is_in, "is_in(column, values...)", "Whether a value is one of several. A list works too, and so does Julia's own `in`.\n\nA missing value is neither in the set nor out of it, so `keep(!is_in(...))` leaves its row out. To keep it too: `keep(!is_in(col.region, \"West\") | is_missing(col.region))`.", "sales |> keep(is_in(col.region, \"West\", \"North\"))\nsales |> keep(col.region in [\"West\", \"North\"])", SALES),
    (:between, "between(column, low, high)", "Whether a value is from `low` to `high`, with both ends counted.", "sales |> keep(between(col.revenue, 110, 150))", SALES),
    # Numbers.
    (:round_to, "round_to(column, places)", "A number rounded to so many places. A half goes away from zero, so 2.5 is 3, where Julia's `round` gives 2.", "sales |> add(third = round_to(col.revenue / 3, 1))", SALES),
    (:round_below, "round_below(column)", "The whole number below.", "sales |> add(tens = round_below(col.revenue / 40))", SALES),
    (:round_above, "round_above(column)", "The whole number above.", "sales |> add(boxes = round_above(col.revenue / 40))", SALES),
    (:remainder, "remainder(column, divisor)", "What is left after dividing. It takes the sign of the divisor, as Julia's `mod` does.", "sales |> add(left = remainder(col.revenue, 40))", SALES),
    (:absolute, "absolute(column)", "A number without its sign. `abs` writes the same.", "sales |> add(off = absolute(col.revenue - 120))", SALES),
    (:square_root, "square_root(column)", "The square root. A negative number has none, and answers missing. `sqrt` writes the same.", "sales |> add(side = square_root(col.revenue))", SALES),
    (:power, "power(column, exponent)", "A number to a power. `col.revenue ^ 2` writes the same.", "sales |> add(squared = power(col.revenue, 2))", SALES),
    (:(Base.log), "log(column, base = nothing)", "The logarithm: the natural one, or the one to a base.", "sales |> add(size = log(col.revenue, 10))", SALES),
    # Text.
    (:lower, "lower(column)", "A text in small letters.", "sales |> add(region = lower(col.region))", SALES),
    (:upper, "upper(column)", "A text in capital letters.", "sales |> add(region = upper(col.region))", SALES),
    (:trim, "trim(column)", "A text without the spaces, tabs and line ends at its two ends.", "sales |> add(product = trim(col.product))", SALES),
    (:characters, "characters(column)", "How many characters a text has.", "sales |> add(long = characters(col.product))", SALES),
    (:starts_with, "starts_with(column, text)", "Whether a text begins with another.", "sales |> keep(starts_with(col.product, \"G\"))", SALES),
    (:ends_with, "ends_with(column, text)", "Whether a text ends with another.", "sales |> keep(ends_with(col.product, \"et\"))", SALES),
    (:(Base.contains), "contains(column, text)", "Whether a text has another anywhere in it.", "sales |> keep(contains(col.product, \"dg\"))", SALES),
    (:join_text, "join_text(parts...)", "Texts joined into one. A number goes in through `to_text`.", "sales |> add(label = join_text(col.region, \": \", col.product))", SALES),
    (:split_text, "split_text(column, cut_on, piece)", "One piece of a text that is cut wherever the separator stands. The first piece is 1.", "sales |> add(start = split_text(col.product, \"g\", 1))", SALES),
    (:replace_text, "replace_text(column, look_for, put_there)", "A text with one part changed for another, everywhere it stands.", "sales |> add(product = replace_text(col.product, \"get\", \"et\"))", SALES),
    (:first_characters, "first_characters(column, count)", "The first so many characters.", "sales |> add(code = first_characters(col.product, 3))", SALES),
    (:last_characters, "last_characters(column, count)", "The last so many characters.", "sales |> add(tail = last_characters(col.product, 2))", SALES),
    (:characters_from, "characters_from(column, start, count = nothing)", "The characters from a place on, counted from 1: to the end, or `count` of them.", "sales |> add(middle = characters_from(col.product, 2, 3))", SALES),
    (:digits_of, "digits_of(column)", "The first number that is written in a text. A comma is taken out first, as in 1,200, and a minus sign is not read.", "sales |> add(label = join_text(\"No. \", to_text(col.revenue))) |> add(number = digits_of(col.label))", SALES),
    # From one kind to another.
    (:to_number, "to_number(column)", "A value as a number.", "sales |> add(text = to_text(col.revenue)) |> add(number = to_number(col.text))", SALES),
    (:to_text, "to_text(column)", "A value as a text.", "sales |> add(text = to_text(col.revenue))", SALES),
    (:to_date, "to_date(column, order = nothing)", "A text as a date. The year comes first, as in 2026-01-15. `order` is \"month first\" for 01/15/2026 and \"day first\" for 15/01/2026.", "orders = DataFrame(on = [\"1/2/2026\", \"1/15/2026\"])\norders |> add(day = to_date(col.on, \"month first\"))", ""),
    (:to_datetime, "to_datetime(column, order = nothing)", "A text as a date with a time of day, such as 2026-01-15 14:30.", "visits = DataFrame(seen = [\"2026-01-02 09:30\", \"2026-01-05 14:00\"])\nvisits |> add(at = to_datetime(col.seen))", ""),
    # Dates.
    (:(Dates.year), "year(column)", "The year of a date.", "visits |> add(year = year(col.day))", DAYS),
    (:(Dates.month), "month(column)", "The month of a date, 1 to 12.", "visits |> add(month = month(col.day))", DAYS),
    (:(Dates.day), "day(column)", "The day of the month, 1 to 31.", "visits |> add(in_month = day(col.day))", DAYS),
    (:(Dates.hour), "hour(column)", "The hour of a time, 0 to 23. A date with no time of day has none, and is refused.", "visits |> add(at = to_datetime(\"2026-01-02 09:30\")) |> add(hour = hour(col.at))", DAYS),
    (:weekday, "weekday(column)", "The day of the week, with Monday as 1.", "visits |> add(weekday = weekday(col.day))", DAYS),
    (:days_between, "days_between(start, end)", "How many days there are from one date to another.", "visits |> add(since = days_between(to_date(\"2026-01-01\"), col.day))", DAYS),
    (:days_after, "days_after(column, days)", "The date so many days after. A negative number goes back.", "visits |> add(due = days_after(col.day, 30))", DAYS))
    SIGNATURES[word isa Symbol ? word : word.args[2].value] = first(split(signature, '\n'))
    @eval @doc $(page(signature, said, example, table)) $word
end
