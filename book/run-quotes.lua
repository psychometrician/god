-- A small line under the sentence of a `run` tab, where Python or Julia needs other
-- quotes than the tab shows.
--
-- The tab is R's code, because R runs it when the page is built. The sentence is the
-- same in every language, and the quotes around it are not always:
--
--   run("…")      R and Julia read it, and Python does where it is on one line
--   run('…')      only R, for a sentence with a text such as "West" inside
--   run("""…""")  Python and Julia, for any sentence, and never R
--
-- So a reader who copies a tab into Python or Julia learns it at the tab, and not only
-- in the preface. A line that is written here is on no page by hand, so none is missed.

local THREE = pandoc.Code('"""')

-- What to write, for the code of one `run` tab. Nothing where the code works as it is.
local function line_for(code)
  local quote, sentence = code:match("run%(([\"'])(.-)%1")
  if not quote then return nil end
  local who
  if quote == "'" then who = "In Python and Julia"
  elseif sentence:find("\n") then who = "In Python"
  else return nil end
  local line = pandoc.Inlines(who .. ", write ")
  line:insert(THREE)
  line:extend(pandoc.Inlines(" on each side of the sentence"))
  -- Four quotes in a row end the text before the sentence does.
  if sentence:sub(-1) == '"' then
    line:extend(pandoc.Inlines(", with a space before the last three"))
  end
  line:insert(pandoc.Str("."))
  return pandoc.Div({ pandoc.Para(line) }, pandoc.Attr("", { "run-quotes" }))
end

function Tabset(tabset)
  for _, tab in ipairs(tabset.tabs) do
    if pandoc.utils.stringify(tab.title) == "run" then
      tab.content = pandoc.Blocks(tab.content):walk({
        Blocks = function(blocks)
          local out = pandoc.Blocks({})
          for _, block in ipairs(blocks) do
            out:insert(block)
            local line = block.t == "CodeBlock" and block.classes:includes("r") and line_for(block.text)
            if line then out:insert(line) end
          end
          return out
        end,
      })
    end
  end
  return tabset
end
