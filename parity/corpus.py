# The corpus, written in Python.
#
# **Sentence for sentence with `corpus.god` and `corpus.R`, in the same order.**
# Each one here must mean exactly what the same-numbered one in the other two
# means, and the harness checks all three files are the same length so that
# adding to one and forgetting the others fails loudly rather than quietly
# testing fewer sentences.
#
# The three reach the grammar by different routes: the text is parsed, and each
# native form is built. None can borrow another's answer, so agreement between
# them is evidence rather than tautology.
#
# Note the two differences from the R file, and that there are only two: the pipe
# is `>>` rather than `|>`, and a column is `col.name` rather than a bare name.
# Python adds two rules of its own that come from the language: `&` binds more
# tightly than `==`, so comparisons joined by it need parentheses, and negation
# is `~`, because `not` cannot be overloaded.

sales >> take(3)
---
sales >> keep(col.region == "West")
---
sales >> keep(col.region != "West") >> sort(col.revenue)
---
sales >> pick(col.product, col.revenue)
---
sales >> pick(all_but(col.cost))
---
sales >> add(margin = col.revenue - col.cost) >> pick(col.product, col.margin)
---
sales >> summarize(total = total(col.revenue), orders = row_count(), by = col.product)
---
(sales
  >> summarize(total = total(col.revenue), by = [col.region, col.product])
  >> sort(col.total, desc = True))
---
sales >> summarize(biggest = largest(col.revenue), smallest = smallest(col.cost))
---
sales >> keep((col.revenue > 150) & (col.cost < 100))
---
sales >> keep(is_in(col.region, "West", "East")) >> summarize(n = row_count(), by = col.region)
---
sales >> keep(~(col.region == "West")) >> take(1)
---
sales >> add(net = (col.revenue - col.cost) * 2) >> sort(col.net, desc = True) >> take(2)
---
sales >> summarize(m = average(col.revenue), by = col.product) >> keep(col.m > 200)
---
sales >> sort(col.revenue, col.cost, desc = col.revenue) >> take(4)
---
(sales
  >> join(products, by = col.product)
  >> pick(col.product, col.maker, col.revenue)
  >> sort(col.revenue, desc = True)
  >> take(3))
---
(sales
  >> join(products, unmatched = "none")
  >> summarize(total = total(col.revenue), by = col.maker))
---
sales >> drop_duplicates() >> sort(col.ordered_on) >> take(3)
---
sales >> drop_duplicates() >> summarize(n = row_count(), by = col.region)
---
(sales
  >> rename(area = col.region)
  >> pick(col.area, col.revenue)
  >> sort(col.revenue, desc = True)
  >> take(2))
---
sales >> fill_missing(cost = 0) >> summarize(total = total(col.cost), by = col.region)
---
sales >> drop_missing(col.revenue) >> summarize(n = row_count())
---
sales >> sort(col.region, col.revenue, desc = col.revenue) >> take(1, by = col.region)
---
(sales
  >> keep(matching(products, by = col.product))
  >> summarize(total = total(col.revenue), by = col.product))
---
sales >> keep(~matching(products, by = col.product)) >> pick(col.product, col.revenue)
---
sales >> keep(matching(products)) >> sort(col.revenue, desc = True) >> take(3)
---
(sales
  >> add(place = rank(col.revenue, desc = True), by = col.product)
  >> sort(col.product, col.place))
---
(sales
  >> sort(col.revenue, desc = True)
  >> add(n = row_number())
  >> pick(col.product, col.revenue, col.n))
---
sales >> add(place = rank(col.cost)) >> sort(col.place, col.product)
---
sales >> add(best = first_present(col.cost, col.revenue)) >> pick(col.product, col.best)
---
(sales
  >> fill_missing(cost = 0)
  >> add(either = first_present(col.cost, col.revenue))
  >> summarize(t = total(col.either), by = col.region))
---
sales >> pick(where(starts_with(name, "re"))) >> take(2)
---
(sales
  >> keep(starts_with(col.region, "W"))
  >> summarize(n = row_count(), by = col.product))
