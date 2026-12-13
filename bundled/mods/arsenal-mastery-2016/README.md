# Arsenal Mastery 0.8.1

One mod for R&C1 and R&C2. Choose **Options > Mods > Arsenal Mastery (Unified) > Progression** while playing.

- **R&C3** adds 15% of the current form's base damage for each level above 1. Purchased cells go dormant. Shards still accrue.
- **2016** unlocks more cells as you level up. Spend Shards to choose your bonuses. The previous grid and purchases return whenever you switch back.
- Both use the same weapon XP, weapon levels and Challenge caps. **Weapon XP bar** shows the level and progress under ammo during gameplay.
- Enemy multipliers leave Skid's mission sharks and nests untouched on Aridia. Re-enter the level from a save before the encounter if your previous session already spawned duplicates.

## Updating

Keep the folder name `arsenal-mastery-2016` for save compatibility. Enable only this folder. Leave `arsenal-mastery` disabled.

R&C1 needs B153 or a compatible game build with embedded Mastery fields for automatic import. See INSTALL.md. Load each existing save normally. The first unified save keeps the larger XP value for each weapon from the two old versions. A new playthrough still starts fresh. Original save entries remain intact. R&C2 keeps using the game's own weapon XP. The unified curve caps the first playthrough at level 5 and Challenge Mode at level 10. Legacy perks and levels above this range do not transfer. The R&C1 wrench earns XP and receives the automatic damage bonuses in R&C3 style. It has no grid.

## 2016 progression in R&C2

- **Weapon levels.** Every weapon levels up from the XP it already earns in the game: levels 1 to 5 in the first playthrough
  (level 5 is where the weapon evolves), levels 6 to 10 in Challenge Mode (for most weapons level 6 needs the Mega form from
  the vendor).
- **A grid per weapon, each with its own shape.** Every weapon has its own upgrade path of 30 to 40 hexagon cells (branches,
  rings, long trails: no two weapons alike), plus a few more cells for Challenge Mode. Cells next to ones you own can be bought:
  - Damage, Ammo (bigger maximum ammo), Rate of fire, Shot speed, Blast damage
  - Shard bonus (enemies killed with this weapon drop more Raritanium Shards) and XP bonus (the weapon gains more XP)
  - three "?" cells per weapon that give the weapon a new behaviour. A "?" cell can only be bought once all the cells around it are yours.
  - Cells further along the path need higher weapon levels; the Challenge Mode cells need levels 6 to 10.
- **Raritanium Shards.** Cells are paid with Raritanium Shards, the mod's own currency (your bolts are not touched). See below.

## Raritanium Shards

As in Ratchet & Clank (2016), Shards drop from enemies, not from levelling:

- Every enemy that gives a reward when it dies drops at least one Shard (setting "Shards per enemy (at least)", default 1).
  Bigger, tougher enemies drop more: an enemy is worth what the game itself values it at (its kill XP / 120, on Ratchet &
  Clank 1 its health), rounded at random, so a big one drops a handful. Things the game gives no reward for (crates, sheep
  made by the game itself, scripted deaths) drop nothing.
- With "Shards per enemy (at least)" at 0 the drops work as in 0.5: a random chance per enemy (small enemies often drop
  none, a big one a handful of 1 + full health / 4, up to 12, almost every time).
- Kills made by the "?" powers (burning, chain hits, exploding kills, ...) and sheep made by the Sheepinator count too.
- Shard bonus cells on a weapon raise the drops of the enemies that weapon kills (+6 % each).
- When Shards drop, a small "+2" with the shard icon rises over the enemy, and the counter at the top right shows your Shards
  for a moment (setting "Shard counter").
- Weapon XP no longer turns into Shards: it only raises the weapon's level (which unlocks cells further along the grid).
- **Starting Shards:** the first time the mod sees a save (or you switch it on in a game you already played), that save gets
  starting Shards once: one per 120 XP its weapons already have. After that only drops and some "?" powers give Shards.

## Opening the grid

On the pause menu's Weapons page, pick a weapon and press the **Upgrade** button next to Equip (click it, press **U** on the
keyboard or **R3** on a controller): the grid opens for the weapon you picked, not only the one in your hand. At a weapon vendor
press **U** or **R3** too.

- Keyboard: arrow keys or WASD move, Enter or Space buys, Q / E (or Page Up / Page Down) switch the weapon, Escape, Backspace or
  U close.
- Controller: d-pad or left stick move, Cross buys, L1 / R1 switch the weapon, Circle or Triangle closes.
- Mouse: move the cursor, left click buys, the wheel or a click on the weapon strip switches the weapon, right click closes.

