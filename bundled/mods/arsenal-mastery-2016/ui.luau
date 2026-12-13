--!nonstrict
-- Arsenal Mastery 2016: the weapon grid screen (DESIGN 3). Opens on the pause menu or a vendor (omni.mode() "pause" / "vendor")
-- by the open_key setting (default KeyU), the pad's R3 or the host's Upgrade button on the pause Weapons page (field
-- rac2.pc.upgrade_request, polled every tick); it opens on the highlighted weapon (the request's slot, else rac2.pc.weapon_cursor,
-- else the weapon in hand). Closes by Triangle / Circle / Escape / Backspace / the open key / R3 / right click
-- and by itself when the mode leaves pause / vendor. While open: omni.capture_mouse(true), the pad report the game reads is neutral
-- (so the pause menu / vendor stays still), and after closing the buttons still held are masked until they are released.
-- Input: keys (arrows / WASD move, Enter / Space buy, Q / E and PageUp / PageDown weapon), the pad (d-pad / left stick move, Cross
-- buy, L1 / R1 weapon) and a mod-drawn mouse cursor (left click buy, wheel weapon). The pad path works alone (omni.on_pad).
-- Outside the screen: the Raritanium Shard counter for 2 s after a gain (setting gizmo_hud) and the hint on the pause / vendor screen.
local omni = omni
local draw = require("draw")
local grids = require("grids")
local levels = require("levels")
local game = require("game")
local W = require("r1_which") -- [b83] host fields rac1.pc.* / rac2.pc.*, r1_powers on R&C1
local okS, sound = pcall(require, "sound")
if not okS or type(sound) ~= "table" then sound = nil end

local M = {}
local api = nil
local econ, stats, powers = nil, nil, nil

local band, bor, bnot = bit32.band, bit32.bor, bit32.bnot
local P = draw.P
local pad_word, write_buttons, neutral = draw.pad_word, draw.write_buttons, draw.neutral
local repeat_dir, key_label, reason_text = draw.repeat_dir, draw.key_label, draw.reason_text

local DEDUPE = 3
local STICK_DEAD = 60
local POST_CLOSE = 3
local TOGGLE_GAP = 4   -- ticks after an open / close in which the other open path (key vs Upgrade request) is ignored
local VIEW_TTL = 10    -- the cached grid view is rebuilt at least this often (ticks)

local KEYS = {
	up = { "ArrowUp", "KeyW" }, down = { "ArrowDown", "KeyS" }, left = { "ArrowLeft", "KeyA" }, right = { "ArrowRight", "KeyD" },
	buy = { "Enter", "Space" }, prev = { "KeyQ", "PageUp" }, next = { "KeyE", "PageDown" }, close = { "Escape", "Backspace" },
}

local st = {
	open = false, mode = "unknown", tick = 0, tps = 50,
	weapons = {}, wsel = 1, slot = nil, cursor = 1, refresh_at = 0,
	mouse = { x = 290, y = 220, shown = false, wheel = 0 },
	queue = {}, last = {},
	pad_prev = 0, pad_dir = nil, pad_dir_t = 0, mask = 0, post_close = 0,
	key_dir = nil, key_dir_t = 0,
	msg = nil, msg_col = nil, msg_until = 0,
	gain_seen = nil, gain_amt = 0, gain_until = 0, gain_primed = false,
	grid_cache = {},
	opened_at = -100, closed_at = -100,
	req_last = nil,              -- last rac2.pc.upgrade_request value (nil = not read yet: the first read is the baseline)
	vc = nil, vc_key = nil, vc_at = -100,
}
local said = {}

-- The pack's PC fields (build 80 exes; an older exe has none and the screen works as before).
local has_req, has_cur = false, false

-- A sound of sound.luau (S), when that module loaded.
local function snd(name)
	if sound == nil then return end
	local f = sound[name]
	if type(f) == "function" then pcall(f) end
end

local function say_once(k, s)
	if said[k] then return end
	said[k] = true
	if api ~= nil then api.log(s) end
end

