--!nonstrict
-- Arsenal Mastery 2016 on Ratchet & Clank 1 (build 83, package MB): the mod's own weapon XP. R&C1 has no retail weapon XP, so
-- this module counts it per weapon from the damage the weapon deals, as R&C1's Arsenal Mastery 0.3.2 does (power.luau / assist.luau
-- of that mod, our own MIT code; the logic is copied here, that mod is not required):
--   rac1.omni.damage.resolve (original first, then): the hit's strength (float* out), the victim's component health, the attacker
--     moby's class -> weapon (item id). The Damage cells scale the strength: x require("stats").factor(slot, "DAM") (on R&C1 `stats`
--     resolves to r1_stats). XP = 10 per health removed + on the kill 0.5 x the victim's starting health x 10.
--   Support weapons that deal no damage (assist.luau): Taunter (a taunted enemy hit by any other weapon), Decoy Glove (health the
--     decoy soaks + kills while a decoy stands), Morph-o-Ray (every new sheep made while it is held).
--   rac1.omni.damage.hit_victim: the enemy flung by the Suck Cannon hits as itself; its class is learned and credited to the Suck
--     Cannon. rac1.omni.wrench.update: hits inside a wrench swing are the wrench's (no slot), not the held weapon's.
-- Store: omni.save key "am16xp" = { format = 1, xp = { <weapon name> = XP } } per save slot; new_game(false) resets (unless the
-- Challenge counter says New Game+), new_game(true) keeps, save_loaded reads, saving writes.
--
-- API (fixed, r1_game / r1_stats / r1_powers / drops code against it). Slot = the R&C1 retail item id (M.SLOT):
--   setup(log | api)                    once (a second call does nothing); log = function(msg) or a table with .log
--   xp(slot) -> number                  set_xp(slot, n)          add_xp(slot, n)
--   on_hit(fn(slot, victim, damage, killed))   every scored hit on an enemy; slot = nil for an unknown attacker
--   on_kill(fn(victim, slot, x, y, z, hp))     every kill of an enemy (slot may be nil); hp = the victim's starting health
--   last_slot(victim) -> slot | nil     the weapon that last hit this victim (kept after its death until the ring wraps)
--   on_frame(t), on_event(name, a, b)   from main.luau's dispatch
local omni = omni

local M = {}

M.SLOT = {
	wrench = 8,
	suck_cannon = 9, bomb_glove = 10, devastator = 11, visibomb = 13, taunter = 14, blaster = 15, pyrocitor = 16, mine_glove = 17,
	walloper = 18, tesla_claw = 19, glove_of_doom = 20, morph_o_ray = 21, ryno = 23, drone_device = 24, decoy = 25,
}
local SLOT = M.SLOT
local NAME = {}
for n, s in pairs(SLOT) do NAME[s] = n end
M.NAME = NAME

