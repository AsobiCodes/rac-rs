//! R&C2 (PAL SCES_516.07, disc "RATCHETANDCLANK2", VER 1.00): the game profile of the oracle. Every R&C2 boot-ELF
//! address the cold boot and the IOP replies need lives here; the R&C1 constants they replace are named next to each
//! (found with rac2/tools/sigmatch.py and addrmap.py: masked-code matches of R&C1's SDK functions, so the libraries are the
//! same code at other addresses). Used only while `ver::rc2()`. Facts and evidence: rac2/NOTES.md.
//! Children: `hle.rs` (R&C2's IOP services), `tiecap.rs` (tie colours for the R&C2 pack's world picture, hooks in
//! `Mem::vif1_kick`; engine split stage E5), `stubs.txt` and `cold_hooks.txt` (its stub and cold-boot rules).

pub mod hle;
pub mod tiecap;

/// The oracle's own hooks (ver::Addrs; R&C1 values in ver::RC1_ADDRS): sceGsSyncV's vblank poll 0x11b190 (= R&C1 0x118cb0,
/// masked-code match), scePadRead 0x128a50 (R&C1 0x124bd8), sceSifCallRpc 0x11d620 / sceSifBindRpc 0x11d450 (R&C1 0x11b1c8 /
/// 0x11aff8). No poll head: the R&C2 copy never had the idle skip (0xffff_fff0 is never a pc).
pub const ADDRS: crate::ver::Addrs = crate::ver::Addrs { vblank_wait: 0x11b190, poll_head: 0xffff_fff0, pad_read: 0x128a50, sif_call_rpc: 0x11d620, sif_bind_rpc: 0x11d450 };
/// USA v2.00 (SCUS-97268): the boot code 0x4000..0x1315e4 sits at the same addresses as PAL (rac2/notes_usa.md "Boot ELF"),
/// so the same four functions (exact masked-code matches, rac2/usa/out/usa_map.tsv).
pub const ADDRS_USA: crate::ver::Addrs = ADDRS;
/// [J2D] JP (SCPS-15056): the same four functions at the same addresses (rc2/out/oracle_jp.tsv).
pub const ADDRS_JP: crate::ver::Addrs = ADDRS;

/// The oracle hook addresses of the R&C2 disc that runs (`ver::rc2_jp()` picks first, then `ver::rc2_usa()`, else PAL).
#[inline]
pub fn addrs() -> &'static crate::ver::Addrs {
    if crate::ver::rc2_jp() { &ADDRS_JP } else if crate::ver::rc2_usa() { &ADDRS_USA } else { &ADDRS }
}

/// The level the game is in (0 = Aranos, also during New Game's first load) and the loader's destination level word.
/// PAL values; at run time use `level_addr()` / `next_level_addr()` (USA: boot data from 0x140180 up sits 0x80 lower).
pub const LEVEL: u32 = 0x1a7a78;
pub const NEXT_LEVEL: u32 = 0x1b1680;
pub const LEVEL_USA: u32 = 0x1a79f8;
pub const NEXT_LEVEL_USA: u32 = 0x1b1600;
/// [J2D] JP: the level word as USA; the loader's destination word is 0x1b1580 in the boot image (its only user,
/// rac2 boot.rs `apply_level_override`, runs while the front end is in RAM [I]) and 0x1b1600 in the level images.
pub const LEVEL_JP: u32 = 0x1a79f8;
pub const NEXT_LEVEL_JP: u32 = 0x1b1580;

/// The level word of the disc that runs.
#[inline]
pub fn level_addr() -> u32 {
    if crate::ver::rc2_jp() { LEVEL_JP } else if crate::ver::rc2_usa() { LEVEL_USA } else { LEVEL }
}

/// The loader's destination level word of the disc that runs.
#[inline]
pub fn next_level_addr() -> u32 {
    if crate::ver::rc2_jp() { NEXT_LEVEL_JP } else if crate::ver::rc2_usa() { NEXT_LEVEL_USA } else { NEXT_LEVEL }
}

/// Stub rules (oracle/stubs.txt format) and cold-boot hook rules (cold_hooks.txt format) of R&C2, used instead of R&C1's.
pub const STUBS: &str = include_str!("stubs.txt");
pub const HOOKS: &str = include_str!("cold_hooks.txt");

