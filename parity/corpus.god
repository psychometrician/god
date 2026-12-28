sales then take 3
---
sales then keep where [region] is "West"
---
sales then keep where [region] is not "West" then sort [revenue]
---
sales then pick [product, revenue]
---
sales then pick all_but [cost]
---
sales then add [margin] as [revenue] - [cost] then pick [product, margin]
---
sales then summarize [total] as total([revenue]), [orders] as row_count() by [product]
---
sales then summarize [total] as total([revenue]) by [region, product] then sort [total] descending
---
sales then summarize [biggest] as largest([revenue]), [smallest] as smallest([cost])
---
sales then keep where [revenue] > 150 and [cost] < 100
---
sales then keep where [region] is in {"West", "East"} then summarize [n] as row_count() by [region]
---
sales then keep where not ([region] is "West") then take 1
---
sales then add [net] as ([revenue] - [cost]) * 2 then sort [net] descending then take 2
---
sales then summarize [m] as average([revenue]) by [product] then keep where [m] > 200
---
sales then sort [revenue] descending, [cost] then take 4
---
sales then join products by [product] then pick [product, maker, revenue] then sort [revenue] descending then take 3
---
sales then join products unmatched "none" then summarize [total] as total([revenue]) by [maker]
---
sales then drop_duplicates then sort [ordered_on] then take 3
---
sales then drop_duplicates then summarize [n] as row_count() by [region]
---
sales then rename [area] as [region] then pick [area, revenue] then sort [revenue] descending then take 2
---
sales then fill_missing [cost] as 0 then summarize [total] as total([cost]) by [region]
---
sales then drop_missing [revenue] then summarize [n] as row_count()
---
sales then sort [region], [revenue] descending then take 1 by [region]
---
sales then keep where matching(products, by [product]) then summarize [total] as total([revenue]) by [product]
---
sales then keep where not matching(products, by [product]) then pick [product, revenue]
---
sales then keep where matching(products) then sort [revenue] descending then take 3
---
sales then add [place] as rank([revenue] descending) by [product] then sort [product], [place]
---
sales then sort [revenue] descending then add [n] as row_number() then pick [product, revenue, n]
---
sales then add [place] as rank([cost]) then sort [place], [product]
---
sales then add [best] as first_present([cost], [revenue]) then pick [product, best]
---
sales then fill_missing [cost] as 0 then add [either] as first_present([cost], [revenue]) then summarize [t] as total([either]) by [region]
---
sales then pick where name starts with "re" then take 2
---
sales then keep where [region] starts with "W" then summarize [n] as row_count() by [product]
---
sales then keep where [product] contains "adge" or [region] ends with "st" then take 3
---
sales then pick where name is "product" or name contains "ven" then take 2
---
sales then add where name is "revenue" or name is "cost" as value * 2 then take 2
---
sales then summarize where name ends with "ost" as average(value) by [region]
---
sales then summarize where name is "revenue" as total(value)
---
sales then pick where kind is "number" then take 2
---
sales then summarize where kind is "number" as average(value) by [region]
---
sales then pick where kind is not "number" then take 2
---
sales then pick where lower(name) starts with "re" then take 2
---
sales then keep where lower([region]) is "west" then take 2
---
sales then add [shout] as upper([product]) then pick [product, shout] then take 2
---
sales then lengthen [revenue, cost]
---
sales then lengthen [revenue, cost] as name [measure], value [amount] then sort [ordered_on], [measure] then take 4
---
sales then lengthen all_but [region, product, ordered_on] as name [measure], value [amount] then keep where [measure] is "cost"
---
sales then lengthen where name starts with "c" as name [measure], value [amount] then sort [ordered_on] then take 3
---
sales then summarize [revenue] as total([revenue]) by [region, product] then widen name [product], value [revenue] by [region] giving [Widget, Gadget, Gizmo]
---
sales then summarize [revenue] as total([revenue]) by [region, product] then widen name [product], value [revenue] by [region] missing 0 giving [Widget, Gadget, Gizmo] then add [gap] as [Widget] - [Gadget]
---
sales then pick [region, product, revenue] then widen name [product], value average([revenue]) by [region] giving [Widget, Gadget, Gizmo]
---
sales then add [size] as when([revenue] >= 300, "big", [revenue] >= 150, "medium", otherwise "small") then pick [product, revenue, size] then take 4
---
sales then add [flag] as when([cost] > 90, "high", otherwise missing) then pick [product, cost, flag] then take 3
---
sales then summarize [n] as row_count() by [region] then add [busy] as when([n] > 3, yes, otherwise no)
---
sales then add [tidy] as trim([product]), [size] as characters([product]) then pick [product, tidy, size] then take 3
---
sales then add [head] as split_text([product], "d", 1), [swapped] as replace_text([product], "get", "GET") then pick [product, head, swapped] then take 3
---
sales then keep where between([revenue], 150, 400) then sort [revenue] then pick [product, revenue]
---
sales then add [as_text] as to_text([revenue]), [lo] as round_below([cost] / 7), [hi] as round_above([cost] / 7) then pick [as_text, lo, hi] then take 3
---
sales then add [d] as to_date([ordered_on]) then add [y] as year([d]), [m] as month([d]), [dd] as day([d]), [wd] as weekday([d]) then pick [ordered_on, y, m, dd, wd] then sort [ordered_on]
---
sales then sort [revenue] then add [so_far] as running_total([revenue]) then pick [revenue, so_far]
---
sales then sort [ordered_on] then add [so_far] as running_total([revenue]), [before] as previous([revenue]), [after] as following([revenue]) by [region] then pick [region, ordered_on, so_far, before, after]

