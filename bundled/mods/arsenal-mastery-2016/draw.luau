--!nonstrict
-- Arsenal Mastery 2016: the grid screen's layout maths (pure functions) and its drawing (DESIGN 3.1).
-- Space: the game's 512 x 448 2D space. [b80] A game pixel is M.A times wider than tall on screen (the host field rac2.pc.px_aspect:
-- 1.167 at 4:3, 1.556 at 16:9; R&C2 stretches the space over the window), so hexes and square images are narrowed by 1 / M.A. The
-- grid is FIT to its area: any shape (rings, branches, long paths) gets the largest hex radius that fits (M.fit, cached per cells table
-- and aspect). Text is squared by the host (R&C2 build 80) and needs nothing here.
-- Text never holds "%", "[" or "]": the game font has no such glyphs.
local M = {}

local SQ3 = math.sqrt(3)
local W = require("r1_which") -- [b83] host fields rac1.pc.* / rac2.pc.*
-- [b83] R&C1 keeps the 4:3 picture centred (its mod space is not stretched over the window): 512 x 448 over 4:3 = 1.1667.
local A_DEFAULT = W.rac1 and 1.1667 or 1.5556 -- R&C2 at 16:9: the value when the exe has no rac2.pc.px_aspect field (build 79)
M.A = A_DEFAULT           -- window px per game px in x / in y (M.update_view, once per drawn screen)
M.view = { 0, 512 }       -- game x at the window's left and right edge (below 0 / above 512 on windows wider than 16:9)

M.L = {
	cx = 330, cy = 216, R = 21, -- grid centre (= the area's centre) and the radius without cells (game px)
	area = { 160, 60, 500, 372 }, R_max = 24, R_min = 6, -- the grid fits its cells' box into this x0, y0, x1, y1
	fill = 0.90,                -- drawn hex size against the cell pitch (gap between cells)
	title_y = 24,
	list_x = 20, list_w = 130, list_y = 58, row_h = 22, per_page = 13,
	info_x = 160, info_y = 385, info_dy = 14,
	panel = { 12, 16, 488, 426 },
}

M.L_PLAIN = M.L

M.COL = {
	owned = 0xFFD24AFF, buyable = 0x8FDCFFFF, locked = 0x40506080, q = 0xFFE040FF, soon = 0x808080FF,
	start = 0xFFFFFFFF, cursor = 0xFFFFFFFF, back = 0x000000A0, panel = 0x0A1428E8, line = 0x8FDCFF60,
	text = 0xE8F0FFFF, dim = 0x9AA8C0FF, dark = 0x101820FF, shadow = 0x000000FF, good = 0x7CFF8AFF, bad = 0xFF7A6AFF,
	sel_row = 0x8FDCFF40,
}

-- Colour with its alpha byte scaled by a (0..255).
function M.with_alpha(c, a)
	a = math.floor(math.clamp(a, 0, 255))
	return c - (c % 256) + math.floor((c % 256) * a / 255)
end

-- Text the game font can show: no "%", "[" or "]".
function M.clean(s)
	s = tostring(s or "")
	s = string.gsub(s, "[%%%[%]]", "")
	return s
end

-- Layout maths -------------------------------------------------------------------------------------------------------------

local has_pc = nil
local function pc_field(n)
	local ok, v = pcall(function() return omni.fields[W.id].pc[n] end)
	if ok and type(v) == "number" and v == v then return v end
	return nil
end

-- The window's shape from the host fields (build 80 exes); without them (or 0 before the first frame) R&C2's 16:9.
function M.update_view()
	if has_pc == nil then
		local ok, r = pcall(function() return omni.has(W.pc .. ".px_aspect") end)
		has_pc = ok and r == true
	end
	local a = has_pc and pc_field("px_aspect") or nil
	if a == nil or a < 0.5 or a > 8 then a = A_DEFAULT end
	M.A = a
	M.text_square = has_pc -- the exes with the fields (build 80+) also square the text (host side)
	-- Build 82+: the host draws mod text in a sharp vector font; text_advance = its average letter / digit advance (game px, size 1).
	local st, adv = pc_field("sharp_text"), pc_field("text_advance")
	M.sharp_adv = (has_pc and st == 1 and adv ~= nil and adv > 0.5 and adv < 64) and adv or nil
	local k = math.max(1, a / A_DEFAULT) -- wider than 16:9: the space covers the centred 16:9 picture
	local vl, vr = 256 - 256 * k, 256 + 256 * k
	if has_pc then
		local l, r = pc_field("view_left"), pc_field("view_right")
		if l ~= nil and r ~= nil and r > l + 64 and l > -4096 and r < 4096 then vl, vr = l, r end
	end
	M.view[1], M.view[2] = vl, vr
end

-- Rough width (game px) of one character at size 1: the host's sharp font (build 82+) or the game font (squared by the host on
-- build 80+). upper = capitals / digits. A little wide on purpose: an icon left of a right-aligned text never touches it.
function M.char_w(upper)
	if M.sharp_adv ~= nil then return M.sharp_adv * (upper and 1.18 or 1.0) end
	return (upper and 11.5 or 9.6) * (M.text_square and 1.167 / M.A or 1)