-- ===================================================================================================
-- DATA (classes and XP rules from Arsenal Mastery 0.3.2 power.luau / assist.luau)
-- ===================================================================================================
local DATA = {
	xp_per_health = 10, -- XP per point of health taken off an enemy
	last_hit_bonus = 0.5, -- of the enemy's starting health x xp_per_health
	-- Moby class of whatever lands a hit -> weapon. Projectiles, held weapon objects and effects. 71 = the wrench (slot 8).
	attacker = {
		[121] = "bomb_glove", [192] = "bomb_glove",
		[74] = "mine_glove", [190] = "mine_glove",
		[305] = "blaster", [168] = "blaster",
		[457] = "ryno", [454] = "ryno",
		[186] = "glove_of_doom", [230] = "glove_of_doom", [229] = "glove_of_doom",
		[172] = "visibomb", [163] = "visibomb",
		[153] = "devastator", [157] = "devastator",
		[176] = "pyrocitor", [177] = "tesla_claw", [180] = "walloper",
		[175] = "taunter", [185] = "morph_o_ray", [562] = "decoy", [849] = "suck_cannon", [483] = "drone_device",
		[479] = "drone_device", [203] = "decoy", [1900] = "decoy",
		[71] = "wrench",
	},
	-- The held weapon's moby class when Ratchet himself is the attacker.
	held = {
		[71] = "wrench", [849] = "suck_cannon", [192] = "bomb_glove", [157] = "devastator", [163] = "visibomb",
		[175] = "taunter", [168] = "blaster", [176] = "pyrocitor", [190] = "mine_glove", [180] = "walloper",
		[177] = "tesla_claw", [229] = "glove_of_doom", [185] = "morph_o_ray", [454] = "ryno", [483] = "drone_device", [562] = "decoy",
	},
	-- Enemy classes known from the game code. Anything else is asked once per class (omni.is_enemy, else omni.mobys{enemy}).
	enemies = {
		8, 28, 30, 31, 36, 44, 52, 63, 101, 111, 170, 217, 231, 233, 238, 252, 253, 294, 326, 333, 340, 347, 388, 427, 455, 459,
		491, 541, 563, 572, 573, 574, 577, 578, 580, 612, 623, 625, 631, 638, 643, 668, 749, 827, 865, 866, 871, 933, 1023, 1041,
		1048, 1051, 1059, 1068, 1106, 1110, 1112, 1126, 1172, 1196, 1202, 1219, 1229, 1231, 1246, 1261, 1262, 1269, 1356, 1382,
		1422, 1440, 1454, 1805, 1885, 1906,
	},
	ring = 64, -- victims whose starting health / last weapon are remembered
	log_hits_per_weapon = 4,
	-- Suck Cannon fling (assist.luau)
	fling_mask = 0x430000, blast_mask = 0x830000,
	suck_classes = { [572] = true, [577] = true, [865] = true, [866] = true },
	-- Taunter
	taunter_class = 175, taunt_poll = 5, taunt_radius = 50.0, taunt_max = 16, taunt_window = 480,
	taunt_xp_per_health = 5, taunt_kill_xp = 20,
	-- Decoy
	decoy_classes = { 203, 1900 }, decoy_poll = 2, decoy_radius = 60.0, decoy_max = 8, decoy_state_first = 3, decoy_state_last = 5,
	decoy_xp_per_health = 6, decoy_kill_xp = 15, decoy_kill_window = 6, decoy_forget = 30,
	-- Morph-o-Ray
	morph_class = 185, sheep_class = 270, morph_poll = 5, morph_radius = 40.0, morph_max = 16, morph_xp = 40, morph_grace = 180,
	morph_forget = 1200,
	note_limit = 3,
	xp_max = 10000000, -- a weapon's XP never goes above this (a broken save value)
}
M.DATA = DATA

local STORE_KEY = "am16xp"
local STORE_FORMAT = 1

local log_fn = nil
local done = false
local hooked = false
local failed = {} -- part -> true when switched off after an error
local tick = 0
local xp = {} -- slot -> XP
local hit_fns, kill_fns = {}, {}
local enemy_class = {}
local unseen = {}
local logged = {}
local notes = {}
local have_out, have_isenemy, have_mobys = false, false, false
local in_wrench = false
local stats_mod, stats_retry = nil, 0

local function log(msg)
	if log_fn ~= nil then pcall(log_fn, "xp: " .. msg) end
end

local function note(key, text)
	local n = (notes[key] or 0) + 1
	notes[key] = n
	if n <= DATA.note_limit then log(text) end
end

local function guard(part, fn, ...)
	if failed[part] then return end
	local ok, err = pcall(fn, ...)
	if not ok then
		failed[part] = true
		log(part .. " failed (" .. string.sub(tostring(err), 1, 140) .. "), switched off")
	end
end

local function has(id)
	local ok, r = pcall(function() return type(omni.has) == "function" and omni.has(id) == true end)
	return ok and r == true
end

-- ---------------------------------------------------------------------------------------- XP store
local function valid_slot(slot) return type(slot) == "number" and NAME[slot] ~= nil end