-- A guarded call into another module: nil when the module or the function is missing or raises.
local function call(mod, fn, ...)
	if mod == nil then return nil end
	local f = mod[fn]
	if type(f) ~= "function" then return nil end
	-- at most 4 results (the most any module function returns): no table per call
	local ok, a, b, c, d = pcall(f, ...)
	if not ok then
		say_once("err " .. fn, "ui: " .. fn .. " failed: " .. tostring(a))
		return nil
	end
	return a, b, c, d
end

local function setting(k, def)
	if api == nil or api.setting == nil then return def end
	local ok, v = pcall(api.setting, k)
	if ok and v ~= nil then return v end
	return def
end

local function open_allowed() return st.mode == "pause" or st.mode == "vendor" end

local function key_pressed(name)
	local ok, v = pcall(omni.pressed, name)
	return ok and v == true
end

local function key_held(name)
	local ok, v = pcall(omni.key, name)
	return ok and v == true
end

local function capture(on)
	local ok, err = pcall(omni.capture_mouse, on)
	if not ok then say_once("cap", "ui: capture_mouse unavailable (" .. tostring(err) .. ")") end
end

local function open_key() return tostring(setting("open_key", "KeyU")) end

local function has_field(name)
	if omni.has == nil then return false end
	local ok, v = pcall(omni.has, name)
	return ok and v == true
end

local function pc_field(name)
	local ok, v = pcall(function() return omni.fields[W.id].pc[name] end)
	if ok and type(v) == "number" then return v end
	return nil
end

-- The item slot under the pause Weapons page cursor (owned cell), or nil.
local function cursor_slot()
	-- [b83] R&C1 without rac1.pc.weapon_cursor: the Weapons page highlight (moby class -> item id)
	if not has_cur then
		if W.rac1 and game.highlight_slot ~= nil then return game.highlight_slot() end
		return nil
	end
	local v = pc_field("weapon_cursor")
	if v ~= nil and v >= 0 then return v end
	return nil
end

-- Weapons -----------------------------------------------------------------------------------------------------------------

local function owned_weapons()
	local list = call(econ, "weapons")
	if type(list) == "table" then return list end
	local out = {}
	for _, wp in ipairs(game.list) do
		local ok, xp, id, own = pcall(game.read, wp)
		if ok and own ~= nil and own ~= 0 then table.insert(out, wp) end
	end
	return out
end

-- Level, XP, form index of a weapon.
local function weapon_level(wp)
	local l, xp, fi = call(econ, "level", wp.slot)
	if l ~= nil then return l, xp, fi or 0 end
	local ok, x, id = pcall(game.read, wp)
	if not ok then return 1, 0, 0 end
	fi = game.form_index(wp, id) or 0
	return levels.level_of(wp, x, fi, game.challenge()), x or 0, fi
end

local function grid_of(wp)
	local g = call(econ, "grid", wp.slot)
	if type(g) == "table" and g.cells ~= nil then return g end
	local c = st.grid_cache[wp.slot]
	if c == nil then
		local ok, gg = pcall(grids.build, wp)
		if ok then c = gg end
		st.grid_cache[wp.slot] = c
	end
	return c
end

local function weapon_icon(wp)
	local n = wp.icon or ("weapon." .. tostring(wp.name)) -- [b83] R&C1 weapons name their icon (drone_device is a gadget icon)
	if draw.has_icon(n) then return n end
	return nil
end

