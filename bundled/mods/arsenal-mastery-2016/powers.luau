--!nonstrict
-- Arsenal Mastery 2016 (build 81): the 72 "?" powers, 24 weapons x A / B / C (spec b81\POWERS81.md). A = gate 3, B = gate 5,
-- C = gate 10 (Challenge Mode). Each power is run by ONE of:
--   mod = "spawn" | "sheep" | "decoy"   a weapon module (powers_spawn.luau, powers_sheep.luau, powers_decoy.luau) with its own hooks
--                                       on the weapon's spawn points;
--   fx = { spec, ... }                  the effects engine powers_fx.luau (on-hit / on-kill kinds through the damage / kill hooks;
--                                       several specs per cell are allowed).
-- An entry with both runs on its module when the module reports it ready, else on its fx specs.
-- A power is READY when what it needs can run on this exe (the hook points exist, the module loaded). A "?" cell whose power is not
-- ready stays locked with the reason NEEDS (grids.buyable "soon", draw.REASON.soon).
--
-- Module interface (powers_spawn / powers_sheep / powers_decoy):
--   X.setup(api, owned_on) -> ready   called from M.setup (main chunk: omni.hook allowed). ready[tostring(slot) .. qslot] = true for
--                                     each power the module can run on this exe. owned_on(slot, qslot) -> bool = that "?" cell is
--                                     owned and its power ready (NO held-weapon test: bombs / helpers hit after a switch). Never errors.
--   X.on_frame(t)                     optional, every tick (M.on_frame).
--   X.TEXT                            optional { [tostring(slot) .. qslot] = { name = "...", desc = "..." } }: the module's own text for
--                                     a power it runs differently from POWERS81.md (used only for the entries it reports ready).
local economy = require("economy")

local M = {}

local NEEDS = "Needs RAC-RS 2 build 80 or newer"
M.NEEDS = NEEDS

local MODS = { { name = "spawn", file = "powers_spawn" }, { name = "sheep", file = "powers_sheep" },
	{ name = "decoy", file = "powers_decoy" } }