function M.xp(slot)
	return xp[slot] or 0
end

function M.set_xp(slot, n)
	if not valid_slot(slot) or type(n) ~= "number" or n ~= n then return end
	xp[slot] = math.clamp(n, 0, DATA.xp_max)
end

function M.add_xp(slot, n)
	if not valid_slot(slot) or type(n) ~= "number" or n ~= n or n == 0 then return end
	local before = xp[slot] or 0
	M.set_xp(slot, before + n)
	if M.on_gain and xp[slot] > before then
		pcall(M.on_gain, slot, before, xp[slot])
	end
end

local function reset(why)
	xp = {}
	log("weapon XP reset (" .. why .. ")")
end

local function ng_plus()
	local ok, v = pcall(function() return omni.fields.omni.challenge end)
	return ok and type(v) == "number" and v > 0
end

local function save_api()
	local ok, s = pcall(function() return omni.save end)
	if ok and type(s) == "table" and type(s.get) == "function" and type(s.set) == "function" then return s end
	return nil
end

-- The host exposes only recognised XP values from the original mod's entry
-- on this load. Read once before a unified save, take the best of both tracks.
local shared = false
local function import_original(slot_number)
	local W = require("r1_which")
	if type(slot_number) ~= "number" or W.pc_field("mastery_slot") ~= 0x414d0000 + slot_number then return false end
	for _, slot in pairs(SLOT) do
		local old = W.pc_field("mastery_xp_" .. slot)
		if type(old) == "number" and old > M.xp(slot) then M.set_xp(slot, old) end
	end
	return true
end

local function read_store(slot_number)
	shared = false
	xp = {}
	local s = save_api()
	if s == nil then return false end
	local ok, v = pcall(s.get, STORE_KEY)
	local found = ok and type(v) == "table" and type(v.xp) == "table"
	if found then
		for name, n in pairs(v.xp) do
			local slot = SLOT[name]
			if slot ~= nil and type(n) == "number" then M.set_xp(slot, n) end
		end
		if v.shared == true then shared = true; return true end
	end
	local readable, imported = pcall(import_original, slot_number)
	if readable and imported then
		shared = true
		log("original Mastery XP merged for slot " .. tostring(slot_number))
		return true
	end
	return found
end

local loaded_since_front = false -- a save_loaded came since the front end began (as economy.luau; b84 G m4)

local function at_title()
	local ok, m = pcall(omni.mode)
	return ok and m == "title"
end

local function write_store()
	local s = save_api()
	if s == nil then return end
	local t = {}
	-- a save written from the title is New Game's new file: it starts empty, never with the last game's weapon XP
	local fresh = at_title() and not loaded_since_front
	for slot, n in pairs(xp) do
		if fresh then break end
		if NAME[slot] ~= nil and n > 0 then t[NAME[slot]] = math.floor(n * 10 + 0.5) / 10 end
	end
	local ok, err = pcall(s.set, STORE_KEY, { format = STORE_FORMAT, xp = t, shared = fresh or shared })
	if not ok then log("store not saved (" .. string.sub(tostring(err), 1, 80) .. ")") end
end

local function describe()
	local parts = {}
	for slot = 9, 25 do
		if NAME[slot] ~= nil and (xp[slot] or 0) > 0 then
			table.insert(parts, string.format("%s %.0f", NAME[slot], xp[slot]))
		end
	end
	return #parts > 0 and table.concat(parts, ", ") or "none"
end

-- ---------------------------------------------------------------------------------------- subscribers
function M.on_hit(fn) if type(fn) == "function" then table.insert(hit_fns, { fn = fn, bad = 0 }) end end
function M.on_kill(fn) if type(fn) == "function" then table.insert(kill_fns, { fn = fn, bad = 0 }) end end

