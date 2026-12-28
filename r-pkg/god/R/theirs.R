# The next step of a pipeline in another package's word.
#
# **dplyr's word for the next step is the commonest slip of all** (2026-12-27), because a session often holds both packages.
# `sales |> keep(region == "West") |> mutate(profit = revenue - cost)` was answered by R: `no applicable method for 'mutate' applied
# to an object of class "god_pipeline"`. That names neither god nor what to write. So each of these generics has a method for a
# pipeline. God's own verb reads what the reader gave theirs, and the engine answers with its word and with the step put right.

# Each verb of theirs, with the one of god's that reads the same arguments. `""` where none does, and the word alone is told.
god_their_steps <- list(
  base = c(subset = "keep", unique = "drop_duplicates", rbind = "add_rows"),
  utils = c(head = "take", tail = "take_last"),
  # It gave the pipeline back as it was, with every row that has a missing value.
  stats = c(na.omit = "drop_missing"),
  dplyr = c(
    filter = "keep", select = "pick", relocate = "pick", mutate = "add", transmute = "add", arrange = "sort", distinct = "drop_duplicates",
    slice_head = "take", slice_tail = "take_last", slice = "take", left_join = "join", right_join = "join", inner_join = "join", full_join = "join",
    semi_join = "join", anti_join = "join", union_all = "add_rows", rename_with = "rename", group_by = "", count = "", add_count = "",
    tally = "", slice_max = "", slice_min = "", top_n = "", ungroup = "", rowwise = ""
  ),
  tidyr = c(
    pivot_longer = "lengthen", pivot_wider = "widen", gather = "lengthen", spread = "widen", drop_na = "drop_missing",
    replace_na = "fill_missing", complete = "add_combinations", expand = "add_combinations", fill = ""
  ),
  # Its `dcast` looks for a method on its own tables alone.
  data.table = c(melt = "lengthen")
)

# What god's verb is given of it, where the two do not take the same arguments in the same places.
god_as_ours <- function(verb, given) {
  # The next argument with no name, or the one of this name.
  left <- given
  taken <- function(name) {
    at <- if (name %in% names(left)) match(name, names(left)) else which(!nzchar(names(left)))[1L]
    if (is.na(at)) return(NULL)
    part <- left[[at]]
    left <<- left[-at]
    part
  }
  named <- function(part) if (is.character(part) && length(part) == 1L) as.name(part) else part
  switch(verb,
    # `head(west)` shows six rows. `head(west, -2)` shows all but the last two, which no word here does.
    head = , tail = if (!length(given)) list(6) else if (!(is.call(given[[1L]]) && identical(god_called(given[[1L]]), "-"))) given,
    pivot_longer = god_longer_as_ours(given),
    pivot_wider = god_wider_as_ours(given),
    # data.table's, where `id.vars` are the columns that stay.
    melt = {
      given <- god_called_ours(given, c(measure.vars = "cols", variable.name = "names_to", value.name = "values_to"))
      stay <- given[["id.vars"]]
      if (!is.null(stay) && is.null(given[["cols"]])) {
        stay <- if (is.call(stay) && identical(god_called(stay), "c")) as.list(stay)[-1L] else list(stay)
        given <- c(god_given(list(as.call(c(list(as.name("all_but")), lapply(unname(stay), named))))), given[names(given) != "id.vars"])
      }
      god_longer_as_ours(given)
    },
    spread = god_called_ours(given, c(key = "name", value = "value")),
    # `inner_join(vip, "customer")`: what stands behind the table is the key.
    left_join = , right_join = , inner_join = , full_join = , semi_join = , anti_join = {
      bare <- which(!nzchar(names(given)))
      if (length(bare) == 2L && !"by" %in% names(given)) names(given)[[bare[[2L]]]] <- "by"
      if ("by" %in% names(given)) given[["by"]] <- god_keys_as_ours(given[["by"]])
      given
    },
    # `relocate(starts_with("q"))`, with the question that a `where` asks.
    relocate = lapply(given, function(part) {
      asked <- if (is.call(part) && !god_called(part) %in% c("c", "(", "-", "!", ":")) god_columns_asked(part)
      if (is.null(asked)) part else call("where", asked)
    }),
    # `slice(1)` and `slice(1:3)`, from the first row. Any other place has no word.
    slice = {
      place <- taken("")
      first <- function(x) is.numeric(x) && length(x) == 1L && x == 1
      count <- if (first(place)) 1 else if (is.call(place) && identical(god_called(place), ":") && first(place[[2L]]) && is.numeric(place[[3L]])) place[[3L]]
      if (!is.null(count) && all(nzchar(names(left)))) c(list(count), left)
    },
    # `replace_na(list(price = 0))`.
    replace_na = if (length(given) == 1L && is.call(given[[1L]]) && identical(god_called(given[[1L]]), "list")) god_given(as.list(given[[1L]])[-1L]) else given,
    gather = {
      name <- named(taken("key"))
      value <- named(taken("value"))
      if (!is.null(name) && !is.null(value)) c(left[!nzchar(names(left))], list(name = name, value = value))
    },
    # `rename_with(toupper, starts_with("q"))`.
    rename_with = {
      rule <- taken(".fn")
      columns <- taken(".cols")
      asked <- if (!is.null(columns)) god_columns_asked(columns)
      made <- if (!is.null(rule)) god_of_each(rule, left, list(quote(name)))
      if (is.null(made) || (!is.null(columns) && is.null(asked))) NULL
      else if (is.null(columns)) list(made) else list(call("where", asked, made))
    },
    given
  )
}

# The same arguments under god's names for them. `""` for one that has no name here.
god_called_ours <- function(given, ours) {
  known <- names(given) %in% names(ours)
  names(given)[known] <- ours[names(given)[known]]
  given
}

# dplyr's pairs of keys as god writes them: `c("customer" = "id")` and `join_by(customer == id)` are `customer == id`. One that god has no
# word for, such as an inequality, comes back as it is, and `by` says what it takes.
god_keys_as_ours <- function(by) {
  if (!is.call(by) || !god_called(by) %in% c("c", "join_by")) return(by)
  parts <- god_given(as.list(by)[-1L])
  keys <- lapply(seq_along(parts), function(i) {
    ours <- names(parts)[[i]]
    theirs <- if (is.character(parts[[i]])) as.name(parts[[i]][[1L]]) else parts[[i]]
    if (is.call(theirs) && identical(god_called(theirs), "==") && identical(theirs[[2L]], theirs[[3L]])) theirs <- theirs[[2L]]
    if (nzchar(ours) && is.symbol(theirs) && !identical(ours, as.character(theirs))) call("==", as.name(ours), theirs) else theirs
  })
  if (!length(keys) || !all(vapply(keys, function(key) is.symbol(key) || (is.call(key) && identical(god_called(key), "==")), NA))) return(by)
  if (length(keys) == 1L) keys[[1L]] else as.call(c(list(as.name("c")), keys))
}

# **tidyr's names for the two new columns** (2026-12-27). `pivot_longer(c(q1, q2), names_to = "quarter", values_to = "sold")` was told of each
# argument by itself, and never the step.
god_longer_as_ours <- function(given) {
  shape <- god_shape_of_names(given[["names_to"]], given[["names_sep"]], given[["names_prefix"]], pattern = TRUE)
  if (!is.null(shape)) {
    given[["names_to"]] <- shape
    given <- given[!names(given) %in% c("names_sep", "names_prefix", if (is.character(shape) && grepl("{value}", shape, fixed = TRUE)) "values_to")]
  }
  if (is.character(given[["values_to"]])) given[["values_to"]] <- as.name(given[["values_to"]])
  god_called_ours(given, c(cols = "", names_to = "name", values_to = "value"))
}

