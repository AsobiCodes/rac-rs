//! Tests of driver.rs (stage 7b): allocator, tick, save/load, adoption of the s07 savestate, cid answers.
//! Tests that need the disc or the savestates print a note and return when they are absent.
#![allow(unused_imports)]
use super::*;
use crate::snd989::testdata;

fn rng0() -> Rng250 {
    rng_from_iop(&[]).unwrap_or_else(|| Rng250::from_state([0; LEN], 0).unwrap())
}

fn s07() -> Option<(Vec<u8>, Vec<u8>)> {
    let iop = testdata::read_state("s07/iopMemory.bin")?;
    let ee = testdata::read_state("s07/eeMemory.bin")?;
    Some((iop, ee))
}

#[test]
fn allocator_first_fit_and_merge() {
    let mut a = Spu2Alloc::default();
    let x = a.alloc(0x40).unwrap();
    assert_eq!(x, 0x5040);
    let y = a.alloc(0x41).unwrap();
    assert_eq!(y, 0x5080);
    let z = a.alloc(0x10).unwrap();
    assert_eq!(z, 0x5100);
    a.release(x, 0x40);
    assert_eq!(a.alloc(0x40), Some(0x5040), "first fit reuses the hole");
    a.release(0x5040, 0x40);
    a.release(y, 0x41);
    a.release(z, 0x10);
    assert_eq!(a.regions(), &[(0x5040, 0x20_0000)], "neighbours merged back into one region");
    assert_eq!(Spu2Alloc::round(0x41), 0x80);
}

#[test]
fn cid42_is_the_first_allocation() {
    let mut i = Inner::blank(rng0());
    let r = i.command(0, 42, &[STREAM_COUNT as u32, STREAM_BUFFER, 0, 0, 0, 0, 0], &mut None);
    assert_eq!(r, Some(u32::MAX));
    assert_eq!(i.streams.spu_base, 0x5040);
    let (a, n) = i.stream_mem.unwrap();
    assert_eq!(a, 0x5040);
    assert!(n >= 0x2000);
    // A bank loaded after it lands behind the ring block.
    let next = i.spu_mem.alloc(0x40).unwrap();
    assert_eq!(next, 0x5040 + n);
}

#[test]
fn tick_of_is_240_hz_over_50() {
    assert_eq!(tick_of(0), 0);
    assert_eq!(tick_of(5), 24);
    assert_eq!(tick_of(50), 240);
    assert_eq!(tick_of(1), 4);
    assert_eq!(tick_of(2), 9);
    assert_eq!(tick_of(1000), 4800);
}

fn global_with_sound() -> Option<(Bank, i32)> {
    let c = disc_banks().iter().find(|c| c.kind == BankKind::Global)?;
    let k = (0..400).find(|&k| c.bank.playable(k).is_some())?;
    Some((c.bank.clone(), k))
}

#[test]
fn unknown_handles_cid25_cid79_and_bad_bank_play() {
    let mut i = Inner::blank(rng0());
    let z = [0u32; 7];
    let mut unk = z;
    unk[0] = 0x8512_3456;
    assert_eq!(i.command(0, 25, &unk, &mut None), Some(0), "cid 25 on an unknown sound handle");
    assert_eq!(i.command(0, 79, &unk, &mut None), Some(u32::MAX), "cid 79 on an unknown stream handle");
    let mut st = z;
    st[0] = 0x8412_0001;
    assert_eq!(i.command(0, 79, &st, &mut None), Some(u32::MAX));
    // cid 17 on a bank handle that is not loaded replies 0.
    let mut p = z;
    p[0] = 0x0019_ce00;
    p[1] = 3;
    assert_eq!(i.command(0, 17, &p, &mut None), Some(0));
    assert_eq!(i.command(0, 55, &z, &mut None), None, "disc reads stay with the HLE");
}