local function notify(list, what, ...)
	for _, l in ipairs(list) do
		if l.bad < 8 then
			local ok, err = pcall(l.fn, ...)
			if ok then
				l.bad = 0
			else
				l.bad += 1
				if l.bad <= 2 then log("an " .. what .. " listener failed (" .. string.sub(tostring(err), 1, 120) .. ")") end
				if l.bad >= 8 then log("an " .. what .. " listener failed 8 times in a row, dropped") end
			end
		end
	end
end

-- ---------------------------------------------------------------------------------------- victim rings
local N = DATA.ring
local r_victim, r_class, r_hp = {}, {}, {} -- starting health of the victims being fought (cleared on the kill)
local l_victim, l_slot = {}, {} -- last weapon per victim (kept after the kill)
local r_next, l_next = 1, 1
for i = 1, N do r_victim[i], r_class[i], r_hp[i], l_victim[i], l_slot[i] = 0, 0, 0, 0, 0 end

local function clear_rings()
	for i = 1, N do r_victim[i], l_victim[i] = 0, 0 end
end

local function start_health(victim, vclass, hp)
	for i = 1, N do
		if r_victim[i] == victim then
			if r_class[i] ~= vclass then r_class[i], r_hp[i] = vclass, hp end
			return r_hp[i]
		end
	end
	local i = r_next
	r_next = r_next % N + 1
	r_victim[i], r_class[i], r_hp[i] = victim, vclass, hp
	return hp
end

local function forget_health(victim)
	for i = 1, N do
		if r_victim[i] == victim then r_victim[i] = 0 return end
	end
end

local function remember_slot(victim, slot)
	for i = 1, N do
		if l_victim[i] == victim then l_slot[i] = slot or 0 return end
	end
	local i = l_next
	l_next = l_next % N + 1
	l_victim[i], l_slot[i] = victim, slot or 0
end

function M.last_slot(victim)
	if victim == nil or victim == 0 then return nil end
	for i = 1, N do
		if l_victim[i] == victim then
			local s = l_slot[i]
			return s ~= 0 and s or nil
		end
	end
	return nil
end

-- ---------------------------------------------------------------------------------------- attribution
local function read_class(addr)
	if addr == nil or addr == 0 then return nil end
	local ok, m = pcall(omni.struct, "moby", addr)
	if ok and m then return m.class, m end
	return nil
end

local powers_mod = nil
local function posted_weapon(victim, strength)
	if powers_mod == nil then
		local ok, m = pcall(require, "r1_powers")
		powers_mod = (ok and type(m) == "table") and m or false
	end
	if not powers_mod or type(powers_mod.posted_weapon) ~= "function" then return nil end
	local ok, w = pcall(powers_mod.posted_weapon, victim, strength)
	return ok and w or nil
end

local function hero_moby()
	local ok, v = pcall(function() return omni.fields.omni.hero.moby end)
	if ok and type(v) == "number" then return v end
	return 0
end

local function held_class()
	local ok, h = pcall(function() return omni.fields.omni.hero.held_moby end)
	if not ok or not h or h == 0 then return 0 end
	return read_class(h) or 0
end

-- Which weapon made this hit? Returns the weapon name ("wrench" / nil possible), a reason for the log and the attacker class.
local function attribute(attacker, victim, strength)
	if attacker == 0 then return nil, "no attacker", 0 end
	local cls = read_class(attacker)
	if attacker == hero_moby() or cls == 0 then
		-- A delayed power hit (burn, bomb, chain) is posted with Ratchet as the attacker: credit the power's own weapon, not the one
		-- in hand (r1_powers.fw.posted_weapon; b84 G m1).
		if victim ~= nil then
			local pw = posted_weapon(victim, strength)
			if pw ~= nil and SLOT[pw] ~= nil then return pw, "hero/power hit", 0 end
		end
		if in_wrench then return "wrench", "hero/wrench", 0 end
		local w = DATA.held[held_class()]
		if w then return w, "hero/held", 0 end
		return nil, "hero (nothing held)", 0
	end
	-- A mini bomb (class 121) thrown by a Visibomb split has the Visibomb gun (class 163) as its owner.
	if cls == 121 then
		local ok, oc = pcall(function()
			local m = omni.struct("moby", attacker)
			local b = omni.struct("bomb", m.pvar)
			if b == nil or b.owner == 0 then return 0 end
			return omni.struct("moby", b.owner).class
		end)
		if ok and oc == 163 then return "visibomb", "class 121 (owner visibomb)", cls end
	end
	local w = DATA.attacker[cls]
	return w, "class " .. tostring(cls), cls