The grid uses the game's own menu sounds (cursor, buy, refused, open, close). Its text and pictures keep their shape on wide
screens (16:9, 16:10, 21:9). On RAC-RS 2 build 82 or newer the text is drawn in a sharp font at your
screen's real resolution (the player option `modtext=game` brings back the game's own font), and the pictures are
drawn for screens up to 4K.

## The "?" powers

Every weapon has three "?" powers, 72 in all, and every one of them works in this version. The grid shows each power's name and
what it does. Some examples:

- Lancer: Twin Bolts, Long Shot, Bolt Storm (more bolts per shot, longer range).
- Gravity Bomb: Graviton Crush, Shockwave, Chain Reaction (enemies the bomb kills explode in a new blast).
- Sheepinator: Flock, Golden Fleece (each sheep pays 100 bolts and 1 Raritanium Shard), Stampede.
- Decoy Glove: Hologram Heal, Booby Trap (the decoy explodes when it goes), Decoy Bounty.
- Lava Gun: Burning; on the Meteor Gun also Meteor Shower and Meteor Rain.
- Bouncer, Minirocket Tube: more bomblets, second bursts, extra rockets and rocket rain.
- The other weapons: double or triple hits, hits that jump to enemies nearby, burning, finishing blows, exploding kills, bolt
  jackpots (the game's own 5x bolt drop), nanotech back and extra Shards per kill.

The powers need RAC-RS 2 build 80 or newer (the weapon hook points; build 81 for some of them). On an older build a "?" cell
shows "Needs RAC-RS 2 build 80 or newer" and cannot be bought.

## Saves

Version 0.2.0 changed every grid's shape: if you bought cells in 0.1.0, the Shards you spent come back once and the grid starts
empty (your earned Shards are kept). Version 0.4.0 renamed Gizmos to Raritanium Shards: saves keep their balance.

Raritanium Shards and bought cells are stored with your save slots: loading a save gives that save's grid back, a new game starts
empty. On RAC-RS 2 builds without save events they last until you close the game.

## More enemies (0.7.2)
Setting "Enemies": x1 (default, the game as it is), x2 or x4. With x2 / x4 every enemy that becomes active near you gets 1 / 3
copies beside it, 2.5 to 4 m away on its floor (a hovering or flying enemy's copy at the same height), one copy per tick. The
copies are made by the game itself through RAC-RS (`omni.spawn_like`, the same call on both games). They fight, can be killed and
drop Raritanium Shards. Weapon XP: on Ratchet & Clank 1 from the damage, as for any enemy; on Ratchet & Clank 2 the game gives a
copy no bolts and no XP, so the mod gives the killer weapon the XP the game gave for the same kind of enemy. RAC-RS decides which
enemies can be copied and leaves alone those whose copy could break the game: bosses, enemies tied to other objects (spawners,
waves, doors that count a group, enemies made of parts) and scripted fights; the log names the reason for each. Enemies with no
clear spot beside them are left alone too, an enemy still hidden under the floor (an arena's next wave) is copied only once
it is out, and a copy is never copied again. At most 32 (x2) / 64 (x4) copies live per level, so
the game always keeps room for bolts and shots. On a RAC-RS build or game without moby copies for mods the setting writes one line
in the log and does nothing.

## Settings (Options > Mods)

- Shard drops: how many Raritanium Shards enemies drop (x0.5 to x3; also scales the starting Shards).
- Shards per enemy (at least): 0 to 3 (default 1; 0 = the random chance of version 0.5).
- Cell prices: multiplies every cell's price (x0.5 to x2).
- Progression and Weapon XP bar apply immediately.
- Open the grid: the key (default U; G was also the game's Circle key and closed the pause menu).
- Mouse cursor speed: speed of the cursor on the grid screen.
- Shard counter: show the counter when you pick up Shards.
- Presets: Default and Fast (double Shard drops, cheaper cells).

## On Ratchet & Clank 1

The same mod detects R&C1 automatically.

- Weapon XP is the mod's own: every weapon earns it from the damage it deals (and a bonus on a kill; the Taunter, Decoy Glove and
  Morph-o-Ray earn it from the enemies they distract or morph). It is kept in your save. Levels 1-5 in the first game, 6-10 in
  New Game+ (Challenge Mode). The gold weapons keep their own retail power on top.
- Each of the 15 weapons has its own grid shape (30-40 cells, plus the New Game+ cells) and its own three "?" powers.
- There are no rate-of-fire or shot-speed cells (Ratchet & Clank 1 has no such values to change). Ammo cells exist only on the 11
  weapons that hold ammo (not the Suck Cannon, Taunter, Walloper and Morph-o-Ray); Blast cells only on the exploding weapons.
- Raritanium Shards drop from killed enemies: at least one each (setting), more from enemies with more health.
- The Upgrade button on the pause Weapons page needs the build 83 exe; the open key (U) and R3 work on any exe.

## Licence

MIT, see LICENSE.
