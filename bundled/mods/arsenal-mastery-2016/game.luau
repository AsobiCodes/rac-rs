--!nonstrict
-- [b83] One source for both games: on R&C1 the r1_* twin of this module runs instead (r1_which.luau).
if require("r1_which").id == "rac1" then return require("r1_game") end
-- Arsenal Mastery 2016: everything the mod reads or writes in the game goes through here.
-- Binding names used: fields rac2.weapon.<name>.{xp,form,owned}, rac2.level, rac2.challenge, rac2.weapon.slot,
-- rac2.hero.axis_x.{x,y,z}, rac2.item_table (build 79: the address of item record 0 in this level, 0 when none; optional).
-- Without rac2.item_table the item table is found by content (records 22 / 26 / 39: name text ids, price 5000; both discs), a few
-- thousand words per tick after each level load, as Arsenal Mastery does, and checked again on every use.
local omni = omni
local DATA = require("data")

local M = {}

local ITEM_SIZE = 0xe0
local SCAN_LO, SCAN_HI = 0x100000, 0x500000 - 40 * 0xe0
local SCAN_PER_TICK = 8000
local SCAN_WAIT = 50
local NAME22 = { [0xa78] = true, [0x32e2] = true } -- record 22's name text id, PAL / USA

local base = nil
local in_level = true
local glog = function(_) end
local scan_ticks = 0
local scan = { pos = SCAN_LO, step = 16, wait = 0 }
local has_table_field = false
local rd = nil

M.list = {}    -- weapons of data.luau the binding has fields for
M.by_slot = {}
M.tps = 50
M.epoch = 0    -- +1 each time the item table is (re)found: stats are written again

local F = nil

function M.setup(log)
	glog = log
	F = omni.fields
	rd = omni.read
	local okw, w = pcall(function() return F.rac2.weapon end)
	if not okw or w == nil then error("the binding has no rac2.weapon.<name> fields") end
	local missing = {}
	for _, d in ipairs(DATA) do
		local okp, p = pcall(function()
			local f = w[d.name]
			local _ = f.xp
			local _ = f.form
			return f
		end)
		if okp and p ~= nil then
			local wp = table.clone(d)
			wp.f = p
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
	has_table_field = omni.has ~= nil and omni.has("rac2.item_table") == true
	log(has_table_field and "item table: binding field rac2.item_table" or "item table: no binding field, found by content")
end

local function field(get)
	local ok, v = pcall(get)
	if ok and type(v) == "number" then return v end
	return nil
end

function M.level() return field(function() return F.rac2.level end) end

function M.challenge()
	local v = field(function() return F.rac2.challenge end)
	return v ~= nil and v ~= 0
end

function M.held() return field(function() return F.rac2.weapon.slot end) or -1 end

-- The weapon slot retail treats as in Ratchet's hand (host-computed rac2.hero.in_hand_slot, build 79); nil when the binding lacks it.
function M.in_hand() return field(function() return F.rac2.hero.in_hand_slot end) end

-- Ratchet's sideways axis (for side offsets of extra shots); nil when the binding cannot read it.
-- [b79 review B2 M4] row 1 of the draw basis (axis_y): row 0 (axis_x) is the facing itself, so offsets along it put the extra
-- shots in front of / behind the first one instead of beside it. The sign does not matter: every caller offsets both ways.
function M.hero_right()
	local ok, x, y, z = pcall(function() return F.rac2.hero.axis_y.x, F.rac2.hero.axis_y.y, F.rac2.hero.axis_y.z end)
	if ok and type(x) == "number" and type(y) == "number" and type(z) == "number" then return x, y, z end
	return nil
end

-- Item table ----------------------------------------------------------------------------------------------------------------
local function table_at(a)
	local okr, r = pcall(function()
		local n = rd("u16", a + 22 * ITEM_SIZE + 8)
		return NAME22[n] == true and rd("i32", a + 22 * ITEM_SIZE + 0x80) == 5000 and rd("u16", a + 26 * ITEM_SIZE + 8) == n + 2
			and rd("u16", a + 39 * ITEM_SIZE + 8) == n + 0x1e
	end)
	return okr and r == true
end

local function found(a, how)
	base = a
	M.epoch += 1
	glog(string.format("item table at 0x%x (%s, level %s)", a, how, tostring(M.level())))
end

local function scan_step()
	if scan.wait > 0 then
		scan.wait -= 1
		return
	end
	scan_ticks += 1
	local a, step = scan.pos, scan.step
	for _ = 1, SCAN_PER_TICK do
		if a >= SCAN_HI then
			if step == 16 then
				step, a = 4, SCAN_LO + 4
			else
				step, a = 16, SCAN_LO
				scan.wait = SCAN_WAIT
				break
			end
		end
		if NAME22[rd("u16", a + 22 * ITEM_SIZE + 8)] and table_at(a) then
			found(a, "scan of " .. (scan_ticks + 1) .. " ticks")
			scan_ticks = 0
			step, a = 16, SCAN_LO
			break
		end
		a += step
		if step == 4 and a % 16 == 0 then a += 4 end
	end
	scan.pos, scan.step = a, step
end

-- Once per tick: keeps the table's address current. True when the table is known.
function M.tick()
	if base ~= nil and not table_at(base) then base = nil end
	if base == nil and in_level then
		if has_table_field then
			local a = field(function() return F.rac2.item_table end)
			if a ~= nil and a > 0 and table_at(a) then found(a, "binding") end
		else
			scan_step()
		end
	end
	return base ~= nil
end

function M.items_base() return base end

function M.set_in_level(v)
	in_level = v
	if not v then base = nil end
	if v then scan.pos, scan.step, scan.wait, scan_ticks = SCAN_LO, 16, 0, 0 end
end

-- Item record words (game addresses: base + 0xe0 * id + offset).
function M.item_addr(id)
	if base == nil then return nil end
	return base + ITEM_SIZE * id
end

function M.item_read(id, t, off)
	local a = M.item_addr(id)
	if a == nil then return nil end
	return rd(t, a + off)
end

function M.item_write(id, t, off, v)
	local a = M.item_addr(id)
	if a == nil then return false end
	omni.write(t, a + off, v)
	return true
end

-- Slot words: xp, current item id, owned (nil when unreadable).
function M.read(wp)
	local ok, xp, id, own = pcall(function() return wp.f.xp, wp.f.form, wp.f.owned end)
	if not ok then return nil end
	return xp, id, own
end

function M.write_xp(wp, v) pcall(function() wp.f.xp = v end) end

-- Form index of item id in the weapon's chain (0 base, 1 evolved / Mega of a two-form weapon, 2 Mega, 3 Ultra); nil if not in it.
function M.form_index(wp, id)
	for i, v in ipairs(wp.chain) do
		if v == id then return i - 1 end
	end
	return nil
end

function M.form_name(wp, fi) return wp.forms[(fi or 0) + 1] or wp.forms[1] end

return M
