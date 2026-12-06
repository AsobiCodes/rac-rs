--!nonstrict
-- Arsenal Mastery 2016 (build 81, package P4): the Decoy Glove's three "?" powers (slot 0x11). All three work on the base decoy
-- (it deals no damage) and on the Mega Decoy.
--   a Hologram Heal  while a decoy of yours stands, Ratchet regains 1 nanotech every 4 seconds.
--   b Booby Trap     when your decoy is destroyed or runs out, it explodes (retail's Gravity Bomb blast at its spot).
--   c Decoy Bounty   every enemy that dies within 10 m of your decoy gives 2 Raritanium Shards.
-- Interface (powers.luau): D.setup(api, owned_on) -> ready ({ ["17a"] = true, ... }), D.on_frame(t), D.stats, D.TEXT.
--
-- HOW: the held updater of class 0x232 (both Decoy Glove items) spawns the decoy as class 0xcb (0x39bb90 -> spawn 0x311fb0 a0=0xcb,
-- level 0 [C]; the Mega Decoy's class [I] = the same, one held class). A poll (omni.mobys class 0xcb near Ratchet) tracks the decoys
-- while the glove is held and while a decoy stands; a tracked decoy that is no longer alive (state >= 0xfd or its slot reused) has
-- ended. The blast: rac2.omni.weapon.gravity_bomb.blast u32(pos, normal) through omni.fn (retail keeps ONE blast: a new one ends the
-- old, so at most one per BLAST_GAP ticks); the vec4s go in omni.with_stack memory. The kill bonus: rac2.omni.enemy.kill (once per
-- enemy death; no reward when s16 victim +0xb2 < 0 or victim +0xb1 & 0x80, as retail) with the victim's position read before original.
local omni = omni
local game = require("game")

local M = {}

local SLOT = 0x11
M.DECOY_CLASS = 0xcb
local H_BLAST = "rac2.omni.weapon.gravity_bomb.blast"
local H_KILL = "rac2.omni.enemy.kill"
local O_POS, O_STATE, O_B1, O_KILLID, O_CLASS = 0x10, 0x20, 0xb1, 0xb2, 0xaa
local LO, HI = 0x100000, 0x2000000

local HEAL_SECS, HEAL_HP = 4.0, 1
local BOUNTY_R, BOUNTY_GIZMOS = 10.0, 2
local POLL_TICKS = 5
local POLL_R, MAX_DECOYS = 80.0, 4
local HELD_GRACE = 100    -- ticks after the glove was last held that the poll still runs (a decoy thrown just before a switch)
local BLAST_GAP = 20      -- retail's blast lasts 17 steps
local MAX_BLASTS, MAX_POP = 2, 12
local LOG_MAX = 6

-- Player texts by tostring(slot) .. qslot: powers.luau shows them for the powers this file reports ready (X.TEXT).
M.TEXT = {
	["17a"] = { name = "Hologram Heal", desc = "While your decoy stands, Ratchet regains 1 nanotech every 4 seconds." },
	["17b"] = { name = "Booby Trap", desc = "When your decoy is destroyed or runs out, it explodes and hurts enemies around it." },
	["17c"] = { name = "Decoy Bounty", desc = "Every enemy that dies near your decoy gives 2 Raritanium Shards." },
}

local api, owned_on = nil, nil
local rd, wr = nil, nil
local hooked_blast, hooked_kill = false, false
local fn_blast = nil
local extra = false       -- true while this file calls the blast itself
local decoys = {}         -- [moby] = { x, y, z, t0 }
local decoy_n = 0
local blasts = {}         -- { x, y, z }
local last_blast = -1000
local held_tick = -1000
local heal_at = nil
local pops = {}
local tick, level_seen = 0, nil
local logs = 0
local d = nil

M.stats = { seen = 0, ended = 0, heal = 0, blast = 0, bounty = 0, skipped = 0 }

local function log(s)
	if api == nil or logs >= LOG_MAX * 4 then return end
	logs += 1
	pcall(api.log, "decoy: " .. s)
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

local function popup(x, y, z, text, col)
	if #pops >= MAX_POP then table.remove(pops, 1) end
	table.insert(pops, { x = x, y = y, z = z + 1.2, s = text, c = col, t = tick })
end

-- The decoys ------------------------------------------------------------------------------------------------------------------
local function ended(m, q)
	decoys[m] = nil
	decoy_n -= 1
	M.stats.ended += 1
	if own("b") and #blasts < MAX_BLASTS then table.insert(blasts, { x = q.x, y = q.y, z = q.z }) end
	if M.stats.ended <= LOG_MAX then
		log(string.format("decoy 0x%x ended after %.1f s at %.1f %.1f %.1f", m, (tick - q.t0) / (game.tps or 50), q.x, q.y, q.z))
	end
end

local function poll()
	local me = hero()
	if me == nil then return end
	local hx, hy, hz = pos(me)
	if type(hx) ~= "number" then return end
	local ok, list = pcall(omni.mobys, { class = { M.DECOY_CLASS }, near = { x = hx, y = hy, z = hz }, radius = POLL_R,
		max = MAX_DECOYS })
	if not ok or type(list) ~= "table" then return end
	local now = {}
	for _, m in ipairs(list) do
		if ptr(m) then
			now[m] = true
			local x, y, z = pos(m)
			if type(x) == "number" then
				local q = decoys[m]
				if q == nil and decoy_n < MAX_DECOYS then
					decoys[m] = { x = x, y = y, z = z, t0 = tick }
					decoy_n += 1
					M.stats.seen += 1
					if M.stats.seen <= LOG_MAX then log(string.format("decoy 0x%x stands at %.1f %.1f %.1f", m, x, y, z)) end
				elseif q ~= nil then
					q.x, q.y, q.z = x, y, z
				end
			end
		end
	end
	for m, q in pairs(decoys) do
		if not now[m] then
			if not alive(m) or rd("i16", m + O_CLASS) ~= M.DECOY_CLASS then
				ended(m, q)
			else
				local x, y, z = pos(m) -- only out of the radius: still standing
				if type(x) == "number" then q.x, q.y, q.z = x, y, z end
			end
		end
	end
end

-- a: the heal ------------------------------------------------------------------------------------------------------------------
local function heal()
	if decoy_n == 0 or not own("a") then
		heal_at = nil
		return
	end
	local tps = game.tps or 50
	if heal_at == nil then heal_at = tick + HEAL_SECS * tps end
	if tick < heal_at then return end
	heal_at = tick + HEAL_SECS * tps
	local ok, h, mx = pcall(function() return omni.fields.rac2.hero.health, omni.fields.rac2.max_health end)
	if not ok or type(h) ~= "number" or type(mx) ~= "number" or h <= 0 or h >= mx then return end
	local v = math.min(mx, h + HEAL_HP)
	if pcall(function() omni.fields.rac2.hero.health = v end) then
		M.stats.heal += 1
		local me = hero()
		if me ~= nil then
			local x, y, z = pos(me)
			if type(x) == "number" then popup(x, y, z + 0.6, string.format("+%d NANOTECH", v - h), 0x7CFF8AFF) end
		end
		if M.stats.heal <= LOG_MAX then log(string.format("Hologram Heal: health %d -> %d of %d", h, v, mx)) end
	end
end

-- b: the blast ------------------------------------------------------------------------------------------------------------------
local function blast_fn()
	if fn_blast == nil then
		fn_blast = false
		if hooked_blast then
			pcall(function()
				local f = omni.fn(H_BLAST)
				if type(f) == "function" then fn_blast = f end
			end)
		end
	end
	return fn_blast
end

local function blast_next()
	if tick - last_blast < BLAST_GAP then return end
	local q = table.remove(blasts, 1)
	local f = blast_fn()
	if not f or type(omni.with_stack) ~= "function" then
		blasts = {}
		return
	end
	last_blast = tick
	local ok, b = pcall(omni.with_stack, 32, function(a)
		wr("f32", a, q.x)
		wr("f32", a + 4, q.y)
		wr("f32", a + 8, q.z)
		wr("f32", a + 12, 1.0)
		wr("f32", a + 16, 0.0)
		wr("f32", a + 20, 0.0)
		wr("f32", a + 24, 1.0)
		wr("f32", a + 28, 0.0)
		extra = true
		local okc, r = pcall(f, a, a + 16)
		extra = false
		if not okc then error(r) end
		return r
	end)
	if ok then
		M.stats.blast += 1
		popup(q.x, q.y, q.z, "BOOBY TRAP", 0xFF8A3CFF)
		if M.stats.blast <= LOG_MAX then
			log(string.format("Booby Trap blast at %.1f %.1f %.1f -> 0x%x", q.x, q.y, q.z, tonumber(b) or 0))
		end
	else
		M.stats.skipped += 1
		if M.stats.skipped <= LOG_MAX then log("blast failed (" .. string.sub(tostring(b), 1, 100) .. ")") end
	end
end

-- c: the kill bonus ---------------------------------------------------------------------------------------------------------------
local function near_decoy(victim)
	if decoy_n == 0 or not own("c") then return nil end
	local kid, b1 = rd("i16", victim + O_KILLID), rd("u8", victim + O_B1)
	if type(kid) ~= "number" or kid < 0 or type(b1) ~= "number" or (b1 // 0x80) % 2 == 1 then return nil end
	local x, y, z = pos(victim)
	if type(x) ~= "number" then return nil end
	for _, q in pairs(decoys) do
		if (x - q.x) ^ 2 + (y - q.y) ^ 2 + (z - q.z) ^ 2 <= BOUNTY_R * BOUNTY_R then return { x = x, y = y, z = z } end
	end
	return nil
end

local function bounty(at)
	local oke, eco = pcall(require, "economy")
	if not oke or type(eco) ~= "table" or type(eco.add_gizmos) ~= "function" then return end
	local okg, got = pcall(eco.add_gizmos, BOUNTY_GIZMOS, "Decoy Bounty")
	if okg and type(got) == "number" and got > 0 then
		M.stats.bounty += 1
		popup(at.x, at.y, at.z, string.format("+%d SHARD%s", got, got == 1 and "" or "S"), 0x6FC8FFFF)
		if M.stats.bounty <= LOG_MAX then log(string.format("Decoy Bounty: +%d Shards at %.1f %.1f %.1f", got, at.x, at.y, at.z)) end
	end
end

local function kill_hook(original, victim, flags, ex)
	if extra or decoy_n == 0 or not ptr(victim) then return original(victim, flags, ex) end
	local ok, at = pcall(near_decoy, victim)
	local r = original(victim, flags, ex)
	if ok and at ~= nil then pcall(bounty, at) end
	return r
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

function M.on_frame(_t)
	if api == nil then return end
	tick += 1
	local lvl = game.level()
	if lvl ~= level_seen then
		level_seen = lvl
		decoys, decoy_n, blasts, pops, heal_at = {}, 0, {}, {}, nil
		return
	end
	if not (own("a") or own("b") or own("c")) then
		if decoy_n > 0 then decoys, decoy_n, heal_at = {}, 0, nil end
		if #pops > 0 then pcall(draw) end
		return
	end
	if game.held() == SLOT then held_tick = tick end
	if tick % POLL_TICKS == 0 and (decoy_n > 0 or tick - held_tick <= HELD_GRACE) then pcall(poll) end
	pcall(heal)
	if #blasts > 0 then pcall(blast_next) end
	pcall(draw)
end

-- Setup (powers.setup, main chunk) ----------------------------------------------------------------------------------------------
local function take(id, fn)
	if type(omni.hook) ~= "function" or not has(id) then return false end
	local ok, err = pcall(omni.hook, id, fn)
	if not ok then log("hook " .. id .. " failed (" .. string.sub(tostring(err), 1, 80) .. ")") end
	return ok
end

function M.setup(a, on)
	api, owned_on = a, on
	rd, wr = omni.read, omni.write
	local okd, dd = pcall(function() return omni.draw end)
	if okd and type(dd) == "table" and type(dd.world_to_screen) == "function" and type(dd.text) == "function" then d = dd end
	-- pass-through on the blast: the loader installs a hook point only when a mod hooks it, and omni.fn needs the point
	hooked_blast = take(H_BLAST, function(original, p, n) return original(p, n) end)
	hooked_kill = take(H_KILL, kill_hook)
	local mobys = type(omni.mobys) == "function" and (not omni.has or has("omni.mobys"))
	local eco_ok, eco = pcall(require, "economy")
	local gizmos = eco_ok and type(eco) == "table" and type(eco.add_gizmos) == "function"
	local ready = {}
	if mobys then ready[tostring(SLOT) .. "a"] = true end
	if mobys and hooked_blast and type(omni.fn) == "function" and type(omni.with_stack) == "function" then
		ready[tostring(SLOT) .. "b"] = true
	end
	if mobys and hooked_kill and gizmos then ready[tostring(SLOT) .. "c"] = true end
	log(string.format("setup: mobys %s, blast hook %s, kill hook %s, shards %s", tostring(mobys), tostring(hooked_blast),
		tostring(hooked_kill), tostring(gizmos)))
	return ready
end

return M