end

local function read_out(p)
	if have_out then return omni.out_f32(p) or 0 end
	return omni.read("f32", p) or 0
end

local function write_out(p, v)
	if have_out then omni.out_f32(p, v) else omni.write("f32", p, v) end
end

local function is_enemy(victim, vclass, vm)
	local known = enemy_class[vclass]
	if known ~= nil then return known end
	local res = false
	if have_isenemy then
		res = omni.is_enemy(victim) == true
	elseif have_mobys and vm then
		local ok, list = pcall(omni.mobys, { class = vclass, near = { vm.x, vm.y, vm.z }, radius = 1.0, max = 4, enemy = true })
		if ok and list then
			for _, a in ipairs(list) do
				if a == victim then res = true break end
			end
		end
	end
	enemy_class[vclass] = res
	log(string.format("class %d is %s", vclass, res and "an enemy" or "not an enemy: no XP, no Damage cells"))
	return res
end

-- The Damage cells of the weapon (stats.factor(slot, "DAM"); r1_stats on R&C1). Required lazily: it may load after this module.
local function dam_factor(slot)
	if slot == 8 then
		local style = require("style")
		return style.damage(require("levels").level_of(style.wrench, M.xp(slot), 0, ng_plus()))
	end
	if stats_mod == nil then
		if stats_retry > tick then return 1 end
		local ok, m = pcall(require, "stats")
		if not ok or type(m) ~= "table" or type(m.factor) ~= "function" then
			stats_retry = tick + 300
			note("stats", "stats module not ready (" .. string.sub(tostring(ok and "no factor()" or m), 1, 80) .. "): Damage cells x1")
			return 1
		end
		stats_mod = m
	end
	local ok, f = pcall(stats_mod.factor, slot, "DAM")
	if ok and type(f) == "number" and f > 0 and f == f then return f end
	return 1
end

-- ---------------------------------------------------------------------------------------- the resolver
local function score(victim, entry, comp, sptr, raw_strength)
	local s = read_out(sptr)
	if s <= 0 or comp == 0 then return end
	local c = omni.struct("component", comp)
	if c == nil then return end
	local hp = c.health
	if type(hp) ~= "number" or hp <= 0 then return end -- already dead
	local vclass, vm = read_class(victim)
	if vclass == nil or not is_enemy(victim, vclass, vm) then return end
	local hit = omni.struct("hit", entry)
	local attacker = hit and hit.attacker or 0
	local weapon, why, acls = attribute(attacker, victim, raw_strength or (hit and hit.strength))
	local slot = weapon and SLOT[weapon] or nil
	if weapon == nil then
		local key = (acls ~= nil and acls ~= 0) and acls or why
		if not unseen[key] then
			unseen[key] = true
			log(string.format("unattributed attacker: %s (victim class %d): no XP", why, vclass))
		end
	end
	local k = slot ~= nil and dam_factor(slot) or 1
	local s2 = s * k
	if k ~= 1 then
		write_out(sptr, s2)
		omni.struct_set("hit", entry, "strength", s2)
	end
	local removed = math.min(s2, hp)
	local killed = s2 >= hp
	local hp0 = start_health(victim, vclass, hp)
	remember_slot(victim, slot)
	if slot ~= nil then
		local gain = removed * DATA.xp_per_health
		if killed then gain += hp0 * DATA.xp_per_health * DATA.last_hit_bonus end
		M.add_xp(slot, gain)
		local lg = logged[slot] or 0
		if lg < DATA.log_hits_per_weapon then
			logged[slot] = lg + 1
			log(string.format("hit %s (%s) vic=%d s %.3f -> %.3f (DAM x%.2f) hp %.2f/%.2f%s xp+%.1f = %.0f", weapon, why, vclass, s,
				s2, k, hp, hp0, killed and " KILL" or "", gain, M.xp(slot)))
		end
	end
	notify(hit_fns, "on_hit", slot, victim, removed, killed)
	if killed then
		forget_health(victim)
		local x, y, z = nil, nil, nil
		if vm ~= nil then x, y, z = vm.x, vm.y, vm.z end
		notify(kill_fns, "on_kill", victim, slot, x, y, z, hp0)
	end
