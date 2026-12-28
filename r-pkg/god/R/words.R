# The help pages of the words that stand inside a sentence, `?average` for one.
#
# A verb is an R function and has a page of its own beside its code. The other words are not:
# god reads them in the sentence and hands them to the engine, so there is nothing for roxygen
# to stand beside. They are here, in the groups a reader looks for them in, and every word is an
# alias of its page. The test suite asks the engine for its words and refuses one with no page.

#' A grammar of data
#'
#' god is one small vocabulary of plain words for working with tables. A sentence starts with a
#' table, and each verb after it is one step. Nothing runs until the answer is printed or
#' collected, and a mistake is found before anything does.
#'
#' @section The verbs:
#' [keep()] some rows, [pick()] some columns, [add()] a column, [summarize()] each group into one
#' row, [sort()], [take()] the first rows and [take_last()] the last, [join()] another table,
#' [add_rows()] and [add_combinations()], [drop_duplicates()], [rename()], [drop_missing()],
#' [fill_missing()], [lengthen()] and [widen()]. [collect()] runs a sentence and keeps its table.
#'
#' @section The words inside them:
#' * [One answer from many rows][answer_words]: `total`, `average`, `row_count` and others.
#' * [A row beside its neighbors][neighbor_words]: `rank`, `running_total`, `previous` and others.
#' * [A choice, and a question][question_words]: `when`, `look_up`, `is_in`, `between`, `matching` and others.
#' * [Numbers][number_words]: `round_to`, `remainder`, `power` and others.
#' * [Text][text_words]: `lower`, `split_text`, `contains` and others.
#' * [Dates, and one kind into another][date_words]: `to_date`, `year`, `days_between`, `to_number` and others.
#' * [Columns by their names][column_words]: `where`, `name`, `value`, `kind` and `all_but`.
#'
#' Every word has a page: `?average` opens the one that has `average`.
#'
#' @section More:
#' The manual shows every word in R, in Python and in Julia: <https://psychometrician.github.io/god-book/>.
#' If you know a word of dplyr, tidyr, pandas or SQL, its page
#' [The verb you know](https://psychometrician.github.io/god-book/appendices/d-the-verb-you-know.html) says what god calls it.
#'
#' [god_table()] opens a table by its name, [use_engine()] connects a database, and [show_as()] writes a
#' sentence as dplyr, pandas, polars or SQL.
#'
#' @name god
#' @aliases god-package
#' @examples
#' sales <- data.frame(
#'   region  = c("West", "East", "West"),
#'   revenue = c(100, 120, 150)
#' )
#' sales |>
#'   summarize(sold = total(revenue), orders = row_count(), by = region) |>
#'   sort(sold, desc = TRUE)
#' #>   region sold orders
#' #> 1   West  250      2
#' #> 2   East  120      1
NULL

#' One answer from many rows
#'
#' In [summarize()] these give one row for each group in `by`, or one for the whole table. In [add()] every row
#' gets the answer of its group. A missing value is passed over, but for `row_count`, `first` and `last`, which take the rows as
#' they are.
#'
#' * `total(column)`: the sum.
#' * `average(column)`: the mean.
#' * `median(column)`: the middle value.
#' * `percentile(column, share)`: the value that so many in a hundred are at or below. `median` is the fiftieth.
#' * `smallest(column)` and `largest(column)`: the lowest value and the highest.
#' * `standard_deviation(column)`: how far the values are spread, as a sample. One value alone has none, and
#'   answers missing.
#' * `first(column)` and `last(column)`: the value in the first row of a group, and in the last. A [sort()] before
#'   it says which rows those are.
#' * `unique_count(column)`: how many different values there are.
#' * `row_count()`: how many rows there are.
#' * `join_rows(column, separator)`: the texts of a group run together into one.
#'
#' @name answer_words
#' @aliases total average median percentile smallest largest standard_deviation first last unique_count row_count
#'   join_rows
#' @examples
#' sales <- data.frame(
#'   region  = c("West", "East", "West", "East"),
#'   product = c("Widget", "Gadget", "Gizmo", "Widget"),
#'   revenue = c(100, 120, 150, NA)
#' )
#' sales |> summarize(sold = total(revenue), typical = average(revenue), orders = row_count(), by = region)
#' #>   region sold typical orders
#' #> 1   East  120     120      2
#' #> 2   West  250     125      2
#'
#' # Each row's part of its region's total
#' sales |> add(part = revenue / total(revenue), by = region)
#' #>   region product revenue part
#' #> 1   West  Widget     100  0.4
#' #> 2   East  Gadget     120  1.0
#' #> 3   West   Gizmo     150  0.6
#' #> 4   East  Widget      NA   NA
#'
#' # What each region sold, and its dearest order
#' sales |>
#'   sort(revenue, desc = TRUE) |>
#'   summarize(products = join_rows(product, ", "), dearest = first(product), by = region)
#' #>   region       products dearest
#' #> 1   East Gadget, Widget  Gadget
#' #> 2   West  Gizmo, Widget   Gizmo
NULL