god_wider_as_ours <- function(given) {
  value <- given[["values_from"]]
  glue <- given[["names_glue"]]
  shape <- if (is.null(glue)) {
    between <- given[["names_sep"]]
    god_shape_of_names(given[["names_from"]], if (is.null(between)) "_" else between, given[["names_prefix"]], pattern = FALSE)
  } else if (is.character(glue) && (is.symbol(value) || is.character(value))) {
    # `{.value}` is the name of the column that the values come from.
    gsub("{.value}", as.character(value), glue, fixed = TRUE)
  }
  if (!is.null(shape)) {
    given[["names_from"]] <- shape
    given <- given[!names(given) %in% c("names_sep", "names_prefix", "names_glue")]
  }
  if (is.character(value) && length(value) == 1L) given[["values_from"]] <- as.name(value)
  # `values_fn = sum` says what to do with several values in one cell.
  if (is.symbol(given[["values_fn"]]) && !is.null(value)) {
    given[["values_from"]] <- as.call(list(given[["values_fn"]], given[["values_from"]]))
    given[["values_fn"]] <- NULL
  }
  god_called_ours(given, c(names_from = "name", values_from = "value", id_cols = "by"))
}

# The name of the new column of names, or the shape of the old names in one text: `names_to = c("question", "year"), names_sep = "_"` is
# `name = "{question}_{year}"`, and `names_prefix = "wk"` stands in front. NULL where they have no such form. `pattern` where the two texts
# are patterns in tidyr, so that only a plain one is read.
god_shape_of_names <- function(parts, between, before, pattern) {
  if (is.null(parts)) return(NULL)
  text <- function(x) {
    if (is.null(x)) return("")
    if (!is.character(x) || length(x) != 1L) return(NULL)
    if (pattern && x %in% c("\\.", "[.]")) return(".")
    marks <- c("{", "}", "\"", "\\", if (pattern) god_pattern_marks)
    if (!any(strsplit(x, "", fixed = TRUE)[[1L]] %in% marks)) x
  }
  between <- text(between)
  before <- text(before)
  if (is.null(between) || is.null(before)) return(NULL)
  parts <- if (is.call(parts) && identical(god_called(parts), "c")) as.list(parts)[-1L] else as.list(parts)
  names <- vapply(parts, function(part) if (is.symbol(part) || is.character(part)) as.character(part)[[1L]] else "", "")
  if (length(names) == 1L && !nzchar(before) && nzchar(names)) return(as.name(names))
  names <- sub("^[.]value$", "value", names)
  if (!length(names) || !all(grepl("^[[:alpha:]_][[:alnum:]_]*$", names)) || (length(names) > 1L && !nzchar(between))) return(NULL)
  paste0(before, paste0("{", names, "}", collapse = between))
}

# What stands behind a verb that no one verb of god's does the work of, in the words of the text form: the groups or the order, how
# many rows, and what a count is called. One that cannot be read leaves the place to the engine, whose line has a word for any column.
god_behind_theirs <- function(verb, given) {
  shown <- function(...) {
    parts <- c(...)
    if (length(parts) && all(nzchar(parts))) paste0(" ", paste(parts, collapse = ", ")) else ""
  }
  # The columns in their brackets, and a value as it is: `group_by(shop, year = year(day))`.
  keys <- function(parts) unlist(lapply(seq_along(parts), function(i) {
    part <- god_unprefixed(god_ungroup(parts[[i]]))
    if (is.call(part) && god_called(part) %in% c("across", "pick", "c")) return(keys(unname(as.list(part)[-1L])))
    if (is.call(part) && god_called(part) %in% c("all_of", "any_of") && length(part) == 2L) {
      held <- tryCatch(eval(part[[2L]], .god$here), error = function(e) NULL)
      return(if (is.character(held) && length(held)) sprintf("[%s]", paste(god_piece(held), collapse = ", ")) else "")
    }
    key <- tryCatch(god_key(part, "by"), god_error = function(e) "")
    name <- names(parts)[i]
    if (length(name) && nzchar(name) && nzchar(key)) sprintf("[%s] as %s", god_piece(name), key) else key
  }))
  value <- function(part) if (!is.null(part)) keys(list(part))
  if (verb %in% c("group_by", "count", "add_count", "tally")) {
    called <- given[["name"]]
    weight <- value(given[["wt"]])
    return(paste0(
      shown(keys(given[!names(given) %in% c("wt", "sort", "name", ".drop", ".add")])),
      if (length(weight)) paste0(" value", shown(weight)),
      if (is.character(called)) sprintf(" name [%s]", god_piece(called)),
      if (isTRUE(given[["sort"]])) " descending"
    ))
  }
  if (identical(verb, "fill")) {
    up <- identical(given[[".direction"]], "up")
    group <- value(given[["by"]])
    return(paste0(shown(keys(given[!names(given) %in% c(".direction", "by")])), if (length(group)) paste0(" by", shown(group)), if (up) " up"))
  }
  if (!verb %in% c("slice_max", "slice_min", "top_n")) return("")
  given <- god_top_n(verb, given)
  order <- if (is.null(given[["order_by"]])) given[!nzchar(names(given))] else given["order_by"]
  count <- god_rows_asked(verb, given)
  group <- value(given[["by"]])
  paste0(
    shown(value(if (length(order)) order[[1L]]), if (!is.null(count)) sprintf("%d", abs(count))),
    if (length(group)) paste0(" by", shown(group)),
    if (identical(given[["with_ties"]], FALSE)) " without ties"
  )
}

# `top_n(2, price)` has the number first, and `wt` is what the others call `order_by`.
god_top_n <- function(verb, given) {
  if (identical(verb, "top_n")) {
    names(given)[names(given) == "wt"] <- "order_by"
    if (!"n" %in% names(given)) names(given)[which(!nzchar(names(given)))[1L]] <- "n"
  }
  given
}

# `tally(price)` adds up a column, and `count(price)` counts the rows of each price (2026-12-27).
god_weighed <- function(verb, given) {
  first <- which(!nzchar(names(given)))
  if (identical(verb, "tally") && !"wt" %in% names(given) && length(first)) names(given)[first[[1L]]] <- "wt"
  given
}

# How many rows a `slice_max` asks for, a number or what a name holds, and NULL where that is no number of rows. `top_n(-2, price)` is
# dplyr's word for the two smallest.
god_rows_asked <- function(verb, given) {
  if (is.null(given[["n"]])) return(if (is.null(given[["prop"]])) 1L)
  count <- tryCatch(suppressWarnings(as.integer(eval(given[["n"]], .god$here))), error = function(e) NULL)
  if (length(count) == 1L && !is.na(count) && (count > 0L || (count < 0L && identical(verb, "top_n")))) count
}

# And the ones that ask for the table and not for a step, or that god has no word for. Those take what `collect` gives.
god_their_questions <- list(
  # `sum(is.na(west))` was 0 and `duplicated(west)` was FALSE three times, once for each part of the plan.
  base = c("with", "within", "summary", "cbind", "is.na", "anyNA", "duplicated", "anyDuplicated", "t"),
  dplyr = c(
    "pull", "glimpse", "slice_sample", "sample_n", "sample_frac", "reframe", "nest_by", "group_split", "group_modify",
    "group_map", "do", "cross_join", "nest_join", "filter_out", "tbl_vars"
  ),
  tidyr = c("separate", "separate_rows", "extract", "unite", "nest", "unnest", "uncount")
)

