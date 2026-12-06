--!nonstrict
-- Arsenal Mastery 2016: which game runs the mod (build 83: one source for R&C1 and R&C2).
-- id = "rac1" | "rac2". The binding has no omni.game: the game is told by hook / field ids only one game's binding has
-- (R&C2: rac2.omni.enemy.kill, rac2.omni.ui.menu_sound, rac2.level; R&C1: rac1.omni.damage.resolve, rac1.player.take_damage,
-- the unprefixed omni.weapon.<w> fields). Unknown = "rac2" (the mod's first game; its path stays exactly as it was).
-- mod(n): the module to require for a shared name (game / stats / powers / sound): the r1_* twin on R&C1, else n itself.
local M = {}

local R1 = { game = "r1_game", stats = "r1_stats", powers = "r1_powers", sound = "r1_sound" }

local function has(n)
	if type(omni) ~= "table" or type(omni.has) ~= "function" then return false end
	local ok, v = pcall(omni.has, n)
	return ok and v == true
end

local function detect()
	if type(omni) ~= "table" then return "rac2" end
	if has("rac2.omni.enemy.kill") or has("rac2.omni.ui.menu_sound") or has("rac2.level") or has("rac2.weapon.slot") then
		return "rac2"
	end
	if has("rac1.omni.damage.resolve") or has("rac1.player.take_damage") then return "rac1" end
	local ok, w = pcall(function() return omni.fields.omni.weapon.blaster.have end)
	if ok and type(w) == "number" then return "rac1" end
	return "rac2"
end

M.id = detect()
M.rac1 = M.id == "rac1"

function M.mod(n)
	if M.rac1 then return R1[n] or n end
	return n
end

-- The prefix of the host-computed fields (rac1.pc.* / rac2.pc.*).
M.pc = M.id .. ".pc"

-- omni.fields[<game>].pc[name] as a number, or nil.
function M.pc_field(name)
	local ok, v = pcall(function() return omni.fields[M.id].pc[name] end)
	if ok and type(v) == "number" and v == v then return v end
	return nil
end

return M
