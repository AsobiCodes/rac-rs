--!nonstrict
-- Arsenal Mastery for Ratchet & Clank 2 and (build 83) Ratchet & Clank 1: loads the modules, calls their setup, and dispatches
-- on_frame / events to them. A module that is missing or fails is skipped with one log line. Module order: game first, then stats
-- economy drops powers ui (levels / grids / data / draw are pure helpers the others require). On R&C1 (r1_which.luau) game / stats /
-- sound return their r1_* twins, powers is r1_powers, and r1_xp (the mod's own weapon XP from damage) runs first: it registers no
-- frame / event callback of its own, the dispatch below feeds it.
local omni = omni

-- Log lines: written at once while the mod loads; once it runs they are queued and written one per tick (two when many wait).
local running = false
local queue, qhead, qtail = {}, 1, 0
local QUEUE_MAX = 400

local function log(msg)
	if not running then
		omni.log("[am16] " .. msg)
	elseif qtail - qhead < QUEUE_MAX then
		qtail += 1
		queue[qtail] = msg
	end
end

local function flush_log()
	if qhead > qtail then return end
	local n = (qtail - qhead >= 20) and 2 or 1
	for _ = 1, n do
		if qhead > qtail then break end
		local msg = queue[qhead]
		queue[qhead] = nil
		qhead += 1
		omni.log("[am16] " .. msg)
	end
	if qhead > qtail then qhead, qtail = 1, 0 end
end

if omni == nil or type(omni.has) ~= "function" or not omni.has("omni.events") then
	local a = omni or openrac -- compat: a loader of the same format names its table `openrac`
	if a ~= nil then a.log("[am16] this port has no omni extension (events): Arsenal Mastery does nothing here") end
	return
end

local api = {
	setting = function(key) return omni.setting(key) end,
	log = log,
}

local W = require("r1_which")
log("game " .. W.id)

local game = require("game")
local okg, errg = pcall(game.setup, log)
if not okg then
	log("this binding has no weapon fields (" .. string.sub(tostring(errg), 1, 100) .. "): Arsenal Mastery does nothing here")
	return
end

-- Self-check of every weapon's grid (pure rules; a fault is a bug of the mod).
do
	local okr, grids = pcall(require, "grids")
	if not okr then
		log("grids: not loaded (" .. string.sub(tostring(grids), 1, 100) .. ")")
	else
		local bad = 0
		for _, wp in ipairs(game.list) do
			local ok, fault = pcall(grids.check, wp)
			if not ok then
				bad += 1
				log("grid check of " .. wp.name .. " failed (" .. string.sub(tostring(fault), 1, 80) .. ")")
			elseif fault ~= nil then
				bad += 1
				log("grid check of " .. wp.name .. ": " .. tostring(fault))
			end
		end
		if bad == 0 then log(string.format("grid check ok (%d weapons)", #game.list)) end
	end
end

local files = { "style", "stats", "economy", "drops", W.mod("powers"), "ui", "enemies", "hudbar" }
if W.rac1 then table.insert(files, 1, "r1_xp") end
local modules = {}
local loaded = {}
for _, name in ipairs(files) do
	local ok, m = pcall(require, name)
	if not ok then
		log(name .. ": not loaded (" .. string.sub(tostring(m), 1, 100) .. ")")
	elseif type(m) == "table" then
		local oks, err = true, nil
		if type(m.setup) == "function" then oks, err = pcall(m.setup, api) end
		if oks then
			table.insert(modules, { name = name, mod = m, fl = {} })
			loaded[name] = m
		else
			log(name .. ": setup failed (" .. string.sub(tostring(err), 1, 100) .. "), skipped")
		end
	end
end
-- R&C1: the XP link on rac1.omni.damage.resolve goes in last = outermost, so it scores the strength the powers left (r1_xp M.install).
if loaded.r1_xp ~= nil and type(loaded.r1_xp.install) == "function" then
	local ok, err = pcall(loaded.r1_xp.install)
	if not ok then log("r1_xp: install failed (" .. string.sub(tostring(err), 1, 100) .. ")") end
end

-- A call that errors is logged (the first three times); a module whose same call errors MAX_FAILS times in a row is dropped.
local MAX_FAILS = 8

-- The native presentation listens only for earned increases, never save restores.
if W.rac1 and loaded.r1_xp then
	local levels = require("levels")
	loaded.r1_xp.on_gain = function(slot, before, after)
		local wp = game.by_slot[slot] or (slot == 8 and require("style").wrench)
		if not wp then return end
		local challenge = game.challenge()
		local old = levels.level_of(wp, before, 0, challenge)
		local new = levels.level_of(wp, after, 0, challenge)
		if new > old then
			omni.log(string.format("rac.upgrade %s %d %d", wp.name, old, new))
		end
	end
end

local function failed_call(i, e, what, err)
	local n = (e.fl[what] or 0) + 1
	e.fl[what] = n
	if n <= 3 then log(e.name .. "." .. what .. " failed (" .. string.sub(tostring(err), 1, 100) .. ")") end
	if n >= MAX_FAILS then
		log(e.name .. "." .. what .. " failed " .. n .. " times in a row, module dropped")
		-- the grid screen may be open: give the mouse / keyboard back (the loader frees a capture only when the whole mod fails)
		if e.name == "ui" then pcall(omni.capture_mouse, false) end
		loaded[e.name] = nil
		table.remove(modules, i)
		return true
	end
	return false
end

local function dispatch(method, what, a, b, c)
	local i = 1
	while i <= #modules do
		local e = modules[i]
		local f = e.mod[method]
		local dropped = false
		if f ~= nil then
			local ok, err
			if method == "on_event" then ok, err = pcall(f, a, b, c) else ok, err = pcall(f, a, b) end
			if not ok then
				dropped = failed_call(i, e, what, err)
			elseif e.fl[what] ~= nil and e.fl[what] ~= 0 then
				e.fl[what] = 0
			end
		end
		if not dropped then i += 1 end
	end
end

-- The level flag of game.luau first (no item-table scan while a level is going away), then every module.
local function on_game_event(name, a, b)
	if name == "level_unloading" then
		pcall(game.set_in_level, false)
	elseif name == "level_loaded" then
		pcall(game.set_in_level, true)
	end
	dispatch("on_event", "on_event(" .. name .. ")", name, a, b)
end

for _, name in ipairs({ "level_loaded", "level_unloading", "mode", "setting", "new_game", "save_loaded", "saving" }) do
	local ok, err = pcall(omni.on, name, function(a, b) on_game_event(name, a, b) end)
	if not ok then log("event " .. name .. " not available (" .. string.sub(tostring(err), 1, 60) .. ")") end
end

-- Pad reports go to the grid screen (it neutralises them while open). Registered here: the main chunk.
if loaded.ui ~= nil and type(loaded.ui.on_pad) == "function" then
	if type(omni.on_pad) == "function" then
		local ok, err = pcall(omni.on_pad, function(port, report)
			local m = loaded.ui
			if m == nil then return nil end
			local okr, r = pcall(m.on_pad, port, report)
			if okr then return r end
			return nil
		end)
		if not ok then log("pad input not available (" .. string.sub(tostring(err), 1, 60) .. ")") end
	else
		log("this loader has no omni.on_pad: the grid screen takes no controller input")
	end
end

local tick = 0
local game_fails = 0
omni.on_frame(function()
	tick += 1
	local okt, err = pcall(game.tick)
	if not okt then
		game_fails += 1
		if game_fails <= 3 then log("game.tick failed (" .. string.sub(tostring(err), 1, 100) .. ")") end
	end
	dispatch("on_frame", "on_frame", tick)
	flush_log()
end)

local names = {}
for _, e in ipairs(modules) do table.insert(names, e.name) end
log(string.format("ready: %s (%d weapons, %d ticks/s)", table.concat(names, " "), #game.list, game.tps))
running = true