end

local function on_resolve(original, victim, entry, comp, a3, status, sptr, out2, mode)
	-- 0.5.1 (review B2 m1): the raw queue strength is read BEFORE the inner links (the fx link rewrites it inside original())
	local raw = nil
	if entry ~= 0 then
		local okr, h = pcall(omni.struct, "hit", entry)
		if okr and h then raw = h.strength end
	end
	local ret = original()
	if entry == 0 or sptr == 0 or failed.score then return ret end
	local ok, err = pcall(score, victim, entry, comp, sptr, raw)
	if not ok then
		failed.score = true
		log("scoring failed, XP and Damage cells off (" .. string.sub(tostring(err), 1, 160) .. ")")
	end
	return ret
end

-- ---------------------------------------------------------------------------------------- Suck Cannon fling (hit_victim)
local function pre_hit(victim, desc)
	local h = omni.struct("hit_desc", desc)
	if h == nil or h.attacker == 0 then return end
	local mask = h.mask
	if mask ~= DATA.fling_mask and mask ~= DATA.blast_mask then return end
	local aclass = read_class(h.attacker) or 0
	if aclass == 0 or DATA.attacker[aclass] ~= nil then return end
	if mask == DATA.fling_mask or DATA.suck_classes[aclass] == true then
		DATA.attacker[aclass] = "suck_cannon"
		log("suck_cannon fling class " .. aclass .. " (its hits now count for the Suck Cannon)")
	end
end

local function on_hit_victim(original, victim, desc)
	if desc ~= nil and desc ~= 0 and not failed.fling then guard("fling", pre_hit, victim, desc) end
	return original()
end

-- ---------------------------------------------------------------------------------------- assists (Taunter, Decoy, Morph-o-Ray)
local taunted = {} -- enemy -> tick of the last scan that saw it taunted
local decoys = {} -- decoy -> { hp, seen }
local sheep = {} -- sheep moby -> tick last seen
local morph_until, morph_open = -1, false

local function owns(name)
	local ok, v = pcall(function() return omni.fields.omni.weapon[name].have end)
	return ok and v ~= nil and v ~= 0
end

local function hero_pos()
	local p = omni.fields.hero.position
	return { p.x, p.y, p.z }
end

local function component_of(addr)
	local m = omni.struct("moby", addr)
	if m == nil or m.pvar == 0 then return nil end
	local p0 = omni.struct("pvar0", m.pvar)
	if p0 == nil or p0.component == 0 then return nil end
	return omni.struct("component", p0.component)
end

-- True when the binding names struct_name.field (struct_set with a nil address checks it and writes nothing).
local function has_field(struct_name, field)
	local ok, err = pcall(omni.struct_set, struct_name, nil, field, 0)
	return ok or string.find(tostring(err), "read-only", 1, true) ~= nil
end

local function poll_taunted()
	local list = omni.mobys{ enemy = true, near = hero_pos(), radius = DATA.taunt_radius, max = DATA.taunt_max }
	for _, a in ipairs(list) do
		local c = component_of(a)
		if c ~= nil and c.alert ~= 0 then taunted[a] = tick end
	end
	for a, t in pairs(taunted) do
		if tick - t > DATA.taunt_window * 2 then taunted[a] = nil end
	end
