//! b126 Q5b (rac-rs#132, `Fault: read8 from unmapped 42d872a9 (PC 00118cb0)`): the first unmapped access names its reader.
//! `Mem::rd` / `Mem::wr` only record the FIRST unmapped access (`Mem::fault`) and go on (a read answers 0); `lib.rs halted` reports
//! it later with the CPU's pc of that moment (after `run_rec(4096)` or in the vblank callback: the vblank wait 0x118cb0 says
//! nothing). So the record itself now says who made the access: the guest pc of the instruction (`Mem::pc`, set by every
//! interpreted step and by the compiled code's slow path `Cpu::hw` right before the access) with its op decoded, the instruction
//! count, the vblank count, and the innermost host call (`hostmark`: a hand, a host / HLE stub, the frame callback, a nested guest
//! call). An access from host code (a PC hook reading through `Mem::rd8`) leaves `Mem::pc` at the last guest access: then the op
//! there is not a load / store of this width, and the host call names the hook. Runs once per machine (cold, never inlined): the
//! hot path and the game RAM are unchanged.

use super::{Mem, RAM};

/// The EE load / store at `op`: (mnemonic, bytes moved), None for any other op.
pub(crate) fn mem_op(op: u32) -> Option<(&'static str, usize)> {
    Some(match op >> 26 {
        0x20 => ("lb", 1),
        0x24 => ("lbu", 1),
        0x28 => ("sb", 1),
        0x21 => ("lh", 2),
        0x25 => ("lhu", 2),
        0x29 => ("sh", 2),
        0x23 => ("lw", 4),
        0x27 => ("lwu", 4),
        0x22 => ("lwl", 4),
        0x26 => ("lwr", 4),
        0x2b => ("sw", 4),
        0x2a => ("swl", 4),
        0x2e => ("swr", 4),
        0x31 => ("lwc1", 4),
        0x39 => ("swc1", 4),
        0x37 => ("ld", 8),
        0x1a => ("ldl", 8),
        0x1b => ("ldr", 8),
        0x3f => ("sd", 8),
        0x2c => ("sdl", 8),
        0x2d => ("sdr", 8),
        0x1e => ("lq", 16),
        0x1f => ("sq", 16),
        0x36 => ("lqc2", 16),
        0x3e => ("sqc2", 16),
        _ => return None,
    })
}

impl Mem {
    /// Records the first unmapped access `what` (`n` bytes) with its reader (module doc). The caller tests `fault.is_none()`.
    #[cold]
    #[inline(never)]
    pub(super) fn note_fault(&mut self, what: String, n: usize) {
        let s = self.fault_reader(&what, n);
        self.fault = Some(s);
    }

    /// `what` plus the reader: guest pc and op, instruction count, vblank count, innermost host call.
    pub(crate) fn fault_reader(&self, what: &str, n: usize) -> String {
        let pc = self.pc;
        let i = pc as usize;
        let op = (pc & 3 == 0 && i + 4 <= RAM).then(|| u32::from_le_bytes(self.ram[i..i + 4].try_into().unwrap()));
        let who = match op.map(|o| (o, mem_op(o))) {
            Some((_, Some((mn, w)))) if w == n => format!("by guest pc {pc:08x} ({mn})"),
            Some((_, Some((mn, w)))) => format!("by guest pc {pc:08x} ({mn}, {w} bytes)"),
            Some((o, None)) => format!("not by guest code? the last guest access pc {pc:08x} holds op {o:08x}, no load / store"),
            None => format!("not by guest code? the last guest access pc {pc:08x} is outside RAM"),
        };
        let host = self.marks.as_ref().and_then(|m| m.innermost_at()).map(|(k, at)| format!(", inside {k} at {at:08x}")).unwrap_or_default();
        format!("{what} {who}, insn {}, vblank {}{host}", self.now, self.vblanks)
    }
}

#[cfg(test)]
#[path = "mem_fault_tests.rs"]
mod mem_fault_tests;
