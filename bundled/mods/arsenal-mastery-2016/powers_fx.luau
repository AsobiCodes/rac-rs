--!nonstrict
-- Arsenal Mastery 2016 (build 81, package F): the on-hit / on-kill effects engine for any weapon. powers.luau (package P) gives each
-- "?" cell a spec; this file makes it happen through two game hooks and draws what it did (popups, chain arcs, burn embers).
--
-- API (powers.luau):
--   local fx = require("powers_fx")
--   fx.add(slot, qslot, spec)   spec = { kind = "<kind>", ...params }; params left out take DEFAULTS below, all are clamped to CAP.
--                               Call it from powers.setup, before or after fx.setup. Returns true when the kind is known.
--                               MAY BE CALLED SEVERAL TIMES FOR ONE CELL (two effects on one "?" cell): each call adds one effect;
--                               on a hit / kill every effect of the weapon whose cell is on acts (crit takes the largest result).
--   fx.setup(api, is_on)        from powers.setup (main chunk: omni.hook is allowed only there). api = main's { log, setting };
--                               is_on(slot, qslot) -> bool: the "?" cell is OWNED (no held-weapon test). fx itself matches the
--                               slot: a hit acts only for the specs of the hit's attacker slot (damage record +0x17 after the
--                               resolver), a kill only for the killer slot (+0x17 before the reward), so bombs / helpers that hit
--                               after a weapon switch still count for their own weapon. Takes the hooks
--                               below (each only when the binding has it) and its own omni.on_frame. Never errors.
--   fx.can(kind) -> bool        the hook point(s) the kind needs exist (after fx.setup; false before it).
--   fx.busy() -> bool           true while fx itself calls morph / blast through omni.fn: a hook of P on those points sees fx's calls
--                               (omni.fn runs the whole chain) and should pass them through unchanged while this is true.
--   fx.stats                    counters (resolve calls, hits, each kind) for logs / tests.
--
-- HOW (game facts, rac2\omni_bind\rac2.json "about" texts, b79\handoff_D3.md, boot FUN_002b1a50 / FUN_002aa108 / FUN_002a7650 [C]):
--   rac2.omni.damage.resolve f32(victim, entry): retail's common enemy damage routine calls it EVERY field for every enemy of the common
--   kind (entry 0 = no hit), subtracts the returned value from the enemy's health and right after runs the game's own reaction: health
--   <= 0 = the enemy dies through the game (death animation, kill XP for damage record +0x17, bolts, kill counters). So every extra
--   damage of this file goes out as the RETURN value of the enemy's next resolve call (burn, chain, crit, execute): a kill made by an
--   effect is a real kill. A health write outside that path would leave a "dead" enemy that never dies (b78 M4, Arsenal Mastery 0.2).
--   After original, damage record +0x17 = the weapon slot of THIS hit (the attacker). Effects of chain / burn write +0x17 = their slot
--   before their damage goes out, so the kill XP goes to the weapon whose power killed.
--   rac2.omni.enemy.kill void(victim, flags, extra): once per enemy death; killer slot = damage record +0x17 (read before original);
--   flags 0x100 = the game's own 5x bolt drop. Retail gives no reward when s16 victim +0xb2 < 0 or victim +0xb1 & 0x80.
--   Levels without the resolver (5 10 21 24 25 = space flights / Ship Shack) and level enemies with their own damage code: the on-hit
--   kinds do nothing there; the on-kill kinds still work.
--
-- KINDS (params; DEFAULTS / CAP below):
--   on hit (the weapon's own hit, damage > 0):
--   crit       { chance, mult }        chance per hit of mult x damage; popup "CRIT x2".
--   execute    { below }               a hit that leaves the enemy alive under `below` of its full health kills it; popup "FINISHED".
--   burn       { dps, secs }           the enemy keeps losing dps per second for secs (refreshed by each hit, never stacked); can kill;
--                                      orange embers over the enemy while it burns.
--   chain      { n, radius, frac }     frac x the hit's damage also goes to the n nearest other enemies within radius metres of the
--                                      enemy (enemies = mobys the resolver ran for in the last ticks); blue arcs; can kill.
--   sheep      { chance, max_hp }      chance per hit to turn the enemy into a sheep (retail's Sheepinator morph, next tick); never for
--                                      enemies with full health above max_hp (bosses), sheep, or mobys without a kill reward.
--   on kill (the killer slot is the weapon):
--   blast_kill { chance }              the dying enemy explodes: retail's Gravity Bomb blast at its position (hurts others; one blast at
--                                      a time in retail, so at most one per BLAST_GAP ticks).
--   jackpot    { chance, mult }        the game's own 5x bolt drop (kill flags 0x100), with chance x (mult - 1) / 4 per kill (mult 5 =
--                                      every kill; mult 2 = a 5x drop every 4th kill on average = x2 bolts overall); popup "JACKPOT".
--   leech      { chance, hp }          the kill restores hp nanotech (never above the maximum, never when Ratchet is dead); popup.
--   gizmo_kill { chance, n }           the kill gives n Raritanium Shards (economy.add_gizmos(n, why); fx.can false without it); popup.
local omni = omni
local game = require("game")

