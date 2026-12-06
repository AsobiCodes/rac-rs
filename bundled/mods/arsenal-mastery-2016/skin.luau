--!nonstrict
-- Arsenal Mastery 2016: the grid screen drawn with the mod's own art (images\*.png, icons "mod.arsenal-mastery-2016.<stem>").
-- draw.luau keeps the plain drawing (rect hexes) as the fallback when an image is missing or cannot draw (older exe, image cap, decode
-- failure: a NEED image whose draw call fails on 3 screens in a row ends the art screen, draw.screen then draws the plain one).
-- Space: the game's 512 x 448 2D space. [b79 tour, C] R&C2 maps it over the whole 16:9 picture (wider windows: the centred 16:9
-- picture, the sides are game x below 0 / above 512), so everything that must show stays inside x 0..512 (review B m8). [b80] A game
-- pixel is A times wider than tall on screen (draw.A from the host field rac2.pc.px_aspect: 1.167 at 4:3, 1.556 at 16:9), so square
-- images are drawn h / A wide; the hex grid is fit to its area (draw.fit). Text is squared by the host (R&C2 build 80): its width in
-- game px shrinks as A grows (text_w). Text never holds "%", "[" or "]" (the game font has no such glyphs).
local M = {}

local ID = "mod.arsenal-mastery-2016."
local A_PS2 = 1.167
M.draw = nil -- draw.luau sets itself here (view, aspect and grid fit; draw.setup)

-- Window px per game px in x / in y.
local function A()
	local g = M.draw
	return (g ~= nil and g.A) or 1.5556
end

-- Images the art screen needs; without any of them the plain screen draws.
-- (header_l / header_m / header_r are optional: the 3-slice header; header_bar alone stretches its end caps)
local NEED = { "backdrop", "header_bar", "side_panel", "plate_locked", "plate_available", "plate_bought", "plate_mystery_locked",
	"plate_mystery_ready", "plate_mystery_bought", "cursor_ring", "coin", "badge" }
local EMBLEM = { DAM = "em_dam", AMM = "em_amm", RAT = "em_rat", VEL = "em_rng", ARE = "em_are", DUR = "em_dur", GIZ = "em_giz",
	XPB = "em_xpb" }

-- Layout (game px). Grid: pointy-top, R = hex radius in game y px.
-- y 0..64 stays free: the PC pause page draws its tab bar ("PAUSED  WEAPONS ...") above every mod layer.
M.L = {
	cx = 170, cy = 243, R = 24,         -- the grid area's centre (ui's first mouse spot) and the radius without cells
	area = { 8, 110, 332, 376 }, R_max = 26, R_min = 6, -- draw.fit puts any grid shape into this x0, y0, x1, y1
	plate = 0.96,                       -- drawn plate height / (2 R)
	header = { 12, 68, 488, 38 },       -- x, y, w, h (3-slice: header_l / header_m / header_r); starts under the badge
	badge = { 12, 66, 42 },             -- x, y, height ([b80] was x -36: outside 0..512, cut off, review B m8)
	name_y = 73,
	coin = { 478, 74, 23 },             -- right edge of the balance, y, coin height
	panel = { 340, 112, 164, 262 },     -- [b79 tour] was x 380: R&C2 stretches the 512 space over the whole window, x 544 was cut off
	strip_y = 380, strip_h = 23, strip_step = 24, strip_max = 11, -- strip_step at 4:3 (narrower on wider windows)
	foot_y = 410, foot_x = 170,
	-- weapon list compatibility for draw.hit / draw.nearest (they read L.cx / L.cy / L.R)
	list_x = -1000, list_w = 0, list_y = 0, row_h = 1, per_page = 1,
}

M.COL = {
	name = 0xD8F6FFFF, gold = 0xFFC94AFF, cyan = 0x5FDCFFFF, violet = 0xD77CFFFF, text = 0xE6EEF8FF, dim = 0x8FA3BCFF,
	good = 0x7CFF8AFF, bad = 0xFF7A6AFF, shadow = 0x000000FF, veil = 0x000000C8, under = 0x040A14F4, bar_back = 0x10263CFF,
	bar_edge = 0x2E5674FF, white = 0xFFFFFFFF,
}