end

local function taunt_xp(slot, victim, dmg, killed)
	if slot == SLOT.taunter then return end
	local t = taunted[victim]
	if t == nil or tick - t > DATA.taunt_window then return end
	local n = dmg * DATA.taunt_xp_per_health + (killed and DATA.taunt_kill_xp or 0)
	M.add_xp(SLOT.taunter, n)
	note("taunt", string.format("taunter +%.0f xp (taunted enemy %d hit for %.2f%s)", n, victim, dmg, killed and ", killed" or ""))
end

local function poll_decoys()
	local list = omni.mobys{ class = DATA.decoy_classes, near = hero_pos(), radius = DATA.decoy_radius, max = DATA.decoy_max }
	for _, a in ipairs(list) do
		local m = omni.struct("moby", a)
		if m ~= nil and m.pvar ~= 0 and m.state >= DATA.decoy_state_first and m.state <= DATA.decoy_state_last then
			local d = omni.struct("decoy", m.pvar)
			local hp = d and d.health or 0
			local prev = decoys[a]
			if prev ~= nil and hp < prev.hp then
				local drop = prev.hp - math.max(hp, 0)
				if drop > 0 then
					M.add_xp(SLOT.decoy, drop * DATA.decoy_xp_per_health)
					note("decoy", string.format("decoy +%.0f xp (decoy %d health %.2f -> %.2f)", drop * DATA.decoy_xp_per_health, a,
						prev.hp, hp))
				end
			end
			decoys[a] = { hp = hp, seen = tick }
		end
	end
	for a, d in pairs(decoys) do
		if tick - d.seen > DATA.decoy_forget then decoys[a] = nil end
	end
end

local function decoy_kill_xp(victim, slot)
	if slot == SLOT.decoy then return end
	for _, d in pairs(decoys) do
		if tick - d.seen <= DATA.decoy_kill_window then
			M.add_xp(SLOT.decoy, DATA.decoy_kill_xp)
			note("decoy_kill", string.format("decoy +%d xp (kill of %d while a decoy stands)", DATA.decoy_kill_xp, victim))
			return
		end
	end
end

local function poll_morph(held)
	if held == DATA.morph_class then morph_until = tick + DATA.morph_grace end
	if tick > morph_until then
		morph_open = false
		return
	end
	local list = omni.mobys{ class = DATA.sheep_class, near = hero_pos(), radius = DATA.morph_radius, max = DATA.morph_max }
	if not morph_open then
		-- the window just opened: the sheep that already stand there do not count
		morph_open = true
		for _, a in ipairs(list) do sheep[a] = tick end
		return
	end
	for _, a in ipairs(list) do
		if sheep[a] == nil then
			M.add_xp(SLOT.morph_o_ray, DATA.morph_xp)
			note("morph", string.format("morph_o_ray +%d xp (new sheep %d)", DATA.morph_xp, a))
		end
		sheep[a] = tick
	end
	for a, t in pairs(sheep) do
		if tick - t > DATA.morph_forget then sheep[a] = nil end
	end
end

local function clear_assists()
	taunted, decoys, sheep = {}, {}, {}
	morph_open, morph_until = false, -1
end

