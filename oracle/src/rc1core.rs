//! R&C1 core (boot ELF) data addresses the oracle runtime reads or writes, per disc. PAL and USA share one core (the USA build
//! moves only level code / data), so they use `PAL`. The Japan disc v1.02 (SCPS-15037) moves its core too: library code
//! +0x144..+0x300, core data 0x12f76c..0x15eedc +0x100 (one +0x108 run 0x13d388..0x13dd5c, none of it used here)
//! ([C] scratch_jp/rc1/out/oracle_core_jp.tsv, phase2_by_file.txt; NOTES_JP.md). `c()` picks the running disc's table.
//! R&C2 has its own addresses (rc2/mod.rs); these are only read on R&C1 paths.

/// One R&C1 disc's core addresses.
#[derive(Clone, Copy, Debug)]
pub struct Core {
    /// The game's field counter (VBCOUNT).
    pub vbcount: u32,
    /// Level byte (the rec tables' key, isolvl index).
    pub level: u32,
    /// Level loader state halfword (`rec::loader`).
    pub loader: u32,
    /// TTY text buffer of the Deci2 writer (ORACLE_TTY).
    pub tty: u32,
    /// libcdvd N-command client, its command word, result word and busy flag (sceCdRead end callback, hle.rs).
    pub cd_client: u32,
    pub cd_cmd: u32,
    pub cd_res: u32,
    pub cd_busy: u32,
    /// libcdvd S-command client.
    pub cds_client: u32,
    /// 989snd bank-load client and command client; the command batch's send buffer A and its two callback tables.
    pub snd_bank_client: u32,
    pub snd_cmd_client: u32,
    pub snd_send_a: u32,
    pub snd_cbt_a: u32,
    pub snd_cbt_b: u32,
    /// Stream-channel read: busy word and error word.
    pub stream_busy: u32,
    pub stream_err: u32,
    /// 989snd EE words (snd989/driver.rs): level-bank handle, the three stream channels, group volumes, option word, music
    /// slot lbas, and the RAM size a savestate needs to hold them (`Inner::adopt_with`).
    pub snd_level_handle: u32,
    pub snd_streams: [u32; 3],
    pub snd_group_volumes: u32,
    pub snd_option: u32,
    pub snd_slot_lbas: u32,
    pub snd_ee_min: usize,
}

/// R&C1 PAL and USA (one core).
pub const PAL: Core = Core {
    vbcount: 0x15ed48,
    level: 0x15ed84,
    loader: 0x15ee48,
    tty: 0x154a8c,
    cd_client: 0x132490,
    cd_cmd: 0x131314,
    cd_res: 0x131318,
    cd_busy: 0x1312f0,
    cds_client: 0x132d08,
    snd_bank_client: 0x15ebe8,
    snd_cmd_client: 0x15ebc0,
    snd_send_a: 0x15eca0,
    snd_cbt_a: 0x15ecb0,
    snd_cbt_b: 0x15ecb4,
    stream_busy: 0x137b00,
    stream_err: 0x137b10,
    snd_level_handle: 0x15ed5c,
    snd_streams: [0x151704, 0x151720, 0x15173c],
    snd_group_volumes: 0x13e598,
    snd_option: 0x15ede8,
    snd_slot_lbas: 0x13a628,
    snd_ee_min: 0x15ee00,
};

/// R&C1 Japan v1.02: every word above is core data, +0x100 ([C] jpmap votes, oracle_core_jp.tsv).
pub const JP: Core = Core {
    vbcount: 0x15ee48,
    level: 0x15ee84,
    loader: 0x15ef48,
    tty: 0x154b8c,
    cd_client: 0x132590,
    cd_cmd: 0x131414,
    cd_res: 0x131418,
    cd_busy: 0x1313f0,
    cds_client: 0x132e08,
    snd_bank_client: 0x15ece8,
    snd_cmd_client: 0x15ecc0,
    snd_send_a: 0x15eda0,
    snd_cbt_a: 0x15edb0,
    snd_cbt_b: 0x15edb4,
    stream_busy: 0x137c00,
    stream_err: 0x137c10,
    snd_level_handle: 0x15ee5c,
    snd_streams: [0x151804, 0x151820, 0x15183c],
    snd_group_volumes: 0x13e698,
    snd_option: 0x15eee8,
    snd_slot_lbas: 0x13a728,
    snd_ee_min: 0x15ef00,
};

/// The running disc's core addresses (PAL's on every disc but R&C1 Japan).
#[inline]
pub fn c() -> &'static Core {
    if crate::ver::jp() { &JP } else { &PAL }
}

/// Cold-boot hook rules of the Japan disc (cold_hooks.txt format; `cold::Kernel::fresh`).
pub const HOOKS_JP: &str = include_str!("cold_hooks_jp.txt");
/// Stub rules of the Japan disc (stubs.txt format; `load_stubs` uses them instead of the R&C1 file).
pub const STUBS_JP: &str = include_str!("stubs_jp.txt");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jp_core_data_is_pal_plus_0x100() {
        let (p, j) = (PAL, JP);
        let pairs = [
            (p.vbcount, j.vbcount), (p.level, j.level), (p.loader, j.loader), (p.tty, j.tty), (p.cd_client, j.cd_client),
            (p.cd_cmd, j.cd_cmd), (p.cd_res, j.cd_res), (p.cd_busy, j.cd_busy), (p.cds_client, j.cds_client),
            (p.snd_bank_client, j.snd_bank_client), (p.snd_cmd_client, j.snd_cmd_client), (p.snd_send_a, j.snd_send_a),
            (p.snd_cbt_a, j.snd_cbt_a), (p.snd_cbt_b, j.snd_cbt_b), (p.stream_busy, j.stream_busy), (p.stream_err, j.stream_err),
            (p.snd_level_handle, j.snd_level_handle), (p.snd_group_volumes, j.snd_group_volumes), (p.snd_option, j.snd_option),
            (p.snd_slot_lbas, j.snd_slot_lbas),
        ];
        for (a, b) in pairs {
            assert_eq!(b, a + 0x100, "{a:x}");
        }
        assert!(HOOKS_JP.contains("ret 11da98 0") && STUBS_JP.contains("11b4c8 0 sceSifCallRpc"));
    }
}
