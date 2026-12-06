--!nonstrict
-- Arsenal Mastery 2016 on Ratchet & Clank 1 (build 83, package WF): the effects engine of the "?" powers whose LIST entry says
-- run = "fx" (r1_powers.luau). One link on rac1.omni.damage.resolve scores every hit on an enemy:
--   crit{chance,mult}        every round(1/chance)-th hit of the weapon (random when 1/chance is not whole) deals mult x
--   execute{below}           a hit that leaves the enemy under below x its starting health finishes it (not bosses: start > 60)
--   burn{dps,secs}           the enemy burns: a hit of dps/2 every half second for secs (posted through fw.hit) + a small flash
--   chain{n,radius,frac}     the hit jumps to n more enemies within radius with frac x its strength (fw.hit + fw.line)
--   blast_kill               an enemy the weapon kills explodes (fw.blast r 5, damage 3; at most one per weapon every 20 ticks)
--   leech{chance,hp}         an enemy the weapon kills gives Ratchet hp nanotech (up to his maximum, only while he lives)
--   taunt_mult{mult}         taunted enemies (component.alert ~= 0) take mult x from every weapon of Ratchet
--   taunt_execute{below}     a hit that leaves a taunted enemy under below x its starting health finishes it
-- and one link on rac1.omni.damage.hit_victim spots Suck Cannon flings (hit mask 0x430000, or 0x830000 = the impact blast of a
-- flung suckable class 572 / 577 / 865 / 866): the hits of a flung enemy count for the Suck Cannon.
-- Kills are confirmed one tick later (health <= 0 or the moby changed class), so links that scale after this one are honoured.
-- On-hit kinds (crit, execute, burn, chain) do not run on a hit this mod posted itself (fw.ours): a chain never chains again.
--
-- Exports:
--   M.setup(fw, specs)   -> { ["w.q"] = true } for the specs that can run on this exe. Called by r1_powers before its hooks are
--                           installed (fw.take is only valid then). Never errors on a missing binding name.
--   M.on_fling(fn)       fn(victim, attacker, mask, aclass, x, y, z) right before the game posts a fling hit (r1_powers_field's
--                           Fling Burst). Callable any time (require("r1_powers_fx").on_fling). Listener errors switch it off.
--   M.can_fling()        the fling hook is taken (after setup).
--   M.flung(moby)        moby was hit by, or is, a flung enemy in the last 2 ticks.
--   M.weapon_of(attacker, victim) the weapon name a hit of that attacker counts for, or nil.
local omni = omni

local M = {}

local FLING_MASK, FLING_BLAST_MASK = 0x430000, 0x830000
local SUCK_CLASSES = { [572] = true, [577] = true, [865] = true, [866] = true }
local RING = 32
-- "Not bosses" cut on the start health. 60 is R&C2's number; R&C1 enemies carry about half the health (drops.R1_HP_SCALE = 2.0,
-- from Arsenal Mastery 0.3.2's logs: most 1..2, big ones 6), so the cut is 60 / R1_HP_SCALE (set in M.setup; b84 G m3).
local BOSS_HP = 30
local MAX_BURNS, MAX_CANDS = 24, 32
local BLAST_GAP, BLAST_R, BLAST_DMG = 20, 5, 3
local FAIL_LIMIT = 3

local fw = nil
local dead, fails = false, 0
local have_out, have_raw, have_isenemy, have_alert, have_bomb_owner = false, false, false, false, false

