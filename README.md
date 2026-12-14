# RAC-RS v0.7.1 · Ratchet & Clank

[日本語](https://github.com/AsobiCodes/rac-rs-jp) · [Download v0.7.1](https://github.com/AsobiCodes/rac-rs/releases/download/v0.7.1/rac-rs-0.7.1.zip) · [Changelog](CHANGELOG.md)

An unofficial PC port of Ratchet & Clank. Bring an ISO made from your own supported PS2 disc. No game disc or extracted game content is included.

## Supported discs

| Region | Serial | Version |
| --- | --- | --- |
| PAL Europe | SCES-50916 | v1.00 |
| USA | SCUS-97199 | v1.00 |
| Japan | SCPS-15037 | v1.02 |

## Install or update

1. Get [RAC-RS Launcher v0.1.11 or later](https://github.com/AsobiCodes/rac-rs-launcher/releases/latest).
2. Select English at the top left, open Library and choose a new installation of Ratchet & Clank.
3. Choose your disc image and installation folder. Let setup finish building the game. The launcher language selects the repository for a new install. Existing installs keep their update source. Disc region determines the available in-game languages.

For a manual installation, extract the release ZIP to its own directory. Run `Setup.cmd` on Windows or `bash setup.sh` on Linux. Before updating, close the game and back up your `player` and `mods` folders.

## Changes in this version

Adds support for Japanese discs, new upgrade animations and updated explosion and electrical effects.

Veldin has 16 new supporter drawings. Enable Supporter drawings in Graphics to see all 34. Gold purchases also play the new upgrade animation without a mod. With the optional unified mod, legacy progress is imported once per save slot. The 4× enemy setting excludes the sharks and nests tied to Skid’s mission. If a save already contains duplicates, reload a save from before that encounter.

Optional Arsenal Mastery now lets you switch between damage per level and node unlocks with shared XP. Enable only the unified version.

[Report an issue](https://github.com/AsobiCodes/rac-rs/issues) with your version, disc serial, operating system and steps to reproduce it. Keep disc images and saves private.

[License](LICENSE) · [Credits](NOTICE.md)
