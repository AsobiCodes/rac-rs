--!nonstrict
-- Arsenal Mastery 2016: Raritanium Shards (the mod's currency) and the bought grid cells (DESIGN 4).
-- [b82] Shards DROP FROM ENEMIES (drops.luau: a chance per kill, bigger enemies more; setting gizmo_rate = "Shard drops"; the killer
-- weapon's Shard bonus cells (GIZ) +6 % each). Weapon XP no longer turns into Shards: it drives the weapon levels only. The one
-- exception: a save this mod has not seen yet gets "starting Shards" once, one per 120 XP its weapons already have (x Shard drops).
-- Internal names keep "gizmo" (store fields, setting keys gizmo_rate / gizmo_hud, add_gizmos) so old saves and the launcher work.
-- XP bonus cells (XPB) add 6 % each to the XP the weapon gains. The store follows the save slots through omni.save
-- (events save_loaded / saving / new_game); without those events (exes before build 79) it lives for this session only.
-- Store: { v = 1, gv = grid layout version, earned (float), spent (integer), cells = { ["s<slot>"] = "0101..." }, xp_last = { ["s<slot>"] = xp } }.
local omni = omni
local game = require("game")
local grids = require("grids")
local levels = require("levels")

local M = {}

local STORE_KEY = "am16"
local MAX_STEP = 50000 -- an XP change larger than this (or negative) is a load, not play: baseline, no XP bonus
local GAIN_SHOW = 2.0 -- seconds the HUD counter adds gains together

local api = nil
local store = nil
local owned_cache = {} -- [slot] = { [cell i] = true }
local grid_cache = {} -- [slot] = grids.build(wp)
local form_last = {} -- [slot] = form index seen last tick (session only)
local xpb_frac = {} -- [slot] = fraction of bonus XP not written yet
local gain_amount, gain_tick = 0, -1000000
local tick_now = 0
local events_seen = false
local save_api = nil
local loaded_since_front = false -- a save_loaded came since the front end began (m7)

local function empty_store() return { v = 1, gv = grids.VERSION, earned = 0, spent = 0, cells = {}, xp_last = {} } end

local function key(slot) return "s" .. tostring(slot) end

local function log(msg) if api ~= nil then api.log(msg) end end

local function setting_num(k, default)
	if api == nil then return default end
	local ok, v = pcall(api.setting, k)
	if ok and type(v) == "number" then return v end
	return default
end

local function valid_store(s)
	if type(s) ~= "table" or s.v ~= 1 then return nil end
	local out = empty_store()
	out.gv = (type(s.gv) == "number" and s.gv) or 1 -- a store without gv is from build 79 (layout 1)
	if type(s.earned) == "number" and s.earned >= 0 then out.earned = s.earned end
	if type(s.spent) == "number" and s.spent >= 0 then out.spent = math.floor(s.spent) end
	if type(s.cells) == "table" then
		for k, v in pairs(s.cells) do
			if type(k) == "string" and type(v) == "string" then out.cells[k] = v end
		end
	end
	if type(s.xp_last) == "table" then
		for k, v in pairs(s.xp_last) do
			if type(k) == "string" and type(v) == "number" then out.xp_last[k] = v end
		end
	end
	return out
end

local function reset_caches()
	owned_cache = {}
	form_last = {}
	xpb_frac = {}
	gain_amount, gain_tick = 0, -1000000
end

local function refresh_stats()
	local ok, stats = pcall(require, "stats")
	if ok and type(stats) == "table" and stats.refresh ~= nil then pcall(stats.refresh) end
end

local function power_ready(slot, qslot)
	local ok, powers = pcall(require, require("r1_which").mod("powers")) -- [b83] r1_powers on R&C1
	if not ok or type(powers) ~= "table" or powers.ready == nil then return false end
	local ok2, r = pcall(powers.ready, slot, qslot)
	return ok2 and r == true
end

-- Grid, cells and levels ----------------------------------------------------------------------------------------------------
function M.grid(slot)
	local g = grid_cache[slot]
	if g ~= nil then return g end
	local wp = game.by_slot[slot]
	if wp == nil then return nil end
	g = grids.build(wp)
	grid_cache[slot] = g
	return g
end

local style = require("style")
function M.owned(slot)
	if not style.grid() then return { [1] = true } end
	local o = owned_cache[slot]
	if o ~= nil then return o end
	local g = M.grid(slot)
	if g == nil or store == nil then return { [1] = true } end
	o = grids.decode(g, store.cells[key(slot)])
	owned_cache[slot] = o
	return o
end

-- Level of the weapon now, its XP and form index.
function M.level(slot)
	local wp = game.by_slot[slot]
	if wp == nil then return 1, 0, 0 end
	local xp, id = game.read(wp)
	local fi = (id ~= nil and game.form_index(wp, id)) or 0
	return levels.level_of(wp, xp, fi, game.challenge()), xp or 0, fi
end

local function weapon_owned(wp)
	local xp, _, own = game.read(wp)
	if xp == nil then return false end
	if type(own) == "boolean" then return own end
	return type(own) == "number" and own ~= 0
end

-- The weapons the player has (the grid screen lists only these).
function M.weapons()
	local out = {}
	for _, wp in ipairs(game.list) do
		if weapon_owned(wp) then table.insert(out, wp) end
	end
	return out
end

function M.balance()
	if store == nil then return 0 end
	return math.floor(store.earned) - store.spent
end

function M.price(slot, i)
	local g = M.grid(slot)
	if g == nil or g.cells[i] == nil then return 0 end
	local p = g.cells[i].price * setting_num("price_mult", 1.0)
	return math.max(0, math.floor(p + 0.5))
end

function M.can_buy(slot, i)
	if not style.grid() then return false, "2016 mode required" end
	if store == nil then return false, "not ready" end
	local wp = game.by_slot[slot]
	local g = M.grid(slot)
	if wp == nil or g == nil or g.cells[i] == nil then return false, "no weapon" end
	if not weapon_owned(wp) then return false, "not owned" end
	local c = g.cells[i]
	local lvl = M.level(slot)
	local ready = c.kind ~= "Q" or power_ready(slot, c.qslot)
	local ok, reason = grids.buyable(g, M.owned(slot), i, lvl, ready)
	if not ok then return false, reason end
	local missing = M.price(slot, i) - M.balance()
	if missing > 0 then return false, "shards " .. missing end
	return true, nil
end

function M.buy(slot, i)
	local ok, reason = M.can_buy(slot, i)
	if not ok then return false, reason end
	local g = M.grid(slot)
	local price = M.price(slot, i)
	local o = M.owned(slot)
	o[i] = true
	store.spent += price
	store.cells[key(slot)] = grids.encode(g, o)
	log(string.format("bought cell %d (%s) of %s for %d Raritanium Shards, %d left", i, g.cells[i].kind, game.by_slot[slot].name, price,
		M.balance()))
	refresh_stats()
	return true, nil
end

function M.last_gain() return gain_amount, gain_tick end

-- Raritanium Shards from a drop (drops.luau) or a power (a kill, a sheep): added to the earned total of the current store, shown
-- by the HUD counter. Returns the whole Shards added (0 when no store yet or n <= 0). why = nil: no log line (drops log their own).
function M.add_gizmos(n, why)
	if store == nil or type(n) ~= "number" or n <= 0 then return 0 end
	local before = math.floor(store.earned)
	store.earned += n
	local got = math.floor(store.earned) - before
	if got > 0 then
		local tps = game.tps or 50
		if tick_now - gain_tick > GAIN_SHOW * tps then gain_amount = 0 end
		gain_amount += got
		gain_tick = tick_now
		if why ~= nil then log(string.format("+%d Raritanium Shard%s (%s)", got, got == 1 and "" or "s", tostring(why))) end
	end
	return got
end
function M.add_shards(n, why) return M.add_gizmos(n, why) end
function M.grant(n) return M.add_gizmos(n, "power") end -- powers_fx.luau's name for the same

-- Earning ---------------------------------------------------------------------------------------------------------------------
local function count_kind(slot, kind)
	local g = M.grid(slot)
	if g == nil then return 0 end
	return grids.count(g, M.owned(slot), kind)
end
M.count_kind = count_kind -- drops.luau: the killer weapon's Shard bonus cells

-- Starting Shards for a save the mod has not seen: one per 120 XP the weapon already has (x Shard drops, + its Shard bonus cells).
local function starting_shards(xp, slot)
	local before = math.floor(store.earned)
	local rate = setting_num("gizmo_rate", 1.0)
	store.earned += xp * rate / 120 * (1 + grids.BONUS.GIZ * count_kind(slot, "GIZ"))
	local got = math.floor(store.earned) - before
	if got > 0 then
		local tps = game.tps or 50
		if tick_now - gain_tick > GAIN_SHOW * tps then gain_amount = 0 end
		gain_amount += got
		gain_tick = tick_now
	end
end

-- One weapon, one tick. Pure on its inputs except the store / game writes.
local function step_weapon(wp)
	local xp, id = game.read(wp)
	if type(xp) ~= "number" then return end
	local slot = wp.slot
	local k = key(slot)
	local fi = (id ~= nil and game.form_index(wp, id)) or nil
	local last = store.xp_last[k]
	local fl = form_last[slot]
	if fi ~= nil then form_last[slot] = fi end
	-- Mega purchase: retail sets the XP word to 0 on buying the Mega form; give the XP back.
	if last ~= nil and last > 0 and xp == 0 and fi ~= nil and fl ~= nil and fi > fl
		and ((wp.kind == "evo" and fi == 2) or (wp.kind == "two" and fi == 1)) then
		game.write_xp(wp, last)
		log(string.format("%s: Mega form bought, XP %d kept", wp.name, last))
		return
	end
	if last == nil then
		-- first sight (new store or the mod installed late): starting Shards for the XP the weapon already has, once, then baseline
		if xp > 0 then starting_shards(xp, slot) end
		store.xp_last[k] = xp
		return
	end
	local dxp = xp - last
	if dxp == 0 then return end
	if dxp < 0 or dxp >= MAX_STEP then
		store.xp_last[k] = xp
		return
	end
	local n = count_kind(slot, "XPB")
	if n > 0 then
		local bonus = dxp * grids.BONUS.XPB * n + (xpb_frac[slot] or 0)
		local whole = math.floor(bonus)
		xpb_frac[slot] = bonus - whole
		if whole > 0 then
			xp += whole
			if game.rac1 then
				-- Bonus XP can be the part that crosses the next level.
				require("r1_xp").add_xp(slot, whole)
			else
				game.write_xp(wp, xp)
			end
		end
	end
	store.xp_last[k] = xp
end

function M.on_frame(t)
	tick_now = t
	if store == nil then return end
	local lvl = game.level()
	if lvl == nil or lvl < 0 then return end
	for _, wp in ipairs(game.list) do
		if weapon_owned(wp) then step_weapon(wp) end
	end
end

-- Store and events ----------------------------------------------------------------------------------------------------------
local function load_store(s, why)
	-- [b80 G3] a store from another grid layout (build 79 = 1): its cell strings no longer fit; refund the Shards spent, once
	if s.gv ~= grids.VERSION then
		local n = 0
		for _, v in pairs(s.cells) do
			if type(v) == "string" and string.find(v, "1", 1, true) ~= nil then n += 1 end
		end
		if n > 0 or s.spent > 0 then
			log(string.format("store: grid layout changed, %d Raritanium Shards refunded", s.spent))
		end
		s.spent = 0
		s.cells = {}
		s.gv = grids.VERSION
	end
	store = s
	reset_caches()
	log(string.format("store %s: %d Raritanium Shards, %d spent", why, M.balance(), store.spent))
	refresh_stats()
end

local function first_event()
	if events_seen then return end
	events_seen = true
	log("store: the game sends save events, Raritanium Shards and cells follow the save slots")
end

local function at_title()
	local ok, m = pcall(omni.mode)
	return ok and m == "title"
end

function M.on_event(name, a, _b)
	if name == "new_game" then
		first_event()
		-- [b79 review B2 m6] R&C2 sends new_game(false) also when Challenge Mode starts: the Challenge flag tells it apart
		if a == true or game.challenge() then
			log("store: Challenge Mode / New Game+ keeps your Raritanium Shards and cells")
		else
			load_store(empty_store(), "new game")
		end
	elseif name == "save_loaded" then
		first_event()
		loaded_since_front = true
		local s = nil
		if save_api ~= nil then
			local ok, v = pcall(save_api.get, STORE_KEY)
			if ok then s = valid_store(v) end
		end
		-- An imported balance is already earned. A prior 2016 XP bonus cell
		-- must never re-award that difference as new combat XP.
		if game.rac1 and s ~= nil then
			local xp = require("r1_xp")
			for _, wp in ipairs(game.list) do
				local k = key(wp.slot)
				if s.xp_last[k] ~= nil then s.xp_last[k] = xp.xp(wp.slot) end
			end
		end
		load_store(s or empty_store(), "slot " .. tostring(a) .. (s == nil and " (empty)" or ""))
	elseif name == "saving" then
		first_event()
		if save_api ~= nil and store ~= nil then
			-- a save written from the title is New Game's new save file (its `saving` comes before `new_game`): it starts empty,
			-- never with the last game's Shards and cells
			local ok, err = pcall(save_api.set, STORE_KEY, (at_title() and not loaded_since_front) and empty_store() or store)
			if not ok then log("store not saved (" .. string.sub(tostring(err), 1, 80) .. ")") end
		end
	elseif name == "mode" then
		-- [b80 G3 m7] the front end began again: the next card write is a new file unless a save_loaded follows
		if a == "title" then loaded_since_front = false end
	end
	-- [b80 G3 m2] level_loaded keeps form_last: a Mega bought right after a load still sees the form before it
end

function M.setup(a)
	api = a
	store = empty_store()
	local has_save = false
	local ok = pcall(function()
		if type(omni.save) == "table" and type(omni.save.get) == "function" and type(omni.save.set) == "function" then
			save_api = omni.save
			has_save = true
		end
	end)
	if not ok then save_api = nil end
	if has_save then
		log("store: per save slot once the game sends save events (build 79 exe); until then for this session only")
	else
		log("store: no omni.save, Raritanium Shards and cells last for this session only")
	end
end

return M