---
sales >> keep(contains(col.product, "adge") | ends_with(col.region, "st")) >> take(3)
---
sales >> pick(where((name == "product") | contains(name, "ven"))) >> take(2)
---
sales >> add(where((name == "revenue") | (name == "cost"), value * 2)) >> take(2)
---
sales >> summarize(where(ends_with(name, "ost"), average(value)), by = col.region)
---
sales >> summarize(where(name == "revenue", total(value)))
---
sales >> pick(where(kind == "number")) >> take(2)
---
sales >> summarize(where(kind == "number", average(value)), by = col.region)
---
sales >> pick(where(kind != "number")) >> take(2)
---
sales >> pick(where(starts_with(lower(name), "re"))) >> take(2)
---
sales >> keep(lower(col.region) == "west") >> take(2)
---
sales >> add(shout = upper(col.product)) >> pick(col.product, col.shout) >> take(2)
---
sales >> lengthen(col.revenue, col.cost)
---
sales >> lengthen(col.revenue, col.cost, name = col.measure, value = col.amount) >> sort(col.ordered_on, col.measure) >> take(4)
---
sales >> lengthen(all_but(col.region, col.product, col.ordered_on), name = col.measure, value = col.amount) >> keep(col.measure == "cost")
---
sales >> lengthen(where(starts_with(name, "c")), name = col.measure, value = col.amount) >> sort(col.ordered_on) >> take(3)
---
sales >> summarize(revenue = total(col.revenue), by = [col.region, col.product]) >> widen(name = col.product, value = col.revenue, by = col.region, giving = [col.Widget, col.Gadget, col.Gizmo])
---
sales >> summarize(revenue = total(col.revenue), by = [col.region, col.product]) >> widen(name = col.product, value = col.revenue, by = col.region, missing = 0, giving = [col.Widget, col.Gadget, col.Gizmo]) >> add(gap = col.Widget - col.Gadget)
---
sales >> pick(col.region, col.product, col.revenue) >> widen(name = col.product, value = average(col.revenue), by = col.region, giving = [col.Widget, col.Gadget, col.Gizmo])
---
sales >> add(size = when(col.revenue >= 300, "big", col.revenue >= 150, "medium", otherwise = "small")) >> pick(col.product, col.revenue, col.size) >> take(4)
---
sales >> add(flag = when(col.cost > 90, "high", otherwise = None)) >> pick(col.product, col.cost, col.flag) >> take(3)
---
sales >> summarize(n = row_count(), by = col.region) >> add(busy = when(col.n > 3, True, otherwise = False))
---
sales >> add(tidy = trim(col.product), size = characters(col.product)) >> pick(col.product, col.tidy, col.size) >> take(3)
---
sales >> add(head = split_text(col.product, "d", 1), swapped = replace_text(col.product, "get", "GET")) >> pick(col.product, col.head, col.swapped) >> take(3)
---
sales >> keep(between(col.revenue, 150, 400)) >> sort(col.revenue) >> pick(col.product, col.revenue)
---
sales >> add(as_text = to_text(col.revenue), lo = round_below(col.cost / 7), hi = round_above(col.cost / 7)) >> pick(col.as_text, col.lo, col.hi) >> take(3)
---
sales >> add(d = to_date(col.ordered_on)) >> add(y = year(col.d), m = month(col.d), dd = day(col.d), wd = weekday(col.d)) >> pick(col.ordered_on, col.y, col.m, col.dd, col.wd) >> sort(col.ordered_on)
---
sales >> sort(col.revenue) >> add(so_far = running_total(col.revenue)) >> pick(col.revenue, col.so_far)
---
sales >> sort(col.ordered_on) >> add(so_far = running_total(col.revenue), before = previous(col.revenue), after = following(col.revenue), by = col.region) >> pick(col.region, col.ordered_on, col.so_far, col.before, col.after)