# The pipeline, what the reader gave the verb behind it, and the place where they wrote it. `rbind` and `cbind` look for their method
# from inside, so the reader's own call is the one before.
#
# **A function of dplyr's can call a verb of its own** (2026-12-27). `top_n(price, n = 2)` asked `filter` for `{{ n }}`, and its reader was
# told of a `filter` that they never wrote. The call is the one from outside of the package.
god_asked_of <- function(verb, ..., calls, places) {
  inside <- verb %in% c("rbind", "cbind")
  call <- calls[[if (inside) 2L else 1L]]
  here <- places[[if (inside) 2L else 1L]]
  frames <- sys.frames()
  while (isNamespace(topenv(here)) && getNamespaceName(topenv(here)) %in% c("dplyr", "tidyr")) {
    at <- which(vapply(frames, identical, NA, here))
    if (!length(at)) break
    at <- at[[length(at)]]
    call <- sys.call(at)
    here <- if (sys.parents()[[at]]) frames[[sys.parents()[[at]]]] else globalenv()
    if (nzchar(god_called(call))) verb <- god_called(call)
  }
  list(plan = if (inherits(..1, "god_pipeline")) ..1 else ..2, given = god_given(as.list(call)[-(1:2)]), here = here, verb = verb, call = call)
}

# What a verb was given, each with a name or `""`. dplyr's word for the group is god's with a dot in front.
god_given <- function(given) {
  names(given) <- if (is.null(names(given))) rep("", length(given)) else sub("^[.]by$", "by", names(given))
  given
}

# `lubridate::year(day)` as `year(day)`, and rlang's `.data$day` as `day`. A line in the grammar's words has neither in it.
god_without_packages <- function(e) {
  if (!is.call(e)) return(e)
  if (identical(e[[1L]], as.name("::")) || identical(e[[1L]], as.name(":::"))) return(e[[3L]])
  if (length(e) == 3L && identical(e[[2L]], quote(.data)) && (identical(e[[1L]], as.name("$")) || (identical(e[[1L]], as.name("[[")) && is.character(e[[3L]])))) {
    return(as.name(as.character(e[[3L]])))
  }
  for (i in seq_along(e)) {
    if (identical(e[[i]], quote(expr = )) || is.null(e[[i]])) next
    e[[i]] <- god_without_packages(e[[i]])
  }
  e
}

# The steps that wait for this one, from the inside to the outside, each as the reader wrote it without its table. R asks the last step
# of a pipeline for the one before it, so the calls round this one are the steps behind it. `%>%` holds them all in one call.
god_steps_behind <- function(call, calls) {
  apart <- function(e) as.call(as.list(e)[-2L])
  # In the calls of a method R names the method: `group_by.god_pipeline(west, shop)`.
  same <- function(a, b) {
    is.call(a) && identical(god_called(a), sub("[.]god_pipeline$", "", god_called(b))) && identical(as.list(a)[-1L], as.list(b)[-1L])
  }
  steps <- list()
  now <- call
  for (outer in rev(calls)) {
    if (length(outer) > 1L && same(outer[[2L]], now)) {
      steps <- c(steps, list(apart(outer)))
      now <- outer
    }
  }
  if (length(steps)) return(steps)
  chain <- function(e) if (is.call(e) && identical(e[[1L]], as.name("%>%"))) c(chain(e[[2L]]), list(e[[3L]])) else list(e)
  for (outer in calls) {
    parts <- chain(outer)
    at <- which(vapply(parts, same, NA, apart(call)))
    if (length(at)) return(parts[-seq_len(at[[1L]])])
  }
  list()
}

# **The step behind a `rowwise()` is the reader's question** (2026-12-28): `rowwise() |> mutate(most = max(jan, feb))`. It was told to
# collect the table. `mean(c(jan, feb))` is of each row there, and of both columns whole anywhere else.
god_with_the_row <- function(told, asked, calls) {
  behind <- god_steps_behind(asked$call, calls)
  if (!length(behind)) return(told)
  across <- function(e) {
    if (!is.call(e)) return(e)
    one <- if (length(e) > 1L) e[[2L]]
    if (god_called(e) %in% c("sum", "mean", "min", "max", "median", "sd") && is.call(one) && identical(one[[1L]], as.name("c")) &&
          length(one) > 2L && all(vapply(as.list(one)[-1L], is.symbol, NA))) {
      e[[2L]] <- call("c_across", one)
      return(e)
    }
    for (i in seq_along(e)) if (!identical(e[[i]], quote(expr = )) && !is.null(e[[i]])) e[[i]] <- across(e[[i]])
    e
  }
  step <- behind[[1L]]
  verb <- god_called(step)
  if (!verb %in% c("mutate", "transmute", "filter")) return(told)
  given <- lapply(god_given(as.list(step)[-1L]), function(each) across(god_without_packages(each)))
  said <- tryCatch(god_said_first(god_said_of(verb, asked$plan, given, asked$here)), error = function(e) "")
  # Any other answer about many rows is of the whole table without the `rowwise()`.
  if (grepl("cross the columns of each row|read across a row", said)) paste0(god_said_first(told), ". ", said) else told
}

god_told_the_word <- function(generic) {
  force(generic)
  function(...) {
    asked <- god_asked_of(generic, ..., calls = list(sys.call(), sys.call(-1L)), places = list(parent.frame(), parent.frame(2L)))
    ours <- unlist(unname(god_their_steps))
    if (!asked$verb %in% names(ours) || (asked$verb %in% c("slice", "head", "tail") && is.null(god_as_ours(asked$verb, asked$given)))) {
      return(god_told_to_collect_first(asked))
    }
    .god$here <- asked$here
    asked$given <- god_weighed(asked$verb, lapply(asked$given, god_without_packages))
    told <- god_said_of(asked$verb, asked$plan, asked$given, asked$here)
    if (identical(asked$verb, "group_by")) told <- god_with_the_groups(told, asked, sys.calls())
    if (identical(asked$verb, "rowwise")) told <- god_with_the_row(told, asked, sys.calls())
    god_stop(told, call. = FALSE)
  }
}

# The pipeline with one more step in it, what god's own verb says against that step, or nothing where R stopped it.
god_step_read <- function(ours, plan, given, here, theirs = FALSE) {
  was <- .god$theirs
  .god$theirs <- theirs
  on.exit(.god$theirs <- was)
  tryCatch(eval(as.call(c(list(get(ours, mode = "function"), plan), given)), here), god_error = identity, error = function(e) NULL)
}

# A table held here can be given a number for each row before the pipeline, and a refusal about the order says so.
god_held_here <- function(tables) if (!any(vapply(tables, god_is_there, NA))) "--places"

