--!nonstrict
-- Arsenal Mastery 2016: the upgrade grid of each weapon (DESIGN 2). Pure functions, no game access.
-- Build 80 (ledger R29): every weapon has its OWN shape (M.SHAPES), no longer the same radius-3 disc.
-- Axial coordinates (q, r), pointy-top, START at (0, 0); M.SHAPES rows are "odd-r offset" pictures: row 2, 4, 6 (1-based) sit half
-- a cell to the right. Characters: S = START (owned, free), # = a first-game cell, o = a Challenge Mode cell (Omega),
-- A / B / C = the "?" cells (new weapon behaviour) at branch ends, . = no cell.
-- Gates (the weapon level a cell needs) follow the path distance from START: the # cells split into gates 1..5 in distance order
-- (a fifth each), the o cells into gates 6..9; "?" A from level 3, B from level 5, C from level 10, never before all their normal
-- neighbours can be bought. b80\g\shapes.py mirrors these rules, checks every shape and draws them (b80\g\shapes.png).
local M = {}

M.VERSION = 2 -- grid layout version kept in the store (build 79 = 1: the radius-3 disc)

local DIRS = { { 1, 0 }, { 1, -1 }, { 0, -1 }, { -1, 0 }, { -1, 1 }, { 0, 1 } }

M.KINDS = { "DAM", "AMM", "RAT", "VEL", "ARE", "DUR", "GIZ", "XPB" }