---
sales then add [shout] as upper(trim([product])), [quiet] as lower(trim([product])) then pick [product, shout, quiet] then take 2
---
sales then add_rows sales then summarize [rows] as row_count(), [total] as total([revenue])
---
sales then sort [ordered_on] then summarize [earliest] as first([product]), [latest] as last([product]) by [region]
---
sales then summarize [mid] as median([revenue]) by [region]
---
sales then summarize [kinds] as unique_count([product]) by [region]
---
sales then add [as_text] as to_text([revenue]) then add [back] as to_number([as_text]) then summarize [t] as total([back])
---
sales then add [d] as to_date([ordered_on]) then add [back] as to_text([d]) then pick [ordered_on, back] then sort [ordered_on]
---
sales then add [share] as [revenue] / total([revenue]) then sort [share] descending, [ordered_on] then pick [ordered_on, product, share] then take 3
---
sales then add [share] as [revenue] / total([revenue]) by [region] then keep where [share] > 0.35 then sort [region], [share] descending then pick [region, product, share]
---
sales then add [label] as join_text([region], " ", [product]) then pick [label, revenue] then sort [label] then take 3
---
sales then add [key] as join_text([region], "-", to_text([revenue])) then keep where [key] contains "West" then pick [key]
---
sales then add_combinations [region, product] then fill_missing [revenue] as 0 then summarize [rows] as row_count(), [total] as total([revenue]) by [region]
---
sales then add [tier] as when([revenue] > 250, "high", otherwise "low") then add_combinations [region, product] by [tier] then summarize [rows] as row_count() by [tier]
---
sales then sort [revenue] then take_last 3 then pick [product, revenue]
---
sales then sort [revenue] then take_last 1 by [region] then pick [region, product, revenue]