# What is said of a verb of theirs, with what its reader gave it.
god_said_of <- function(verb, plan, given, here) {
  told <- switch(verb,
    distinct = god_distinct_of_made(plan, given, here),
    subset = god_subset_of_both(plan, given, here),
    relocate = god_moved_beside(plan, given, here),
    pivot_longer = , gather = , pivot_wider = god_pivot_in_two(verb, plan, given, here)
  )
  if (!is.null(told)) return(told)
  # `filter(id > 3, !(kind %in% "dog"))`: both have to hold, and the line has the two in one (2026-12-28). It was the reader's own words, and
  # lost the rows with no kind, which their `%in%` keeps.
  asked <- if (is.null(names(given))) rep(TRUE, length(given)) else !nzchar(names(given))
  joined <- identical(verb, "filter") && sum(asked) > 1L
  if (joined) {
    apart <- lapply(given[asked], function(each) if (is.call(each) && identical(each[[1L]], as.name("|"))) call("(", each) else each)
    given <- c(god_given(list(Reduce(function(left, right) call("&", left, right), unname(apart)))), given[!asked])
  }
  ours <- if (identical(verb, "summarise")) "summarize" else unlist(unname(god_their_steps))[[verb]]
  own <- if (nzchar(ours)) god_as_ours(verb, given)
  step <- if (!is.null(own)) god_step_read(ours, plan, own, here, theirs = TRUE)
  made <- if (inherits(step, "god_pipeline")) .subset2(step, "steps")
  # What that step has behind its verb.
  rest <- if (!nzchar(ours)) god_behind_theirs(verb, given) else if (length(made)) sub("^[a-z_]+", "", made[[length(made)]]) else ""
  tables <- .subset2(if (length(made)) step else plan, "tables")
  count <- if (verb %in% c("slice_max", "slice_min", "top_n")) god_rows_asked(verb, god_top_n(verb, given)) else 1L
  # A word of the text form has no dot in it, and tidyr's word for the same step is as long.
  word <- if (isTRUE(count < 0L)) "slice_min" else sub("^na[.]omit$", "drop_na", verb)
  asked <- paste0(god_written(plan), "\n  then ", word, rest)
  told <- tryCatch(
    god_call(c(columns_args(tables, .subset2(plan, "source"), asked = asked), "--names", god_held_here(tables), "--language", "r"), asked),
    god_error = conditionMessage
  )
  told <- gsub(word, verb, told, fixed = TRUE)
  if (joined) told <- sub("The grammar's word for it is `keep`", "The grammar's word for it is `keep`, which takes one question, and two that both have to hold are joined by `&`", told, fixed = TRUE)
  # What god's own verb says against the arguments stands behind the word, so that the step is put right at once.
  if (inherits(step, "god_error")) told <- god_and_then(told, conditionMessage(step))
  # `slice_max(price, prop = 0.1)`: the line counts rows, so it says so.
  if (is.null(count)) {
    more <- if (is.null(given[["prop"]])) "counts the rows to keep. Write your own number in place of 5" else "counts rows, and takes no share of them"
    told <- sub("`\n  |", sprintf("`. `take` %s\n  |", more), told, fixed = TRUE)
  }
  # `fill(price, .direction = "downup")` goes on from the other end.
  if (identical(verb, "fill") && any(c("downup", "updown") %in% given[[".direction"]])) {
    told <- sub("`\n  |", "`. That fills one way. To fill the cells that are left, sort the other way round and write it again\n  |", told, fixed = TRUE)
  }
  told
}

# What is said of a `distinct` that works a column out, `distinct(shop, year = year(day))`: what is said of the columns by their names, with
# the `add` that makes them in front of each line. NULL where that `add` cannot be put right.
god_distinct_of_made <- function(plan, given, here) {
  call <- vapply(given, is.call, NA) & !nzchar(names(given))
  if (sum(call) == 1L) names(given)[call] <- "key"
  made <- nzchar(names(given)) & !names(given) %in% c(".keep_all", "by")
  add <- if (any(made)) god_put_right("mutate", plan, given[made], here)
  if (is.null(add)) return(NULL)
  given[made] <- lapply(names(given)[made], as.name)
  names(given)[made] <- ""
  paste0(gsub("`|> ", sprintf("`|> %s |> ", add$line), god_said_first(god_said_of("distinct", add$plan, given, here)), fixed = TRUE), add$more)
}

# **tidyr's arguments in a verb of god's** (2026-12-27). `lengthen(q1, q2, names_to = "quarter", values_to = "sold")` was told of each of
# them by itself, and the reader put the step together. Nothing is said where there is none of theirs, or where one has no word here.
god_in_our_words <- function(verb) {
  ours <- c("", "name", "value", "by", "missing", "giving", ".data")
  given <- god_given(as.list(.god$call)[-(1:2)])
  theirs <- setdiff(names(given), ours)
  if (!length(theirs)) return(invisible(NULL))
  was <- mget(c("call", "here", "own", "now"), envir = .god)
  made <- tryCatch(god_put_right(if (identical(verb, "lengthen")) "pivot_longer" else "pivot_wider", was$now$pipeline, given, was$here),
                   god_error = function(e) NULL)
  list2env(was, envir = .god)
  if (is.null(made)) return(invisible(NULL))
  words <- sprintf("`%s`", theirs)
  words <- if (length(words) == 1L) paste("no argument called", words)
           else sprintf("no arguments called %s and %s", paste(words[-length(words)], collapse = ", "), words[[length(words)]])
  god_stop(sprintf("`%s` takes %s. In god's words the step is %s%s", verb, words, god_coded(made$line), made$more), call. = FALSE)
}

# What is said of base R's `subset(west, price > 8, select = c(id, shop))`, which chooses rows and columns in one call (2026-12-27). It
# was told one `keep` of the two. NULL where it chooses rows alone, or where one of the two has no line.
god_subset_of_both <- function(plan, given, here) {
  bare <- which(!nzchar(names(given)))
  rows <- if ("subset" %in% names(given)) match("subset", names(given)) else bare[1L]
  columns <- if ("select" %in% names(given)) match("select", names(given)) else setdiff(bare, rows)[1L]
  if (is.na(columns)) return(NULL)
  first <- if (!is.na(rows)) god_put_right("filter", plan, god_given(unname(given[rows])), here)
  if (!is.na(rows) && is.null(first)) return(NULL)
  second <- god_put_right("select", if (is.null(first)) plan else first$plan, god_given(unname(given[columns])), here)
  if (is.null(second)) return(NULL)
  sprintf("`subset` is not one of the verbs. The grammar's word %s: %s%s",
          if (is.null(first)) "for the columns is `pick`" else "for the rows is `keep`, and `pick` for the columns",
          god_coded(paste(c(first$line, second$line), collapse = " |> ")), paste0(first$more, second$more))
}

# What is said of a `relocate(price, .before = shop)`, with the columns that stand in front of that place by their names (2026-12-27). NULL
# where no place is named, or where more than six columns stand in front of it.
god_moved_beside <- function(plan, given, here) {
  place <- intersect(names(given), c(".before", ".after"))
  moved <- given[!names(given) %in% place]
  if (length(place) != 1L || !length(moved)) return(NULL)
  # The columns that a `select` of them would keep, `c(q1, q2)`, `starts_with("q")` and `q1:q3` among them.
  moving <- god_names_chosen(moved, plan, here)
  columns <- god_columns_now(list(pipeline = plan))
  beside <- given[[place]]
  beside <- if (is.symbol(beside) || is.character(beside)) as.character(beside)[[1L]]
            else if (is.call(beside) && identical(god_called(beside), "last_col") && length(beside) == 1L) columns[[length(columns)]]
            else NA_character_
  stay <- setdiff(columns, moving)
  at <- match(beside, stay)
  # The last column can be one of those that move there.
  if (is.na(at) && beside %in% moving && identical(beside, columns[[length(columns)]]) && identical(place, ".after")) at <- length(stay)
  if (is.na(at) || !length(moving)) return(NULL)
  front <- stay[seq_len(if (identical(place, ".before")) at - 1L else at)]
  chosen <- function(names) lapply(names, as.name)
  others <- function(names) list(as.call(c(list(as.name("all_but")), chosen(names))))
  if (length(front) > 6L && length(front) < length(stay)) return(NULL)
  parts <- if (length(front) == length(stay)) c(others(moving), chosen(moving)) else c(chosen(c(front, moving)), others(c(front, moving)))
  step <- as.call(c(list(as.name("pick")), parts))
  if (is.null(god_with_steps(plan, list(step), here))) return(NULL)
  sprintf("`relocate` is not one of the verbs. The grammar's word for it is `pick`, which holds its columns in the order written: %s", god_coded(god_shown(step)))
}

# The names of the columns that a `select` of these would keep at this step, or NULL.
god_names_chosen <- function(given, plan, here) {
  made <- god_put_right("select", plan, god_given(unname(given)), here)
  if (!is.null(made)) god_columns_now(list(pipeline = made$plan))
}

