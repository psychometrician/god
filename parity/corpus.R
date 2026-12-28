# The corpus, written in R.
#
# **Sentence for sentence with `corpus.god`, in the same order.** Each one here
# must mean exactly what the same-numbered one there means, and the harness
# checks the two files are the same length so that adding to one and forgetting
# the other fails loudly rather than quietly testing fewer sentences.
#
# This file is what makes the third witness possible. The text form and the R
# form reach the grammar by different routes — one is parsed, the other is built
# — so agreement between them is evidence rather than tautology.

sales |> take(3)
---
sales |> keep(region == "West")
---
sales |> keep(region != "West") |> sort(revenue)
---
sales |> pick(product, revenue)
---
sales |> pick(all_but(cost))
---
sales |> add(margin = revenue - cost) |> pick(product, margin)
---
sales |> summarize(total = total(revenue), orders = row_count(), by = product)
---
sales |>
  summarize(total = total(revenue), by = c(region, product)) |>
  sort(total, desc = TRUE)
---
sales |> summarize(biggest = largest(revenue), smallest = smallest(cost))
---
sales |> keep(revenue > 150 & cost < 100)
---
sales |> keep(is_in(region, "West", "East")) |> summarize(n = row_count(), by = region)
---
sales |> keep(!(region == "West")) |> take(1)
---
sales |> add(net = (revenue - cost) * 2) |> sort(net, desc = TRUE) |> take(2)
---
sales |> summarize(m = average(revenue), by = product) |> keep(m > 200)
---
sales |> sort(revenue, cost, desc = revenue) |> take(4)
---
sales |>
  join(products, by = product) |>
  pick(product, maker, revenue) |>
  sort(revenue, desc = TRUE) |>
  take(3)
---
sales |>
  join(products, unmatched = "none") |>
  summarize(total = total(revenue), by = maker)
---
sales |> drop_duplicates() |> sort(ordered_on) |> take(3)
---
sales |> drop_duplicates() |> summarize(n = row_count(), by = region)
---
sales |>
  rename(area = region) |>
  pick(area, revenue) |>
  sort(revenue, desc = TRUE) |>
  take(2)
---
sales |> fill_missing(cost = 0) |> summarize(total = total(cost), by = region)
---
sales |> drop_missing(revenue) |> summarize(n = row_count())
---
sales |> sort(region, revenue, desc = revenue) |> take(1, by = region)
---
sales |>
  keep(matching(products, by = product)) |>
  summarize(total = total(revenue), by = product)
---
sales |> keep(!matching(products, by = product)) |> pick(product, revenue)
---
sales |> keep(matching(products)) |> sort(revenue, desc = TRUE) |> take(3)
---
sales |>
  add(place = rank(revenue, desc = TRUE), by = product) |>
  sort(product, place)
---
sales |>
  sort(revenue, desc = TRUE) |>
  add(n = row_number()) |>
  pick(product, revenue, n)
---
sales |> add(place = rank(cost)) |> sort(place, product)
---
sales |> add(best = first_present(cost, revenue)) |> pick(product, best)
---
sales |>
  fill_missing(cost = 0) |>
  add(either = first_present(cost, revenue)) |>
  summarize(t = total(either), by = region)
---
sales |> pick(where(starts_with(name, "re"))) |> take(2)
---
sales |>
  keep(starts_with(region, "W")) |>
  summarize(n = row_count(), by = product)
