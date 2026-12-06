--!nonstrict
-- Arsenal Mastery 2016 on Ratchet & Clank 1 (build 83): stats.luau's API (factor / preview / refresh / on_frame / on_event / setup).
-- stats.luau returns this module on R&C1 (r1_which). R&C1 has no item records the mod writes, so:
--   DAM (level factor x Damage cells): applied per hit by r1_xp in rac1.omni.damage.resolve through M.factor(slot, "DAM").
--   AMM: the only words written: omni.weapon.<w>.max_ammo (11 weapons have it) = retail max x the Ammo cells, ABSOLUTE.
--        The retail max is read before the mod writes, per level (the game reloads the table with every level; overlay data:
--        reads / writes fail between levels), and never taken from a value the mod wrote itself.
--   ARE: rac1.omni.blast.apply (retail apply_blast_damage): the strength of a blast whose attacker is a projectile of a weapon with
--        Blast cells is scaled by (1 + ARE cells x bonus) (the per-hit DAM factor of r1_xp comes on top, as R&C2's record +0x74
--        = damage x level x DAM x ARE).
local game = require("game")
local grids = require("grids")
local levels = require("levels")
local economy = require("economy")

local M = {}

local CHECK_EVERY = 15 -- ticks between the max-ammo checks
local SETTLE = 30      -- ticks after level_loaded before the first read (the overlay table is in place)
local MAX_SANE = 2000  -- a retail max above this is a bad read

-- Attacker moby class -> item id for blasts (AM 0.3.2 power.luau DATA.attacker, the exploding ones).
local BLAST_CLASS = { [121] = 10, [192] = 10, [153] = 11, [157] = 11, [172] = 13, [163] = 13, [74] = 17, [190] = 17, [457] = 23, [454] = 23 }

local api = nil
local retail = {}  -- [slot] = the retail max ammo read this level
local wrote = {}   -- [slot] = the value the mod wrote last
local settle = SETTLE
local in_level = true
local blast_hooked = false

local function log(msg) if api ~= nil then api.log(msg) end end

local function level_power()
	if api == nil then return true end
	local ok, v = pcall(api.setting, "level_power")
	return not (ok and v == false)
end

local function counts(slot)
	local g = economy.grid(slot)
	local n = {}
	if g == nil then return n end
	local o = economy.owned(slot)
	for i, c in ipairs(g.cells) do
		if o[i] then n[c.kind] = (n[c.kind] or 0) + 1 end
	end
	return n
end

local function level_factor(wp, lvl, fi)
	if not level_power() then return 1 end
	return levels.level_mult(wp, lvl, fi)
end

local function kind_factor(kind, n, lf)
	local b = grids.BONUS[kind] or 0
	if kind == "DAM" then return lf * (1 + b * n) end
	return 1 + b * n
end

-- Same meaning as stats.luau: the multiplier of `kind` for the weapon now (DAM includes the level factor).
function M.factor(slot, kind)
	local wp = game.by_slot[slot]
	if wp == nil then return 1 end
	local lvl, _, fi = economy.level(slot)
	local n = counts(slot)
	return kind_factor(kind, n[kind] or 0, level_factor(wp, lvl, fi))
end

function M.preview(slot, i)
	local g = economy.grid(slot)
	local wp = game.by_slot[slot]
	if g == nil or wp == nil or g.cells[i] == nil then return nil end
	local kind = g.cells[i].kind
	if kind == "START" or kind == "Q" then return nil end
	local lvl, _, fi = economy.level(slot)
	local lf = level_factor(wp, lvl, fi)
	local n = (counts(slot)[kind] or 0)
	if economy.owned(slot)[i] then n -= 1 end
	return kind, kind_factor(kind, n, lf), kind_factor(kind, n + 1, lf)
end

-- The max ammo the weapon should have (stats.luau's AMM rule: at least +1 per cell).
function M.ammo_value(base, a)
	local add = 0
	if a > 0 then add = math.max(a, math.floor(base * grids.BONUS.AMM * a)) end
	return math.min(0xffff, base + add)
end

-- One weapon: read, learn the retail value, write when different. Returns 1 when written.
local function do_ammo(wp)
	if not wp.has_max then return 0 end
	local okr, cur = pcall(function() return wp.f.max_ammo end)
	if not okr or type(cur) ~= "number" then return 0 end
	local base = retail[wp.slot]
	-- a value the mod did not write is the game's own (first read this level, a gold upgrade, a reload)
	if base == nil or (cur ~= wrote[wp.slot] and cur ~= base) then
		if cur <= 0 or cur > MAX_SANE then return 0 end
		base = cur
		retail[wp.slot] = cur
	end
	local want = M.ammo_value(base, counts(wp.slot).AMM or 0)
	-- a refunded Ammo cell lowers the max below the ammo in hand: bring the ammo down with it (retail clamps only on pickup; b84 G n3)
	local function clamp_ammo()
		pcall(function()
			local have = wp.f.ammo
			if type(have) == "number" and have > want then wp.f.ammo = want end
		end)
	end
	if cur == want then
		wrote[wp.slot] = want
		return 0
	end
	if pcall(function() wp.f.max_ammo = want end) then
		wrote[wp.slot] = want
		if want < cur then clamp_ammo() end
		return 1
	end
	return 0
end

function M.refresh()
	if not in_level or settle > 0 then return end
	local total = 0
	for _, wp in ipairs(economy.weapons()) do
		local ok, w = pcall(do_ammo, wp)
		if ok then
			total += w
		else
			log("max ammo of " .. wp.name .. " not written (" .. string.sub(tostring(w), 1, 80) .. ")")
		end
	end
	if total > 0 then log(string.format("stats: %d max-ammo words written", total)) end
end

function M.on_frame(t)
	if not in_level then return end
	if settle > 0 then
		settle -= 1
		if settle == 0 then M.refresh() end
		return
	end
	if t % CHECK_EVERY == 0 then M.refresh() end
end

function M.on_event(name)
	if name == "level_unloading" then
		in_level = false
		retail, wrote = {}, {}
	elseif name == "level_loaded" then
		in_level = true
		retail, wrote = {}, {}
		settle = SETTLE
	elseif name == "setting" or name == "save_loaded" or name == "new_game" then
		M.refresh()
	end
end

-- ARE: scale a weapon blast's strength by its Blast cells.
local function blast_factor(attacker)
	if type(attacker) ~= "number" or attacker == 0 then return 1 end
	local ok, c = pcall(function() return omni.struct("moby", attacker).class end)
	if not ok or type(c) ~= "number" then return 1 end
	local slot = BLAST_CLASS[c]
	if slot == nil or game.by_slot[slot] == nil then return 1 end
	local n = counts(slot).ARE or 0
	if n <= 0 then return 1 end
	return 1 + grids.BONUS.ARE * n
end

function M.setup(a)
	api = a
	pcall(function()
		if type(omni.hook) == "function" and type(omni.has) == "function" and omni.has("rac1.omni.blast.apply") then
			omni.hook("rac1.omni.blast.apply", function(original, strength, hs, vi, attacker, ...)
				local okf, f = pcall(blast_factor, attacker)
				if okf and f ~= 1 and type(strength) == "number" then strength *= f end
				return original(strength, hs, vi, attacker, ...)
			end)
			blast_hooked = true
		end
	end)
	log(blast_hooked and "stats rac1: max ammo + Blast cells (rac1.omni.blast.apply)" or "stats rac1: max ammo only (no blast hook)")
end

return M