# What is said of the two of tidyr's verbs where they take more than one step here (2026-12-27): `values_drop_na = TRUE` drops the rows with
# no value, `names_transform = as.integer` makes numbers of the names, and `values_from = c(price, qty)` reads several columns, which a
# `lengthen` makes one. NULL for any other, or where no line does it.
god_pivot_in_two <- function(verb, plan, given, here) {
  values <- given[["values_from"]]
  drops <- isTRUE(given[[if (identical(verb, "gather")) "na.rm" else "values_drop_na"]])
  turned <- given[["names_transform"]]
  if (is.call(turned) && identical(god_called(turned), "list") && length(turned) == 2L) turned <- turned[[2L]]
  number <- is.symbol(turned) && as.character(turned) %in% c("as.integer", "as.numeric", "as.double", "parse_number")
  if (verb %in% c("pivot_longer", "gather") && (drops || number)) {
    made <- god_put_right(verb, plan, given[!names(given) %in% c(if (drops) c("values_drop_na", "na.rm"), if (number) "names_transform")], here)
    # tidyr's `gather(quarter, amount, q1, q2)` has the two names first, with or without quotes.
    to <- if (!identical(verb, "gather")) given[["values_to"]]
          else if (is.null(given[["value"]])) unname(given[!nzchar(names(given))])[if (is.null(given[["key"]])) 2L else 1L][[1L]] else given[["value"]]
    value <- if (is.character(to)) as.name(to) else if (is.symbol(to)) to else quote(value)
    name <- if (is.null(given[["names_to"]])) "name" else given[["names_to"]]
    if (is.null(made) || (number && !(is.character(name) && length(name) == 1L))) return(NULL)
    behind <- c(if (drops) list(call("drop_missing", value)),
                if (number) list(as.call(c(list(as.name("add")), stats::setNames(list(call("to_number", as.name(name))), name)))))
    if (is.null(god_with_steps(made$plan, behind, here))) return(NULL)
    lines <- c(made$line, vapply(behind, god_shown, ""))
    more <- c(if (drops) "`drop_missing` leaves out the rows with no value", if (number) "`to_number` makes numbers of the names")
    word <- sprintf("is `lengthen`, %sand %s", if (length(more) > 1L) paste0(more[[1L]], ", ") else "", more[[length(more)]])
  } else if (identical(verb, "pivot_wider") && is.call(values) && identical(god_called(values), "c") && length(values) > 2L) {
    first <- god_put_right("pivot_longer", plan, god_given(list(values)), here)
    from <- given[["names_from"]]
    given[["names_from"]] <- as.call(c(list(as.name("c"), quote(name)), if (is.call(from)) as.list(from)[-1L] else list(from)))
    given[["values_from"]] <- quote(value)
    made <- if (!is.null(first)) god_put_right(verb, first$plan, given, here)
    if (is.null(made)) return(NULL)
    lines <- c(first$line, made$line)
    word <- "is `widen`, which reads one column of values, and `lengthen` makes one of these"
  } else {
    return(NULL)
  }
  sprintf("`%s` is not one of the verbs. The grammar's word for it %s: %s%s", verb, word, god_coded(paste(lines, collapse = " |> ")), made$more)
}

# The first line of one message, and another behind it.
god_and_then <- function(told, more) {
  more <- sub("^illegal: ", "", trimws(more))
  if (!startsWith(more, "god ")) more <- paste0(toupper(substr(more, 1L, 1L)), substring(more, 2L))
  sprintf("%s. %s", god_said_first(told), more)
}

# What is said of a `group_by()`, with the reader's own next step and the groups in it.
#
# **`group_by(shop) |> summarise(spent = sum(price))` is one step of god's** (2026-12-27). R asks for the `group_by` first, so it was told
# alone, with a count of the rows for its example. The steps that wait for it are known, and the first one that works on groups is shown
# whole.
#
# **The steps before that one stand in the line too.** `group_by(shop) |> filter(price > 8) |> summarise(n = n())` was told
# `summarize(n = row_count(), by = shop)`, which counts the cheap ones as well and says nothing of it.
god_with_the_groups <- function(told, asked, calls) {
  here <- asked$here
  groups <- god_groups_named(asked$given[!names(asked$given) %in% c(".add", ".drop")], here, asked$plan)
  if (is.null(groups)) return(told)
  theirs <- unlist(unname(god_their_steps))
  so_far <- list(plan = asked$plan, lines = character(), more = "")
  # A step that works on no group, put in front of the one that does.
  passed <- function(made) {
    so_far <<- list(plan = made$plan, lines = c(so_far$lines, made$line), more = paste0(so_far$more, made$more))
  }
  if (length(groups$made)) {
    made <- god_put_right("mutate", so_far$plan, groups$made, here)
    if (is.null(made)) return(told)
    passed(made)
  }
  # Where something is wrong with the groups themselves, that comes first.
  if (is.null(god_with_steps(so_far$plan, list(as.call(c(list(as.name("pick")), groups$names))), here))) return(told)
  lead <- sub("(works on them).*$", "\\1", god_said_first(told))
  # The steps so far, where none of them works on the groups.
  as_they_are <- function() paste0(lead, sprintf(". The whole of it: %s%s", god_coded(paste(so_far$lines, collapse = " |> ")), so_far$more))
  answer <- told
  # **A count of the rows is no answer to a step that has no words here** (2026-12-27). It ran, and counted rows, where the reader had
  # asked for `rank(-amount)` or `nest()`. So the message has the groups' place, and what is wrong with the step itself.
  or_the_place <- function(answer) {
    if (!identical(answer, told)) return(answer)
    place <- sprintf("%s, as %s", lead, god_coded(paste("by =", god_shown(groups$by))))
    if (!verb %in% c(names(theirs), "summarize", "add", "keep")) {
      # `collect(...)`, `nrow(...)` or the reader's own function around it is no step, so the groups stand alone.
      a_step <- verb %in% unlist(god_their_questions) || any(vapply(c("dplyr", "tidyr"), function(from) {
        isNamespaceLoaded(from) && verb %in% getNamespaceExports(from)
      }, NA))
      # The steps in front of a `collect()` or inside a `print(...)` are the reader's question (2026-12-28), and a count of the rows is not.
      if (!a_step || verb %in% c("collect", "compute", "collapse", "as_tibble", "tibble")) return(if (length(so_far$lines)) as_they_are() else told)
      return(sprintf("%s. `summarize` makes one row of each group, and `add` puts its answer beside every row. god has no word for `%s`, and `collect` makes a table that it can take",
                     place, verb))
    }
    said <- tryCatch(god_said_behind(verb, god_said_first(god_said_of(god_word_for_engine(verb), so_far$plan, given, here))), error = function(e) "")
    # A whole line of that step has no groups in it.
    if (!nzchar(said) || length(god_lines_in(said))) place else paste0(place, said)
  }
  undone <- FALSE
  # What is said of the first step that works on the groups, and whether one behind it works on them too.
  first <- NULL
  again <- FALSE
  ending <- function(answer) if (is.null(first) || again) answer else first
  # A step behind that one that has no line of its own.
  with_its_groups <- function() {
    said <- if (again) as_they_are() else first
    paste0(said, sprintf(". The groups are there for `%s` behind it too, as %s", verb, god_coded(paste("by =", god_shown(groups$by)))))
  }
  for (step in god_steps_behind(asked$call, calls)) {
    verb <- sub("^summarise$", "summarize", god_called(step))
    # god leaves no groups behind, so there is nothing to say of `.groups`.
    given <- god_weighed(verb, lapply(god_given(as.list(step)[-1L]), god_without_packages))
    left_there <- given[[".groups"]]
    given <- given[names(given) != ".groups"]
    # `slice(which.max(amount))` is the first of the largest.
    if (identical(verb, "slice") && length(given) == 1L && god_called(given[[1L]]) %in% c("which.max", "which.min") && length(given[[1L]]) == 2L) {
      verb <- if (identical(god_called(given[[1L]]), "which.max")) "slice_max" else "slice_min"
      given <- list(given[[1L]][[2L]], n = 1, with_ties = FALSE)
    }
    ranked <- god_ranked(given)
    given <- ranked$given
    ours <- if (verb %in% names(theirs)) theirs[[verb]] else verb
    # The steps behind an `ungroup()` have no groups (2026-12-28), and it is no step itself.
    if (identical(verb, "ungroup") && !length(given)) {
      if (!is.null(first) && !again) return(first)
      undone <- TRUE
      if (length(so_far$lines)) answer <- as_they_are()
      next
    }
    if (undone && !identical(verb, "group_by")) {
      made <- if (verb %in% c(names(theirs), "summarize", "add", "keep")) god_put_right(verb, so_far$plan, given, here)
      if (is.null(made)) {
        rest <- verb %in% c(names(theirs), "summarize", "add", "keep") && length(so_far$lines)
        return(if (rest) sprintf("%s. The steps before `%s`: %s%s", lead, verb, god_coded(paste(so_far$lines, collapse = " |> ")), so_far$more) else or_the_place(answer))
      }
      passed(made)
      answer <- as_they_are()
      next
    }
    undone <- FALSE
    # A second `group_by` takes the place of the first, and `.add = TRUE` goes beside it.
    if (identical(verb, "group_by")) {
      if (!is.null(first) && !again) return(first)
      more <- god_groups_named(given[!names(given) %in% c(".add", ".drop")], here, so_far$plan)
      if (is.null(more) || length(more$made)) return(ending(or_the_place(answer)))
      groups <- if (isTRUE(given[[".add"]])) god_group_of(unique(c(groups$names, more$names))) else more
      next
    }
    # `group_by(shop) |> distinct(customer)` keeps the group beside it.
    if (identical(verb, "distinct") && length(given) && !any(nzchar(names(given)))) {
      made <- god_put_right(verb, so_far$plan, god_given(unique(c(groups$names, unname(given)))), here)
      if (is.null(made)) return(ending(or_the_place(answer)))
      passed(made)
      answer <- as_they_are()
      next
    }
    if (ours %in% c("keep", "pick", "sort", "rename", "join", "drop_missing", "fill_missing")) {
      made <- god_put_right(verb, so_far$plan, given, here, groups$names)
      # A `filter` that asks about its group works on it, and is more than a `keep`: `filter(row_number() == 1)` is `take(1)` with no groups.
      if (!is.null(made) && (!identical(ours, "keep") || identical(made$verbs, "keep"))) {
        passed(made)
        groups <- god_groups_renamed(groups, if (identical(ours, "rename")) given)
        # `arrange(price, .by_group = TRUE)` puts the groups in order, and that may be all that was asked.
        if (identical(verb, "arrange") && isTRUE(given[[".by_group"]])) answer <- as_they_are()
        next
      }
      if (!identical(ours, "keep")) return(ending(or_the_place(answer)))
    } else if (!verb %in% c("fill", "count", "tally", "add_count", "slice_max", "slice_min", "top_n") &&
               (!ours %in% c("summarize", "add", "take", "take_last") || verb %in% c("head", "tail"))) {
      return(ending(or_the_place(answer)))
    }
    whole <- god_told_with_groups(verb, so_far, given, groups, here)
    # A new column that asks nothing of its group stands in front of a step that does.
    made <- if (identical(ours, "add") && !identical(verb, "add_count")) god_put_right(verb, so_far$plan, given, here, groups$names)
    alone <- !is.null(made) && !god_of_many_rows(made$line)
    if (alone) passed(made)
    if (!is.null(whole)) answer <- paste0(lead, ranked$said(whole)) else if (alone) answer <- as_they_are()
    if (alone) next
    if (is.null(whole)) return(if (is.null(first)) or_the_place(answer) else with_its_groups())
    # **The groups stay for the steps behind it** (2026-12-28). `group_by(shop) |> mutate(n = n()) |> summarise(top = max(price))` was told its
    # `mutate` alone, and the `summarise` made one row of the whole table. dplyr's own takes the last group away.
    if (is.null(first)) first <- answer else again <- TRUE
    if (verb %in% c("summarize", "tally") && !identical(left_there, "keep")) {
      if (identical(left_there, "drop") || length(groups$names) < 2L) {
        if (!again) return(first)
        undone <- TRUE
      } else {
        groups <- god_group_of(groups$names[-length(groups$names)])
      }
    }
    so_far <- god_gone_on(whole, asked$plan, here)
    if (is.null(so_far)) return(answer)
  }
  if (identical(answer, told) && length(so_far$lines)) as_they_are() else if (again || is.null(first)) answer else first
}