-- Per-cell bonus of each kind (DESIGN 2.3; VEL stands in for DESIGN's RNG: shot speed, item +0x50).
M.BONUS = { DAM = 0.04, AMM = 0.08, RAT = 0.05, VEL = 0.06, ARE = 0.06, DUR = 0.08, GIZ = 0.06, XPB = 0.06 }

M.NAMES = { DAM = "Damage", AMM = "Ammo", RAT = "Rate of fire", VEL = "Shot speed", ARE = "Blast damage", DUR = "Duration",
	GIZ = "Shard bonus", XPB = "XP bonus", START = "Weapon", Q = "?" }
M.SHORT = { DAM = "DMG", AMM = "AMO", RAT = "ROF", VEL = "SPD", ARE = "BLS", DUR = "DUR", GIZ = "GIZ", XPB = "XP", START = "", Q = "?" }

-- Shares of the normal cells by archetype (build 79's counts of 33 cells): DAM AMM RAT RNG(VEL) ARE DUR GIZ XPB.
local MIX = {
	rapid = { 10, 6, 6, 3, 0, 0, 4, 4 },
	bomb = { 9, 6, 2, 2, 8, 0, 3, 3 },
	stream = { 8, 5, 2, 6, 4, 4, 2, 2 },
	helper = { 8, 6, 0, 0, 2, 10, 4, 3 },
	special = { 9, 8, 3, 3, 3, 2, 3, 2 },
}

-- Price by gate (normal cells), Omega cells and the three "?" cells.
M.PRICE = { [1] = 10, [2] = 15, [3] = 20, [4] = 28, [5] = 35, omega = 60, a = 100, b = 150, c = 250 }
M.Q_GATE = { a = 3, b = 5, c = 10 }

-- Cell limits the self-check holds every shape to.
M.FIRST_MIN, M.FIRST_MAX = 30, 40 -- START + # + A + B
M.CHAL_MIN, M.CHAL_MAX = 5, 9 -- o + C

-- The shapes, one per weapon name of data.luau (ORIGINAL layouts in the spirit of 2016's paths; picture in b80\g\shapes.png).
M.SHAPES = {
	-- Lancer: a rifle, stock at the left, two rails along the barrel, a scope on top, an under-grip
	lancer = {
		"....###....",
		"...#..#..o.",
		"#########oC",
		"#S#######o.",
		"###.#####o.",
		"#.#...##...",
		"A.##....B..",
	},
	-- Gravity Bomb: a mushroom cloud, a short stem to a wide cap, the cap's rim in Challenge Mode
	gravity_bomb = {
		".oo###oo.C",
		".#######o.",
		"##########",
		"#.#####.#.",
		"#..###...B",
		"..##A.....",
		"....S.....",
	},
	-- Pulse Rifle: a long sniper barrel with a scope bridge
	pulse_rifle = {
		"...#####B..",
		"...#...#.o.",
		"##########o",
		"#S########.",
		"#.A.##.oooC",
		"...#.......",
	},
	-- Chopper: a three-bladed throwing star, each blade hooks clockwise
	chopper = {
		"....##oC..",
		"...###....",
		".#####..#B",
		"####S####.",
		".o##.##.##",
		"o.A..###.#",
		"......###o",
	},
	-- Shield Charger: a barrier, an outer and an inner arc over the charger, a grip below
	shield_charger = {
		"..o#####o.",
		".##.##.##.",
		".##.###.##",
		"##.#A.#.##",
		".#..#S#..#",
		"#..o##o..B",
		"....oooC..",
	},
	-- Blitz Gun: a shotgun spread, three rays fan out from the stock, pellets beyond the muzzle
	blitz_gun = {
		"...######..",
		"..#.....#o.",
		".A#...B..#o",
		"#S#######oC",
		"..#...#..#o",
		"..#.....#o.",
		"...######..",
	},
	-- Miniturret Glove: a tripod turret, head, barrel to the right, three legs
	miniturret_glove = {
		"..####....",
		"..######oC",
		"..##S###oo",
		".A####....",
		"...###....",
		"o.##.#....",
		"o##.#.##B.",
	},
	-- Sheepinator: a sheep, fleece with bumps, head at the left, four legs, hooves in Challenge Mode
	sheepinator = {
		"....#.A.#.",
		"##.#####.B",
		"######S###",
		"#.########",
		"...#.#.#.#",
		"..#.#.#.#.",
		"..o.o.o.oC",
	},
	-- Synthenoid: a swarm, the hub and four drone rings joined by short bridges
	synthenoid = {
		".##......##",
		"#.#.A...#.B",
		".##..##..##",
		"..###S###..",
		".##..##..oo",
		"#.#.....o.C",
		".##......oo",
	},
	-- RYNO II: a rocket rack, four tubes on a back plate, the rockets' tips in Challenge Mode
	ryno_ii = {
		".#######oo",
		".#........",
		".A######oo",
		"S#........",
		"..######oC",
		".#........",
		".#######B.",
	},
	-- Seeker Gun: a homing trail winding back and forth, a lock-on knot at the far turn
	seeker_gun = {
		"..B######..",
		"........#..",
		"..#######o.",
		".#......oo.",
		"..#######oo",
		".......#.C.",
		"AS######...",
	},
	-- Lava Gun: a 2-thick lava wave with a drip falling from the crest
	lava_gun = {
		"..####.....",
		".#####.....",
		".##.o##...o",
		"S#..o##..o.",
		".A..o.##.##",
		"....C.####.",
		"......####B",
	},
	-- Bouncer: one big arch over the floor, then shrinking hops in Challenge Mode
	bouncer = {
		"....B......",
		"..###......",
		"..####.....",
		".##.##.....",
		"A##..##.o..",
		"##...###oo.",
		"S########oC",
	},
	-- Plasma Coil: a sparse spiral winding out from the centre, a spark inside
	plasma_coil = {
		".########.C",
		"#..B...#.o.",
		".#.....#..o",
		"#.A#S##..o.",
		".#........o",
		"#........#.",
		".#########.",
	},
	-- Hoverbomb Gun: a flat saucer, dome and antenna, a wide rim, tractor beams below
	hoverbomb_gun = {
		".....B....",
		"...####...",
		"..#######.",
		"##########",
		".####S####",
		".o..A.o.o.",
		".o....C..o",
	},
	-- Minirocket Tube: a rocket, nose to the right, fins at the back, the exhaust in Challenge Mode
	minirocket_tube = {
		"..A#......",
		"C.##......",
		"oo#######.",
		"o#S######B",
		"oo#######.",
		"..##......",
		"..##......",
	},
	-- Clank Zapper: a lightning bolt, two slanted strokes and a jog, a forked spark in Challenge Mode
	clank_zapper = {
		"....###SA.",
		"...#####..",
		"...####...",
		"######oo..",
		".####...o.",
		"####....o.",
		"B##......C",
	},
	-- Bomb Glove: a hollow bomb shell with a burning fuse, sparks at its end
	bomb_glove = {
		"...######oC",
		"..######oo.",
		"..##...##o.",
		"B##....##..",
		"..##...##..",
		".A######...",
		"...#S###...",
	},
	-- Visibomb Gun: a duplex crosshair, a small ring, thin inner lines, thick posts outside
	visibomb_gun = {
		"....##....",
		"...###..o.",
		"##.##A#.#o",
		"####S###oC",
		"##.#.##.#o",
		"...###..o.",
		".....B....",
	},
	-- Decoy Glove: two chevrons facing each other across a bridge
	decoy_glove = {
		"B#.......oo",
		"##......#o.",
		".###.A.###.",
		".###S####..",
		".###...###.",
		"##......#o.",
		"##.......oC",
	},
	-- Tesla Claw: a palm with three curved fingers
	tesla_claw = {
		"#####ooo.",
		"###....C.",
		"##A......",
		"#S######.",
		"###.....B",
		"###..o...",
		"#####o...",
	},
	-- Walloper: a fist on a forearm, the thumb on top, the knuckles' front in Challenge Mode
	walloper = {
		".......B..",
		".A....###o",
		".####.###o",
		"S#######oC",
		".####.###o",
		"......###o",
		".......##.",
	},
	-- Zodiac: a spinning six-armed star, every arm thick on its clockwise side
	zodiac = {
		"...B#.#...",
		"...#.##...",
		".##.##A#o.",
		"####S###oC",
		".##.##.##o",
		"..##.#....",
		"...#.#o...",
	},
	-- Spiderbot Glove: a spider bot, body and head, six bent legs, its feet in Challenge Mode
	spiderbot_glove = {
		".o##A.##o.",
		"...###....",
		".##.##.##.",
		"#.##S##.#B",
		"....##....",
		"..#####...",
		".o#..C.#o.",
	},
}

-- Fallback for a weapon without a shape: build 79's disc of radius 3 as a picture.
M.DEFAULT_SHAPE = {
	"...#A##..",
	"..######.",
	"..#######",
	".###S###o",
	"..######B",
	"..o####o.",
	"...o#oC..",
}

function M.ring_of(q, r) return math.max(math.abs(q), math.abs(r), math.abs(q + r)) end

-- What the weapon's code can take (DESIGN 2.3: a kind without proof is built as another kind so no cell is dead).
local function convert(kind, wp)
	local any_ammo, any_dmg, any_area = false, false, false
	for _, id in ipairs(wp.chain) do
		local r = wp.rec[id]
		if r ~= nil then
			if r[5] > 0 then any_ammo = true end
			if r[3] > 0 or r[4] > 0 then any_dmg = true end
			if r[4] > 0 then any_area = true end
		end
	end
	if kind == "RAT" and not wp.rate then kind = "DAM" end
	if kind == "VEL" and not wp.speed then kind = "DAM" end
	if kind == "ARE" and not any_area then kind = "DAM" end
	if kind == "DUR" then kind = "AMM" end -- helper lifetimes are not proven yet
	if kind == "AMM" and not any_ammo then kind = "DAM" end
	if kind == "DAM" and not any_dmg then kind = "GIZ" end
	return kind
end

-- The archetype's shares scaled to n cells (largest remainder; ties to the earlier kind).
local function mix_counts(arch, n)
	local mix = MIX[arch] or MIX.special
	local sum = 0
	for _, v in ipairs(mix) do sum += v end
	local out, rem, used = {}, {}, 0
	for i, v in ipairs(mix) do
		local x = v * n / sum
		out[i] = math.floor(x)
		rem[i] = x - out[i]
		used += out[i]
	end
	while used < n do
		local best, bv = 1, -1
		for i = 1, #mix do
			if rem[i] > bv + 1e-9 then best, bv = i, rem[i] end
		end
		out[best] += 1
		rem[best] = -1
		used += 1
	end
	return out
end

-- The kind order: cells nearest START first; START's neighbours only DAM / AMM / RAT; at each place the kind with the most left
-- (by share) wins.
local function kind_sequence(arch, n_ring1, n_total)
	local left = mix_counts(arch, n_total)
	local total = {}
	for i, v in ipairs(left) do total[i] = math.max(v, 1) end
	local seq = {}
	for pos = 1, n_total do
		local best, bv = nil, -1
		for i = 1, #M.KINDS do
			local ok = left[i] > 0 and (pos > n_ring1 or i <= 3)
			if ok then
				local v = left[i] / total[i]
				if v > bv + 1e-9 then best, bv = i, v end
			end
		end
		if best == nil then
			for i = 1, #M.KINDS do if left[i] > 0 then best = i break end end
		end
		if best == nil then best = 1 else left[best] -= 1 end
		table.insert(seq, M.KINDS[best])
	end
	return seq
end

-- The picture -> raw cells { { q, r, ch } } with START at (0, 0); nil, fault when the picture is broken.
local function parse(rows)
	local raw, sq, sr = {}, nil, nil
	for i, row in ipairs(rows) do
		local r = i - 1
		for c = 1, #row do
			local ch = string.sub(row, c, c)
			if ch ~= "." and ch ~= " " then
				local q = (c - 1) - (r - (r % 2)) // 2
				table.insert(raw, { q, r, ch })
				if ch == "S" then
					if sq ~= nil then return nil, "two START cells" end
					sq, sr = q, r
				end
			end
		end
	end
	if sq == nil then return nil, "no START cell" end
	for _, t in ipairs(raw) do
		t[1] -= sq
		t[2] -= sr
	end
	return raw, nil
end

-- Path distance from START over the cells whose character is in `through` (others: nil).
local function distances(raw, at, through)
	local dist = {}
	local queue, head = { 1 }, 1
	dist[1] = 0
	while head <= #queue do
		local k = queue[head]
		head += 1
		local t = raw[k]
		for _, d in ipairs(DIRS) do
			local j = at[(t[1] + d[1]) .. "," .. (t[2] + d[2])]
			if j ~= nil and dist[j] == nil and through[raw[j][3]] then
				dist[j] = dist[k] + 1
				table.insert(queue, j)
			end
		end
	end
	return dist
end

local FIRST = { S = true, ["#"] = true }
local ALL = { S = true, ["#"] = true, o = true }
local QSLOT = { A = "a", B = "b", C = "c" }

-- The grid of one weapon: { cells = {...}, at = { ["q,r"] = index }, shape = name, fault = nil | text, box = { x0, x1, r0, r1 } }.
-- Cell fields: i, q, r, ring (hex distance from START), dist (path distance), kind, gate, price, omega, qslot ("?" only), nb.
-- Cell 1 is START; the others follow in (gate, path distance, picture order) order.
function M.build(wp)
	local name = wp.name
	local rows = wp.rows or M.SHAPES[name] -- [b83] R&C1 weapons carry their own picture (r1_data.luau)
	if rows == nil then rows, name = M.DEFAULT_SHAPE, "default" end
	local raw, fault = parse(rows)
	if raw == nil then
		raw, fault = parse(M.DEFAULT_SHAPE)
		fault = "shape " .. name .. ": " .. tostring(fault)
		name = "default"
	end
	-- START first
	for k, t in ipairs(raw) do
		if t[3] == "S" then
			table.remove(raw, k)
			table.insert(raw, 1, t)
			break
		end
	end
	local at = {}
	for k, t in ipairs(raw) do at[t[1] .. "," .. t[2]] = k end
	local d_first = distances(raw, at, FIRST)
	local d_all = distances(raw, at, ALL)
	-- gates of the normal cells: # by distance over # cells, o by distance over all cells
	local firsts, chals = {}, {}
	for k, t in ipairs(raw) do
		if t[3] == "#" then
			table.insert(firsts, k)
		elseif t[3] == "o" then
			table.insert(chals, k)
		elseif t[3] ~= "S" and QSLOT[t[3]] == nil then
			fault = fault or ("unknown character " .. t[3])
		end
	end
	local function by_dist(dist)
		return function(a, b)
			local da, db = dist[a] or 1000, dist[b] or 1000
			if da ~= db then return da < db end
			return a < b
		end
	end
	table.sort(firsts, by_dist(d_first))
	table.sort(chals, by_dist(d_all))
	local gate, dist = {}, {}
	gate[1], dist[1] = 0, 0
	for n, k in ipairs(firsts) do
		gate[k] = 1 + (5 * (n - 1)) // #firsts
		dist[k] = d_first[k] or 1000
	end
	for n, k in ipairs(chals) do
		gate[k] = 6 + (4 * (n - 1)) // #chals
		dist[k] = d_all[k] or 1000
	end
	-- "?" cells: their own gate, never before the highest gate of a normal neighbour
	for k, t in ipairs(raw) do
		local qs = QSLOT[t[3]]
		if qs ~= nil then
			local g, dmin = M.Q_GATE[qs], 1000
			for _, d in ipairs(DIRS) do
				local j = at[(t[1] + d[1]) .. "," .. (t[2] + d[2])]
				if j ~= nil and QSLOT[raw[j][3]] == nil then
					g = math.max(g, gate[j] or 0)
					dmin = math.min(dmin, dist[j] or d_all[j] or 1000)
				end
			end
			gate[k], dist[k] = g, dmin + 1
		end
	end
	-- cell order: START, then (gate, distance, picture order)
	local order = {}
	for k = 2, #raw do table.insert(order, k) end
	table.sort(order, function(a, b)
		if gate[a] ~= gate[b] then return gate[a] < gate[b] end
		if dist[a] ~= dist[b] then return dist[a] < dist[b] end
		return a < b
	end)
	table.insert(order, 1, 1)
	local cells, cat = {}, {}
	local normal = {}
	local n_ring1 = 0
	local x0, x1, r0, r1 = 0, 0, 0, 0
	for _, k in ipairs(order) do
		local t = raw[k]
		local ch = t[3]
		local c = { q = t[1], r = t[2], gate = gate[k], dist = dist[k] }
		c.ring = M.ring_of(c.q, c.r)
		if ch == "S" then
			c.kind, c.price = "START", 0
		elseif QSLOT[ch] ~= nil then
			c.kind, c.qslot, c.price = "Q", QSLOT[ch], M.PRICE[QSLOT[ch]]
		else
			c.omega = ch == "o"
			c.price = c.omega and M.PRICE.omega or M.PRICE[c.gate]
			table.insert(normal, c)
			if c.dist == 1 then n_ring1 += 1 end
		end
		table.insert(cells, c)
		c.i = #cells
		cat[c.q .. "," .. c.r] = c.i
		local x = c.q + c.r / 2
		x0, x1 = math.min(x0, x), math.max(x1, x)
		r0, r1 = math.min(r0, c.r), math.max(r1, c.r)
	end
	local seq = kind_sequence(wp.arch, n_ring1, #normal)
	for n, c in ipairs(normal) do c.kind = convert(seq[n], wp) end
	for _, c in ipairs(cells) do
		c.nb = {}
		for _, d in ipairs(DIRS) do
			local j = cat[(c.q + d[1]) .. "," .. (c.r + d[2])]
			if j ~= nil then table.insert(c.nb, j) end
		end
	end
	return { cells = cells, at = cat, shape = name, fault = fault, box = { x0, x1, r0, r1 } }
end

-- owned: { [cell index] = true }. Is the cell buyable by the rules (level, neighbours, power ready)? Shards are checked apart.
-- Returns ok, reason ("owned", "level N", "neighbour", "all neighbours", "soon").
function M.buyable(g, owned, i, level, ready)
	local c = g.cells[i]
	if c.kind == "START" or owned[i] then return false, "owned" end
	if level < c.gate then return false, "level " .. c.gate end
	if c.kind == "Q" then
		if not ready then return false, "soon" end
		-- A "?" needs every NORMAL neighbour owned; a neighbouring "?" does not count (two adjacent "?" cells would
		-- otherwise wait for each other forever), but at least one normal neighbour must be there.
		local normal = 0
		for _, j in ipairs(c.nb) do
			local k = g.cells[j].kind
			if k ~= "Q" then
				normal += 1
				if not owned[j] and k ~= "START" then return false, "all neighbours" end
			end
		end
		if normal == 0 then return false, "all neighbours" end
		return true, nil
	end
	for _, j in ipairs(c.nb) do
		local n = g.cells[j]
		if n.kind == "START" or (owned[j] and n.kind ~= "Q") then return true, nil end
	end
	return false, "neighbour"
end

-- Number of owned cells of a kind.
function M.count(g, owned, kind)
	local n = 0
	for i, c in ipairs(g.cells) do
		if owned[i] and c.kind == kind then n += 1 end
	end
	return n
end

-- Completion: owned / buyable cells whose gate <= cap (unready "?" excluded).
function M.completion(g, owned, cap, ready_of)
	local have, all = 0, 0
	for i, c in ipairs(g.cells) do
		if c.kind ~= "START" and c.gate <= cap and (c.kind ~= "Q" or ready_of(c.qslot)) then
			all += 1
			if owned[i] then have += 1 end
		end
	end
	return have, all
end

-- Owned set <-> string ("1" / "0" per cell; the START cell is always "1").
function M.encode(g, owned)
	local t = {}
	for i = 1, #g.cells do t[i] = owned[i] and "1" or "0" end
	return table.concat(t)
end

function M.decode(g, s)
	local owned = {}
	if type(s) == "string" then
		for i = 1, math.min(#s, #g.cells) do
			if string.sub(s, i, i) == "1" then owned[i] = true end
		end
	end
	owned[1] = true
	return owned
end

-- Self-check of the rules (run once at load; returns nil or the first fault). No deadlock: at every level 1..10 each normal cell
-- of that level is reachable from START through cells of that level, and each "?" of that level can be bought once they are.
function M.check(wp)
	local g = M.build(wp)
	if g.fault ~= nil then return g.fault end
	local first, chal, nq = 0, 0, { a = 0, b = 0, c = 0 }
	for _, c in ipairs(g.cells) do
		if c.gate <= 5 then first += 1 else chal += 1 end
		if c.kind == "Q" then nq[c.qslot] += 1 end
		if c.kind ~= "START" and #c.nb < 1 then return "cell " .. c.i .. " has no neighbour" end
	end
	if nq.a ~= 1 or nq.b ~= 1 or nq.c ~= 1 then return "? cells a " .. nq.a .. " b " .. nq.b .. " c " .. nq.c end
	if first < M.FIRST_MIN or first > M.FIRST_MAX then return "first-game cells " .. first end
	if chal < M.CHAL_MIN or chal > M.CHAL_MAX then return "Challenge cells " .. chal end
	local owned = { [1] = true }
	for level = 1, 10 do
		local grew = true
		while grew do
			grew = false
			for i, c in ipairs(g.cells) do
				if c.kind ~= "Q" and not owned[i] and M.buyable(g, owned, i, level, true) then
					owned[i] = true
					grew = true
				end
			end
		end
		for i, c in ipairs(g.cells) do
			if c.gate <= level and c.kind ~= "Q" and not owned[i] then return "cell " .. i .. " unreachable at level " .. level end
			if c.gate == level and c.kind == "Q" and not M.buyable(g, owned, i, level, true) then
				return "? cell " .. i .. " not buyable at level " .. level
			end
		end
	end
	for _, c in ipairs(g.cells) do
		if c.kind == "Q" and c.qslot ~= "c" and c.gate > 5 then return "? " .. c.qslot .. " only in Challenge Mode" end
	end
	local s = M.encode(g, owned)
	local back = M.decode(g, s)
	for i = 1, #g.cells do if (back[i] == true) ~= (owned[i] == true) then return "encode" end end
	return nil
end

return M
