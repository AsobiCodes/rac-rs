//! b126 Q5b: the first unmapped access names its reader (mem_fault.rs).
use super::super::Mem;

fn put_op(m: &mut Mem, pc: u32, op: u32) {
    m.ram[pc as usize..pc as usize + 4].copy_from_slice(&op.to_le_bytes());
}

#[test]
fn a_guest_load_names_its_pc_op_insn_and_vblank() {
    let mut m = Mem::new();
    put_op(&mut m, 0x0012_3450, 0x9082_0004); // lbu v0, 4(a0)
    m.pc = 0x0012_3450;
    m.now = 777;
    m.vblanks = 42;
    assert_eq!(m.rd8(0x42d8_72a9), 0, "an unmapped read still answers 0");
    let f = m.fault.clone().expect("fault recorded");
    assert_eq!(f, "read8 from unmapped 42d872a9 by guest pc 00123450 (lbu), insn 777, vblank 42");
    // only the first one is kept
    m.pc = 0x0012_3454;
    m.rd8(0x42d8_0000);
    assert_eq!(m.fault.as_deref(), Some(f.as_str()));
}

#[test]
fn a_host_read_says_so_and_names_the_host_call() {
    let mut m = Mem::new();
    put_op(&mut m, 0x0010_0000, 0x0000_0000); // nop: no load / store
    m.pc = 0x0010_0000;
    let marks = crate::hostmark::new();
    m.marks = Some(marks.clone());
    let _h = marks.enter(crate::hostmark::Kind::Hand, 0x0013_0000);
    m.rd32(0x42d8_72a8);
    let f = m.fault.clone().unwrap();
    assert!(f.starts_with("read32 from unmapped 42d872a8 not by guest code? the last guest access pc 00100000 holds op 00000000"), "{f}");
    assert!(f.ends_with(", inside hand at 00130000"), "{f}");
}

#[test]
fn a_write_of_another_width_is_named_with_its_width() {
    let mut m = Mem::new();
    put_op(&mut m, 0x0010_0010, 0xac82_0000); // sw v0, 0(a0)
    m.pc = 0x0010_0010;
    m.wr8(0x42d8_72a9, 1);
    assert_eq!(m.fault.as_deref(), Some("write8 to unmapped 42d872a9 by guest pc 00100010 (sw, 4 bytes), insn 0, vblank 0"));
}

#[test]
fn mem_op_decodes_the_ee_loads_and_stores() {
    use super::mem_op;
    assert_eq!(mem_op(0x7c00_0000), Some(("sq", 16)));
    assert_eq!(mem_op(0xdc00_0000), Some(("ld", 8)));
    assert_eq!(mem_op(0x8000_0000), Some(("lb", 1)));
    assert_eq!(mem_op(0x0000_0000), None);
}