#[test]
fn play_answers_handle_until_freed() {
    let Some((bank, k)) = global_with_sound() else {
        eprintln!("skip: no disc image");
        return;
    };
    let mut i = Inner::blank(rng0());
    let h = i.add_bank(BankKind::Global, bank, Some(FIRST_LEVEL_HANDLE));
    let mut p = [0u32; 7];
    p[0] = h;
    p[1] = k as u32;
    p[2] = 0x400;
    let sh = i.command(1, 17, &p, &mut None).unwrap();
    assert_ne!(sh, 0);
    assert_eq!(sh >> 24, 0x85);
    let mut q = [0u32; 7];
    q[0] = sh;
    assert_eq!(i.command(1, 25, &q, &mut None), Some(sh));
    assert_eq!(i.command(1, 21, &q, &mut None), Some(u32::MAX));
    assert_eq!(i.command(2, 25, &q, &mut None), Some(0), "freed sounds answer 0");
}

fn run_a_bit(i: &mut Inner, from: u32, to: u32) {
    for vb in from..to {
        i.advance_to(vb);
        let mut u = [0u32; 7];
        u[0] = i.drv.core.tick; // harmless: unknown handle update
        let _ = i.command(vb, 33, &u, &mut None);
    }
}

#[test]
fn save_load_round_trip() {
    let Some((bank, k)) = global_with_sound() else {
        eprintln!("skip: no disc image");
        return;
    };
    let mut s = Snd989::default();
    s.record = true;
    let mut inner = Inner::blank(rng0());
    inner.record = true;
    let h = inner.add_bank(BankKind::Global, bank, Some(FIRST_LEVEL_HANDLE));
    let mut p = [0u32; 7];
    p[0] = h;
    p[1] = k as u32;
    p[2] = 0x400;
    let sh = inner.command(3, 17, &p, &mut None).unwrap();
    assert_ne!(sh, 0);
    run_a_bit(&mut inner, 3, 20);
    s.inner = Some(Box::new(inner));
    let bytes = s.save();
    let mut t = Snd989::default();
    t.load(&bytes);
    assert_eq!(t.save(), bytes, "save -> load -> save is byte equal");
    // A loaded copy continues exactly like the original.
    let (mut a, mut b) = (s, t);
    {
        let (x, y) = (a.inner.as_mut().unwrap(), b.inner.as_mut().unwrap());
        x.out.writes.clear();
        y.out.writes.clear();
        run_a_bit(x, 20, 20 + 125);
        run_a_bit(y, 20, 20 + 125);
        assert_eq!(x.out.writes, y.out.writes);
        assert_eq!(x.tick(), y.tick());
    }
    assert_eq!(a.save(), b.save());
}

#[test]
fn s07_adoption() {
    let Some((iop, ee)) = s07() else {
        eprintln!("skip: no s07 state");
        return;
    };
    if disc_banks().is_empty() {
        eprintln!("skip: no disc image");
        return;
    }
    let vb = u32::from_le_bytes(ee[0x15ed48..0x15ed4c].try_into().unwrap());
    let i = Inner::adopt(&iop, &ee, false, vb);
    let e = i.banks.entries();
    let lvl: Vec<_> = e.iter().filter(|(_, k, _)| *k == BankKind::Level).collect();
    assert!(!lvl.is_empty(), "no level bank adopted: {:?}", i.notes);
    assert!(lvl.iter().any(|(h, _, _)| *h == FIRST_LEVEL_HANDLE), "level bank handle: {:x?}", e.iter().map(|x| x.0).collect::<Vec<_>>());
    // The global bank (10 sounds) is not resident in s07 and the SBlk at 0x1a8200 (id MN, 5 sounds) is on no disc section
    // (sound_grains.md, 2026-10-13): only the level bank is adopted.
    assert_eq!(e.len(), 1, "{e:?}");
    assert_eq!(i.streams.spu_base, 0x5040);
    assert_eq!(i.tick(), tick_of(vb).wrapping_add(i.tick_off));
    // s07 has no SPU2 dump: the running driver is not adopted (stage 8c rule), no handler is in use.
    assert!((0..64).all(|s| !i.drv.core.slot(s).in_use()));
    // cid 25 / 79 on unknown handles.
    let mut me = i;
    let mut u = [0u32; 7];
    u[0] = 0x8500_0000 | 0x0777;
    assert_eq!(me.command(vb, 25, &u, &mut None), Some(0));
    assert_eq!(me.command(vb, 79, &u, &mut None), Some(u32::MAX));
}

