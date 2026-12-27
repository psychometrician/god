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
    tally = "", slice_max = "", slice_min = "", top_n = "", ungroup = ""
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
    # `head(west)` shows six rows.
    head = , tail = if (length(given)) given else list(6),
    # `slice(1)` and `slice(1:3)`, from the first row. Any other place has no word.
    slice = {
      place <- taken("")
      first <- function(x) is.numeric(x) && length(x) == 1L && x == 1
      count <- if (first(place)) 1 else if (is.call(place) && identical(god_called(place), ":") && first(place[[2L]]) && is.numeric(place[[3L]])) place[[3L]]
      if (!is.null(count) && all(nzchar(names(left)))) c(list(count), left)
    },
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
  # `top_n(2, price)` has the number first.
  if (identical(verb, "top_n")) {
    names(given)[names(given) == "wt"] <- "order_by"
    if (!"n" %in% names(given)) names(given)[which(!nzchar(names(given)))[1L]] <- "n"
  }
  if (!verb %in% c("slice_max", "slice_min", "top_n")) return("")
  order <- if (is.null(given[["order_by"]])) given[!nzchar(names(given))] else given["order_by"]
  count <- if (is.null(given[["n"]]) && is.null(given[["prop"]])) 1L else given[["n"]]
  group <- value(given[["by"]])
  paste0(
    shown(value(if (length(order)) order[[1L]]), if (is.numeric(count)) sprintf("%d", as.integer(count))),
    if (length(group)) paste0(" by", shown(group)),
    if (identical(given[["with_ties"]], FALSE)) " without ties"
  )
}

