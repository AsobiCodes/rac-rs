--!nonstrict
-- Arsenal Mastery 2016 on Ratchet & Clank 1 (build 83): the game.luau API over R&C1's binding (rac-rs src\rac1\omni_bind\rac1.json).
-- game.luau returns this module on R&C1 (r1_which), so economy / stats / ui / drops / powers keep calling require("game").
-- R&C1 has no weapon XP word and no item records the mod writes: the XP is the mod's own (r1_xp: damage dealt, kept per save),
-- owned = omni.weapon.<w>.have, the gold form = omni.weapon.<w>.gold (shown as form 1), the weapon in hand = omni.weapon.equipped
-- (an item id = the mod's slot), New Game+ = omni.challenge > 0, the planet = omni.level().
-- Binding fields used: omni.weapon.<w>.{have, gold}, omni.weapon.equipped, omni.challenge, omni.hero.held_moby,
-- omni.menu.weapons_page.highlight_class. Every read is in pcall: a missing field is nil, never an error.
local omni = omni
local DATA = require("r1_data")

local M = {}

M.list = {}    -- weapons of r1_data.luau the binding has fields for
M.by_slot = {}
M.tps = 60
M.epoch = 0    -- +1 on every level_loaded (r1_stats reads the retail ammo maxima again)
M.rac1 = true

-- Moby class of a held weapon / of the weapon highlighted on the pause Weapons page -> item id (AM 0.3.2 power.luau DATA.held).
local CLASS_SLOT = {
	[849] = 9, [192] = 10, [157] = 11, [163] = 13, [175] = 14, [168] = 15, [176] = 16, [190] = 17, [180] = 18, [177] = 19,
	[229] = 20, [185] = 21, [454] = 23, [483] = 24, [562] = 25,
}
M.CLASS_SLOT = CLASS_SLOT

local F = nil
local in_level = true
local xpmod = nil
local xp_tried = false

local function xpm()
	if xpmod == nil and not xp_tried then
		xp_tried = true
		local ok, m = pcall(require, "r1_xp")
		if ok and type(m) == "table" then xpmod = m end
	end
	return xpmod
end

local function field(get)
	local ok, v = pcall(get)
	if ok and type(v) == "number" then return v end
	return nil
end

function M.setup(log)
	F = omni.fields
	local okw, w = pcall(function() return F.omni.weapon end)
	if not okw or w == nil then error("the binding has no omni.weapon.<name> fields") end
	local missing = {}
	for _, d in ipairs(DATA) do
		local okp, p = pcall(function()
			local f = w[d.name]
			local h = f.have
			if type(h) ~= "number" then error("no have") end
			return f
		end)
		if okp and p ~= nil then
			local wp = table.clone(d)
			wp.f = p
			local okg, g = pcall(function() return p.gold end)
			wp.has_gold = okg and type(g) == "number"
			local okm, mx = pcall(function() return p.max_ammo end)
			wp.has_max = okm and type(mx) == "number"
			table.insert(M.list, wp)
			M.by_slot[d.slot] = wp
		else
			table.insert(missing, d.name)
		end
	end
	if #missing > 0 then log("no binding fields for: " .. table.concat(missing, " ") .. " (those weapons have no grid)") end
	if #M.list == 0 then error("no weapon fields found") end
	local okf, f = pcall(function() return omni.ticks_per_second end)
	if okf and type(f) == "function" then
		local ok2, v = pcall(f)
		if ok2 and type(v) == "number" and v > 0 then M.tps = v end
	end
	log(string.format("game rac1: %d weapons, XP from damage (r1_xp %s)", #M.list, xpm() ~= nil and "loaded" or "MISSING"))
end

function M.level()
	local ok, v = pcall(function() return omni.level() end)
	if ok and type(v) == "number" then return v end
	return nil
end

function M.challenge()
	local v = field(function() return F.omni.challenge end)
	return v ~= nil and v > 0
end

-- The item id of the weapon in Ratchet's hand (-1 = none / unreadable).
function M.held()
	local v = field(function() return F.omni.weapon.equipped end)
	if v ~= nil and M.by_slot[v] ~= nil then return v end
	return -1
end

-- R&C1: the equipped weapon is the one in hand (no separate host field).
function M.in_hand()
	local v = M.held()
	if v >= 0 then return v end
	return nil
end

-- The slot of a weapon moby class (held weapon / Weapons page highlight); nil when unknown.
function M.slot_of_class(c)
	if type(c) ~= "number" then return nil end
	return CLASS_SLOT[c]
end

-- The weapon highlighted on the pause Weapons page (by moby class); nil when none / unknown.
function M.highlight_slot()
	local c = field(function() return F.omni.menu.weapons_page.highlight_class end)
	return M.slot_of_class(c)
end

-- R&C1's binding has no hero axis fields: callers handle nil.
function M.hero_right() return nil end

-- No item table on R&C1: always "ready" (stats / ui wait for a base), nothing to scan.
function M.tick() return true end
function M.items_base() return 1 end

function M.set_in_level(v)
	if v and not in_level then M.epoch += 1 end
	in_level = v
end

function M.in_level() return in_level end

-- No item records on R&C1 (powers / stats of R&C2 write them): nil / false.
function M.item_addr(_) return nil end
function M.item_read(_, _, _) return nil end
function M.item_write(_, _, _, _) return false end

-- xp (the mod's own), current form id (the slot, or 0x100 + slot for the gold weapon), owned (have byte); nil when unreadable.
function M.read(wp)
	local ok, own, gold = pcall(function() return wp.f.have, wp.has_gold and wp.f.gold or 0 end)
	if not ok or type(own) ~= "number" then return nil end
	local x = xpm()
	local xp = 0
	if x ~= nil then
		local okx, v = pcall(x.xp, wp.slot)
		if okx and type(v) == "number" then xp = v end
	end
	local id = wp.slot
	if type(gold) == "number" and gold ~= 0 and wp.chain[2] ~= nil then id = wp.chain[2] end
	return xp, id, own
end

function M.write_xp(wp, v)
	local x = xpm()
	if x ~= nil then pcall(x.set_xp, wp.slot, v) end
end

function M.form_index(wp, id)
	for i, v in ipairs(wp.chain) do
		if v == id then return i - 1 end
	end
	return nil
end

function M.form_name(wp, fi) return wp.forms[(fi or 0) + 1] or wp.forms[1] end

return M
