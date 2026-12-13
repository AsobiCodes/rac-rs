--!nonstrict
-- Omni HUD coordinates are in the game's 512-wide safe area. Keep the level
-- right below the ammo readout, including when a weapon has no ammo number.
local W = require("r1_which")
local game = require("game")
local economy = require("economy")
local levels = require("levels")
local style = require("style")
local M = {}
local api, last, last_level, progress, fade
local hud = { layer = "hud" }

function M.setup(a)
	api = a
	fade = 0
end

local function held()
	local slot = game.held()
	local wp = game.by_slot[slot]
	if wp then
		local lvl, xp = economy.level(slot)
		return wp, lvl, xp
	end
	if W.rac1 and omni.fields.omni.weapon.equipped == 8 then
		local xp = require("r1_xp").xp(8)
		return style.wrench, levels.level_of(style.wrench, xp, 0, game.challenge()), xp
	end
	return nil
end

local function color(rgb, a)
	return rgb * 256 + math.floor(a * fade + 0.5)
end

-- R1 has floating blue counters. Keep the level under the icon and the
-- slim, shaded XP stroke under the digits, with no surrounding panel.
local function rac1_counter(d, x, y, width, lvl)
	local label = "LV " .. lvl
	d.text(x + 12, y + 1, label, { size = 0.72, align = "center",
		color = color(0x788ee5, 255), shadow = color(0x020311, 240), layer = "hud" })
	local start, span = x + 29.5, width - 29.5
	local fill = span * progress
	d.rect(start, y + 4, span + 1, 5.5, color(0x020311, 195), hud)
	d.rect(start, y + 4, span, 4.5, color(0x222849, 200), hud)
	if fill > 0 then
		d.rect(start, y + 4, fill, 1, color(0x8da3f6, 250), hud)
		d.rect(start, y + 5, fill, 2, color(0x5875da, 255), hud)
		d.rect(start, y + 7, fill, 1.5, color(0x384a89, 255), hud)
	end
end

function M.on_frame()
	if omni.mode() ~= "gameplay" or not omni.draw or api.setting("xp_display") == false then
		last, fade = nil, 0
		return
	end
	local wp, lvl, xp = held()
	if not wp then
		last, fade = nil, 0
		return
	end
	local frac, goal = levels.progress(wp, xp, lvl, game.challenge())
	if last ~= wp.slot then fade = 0 end
	if last ~= wp.slot or last_level ~= lvl or frac < progress then
		progress = frac
	else
		progress += (frac - progress) * 0.28
	end
	last, last_level = wp.slot, lvl
	fade = math.min(1, fade + 0.16)
	local d = omni.draw
	if W.rac1 then
		local y = string.lower(omni.version or "pal") == "pal" and 42 or 50
		local width = wp.has_max and (wp.f.max_ammo or 0) >= 100 and 114 or 89
		rac1_counter(d, 26.5, y, width, lvl)
		return
	end
	-- R2 tucks the tab against the lower lip of the ammo frame.
	local x, y, width = 16, 57, 72
	local rim = color(0x659fc2, 222)
	local glass = color(0x092a40, 214)
	-- Same clipped corners and inset blue rail as the ammo counter.
	d.rect(x, y, width - 3, 1, rim, hud)
	local function strip(row, height)
		local left = math.max(0, row - 8)
		local right = math.max(0, 3 - row, row - 6)
		d.rect(x + left, y + row, 1.5, height, rim, hud)
		d.rect(x + left + 1.5, y + row, width - left - right - 3, height, glass, hud)
		d.rect(x + width - right - 1.5, y + row, 1.5, height, rim, hud)
	end
	strip(1, 1)
	strip(2, 1)
	strip(3, 4)
	for row = 7, 11 do strip(row, 1) end
	d.rect(x + 4, y + 12, width - 10, 1, rim, hud)
	d.text(x + 12, y + 1, "LV " .. lvl, { size = 0.66, align = "center",
		color = color(0xc8e7f6, 250), shadow = color(0x031522, 200), layer = "hud" })
	local start, span = x + 23, width - 30
	d.rect(start - 1, y + 3, span + 2, 7, rim, hud)
	d.bar(start, y + 4, span, 5, progress, color(goal and 0x9edbfa or 0xffc653, 255), color(0x041e2e, 245), hud)
end

return M
