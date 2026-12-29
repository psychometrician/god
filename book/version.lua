-- The release number beside the book's title, in the sidebar of every page and at
-- the top of the front page. The book describes the three packages at one version,
-- so its title says which one.
--
-- **The number is read, never typed.** It comes from the R package's `DESCRIPTION`,
-- which a release moves with every other declaration, so no release can leave last
-- month's number on the pages.
--
-- **`title:` in `_quarto.yml` keeps the title alone.** That text is also the name in
-- the browser tab, in a search engine's result and in the preview of a shared link.
-- So the number goes into the title that a reader sees on the page, and nowhere else.

local function read_version()
  local path = quarto.project.directory .. "/../r-pkg/god/DESCRIPTION"
  local handle = io.open(path, "r")
  local version = handle and handle:read("a"):match("\nVersion: *([%d.]+)")
  if handle then handle:close() end
  if not version then
    error("version.lua found no version in " .. path .. ", so the book's title would name none.")
  end
  return version
end

-- Quarto writes the navigation into the page's own body before a filter runs, and
-- gives each piece an id in base64. This one is `quarto-int-sidebar-title`.
local SIDEBAR_TITLE = "cXVhcnRvLWludC1zaWRlYmFyLXRpdGxl"

local function beside(title, number)
  local out = pandoc.Inlines(title)
  out:insert(pandoc.Space())
  out:insert(number)
  return out
end

function Pandoc(doc)
  local version = read_version()
  -- A PDF has one title, on its cover. Its own name, in a list of files, is the title alone.
  if FORMAT:match("latex") then
    local alone = pandoc.utils.stringify(doc.meta.title)
    doc.meta["title-meta"] = doc.meta["title-meta"] or alone
    doc.meta.title = beside(doc.meta.title, pandoc.RawInline("latex", "{\\normalfont\\sffamily\\large " .. version .. "}"))
    return doc
  end
  local number = pandoc.Span(version, pandoc.Attr("", { "book-version" }))
  local book
  doc.blocks = doc.blocks:walk({
    Span = function(el)
      if el.attributes["render-id"] ~= SIDEBAR_TITLE then return nil end
      book = pandoc.utils.stringify(el.content)
      el.content = beside(el.content, number)
      return el
    end,
  })
  -- The front page is the one page whose title is the book's. Pandoc makes the name in
  -- the browser tab out of `title` unless it is given, so it is given, as the title alone.
  if doc.meta.title and pandoc.utils.stringify(doc.meta.title) == book then
    doc.meta.pagetitle = doc.meta.pagetitle or book
    doc.meta["title-meta"] = doc.meta["title-meta"] or book
    doc.meta.title = beside(doc.meta.title, number)
  end
  return doc
end
