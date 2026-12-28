# The Julia half of `attached.py`, which starts the server, or is given one, and says how to
# reach it.
#
#     python3 parity/attached.py

include("compare.jl")
const DBInterface, DuckDB = G.DBInterface, G.DuckDB

length(ARGS) == 5 || error("`attached.py` runs this, with a kind of server, its address, a file of sentences, a share and a schema")
kind, address, asked, share, schema = ARGS
this, of = parse.(Int, split(share, '/'))

connection = DBInterface.connect(DuckDB.DB)
# Under a lock Julia frees no old question of DuckDB's. Freed in the middle of the next one, the two wait for each other for good.
const TOLD = ReentrantLock()
tell(words) = lock(() -> DBInterface.execute(connection, words), TOLD)
# SQL Server's address holds a password, so it is read from here and is in no command.
reached = kind == "mssql" ? replace(ENV["GOD_SQL_SERVER"], "'" => "''") : address
tell("INSTALL $kind" * (kind == "mssql" ? " FROM community" : ""))
tell("LOAD $kind")
tell("ATTACH '$reached' AS store (TYPE $kind)")
tell("SET TimeZone = 'America/Chicago'")
use_engine(connection)

# The whole name of each table there, in the four places a sentence names one. Only a query over
# whole names is handed to the server to work out.
in_full(sentence) = replace(sentence, r"(^\s*|\bjoin\s+|\badd_rows\s+|\bmatching\()(sales|products|regions|own)\b" => SubstitutionString("\\1store.$schema.\\2"))

counts = compare_corpus(this, of; named = in_full) do tables
    for (name, table) in tables
        tell("DROP TABLE IF EXISTS store.$schema.$name")
        DuckDB.register_table(connection, G.hold(table), "incoming")
        tell("CREATE TABLE store.$schema.$name AS FROM incoming")
        DuckDB.unregister_table(connection, "incoming")
    end
end

# The kinds of column the database has, and text that it would order or match otherwise.
whole = Dict("own" => run("store.$schema.own"))
for sentence in sentences_in(read(asked, String))
    counts[compare_one(sentence, whole; named = in_full)] += 1
end
use_engine()
DBInterface.close!(connection)
tell_counts(counts)
