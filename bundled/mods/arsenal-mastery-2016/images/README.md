# Arsenal Mastery 2016 images (build 82: crisp, procedural)
RGBA PNG, straight alpha. Everything is drawn procedurally in Python (numpy + PIL; analytic anti-aliased signed-distance shapes, 4x supersampled glyphs and pictograms); no painted art any more (the b79 Codex paintings are in b82\art\old_images). Generator scripts: b82\art\gen_small.py, gen_big.py, gen_shard.py, lib.py; the frame, side panel, header, badge and plates are redrawn by b82\art\prem.py (package A2: bevelled brushed steel / gold with specular, circuit etching, glows from blurred layers under crisp line work; A's first versions in b82\art\a1_images). The "?" uses the bundled Barlow SemiBold (SIL Open Font License 1.1).
Hex plates are POINTY-TOP, hexagon height ~92% of the image (draw plate at 2R*0.96 square on screen). Colour is baked in.
| file | size | use |
|---|---|---|
| plate_locked / available / bought / mystery_locked / mystery_ready / mystery_bought .png | 384x384 | cell by state: bevelled metal rim (steel, gold for bought), circuit etching in the outer ring, state neon + inner glow; dark steel / dark teal + cyan / gold / grey "?" / dark violet + magenta "?" / gold + violet "?"; centre kept calm for the emblem |
| cursor_ring.png | 384x384 | hex selection ring, transparent centre, drawn at ~1.16x the plate |
| em_dam amm rat rng are dur giz xpb .png | 256x256 | stat emblems (bold white pictograms with dark outline, readable at 48 px); em_giz = Raritanium Shard bonus (crystals + "+") |
| coin.png | 192x192 | currency icon: blue Raritanium Shard cluster |
| badge.png | 256x256 | level badge hex: steel rim with gold caps at the vertices and side middles, cyan inner neon, dark recess for the number |
| header_bar.png | 2048x208 | title bar: chrome top rail, dark glass, cyan underline glow, chrome end caps + chevrons, gold accent right of the badge (fallback; l + m + r are crops of the same master) |
| header_l / header_m / header_r .png | 352 / 1408 / 288 x 208 | 3-slice header (m is uniform horizontally, every row constant to 0.5 levels: stretch freely) |
| side_panel.png | 1200x1786 | info panel frame: thin steel band with proud corner blocks (cyan slots), cyan neon edge, gold top tab, side light slots, glass alpha 215 with faint corner circuits; drawn pre-compensated for R&C2's 1.449x horizontal stretch at 16:9 so the borders look even |
| backdrop.png | 2560x1440 | full-window frame: brushed steel band with stepped sides, gold corner brackets and step lines, cyan light bars and edge glow, notched steel plates at top / bottom centre; honeycomb interior alpha 237 |
Total full-size pixels ~31.8 MiB (cap 48; engine CAP_BYTES must be raised to >= 64 MiB).