# The steps of the last line in a message, with the plan behind them and what is said behind the line. NULL where the line does not stand.
god_gone_on <- function(said, plan, here) {
  lines <- god_lines_in(said)
  if (!length(lines)) return(NULL)
  line <- lines[[length(lines)]]
  plan <- god_with_steps(plan, god_steps_of(line$text), here)
  if (is.null(plan)) NULL else list(plan = plan, lines = sub("^[|]> ", "", line$text), more = sub("^ says the same in one step", "", substring(said, line$to + 1L)))
}

# `rank(-price)`, `rank(desc(price))` and `row_number(desc(price))` behind a group. god's `rank` takes the direction as `desc`, so each goes to
# the engine as dplyr's `min_rank(desc(price))`, and `said` puts right what is said of it, with what is different where rows tie.
god_ranked <- function(given) {
  first <- NULL
  more <- character()
  turned <- function(e) {
    if (!is.call(e)) return(e)
    op <- god_called(e)
    of <- if (op %in% c("rank", "row_number") && length(e) == 2L && is.null(names(e))) god_ungroup(e[[2L]])
    down <- is.call(of) && length(of) == 2L && god_called(of) %in% c("-", "desc")
    if (down || (identical(op, "row_number") && is.symbol(of))) {
      if (is.null(first)) first <<- paste0("`rank` names the column that it goes by", if (down) ", and `desc` turns the order round")
      more <<- unique(c(more, if (identical(op, "rank")) ". Rows that tie share the first of their places, and R's `rank()` gives them the middle one"
                              else ". Rows that tie share a place, and `row_number()` gives each its own"))
      return(call("min_rank", if (down) call("desc", of[[2L]]) else of))
    }
    for (i in seq_along(e)[-1L]) if (!identical(e[[i]], quote(expr = )) && is.call(e[[i]])) e[[i]] <- turned(e[[i]])
    e
  }
  given <- lapply(given, turned)
  said <- function(told) {
    if (is.null(first)) return(told)
    paste0(sub("There is no function called `min_rank`; the grammar's word for it is `rank`", first, told, fixed = TRUE), paste(more, collapse = ""))
  }
  list(given = given, said = said)
}

# What is said of the step that works on the groups, with the ones in front of it in the line. NULL where the groups have no place in it, for
# this would say less than the `group_by` alone.
god_told_with_groups <- function(verb, so_far, given, groups, here) {
  # A `tally` counts the rows, where it is not told what to add up.
  if (identical(verb, "tally") && !"wt" %in% names(given)) verb <- "count"
  counts <- verb %in% c("count", "tally", "add_count")
  # A grouped table keeps its groups, whatever a `transmute` names.
  if (identical(verb, "transmute")) given <- c(god_given(setdiff(groups$names, c(unname(given), lapply(names(given), as.symbol)))), given)
  given <- if (counts) c(god_given(groups$names), given) else c(given, list(by = groups$by))
  # The engine puts a step right that begins with another library's word, so god's own goes to it under one.
  said <- god_said_behind(verb, god_said_first(god_said_of(god_word_for_engine(verb), so_far$plan, given, here)))
  by <- if (counts) "by = " else sprintf("by = %s", god_shown(groups$by))
  # `filter(!duplicated(day))` in a group of `shop` is the first row of each shop and day (2026-12-28).
  more <- if (length(groups$names) > 1L) sub("[)]$", ", ", by) else sub("^by = (.*)$", "by = c(\\1, ", by)
  lines <- Filter(function(line) grepl(by, line$text, fixed = TRUE) || (!counts && grepl(more, line$text, fixed = TRUE)), god_lines_in(said))
  if (!length(lines)) return(NULL)
  # A message can have two lines, `add` with `keep` and then the one `take` that says the same.
  for (line in rev(lines)) {
    whole <- paste(c(so_far$lines, sub("^[|]> ", "", line$text)), collapse = " |> ")
    if (startsWith(line$text, "|> ")) whole <- paste("|>", whole)
    before <- substr(said, 1L, line$from - 1L)
    # The word is one step's, and the line is all of them.
    if (length(so_far$lines) && !startsWith(whole, "|> ")) before <- sub("(is `[a-z_]+`|after a `sort`): $", "\\1. The whole of it: ", before)
    said <- paste0(before, god_coded(whole), substring(said, line$to + 1L))
  }
  paste0(said, so_far$more)
}