local d = nil
local have = {}
local ready = false
local need = {}
for _, s in ipairs(NEED) do need[s] = true end
local failed_now, fail_run = nil, 0 -- a NEED image whose draw call failed this screen; screens in a row with one

local function name(stem) return ID .. stem end

function M.setup(icon_ok)
	local okd, dd = pcall(function() return omni.draw end)
	d = (okd and type(dd) == "table") and dd or nil
	have = {}
	for stem, _ in pairs(EMBLEM) do have[EMBLEM[stem]] = icon_ok[name(EMBLEM[stem])] == true end
	for _, s in ipairs({ "header_l", "header_m", "header_r" }) do have[s] = icon_ok[name(s)] == true end
	ready = d ~= nil
	local missing = {}
	for _, s in ipairs(NEED) do
		have[s] = icon_ok[name(s)] == true
		if not have[s] then
			ready = false
			table.insert(missing, s)
		end
	end
	return ready, missing
end

function M.ready() return ready end

-- Drawing primitives (all guarded) ----------------------------------------------------------------------------------------------

local function rect(x, y, w, h, c) pcall(d.rect, x, y, w, h, c, { layer = "menu" }) end

local function img(stem, x, y, w, h, tint)
	if not have[stem] then return false end
	local ok = pcall(d.icon, x, y, w, h, name(stem), { tint = tint or 0xFFFFFFFF, layer = "menu" })
	if not ok and need[stem] then failed_now = stem end
	return ok
end

-- A square image centred at (x, y) with height h (game y px).
local function sq(stem, x, y, h, tint)
	local w = h / A()
	return img(stem, x - w / 2, y - h / 2, w, h, tint)
end

local function clean(s)
	s = tostring(s or "")
	s = string.gsub(s, "[%%%[%]]", "")
	return s
end

local function text(x, y, s, size, c, align, shadow)
	pcall(d.text, x, y, clean(s), { size = size, color = c, shadow = shadow == false and false or M.COL.shadow, align = align or "left",
		layer = "menu" })
end

local function with_alpha(c, a)
	a = math.floor(math.clamp(a, 0, 255))
	return c - (c % 256) + math.floor((c % 256) * a / 255)
end
M.with_alpha = with_alpha

-- Rough text width (game px) of the game font, squared by the host (scale 1.167 / A); used only to wrap lines and place things
-- after a text. upper = capitals / digits (wider than the mixed-case average).
local CHAR_W, CHAR_W_UP = 9.6, 11.5
function M.text_w(s, size, upper)
	if M.draw ~= nil and M.draw.sharp_adv ~= nil then return #tostring(s) * M.draw.char_w(upper) * size end -- build 82+: sharp font
	local sq = M.draw ~= nil and M.draw.text_square == true -- a build 79 exe draws the text unsquared
	return #tostring(s) * (upper and CHAR_W_UP or CHAR_W) * size * (sq and A_PS2 / A() or 1)
end

-- Splits s into lines no wider than w at size (by words). At most max lines (the last one ends in "..").
function M.wrap(s, w, size, max)
	local lines, cur = {}, ""
	for word in string.gmatch(tostring(s or ""), "%S+") do
		local try = cur == "" and word or (cur .. " " .. word)
		if M.text_w(try, size) <= w or cur == "" then
			cur = try
		else
			table.insert(lines, cur)
			cur = word
		end
	end
	if cur ~= "" then table.insert(lines, cur) end
	if max ~= nil and #lines > max then
		local keep = {}
		for k = 1, max do keep[k] = lines[k] end
		keep[max] = keep[max] .. ".."
		lines = keep
	end
	return lines
end

-- 1240 -> "1,240"
function M.thousands(n)
	local s = tostring(math.floor(n or 0))
	local neg = string.sub(s, 1, 1) == "-"
	if neg then s = string.sub(s, 2) end
	local out = s
	while true do
		local k
		out, k = string.gsub(out, "^(%d+)(%d%d%d)", "%1,%2")
		if k == 0 then break end
	end
	return (neg and "-" or "") .. out
end

-- Layout maths (pure) -------------------------------------------------------------------------------------------------------------