#' A row beside its neighbors
#'
#' In [add()] these give each row an answer from the rows around it. All but `rank` need a [sort()] before them, which
#' says what order the rows are in, and with `by` each group starts again.
#'
#' * `rank(column, desc = FALSE)`: a place in the order. Equal values share a place, and the next one is skipped: 1, 2, 2, 4.
#' * `row_number()`: which row this is: 1, 2, 3.
#' * `running_total(column)`: the total so far, down the rows.
#' * `previous(column, how_far = 1)` and `following(column, how_far = 1)`: the value one row before, or one row
#'   after, or so many rows.
#' * `latest(column)`: the last value that was not missing, reading down.
#' * `rolling(answer, rows)`: an answer from the last few rows, such as `rolling(average(wait), 7)`. It is missing until there are
#'   enough rows.
#'
#' @name neighbor_words
#' @aliases rank row_number running_total previous following latest rolling
#' @examples
#' visits <- data.frame(
#'   day  = as.Date("2026-01-01") + 0:3,
#'   wait = c(5, 20, NA, 60)
#' )
#' visits |>
#'   sort(day) |>
#'   add(before = previous(wait), so_far = running_total(wait), known = latest(wait))
#' #>          day wait before so_far known
#' #> 1 2026-01-01    5     NA      5     5
#' #> 2 2026-01-02   20      5     25    20
#' #> 3 2026-01-03   NA     20     NA    20
#' #> 4 2026-01-04   60     NA     85    60
#'
#' visits |> add(place = rank(wait, desc = TRUE)) |> sort(place)
#' #>          day wait place
#' #> 1 2026-01-04   60     1
#' #> 2 2026-01-02   20     2
#' #> 3 2026-01-01    5     3
#' #> 4 2026-01-03   NA    NA
NULL