---
sales |> keep(contains(product, "adge") | ends_with(region, "st")) |> take(3)
---
sales |> pick(where(name == "product" | contains(name, "ven"))) |> take(2)
---
sales |> add(where(name == "revenue" | name == "cost", value * 2)) |> take(2)
---
sales |> summarize(where(ends_with(name, "ost"), average(value)), by = region)
---
sales |> summarize(where(name == "revenue", total(value)))
---
sales |> pick(where(kind == "number")) |> take(2)
---
sales |> summarize(where(kind == "number", average(value)), by = region)
---
sales |> pick(where(kind != "number")) |> take(2)
---
sales |> pick(where(starts_with(lower(name), "re"))) |> take(2)
---
sales |> keep(tolower(region) == "west") |> take(2)
---
sales |> add(shout = toupper(product)) |> pick(product, shout) |> take(2)
---
sales |> lengthen(revenue, cost)
---
sales |> lengthen(revenue, cost, name = measure, value = amount) |> sort(ordered_on, measure) |> take(4)
---
sales |> lengthen(all_but(region, product, ordered_on), name = measure, value = amount) |> keep(measure == "cost")
---
sales |> lengthen(where(starts_with(name, "c")), name = measure, value = amount) |> sort(ordered_on) |> take(3)
---
sales |> summarize(revenue = total(revenue), by = c(region, product)) |> widen(name = product, value = revenue, by = region, giving = c(Widget, Gadget, Gizmo))
---
sales |> summarize(revenue = total(revenue), by = c(region, product)) |> widen(name = product, value = revenue, by = region, missing = 0, giving = c(Widget, Gadget, Gizmo)) |> add(gap = Widget - Gadget)
---
sales |> pick(region, product, revenue) |> widen(name = product, value = average(revenue), by = region, giving = c(Widget, Gadget, Gizmo))
---
sales |> add(size = when(revenue >= 300, "big", revenue >= 150, "medium", otherwise = "small")) |> pick(product, revenue, size) |> take(4)
---
sales |> add(flag = when(cost > 90, "high", otherwise = NA)) |> pick(product, cost, flag) |> take(3)
---
sales |> summarize(n = row_count(), by = region) |> add(busy = when(n > 3, TRUE, otherwise = FALSE))
---
sales |> add(tidy = trim(product), size = characters(product)) |> pick(product, tidy, size) |> take(3)
---
sales |> add(head = split_text(product, "d", 1), swapped = replace_text(product, "get", "GET")) |> pick(product, head, swapped) |> take(3)
---
sales |> keep(between(revenue, 150, 400)) |> sort(revenue) |> pick(product, revenue)
---
sales |> add(as_text = to_text(revenue), lo = round_below(cost / 7), hi = round_above(cost / 7)) |> pick(as_text, lo, hi) |> take(3)
---
sales |> add(d = to_date(ordered_on)) |> add(y = year(d), m = month(d), dd = day(d), wd = weekday(d)) |> pick(ordered_on, y, m, dd, wd) |> sort(ordered_on)
---
sales |> sort(revenue) |> add(so_far = running_total(revenue)) |> pick(revenue, so_far)
---
sales |> sort(ordered_on) |> add(so_far = running_total(revenue), before = previous(revenue), after = following(revenue), by = region) |> pick(region, ordered_on, so_far, before, after)

---
sales |> add(shout = upper(trim(product)), quiet = lower(trim(product))) |> pick(product, shout, quiet) |> take(2)
---
sales |> add_rows(sales) |> summarize(rows = row_count(), total = total(revenue))
---
sales |> sort(ordered_on) |> summarize(earliest = first(product), latest = last(product), by = region)
---
sales |> summarize(mid = median(revenue), by = region)
---
sales |> summarize(kinds = unique_count(product), by = region)
---
sales |> add(as_text = to_text(revenue)) |> add(back = to_number(as_text)) |> summarize(t = total(back))
---
sales |> add(d = to_date(ordered_on)) |> add(back = to_text(d)) |> pick(ordered_on, back) |> sort(ordered_on)
---
sales |> add(share = revenue / total(revenue)) |> sort(share, ordered_on, desc = share) |> pick(ordered_on, product, share) |> take(3)
---
sales |> add(share = revenue / total(revenue), by = region) |> keep(share > 0.35) |> sort(region, share, desc = share) |> pick(region, product, share)
---
sales |> add(label = join_text(region, " ", product)) |> pick(label, revenue) |> sort(label) |> take(3)
---
sales |> add(key = join_text(region, "-", to_text(revenue))) |> keep(contains(key, "West")) |> pick(key)
---
sales |> add_combinations(region, product) |> fill_missing(revenue = 0) |> summarize(rows = row_count(), total = total(revenue), by = region)
---
sales |> add(tier = when(revenue > 250, "high", otherwise = "low")) |> add_combinations(region, product, by = tier) |> summarize(rows = row_count(), by = tier)
---
sales |> sort(revenue) |> take_last(3) |> pick(product, revenue)
---
sales |> sort(revenue) |> take_last(1, by = region) |> pick(region, product, revenue)

