--!nonstrict
-- Arsenal Mastery 2016 on Ratchet & Clank 1 (build 83, package W): the 45 "?" powers, 15 weapons x A / B / C.
-- Same exported shape as R&C2's powers.luau (ui.luau / economy.luau use it unchanged):
--   M.setup(api)              from main's setup loop (main chunk: omni.hook is allowed only there). api = main's { log, setting }
--                             (+ optional api.economy: the economy module; default require("economy")). Never errors.
--   M.on_frame(t)             every tick (main's dispatch): queued hits / spawns / flashes, polls, kill confirmations.
--   M.on_event(name, a, b)    optional (main's dispatch): refreshes which powers are on.
--   M.ready(slot, qslot)      the power of that "?" cell can run on this exe.
--   M.list(slot)              { { i, qslot, name, desc, ready } } for the grid screen (desc of a power that cannot run = M.NEEDS).
--   M.owned_on(slot, qslot)   the "?" cell is owned (economy.grid / economy.owned) and its power ready. No held-weapon test.
--   M.COUNT, M.NEEDS
--   M.set_slots(map)          optional: { [weapon name] = slot } when the R&C1 grids use other slot numbers than SLOTS below
--                             (call before M.setup). By default the slot of a weapon is taken from require("game").list
--                             (entries with .name / .slot) when that module lists it, else SLOTS (R&C1's item ids).
-- The grid of each weapon needs three cells { kind = "Q", qslot = "a" | "b" | "c" } (as on R&C2).
--
-- How a power runs (every power names its hooks / functions in its own file):
--   r1_powers_fx.luau     on-hit / on-kill kinds through rac1.omni.damage.resolve (crit, execute, burn, chain, blast_kill, leech,
--                         shard, taunt kinds) + rac1.omni.damage.hit_victim (Suck Cannon flings).
--   r1_powers_shots.luau  projectile powers (mini bombs, bigger blasts, twin rockets, homing, twin shots, flames, Doom agents).
--   r1_powers_field.luau  the other weapons (mines, Taunter, Suck Cannon, Walloper, Decoy, Drones, Tesla Claw, Morph-o-Ray).
-- Every binding name is checked with omni.has / a field probe / pcall(omni.fn): a missing one keeps that power "not ready" with one
-- log line, never an error. Handlers run in pcall: one that errors is switched off with one log line, the game's call goes on.
local omni = omni

local M = {}

local NEEDS = "Needs a newer RAC-RS build"
M.NEEDS = NEEDS

-- R&C1 item ids (levels.luau of Arsenal Mastery).
local SLOTS = {
	suck_cannon = 9, bomb_glove = 10, devastator = 11, visibomb = 13, taunter = 14, blaster = 15, pyrocitor = 16, mine_glove = 17,
	walloper = 18, tesla_claw = 19, glove_of_doom = 20, morph_o_ray = 21, ryno = 23, drone_device = 24, decoy = 25,
}
M.SLOTS = SLOTS

-- The list. run = "fx": r1_powers_fx runs the specs; run = "mod": a power file registers it with fw.power{ w, q, ... }.
local LIST = {
	-- Bomb Glove
	{ w = "bomb_glove", q = "a", name = "Cluster Bomb", desc = "Every bomb bursts into 4 mini bombs that blow up a moment later.", run = "mod" },
	{ w = "bomb_glove", q = "b", name = "Big Bang", desc = "Bomb blasts reach 50% further.", run = "mod" },
	{ w = "bomb_glove", q = "c", name = "Chain Reaction", desc = "Every enemy a bomb kills explodes and hurts the enemies around it.",
		run = "fx", fx = { { kind = "blast_kill" } } },
	-- Pyrocitor
	{ w = "pyrocitor", q = "a", name = "Long Flame", desc = "Flames fly 40% further.", run = "mod" },
	{ w = "pyrocitor", q = "b", name = "Wide Fan", desc = "Two more flames beside every stream: a wider fan of fire.", run = "mod" },
	{ w = "pyrocitor", q = "c", name = "Napalm", desc = "Flames set enemies on fire for 3 seconds.", run = "fx",
		fx = { { kind = "burn", dps = 1.0, secs = 3 } } },
	-- Blaster
	{ w = "blaster", q = "a", name = "Seeker Rounds", desc = "Shots fired at nothing turn toward the nearest enemy in front.", run = "mod" },
	{ w = "blaster", q = "b", name = "Twin Shot", desc = "Every shot fires a second bolt beside the first.", run = "mod" },
	{ w = "blaster", q = "c", name = "Ricochet", desc = "Each hit bounces on to 1 more enemy nearby.", run = "fx",
		fx = { { kind = "chain", n = 1, radius = 8, frac = 0.7 } } },
	-- Glove of Doom
	{ w = "glove_of_doom", q = "a", name = "Twin Agents", desc = "Every agent the glove releases brings a twin.", run = "mod" },
	{ w = "glove_of_doom", q = "b", name = "Big Boom", desc = "Agents explode 60% wider.", run = "mod" },
	{ w = "glove_of_doom", q = "c", name = "Scorched Earth", desc = "Agent hits set enemies on fire for 4 seconds.", run = "fx",
		fx = { { kind = "burn", dps = 1.0, secs = 4 } } },
	-- Mine Glove
	{ w = "mine_glove", q = "a", name = "Minefield", desc = "Up to 12 mines stay out at once (the glove alone keeps 8).", run = "mod" },
	{ w = "mine_glove", q = "b", name = "Hunter Mines", desc = "Mines chase enemies three times as far.", run = "mod" },
	{ w = "mine_glove", q = "c", name = "Shrapnel Mines", desc = "Each mine hit also hurts 2 enemies nearby.", run = "fx",
		fx = { { kind = "chain", n = 2, radius = 7, frac = 0.6 } } },
	-- Taunter
	{ w = "taunter", q = "a", name = "Far Taunt", desc = "The taunt reaches 45 m instead of 30 m.", run = "mod" },
	{ w = "taunter", q = "b", name = "Expose", desc = "Taunted enemies take 50% more damage from every weapon.", run = "fx",
		fx = { { kind = "taunt_mult", mult = 1.5 } } },
	{ w = "taunter", q = "c", name = "Death Mark", desc = "A hit that leaves a taunted enemy under 35% health finishes it.", run = "fx",
		fx = { { kind = "taunt_execute", below = 0.35 } } },
	-- Suck Cannon
	{ w = "suck_cannon", q = "a", name = "Big Gut", desc = "The cannon holds 10 enemies instead of 5.", run = "mod" },
	{ w = "suck_cannon", q = "b", name = "Fling Burst", desc = "A flung enemy bursts on impact and hurts the enemies around it.", run = "mod" },
	{ w = "suck_cannon", q = "c", name = "Recycler", desc = "Enemies killed by a flung enemy restore 1 nanotech.", run = "fx",
		fx = { { kind = "leech", chance = 1.0, hp = 1 } } },
	-- Devastator
	{ w = "devastator", q = "a", name = "Auto-Lock", desc = "A rocket fired without a lock takes the nearest enemy in front.", run = "mod" },
	{ w = "devastator", q = "b", name = "Twin Missiles", desc = "Every shot launches two rockets.", run = "mod" },
	{ w = "devastator", q = "c", name = "Shrapnel Warhead", desc = "Every enemy a rocket kills explodes.", run = "fx",
		fx = { { kind = "blast_kill" } } },
	-- Walloper
	{ w = "walloper", q = "a", name = "Shockwave", desc = "Every punch sends a shockwave 4 m around Ratchet.", run = "mod" },
	{ w = "walloper", q = "b", name = "Haymaker", desc = "1 punch in 3 deals triple damage.", run = "fx",
		fx = { { kind = "crit", chance = 1 / 3, mult = 3 } } },
	{ w = "walloper", q = "c", name = "Fire Fists", desc = "Punches set enemies on fire for 3 seconds.", run = "fx",
		fx = { { kind = "burn", dps = 1.5, secs = 3 } } },
	-- Visibomb Gun
	{ w = "visibomb", q = "a", name = "Big Blast", desc = "The missile's blast reaches 35% further.", run = "mod" },
	{ w = "visibomb", q = "b", name = "Split Warhead", desc = "The missile bursts into 4 mini bombs when it explodes.", run = "mod" },
	{ w = "visibomb", q = "c", name = "Bunker Buster", desc = "Missile hits finish enemies under 50% health.", run = "fx",
		fx = { { kind = "execute", below = 0.50 } } },
	-- Decoy Glove
	{ w = "decoy", q = "a", name = "Long Stay", desc = "The decoy stands 50% longer.", run = "mod" },
	{ w = "decoy", q = "b", name = "Booby Trap", desc = "A decoy that enemies destroy blows up and hurts them.", run = "mod" },
	{ w = "decoy", q = "c", name = "Hologram Heal", desc = "While a decoy stands, Ratchet regains 1 nanotech every 6 seconds.", run = "mod" },
	-- Drone Device
	{ w = "drone_device", q = "a", name = "Long Service", desc = "Each drone attacks 50% more times before it is spent.", run = "mod" },
	{ w = "drone_device", q = "b", name = "Overclock", desc = "1 drone hit in 3 deals double damage.", run = "fx",
		fx = { { kind = "crit", chance = 1 / 3, mult = 2 } } },
	{ w = "drone_device", q = "c", name = "Arc Drones", desc = "Each drone hit jumps to 2 more enemies.", run = "fx",
		fx = { { kind = "chain", n = 2, radius = 8, frac = 0.6 } } },
	-- Tesla Claw
	{ w = "tesla_claw", q = "a", name = "Long Reach", desc = "With no enemy in reach, the claw zaps one up to 17 m away.", run = "mod" },
	{ w = "tesla_claw", q = "b", name = "Extra Jump", desc = "The lightning jumps to 1 more enemy.", run = "mod" },
	{ w = "tesla_claw", q = "c", name = "Static Burn", desc = "Shocked enemies keep burning for 3 seconds.", run = "fx",
		fx = { { kind = "burn", dps = 1.0, secs = 3 } } },
	-- Morph-o-Ray
	{ w = "morph_o_ray", q = "a", name = "Quick Morph", desc = "The ray morphs enemies and picks the next target 50% faster.", run = "mod" },
	{ w = "morph_o_ray", q = "b", name = "Golden Fleece", desc = "Every sheep you make pays 100 bolts and 1 Raritanium Shard.", run = "mod" },
	{ w = "morph_o_ray", q = "c", name = "Mutton Bomb", desc = "Sheep you make explode 3 seconds later and hurt the enemies around them.",
		run = "mod" },
	-- R.Y.N.O.
	{ w = "ryno", q = "a", name = "Salvo", desc = "Every shot fires two rockets side by side.", run = "mod" },
	{ w = "ryno", q = "b", name = "Homing", desc = "Rockets fired without a target home in on the nearest enemy in front.", run = "mod" },
	{ w = "ryno", q = "c", name = "Armageddon", desc = "Every enemy the R.Y.N.O. kills explodes.", run = "fx", fx = { { kind = "blast_kill" } } },
}
M.COUNT = #LIST
M.LIST = LIST

local FILES = { "r1_powers_shots", "r1_powers_field" }
local HOOK_PREFIX = "rac1.omni."
local REFRESH_EVERY = 5
local NOTE_LIMIT = 3

local api, economy = nil, nil
local slot_override = nil
local slot_of = {}        -- [weapon] = slot
local entry_of = {}       -- [slot .. q] = LIST entry
local ready_of = {}       -- [slot .. q] = true
local cell_of = {}        -- [slot .. q] = grid cell index or false
local power_of = {}       -- [w .. "." .. q] = registered power (fw.power)
local powers = {}         -- registered powers, in order
local chains = {}         -- [hook key] = { entries }
local raws = {}           -- raw chain entries (fw.take)
local frames = {}         -- { name, fn, fails }
local on_now = {}         -- [w .. "." .. q] = owned and ready (refreshed)
local fx_mod = nil
local tick = 0
local seed = 2463534242
local notes = {}

local function log(msg) if api ~= nil then pcall(api.log, msg) end end
local function key(slot, q) return tostring(slot) .. q end
local function short(err) return string.sub(tostring(err), 1, 120) end

local function has(id)
	local ok, r = pcall(function() return omni.has ~= nil and omni.has(id) == true end)
	return ok and r == true
end

-- Slots --------------------------------------------------------------------------------------------------------------------------
function M.set_slots(map) if type(map) == "table" then slot_override = map end end

local function resolve_slots()
	local from_game = {}
	local okg, game = pcall(require, "game")
	if okg and type(game) == "table" and type(game.list) == "table" then
		for _, wp in ipairs(game.list) do
			if type(wp) == "table" and type(wp.name) == "string" and type(wp.slot) == "number" then from_game[wp.name] = wp.slot end
		end
	end
	for w, s in pairs(SLOTS) do
		slot_of[w] = (slot_override ~= nil and slot_override[w]) or from_game[w] or s
	end
end

-- Ownership ----------------------------------------------------------------------------------------------------------------------
local function owned_raw(slot, q)
	local k = key(slot, q)
	if ready_of[k] ~= true or economy == nil then return false end
	local i = cell_of[k]
	if i == nil then
		local g = economy.grid(slot)
		if g == nil then return false end
		i = false
		for ci, c in ipairs(g.cells) do
			if c.kind == "Q" and c.qslot == q then
				i = ci
				break
			end
		end
		cell_of[k] = i
	end
	if not i then return false end
	local o = economy.owned(slot)
	return o ~= nil and o[i] == true
end

local function owned_on(slot, q)
	local ok, r = pcall(owned_raw, slot, q)
	return ok and r == true
end
M.owned_on = owned_on

function M.ready(slot, q) return ready_of[key(slot, q)] == true end

function M.list(slot)
	local out = {}
	if economy == nil then return out end
	local okg, g = pcall(economy.grid, slot)
	if not okg or g == nil then return out end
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

local function refresh()
	for _, e in ipairs(LIST) do
		local s = slot_of[e.w]
		on_now[e.w .. "." .. e.q] = s ~= nil and owned_on(s, e.q)
	end
end

-- The framework the power files use ----------------------------------------------------------------------------------------------
local fw = {}
M.fw = fw

function fw.rnd()
	seed = (seed * 1664525 + 1013904223) % 4294967296
	return seed / 4294967296
end
function fw.tick() return tick end
function fw.log(text) log(text) end
function fw.note(k, text)
	local n = (notes[k] or 0) + 1
	notes[k] = n
	if n <= NOTE_LIMIT then log("power " .. k .. ": " .. text) end
end
fw.has = has
function fw.on(w, q) return on_now[w .. "." .. q] == true end
function fw.slot(w) return slot_of[w] end
function fw.economy() return economy end

fw.tps = 60
function fw.secs(s) return math.max(1, math.floor(s * fw.tps + 0.5)) end

function fw.hero()
	local ok, v = pcall(function() return omni.fields.omni.hero.moby end)
	if ok and type(v) == "number" then return v end
	return 0
end
function fw.held_moby()
	local ok, v = pcall(function() return omni.fields.omni.hero.held_moby end)
	if ok and type(v) == "number" then return v end
	return 0
end
function fw.held_class()
	local h = fw.held_moby()
	if h == 0 then return -1 end
	local m = omni.struct("moby", h)
	return (m ~= nil and m.class) or -1
end
function fw.hero_pos()
	local p = omni.fields.hero.position
	return p.x, p.y, p.z
end
-- Unit forward vector of Ratchet in the ground plane (hero.facing: atan2-style heading, Arsenal Mastery measured it).
function fw.forward()
	local f = omni.fields.hero.facing
	return math.cos(f), math.sin(f)
end

local field_known = {}
function fw.has_field(st, field)
	local k = st .. "." .. field
	if field_known[k] == nil then
		local ok, err = pcall(omni.struct_set, st, nil, field, 0)
		field_known[k] = ok or string.find(tostring(err), "read-only", 1, true) ~= nil
	end
	return field_known[k]
end

local fn_cache = {}
-- A game function (or a hook point run through omni.fn), or nil. Cached; a failed lookup is remembered.
function fw.fn(name, sig)
	local k = name .. "|" .. tostring(sig)
	local f = fn_cache[k]
	if f == nil then
		local ok, r
		if sig ~= nil then ok, r = pcall(omni.fn, name, sig) else ok, r = pcall(omni.fn, name) end
		f = (ok and r ~= nil) and r or false
		fn_cache[k] = f
	end
	return f or nil
end

function fw.component(addr)
	local m = omni.struct("moby", addr)
	if m == nil or m.pvar == 0 then return nil end
	local p0 = omni.struct("pvar0", m.pvar)
	if p0 == nil or p0.component == 0 then return nil end
	return omni.struct("component", p0.component)
end

function fw.alive(addr)
	if addr == nil or addr == 0 then return false end
	local ok, c = pcall(fw.component, addr)
	if not ok or c == nil then return true end
	return c.health > 0
end

function fw.aim_point(addr)
	local m = omni.struct("moby", addr)
	local h = 0.5
	local ok, c = pcall(fw.component, addr)
	if ok and c ~= nil and c.aim_height ~= nil and c.aim_height == c.aim_height then h = c.aim_height end
	return m.x, m.y, m.z + h
end

-- Living enemies near (x, y, z): list of { a, d } sorted by distance, at most max, without the ones in `skip` ({ [moby] = true }).
function fw.enemies_near(x, y, z, radius, max, skip)
	local out = {}
	local list = omni.mobys{ near = { x, y, z }, radius = radius, max = (max or 8) + 4, enemy = true }
	for _, a in ipairs(list) do
		if (skip == nil or not skip[a]) and fw.alive(a) then
			local m = omni.struct("moby", a)
			if m ~= nil then
				local d = math.sqrt((m.x - x) ^ 2 + (m.y - y) ^ 2 + (m.z - z) ^ 2)
				if d <= radius then table.insert(out, { a = a, d = d }) end
			end
		end
	end
	table.sort(out, function(p, q) return p.d < q.d end)
	while #out > (max or 8) do table.remove(out) end
	return out
end

-- Nearest living enemy (Arsenal Mastery's helper). opts.cone with opts.fx/fy/fz, opts.los, opts.max. Returns moby, distance or 0, 0.
function fw.nearest_enemy(x, y, z, radius, opts)
	opts = opts or {}
	local list = omni.mobys{ near = { x, y, z }, radius = radius, max = opts.max or 8, enemy = true }
	for _, a in ipairs(list) do
		if fw.alive(a) then
			local ex, ey, ez = fw.aim_point(a)
			local dx, dy, dz = ex - x, ey - y, ez - z
			local d = math.sqrt(dx * dx + dy * dy + dz * dz)
			local ok = d > 0.01
			if ok and opts.cone then
				local fx, fy, fz = opts.fx or 0, opts.fy or 0, opts.fz or 0
				ok = (dx * fx + dy * fy + dz * fz) / d >= opts.cone
			end
			if ok and opts.los and omni.raycast ~= nil then
				local hit, hx, hy, hz = omni.raycast(x, y, z, ex, ey, ez)
				if hit then ok = math.sqrt((hx - x) ^ 2 + (hy - y) ^ 2 + (hz - z) ^ 2) >= d - 1.5 end
			end
			if ok then return a, d end
		end
	end
	return 0, 0
end

-- Attacker classes per weapon (Arsenal Mastery power.luau): projectiles / held objects / helpers, and the held weapon's class.
fw.ATTACKER = {
	[121] = "bomb_glove", [192] = "bomb_glove", [74] = "mine_glove", [190] = "mine_glove", [305] = "blaster", [168] = "blaster",
	[457] = "ryno", [454] = "ryno", [186] = "glove_of_doom", [230] = "glove_of_doom", [229] = "glove_of_doom",
	[172] = "visibomb", [163] = "visibomb", [153] = "devastator", [157] = "devastator", [176] = "pyrocitor", [177] = "tesla_claw",
	[180] = "walloper", [175] = "taunter", [185] = "morph_o_ray", [562] = "decoy", [203] = "decoy", [1900] = "decoy",
	[849] = "suck_cannon", [483] = "drone_device", [479] = "drone_device",
}
fw.HELD = {
	[849] = "suck_cannon", [192] = "bomb_glove", [157] = "devastator", [163] = "visibomb", [175] = "taunter", [168] = "blaster",
	[176] = "pyrocitor", [190] = "mine_glove", [180] = "walloper", [177] = "tesla_claw", [229] = "glove_of_doom",
	[185] = "morph_o_ray", [454] = "ryno", [483] = "drone_device", [562] = "decoy",
}
local HELD_OF = {}
for c, w in pairs(fw.HELD) do HELD_OF[w] = c end
fw.HELD_OF = HELD_OF

-- A moby to post a hit of weapon w with, so the hit counts for w (Arsenal Mastery-style attribution: the attacker's class, or the
-- held weapon when Ratchet is the attacker): `pref` when it still is a moby of one of w's classes, else the held weapon moby when it
-- is w, else Ratchet. Returns moby, class.
function fw.attacker_for(w, pref)
	if pref ~= nil and pref ~= 0 then
		local m = omni.struct("moby", pref)
		if m ~= nil and fw.ATTACKER[m.class] == w then return pref, m.class end
	end
	local h = fw.held_moby()
	if h ~= 0 then
		local m = omni.struct("moby", h)
		if m ~= nil and m.class == HELD_OF[w] then return h, m.class end
	end
	return fw.hero(), HELD_OF[w] or 0
end

-- Hits through the game's own path (hit_desc_build + hit_ring_write; Arsenal Mastery perks/hitpath.luau). Queued and posted between
-- two ticks by M.on_frame, so the victim reads it in its next prestep and rac1.omni.damage.resolve scores it like any hit (XP, level
-- power, kills, rewards). fw.ours(victim) = we posted a hit on it in the last 2 ticks (the fx engine then runs no on-hit kind for that
-- hit: a chain never chains again).
local HIT_SIZE, HIT_DIR = 96, 64
local hits, ours = {}, {}
local posted = {} -- [victim] = list of { weapon name, tick, damage }: the hits we posted (r1_xp credits a hit of equal strength to the power's weapon, b84 G m1, b85 M m2)
local hit_dead = false
local MAX_HITS = 64
function fw.hit(victim, damage, attacker, mask, dx, dy, dz, aclass)
	if hit_dead or victim == nil or victim == 0 or not (damage > 0) or #hits >= MAX_HITS then return false end
	table.insert(hits, { victim = victim, damage = damage, attacker = attacker or 0, mask = mask or 0x10000, dx = dx or 0, dy = dy or 0,
		dz = dz or 0, k2 = aclass or 0 })
	return true
end
function fw.ours(victim)
	local t = ours[victim]
	return t ~= nil and tick - t <= 2
end
-- The weapon (name) a hit we posted on `victim` in the last 2 ticks belongs to, else nil. Used for hits whose attacker is Ratchet
-- (the power's weapon is not the one in hand: burns, delayed bombs, chains of a spent projectile). `strength` = the hit queue entry's
-- strength: only a hit of the posted damage counts, so the player's own wrench / held-weapon hit on the same victim in the window does
-- not (b85 M m2; the queue entry has no attacker_class field to compare, the strength is the posted hit's identity).
function fw.posted_weapon(victim, strength)
	local list = posted[victim]
	if list == nil or type(strength) ~= "number" then return nil end
	for i = #list, 1, -1 do
		local p = list[i]
		if tick - p[2] <= 2 and math.abs(p[3] - strength) <= 1e-4 * math.max(1, math.abs(p[3])) then return p[1] end
	end
	return nil
end
function M.posted_weapon(victim, strength) return fw.posted_weapon(victim, strength) end
function fw.can_hit()
	return not hit_dead and fw.fn("hit_desc_build") ~= nil and fw.fn("hit_ring_write") ~= nil and fw.has_field("vec4", "w")
		and fw.has_field("hit_desc", "attacker_class")
end

local function flush_hits()
	if #hits == 0 then return end
	local q = hits
	hits = {}
	local build, post = fw.fn("hit_desc_build"), fw.fn("hit_ring_write")
	if build == nil or post == nil then
		hit_dead = true
		log("powers: hit_desc_build / hit_ring_write are not available: extra hits are off")
		return
	end
	for _, h in ipairs(q) do
		if fw.alive(h.victim) then
			local ok, err = pcall(function()
				omni.with_stack(HIT_SIZE, function(a)
					local d = a + HIT_DIR
					omni.struct_set("vec4", d, "x", h.dx)
					omni.struct_set("vec4", d, "y", h.dy)
					omni.struct_set("vec4", d, "z", h.dz)
					omni.struct_set("vec4", d, "w", 0.0)
					build(h.damage, a, h.attacker, h.mask, d)
					omni.struct_set("hit_desc", a, "type", 5)
					omni.struct_set("hit_desc", a, "strength_class", 1)
					omni.struct_set("hit_desc", a, "attacker_class", h.k2)
					post(h.victim, a)
				end)
			end)
			if ok then
				ours[h.victim] = tick
				local list = posted[h.victim]
				if list == nil then
					list = {}
					posted[h.victim] = list
				end
				for i = #list, 1, -1 do
					if tick - list[i][2] > 2 then table.remove(list, i) end
				end
				table.insert(list, { fw.ATTACKER[h.k2], tick, h.damage })
			else
				hit_dead = true
				log("powers: posting a hit failed (" .. short(err) .. "): extra hits are off")
				return
			end
		end
	end
end

-- The game's blast flash (glow_flare_spawn, class 1192: size, owner, position, base, life, r, g, b, alpha; bomb values size 3-4, life
-- 13-24, colour 0x7f 0x3f 0, alpha 0x30). Queued, made between ticks. Looks only: a failure switches flashes off, the damage stays.
local flashes, flash_dead = {}, false
function fw.flash(x, y, z, size, life, r, g, b, alpha)
	if flash_dead or #flashes >= 16 then return end
	table.insert(flashes, { x, y, z, size or 3.5, life or 18, r or 0x7f, g or 0x3f, b or 0, alpha or 0x30 })
end
local function flush_flashes()
	if #flashes == 0 then return end
	local q = flashes
	flashes = {}
	local f = fw.fn("glow_flare_spawn")
	if f == nil then
		flash_dead = true
		return
	end
	local owner = fw.hero()
	for _, e in ipairs(q) do
		local ok, err = pcall(function()
			omni.with_stack(32, function(a)
				for _, p in ipairs({ a, a + 16 }) do
					omni.struct_set("vec4", p, "x", e[1])
					omni.struct_set("vec4", p, "y", e[2])
					omni.struct_set("vec4", p, "z", e[3])
					omni.struct_set("vec4", p, "w", 1.0)
				end
				f(e[4], owner, a, a + 16, e[5], e[6], e[7], e[8], e[9])
			end)
		end)
		if not ok then
			flash_dead = true
			log("powers: glow_flare_spawn failed (" .. short(err) .. "): flashes off (damage unchanged)")
			return
		end
	end
end

-- An area blast: the game's flash + one hit on every living enemy within radius (skip = { [moby] = true }). Returns enemies hit.
function fw.blast(x, y, z, radius, damage, w, pref, skip)
	fw.flash(x, y, z, 3.5, 18)
	local atk, acls = fw.attacker_for(w, pref)
	local n = 0
	for _, e in ipairs(fw.enemies_near(x, y, z + 0.5, radius, 12, skip)) do
		local m = omni.struct("moby", e.a)
		local dx, dy = m.x - x, m.y - y
		local l = math.sqrt(dx * dx + dy * dy)
		if l < 0.01 then dx, dy, l = 0, 1, 1 end
		if fw.hit(e.a, damage, atk, 0x10000, dx / l, dy / l, 0, acls) then n += 1 end
	end
	return n
end

-- Dotted lines (chain arcs, zaps) drawn for a few ticks through omni.draw. Looks only.
local lines = {}
function fw.line(x1, y1, z1, x2, y2, z2, ticks, color)
	if #lines >= 24 then return end
	table.insert(lines, { x1, y1, z1, x2, y2, z2, tick + (ticks or 3), color or 0x80E0FFFF })
end
local line_dead = false
local function draw_lines()
	if #lines == 0 or line_dead then return end
	local ok, err = pcall(function()
		local d = omni.draw
		local keep = {}
		for _, l in ipairs(lines) do
			if tick <= l[7] then
				table.insert(keep, l)
				local ax, ay, af = d.world_to_screen(l[1], l[2], l[3])
				local bx, by, bf = d.world_to_screen(l[4], l[5], l[6])
				if ax ~= nil and bx ~= nil and af and bf then
					local dx, dy = bx - ax, by - ay
					local n = math.max(1, math.floor(math.sqrt(dx * dx + dy * dy) / 6))
					for i = 0, n do
						local f = i / n
						d.rect(ax + dx * f - 1, ay + dy * f - 1, 2, 2, l[8])
					end
				end
			end
		end
		lines = keep
	end)
	if not ok then
		line_dead = true
		lines = {}
		log("powers: line drawing off (" .. short(err) .. ")")
	end
end

-- Registers one power of a power file.
--   def = { w, q, hooks = { [key without "rac1.omni."] = fn(nxt, ...) }, on_tick = fn(t), needs = { "struct.field" },
--           fns = { "create_moby", ... }, fields = { function() return omni.fields... end } (probes that must not error) }
-- A handler runs only while fw.on(w, q). nxt(...) = the next handler / the game's function: call it (zero, one or more times) and
-- return what the game's function returns.
function fw.power(def)
	local e = { w = def.w, q = def.q, hooks = def.hooks or {}, on_tick = def.on_tick, usable = true, why = nil, failed = false }
	local id = e.w .. "." .. e.q
	for _, need in ipairs(def.needs or {}) do
		local st, field = string.match(need, "^([%w_]+)%.([%w_]+)$")
		if st == nil or not fw.has_field(st, field) then
			e.usable, e.why = false, "no binding field " .. need
			break
		end
	end
	if e.usable then
		for _, name in ipairs(def.fns or {}) do
			if fw.fn(name) == nil then
				e.usable, e.why = false, "no game function " .. name
				break
			end
		end
	end
	if e.usable then
		for _, probe in ipairs(def.fields or {}) do
			local ok = pcall(probe)
			if not ok then
				e.usable, e.why = false, "a binding field is missing"
				break
			end
		end
	end
	if e.usable then
		for k, _ in pairs(e.hooks) do
			if not has(HOOK_PREFIX .. k) then
				e.usable, e.why = false, "no hook " .. HOOK_PREFIX .. k
				break
			end
		end
	end
	e.on_fn = function() return e.usable and not e.failed and on_now[id] == true end
	if e.usable then
		for k, fn in pairs(e.hooks) do
			chains[k] = chains[k] or {}
			table.insert(chains[k], { fn = fn, on_fn = e.on_fn, owner = e, name = id })
		end
	end
	power_of[id] = e
	table.insert(powers, e)
	return e
end

-- A raw chain entry (the fx engine, the mini bombs' own blast scaling, pass-throughs that make omni.fn on a hook point work):
-- fn(nxt, ...) runs while on_fn() is true. Returns false when the hook point is missing.
function fw.take(k, name, fn, on_fn)
	if not has(HOOK_PREFIX .. k) then return false end
	chains[k] = chains[k] or {}
	local e = { fn = fn, on_fn = on_fn or function() return true end, name = name }
	table.insert(chains[k], e)
	table.insert(raws, e)
	return true
end

-- An on-frame function of a power file (runs every tick, also while no power is on; it tests fw.on itself).
function fw.frame(name, fn) table.insert(frames, { name = name, fn = fn, fails = 0 }) end

-- Dispatch ----------------------------------------------------------------------------------------------------------------------
local function run(k, list, i, original, ...)
	while i <= #list do
		local e = list[i]
		if not e.failed and e.on_fn() then break end
		i += 1
	end
	if i > #list then return original(...) end
	local e = list[i]
	local called = false
	local function nxt(...)
		called = true
		return run(k, list, i + 1, original, ...)
	end
	local ok, r = pcall(e.fn, nxt, ...)
	if ok then return r end
	e.failed = true
	if e.owner ~= nil then e.owner.failed = true end
	log("powers: " .. e.name .. " on " .. k .. " failed (" .. short(r) .. "), switched off")
	if called then return nil end
	return run(k, list, i + 1, original, ...)
end

local function install()
	if type(omni.hook) ~= "function" then
		log("powers: no omni.hook in this loader: no power hooks")
		return
	end
	for k, list in pairs(chains) do
		local id = HOOK_PREFIX .. k
		local ok, err = pcall(omni.hook, id, function(original, ...) return run(k, list, 1, original, ...) end)
		if not ok then
			log("powers: cannot hook " .. id .. " (" .. short(err) .. ")")
			for _, e in ipairs(list) do
				e.failed = true
				if e.owner ~= nil then e.owner.failed = true end
			end
		end
	end
end

-- Frame -------------------------------------------------------------------------------------------------------------------------
function M.on_frame(t)
	tick = t
	if t % REFRESH_EVERY == 0 then refresh() end
	for _, e in ipairs(powers) do
		if e.on_tick ~= nil and e.on_fn() then
			local ok, err = pcall(e.on_tick, t)
			if not ok then
				e.failed = true
				log("powers: " .. e.w .. "." .. e.q .. " tick failed (" .. short(err) .. "), switched off")
			end
		end
	end
	for _, f in ipairs(frames) do
		if f.fails < 8 then
			local ok, err = pcall(f.fn, t)
			if not ok then
				f.fails += 1
				if f.fails <= 3 then log("powers: " .. f.name .. " frame failed (" .. short(err) .. ")") end
			else
				f.fails = 0
			end
		end
	end
	flush_hits()
	flush_flashes()
	draw_lines()
	if t % 300 == 0 then
		for v, at in pairs(ours) do
			if t - at > 4 then ours[v] = nil end
		end
		for v, list in pairs(posted) do
			if #list == 0 or t - list[#list][2] > 4 then posted[v] = nil end
		end
	end
end

function M.on_event(name, _a, _b)
	if name == "setting" or name == "save_loaded" or name == "new_game" or name == "level_loaded" then
		cell_of = {}
		refresh()
	end
	if name == "level_loaded" or name == "level_unloading" then
		hits, flashes, lines, ours, posted = {}, {}, {}, {}, {}
		if fx_mod ~= nil and type(fx_mod.reset) == "function" then pcall(fx_mod.reset) end
	end
end

-- Setup -------------------------------------------------------------------------------------------------------------------------
function M.setup(a)
	api = a
	local oke, ec = true, a.economy
	if ec == nil then oke, ec = pcall(require, "economy") end
	if oke and type(ec) == "table" and type(ec.grid) == "function" and type(ec.owned) == "function" then
		economy = ec
	else
		log("powers: no economy module: no power can be owned")
	end
	pcall(function()
		local f = omni.ticks_per_second
		if type(f) == "function" then
			local v = f()
			if type(v) == "number" and v > 0 then fw.tps = v end
		end
	end)
	resolve_slots()
	for _, e in ipairs(LIST) do entry_of[key(slot_of[e.w], e.q)] = e end

	local need = { "omni.struct", "omni.struct_set", "omni.mobys", "omni.call" }
	for _, n in ipairs(need) do
		if not has(n) then
			log("powers: this port has no " .. n .. ": no power is ready")
			return
		end
	end
	-- omni.has() does not list with_stack (loader 0.1.0): the function itself is the test.
	if type(omni.with_stack) ~= "function" then
		log("powers: this port has no omni.with_stack: no power is ready")
		return
	end

	-- 1. The power files register their "mod" powers.
	for _, file in ipairs(FILES) do
		local ok, X = pcall(require, file)
		if not ok or type(X) ~= "table" or type(X.setup) ~= "function" then
			log("powers: " .. file .. " not loaded (" .. short(ok and "no setup" or X) .. ")")
		else
			local oks, err = pcall(X.setup, fw)
			if not oks then log("powers: " .. file .. " setup failed (" .. short(err) .. ")") end
		end
	end

	-- 2. The effects engine takes the fx specs.
	local fx_can = {}
	local okf, fx = pcall(require, "r1_powers_fx")
	if not okf or type(fx) ~= "table" or type(fx.setup) ~= "function" then
		log("powers: r1_powers_fx not loaded (" .. short(okf and "no setup" or fx) .. ")")
	else
		local specs = {}
		for _, e in ipairs(LIST) do
			if e.run == "fx" then table.insert(specs, e) end
		end
		fx_mod = fx
		local oks, r = pcall(fx.setup, fw, specs)
		if not oks then
			log("powers: r1_powers_fx setup failed (" .. short(r) .. ")")
		elseif type(r) == "table" then
			fx_can = r
		end
	end

	-- 3. Hooks, then readiness.
	install()
	local n, missing = 0, {}
	for _, e in ipairs(LIST) do
		local id = e.w .. "." .. e.q
		local ok, why
		if e.run == "fx" then
			ok = fx_can[id] == true
			why = "fx kind cannot run"
		else
			local p = power_of[id]
			ok = p ~= nil and p.usable and not p.failed
			why = (p == nil and "not registered") or p.why or "failed"
		end
		ready_of[key(slot_of[e.w], e.q)] = ok
		if ok then
			n += 1
		else
			table.insert(missing, id .. " (" .. tostring(why) .. ")")
		end
	end
	refresh()
	log(string.format("powers: %d ready (of %d)%s", n, #LIST,
		(#missing > 0 and ("; not ready: " .. table.concat(missing, ", "))) or ""))
end

return M