fn vb_of(ee: &[u8]) -> u32 {
    u32::from_le_bytes(ee[0x15ed48..0x15ed4c].try_into().unwrap())
}

/// BUG 1 (7c): a bank the game loads at run time that is on no disc section (the vendor bank, id MN, 5 sounds, loaded from the
/// game's own file through fno 0x57 into a fresh handle) made `load` panic. It is now saved whole: adopt a state, add such a
/// bank, save -> load -> save is byte equal and the bank survives intact.
#[test]
fn non_disc_bank_survives_save_load() {
    let Some(ee) = testdata::read_state("cov/00290_s07_travel13_287/eeMemory.bin") else {
        eprintln!("skip: no cov state");
        return;
    };
    let iop = testdata::read_state("cov/00290_s07_travel13_287/iopMemory.bin").unwrap();
    if disc_banks().is_empty() {
        eprintln!("skip: no disc image");
        return;
    }
    let mut i = Inner::adopt(&iop, &ee, false, vb_of(&ee));
    let before = i.banks.entries().len();
    // A level bank of the disc with another id word, one sample byte changed: on no disc section.
    let mut vendor = disc_banks().iter().find(|c| c.kind == BankKind::Level).unwrap().bank.clone();
    vendor.signature.id = 0x0100_4e4d;
    vendor.data[3] ^= 0x55;
    let h = i.add_bank(BankKind::Level, vendor.clone(), None);
    assert_eq!(i.banks.entries().len(), before + 1);
    let mut s = Snd989::default();
    s.inner = Some(Box::new(i));
    let bytes = s.save();
    let mut t = Snd989::default();
    t.load(&bytes);
    assert_eq!(t.save(), bytes, "adopt -> save -> load -> save is byte equal");
    let back = t.inner.as_ref().unwrap().banks.get(h).expect("the non-disc bank is back");
    assert_eq!(**back, vendor);
    assert_eq!(t.inner.as_ref().unwrap().banks.entries().len(), before + 1);
}

/// 7d: a state without an IOP image adopts the level bank from the disc by the EE level number, under the EE's handle word.
#[test]
fn iop_less_state_adopts_the_level_bank_by_level_number() {
    if disc_banks().is_empty() {
        eprintln!("skip: no disc image");
        return;
    }
    for (state, level, handle) in [("s08", 4u32, 0x19ce00u32), ("s03", 0, 0x19cc00), ("s05", 1, 0x19b300)] {
        let Some(ee) = testdata::read_state(&format!("{state}/eeMemory.bin")) else {
            eprintln!("skip: no {state}");
            continue;
        };
        assert_eq!(ee[0x15ed84] as u32, level, "{state}");
        let i = Inner::adopt(&[], &ee, false, vb_of(&ee));
        let e = i.banks.entries();
        assert_eq!(e.len(), 1, "{state}: {e:?} {:?}", i.notes);
        assert_eq!((e[0].0, e[0].1), (handle, BankKind::Level), "{state}");
        let want = disc_banks().iter().find(|c| c.level == Some(level)).unwrap();
        assert_eq!(e[0].2, want.sig);
        // cid 17 on that handle now starts a sound (index 0 of the level bank has grains), like retail.
        let mut me = i;
        let vb = vb_of(&ee);
        let k = (0..want.bank.sounds.len() as i32).find(|&k| want.bank.playable(k).is_some()).unwrap();
        let mut p = [0u32; 7];
        p[0] = handle;
        p[1] = k as u32;
        p[2] = 0x400;
        assert_ne!(me.command(vb, 17, &p, &mut None), Some(0), "{state}: cid 17 answers");
    }
}