---
sales >> add(shout = upper(trim(col.product)), quiet = lower(trim(col.product))) >> pick(col.product, col.shout, col.quiet) >> take(2)
---
sales >> add_rows(sales) >> summarize(rows = row_count(), total = total(col.revenue))
---
sales >> sort(col.ordered_on) >> summarize(earliest = first(col.product), latest = last(col.product), by = col.region)
---
sales >> summarize(mid = median(col.revenue), by = col.region)
---
sales >> summarize(kinds = unique_count(col.product), by = col.region)
---
sales >> add(as_text = to_text(col.revenue)) >> add(back = to_number(col.as_text)) >> summarize(t = total(col.back))
---
sales >> add(d = to_date(col.ordered_on)) >> add(back = to_text(col.d)) >> pick(col.ordered_on, col.back) >> sort(col.ordered_on)
---
sales >> add(share = col.revenue / total(col.revenue)) >> sort(col.share, col.ordered_on, desc = col.share) >> pick(col.ordered_on, col.product, col.share) >> take(3)
---
sales >> add(share = col.revenue / total(col.revenue), by = col.region) >> keep(col.share > 0.35) >> sort(col.region, col.share, desc = col.share) >> pick(col.region, col.product, col.share)
---
sales >> add(label = join_text(col.region, " ", col.product)) >> pick(col.label, col.revenue) >> sort(col.label) >> take(3)
---
sales >> add(key = join_text(col.region, "-", to_text(col.revenue))) >> keep(contains(col.key, "West")) >> pick(col.key)
---
sales >> add_combinations(col.region, col.product) >> fill_missing(revenue = 0) >> summarize(rows = row_count(), total = total(col.revenue), by = col.region)
---
sales >> add(tier = when(col.revenue > 250, "high", otherwise = "low")) >> add_combinations(col.region, col.product, by = col.tier) >> summarize(rows = row_count(), by = col.tier)
---
sales >> sort(col.revenue) >> take_last(3) >> pick(col.product, col.revenue)
---
sales >> sort(col.revenue) >> take_last(1, by = col.region) >> pick(col.region, col.product, col.revenue)

---
sales >> join(regions, by = col.region == col.area) >> pick(col.region, col.manager, col.revenue) >> sort(col.revenue, desc = True) >> take(3)
---
sales >> join(regions, by = col.region == col.area, unmatched = "none") >> summarize(total = total(col.revenue), by = col.manager)
---
sales >> keep(matching(regions, by = col.region == col.area)) >> summarize(n = row_count(), by = col.region)
---
sales >> sort(col.ordered_on) >> add(two_back = previous(col.revenue, 2), two_on = following(col.revenue, 2)) >> pick(col.ordered_on, col.revenue, col.two_back, col.two_on)
---
sales >> sort(col.ordered_on) >> add(before = previous(col.revenue, 2), by = col.region) >> pick(col.region, col.ordered_on, col.revenue, col.before)
---
sales >> keep(where_any((name == "revenue") | (name == "cost"), value > 100)) >> summarize(n = row_count(), by = col.region)
---
sales >> keep(where_every((name == "revenue") | (name == "cost"), value > 60)) >> pick(col.product, col.revenue, col.cost)
---
sales >> sort(col.revenue, desc = True) >> take(3, ties = True) >> pick(col.product, col.revenue)
---
sales >> sort(col.ordered_on) >> add(carried = latest(col.cost), by = col.region) >> pick(col.region, col.ordered_on, col.cost, col.carried)
---
sales >> add(bucket = remainder(col.revenue, 7)) >> keep(remainder(col.cost, 2) == 0) >> pick(col.product, col.revenue, col.bucket)
---
sales >> summarize(spread = standard_deviation(col.revenue), by = col.region)
---
sales >> sort(col.ordered_on) >> add(r3 = rolling(average(col.revenue), 3), by = col.region) >> pick(col.region, col.ordered_on, col.revenue, col.r3)
---
sales >> add(short = look_up(col.region, "West", "W", "East", "E", otherwise = "other")) >> pick(col.region, col.short)
---
sales >> add(coded = look_up(col.product, "Widget", 1, "Gadget", 2, otherwise = None)) >> summarize(t = total(col.coded), by = col.region)
---
(sales
  >> join(products, by = col.product)
  >> sort(col.maker, col.revenue)
  >> pick(col.product, col.maker, col.revenue))
---
(sales
  >> join(products, by = col.product)
  >> sort(col.maker, col.revenue, missing = "first")
  >> pick(col.product, col.maker, col.revenue))
---
(sales
  >> sort(col.product)
  >> summarize(sold = join_rows(col.product, ", "), by = col.region))
