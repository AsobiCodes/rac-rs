--!nonstrict
-- Arsenal Mastery 2016, R&C1: the "?" powers of the field weapons (Mine Glove, Taunter, Suck Cannon, Walloper, Decoy Glove,
-- Drone Device, Tesla Claw, Morph-o-Ray) that run as "mod" powers. The "fx" powers of these weapons (Shrapnel Mines, Expose,
-- Death Mark, Recycler, Haymaker, Fire Fists, Overclock, Arc Drones, Static Burn) live in r1_powers_fx.luau.
-- Every power registers through fw.power (r1_powers.luau) with every hook, binding field and game function it uses, so a port
-- without one of them keeps that power "not ready" (one log line) instead of failing.
-- Techniques ported from R&C1 Arsenal Mastery 0.3.2 (perks/mine_glove, taunter, suck_cannon, walloper, decoy, drone_device,
-- tesla_claw, morph_o_ray; our own MIT mod). Extra hits go through fw.hit / fw.blast (the game's own hit path), so they count
-- for the weapon like any hit.
local M = {}

local DATA = {
	-- Mine Glove
	mine_class = 74,
	mine_cap = 12, -- mines alive at once (the glove alone: 8, it marks the oldest for deletion at the next throw)
	mine_deleted = 4294967295, -- mine.age the glove writes to make the mine delete itself
	mine_chase_bit = 0x10, -- moby state bit: the mine is chasing
	-- Taunter
	taunt_base = 30.0, taunt_range = 45.0,
	-- Suck Cannon
	fling_mask = 0x430000, -- hit mask of an enemy flung by the Suck Cannon (a mask value)
	fling_blast_mask = 0x830000, -- hit mask of the blast a flung enemy makes on impact (gold); attacker = the flung enemy
	suck_classes = { [572] = true, [577] = true, [865] = true, [866] = true },
	burst_radius = 3.0, burst_damage = 3.0, burst_gap = 60, burst_pending = 8,
	-- Walloper
	wall_class = 180, wall_state = 32, -- held Walloper moby, hero.state while it swings
	wall_delay = { pal = 9, ntsc = 11 }, -- ticks from the swing's start to the first tick of its hit window
	wall_radius = 4.0, wall_damage = 2.5, wall_mask = 0x30000,
	-- Decoy Glove
	decoy_classes = { 203, 1900 }, -- the decoy, the gold decoy
	decoy_radius = 60.0, decoy_max = 8,
	decoy_first = 3, decoy_last = 4, -- landed, counting down (Long Stay)
	decoy_heal_last = 5, -- states 3..5 count as "standing" for Hologram Heal
	decoy_mult = 1.5,
	decoy_blast_radius = 5.0, decoy_blast_damage = 4.0,
	decoy_heal_secs = 6,
	decoy_poll = 3,
	-- Drone Device
	drone_class = 479, drone_radius = 80.0, drone_max = 12, drone_mult = 1.5,
	-- Tesla Claw
	claw_class = 177, claw_damage = 2.0, claw_mask = 0x210000, claw_every = 2,
	claw_reach_min = 12.0, claw_reach_max = 17.0, claw_cone = 0.9, claw_jump = 7.0, claw_firing = 19,
	-- Morph-o-Ray
	morph_class = 185, sheep_class = 270,
	morph_extra = 0.5, -- extra drain relative to the game's (x1.5 in all)
	sheep_hold_window = 180, -- ticks after the Morph-o-Ray was last held in which a new sheep counts as the ray's
	sheep_radius = 60.0, sheep_max = 24, sheep_poll = 5,
	fleece_bolts = 100, fleece_shards = 1,
	mutton_secs = 3, mutton_radius = 4.0, mutton_damage = 3.0,
	forget = 120, -- ticks unseen until a moby is dropped from a table
}

-- What a power that posts hits needs (fw.hit / fw.blast).
local HIT_FNS = { "hit_desc_build", "hit_ring_write" }
local HIT_NEEDS = { "vec4.w", "hit_desc.attacker_class" }

local function join(a, b)
	local out = {}
	for _, v in ipairs(a) do table.insert(out, v) end
	for _, v in ipairs(b or {}) do table.insert(out, v) end
	return out
end

local function disc()
	local ok, v = pcall(function() return omni.version end)
	if ok and type(v) == "string" then return string.lower(v) end
	return "pal"
end

-- Drops entries not seen for `age` ticks.
local function prune(tbl, t, age)
	for k, seen in pairs(tbl) do
		if t - seen > age then tbl[k] = nil end
	end
end

function M.setup(fw)
	local omni = omni

	local function pvar_of(m)
		local s = omni.struct("moby", m)
		if s == nil then return 0 end
		return s.pvar
	end

	-- Mine Glove ------------------------------------------------------------------------------------------------------------------
	-- a Minefield: the glove marks the oldest mine for deletion (age = 0xffffffff) once 8 are out; while fewer than 12 are out the
	-- marks are put back right after the throw.
	fw.power{
		w = "mine_glove", q = "a", needs = { "mine.age" },
		hooks = {
			["weapon.mine_glove.fire"] = function(nxt, pos_ptr, mine, pvar)
				local snap, n = {}, 0
				for _, m in ipairs(omni.mobys{ class = DATA.mine_class, max = 40 }) do
					if m ~= mine then
						local pv = pvar_of(m)
						if pv ~= 0 then
							local s = omni.struct("mine", pv)
							snap[m] = { pv = pv, age = s and s.age }
							n += 1
						end
					end
				end
				local r = nxt(pos_ptr, mine, pvar)
				if n < DATA.mine_cap then
					local back = 0
					for _, e in pairs(snap) do
						if e.age ~= nil and e.age ~= DATA.mine_deleted then
							local s = omni.struct("mine", e.pv)
							if s ~= nil and s.age == DATA.mine_deleted then
								omni.struct_set("mine", e.pv, "age", e.age)
								back += 1
							end
						end
					end
					if back > 0 then fw.note("mine_glove.a", string.format("%d other mines out: kept %d the glove marked", n, back)) end
				end
				return r
			end,
		},
	}

	-- b Hunter Mines: the landed-mine scan reaches 3x as far (mine.chase_wide, cleared by the game at the end of every update).
	fw.power{
		w = "mine_glove", q = "b", needs = { "mine.chase_wide", "mine.target" },
		hooks = {
			["projectile.mine.update"] = function(nxt, mine)
				local pv = pvar_of(mine)
				if pv ~= 0 then omni.struct_set("mine", pv, "chase_wide", 1) end
				return nxt(mine)
			end,
		},
	}

	-- Taunter ---------------------------------------------------------------------------------------------------------------------
	-- a Far Taunt: alert range 30 -> 45 m, written into the held Taunter's variables before its update.
	fw.power{
		w = "taunter", q = "a", needs = { "held_taunter.range" },
		hooks = {
			["weapon.taunter.update"] = function(nxt, moby)
				local m = omni.struct("moby", moby)
				if m ~= nil and m.pvar ~= 0 then
					local p = omni.struct("held_taunter", m.pvar)
					if p ~= nil and math.abs(p.range - DATA.taunt_base) < 0.01 then
						omni.struct_set("held_taunter", m.pvar, "range", DATA.taunt_range)
						fw.note("taunter.a", string.format("range %.0f -> %.0f", p.range, DATA.taunt_range))
					end
				end
				return nxt(moby)
			end,
		},
	}

	-- Suck Cannon -----------------------------------------------------------------------------------------------------------------
	-- a Big Gut: the capacity is a code constant (5, 10 with the gold byte). The gold byte is set during the held update and put back
	-- right after, so the saved game never sees it.
	fw.power{
		w = "suck_cannon", q = "a",
		fields = { function() return omni.fields.omni.weapon.suck_cannon.gold end },
		hooks = {
			["weapon.suck_cannon.update"] = function(nxt, moby)
				local node = omni.fields.omni.weapon.suck_cannon
				if node.gold ~= 0 then return nxt(moby) end
				node.gold = 1
				local ok, r = pcall(nxt, moby)
				node.gold = 0
				if not ok then error(r, 0) end
				return r
			end,
		},
	}

	-- b Fling Burst: a hit made by a flung enemy (its direct hit, or its impact blast) bursts once per flung enemy: 3 m, damage 3,
	-- credited to the Suck Cannon. The hits are posted from on_tick (never inside the game's hit code).
	local pending, burst_at = {}, {}
	fw.power{
		w = "suck_cannon", q = "b", needs = join(HIT_NEEDS, { "hit_desc.mask", "hit_desc.attacker" }), fns = HIT_FNS,
		hooks = {
			["damage.hit_victim"] = function(nxt, victim, desc)
				if desc ~= nil and desc ~= 0 and #pending < DATA.burst_pending then
					local h = omni.struct("hit_desc", desc)
					if h ~= nil and h.attacker ~= 0 and (h.mask == DATA.fling_mask or h.mask == DATA.fling_blast_mask) then
						local am = omni.struct("moby", h.attacker)
						local ok = am ~= nil and (h.mask == DATA.fling_mask or DATA.suck_classes[am.class] == true)
						local t = fw.tick()
						local last = burst_at[h.attacker]
						if ok and (last == nil or t - last >= DATA.burst_gap) then
							burst_at[h.attacker] = t
							table.insert(pending, { x = am.x, y = am.y, z = am.z, attacker = h.attacker, victim = victim })
						end
					end
				end
				return nxt(victim, desc)
			end,
		},
		on_tick = function(t)
			if #pending > 0 then
				local q = pending
				pending = {}
				for _, b in ipairs(q) do
					local n = fw.blast(b.x, b.y, b.z, DATA.burst_radius, DATA.burst_damage, "suck_cannon", nil,
						{ [b.attacker] = true, [b.victim] = true })
					fw.note("suck_cannon.b", string.format("flung enemy %d burst: %d enemies hit", b.attacker, n))
				end
			end
			if t % 300 == 0 then prune(burst_at, t, DATA.burst_gap * 4) end
		end,
	}

	-- Walloper --------------------------------------------------------------------------------------------------------------------
	-- a Shockwave: every swing (hero.state 32 with the Walloper held) sends a 4 m shockwave of damage 2.5 around Ratchet, on the
	-- first tick of the swing's hit window (once per swing).
	local wall_delay = DATA.wall_delay[disc()] or DATA.wall_delay.pal
	local w_prev, w_start, w_fired, w_tick = -1, nil, false, -1
	fw.power{
		w = "walloper", q = "a", needs = HIT_NEEDS, fns = HIT_FNS,
		fields = { function() return omni.fields.hero.state end },
		on_tick = function(t)
			local st = omni.fields.hero.state
			if w_tick ~= t - 1 then w_prev, w_start = st, nil end -- the power was off a moment ago: no old edge
			w_tick = t
			local due = false
			if st == DATA.wall_state then
				if w_prev ~= DATA.wall_state then w_start, w_fired = t, false end
				if w_start ~= nil and not w_fired and t - w_start >= wall_delay then
					w_fired = true
					due = true
				end
			else
				w_start = nil
			end
			w_prev = st
			if not due or fw.held_class() ~= DATA.wall_class then return end
			local hx, hy, hz = fw.hero_pos()
			local atk, acls = fw.attacker_for("walloper")
			local n = 0
			for _, e in ipairs(fw.enemies_near(hx, hy, hz + 0.5, DATA.wall_radius, 24)) do
				local m = omni.struct("moby", e.a)
				local dx, dy = m.x - hx, m.y - hy
				local l = math.sqrt(dx * dx + dy * dy)
				if l < 0.01 then dx, dy, l = 0, 1, 1 end
				if fw.hit(e.a, DATA.wall_damage, atk, DATA.wall_mask, dx / l, dy / l, 0, acls) then n += 1 end
			end
			fw.flash(hx, hy, hz + 0.3, 2.5, 10, 0x40, 0x60, 0x7f, 0x30)
			fw.note("walloper.a", string.format("shockwave hit %d enemies", n))
		end,
	}

	-- Decoy Glove -----------------------------------------------------------------------------------------------------------------
	local function decoys()
		local x, y, z = fw.hero_pos()
		return omni.mobys{ class = DATA.decoy_classes, near = { x, y, z }, radius = DATA.decoy_radius, max = DATA.decoy_max }
	end

	-- a Long Stay: the decoy's timer x1.5, once per decoy.
	local boosted = {}
	fw.power{
		w = "decoy", q = "a", needs = { "decoy.timer" },
		on_tick = function(t)
			if t % DATA.decoy_poll ~= 0 then return end
			for _, a in ipairs(decoys()) do
				local m = omni.struct("moby", a)
				if boosted[a] ~= nil and m ~= nil and m.state < DATA.decoy_first then
					boosted[a] = nil -- a new decoy in the same slot: it gets its own boost
				end
				if boosted[a] ~= nil then
					boosted[a] = t
				elseif m ~= nil and m.pvar ~= 0 and m.state >= DATA.decoy_first and m.state <= DATA.decoy_last then
					local d = omni.struct("decoy", m.pvar)
					local timer = (d and d.timer) or 0
					if timer > 0 then
						local v = math.min(32000, math.floor(timer * DATA.decoy_mult))
						omni.struct_set("decoy", m.pvar, "timer", v)
						boosted[a] = t
						fw.note("decoy.a", string.format("timer %d -> %d", timer, v))
					end
				end
			end
			prune(boosted, t, DATA.forget)
		end,
	}

	-- b Booby Trap: a decoy that enemies destroy (health below 0) blows up: 5 m, damage 4, credited to the decoy (once per decoy).
	local blasted = {}
	fw.power{
		w = "decoy", q = "b", needs = join(HIT_NEEDS, { "decoy.health" }), fns = HIT_FNS,
		on_tick = function(t)
			for _, a in ipairs(decoys()) do
				local m = omni.struct("moby", a)
				if blasted[a] ~= nil and m ~= nil and m.state < DATA.decoy_first then
					blasted[a] = nil -- a new decoy in the same slot
				end
				if blasted[a] ~= nil then
					blasted[a] = t
				else
					if m ~= nil and m.pvar ~= 0 and m.state >= DATA.decoy_first then
						local d = omni.struct("decoy", m.pvar)
						local hp = (d and d.health) or 0
						if hp < 0 then
							blasted[a] = t
							local n = fw.blast(m.x, m.y, m.z, DATA.decoy_blast_radius, DATA.decoy_blast_damage, "decoy", a, { [a] = true })
							fw.note("decoy.b", string.format("decoy %d destroyed: blast hit %d enemies", a, n))
						end
					end
				end
			end
			prune(blasted, t, DATA.forget)
		end,
	}

	-- c Hologram Heal: while a decoy stands (state 3..5), Ratchet regains 1 nanotech every 6 seconds (never above his maximum, never
	-- while dead).
	local heal_since = nil
	fw.power{
		w = "decoy", q = "c",
		fields = {
			function() return omni.fields.omni.hero.health end,
			function() return omni.fields.omni.hero.max_health end,
		},
		on_tick = function(t)
			if t % DATA.decoy_poll ~= 0 then return end
			local standing = false
			for _, a in ipairs(decoys()) do
				local m = omni.struct("moby", a)
				if m ~= nil and m.state >= DATA.decoy_first and m.state <= DATA.decoy_heal_last then
					standing = true
					break
				end
			end
			if not standing then
				heal_since = nil
				return
			end
			if heal_since == nil or t < heal_since then
				heal_since = t
				return
			end
			if t - heal_since < fw.secs(DATA.decoy_heal_secs) then return end
			heal_since = t
			local hero = omni.fields.omni.hero
			local hp, mx = hero.health, hero.max_health
			if hp > 0 and hp < mx then
				hero.health = hp + 1
				fw.note("decoy.c", string.format("nanotech %d -> %d", hp, hp + 1))
			end
		end,
	}

	-- Drone Device ----------------------------------------------------------------------------------------------------------------
	-- a Long Service: each new drone's attack counter x1.5 (100 -> 150), once per drone.
	local drones = {}
	fw.power{
		w = "drone_device", q = "a", needs = { "drone.attacks_left" },
		on_tick = function(t)
			if t % 2 ~= 0 then return end
			local x, y, z = fw.hero_pos()
			for _, a in ipairs(omni.mobys{ class = DATA.drone_class, near = { x, y, z }, radius = DATA.drone_radius, max = DATA.drone_max }) do
				if drones[a] ~= nil then
					drones[a] = t
				else
					local m = omni.struct("moby", a)
					if m ~= nil and m.pvar ~= 0 then
						local d = omni.struct("drone", m.pvar)
						local c = (d and d.attacks_left) or 0
						if c > 0 then
							local v = math.min(32000, math.floor(c * DATA.drone_mult))
							omni.struct_set("drone", m.pvar, "attacks_left", v)
							drones[a] = t
							fw.note("drone_device.a", string.format("drone %d attacks %d -> %d", a, c, v))
						end
					end
				end
			end
			prune(drones, t, DATA.forget)
		end,
	}

	-- Tesla Claw ------------------------------------------------------------------------------------------------------------------
	-- The game's chain zaps one target (two gold) within 12 m (18 gold); its reach is a global a mod cannot scale, so both powers zap
	-- through the game's hit path (credited to the claw, class 177) and draw a dotted arc.
	local function claw_state(claw)
		local m = omni.struct("moby", claw)
		if m == nil or m.pvar == 0 or m.class ~= DATA.claw_class then return nil end
		return omni.struct("tesla_claw", m.pvar)
	end

	local function zap(victim, claw, x1, y1, z1)
		local ex, ey, ez = fw.aim_point(victim)
		if fw.hit(victim, DATA.claw_damage, claw, DATA.claw_mask, 0, 0, 0, DATA.claw_class) then
			fw.line(x1, y1, z1, ex, ey, ez, 2)
			return true
		end
		return false
	end

	-- a Long Reach: while the claw fires and the game found no target, the nearest enemy in a tight cone 12-17 m away is zapped.
	fw.power{
		w = "tesla_claw", q = "a", needs = join(HIT_NEEDS, { "tesla_claw.marker", "tesla_claw.target1" }), fns = HIT_FNS,
		fields = { function() return omni.fields.omni.hero.right_hand.x end },
		hooks = {
			["weapon.tesla_claw.update"] = function(nxt, claw)
				local r = nxt(claw)
				local s = claw_state(claw)
				if s == nil or s.marker < DATA.claw_firing or s.target1 ~= 0 or fw.tick() % DATA.claw_every ~= 0 then return r end
				local rh = omni.fields.omni.hero.right_hand
				local hx, hy, hz = rh.x, rh.y, rh.z
				local fx, fy = fw.forward()
				local best, bd = 0, 1e9
				for _, e in ipairs(omni.mobys{ near = { hx, hy, hz }, radius = DATA.claw_reach_max, max = 12, enemy = true }) do
					if fw.alive(e) then
						local ex, ey, ez = fw.aim_point(e)
						local dx, dy, dz = ex - hx, ey - hy, ez - hz
						local d = math.sqrt(dx * dx + dy * dy + dz * dz)
						if d > DATA.claw_reach_min and d <= DATA.claw_reach_max and d < bd and (dx * fx + dy * fy) / d >= DATA.claw_cone then
							local clear = true
							if omni.raycast ~= nil then
								local hit, qx, qy, qz = omni.raycast(hx, hy, hz, ex, ey, ez)
								if hit then clear = math.sqrt((qx - hx) ^ 2 + (qy - hy) ^ 2 + (qz - hz) ^ 2) >= d - 1.5 end
							end
							if clear then best, bd = e, d end
						end
					end
				end
				if best ~= 0 and zap(best, claw, hx, hy, hz) then
					fw.note("tesla_claw.a", string.format("no game target: zapped enemy %d at %.1f m", best, bd))
				end
				return r
			end,
		},
	}

	-- b Extra Jump: the chain jumps to one more enemy within 7 m of its last target.
	fw.power{
		w = "tesla_claw", q = "b",
		needs = join(HIT_NEEDS, { "tesla_claw.marker", "tesla_claw.target1", "tesla_claw.target2" }), fns = HIT_FNS,
		hooks = {
			["weapon.tesla_claw.update"] = function(nxt, claw)
				local r = nxt(claw)
				local s = claw_state(claw)
				if s == nil or s.marker < DATA.claw_firing or s.target1 == 0 or fw.tick() % DATA.claw_every ~= 0 then return r end
				local t1, t2 = s.target1, s.target2
				if not fw.alive(t1) then return r end
				local last = (t2 ~= 0 and fw.alive(t2)) and t2 or t1
				local lx, ly, lz = fw.aim_point(last)
				local best, bd = 0, 1e9
				for _, e in ipairs(omni.mobys{ near = { lx, ly, lz }, radius = DATA.claw_jump, max = 8, enemy = true }) do
					if e ~= t1 and e ~= t2 and fw.alive(e) then
						local ex, ey, ez = fw.aim_point(e)
						local d = math.sqrt((ex - lx) ^ 2 + (ey - ly) ^ 2 + (ez - lz) ^ 2)
						if d < bd then best, bd = e, d end
					end
				end
				if best ~= 0 and zap(best, claw, lx, ly, lz) then
					fw.note("tesla_claw.b", string.format("one more jump %d -> %d (%.1f m)", last, best, bd))
				end
				return r
			end,
		},
	}

	-- Morph-o-Ray -----------------------------------------------------------------------------------------------------------------
	-- a Quick Morph: after each held update the morph progress (time_left) and the retarget lock are drained 0.5x the game's drain
	-- once more (x1.5 in all).
	local lock_carry = 0
	fw.power{
		w = "morph_o_ray", q = "a", needs = { "held_morph.time_left", "held_morph.lock" },
		hooks = {
			["weapon.morph_o_ray.update"] = function(nxt, moby)
				local m = omni.struct("moby", moby)
				local p0 = (m ~= nil and m.pvar ~= 0) and omni.struct("held_morph", m.pvar) or nil
				if p0 == nil then return nxt(moby) end
				local pv = m.pvar
				local before, lock_before = p0.time_left, p0.lock
				local r = nxt(moby)
				local p1 = omni.struct("held_morph", pv)
				if p1 == nil then return r end
				local after = p1.time_left
				if before > 0 and after > 0 and after < before then
					omni.struct_set("held_morph", pv, "time_left", math.max(0, after - (before - after) * DATA.morph_extra))
				end
				local lock_after = p1.lock
				if lock_before > 0 and lock_after > 0 and lock_after < lock_before then
					local carry = lock_carry + (lock_before - lock_after) * DATA.morph_extra
					local n = math.floor(carry)
					lock_carry = carry - n
					if n > 0 then omni.struct_set("held_morph", pv, "lock", math.max(0, lock_after - n)) end
				end
				return r
			end,
		},
	}

	-- New sheep (class 270) near Ratchet while the Morph-o-Ray is held or was held in the last 3 s count as the ray's sheep.
	-- b Golden Fleece: each pays 100 bolts and 1 Raritanium Shard. c Mutton Bomb: each explodes 3 s later (4 m, damage 3,
	-- credited to the Morph-o-Ray) and is removed.
	local pb = fw.power{
		w = "morph_o_ray", q = "b",
		fields = { function() return omni.fields.bolts end },
	}
	if pb.usable and (fw.economy() == nil or type(fw.economy().add_gizmos) ~= "function") then
		pb.usable, pb.why = false, "no economy.add_gizmos"
	end
	local pc = fw.power{ w = "morph_o_ray", q = "c", needs = HIT_NEEDS, fns = join(HIT_FNS, { "delete_moby" }) }

	local sheep_seen = {} -- sheep moby -> last tick seen
	local held_at = nil -- last tick the Morph-o-Ray was held
	local bombs = {} -- { sheep, at }
	local baseline = true -- the first poll after a level load / power on only learns the sheep already there

	local function golden(sheep)
		local ok, err = pcall(function()
			local f = omni.fields
			f.bolts = f.bolts + DATA.fleece_bolts
			fw.economy().add_gizmos(DATA.fleece_shards, "power")
		end)
		if ok then
			fw.note("morph_o_ray.b", string.format("sheep %d: +%d bolts, +%d shard", sheep, DATA.fleece_bolts, DATA.fleece_shards))
		else
			fw.note("morph_o_ray.b", "reward failed: " .. string.sub(tostring(err), 1, 100))
		end
	end

	local function detonate(t)
		if #bombs == 0 then return end
		local keep = {}
		local del = fw.fn("delete_moby")
		for _, b in ipairs(bombs) do
			if t < b.at then
				table.insert(keep, b)
			else
				local m = omni.struct("moby", b.sheep)
				if m ~= nil and m.class == DATA.sheep_class then
					local n = fw.blast(m.x, m.y, m.z, DATA.mutton_radius, DATA.mutton_damage, "morph_o_ray", nil, { [b.sheep] = true })
					if del ~= nil then del(b.sheep) end
					sheep_seen[b.sheep] = nil
					fw.note("morph_o_ray.c", string.format("sheep %d exploded: %d enemies hit", b.sheep, n))
				end
			end
		end
		bombs = keep
	end

	fw.frame("morph sheep", function(t)
		local on_b, on_c = pb.on_fn(), pc.on_fn()
		if not on_b and not on_c then
			baseline, bombs = true, {}
			return
		end
		if fw.held_class() == DATA.morph_class then held_at = t end
		if on_c then detonate(t) else bombs = {} end
		if t % DATA.sheep_poll ~= 0 then return end
		local x, y, z = fw.hero_pos()
		local recent = held_at ~= nil and t >= held_at and t - held_at <= DATA.sheep_hold_window
		for _, a in ipairs(omni.mobys{ class = DATA.sheep_class, near = { x, y, z }, radius = DATA.sheep_radius, max = DATA.sheep_max }) do
			if sheep_seen[a] == nil and not baseline and recent then
				if on_b then golden(a) end
				if on_c then table.insert(bombs, { sheep = a, at = t + fw.secs(DATA.mutton_secs) }) end
			end
			sheep_seen[a] = t
		end
		baseline = false
		prune(sheep_seen, t, DATA.forget)
	end)

	-- A level load reuses moby addresses: when the tick count goes back or jumps (a load, a long pause of the frame calls), every
	-- per-moby table starts over.
	local last_t = nil
	fw.frame("field reset", function(t)
		if last_t ~= nil and (t < last_t or t - last_t > DATA.forget) then
			sheep_seen, bombs, baseline, held_at = {}, {}, true, nil
			boosted, blasted, drones, pending, burst_at = {}, {}, {}, {}, {}
		end
		last_t = t
	end)
end

return M