end

-- Fits the cells' bounding box (hexes included) into L.area: hex radius R (L.R_min..L.R_max) and centre. Cached per cells table,
-- cell count, aspect and layout; M.F is the fit cell_pos / hex_size / hit / nearest use for that layout.
M.F = nil
function M.fit(cells, L)
	L = L or M.L
	local f = M.F
	if cells == nil or #cells == 0 or L.area == nil then return f end
	if f ~= nil and f.cells == cells and f.n == #cells and f.A == M.A and f.L == L then return f end
	local x0, x1, y0, y1 = math.huge, -math.huge, math.huge, -math.huge
	for _, c in ipairs(cells) do
		local x, y = SQ3 * ((c.q or 0) + (c.r or 0) / 2) / M.A, 1.5 * (c.r or 0)
		x0, x1, y0, y1 = math.min(x0, x), math.max(x1, x), math.min(y0, y), math.max(y1, y)
	end
	local pad = L.pad or 1.08
	local hw, hh = SQ3 / 2 / M.A * pad, pad
	x0, x1, y0, y1 = x0 - hw, x1 + hw, y0 - hh, y1 + hh
	local a = L.area
	local R = math.min((a[3] - a[1]) / (x1 - x0), (a[4] - a[2]) / (y1 - y0))
	R = math.clamp(R, L.R_min or 6, L.R_max or 24)
	f = { cells = cells, n = #cells, A = M.A, L = L, R = R,
		cx = (a[1] + a[3]) / 2 - R * (x0 + x1) / 2, cy = (a[2] + a[4]) / 2 - R * (y0 + y1) / 2 }
	M.F = f
	return f
end

-- Grid centre and hex radius of layout L: the last fit for L, else L's own.
function M.geo(L)
	L = L or M.L
	local f = M.F
	if f ~= nil and f.L == L then return f.cx, f.cy, f.R end
	return L.cx, L.cy, L.R
end

-- Screen centre of the axial cell (q, r) (pointy-top).
function M.cell_pos(q, r, L)
	local cx, cy, R = M.geo(L)
	return cx + R * SQ3 * (q + r / 2) / M.A, cy + 1.5 * R * r
end

-- Drawn width and height of a hex at scale s (1 = touching neighbours).
function M.hex_size(s, L)
	local _, _, R = M.geo(L)
	return R * SQ3 / M.A * s, 2 * R * s
end

-- The cell under the point (px, py), or nil.
function M.hit(cells, px, py, L)
	L = L or M.L
	M.fit(cells, L)
	local _, _, R = M.geo(L)
	local best, bd = nil, nil
	for i, c in ipairs(cells) do
		local x, y = M.cell_pos(c.q, c.r, L)
		local dx, dy = (px - x) * M.A, py - y
		local d = dx * dx + dy * dy
		if d <= (R * 0.95) ^ 2 and (bd == nil or d < bd) then best, bd = i, d end
	end
	return best