---
sales >> keep(col.revenue > 99.9999999) >> pick(col.product, col.revenue)
---
sales >> keep(col.revenue * 0.000000000001 > 0.0000000001234) >> pick(col.product, col.revenue)
---
# The sentences for the fixture with holes, in Python.
sales >> keep(~is_in(col.product, "Widget")) >> pick(col.product, col.revenue)
---
sales >> keep(~((col.revenue > 100) & (col.cost > 50))) >> pick(col.product, col.revenue, col.cost)
---
sales >> keep(~contains(col.product, "W")) >> pick(col.product, col.revenue)
---
sales >> add(big = col.revenue > 200) >> pick(col.product, col.revenue, col.big)
---
sales >> add(flag = when(~(col.region == "West"), "away", otherwise = "home")) >> pick(col.region, col.flag)
---
sales >> join(products, by = col.product, unmatched = "both") >> sort(col.product, col.revenue, col.maker) >> pick(col.product, col.maker, col.revenue)
---
sales >> keep(~matching(regions, by = col.region == col.area)) >> pick(col.region, col.revenue)
---
sales >> keep(col.revenue > 1000) >> summarize(t = total(col.revenue), n = row_count(), j = join_rows(col.product, ", "), u = unique_count(col.product))
---
sales >> summarize(low = smallest(col.revenue), high = largest(col.revenue), kinds = unique_count(col.region), by = col.product)
---
sales >> sort(col.ordered_on) >> add(f = first(col.product), l = last(col.cost), by = col.region) >> pick(col.region, col.f, col.l)
---
sales >> drop_missing(col.product) >> widen(name = col.product, value = unique_count(col.ordered_on), by = col.region, giving = [col.Widget, col.Gadget, col.Gizmo])
---
sales >> sort(col.revenue, missing = "first") >> take(3, ties = True) >> pick(col.product, col.revenue)
---
sales >> sort(col.revenue) >> take_last(3, ties = True) >> pick(col.product, col.revenue)
---
sales >> add(label = first_present(col.product, col.region, "none")) >> pick(col.label)
---
sales >> summarize(n = row_count(), by = col.region) >> take(1)
---
sales >> sort(col.ordered_on) >> add(sold = join_rows(col.product, ", "), kinds = unique_count(col.product), by = col.region) >> pick(col.region, col.ordered_on, col.sold, col.kinds)
---
sales >> sort(col.ordered_on) >> add(share = col.revenue / total(col.revenue), by = col.region) >> pick(col.region, col.ordered_on, col.share)
---
sales >> add(**{"net, after": col.revenue - col.cost}) >> rename(**{"gross, before": col.revenue}) >> sort(col["net, after"], col.ordered_on, desc = col["net, after"]) >> pick(col.region, col["gross, before"], col["net, after"])
---
sales >> drop_missing(col.region) >> add(period = month(to_date(col.ordered_on))) >> widen(name = col.region, value = join_rows(col.product, " & "), by = col.period, giving = [col.West, col.East])
---
sales >> drop_missing(col.product) >> widen(name = col.product, value = row_count(), by = col.region, giving = [col.Widget, col.Gadget, col.Gizmo])
---
sales >> drop_missing(col.product) >> sort(col.ordered_on) >> widen(name = col.product, value = last(col.revenue), by = col.region, giving = [col.Widget, col.Gadget, col.Gizmo])
---
sales >> summarize(margin = total(col.revenue - col.cost), per_row = total(col.revenue) / row_count(), by = col.region)
---
sales >> drop_missing(col.product) >> widen(name = col.product, value = total(col.revenue - col.cost), by = col.region, giving = [col.Widget, col.Gadget, col.Gizmo])
---
sales >> drop_missing(col.product) >> widen(name = col.product, value = standard_deviation(col.revenue), by = col.region, giving = [col.Widget, col.Gadget, col.Gizmo])
---
sales >> add(one = 1, label = upper("x"), flag = True) >> pick(col.region, col.one, col.label, col.flag)
---
sales >> add(big = col.revenue > 150) >> summarize(all_big = smallest(col.big), any_big = largest(col.big), by = col.region)
---
sales >> drop_missing(col.product) >> widen(name = col.product, value = row_count(), by = col.region)
---
sales >> add(x = round_below(average(col.cost)), by = col.region) >> sort(col.region, col.cost) >> pick(col.region, col.cost, col.x)
---
sales >> add(x = to_text(total(col.revenue)), y = first_present(largest(col.cost), 0) - col.cost) >> pick(col.region, col.x, col.y)
---
sales >> sort(col.ordered_on) >> summarize(x = round_below(average(col.cost)), y = first_present(largest(col.cost), 0), z = upper(first(col.product)), by = col.region)
---
sales >> summarize(x = round_below(average(col.cost)), n = to_text(row_count()))
---
sales >> drop_missing(col.product) >> widen(name = col.product, value = round_below(average(col.cost)), by = col.region)
---
sales >> drop_missing(col.product) >> widen(name = col.product, value = total(col.revenue) / row_count(), by = col.region, giving = [col.Widget, col.Gadget, col.Gizmo])
---
sales >> add(second = split_text(join_text(col.region, "-", col.product), "-", 2), third = split_text(join_text(col.region, "-", col.product), "-", 3)) >> pick(col.region, col.product, col.second, col.third)
---
sales >> add(piece = split_text(join_text(col.region, "-", col.product), "-", col.cost / 50)) >> pick(col.region, col.product, col.cost, col.piece)
---
sales >> summarize(big = total(col.revenue) > 300, n = row_count(), by = [col.region, col.product])
---
sales >> add(big = col.revenue > 250) >> add(said = to_text(col.big), counted = to_number(col.big)) >> pick(col.revenue, col.big, col.said, col.counted)
---
sales >> add(d = to_date(col.ordered_on)) >> summarize(hit = is_in(round_below(average(col.revenue)), 150, 383), first_day = is_in(smallest(col.d), to_date("2026-01-02")), by = col.region)
---
sales >> add(d = to_date(col.ordered_on)) >> add(e = to_date(col.d), t = to_date("2026-01-06 10:30:00")) >> keep(between(col.ordered_on, "2026-01-03", "2026-01-06")) >> sort(col.ordered_on) >> pick(col.ordered_on, col.e, col.t)
---
sales >> add(r = replace_text(join_text(col.region, "-", col.product), col.region, "R")) >> pick(col.region, col.product, col.r)
---
sales >> keep(True) >> drop_missing(col.product) >> widen(name = col.product, value = True, by = col.ordered_on, giving = [col.Widget, col.Gadget, col.Gizmo])
---
sales >> drop_missing(col.product) >> widen(name = col.product, value = unique_count(col.revenue - col.cost), by = col.region, giving = [col.Widget, col.Gadget, col.Gizmo])
---
sales >> drop_missing(col.product) >> widen(name = col.product, value = round_below(standard_deviation(col.revenue)), by = col.region, giving = [col.Widget, col.Gadget, col.Gizmo])
---
sales >> drop_missing(col.product) >> widen(name = col.product, value = when(smallest(col.revenue > 200), "high", otherwise = "low"), by = col.region, giving = [col.Widget, col.Gadget, col.Gizmo])
---
sales >> add(nothing = to_number(None)) >> pick(col.region, col.nothing) >> take(2)
---
sales >> sort(col.ordered_on) >> add(b = col.revenue > 150) >> drop_missing(col.product) >> add(a = ~first(col.b), by = [col.region, col.product]) >> sort(col.region, col.product, col.ordered_on) >> pick(col.region, col.product, col.b, col.a)
---
sales >> add(r = replace_text(col.product, "-", col.region)) >> pick(col.region, col.product, col.r)
---
sales >> summarize(s = round_below(standard_deviation(col.revenue)), t = to_text(round_below(standard_deviation(col.revenue))), by = [col.region, col.product])
---
sales >> keep(join_text("Widget", "-") == "Widget-") >> take(2)
---
sales >> fill_missing(cost = -1) >> pick(col.region, col.cost)
---
sales >> add(d = to_date(None)) >> pick(col.region, col.d) >> take(2)
---
sales >> add(r = replace_text(col.product, "-", to_text(None))) >> pick(col.product, col.r)
---
sales >> add(s = starts_with(col.product, col.region)) >> pick(col.region, col.product, col.s)
---
sales >> add(s = contains(col.product, to_text(None))) >> pick(col.product, col.s)
---
sales >> fill_missing(cost = when(col.revenue > 200, 1, otherwise = 0)) >> pick(col.region, col.cost)
---
sales >> keep(when(col.revenue > 200, col.cost, otherwise = 0) > 50) >> pick(col.region, col.revenue, col.cost)
---
sales >> add(j = join_text(to_text(None), "-")) >> pick(col.region, col.j) >> take(2)
---
sales >> add(p = replace_text(col.product, "get", "")) >> add(s = starts_with(col.product, col.p)) >> pick(col.product, col.p, col.s)
---
sales >> add(m = replace_text(col.product, "W", "_")) >> add(c = contains(col.product, col.m), e = ends_with(col.product, col.m)) >> pick(col.product, col.m, col.c, col.e)
---
sales >> summarize(s = starts_with(largest(col.region), smallest(col.region)), by = col.product)
---
sales >> add(b = col.revenue > 150) >> keep(~col.b) >> pick(col.region, col.revenue, col.b)
---
sales >> summarize(t = total(2), s = standard_deviation(2), n = row_count(), by = col.region)
---
sales >> add(n = round_below(col.cost / 50)) >> add(s = split_text("West-Widget-Gizmo", "-", col.n)) >> pick(col.cost, col.n, col.s)
---
sales >> keep(is_in(col.revenue, to_number("100"), 500)) >> pick(col.region, col.revenue)
---
sales >> drop_missing(col.product) >> widen(name = col.product, value = total(2), by = col.region, giving = [col.Widget, col.Gadget, col.Gizmo])
---
sales >> add(w = when(False, col.revenue, otherwise = col.cost)) >> pick(col.revenue, col.cost, col.w)
---
sales >> add(u = col.cost * 4) >> keep(between(200, col.cost, col.u)) >> pick(col.cost, col.u)
---
sales >> add(n = round_below(col.cost / 50)) >> add(s = split_text(to_text(None), col.region, col.n)) >> pick(col.region, col.n, col.s) >> take(3)
---
sales >> add(r = round_to(col.revenue / 7, 2), h = round_to(col.revenue, -2), a = abs(col.cost - col.revenue)) >> pick(col.revenue, col.cost, col.r, col.h, col.a)
---
sales >> add(s = square_root(col.revenue), p = col.cost ** 2, q = power(col.revenue - 250, 0.5), l = log(col.revenue, 10)) >> pick(col.revenue, col.s, col.p, col.q, col.l)
---
sales >> add(l = log(col.revenue), b = log(col.cost, 2)) >> pick(col.revenue, col.cost, col.l, col.b)
---
sales >> add(d = to_date(col.ordered_on)) >> add(e = days_after(col.d, 30), g = days_between(to_date("2026-01-01"), col.d)) >> pick(col.d, col.e, col.g)
---
sales >> add(d = to_date(col.ordered_on)) >> add(n = round_below(col.cost / 50)) >> add(e = days_after(col.d, col.n), b = days_after(col.d, -1)) >> pick(col.d, col.n, col.e, col.b)
---
sales >> add(f = first_characters(col.product, 3), l = last_characters(col.product, 2), m = characters_from(col.product, 2, 3), t = characters_from(col.region, 3)) >> pick(col.product, col.f, col.l, col.m, col.t)
---
sales >> add(c = join_text(col.product, " #", to_text(col.cost))) >> add(n = digits_of(col.c)) >> pick(col.c, col.n)
---
sales >> summarize(r = round_to(average(col.revenue), 1), s = round_to(standard_deviation(col.cost), 2), by = col.region)
---
sales >> add(x = when(total(col.revenue) > 1000, col.revenue, otherwise = 0), by = col.region) >> sort(col.region, col.revenue) >> pick(col.region, col.revenue, col.x)
---
sales >> fill_missing(cost = round_below(col.revenue / 2)) >> pick(col.revenue, col.cost)
---
sales >> add(l = log(col.revenue, 3), r = power(col.revenue, -1)) >> pick(col.revenue, col.l, col.r)
---
sales >> drop_missing(col.product) >> summarize(l = log(total(col.revenue)), s = square_root(smallest(col.revenue)), p = power(largest(col.revenue), 0.5), by = [col.region, col.product])
---
sales >> add(m = (col.cost - col.revenue) % 7, w = (col.cost - col.revenue) // 7, n = col.revenue % -7) >> pick(col.revenue, col.cost, col.m, col.w, col.n)
---
sales >> drop_missing(col.cost) >> widen(name = "c{cost}", value = total(col.revenue), by = col.region, giving = [col.c40, col.c50, col.c75, col.c100, col.c120])
---
sales >> drop_missing(col.cost) >> widen(name = "c{cost}", value = total(col.revenue), by = col.region)
---
sales >> drop_missing(col.cost) >> widen(name = col.cost, value = total(col.revenue), by = col.region)
---
sales >> sort(col.ordered_on) >> add(large = col.revenue >= 250) >> add(changed = when(col.large == previous(col.large), 0, otherwise = 1)) >> add(streak = running_total(col.changed)) >> summarize(orders = row_count(), first_day = first(col.ordered_on), last_day = last(col.ordered_on), by = [col.streak, col.large])
---
sales >> sort(col.ordered_on) >> add(place = row_number(), which = when(row_number() == 1, "first", otherwise = "later"), by = col.region) >> pick(col.region, col.ordered_on, col.place, col.which)
---
sales >> add(twice = 2 * remainder(col.revenue, 7), short = 100 - remainder(col.cost, 7), whole = col.revenue - remainder(col.revenue, 7)) >> pick(col.revenue, col.cost, col.twice, col.short, col.whole)
---
sales >> sort(col.ordered_on) >> add(before = previous(col.revenue - col.cost), so_far = running_total(col.revenue - col.cost), by = col.region) >> pick(col.region, col.ordered_on, col.before, col.so_far)
---
sales >> summarize(n = row_count(), by = col.region) >> sort(col.region) >> add(change = col.n - previous(col.n), short = col.n - 100)
---
sales >> add(behind = rank(col.revenue) - 5, ahead = 5 - rank(col.revenue, desc = True)) >> pick(col.region, col.revenue, col.behind, col.ahead) >> sort(col.revenue)
---
sales >> add(large = col.revenue >= 250) >> add(small = ~col.large, known = ~is_missing(~col.large), both = col.large & (col.cost > 80)) >> pick(col.revenue, col.cost, col.small, col.known, col.both)
---
sales >> add(spent = when(col.revenue > 200, col.cost, otherwise = None)) >> add(left = col.revenue - col.spent) >> pick(col.revenue, col.spent, col.left)
---
sales >> add(size = look_up(~(col.revenue > 200), True, "small", False, "large", otherwise = "unknown")) >> pick(col.revenue, col.size)
---
sales >> add(day = to_date(col.ordered_on)) >> drop_missing(col.day) >> widen(name = col.day, value = total(col.revenue), by = col.region)
---
sales >> sort(col.ordered_on) >> add(opening = col.revenue == first(col.revenue), by = col.region) >> pick(col.region, col.ordered_on, col.revenue, col.opening)
---
sales >> add(label = when(col.revenue > 200, lower(col.product), otherwise = col.product)) >> summarize(top = largest(col.label), bottom = smallest(col.label), by = col.region)
---
sales >> fill_missing(cost = col.revenue / 8) >> pick(col.revenue, col.cost)
---
sales >> add(over = col.revenue - 100) >> add(each = col.cost / col.over, left = remainder(col.cost, col.over), inverse = power(col.over, -1)) >> pick(col.revenue, col.over, col.each, col.left, col.inverse)
---
sales >> sort(col.ordered_on) >> add(over = col.revenue - 100) >> add(growth = (col.over - previous(col.over)) / previous(col.over), by = col.region) >> pick(col.region, col.ordered_on, col.over, col.growth)
---
sales >> add(paid = when(col.region == "West", 0, otherwise = col.cost)) >> summarize(ratio = total(col.revenue) / total(col.paid), by = col.region)
---
sales >> summarize(where(kind == "number", total(when(is_missing(value), 1, otherwise = 0))), by = col.region)
---
(lambda limit, wanted: sales >> keep((col.revenue >= limit) & is_in(col.region, wanted)))(150, ["West", "North"])
---
sales >> pick(col.ordered_on, all_but(col.ordered_on, col.cost), where(starts_with(name, "c")))
---
sales >> summarize(where(kind == "number", average(value), name = "{name}_average"), where(kind == "number", largest(value), name = "{name}_largest"), rows = row_count(), by = col.region)
---
sales >> summarize(where(kind == "text", unique_count(value)), by = col.region)
---
sales >> rename(where(kind == "number", join_text("old_", name))) >> rename(upper(name))
---
sales >> add(both = total(where(kind == "number")), middle = average(where(is_in(name, "revenue", "cost"))), top = largest(where(kind == "number", value / 2)), low = smallest(where(kind == "number")))
---
sales >> summarize(typical = average(total(where(kind == "number"))), by = col.region)
---
sales >> add(where(kind == "number", value / total(where(kind == "number")), name = "{name}_share")) >> pick(where(~is_in(name, "revenue", "cost")))
---
sales >> keep(total(where(kind == "number", when(is_missing(value), 1, otherwise = 0))) == 0)
---
sales >> add(later = days_after(to_date(col.ordered_on), 3)) >> add(last_day = largest(where(kind == "date"))) >> pick(col.region, col.last_day)
---
sales >> summarize(middle = median(col.revenue), high = percentile(col.revenue, 90), low = percentile(col.cost, 12.5), by = col.region)
---
sales >> keep(~is_missing(col.revenue)) >> add(bar = percentile(col.revenue, 75), by = col.region) >> sort(col.ordered_on, col.revenue) >> add(near = rolling(percentile(col.revenue, 50), 2))
---
sales >> add(at = to_datetime(join_text(to_text(col.ordered_on), " 14:30:15"))) >> add(h = hour(col.at)) >> keep(col.at > to_datetime("2026-01-03 14:00"))
---
sales >> add(us = join_text(to_text(month(to_date(col.ordered_on))), "/", to_text(day(to_date(col.ordered_on))), "/2026")) >> add(day = to_date(col.us, "month first"), at = to_datetime(join_text(col.us, " 2:30 PM"), "month first")) >> pick(col.us, col.day, col.at)
---
sales >> sort(col.cost, col.ordered_on) >> add(n = row_number()) >> take(2, by = col.region) >> add(m = row_number()) >> pick(col.region, col.product, col.n, col.m)
---
sales >> sort(col.cost, col.ordered_on) >> add(n = row_number()) >> take_last(2, by = col.region) >> take(3, ties = True) >> add(m = row_number())
---
sales >> sort(col.revenue, desc = True) >> add(revenue = rank(col.revenue, desc = True)) >> take(3) >> pick(col.product, col.revenue)
---
sales >> sort(col.revenue) >> keep(matching(products, by = col.product)) >> take(2)
---
sales >> summarize(t = total(col.revenue), by = [col.region, col.product]) >> add(share = col.t / total(col.t), by = col.region) >> take(2)
---
sales >> sort(col.cost, col.ordered_on) >> summarize(products = join_rows(col.product, ", "), regions = join_rows(col.region, ", "), top = first(col.product))
---
sales >> sort(col.cost, col.ordered_on) >> add(n = row_number()) >> keep(matching(products, by = col.product))
---
sales >> sort(col.region, col.product, desc = col.product) >> take(1, ties = True)
---
sales >> sort(col.product, col.region, desc = col.region) >> take(1, by = col.product, ties = True)
---
sales >> sort(col.region, col.product) >> take_last(1, ties = True)
---
sales >> sort(col.revenue, col.ordered_on, desc = col.revenue) >> pick(col.region, col.cost) >> add(share = col.cost / total(col.cost), by = col.region) >> take(4)
---
sales >> sort(col.revenue, col.ordered_on) >> add(revenue = col.cost * 2) >> add(t = total(col.revenue), by = col.region)
---
sales >> sort(col.ordered_on, col.cost) >> rename(day = col.ordered_on) >> add(t = total(col.revenue), by = col.region)
---
sales >> summarize(t = total(col.revenue), by = [col.region, col.product]) >> pick(col.product, col.t) >> add(share = col.t / total(col.t), by = col.product)
---
sales >> sort(col.region, desc = True) >> summarize(t = total(col.revenue), by = col.region) >> add(r = rank(col.t))
---
# The five questions, which R's half writes with R's own words.
sales >> keep(is_in(col.region, "West", "East") & ~is_missing(col.cost) & (starts_with(col.product, "W") | ends_with(col.product, "o") | contains(col.product, "adge"))) >> pick(col.region, col.product, col.cost)
---
sales >> join(products, by = col.product, unmatched = "both")
---
sales >> pick(col.product) >> add(maker = "none") >> add_rows(products) >> add(n = row_count(), by = col.product)
---
sales >> pick(col.revenue, col.product, col.region) >> add_combinations(col.product, col.region)
---
sales >> sort(col.revenue, col.cost, desc = col.revenue) >> pick(col.region, col.product) >> join(products, by = col.product, unmatched = "none")
---
sales >> summarize(t = total(col.revenue), by = [col.region, col.product]) >> join(products, by = col.product, unmatched = "none") >> sort(col.t) >> take(1, by = col.region)
---
sales >> sort(col.revenue, col.product, desc = col.revenue) >> take(1, by = col.product)
---
sales >> sort(col.revenue, col.region) >> take_last(1, by = col.product) >> pick(col.region, col.product, col.revenue)
---
sales >> rename(**{"unit cost": col.cost}) >> drop_missing(col["unit cost"]) >> sort(col["unit cost"], col.ordered_on)
