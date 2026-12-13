--!nonstrict
-- One XP track. Changing the reward never touches XP, forms, Shards or purchases.
local M = {}
M.wrench = { slot = 8, name = "wrench", kind = "none", t = 10000, m = 65000 }
local nodes = true

function M.grid() return nodes end
function M.set(value)
	nodes = value ~= "rac3"
end
function M.setup(api)
	M.set(api.setting("progression"))
end
function M.on_event(name, key, value)
	if name == "setting" and key == "progression" then
		M.set(value or omni.setting("progression"))
	end
end

-- A constant step over the current retail form, including every Challenge level.
function M.damage(lvl)
	if nodes then return 1 end
	return 1 + 0.15 * (math.clamp(lvl, 1, 10) - 1)
end

return M
