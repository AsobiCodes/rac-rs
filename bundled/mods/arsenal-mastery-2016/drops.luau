--!nonstrict
-- Arsenal Mastery 2016 (build 82, package R): Raritanium Shards drop from enemies, as in Ratchet & Clank (2016). Weapon XP no longer
-- turns into Shards (economy.luau): XP drives the weapon levels only, Shards come from kills.
--
-- HOW: rac2.omni.enemy.kill (pass-through: original is always called once; powers_fx / powers_decoy hook the same point). Before
-- original: the reward test as retail (s16 victim +0xb2 >= 0 and victim +0xb1 & 0x80 clear, else no drop), the victim's position,
-- its damage record (word at the word at victim +0x68, only when moby +0x34 & 0x20) -> full health (i16 +0x04) and the killer slot
-- (u8 +0x17, 0xff = no weapon). After original: the roll. Kills by the mod's own powers (burn, chain, execute, blast) and sheep made by
-- the Sheepinator are real deaths through this point, so they drop too.
--
-- DROP RULE (rate = setting gizmo_rate "Shard drops"; bonus = the killer weapon's Shard bonus cells, grids.BONUS.GIZ each):
--   worth of the enemy  W = its retail kill value / 120: the kill XP the game itself gives for this victim (read as the killer
--                           weapon's XP word after original minus before: retail's per-enemy table, bigger enemies more). When
--                           that is not known (no weapon slot, the weapon's XP no longer rises): W = W_PER_HP x full health.
--   expected Shards     E = clamp(W, E_MIN, E_MAX) * rate * (1 + bonus)
--   amount when it drops n = clamp(1 + full health / AMT_HP, 1, AMT_MAX)   (bigger enemies drop bigger handfuls)
--   chance              p = E / n  (above 1: p = 1 and n = E); the whole n is rounded at random so the mean stays E.
-- So with m = 0 (below) the Shards over a playthrough equal build 81's "one per 120 weapon XP" from kills, as random drops per enemy.
-- AT LEAST m (0.6.0, setting min_drop "Shards per enemy (at least)", default 1; ledger R59): with m >= 1 EVERY kill that passes the
-- reward test drops: amount = max(m, max(m, clamp(W)) * rate * (1 + bonus) rounded at random), so small enemies drop m (more with
-- Shard bonus cells or "Shard drops" above x1) and big ones their worth (it grows with health / kill XP). More Shards than m = 0 in
-- all: the user's choice (R59). m = 0 = the 0.5.1 chance rule above.
-- Numbers and how they were chosen: b82\handoff_R.md (measured kill XP against full health: 4 -> 71..143, 12 -> 411).
--
-- COPIES (0.7.2, setting "Enemies" x2 / x4, enemies.luau): on R&C2 the host gives a copy uid -1, and retail's kill function gives
-- nothing for uid < 0 (no bolts, no XP). A victim enemies.copy_class names passes the reward test here; its kill XP is the mod's own:
-- the XP the last real kill of the same class gave the same weapon (else any weapon; else XP_PER_HP x full health, the W_PER_HP rule
-- x 120), 0 while that weapon's real kills of that class give none or its XP no longer rises (RV106 C3), written to the killer weapon (economy.luau adds the XP
-- bonus cells on top as on any kill); the Shards follow from it as on any kill. Bolts stay retail's (none for a copy).
--
-- R&C1 (build 83, package MB): there is no enemy kill hook and no retail weapon XP. The kill comes from r1_xp.luau's on_kill (its
-- rac1.omni.damage.resolve hook: strength >= health), with the victim's position and starting health; dxp is nil, so W = W_PER_HP x
-- full health. R&C1 enemies have about half R&C2's health (AM 0.3.2 logs: most 1..2, big ones 6; R&C2: 4..12), so their full health
-- is taken x R1_HP_SCALE before the rule: the same rule then gives R&C2's Shards per kill (small ~0.6..1.2, big ~3.5) and handfuls.
local omni = omni
local game = require("game")

local M = {}

local H_KILL = "rac2.omni.enemy.kill"
local O_POS, O_FLAGS, O_BLOCK, O_B1, O_KILLID, O_CLASS = 0x10, 0x34, 0x68, 0xb1, 0xb2, 0xaa
local R_MAX, R_SLOT = 0x04, 0x17
local LO, HI = 0x100000, 0x2000000