local M = {}

M.DEFAULTS = {
	crit = { chance = 0.15, mult = 2.0 },
	execute = { below = 0.20 },
	burn = { dps = 2.0, secs = 3.0 },
	chain = { n = 2, radius = 8.0, frac = 0.5 },
	sheep = { chance = 0.10, max_hp = 40 },
	blast_kill = { chance = 0.25 },
	jackpot = { chance = 1.0, mult = 5 },
	leech = { chance = 0.25, hp = 1 },
	gizmo_kill = { chance = 1.0, n = 1 },
}
-- { lowest, highest } per param.
M.CAP = {
	chance = { 0, 1 }, mult = { 1, 5 }, below = { 0, 0.5 }, dps = { 0, 50 }, secs = { 0.2, 10 }, n = { 1, 6 }, radius = { 1, 30 },
	frac = { 0, 2 }, max_hp = { 1, 200 }, hp = { 1, 4 },
}
local ON_HIT = { crit = true, execute = true, burn = true, chain = true, sheep = true }
local ON_KILL = { blast_kill = true, jackpot = true, leech = true, gizmo_kill = true }

local H_RESOLVE = "rac2.omni.damage.resolve"
local H_KILL = "rac2.omni.enemy.kill"
local H_MORPH = "rac2.omni.weapon.sheepinator.morph"
local H_BLAST = "rac2.omni.weapon.gravity_bomb.blast"

-- Moby / damage record layout [C] (struct moby / damage of the binding).
local O_POS, O_STATE, O_FLAGS, O_BLOCK, O_B1, O_KILLID, O_CLASS, O_ROW2 = 0x10, 0x20, 0x34, 0x68, 0xb1, 0xb2, 0xaa, 0xe0
local R_HEALTH, R_MAX, R_SLOT = 0x00, 0x04, 0x17
local SHEEP_CLASS = 0xe7d
local LO, HI = 0x100000, 0x2000000

