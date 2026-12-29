-- What a reader clicks on the web page, written out for paper.
--
-- On paper there are no tabs to click, so the languages of an example stand one
-- after another, each under its name.
--
-- Left alone, Quarto prints a tab's name as a heading. Every example would then be
-- four numbered sections, and the running head of a page would say "Julia" where it
-- should say what the page is about. So a tab's name becomes a small bold label, which
-- stays on the page of the code below it.
--
-- An answer that the web page hides until it is asked for has no button on paper. It is
-- printed under the same small label, so a reader sees where the answer begins.
--
-- **A table that a page writes as HTML is read here**, because LaTeX would leave it out
-- without a word: the lists of every verb and of every sentence are two of them. And a
-- table that is wider than the text of the page is set in smaller letters, or, where that
-- is not enough, gets columns that wrap. No column is narrower than its longest word, so a
-- date and a column's name stay whole.
--
-- **A block that is wider than the text on the web page is as wide as the text here.** For
-- one `column-body-outset`, Quarto makes room for notes in the margin of the whole book, and
-- every page of it gets lines of four inches with a third of the paper empty.

if not FORMAT:match("latex") then return {} end

-- The text of the page, in points, and three sizes of letters: how wide a letter is and how
-- much room is between two columns. Measured from a printed page.
local PAGE = 446
local SIZES = {
  { letter = 5.5, between = 12 },
  { letter = 5.0, between = 8, set = "\\small\\setlength{\\tabcolsep}{4pt}" },
  { letter = 4.15, between = 5, set = "\\scriptsize\\setlength{\\tabcolsep}{2.5pt}" },
}

local function fit(table)
  -- Of each column, the longest line and the longest piece that cannot go on to a new line.
  local lines, words = {}, {}
  local function measure(rows)
    for _, row in ipairs(rows) do
      for i, cell in ipairs(row.cells) do
        local text = pandoc.write(pandoc.Pandoc(cell.contents), "plain", { wrap_text = "none" })
        for line in (text .. "\n"):gmatch("(.-)\n") do lines[i] = math.max(lines[i] or 1, pandoc.text.len(line)) end
        for word in text:gmatch("[^%s(,/]+[(,/]?") do words[i] = math.max(words[i] or 1, pandoc.text.len(word)) end
      end
    end
  end
  measure(table.head.rows)
  for _, body in ipairs(table.bodies) do measure(body.body) end
  local count = #table.colspecs
  local function room(size) return PAGE - (count - 1) * size.between end
  local function sum(list) local all = 0; for i = 1, count do all = all + (list[i] or 1) end; return all end
  local function fits(list, size) return sum(list) * size.letter <= room(size) end

  local size, wrap = SIZES[1], false
  if not fits(lines, size) then
    size = SIZES[2]
    if not fits(lines, size) then
      wrap = fits(words, size)
      if not wrap then
        size = SIZES[3]
        wrap = not fits(lines, size) and fits(words, size)
      end
    end
  end

  -- A column that wraps has room for its longest word, and the rest goes to those with more text.
  local want, extra = {}, 0
  for i = 1, count do
    want[i] = math.min(lines[i] or 1, math.max(words[i] or 1, 44)) - (words[i] or 1)
    extra = extra + want[i]
  end
  local left = room(size) / size.letter - sum(words)
  for i, spec in ipairs(table.colspecs) do
    if wrap then
      spec[2] = 0.99 * ((words[i] or 1) + left * want[i] / math.max(extra, 1)) * size.letter / room(size)
    else
      spec[2] = nil
    end
    table.colspecs[i] = spec
  end
  if not size.set then return table end
  -- Rows of several lines need some space between them, or a reader cannot see where one ends.
  local rows = wrap and "\\renewcommand{\\arraystretch}{1.35}" or ""
  return {
    pandoc.RawBlock("latex", "\\begingroup" .. size.set .. rows),
    table,
    pandoc.RawBlock("latex", "\\endgroup"),
  }
end

local function label(name)
  local out = pandoc.Inlines({ pandoc.RawInline("latex", "\\exampletab{") })
  out:extend(pandoc.Inlines(name))
  out:insert(pandoc.RawInline("latex", "}"))
  return pandoc.Plain(out)
end

-- One pass after another, since what a pass puts on the page is only seen by the next.
return {
  {
    -- `<summary>` holds what the button says, "Show the answer". Paper says "The answer".
    Blocks = function(blocks)
      local out, i = pandoc.Blocks({}), 1
      while i <= #blocks do
        local raw = blocks[i]
        if raw.t == "RawBlock" and raw.format == "html" and raw.text:match("^%s*<summary") then
          while i < #blocks and not (blocks[i].t == "RawBlock" and blocks[i].text:match("</summary>")) do i = i + 1 end
          out:insert(pandoc.Plain({ pandoc.RawInline("latex", "\\exampletab[11]{The answer}") }))
        elseif raw.t == "RawBlock" and raw.format == "html" and raw.text:match("^%s*<table") then
          out:extend(pandoc.read(raw.text, "html").blocks)
        else
          out:insert(raw)
        end
        i = i + 1
      end
      return out
    end,
  },
  {
    -- Quarto has read the tabs by now, and gives them to a function of this name. Without it,
    -- each language's name is a heading of Quarto's own, which may stand alone at the end of a page.
    Tabset = function(tabset)
      local out = pandoc.Blocks({})
      for _, tab in ipairs(tabset.tabs) do
        out:insert(label(quarto.utils.as_inlines(tab.title)))
        out:extend(quarto.utils.as_blocks(tab.content))
      end
      return pandoc.Div(out, pandoc.Attr("", { "tabs-on-paper" }))
    end,
    -- A `.panel-tabset` is still a plain block where pandoc runs this without Quarto.
    Div = function(div)
      if div.classes:find_if(function(class) return class:match("^column%-") end) then return div.content end
      if div.classes:includes("god-motto") then
        local motto = pandoc.Blocks({ pandoc.RawBlock("latex", "\\begin{quote}\\large\\itshape") })
        motto:extend(div.content)
        motto:insert(pandoc.RawBlock("latex", "\\end{quote}"))
        return motto
      end
      if not div.classes:includes("panel-tabset") then return nil end
      local top
      for _, block in ipairs(div.content) do
        if block.t == "Header" then top = math.min(top or block.level, block.level) end
      end
      local out = pandoc.Blocks({})
      for _, block in ipairs(div.content) do
        if block.t == "Header" and block.level == top then out:insert(label(block.content)) else out:insert(block) end
      end
      return out
    end,
  },
  {
    -- A heading with an example right below it goes to the next page with the example.
    Blocks = function(blocks)
      local out = pandoc.Blocks({})
      for i, block in ipairs(blocks) do
        local below = blocks[i + 1]
        if block.t == "Header" and below and below.t == "Div" and below.classes:includes("tabs-on-paper") then
          out:insert(pandoc.RawBlock("latex", "\\Needspace{12\\baselineskip}"))
        end
        out:insert(block)
      end
      return out
    end,
  },
  { Table = fit },
}