# What is said of one step, as it stands behind another sentence.
god_said_behind <- function(verb, said) {
  said <- if (!identical(god_word_for_engine(verb), verb)) sub("^`[a-z_]+` is not one of the verbs[.] The grammar's word for it is `[a-z_]+`", "", said)
          else sub("^`([a-z_]+)` is not one of the verbs[.] The grammar's word for it is", ". The grammar's word for `\\1` is", said)
  sub("^`[a-z_]+` is not one of the verbs", "", said)
}

god_word_for_engine <- function(verb) {
  switch(verb, summarize = "summarise", add = "mutate", take = "head", take_last = "tail", keep = "filter", pick = "select", verb)
}

# One step that waits behind a `group_by`, put right: its line, the pipeline with it, and what the reader has to know beside it. NULL where no line
# does the same, and where one goes by an order that nobody has said.
#
# `groups` are the columns that dplyr keeps in a grouped table whatever a `select` names.
god_put_right <- function(verb, plan, given, here, groups = list()) {
  theirs <- unlist(unname(god_their_steps))
  if (identical(verb, "arrange") && isTRUE(given[[".by_group"]])) given <- c(god_given(groups), given)
  if (identical(verb, "filter")) given <- god_joined(given)
  if (is.null(given)) return(NULL)
  # God's own verb as it is written, where nothing is wrong with it. `drop_na()` has nothing in it to put right.
  as_it_is <- function(ours, given) {
    step <- as.call(c(list(as.name(ours)), given))
    list(plan = god_with_steps(plan, list(step), here), verbs = ours, line = god_shown(step), more = "")
  }
  made <- if (identical(verb, "arrange")) as_it_is("sort", god_arranged(given))
          else if (!verb %in% names(theirs)) as_it_is(verb, given)
          else if (!length(given) && nzchar(theirs[[verb]])) as_it_is(theirs[[verb]], given)
  if (is.null(made$plan)) {
    said <- god_said_first(god_said_of(god_word_for_engine(verb), plan, given, here))
    lines <- god_lines_in(said)
    if (!length(lines) || grepl("nothing has said", said, fixed = TRUE)) return(NULL)
    line <- lines[[length(lines)]]
    steps <- god_steps_of(line$text)
    more <- substring(said, line$to + 1L)
    # `group_by(w = wday(day))` counts its days from Sunday, and the line from Monday. Of the words in front of the line, that is the one
    # that the reader has to know.
    counts <- regmatches(said, regexpr("counts from Monday, which is 1, to Sunday, which is 7", said, fixed = TRUE))
    if (length(counts) && !grepl(counts, more, fixed = TRUE)) more <- sprintf("%s. `weekday` %s", more, counts)
    made <- list(plan = god_with_steps(plan, steps, here), verbs = vapply(steps, god_called, ""), line = sub("^[|]> ", "", line$text), more = more)
  }
  if (is.null(made$plan)) return(NULL)
  left <- Filter(function(group) !as.character(group) %in% god_columns_now(list(pipeline = made$plan)), groups)
  if (length(left) && verb %in% c("select", "pick", "transmute")) return(god_put_right(verb, plan, c(god_given(left), given), here))
  made
}

# What a message says, without the sentence and the caret below it.
god_said_first <- function(message) sub("^illegal: ", "", strsplit(trimws(message), "\n", fixed = TRUE)[[1L]][[1L]])

# The lines of code in a message, each with its place: the pieces between backticks that are a step of god's or several.
god_lines_in <- function(said) {
  found <- gregexpr("`` .*? ``|`[^`]+`", said, perl = TRUE)[[1L]]
  pieces <- lapply(which(found > 0L), function(i) {
    to <- found[[i]] + attr(found, "match.length")[[i]] - 1L
    list(text = gsub("^`` | ``$|^`|`$", "", substr(said, found[[i]], to)), from = found[[i]], to = to)
  })
  Filter(function(piece) !is.null(god_steps_of(piece$text)), pieces)
}

# The steps of a line, each as a call: `|> sort(day) |> take(1, by = shop)` is a `sort` and a `take`. NULL where it is no step of god's.
god_steps_of <- function(text) {
  e <- tryCatch(str2lang(sub("^[|]> ", "", text)), error = function(error) NULL)
  is_step <- function(e) is.call(e) && god_called(e) %in% c(unlist(unname(god_their_steps)), "summarize")
  steps <- list()
  repeat {
    if (!is_step(e)) return(NULL)
    behind <- length(e) > 1L && !identical(e[[2L]], quote(expr = )) && is_step(e[[2L]])
    steps <- c(list(if (behind) e[-2L] else e), steps)
    if (!behind) return(steps)
    e <- e[[2L]]
  }
}

# A pipeline with more steps behind it, or NULL where the engine or a verb has something against one of them.
god_with_steps <- function(plan, steps, here) {
  for (step in steps) {
    plan <- god_step_read(god_called(step), plan, as.list(step)[-1L], here)
    if (!inherits(plan, "god_pipeline")) return(NULL)
  }
  tryCatch({ suppressMessages(god_check(plan)); plan }, god_error = function(e) NULL)
}

# Whether a line asks about many rows at once, such as the ones of a group. The engine has the list of those words, each behind its kind.
god_of_many_rows <- function(line) {
  words <- strsplit(god_call("--vocabulary", ""), "\t|\n")[[1L]]
  many <- words[which(words %in% c("aggregate", "window")) + 1L]
  any(all.names(str2lang(line)) %in% many)
}

# The questions of a `filter`, all of which have to hold: `filter(price > 8, cost > 2)`.
god_joined <- function(given) {
  given <- given[names(given) != ".preserve"]
  if (!length(given) || any(nzchar(names(given)))) return(NULL)
  either <- function(e) if (is.call(e) && identical(god_called(e), "|")) call("(", e) else e
  god_given(list(if (length(given) == 1L) given[[1L]] else Reduce(function(a, b) call("&", a, b), lapply(unname(given), either))))
}

# The groups behind a `rename`, which gives a group its new name too.
god_groups_renamed <- function(groups, given) {
  old <- vapply(given, function(x) if (is.symbol(x) || is.character(x)) as.character(x)[[1L]] else "", "")
  now <- vapply(groups$names, function(group) { at <- match(as.character(group), old); if (is.na(at)) as.character(group) else names(given)[[at]] }, "")
  god_group_of(lapply(now, as.name))
}

god_group_of <- function(names, made = list()) {
  list(names = names, by = if (length(names) == 1L) names[[1L]] else as.call(c(list(as.name("c")), names)), made = made)
}

