# first.jl: the first sentence of a session, as quick as the ones after it.
#
# Julia compiles a function when it is first called, so a session's first table and its first
# sentence took five seconds between them. The sentences here run while the package is installed,
# and what they compiled is kept with it. They need the engine, so without one nothing is kept.

"""What one session holds, let go of. None of it means anything in the next one."""
function forget()
    CONNECTION[] === nothing || DBInterface.close!(CONNECTION[])
    CONNECTION[], ANY_ORDER[], IN_USE[] = nothing, false, nothing
    foreach(empty!, (ANSWERED, LOADED, CHECKED))
end

PrecompileTools.@compile_workload begin
    try
        mktempdir() do folder
            file = joinpath(folder, "sales.csv")
            write(file, "day,region,revenue,rate\n2026-01-05,West,100,0.5\n2026-01-09,East,,1.5\n")
            sales = read_csv("sales", file)
            screen = IOContext(devnull, :limit => true, :displaysize => (24, 80))
            for plan in (
                sales |> keep((col.region == "West") & (col.revenue > 50)) |> pick(col.region, col.revenue),
                sales |> summarize(total = total(col.revenue), orders = row_count(), by = col.region) |> sort(col.total, desc = true),
                sales |> add(day = to_date(col.day), double = col.revenue * 2) |> take(1),
                sales |> join(DataFrame(region = ["West"], head = ["Ana"]), by = col.region),
                sales |> keep(col.regoin == "West"),
            )
                foreach(kind -> show(screen, kind, plan), (MIME("text/plain"), MIME("text/html")))
            end
            show(screen, MIME("text/plain"), run("sales then keep where [region] is \"West\""; sales))
            show(screen, MIME("text/plain"), show_as("sales then take 1", "sql"; sales))
        end
    catch
    finally
        forget()
    end
end