end

-- The nearest cell from cell `from` in the direction (ux, uy) (screen units, y down), inside a cone of +-60 degrees;
-- cells straight ahead win over cells at the cone's edge. nil when nothing lies that way.
function M.nearest(cells, from, ux, uy, L)
	L = L or M.L
	local c0 = cells[from]
	if c0 == nil then return nil end
	M.fit(cells, L)
	local n = math.sqrt(ux * ux + uy * uy)
	if n <= 0 then return nil end
	ux, uy = ux / n, uy / n
	local x0, y0 = M.cell_pos(c0.q, c0.r, L)
	local best, bs = nil, nil
	for i, c in ipairs(cells) do
		if i ~= from then
			local x, y = M.cell_pos(c.q, c.r, L)
			local vx, vy = x - x0, y - y0
			local d = math.sqrt(vx * vx + vy * vy)
			if d > 0 then
				local cs = (vx * ux + vy * uy) / d
				if cs >= 0.5 then
					local s = d * (2.2 - cs)
					if bs == nil or s < bs - 1e-6 then best, bs = i, s end
				end
			end
		end
	end
	return best
end

-- Row of the weapon list under the point, or nil (index into the page, 1-based).
function M.list_row(px, py, n, L)
	L = L or M.L
	if px < L.list_x or px > L.list_x + L.list_w then return nil end
	local k = math.floor((py - L.list_y) / L.row_h) + 1
	if k < 1 or k > n or k > L.per_page then return nil end
	return k
end

