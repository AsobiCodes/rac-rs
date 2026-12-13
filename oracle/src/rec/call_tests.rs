//! A generated routine can leave compiled code in the middle of a loop.
//! The low link names the last helper, even when the real caller has two
//! frames outstanding. A later iteration may call the same helper again.
use super::*;

const ENTRY: u32 = 0x300000;
const INNER: u32 = ENTRY + 0x18;
const STACK: u32 = 0x1fff000;

fn escaped(core: &mut ee_core::cpu::Cpu) {
    let c = Cpu::full(core);
    let sp = c.g(29) as u32 - 0x140;
    c.mem.wr32(sp + 0x138, c.g(31) as u32);
    c.s(29, sp as u64);
    c.s(31, INNER as u64);
    c.s(19, 1);
    c.pc = ENTRY + 0x10;
    c.npc = c.pc + 4;
    c.tail();
    assert_eq!(c.pc, INNER, "the loop visited its helper's link again");
}

fn fixture(f: fn(&mut ee_core::cpu::Cpu)) -> Cpu {
    let mut m = Mem::new();
    let code = [
        1, 2, 3, 4, // entry is compiled
        0x0c000000 | ((ENTRY + 0x30) >> 2), 0, // jal helper, nop
        0x8fbf0138, 0x24130000, // lw ra,0x138(sp), addiu s3,zero,0
        0x03e00008, 0x27bd0140, // jr ra, addiu sp,sp,0x140
        0, 0,
        0x03e00008, 0x24420001, // helper returns and increments v0
    ];
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for (i, &op) in code.iter().enumerate() {
        m.wr32(ENTRY + i as u32 * 4, op);
        hash = (hash ^ op as u64).wrapping_mul(0x100_0000_01b3);
    }
    let fun = Fn { entry: ENTRY, end: ENTRY + 4 * code.len() as u32, hash, labels: &[ENTRY], f };
    let table = Table::build_sets(&m, 0, &[(None, Box::leak(Box::new([fun])))]);
    assert!(table.get_dyn(ENTRY).is_some());
    let mut c = Cpu::new(m);
    c.rec = Some(Box::new(table));
    c.s(29, STACK as u64);
    c
}

#[test]
fn nested_link_does_not_finish_the_host_call() {
    let mut c = fixture(escaped);
    c.call(ENTRY);
    assert_eq!((c.pc, c.npc), (CALL_RET, CALL_RET + 4));
    assert_eq!(c.g(29), STACK as u64);
    assert_eq!(c.g(19), 0, "restore caller's camera index");
    assert_eq!(c.g(2), 1, "do not replay the helper");
}

#[test]
fn host_call_obeys_a_suspended_wait_and_a_stop() {
    let mut c = fixture(|core| {
        let c = Cpu::full(core);
        c.pc = c.vblank_pc;
        c.npc = c.pc + 4;
    });
    c.call(ENTRY);
    assert_eq!(c.pc, c.vblank_pc);
    let mut c = fixture(|core| Cpu::full(core).stop = Some("stop".into()));
    c.call(ENTRY);
    assert_eq!(c.stop.as_deref(), Some("stop"));
    assert_eq!(c.icount, 0);
}