/// libmc (memory card) end callbacks and pointers mc.rs needs (R&C1 values in mc.rs): GetInfo callback 0x127c68 (R&C1
/// 0x123d10) and its three output pointers; no Chdir call (R&C2 libmc makes none: no fno 0xc in 0x127348..); Read callback
/// 0x1277f8 (R&C1 0x1238a0); the send structs of size 0x30 / 0x414 (R&C1 0x159a80 / 0x159ab0).
pub const MC: crate::mc::McAddrs = crate::mc::McAddrs {
    cb_getinfo: 0x127c68,
    getinfo_ptrs: [(0x141ba8, 0), (0x141bac, 4), (0x141bb0, 0x90)],
    // libmc makes no Chdir call (no fno 0xc in 0x127348..): never-hit address.
    cb_chdir: 0xffff_fff0,
    chdir_dir: 0x0010_0000,
    cb_read: 0x1277f8,
    send_30: 0x141c00,
    send_414: 0x141c30,
};
/// USA: the libmc code is at the PAL addresses (0x127c68, 0x1277f8), its data 0x80 lower (usa_map.tsv votes).
pub const MC_USA: crate::mc::McAddrs = crate::mc::McAddrs {
    cb_getinfo: 0x127c68,
    getinfo_ptrs: [(0x141b28, 0), (0x141b2c, 4), (0x141b30, 0x90)],
    cb_chdir: 0xffff_fff0,
    chdir_dir: 0x0010_0000,
    cb_read: 0x1277f8,
    send_30: 0x141b80,
    send_414: 0x141bb0,
};

/// The libmc addresses of the disc that runs.
#[inline]
pub fn mc() -> &'static crate::mc::McAddrs {
    if crate::ver::rc2_usa() || crate::ver::rc2_jp() { &MC_USA } else { &MC } // [J2D] JP = USA (rc2/out/oracle_jp.tsv)
}

/// libcdvd N-command RPC client (R&C1 0x132490; sceCdRead 0x1253a8 = R&C1 0x121450) and the words its end callback
/// (0x124630 = R&C1 0x1206d8) leaves: result = command, busy flag and command cleared (R&C1 0x131318 / 0x1312f0 / 0x131314).
pub const CD_NCMD_CLIENT: u32 = 0x1375d0;
pub const CD_CMD: u32 = 0x136454;
pub const CD_BUSY: u32 = 0x136430;
pub const CD_RESULT: u32 = 0x136458;

/// The libcdvd / 989snd words hle.rs writes, per disc (USA: 0x80 lower, usa_map.tsv).
pub struct CdWords {
    pub ncmd_client: u32,
    pub cmd: u32,
    pub busy: u32,
    pub result: u32,
    pub snd_cd_busy: u32,
}
pub const CD_PAL: CdWords = CdWords { ncmd_client: CD_NCMD_CLIENT, cmd: CD_CMD, busy: CD_BUSY, result: CD_RESULT, snd_cd_busy: SND_CD_BUSY };
pub const CD_USA: CdWords = CdWords { ncmd_client: 0x137550, cmd: 0x1363d4, busy: 0x1363b0, result: 0x1363d8, snd_cd_busy: 0x1a7100 };

/// The libcdvd / 989snd words of the disc that runs.
#[inline]
pub fn cd() -> &'static CdWords {
    if crate::ver::rc2_usa() || crate::ver::rc2_jp() { &CD_USA } else { &CD_PAL } // [J2D] JP = USA (rc2/out/oracle_jp.tsv)
}

/// Cold-boot hook rules of the disc that runs (USA: `cold_hooks_usa.txt`).
pub const HOOKS_USA: &str = include_str!("cold_hooks_usa.txt");
/// [J2D] JP: `cold_hooks_jp.txt` (the USA rules with the JP movie player 0x353278).
pub const HOOKS_JP: &str = include_str!("cold_hooks_jp.txt");
pub fn hooks() -> &'static str {
    if crate::ver::rc2_jp() { HOOKS_JP } else if crate::ver::rc2_usa() { HOOKS_USA } else { HOOKS }
}

/// 989snd's RPC sid (R&C1 bound the same sid; client 0x1a70c0, reply poll 0x132280).
pub const SND_SID: u32 = 0x123456;
/// 989snd's bank loader server (client 0x1a71c0; R&C1 client 0x15ebe8): fno 3 = bank from a disc sector, fno 0x57 = bank
/// from EE RAM (Oozla: 0x769480, the level's bank); the reply is the bank handle the play commands pass back.
pub const SND_LOAD_SID: u32 = 0x123457;
/// The loader server's fno 0x59 (R&C2 only): a bank from IOP RAM, which the EE parked there with sceSifSetDma (the weapon /
/// gadget sound bank, boot FUN_00132738 <- FUN_00295298). The argument is the IOP address; the reply is the bank handle.
pub const SND_LOAD_IOP_FNO: u32 = 0x59;
/// 989snd's CD channel busy word (the IOP clears it when a cid 56 read is done; R&C1 0x137b00) and, at +0x10, its
/// status word (R&C1 0x137b10).
pub const SND_CD_BUSY: u32 = 0x1a7180;
/// IOP data cache module (sid 0x11): its buffer as fno 2 reports it (R&C1 replied {0xde4d0, 0x94000}; R&C2 parks more,
/// so a larger region of the 2 MB IOP RAM).
pub const IOP_CACHE_SID: u32 = 0x11;
pub const IOP_CACHE_BASE: u32 = 0x8_0000;
pub const IOP_CACHE_SIZE: u32 = 0x18_0000;