-- Drop rule constants (see the header).
M.W_PER_HP, M.E_MIN, M.E_MAX = 0.29, 0.25, 40.0
M.AMT_HP, M.AMT_MAX = 4, 12
local HP_CAP = 2000          -- a full health above this (bosses, odd records) counts as this
M.R1_HP_SCALE = 2.0          -- R&C1 full health x this = the R&C2-like health the rule is tuned for (see the header)
M.XP_PER_HP = M.W_PER_HP * 120 -- kill XP of a copy whose class no real kill has shown yet (see COPIES in the header)
local XP_LEARN_MAX = 512      -- keys (was 256 pairs)

local MAX_POP = 16
local POP_SECS = 1.0
local LOG_KILLS = 8          -- kills logged one by one (full health, killer, its kill XP, drop); then a summary every LOG_EVERY
local LOG_EVERY = 50
local LOG_NO_REWARD = 4      -- kills that fail the reward test, logged one by one
local ICON = "mod.arsenal-mastery-2016.coin"
local COL = 0x6FC8FFFF       -- Raritanium blue

local api = nil
local rd = nil
local d = nil
local hooked = false
local tick, level_seen = 0, nil
local pops = {}
local xp_seen = {}           -- ["<slot>:<class>"] = the kill XP retail gave that weapon on the last real kill of that class (0 = none);
                             -- ["c<class>"] = the last kill XP above 0 of that class by any weapon
local xp_seen_n = 0
local slot_stop = {}         -- [slot] = true while that weapon's XP no longer rises: a class that gave it XP (this weapon or any) now gives 0

M.stats = { kills = 0, drops = 0, shards = 0, hp = 0, xp = 0, xp_kills = 0, no_reward = 0, copies = 0, copy_xp = 0, not_enemy = 0 }

local function log(s) if api ~= nil then pcall(api.log, "drops: " .. s) end end

local function has(id)
	local ok, r = pcall(function() return omni.has ~= nil and omni.has(id) == true end)
	return ok and r == true
end

local function ptr(a) return type(a) == "number" and a >= LO and a < HI end

local function setting_num(k, default)
	if api == nil then return default end
	local ok, v = pcall(api.setting, k)
	if ok and type(v) == "number" then return v end
	return default
end

