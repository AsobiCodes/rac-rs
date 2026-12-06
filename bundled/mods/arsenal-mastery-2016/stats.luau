--!nonstrict
-- [b83] One source for both games: on R&C1 the r1_* twin of this module runs instead (r1_which.luau).
if require("r1_which").id == "rac1" then return require("r1_stats") end
-- Arsenal Mastery 2016: writes each owned weapon's item records from its level and bought cells (DESIGN 2.3).
-- Every value is ABSOLUTE: retail value (data.luau rec) x factor, never the record's current value x factor, so nothing compounds
-- (the boot item table equals the level tables; a quick save that holds scaled records is overwritten with the right values).
-- A word is written only when it differs. Offsets: +0x50 shot speed f32, +0x54 rate f32, +0x6c evolve threshold i32 (32 XP units),
-- +0x70 damage f32, +0x74 blast damage f32, +0x8e max ammo u16.
local game = require("game")
local grids = require("grids")
local levels = require("levels")
local economy = require("economy")

local M = {}

local CHECK_EVERY = 10 -- ticks between the form / level checks of the owned weapons

local api = nil
local last_epoch = -1
local sig = {} -- [slot] = "form:level:challenge:power" of the last write
local pending = true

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

-- The level factor of the weapon now (1 when the setting is off).
local function level_factor(wp, lvl, fi)
	if not level_power() then return 1 end
	return levels.level_mult(wp, lvl, fi)
end

-- Multiplier of one kind with n cells (DAM also takes the level factor).
local function kind_factor(kind, n, lf)
	local b = grids.BONUS[kind] or 0
	if kind == "DAM" then return lf * (1 + b * n) end
	return 1 + b * n
end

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

-- Writes (only when different) ------------------------------------------------------------------------------------------------
local function put(id, t, off, v)
	local cur = game.item_read(id, t, off)
	if type(cur) ~= "number" then return 0 end
	if t == "f32" then
		if math.abs(cur - v) <= 1e-5 * math.max(1, math.abs(v)) then return 0 end
	elseif cur == v then
		return 0
	end
	if game.item_write(id, t, off, v) then return 1 end
	return 0
end

-- The words one record should hold (pure: rec = retail values, n = owned cell counts, lf = level factor).
function M.record_values(wp, rec, n, lf)
	local dam = 1 + grids.BONUS.DAM * (n.DAM or 0)
	local out = {}
	out.damage = rec[3] * lf * dam
	out.area = rec[4] * lf * dam * (1 + grids.BONUS.ARE * (n.ARE or 0))
	if wp.rate and rec[2] > 0 then out.rate = rec[2] * (1 + grids.BONUS.RAT * (n.RAT or 0)) end
	if wp.speed and rec[1] > 0 then out.speed = rec[1] * (1 + grids.BONUS.VEL * (n.VEL or 0)) end
	if rec[5] > 0 then
		local a = n.AMM or 0
		local add = 0
		if a > 0 then add = math.max(a, math.floor(rec[5] * grids.BONUS.AMM * a)) end
		out.ammo = math.min(0xffff, rec[5] + add)
	end
	return out
end

local function write_weapon(wp)
	local lvl, _, fi = economy.level(wp.slot)
	local lf = level_factor(wp, lvl, fi)
	local n = counts(wp.slot)
	local w = 0
	for _, id in ipairs(wp.chain) do
		local rec = wp.rec[id]
		if rec ~= nil then
			local v = M.record_values(wp, rec, n, lf)
			w += put(id, "f32", 0x70, v.damage)
			w += put(id, "f32", 0x74, v.area)
			if v.rate ~= nil then w += put(id, "f32", 0x54, v.rate) end
			if v.speed ~= nil then w += put(id, "f32", 0x50, v.speed) end
			if v.ammo ~= nil then w += put(id, "u16", 0x8e, v.ammo) end
		end
	end
	for id, word in pairs(levels.threshold_words(wp)) do
		if (id == wp.chain[1] and fi == 0) or (id == wp.chain[3] and fi == 2) then w += put(id, "i32", 0x6c, word) end
	end
	sig[wp.slot] = string.format("%d:%d:%s:%s", fi, lvl, tostring(game.challenge()), tostring(level_power()))
	return w
end

local function signature(wp)
	local lvl, _, fi = economy.level(wp.slot)
	return string.format("%d:%d:%s:%s", fi, lvl, tostring(game.challenge()), tostring(level_power()))
end

-- Re-apply every owned weapon's records now (after a buy, a load, a setting change, a new item table).
function M.refresh()
	if game.items_base() == nil then
		pending = true
		return
	end
	pending = false
	local total = 0
	for _, wp in ipairs(economy.weapons()) do
		local ok, w = pcall(write_weapon, wp)
		if ok then
			total += w
		else
			log("stats of " .. wp.name .. " not written (" .. string.sub(tostring(w), 1, 80) .. ")")
		end
	end
	if total > 0 then log(string.format("stats: %d words written", total)) end
end

function M.on_frame(t)
	if game.items_base() == nil then return end
	if game.epoch ~= last_epoch then
		last_epoch = game.epoch
		sig = {}
		M.refresh()
		return
	end
	if pending then
		M.refresh()
		return
	end
	if t % CHECK_EVERY ~= 0 then return end
	for _, wp in ipairs(economy.weapons()) do
		if sig[wp.slot] ~= signature(wp) then
			local ok, w = pcall(write_weapon, wp)
			if ok and w > 0 then log(string.format("stats of %s: %d words written (level / form change)", wp.name, w)) end
		end
	end
end

function M.on_event(name)
	if name == "setting" or name == "save_loaded" or name == "new_game" then
		sig = {}
		M.refresh()
	end
end

function M.setup(a)
	api = a
end

return M