---
sales |> join(regions, by = region == area) |> pick(region, manager, revenue) |> sort(revenue, desc = TRUE) |> take(3)
---
sales |> join(regions, by = region == area, unmatched = "none") |> summarize(total = total(revenue), by = manager)
---
sales |> keep(matching(regions, by = region == area)) |> summarize(n = row_count(), by = region)
---
sales |> sort(ordered_on) |> add(two_back = previous(revenue, 2), two_on = following(revenue, 2)) |> pick(ordered_on, revenue, two_back, two_on)
---
sales |> sort(ordered_on) |> add(before = previous(revenue, 2), by = region) |> pick(region, ordered_on, revenue, before)
---
sales |> keep(where_any(name == "revenue" | name == "cost", value > 100)) |> summarize(n = row_count(), by = region)
---
sales |> keep(where_every(name == "revenue" | name == "cost", value > 60)) |> pick(product, revenue, cost)
---
sales |> sort(revenue, desc = TRUE) |> take(3, ties = TRUE) |> pick(product, revenue)
---
sales |> sort(ordered_on) |> add(carried = latest(cost), by = region) |> pick(region, ordered_on, cost, carried)
---
sales |> add(bucket = remainder(revenue, 7)) |> keep(remainder(cost, 2) == 0) |> pick(product, revenue, bucket)
---
sales |> summarize(spread = standard_deviation(revenue), by = region)
---
sales |> sort(ordered_on) |> add(r3 = rolling(average(revenue), 3), by = region) |> pick(region, ordered_on, revenue, r3)
---
sales |> add(short = look_up(region, "West", "W", "East", "E", otherwise = "other")) |> pick(region, short)
---
sales |> add(coded = look_up(product, "Widget", 1, "Gadget", 2, otherwise = NA)) |> summarize(t = total(coded), by = region)
---
sales |>
  join(products, by = product) |>
  sort(maker, revenue) |>
  pick(product, maker, revenue)
---
sales |>
  join(products, by = product) |>
  sort(maker, revenue, missing = "first") |>
  pick(product, maker, revenue)
---
sales |>
  sort(product) |>
  summarize(sold = join_rows(product, ", "), by = region)