#' A choice, and a question
#'
#' `when`, `look_up` and `first_present` give a value. The others ask something of every row, for [keep()] or for `when`. Two
#' questions are joined with `&` or `|`, and `!` turns one round.
#'
#' * `when(question, answer, ..., otherwise)`: the answer beside the first question that holds. `otherwise` says what the
#'   rest get, and `otherwise = NA` leaves them empty.
#' * `look_up(column, value, answer, ..., otherwise)`: each value turned into the answer beside it. `otherwise` says what
#'   becomes of the rest.
#' * `first_present(columns...)`: the first of these that is not missing, from left to right.
#' * `is_missing(column)`: whether a value is missing.
#' * `is_in(column, values...)`: whether a value is one of several. A missing value is neither in the set nor out of it, so
#'   `keep(!is_in(region, "West"))` leaves its row out, and `keep(!is_in(region, "West") | is_missing(region))` keeps it.
#' * `between(column, low, high)`: whether a value is from `low` to `high`, with both ends counted.
#' * `matching(other, by)`: whether a row has a partner in another table. `!matching(...)` keeps the rows with none, and a
#'   row whose key is missing has none. It stands alone in its [keep()].
#'
#' @name question_words
#' @aliases when look_up first_present is_missing is_in between matching
#' @examples
#' sales <- data.frame(
#'   region  = c("West", "East", "North"),
#'   revenue = c(100, 120, 150),
#'   cost    = c(40, 80, NA)
#' )
#' sales |> add(size = when(revenue >= 150, "large", revenue >= 110, "medium", otherwise = "small"))
#' #>   region revenue cost   size
#' #> 1   West     100   40  small
#' #> 2   East     120   80 medium
#' #> 3  North     150   NA  large
#'
#' sales |> add(short = look_up(region, "West", "W", "East", "E", otherwise = region), cost = first_present(cost, 0))
#' #>   region revenue cost short
#' #> 1   West     100   40     W
#' #> 2   East     120   80     E
#' #> 3  North     150    0 North
#'
#' sales |> keep(is_in(region, "West", "North") & !is_missing(cost))
#' #>   region revenue cost
#' #> 1   West     100   40
#'
#' visited <- data.frame(region = "West")
#' sales |> keep(!matching(visited, by = region))
#' #>   region revenue cost
#' #> 1   East     120   80
#' #> 2  North     150   NA
NULL

#' Numbers
#'
#' `+`, `-`, `*` and `/` work as they do in R, and a number divided by 0 is missing. Each of these gives one number for each row.
#'
#' * `round_to(column, places)`: a number rounded to so many places. A half goes away from zero, so 2.5 is 3, where R's
#'   `round` gives 2.
#' * `round_below(column)` and `round_above(column)`: the whole number below, and the one above.
#' * `remainder(column, divisor)`: what is left after dividing. It takes the sign of the divisor, as `%%` does.
#' * `absolute(column)`: a number without its sign.
#' * `square_root(column)`: the square root. A negative number has none, and answers missing.
#' * `power(column, exponent)`: a number to a power, as `^` writes it.
#' * `log(column, base)`: the logarithm: the natural one, or the one to a base.
#'
#' @name number_words
#' @aliases round_to round_below round_above remainder absolute square_root power log
#' @examples
#' boxes <- data.frame(items = c(7, 12, 25))
#' boxes |> add(full = round_below(items / 6), left = remainder(items, 6), needed = round_above(items / 6))
#' #>   items full left needed
#' #> 1     7    1    1      2
#' #> 2    12    2    0      2
#' #> 3    25    4    1      5
#'
#' boxes |> add(dozens = round_to(items / 12, 1))
#' #>   items dozens
#' #> 1     7    0.6
#' #> 2    12    1.0
#' #> 3    25    2.1
NULL

#' Text
#'
#' There are no patterns to learn. What is written is what is looked for, so `contains(name, ".")` finds a dot.
#'
#' * `lower(column)` and `upper(column)`: a text in small letters, and in capital ones.
#' * `trim(column)`: a text without the spaces, tabs and line ends at its two ends.
#' * `characters(column)`: how many characters a text has.
#' * `starts_with(column, text)`, `ends_with(column, text)` and `contains(column, text)`: whether a text begins with another, ends
#'   with it, or has it anywhere.
#' * `join_text(parts...)`: texts joined into one. A number goes in through `to_text`.
#' * `split_text(column, separator, piece)`: one piece of a text that is cut wherever the separator stands. The first piece is 1,
#'   and -1 is the last.
#' * `replace_text(column, old, new)`: a text with one part changed for another, everywhere it stands.
#' * `first_characters(column, count)` and `last_characters(column, count)`: the first so many characters, and the last.
#' * `characters_from(column, start, count)`: the characters from a place on, counted from 1: to the end, or `count` of them.
#' * `digits_of(column)`: the first number that is written in a text. A comma is taken out first, as in 1,200, and a minus sign is not
#'   read.
#'
#' @name text_words
#' @aliases lower upper trim characters starts_with ends_with contains join_text split_text replace_text first_characters
#'   last_characters characters_from digits_of
#' @examples
#' people <- data.frame(
#'   name = c("  Ann Marie ", "Bob Lee"),
#'   paid = c("$1,200", "$85")
#' )
#' people |>
#'   add(name = trim(name)) |>
#'   add(first = split_text(name, " ", 1), code = upper(first_characters(name, 3)), paid = digits_of(paid))
#' #>        name paid first code
#' #> 1 Ann Marie 1200   Ann  ANN
#' #> 2   Bob Lee   85   Bob  BOB
#'
#' people |> keep(contains(name, "Lee"))
#' #>      name paid
#' #> 1 Bob Lee  $85
NULL

