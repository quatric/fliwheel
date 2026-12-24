//! Turns a run of decoded instructions into one PowerPC function,
//! `extern "C" fn(ctx) -> instructions completed`.
//!
//! Inside a block guest r0-r14 live in r14-r28, the CPSR in r30 and the
//! context in r31; r29 holds an address across a call. ARM keeps N, Z, C, V
//! in its top four bits, which lines up with PowerPC's numbering of CR0 and
//! XER closely enough that each flag is one rotate-and-insert.

use super::ir::*;
use super::ppc::{Asm, R};

const CPSR: R = 30;
const CTX: R = 31;
const ADDR: R = 29;

/// Offsets into [`super::Ctx`].
pub const CTX_REGS: i32 = 0;
pub const CTX_FAULT: i32 = 4;
pub const CTX_FLUSH: i32 = 8;
pub const CTX_SCRATCH: i32 = 12;

const FRAME: i32 = 96;
const SAVE: i32 = FRAME - 18 * 4;

/// Addresses of the memory routines, called as `f(ctx, addr[, value])`.
pub struct Helpers {
    pub load32: u32,
    pub load16: u32,
    pub load8: u32,
    pub store32: u32,
    pub store16: u32,
    pub store8: u32,
}

fn guest(r: u8) -> R {
    14 + r as R
}

#[derive(Default)]
struct Usage {
    read: u16,
    written: u16,
}

impl Usage {
    fn r(&mut self, r: u8) {
        if r < 15 {
            self.read |= 1 << r;
        }
    }
    fn w(&mut self, r: u8) {
        if r < 15 {
            self.written |= 1 << r;
        }
    }
    fn s(&mut self, s: Src) {
        if let Src::Reg(r) = s {
            self.r(r);
        }
    }
    fn o(&mut self, o: Operand) {
        match o {
            Operand::Imm { .. } => {}
            Operand::Shifted { rm, .. } => self.s(rm),
            Operand::ByReg { rm, rs, .. } => {
                self.s(rm);
                self.r(rs);
            }
        }
    }
    fn add(&mut self, inst: &Inst) {
        match *inst {
            Inst::Data { op, rd, rn, operand, .. } => {
                if op != 13 && op != 15 {
                    self.s(rn);
                }
                self.o(operand);
                if !(8..=11).contains(&op) {
                    self.w(rd);
                }
            }
            Inst::Mul { rd, rm, rs, add, .. } => {
                self.r(rm);
                self.r(rs);
                if let Some(a) = add {
                    self.r(a);
                }
                self.w(rd);
            }
            Inst::MulLong { accumulate, hi, lo, rm, rs, .. } => {
                self.r(rm);
                self.r(rs);
                if accumulate {
                    self.r(hi);
                    self.r(lo);
                }
                self.w(hi);
                self.w(lo);
            }
            Inst::Clz { rd, rm } => {
                self.r(rm);
                self.w(rd);
            }
            Inst::Load { rd, rn, offset, writeback, .. } => {
                self.s(rn);
                self.o(offset);
                self.w(rd);
                if let (true, Src::Reg(r)) = (writeback, rn) {
                    self.w(r);
                }
            }
            Inst::Store { value, rn, offset, writeback, .. } => {
                self.s(value);
                self.r(rn);
                self.o(offset);
                if writeback {
                    self.w(rn);
                }
            }
            Inst::Block { load, rn, list, writeback, .. } => {
                self.r(rn);
                for i in 0..15 {
                    if list >> i & 1 != 0 {
                        if load {
                            self.w(i)
                        } else {
                            self.r(i)
                        }
                    }
                }
                if writeback {
                    self.w(rn);
                }
            }
            Inst::Branch { link, .. } => {
                if link.is_some() {
                    self.w(14);
                }
            }
            Inst::Exchange { rm, link, .. } => {
                self.s(rm);
                if link.is_some() {
                    self.w(14);
                }
            }
            Inst::Jump { to } => self.s(to),
            Inst::LongBranch { .. } => {
                self.r(14);
                self.w(14);
            }
            Inst::Nop => {}
        }
    }
}

/// Whether the block must end after this instruction.
pub fn ends_block(inst: &Inst) -> bool {
    match *inst {
        Inst::Branch { .. } | Inst::Exchange { .. } | Inst::Jump { .. } | Inst::LongBranch { .. } => true,
        Inst::Data { op, rd, .. } => rd == 15 && !(8..=11).contains(&op),
        Inst::Load { rd, .. } => rd == 15,
        Inst::Block { load, list, .. } => load && list & 0x8000 != 0,
        _ => false,
    }
}

