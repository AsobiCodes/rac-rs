//! Tests of the card.mcd file on disk (write_persist / read_persist: .tmp + .bak + atomic replace, damaged / missing / locked
//! files). Moved out of mc.rs (build 104) to keep mc.rs under the 1500-line limit.
use super::*;

// GLOBALS (mc.rs) is the lock of every test that touches the process-wide PENDING / PERSIST.

fn card(tag: u8) -> Card {
    let mut c = Card::blank();
    let mut d = Ent::new("BESCES-51607", true, [1; 8]);
    let mut f = Ent::new("file.bin", false, [2; 8]);
    f.data = (0..300u32).map(|i| (i as u8) ^ tag).collect();
    f.len = f.data.len() as u32;
    d.kids.push(f);
    d.len = 3;
    c.root.kids.push(d);
    c.root.len = 3;
    c.free -= tag as u32;
    c
}

/// A fresh folder per test (tests run in parallel).
fn tdir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("ee_mc_persist_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn file_of(d: &std::path::Path) -> String {
    d.join("card.mcd").to_string_lossy().into_owned()
}

#[test]
fn a_valid_file_reads_back_byte_identical_and_as_the_old_reader_reads_it() {
    let _g = GLOBALS.lock().unwrap_or_else(|e| e.into_inner());
    let bytes = persist_bytes(&card(7));
    let new = parse_persist(&bytes).unwrap();
    assert_eq!(persist_bytes(&new), bytes);
    // The old reader (savestate Rd), as v0.2.0 reads the file.
    let mut r = crate::snapfile::Rd::new(&bytes[8..]);
    let (free, cluster, formatted) = (r.u32(), r.u32(), r.bool());
    let old = Card { free, cluster, formatted, root: Ent::load(&mut r) };
    assert!(r.done());
    assert_eq!(persist_bytes(&old), bytes);
    // Through the files: the file holds exactly these bytes (no trailer) and reads back the same card.
    let d = tdir("valid");
    let f = file_of(&d);
    write_persist(&f, &card(7));
    assert_eq!(std::fs::read(&f).unwrap(), bytes);
    assert_eq!(persist_bytes(&read_persist(&f).unwrap()), bytes);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn every_truncation_is_an_error_not_a_panic() {
    let bytes = persist_bytes(&card(1));
    for n in 0..bytes.len() {
        assert!(parse_persist(&bytes[..n]).is_err(), "cut at {n}");
    }
    // A truncated file with no backup: moved aside, blank card.
    let d = tdir("trunc");
    let f = file_of(&d);
    std::fs::write(&f, &bytes[..bytes.len() / 2]).unwrap();
    assert!(read_persist(&f).is_none());
    assert!(!std::path::Path::new(&f).exists());
    assert_eq!(std::fs::read(format!("{f}.broken-1")).unwrap(), &bytes[..bytes.len() / 2]);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_zero_filled_file_falls_back_to_the_backup_and_is_never_overwritten() {
    let d = tdir("zero");
    let f = file_of(&d);
    let good = persist_bytes(&card(3));
    std::fs::write(format!("{f}.bak"), &good).unwrap();
    std::fs::write(&f, vec![0u8; good.len()]).unwrap();
    assert_eq!(persist_bytes(&read_persist(&f).unwrap()), good);
    assert_eq!(std::fs::read(format!("{f}.broken-1")).unwrap(), vec![0u8; good.len()]);
    // A second damaged file gets the next name; the first one stays.
    std::fs::write(&f, b"RAC2MC01").unwrap();
    assert_eq!(persist_bytes(&read_persist(&f).unwrap()), good);
    assert_eq!(std::fs::read(format!("{f}.broken-1")).unwrap(), vec![0u8; good.len()]);
    assert_eq!(std::fs::read(format!("{f}.broken-2")).unwrap(), b"RAC2MC01");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn huge_counts_and_deep_nesting_are_refused() {
    let bytes = persist_bytes(&Card::blank());
    // magic 8 + free 4 + cluster 4 + formatted 1, then the root "." : name 8+1, mode 4, len 4, times 16, attr 4, data 8.
    let kids_at = 17 + 9 + 4 + 4 + 16 + 4 + 8;
    assert_eq!(u64::from_le_bytes(bytes[kids_at..kids_at + 8].try_into().unwrap()), 2);
    for n in [u64::MAX, 1 << 40, 3] {
        let mut b = bytes.clone();
        b[kids_at..kids_at + 8].copy_from_slice(&n.to_le_bytes());
        assert!(parse_persist(&b).is_err(), "kid count {n}");
    }
    let data_at = kids_at - 8;
    let mut b = bytes.clone();
    b[data_at..data_at + 8].copy_from_slice(&u64::MAX.to_le_bytes());
    assert!(parse_persist(&b).is_err());
    let mut c = Card::blank();
    let mut e = Ent::new("deep", true, [0; 8]);
    for _ in 0..PERSIST_DEPTH + 2 {
        let mut up = Ent::new("deep", true, [0; 8]);
        up.kids.push(e);
        e = up;
    }
    c.root.kids.push(e);
    assert!(parse_persist(&persist_bytes(&c)).is_err());
}

#[test]
fn a_save_keeps_the_previous_file_as_bak_and_a_deleted_main_file_is_a_blank_card() {
    let _g = GLOBALS.lock().unwrap_or_else(|e| e.into_inner());
    let d = tdir("bak");
    let f = file_of(&d);
    write_persist(&f, &card(1));
    assert!(!std::path::Path::new(&format!("{f}.bak")).exists());
    write_persist(&f, &card(2));
    assert_eq!(std::fs::read(format!("{f}.bak")).unwrap(), persist_bytes(&card(1)));
    assert_eq!(std::fs::read(&f).unwrap(), persist_bytes(&card(2)));
    // Damaged main + good .bak: the .bak.
    std::fs::write(&f, b"RAC2MC01junk").unwrap();
    assert_eq!(persist_bytes(&read_persist(&f).unwrap()), persist_bytes(&card(1)));
    assert_eq!(std::fs::read(format!("{f}.broken-1")).unwrap(), b"RAC2MC01junk");
    // Missing main (deleted by the player to start over) + a good .bak: the blank card, the .bak left alone.
    assert!(!std::path::Path::new(&f).exists());
    assert!(read_persist(&f).is_none());
    assert_eq!(std::fs::read(format!("{f}.bak")).unwrap(), persist_bytes(&card(1)));
    assert!(!std::path::Path::new(&format!("{f}.broken-2")).exists());
    // Nothing at all: a new player, the blank card.
    std::fs::remove_file(format!("{f}.bak")).unwrap();
    std::fs::remove_file(format!("{f}.broken-1")).unwrap();
    assert!(read_persist(&f).is_none());
    // Main and backup damaged: blank card, both kept aside or in place, nothing deleted.
    std::fs::write(&f, b"junk").unwrap();
    std::fs::write(format!("{f}.bak"), b"junk2").unwrap();
    assert!(read_persist(&f).is_none());
    assert_eq!(std::fs::read(format!("{f}.broken-1")).unwrap(), b"junk");
    assert_eq!(std::fs::read(format!("{f}.bak")).unwrap(), b"junk2");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_save_keeps_a_whole_main_file_at_every_step_and_the_previous_one_as_a_bak_copy() {
    let _g = GLOBALS.lock().unwrap_or_else(|e| e.into_inner());
    let d = tdir("steps");
    let f = file_of(&d);
    let (one, two) = (persist_bytes(&card(1)), persist_bytes(&card(2)));
    let mut seen = Vec::new();
    write_persist_at(&f, &card(1), std::fs::File::sync_all, &mut |s: &str| {
        seen.push(s.to_string());
        // The first save: no main file before the rename, never a .bak.
        assert_eq!(std::path::Path::new(&f).exists(), s == "done", "main after {s}");
        assert!(!std::path::Path::new(&format!("{f}.bak")).exists(), ".bak after {s}");
    });
    assert_eq!(seen, ["tmp", "bak", "done"]);
    write_persist_at(&f, &card(2), std::fs::File::sync_all, &mut |s: &str| {
        // card.mcd exists at every step and is always a whole save: the old one until the rename, then the new one.
        let main = std::fs::read(&f).unwrap_or_else(|e| panic!("no main file after {s}: {e}"));
        assert_eq!(&main, if s == "done" { &two } else { &one }, "main after {s}");
        if s != "tmp" {
            assert_eq!(std::fs::read(format!("{f}.bak")).unwrap(), one, ".bak after {s}");
        }
    });
    assert!(!std::path::Path::new(&format!("{f}.{}.tmp", std::process::id())).exists());
    write_persist(&f, &card(3));
    assert_eq!(std::fs::read(&f).unwrap(), persist_bytes(&card(3)));
    assert_eq!(std::fs::read(format!("{f}.bak")).unwrap(), two);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_failing_flush_still_saves() {
    let _g = GLOBALS.lock().unwrap_or_else(|e| e.into_inner());
    fn no_flush(_: &std::fs::File) -> std::io::Result<()> {
        Err(std::io::Error::new(std::io::ErrorKind::Other, "no flush on this file system"))
    }
    let d = tdir("noflush");
    let f = file_of(&d);
    write_persist_at(&f, &card(1), no_flush, &mut |_: &str| {});
    write_persist_at(&f, &card(2), no_flush, &mut |_: &str| {});
    assert_eq!(std::fs::read(&f).unwrap(), persist_bytes(&card(2)));
    assert_eq!(std::fs::read(format!("{f}.bak")).unwrap(), persist_bytes(&card(1)));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn an_unreadable_main_file_is_left_in_place_and_the_bak_used_only_if_it_parses() {
    // A directory named card.mcd: every read fails with an error other than NotFound (as a file held by another program).
    let d = tdir("unread");
    let f = file_of(&d);
    std::fs::create_dir(&f).unwrap();
    std::fs::write(format!("{f}.bak"), persist_bytes(&card(5))).unwrap();
    assert_eq!(persist_bytes(&read_persist(&f).unwrap()), persist_bytes(&card(5)));
    assert!(std::path::Path::new(&f).is_dir());
    assert!(!std::path::Path::new(&format!("{f}.broken-1")).exists());
    std::fs::write(format!("{f}.bak"), b"junk").unwrap();
    assert!(read_persist(&f).is_none());
    assert!(std::path::Path::new(&f).is_dir());
    assert!(!std::path::Path::new(&format!("{f}.broken-1")).exists());
    assert_eq!(std::fs::read(format!("{f}.bak")).unwrap(), b"junk");
    let _ = std::fs::remove_dir_all(&d);
}

#[cfg(windows)]
#[test]
fn a_main_file_locked_for_a_moment_is_read_after_a_retry() {
    use std::os::windows::fs::OpenOptionsExt;
    let d = tdir("lock");
    let f = file_of(&d);
    std::fs::write(&f, persist_bytes(&card(4))).unwrap();
    std::fs::write(format!("{f}.bak"), persist_bytes(&card(5))).unwrap();
    // No sharing: every other open fails with a sharing violation until the handle is closed (~60 ms).
    let lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(&f).unwrap();
    assert!(std::fs::read(&f).is_err());
    let t = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(60));
        drop(lock);
    });
    assert_eq!(persist_bytes(&read_persist(&f).unwrap()), persist_bytes(&card(4)));
    t.join().unwrap();
    assert!(!std::path::Path::new(&format!("{f}.broken-1")).exists());
    let _ = std::fs::remove_dir_all(&d);
}

fn pend(path: &str, now: std::time::Instant) -> Option<Pending> {
    Some(Pending { path: path.to_string(), bytes: vec![1, 2, 3], next: now + std::time::Duration::from_secs(RETRY_SECS), wait: RETRY_SECS })
}

#[test]
fn a_failed_save_is_retried_after_the_wait_and_then_cleared() {
    let t0 = std::time::Instant::now();
    let mut p = pend("x", t0);
    let mut calls = 0;
    // Too early: no write attempt, still pending.
    assert!(!retry(&mut p, t0, false, &mut |_, _| { calls += 1; true }));
    assert_eq!(calls, 0);
    assert!(p.is_some());
    // Wait over, the file is still locked: one attempt, stays pending, the wait restarts.
    let t1 = t0 + std::time::Duration::from_secs(RETRY_SECS);
    assert!(!retry(&mut p, t1, false, &mut |_, _| { calls += 1; false }));
    assert_eq!(calls, 1);
    assert!(!retry(&mut p, t1, false, &mut |_, _| { calls += 1; true }), "rate limited again after a failed retry");
    assert_eq!(calls, 1);
    // Back-off: the wait after a failed retry doubled (4 s), so 2 s later it is still too early.
    let early = t1 + std::time::Duration::from_secs(RETRY_SECS);
    assert!(!retry(&mut p, early, false, &mut |_, _| { calls += 1; true }));
    assert_eq!(calls, 1);
    // Next window, the lock is gone: written once, cleared.
    let t2 = t1 + std::time::Duration::from_secs(RETRY_SECS * 2);
    let mut got = Vec::new();
    assert!(retry(&mut p, t2, false, &mut |path, b| { got.push((path.to_string(), b.to_vec())); true }));
    assert_eq!(got, vec![("x".to_string(), vec![1, 2, 3])]);
    assert!(p.is_none());
    assert!(!retry(&mut p, t2, false, &mut |_, _| panic!("nothing pending")));
}

#[test]
fn the_exit_flush_ignores_the_wait() {
    let t0 = std::time::Instant::now();
    let mut p = pend("x", t0);
    assert!(retry(&mut p, t0, true, &mut |_, _| true));
    assert!(p.is_none());
    let mut p = pend("x", t0);
    assert!(!retry(&mut p, t0, true, &mut |_, _| false));
    assert!(p.is_some(), "a failing exit flush keeps it pending");
}

#[test]
fn a_retry_writes_the_kept_bytes_to_a_real_file() {
    let d = tdir("retry_real");
    let f = file_of(&d);
    let bytes = persist_bytes(&card(5));
    assert!(write_bytes_quiet(&f, &bytes));
    assert_eq!(std::fs::read(&f).unwrap(), bytes);
    // A path that cannot be created fails quietly.
    assert!(!write_bytes_quiet(&d.join("no_such_dir").join("card.mcd").to_string_lossy(), &bytes));
}

#[test]
fn the_retry_wait_doubles_to_a_cap_and_a_newer_save_starts_over() {
    let _g = GLOBALS.lock().unwrap_or_else(|e| e.into_inner());
    let mut t = std::time::Instant::now();
    let mut p = pend("x", t);
    let mut seen = Vec::new();
    for _ in 0..7 {
        t = p.as_ref().unwrap().next;
        assert!(!retry(&mut p, t, false, &mut |_, _| false));
        seen.push(p.as_ref().unwrap().next.duration_since(t).as_secs());
    }
    assert_eq!(seen, vec![4, 8, 16, 30, 30, 30, 30]);
    // The exit flush still tries at once.
    assert!(retry(&mut p, t, true, &mut |_, _| true));
    // A newer save replaces the pending one with the first wait again.
    note_write("bo_test_file", &[1], false, t);
    PENDING.lock().unwrap().as_mut().unwrap().wait = 16;
    note_write("bo_test_file", &[2], false, t);
    assert_eq!(PENDING.lock().unwrap().as_ref().unwrap().wait, RETRY_SECS);
    note_write("bo_test_file", &[2], true, t);
}

#[test]
fn pending_bytes_answer_only_for_their_own_file() {
    let _g = GLOBALS.lock().unwrap_or_else(|e| e.into_inner());
    let t = std::time::Instant::now();
    note_write("pb_test_file", &[9, 8, 7], false, t);
    assert_eq!(pending_bytes("pb_test_file"), Some(vec![9, 8, 7]));
    assert_eq!(pending_bytes("other_file"), None);
    note_write("pb_test_file", &[9, 8, 7], true, t);
    assert_eq!(pending_bytes("pb_test_file"), None);
}

#[test]
fn a_quick_load_takes_the_pending_save_not_the_older_file() {
    let _g = GLOBALS.lock().unwrap_or_else(|e| e.into_inner());
    let d = tdir("refresh_pending");
    let f = file_of(&d);
    write_bytes_quiet(&f, &persist_bytes(&card(1)));
    set_persist(Some(f.clone()));
    // A newer save that could not be written stays pending.
    note_write(&f, &persist_bytes(&card(2)), false, std::time::Instant::now());
    let mut m = Mc::default();
    m.refresh_from_disk();
    assert_eq!(persist_bytes(m.cards[0].as_ref().unwrap()), persist_bytes(&card(2)));
    // Written at last: the file is the truth again.
    note_write(&f, &persist_bytes(&card(2)), true, std::time::Instant::now());
    set_persist(None);
    let _ = std::fs::remove_dir_all(&d);
}
