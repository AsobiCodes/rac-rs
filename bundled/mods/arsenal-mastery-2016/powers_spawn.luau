--!nonstrict
-- Arsenal Mastery 2016 (build 81, package P3): the "?" powers that make extra shots with the weapons' own spawn functions
-- (Lancer, Bouncer, Minirocket, Meteor Gun = the Lava Gun's evolved form). powers.luau requires this file and calls:
--   X.setup(api, owned_on) -> ready   from powers.setup (main chunk: omni.hook is allowed only there). owned_on(slot, qslot) -> bool =
--                                     that "?" cell is owned. ready["<slot><qslot>"] = true (slot in decimal, e.g. "30a" = Lancer A)
--                                     for each power this exe can run.
--   X.on_frame(t)                     every tick: fires the queued extra shots.
--   X.stats                           counters (extra mobys made per power, dropped queue entries) for logs / tests.
-- RULES (B81_PLAN.md, b79\w\POWERS.md, b81\handoff_P.md):
-- - Every hook calls original once with the game's own arguments and returns its value (only Long Shot changes an argument: the
--   bolt range).
-- - From INSIDE a hook, original(...) goes straight to the game. omni.fn(id) (used from X.on_frame) runs the WHOLE hook chain, this
--   file's hooks included: `extra` is true during such calls and every hook here then passes the call straight to the game.
-- - The game's hit queue merges the hits of one field on one target, so extra shots that fly the same path as the game's shot go out
--   one tick later (queued, fired from X.on_frame through omni.fn, with vec4 copies in game memory from omni.with_stack, or the
--   game's own muzzle vec4 moved and restored).
-- - Caps: at most CAP_SHOT extra mobys per tick from the hooks and per tick from the queue (a shot or a burst is one tick), at most
--   CAP_Q queue entries; an entry is dropped when its level changed, its weapon moby is gone or no longer in hand, or its muzzle
--   moved. Shooter powers act only while that weapon is in Ratchet's hand (enemies may run the same code); the Bouncer burst needs
--   no hand test (the bomb bursts after a weapon switch too).
-- Hook facts [C b79\w\POWERS.md, rac2.json "about"]: lancer.fire / .heavy_fire u32(muzzle*, held, target, f32 range) -> bolt;
-- bouncer.split void(bomb) loops gp+0x1be4 times (17 on level 0) over bouncer.bomblet u32(pos*, vel*, index, heavy) -> bomblet;
-- minirocket.fire u32(owner, pos*, target, state, f12..f15) -> rocket (base form and Megarocket); meteor.blob u32(held, target,
-- muzzle*, dir*) -> blob (only the Meteor Gun calls it).
local omni = omni
local game = require("game")

local X = {}

local H = "rac2.omni.weapon."
local LANCER, BOUNCER, ROCKET, LAVA = 0x1e, 0x25, 0x1b, 0x1d

local SIDE_BOLT = 0.35 -- metres beside the muzzle for the extra Lancer bolts
local SIDE_ROCKET = 0.4 -- Twin Salvo
local BOMBLET_TURN = math.rad(20) -- More Bomblets: the extra bomblet's velocity turned about the up axis
local RAIN_N, RAIN_N_WITH_A = 12, 8 -- Bomb Rain bomblets (fewer when More Bomblets shares the burst's cap)
local RAIN_UP, RAIN_RING, RAIN_SPEED = 4.5, 1.5, 1.6 -- metres above the burst, ring radius, x the burst's sideways speed
local BURST2_SECS = 0.5 -- Second Burst wait
local ECHO_SECS = 0.4 -- Echo Salvo wait
local MISSILE_UP, MISSILE_SIDE = 3.5, 1.5 -- Missile Rain: metres above / beside the muzzle
local SHOWER_TURN = math.rad(12) -- Meteor Shower: the two extra blobs' direction turned left / right
local METEOR_N, METEOR_UP, METEOR_SPREAD, METEOR_GAP, METEOR_AHEAD = 3, 12.0, 2.5, 4, 12.0 -- Meteor Rain
local CAP_SHOT = 12
local CAP_Q = 8
local LOG_PER_KIND = 3

local O_POS, O_STATE, O_CLASS = 0x10, 0x20, 0xaa
local LO, HI = 0x100000, 0x2000000

local api = nil
local owned = nil
local ready = {} -- ["<slot><qslot>"] = true
local hooked = {} -- [short id] = true
local fns = {} -- [short id] = function or false
local extra = false -- true while this file calls a spawn function through omni.fn (the whole chain)
local tick = 0
local in_frame = false
local spent_key, spent = nil, 0
local queue = {}
local burst = nil -- while bouncer.split's original runs: { first, n, pos, vels, heavy, rain }
local cache, cache_tick = {}, -1
local logged = {}

X.stats = { twin = 0, storm = 0, long = 0, bomblets = 0, burst2 = 0, rain = 0, salvo = 0, echo = 0, missiles = 0, shower = 0,
	meteors = 0, dropped = 0, refused = 0 }

local function log(s) if api ~= nil then pcall(api.log, "spawn: " .. s) end end

local function note(kind, s)
	local n = logged[kind] or 0
	if n >= LOG_PER_KIND then return end
	logged[kind] = n + 1
	log(s)
end

local function has(id)
	local ok, r = pcall(function() return omni.has ~= nil and omni.has(id) == true end)
	return ok and r == true
end

local function ptr(a) return type(a) == "number" and a >= LO and a < HI end

local function rd(t, a)
	local ok, v = pcall(omni.read, t, a)
	if ok then return v end
	return nil
end

-- vec4 helpers (game addresses) -----------------------------------------------------------------------------------------------
local function vread(a)
	return omni.read("f32", a), omni.read("f32", a + 4), omni.read("f32", a + 8), omni.read("f32", a + 12)
end

local function vwrite(a, x, y, z, w)
	omni.write("f32", a, x)
	omni.write("f32", a + 4, y)
	omni.write("f32", a + 8, z)
	if w ~= nil then omni.write("f32", a + 12, w) end
end

-- The moby slot m still holds a live moby of class cls.
local function moby_ok(m, cls)
	if not ptr(m) then return false end
	local s, c = rd("u8", m + O_STATE), rd("i16", m + O_CLASS)
	return s ~= nil and s < 0xfd and c ~= nil and c == cls
end

local function class_of(m)
	if not ptr(m) then return nil end
	return rd("i16", m + O_CLASS)
end

local function hero_pos()
	local ok, m = pcall(function() return omni.fields.rac2.hero.moby end)
	if not ok or not ptr(m) then return nil end
	local okv, x, y, z = pcall(vread, m + O_POS)
	if okv and type(x) == "number" then return x, y, z end
	return nil
end

local function ticks(secs) return math.max(1, math.floor(secs * (game.tps or 50) + 0.5)) end

-- Extra mobys still allowed now (hooks and the queue each have CAP_SHOT per tick); takes n of them.
local function budget(n)
	local key = in_frame and -tick - 1 or tick
	if spent_key ~= key then spent_key, spent = key, 0 end
	local k = math.max(0, math.min(n, CAP_SHOT - spent))
	spent += k
	return k
end

-- Is the "?" cell owned (and, with hand, the weapon in Ratchet's hand)? Cached per tick. Never errors.
local function in_hand(slot)
	local h = game.held()
	if type(h) ~= "number" or h < 0 or h ~= slot then return false end
	local ih = game.in_hand()
	if ih ~= nil and ih >= 0 and ih ~= slot then return false end
	return true
end

local function on(slot, qslot, hand)
	if cache_tick ~= tick then cache, cache_tick = {}, tick end
	local k = tostring(slot) .. qslot .. (hand and "h" or "")
	local v = cache[k]
	if v == nil then
		v = false
		if ready[tostring(slot) .. qslot] == true and owned ~= nil then
			local ok, r = pcall(owned, slot, qslot)
			v = ok and r == true
			if v and hand then
				local ok2, r2 = pcall(in_hand, slot)
				v = ok2 and r2 == true
			end
		end
		cache[k] = v
	end
	return v
end

local function fn_of(id)
	local f = fns[id]
	if f ~= nil then return f end
	f = false
	if hooked[id] and type(omni.fn) == "function" then
		pcall(function()
			local g = omni.fn(H .. id)
			if type(g) == "function" then f = g end
		end)
	end
	fns[id] = f
	return f
end

local function can_queue() return type(omni.fn) == "function" and type(omni.with_stack) == "function" end

local function push(q)
	if #queue >= CAP_Q then
		X.stats.dropped += 1
		return false
	end
	q.level = game.level()
	table.insert(queue, q)
	return true
end

-- Calls f through the whole chain with `extra` set; true when the game made a moby.
local function call_extra(f, ...)
	extra = true
	local ok, r = pcall(f, ...)
	extra = false
	if ok and type(r) == "number" and r ~= 0 then return true end
	if not ok then
		X.stats.refused += 1
		note("refused", "a queued call failed (" .. string.sub(tostring(r), 1, 80) .. ")")
	end
	return false
end

-- Lancer: Twin Bolts (A), Long Shot (B), Bolt Storm (C) ------------------------------------------------------------------------
-- [b80 G3] The extra bolts fire one tick later (hit queue merge, see the top); without omni.fn they fire at once, as in build 79.
local function lancer_core(id, original, muzzle, held, target, range)
	if extra then return original(muzzle, held, target, range) end -- a queued bolt: range already set, no new queue entry
	local a, b, c = on(LANCER, "a", true), on(LANCER, "b", true), on(LANCER, "c", true)
	local r = range
	if b and type(range) == "number" then
		r = range * 2
		X.stats.long += 1
	end
	local ret = original(muzzle, held, target, r)
	if a or c then
		local offs = { SIDE_BOLT }
		if c then table.insert(offs, -SIDE_BOLT) end
		local okv, x, y, z = pcall(vread, muzzle)
		if not okv or type(x) ~= "number" then return ret end
		if fn_of(id) then
			push({ kind = "bolt", due = tick + 1, id = id, muzzle = muzzle, held = held, target = target, range = r, x = x, y = y, z = z,
				offs = offs, storm = c })
		else
			local okr, rx, ry, rz = pcall(game.hero_right)
			if okr and rx ~= nil then
				for _, d in ipairs(offs) do
					if budget(1) > 0 then
						pcall(vwrite, muzzle, x + rx * d, y + ry * d, z + rz * d)
						local ok2, r2 = pcall(original, muzzle, held, target, r)
						if ok2 and tonumber(r2) ~= nil and r2 ~= 0 then
							if c then X.stats.storm += 1 else X.stats.twin += 1 end
						end
					end
				end
				pcall(vwrite, muzzle, x, y, z)
			end
		end
	end
	return ret
end

local function lancer_hook(original, muzzle, held, target, range)
	return lancer_core("lancer.fire", original, muzzle, held, target, range)
end

local function heavy_hook(original, muzzle, held, target, range)
	return lancer_core("lancer.heavy_fire", original, muzzle, held, target, range)
end

-- The muzzle vec4 must still hold the shot's start (else the game reused the buffer: skip).
local function run_bolt(q)
	if not on(LANCER, "a", true) and not on(LANCER, "c", true) then return end
	local f = fn_of(q.id)
	if not f then return end
	local okr, rx, ry, rz = pcall(game.hero_right)
	if not okr or rx == nil then return end
	local x, y, z = vread(q.muzzle)
	if x ~= q.x or y ~= q.y or z ~= q.z then
		X.stats.dropped += 1
		return
	end
	for _, d in ipairs(q.offs) do
		if budget(1) > 0 then
			vwrite(q.muzzle, q.x + rx * d, q.y + ry * d, q.z + rz * d)
			if call_extra(f, q.muzzle, q.held, q.target, q.range) then
				if q.storm then X.stats.storm += 1 else X.stats.twin += 1 end
				note("bolt", string.format("%s: extra bolt %+.2f m (range %.1f)", q.storm and "Bolt Storm" or "Twin Bolts", d,
					tonumber(q.range) or 0))
			end
		end
	end
	vwrite(q.muzzle, q.x, q.y, q.z)
end

-- Bouncer: More Bomblets (A), Second Burst (B), Bomb Rain (C) ------------------------------------------------------------------
-- Bomb Rain: RAIN_N bomblets on a ring above the burst, made from INSIDE the burst's first bomblet call (the game's own pos / vel
-- vec4s moved and restored), so they need no omni.fn.
local function rain(original, pos, vel, index, heavy, px, py, pz, pw, vx, vy, vz, vw, n)
	local hs = math.sqrt(vx * vx + vy * vy)
	if hs < 0.01 then hs = math.sqrt(vx * vx + vy * vy + vz * vz) * 0.7 end
	if hs < 0.01 then hs = 0.1 end
	local made = 0
	local k = budget(n)
	for i = 0, k - 1 do
		local ang = (i / k) * 2 * math.pi
		local cs, sn = math.cos(ang), math.sin(ang)
		pcall(vwrite, pos, px + cs * RAIN_RING, py + sn * RAIN_RING, pz + RAIN_UP, pw)
		pcall(vwrite, vel, cs * hs * RAIN_SPEED, sn * hs * RAIN_SPEED, 0, vw)
		local ok, r = pcall(original, pos, vel, index, heavy)
		if ok and tonumber(r) ~= nil and r ~= 0 then made += 1 end
	end
	pcall(vwrite, pos, px, py, pz, pw)
	pcall(vwrite, vel, vx, vy, vz, vw)
	X.stats.rain += made
	note("rain", string.format("Bomb Rain: %d bomblets %.1f m over %.1f %.1f %.1f (speed %.3f)", made, RAIN_UP, px, py, pz, hs))
end

local function bomblet_hook(original, pos, vel, index, heavy)
	if extra then return original(pos, vel, index, heavy) end
	local okp, px, py, pz, pw = pcall(vread, pos)
	local okv, vx, vy, vz, vw = pcall(vread, vel)
	local good = okp and okv and type(px) == "number" and type(vx) == "number"
	local ret = original(pos, vel, index, heavy)
	if not good then return ret end
	local b = burst
	if b ~= nil then
		b.n += 1
		if b.pos == nil then b.pos = { px, py, pz, pw } end
		b.heavy = heavy
		if #b.vels < 32 then table.insert(b.vels, { vx, vy, vz, vw, index }) end
		if b.rain and b.n == 1 then
			rain(original, pos, vel, index, heavy, px, py, pz, pw, vx, vy, vz, vw, on(BOUNCER, "a") and RAIN_N_WITH_A or RAIN_N)
		end
	end
	if type(index) == "number" and index % 2 == 0 and on(BOUNCER, "a") and budget(1) > 0 then
		local cs, sn = math.cos(BOMBLET_TURN), math.sin(BOMBLET_TURN)
		pcall(vwrite, vel, vx * cs - vy * sn, vx * sn + vy * cs, vz)
		local ok, r = pcall(original, pos, vel, index, heavy)
		pcall(vwrite, vel, vx, vy, vz)
		if ok and tonumber(r) ~= nil and r ~= 0 then
			X.stats.bomblets += 1
			note("bomblets", string.format("More Bomblets: extra bomblet for index %d", index))
		end
	end
	return ret
end

local function split_hook(original, bomb)
	if extra then
		original(bomb)
		return
	end
	local b2, c = on(BOUNCER, "b"), on(BOUNCER, "c")
	if not b2 and not c then
		original(bomb)
		return
	end
	burst = { n = 0, pos = nil, vels = {}, heavy = 0, rain = c }
	original(bomb)
	local rec = burst
	burst = nil
	if rec.n == 0 then note("split", "a burst made no bomblet call this file saw") end
	if b2 and rec.pos ~= nil and #rec.vels > 0 and fn_of("bouncer.bomblet") and can_queue() then
		-- the second burst: up to CAP_SHOT of the burst's own velocities, spread evenly over it
		local pick = {}
		local n = #rec.vels
		local k = math.min(n, CAP_SHOT)
		for i = 0, k - 1 do table.insert(pick, rec.vels[math.floor(i * n / k) + 1]) end
		push({ kind = "burst2", due = tick + ticks(BURST2_SECS), pos = rec.pos, vels = pick, heavy = rec.heavy })
	end
end

local function run_burst2(q)
	if not on(BOUNCER, "b") then return end
	local f = fn_of("bouncer.bomblet")
	if not f then return end
	local made = 0
	local k = budget(#q.vels)
	if k == 0 then return end
	omni.with_stack(32, function(a)
		local p = q.pos
		for i = 1, k do
			local v = q.vels[i]
			vwrite(a, p[1], p[2], p[3], p[4])
			vwrite(a + 16, v[1], v[2], v[3], v[4])
			if call_extra(f, a, a + 16, v[5], q.heavy) then made += 1 end
		end
	end)
	X.stats.burst2 += made
	note("burst2", string.format("Second Burst: %d of %d bomblets at %.1f %.1f %.1f", made, k, q.pos[1], q.pos[2], q.pos[3]))
end

-- Minirocket: Twin Salvo (A), Echo Salvo (B), Missile Rain (C) -----------------------------------------------------------------
local function rocket_hook(original, owner, pos, target, state, f12, f13, f14, f15)
	if extra then return original(owner, pos, target, state, f12, f13, f14, f15) end
	local ret = original(owner, pos, target, state, f12, f13, f14, f15)
	local a, b, c = on(ROCKET, "a", true), on(ROCKET, "b", true), on(ROCKET, "c", true)
	if not a and not b and not c then return ret end
	local okv, x, y, z, w = pcall(vread, pos)
	if not okv or type(x) ~= "number" then return ret end
	local function again()
		local ok, r = pcall(original, owner, pos, target, state, f12, f13, f14, f15)
		return ok and tonumber(r) ~= nil and r ~= 0
	end
	if a then
		local okr, rx, ry, rz = pcall(game.hero_right)
		if okr and rx ~= nil then
			for _, d in ipairs({ SIDE_ROCKET, -SIDE_ROCKET }) do
				if budget(1) > 0 then
					pcall(vwrite, pos, x + rx * d, y + ry * d, z + rz * d)
					if again() then X.stats.salvo += 1 end
				end
			end
			note("salvo", string.format("Twin Salvo: %d rockets so far", X.stats.salvo))
		end
	end
	if c then
		local made = 0
		for i = 0, 3 do
			if budget(1) > 0 then
				local sx = (i % 2 == 0) and MISSILE_SIDE or -MISSILE_SIDE
				local sy = (i < 2) and MISSILE_SIDE or -MISSILE_SIDE
				pcall(vwrite, pos, x + sx, y + sy, z + MISSILE_UP)
				if again() then made += 1 end
			end
		end
		X.stats.missiles += made
		note("missiles", string.format("Missile Rain: %d rockets from %.1f m above (target 0x%x)", made, MISSILE_UP, tonumber(target) or 0))
	end
	pcall(vwrite, pos, x, y, z)
	if b and fn_of("minirocket.fire") and can_queue() then
		local hx, hy, hz = hero_pos()
		if hx ~= nil then
			push({ kind = "echo", due = tick + ticks(ECHO_SECS), owner = owner, ocls = class_of(owner), x = x, y = y, z = z, w = w,
				hx = hx, hy = hy, hz = hz, target = target, tcls = class_of(target), state = state, f12 = f12, f13 = f13, f14 = f14,
				f15 = f15, twin = a })
		end
	end
	return ret
end

-- The echo starts where the shot started, moved with Ratchet since; it homes on the shot's target while that moby lives.
local function run_echo(q)
	if not on(ROCKET, "b", true) then return end
	if q.ocls == nil or not moby_ok(q.owner, q.ocls) then
		X.stats.dropped += 1
		return
	end
	local f = fn_of("minirocket.fire")
	if not f then return end
	local hx, hy, hz = hero_pos()
	if hx == nil then return end
	local x, y, z = q.x + (hx - q.hx), q.y + (hy - q.hy), q.z + (hz - q.hz)
	local tgt = q.target
	if tgt ~= 0 and (q.tcls == nil or not moby_ok(tgt, q.tcls)) then tgt = 0 end
	local offs = { 0 }
	if q.twin and on(ROCKET, "a", true) then
		offs = { 0, SIDE_ROCKET, -SIDE_ROCKET }
	end
	local okr, rx, ry, rz = pcall(game.hero_right)
	if not okr or rx == nil then rx, ry, rz = 0, 0, 0 end
	local made = 0
	local k = budget(#offs)
	if k == 0 then return end
	omni.with_stack(16, function(a)
		for i = 1, k do
			local d = offs[i]
			vwrite(a, x + rx * d, y + ry * d, z + rz * d, q.w)
			if call_extra(f, q.owner, a, tgt, q.state, q.f12, q.f13, q.f14, q.f15) then made += 1 end
		end
	end)
	X.stats.echo += made
	note("echo", string.format("Echo Salvo: %d rockets from %.1f %.1f %.1f (target 0x%x)", made, x, y, z, tgt))
end

-- Meteor Gun (Lava Gun B / C): Meteor Shower, Meteor Rain ----------------------------------------------------------------------
local function blob_hook(original, held, target, muzzle, dir)
	if extra then return original(held, target, muzzle, dir) end
	local ret = original(held, target, muzzle, dir)
	local b, c = on(LAVA, "b", true), on(LAVA, "c", true)
	if not b and not c then return ret end
	if not fn_of("meteor.blob") or not can_queue() then return ret end
	local okm, mx, my, mz, mw = pcall(vread, muzzle)
	local okd, dx, dy, dz, dw = pcall(vread, dir)
	if not okm or not okd or type(mx) ~= "number" or type(dx) ~= "number" then return ret end
	local hx, hy, hz = hero_pos()
	local hcls, tcls = class_of(held), class_of(target)
	local function entry(kind, left)
		return { kind = kind, due = tick + 1, left = left, held = held, hcls = hcls, target = target, tcls = tcls,
			m = { mx, my, mz, mw }, d = { dx, dy, dz, dw }, hx = hx, hy = hy, hz = hz }
	end
	if b then push(entry("shower", 0)) end
	if c then push(entry("meteor", METEOR_N)) end
	return ret
end

local function held_ok(q) return q.hcls ~= nil and moby_ok(q.held, q.hcls) end

local function moved_muzzle(q)
	local x, y, z = q.m[1], q.m[2], q.m[3]
	if q.hx ~= nil then
		local hx, hy, hz = hero_pos()
		if hx ~= nil then x, y, z = x + (hx - q.hx), y + (hy - q.hy), z + (hz - q.hz) end
	end
	return x, y, z
end

local function live_target(q)
	if q.target ~= 0 and q.tcls ~= nil and moby_ok(q.target, q.tcls) then return q.target end
	return 0
end

local function run_shower(q)
	if not on(LAVA, "b", true) or not held_ok(q) then return end
	local f = fn_of("meteor.blob")
	if not f then return end
	local x, y, z = moved_muzzle(q)
	local d = q.d
	local tgt = live_target(q)
	local made = 0
	local k = budget(2)
	if k == 0 then return end
	omni.with_stack(32, function(a)
		for i = 1, k do
			local ang = (i == 1) and SHOWER_TURN or -SHOWER_TURN
			local cs, sn = math.cos(ang), math.sin(ang)
			vwrite(a, x, y, z, q.m[4])
			vwrite(a + 16, d[1] * cs - d[2] * sn, d[1] * sn + d[2] * cs, d[3], d[4])
			if call_extra(f, q.held, tgt, a, a + 16) then made += 1 end
		end
	end)
	X.stats.shower += made
	note("shower", string.format("Meteor Shower: %d blobs at +-%d deg", made, math.floor(math.deg(SHOWER_TURN) + 0.5)))
end

-- One meteor per METEOR_GAP ticks, METEOR_UP metres over the target (or METEOR_AHEAD metres along the shot), falling straight down
-- with the shot's own speed. Returns true while meteors are left.
local function run_meteor(q)
	if not on(LAVA, "c", true) or not held_ok(q) then return false end
	local f = fn_of("meteor.blob")
	if not f then return false end
	local d = q.d
	local len = math.sqrt(d[1] * d[1] + d[2] * d[2] + d[3] * d[3])
	if len < 1e-6 then return false end
	local tgt = live_target(q)
	local px, py, pz
	if tgt ~= 0 then
		local ok, x, y, z = pcall(vread, tgt + O_POS)
		if ok and type(x) == "number" then px, py, pz = x, y, z end
	end
	if px == nil then
		local x, y, z = moved_muzzle(q)
		px, py, pz = x + d[1] / len * METEOR_AHEAD, y + d[2] / len * METEOR_AHEAD, z + d[3] / len * METEOR_AHEAD
	end
	if budget(1) == 0 then return true end
	local made = false
	omni.with_stack(32, function(a)
		vwrite(a, px + (math.random() * 2 - 1) * METEOR_SPREAD, py + (math.random() * 2 - 1) * METEOR_SPREAD, pz + METEOR_UP, q.m[4])
		vwrite(a + 16, 0, 0, -len, d[4])
		made = call_extra(f, q.held, tgt, a, a + 16)
	end)
	if made then
		X.stats.meteors += 1
		note("meteor", string.format("Meteor Rain: meteor over %.1f %.1f %.1f (target 0x%x)", px, py, pz, tgt))
	end
	q.left -= 1
	q.due = tick + METEOR_GAP
	return q.left > 0
end

-- Queue --------------------------------------------------------------------------------------------------------------------------
local RUN = { bolt = run_bolt, burst2 = run_burst2, echo = run_echo, shower = run_shower, meteor = run_meteor }

function X.on_frame(_t)
	tick += 1
	if #queue == 0 then return end
	local list = queue
	queue = {}
	local keep = {}
	local lv = game.level()
	in_frame = true
	for _, q in ipairs(list) do
		if q.level ~= lv then
			X.stats.dropped += 1
		elseif tick < q.due then
			table.insert(keep, q)
		else
			local ok, more = pcall(RUN[q.kind], q)
			extra = false
			if ok and more == true then table.insert(keep, q) end
			if not ok then note("error", "queued " .. tostring(q.kind) .. " failed (" .. string.sub(tostring(more), 1, 80) .. ")") end
		end
	end
	in_frame = false
	for _, q in ipairs(queue) do
		if #keep < CAP_Q then table.insert(keep, q) else X.stats.dropped += 1 end
	end
	queue = keep
end

-- Setup --------------------------------------------------------------------------------------------------------------------------
local HOOKS = {
	{ id = "lancer.fire", fn = lancer_hook },
	{ id = "lancer.heavy_fire", fn = heavy_hook },
	{ id = "bouncer.split", fn = split_hook },
	{ id = "bouncer.bomblet", fn = bomblet_hook },
	{ id = "minirocket.fire", fn = rocket_hook },
	{ id = "meteor.blob", fn = blob_hook },
}

-- power key -> { hook ids that must all be taken, needs omni.fn + omni.with_stack }
local NEEDS = {
	[tostring(LANCER) .. "a"] = { { "lancer.fire", "lancer.heavy_fire" }, false },
	[tostring(LANCER) .. "b"] = { { "lancer.fire", "lancer.heavy_fire" }, false },
	[tostring(LANCER) .. "c"] = { { "lancer.fire", "lancer.heavy_fire" }, false },
	[tostring(BOUNCER) .. "a"] = { { "bouncer.bomblet" }, false },
	[tostring(BOUNCER) .. "b"] = { { "bouncer.split", "bouncer.bomblet" }, true },
	[tostring(BOUNCER) .. "c"] = { { "bouncer.split", "bouncer.bomblet" }, false },
	[tostring(ROCKET) .. "a"] = { { "minirocket.fire" }, false },
	[tostring(ROCKET) .. "b"] = { { "minirocket.fire" }, true },
	[tostring(ROCKET) .. "c"] = { { "minirocket.fire" }, false },
	[tostring(LAVA) .. "b"] = { { "meteor.blob" }, true },
	[tostring(LAVA) .. "c"] = { { "meteor.blob" }, true },
}

function X.setup(a, owned_on)
	api = a
	owned = owned_on
	ready = {}
	local taken, missing = {}, {}
	if type(omni.hook) ~= "function" then
		log("no omni.hook in this loader: no spawn power")
		return {}
	end
	for _, h in ipairs(HOOKS) do
		local id = H .. h.id
		if has(id) then
			local ok, err = pcall(omni.hook, id, h.fn)
			if ok then
				hooked[h.id] = true
				table.insert(taken, h.id)
			else
				log("hook " .. h.id .. " failed (" .. string.sub(tostring(err), 1, 80) .. ")")
			end
		else
			table.insert(missing, h.id)
		end
	end
	local out, n = {}, 0
	local q = can_queue()
	for k, need in pairs(NEEDS) do
		local ok = not need[2] or q
		for _, id in ipairs(need[1]) do
			if not hooked[id] then ok = false end
		end
		if ok then
			out[k] = true
			ready[k] = true
			n += 1
		end
	end
	log(string.format("%d of 11 ready, hooks taken: %s%s%s", n, (#taken > 0 and table.concat(taken, " ") or "none"),
		(#missing > 0 and ("; not in this build: " .. table.concat(missing, " ")) or ""), q and "" or "; no omni.fn / with_stack"))
	return out
end

return X