# And the ones that ask for the table and not for a step, or that god has no word for. Those take what `collect` gives.
god_their_questions <- list(
  # `sum(is.na(west))` was 0 and `duplicated(west)` was FALSE three times, once for each part of the plan.
  base = c("with", "within", "summary", "cbind", "is.na", "anyNA", "duplicated", "anyDuplicated", "t"),
  dplyr = c(
    "pull", "glimpse", "slice_sample", "sample_n", "sample_frac", "rowwise", "reframe", "nest_by", "group_split", "group_modify",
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

god_told_the_word <- function(generic) {
  force(generic)
  function(...) {
    asked <- god_asked_of(generic, ..., calls = list(sys.call(), sys.call(-1L)), places = list(parent.frame(), parent.frame(2L)))
    ours <- unlist(unname(god_their_steps))
    if (!asked$verb %in% names(ours) || (identical(asked$verb, "slice") && is.null(god_as_ours("slice", asked$given)))) {
      return(god_told_to_collect_first(asked))
    }
    .god$here <- asked$here
    told <- god_said_of(asked$verb, asked$plan, asked$given, asked$here)
    if (identical(asked$verb, "group_by")) told <- god_with_the_groups(told, asked, sys.calls())
    god_stop(told, call. = FALSE)
  }
}

# The pipeline with one more step in it, what god's own verb says against that step, or nothing where R stopped it.
god_step_read <- function(ours, plan, given, here) tryCatch(
  eval(as.call(c(list(get(ours, mode = "function"), plan), given)), here), god_error = identity, error = function(e) NULL
)

# What is said of a verb of theirs, with what its reader gave it.
god_said_of <- function(verb, plan, given, here, ours = unlist(unname(god_their_steps))[[verb]]) {
  own <- if (nzchar(ours)) god_as_ours(verb, given)
  step <- if (!is.null(own)) god_step_read(ours, plan, own, here)
  made <- if (inherits(step, "god_pipeline")) .subset2(step, "steps")
  # What that step has behind its verb.
  rest <- if (!nzchar(ours)) god_behind_theirs(verb, given) else if (length(made)) sub("^[a-z_]+", "", made[[length(made)]]) else ""
  tables <- .subset2(if (length(made)) step else plan, "tables")
  # A word of the text form has no dot in it, and tidyr's word for the same step is as long.
  word <- sub("^na[.]omit$", "drop_na", verb)
  told <- tryCatch(
    god_call(c(columns_args(tables, .subset2(plan, "source")), "--names", "--language", "r"), paste0(god_written(plan), "\n  then ", word, rest)),
    god_error = conditionMessage
  )
  told <- gsub(word, verb, told, fixed = TRUE)
  # What god's own verb says against the arguments stands behind the word, so that the step is put right at once.
  if (inherits(step, "god_error")) told <- god_and_then(told, conditionMessage(step))
  # `slice_max(price, prop = 0.1)`: the line counts rows, so it says so.
  if (startsWith(verb, "slice_m") && !is.null(given[["prop"]])) {
    told <- sub("`\n  |", "`. `take` counts rows, and takes no share of them\n  |", told, fixed = TRUE)
  }
  told
}

# The first line of one message, and another behind it.
god_and_then <- function(told, more) {
  plain <- function(message) sub("^illegal: ", "", trimws(message))
  more <- plain(more)
  if (!startsWith(more, "god ")) more <- paste0(toupper(substr(more, 1L, 1L)), substring(more, 2L))
  sprintf("%s. %s", plain(strsplit(trimws(told), "\n", fixed = TRUE)[[1L]][[1L]]), more)
}

# What is said of a `group_by()`, with the reader's own next step and the groups in it.
#
# **`group_by(shop) |> summarise(spent = sum(price))` is one step of god's** (2026-12-27). R asks for the `group_by` first, so it was told
# alone, with a count of the rows for its example. The steps that wait for it are known, and the first one that works on groups is shown
# whole. The ones before it are read and passed over: `group_by(id) |> arrange(day) |> mutate(before = lag(price))`.
god_with_the_groups <- function(told, asked, calls) {
  first <- function(message) strsplit(trimws(message), "\n", fixed = TRUE)[[1L]][[1L]]
  here <- asked$here
  groups <- god_groups_named(asked$given[!names(asked$given) %in% c(".add", ".drop")], here)
  # Where something is wrong with the groups themselves, that comes first.
  if (is.null(groups) || !grepl("works on them: `.*`$", first(told))) return(told)
  tried <- function(verb, plan, given) {
    step <- god_step_read(verb, plan, given, here)
    if (inherits(step, "god_pipeline") && is.null(tryCatch(god_check(step), god_error = function(e) NULL))) NULL else step
  }
  theirs <- unlist(unname(god_their_steps))
  plan <- if (length(groups$made)) tried("add", asked$plan, groups$made) else asked$plan
  for (step in god_steps_behind(asked$call, calls)) {
    if (!inherits(plan, "god_pipeline")) return(told)
    verb <- sub("^summarise$", "summarize", god_called(step))
    # god leaves no groups behind, so there is nothing to say of `.groups`.
    given <- god_given(as.list(step)[-1L])
    given <- given[names(given) != ".groups"]
    ours <- if (verb %in% names(theirs)) theirs[[verb]] else verb
    if (ours %in% c("keep", "pick", "sort", "rename", "join", "drop_missing", "fill_missing")) {
      own <- if (identical(verb, "arrange")) god_arranged(given) else if (verb %in% names(theirs)) god_as_ours(verb, given) else given
      made <- if (!is.null(own)) tried(ours, plan, own)
      # A `filter` that asks about its group works on it.
      if (inherits(made, "god_pipeline") || !identical(ours, "keep")) {
        plan <- made
        next
      }
    } else if (!verb %in% c("fill", "count", "tally", "add_count", "slice_max", "slice_min", "top_n") &&
               (!ours %in% c("summarize", "add", "take", "take_last") || verb %in% c("head", "tail"))) {
      return(told)
    }
    counts <- verb %in% c("count", "tally", "add_count")
    given <- if (counts) c(god_given(groups$names), given) else c(given, list(by = groups$by))
    # The engine puts a step right that begins with another library's word, so god's own goes to it under one.
    word <- switch(verb, summarize = "summarise", add = "mutate", take = "head", take_last = "tail", verb)
    said <- sub("^illegal: ", "", first(god_said_of(word, plan, given, here, ours)))
    said <- if (!identical(word, verb)) sub("^`[a-z_]+` is not one of the verbs[.] The grammar's word for it is `[a-z_]+`", "", said)
            else sub("^`([a-z_]+)` is not one of the verbs[.] The grammar's word for it is", ". The grammar's word for `\\1` is", said)
    said <- sub("^`[a-z_]+` is not one of the verbs", "", said)
    # The groups stand in the step, or this says less than the `group_by` alone.
    by <- if (counts) "by = " else sprintf("by = %s", god_shown(groups$by))
    if (!grepl(by, said, fixed = TRUE)) return(told)
    if (length(groups$made)) {
      line <- sub("^.*`((?:[|]> )?[a-z_]+[(].*)`[^`]*$", "\\1", said, perl = TRUE)
      made <- god_shown(as.call(c(list(as.name("add")), groups$made)))
      whole <- if (startsWith(line, "|> ")) sprintf("|> %s %s", made, line) else sprintf("%s |> %s", made, line)
      if (!grepl(by, line, fixed = TRUE)) return(told)
      said <- sub(line, whole, said, fixed = TRUE)
    }
    return(paste0(sub("^illegal: ", "", sub(": `[^`]*`$", "", first(told))), said))
  }
  told
}

# The groups that a `group_by()` was given, each by its name, and the ones that are worked out: `group_by(shop, year = year(day))` and
# `group_by(across(all_of(wanted)))`. NULL where one of them has no name.
god_groups_named <- function(given, here) {
  names <- made <- list()
  for (i in seq_along(given)) {
    part <- god_unprefixed(god_ungroup(given[[i]]))
    held <- god_word_for_names(part, here)
    if (is.call(part) && identical(god_called(part), "across") && length(part) == 2L) part <- god_ungroup(part[[2L]])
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
    if (!all(vapply(parts, is.symbol, NA))) return(NULL)
    names <- c(names, parts)
  }
  if (length(names)) list(names = names, by = if (length(names) == 1L) names[[1L]] else as.call(c(list(as.name("c")), names)), made = made)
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

# For a package that is loaded, now or later, and never by loading one. `zzz.R` says why.
god_register_their_words <- function(package) {
  if (!isNamespaceLoaded(package)) return(invisible(NULL))
  space <- asNamespace(package)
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