/// Where a block leaves the guest PC.
#[derive(Clone, Copy)]
enum Pc {
    Const(u32),
    In(R),
}

struct Block<'a> {
    a: Asm,
    used: Usage,
    helpers: &'a Helpers,
    /// Address and index of the instruction being emitted.
    pc: u32,
    index: u32,
}

/// Emit `insts`, the first at `start`, each `size` bytes long.
pub fn block(insts: &[Decoded], start: u32, size: u32, helpers: &Helpers) -> Vec<u32> {
    let mut used = Usage::default();
    for d in insts {
        used.add(&d.inst);
    }
    let mut b = Block { a: Asm::new(), used, helpers, pc: start, index: 0 };
    b.enter();
    for d in insts {
        let skip = b.condition(d.cond);
        b.inst(&d.inst, size);
        if let Some(f) = skip {
            b.a.bind(f);
        }
        b.pc = b.pc.wrapping_add(size);
        b.index += 1;
    }
    // A last instruction that always jumps has already left.
    match insts.last() {
        Some(d) if d.cond == 14 && ends_block(&d.inst) => {}
        _ => b.leave(Pc::Const(b.pc), b.index),
    }
    b.a.code
}

impl Block<'_> {
    fn enter(&mut self) {
        let a = &mut self.a;
        a.stwu(1, -FRAME, 1);
        a.mflr(0);
        a.stw(0, FRAME + 4, 1);
        a.stmw(14, SAVE, 1);
        a.mr(CTX, 3);
        a.lwz(12, CTX_REGS, CTX);
        let load = self.used.read | self.used.written;
        for r in 0..15 {
            if load >> r & 1 != 0 {
                a.lwz(guest(r), r as i32 * 4, 12);
            }
        }
        a.lwz(CPSR, 16 * 4, 12);
    }

    /// Write the registers back and return, `done` instructions completed.
    fn leave(&mut self, pc: Pc, done: u32) {
        let a = &mut self.a;
        a.lwz(12, CTX_REGS, CTX);
        for r in 0..15 {
            if self.used.written >> r & 1 != 0 {
                a.stw(guest(r), r as i32 * 4, 12);
            }
        }
        a.stw(CPSR, 16 * 4, 12);
        match pc {
            Pc::Const(v) => {
                a.li32(0, v);
                a.stw(0, 15 * 4, 12);
            }
            Pc::In(r) => a.stw(r, 15 * 4, 12),
        }
        a.li32(3, done);
        a.lmw(14, SAVE, 1);
        a.lwz(0, FRAME + 4, 1);
        a.mtlr(0);
        a.addi(1, 1, FRAME);
        a.blr();
    }

    /// Test `cond`; the returned branch is taken when it does not hold.
    fn condition(&mut self, cond: u8) -> Option<super::ppc::Fixup> {
        let a = &mut self.a;
        // Each test leaves CR0's "equal" bit; `if_equal` says when to skip.
        let if_equal = match cond {
            14 => return None,
            0..=7 => {
                let flag = [0x4000, 0x2000, 0x8000, 0x1000][cond as usize / 2];
                a.andis_(0, CPSR, flag);
                cond & 1 == 0
            }
            // C set and Z clear.
            8 | 9 => {
                a.andis_(0, CPSR, 0x6000);
                a.xoris(0, 0, 0x2000);
                a.cmpwi(0, 0);
                cond == 9
            }
            // N equals V, and for GT/LE also Z clear.
            _ => {
                a.rlwinm(0, CPSR, 3, 0, 0);
                a.xor(0, 0, CPSR, false);
                if cond >= 12 {
                    a.rlwinm(12, CPSR, 1, 0, 0);
                    a.or(0, 0, 12, false);
                }
                a.andis_(0, 0, 0x8000);
                cond & 1 == 1
            }
        };
        Some(a.bc(if_equal, 2))
    }

    /// The register holding `s`, loading a constant into `scratch`.
    fn src(&mut self, s: Src, scratch: R) -> R {
        match s {
            Src::Reg(r) => guest(r),
            Src::Const(v) => {
                self.a.li32(scratch, v);
                scratch
            }
        }
    }

    /// Evaluate an operand, in r3 unless it is already in a register. With
    /// `carry`, also leave the shifter's carry in the low bit of r5 and
    /// return true if there is one to copy into C.
    fn operand(&mut self, o: Operand, carry: bool) -> (R, bool) {
        match o {
            Operand::Imm { value, carry: c } => {
                self.a.li32(3, value);
                match c {
                    Some(c) if carry => {
                        self.a.li32(5, c);
                        (3, true)
                    }
                    _ => (3, false),
                }
            }
            Operand::Shifted { rm, kind, amount } => {
                let m = self.src(rm, 8);
                let n = amount as u32;
                let a = &mut self.a;
                if kind == LSL && n == 0 {
                    return (m, false);
                }
                if carry {
                    // The bit that is shifted out last, moved to the bottom.
                    let rotate = match (kind, n) {
                        (LSL, _) => n,
                        (LSR, 0) | (ASR, 0) => 1,
                        (ROR, 0) => 0,
                        _ => (33 - n) % 32,
                    };
                    a.rlwinm(5, m, rotate, 31, 31);
                }
                match (kind, n) {
                    (LSL, _) => a.rlwinm(3, m, n, 0, 31 - n),
                    (LSR, 0) => a.li32(3, 0),
                    (LSR, _) => a.rlwinm(3, m, 32 - n, n, 31),
                    (ASR, 0) => a.srawi(3, m, 31),
                    (ASR, _) => a.srawi(3, m, n),
                    // ROR #0 is RRX: C enters at the top.
                    (_, 0) => {
                        a.rlwinm(3, m, 31, 1, 31);
                        a.rlwimi(3, CPSR, 2, 0, 0);
                    }
                    _ => a.rlwinm(3, m, 32 - n, 0, 31),
                }
                (3, carry)
            }
            Operand::ByReg { rm, kind, rs } => {
                let m = self.src(rm, 8);
                let a = &mut self.a;
                // Past 33 nothing changes (32 for ASR), and PowerPC's
                // shifts only see six bits.
                a.andi_(12, guest(rs), 0xff);
                // A rotate only depends on the amount's low bits.
                if kind != ROR {
                    let cap = if kind == ASR { 32 } else { 33 };
                    a.cmplwi(12, cap);
                    let fine = a.bc(false, 1);
                    a.li32(12, cap);
                    a.bind(fine);
                }
                if carry {
                    // By nothing: C stays as it is.
                    a.rlwinm(5, CPSR, 3, 31, 31);
                    a.cmplwi(12, 0);
                    let none = a.bc(true, 2);
                    if kind == LSL {
                        a.subfic(11, 12, 32);
                    } else {
                        a.addi(11, 12, -1);
                    }
                    if kind == ROR {
                        a.rlwinm(11, 11, 0, 27, 31);
                    }
                    a.srw(5, m, 11);
                    a.rlwinm(5, 5, 0, 31, 31);
                    a.bind(none);
                }
                match kind {
                    LSL => a.slw(3, m, 12),
                    LSR => a.srw(3, m, 12),
                    ASR => a.sraw(3, m, 12),
                    _ => {
                        a.subfic(12, guest(rs), 32);
                        a.rotlw(3, m, 12);
                    }
                }
                (3, carry)
            }
        }
    }

    /// N and Z from CR0.
    fn flags_nz(&mut self) {
        self.a.mfcr(0);
        self.a.rlwimi(CPSR, 0, 0, 0, 0);
        self.a.rlwimi(CPSR, 0, 1, 1, 1);
    }

    /// All four, after an add or subtract that recorded CR0 and XER.
    fn flags_nzcv(&mut self) {
        self.flags_nz();
        self.a.mfxer(11);
        self.a.rlwimi(CPSR, 11, 0, 2, 2);
        self.a.rlwimi(CPSR, 11, 30, 3, 3);
    }

    /// XER's carry from the guest's C.
    fn carry_in(&mut self) {
        self.a.rlwinm(0, CPSR, 3, 31, 31);
        self.a.addic(12, 0, -1);
    }

    fn call(&mut self, f: u32) {
        self.a.li32(12, f);
        self.a.mtctr(12);
        self.a.mr(3, CTX);
        self.a.bctrl();
    }

    /// Hand the current instruction to the interpreter if the access failed.
    fn check_fault(&mut self) {
        self.a.lwz(0, CTX_FAULT, CTX);
        self.a.cmpwi(0, 0);
        let fine = self.a.bc(true, 2);
        self.leave(Pc::Const(self.pc), self.index);
        self.a.bind(fine);
    }

    /// Stop after a store that hit translated code.
    fn check_flush(&mut self, size: u32) {
        self.a.lwz(0, CTX_FLUSH, CTX);
        self.a.cmpwi(0, 0);
        let fine = self.a.bc(true, 2);
        self.leave(Pc::Const(self.pc.wrapping_add(size)), self.index + 1);
        self.a.bind(fine);
    }

    /// Jump to the address in r3, bit 0 choosing Thumb; `keep` is the mask
    /// of bits an ARM address keeps.
    fn interwork(&mut self, arm_end: u32) {
        let a = &mut self.a;
        // The CPSR's T is bit 5.
        a.rlwimi(CPSR, 3, 5, 26, 26);
        a.andi_(0, 3, 1);
        let arm = a.bc(true, 2);
        a.rlwinm(3, 3, 0, 0, 30);
        let done = a.b();
        a.bind(arm);
        a.rlwinm(3, 3, 0, 0, arm_end);
        a.bind(done);
    }

    fn inst(&mut self, inst: &Inst, size: u32) {
        match *inst {
            Inst::Data { op, s, rd, rn, operand } => self.data(op, s, rd, rn, operand),
            Inst::Mul { s, rd, rm, rs, add } => {
                self.a.mullw(3, guest(rm), guest(rs));
                if let Some(r) = add {
                    self.a.add(3, 3, guest(r));
                }
                self.a.mr(guest(rd), 3);
                if s {
                    self.a.or(0, 3, 3, true);
                    self.flags_nz();
                    // The interpreter clears C.
                    self.a.rlwinm(CPSR, CPSR, 0, 3, 1);
                }
            }
            Inst::MulLong { signed, accumulate, s, hi, lo, rm, rs } => {
                self.a.mullw(3, guest(rm), guest(rs));
                if signed {
                    self.a.mulhw(4, guest(rm), guest(rs));
                } else {
                    self.a.mulhwu(4, guest(rm), guest(rs));
                }
                if accumulate {
                    self.a.addc(3, 3, guest(lo), false, false);
                    self.a.adde(4, 4, guest(hi), false, false);
                }
                self.a.mr(guest(hi), 4);
                self.a.mr(guest(lo), 3);
                if s {
                    self.a.or(0, 3, 4, true);
                    self.a.mfcr(12);
                    self.a.rlwimi(CPSR, 4, 0, 0, 0);
                    self.a.rlwimi(CPSR, 12, 1, 1, 1);
                    self.a.rlwinm(CPSR, CPSR, 0, 4, 1);
                }
            }
            Inst::Clz { rd, rm } => self.a.cntlzw(guest(rd), guest(rm)),
            Inst::Load { size: width, rd, rn, offset, up, pre, writeback } => {
                self.address(rn, offset, up, pre);
                let f = match width {
                    Size::Word => self.helpers.load32,
                    Size::Half | Size::SignedHalf => self.helpers.load16,
                    Size::Byte | Size::SignedByte => self.helpers.load8,
                };
                self.call(f);
                self.check_fault();
                match width {
                    Size::SignedHalf => self.a.extsh(3, 3),
                    Size::SignedByte => self.a.extsb(3, 3),
                    _ => {}
                }
                if rd == 15 {
                    self.interwork(29);
                } else {
                    self.a.mr(guest(rd), 3);
                }
                if let (true, Src::Reg(r)) = (writeback, rn) {
                    self.a.mr(guest(r), ADDR);
                }
                if rd == 15 {
                    self.leave(Pc::In(3), self.index + 1);
                }
            }
            Inst::Store { size: width, value, rn, offset, up, pre, writeback } => {
                self.address(Src::Reg(rn), offset, up, pre);
                let v = self.src(value, 5);
                self.a.mr(5, v);
                let f = match width {
                    Size::Word => self.helpers.store32,
                    Size::Half | Size::SignedHalf => self.helpers.store16,
                    Size::Byte | Size::SignedByte => self.helpers.store8,
                };
                self.call(f);
                self.check_fault();
                if writeback {
                    self.a.mr(guest(rn), ADDR);
                }
                self.check_flush(size);
            }
            Inst::Block { load, rn, list, up, pre, writeback, pc_value } => {
                let bytes = list.count_ones() as i32 * 4;
                // r29: the lowest address transferred.
                let first = match (up, pre) {
                    (true, false) => 0,
                    (true, true) => 4,
                    (false, true) => -bytes,
                    (false, false) => 4 - bytes,
                };
                let after = if up { bytes } else { -bytes };
                self.a.addi(ADDR, guest(rn), first);
                let regs = (0..16u8).filter(|r| list >> r & 1 != 0);
                for (i, r) in regs.clone().enumerate() {
                    self.a.addi(4, ADDR, i as i32 * 4);
                    if load {
                        self.call(self.helpers.load32);
                        self.check_fault();
                        self.a.stw(3, CTX_SCRATCH + i as i32 * 4, CTX);
                    } else {
                        if r == 15 {
                            self.a.li32(5, pc_value);
                        } else if r == rn && writeback && i != 0 {
                            self.a.addi(5, guest(rn), after);
                        } else {
                            self.a.mr(5, guest(r));
                        }
                        self.call(self.helpers.store32);
                        self.check_fault();
                    }
                }
                // Before the loads are committed: a loaded base wins.
                if writeback {
                    self.a.addi(guest(rn), guest(rn), after);
                }
                if load {
                    for (i, r) in regs.enumerate() {
                        let at = CTX_SCRATCH + i as i32 * 4;
                        if r == 15 {
                            self.a.lwz(3, at, CTX);
                            self.interwork(29);
                            self.leave(Pc::In(3), self.index + 1);
                        } else {
                            self.a.lwz(guest(r), at, CTX);
                        }
                    }
                } else {
                    self.check_flush(size);
                }
            }
            Inst::Branch { target, link } => {
                if let Some(lr) = link {
                    self.a.li32(guest(14), lr);
                }
                self.leave(Pc::Const(target), self.index + 1);
            }
            Inst::Exchange { rm, link, word_align } => {
                let v = self.src(rm, 3);
                self.a.mr(3, v);
                if let Some(lr) = link {
                    self.a.li32(guest(14), lr);
                }
                self.interwork(if word_align { 29 } else { 30 });
                self.leave(Pc::In(3), self.index + 1);
            }
            Inst::Jump { to } => {
                let v = self.src(to, 3);
                self.a.rlwinm(3, v, 0, 0, 30);
                self.leave(Pc::In(3), self.index + 1);
            }
            Inst::LongBranch { offset, link, to_arm } => {
                self.a.addi(3, guest(14), offset as i32);
                if to_arm {
                    self.a.rlwinm(3, 3, 0, 0, 29);
                    self.a.rlwinm(CPSR, CPSR, 0, 27, 25);
                }
                self.a.li32(guest(14), link);
                self.leave(Pc::In(3), self.index + 1);
            }
            Inst::Nop => {}
        }
    }

    /// r4: the address to access; r29: the base after adding the offset.
    fn address(&mut self, rn: Src, offset: Operand, up: bool, pre: bool) {
        let base = self.src(rn, 6);
        match offset {
            Operand::Imm { value, .. } => {
                let v = value as i32;
                self.a.addi(ADDR, base, if up { v } else { -v });
            }
            _ => {
                let (o, _) = self.operand(offset, false);
                if up {
                    self.a.add(ADDR, base, o);
                } else {
                    self.a.sub(ADDR, base, o);
                }
            }
        }
        self.a.mr(4, if pre { ADDR } else { base });
    }

    fn data(&mut self, op: u8, s: bool, rd: u8, rn: Src, operand: Operand) {
        let test = (8..=11).contains(&op);
        let logical = matches!(op, 0 | 1 | 8 | 9 | 12..=15);
        let to = if test {
            6
        } else if rd == 15 {
            7
        } else {
            guest(rd)
        };
        // Adding a small constant needs no second register.
        if let (false, 2 | 4, Src::Reg(n), Operand::Imm { value, .. }) = (s, op, rn, operand) {
            if value < 0x8000 {
                let v = value as i32;
                self.a.addi(to, guest(n), if op == 4 { v } else { -v });
                if rd == 15 {
                    self.leave(Pc::In(7), self.index + 1);
                }
                return;
            }
        }
        let (m, carry) = self.operand(operand, s && logical);
        let n = if op == 13 || op == 15 { 0 } else { self.src(rn, 4) };
        if matches!(op, 5..=7) {
            self.carry_in();
        }
        let a = &mut self.a;
        match op {
            0 | 8 => a.and(to, n, m, s),
            1 | 9 => a.xor(to, n, m, s),
            12 => a.or(to, n, m, s),
            13 => a.or(to, m, m, s),
            14 => a.andc(to, n, m, s),
            15 => a.nor(to, m, m, s),
            2 | 10 if s => a.subc(to, n, m, true, true),
            2 => a.sub(to, n, m),
            3 if s => a.subc(to, m, n, true, true),
            3 => a.sub(to, m, n),
            4 | 11 if s => a.addc(to, n, m, true, true),
            4 => a.add(to, n, m),
            5 => a.adde(to, n, m, s, s),
            6 => a.sube(to, n, m, s, s),
            _ => a.sube(to, m, n, s, s),
        }
        if s {
            if logical {
                self.flags_nz();
                if carry {
                    self.a.rlwimi(CPSR, 5, 29, 2, 2);
                }
            } else {
                self.flags_nzcv();
            }
        }
        if rd == 15 && !test {
            self.leave(Pc::In(7), self.index + 1);
        }
    }
}