/// Stage 8: a state with sounds running (fg1/10_0504 + its spu_voices.bin) keeps them: handlers, voices and their SPU2 state
/// are adopted, answer cid 25 with the EE's own handle words, and survive save -> load -> save.
#[test]
fn running_voices_survive_adopt_save_load() {
    let st = concat!(env!("CARGO_MANIFEST_DIR"), "/states/fg1/10_0504");
    let sv = std::env::var("ORACLE_SPUV_DIR").unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/../scratch_oracle_snd/spuv").into());
    let (Ok(iop), Ok(ee), Ok(spuv)) = (std::fs::read(format!("{st}/iopMemory.bin")), std::fs::read(format!("{st}/eeMemory.bin")), std::fs::read(format!("{sv}/fg1/10_0504/spu_voices.bin"))) else {
        eprintln!("skip: no fg1/10_0504 state or spu_voices.bin");
        return;
    };
    if disc_banks().is_empty() {
        eprintln!("skip: no disc image");
        return;
    }
    let vb = u32::from_le_bytes(ee[0x15ed48..0x15ed4c].try_into().unwrap());
    let i = Inner::adopt_with(&iop, &ee, false, vb, &spuv);
    let busy = (0..64).filter(|&s| i.drv.core.slot(s).in_use()).count();
    let live = i.drv.voices.spu.iter().filter(|v| v.active()).count();
    assert!(busy >= 15 && live >= 15, "busy {busy} live {live}: {:?}", i.notes);
    // the EE's own handle word of slot 3 answers as playing
    let mut me = i;
    let mut u = [0u32; 7];
    u[0] = 0x8503_1d34;
    assert_ne!(me.command(vb, 25, &u, &mut None), Some(0), "pre-state sound dropped");
    let a = Snd989 { inner: Some(Box::new(me)), record: false, spuv: Vec::new() }.save();
    let mut b = Snd989::default();
    b.load(&a);
    assert_eq!(b.save(), a);
}

/// PCSX2 ADPCM decode of one block (SPU2 filter table), `hist` = (prev1, prev2); returns the 28 PCM samples.
fn adpcm_block(b: &[u8], hist: &mut (i32, i32)) -> [i32; 28] {
    const F: [(i32, i32); 5] = [(0, 0), (60, 0), (115, -52), (98, -55), (122, -60)];
    let (shift, filt) = ((b[0] & 15) as i32, ((b[0] >> 4) & 7) as usize);
    let f = F[filt.min(4)];
    let mut out = [0i32; 28];
    for n in 0..28 {
        let nib = ((b[2 + n / 2] >> (4 * (n & 1))) & 15) as i32;
        let nib = if nib >= 8 { nib - 16 } else { nib };
        let v = ((nib << 12) >> shift) + ((hist.0 * f.0 + hist.1 * f.1 + 32) >> 6);
        let v = v.clamp(-32768, 32767);
        *hist = (v, hist.0);
        out[n] = v;
    }
    out
}

/// Stage 10a: the SPU2 cursor's decoder (spu2::decode_block) equals this independent decode for every shift the disc uses
/// (0..12) and all five filters, history carried across blocks.
#[test]
fn spu2_decode_block_equals_reference() {
    let mut x = 0x1234_5678u32;
    let (mut h, mut p1, mut p2) = ((0, 0), 0, 0);
    for n in 0..2000 {
        let mut blk = [0u8; 16];
        for v in blk.iter_mut() {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            *v = x as u8;
        }
        blk[0] = ((n % 5) << 4) as u8 | (n / 5 % 13) as u8;
        let want = adpcm_block(&blk, &mut h);
        let got = crate::spu2::decode_block(&blk, &mut p1, &mut p2);
        assert_eq!(got.map(|s| s as i32), want, "block {n}");
        assert_eq!((p1, p2), h);
    }
}