---
sales |> keep(revenue > 99.9999999) |> pick(product, revenue)
---
sales |> keep(revenue * 0.000000000001 > 0.0000000001234) |> pick(product, revenue)
---
# The sentences for the fixture with holes, in R.
sales |> keep(!is_in(product, "Widget")) |> pick(product, revenue)
---
sales |> keep(!(revenue > 100 & cost > 50)) |> pick(product, revenue, cost)
---
sales |> keep(!contains(product, "W")) |> pick(product, revenue)
---
sales |> add(big = revenue > 200) |> pick(product, revenue, big)
---
sales |> add(flag = when(!(region == "West"), "away", otherwise = "home")) |> pick(region, flag)
---
sales |> join(products, by = product, unmatched = "both") |> sort(product, revenue, maker) |> pick(product, maker, revenue)
---
sales |> keep(!matching(regions, by = region == area)) |> pick(region, revenue)
---
sales |> keep(revenue > 1000) |> summarize(t = total(revenue), n = row_count(), j = join_rows(product, ", "), u = unique_count(product))
---
sales |> summarize(low = smallest(revenue), high = largest(revenue), kinds = unique_count(region), by = product)
---
sales |> sort(ordered_on) |> add(f = first(product), l = last(cost), by = region) |> pick(region, f, l)
---
sales |> drop_missing(product) |> widen(name = product, value = unique_count(ordered_on), by = region, giving = c(Widget, Gadget, Gizmo))
---
sales |> sort(revenue, missing = "first") |> take(3, ties = TRUE) |> pick(product, revenue)
---
sales |> sort(revenue) |> take_last(3, ties = TRUE) |> pick(product, revenue)
---
sales |> add(label = first_present(product, region, "none")) |> pick(label)
---
sales |> summarize(n = row_count(), by = region) |> take(1)
---
sales |> sort(ordered_on) |> add(sold = join_rows(product, ", "), kinds = unique_count(product), by = region) |> pick(region, ordered_on, sold, kinds)
---
sales |> sort(ordered_on) |> add(share = revenue / total(revenue), by = region) |> pick(region, ordered_on, share)
---
sales |> add(`net, after` = revenue - cost) |> rename(`gross, before` = revenue) |> sort(`net, after`, ordered_on, desc = `net, after`) |> pick(region, `gross, before`, `net, after`)
---
sales |> drop_missing(region) |> add(period = month(to_date(ordered_on))) |> widen(name = region, value = join_rows(product, " & "), by = period, giving = c(West, East))
---
sales |> drop_missing(product) |> widen(name = product, value = row_count(), by = region, giving = c(Widget, Gadget, Gizmo))
---
sales |> drop_missing(product) |> sort(ordered_on) |> widen(name = product, value = last(revenue), by = region, giving = c(Widget, Gadget, Gizmo))
---
sales |> summarize(margin = total(revenue - cost), per_row = total(revenue) / row_count(), by = region)
---
sales |> drop_missing(product) |> widen(name = product, value = total(revenue - cost), by = region, giving = c(Widget, Gadget, Gizmo))
---
sales |> drop_missing(product) |> widen(name = product, value = standard_deviation(revenue), by = region, giving = c(Widget, Gadget, Gizmo))
---
sales |> add(one = 1, label = upper("x"), flag = TRUE) |> pick(region, one, label, flag)
---
sales |> add(big = revenue > 150) |> summarize(all_big = smallest(big), any_big = largest(big), by = region)
---
sales |> drop_missing(product) |> widen(name = product, value = row_count(), by = region)
---
sales |> add(x = round_below(average(cost)), by = region) |> sort(region, cost) |> pick(region, cost, x)
---
sales |> add(x = to_text(total(revenue)), y = first_present(largest(cost), 0) - cost) |> pick(region, x, y)
---
sales |> sort(ordered_on) |> summarize(x = round_below(average(cost)), y = first_present(largest(cost), 0), z = upper(first(product)), by = region)
---
sales |> summarize(x = round_below(average(cost)), n = to_text(row_count()))
---
sales |> drop_missing(product) |> widen(name = product, value = round_below(average(cost)), by = region)
---
sales |> drop_missing(product) |> widen(name = product, value = total(revenue) / row_count(), by = region, giving = c(Widget, Gadget, Gizmo))
---
sales |> add(second = split_text(join_text(region, "-", product), "-", 2), third = split_text(join_text(region, "-", product), "-", 3)) |> pick(region, product, second, third)
---
sales |> add(piece = split_text(join_text(region, "-", product), "-", cost / 50)) |> pick(region, product, cost, piece)
---
sales |> summarize(big = total(revenue) > 300, n = row_count(), by = c(region, product))
---
sales |> add(big = revenue > 250) |> add(said = to_text(big), counted = to_number(big)) |> pick(revenue, big, said, counted)
---
sales |> add(d = to_date(ordered_on)) |> summarize(hit = is_in(round_below(average(revenue)), 150, 383), first_day = is_in(smallest(d), to_date("2026-01-02")), by = region)
---
sales |> add(d = to_date(ordered_on)) |> add(e = to_date(d), t = to_date("2026-01-06 10:30:00")) |> keep(between(ordered_on, "2026-01-03", "2026-01-06")) |> sort(ordered_on) |> pick(ordered_on, e, t)
---
sales |> add(r = replace_text(join_text(region, "-", product), region, "R")) |> pick(region, product, r)
---
sales |> keep(TRUE) |> drop_missing(product) |> widen(name = product, value = TRUE, by = ordered_on, giving = c(Widget, Gadget, Gizmo))
---
sales |> drop_missing(product) |> widen(name = product, value = unique_count(revenue - cost), by = region, giving = c(Widget, Gadget, Gizmo))
---
sales |> drop_missing(product) |> widen(name = product, value = round_below(standard_deviation(revenue)), by = region, giving = c(Widget, Gadget, Gizmo))
---
sales |> drop_missing(product) |> widen(name = product, value = when(smallest(revenue > 200), "high", otherwise = "low"), by = region, giving = c(Widget, Gadget, Gizmo))
---
sales |> add(nothing = to_number(NA)) |> pick(region, nothing) |> take(2)
---
sales |> sort(ordered_on) |> add(b = revenue > 150) |> drop_missing(product) |> add(a = !first(b), by = c(region, product)) |> sort(region, product, ordered_on) |> pick(region, product, b, a)
---
sales |> add(r = replace_text(product, "-", region)) |> pick(region, product, r)
---
sales |> summarize(s = round_below(standard_deviation(revenue)), t = to_text(round_below(standard_deviation(revenue))), by = c(region, product))
---
sales |> keep(join_text("Widget", "-") == "Widget-") |> take(2)
---
sales |> fill_missing(cost = -1) |> pick(region, cost)
---
sales |> add(d = to_date(NA)) |> pick(region, d) |> take(2)
---
sales |> add(r = replace_text(product, "-", to_text(NA))) |> pick(product, r)
---
sales |> add(s = starts_with(product, region)) |> pick(region, product, s)
---
sales |> add(s = contains(product, to_text(NA))) |> pick(product, s)
---
sales |> fill_missing(cost = when(revenue > 200, 1, otherwise = 0)) |> pick(region, cost)
---
sales |> keep(when(revenue > 200, cost, otherwise = 0) > 50) |> pick(region, revenue, cost)
---
sales |> add(j = join_text(to_text(NA), "-")) |> pick(region, j) |> take(2)
---
sales |> add(p = replace_text(product, "get", "")) |> add(s = starts_with(product, p)) |> pick(product, p, s)
---
sales |> add(m = replace_text(product, "W", "_")) |> add(c = contains(product, m), e = ends_with(product, m)) |> pick(product, m, c, e)
---
sales |> summarize(s = starts_with(largest(region), smallest(region)), by = product)
---
sales |> add(b = revenue > 150) |> keep(!b) |> pick(region, revenue, b)
---
sales |> summarize(t = total(2), s = standard_deviation(2), n = row_count(), by = region)
---
sales |> add(n = round_below(cost / 50)) |> add(s = split_text("West-Widget-Gizmo", "-", n)) |> pick(cost, n, s)
---
sales |> keep(is_in(revenue, to_number("100"), 500)) |> pick(region, revenue)
---
sales |> drop_missing(product) |> widen(name = product, value = total(2), by = region, giving = c(Widget, Gadget, Gizmo))
---
sales |> add(w = when(FALSE, revenue, otherwise = cost)) |> pick(revenue, cost, w)
---
sales |> add(u = cost * 4) |> keep(between(200, cost, u)) |> pick(cost, u)
---
sales |> add(n = round_below(cost / 50)) |> add(s = split_text(to_text(NA), region, n)) |> pick(region, n, s) |> take(3)
---
sales |> add(r = round_to(revenue / 7, 2), h = round_to(revenue, -2), a = abs(cost - revenue)) |> pick(revenue, cost, r, h, a)
---
sales |> add(s = sqrt(revenue), p = cost^2, q = power(revenue - 250, 0.5), l = log(revenue, base = 10)) |> pick(revenue, s, p, q, l)
---
sales |> add(l = log(revenue), b = log(cost, 2)) |> pick(revenue, cost, l, b)
---
sales |> add(d = to_date(ordered_on)) |> add(e = days_after(d, 30), g = days_between(to_date("2026-01-01"), d)) |> pick(d, e, g)
---
sales |> add(d = to_date(ordered_on)) |> add(n = round_below(cost / 50)) |> add(e = days_after(d, n), b = days_after(d, -1)) |> pick(d, n, e, b)
---
sales |> add(f = first_characters(product, 3), l = last_characters(product, 2), m = characters_from(product, 2, 3), t = characters_from(region, 3)) |> pick(product, f, l, m, t)
---
sales |> add(c = join_text(product, " #", to_text(cost))) |> add(n = digits_of(c)) |> pick(c, n)
---
sales |> summarize(r = round_to(average(revenue), 1), s = round_to(standard_deviation(cost), 2), by = region)
---
sales |> add(x = when(total(revenue) > 1000, revenue, otherwise = 0), by = region) |> sort(region, revenue) |> pick(region, revenue, x)
---
sales |> fill_missing(cost = round_below(revenue / 2)) |> pick(revenue, cost)
---
sales |> add(l = log(revenue, 3), r = power(revenue, -1)) |> pick(revenue, l, r)
---
sales |> drop_missing(product) |> summarize(l = log(total(revenue)), s = square_root(smallest(revenue)), p = power(largest(revenue), 0.5), by = c(region, product))
---
sales |> add(m = (cost - revenue) %% 7, w = (cost - revenue) %/% 7, n = revenue %% -7) |> pick(revenue, cost, m, w, n)
---
sales |> drop_missing(cost) |> widen(name = "c{cost}", value = total(revenue), by = region, giving = c(c40, c50, c75, c100, c120))
---
sales |> drop_missing(cost) |> widen(name = "c{cost}", value = total(revenue), by = region)
---
sales |> drop_missing(cost) |> widen(name = cost, value = total(revenue), by = region)
---
sales |> sort(ordered_on) |> add(large = revenue >= 250) |> add(changed = when(large == previous(large), 0, otherwise = 1)) |> add(streak = running_total(changed)) |> summarize(orders = row_count(), first_day = first(ordered_on), last_day = last(ordered_on), by = c(streak, large))
---
sales |> sort(ordered_on) |> add(place = row_number(), which = when(row_number() == 1, "first", otherwise = "later"), by = region) |> pick(region, ordered_on, place, which)
---
sales |> add(twice = 2 * remainder(revenue, 7), short = 100 - remainder(cost, 7), whole = revenue - remainder(revenue, 7)) |> pick(revenue, cost, twice, short, whole)
---
sales |> sort(ordered_on) |> add(before = previous(revenue - cost), so_far = running_total(revenue - cost), by = region) |> pick(region, ordered_on, before, so_far)
---
sales |> summarize(n = row_count(), by = region) |> sort(region) |> add(change = n - previous(n), short = n - 100)
---
sales |> add(behind = rank(revenue) - 5, ahead = 5 - rank(revenue, desc = TRUE)) |> pick(region, revenue, behind, ahead) |> sort(revenue)
---
sales |> add(large = revenue >= 250) |> add(small = !large, known = !is_missing(!large), both = large & cost > 80) |> pick(revenue, cost, small, known, both)
---
sales |> add(spent = when(revenue > 200, cost, otherwise = NA)) |> add(left = revenue - spent) |> pick(revenue, spent, left)
---
sales |> add(size = look_up(!(revenue > 200), TRUE, "small", FALSE, "large", otherwise = "unknown")) |> pick(revenue, size)
---
sales |> add(day = to_date(ordered_on)) |> drop_missing(day) |> widen(name = day, value = total(revenue), by = region)
---
sales |> sort(ordered_on) |> add(opening = revenue == first(revenue), by = region) |> pick(region, ordered_on, revenue, opening)
---
sales |> add(label = when(revenue > 200, lower(product), otherwise = product)) |> summarize(top = largest(label), bottom = smallest(label), by = region)
---
sales |> fill_missing(cost = revenue / 8) |> pick(revenue, cost)
---
sales |> add(over = revenue - 100) |> add(each = cost / over, left = remainder(cost, over), inverse = power(over, -1)) |> pick(revenue, over, each, left, inverse)
---
sales |> sort(ordered_on) |> add(over = revenue - 100) |> add(growth = (over - previous(over)) / previous(over), by = region) |> pick(region, ordered_on, over, growth)
---
sales |> add(paid = when(region == "West", 0, otherwise = cost)) |> summarize(ratio = total(revenue) / total(paid), by = region)
---
sales |> summarize(where(kind == "number", total(when(is_missing(value), 1, otherwise = 0))), by = region)
---
{limit <- 150; wanted <- c("West", "North"); sales |> keep(revenue >= limit & is_in(region, wanted))}
---
sales |> pick(ordered_on, all_but(ordered_on, cost), where(starts_with(name, "c")))
---
sales |> summarize(where(kind == "number", average(value), name = "{name}_average"), where(kind == "number", largest(value), name = "{name}_largest"), rows = row_count(), by = region)
---
sales |> summarize(where(kind == "text", unique_count(value)), by = region)
---
sales |> rename(where(kind == "number", join_text("old_", name))) |> rename(upper(name))
---
sales |> add(both = total(where(kind == "number")), middle = average(where(is_in(name, "revenue", "cost"))), top = largest(where(kind == "number", value / 2)), low = smallest(where(kind == "number")))
---
sales |> summarize(typical = average(total(where(kind == "number"))), by = region)
---
sales |> add(where(kind == "number", value / total(where(kind == "number")), name = "{name}_share")) |> pick(where(!is_in(name, "revenue", "cost")))
---
sales |> keep(total(where(kind == "number", when(is_missing(value), 1, otherwise = 0))) == 0)
---
sales |> add(later = days_after(to_date(ordered_on), 3)) |> add(last_day = largest(where(kind == "date"))) |> pick(region, last_day)
---
sales |> summarize(middle = median(revenue), high = percentile(revenue, 90), low = percentile(cost, 12.5), by = region)
---
sales |> keep(!is_missing(revenue)) |> add(bar = percentile(revenue, 75), by = region) |> sort(ordered_on, revenue) |> add(near = rolling(percentile(revenue, 50), 2))
---
sales |> add(at = to_datetime(join_text(to_text(ordered_on), " 14:30:15"))) |> add(h = hour(at)) |> keep(at > to_datetime("2026-01-03 14:00"))
---
sales |> add(us = join_text(to_text(month(to_date(ordered_on))), "/", to_text(day(to_date(ordered_on))), "/2026")) |> add(day = to_date(us, "month first"), at = to_datetime(join_text(us, " 2:30 PM"), "month first")) |> pick(us, day, at)
---
sales |> sort(cost, ordered_on) |> add(n = row_number()) |> take(2, by = region) |> add(m = row_number()) |> pick(region, product, n, m)
---
sales |> sort(cost, ordered_on) |> add(n = row_number()) |> take_last(2, by = region) |> take(3, ties = TRUE) |> add(m = row_number())
---
sales |> sort(revenue, desc = TRUE) |> add(revenue = rank(revenue, desc = TRUE)) |> take(3) |> pick(product, revenue)
---
sales |> sort(revenue) |> keep(matching(products, by = product)) |> take(2)
---
sales |> summarize(t = total(revenue), by = c(region, product)) |> add(share = t / total(t), by = region) |> take(2)
---
sales |> sort(cost, ordered_on) |> summarize(products = join_rows(product, ", "), regions = join_rows(region, ", "), top = first(product))
---
sales |> sort(cost, ordered_on) |> add(n = row_number()) |> keep(matching(products, by = product))
---
sales |> sort(region, product, desc = product) |> take(1, ties = TRUE)
---
sales |> sort(product, region, desc = region) |> take(1, by = product, ties = TRUE)
---
sales |> sort(region, product) |> take_last(1, ties = TRUE)
---
sales |> sort(revenue, ordered_on, desc = revenue) |> pick(region, cost) |> add(share = cost / total(cost), by = region) |> take(4)
---
sales |> sort(revenue, ordered_on) |> add(revenue = cost * 2) |> add(t = total(revenue), by = region)
---
sales |> sort(ordered_on, cost) |> rename(day = ordered_on) |> add(t = total(revenue), by = region)
---
sales |> summarize(t = total(revenue), by = c(region, product)) |> pick(product, t) |> add(share = t / total(t), by = product)
---
sales |> sort(region, desc = TRUE) |> summarize(t = total(revenue), by = region) |> add(r = rank(t))
---
# The five questions in R's own words, which the binding still reads.
sales |> keep(region %in% c("West", "East") & !is.na(cost) & (startsWith(product, "W") | endsWith(product, "o") | grepl("adge", product, fixed = TRUE))) |> pick(region, product, cost)
---
sales |> join(products, by = product, unmatched = "both")
---
sales |> pick(product) |> add(maker = "none") |> add_rows(products) |> add(n = row_count(), by = product)
---
sales |> pick(revenue, product, region) |> add_combinations(product, region)
---
sales |> sort(revenue, cost, desc = revenue) |> pick(region, product) |> join(products, by = product, unmatched = "none")
---
sales |> summarize(t = total(revenue), by = c(region, product)) |> join(products, by = product, unmatched = "none") |> sort(t) |> take(1, by = region)
---
sales |> sort(revenue, product, desc = revenue) |> take(1, by = product)
---
sales |> sort(revenue, region) |> take_last(1, by = product) |> pick(region, product, revenue)
---
sales |> rename(`unit cost` = cost) |> drop_missing(`unit cost`) |> sort(`unit cost`, ordered_on)