---
sales then join regions by [region] is [area] then pick [region, manager, revenue] then sort [revenue] descending then take 3
---
sales then join regions by [region] is [area] unmatched "none" then summarize [total] as total([revenue]) by [manager]
---
sales then keep where matching(regions, by [region] is [area]) then summarize [n] as row_count() by [region]
---
sales then sort [ordered_on] then add [two_back] as previous([revenue], 2), [two_on] as following([revenue], 2) then pick [ordered_on, revenue, two_back, two_on]
---
sales then sort [ordered_on] then add [before] as previous([revenue], 2) by [region] then pick [region, ordered_on, revenue, before]
---
sales then keep where any name is "revenue" or name is "cost" as value > 100 then summarize [n] as row_count() by [region]
---
sales then keep where every name is "revenue" or name is "cost" as value > 60 then pick [product, revenue, cost]
---
sales then sort [revenue] descending then take 3 with ties then pick [product, revenue]
---
sales then sort [ordered_on] then add [carried] as latest([cost]) by [region] then pick [region, ordered_on, cost, carried]
---
sales then add [bucket] as remainder([revenue], 7) then keep where remainder([cost], 2) is 0 then pick [product, revenue, bucket]
---
sales then summarize [spread] as standard_deviation([revenue]) by [region]
---
sales then sort [ordered_on] then add [r3] as rolling(average([revenue]), 3) by [region] then pick [region, ordered_on, revenue, r3]
---
sales then add [short] as look_up([region], "West", "W", "East", "E", otherwise "other") then pick [region, short]
---
sales then add [coded] as look_up([product], "Widget", 1, "Gadget", 2, otherwise missing) then summarize [t] as total([coded]) by [region]
---
sales then join products by [product] then sort [maker], [revenue] then pick [product, maker, revenue]
---
sales then join products by [product] then sort [maker], [revenue] missing first then pick [product, maker, revenue]
---
sales then sort [product] then summarize [sold] as join_rows([product], ", ") by [region]
---
sales then keep where [revenue] > 99.9999999 then pick [product, revenue]
---
sales then keep where [revenue] * 0.000000000001 > 0.0000000001234 then pick [product, revenue]
---
# **The sentences for the fixture with holes**, added 2026-10-01 with
# `parity/holes/`. Each is a place a printing backend, or Spark, answered
# differently from the query; on the plain fixture they still have to agree.
sales then keep where [product] is not in {"Widget"} then pick [product, revenue]
---
sales then keep where not ([revenue] > 100 and [cost] > 50) then pick [product, revenue, cost]
---
sales then keep where not ([product] contains "W") then pick [product, revenue]
---
sales then add [big] as [revenue] > 200 then pick [product, revenue, big]
---
sales then add [flag] as when(not ([region] is "West"), "away", otherwise "home") then pick [region, flag]
---
sales then join products by [product] unmatched "both" then sort [product], [revenue], [maker] then pick [product, maker, revenue]
---
sales then keep where not matching(regions, by [region] is [area]) then pick [region, revenue]
---
sales then keep where [revenue] > 1000 then summarize [t] as total([revenue]), [n] as row_count(), [j] as join_rows([product], ", "), [u] as unique_count([product])
---
sales then summarize [low] as smallest([revenue]), [high] as largest([revenue]), [kinds] as unique_count([region]) by [product]
---
sales then sort [ordered_on] then add [f] as first([product]), [l] as last([cost]) by [region] then pick [region, f, l]
---
sales then drop_missing [product] then widen name [product], value unique_count([ordered_on]) by [region] giving [Widget, Gadget, Gizmo]
---
sales then sort [revenue] missing first then take 3 with ties then pick [product, revenue]
---
sales then sort [revenue] then take_last 3 with ties then pick [product, revenue]
---
sales then add [label] as first_present([product], [region], "none") then pick [label]
---
sales then summarize [n] as row_count() by [region] then take 1
---
sales then sort [ordered_on] then add [sold] as join_rows([product], ", "), [kinds] as unique_count([product]) by [region] then pick [region, ordered_on, sold, kinds]
---
sales then sort [ordered_on] then add [share] as [revenue] / total([revenue]) by [region] then pick [region, ordered_on, share]
---
sales then add ["net, after"] as [revenue] - [cost] then rename ["gross, before"] as [revenue] then sort ["net, after"] descending, [ordered_on] then pick [region, "gross, before", "net, after"]
---
sales then drop_missing [region] then add [period] as month(to_date([ordered_on])) then widen name [region], value join_rows([product], " & ") by [period] giving [West, East]
---
sales then drop_missing [product] then widen name [product], value row_count() by [region] giving [Widget, Gadget, Gizmo]
---
sales then drop_missing [product] then sort [ordered_on] then widen name [product], value last([revenue]) by [region] giving [Widget, Gadget, Gizmo]
---
sales then summarize [margin] as total([revenue] - [cost]), [per_row] as total([revenue]) / row_count() by [region]
---
sales then drop_missing [product] then widen name [product], value total([revenue] - [cost]) by [region] giving [Widget, Gadget, Gizmo]
---
sales then drop_missing [product] then widen name [product], value standard_deviation([revenue]) by [region] giving [Widget, Gadget, Gizmo]
---
sales then add [one] as 1, [label] as upper("x"), [flag] as yes then pick [region, one, label, flag]
---
sales then add [big] as [revenue] > 150 then summarize [all_big] as smallest([big]), [any_big] as largest([big]) by [region]
---
sales then drop_missing [product] then widen name [product], value row_count() by [region]
---
sales then add [x] as round_below(average([cost])) by [region] then sort [region], [cost] then pick [region, cost, x]
---
sales then add [x] as to_text(total([revenue])), [y] as first_present(largest([cost]), 0) - [cost] then pick [region, x, y]
---
sales then sort [ordered_on] then summarize [x] as round_below(average([cost])), [y] as first_present(largest([cost]), 0), [z] as upper(first([product])) by [region]
---
sales then summarize [x] as round_below(average([cost])), [n] as to_text(row_count())
---
sales then drop_missing [product] then widen name [product], value round_below(average([cost])) by [region]
---
sales then drop_missing [product] then widen name [product], value total([revenue]) / row_count() by [region] giving [Widget, Gadget, Gizmo]
---
sales then add [second] as split_text(join_text([region], "-", [product]), "-", 2), [third] as split_text(join_text([region], "-", [product]), "-", 3) then pick [region, product, second, third]
---
sales then add [piece] as split_text(join_text([region], "-", [product]), "-", [cost] / 50) then pick [region, product, cost, piece]
---
sales then summarize [big] as total([revenue]) > 300, [n] as row_count() by [region, product]
---
sales then add [big] as [revenue] > 250 then add [said] as to_text([big]), [counted] as to_number([big]) then pick [revenue, big, said, counted]
---
sales then add [d] as to_date([ordered_on]) then summarize [hit] as round_below(average([revenue])) is in {150, 383}, [first_day] as smallest([d]) is in {to_date("2026-01-02")} by [region]
---
sales then add [d] as to_date([ordered_on]) then add [e] as to_date([d]), [t] as to_date("2026-01-06 10:30:00") then keep where between([ordered_on], "2026-01-03", "2026-01-06") then sort [ordered_on] then pick [ordered_on, e, t]
---
sales then add [r] as replace_text(join_text([region], "-", [product]), [region], "R") then pick [region, product, r]
---
sales then keep where yes then drop_missing [product] then widen name [product], value yes by [ordered_on] giving [Widget, Gadget, Gizmo]
---
sales then drop_missing [product] then widen name [product], value unique_count([revenue] - [cost]) by [region] giving [Widget, Gadget, Gizmo]
---
sales then drop_missing [product] then widen name [product], value round_below(standard_deviation([revenue])) by [region] giving [Widget, Gadget, Gizmo]
---
sales then drop_missing [product] then widen name [product], value when(smallest([revenue] > 200), "high", otherwise "low") by [region] giving [Widget, Gadget, Gizmo]
---
sales then add [nothing] as to_number(missing) then pick [region, nothing] then take 2
---
sales then sort [ordered_on] then add [b] as [revenue] > 150 then drop_missing [product] then add [a] as not first([b]) by [region, product] then sort [region], [product], [ordered_on] then pick [region, product, b, a]
---
sales then add [r] as replace_text([product], "-", [region]) then pick [region, product, r]
---
sales then summarize [s] as round_below(standard_deviation([revenue])), [t] as to_text(round_below(standard_deviation([revenue]))) by [region, product]
---
sales then keep where join_text("Widget", "-") is "Widget-" then take 2
---
sales then fill_missing [cost] as -1 then pick [region, cost]
---
sales then add [d] as to_date(missing) then pick [region, d] then take 2
---
sales then add [r] as replace_text([product], "-", to_text(missing)) then pick [product, r]
---
sales then add [s] as [product] starts with [region] then pick [region, product, s]
---
sales then add [s] as [product] contains to_text(missing) then pick [product, s]
---
sales then fill_missing [cost] as when([revenue] > 200, 1, otherwise 0) then pick [region, cost]
---
sales then keep where when([revenue] > 200, [cost], otherwise 0) > 50 then pick [region, revenue, cost]
---
sales then add [j] as join_text(to_text(missing), "-") then pick [region, j] then take 2
---
sales then add [p] as replace_text([product], "get", "") then add [s] as [product] starts with [p] then pick [product, p, s]
---
sales then add [m] as replace_text([product], "W", "_") then add [c] as [product] contains [m], [e] as [product] ends with [m] then pick [product, m, c, e]
---
sales then summarize [s] as largest([region]) starts with smallest([region]) by [product]
---
sales then add [b] as [revenue] > 150 then keep where not [b] then pick [region, revenue, b]
---
sales then summarize [t] as total(2), [s] as standard_deviation(2), [n] as row_count() by [region]
---
sales then add [n] as round_below([cost] / 50) then add [s] as split_text("West-Widget-Gizmo", "-", [n]) then pick [cost, n, s]
---
sales then keep where [revenue] is in {to_number("100"), 500} then pick [region, revenue]
---
sales then drop_missing [product] then widen name [product], value total(2) by [region] giving [Widget, Gadget, Gizmo]
---
sales then add [w] as when(no, [revenue], otherwise [cost]) then pick [revenue, cost, w]
---
sales then add [u] as [cost] * 4 then keep where between(200, [cost], [u]) then pick [cost, u]
---
sales then add [n] as round_below([cost] / 50) then add [s] as split_text(to_text(missing), [region], [n]) then pick [region, n, s] then take 3
---
sales then add [r] as round_to([revenue] / 7, 2), [h] as round_to([revenue], -2), [a] as absolute([cost] - [revenue]) then pick [revenue, cost, r, h, a]
---
sales then add [s] as square_root([revenue]), [p] as power([cost], 2), [q] as power([revenue] - 250, 0.5), [l] as log([revenue], 10) then pick [revenue, s, p, q, l]
---
sales then add [l] as log([revenue]), [b] as log([cost], 2) then pick [revenue, cost, l, b]
---
sales then add [d] as to_date([ordered_on]) then add [e] as days_after([d], 30), [g] as days_between(to_date("2026-01-01"), [d]) then pick [d, e, g]
---
sales then add [d] as to_date([ordered_on]) then add [n] as round_below([cost] / 50) then add [e] as days_after([d], [n]), [b] as days_after([d], -1) then pick [d, n, e, b]
---
sales then add [f] as first_characters([product], 3), [l] as last_characters([product], 2), [m] as characters_from([product], 2, 3), [t] as characters_from([region], 3) then pick [product, f, l, m, t]
---
sales then add [c] as join_text([product], " #", to_text([cost])) then add [n] as digits_of([c]) then pick [c, n]
---
sales then summarize [r] as round_to(average([revenue]), 1), [s] as round_to(standard_deviation([cost]), 2) by [region]
---
sales then add [x] as when(total([revenue]) > 1000, [revenue], otherwise 0) by [region] then sort [region], [revenue] then pick [region, revenue, x]
---
sales then fill_missing [cost] as round_below([revenue] / 2) then pick [revenue, cost]
---
sales then add [l] as log([revenue], 3), [r] as power([revenue], -1) then pick [revenue, l, r]
---
sales then drop_missing [product] then summarize [l] as log(total([revenue])), [s] as square_root(smallest([revenue])), [p] as power(largest([revenue]), 0.5) by [region, product]
---
sales then add [m] as remainder([cost] - [revenue], 7), [w] as round_below(([cost] - [revenue]) / 7), [n] as remainder([revenue], -7) then pick [revenue, cost, m, w, n]
---
sales then drop_missing [cost] then widen name "c{cost}", value total([revenue]) by [region] giving [c40, c50, c75, c100, c120]
---
sales then drop_missing [cost] then widen name "c{cost}", value total([revenue]) by [region]
---
sales then drop_missing [cost] then widen name [cost], value total([revenue]) by [region]
---
sales then sort [ordered_on] then add [large] as ([revenue] >= 250) then add [changed] as when([large] is previous([large]), 0, otherwise 1) then add [streak] as running_total([changed]) then summarize [orders] as row_count(), [first_day] as first([ordered_on]), [last_day] as last([ordered_on]) by [streak, large]
---
sales then sort [ordered_on] then add [place] as row_number(), [which] as when(row_number() is 1, "first", otherwise "later") by [region] then pick [region, ordered_on, place, which]
---
sales then add [twice] as 2 * remainder([revenue], 7), [short] as 100 - remainder([cost], 7), [whole] as [revenue] - remainder([revenue], 7) then pick [revenue, cost, twice, short, whole]
---
sales then sort [ordered_on] then add [before] as previous([revenue] - [cost]), [so_far] as running_total([revenue] - [cost]) by [region] then pick [region, ordered_on, before, so_far]
---
sales then summarize [n] as row_count() by [region] then sort [region] then add [change] as [n] - previous([n]), [short] as [n] - 100
---
sales then add [behind] as rank([revenue]) - 5, [ahead] as 5 - rank([revenue] descending) then pick [region, revenue, behind, ahead] then sort [revenue]
---
sales then add [large] as [revenue] >= 250 then add [small] as not [large], [known] as (not [large]) is not missing, [both] as [large] and [cost] > 80 then pick [revenue, cost, small, known, both]
---
sales then add [spent] as when([revenue] > 200, [cost], otherwise missing) then add [left] as [revenue] - [spent] then pick [revenue, spent, left]
---
sales then add [size] as look_up(not ([revenue] > 200), yes, "small", no, "large", otherwise "unknown") then pick [revenue, size]
---
sales then add [day] as to_date([ordered_on]) then drop_missing [day] then widen name [day], value total([revenue]) by [region]
---
sales then sort [ordered_on] then add [opening] as [revenue] is first([revenue]) by [region] then pick [region, ordered_on, revenue, opening]
---
sales then add [label] as when([revenue] > 200, lower([product]), otherwise [product]) then summarize [top] as largest([label]), [bottom] as smallest([label]) by [region]
---
sales then fill_missing [cost] as [revenue] / 8 then pick [revenue, cost]
---
sales then add [over] as [revenue] - 100 then add [each] as [cost] / [over], [left] as remainder([cost], [over]), [inverse] as power([over], -1) then pick [revenue, over, each, left, inverse]
---
sales then sort [ordered_on] then add [over] as [revenue] - 100 then add [growth] as ([over] - previous([over])) / previous([over]) by [region] then pick [region, ordered_on, over, growth]
---
sales then add [paid] as when([region] is "West", 0, otherwise [cost]) then summarize [ratio] as total([revenue]) / total([paid]) by [region]
---
sales then summarize where kind is "number" as total(when(value is missing, 1, otherwise 0)) by [region]
---
sales then keep where [revenue] >= 150 and [region] is in {"West", "North"}
---
sales then pick [ordered_on], all_but [ordered_on, cost], where name starts with "c"
---
sales then summarize where kind is "number" as average(value) name "{name}_average", where kind is "number" as largest(value) name "{name}_largest", [rows] as row_count() by [region]
---
sales then summarize where kind is "text" as unique_count(value) by [region]
---
sales then rename where kind is "number" as join_text("old_", name) then rename as upper(name)
---
sales then add [both] as total(where kind is "number"), [middle] as average(where name is in {"revenue", "cost"}), [top] as largest(where kind is "number" as value / 2), [low] as smallest(where kind is "number")
---
sales then summarize [typical] as average(total(where kind is "number")) by [region]
---
sales then add where kind is "number" as value / total(where kind is "number") name "{name}_share" then pick where name is not in {"revenue", "cost"}
---
sales then keep where total(where kind is "number" as when(value is missing, 1, otherwise 0)) is 0
---
sales then add [later] as days_after(to_date([ordered_on]), 3) then add [last_day] as largest(where kind is "date") then pick [region, last_day]
---
sales then summarize [middle] as median([revenue]), [high] as percentile([revenue], 90), [low] as percentile([cost], 12.5) by [region]
---
sales then keep where [revenue] is not missing then add [bar] as percentile([revenue], 75) by [region] then sort [ordered_on], [revenue] then add [near] as rolling(percentile([revenue], 50), 2)
---
sales then add [at] as to_datetime(join_text(to_text([ordered_on]), " 14:30:15")) then add [h] as hour([at]) then keep where [at] > to_datetime("2026-01-03 14:00")
---
sales then add [us] as join_text(to_text(month(to_date([ordered_on]))), "/", to_text(day(to_date([ordered_on]))), "/2026") then add [day] as to_date([us], "month first"), [at] as to_datetime(join_text([us], " 2:30 PM"), "month first") then pick [us, day, at]
---
sales then sort [cost], [ordered_on] then add [n] as row_number() then take 2 by [region] then add [m] as row_number() then pick [region, product, n, m]
---
sales then sort [cost], [ordered_on] then add [n] as row_number() then take_last 2 by [region] then take 3 with ties then add [m] as row_number()
---
sales then sort [revenue] descending then add [revenue] as rank([revenue] descending) then take 3 then pick [product, revenue]
---
sales then sort [revenue] then keep where matching(products, by [product]) then take 2
---
sales then summarize [t] as total([revenue]) by [region, product] then add [share] as [t] / total([t]) by [region] then take 2
---
sales then sort [cost], [ordered_on] then summarize [products] as join_rows([product], ", "), [regions] as join_rows([region], ", "), [top] as first([product])
---
sales then sort [cost], [ordered_on] then add [n] as row_number() then keep where matching(products, by [product])
---
sales then sort [region], [product] descending then take 1 with ties
---
sales then sort [product], [region] descending then take 1 by [product] with ties
---
sales then sort [region], [product] then take_last 1 with ties
---
sales then sort [revenue] descending, [ordered_on] then pick [region, cost] then add [share] as [cost] / total([cost]) by [region] then take 4
---
sales then sort [revenue], [ordered_on] then add [revenue] as [cost] * 2 then add [t] as total([revenue]) by [region]
---
sales then sort [ordered_on], [cost] then rename [day] as [ordered_on] then add [t] as total([revenue]) by [region]
---
sales then summarize [t] as total([revenue]) by [region, product] then pick [product, t] then add [share] as [t] / total([t]) by [product]
---
sales then sort [region] descending then summarize [t] as total([revenue]) by [region] then add [r] as rank([t])
---
# The five questions, which R's half writes with R's own words, still read.
sales then keep where ((([region] is in {"West", "East"}) and ([cost] is not missing)) and ((([product] starts with "W") or ([product] ends with "o")) or ([product] contains "adge"))) then pick [region, product, cost]
---
sales then join products by [product] unmatched "both"
---
sales then pick [product] then add [maker] as "none" then add_rows products then add [n] as row_count() by [product]
---
sales then pick [revenue, product, region] then add_combinations [product, region]
---
sales then sort [revenue] descending, [cost] then pick [region, product] then join products by [product] unmatched "none"
---
sales then summarize [t] as total([revenue]) by [region, product] then join products by [product] unmatched "none" then sort [t] then take 1 by [region]
---
sales then sort [revenue] descending, [product] then take 1 by [product]
---
sales then sort [revenue], [region] then take_last 1 by [product] then pick [region, product, revenue]
---
sales then rename [unit cost] as [cost] then drop_missing [unit cost] then sort [unit cost], [ordered_on]