/// Stage 10a (supersedes the 8b cursor check): an adopted running voice carries the SPU2 decoder as it was (NextA, the FIFO
/// and its counters, Prev1/Prev2); when NextA's block was already partly decoded, `adopt_cursor` rebuilds SBuffer from the
/// FIFO and the bank data and must reproduce both the decoded FIFO samples and the dumped history exactly (no note). The
/// window at the read position is the sample the PCSX2 voice reads next.
#[test]
fn adopted_cursor_is_the_sample_the_voice_plays() {
    let sv_dir = std::env::var("ORACLE_SPUV_DIR").unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/../scratch_oracle_snd/spuv").into());
    if disc_banks().is_empty() {
        eprintln!("skip: no disc image");
        return;
    }
    let (mut seen, mut rebuilt, mut notes) = (0, 0, Vec::new());
    let mut names: Vec<String> = ["fg1/10_0504", "fg1/10_0382", "fg1/4_0159", "fg1/1_0018", "fg1/0_0001", "fg1/0_0002", "fg1/0_0007"].map(String::from).to_vec();
    // ORACLE_SPUV_ALL=1: every state of the spuv directory
    if std::env::var("ORACLE_SPUV_ALL").is_ok() {
        names.clear();
        for k in std::fs::read_dir(&sv_dir).into_iter().flatten().flatten() {
            for s in std::fs::read_dir(k.path()).into_iter().flatten().flatten() {
                names.push(format!("{}/{}", k.file_name().to_string_lossy(), s.file_name().to_string_lossy()));
            }
        }
    }
    for name in &names {
        let st = format!("{}/states/{name}", env!("CARGO_MANIFEST_DIR"));
        let (Ok(iop), Ok(ee), Ok(spuv)) = (std::fs::read(format!("{st}/iopMemory.bin")), std::fs::read(format!("{st}/eeMemory.bin")), std::fs::read(format!("{sv_dir}/{name}/spu_voices.bin"))) else {
            eprintln!("skip {name}: no state or spu_voices.bin");
            continue;
        };
        let vb = u32::from_le_bytes(ee[0x15ed48..0x15ed4c].try_into().unwrap());
        let i = Inner::adopt_with(&iop, &ee, false, vb, &spuv);
        let recs = crate::snd989::adopt::parse_spuv(&spuv).expect("spu_voices.bin version 3");
        notes.extend(i.notes.iter().filter(|n| n.contains("SBuffer") || n.contains("NextA")).map(|n| format!("{name}: {n}")));
        for v in 0..48 {
            let sp = &i.drv.voices.spu[v];
            if !sp.active() {
                continue;
            }
            seen += 1;
            rebuilt += sp.cur.sbuf.is_some() as u32;
            assert_eq!(sp.cur.window()[0], recs[v].next_sample, "{name} voice {v}");
            assert_eq!((sp.cur.w, sp.cur.r), (recs[v].fifo_w, recs[v].fifo_r));
        }
    }
    eprintln!("cursor check: {seen} live voices, {rebuilt} SBuffer rebuilds, notes {notes:?}");
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn play_position_rule() {
    use crate::snd989::adopt::play_position;
    // NextA 0x252ab (2 groups of block 0x252a8 decoded), write 0x139c, read 0x138c: 16 samples behind = block 0x252a0 sample 20
    assert_eq!(play_position(0x252ab, 0x139c, 0x138c), Some((0x252a0, 20)));
    // NextA at a block start (previous block fully decoded): 28 - 16 + 0
    assert_eq!(play_position(0x252a8, 0x139c, 0x138c), Some((0x252a0, 12)));
    assert_eq!(play_position(0x252ab, 10, 40), None);
}

/// Stage 8c: a state without SPU2 voice state (s07: only voices.txt, which is not read) gets no driver adoption and no invented
/// voices (volume and loop position would be estimates): stage 7d behaviour. With the SPU2 state (fg1/10_0504) the driver is
/// adopted and the R250 state is the IOP image's.
#[test]
fn driver_adoption_needs_spu2_voice_state() {
    let (Some((iop, ee)), Some(txt)) = (s07(), testdata::read_state("s07/voices.txt")) else {
        eprintln!("skip: no s07 state");
        return;
    };
    if disc_banks().is_empty() {
        eprintln!("skip: no disc image");
        return;
    }
    let vb = vb_of(&ee);
    let i = Inner::adopt_with(&iop, &ee, false, vb, &txt);
    assert!((0..48).all(|v| !i.drv.voices.spu[v].active()), "{:?}", i.notes);
    assert!((0..64).all(|s| !i.drv.core.slot(s).in_use()));
    let st = concat!(env!("CARGO_MANIFEST_DIR"), "/states/fg1/10_0504");
    let sv = std::env::var("ORACLE_SPUV_DIR").unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/../scratch_oracle_snd/spuv").into());
    let (Ok(iop), Ok(ee), Ok(spuv)) = (std::fs::read(format!("{st}/iopMemory.bin")), std::fs::read(format!("{st}/eeMemory.bin")), std::fs::read(format!("{sv}/fg1/10_0504/spu_voices.bin"))) else {
        eprintln!("skip: no fg1/10_0504 spu_voices.bin");
        return;
    };
    let j = Inner::adopt_with(&iop, &ee, false, vb_of(&ee), &spuv);
    let want = crate::snd989::rng::Rng250::from_iop(&iop, crate::snd989::adopt::live_base(&iop).expect("live module") as u32).unwrap();
    assert_eq!(j.drv.core.rng.state(), want.state());
}

/// A minimal bank container as the EE parks it in IOP RAM: header (two chunks), SBlk with one sound of one grain, 0x40 data bytes.
fn tiny_container() -> Vec<u8> {
    let (meta_off, meta_len, data_off, data_len) = (0x20usize, 0x58usize, 0x78usize, 0x40usize);
    let mut c = vec![0u8; data_off + data_len];
    let put32 = |c: &mut Vec<u8>, at: usize, v: u32| c[at..at + 4].copy_from_slice(&v.to_le_bytes());
    put32(&mut c, 4, 2);
    put32(&mut c, 8, meta_off as u32);
    put32(&mut c, 12, meta_len as u32);
    put32(&mut c, 16, data_off as u32);
    put32(&mut c, 20, data_len as u32);
    let m = meta_off;
    c[m..m + 4].copy_from_slice(b"SBlk");
    put32(&mut c, m + 4, 1);
    put32(&mut c, m + 0xc, 0x4d4e);
    c[m + 0x16..m + 0x18].copy_from_slice(&1u16.to_le_bytes());
    c[m + 0x18..m + 0x1a].copy_from_slice(&1u16.to_le_bytes());
    c[m + 0x1a..m + 0x1c].copy_from_slice(&1u16.to_le_bytes());
    put32(&mut c, m + 0x1c, 0x24);
    put32(&mut c, m + 0x20, 0x30);
    c[m + 0x24 + 4] = 1; // the sound's grain count
    for (k, b) in c[data_off..].iter_mut().enumerate() {
        *b = k as u8;
    }
    c
}

#[test]
fn load_bank_iop_reads_the_container_the_ee_parked_in_iop_ram() {
    let mut iop = vec![0u8; 2 << 20];
    let c = tiny_container();
    // Staging slot 1 (0xc800 apart), as FUN_00294a90 DMAs it; the high bits of the address are ignored (21-bit IOP space).
    iop[0xc800..0xc800 + c.len()].copy_from_slice(&c);
    let mut i = Inner::blank(rng0());
    let h = i.load_bank_iop(0xc800, &iop);
    assert_ne!(h, 0, "notes: {:?}", i.notes);
    assert_eq!(i.banks.kind(h), Some(BankKind::Iop), "a gadget bank is not a level bank");
    let bank = i.banks.get(h).expect("the bank is registered under the reply handle");
    assert_eq!(bank.sounds.len(), 1);
    assert_eq!(bank.sounds[0].grains.len(), 1);
    assert_eq!(bank.data.len(), 0x40);
    assert_eq!(bank.data[5], 5);
    assert!(i.bank_mem.contains_key(&h), "SPU2 RAM is allocated for the samples");
    // Another load gets a fresh handle (the old gadget bank is unloaded with cid 6 by the game).
    let h2 = i.load_bank_iop(0xc800 | 0x8000_0000, &iop);
    assert!(h2 != 0 && h2 != h);
    i.unload_bank(h);
    assert!(i.banks.get(h).is_none());
    assert!(i.banks.get(h2).is_some());
}

#[test]
fn load_bank_iop_answers_zero_and_notes_for_a_bad_header() {
    let iop = vec![0u8; 2 << 20];
    let mut i = Inner::blank(rng0());
    assert_eq!(i.load_bank_iop(0, &iop), 0);
    assert!(i.notes.last().is_some_and(|n| n.contains("bank load from IOP")));
    // A header that names more than the whole IOP RAM (data offset 0x78 + size 0x30_0000) is refused before anything is read.
    let mut big = tiny_container();
    big[20..24].copy_from_slice(&0x30_0000u32.to_le_bytes());
    let mut iop = vec![0u8; 2 << 20];
    iop[0xc800..0xc800 + big.len()].copy_from_slice(&big);
    assert_eq!(i.load_bank_iop(0xc800, &iop), 0);
    assert!(i.notes.last().is_some_and(|n| n.contains("container of 0x300078 bytes")), "notes: {:?}", i.notes);
    assert!(i.banks.is_empty());
}

#[test]
fn load_bank_iop_container_cut_short_by_the_end_of_iop_ram_reads_zero_past_it() {
    // A valid header whose data runs past the end of IOP RAM: the 0x80 bytes in range (header, SBlk, 8 data bytes) are kept and
    // the other 0x38 data bytes read as zero.
    let c = tiny_container();
    let at = 0x20_0000 - 0x80;
    let mut iop = vec![0u8; 2 << 20];
    iop[at..].copy_from_slice(&c[..0x80]);
    let mut i = Inner::blank(rng0());
    let h = i.load_bank_iop(at as u32, &iop);
    assert_ne!(h, 0, "notes: {:?}", i.notes);
    let bank = i.banks.get(h).expect("the bank is registered");
    assert_eq!(bank.data.len(), 0x40);
    assert_eq!(&bank.data[..8], &[0, 1, 2, 3, 4, 5, 6, 7]);
    assert!(bank.data[8..].iter().all(|&b| b == 0));
}

/// A bank from IOP RAM (the gadget bank) is its own kind: it is not the level bank, and the kind survives a snapshot.
#[test]
fn load_bank_iop_registers_its_own_kind_and_the_kind_survives_a_snapshot() {
    let mut iop = vec![0u8; 2 << 20];
    let c = tiny_container();
    iop[0xc800..0xc800 + c.len()].copy_from_slice(&c);
    let mut i = Inner::blank(rng0());
    let h = i.load_bank_iop(0xc800, &iop);
    assert_ne!(h, 0, "notes: {:?}", i.notes);
    assert_eq!(i.banks.kind(h), Some(BankKind::Iop));
    assert_eq!(i.banks.handle_of_kind(BankKind::Level), None, "the gadget bank is not the level bank");
    assert_eq!(i.banks.handle_of_kind(BankKind::Iop), Some(h));
    let mut s = Snd989::default();
    s.inner = Some(Box::new(i));
    let bytes = s.save();
    let mut t = Snd989::default();
    t.load(&bytes);
    assert_eq!(t.save(), bytes, "save -> load -> save is byte equal");
    let back = t.inner.as_ref().unwrap();
    assert_eq!(back.banks.kind(h), Some(BankKind::Iop));
}

/// A state / quick save that carries the all-zero R250 table gets the disc module's table on the first command (both R&C2
/// discs, each skipped without its file); a real table is never replaced; the disc is asked once.
#[test]
fn zero_table_is_reseeded_from_the_disc_on_the_first_command() {
    for p in [
        "E:/Ratchet & Clank 2 (Europe, Australia) (En,Fr,De,Es,It)/Ratchet & Clank 2 (Europe, Australia) (En,Fr,De,Es,It).iso",
        "dev-only/rac2/usa/disc/Ratchet & Clank - Going Commando (USA) (v2.00).iso",
    ] {
        let Ok(f) = std::fs::File::open(p) else {
            eprintln!("skip: no disc {p}");
            continue;
        };
        let mut iso = Some(f);
        // a loaded quick save: zero table, index 5 (draws were made with it)
        let mut i = Inner::blank(Rng250::from_state([0; LEN], 5).unwrap());
        i.command(0, 9999, &[0; 7], &mut iso);
        let (t, ix) = i.drv.core.rng.state();
        assert!(t.iter().any(|&v| v != 0) && ix == 0, "{p}: reseeded");
        assert_eq!([(); 6].map(|_| i.drv.core.rng.next()), [1173, 53403, 52352, 35341, 27497, 54011]);
        // a table that is not zero stays
        let mut j = Inner::blank(Rng250::from_state([9; LEN], 2).unwrap());
        j.command(0, 9999, &[0; 7], &mut iso);
        assert_eq!(j.drv.core.rng.state(), (&[9; LEN], 2));
        // asked once: a second zero table is not reseeded by the same driver
        i.drv.core.rng = Rng250::from_state([0; LEN], 0).unwrap();
        i.command(1, 9999, &[0; 7], &mut iso);
        assert!(i.drv.core.rng.state().0.iter().all(|&v| v == 0));
    }
}

/// An R&C2 PCSX2 state's IOP image holds the live module: `rng_from_iop` takes its table (R&C1 offsets do not fit it).
#[test]
fn rc2_state_adopts_the_live_table() {
    let cos: Vec<u8> = (0..64).flat_map(|i| (((0x7fff as f64) * (2.0 * std::f64::consts::PI * i as f64 / 2048.0).cos()) as i16).to_le_bytes()).collect();
    let mut iop = vec![0u8; 0x3000];
    iop[0x100..0x100 + cos.len()].copy_from_slice(&cos);
    let t = 0x100 + 0x11f4;
    iop[t - 4..t].copy_from_slice(&42u32.to_le_bytes());
    for k in 0..LEN {
        iop[t + 2 * k..t + 2 * k + 2].copy_from_slice(&(k as u16 * 3 + 1).to_le_bytes());
    }
    let r = rng_from_iop(&iop).expect("live R&C2 table");
    assert_eq!(r.state().1, 42);
    assert_eq!(r.state().0[10], 31);
}

/// RV7b-F2: the helper-thread payload read returns the synchronous read's bytes while the game thread keeps using its own
/// handle, and declines (None) a payload that runs past the image end, where the synchronous read fails too.
#[test]
fn spawn_vag_payload_matches_read_vag_payload() {
    let mk = |name: &str, declared: usize, real: usize| {
        let p = std::env::temp_dir().join(format!("fsnd_{}_{name}.iso", std::process::id()));
        let mut img = vec![0xaau8; SECTOR];
        let mut h = vec![0u8; 0x30];
        h[..4].copy_from_slice(b"VAGp");
        h[0xc..0x10].copy_from_slice(&(declared as u32).to_be_bytes());
        h[0x10..0x14].copy_from_slice(&48000u32.to_be_bytes());
        img.extend(h);
        img.extend((0..real).map(|k| (k * 7 + k / 251) as u8));
        std::fs::write(&p, img).unwrap();
        p
    };
    let n = 3 * SECTOR + 100;
    let good = mk("good", n, n);
    let mut iso = Some(std::fs::File::open(&good).unwrap());
    let (i1, d1) = read_vag_payload(&mut iso, 1, 0).expect("sync read");
    let (i2, job) = spawn_vag_payload(&mut iso, 1, 0).expect("helper read");
    for _ in 0..200 {
        let f = iso.as_mut().unwrap();
        let mut b = [0u8; 4];
        f.seek(SeekFrom::Start(16)).unwrap();
        f.read_exact(&mut b).unwrap();
        assert_eq!(b, [0xaa; 4], "the game thread's position is its own");
    }
    assert_eq!((i1.rate, i1.data_bytes), (i2.rate, i2.data_bytes));
    assert!(job.join().unwrap().expect("bytes") == d1);
    let short = mk("short", n, n - 1);
    let mut iso2 = Some(std::fs::File::open(&short).unwrap());
    assert!(read_vag_payload(&mut iso2, 1, 0).is_none() && spawn_vag_payload(&mut iso2, 1, 0).is_none());
    drop((iso, iso2));
    let _ = (std::fs::remove_file(good), std::fs::remove_file(short));
}