-- First list index of the page that shows entry sel.
function M.page_start(sel, L)
	L = L or M.L
	return ((math.max(sel, 1) - 1) // L.per_page) * L.per_page + 1
end

-- Horizontal strips of a pointy-top hex (fallback without the hex icon): list of {dy, h, half width} for height 2R*s.
function M.strips(s, n, L)
	L = L or M.L
	local hw, hh = M.hex_size(s, L)
	hw, hh = hw / 2, hh / 2
	local out = {}
	local h = 2 * hh / n
	for k = 0, n - 1 do
		local dy = -hh + (k + 0.5) * h
		local a = math.abs(dy)
		local w = hw
		if a > hh / 2 then w = hw * (hh - a) / (hh / 2) end
		table.insert(out, { -hh + k * h, h, math.max(w, 0.5) })
	end
	return out
end

-- Input helpers (pure) -----------------------------------------------------------------------------------------------------

-- Pad bits as one word: high byte = report byte 0, low byte = report byte 1, 1 = pressed (the report is active low).
M.P = {
	SELECT = 0x0100, L3 = 0x0200, R3 = 0x0400, START = 0x0800, UP = 0x1000, RIGHT = 0x2000, DOWN = 0x4000, LEFT = 0x8000,
	L2 = 0x01, R2 = 0x02, L1 = 0x04, R1 = 0x08, TRIANGLE = 0x10, CIRCLE = 0x20, CROSS = 0x40, SQUARE = 0x80,
}
local REPEAT_FIRST, REPEAT_EVERY = 12, 4
local band, bor, bnot, lshift, rshift = bit32.band, bit32.bor, bit32.bnot, bit32.lshift, bit32.rshift

function M.pad_word(rep)
	local b0, b1 = buffer.readu8(rep, 0), buffer.readu8(rep, 1)
	return bor(lshift(band(bnot(b0), 0xff), 8), band(bnot(b1), 0xff))
end

function M.write_buttons(rep, pressed)
	buffer.writeu8(rep, 0, band(bnot(rshift(pressed, 8)), 0xff))
	buffer.writeu8(rep, 1, band(bnot(pressed), 0xff))
end

-- Neutral report: no button (0xff 0xff), sticks centred (0x80), pressure bytes 0.
function M.neutral(rep, n)
	buffer.writeu8(rep, 0, 0xff)
	buffer.writeu8(rep, 1, 0xff)
	for k = 2, math.min(n, 18) - 1 do buffer.writeu8(rep, k, k <= 5 and 0x80 or 0) end
end

-- Direction repeat: a new direction fires at once, a held one after REPEAT_FIRST ticks and then every REPEAT_EVERY.
-- Returns the new (dir key, held ticks, fire now).
function M.repeat_dir(dx, dy, prev, t)
	if dx == 0 and dy == 0 then return nil, 0, false end
	local key = dx .. "," .. dy
	if key ~= prev then return key, 0, true end
	t += 1
	return key, t, t >= REPEAT_FIRST and (t - REPEAT_FIRST) % REPEAT_EVERY == 0
end

-- "KeyG" -> "G", "Digit5" -> "5", others as they are.
function M.key_label(k)
	local s = string.gsub(tostring(k), "^Key", "")
	s = string.gsub(s, "^Digit", "")
	return M.clean(s)
end

local REASON = {
	owned = "Owned", neighbour = "Needs an owned neighbour", ["all neighbours"] = "Needs every neighbour owned",
	soon = "Needs RAC-RS 2 build 80 or newer", ["no weapon"] = "Weapon not owned", ["not owned"] = "Weapon not owned",
}

-- economy.can_buy / buy reason -> player text.
function M.reason_text(r)
	if r == nil then return "" end
	r = tostring(r)
	if REASON[r] ~= nil then return REASON[r] end
	local n = string.match(r, "^level (%d+)$")
	if n ~= nil then return "Needs weapon level " .. n end
	n = string.match(r, "^shards (%d+)$")
	if n ~= nil then return "Needs " .. n .. " more Shard" .. (n == "1" and "" or "s") end
	return M.clean(r)
end

-- Drawing ------------------------------------------------------------------------------------------------------------------

local d = nil
local hex_icon = false
local icon_ok = {}

-- Called once by ui.setup: icons the host lists (the hex icon, weapon icons).
function M.setup()
	d = nil
	local okd, dd = pcall(function() return omni.draw end)
	if okd and type(dd) == "table" then d = dd end
	if d == nil then return false end
	local oki, names = pcall(d.icons)
	if oki and type(names) == "table" then
		for _, n in ipairs(names) do icon_ok[n] = true end
	end
	hex_icon = icon_ok["gadget.am_hex"] == true
	-- the mod's own art (images\*.png): when every image the art screen needs is listed, the art screen and its layout take over
	local oks, skin = pcall(require, "skin")
	if oks and type(skin) == "table" then
		skin.draw = M -- [b80] the shared view / grid-fit maths (no require cycle)
		local okr, r, missing = pcall(skin.setup, icon_ok)
		if okr and r == true then
			M.skin = skin
			M.L = skin.L
		else
			M.skin = nil
			M.skin_missing = (okr and type(missing) == "table") and table.concat(missing, " ") or tostring(r)
		end
	end
	return true
end

function M.can_draw() return d ~= nil end
function M.has_icon(name) return icon_ok[name] == true end
function M.uses_hex_icon() return hex_icon end

local function rect(x, y, w, h, c)
	pcall(d.rect, x, y, w, h, c, { layer = "menu" })
end

local function text(x, y, s, size, c, align, layer)
	pcall(d.text, x, y, M.clean(s), { size = size, color = c, shadow = M.COL.shadow, align = align or "left", layer = layer or "menu" })
end
M.text = function(x, y, s, size, c, align, layer)
	if d ~= nil then text(x, y, s, size, c, align, layer) end
end

local function icon(x, y, w, h, name, tint)
	if not icon_ok[name] then return false end
	local ok = pcall(d.icon, x, y, w, h, name, { tint = tint, layer = "menu" })
	return ok
end

-- One hex at the screen point (x, y), scale s.
function M.hex(x, y, s, col)
	if d == nil then return end
	if hex_icon then
		local w, h = M.hex_size(s)
		if icon(x - w / 2, y - h / 2, w, h, "gadget.am_hex", col) then return end
	end
	for _, st in ipairs(M.strips(s, 8)) do
		rect(x - st[3], y + st[1], 2 * st[3], st[2] + 0.25, col)
	end
end

-- Colour and label colour of a cell state ("owned", "buyable", "locked", "q", "qdim", "soon", "start").
local function cell_cols(state)
	local C = M.COL
	if state == "owned" then return C.owned, C.dark end
	if state == "start" then return C.start, C.dark end
	if state == "buyable" then return C.buyable, C.dark end
	if state == "short" then return M.with_alpha(C.buyable, 0x80), C.text end
	if state == "q" then return C.q, C.dark end
	if state == "qdim" then return M.with_alpha(C.q, 0x70), C.text end
	if state == "soon" then return C.soon, C.dark end
	return C.locked, C.dim
end

-- view = {
--   title, level, form, progress (0..1), icon (weapon icon name or nil),
--   balance, have, all, cells (grid cells), states[i], labels[i], cursor (cell index),
--   weapons = { {name, level, icon} }, wsel (list index),
--   info = { lines (up to 4: {text, colour}) }, mouse = {x, y} or nil, msg, msg_col }
function M.screen(v)
	if d == nil then return end
	M.update_view()
	if M.skin ~= nil then
		local ok, err = pcall(M.skin.screen, v)
		if ok then return end
		M.skin_error = tostring(err)
		M.skin = nil
		M.L = M.L_PLAIN
	end
	local L, C = M.L, M.COL
	rect(0, 0, 512, 448, C.back)
	local p = L.panel
	rect(p[1], p[2], p[3], p[4], C.panel)
	rect(p[1], p[2], p[3], 2, C.buyable)
	-- title bar: weapon icon, name, level; right: Raritanium Shards and grid completion
	local tx = L.list_x
	if v.icon ~= nil and icon(tx, L.title_y - 4, 22, 22, v.icon, 0xFFFFFFFF) then tx += 26 end
	text(tx, L.title_y, v.title or "", 0.85, C.text)
	text(tx, L.title_y + 15, string.format("Level %d", v.level or 1), 0.6, C.owned)
	local bx = tx + 70
	rect(bx, L.title_y + 19, 90, 4, M.with_alpha(C.locked, 0xC0))
	rect(bx, L.title_y + 19, 90 * math.clamp(v.progress or 0, 0, 1), 4, C.owned)
	text(492, L.title_y, string.format("Shards %d", v.balance or 0), 0.75, C.q, "right")
	text(492, L.title_y + 15, string.format("Grid %d/%d", v.have or 0, v.all or 0), 0.6, C.dim, "right")
	rect(p[1] + 4, L.list_y - 6, p[3] - 8, 1, C.line)
	M.weapon_list(v)
	M.grid(v)
	M.info(v)
	if v.mouse ~= nil then M.pointer(v.mouse.x, v.mouse.y) end
end

function M.weapon_list(v)
	local L, C = M.L, M.COL
	local list = v.weapons or {}
	local first = M.page_start(v.wsel or 1)
	for k = 0, L.per_page - 1 do
		local w = list[first + k]
		if w == nil then break end
		local y = L.list_y + k * L.row_h
		local sel = first + k == v.wsel
		if sel then rect(L.list_x - 4, y - 2, L.list_w + 4, L.row_h - 2, C.sel_row) end
		local x = L.list_x
		if w.icon ~= nil and icon(x, y, 16, 16, w.icon, 0xFFFFFFFF) then x += 19 end
		text(x, y + 3, w.name, 0.55, sel and C.text or C.dim)
		text(L.list_x + L.list_w - 4, y + 3, "L" .. tostring(w.level or 1), 0.5, sel and C.owned or C.dim, "right")
	end
	local pages = math.max(1, (#list + L.per_page - 1) // L.per_page)
	if pages > 1 then
		local pg = (first - 1) // L.per_page + 1
		text(L.list_x, L.list_y + L.per_page * L.row_h + 2, string.format("Page %d/%d  L1 R1", pg, pages), 0.45, C.dim)
	end
end

function M.grid(v)
	local C = M.COL
	local cells = v.cells or {}
	M.fit(cells)
	local cur = cells[v.cursor or 0]
	if cur ~= nil then
		local x, y = M.cell_pos(cur.q, cur.r)
		M.hex(x, y, M.L.fill + 0.16, C.cursor)
	end
	for i, c in ipairs(cells) do
		local x, y = M.cell_pos(c.q, c.r)
		local st = (v.states or {})[i] or "locked"
		local fill, lc = cell_cols(st)
		M.hex(x, y, M.L.fill, fill)
		local lab = (v.labels or {})[i]
		if lab ~= nil and lab ~= "" then text(x, y - 4, lab, 0.5, lc, "center") end
	end
end

function M.info(v)
	local L, C = M.L, M.COL
	rect(L.info_x - 6, L.info_y - 4, 340, 1, C.line)
	local lines = (v.info and v.info.lines) or {}
	for k = 1, math.min(#lines, 4) do
		local ln = lines[k]
		text(L.info_x, L.info_y + (k - 1) * L.info_dy, ln[1], k == 1 and 0.7 or 0.6, ln[2] or C.text)
	end
	if v.msg ~= nil then text(492, L.info_y + 3 * L.info_dy, v.msg, 0.6, v.msg_col or C.text, "right") end
	text(492, 431, "Cross buy  Triangle back  L1 R1 weapon", 0.42, C.dim, "right")
end

-- The mod-drawn mouse pointer (icon "gadget.am_cursor" when listed, else a small arrow of rects).
function M.pointer(x, y)
	local sx = 1.167 / M.A -- square on screen
	if icon(x, y, 14 * sx, 14, "gadget.am_cursor", 0xFFFFFFFF) then return end
	for k = 0, 9 do
		local w = math.max(1, (10 - k) * 0.6) * sx
		rect(x, y + k, w + sx, 1, M.COL.shadow)
		rect(x, y + k, w, 1, M.COL.cursor)
	end
	rect(x + 2 * sx, y + 8, 2 * sx, 5, M.COL.cursor)
end

-- The in-game Raritanium Shard counter (top right, layer hud) at alpha a: the shard icon (images\coin.png) left of "SHARDS n  +g".
local SHARD_ICON = "mod.arsenal-mastery-2016.coin"
local SHARD_COL = 0x6FC8FFFF

function M.counter(balance, gain, a)
	if d == nil then return end
	M.update_view()
	local s = string.format("SHARDS %d", balance or 0)
	if gain ~= nil and gain > 0 then s = s .. string.format("  +%d", gain) end
	local size = 0.7
	pcall(d.text, 492, 64, s, { size = size, color = M.with_alpha(SHARD_COL, a), shadow = M.with_alpha(M.COL.shadow, a),
		align = "right", layer = "hud" })
	if icon_ok[SHARD_ICON] then
		local h = 14
		local w = h / M.A
		local tw = M.sharp_adv ~= nil and #s * M.char_w(true) * size
			or #s * 12.5 * size * (M.text_square and 1.167 / M.A or 1) -- a little wide: the icon never touches the S
		pcall(d.icon, 492 - tw - 5 - w, 62, w, h, SHARD_ICON, { tint = M.with_alpha(0xFFFFFFFF, a), layer = "hud" })
	end
end

-- The hint on the pause / vendor screen.
function M.hint(s)
	if d == nil then return end
	text(256, 418, s, 0.55, M.COL.q, "center", "menu")
end

return M
