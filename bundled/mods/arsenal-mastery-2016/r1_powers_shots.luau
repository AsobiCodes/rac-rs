--!nonstrict
-- Arsenal Mastery 2016 on Ratchet & Clank 1 (build 83, package WS): the projectile "?" powers. r1_powers.luau requires this file and
-- calls setup(fw) in the main chunk (omni.hook is allowed only there; fw installs one chained hook per key after every file registered).
-- Ports of Arsenal Mastery 0.3.2 perks (perks/bomb_glove, minibomb, visibomb, glove_of_doom, devastator, ryno, blaster, pyrocitor) plus
-- Blaster Twin Shot (new: a second bolt one tick after the first, turned 0.07 rad aside).
--   bomb_glove.a     Cluster Bomb    a bomb that explodes throws 4 mini bombs (the game's own throw; smaller blast, half damage)
--   bomb_glove.b     Big Bang        bomb blast sphere x1.5 (class 121, state 2 = exploding)
--   visibomb.a       Big Blast       missile blast sphere x1.35 (class 172)
--   visibomb.b       Split Warhead   the missile's blast throws 4 mini bombs
--   glove_of_doom.a  Twin Agents     every agent gets one twin (create_moby 186, copied agent pvar, heading turned up to 0.35 rad)
--   glove_of_doom.b  Big Boom        agent blast sphere x1.6 (class 186, state 0xb)
--   devastator.a     Auto-Lock       a rocket without a target gets the nearest enemy in front (rocket pvar target, kept while it flies)
--   devastator.b     Twin Missiles   the creator runs twice, yaw (f15) -/+ 0.08
--   ryno.a           Salvo           the creator runs twice, yaw -/+ 0.08
--   ryno.b           Homing          a rocket fired with target 0 gets the nearest enemy in front (creator arg a2)
--   blaster.a        Seeker Rounds   a shot without an aim point steers to the nearest enemy in front of it (pvar aim point)
--   blaster.b        Twin Shot       a second shot through the game's creator one tick later (two hits in one tick count once)
--   pyrocitor.a      Long Flame      flame life x1.4 (Pyrocitor held only: the creator is shared)
--   pyrocitor.b      Wide Fan        two extra flames at +-0.30 rad beside each lead flame + hit-path damage in that band
-- No moby.delete hook (hot): every table is pruned by age and by re-checking the moby's class / state.
local omni = omni

local M = {}

local D = {
	bomb_class = 121, bomb_explode = 2, bomb_flight = 1,
	bomb_radius = 1.5,
	missile_class = 172, missile_radius = 1.35,
	agent_class = 186, agent_explode = 0xb, agent_radius = 1.6,
	agent_max = 14, agent_offset = 0.4, agent_turn = 0.35,
	lock_range = 30.0, lock_cone = 0.5,
	twin_yaw = 0.08,
	ryno_range = 40.0, ryno_cone = 0.5,
	seek_range = 25.0, seek_cone = 0.5, seek_every = 4, seek_forget = 40,
	twin_shot_yaw = 0.07, twin_shot_age = 3,
	flame_mult = 1.4, fan_spread = 0.30, lead_flag = 1,
	fan_every = 5, fan_damage = 0.5, fan_radius = 5.0, fan_cone_min = 0.82, fan_cone_max = 0.97,
	-- mini bombs (perks/minibomb.luau)
	mb_count = 4, mb_speed_min = 0.05, mb_speed_max = 0.10, mb_lift_min = 0.08, mb_lift_max = 0.12,
	mb_fuse_min = 35, mb_fuse_max = 45, mb_size = 0.6, mb_start_lift = 0.3, mb_toward_hero = 0.4, mb_fan = 1.9,
	mb_budget = 8, mb_max_alive = 16, mb_radius = 0.6, mb_strength = 0.5, mb_forget = 240,
	split_rearm = 120,
}

local DELETED = 0xfd

local function short(err) return string.sub(tostring(err), 1, 120) end

local function moby(a)
	if a == nil or a == 0 then return nil end
	local ok, m = pcall(omni.struct, "moby", a)
	if ok then return m end
	return nil
end

-- A moby that still is one of class cls (not deleted).
local function is_class(a, cls)
	local m = moby(a)
	return m ~= nil and m.class == cls and m.state < DELETED, m
end

function M.setup(fw)
	local HELD_OF = fw.HELD_OF
	local function holding(w)
		local c = HELD_OF[w]
		return c ~= nil and fw.held_class() == c
	end

	-- Mini bombs (shared by Cluster Bomb and Split Warhead) ---------------------------------------------------------------------
	local kids = {}       -- mini bomb moby -> { t = tick made, scale = its scale }
	local nkids = 0
	local mb_queue = {}
	local mb_dead = false
	local mb_budget_tick, mb_budget = -1, 0
	local once_tick, once_seen = -1, {}

	local function forget(a)
		if kids[a] ~= nil then
			kids[a] = nil
			nkids -= 1
		end
	end
	-- A mini bomb of ours: listed and still a live bomb. The frame below drops every entry whose moby is deleted (state 0xfd / 0xfe
	-- lasts 2 ticks before the slot is reused) or changed class, every tick, so a real bomb in a reused slot is never taken for one.
	local function is_kid(a)
		if kids[a] == nil then return false end
		if not is_class(a, D.bomb_class) then
			forget(a)
			return false
		end
		return true
	end
	local function once(kind, who)
		local t = fw.tick()
		if t ~= once_tick then once_tick, once_seen = t, {} end
		local k = kind .. ":" .. tostring(who)
		if once_seen[k] then return false end
		once_seen[k] = true
		return true
	end
	local function kid_collide(nxt, radius, pos, mask, self, filter)
		if self ~= 0 and nkids > 0 and is_kid(self) then
			local m = moby(self)
			if m ~= nil and m.state == D.bomb_explode and once("r", self) then
				return nxt(radius * D.mb_radius, pos, mask, self, filter)
			end
		end
		return nxt(radius, pos, mask, self, filter)
	end
	local function kid_blast(nxt, strength, hscale, vimpulse, attacker, pos, list, count, exclude, mask, cat, sub)
		if attacker ~= 0 and nkids > 0 and is_kid(attacker) and once("s", attacker) then
			strength = strength * D.mb_strength
		end
		return nxt(strength, hscale, vimpulse, attacker, pos, list, count, exclude, mask, cat, sub)
	end

	local function mb_spawn(x, y, z, owner, n)
		if mb_dead or #mb_queue >= 8 then return 0 end
		table.insert(mb_queue, { x = x, y = y, z = z, owner = owner or 0, n = n })
		return n
	end

	-- Runs between two ticks (fw.frame): the game's throw cannot start from inside another hook.
	local function mb_throw(e)
		local create = fw.fn("create_moby")
		local launch = fw.fn("rac1.omni.weapon.bomb_glove.fire", "void(u32,u32,u32)")
		if create == nil or launch == nil then
			mb_dead = true
			fw.log("powers: mini bombs: create_moby / the bomb throw point is not available here, mini bombs are off")
			return 0
		end
		local hero = moby(fw.hero())
		if hero == nil then return 0 end
		local t = fw.tick()
		if t ~= mb_budget_tick then mb_budget_tick, mb_budget = t, D.mb_budget end
		local made = 0
		for _ = 1, e.n do
			if mb_budget <= 0 or nkids >= D.mb_max_alive then break end
			local m = create(D.bomb_class)
			if m == nil or m == 0 then break end
			mb_budget -= 1
			local ok, err = pcall(function()
				local x, y, z = e.x, e.y, e.z
				local dxh, dyh = hero.x - x, hero.y - y
				local dh = math.sqrt(dxh * dxh + dyh * dyh)
				local base = (dh > 0.01) and math.atan2(dyh, dxh) or 0
				local sx, sy = x, y
				if dh > 0.01 then
					local k = math.min(D.mb_toward_hero, dh * 0.5) / dh
					sx, sy = x + dxh * k, y + dyh * k
				end
				local ang = base + (fw.rnd() * 2 - 1) * D.mb_fan
				local sp = D.mb_speed_min + fw.rnd() * (D.mb_speed_max - D.mb_speed_min)
				local vx, vy = math.cos(ang) * sp, math.sin(ang) * sp
				local vz = D.mb_lift_min + fw.rnd() * (D.mb_lift_max - D.mb_lift_min)
				local fuse = math.floor(D.mb_fuse_min + fw.rnd() * (D.mb_fuse_max - D.mb_fuse_min) + 0.5)
				local mo = omni.struct("moby", m)
				omni.struct_set("moby", m, "visible", 1)
				omni.struct_set("moby", m, "rot_x", (fw.rnd() * 2 - 1) * 3.1415927)
				omni.struct_set("moby", m, "rot_y", (fw.rnd() * 2 - 1) * 3.1415927)
				omni.struct_set("moby", m, "yaw", (fw.rnd() * 2 - 1) * 3.1415927)
				-- scale = the class's model-to-metre factor (about 0.0043 for a bomb), not a plain 1.0 size.
				local sc = mo.scale
				if sc ~= nil and sc == sc and sc > 0 and sc < 1.0 then
					omni.struct_set("moby", m, "scale", sc * D.mb_size)
				end
				omni.struct_set("bomb", mo.pvar, "owner", e.owner)
				-- The throw from the hero's own position (its wall test has zero length); the start point is set after.
				omni.with_stack(32, function(a)
					local v = a + 16
					omni.struct_set("vec4", a, "x", hero.x)
					omni.struct_set("vec4", a, "y", hero.y)
					omni.struct_set("vec4", a, "z", hero.z)
					omni.struct_set("vec4", a, "w", 1.0)
					omni.struct_set("vec4", v, "x", vx)
					omni.struct_set("vec4", v, "y", vy)
					omni.struct_set("vec4", v, "z", vz)
					omni.struct_set("vec4", v, "w", 0.0)
					launch(a, m, v)
				end)
				local thrown = omni.struct("moby", m)
				if thrown == nil or thrown.state ~= D.bomb_flight then
					error("the game's throw did not start the mini bomb (state " .. tostring(thrown and thrown.state) .. ")")
				end
				omni.struct_set("moby", m, "x", sx)
				omni.struct_set("moby", m, "y", sy)
				omni.struct_set("moby", m, "z", z + D.mb_start_lift)
				omni.struct_set("bomb", mo.pvar, "fuse", fuse)
				omni.struct_set("moby", m, "hit_flag", 0)
				omni.struct_set("moby", m, "update_dist", 255)
				omni.struct_set("moby", m, "draw_dist", 255)
				kids[m] = { t = t }
				nkids += 1
				made += 1
			end)
			if not ok then
				local del = fw.fn("delete_moby")
				if del ~= nil then pcall(del, m) end
				mb_dead = true
				fw.log("powers: mini bombs failed (" .. short(err) .. "), off")
				break
			end
		end
		return made
	end

	fw.frame("shots/minibombs", function(t)
		if #mb_queue > 0 then
			local q = mb_queue
			mb_queue = {}
			for _, e in ipairs(q) do
				if mb_dead then break end
				local n = mb_throw(e)
				fw.note("shots/minibombs", string.format("%d of %d mini bombs thrown at %.1f,%.1f,%.1f (%d alive)", n, e.n, e.x, e.y, e.z, nkids))
			end
		end
		if nkids > 0 then
			for a, k in pairs(kids) do
				if t - k.t > D.mb_forget or not is_class(a, D.bomb_class) then forget(a) end
			end
		end
	end)

	local function pass(nxt, ...) return nxt(...) end

	-- Bomb Glove -----------------------------------------------------------------------------------------------------------------
	fw.power{
		w = "bomb_glove", q = "a",
		needs = { "moby.draw_dist", "moby.update_dist", "moby.hit_flag", "bomb.owner", "bomb.fuse", "vec4.w" },
		fns = { "create_moby" },
		hooks = {
			-- pass-through: keeps the hook point live so omni.fn("rac1.omni.weapon.bomb_glove.fire") reaches the game's throw
			["weapon.bomb_glove.fire"] = pass,
			["collide.sphere_mobys"] = kid_collide,
			["blast.apply"] = kid_blast,
			["projectile.bomb.update"] = function(nxt, bomb)
				local before = moby(bomb)
				local s0 = before and before.state or -1
				local r = nxt(bomb)
				if s0 == D.bomb_flight and before.class == D.bomb_class and not is_kid(bomb) then
					local after = moby(bomb)
					if after ~= nil and after.state == D.bomb_explode then
						local bp = omni.struct("bomb", after.pvar)
						local n = mb_spawn(after.x, after.y, after.z, bp and bp.owner or 0, D.mb_count)
						fw.note("bomb_glove.a", string.format("bomb %d exploded: %d mini bombs queued", bomb, n))
					end
				end
				return r
			end,
		},
	}

	local function radius_hook(cls, mult, state)
		return function(nxt, radius, pos, mask, self, filter)
			if self ~= 0 then
				local m = moby(self)
				if m ~= nil and m.class == cls and (state == nil or m.state == state) then
					return nxt(radius * mult, pos, mask, self, filter)
				end
			end
			return nxt(radius, pos, mask, self, filter)
		end
	end

	fw.power{ w = "bomb_glove", q = "b",
		hooks = { ["collide.sphere_mobys"] = radius_hook(D.bomb_class, D.bomb_radius, D.bomb_explode) } }

	-- Visibomb -------------------------------------------------------------------------------------------------------------------
	fw.power{ w = "visibomb", q = "a",
		hooks = { ["collide.sphere_mobys"] = radius_hook(D.missile_class, D.missile_radius, nil) } }

	local split_done = {} -- missile moby -> tick it split
	fw.power{
		w = "visibomb", q = "b",
		needs = { "moby.draw_dist", "moby.update_dist", "moby.hit_flag", "bomb.owner", "bomb.fuse", "vec4.w" },
		fns = { "create_moby" },
		hooks = {
			["weapon.bomb_glove.fire"] = pass,
			["collide.sphere_mobys"] = kid_collide,
			["blast.apply"] = function(nxt, strength, hscale, vimpulse, attacker, pos, list, count, exclude, mask, cat, sub)
				local r = kid_blast(nxt, strength, hscale, vimpulse, attacker, pos, list, count, exclude, mask, cat, sub)
				if attacker ~= 0 then
					local ok, m = is_class(attacker, D.missile_class)
					if ok then
						local t = fw.tick()
						local last = split_done[attacker]
						if last == nil or t - last > D.split_rearm then
							split_done[attacker] = t
							local owner = fw.held_moby()
							if owner == 0 then owner = fw.hero() end
							local n = mb_spawn(m.x, m.y, m.z, owner, D.mb_count)
							fw.note("visibomb.b", string.format("missile %d exploded: %d mini bombs queued", attacker, n))
						end
					end
				end
				return r
			end,
		},
		on_tick = function(t)
			if t % 64 == 0 then
				for a, made in pairs(split_done) do
					if t - made > D.split_rearm then split_done[a] = nil end
				end
			end
		end,
	}

	-- Glove of Doom --------------------------------------------------------------------------------------------------------------
	local seen = {} -- agent moby -> tick first seen (originals and twins: a twin never gets a twin)
	local function twin_of(agent)
		local p = moby(agent)
		if p == nil or p.pvar == 0 then return 0 end
		local a = omni.struct("doom_agent", p.pvar)
		if a == nil then return 0 end
		local create = fw.fn("create_moby")
		if create == nil then return 0 end
		local c = create(D.agent_class)
		if c == nil or c == 0 then return 0 end
		seen[c] = fw.tick()
		local jx, jy = (fw.rnd() * 2 - 1) * D.agent_offset, (fw.rnd() * 2 - 1) * D.agent_offset
		local ang = (fw.rnd() * 2 - 1) * D.agent_turn
		local co, si = math.cos(ang), math.sin(ang)
		local cm = omni.struct("moby", c)
		omni.struct_set("moby", c, "visible", 1)
		omni.struct_set("moby", c, "x", p.x + jx)
		omni.struct_set("moby", c, "y", p.y + jy)
		omni.struct_set("moby", c, "z", p.z)
		omni.struct_set("moby", c, "scale", p.scale)
		omni.struct_set("moby", c, "light0", p.light0)
		omni.struct_set("moby", c, "light1", p.light1)
		omni.struct_set("moby", c, "rot_x", p.rot_x)
		omni.struct_set("moby", c, "rot_y", p.rot_y)
		omni.struct_set("moby", c, "yaw", p.yaw)
		omni.struct_set("doom_agent", cm.pvar, "vx", a.vx * co - a.vy * si)
		omni.struct_set("doom_agent", cm.pvar, "vy", a.vx * si + a.vy * co)
		omni.struct_set("doom_agent", cm.pvar, "vz", a.vz)
		omni.struct_set("doom_agent", cm.pvar, "goal_x", a.goal_x)
		omni.struct_set("doom_agent", cm.pvar, "goal_y", a.goal_y)
		omni.struct_set("doom_agent", cm.pvar, "goal_z", a.goal_z)
		omni.struct_set("doom_agent", cm.pvar, "target", a.target)
		omni.struct_set("doom_agent", cm.pvar, "speed", a.speed)
		omni.struct_set("doom_agent", cm.pvar, "owner", a.owner)
		return c
	end
	fw.power{
		w = "glove_of_doom", q = "a",
		needs = { "doom_agent.goal_x", "doom_agent.target", "doom_agent.owner", "moby.light0" },
		fns = { "create_moby" },
		hooks = {
			["projectile.doom_agent.update"] = function(nxt, agent)
				if seen[agent] == nil then
					seen[agent] = fw.tick()
					local alive = omni.mobys{ class = D.agent_class, max = 64 }
					if #alive < D.agent_max then
						local c = twin_of(agent)
						if c ~= 0 then fw.note("glove_of_doom.a", string.format("agent %d got a twin %d", agent, c)) end
					end
				end
				return nxt(agent)
			end,
		},
		on_tick = function(t)
			-- No moby.delete hook: an agent that is gone (deleted state lasts 2 ticks before the slot is reused, or another class) is
			-- dropped every tick, so a new agent in a reused slot gets its twin.
			if next(seen) ~= nil then
				for a, first in pairs(seen) do
					if t - first > 1500 or not is_class(a, D.agent_class) then seen[a] = nil end
				end
			end
		end,
	}
	fw.power{ w = "glove_of_doom", q = "b",
		hooks = { ["collide.sphere_mobys"] = radius_hook(D.agent_class, D.agent_radius, D.agent_explode) } }

	-- Devastator -----------------------------------------------------------------------------------------------------------------
	local function front_enemy(range, cone)
		local hx, hy, hz = fw.hero_pos()
		local fx, fy = fw.forward()
		return fw.nearest_enemy(hx, hy, hz + 1.0, range, { cone = cone, fx = fx, fy = fy, los = true })
	end

	local locks = {} -- rocket moby -> { target, t }
	fw.power{
		w = "devastator", q = "a",
		needs = { "devastator_rocket.target" },
		hooks = {
			-- (pvar_arg, pos, owner, f12..f16): the target is not an argument; the rocket's pvar target is set after the creator.
			["weapon.devastator.fire"] = function(nxt, a0, pos, owner, f0, f1, f2, f3, f4)
				local r = nxt(a0, pos, owner, f0, f1, f2, f3, f4)
				if r ~= nil and r ~= 0 then
					local m = moby(r)
					if m ~= nil and m.pvar ~= 0 then
						local rp = omni.struct("devastator_rocket", m.pvar)
						if rp ~= nil and rp.target == 0 then
							local e, d = front_enemy(D.lock_range, D.lock_cone)
							if e ~= 0 then
								omni.struct_set("devastator_rocket", m.pvar, "target", e)
								locks[r] = { target = e, t = fw.tick() }
								fw.note("devastator.a", string.format("rocket %d locked on moby %d (%.1f m)", r, e, d))
							end
						end
					end
				end
				return r
			end,
			-- keeps the lock while the rocket flies (the game's own retarget may clear it)
			["projectile.devastator_rocket.update"] = function(nxt, rocket)
				local l = locks[rocket]
				if l ~= nil then
					local ok, m = is_class(rocket, 153)
					if ok and fw.alive(l.target) then
						local rp = omni.struct("devastator_rocket", m.pvar)
						if rp ~= nil and rp.target == 0 then omni.struct_set("devastator_rocket", m.pvar, "target", l.target) end
					else
						locks[rocket] = nil
					end
				end
				return nxt(rocket)
			end,
		},
		on_tick = function(t)
			if next(locks) ~= nil then
				for a, l in pairs(locks) do
					if t - l.t > 600 or not is_class(a, 153) then locks[a] = nil end
				end
			end
		end,
	}
	fw.power{
		w = "devastator", q = "b",
		hooks = {
			["weapon.devastator.fire"] = function(nxt, a0, pos, owner, f0, f1, f2, f3, f4)
				local r1 = nxt(a0, pos, owner, f0, f1, f2, f3 - D.twin_yaw, f4)
				local r2 = nxt(a0, pos, owner, f0, f1, f2, f3 + D.twin_yaw, f4)
				if r1 == nil or r1 == 0 then return r2 end
				return r1
			end,
		},
	}

	-- R.Y.N.O. -------------------------------------------------------------------------------------------------------------------
	fw.power{
		w = "ryno", q = "a",
		hooks = {
			["weapon.ryno.fire"] = function(nxt, height, yaw, pitch, owner, pos, target)
				local r1 = nxt(height, yaw - D.twin_yaw, pitch, owner, pos, target)
				local r2 = nxt(height, yaw + D.twin_yaw, pitch, owner, pos, target)
				if r1 == nil or r1 == 0 then return r2 end
				return r1
			end,
		},
	}
	fw.power{
		w = "ryno", q = "b",
		hooks = {
			["weapon.ryno.fire"] = function(nxt, height, yaw, pitch, owner, pos, target)
				if target == 0 then
					local e, d = front_enemy(D.ryno_range, D.ryno_cone)
					if e ~= 0 then
						target = e
						fw.note("ryno.b", string.format("rocket target 0 -> moby %d (%.1f m)", e, d))
					end
				end
				return nxt(height, yaw, pitch, owner, pos, target)
			end,
		},
	}

	-- Blaster --------------------------------------------------------------------------------------------------------------------
	local track = {} -- shot moby -> { x, y, z, last, target, next, n }
	fw.power{
		w = "blaster", q = "a",
		needs = { "blaster_shot.aim_x", "blaster_shot.owner" },
		hooks = {
			["projectile.blaster_shot.update"] = function(nxt, shot)
				local t = fw.tick()
				local m = moby(shot)
				local e = track[shot]
				if m ~= nil then
					if e == nil or t - e.last > 2 then
						track[shot] = { x = m.x, y = m.y, z = m.z, last = t, target = 0, next = 0, n = 1 }
					else
						e.last = t
						if e.n == 1 then
							e.n = 2
							local p = omni.struct("blaster_shot", m.pvar)
							local dx, dy, dz = m.x - e.x, m.y - e.y, m.z - e.z
							local len = math.sqrt(dx * dx + dy * dy + dz * dz)
							if p ~= nil and len > 0.05 and p.owner == fw.hero() and p.aim_x == 0 and p.aim_y == 0 and p.aim_z == 0 then
								local en = fw.nearest_enemy(m.x, m.y, m.z, D.seek_range,
									{ cone = D.seek_cone, fx = dx / len, fy = dy / len, fz = dz / len, los = true })
								if en ~= 0 then e.target = en end
							end
						end
						if e.target ~= 0 and t >= e.next then
							e.next = t + D.seek_every
							if fw.alive(e.target) then
								local ax, ay, az = fw.aim_point(e.target)
								omni.struct_set("blaster_shot", m.pvar, "aim_x", ax)
								omni.struct_set("blaster_shot", m.pvar, "aim_y", ay)
								omni.struct_set("blaster_shot", m.pvar, "aim_z", az)
							else
								e.target = 0
							end
						end
					end
				end
				return nxt(shot)
			end,
		},
		on_tick = function(t)
			if t % 64 == 0 then
				for shot, e in pairs(track) do
					if e.last < t - D.seek_forget then track[shot] = nil end
				end
			end
		end,
	}

	-- Twin Shot: the game's creator runs again one tick later through the hook point (omni.fn on the hook id; in_second keeps that
	-- call from queuing again). The creator spends no ammo (the held update did). If the point cannot be called, both shots are
	-- made in the same tick instead.
	local BLASTER_SIG = "u32(f32,f32,f32,f32,u32,u32,u32)"
	local twin_q, in_second = {}, false
	local twin_fn = nil -- nil = not looked up yet, false = not callable
	local function turn_shot(r)
		local m = moby(r)
		if m == nil then return end
		omni.struct_set("moby", r, "yaw", m.yaw + D.twin_shot_yaw)
		if m.pvar ~= 0 then
			local p = omni.struct("blaster_shot", m.pvar)
			if p ~= nil then omni.struct_set("blaster_shot", m.pvar, "fallback_yaw", p.fallback_yaw + D.twin_shot_yaw) end
		end
	end
	fw.power{
		w = "blaster", q = "b",
		needs = { "blaster_shot.fallback_yaw", "vec4.w" },
		hooks = {
			["weapon.blaster.fire"] = function(nxt, f0, f1, f2, f3, iarg, vec, target)
				local r = nxt(f0, f1, f2, f3, iarg, vec, target)
				if in_second or r == nil or r == 0 or not holding("blaster") then return r end
				if twin_fn == false then
					local r2 = nxt(f0, f1, f2, f3, iarg, vec, target)
					if r2 ~= nil and r2 ~= 0 then turn_shot(r2) end
				elseif #twin_q < 8 then
					local v = omni.struct("vec4", vec)
					table.insert(twin_q, { f0, f1, f2, f3, iarg, target, v.x, v.y, v.z, v.w, t = fw.tick() })
				end
				return r
			end,
		},
		on_tick = function(t)
			if #twin_q == 0 then return end
			local q = twin_q
			twin_q = {}
			if twin_fn == nil then
				twin_fn = fw.fn("rac1.omni.weapon.blaster.fire", BLASTER_SIG) or false
				if twin_fn == false then fw.log("powers: blaster.b: the shot creator cannot be called here: twin shots in the same tick") end
			end
			if twin_fn == false or not holding("blaster") then return end
			for _, e in ipairs(q) do
				if t - e.t <= D.twin_shot_age then
					local tgt = e[6]
					if tgt ~= 0 and not fw.alive(tgt) then tgt = 0 end
					local shot = 0
					omni.with_stack(16, function(a)
						omni.struct_set("vec4", a, "x", e[7])
						omni.struct_set("vec4", a, "y", e[8])
						omni.struct_set("vec4", a, "z", e[9])
						omni.struct_set("vec4", a, "w", e[10])
						in_second = true
						local ok, r = pcall(twin_fn, e[1], e[2], e[3], e[4], e[5], a, tgt)
						in_second = false
						if ok and type(r) == "number" then shot = r end
					end)
					if shot ~= 0 then turn_shot(shot) end
				end
			end
		end,
	}

	-- Pyrocitor ------------------------------------------------------------------------------------------------------------------
	-- Wide Fan is registered first: its extra flames then pass through Long Flame's handler too (chain order = registration order).
	local last_fan = -1000
	fw.power{
		w = "pyrocitor", q = "b",
		needs = { "vec4.w" },
		hooks = {
			["weapon.flame.create"] = function(nxt, range, pos, vel, flags)
				local r = nxt(range, pos, vel, flags)
				if bit32.band(flags, D.lead_flag) == D.lead_flag and holding("pyrocitor") then
					local v = omni.struct("vec4", vel)
					local vx, vy, vz, vw = v.x, v.y, v.z, v.w
					for _, sign in ipairs({ 1, -1 }) do
						local a = sign * D.fan_spread
						local co, si = math.cos(a), math.sin(a)
						omni.with_stack(16, function(s)
							omni.struct_set("vec4", s, "x", vx * co - vy * si)
							omni.struct_set("vec4", s, "y", vx * si + vy * co)
							omni.struct_set("vec4", s, "z", vz)
							omni.struct_set("vec4", s, "w", vw)
							nxt(range, pos, s, flags)
						end)
					end
					last_fan = fw.tick()
				end
				return r
			end,
		},
		-- the game's flame damage follows its own particles only: the extra band gets hits through the game's hit path
		on_tick = function(t)
			if t % D.fan_every ~= 0 or t - last_fan > 2 then return end
			local held = fw.held_moby()
			if held == 0 or not fw.can_hit() then return end
			-- credited to the Pyrocitor even when another weapon was swapped in meanwhile (b84 G m1)
			local fan_atk, fan_cls = fw.attacker_for("pyrocitor", held)
			local hx, hy, hz = fw.hero_pos()
			local fx, fy = fw.forward()
			for _, e in ipairs(fw.enemies_near(hx, hy, hz + 0.8, D.fan_radius, 8)) do
				local m = moby(e.a)
				if m ~= nil then
					local dx, dy = m.x - hx, m.y - hy
					local dl = math.sqrt(dx * dx + dy * dy)
					if dl > 0.01 then
						local c = (dx * fx + dy * fy) / dl
						if c >= D.fan_cone_min and c <= D.fan_cone_max then
							fw.hit(e.a, D.fan_damage, fan_atk, 0x10000, dx / dl, dy / dl, 0, fan_cls)
						end
					end
				end
			end
		end,
	}
	fw.power{
		w = "pyrocitor", q = "a",
		needs = { "flame.life", "flame.start_life" },
		hooks = {
			["weapon.flame.create"] = function(nxt, range, pos, vel, flags)
				if not holding("pyrocitor") then return nxt(range, pos, vel, flags) end
				local r = nxt(range, pos, vel, flags)
				if r ~= nil and r ~= 0 then
					local f = omni.struct("flame", r)
					if f ~= nil then
						local nl = math.min(255, math.floor(f.life * D.flame_mult + 0.5))
						omni.struct_set("flame", r, "life", nl)
						omni.struct_set("flame", r, "start_life", nl)
					end
				end
				return r
			end,
		},
	}
end

return M
