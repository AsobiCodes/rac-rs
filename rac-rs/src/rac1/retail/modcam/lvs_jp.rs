//! Japan (SCPS-15037) rows of the modern camera's per-level table (moved out of modcam.rs: its size cap).
use super::Lv;

/// Japan twin of `LVS` (rc1/tools/gen_jp_twins.py: each address mapped by disc_map_jp.rs in its row's level).
pub(super) static LVS_JP: [Lv; 19] = [
	Lv { level: 0, follow: 0x2ebc98, seg: 0x1f0378, res: 0x173d40, ring: 0x178000, reg: 0x1abb80, attack: 0x2165d0, health: 0x25e2f0, shift: -0x400 }, // 0_veldin_tutorial
	Lv { level: 1, follow: 0x316d90, seg: 0x211ef8, res: 0x174140, ring: 0x178400, reg: 0x1abf80, attack: 0x236830, health: 0x273120, shift: 0x0 }, // 1_novalis
	Lv { level: 2, follow: 0x2f9b98, seg: 0x2011e0, res: 0x1742c0, ring: 0x178580, reg: 0x1ac100, attack: 0x225200, health: 0x2608b0, shift: 0x180 }, // 2_aridia
	Lv { level: 3, follow: 0x2ea518, seg: 0x1e9c60, res: 0x173dc0, ring: 0x178080, reg: 0x1abc00, attack: 0x20e6d8, health: 0x24cca0, shift: -0x380 }, // 3_kerwan
	Lv { level: 4, follow: 0x2ef590, seg: 0x1e2ce0, res: 0x173e40, ring: 0x178100, reg: 0x1abc80, attack: 0x209bb0, health: 0x251320, shift: -0x300 }, // 4_eudora
	Lv { level: 5, follow: 0x327370, seg: 0x21efe0, res: 0x174140, ring: 0x178400, reg: 0x1ac000, attack: 0x244088, health: 0x288558, shift: 0x0 }, // 5_rilgar
	Lv { level: 6, follow: 0x313c18, seg: 0x207ee0, res: 0x174440, ring: 0x178700, reg: 0x1ac280, attack: 0x22d240, health: 0x26d050, shift: 0x300 }, // 6_nebula_g34
	Lv { level: 7, follow: 0x327568, seg: 0x2180e0, res: 0x173d40, ring: 0x178000, reg: 0x1abb80, attack: 0x23e3b8, health: 0x286c90, shift: -0x400 }, // 7_umbris
	Lv { level: 8, follow: 0x313870, seg: 0x202d08, res: 0x1744c0, ring: 0x178780, reg: 0x1ac300, attack: 0x227c58, health: 0x268750, shift: 0x380 }, // 8_batalia
	Lv { level: 9, follow: 0x3137d8, seg: 0x20f660, res: 0x173e40, ring: 0x178100, reg: 0x1abc80, attack: 0x236230, health: 0x27dd28, shift: -0x300 }, // 9_gaspar
	Lv { level: 10, follow: 0x2f3fe0, seg: 0x1e3960, res: 0x174140, ring: 0x178400, reg: 0x1abf80, attack: 0x209bb8, health: 0x250d60, shift: 0x0 }, // 10_orxon
	Lv { level: 11, follow: 0x327000, seg: 0x221b60, res: 0x1746c0, ring: 0x178980, reg: 0x1ac500, attack: 0x2462e8, health: 0x2840f8, shift: 0x580 }, // 11_pokitaru
	Lv { level: 12, follow: 0x313e40, seg: 0x212de8, res: 0x174140, ring: 0x178400, reg: 0x1abf80, attack: 0x237ae0, health: 0x2771d8, shift: 0x0 }, // 12_hoven
	Lv { level: 13, follow: 0x3161a8, seg: 0x1fbce0, res: 0x173fc0, ring: 0x178280, reg: 0x1abe00, attack: 0x222038, health: 0x26a298, shift: -0x180 }, // 13_oltanis_orbit
	Lv { level: 14, follow: 0x312768, seg: 0x203568, res: 0x174440, ring: 0x178700, reg: 0x1ac280, attack: 0x227ef8, health: 0x266668, shift: 0x300 }, // 14_oltanis
	Lv { level: 15, follow: 0x2f5ed8, seg: 0x1e99e0, res: 0x1742c0, ring: 0x178580, reg: 0x1ac100, attack: 0x20e2e0, health: 0x24db28, shift: 0x180 }, // 15_quartu
	Lv { level: 16, follow: 0x2f1e60, seg: 0x1eebe0, res: 0x1740c0, ring: 0x178380, reg: 0x1abf80, attack: 0x213d90, health: 0x259bc8, shift: -0x80 }, // 16_kalebo_iii
	Lv { level: 17, follow: 0x2fe930, seg: 0x1ed460, res: 0x1745c0, ring: 0x178880, reg: 0x1ac400, attack: 0x213440, health: 0x258c18, shift: 0x480 }, // 17_veldin_orbit
	Lv { level: 18, follow: 0x3048e0, seg: 0x1f8fe0, res: 0x1746c0, ring: 0x178980, reg: 0x1ac500, attack: 0x21e058, health: 0x2605c0, shift: 0x580 }, // 18_veldin_finale
];