local function record(m)
	local fl = rd("u16", m + O_FLAGS)
	if fl == nil or (fl // 0x20) % 2 == 0 then return nil end
	local blk = rd("u32", m + O_BLOCK)
	if not ptr(blk) then return nil end
	local rec = rd("u32", blk)
	if not ptr(rec) then return nil end
	return rec
end

local function xp_of(slot)
	local wp = slot ~= nil and game.by_slot[slot] or nil
	if wp == nil then return nil end
	local xp = game.read(wp)
	if type(xp) == "number" then return xp end
	return nil
end

-- The drop rule (pure): expected Shards, amount when it drops, chance. dxp = the kill XP retail gave (nil / 0 = unknown).
function M.rule(hp, rate, bonus, dxp)
	hp = math.clamp(type(hp) == "number" and hp or 0, 0, HP_CAP)
	local w = (type(dxp) == "number" and dxp > 0) and dxp / 120 or M.W_PER_HP * hp
	local e = math.clamp(w, M.E_MIN, M.E_MAX) * (rate or 1) * (1 + (bonus or 0))
	local n = math.clamp(1 + hp / M.AMT_HP, 1, M.AMT_MAX)
	local p = e / n
	if p > 1 then
		n, p = e, 1
	end
	return e, n, p, math.clamp(w, M.E_MIN, M.E_MAX)
end

-- Rolls one kill: whole Shards (0 = no drop). least = setting min_drop (nil / 0 = the chance rule; >= 1 = every kill drops: the
-- worth floored at that many, then x rate x (1 + bonus), rounded at random, never below that many; so the Shard bonus cells and
-- "Shard drops" above x1 still add on small enemies (review B2 m1)).
function M.roll(hp, rate, bonus, dxp, least)
	local e, n, p, wc = M.rule(hp, rate, bonus, dxp)
	if type(least) == "number" and least >= 1 then
		local m = math.floor(least)
		local amt = math.max(m, wc) * (rate or 1) * (1 + (bonus or 0))
		local whole = math.floor(amt)
		if math.random() < amt - whole then whole += 1 end
		return math.max(m, whole)
	end
	if math.random() >= p then return 0 end
	local whole = math.floor(n)
	if math.random() < n - whole then whole += 1 end
	return math.max(1, whole)
end

-- Kill hook ---------------------------------------------------------------------------------------------------------------------
-- The class of a copy enemies.luau's setting made (nil: not a copy / that file not loaded).
local function copy_class(victim)
	local ok, en = pcall(require, "enemies")
	if not ok or type(en) ~= "table" or type(en.copy_class) ~= "function" then return nil end
	local okc, c = pcall(en.copy_class, victim)
	if okc and type(c) == "number" then return c end
	return nil
end

local O_HDR, R2_TYPE, O_XPID = 0x24, 0x46, 0xb6

-- An enemy for the Shard drop: class type 5, or retail pays kill XP for it (+0xb6 != 0). Crates / plants / fixtures: neither.
local function is_enemy(victim)
	local hdr = rd("u32", victim + O_HDR)
	if ptr(hdr) and rd("i16", hdr + R2_TYPE) == 5 then return true end
	local xid = rd("i16", victim + O_XPID)
	return type(xid) == "number" and xid ~= 0
end

local function pre_kill(victim)
	local kid, b1 = rd("i16", victim + O_KILLID), rd("u8", victim + O_B1)
	local copy = nil
	if type(kid) == "number" and kid < 0 then copy = copy_class(victim) end
	if type(kid) ~= "number" or (kid < 0 and copy == nil) or type(b1) ~= "number" or (b1 // 0x80) % 2 == 1 then
		M.stats.no_reward += 1
		if M.stats.no_reward <= LOG_NO_REWARD then
			log(string.format("kill without reward (retail gives none, no Shards): moby 0x%x class %s, uid %s, +0xb1 %s", victim,
				tostring(rd("u16", victim + O_CLASS)), tostring(kid), b1 ~= nil and string.format("0x%x", b1) or "?"))
		end
		return nil
	end
	local x, y, z = rd("f32", victim + O_POS), rd("f32", victim + O_POS + 4), rd("f32", victim + O_POS + 8)
	local info = { x = x, y = y, z = z, hp = 0, slot = nil, copy = copy ~= nil, cls = copy or rd("u16", victim + O_CLASS) }
	-- rac-rs2#28 (b126 Q4): retail's kill function also runs for crates, plants and other breakables (they give bolts through it).
	-- Shards come from ENEMIES: class header (+0x24) type i16 +0x46 == 5 (the host's own enemy test, as enemies.luau), or a victim
	-- retail pays kill XP for (+0xb6 != 0: an enemy with a type other than 5). Copies are enemies by construction.
	info.enemy = copy ~= nil or is_enemy(victim)
	local rec = record(victim)
	if rec ~= nil then
		local mx = rd("i16", rec + R_MAX)
		if type(mx) == "number" and mx > 0 then info.hp = mx end
		local s = rd("u8", rec + R_SLOT)
		if type(s) == "number" and s ~= 0xff then info.slot = s end
	end
	info.xp0 = xp_of(info.slot)
	return info
end

local function popup(x, y, z, n)
	if type(x) ~= "number" or type(y) ~= "number" or type(z) ~= "number" then return end
	if #pops >= MAX_POP then table.remove(pops, 1) end
	table.insert(pops, { x = x, y = y, z = z + 1.4, n = n, t = tick })
end

local function learn_xp(info, dxp)
	if info.slot == nil or type(info.cls) ~= "number" or dxp < 0 then return end
	local k1, k2 = info.slot .. ":" .. info.cls, "c" .. info.cls
	-- RV106 C3: a 0 is kept per weapon and class; the whole weapon counts as stopped only when a class known to give XP now gives 0
	-- (a class that never gives XP no longer zeroes the copies of other classes). RV107 C-n1: "known" is with this weapon (k1) OR
	-- any weapon (k2): k2 catches a weapon at its last level on its first kill of a class, but a 0 that retail books elsewhere also
	-- stops that weapon's copy XP until its next real kill with XP (transient; Shards keep the hp rule).
	if dxp == 0 and ((xp_seen[k1] or 0) > 0 or (xp_seen[k2] or 0) > 0) then slot_stop[info.slot] = true end
	if dxp > 0 then slot_stop[info.slot] = nil end
	if xp_seen[k1] == nil then
		if xp_seen_n >= XP_LEARN_MAX then return end
		xp_seen_n += 1
	end
	xp_seen[k1] = dxp
	if dxp > 0 then
		if xp_seen[k2] == nil then
			if xp_seen_n >= XP_LEARN_MAX then return end
			xp_seen_n += 1
		end
		xp_seen[k2] = dxp
	end
end

-- A copy's kill XP (see COPIES in the header), written to the killer weapon; the XP given, or nil when no weapon killed it.
local function copy_xp(info, xp1)
	local wp = info.slot ~= nil and game.by_slot[info.slot] or nil
	if wp == nil or xp1 == nil then return nil end
	if slot_stop[info.slot] then return 0 end
	local gain = type(info.cls) == "number" and (xp_seen[info.slot .. ":" .. info.cls] or xp_seen["c" .. info.cls]) or nil
	if gain == 0 then return 0 end
	if gain == nil then gain = math.max(1, math.floor(info.hp * M.XP_PER_HP + 0.5)) end
	game.write_xp(wp, xp1 + gain)
	M.stats.copy_xp += gain
	return gain
end

local function post_kill(info)
	local st = M.stats
	if info.enemy == false then
		-- not an enemy (crate, plant, fixture): no Shards, no popup, and its 0 kill XP must not teach learn_xp / slot_stop
		st.not_enemy += 1
		if st.not_enemy <= LOG_NO_REWARD then
			log(string.format("kill of a non-enemy (crate / plant / fixture), no Shards: class %s", tostring(info.cls)))
		end
		return
	end
	st.kills += 1
	st.hp += info.hp
	local dxp = nil
	local xp1 = xp_of(info.slot)
	if info.copy then
		st.copies += 1
		dxp = copy_xp(info, xp1)
	elseif info.xp0 ~= nil and xp1 ~= nil and xp1 >= info.xp0 and xp1 - info.xp0 < 50000 then
		dxp = xp1 - info.xp0
		st.xp += dxp
		st.xp_kills += 1
		learn_xp(info, dxp)
	end
	local got = 0
	local oke, eco = pcall(require, "economy")
	if oke and type(eco) == "table" and type(eco.add_gizmos) == "function" then
		local giz = 0
		if info.slot ~= nil and type(eco.count_kind) == "function" then
			local okc, c = pcall(eco.count_kind, info.slot, "GIZ")
			if okc and type(c) == "number" then giz = c end
		end
		local okg, grids = pcall(require, "grids")
		local per = (okg and type(grids) == "table" and type(grids.BONUS) == "table" and grids.BONUS.GIZ) or 0.06
		local n = M.roll(info.hp, setting_num("gizmo_rate", 1.0), per * giz, dxp, setting_num("min_drop", 1))
		if n > 0 then
			local okn, r = pcall(eco.add_gizmos, n, nil)
			if okn and type(r) == "number" then got = r end
		end
	end
	if got > 0 then
		st.drops += 1
		st.shards += got
		popup(info.x, info.y, info.z, got)
	end
	if st.kills <= LOG_KILLS or (info.copy and st.copies <= 4) then
		log(string.format("kill %d (tick %d): %sclass %s, full health %d, killer %s, kill XP %s, drop %d", st.kills, tick, info.copy and "copy, " or "",
			tostring(info.cls), info.hp, info.slot ~= nil and string.format("0x%x", info.slot) or "none", dxp ~= nil and tostring(dxp) or "?", got))
	end
	if st.kills % LOG_EVERY == 0 then
		log(string.format("%d kills (%d without reward, %d copies: %d XP): full health %.1f avg, kill XP %.1f avg over %d, %d drops, %d Shards (%.3f per kill;"
			.. " XP / 120 = %.3f)", st.kills, st.no_reward, st.copies, st.copy_xp, st.hp / st.kills, st.xp_kills > 0 and st.xp / st.xp_kills or 0, st.xp_kills,
			st.drops, st.shards, st.shards / st.kills, st.xp_kills > 0 and st.xp / st.xp_kills / 120 or 0))
	end
end

local function kill_hook(original, victim, flags, ex)
	if not ptr(victim) then return original(victim, flags, ex) end
	local ok, info = pcall(pre_kill, victim)
	local r = original(victim, flags, ex)
	if ok and info ~= nil then pcall(post_kill, info) end
	return r
end

-- R&C1 kill path: r1_xp.on_kill(victim, slot, x, y, z, hp) -> the same roll and popup (no reward test: r1_xp scores enemies only).
local function r1_kill(_victim, slot, x, y, z, hp)
	local h = (type(hp) == "number" and hp > 0) and math.max(1, math.floor(hp * M.R1_HP_SCALE + 0.5)) or 0
	post_kill({ x = x, y = y, z = z, hp = h, slot = slot, xp0 = nil })
end

local function is_rac1()
	local ok, w = pcall(require, "r1_which")
	return ok and type(w) == "table" and w.id == "rac1"
end

-- Drawing: "+n" with the shard icon over the enemy, rising and fading ------------------------------------------------------------
local function alpha(c, a) a = math.floor(math.clamp(a, 0, 1) * 255); return c - (c % 256) + math.floor((c % 256) * a / 255) end

local function draw()
	if d == nil or #pops == 0 then return end
	local tps = game.tps or 50
	local okd, dr = pcall(require, "draw")
	local A = (okd and type(dr) == "table" and type(dr.A) == "number" and dr.A) or 1.5556
	local icon = okd and type(dr) == "table" and type(dr.has_icon) == "function" and dr.has_icon(ICON)
	local keep = {}
	for _, p in ipairs(pops) do
		local age = (tick - p.t) / tps
		if age < POP_SECS then
			table.insert(keep, p)
			local ok, sx, sy, front = pcall(d.world_to_screen, p.x, p.y, p.z)
			if ok and type(sx) == "number" and type(sy) == "number" and front ~= false then
				local a = math.clamp(1.3 - age * 1.3 / POP_SECS, 0, 1)
				local y = sy - 30 * age
				if icon then
					local s = string.format("+%d", p.n)
					local h = 13
					local w = h / A
					local tw = #s * 0.8 * (dr.sharp_adv ~= nil and dr.sharp_adv * 1.1 or 9.6 * (dr.text_square == true and 1.167 / A or 1))
					local x0 = sx - (w + 2 + tw) / 2
					pcall(d.icon, x0, y - 1, w, h, ICON, { tint = alpha(0xFFFFFFFF, a), layer = "hud" })
					pcall(d.text, x0 + w + 2, y, s, { size = 0.8, color = alpha(COL, a), shadow = alpha(0x000000FF, a), align = "left",
						layer = "hud" })
				else
					pcall(d.text, sx, y, string.format("+%d SHARD%s", p.n, p.n == 1 and "" or "S"), { size = 0.8, color = alpha(COL, a),
						shadow = alpha(0x000000FF, a), align = "center", layer = "hud" })
				end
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
		pops = {}
		return
	end
	if #pops > 0 then pcall(draw) end
end

-- Setup (main chunk: omni.hook is allowed only there) ----------------------------------------------------------------------------
function M.setup(a)
	api = a
	rd = omni.read
	local okd, dd = pcall(function() return omni.draw end)
	if okd and type(dd) == "table" and type(dd.world_to_screen) == "function" and type(dd.text) == "function" then d = dd end
	if is_rac1() then
		local okx, xpm = pcall(require, "r1_xp")
		if okx and type(xpm) == "table" and type(xpm.on_kill) == "function" then
			local ok, err = pcall(xpm.on_kill, function(victim, slot, x, y, z, hp) pcall(r1_kill, victim, slot, x, y, z, hp) end)
			hooked = ok
			if not ok then log("r1_xp.on_kill failed (" .. string.sub(tostring(err), 1, 80) .. ")") end
		else
			log("r1_xp not loaded (" .. string.sub(tostring(xpm), 1, 80) .. ")")
		end
		if hooked then
			log(string.format("R&C1: Raritanium Shards drop from enemies (per kill: %.2f x full health x %.1f, %.2f..%.0f; handful"
				.. " 1 + health x %.1f / %d, up to %d; at least %d per kill)", M.W_PER_HP, M.R1_HP_SCALE, M.E_MIN, M.E_MAX, M.R1_HP_SCALE, M.AMT_HP, M.AMT_MAX,
				setting_num("min_drop", 1)))
		else
			log("R&C1: r1_xp kill events not available: no Shard drops (only the starting Shards and the powers' Shards)")
		end
		return
	end
	if type(omni.hook) == "function" and has(H_KILL) then
		local ok, err = pcall(omni.hook, H_KILL, kill_hook)
		hooked = ok
		if not ok then log("hook " .. H_KILL .. " failed (" .. string.sub(tostring(err), 1, 80) .. ")") end
	end
	if hooked then
		log(string.format("Raritanium Shards drop from enemies (per kill: kill XP / 120 or %.2f x full health, %.2f..%.0f; handful"
			.. " 1 + health / %d, up to %d; at least %d per kill)", M.W_PER_HP, M.E_MIN, M.E_MAX, M.AMT_HP, M.AMT_MAX,
			setting_num("min_drop", 1)))
	else
		log("no enemy kill hook in this exe: no Shard drops (only the starting Shards and the powers' Shards)")
	end
end

function M.hooked() return hooked end

return M
