--!nonstrict
-- [b83] One source for both games: on R&C1 the r1_* twin of this module runs instead (r1_which.luau).
if require("r1_which").id == "rac1" then return require("r1_sound") end
-- Arsenal Mastery 2016: the game's own menu sounds (retail's FUN_002e6c28(id, 0, 0), hook point "rac2.omni.ui.menu_sound").
-- M.move() M.select() M.back() M.buy() M.refuse() M.open() M.close() M.switch(): each does nothing when the binding has no such
-- function (older exe), when the game cannot call it right now (title, loading) or when the same sound played a moment ago.
-- Every call is wrapped in pcall: a sound can never break the mod.
local M = {}

-- Retail ids of the global menu sound table (rac2/notes_menus.md "MENU SOUNDS"). [C] 3 / 4 / 5 are the pause menu's own cursor, select
-- and refused sounds; 0x11 / 0x12 / 0x13 are the screen and map open / change / close sounds; 1 is retail's reward chime (a skill point).
local ID = {
	move = 3,
	select = 4,
	back = 0x13,
	buy = 1,
	refuse = 5,
	open = 0x11,
	close = 0x13,
	switch = 0x12,
}
-- Minimum ticks between two plays of the same sound (a held key repeats every tick); 0 = no limit.
local GAP = { move = 4, select = 6, back = 6, buy = 8, refuse = 10, open = 10, close = 10, switch = 6 }

local tick = 0
local last = {}
local fn = nil          -- the callable, created on first use
local dead = false      -- the binding has no such function: stop trying
local retry_at = 0      -- a call that raised (code not loaded): wait before the next try

pcall(function()
	omni.on_frame(function() tick += 1 end)
end)

-- [b80 user: "still no sounds"] The loader installs a hook point only when a mod HOOKS it; omni.fn alone found nothing to call, so
-- every sound was silent. A hook that passes every call through unchanged makes the point exist (this file is required from the
-- main chunk through ui.luau, where omni.hook is allowed).
M.hooked = false
pcall(function()
	if type(omni.hook) == "function" and type(omni.has) == "function" and omni.has("rac2.omni.ui.menu_sound") then
		omni.hook("rac2.omni.ui.menu_sound", function(original, id, a, b) return original(id, a, b) end)
		M.hooked = true
	end
end)

local function ensure()
	if dead then return false end
	if fn == nil then
		local ok, f = pcall(function() return omni.fn("rac2.omni.ui.menu_sound") end)
		if not ok or f == nil then
			dead = true
			return false
		end
		fn = f
	end
	return true
end

local function call(id)
	if tick < retry_at then return end
	if not ensure() then return end
	local ok = pcall(fn, id, 0, 0)
	if not ok then retry_at = tick + 120 end
end

local function play(kind)
	local gap = GAP[kind] or 0
	local t = last[kind]
	if t ~= nil and tick - t < gap then return end
	last[kind] = tick
	pcall(call, ID[kind])
end

function M.move() play("move") end
function M.select() play("select") end
function M.back() play("back") end
function M.buy() play("buy") end
function M.refuse() play("refuse") end
function M.open() play("open") end
function M.close() play("close") end
function M.switch() play("switch") end

-- For tests: play an id directly (returns the voice slot or nil).
function M.raw(id)
	if not ensure() then return nil end
	local ok, r = pcall(fn, id, 0, 0)
	if ok then return r end
	return nil
end

return M
