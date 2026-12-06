--!nonstrict
-- Arsenal Mastery 2016 (build 81, package P4): the Sheepinator's three "?" powers (slot 0x10).
--   a Flock          each sheep the Sheepinator makes turns its nearest enemy neighbour (8 m) into a sheep too.
--   b Golden Fleece  each sheep the Sheepinator makes pays 100 bolts and 1 Raritanium Shard.
--   c Stampede       each sheep the Sheepinator makes turns every enemy within 15 m into a sheep (at most 8 per sheep).
-- Interface (powers.luau): S.setup(api, owned_on) -> ready ({ ["16a"] = true, ... }), S.on_frame(t), S.stats.
--
-- HOW (rac2\omni_bind\rac2.json "about", b81\handoff_P.md, POWERS81.md):
--   rac2.omni.weapon.sheepinator.morph u32(victim): spawns a sheep (class 0xe7d) at the victim and deletes the victim; returns the
--   sheep moby or 0. Its only caller is the held updater of class 0xa5d (Sheepinator, Mega Sheepinator) [C level 0]. The Black
--   Sheepinator forms (class 0xead) never call it [C], so a poll looks for NEW 0xe7d sheep near Ratchet while slot 0x10 is held and
--   counts them as the weapon's sheep too [I: whether the Black forms make 0xe7d sheep].
--   The morph hook sees EVERY call (the beam; powers_fx's Lamb Chop and this file's chain sheep through omni.fn, which runs the whole
--   chain): their sheep are remembered, so the poll never counts a sheep twice. Only the weapon's own sheep start a power: chain sheep
--   of these powers (`extra`) and powers_fx's sheep (fx.busy()) start nothing, so there are no cascades.
--   Chain sheep are made between fields through omni.fn (at most PER_TICK per tick), each target checked again right before.
local omni = omni
local game = require("game")

local M = {}

local SLOT = 0x10
local H_MORPH = "rac2.omni.weapon.sheepinator.morph"
local SHEEP_CLASS = 0xe7d
local O_POS, O_STATE, O_FLAGS, O_BLOCK, O_B1, O_KILLID, O_CLASS = 0x10, 0x20, 0x34, 0x68, 0xb1, 0xb2, 0xaa
local R_HEALTH, R_MAX = 0x00, 0x04
local LO, HI = 0x100000, 0x2000000

local FLOCK_R, FLOCK_N = 8.0, 1
local STAMPEDE_R, STAMPEDE_N = 15.0, 8
local MAX_HP = 40         -- never morph an enemy whose full health is above this (bosses), as powers_fx's sheep kind
local FLEECE_BOLTS, FLEECE_GIZMOS = 100, 1
local POLL_TICKS = 6      -- the new-sheep poll while the Sheepinator is held
local POLL_R, POLL_MAX = 40.0, 32
local PER_TICK = 2        -- chain morphs per tick
local MAX_QUEUE, MAX_EVENTS, MAX_KNOWN, MAX_POP = 16, 8, 64, 12
local LOG_MAX = 6

local api, owned_on = nil, nil
local rd = nil
local hooked, fn_morph = false, nil
local extra = false       -- true while this file calls morph itself
local known = {}          -- [sheep moby] = tick last seen (sheep made through morph or seen by the poll)
local known_n = 0
local seeded = false      -- the poll has taken the sheep that were there when the Sheepinator was drawn
local events = {}         -- weapon sheep to act on: { x, y, z, src }
local queue = {}          -- chain morph targets: { m, cls }
local pops = {}
local tick, level_seen = 0, nil
local logs = 0
local d = nil

M.stats = { morph = 0, beam = 0, poll = 0, flock = 0, stampede = 0, fleece = 0, skipped = 0 }

local function log(s)
	if api == nil or logs >= LOG_MAX * 4 then return end
	logs += 1
	pcall(api.log, "sheep: " .. s)
end

local function has(id)
	local ok, r = pcall(function() return omni.has ~= nil and omni.has(id) == true end)
	return ok and r == true
end

local function ptr(a) return type(a) == "number" and a >= LO and a < HI end
local function pos(m) return rd("f32", m + O_POS), rd("f32", m + O_POS + 4), rd("f32", m + O_POS + 8) end
local function alive(m) local s = rd("u8", m + O_STATE); return s ~= nil and s < 0xfd end
local function own(q) return owned_on ~= nil and owned_on(SLOT, q) == true end

local function hero()
	local ok, h = pcall(function() return omni.fields.rac2.hero.moby end)
	if ok and ptr(h) then return h end
	return nil
end