local by_w = {}      -- [weapon] = { { id, w, q, kind, ... } } (kinds that need the weapon's own hit)
local taunts = {}    -- taunt kinds (any weapon of Ratchet)
local all_ids = {}   -- { { w, q } } every fx power that can run
local enemy_class = {}

local function log(msg) if fw ~= nil then fw.log(msg) end end
local function short(err) return string.sub(tostring(err), 1, 120) end

local function has(id)
	local ok, r = pcall(function() return omni.has ~= nil and omni.has(id) == true end)
	return ok and r == true
end

-- The strength the resolver hands back through its float* argument.
local function read_out(ptr)
	if have_out then return omni.out_f32(ptr) or 0 end
	return omni.read("f32", ptr) or 0
end
local function write_out(ptr, v)
	if have_out then omni.out_f32(ptr, v) else omni.write("f32", ptr, v) end
end

-- Per-tick cache of "an fx power is on".
local on_t, on_any = -1, false
local function any_on()
	local t = fw.tick()
	if t ~= on_t then
		on_t, on_any = t, false
		for _, p in ipairs(all_ids) do
			if fw.on(p.w, p.q) then
				on_any = true
				break
			end
		end
	end
	return on_any
end

-- Enemy test per class (Arsenal Mastery power.luau): omni.is_enemy, else an enemy-filtered omni.mobys around the victim.
local function is_enemy(victim, vclass, vm)
	local known = enemy_class[vclass]
	if known ~= nil then return known end
	local res = false
	if have_isenemy then
		res = omni.is_enemy(victim) == true
	else
		local ok, list = pcall(omni.mobys, { class = vclass, near = { vm.x, vm.y, vm.z }, radius = 1.0, max = 4, enemy = true })
		if ok and list then
			for _, a in ipairs(list) do
				if a == victim then
					res = true
					break
				end
			end
		end
	end
	enemy_class[vclass] = res
	return res
end

-- Starting health of the victims being fought (ring).
local r_victim, r_class, r_hp = {}, {}, {}
local r_next = 1
for i = 1, RING do r_victim[i], r_class[i], r_hp[i] = 0, 0, 0 end
local function start_health(victim, vclass, hp)
	for i = 1, RING do
		if r_victim[i] == victim then
			if r_class[i] ~= vclass then r_class[i], r_hp[i] = vclass, hp end
			return r_hp[i]
		end
	end
	local i = r_next
	r_next = r_next % RING + 1
	r_victim[i], r_class[i], r_hp[i] = victim, vclass, hp
	return hp
end
local function forget(victim)
	for i = 1, RING do
		if r_victim[i] == victim then
			r_victim[i] = 0
			return
		end
	end
end

-- Flings ------------------------------------------------------------------------------------------------------------------------
local fling_victim, fling_attacker = {}, {}  -- [moby] = tick
local listeners = {}
local fling_taken = false

function M.on_fling(fn)
	if type(fn) == "function" then table.insert(listeners, { fn = fn, bad = false }) end
end
function M.can_fling() return fling_taken end
function M.flung(a)
	if fw == nil then return false end
	local t = fling_victim[a] or fling_attacker[a]
	return t ~= nil and fw.tick() - t <= 2
end

local function fling_seen(victim, desc)
	local h = omni.struct("hit_desc", desc)
	if h == nil then return end
	local mask, attacker = h.mask, h.attacker
	if mask ~= FLING_MASK and mask ~= FLING_BLAST_MASK then return end
	local aclass = 0
	if attacker ~= 0 then
		local am = omni.struct("moby", attacker)
		aclass = (am ~= nil and am.class) or 0
	end
	if mask == FLING_BLAST_MASK and not SUCK_CLASSES[aclass] then return end
	local t = fw.tick()
	fling_victim[victim] = t
	if attacker ~= 0 then fling_attacker[attacker] = t end
	if #listeners == 0 then return end
	local vm = omni.struct("moby", victim)
	local x, y, z = 0, 0, 0
	if vm ~= nil then x, y, z = vm.x, vm.y, vm.z end
	for _, l in ipairs(listeners) do
		if not l.bad then
			local ok, err = pcall(l.fn, victim, attacker, mask, aclass, x, y, z)
			if not ok then
				l.bad = true
				log("powers fx: a fling listener failed (" .. short(err) .. "), switched off")
			end
		end
	end
end

local fling_dead = false
local function on_hit_victim(nxt, victim, desc)
	if not fling_dead and desc ~= nil and desc ~= 0 and victim ~= nil and victim ~= 0 then
		local ok, err = pcall(fling_seen, victim, desc)
		if not ok then
			fling_dead = true
			log("powers fx: fling watch failed (" .. short(err) .. "), switched off")
		end
	end
	return nxt(victim, desc)
end

-- Attribution ---------------------------------------------------------------------------------------------------------------------
-- Which weapon a hit of `attacker` on `victim` counts for (nil = not Ratchet's): a fling, the attacker's class (a Visibomb split's
-- mini bomb = class 121 owned by the gun class 163), or the held weapon when Ratchet himself is the attacker.
local function weapon_of(attacker, victim, strength)
	if attacker == nil or attacker == 0 then return nil, 0 end
	local t = fw.tick()
	local fa, fv = fling_attacker[attacker], (victim ~= nil and fling_victim[victim]) or nil
	if (fa ~= nil and t - fa <= 2) or (fv ~= nil and t - fv <= 2) then return "suck_cannon", 0 end
	local m = omni.struct("moby", attacker)
	if m == nil then return nil, 0 end
	local cls = m.class
	if attacker == fw.hero() or cls == 0 then
		-- a hit this mod posted with Ratchet as the attacker counts for the power's own weapon, not the one in hand (b84 G m1)
		local pw = victim ~= nil and fw.posted_weapon ~= nil and fw.posted_weapon(victim, strength) or nil
		if pw ~= nil then return pw, cls end
		local hc = fw.held_class()
		return fw.HELD[hc], cls
	end
	if cls == 121 and have_bomb_owner then
		local ok, oc = pcall(function()
			local b = omni.struct("bomb", m.pvar)
			if b == nil or b.owner == 0 then return 0 end
			return omni.struct("moby", b.owner).class
		end)
		if ok and oc == 163 then return "visibomb", cls end
	end
	return fw.ATTACKER[cls], cls
end
function M.weapon_of(attacker, victim, strength)
	if fw == nil then return nil end
	local ok, w = pcall(weapon_of, attacker, victim, strength)
	return ok and w or nil
end

-- Burns and kill candidates ---------------------------------------------------------------------------------------------------
local burns = {}   -- [victim] = { w, class, dps, last, next, pref }
local n_burns = 0
local cands = {}   -- { victim, class, w, x, y, z, t, pref, blast, leech }
local last_blast = {}
local leech_dead = false

local function start_burn(victim, vclass, w, k, pref)
	local t = fw.tick()
	local b = burns[victim]
	if b == nil then
		if n_burns >= MAX_BURNS then return end
		n_burns += 1
		b = {}
		burns[victim] = b
		b.next = t + math.max(1, math.floor(fw.tps / 2))
	end
	b.w, b.class, b.dps, b.pref = w, vclass, k.dps, pref
	b.last = t + fw.secs(k.secs)
end

local function tick_burns(t)
	if n_burns == 0 then return end
	local half = math.max(1, math.floor(fw.tps / 2))
	for v, b in pairs(burns) do
		local m = omni.struct("moby", v)
		if t > b.last or m == nil or m.class ~= b.class or not fw.alive(v) then
			burns[v] = nil
			n_burns -= 1
		elseif t >= b.next then
			b.next = t + half
			local atk, acls = fw.attacker_for(b.w, b.pref)
			fw.hit(v, b.dps * 0.5, atk, 0x10000, 0, 0, 1, acls)
			local x, y, z = fw.aim_point(v)
			fw.flash(x, y, z, 1.2, 10, 0x7f, 0x28, 0, 0x28)
		end
	end
end

local function leech(hp)
	if leech_dead then return end
	local ok, err = pcall(function()
		local h = omni.fields.omni.hero.health
		local mx = omni.fields.omni.hero.max_health
		if type(h) ~= "number" or type(mx) ~= "number" or h <= 0 or h >= mx then return end
		omni.fields.omni.hero.health = math.min(mx, h + hp)
	end)
	if not ok then
		leech_dead = true
		log("powers fx: nanotech gain failed (" .. short(err) .. "), switched off")
	end
end

local function tick_cands(t)
	if #cands == 0 then return end
	local keep = {}
	for _, c in ipairs(cands) do
		if t > c.t then
			local m = omni.struct("moby", c.victim)
			local gone = m == nil or m.class ~= c.class
			if not gone then
				local okc, comp = pcall(fw.component, c.victim)
				gone = okc and comp ~= nil and not (comp.health > 0)
			end
			if gone then
				forget(c.victim)
				if c.blast and t - (last_blast[c.w] or -1000) >= BLAST_GAP then
					last_blast[c.w] = t
					fw.blast(c.x, c.y, c.z, BLAST_R, BLAST_DMG, c.w, c.pref, { [c.victim] = true })
				end
				if c.leech ~= nil and fw.rnd() < (c.leech.chance or 1) then leech(c.leech.hp or 1) end
			elseif t - c.t < 3 then
				table.insert(keep, c)
			end
		else
			table.insert(keep, c)
		end
	end
	cands = keep
end

-- The resolver link -------------------------------------------------------------------------------------------------------------
local hit_count = {}  -- [id] = hits of the weapon while the crit power is on

local function crit_now(k)
	local every = 1 / k.chance
	local n = math.floor(every + 0.5)
	if math.abs(every - n) < 0.01 and n >= 1 then
		hit_count[k.id] = (hit_count[k.id] or 0) + 1
		return hit_count[k.id] % n == 0
	end
	return fw.rnd() < k.chance
end

local function score(victim, entry, comp, sptr)
	local s = read_out(sptr)
	if not (s > 0) or comp == 0 then return end
	local c = omni.struct("component", comp)
	if c == nil then return end
	local hp = c.health
	if not (hp > 0) then return end
	local vm = omni.struct("moby", victim)
	if vm == nil then return end
	local vclass = vm.class
	if not is_enemy(victim, vclass, vm) then return end
	local hit = omni.struct("hit", entry)
	local attacker = (hit ~= nil and hit.attacker) or 0
	local w = weapon_of(attacker, victim, hit ~= nil and hit.strength or nil)
	if w == nil then return end
	local ours = fw.ours(victim)
	local hp0 = start_health(victim, vclass, hp)
	local list = by_w[w]
	local taunted = false
	if have_alert and #taunts > 0 then
		local ok, a = pcall(function() return c.alert end)
		taunted = ok and type(a) == "number" and a ~= 0
	end

	-- Multipliers, then finishers.
	local s2 = s
	if list ~= nil and not ours then
		for _, k in ipairs(list) do
			if k.kind == "crit" and fw.on(k.w, k.q) and crit_now(k) then
				s2 = s2 * k.mult
				local x, y, z = fw.aim_point(victim)
				fw.flash(x, y, z, 1.6, 8, 0x7f, 0x7f, 0x60, 0x30)
			end
		end
	end
	if taunted then
		for _, k in ipairs(taunts) do
			if k.kind == "taunt_mult" and fw.on(k.w, k.q) then s2 = s2 * k.mult end
		end
	end
	local function finish(below)
		if hp0 <= BOSS_HP and hp - s2 > 0 and hp - s2 < below * hp0 then s2 = hp * 10 + 10 end
	end
	if list ~= nil and not ours then
		for _, k in ipairs(list) do
			if k.kind == "execute" and fw.on(k.w, k.q) then finish(k.below) end
		end
	end
	if taunted then
		for _, k in ipairs(taunts) do
			if k.kind == "taunt_execute" and fw.on(k.w, k.q) then finish(k.below) end
		end
	end
	if s2 ~= s then
		write_out(sptr, s2)
		omni.struct_set("hit", entry, "strength", s2)
	end
	if list == nil then return end

	-- On-hit effects and kill candidates of the weapon's own powers.
	local killed = s2 >= hp
	local blast, lch = false, nil
	for _, k in ipairs(list) do
		if fw.on(k.w, k.q) then
			if k.kind == "burn" and not ours and not killed then
				start_burn(victim, vclass, w, k, attacker)
			elseif k.kind == "chain" and not ours then
				local x, y, z = fw.aim_point(victim)
				local atk, acls = fw.attacker_for(w, attacker)
				for _, e in ipairs(fw.enemies_near(vm.x, vm.y, vm.z + 0.5, k.radius, k.n, { [victim] = true })) do
					local tx, ty, tz = fw.aim_point(e.a)
					local dx, dy, dz = tx - x, ty - y, tz - z
					local l = math.sqrt(dx * dx + dy * dy + dz * dz)
					if l < 0.01 then dx, dy, dz, l = 0, 0, 1, 1 end
					if fw.hit(e.a, s * k.frac, atk, 0x10000, dx / l, dy / l, dz / l, acls) then
						fw.line(x, y, z, tx, ty, tz, 4)
					end
				end
			elseif k.kind == "blast_kill" then
				blast = true
			elseif k.kind == "leech" then
				lch = k
			end
		end
	end
	-- Every hit of a weapon with an on-kill power is a candidate (a later link may raise the strength); confirmed next tick.
	if (blast or lch ~= nil) and #cands < MAX_CANDS then
		for _, cd in ipairs(cands) do
			if cd.victim == victim then return end
		end
		table.insert(cands, { victim = victim, class = vclass, w = w, x = vm.x, y = vm.y, z = vm.z, t = fw.tick(), pref = attacker,
			blast = blast, leech = lch })
	end
end

local function on_resolve(nxt, victim, entry, comp, a3, status, sptr, out2, mode)
	local ret = nxt(victim, entry, comp, a3, status, sptr, out2, mode)
	if dead or entry == nil or entry == 0 or sptr == nil or sptr == 0 then return ret end
	local ok, err = pcall(score, victim, entry, comp or 0, sptr)
	if not ok then
		fails += 1
		log("powers fx: scoring a hit failed (" .. short(err) .. ")")
		if fails >= FAIL_LIMIT then
			dead = true
			log("powers fx: switched off after " .. fails .. " failures")
		end
	end
	return ret
end

-- Frame ---------------------------------------------------------------------------------------------------------------------------
local last_t = -1
-- Level change / death reload: the moby addresses mean other things now (called by r1_powers on level_loaded / level_unloading).
function M.reset()
	burns, n_burns, cands, last_blast, fling_victim, fling_attacker, hit_count = {}, 0, {}, {}, {}, {}, {}
	for i = 1, RING do r_victim[i] = 0 end
end

local function frame(t)
	if t < last_t then M.reset() end
	last_t = t
	if dead then
		if n_burns > 0 or #cands > 0 then burns, n_burns, cands = {}, 0, {} end
		return
	end
	tick_burns(t)
	tick_cands(t)
	if t % 120 == 0 then
		for a, at in pairs(fling_victim) do
			if t - at > 4 then fling_victim[a] = nil end
		end
		for a, at in pairs(fling_attacker) do
			if t - at > 4 then fling_attacker[a] = nil end
		end
	end
end

-- Setup -----------------------------------------------------------------------------------------------------------------------
local function field_ok(probe)
	local ok, v = pcall(probe)
	return ok and type(v) == "number"
end

function M.setup(f, specs)
	fw = f
	pcall(function()
		local d = require("drops")
		if type(d) == "table" and type(d.R1_HP_SCALE) == "number" and d.R1_HP_SCALE > 0 then BOSS_HP = 60 / d.R1_HP_SCALE end
	end)
	local can = {}
	for _, n in ipairs({ "omni.struct", "omni.struct_set", "omni.mobys", "rac1.omni.damage.resolve" }) do
		if not has(n) then
			log("powers fx: no " .. n .. ": no fx power is ready")
			return can
		end
	end
	have_out = has("omni.out_f32")
	have_raw = has("omni.read") and has("omni.write")
	if not have_out and not have_raw then
		log("powers fx: no omni.out_f32 / omni.read: no fx power is ready")
		return can
	end
	for _, need in ipairs({ { "hit", "attacker" }, { "hit", "strength" }, { "component", "health" }, { "moby", "class" } }) do
		if not fw.has_field(need[1], need[2]) then
			log("powers fx: no binding field " .. need[1] .. "." .. need[2] .. ": no fx power is ready")
			return can
		end
	end
	have_isenemy = has("omni.is_enemy")
	have_alert = fw.has_field("component", "alert")
	have_bomb_owner = fw.has_field("bomb", "owner")
	local can_hit = fw.can_hit()
	local can_heal = field_ok(function() return omni.fields.omni.hero.health end)
		and field_ok(function() return omni.fields.omni.hero.max_health end)
	local can_fling = has("rac1.omni.damage.hit_victim") and fw.has_field("hit_desc", "mask") and fw.has_field("hit_desc", "attacker")

	local function kind_ok(k, w)
		local kd = k.kind
		if kd == "crit" then return type(k.chance) == "number" and k.chance > 0 and type(k.mult) == "number", nil end
		if kd == "execute" then return type(k.below) == "number", nil end
		if kd == "burn" then return can_hit and type(k.dps) == "number" and type(k.secs) == "number", "no extra hits" end
		if kd == "chain" then
			return can_hit and type(k.n) == "number" and type(k.radius) == "number" and type(k.frac) == "number", "no extra hits"
		end
		if kd == "blast_kill" then return can_hit, "no extra hits" end
		if kd == "leech" then return can_heal and (w ~= "suck_cannon" or can_fling), "no nanotech field / fling hook" end
		if kd == "taunt_mult" then return have_alert and type(k.mult) == "number", "no component.alert" end
		if kd == "taunt_execute" then return have_alert and type(k.below) == "number", "no component.alert" end
		return false, "unknown kind " .. tostring(kd)
	end

	local wants_fling = false
	for _, e in ipairs(specs or {}) do
		local id = e.w .. "." .. e.q
		local ok, why = type(e.fx) == "table" and #e.fx > 0, "no fx list"
		if ok then
			for _, k in ipairs(e.fx) do
				local kok, kwhy = kind_ok(k, e.w)
				if not kok then
					ok, why = false, kwhy or "bad spec"
					break
				end
			end
		end
		if ok then
			if e.w == "suck_cannon" then wants_fling = true end
			table.insert(all_ids, { w = e.w, q = e.q })
			for _, k in ipairs(e.fx) do
				local r = {}
				for kk, v in pairs(k) do r[kk] = v end
				r.id, r.w, r.q = id, e.w, e.q
				if k.kind == "taunt_mult" or k.kind == "taunt_execute" then
					table.insert(taunts, r)
				else
					by_w[e.w] = by_w[e.w] or {}
					table.insert(by_w[e.w], r)
				end
			end
			can[id] = true
		else
			log("powers fx: " .. id .. " cannot run (" .. tostring(why) .. ")")
		end
	end

	if #all_ids > 0 then
		local taken = fw.take("damage.resolve", "fx engine", on_resolve, function() return not dead and any_on() end)
		if not taken then
			log("powers fx: rac1.omni.damage.resolve cannot be taken: no fx power is ready")
			return {}
		end
	end
	-- The fling watch: for Recycler and for listeners (Fling Burst); runs while one of them can use it.
	if can_fling then
		fling_taken = fw.take("damage.hit_victim", "fx fling watch", on_hit_victim, function()
			if fling_dead then return false end
			return (wants_fling and fw.on("suck_cannon", "c")) or (#listeners > 0 and fw.on("suck_cannon", "b"))
		end)
	end
	if wants_fling and not fling_taken then
		for _, e in ipairs(all_ids) do
			if e.w == "suck_cannon" then can[e.w .. "." .. e.q] = nil end
		end
		log("powers fx: no fling watch: Suck Cannon fx powers are not ready")
	end
	fw.frame("fx engine", frame)
	fw.fx = M
	return can
end

return M