# The groups that a `group_by()` was given, each by its name, and the ones that are worked out: `group_by(shop, year = year(day))` and
# `group_by(across(all_of(wanted)))`. One that has no name, `group_by(year(day))`, is called `key`, as the engine's own example calls it.
# `group_by(across(where(is.character)))` is every column of text that `plan` has.
god_groups_named <- function(given, here, plan) {
  names <- made <- list()
  for (i in seq_along(given)) {
    part <- god_unprefixed(god_ungroup(given[[i]]))
    held <- god_word_for_names(part, here)
    if (is.call(part) && identical(god_called(part), "across") && length(part) == 2L) part <- god_unprefixed(god_ungroup(part[[2L]]))
    # `all_of(c("shop", "customer"))` writes the names there.
    if (is.null(held) && is.call(part) && god_called(part) %in% c("all_of", "any_of") && length(part) == 2L) {
      written <- tryCatch(eval(part[[2L]], here), error = function(e) NULL)
      if (is.character(written) && length(written)) held <- list(names = written)
    }
    # `!!sym("shop")`, `!!!syms(c("shop", "day"))` and `{{ shop }}` name them another way.
    if (is.null(held) && !is.null(several <- god_columns_named_by(part))) {
      written <- tryCatch(eval(several, here), error = function(e) NULL)
      if (is.character(written) && length(written)) held <- list(names = written)
    }
    one <- god_column_it_names(part, list(pipeline = plan, here = here))
    if (is.null(held) && !is.null(one)) held <- list(names = one)
    # A question chooses the columns, or a run of them.
    chooses <- is.call(part) && (god_called(part) %in% c("where", "starts_with", "ends_with", "contains", "everything", ":", "-", "!"))
    if (is.null(held) && chooses && length(chosen <- god_names_chosen(list(part), plan, here))) held <- list(names = chosen)
    parts <- if (!is.null(held)) {
      lapply(held$names, as.name)
    } else if (is.call(part) && god_called(part) %in% c("pick", "c")) {
      unname(as.list(part)[-1L])
    } else if (nzchar(names(given)[[i]])) {
      made[[names(given)[[i]]]] <- part
      list(as.name(names(given)[[i]]))
    } else {
      list(part)
    }
    if (length(parts) == 1L && is.call(parts[[1L]]) && is.null(made$key)) {
      made$key <- parts[[1L]]
      parts <- list(quote(key))
    }
    if (!all(vapply(parts, is.symbol, NA))) return(NULL)
    names <- c(names, parts)
  }
  if (length(names)) god_group_of(names, made)
}

# `arrange(shop, desc(day))` as god's `sort` is given it.
god_arranged <- function(given) {
  given <- given[names(given) != ".by_group"]
  turned <- vapply(given, function(x) is.call(x) && god_called(x) %in% c("desc", "-") && length(x) == 2L, NA)
  keys <- unname(lapply(seq_along(given), function(i) if (turned[[i]]) given[[i]][[2L]] else given[[i]]))
  down <- keys[turned]
  c(keys, if (length(down)) list(desc = if (length(keys) == 1L) TRUE else if (length(down) == 1L) down[[1L]] else as.call(c(list(as.name("c")), down))))
}

god_told_to_collect <- function(verb) {
  force(verb)
  function(...) {
    god_told_to_collect_first(god_asked_of(verb, ..., calls = list(sys.call(), sys.call(-1L)), places = list(parent.frame(), parent.frame(2L))))
  }
}

god_told_to_collect_first <- function(asked) {
  line <- as.call(c(list(as.name(asked$verb)), if (any(nzchar(names(asked$given)))) asked$given else unname(asked$given)))
  god_not_yet_a_table(
    asked$plan,
    sprintf("`%s` asks the plan for what the table has", asked$verb),
    sprintf("`collect(pipeline) |> %s` asks the table it makes", paste(trimws(deparse(line, width.cutoff = 500L)), collapse = " "))
  )
}

# **`str` is asked of every name at once**, by `ls.str()` and by an editor's list of what a session holds, and a refusal there ended the
# list. So it says what a pipeline is, and what looks into its table.
god_str <- function(object, ...) {
  name <- .subset2(object, "source")
  steps <- length(.subset2(object, "steps"))
  if (inherits(object, "god_connected")) cat(sprintf(" a table in the connection, `%s`. `str(collect(...))` looks into the rows you bring here\n", name))
  else cat(sprintf(" a pipeline from `%s`, with %d step%s. `str(collect(...))` looks into the table it makes\n", name, steps, if (steps == 1L) "" else "s"))
  invisible(NULL)
}

# **What asks through vctrs** (2026-12-27), as every function of purrr's does, and dplyr's `bind_rows`. `map(west, class)` went through the
# parts of the plan and answered for each of them. The word to say is the one that the reader wrote: the last call of a package's function
# that stands in no package itself.
god_told_by_vctrs <- function(x, ...) {
  frames <- seq_len(sys.nframe() - 1L)
  from <- lapply(sys.parents()[frames], function(at) if (at) sys.frame(at) else globalenv())
  of_a_package <- function(place) isNamespace(topenv(place))
  at <- Filter(function(at) of_a_package(environment(sys.function(at))) && !of_a_package(from[[at]]), frames)
  if (!length(at)) god_not_yet_a_table(x, "it has no values yet", "`collect(pipeline)` makes the table")
  at <- at[[length(at)]]
  call <- sys.call(at)
  asked <- list(plan = x, given = god_given(as.list(call)[-(1:2)]), here = from[[at]], verb = god_called(call), call = call)
  # Where the pipeline stands among the arguments. A call of god's own makes one, and is not asked again.
  is_one <- function(e) {
    if (is.call(e)) return(god_called(e) %in% setdiff(c(unlist(unname(god_their_steps)), "summarize", "god_table"), ""))
    is.symbol(e) && nzchar(as.character(e)) && inherits(get0(as.character(e), envir = asked$here), "god_pipeline")
  }
  place <- which(vapply(as.list(call)[-1L], is_one, NA))
  if (!length(place)) god_not_yet_a_table(x, sprintf("`%s` asks it for what the table has", asked$verb), "`collect(pipeline)` makes the table")
  if (place[[1L]] > 1L || any(nzchar(names(call)[2L]))) {
    call[[place[[1L]] + 1L]] <- as.call(list(as.name("collect"), call[[place[[1L]] + 1L]]))
    line <- paste(trimws(deparse(god_without_packages(call), width.cutoff = 500L)), collapse = " ")
    god_not_yet_a_table(x, sprintf("`%s` asks the plan for what the table has", asked$verb), sprintf("`%s` asks the table it makes", line))
  }
  if (!identical(asked$verb, "bind_rows")) return(god_told_to_collect_first(asked))
  .god$here <- asked$here
  god_stop(gsub("union_all", "bind_rows", god_said_of("union_all", x, asked$given, asked$here), fixed = TRUE), call. = FALSE)
}

# For a package that is loaded, now or later, and never by loading one. `zzz.R` says why.
god_register_their_words <- function(package) {
  if (!isNamespaceLoaded(package)) return(invisible(NULL))
  space <- asNamespace(package)
  if (identical(package, "vctrs")) {
    registerS3method("vec_proxy", "god_pipeline", god_told_by_vctrs, envir = space)
    return(invisible(NULL))
  }
  if (identical(package, "utils")) {
    registerS3method("str", "god_pipeline", god_str, envir = space)
    # `west$` and the Tab key: there is no name to offer, and `names` stops.
    registerS3method(".DollarNames", "god_pipeline", function(x, pattern = "") character(), envir = space)
  }
  # One that this version of the package has not got is passed over, and `top_n`, which calls another.
  there <- function(verb) exists(verb, envir = space, mode = "function") && !identical(verb, "top_n")
  for (verb in Filter(there, names(god_their_steps[[package]]))) {
    registerS3method(verb, "god_pipeline", god_told_the_word(verb), envir = space)
  }
  for (verb in Filter(there, god_their_questions[[package]])) {
    registerS3method(verb, "god_pipeline", god_told_to_collect(verb), envir = space)
  }
  invisible(NULL)
}