-- An enemy that may be turned into a sheep: alive, a damage record with health left, a kill reward, not a boss, not a sheep.
local function enemy(m, me)
	if not ptr(m) or m == me or not alive(m) then return nil end
	local cls = rd("i16", m + O_CLASS)
	if type(cls) ~= "number" or cls == SHEEP_CLASS then return nil end
	local kid, b1 = rd("i16", m + O_KILLID), rd("u8", m + O_B1)
	if type(kid) ~= "number" or kid < 0 or type(b1) ~= "number" or (b1 // 0x80) % 2 == 1 then return nil end
	local fl = rd("u16", m + O_FLAGS)
	if fl == nil or (fl // 0x20) % 2 == 0 then return nil end
	local blk = rd("u32", m + O_BLOCK)
	if not ptr(blk) then return nil end
	local rec = rd("u32", blk)
	if not ptr(rec) then return nil end
	local h, mx = rd("f32", rec + R_HEALTH), rd("i16", rec + R_MAX)
	if type(h) ~= "number" or h <= 0 or type(mx) ~= "number" or mx > MAX_HP then return nil end
	return cls
end

local function popup(x, y, z, text, col)
	if #pops >= MAX_POP then table.remove(pops, 1) end
	table.insert(pops, { x = x, y = y, z = z + 1.2, s = text, c = col, t = tick })
end

local function remember(m)
	if not ptr(m) then return end
	if known[m] == nil then
		if known_n >= MAX_KNOWN then return end
		known_n += 1
	end
	known[m] = tick
end

-- The morph hook --------------------------------------------------------------------------------------------------------------
local function busy_fx()
	local ok, fx = pcall(require, "powers_fx")
	if ok and type(fx) == "table" and type(fx.busy) == "function" then
		local okb, b = pcall(fx.busy)
		return okb and b == true
	end
	return false
end

local function morph_hook(original, victim)
	if extra or not ptr(victim) then
		local r = original(victim)
		if extra then pcall(remember, r) end
		return r
	end
	local okp, x, y, z = pcall(pos, victim)
	local r = original(victim)
	pcall(function()
		M.stats.morph += 1
		remember(r)
		if busy_fx() then return end -- powers_fx's Lamb Chop: the Walloper's sheep, not the Sheepinator's
		if not (own("a") or own("b") or own("c")) then return end
		if okp and type(x) == "number" and #events < MAX_EVENTS then
			table.insert(events, { x = x, y = y, z = z, src = "beam" })
			M.stats.beam += 1
		end
	end)
	return r
end

-- Acting on one weapon sheep ----------------------------------------------------------------------------------------------------
local function targets(x, y, z, r, n)
	local ok, list = pcall(omni.mobys, { near = { x = x, y = y, z = z }, radius = r, max = 48 })
	if not ok or type(list) ~= "table" then return {} end
	local me = hero()
	local cand = {}
	for _, m in ipairs(list) do
		local cls = enemy(m, me)
		if cls ~= nil then
			local mx, my, mz = pos(m)
			if type(mx) == "number" then
				table.insert(cand, { m = m, cls = cls, d = (mx - x) ^ 2 + (my - y) ^ 2 + (mz - z) ^ 2 })
			end
		end
	end
	table.sort(cand, function(a, b) return a.d < b.d end)
	local out = {}
	for i = 1, math.min(n, #cand) do table.insert(out, cand[i]) end
	return out
end

local function fleece(e)
	local okb, b = pcall(function() return omni.fields.bolts end)
	if okb and type(b) == "number" then
		pcall(function() omni.fields.bolts = b + FLEECE_BOLTS end)
	end
	local gz = 0
	local oke, eco = pcall(require, "economy")
	if oke and type(eco) == "table" and type(eco.add_gizmos) == "function" then
		local okg, got = pcall(eco.add_gizmos, FLEECE_GIZMOS, "Golden Fleece")
		if okg and type(got) == "number" then gz = got end
	end
	M.stats.fleece += 1
	popup(e.x, e.y, e.z, string.format("+%d BOLTS", FLEECE_BOLTS), 0xFFD24AFF)
	if gz > 0 then popup(e.x, e.y, e.z - 0.5, string.format("+%d SHARD%s", gz, gz == 1 and "" or "S"), 0x6FC8FFFF) end
	if M.stats.fleece <= LOG_MAX then
		log(string.format("Golden Fleece (%s) at %.1f %.1f %.1f: bolts %s -> +%d, +%d Shard", e.src, e.x, e.y, e.z, tostring(b),
			FLEECE_BOLTS, gz))
	end
end

local function act(e)
	if own("b") then fleece(e) end
	local r, n, what = 0, 0, nil
	if own("c") then
		r, n, what = STAMPEDE_R, STAMPEDE_N, "stampede"
	elseif own("a") then
		r, n, what = FLOCK_R, FLOCK_N, "flock"
	end
	if what == nil or not hooked then return end
	local list = targets(e.x, e.y, e.z, r, n)
	for _, t in ipairs(list) do
		if #queue >= MAX_QUEUE then break end
		table.insert(queue, { m = t.m, cls = t.cls, what = what })
	end
	if #list > 0 and logs < LOG_MAX then
		log(string.format("%s (%s) at %.1f %.1f %.1f: %d target(s)", what, e.src, e.x, e.y, e.z, #list))
	end
end

-- omni.fn of the hook point (whole chain), looked up at the first call (game functions only while the game runs).
local function morph_fn()
	if fn_morph == nil then
		fn_morph = false
		if hooked then
			pcall(function()
				local f = omni.fn(H_MORPH)
				if type(f) == "function" then fn_morph = f end
			end)
		end
	end
	return fn_morph
end

local function morph_next()
	local q = table.remove(queue, 1)
	local f = morph_fn()
	if not f then
		queue = {}
		return
	end
	local cls = enemy(q.m, hero())
	if cls ~= q.cls then
		M.stats.skipped += 1
		return
	end
	local x, y, z = pos(q.m)
	extra = true
	local ok, sheep = pcall(f, q.m)
	extra = false
	if ok and ptr(sheep) then
		M.stats[q.what] += 1
		remember(sheep)
		popup(x, y, z, "BAAA", 0xFFFFFFFF)
	elseif not ok and logs < LOG_MAX then
		log("chain morph failed (" .. string.sub(tostring(sheep), 1, 100) .. ")")
	end
end

-- The poll: new sheep near Ratchet while the Sheepinator is held (the Black forms) -------------------------------------------------
local function poll()
	local me = hero()
	if me == nil then return end
	local hx, hy, hz = pos(me)
	if type(hx) ~= "number" then return end
	local ok, list = pcall(omni.mobys, { class = { SHEEP_CLASS }, near = { x = hx, y = hy, z = hz }, radius = POLL_R, max = POLL_MAX })
	if not ok or type(list) ~= "table" then return end
	local now = {}
	for _, m in ipairs(list) do
		now[m] = true
		if known[m] == nil then
			if seeded and #events < MAX_EVENTS then
				local x, y, z = pos(m)
				if type(x) == "number" then
					table.insert(events, { x = x, y = y, z = z, src = "poll" })
					M.stats.poll += 1
				end
			end
			remember(m)
		else
			known[m] = tick
		end
	end
	seeded = true
	-- forget sheep that are gone (dead or the slot reused); sheep only out of the radius stay known
	for m in pairs(known) do
		if not now[m] and (not alive(m) or rd("i16", m + O_CLASS) ~= SHEEP_CLASS) then
			known[m] = nil
			known_n -= 1
		end
	end
end

-- Drawing ---------------------------------------------------------------------------------------------------------------------------
local function alpha(c, a) a = math.floor(math.clamp(a, 0, 1) * 255); return c - (c % 256) + math.floor((c % 256) * a / 255) end

local function draw()
	if d == nil or #pops == 0 then return end
	local tps = game.tps or 50
	local keep = {}
	for _, p in ipairs(pops) do
		local age = (tick - p.t) / tps
		if age < 0.9 then
			table.insert(keep, p)
			local ok, sx, sy, front = pcall(d.world_to_screen, p.x, p.y, p.z)
			if ok and type(sx) == "number" and type(sy) == "number" and front ~= false then
				pcall(d.text, sx, sy - 30 * age, p.s, { size = 0.8, color = alpha(p.c, 1.25 - age * 1.25), shadow = alpha(0x000000FF, 1 - age),
					align = "center", layer = "hud" })
			end
		end
	end
	pops = keep
end

local function clear()
	known, known_n, seeded, events, queue, pops = {}, 0, false, {}, {}, {}
end

function M.on_frame(_t)
	if api == nil then return end
	tick += 1
	local lvl = game.level()
	if lvl ~= level_seen then
		level_seen = lvl
		clear()
		return
	end
	if not (own("a") or own("b") or own("c")) then
		if #pops > 0 then pcall(draw) end
		return
	end
	if tick % POLL_TICKS == 0 then
		if game.held() == SLOT then
			pcall(poll)
		else
			seeded = false
		end
	end
	if #events > 0 then
		local list = events
		events = {}
		for _, e in ipairs(list) do pcall(act, e) end
	end
	for _ = 1, PER_TICK do
		if #queue == 0 then break end
		pcall(morph_next)
	end
	pcall(draw)
end

-- Setup (powers.setup, main chunk) ----------------------------------------------------------------------------------------------
function M.setup(a, on)
	api, owned_on = a, on
	rd = omni.read
	local okd, dd = pcall(function() return omni.draw end)
	if okd and type(dd) == "table" and type(dd.world_to_screen) == "function" and type(dd.text) == "function" then d = dd end
	local ready = {}
	if has(H_MORPH) and type(omni.hook) == "function" then
		local ok, err = pcall(omni.hook, H_MORPH, morph_hook)
		if ok then
			hooked = true
		else
			log("hook " .. H_MORPH .. " failed (" .. string.sub(tostring(err), 1, 80) .. ")")
		end
	end
	local mobys = type(omni.mobys) == "function" and (not omni.has or has("omni.mobys"))
	if hooked and type(omni.fn) == "function" and mobys then
		ready[tostring(SLOT) .. "a"] = true
		ready[tostring(SLOT) .. "c"] = true
	end
	if hooked or mobys then ready[tostring(SLOT) .. "b"] = true end
	log(string.format("setup: morph hook %s, omni.fn %s, mobys %s", tostring(hooked), tostring(type(omni.fn) == "function"),
		tostring(mobys)))
	return ready
end

return M