local SEEN_TICKS = 4      -- an enemy whose resolve ran within this many ticks can be a chain target
local PEND_TICKS = 10     -- chain damage not delivered by then is dropped (that moby has no resolve call)
local SHEEP_GAP = 10      -- ticks between two morphs
local BLAST_GAP = 20      -- ticks between two blasts (retail's blast lasts 17 steps; a new one deletes the old)
local MAX_BURN, MAX_PEND, MAX_POP, MAX_ARC = 16, 32, 24, 12
local LOG_PER_KIND = 4

local api, is_on = nil, nil
local rd, wr = nil, nil
local by_slot = {}        -- [slot] = { { q = qslot, kind, p = params } }
local n_specs = 0
local need_seen = false
local hooked = {}         -- [hook id] = true
local fns = {}            -- [hook id] = function or false
local calling = false
local tick = 0
local level_seen = nil

local seen = {}           -- [victim] = tick of its last resolve call
local pend = {}           -- [victim] = { d, slot, t }
local pend_n = 0
local burn = {}           -- [victim] = { slot, dps, last, till, cls, x, y, z }
local burn_n = 0
local sheep_q, blast_q = {}, {}
local last_sheep, last_blast = -1000, -1000
local pops, arcs = {}, {}
local logged = {}

M.stats = { resolve = 0, hits = 0, kills = 0, crit = 0, execute = 0, burn = 0, burn_dmg = 0, chain = 0, chain_dmg = 0, sheep = 0,
	blast_kill = 0, jackpot = 0, leech = 0, gizmo_kill = 0, skipped = 0 }

local function log(s) if api ~= nil then pcall(api.log, "fx: " .. s) end end

local function note(kind, s)
	local n = (logged[kind] or 0) + 1
	logged[kind] = n
	if n <= LOG_PER_KIND then log(s) end
end

local function has(id)
	local ok, r = pcall(function() return omni.has ~= nil and omni.has(id) == true end)
	return ok and r == true
end

local function ptr(a) return type(a) == "number" and a >= LO and a < HI end

-- The damage record of moby m, or nil.
local function record(m)
	if not ptr(m) then return nil end
	local fl = rd("u16", m + O_FLAGS)
	if fl == nil or (fl // 0x20) % 2 == 0 then return nil end
	local blk = rd("u32", m + O_BLOCK)
	if not ptr(blk) then return nil end
	local rec = rd("u32", blk)
	if not ptr(rec) then return nil end
	return rec
end

local function pos(m) return rd("f32", m + O_POS), rd("f32", m + O_POS + 4), rd("f32", m + O_POS + 8) end

local function alive(m) local s = rd("u8", m + O_STATE); return s ~= nil and s < 0xfd end

local function popup(x, y, z, text, col)
	if #pops >= MAX_POP then table.remove(pops, 1) end
	table.insert(pops, { x = x, y = y, z = (z or 0) + 1.2, s = text, c = col, t = tick })
end

local function popup_at(m, text, col)
	local ok, x, y, z = pcall(pos, m)
	if ok and type(x) == "number" then popup(x, y, z, text, col) end
end

-- Spec table ------------------------------------------------------------------------------------------------------------------
local function params(kind, spec)
	local p = {}
	for k, v in pairs(M.DEFAULTS[kind]) do p[k] = v end
	for k, v in pairs(spec) do
		if k ~= "kind" and type(v) == "number" and p[k] ~= nil then p[k] = v end
	end
	for k, v in pairs(p) do
		local c = M.CAP[k]
		if c ~= nil then p[k] = math.clamp(v, c[1], c[2]) end
	end
	if p.n ~= nil then p.n = math.floor(p.n) end
	return p
end

function M.add(slot, qslot, spec)
	if type(slot) ~= "number" or type(qslot) ~= "string" or type(spec) ~= "table" or M.DEFAULTS[spec.kind] == nil then
		log("add: unknown spec for slot " .. tostring(slot) .. " " .. tostring(qslot))
		return false
	end
	local list = by_slot[slot] or {}
	by_slot[slot] = list
	table.insert(list, { q = qslot, kind = spec.kind, p = params(spec.kind, spec) })
	n_specs += 1
	if spec.kind == "chain" then need_seen = true end
	return true
end

function M.can(kind)
	if ON_HIT[kind] then
		if not hooked[H_RESOLVE] then return false end
		if kind == "sheep" then return hooked[H_MORPH] == true end
		return true
	end
	if ON_KILL[kind] then
		if not hooked[H_KILL] then return false end
		if kind == "blast_kill" then return hooked[H_BLAST] == true end
		if kind == "gizmo_kill" then
			local ok, eco = pcall(require, "economy")
			return ok and type(eco) == "table" and type(eco.add_gizmos) == "function"
		end
		return true
	end
	return false
end

function M.busy() return calling end

-- The specs of slot whose cell is on now (P's rule), as a list (nil when none).
local function active(slot)
	local list = by_slot[slot]
	if list == nil or is_on == nil then return nil end
	local out = nil
	for _, e in ipairs(list) do
		local ok, r = pcall(is_on, slot, e.q)
		if ok and r == true then
			out = out or {}
			table.insert(out, e)
		end
	end
	return out
end

-- On hit ------------------------------------------------------------------------------------------------------------------------
local function chain_targets(victim, n, radius)
	local vx, vy, vz = pos(victim)
	if type(vx) ~= "number" then return {}, nil end
	local best = {}
	local r2 = radius * radius
	for m, t in pairs(seen) do
		if m ~= victim and tick - t <= SEEN_TICKS and alive(m) then
			local x, y, z = pos(m)
			if type(x) == "number" then
				local d2 = (x - vx) ^ 2 + (y - vy) ^ 2 + (z - vz) ^ 2
				if d2 <= r2 then
					local rec = record(m)
					local h = rec and rd("f32", rec + R_HEALTH)
					if type(h) == "number" and h > 0 then
						table.insert(best, { m = m, d2 = d2, x = x, y = y, z = z })
					end
				end
			end
		end
	end
	table.sort(best, function(a, b) return a.d2 < b.d2 end)
	while #best > n do table.remove(best) end
	return best, { vx, vy, vz }
end

-- A real hit on victim (damage r > 0, slot = its weapon): the kinds of that weapon. Returns the damage to give back.
local function on_hit(victim, rec, slot, r)
	local list = active(slot)
	if list == nil then return r end
	M.stats.hits += 1
	local out = r
	for _, e in ipairs(list) do
		local p, k = e.p, e.kind
		if k == "crit" then
			if math.random() < p.chance and r * p.mult > out then
				out = r * p.mult
				M.stats.crit += 1
				popup_at(victim, string.format("CRIT x%g", p.mult), 0xFFD24AFF)
				note("crit", string.format("crit slot 0x%x victim 0x%x: %.2f -> %.2f", slot, victim, r, out))
			end
		elseif k == "execute" then
			local h, mx = rd("f32", rec + R_HEALTH), rd("i16", rec + R_MAX)
			if type(h) == "number" and type(mx) == "number" and mx > 0 then
				local left = h - out
				if left > 0 and left < p.below * mx then
					out = h + 0.01
					M.stats.execute += 1
					popup_at(victim, "FINISHED", 0xFF7A6AFF)
					note("execute", string.format("execute slot 0x%x victim 0x%x: health %.2f of %d, hit %.2f -> %.2f", slot, victim, h, mx, r, out))
				end
			end
		elseif k == "burn" then
			local b = burn[victim]
			if b == nil and burn_n < MAX_BURN then
				burn_n += 1
				b = {}
				burn[victim] = b
				M.stats.burn += 1
				note("burn", string.format("burn slot 0x%x victim 0x%x: %g per s for %g s", slot, victim, p.dps, p.secs))
			end
			if b ~= nil then
				b.slot, b.dps, b.last, b.till, b.cls = slot, p.dps, b.last or tick, tick + p.secs * (game.tps or 50), rd("i16", victim + O_CLASS)
			end
		elseif k == "chain" then
			local list2, v = chain_targets(victim, p.n, p.radius)
			for _, t in ipairs(list2) do
				local q = pend[t.m]
				if q == nil then
					if pend_n >= MAX_PEND then break end
					pend_n += 1
					q = { d = 0 }
					pend[t.m] = q
				end
				q.d += r * p.frac
				q.slot, q.t = slot, tick
				M.stats.chain += 1
				if #arcs >= MAX_ARC then table.remove(arcs, 1) end
				table.insert(arcs, { a = v, b = { t.x, t.y, t.z }, t = tick })
				note("chain", string.format("chain slot 0x%x victim 0x%x -> 0x%x (%.1f m): %.2f", slot, victim, t.m, math.sqrt(t.d2), r * p.frac))
			end
		elseif k == "sheep" then
			if math.random() < p.chance and #sheep_q < 4 then
				table.insert(sheep_q, { m = victim, cls = rd("i16", victim + O_CLASS), max_hp = p.max_hp, slot = slot })
			end
		end
	end
	return out
end

-- Damage that waits for this victim (chain, burn): added to this call's result, +0x17 set to its weapon.
local function owed(victim, rec)
	local d, slot = 0, nil
	local q = pend[victim]
	if q ~= nil then
		pend[victim] = nil
		pend_n -= 1
		if tick - q.t <= PEND_TICKS then
			d += q.d
			slot = q.slot
			M.stats.chain_dmg += 1
		end
	end
	local b = burn[victim]
	if b ~= nil then
		if tick > b.till or rd("i16", victim + O_CLASS) ~= b.cls then
			burn[victim] = nil
			burn_n -= 1
		elseif tick > b.last then
			d += b.dps * (tick - b.last) / (game.tps or 50)
			b.last = tick
			slot = slot or b.slot
			M.stats.burn_dmg += 1
			local ok, x, y, z = pcall(pos, victim)
			if ok and type(x) == "number" then b.x, b.y, b.z = x, y, z end
		end
	end
	if d > 0 and slot ~= nil then wr("u8", rec + R_SLOT, slot) end
	return d
end

local function on_resolve(victim, entry, r)
	M.stats.resolve += 1
	if need_seen then seen[victim] = tick end
	if (entry == 0 or type(r) ~= "number" or r <= 0) and pend_n == 0 and burn_n == 0 then return r end
	local rec = record(victim)
	if rec == nil then return r end
	local out = r
	if entry ~= 0 and type(r) == "number" and r > 0 then
		local slot = rd("u8", rec + R_SLOT)
		if slot ~= nil and slot ~= 0xff and by_slot[slot] ~= nil then out = on_hit(victim, rec, slot, r) end
	end
	if pend_n > 0 or burn_n > 0 then
		local d = owed(victim, rec)
		if d > 0 then out = (type(out) == "number" and out or 0) + d end
	end
	return out
end

local function resolve_hook(original, victim, entry)
	local r = original(victim, entry)
	if n_specs == 0 then return r end
	local ok, out = pcall(on_resolve, victim, entry, r)
	if ok and type(out) == "number" and out == out then return out end
	return r
end

-- On kill -----------------------------------------------------------------------------------------------------------------------
local function hero_health()
	local ok, h, mx = pcall(function() return omni.fields.rac2.hero.health, omni.fields.rac2.max_health end)
	if ok and type(h) == "number" and type(mx) == "number" then return h, mx end
	return nil
end

local function pre_kill(victim)
	local kid, b1 = rd("i16", victim + O_KILLID), rd("u8", victim + O_B1)
	if type(kid) ~= "number" or kid < 0 or type(b1) ~= "number" or (b1 // 0x80) % 2 == 1 then return nil end
	local rec = record(victim)
	if rec == nil then return nil end
	local slot = rd("u8", rec + R_SLOT)
	if slot == nil or slot == 0xff then return nil end
	local list = active(slot)
	if list == nil then return nil end
	local info = { m = victim, slot = slot, list = list, jackpot = false }
	for _, e in ipairs(list) do
		if e.kind == "jackpot" and math.random() < e.p.chance * math.min(1, (e.p.mult - 1) / 4) then info.jackpot = true end
	end
	return info
end

local function post_kill(info)
	M.stats.kills += 1
	local m, slot = info.m, info.slot
	if info.jackpot then
		M.stats.jackpot += 1
		popup_at(m, "JACKPOT x5", 0xFFD24AFF)
		note("jackpot", string.format("jackpot slot 0x%x victim 0x%x", slot, m))
	end
	for _, e in ipairs(info.list) do
		local p, k = e.p, e.kind
		if k == "leech" and math.random() < p.chance then
			local h, mx = hero_health()
			if h ~= nil and h > 0 and h < mx then
				local v = math.min(mx, h + p.hp)
				pcall(function() omni.fields.rac2.hero.health = v end)
				M.stats.leech += 1
				popup_at(m, string.format("+%d NANOTECH", v - h), 0x7CFF8AFF)
				note("leech", string.format("leech slot 0x%x: health %d -> %d of %d", slot, h, v, mx))
			end
		elseif k == "gizmo_kill" and math.random() < p.chance then
			local ok, eco = pcall(require, "economy")
			if ok and type(eco) == "table" and type(eco.add_gizmos) == "function" and pcall(eco.add_gizmos, p.n, "kill") then
				M.stats.gizmo_kill += 1
				popup_at(m, string.format("+%d SHARD%s", p.n, p.n == 1 and "" or "S"), 0x6FC8FFFF)
				note("gizmo_kill", string.format("gizmo_kill slot 0x%x: +%d", slot, p.n))
			end
		elseif k == "blast_kill" and math.random() < p.chance and #blast_q < 2 then
			local x, y, z = pos(m)
			if type(x) == "number" then
				table.insert(blast_q, { m = m, cls = rd("i16", m + O_CLASS), x = x, y = y, z = z, slot = slot })
			end
		end
	end
end

local function kill_hook(original, victim, flags, extra)
	if n_specs == 0 then return original(victim, flags, extra) end
	local ok, info = pcall(pre_kill, victim)
	if not ok then info = nil end
	local f = flags
	if info ~= nil and info.jackpot and type(flags) == "number" then f = bit32.bor(flags, 0x100) end
	local r = original(victim, f, extra)
	if info ~= nil then pcall(post_kill, info) end
	return r
end

-- Game calls between fields (morph, blast) ------------------------------------------------------------------------------------
local function fn_of(id)
	local f = fns[id]
	if f ~= nil then return f end
	f = false
	if hooked[id] then
		pcall(function()
			local g = omni.fn(id)
			if type(g) == "function" then f = g end
		end)
	end
	fns[id] = f
	return f
end

local function do_sheep()
	if #sheep_q == 0 then return end
	local q = table.remove(sheep_q, 1)
	if tick - last_sheep < SHEEP_GAP then
		sheep_q = {}
		return
	end
	local m = q.m
	local rec = record(m)
	local cls = rd("i16", m + O_CLASS)
	local h, mx = rec and rd("f32", rec + R_HEALTH), rec and rd("i16", rec + R_MAX)
	local kid = rd("i16", m + O_KILLID)
	if not alive(m) or cls ~= q.cls or cls == SHEEP_CLASS or type(h) ~= "number" or h <= 0 or type(mx) ~= "number" or mx > q.max_hp
		or type(kid) ~= "number" or kid < 0 then
		M.stats.skipped += 1
		return
	end
	local f = fn_of(H_MORPH)
	if not f then return end
	local x, y, z = pos(m)
	calling = true
	local ok, sheep = pcall(f, m)
	calling = false
	last_sheep = tick
	if ok then
		M.stats.sheep += 1
		popup(x, y, z, "BAAA", 0xFFFFFFFF)
		note("sheep", string.format("sheep slot 0x%x victim 0x%x class 0x%x -> sheep 0x%x", q.slot, m, cls, tonumber(sheep) or 0))
	end
end

local function hero_up_addr()
	local ok, h = pcall(function() return omni.fields.rac2.hero.moby end)
	if ok and ptr(h) then return h + O_ROW2 end
	return nil
end

local function do_blast()
	if #blast_q == 0 then return end
	if tick - last_blast < BLAST_GAP then
		if tick - blast_q[1].t0 > BLAST_GAP then table.remove(blast_q, 1) end
		return
	end
	local q = table.remove(blast_q, 1)
	local m = q.m
	-- the victim's position vec4 is the blast's (the moby keeps its record a while after the kill; skip when its slot was reused)
	local x, y, z = pos(m)
	if rd("i16", m + O_CLASS) ~= q.cls or type(x) ~= "number" or (x - q.x) ^ 2 + (y - q.y) ^ 2 + (z - q.z) ^ 2 > 9 then
		M.stats.skipped += 1
		return
	end
	local up = hero_up_addr()
	local f = fn_of(H_BLAST)
	if up == nil or not f then return end
	calling = true
	local ok, b = pcall(f, m + O_POS, up)
	calling = false
	last_blast = tick
	if ok then
		M.stats.blast_kill += 1
		note("blast_kill", string.format("blast_kill slot 0x%x at %.1f %.1f %.1f -> blast 0x%x", q.slot, x, y, z, tonumber(b) or 0))
	end
end

-- Drawing -------------------------------------------------------------------------------------------------------------------------
local d = nil

local function w2s(x, y, z)
	local ok, sx, sy, front = pcall(d.world_to_screen, x, y, z)
	if ok and type(sx) == "number" and type(sy) == "number" and front ~= false then return sx, sy end
	return nil
end

local function alpha(c, a) a = math.floor(math.clamp(a, 0, 1) * 255); return c - (c % 256) + math.floor((c % 256) * a / 255) end

local function draw()
	if d == nil then return end
	local tps = game.tps or 50
	-- popups: 0.8 s, rising, fading
	local keep = {}
	for _, p in ipairs(pops) do
		local age = (tick - p.t) / tps
		if age < 0.8 then
			table.insert(keep, p)
			local sx, sy = w2s(p.x, p.y, p.z)
			if sx ~= nil then
				pcall(d.text, sx, sy - 30 * age, p.s, { size = 0.8, color = alpha(p.c, 1.25 - age * 1.25), shadow = alpha(0x000000FF, 1 - age),
					align = "center", layer = "hud" })
			end
		end
	end
	pops = keep
	-- chain arcs: 10 ticks, a jagged line of small blocks
	local ka = {}
	for _, a in ipairs(arcs) do
		local age = tick - a.t
		if age < 10 then
			table.insert(ka, a)
			local x1, y1 = w2s(a.a[1], a.a[2], a.a[3] + 0.8)
			local x2, y2 = w2s(a.b[1], a.b[2], a.b[3] + 0.8)
			if x1 ~= nil and x2 ~= nil then
				local steps = 10
				local c = alpha(0x8FDCFFFF, 1 - age / 10)
				for i = 0, steps do
					local f = i / steps
					local j = (i == 0 or i == steps) and 0 or (math.random() - 0.5) * 8
					pcall(d.rect, x1 + (x2 - x1) * f - 1.5, y1 + (y2 - y1) * f + j - 1.5, 3, 3, c, { layer = "hud" })
				end
			end
		end
	end
	arcs = ka
	-- burning enemies: three embers each
	for _, b in pairs(burn) do
		if b.x ~= nil and tick <= b.till then
			local sx, sy = w2s(b.x, b.y, b.z + 0.8)
			if sx ~= nil then
				for _ = 1, 3 do
					local c = (math.random() < 0.5) and 0xFF8A20D0 or 0xFFD24AD0
					pcall(d.rect, sx + (math.random() - 0.5) * 16, sy - math.random() * 18, 2.5, 2.5, c, { layer = "hud" })
				end
			end
		end
	end
end

-- Per tick ----------------------------------------------------------------------------------------------------------------------
local function clear()
	seen, pend, burn, sheep_q, blast_q, pops, arcs = {}, {}, {}, {}, {}, {}, {}
	pend_n, burn_n = 0, 0
end

local function on_frame()
	tick += 1
	local lvl = game.level()
	if lvl ~= level_seen then
		level_seen = lvl
		clear()
		return
	end
	if n_specs == 0 then return end
	for _, q in ipairs(blast_q) do q.t0 = q.t0 or tick end
	pcall(do_sheep)
	pcall(do_blast)
	if tick % 50 == 0 then
		for m, t in pairs(seen) do
			if tick - t > 50 then seen[m] = nil end
		end
		for m, q in pairs(pend) do
			if tick - q.t > PEND_TICKS then
				pend[m] = nil
				pend_n -= 1
			end
		end
		for m, b in pairs(burn) do
			if tick > b.till + 50 then
				burn[m] = nil
				burn_n -= 1
			end
		end
	end
	pcall(draw)
end

-- Setup -------------------------------------------------------------------------------------------------------------------------
local function take(id, fn)
	if type(omni.hook) ~= "function" or not has(id) then return false end
	local ok, err = pcall(omni.hook, id, fn)
	if ok then
		hooked[id] = true
		return true
	end
	log("hook " .. id .. " failed (" .. string.sub(tostring(err), 1, 80) .. ")")
	return false
end

local set_up = false

function M.setup(a, on)
	if set_up then return end
	set_up = true
	api, is_on = a, on
	rd, wr = omni.read, omni.write
	local okd, dd = pcall(function() return omni.draw end)
	if okd and type(dd) == "table" and type(dd.world_to_screen) == "function" then d = dd end
	take(H_RESOLVE, resolve_hook)
	take(H_KILL, kill_hook)
	-- pass-through hooks: the loader installs a hook point only when a mod hooks it, and omni.fn needs the point (sound.luau)
	take(H_MORPH, function(original, victim) return original(victim) end)
	take(H_BLAST, function(original, p, n) return original(p, n) end)
	local okf = pcall(omni.on_frame, function() pcall(on_frame) end)
	if not okf then log("no omni.on_frame: sheep, blasts and the drawings are off") end
	local ready = {}
	for k in pairs(M.DEFAULTS) do
		if M.can(k) then table.insert(ready, k) end
	end
	table.sort(ready)
	log(string.format("%d specs; hooks: resolve %s kill %s morph %s blast %s; kinds ready: %s", n_specs, tostring(hooked[H_RESOLVE] == true),
		tostring(hooked[H_KILL] == true), tostring(hooked[H_MORPH] == true), tostring(hooked[H_BLAST] == true), table.concat(ready, " ")))
end

return M