function M.cell_pos(q, r, L)
	L = L or M.L
	if M.draw ~= nil then return M.draw.cell_pos(q, r, L) end
	return L.cx + L.R * math.sqrt(3) * (q + r / 2) / A(), L.cy + 1.5 * L.R * r
end

function M.plate_h(L)
	L = L or M.L
	local R = L.R
	if M.draw ~= nil then R = select(3, M.draw.geo(L)) end
	return 2 * R * L.plate
end

-- Strip pitch: square on screen (strip_step at the PS2's 4:3).
function M.strip_step(L)
	L = L or M.L
	return L.strip_step * A_PS2 / A()
end

-- The weapons shown in the strip under the grid: first index and count (the selection stays inside, centred when it can).
function M.strip_window(n, sel, L)
	L = L or M.L
	local k = math.min(n, L.strip_max)
	local first = math.clamp(sel - k // 2, 1, math.max(1, n - k + 1))
	return first, k
end

-- Centre x of strip entry j (0-based within the window of k entries).
function M.strip_x(j, k, L)
	L = L or M.L
	local st = M.strip_step(L)
	return L.cx - (k - 1) * st / 2 + j * st
end

-- The weapon index under the point in the strip, or nil.
function M.strip_hit(px, py, n, sel, L)
	L = L or M.L
	if py < L.strip_y or py > L.strip_y + L.strip_h then return nil end
	local first, k = M.strip_window(n, sel, L)
	for j = 0, k - 1 do
		if math.abs(px - M.strip_x(j, k, L)) <= M.strip_step(L) / 2 then return first + j end
	end
	return nil
end

-- Screen ------------------------------------------------------------------------------------------------------------------------

local PLATE = {
	start = "plate_bought", owned = "plate_bought", buyable = "plate_available", short = "plate_available", locked = "plate_locked",
	q = "plate_mystery_ready", qdim = "plate_mystery_locked", soon = "plate_mystery_locked", qowned = "plate_mystery_bought",
}

-- The view's whole width; the 16:9 backdrop covers it at its own proportions (centred, the overflow is off screen).
local function backdrop()
	local v = (M.draw ~= nil and M.draw.view) or { 0, 512 }
	local vl, vr = v[1], v[2]
	rect(vl - 8, 0, vr - vl + 16, 448, M.COL.veil)
	rect(vl, 0, vr - vl, 448, M.COL.under)
	local w = 448 * (16 / 9) / A()
	if w >= vr - vl then
		img("backdrop", (vl + vr) / 2 - w / 2, 0, w, 448)
	else
		local h = 448 * (vr - vl) / w
		img("backdrop", vl, 224 - h / 2, vr - vl, h)
	end
end

local function header(v)
	local L, C = M.L, M.COL
	local h = L.header
	local b = L.badge
	local bw = b[3] / A()
	local hx = b[1] + bw * 0.5 -- the badge sits on the header's left end
	local hw = h[1] + h[3] - hx
	if have.header_l and have.header_m and have.header_r then
		local lw, rw = (176 / 104) * h[4] / A(), (144 / 104) * h[4] / A()
		img("header_l", hx, h[2], lw, h[4])
		img("header_m", hx + lw, h[2], hw - lw - rw, h[4])
		img("header_r", hx + hw - rw, h[2], rw, h[4])
	else
		img("header_bar", hx, h[2], hw, h[4])
	end
	-- level badge
	img("badge", b[1], b[2], bw, b[3])
	local lv = tostring(v.level or 1)
	local ls = #lv > 1 and 0.95 or 1.2
	text(b[1] + bw / 2, b[2] + b[3] / 2 - 8 * ls - 1, lv, ls, C.gold, "center")
	-- weapon name and XP
	local name_x = b[1] + bw + 8
	text(name_x, L.name_y + 4, string.upper(v.title or ""), 0.95, C.name) -- +4: clear of the header's top rail (build 82 art)
	local bx, by, bw2 = name_x, L.name_y + 20, 120
	rect(bx, by, bw2, 3, C.bar_back)
	rect(bx, by, bw2 * math.clamp(v.progress or 0, 0, 1), 3, C.cyan)
	if v.xp_text ~= nil then text(bx + bw2 + 6, by - 3, v.xp_text, 0.42, C.dim) end
	-- Raritanium Shards: the balance right-aligned at coin[1], the coin left of it, the grid count left of the coin
	local c = L.coin
	local cw = c[3] / A()
	local bal = M.thousands(v.balance or 0)
	local cx = c[1] - M.text_w(bal, 0.95, true) - 4 - cw
	img("coin", cx, c[2], cw, c[3])
	text(c[1], c[2] + c[3] / 2 - 8, bal, 0.95, C.white, "right")
	if v.all ~= nil then
		text(cx - 10, L.name_y + 3, string.format("GRID %d / %d", v.have or 0, v.all or 0), 0.5, C.dim, "right")
	end
end

local function plate_of(state, kind)
	if state == "owned" and kind == "Q" then return PLATE.qowned end
	return PLATE[state] or PLATE.locked
end

local function cell(v, i, c, x, y, h)
	local st = (v.states or {})[i] or "locked"
	local sel = i == v.cursor
	local hh = sel and h * 1.06 or h
	local tint = 0xFFFFFFFF
	if st == "short" then tint = 0xFFFFFFA8 elseif st == "soon" then tint = 0xFFFFFF90 end
	sq(plate_of(st, c.kind), x, y, hh, tint)
	if c.kind == "Q" then return end
	local eh = hh * 0.48
	if c.kind == "START" then
		if v.icon ~= nil and pcall(d.icon, x - eh * 0.6 / A(), y - eh * 0.6, eh * 1.2 / A(), eh * 1.2, v.icon,
			{ tint = 0xFFFFFFFF, layer = "menu" }) then
			return
		end
		sq("em_xpb", x, y, eh, 0xFFFFFFFF)
		return
	end
	local stem = EMBLEM[c.kind]
	local a = 0xFFFFFFFF
	if st == "locked" then a = 0xFFFFFF50 elseif st == "short" then a = 0xFFFFFFB0 end
	if stem == nil or not sq(stem, x, y, eh, a) then
		local lab = (v.labels or {})[i] or ""
		text(x, y - 5, lab, 0.55, st == "locked" and M.COL.dim or M.COL.text, "center")
	end
end

local function grid(v)
	local cells = v.cells or {}
	if M.draw ~= nil then M.draw.fit(cells, M.L) end
	local h = M.plate_h()
	local t = v.tick or 0
	local pulse = 0.5 + 0.5 * math.sin(t * 0.12)
	for i, c in ipairs(cells) do
		local x, y = M.cell_pos(c.q, c.r)
		cell(v, i, c, x, y, h)
	end
	local cur = cells[v.cursor or 0]
	if cur ~= nil then
		local x, y = M.cell_pos(cur.q, cur.r)
		sq("cursor_ring", x, y, h * 1.16, with_alpha(0xFFFFFFFF, 170 + 85 * pulse))
	end
end

-- The side panel: the selected cell's name, effect, price; then the weapon's stat bars and the grid completion.
local function panel(v)
	local L, C = M.L, M.COL
	local p = L.panel
	img("side_panel", p[1], p[2], p[3], p[4])
	local x0, x1 = p[1] + 19, p[1] + p[3] - 19
	local w = x1 - x0
	local y = p[2] + 20
	local s = v.side or {}
	for _, ln in ipairs(M.wrap(s.title or "", w, 0.75, 1)) do
		text(x0, y, ln, 0.75, s.title_col or C.name)
		y += 14
	end
	if s.tag ~= nil then
		text(x0, y, M.wrap(s.tag, w, 0.48, 1)[1] or "", 0.48, C.gold)
		y += 10
	end
	y += 3
	for _, ln in ipairs(M.wrap(s.desc or "", w, 0.55, 3)) do
		text(x0, y, ln, 0.55, C.text)
		y += 11
	end
	if s.effect ~= nil then
		y += 2
		text(x0, y, M.wrap(s.effect, w, 0.6, 1)[1] or "", 0.6, C.cyan)
		y += 13
	end
	y += 4
	if s.owned then
		text(x0, y, "OWNED", 0.75, C.gold)
		y += 15
	elseif s.price ~= nil then
		local ch = 14
		img("coin", x0, y - 1, ch / A(), ch)
		text(x0 + ch / A() + 4, y, M.thousands(s.price), 0.75, s.can and C.good or C.text)
		y += 15
	end
	if s.reason ~= nil and s.reason ~= "" then
		for _, ln in ipairs(M.wrap(s.reason, w, 0.5, 2)) do
			text(x0, y, ln, 0.5, C.bad)
			y += 10
		end
	end
	if s.msg ~= nil and s.msg ~= s.reason then -- a refused buy repeats the reason: shown once
		text(x0, y + 1, M.wrap(s.msg, w, 0.55, 1)[1] or "", 0.55, s.msg_col or C.good)
	end
	-- stat bars
	local by = p[2] + 146
	rect(x0, by - 6, w, 1, C.bar_edge)
	for k, b in ipairs(v.bars or {}) do
		local yy = by + (k - 1) * 16.5
		text(x0, yy, b.label, 0.5, C.dim)
		text(x1, yy, b.value, 0.5, C.text, "right")
		rect(x0, yy + 10, w, 4, C.bar_back)
		local col = (k % 2 == 1) and C.cyan or C.gold
		rect(x0, yy + 10, math.max(0, w * math.clamp(b.frac or 0, 0, 1)), 4, col)
	end
end

-- The owned weapons as small plates under the grid; the selected one gold.
local function strip(v)
	local L, C = M.L, M.COL
	local list = v.weapons or {}
	local n = #list
	if n == 0 then return end
	local first, k = M.strip_window(n, v.wsel or 1, L)
	local ph = L.strip_h
	local cy = L.strip_y + ph / 2
	for j = 0, k - 1 do
		local w = list[first + j]
		local x = M.strip_x(j, k, L)
		local sel = first + j == v.wsel
		sq(sel and "plate_bought" or "plate_locked", x, cy, sel and ph * 1.08 or ph)
		local ih = ph * 0.62
		local drawn = false
		if w.icon ~= nil then
			drawn = pcall(d.icon, x - ih / 2 / A(), cy - ih / 2, ih / A(), ih, w.icon, { tint = 0xFFFFFFFF, layer = "menu" })
		end
		if not drawn then text(x, cy - 4, string.upper(string.sub(w.name or "?", 1, 2)), 0.5, sel and C.white or C.dim, "center") end
	end
	local lx = M.strip_x(0, k, L) - M.strip_step(L) / 2 - 4
	local rx = M.strip_x(k - 1, k, L) + M.strip_step(L) / 2 + 4
	text(lx, cy - 5, "Q L1", 0.5, C.dim, "right")
	text(rx, cy - 5, "R1 E", 0.5, C.dim, "left")
end

local function footer(v)
	local L, C = M.L, M.COL
	text(L.foot_x, L.foot_y, v.foot or "Cross  Enter  buy      L1 R1  Q E  weapon      Circle  Esc  back", 0.42, C.dim, "center")
end

local function pointer(x, y)
	local sx = A_PS2 / A() -- square on screen
	for k = 0, 9 do
		local w = math.max(1, (10 - k) * 0.6) * sx
		rect(x, y + k, w + sx, 1, M.COL.shadow)
		rect(x, y + k, w, 1, M.COL.white)
	end
	rect(x + 2 * sx, y + 8, 2 * sx, 5, M.COL.white)
end

-- v: as draw.screen's view plus tick, xp_text, bars = { {label, value, frac} }, side = { title, title_col, tag, desc, effect, owned,
-- price, can, reason, msg, msg_col }, foot.
function M.screen(v)
	if d == nil then return end
	failed_now = nil
	backdrop()
	header(v)
	if v.cells ~= nil then grid(v) end
	panel(v)
	strip(v)
	footer(v)
	if v.mouse ~= nil then pointer(v.mouse.x, v.mouse.y) end
	-- review B m9: a NEED image that cannot draw on 3 screens in a row hands over to the plain screen (draw.screen catches this)
	if failed_now ~= nil then fail_run += 1 else fail_run = 0 end
	if fail_run >= 3 then
		fail_run = 0
		error("image cannot draw: " .. failed_now)
	end
end

return M