-- ---------------------------------------------------------------------------------------- module
function M.setup(a)
	if done then return end
	done = true
	if type(a) == "function" then
		log_fn = a
	elseif type(a) == "table" and type(a.log) == "function" then
		log_fn = a.log
	end
	have_out = has("omni.out_f32")
	have_isenemy = has("omni.is_enemy")
	have_mobys = has("omni.mobys")
	for _, c in ipairs(DATA.enemies) do enemy_class[c] = true end
	if not (has("omni.struct") and has("omni.struct_set")) then
		log("this port has no struct access: no weapon XP, no Damage cells")
		failed.score, failed.all = true, true
		return
	end
	if type(omni.hook) ~= "function" then
		log("this loader has no omni.hook: no weapon XP, no Damage cells")
		failed.score, failed.all = true, true
		return
	end
	-- rac1.omni.damage.resolve is taken by M.install(), after every module's setup (main.luau).
	if has("rac1.omni.damage.hit_victim") then
		pcall(omni.hook, "rac1.omni.damage.hit_victim", on_hit_victim)
	else
		failed.fling = true
	end
	if has("rac1.omni.wrench.update") then
		pcall(omni.hook, "rac1.omni.wrench.update", function(original)
			in_wrench = true
			local ok, r = pcall(original)
			in_wrench = false
			if not ok then error(r) end
			return r
		end)
	end
	if not have_mobys then
		failed["taunter poll"], failed["decoy poll"], failed["morph poll"] = true, true, true
		log("no omni.mobys: Taunter / Decoy / Morph-o-Ray assist XP off")
	else
		for part, need in pairs({ ["taunter poll"] = { "component", "alert" }, ["decoy poll"] = { "decoy", "health" } }) do
			if not has_field(need[1], need[2]) then
				log("no binding field " .. need[1] .. "." .. need[2] .. ": " .. part .. " is off")
				failed[part] = true
			end
		end
	end
	M.on_hit(function(slot, victim, dmg, killed) guard("taunter xp", taunt_xp, slot, victim, dmg, killed) end)
	M.on_kill(function(victim, slot) guard("decoy xp", decoy_kill_xp, victim, slot) end)
end

-- Takes rac1.omni.damage.resolve. main.luau calls this AFTER every module's setup, so this link is registered last and is the
-- OUTERMOST one (the loader runs the last-registered link first): it calls the powers' chain (crit / execute / taunt multipliers)
-- through original() and then scores the FINAL strength, so a finisher kill counts as a kill (kill XP, on_kill, Shard drops) and
-- the Damage-cell factor is applied once, after the powers (chain hits read the unscaled strength). (b83 review B M1, M2.)
function M.install()
	if not done or failed.all or hooked then return end
	if has("rac1.omni.damage.resolve") then
		local ok, err = pcall(omni.hook, "rac1.omni.damage.resolve", on_resolve)
		hooked = ok
		if not ok then log("hook rac1.omni.damage.resolve failed (" .. string.sub(tostring(err), 1, 80) .. ")") end
	end
	if not hooked then
		log("no rac1.omni.damage.resolve here: no weapon XP from damage, no Damage cells")
		failed.score = true
	end
	log(string.format("weapon XP from damage (%d per health, kill bonus %.1f x starting health x %d)%s", DATA.xp_per_health,
		DATA.last_hit_bonus, DATA.xp_per_health, hooked and "" or " OFF"))
end

function M.hooked() return hooked end

function M.on_frame(t)
	tick = type(t) == "number" and t or tick + 1
	if failed.all then return end
	local held = nil
	if tick % DATA.taunt_poll == 0 then
		held = held_class()
		if held == DATA.taunter_class then guard("taunter poll", poll_taunted) end
	end
	if tick % DATA.decoy_poll == 0 and owns("decoy") then guard("decoy poll", poll_decoys) end
	if tick % DATA.morph_poll == 0 and owns("morph_o_ray") then guard("morph poll", poll_morph, held or held_class()) end
end

function M.on_event(name, a, _b)
	if name == "level_loaded" or name == "level_unloading" then
		clear_rings()
		clear_assists()
	elseif name == "new_game" then
		clear_rings()
		clear_assists()
		if a == true or ng_plus() then
			log("new_game (plus): weapon XP kept: " .. describe())
		else
			shared = true
			reset("new game")
		end
	elseif name == "save_loaded" then
		loaded_since_front = true
		clear_rings()
		clear_assists()
		local found = read_store(a)
		log(string.format("save_loaded slot %s: %s", tostring(a), found and describe() or "no data, XP reset"))
	elseif name == "saving" then
		write_store()
	elseif name == "mode" then
		if a == "title" then loaded_since_front = false end
	end
end

return M
