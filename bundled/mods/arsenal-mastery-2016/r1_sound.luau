--!nonstrict
-- Arsenal Mastery 2016 on Ratchet & Clank 1 (build 83): sound.luau's API over R&C1's menu sounds. sound.luau returns this on R&C1.
-- Hook point "rac1.omni.ui.menu_sound" = retail's moby cue player FUN_0028d590(cue, flags, moby) (rac1.json "about"): the menus call
-- it with flags 0x11 and their class 0x472 menu moby; cues 0 select, 1 cursor move, 2 refused, 3 menu open, 4 page switch / back.
-- The ONLY safe moby is one retail itself passed with flags 0x11 while the menu is up (menu mobies are freed when the menu closes):
-- the pass-through hook remembers it, and it is forgotten on every mode change (a level change passes one). No remembered moby = silent.
-- M.move() M.select() M.back() M.buy() M.refuse() M.open() M.close() M.switch(): never raise, never play twice within GAP ticks.
local M = {}

local H = "rac1.omni.ui.menu_sound"
local FLAGS = 0x11
local CUE = { move = 1, select = 0, back = 4, buy = 0, refuse = 2, open = 3, close = 4, switch = 4 }
local GAP = { move = 4, select = 6, back = 6, buy = 8, refuse = 10, open = 10, close = 10, switch = 6 }

local tick = 0
local last = {}
local fn = nil
local dead = false
local retry_at = 0
local menu_moby = 0     -- the menu moby of the last flags-0x11 call
local moby_mode = nil   -- omni.mode() when it was seen
local in_call = false   -- our own call goes through the hook too: do not re-learn from it

local function mode_now()
	local ok, m = pcall(omni.mode)
	if ok then return m end
	return nil
end

pcall(function()
	omni.on_frame(function()
		tick += 1
		if menu_moby ~= 0 and mode_now() ~= moby_mode then menu_moby, moby_mode = 0, nil end
	end)
end)

-- (No omni.on here: main.luau owns the event callbacks. A level change always passes a mode change, which forgets the moby.)

M.hooked = false
pcall(function()
	if type(omni.hook) == "function" and type(omni.has) == "function" and omni.has(H) then
		omni.hook(H, function(original, cue, flags, moby)
			if not in_call and flags == FLAGS and type(moby) == "number" and moby ~= 0 then
				-- only the pause / title menu moby (class 0x472) is safe: another class's moby plays that class's cue number (b84 G m5)
				local okc, m = pcall(omni.struct, "moby", moby)
				if okc and m ~= nil and m.class == 0x472 then
					menu_moby = moby
					moby_mode = mode_now()
				end
			end
			return original(cue, flags, moby)
		end)
		M.hooked = true
	end
end)

local function ensure()
	if dead then return false end
	if fn == nil then
		local ok, f = pcall(function() return omni.fn(H) end)
		if not ok or f == nil then
			dead = true
			return false
		end
		fn = f
	end
	return true
end

local function call(cue)
	if tick < retry_at or menu_moby == 0 then return end
	if mode_now() ~= moby_mode then
		menu_moby, moby_mode = 0, nil
		return
	end
	if not ensure() then return end
	in_call = true
	local ok = pcall(fn, cue, FLAGS, menu_moby)
	in_call = false
	if not ok then retry_at = tick + 120 end
end

local function play(kind)
	local gap = GAP[kind] or 0
	local t = last[kind]
	if t ~= nil and tick - t < gap then return end
	last[kind] = tick
	pcall(call, CUE[kind])
end

function M.move() play("move") end
function M.select() play("select") end
function M.back() play("back") end
function M.buy() play("buy") end
function M.refuse() play("refuse") end
function M.open() play("open") end
function M.close() play("close") end
function M.switch() play("switch") end

-- For tests: play a cue directly on the remembered menu moby (returns the sound slot or nil).
function M.raw(cue)
	if menu_moby == 0 or not ensure() then return nil end
	in_call = true
	local ok, r = pcall(fn, cue, FLAGS, menu_moby)
	in_call = false
	if ok then return r end
	return nil
end

return M
