--!nonstrict
-- Arsenal Mastery 2016: the weapon levels L1..L10 (DESIGN 1). Pure functions of the weapon's XP word, form and Challenge Mode, plus
-- the two threshold words the mod moves so retail's own evolve (L5) and Mega -> Ultra (L10) happen at the mod's levels.
-- L1..L5 in the first game, L5 = retail's evolve; L6..L10 in Challenge Mode (L6 also needs the Mega form for Mega weapons).
local M = {}

local cache = {}

local function r100(v) return math.floor(v / 100 + 0.5) * 100 end

-- XP needed for L1..L10 (index = level; [1] = 0).
function M.thresholds(wp)
	local c = cache[wp.slot]
	if c ~= nil then return c end
	local l5 = math.clamp(wp.t or 20000, 6000, 60000)
	local m = wp.m or 0
	if m <= 0 then m = 160000 end
	if m < 2 * l5 then m = 2 * l5 end
	c = { 0, r100(0.12 * l5), r100(0.30 * l5), r100(0.60 * l5), l5,
		r100(l5 + 0.15 * (m - l5)), r100(l5 + 0.35 * (m - l5)), r100(l5 + 0.60 * (m - l5)), r100(l5 + 0.80 * (m - l5)), m }
	cache[wp.slot] = c
	return c
end

-- The weapon has its Mega form (or has none to buy).
function M.mega_owned(wp, fi)
	if wp.kind == "evo" then return (fi or 0) >= 2 end
	if wp.kind == "two" then return (fi or 0) >= 1 end
	return true
end

-- The highest level the weapon can reach now (5 in the first game, 10 in Challenge Mode).
function M.cap(challenge) return challenge and 10 or 5 end

function M.level_of(wp, xp, fi, challenge)
	if xp == nil then return 1 end
	local th = M.thresholds(wp)
	local cap = M.cap(challenge)
	local l = 1
	for i = 2, cap do
		if xp >= th[i] then l = i else break end
	end
	if l >= 6 and not M.mega_owned(wp, fi) then l = 5 end
	return l
end

-- Progress inside the level (0..1) and the XP of the next level (nil at the cap).
function M.progress(wp, xp, l, challenge)
	local th = M.thresholds(wp)
	if l >= M.cap(challenge) or th[l + 1] == nil then return 1, nil end
	local a, b = th[l], th[l + 1]
	if b <= a then return 1, b end
	return math.clamp(((xp or 0) - a) / (b - a), 0, 1), b
end

-- Does the weapon change form at L5 (evolve)?
local function evolves(wp) return wp.kind == "evo" or wp.kind == "evo2" end

-- Damage factor from the level alone (DESIGN 1): base form L1..L4 1 + 0.08 (L-1); the evolved form L5..L10 1 + 0.07 (L-5) over
-- retail's evolved damage. Weapons without an evolve keep growing: 1 + 0.06 (L-1).
function M.level_mult(wp, l, fi)
	if not evolves(wp) then return 1 + 0.06 * (l - 1) end
	if (fi or 0) == 0 then return 1 + 0.08 * (math.min(l, 4) - 1) end
	return 1 + 0.07 * math.max(0, l - 5)
end

-- The threshold words (item +0x6c, units of 32 XP) the mod wants now: { [item id] = value } for the chain's records.
-- Base record = L5 (retail evolves there); the Mega record = L10 (retail turns it Ultra there).
function M.threshold_words(wp)
	local th = M.thresholds(wp)
	local w = {}
	if evolves(wp) and wp.chain[1] ~= nil then w[wp.chain[1]] = th[5] // 32 end
	if wp.kind == "evo" and wp.chain[3] ~= nil then w[wp.chain[3]] = th[10] // 32 end
	return w
end

return M
