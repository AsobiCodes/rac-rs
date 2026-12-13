--!nonstrict
-- Arsenal Mastery 2016 0.7.2 (build 106, package AMF1; ledger R58): setting "Enemies" x1 / x2 / x4 (key enemy_count, choice "1" "2" "4",
-- default "1" = the game as it is: this file then asks the game for nothing and logs one line).
--
-- Both games, one path. Every live enemy near the hero (R&C1: admitted by the game this frame; R&C2: within SCAN_R m) gets 1 (x2) or 3 (x4) copies beside it, one copy per tick, made by
-- the host: omni.spawn_like(original, {x, y, z}) -> copy | nil, reason (rac-rs host ABI 1.8). Which mobys are enemies:
--   R&C1: omni.mobys{enemy = true}: the game's own enemy test (in the target registry, enemy class type, health left).
--   R&C2: the binding has no enemy query (rac2.json mobys "enemies": false: omni.mobys{enemy = true} answers -1), so this file asks
--         omni.mobys{near = hero} and tests each moby itself: live (state < 0x80), class header (+0x24) type i16 +0x46 == 5 (the
--         host's own "enemy" test), and when it has a damage record (+0x34 & 0x20) health left.
--   Both: a moby with uid +0xb2 == 0xffff is a copy (both hosts write it; retail leaves placed uids >= 0 and spawned ones 0 on R&C2):
--         never copied again (also copies a quick load brought back).
-- The host decides which enemy can be copied and makes the copy with the game's own spawn (the original's record and pvar; the copy's
-- death never marks the original's placement killed); it refuses bosses and the enemies whose copy could break the game (tied to other
-- mobys, set pieces / squads, and on R&C1 mission enemies), and a pool without room; each refusal is logged with its reason. This file
-- picks the spot, paces the copies and keeps the counts:
--   spot     = 2.5 .. 4 m from the original (omni.raycast). The floor under the original is probed first: the copy stands on a floor
--              within STEP m of it, at the original's own height above its floor (walkers on the floor, hovering enemies over it); an
--              original with no floor within FLOOR_DOWN m under it (a flyer) gets a copy at its own height. The line from just outside
--              the original's body (BODY m out, EYE m up; a line from its middle can hit its own mesh) to the spot must be clear. Turned
--              per copy index, 1.5 m from other copies. No spot = not copied (the reasons are counted in the log line). An original
--              more than UNDER m below the floor over it is hidden (waiting under an arena floor): not copied.
--   log      = per emptied queue one "round" line: copies made, the mod's own refusals and the host's, each by reason.
--   pace     = at most one copy per tick; a full pool / no level / a busy host / no line test this field pauses copying (the queue keeps
--              its place).
--   caps     = at most CAP_LIVE[x] live copies per level (the pool also holds bolts, shots and sparks).
--   refusals = logged per reason (the first LOG_REFUSE of each); an original is asked once while it lives (never in a loop).
--   "not on this game yet" (an exe / game whose host has no copy) is logged once and switches the setting off for the session.
-- R&C1 only: a health pre-check (full health > BOSS_HP = a boss, as the host's rule) saves the spot search for bosses.
-- Reloads: copies are known by address + class and checked against RAM every scan (a slot that no longer holds a live copy of the class
-- is forgotten). Level change: everything is forgotten. A load of the same level (death, quick load: level_loaded / save_loaded events):
-- originals are asked again, but one that still has a live copy recorded is not copied again.
-- Kills of copies: R&C1 r1_xp's kill path (rac1.omni.damage.resolve) sees them as any enemy. R&C2: retail's kill function gives nothing
-- for uid -1 (no bolts, no XP); drops.luau asks M.copy_class and gives the copy's Raritanium Shards and weapon XP itself.
local omni = omni

local M = {}

local O_POS, O_STATE, O_FLAGS, O_HDR, O_UID = 0x10, 0x20, 0x34, 0x24, 0xb2
local GAME = {
	rac1 = { pvar = 0x78, class = 0xa6, yaw = 0x48, boss_hp = 20.0, enemy_query = true, max = 64 },
	rac2 = { pvar = 0x68, class = 0xaa, yaw = 0xf8, boss_hp = nil, enemy_query = false, max = 128 },
}
local R2_TYPE = 0x46   -- R&C2 class header: i16 type, 5 = enemy (omni_spawn.rs admit)
local CAP_LIVE = { [2] = 32, [4] = 64 }
local BACKOFF = 600
local BUSY = 30
local SCAN_EVERY = 10
local SCAN_R = 30.0
local R_MIN, R_MAX, SPREAD = 2.5, 4.0, 1.5
local BODY, EYE = 1.0, 1.0      -- the line of sight starts BODY m out from the original, EYE m above its position
local FLOOR_DOWN = 6.0          -- the floor under the original is looked for this far down
local STEP = 1.5                -- the copy's floor may differ this much from the original's
local UNDER = 0.4               -- an original this far below the floor over it is hidden (not out yet): not copied
local LO, HI = 0x100000, 0x2000000
local LOG_REFUSE = 4
local DBG = 0                   -- > 0: the first DBG spot searches log every probe (find-out runs only)

local api = nil
local mult = 1
local G = nil        -- GAME[omni.game]
local tick = 0
local level = nil
local seen = {}      -- [original addr] = class (asked once while it lives)
local copies = {}    -- [copy addr] = { cls, of = original addr, x, y }
local queue = {}     -- { m, cls, left, idx }
local later = {}     -- [original addr] = { t = tick to ask again, cls } (hidden under the floor: asked again when it may be out)
local LATER = 100
local live = 0
local wait_until = 0
local refused = {}   -- [reason] = n
local made = 0
local dbg_left = 0
local scans_logged = 0
local round = { made = 0, mod = {}, host = {}, n_mod = 0, n_host = 0 } -- since the last summary line (queue emptied)
local rounds_logged = 0
local LOG_ROUNDS = 8

M.stats = { made = 0, refused = 0, refused_mod = 0, refused_host = 0, full = 0, scans = 0, listed = 0 }

local function log(s) if api ~= nil then pcall(api.log, "enemies: " .. s) end end

local function rd(t, a)
	local ok, v = pcall(omni.read, t, a)
	if ok then return v end
	return nil
end

local function ptr(a) return type(a) == "number" and a >= LO and a < HI end

local function finite(v) return type(v) == "number" and v == v and v > -1e9 and v < 1e9 end

local function alive(m, cls)
	if not ptr(m) then return false end
	local s, c = rd("u8", m + O_STATE), rd("u16", m + G.class)
	return s ~= nil and s < 0x80 and c == cls
end

local function is_copy_uid(m) return rd("u16", m + O_UID) == 0xffff end

-- A copy the host made: live, the class, uid -1 (both hosts write +0xb2 = 0xffff).
local function copy_alive(a, cls) return alive(a, cls) and is_copy_uid(a) end

-- own = the refusal is this file's (spot, boss pre-check, no answer), else the host's (omni.spawn_like's reason). Both are counted per
-- reason for the summary line (numbers in the reason folded, so "class 455 ..." and "class 573 ..." share a line).
local function refuse(why, m, cls, own)
	local n = (refused[why] or 0) + 1
	refused[why] = n
	M.stats.refused += 1
	local key = string.gsub(string.gsub(string.match(why, "^[^:]*") or why, "0x%x+", "#"), "%d+", "#")
	local t = own and round.mod or round.host
	t[key] = (t[key] or 0) + 1
	if own then
		M.stats.refused_mod += 1
		round.n_mod += 1
	else
		M.stats.refused_host += 1
		round.n_host += 1
	end
	if n <= LOG_REFUSE then log(string.format("not copied: moby 0x%x class %d (%s: %s)", m, cls, own and "mod" or "host", why)) end
end

local function reasons(t)
	local out = {}
	for k, n in pairs(t) do table.insert(out, string.format("%d %s", n, k)) end
	table.sort(out)
	return #out > 0 and table.concat(out, "; ") or "none"
end

-- One line per emptied queue (the first LOG_ROUNDS): copies made, the mod's own refusals and the host's, each by reason.
local function summary()
	if round.made + round.n_mod + round.n_host == 0 then return end
	if rounds_logged < LOG_ROUNDS then
		rounds_logged += 1
		log(string.format("round: %d copies made [%d live]; refused by the mod %d (%s); refused by the host %d (%s)", round.made, live,
			round.n_mod, reasons(round.mod), round.n_host, reasons(round.host)))
	end
	round = { made = 0, mod = {}, host = {}, n_mod = 0, n_host = 0 }
end

-- The damage record of a moby (word at the pvar word, only when flag 0x20), or nil.
local function record(m)
	local f = rd("u16", m + O_FLAGS)
	if f == nil or bit32.band(f, 0x20) == 0 then return nil end
	local p = rd("u32", m + G.pvar)
	if not ptr(p) then return nil end
	local c = rd("u32", p)
	if not ptr(c) then return nil end
	return c
end

-- R&C1: the health of an enemy, or nil.
local function health(m)
	local c = record(m)
	if c == nil then return nil end
	return rd("f32", c)
end

-- R&C2: an enemy (the host's class type test) that is alive.
local function r2_enemy(m)
	local s = rd("u8", m + O_STATE)
	if s == nil or s >= 0x80 then return false end
	local hdr = rd("u32", m + O_HDR)
	if not ptr(hdr) or rd("i16", hdr + R2_TYPE) ~= 5 then return false end
	local c = record(m)
	if c ~= nil then
		local h = rd("f32", c)
		if not finite(h) or h <= 0 then return false end
	end
	return true
end

local function hero_pos()
	local ok, x, y, z = pcall(function()
		local p = omni.fields.hero.position
		return p.x, p.y, p.z
	end)
	if ok and finite(x) and finite(y) and finite(z) then return x, y, z end
	local okh, h = pcall(function() return omni.fields.rac2.hero.moby end)
	if okh and ptr(h) then
		x, y, z = rd("f32", h + O_POS), rd("f32", h + O_POS + 4), rd("f32", h + O_POS + 8)
		if finite(x) and finite(y) and finite(z) then return x, y, z end
	end
	return nil
end

local function far_from_copies(x, y)
	for _, c in pairs(copies) do
		if c.x ~= nil and (c.x - x) ^ 2 + (c.y - y) ^ 2 < SPREAD * SPREAD then return false end
	end
	return true
end

-- One line test: true / false and the hit z, or nil when the game cannot test now (no level, the per-field budget of R&C2).
local function cast(x1, y1, z1, x2, y2, z2)
	local ok, hit, _, _, hz = pcall(omni.raycast, x1, y1, z1, x2, y2, z2)
	if not ok or (hit ~= true and hit ~= false) then return nil end
	return hit, hz
end

local function dbg(s)
	if dbg_left > 0 then log("dbg " .. s) end
end

-- A clear spot beside the original for copy number idx: x, y, z; or nil and why ("busy" = no line test now).
local function spot(m, idx)
	local x, y, z = rd("f32", m + O_POS), rd("f32", m + O_POS + 4), rd("f32", m + O_POS + 8)
	if not (finite(x) and finite(y) and finite(z)) then return nil, "no position" end
	local yaw = rd("f32", m + G.yaw)
	if not finite(yaw) or math.abs(yaw) > 100 then yaw = 0 end
	local h0, f0 = cast(x, y, z + EYE, x, y, z - FLOOR_DOWN)
	if h0 == nil then return nil, "busy" end
	local lift = 0
	if h0 == true and finite(f0) then
		-- [b108 C4] a hit at the line's own start (EYE m up) is the enemy's own collision / a surface the start point lies in, not a floor
		-- above it (build 107: Oozla 0018 uid 38 in view, Notak 3002, Maktar 2501 refused "under the floor (1.0 m)"): it stands at z
		-- [b109 B-m2] not blindly: cast again from z + 0.5 m, so a real floor 0.95..1.0 m above (a pool child not out yet) stays refused
		-- [b110 A-m3] the first cast's own start is z + EYE: only a hit AT it (>= EYE - 0.01) is "inside a surface"; a floor 0.4..0.99 m above
		-- is a real floor over a hidden enemy (z + 0.97 was taken for the start in build 109, its re-cast from z + 0.5 could not see it): an
		-- upward cast from z + 0.5 to just under the start also refuses it
		if f0 >= z + EYE - 0.01 then
			local hu, fu = cast(x, y, z + 0.5, x, y, z + EYE + 0.01) -- [b112 A3 / RV111 n3] up to just past the start: a floor at z+0.99..1.0 too
			if hu == nil then return nil, "busy" end
			if hu == true and finite(fu) and fu > z + UNDER then
				-- [b111 A2 / RV110 m2] an up-cast hit is also the enemy's own collision (a flying / hovering box that starts above its
				-- origin, an inner face): it is a floor only when a cast down from just above it comes back on the same height within 5 cm
				-- = a plane seen from below and from above
				-- [b112 A3 / RV111 m1] the down-cast starts just above the up-cast hit and under the start surface (f0), not from z + 1.5:
				-- from there it hit the higher surface first and a real floor at z+0.5..0.94 was no longer refused
				-- [b113 A4 / RV112 m1 m2] when the up-cast hit lies within 12 cm under the start surface there is no room for that down-cast
				-- (it would start under the floor, or inside a box whose bottom is at z+0.93..0.98 and answer at its start = a false
				-- refusal): no cast; a floor only when the first cast hit just UNDER its start (not at it = inside a surface) on the same height
				local hd, fd
				if fu + 0.1 > f0 - 0.02 then
					-- [b114 R / RV113 m3] a 5..12 cm slab / catwalk is a floor too (f0 its top under the start, fu its bottom seen from
					-- below; build 113 refused only |f0 - fu| <= 5 cm); in this branch fu > f0 - 0.12, so every "f0 just under the start"
					-- answer is refused; the start-inside answer (f0 >= z + EYE - 0.002) stays not refused (RV112 m2: a box's false refusal)
					if f0 < z + EYE - 0.002 and f0 - fu <= 0.12 + 0.01 then
						return nil, string.format("under the floor (%.1f m): not out yet", fu - z)
					end
				else
					hd, fd = cast(x, y, math.min(fu + 0.1, f0 - 0.02), x, y, fu - 0.1)
					if hd == nil then return nil, "busy" end
					if hd == true and finite(fd) and math.abs(fd - fu) <= 0.05 then
						return nil, string.format("under the floor (%.1f m): not out yet", fu - z)
					end
				end
				dbg(string.format("0x%x up-cast hit z+%.2f is not a floor (down cast %s %s): own collision, not refused", m, fu - z, tostring(hd), tostring(fd)))
			end
			local h1, f1 = cast(x, y, z + 0.5, x, y, z - FLOOR_DOWN)
			if h1 == nil then return nil, "busy" end
			if h1 == true and finite(f1) and f1 < z + 0.5 - 0.05 then f0 = f1 else f0 = z end
		end
		lift = math.max(0, z - f0)
	else
		f0 = nil
	end
	dbg(string.format("0x%x at (%.2f, %.2f, %.2f) yaw %.2f: floor under %s (lift %.2f)", m, x, y, z, yaw, tostring(f0), lift))
	-- build 106 run r2a (Aranos 0012): 29 "enemies" 0.6..0.8 m UNDER the floor at the hero's feet, none in the pictures (pool children
	-- waiting below the arena floor): a copy of one would stand on the floor before the game lets the original out
	if f0 ~= nil and f0 > z + UNDER then return nil, string.format("under the floor (%.1f m): not out yet", f0 - z) end
	local why = { wall = 0, floor = 0, step = 0, near = 0 }
	local base = yaw + math.pi * 0.5 + idx * 2.399963 -- golden angle per index: copies spread round the original
	for ring = 0, 1 do
		local r = ring == 0 and R_MIN or R_MAX
		for k = 0, 7 do
			local a = base + k * (math.pi / 4)
			local ca, sa = math.cos(a), math.sin(a)
			local cx, cy = x + ca * r, y + sa * r
			if not far_from_copies(cx, cy) then
				why.near += 1
			else
				local l, lz = cast(x + ca * BODY, y + sa * BODY, z + EYE, cx, cy, z + EYE)
				if l == nil then return nil, "busy" end
				if dbg_left > 0 and k == 0 then
					local lc = cast(x, y, z + EYE, cx, cy, z + EYE)
					dbg(string.format("  r %.1f dir %d: line from the middle %s, from %.1f m out %s (hit z %s)", r, k, tostring(lc), BODY,
						tostring(l), tostring(lz)))
				end
				if l == true then
					why.wall += 1
				else
					local fh, fz = cast(cx, cy, z + EYE + 0.5, cx, cy, (f0 or z) - STEP - 1.0)
					if fh == nil then return nil, "busy" end
					if dbg_left > 0 and k == 0 then dbg(string.format("  floor at the spot %s z %s", tostring(fh), tostring(fz))) end
					if f0 == nil then
						-- a flyer (no floor under it): the copy flies at its height; only a floor above that height blocks
						if fh == true and finite(fz) and fz > z - 0.2 then why.step += 1 else return cx, cy, z end
					elseif fh ~= true or not finite(fz) then
						why.floor += 1
					elseif math.abs(fz - f0) >= STEP then
						why.step += 1
					else
						return cx, cy, fz + lift
					end
				end
			end
		end
	end
	return nil, string.format("no clear spot: wall %d, no floor %d, other floor height %d, other copies %d", why.wall, why.floor,
		why.step, why.near)
end

-- What a refusal means for the queue: "off" = this host has no copy (setting off), "wait" = try the same enemy later, else refused.
local function kind(why)
	if why == nil then return "refused" end
	if why == "busy" then return "wait" end
	if string.find(why, "not out yet", 1, true) then return "later" end
	if string.find(why, "not on this game yet", 1, true) then return "off" end
	if string.find(why, "pool", 1, true) and (string.find(why, "full", 1, true) or string.find(why, "room", 1, true)) then return "full" end
	if string.find(why, "no level running", 1, true) or string.find(why, "no game machine", 1, true)
		or string.find(why, "is being made", 1, true) or string.find(why, "spawn took", 1, true)
		or string.find(why, "pool moved", 1, true) then return "wait" end
	return "refused"
end

-- One copy of m, index idx. Returns the copy, or nil and why.
local function copy_one(m, idx)
	local sx, sy, sz_or_why = spot(m, idx)
	if dbg_left > 0 and sy ~= "busy" then dbg_left -= 1 end
	if sx == nil then return nil, sy, true end
	local ok, c, why = pcall(omni.spawn_like, m, { sx, sy, sz_or_why })
	if not ok then return nil, "spawn_like failed: " .. string.sub(tostring(c), 1, 100), true end
	if type(c) ~= "number" or c == 0 then
		if type(why) == "string" then return nil, why, false end
		return nil, "no answer", true
	end
	return c
end

local function forget_dead()
	local n = 0
	for a, c in pairs(copies) do
		if copy_alive(a, c.cls) then n += 1 else copies[a] = nil end
	end
	live = n
	for a, cls in pairs(seen) do
		if not alive(a, cls) then seen[a] = nil end
	end
	for a, l in pairs(later) do
		if not alive(a, l.cls) then later[a] = nil end
	end
end

local function has_live_copy(m)
	for _, c in pairs(copies) do
		if c.of == m then return true end
	end
	return false
end

-- The enemies near the hero (addresses), or nil.
local function near_enemies()
	local q = { max = G.max }
	if G.enemy_query then
		-- R&C1: the game's enemy test already means "in the target registry" = admitted near the hero this frame (build 106 run amf1_r1a:
		-- the same query with near = hero.position listed nothing)
		q.enemy = true
		local ok, list = pcall(omni.mobys, q)
		if not ok or type(list) ~= "table" then return nil end
		return list, #list
	end
	local hx, hy, hz = hero_pos()
	if hx ~= nil then
		q.near = { hx, hy, hz }
		q.radius = SCAN_R
	elseif not G.enemy_query then
		return nil -- R&C2 without the hero: the whole table would hold far enemies
	end
	if G.enemy_query then q.enemy = true end
	local ok, list = pcall(omni.mobys, q)
	if not ok or type(list) ~= "table" then return nil end
	if G.enemy_query then return list, #list end
	local out, d2 = {}, {}
	for _, m in ipairs(list) do
		if ptr(m) and r2_enemy(m) then
			table.insert(out, m)
			local x, y, z = rd("f32", m + O_POS), rd("f32", m + O_POS + 4), rd("f32", m + O_POS + 8)
			local d = math.huge
			if finite(x) and finite(y) and finite(z) then d = (x - hx) ^ 2 + (y - hy) ^ 2 + (z - hz) ^ 2 end
			d2[m] = d
		end
	end
	-- [b108 C4] nearest first: the queue takes the list order, so far enemies were copied first (build 107: copies 20..32 m away)
	table.sort(out, function(a, b) return d2[a] < d2[b] end)
	return out, #list
end

-- Skid's two counters require exactly zero. The owner is a placement index,
-- so even on older game builds never duplicate the mission's sharks or nests.
local function quest_member(m, cls)
	if G ~= GAME.rac1 or level ~= 2 then return false end
	local off = (cls == 580 and 0x288) or (cls == 668 and 0xe0)
	if not off then return false end
	local pvar = rd("u32", m + G.pvar)
	return not ptr(pvar) or rd("u32", pvar + off) ~= 0xffffffff
end

local function scan()
	forget_dead()
	local list, n_all = near_enemies()
	if list == nil then return end
	M.stats.scans += 1
	local queued = 0
	for _, m in ipairs(list) do
		local cls = rd("u16", m + G.class)
		local lt = later[m]
		if cls ~= nil and copies[m] == nil and seen[m] ~= cls and not is_copy_uid(m) and (lt == nil or lt.cls ~= cls or tick >= lt.t) then
			seen[m] = cls
			local hp = nil
			if G.boss_hp ~= nil then hp = health(m) end
			if quest_member(m, cls) then
				refuse("Aridia mission", m, cls, true)
			elseif G.boss_hp ~= nil and (hp == nil or hp <= 0) then
				refuse("no health", m, cls, true)
			elseif G.boss_hp ~= nil and hp > G.boss_hp then
				refuse(string.format("health %.1f: boss", hp), m, cls, true)
			elseif not has_live_copy(m) then
				table.insert(queue, { m = m, cls = cls, left = mult - 1, idx = 0 })
				queued += 1
			end
		end
	end
	M.stats.listed += #list
	if queued > 0 and scans_logged < 6 then
		scans_logged += 1
		log(string.format("scan: %d mobys near the hero, %d enemies, %d new queued", n_all or #list, #list, queued))
	end
end

local function step()
	local q = queue[1]
	if q == nil then return end
	-- build 106 run r2x4b: an original that died while queued can leave its slot to a copy of the same class (the host then answers
	-- "is a copy"): a queued address that now holds a copy is dropped
	if not alive(q.m, q.cls) or q.left <= 0 or copies[q.m] ~= nil or is_copy_uid(q.m) or quest_member(q.m, q.cls) then
		table.remove(queue, 1)
		return
	end
	if live >= (CAP_LIVE[mult] or 32) then return end
	local c, why, own = copy_one(q.m, q.idx)
	if c == nil then
		local k = kind(why)
		if k == "off" then
			log(string.format("x%d asked, but this game's host has no moby copy (%s): the enemies stay as the game places them", mult, why))
			mult = 1
			queue = {}
		elseif k == "full" then
			M.stats.full += 1
			wait_until = tick + BACKOFF
			refuse(why, q.m, q.cls, own)
		elseif k == "wait" then
			wait_until = tick + (why == "busy" and 2 or BUSY)
		elseif k == "later" then
			-- counted once per original; asked again every LATER ticks while it lives (it may come out from under the floor)
			if later[q.m] == nil then refuse(why, q.m, q.cls, own) end
			later[q.m] = { t = tick + LATER, cls = q.cls }
			seen[q.m] = nil
			table.remove(queue, 1)
		else
			refuse(why, q.m, q.cls, own)
			table.remove(queue, 1)
		end
		return
	end
	local x, y = rd("f32", c + O_POS), rd("f32", c + O_POS + 4)
	copies[c] = { cls = q.cls, of = q.m, x = x, y = y }
	live += 1
	made += 1
	round.made += 1
	M.stats.made += 1
	if made <= 6 or made % 25 == 0 then
		log(string.format("copy %d: class %d 0x%x -> 0x%x at (%.1f, %.1f) [%d live]", made, q.cls, q.m, c, x or 0, y or 0, live))
	end
	q.left -= 1
	q.idx += 1
	if q.left <= 0 then table.remove(queue, 1) end
end

local function reset(full)
	if full then copies = {} end
	seen = {}
	queue = {}
	later = {}
	wait_until = tick + 30
end

-- For drops.luau: the class of a copy the host made (one this file made, or uid -1 while copies are on: a copy a quick load brought
-- back), else nil.
function M.copy_class(a)
	if G == nil or not ptr(a) then return nil end
	local c = copies[a]
	if c ~= nil then return c.cls end
	if mult > 1 and is_copy_uid(a) then return rd("u16", a + G.class) end
	return nil
end

function M.on_event(name, _a, _b)
	if mult <= 1 or G == nil then return end
	if name == "level_unloading" then
		reset(true)
		level = nil
	elseif name == "level_loaded" or name == "save_loaded" or name == "new_game" then
		local okl, l = pcall(function() return omni.level() end)
		local lv = okl and l or nil
		local same = lv ~= nil and lv == level
		reset(not same)
		level = lv
		log(string.format("%s: level %s (%s), x%d", name, tostring(lv), same and "same level: copies kept" or "new", mult))
	end
end

function M.on_frame(_t)
	if mult <= 1 or G == nil then return end
	tick += 1
	if tick < wait_until then return end
	if level == nil then
		local okl, l = pcall(function() return omni.level() end)
		if okl then level = l end
	end
	if tick % SCAN_EVERY == 0 then
		local ok, err = pcall(scan)
		if not ok then log("scan failed (" .. string.sub(tostring(err), 1, 100) .. ")") end
	end
	local ok, err = pcall(step)
	if not ok then
		log("step failed (" .. string.sub(tostring(err), 1, 100) .. ")")
		table.remove(queue, 1)
	end
	if #queue == 0 then pcall(summary) end
end

function M.setup(a)
	api = a
	local v = a.setting("enemy_count")
	mult = tonumber(v) or 1
	if mult ~= 2 and mult ~= 4 then mult = 1 end
	if mult <= 1 then
		log("x1: no copies")
		return
	end
	local okg, g = pcall(function() return omni.game end)
	G = okg and GAME[g] or nil
	local okh, has = pcall(function() return omni.has("omni.spawn_like") end)
	if G == nil or not okh or has ~= true or type(omni.spawn_like) ~= "function" or type(omni.mobys) ~= "function"
		or type(omni.raycast) ~= "function" then
		log(string.format("x%d asked, but this exe / game has no moby copy for mods (game %s, omni.spawn_like %s): no copies", mult,
			tostring(okg and g or nil), tostring(okh and has or nil)))
		mult = 1
		G = nil
		return
	end
	dbg_left = DBG
	local where = G.enemy_query and "the game has made active" or string.format("within %.0f m of the hero", SCAN_R)
	log(string.format("x%d: %d extra cop%s per enemy %s (omni.spawn_like), at most %d live; the game decides"
		.. " which enemies can be copied", mult, mult - 1, mult == 2 and "y" or "ies", where, CAP_LIVE[mult]))
end

return M