#' Dates, and one kind into another
#'
#' A date that comes from a file is often text, and a step of its own makes it a date: `add(day = to_date(day))`.
#'
#' * `to_date(column, order)`: a text as a date. The year comes first, as in 2026-01-15. `order` is `"month first"` for 01/15/2026
#'   and `"day first"` for 15/01/2026.
#' * `to_datetime(column, order)`: a text as a date with a time of day, such as 2026-01-15 14:30.
#' * `to_number(column)` and `to_text(column)`: a value as a number, and as a text.
#' * `year(column)`, `month(column)`, `day(column)` and `hour(column)`: a part of a date, as a number.
#' * `weekday(column)`: the day of the week, with Monday as 1.
#' * `days_between(start, end)`: how many days there are from one date to another.
#' * `days_after(column, days)`: the date so many days after. A negative number goes back.
#'
#' @name date_words
#' @aliases to_date to_datetime to_number to_text year month day hour weekday days_between days_after
#' @examples
#' orders <- data.frame(on = c("1/2/2026", "1/15/2026"), cost = c("40", "80"))
#' orders |>
#'   add(on = to_date(on, "month first"), cost = to_number(cost)) |>
#'   add(month = month(on), weekday = weekday(on), due = days_after(on, 30))
#' #>           on cost month weekday        due
#' #> 1 2026-01-02   40     1       5 2026-02-01
#' #> 2 2026-01-15   80     1       4 2026-02-14
NULL

#' Columns by their names
#'
#' `where` chooses columns by a question about them, and the question is asked of each column's `name` or of its `kind`.
#'
#' * `where(question)`: the columns for which the answer is yes, in [pick()] and in [lengthen()].
#' * `where(question, value)`: in [add()] and [summarize()], what to make of each of them. `value` stands for the column that is worked
#'   on. `name = "{name}_average"` gives each answer a name. In [rename()], the second part is the new name, made from `name`.
#' * `where_any(question, test)` and `where_every(question, test)`: in [keep()], whether the test holds for any of the columns, or for
#'   every one.
#' * `name`: a column's own name. In [rename()] it needs no `where`: `rename(lower(name))`.
#' * `kind`: what a column holds: `"number"`, `"text"`, `"date"` or `"truth"`.
#' * `all_but(columns...)`: every column but these, in [pick()] and [lengthen()].
#'
#' @name column_words
#' @aliases where where_any where_every name value kind all_but
#' @examples
#' survey <- data.frame(person = c("ana", "ben"), q1 = c(4, 5), q2 = c(NA, 5))
#' survey |> pick(where(starts_with(name, "q")))
#' #>   q1 q2
#' #> 1  4 NA
#' #> 2  5  5
#'
#' # A 0 in the holes of every column that holds numbers.
#' survey |> add(where(kind == "number", first_present(value, 0)))
#' #>   person q1 q2
#' #> 1    ana  4  0
#' #> 2    ben  5  5
#'
#' survey |> summarize(where(kind == "number", average(value), name = "{name}_average"))
#' #>   q1_average q2_average
#' #> 1        4.5          5
#'
#' survey |> keep(where_every(starts_with(name, "q"), value > 4))
#' #>   person q1 q2
#' #> 1    ben  5  5
#'
#' survey |> pick(all_but(person))
#' #>   q1 q2
#' #> 1  4 NA
#' #> 2  5  5
NULL