local function refresh_weapons()
	st.weapons = owned_weapons()
	st.refresh_at = st.tick + 25
	local found = nil
	for k, wp in ipairs(st.weapons) do
		if wp.slot == st.slot then found = k end
	end
	if found == nil then
		st.wsel = math.clamp(st.wsel, 1, math.max(1, #st.weapons))
		local wp = st.weapons[st.wsel]
		st.slot = wp and wp.slot or nil
		st.cursor = 1
	else
		st.wsel = found
	end
end

local function select_weapon(k)
	local n = #st.weapons
	if n == 0 then return end
	k = (k - 1) % n + 1
	st.wsel = k
	local wp = st.weapons[k]
	if wp.slot ~= st.slot then
		st.slot = wp.slot
		st.cursor = 1
		if st.open then snd("switch") end
	end
end

-- Open / close --------------------------------------------------------------------------------------------------------------

-- slot: the item slot to show first (the Upgrade request's or the Weapons page cursor's); nil = the page cursor, else the held one.
local function do_open(how, slot)
	if st.open or not open_allowed() then return end
	refresh_weapons()
	local want = slot or cursor_slot() or game.held()
	local pick = nil
	for k, wp in ipairs(st.weapons) do
		if wp.slot == want then pick = k end
	end
	if pick == nil and want ~= game.held() then
		local held = game.held()
		for k, wp in ipairs(st.weapons) do
			if wp.slot == held then pick = k end
		end
	end
	if pick ~= nil then select_weapon(pick) end
	st.open = true
	st.opened_at = st.tick
	st.vc, st.vc_key = nil, nil
	st.queue, st.last = {}, {}
	st.pad_dir, st.pad_dir_t, st.key_dir, st.key_dir_t = nil, 0, nil, 0
	st.msg = nil
	st.mouse.x, st.mouse.y, st.mouse.shown, st.mouse.wheel = draw.L.cx, draw.L.cy, false, 0
	capture(true)
	snd("open")
	say_once("opened " .. how, "grid screen opened (" .. how .. ", slot " .. tostring(st.slot) .. ")")
end

local function close(why)
	if not st.open then return end
	st.open = false
	st.closed_at = st.tick
	st.vc, st.vc_key = nil, nil
	st.queue = {}
	capture(false)
	-- a player's close sounds; a close by mode / level change / no draw stays silent (the game plays its own)
	if why == "key" or why == "pad" or why == "mouse" then snd("close") end
	-- the buttons held now must not reach the pause menu / vendor once the screen is gone
	st.mask = bor(st.mask, st.pad_prev)
	st.post_close = POST_CLOSE
	say_once("closed " .. why, "grid screen closed (" .. why .. ")")
end

-- Actions -------------------------------------------------------------------------------------------------------------------

local function push(act, src, dx, dy) table.insert(st.queue, { act, src, dx or 0, dy or 0 }) end

local function message(s, col)
	st.msg, st.msg_col, st.msg_until = s, col, st.tick + math.floor(1.5 * st.tps)
end

local function cell_name(g, i, plist)
	local c = g.cells[i]
	if c == nil then return "" end
	if c.kind == "Q" then
		local p = plist[i]
		return (p and p.name) or "?"
	end
	return grids.NAMES[c.kind] or c.kind
end

local function powers_of(slot)
	local by_i, by_q = {}, {}
	local list = call(powers, "list", slot)
	if type(list) == "table" then
		for _, p in ipairs(list) do
			local i = p.i or p[1]
			local e = { name = p.name or p[2], desc = p.desc or p[3], ready = (p.ready or p[4]) == true, qslot = p.qslot }
			if type(i) == "number" then by_i[i] = e end
			if e.qslot ~= nil then by_q[e.qslot] = e end
		end
	end
	return by_i, by_q
end

local function buy()
	local wp = st.weapons[st.wsel]
	if wp == nil then return end
	local ok, why = call(econ, "buy", wp.slot, st.cursor)
	local g = grid_of(wp)
	st.vc_key = nil -- the grid changed (or a message shows): rebuild the view
	if ok then
		local plist = powers_of(wp.slot)
		message("Bought " .. draw.clean(g and cell_name(g, st.cursor, plist) or "cell"), draw.COL.good)
		call(stats, "refresh")
		snd("buy")
	elseif ok == nil and why == nil then
		message("Not available", draw.COL.bad)
		snd("refuse")
	else
		message(reason_text(why), draw.COL.bad)
		snd("refuse")
	end
end

local function move(dx, dy)
	local wp = st.weapons[st.wsel]
	if wp == nil then return end
	local g = grid_of(wp)
	if g == nil then return end
	local j = draw.nearest(g.cells, st.cursor, dx, dy)
	if j ~= nil then
		if j ~= st.cursor then snd("move") end
		st.cursor = j
		st.mouse.shown = false
	end
end

-- One action, unless the same one came from another source within DEDUPE ticks (the keyboard also feeds the pad).
local function fire(a)
	local act, src, dx, dy = a[1], a[2], a[3], a[4]
	local key = act == "move" and ("move" .. dx .. "," .. dy) or act
	local l = st.last[key]
	if l ~= nil and l.src ~= src and st.tick - l.t <= DEDUPE then return end
	st.last[key] = { t = st.tick, src = src }
	if act == "move" then move(dx, dy)
	elseif act == "buy" then buy()
	elseif act == "close" then close(src)
	elseif act == "prev" then select_weapon(st.wsel - 1)
	elseif act == "next" then select_weapon(st.wsel + 1)
	end
end

-- Pad -----------------------------------------------------------------------------------------------------------------------

local function pad_actions(now, edge, lx, ly)
	if band(edge, P.CROSS) ~= 0 then push("buy", "pad") end
	if band(edge, P.CIRCLE) ~= 0 or band(edge, P.TRIANGLE) ~= 0 or band(edge, P.R3) ~= 0 then push("close", "pad") end
	if band(edge, P.L1) ~= 0 then push("prev", "pad") end
	if band(edge, P.R1) ~= 0 then push("next", "pad") end
	local dx, dy = 0, 0
	if band(now, P.LEFT) ~= 0 or lx < 0x80 - STICK_DEAD then dx = -1 end
	if band(now, P.RIGHT) ~= 0 or lx > 0x80 + STICK_DEAD then dx = 1 end
	if band(now, P.UP) ~= 0 or ly < 0x80 - STICK_DEAD then dy = -1 end
	if band(now, P.DOWN) ~= 0 or ly > 0x80 + STICK_DEAD then dy = 1 end
	local go
	st.pad_dir, st.pad_dir_t, go = repeat_dir(dx, dy, st.pad_dir, st.pad_dir_t)
	if go then push("move", "pad", dx, dy) end
end

local function pad_step(rep)
	local n = buffer.len(rep)
	if n < 2 then return end
	local now = pad_word(rep)
	local edge = band(now, bnot(st.pad_prev))
	st.pad_prev = now
	local lx, ly = 0x80, 0x80
	if n >= 6 then lx, ly = buffer.readu8(rep, 4), buffer.readu8(rep, 5) end
	if st.open then
		pad_actions(now, edge, lx, ly)
		neutral(rep, n)
		return
	end
	if band(edge, P.R3) ~= 0 and open_allowed() then
		do_open("R3")
		if st.open then
			neutral(rep, n)
			return
		end
	end
	-- review m4: a player-chosen open key that is also a game key (G = Circle) must not reach the pause menu / vendor: the buttons
	-- pressed while it is held are masked until released (the default U has no game binding)
	if open_allowed() and edge ~= 0 and key_held(open_key()) then st.mask = bor(st.mask, edge) end
	if st.post_close > 0 then
		st.post_close -= 1
		st.mask = bor(st.mask, now)
	end
	if st.mask ~= 0 then
		st.mask = band(st.mask, now) -- a released button leaves the mask
		if st.mask ~= 0 then write_buttons(rep, band(now, bnot(st.mask))) end
	end
end

-- omni.on_pad hands (port, report); main may pass the report alone. The report is changed in place and returned.
local style = require("style")
function M.on_pad(a, b)
	if not style.grid() then return b or a end
	local rep = a
	if type(rep) ~= "buffer" then rep = b end
	if type(rep) ~= "buffer" then return nil end
	if type(a) == "number" and a ~= 0 then
		if st.open then neutral(rep, buffer.len(rep)) end
		return rep
	end
	local ok, err = pcall(pad_step, rep)
	if not ok then say_once("pad", "ui: pad step failed: " .. tostring(err)) end
	return rep
end

function M.is_open() return st.open end

-- Keyboard and mouse (the pack's input feed; nothing arrives on hosts without it) ---------------------------------------------

local function keys_any(list, fn)
	for _, k in ipairs(list) do
		if fn(k) then return true end
	end
	return false
end

local function keyboard()
	for _, act in ipairs({ "buy", "prev", "next", "close" }) do
		if keys_any(KEYS[act], key_pressed) then push(act, "key") end
	end
	local dx, dy = 0, 0
	if keys_any(KEYS.left, key_held) then dx = -1 end
	if keys_any(KEYS.right, key_held) then dx = 1 end
	if keys_any(KEYS.up, key_held) then dy = -1 end
	if keys_any(KEYS.down, key_held) then dy = 1 end
	local go
	st.key_dir, st.key_dir_t, go = repeat_dir(dx, dy, st.key_dir, st.key_dir_t)
	if go then push("move", "key", dx, dy) end
end

local function mouse_read()
	local ok, a1, a2, a3, a4 = pcall(omni.mouse)
	if not ok then return 0, 0, 0 end
	if type(a1) == "table" then
		a1, a2, a3, a4 = a1[1] or a1.dx, a1[2] or a1.dy, a1[3] or a1.wheel_x, a1[4] or a1.wheel_y
	end
	return tonumber(a1) or 0, tonumber(a2) or 0, tonumber(a4) or 0
end

local function mouse()
	local dx, dy, wy = mouse_read()
	local m = st.mouse
	local wp = st.weapons[st.wsel]
	local g = wp and grid_of(wp) or nil
	if dx ~= 0 or dy ~= 0 then
		local sp = tonumber(setting("cursor_speed", 0.55)) or 0.55
		m.x = math.clamp(m.x + dx * sp, 0, 511)
		m.y = math.clamp(m.y + dy * sp, 0, 447)
		m.shown = true
		if g ~= nil then
			local h = draw.hit(g.cells, m.x, m.y)
			if h ~= nil then
				if h ~= st.cursor then snd("move") end
				st.cursor = h
			end
		end
	end
	m.wheel += wy
	if m.wheel >= 0.5 then
		m.wheel = 0
		push("prev", "mouse")
	elseif m.wheel <= -0.5 then
		m.wheel = 0
		push("next", "mouse")
	end
	if key_pressed("MouseRight") then push("close", "mouse") end
	if key_pressed("MouseLeft") and m.shown then
		local h = g and draw.hit(g.cells, m.x, m.y) or nil
		if h ~= nil then
			st.cursor = h
			push("buy", "mouse")
		else
			if draw.skin ~= nil then
				local k = draw.skin.strip_hit(m.x, m.y, #st.weapons, st.wsel)
				if k ~= nil then select_weapon(k) end
			else
				local first = draw.page_start(st.wsel)
				local row = draw.list_row(m.x, m.y, #st.weapons - first + 1)
				if row ~= nil then select_weapon(first + row - 1) end
			end
		end
	end
end

-- The view ------------------------------------------------------------------------------------------------------------------

local function cell_states(wp, g, owned, plist, pq)
	local states, labels = {}, {}
	for i, c in ipairs(g.cells) do
		local s
		if c.kind == "START" then
			s = "start"
		elseif owned[i] then
			s = "owned"
		else
			local ok, why = call(econ, "can_buy", wp.slot, i)
			local short = type(why) == "string" and string.sub(why, 1, 6) == "shards"
			if c.kind == "Q" then
				local p = plist[i] or pq[c.qslot]
				if p == nil or not p.ready then s = "soon" elseif ok then s = "q" else s = "qdim" end
			elseif ok then
				s = "buyable"
			elseif short then
				s = "short"
			else
				s = "locked"
			end
		end
		states[i] = s
		labels[i] = c.kind == "Q" and "?" or (grids.SHORT[c.kind] or "")
	end
	return states, labels
end

local function info_lines(wp, g, owned, plist, pq, states, lvl, xp, fi)
	local C = draw.COL
	local i = st.cursor
	local c = g.cells[i]
	local lines = {}
	if c == nil then return lines end
	if c.kind == "START" then
		table.insert(lines, { draw.clean(game.form_name(wp, fi)) .. "  Level " .. tostring(lvl), C.owned })
		local _, nxt = levels.progress(wp, xp, lvl, game.challenge())
		if nxt ~= nil then
			table.insert(lines, { string.format("XP %d / %d", math.floor(xp or 0), nxt), C.text })
		else
			table.insert(lines, { string.format("XP %d  top level", math.floor(xp or 0)), C.text })
		end
		table.insert(lines, { "Buy cells next to the ones you own", C.dim })
		return lines
	end
	local name = cell_name(g, i, plist)
	if c.kind ~= "Q" and c.omega then name = name .. "  Omega" end
	local col = (states[i] == "owned" and C.owned) or (c.kind == "Q" and C.q) or C.buyable
	table.insert(lines, { draw.clean(name), col })
	if c.kind == "Q" then
		local p = plist[i] or pq[c.qslot]
		if p ~= nil and p.ready then
			table.insert(lines, { draw.clean(p.desc or ""), C.text })
		else
			table.insert(lines, { "Needs RAC-RS 2 build 80 or newer", C.soon })
		end
	else
		local kind, before, after = call(stats, "preview", wp.slot, i)
		if type(before) == "number" and type(after) == "number" then
			local kn = grids.NAMES[kind] or tostring(kind)
			table.insert(lines, { draw.clean(string.format("%s x%.2f  ->  x%.2f", kn, before, after)), C.text })
		end
	end
	if owned[i] then
		table.insert(lines, { "Owned", C.owned })
	else
		local price = call(econ, "price", wp.slot, i)
		local ok, why = call(econ, "can_buy", wp.slot, i)
		local s = type(price) == "number" and string.format("Price %d Shard%s", math.floor(price), math.floor(price) == 1 and "" or "s") or "Price ?"
		if not ok then s = s .. "    " .. reason_text(why) end
		table.insert(lines, { s, ok and C.good or C.dim })
	end
	return lines
end

-- The art screen's side panel, stat bars and XP line (skin.luau reads them; the plain screen ignores them).
local BAR_KINDS = { "DAM", "AMM", "RAT", "VEL", "ARE", "DUR", "GIZ", "XPB" }
local KIND_TEXT = {
	DAM = "Every hit of this weapon does more damage.", AMM = "The weapon holds more ammo.", RAT = "The weapon fires faster.",
	VEL = "Shots fly faster.", ARE = "Explosions hit harder.", DUR = "Effects last longer.",
	GIZ = "Enemies killed with this weapon drop more Raritanium Shards.", XPB = "This weapon earns more XP.",
}

local function art_extras(v, wp, g, owned, plist, pq, lvl, xp)
	local C = draw.COL
	v.tick = st.tick
	local okp, _, nxt = pcall(levels.progress, wp, xp, lvl, game.challenge())
	if okp and type(nxt) == "number" then
		v.xp_text = string.format("XP %d / %d", math.floor(xp or 0), nxt)
	else
		v.xp_text = string.format("XP %d  TOP LEVEL", math.floor(xp or 0))
	end
	-- stat bars: the kinds this grid has (at most 6), filled by the share of their cells owned
	local total, have = {}, {}
	for i, c in ipairs(g.cells) do
		if c.kind ~= "START" and c.kind ~= "Q" then
			total[c.kind] = (total[c.kind] or 0) + 1
			if owned[i] then have[c.kind] = (have[c.kind] or 0) + 1 end
		end
	end
	v.bars = {}
	for _, k in ipairs(BAR_KINDS) do
		if (total[k] or 0) > 0 and #v.bars < 6 then
			local f = tonumber(call(stats, "factor", wp.slot, k)) or 1
			table.insert(v.bars, { label = string.upper(grids.NAMES[k] or k), value = string.format("x%.2f", f),
				frac = (have[k] or 0) / total[k] })
		end
	end
	-- side panel: the selected cell
	local i = st.cursor
	local c = g.cells[i]
	local s = {}
	v.side = s
	if c == nil then return end
	local state = (v.states or {})[i]
	if c.kind == "START" then
		s.title = draw.clean(v.title or "")
		s.title_col = C.owned
		s.tag = "LEVEL " .. tostring(lvl)
		s.desc = "Buy the cells next to the ones you own. Higher weapon levels open the outer rings."
		return
	end
	if c.kind == "Q" then
		local p = plist[i] or pq[c.qslot]
		s.title = (p and p.name) or "?"
		s.title_col = 0xD77CFFFF
		s.tag = "NEW BEHAVIOUR"
		s.desc = (p ~= nil and p.ready) and (p.desc or "") or "Needs RAC-RS 2 build 80 or newer."
	else
		s.title = grids.NAMES[c.kind] or c.kind
		s.title_col = (state == "owned" and C.owned) or (state == "locked" and C.dim) or C.buyable
		s.tag = c.omega and "OMEGA CELL" or nil
		s.desc = KIND_TEXT[c.kind]
		local kind, before, after = call(stats, "preview", wp.slot, i)
		if type(before) == "number" and type(after) == "number" then
			s.effect = string.format("x%.2f  >  x%.2f", before, after)
		end
	end
	if owned[i] then
		s.owned = true
	else
		local price = call(econ, "price", wp.slot, i)
		local ok, why = call(econ, "can_buy", wp.slot, i)
		s.price = type(price) == "number" and math.floor(price) or nil
		s.can = ok == true
		if not ok then s.reason = reason_text(why) end
	end
end

local function build_view()
	local v = { balance = math.floor(tonumber(call(econ, "balance")) or 0), weapons = {}, wsel = st.wsel }
	for _, w in ipairs(st.weapons) do
		local l, _, wfi = weapon_level(w)
		table.insert(v.weapons, { name = draw.clean(game.form_name(w, wfi)), level = l, icon = weapon_icon(w) })
	end
	local wp = st.weapons[st.wsel]
	if wp == nil then
		v.title = "No weapons yet"
		v.info = { lines = { { "Buy or find a weapon first", draw.COL.dim } } }
		return v
	end
	local g = grid_of(wp)
	local lvl, xp, fi = weapon_level(wp)
	v.title = draw.clean(game.form_name(wp, fi))
	v.level = lvl
	v.icon = weapon_icon(wp)
	local okp, prog = pcall(levels.progress, wp, xp, lvl, game.challenge())
	v.progress = okp and prog or 0
	if g == nil then
		v.info = { lines = { { "No grid for this weapon", draw.COL.bad } } }
		return v
	end
	local owned = call(econ, "owned", wp.slot)
	if type(owned) == "string" then owned = grids.decode(g, owned) end
	if type(owned) ~= "table" then owned = { [1] = true } end
	local plist, pq = powers_of(wp.slot)
	st.cursor = math.clamp(st.cursor, 1, #g.cells)
	v.cells, v.cursor = g.cells, st.cursor
	v.states, v.labels = cell_states(wp, g, owned, plist, pq)
	local okc, have, all = pcall(grids.completion, g, owned, levels.cap(game.challenge()), function(qs)
		local p = pq[qs]
		return p ~= nil and p.ready
	end)
	if okc then v.have, v.all = have, all end
	v.info = { lines = info_lines(wp, g, owned, plist, pq, v.states, lvl, xp, fi) }
	if draw.skin ~= nil then art_extras(v, wp, g, owned, plist, pq, lvl, xp) end
	return v
end

-- Review m3: the view (37 can_buy calls, info lines, stat bars, strip names) is rebuilt only when the weapon, cursor, Shard balance,
-- owned cells or weapon list change, and at least every VIEW_TTL ticks (levels / XP); the mouse pointer, the message and the
-- animation tick are set on the cached view every tick.
local view_mouse = { x = 0, y = 0 }

local function view()
	local wp = st.weapons[st.wsel]
	local bal = call(econ, "balance")
	local own = wp ~= nil and call(econ, "owned", wp.slot) or nil
	local key = tostring(st.wsel) .. "|" .. tostring(wp and wp.slot) .. "|" .. tostring(st.cursor) .. "|" .. tostring(bal) .. "|"
		.. (type(own) == "string" and own or "t") .. "|" .. tostring(#st.weapons)
	if st.vc == nil or key ~= st.vc_key or st.tick - st.vc_at >= VIEW_TTL then
		st.vc, st.vc_key, st.vc_at = build_view(), key, st.tick
	end
	local v = st.vc
	v.tick = st.tick
	if st.mouse.shown then
		view_mouse.x, view_mouse.y = st.mouse.x, st.mouse.y
		v.mouse = view_mouse
	else
		v.mouse = nil
	end
	local msg_on = st.msg ~= nil and st.tick < st.msg_until
	if msg_on then v.msg, v.msg_col = st.msg, st.msg_col else v.msg, v.msg_col = nil, nil end
	if type(v.side) == "table" then
		if msg_on then v.side.msg, v.side.msg_col = st.msg, st.msg_col else v.side.msg, v.side.msg_col = nil, nil end
	end
	return v
end

-- Outside the screen: the Shard counter after a gain, the hint on pause / vendor ----------------------------------------------

local function gizmo_counter()
	local amt, gt = call(econ, "last_gain")
	if gt ~= nil and gt ~= st.gain_seen then
		st.gain_seen = gt
		if st.gain_primed and type(amt) == "number" and amt > 0 then
			st.gain_amt = math.floor(amt)
			st.gain_until = st.tick + 2 * st.tps
		end
	end
	st.gain_primed = true
	if st.tick >= st.gain_until or st.mode ~= "gameplay" or setting("gizmo_hud", true) == false then return end
	local left = st.gain_until - st.tick
	local fade = 0.25 * st.tps
	local a = left < fade and 255 * left / fade or 255
	draw.counter(math.floor(tonumber(call(econ, "balance")) or 0), st.gain_amt, a)
end

-- Module entries ------------------------------------------------------------------------------------------------------------

local function set_mode(m)
	if type(m) ~= "string" then return end
	st.mode = m
	if st.open and not open_allowed() then close("mode " .. m) end
end

function M.setup(a)
	api = a
	local function req(n)
		local ok, m = pcall(require, n)
		if ok and type(m) == "table" then return m end
		api.log("ui: module " .. n .. " unavailable (" .. tostring(m) .. ")")
		return nil
	end
	econ, stats, powers = req("economy"), req("stats"), req(W.mod("powers"))
	st.tps = game.tps or 50
	if not draw.setup() then api.log("ui: this host cannot draw, the grid screen is off") end
	if draw.skin ~= nil then
		api.log("ui: art screen (mod images)")
	else
		api.log("ui: plain screen (images missing: " .. tostring(draw.skin_missing) .. ")")
	end
	api.log(draw.uses_hex_icon() and "ui: hex icon gadget.am_hex" or "ui: no hex icon, hexes from rect strips")
	has_req, has_cur = has_field(W.pc .. ".upgrade_request"), has_field(W.pc .. ".weapon_cursor")
	api.log(has_req and ("ui: Upgrade button (" .. W.pc .. ".upgrade_request)") or "ui: no Upgrade button field on this exe (open key / R3 only)")
	api.log(sound == nil and "ui: no sound module"
		or (sound.hooked and ("ui: menu sounds (hook point " .. W.id .. ".omni.ui.menu_sound taken)") or "ui: menu sounds NOT available (no hook point)"))
	local okm, m = pcall(omni.mode)
	if okm then set_mode(m) end
end

function M.on_event(name, a)
	if name == "mode" then
		set_mode(a)
	elseif name == "level_unloading" or name == "level_loaded" then
		close(name)
		st.grid_cache = {}
	end
end

function M.on_frame(t)
	if not style.grid() then
		if st.open then close("progression changed") end
		return
	end
	st.tick = type(t) == "number" and t or st.tick + 1
	local okm, m = pcall(omni.mode)
	if okm and m ~= st.mode then set_mode(m) end
	if not draw.can_draw() then
		if st.open then close("no draw") end
		return
	end
	-- the host's Upgrade button (pause Weapons page): a new press counter opens on its slot; the first read is the baseline. Reading
	-- the field every tick is also what tells the host to show the button.
	local req_slot = nil
	if has_req then
		local v = pc_field("upgrade_request")
		if v ~= nil then
			if st.req_last ~= nil and v ~= st.req_last and v ~= 0 then req_slot = band(v, 0xff) end
			st.req_last = v
		end
	end
	if req_slot ~= nil and not st.open and st.tick - st.closed_at > TOGGLE_GAP then
		do_open("Upgrade button", req_slot)
	elseif key_pressed(open_key()) then
		-- the open key can also press the host's button (U): the two paths of one press must not open and close again
		if st.open then
			if st.tick - st.opened_at > TOGGLE_GAP then push("close", "key") end
		elseif st.tick - st.closed_at > TOGGLE_GAP then
			do_open(open_key())
		end
	end
	if not st.open then
		st.queue = {}
		gizmo_counter()
		-- the hint, unless the pause Weapons page shows the host's Upgrade button (the cursor is on an owned weapon)
		if open_allowed() and not (has_req and cursor_slot() ~= nil) then
			draw.hint(key_label(open_key()) .. " / R3: upgrade grid")
		end
		return
	end
	if st.tick >= st.refresh_at then refresh_weapons() end
	keyboard()
	mouse()
	local q = st.queue
	st.queue = {}
	for _, a in ipairs(q) do
		if not st.open then break end
		fire(a)
	end
	if st.open then draw.screen(view()) end
end

return M