-- The list ------------------------------------------------------------------------------------------------------------------------
-- Notes on fx params (powers_fx.luau header): `jackpot` is the game's own 5x bolt drop at `chance` (0.25 = double bolts on average,
-- 0.5 = triple); chain `n` up to 6 (powers_fx CAP.n, raised for Thunderstorm 5 / Earthquake 6).
local THIRD = 1 / 3
local LIST = {
	-- Lancer
	{ slot = 0x1e, qslot = "a", name = "Twin Bolts", desc = "Every shot fires a second bolt beside the first.", mod = "spawn" },
	{ slot = 0x1e, qslot = "b", name = "Long Shot", desc = "Bolts fly twice as far.", mod = "spawn" },
	{ slot = 0x1e, qslot = "c", name = "Bolt Storm", desc = "Every shot fires three bolts side by side.", mod = "spawn" },
	-- Gravity Bomb (all forms through the damage / kill hooks: the blast hook exists only on the base bomb, POWERS81 facts)
	{ slot = 0x2a, qslot = "a", name = "Graviton Crush", desc = "Enemies the blast leaves under 30% health are crushed.",
		fx = { { kind = "execute", below = 0.30 } } },
	{ slot = 0x2a, qslot = "b", name = "Shockwave", desc = "Each blast hit carries on to 3 more enemies within 12 m.",
		fx = { { kind = "chain", n = 3, radius = 12, frac = 0.6 } } },
	{ slot = 0x2a, qslot = "c", name = "Chain Reaction", desc = "Every enemy the bomb kills explodes in a new blast.",
		fx = { { kind = "blast_kill", chance = 1.0 } } },
	-- Pulse Rifle
	{ slot = 0x17, qslot = "a", name = "Headshot", desc = "1 shot in 3 deals double damage.",
		fx = { { kind = "crit", chance = THIRD, mult = 2 } } },
	{ slot = 0x17, qslot = "b", name = "Executioner", desc = "A hit on an enemy under 40% health kills it.",
		fx = { { kind = "execute", below = 0.40 } } },
	{ slot = 0x17, qslot = "c", name = "Overpenetration", desc = "Each hit also strikes the 3 enemies behind it at full damage.",
		fx = { { kind = "chain", n = 3, radius = 12, frac = 1.0 } } },
	-- Chopper
	{ slot = 0x16, qslot = "a", name = "Serrated Edge", desc = "Blades make enemies bleed for 3 seconds.",
		fx = { { kind = "burn", dps = 1.0, secs = 3 } } },
	{ slot = 0x16, qslot = "b", name = "Ricochet", desc = "Each blade hit bounces to 2 more enemies nearby.",
		fx = { { kind = "chain", n = 2, radius = 10, frac = 0.7 } } },
	{ slot = 0x16, qslot = "c", name = "Blade Storm", desc = "1 hit in 3 deals triple damage.",
		fx = { { kind = "crit", chance = THIRD, mult = 3 } } },
	-- Shield Charger
	{ slot = 0x2d, qslot = "a", name = "Static Discharge", desc = "Barrier hits arc to 2 enemies nearby.",
		fx = { { kind = "chain", n = 2, radius = 8, frac = 0.5 } } },
	{ slot = 0x2d, qslot = "b", name = "Life Field", desc = "Enemies the barrier kills restore nanotech.",
		fx = { { kind = "leech", chance = 0.5, hp = 1 } } },
	{ slot = 0x2d, qslot = "c", name = "Overload", desc = "Enemies the barrier kills explode.",
		fx = { { kind = "blast_kill", chance = 1.0 } } },
	-- Blitz Gun
	{ slot = 0x1a, qslot = "a", name = "Point Blank", desc = "1 hit in 4 deals double damage.",
		fx = { { kind = "crit", chance = 0.25, mult = 2 } } },
	{ slot = 0x1a, qslot = "b", name = "Incendiary Shells", desc = "Hits set enemies on fire for 4 seconds.",
		fx = { { kind = "burn", dps = 2, secs = 4 } } },
	{ slot = 0x1a, qslot = "c", name = "Flak Burst", desc = "Half the enemies the gun kills explode.",
		fx = { { kind = "blast_kill", chance = 0.5 } } },
	-- Miniturret
	{ slot = 0x29, qslot = "a", name = "Salvage", desc = "1 in 4 turret kills drops a 5x bolt jackpot.",
		fx = { { kind = "jackpot", chance = 0.25 } } },
	{ slot = 0x29, qslot = "b", name = "Linked Fire", desc = "Turret hits jump to 2 more enemies.",
		fx = { { kind = "chain", n = 2, radius = 10, frac = 0.6 } } },
	{ slot = 0x29, qslot = "c", name = "Overclock", desc = "1 turret hit in 3 deals triple damage.",
		fx = { { kind = "crit", chance = THIRD, mult = 3 } } },
	-- Sheepinator (morph hook + new-sheep poll, powers_sheep.luau)
	{ slot = 0x10, qslot = "a", name = "Flock", desc = "Each sheep you make turns its nearest neighbour (8 m) into a sheep too.",
		mod = "sheep" },
	{ slot = 0x10, qslot = "b", name = "Golden Fleece", desc = "Every sheep you make pays 100 bolts and 1 Raritanium Shard.", mod = "sheep" },
	{ slot = 0x10, qslot = "c", name = "Stampede", desc = "Each sheep you make turns every enemy within 15 m into a sheep.",
		mod = "sheep" },
	-- Spiderbot
	{ slot = 0x20, qslot = "a", name = "Scavenger", desc = "Spiderbot kills give a Raritanium Shard.",
		fx = { { kind = "gizmo_kill", chance = 1.0, n = 1 } } },
	{ slot = 0x20, qslot = "b", name = "Payload", desc = "Enemies the Spiderbot kills explode.",
		fx = { { kind = "blast_kill", chance = 1.0 } } },
	{ slot = 0x20, qslot = "c", name = "Hive Mind", desc = "Each Spiderbot hit spreads to 4 enemies nearby.",
		fx = { { kind = "chain", n = 4, radius = 10, frac = 0.8 } } },
	-- Seeker Gun
	{ slot = 0x18, qslot = "a", name = "Lock-On", desc = "1 seeker in 3 deals double damage.",
		fx = { { kind = "crit", chance = THIRD, mult = 2 } } },
	{ slot = 0x18, qslot = "b", name = "Shrapnel", desc = "Each seeker hit also hurts 2 enemies nearby.",
		fx = { { kind = "chain", n = 2, radius = 8, frac = 0.5 } } },
	{ slot = 0x18, qslot = "c", name = "Cluster Seekers", desc = "Enemies the seekers kill explode.",
		fx = { { kind = "blast_kill", chance = 1.0 } } },
	-- Synthenoid
	{ slot = 0x1f, qslot = "a", name = "Field Medic", desc = "Synthenoid kills may restore nanotech.",
		fx = { { kind = "leech", chance = 0.3, hp = 1 } } },
	{ slot = 0x1f, qslot = "b", name = "Coordinated Strike", desc = "Synthenoid hits jump to 2 more enemies.",
		fx = { { kind = "chain", n = 2, radius = 10, frac = 0.6 } } },
	{ slot = 0x1f, qslot = "c", name = "Commander", desc = "Synthenoid hits finish enemies under 35% health.",
		fx = { { kind = "execute", below = 0.35 } } },
	-- Lava Gun (A on both forms; B / C on the Meteor Gun's blob, powers_spawn.luau)
	{ slot = 0x1d, qslot = "a", name = "Burning", desc = "Lava sets enemies on fire for 4 seconds.",
		fx = { { kind = "burn", dps = 2, secs = 4 } } },
	{ slot = 0x1d, qslot = "b", name = "Meteor Shower", desc = "Every meteor splits into three.", mod = "spawn" },
	{ slot = 0x1d, qslot = "c", name = "Meteor Rain",
		desc = "Every shot also calls three meteors down from the sky onto the target.", mod = "spawn" },
	-- Bouncer
	{ slot = 0x25, qslot = "a", name = "More Bomblets", desc = "The bomb bursts into more bomblets.", mod = "spawn" },
	{ slot = 0x25, qslot = "b", name = "Second Burst", desc = "The burst goes off again half a second later.", mod = "spawn" },
	{ slot = 0x25, qslot = "c", name = "Bomb Rain", desc = "Twelve more bomblets rain down in a wide ring.", mod = "spawn" },
	-- Plasma Coil
	{ slot = 0x1c, qslot = "a", name = "Plasma Splash", desc = "Each hit splashes 3 enemies nearby.",
		fx = { { kind = "chain", n = 3, radius = 6, frac = 0.4 } } },
	{ slot = 0x1c, qslot = "b", name = "Meltdown", desc = "Hits finish enemies under 35% health.",
		fx = { { kind = "execute", below = 0.35 } } },
	{ slot = 0x1c, qslot = "c", name = "Supercharge", desc = "Every enemy the coil kills explodes.",
		fx = { { kind = "blast_kill", chance = 1.0 } } },
	-- Hoverbomb
	{ slot = 0x19, qslot = "a", name = "Proximity Charge", desc = "1 blast hit in 3 deals double damage.",
		fx = { { kind = "crit", chance = THIRD, mult = 2 } } },
	{ slot = 0x19, qslot = "b", name = "Shockwave Mine", desc = "Each blast hit carries to 3 more enemies.",
		fx = { { kind = "chain", n = 3, radius = 10, frac = 0.6 } } },
	{ slot = 0x19, qslot = "c", name = "Chain Reaction", desc = "Every enemy the mine kills explodes.",
		fx = { { kind = "blast_kill", chance = 1.0 } } },
	-- Minirocket Tube
	{ slot = 0x1b, qslot = "a", name = "Twin Salvo", desc = "Every shot fires two more rockets side by side.", mod = "spawn" },
	{ slot = 0x1b, qslot = "b", name = "Echo Salvo", desc = "Every shot fires again a moment later.", mod = "spawn" },
	{ slot = 0x1b, qslot = "c", name = "Missile Rain",
		desc = "Every shot also launches four rockets from above Ratchet's head that home in on the target.", mod = "spawn" },
	-- Clank Zapper
	{ slot = 0x09, qslot = "a", name = "Overcharge", desc = "1 zap in 3 deals double damage.",
		fx = { { kind = "crit", chance = THIRD, mult = 2 } } },
	{ slot = 0x09, qslot = "b", name = "Arc Zap", desc = "Zaps arc to 2 enemies nearby.",
		fx = { { kind = "chain", n = 2, radius = 8, frac = 0.6 } } },
	{ slot = 0x09, qslot = "c", name = "Battery Drain", desc = "Zap kills restore nanotech.",
		fx = { { kind = "leech", chance = 1.0, hp = 1 } } },
	-- Bomb Glove
	{ slot = 0x0c, qslot = "a", name = "Demolition", desc = "1 bomb hit in 3 deals 2.5x damage.",
		fx = { { kind = "crit", chance = THIRD, mult = 2.5 } } },
	{ slot = 0x0c, qslot = "b", name = "Scrap Bonus", desc = "Half of your bomb kills drop a 5x bolt jackpot.",
		fx = { { kind = "jackpot", chance = 0.5 } } },
	{ slot = 0x0c, qslot = "c", name = "Chain Reaction", desc = "Every enemy a bomb kills explodes.",
		fx = { { kind = "blast_kill", chance = 1.0 } } },
	-- Visibomb Gun
	{ slot = 0x0e, qslot = "a", name = "Precision Strike", desc = "Half the missile hits deal double damage.",
		fx = { { kind = "crit", chance = 0.5, mult = 2 } } },
	{ slot = 0x0e, qslot = "b", name = "Bunker Buster", desc = "Missile hits finish enemies under 50% health.",
		fx = { { kind = "execute", below = 0.50 } } },
	{ slot = 0x0e, qslot = "c", name = "Payload Burst", desc = "Every enemy the missile kills explodes.",
		fx = { { kind = "blast_kill", chance = 1.0 } } },
	-- Decoy Glove (powers_decoy.luau; B / C fall back to the fx kinds of POWERS81.md when the module does not run them)
	{ slot = 0x11, qslot = "a", name = "Hologram Heal",
		desc = "While your decoy stands, Ratchet regains 1 nanotech every 4 seconds.", mod = "decoy" },
	{ slot = 0x11, qslot = "b", name = "Booby Trap", desc = "Enemies the decoy kills explode.", mod = "decoy",
		fx = { { kind = "blast_kill", chance = 1.0 } } },
	{ slot = 0x11, qslot = "c", name = "Decoy Bounty", desc = "Enemies the decoy kills give 2 Raritanium Shards.", mod = "decoy",
		fx = { { kind = "gizmo_kill", chance = 1.0, n = 2 } } },
	-- Tesla Claw
	{ slot = 0x12, qslot = "a", name = "Arc Lightning", desc = "The arc jumps to 1 more enemy.",
		fx = { { kind = "chain", n = 1, radius = 8, frac = 0.6 } } },
	{ slot = 0x12, qslot = "b", name = "Static Burn", desc = "Shocked enemies keep burning for 3 seconds.",
		fx = { { kind = "burn", dps = 1.5, secs = 3 } } },
	{ slot = 0x12, qslot = "c", name = "Thunderstorm", desc = "The arc jumps to 5 more enemies at full power.",
		fx = { { kind = "chain", n = 5, radius = 15, frac = 1.0 } } },
	-- Walloper
	{ slot = 0x35, qslot = "a", name = "Haymaker", desc = "1 punch in 3 deals triple damage.",
		fx = { { kind = "crit", chance = THIRD, mult = 3 } } },
	{ slot = 0x35, qslot = "b", name = "Lamb Chop", desc = "1 punch in 4 turns the enemy into a sheep.",
		fx = { { kind = "sheep", chance = 0.25 } } },
	{ slot = 0x35, qslot = "c", name = "Earthquake", desc = "Each punch shakes 6 enemies nearby.",
		fx = { { kind = "chain", n = 6, radius = 10, frac = 0.8 } } },
	-- Zodiac
	{ slot = 0x2b, qslot = "a", name = "Star Bounty", desc = "1 in 4 Zodiac kills drops a 5x bolt jackpot.",
		fx = { { kind = "jackpot", chance = 0.25 } } },
	{ slot = 0x2b, qslot = "b", name = "Constellation", desc = "Zodiac kills give 2 Raritanium Shards.",
		fx = { { kind = "gizmo_kill", chance = 1.0, n = 2 } } },
	{ slot = 0x2b, qslot = "c", name = "Cosmic Mend", desc = "Every Zodiac kill restores nanotech.",
		fx = { { kind = "leech", chance = 1.0, hp = 1 } } },
	-- RYNO II
	{ slot = 0x2c, qslot = "a", name = "Spread Fire", desc = "Each rocket hit splashes 2 enemies nearby.",
		fx = { { kind = "chain", n = 2, radius = 8, frac = 0.5 } } },
	{ slot = 0x2c, qslot = "b", name = "Overkill", desc = "1 hit in 3 deals triple damage.",
		fx = { { kind = "crit", chance = THIRD, mult = 3 } } },
	{ slot = 0x2c, qslot = "c", name = "Armageddon", desc = "Every enemy the RYNO kills explodes.",
		fx = { { kind = "blast_kill", chance = 1.0 } } },
}
M.COUNT = #LIST

local api = nil
local ready_of = {} -- [slot .. qslot] = bool
local entry_of = {} -- [slot .. qslot] = LIST entry
local runner_of = {} -- [slot .. qslot] = "spawn" | "sheep" | "decoy" | "fx" | nil (not ready)
local cell_of = {} -- [slot .. qslot] = grid cell index of that "?" cell, or false
local frames = {} -- { { name, fn, fails } }: the modules' on_frame

local function log(msg) if api ~= nil then pcall(api.log, msg) end end
local function key(slot, qslot) return tostring(slot) .. qslot end
local function short(err) return string.sub(tostring(err), 1, 100) end

function M.ready(slot, qslot) return ready_of[key(slot, qslot)] == true end

-- The "?" cells of one weapon for the screen: { { i, qslot, name, desc, ready } }; desc of a power that cannot run = NEEDS.
function M.list(slot)
	local out = {}
	local g = economy.grid(slot)
	if g == nil then return out end
	for i, c in ipairs(g.cells) do
		if c.kind == "Q" then
			local e = entry_of[key(slot, c.qslot)]
			if e ~= nil then
				local ready = M.ready(slot, c.qslot)
				table.insert(out, { i = i, qslot = c.qslot, name = e.name, desc = (ready and e.desc) or NEEDS, ready = ready })
			end
		end
	end
	return out
end

-- Is the "?" cell qslot of the weapon owned (and its power ready)? No held-weapon test: bombs, mines and helpers hit after a weapon
-- switch. Never errors.
local function owned_on(slot, qslot)
	local ok, r = pcall(function()
		local k = key(slot, qslot)
		if ready_of[k] ~= true then return false end
		local i = cell_of[k]
		if i == nil then
			local g = economy.grid(slot)
			if g == nil then return false end
			i = false
			for ci, c in ipairs(g.cells) do
				if c.kind == "Q" and c.qslot == qslot then
					i = ci
					break
				end
			end
			cell_of[k] = i
		end
		if not i then return false end
		local o = economy.owned(slot)
		return o ~= nil and o[i] == true
	end)
	return ok and r == true
end
M.owned_on = owned_on

-- Every tick (main's dispatch): the modules' on_frame (powers_fx takes its own omni.on_frame).
function M.on_frame(t)
	for _, f in ipairs(frames) do
		local ok, err = pcall(f.fn, t)
		if not ok then
			f.fails += 1
			if f.fails <= 3 then log("powers: " .. f.name .. ".on_frame failed (" .. short(err) .. ")") end
		end
	end
end

-- Setup ---------------------------------------------------------------------------------------------------------------------------
-- A weapon module: require + setup with pcall. Returns its ready set (nil when it is missing or failed).
local function setup_module(m)
	local ok, X = pcall(require, m.file)
	if not ok or type(X) ~= "table" then
		log("powers: " .. m.file .. " not loaded (" .. short(X) .. ")")
		return nil
	end
	if type(X.setup) ~= "function" then
		log("powers: " .. m.file .. " has no setup")
		return nil
	end
	local oks, r = pcall(X.setup, api, owned_on)
	if not oks then
		log("powers: " .. m.file .. " setup failed (" .. short(r) .. ")")
		return nil
	end
	if type(X.on_frame) == "function" then table.insert(frames, { name = m.file, fn = X.on_frame, fails = 0 }) end
	local ready = (type(r) == "table" and r) or {}
	local okt, text = pcall(function() return X.TEXT end)
	if okt and type(text) == "table" then
		for k, t in pairs(text) do
			local e = entry_of[k]
			if e ~= nil and e.mod == m.name and ready[k] == true and type(t) == "table" then
				if type(t.name) == "string" and t.name ~= "" then e.name = t.name end
				if type(t.desc) == "string" and t.desc ~= "" then e.desc = t.desc end
			end
		end
	end
	return ready
end

-- Runs from main's setup loop (main chunk), where omni.hook is allowed.
function M.setup(a)
	api = a
	for _, e in ipairs(LIST) do entry_of[key(e.slot, e.qslot)] = e end

	-- 1. The weapon modules claim their powers.
	local counts = {} -- [runner] = { ready, of }
	local function count(name, ok)
		local c = counts[name] or { 0, 0 }
		counts[name] = c
		c[2] += 1
		if ok then c[1] += 1 end
	end
	local readies = {}
	for _, m in ipairs(MODS) do readies[m.name] = setup_module(m) end
	for _, e in ipairs(LIST) do
		if e.mod ~= nil then
			local k = key(e.slot, e.qslot)
			local r = readies[e.mod]
			if r ~= nil and r[k] == true then runner_of[k] = e.mod end
		end
	end

	-- 2. The effects engine runs the fx specs of every power no module claimed.
	local okf, fx = pcall(require, "powers_fx")
	if not okf or type(fx) ~= "table" or type(fx.setup) ~= "function" or type(fx.add) ~= "function" or type(fx.can) ~= "function" then
		log("powers: powers_fx not loaded (" .. short(okf and "no setup / add / can" or fx) .. ")")
		fx = nil
	end
	local fx_ok = {} -- [k] = every spec of the entry was taken
	if fx ~= nil then
		for _, e in ipairs(LIST) do
			local k = key(e.slot, e.qslot)
			if runner_of[k] == nil and e.fx ~= nil then
				local all = #e.fx > 0
				for _, spec in ipairs(e.fx) do
					local oka, added = pcall(fx.add, e.slot, e.qslot, spec)
					if not oka or added ~= true then all = false end
				end
				fx_ok[k] = all
			end
		end
		local oks, err = pcall(fx.setup, api, owned_on)
		if not oks then
			log("powers: powers_fx setup failed (" .. short(err) .. ")")
			fx = nil
		end
	end
	if fx ~= nil then
		for _, e in ipairs(LIST) do
			local k = key(e.slot, e.qslot)
			if fx_ok[k] == true then
				local all = true
				for _, spec in ipairs(e.fx) do
					local okc, can = pcall(fx.can, spec.kind)
					if not okc or can ~= true then all = false end
				end
				if all then runner_of[k] = "fx" end
			end
		end
	end

	-- 3. Ready = a runner took it.
	local n, missing = 0, {}
	for _, e in ipairs(LIST) do
		local k = key(e.slot, e.qslot)
		local ok = runner_of[k] ~= nil
		ready_of[k] = ok
		count((e.mod ~= nil and (runner_of[k] or e.mod)) or "fx", ok)
		if ok then
			n += 1
		else
			table.insert(missing, string.format("%02x.%s", e.slot, e.qslot))
		end
	end
	local parts = {}
	for _, name in ipairs({ "spawn", "sheep", "decoy", "fx" }) do
		local c = counts[name]
		if c ~= nil then table.insert(parts, string.format("%s %d/%d", name, c[1], c[2])) end
	end
	log(string.format("powers: %d ready (of %d): %s%s", n, #LIST, table.concat(parts, ", "),
		(#missing > 0 and ("; not ready (" .. NEEDS .. "): " .. table.concat(missing, " "))) or ""))
end

return M
