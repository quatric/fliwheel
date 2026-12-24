//! What one guest instruction does, and the ARM decoder for it. Anything not
//! described here is left to the interpreter.

/// A value read by an instruction. Reads of the PC become constants.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Src {
    Reg(u8),
    Const(u32),
}

pub const LSL: u8 = 0;
pub const LSR: u8 = 1;
pub const ASR: u8 = 2;
pub const ROR: u8 = 3;

/// The second operand of a data instruction, or a load's register offset.
#[derive(Clone, Copy, Debug)]
pub enum Operand {
    /// `carry` is what a logical instruction puts in C, if it changes it.
    Imm { value: u32, carry: Option<u32> },
    /// Shifted by a constant; `amount` 0 has ARM's special meanings.
    Shifted { rm: Src, kind: u8, amount: u8 },
    /// Shifted by the low byte of a register.
    ByReg { rm: Src, kind: u8, rs: u8 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Size {
    Word,
    Byte,
    Half,
    SignedByte,
    SignedHalf,
}

#[derive(Clone, Copy, Debug)]
pub enum Inst {
    /// The sixteen ALU operations, by ARM's numbering. `rd` 15 is a jump.
    Data { op: u8, s: bool, rd: u8, rn: Src, operand: Operand },
    Mul { s: bool, rd: u8, rm: u8, rs: u8, add: Option<u8> },
    MulLong { signed: bool, accumulate: bool, s: bool, hi: u8, lo: u8, rm: u8, rs: u8 },
    Clz { rd: u8, rm: u8 },
    Load { size: Size, rd: u8, rn: Src, offset: Operand, up: bool, pre: bool, writeback: bool },
    Store { size: Size, value: Src, rn: u8, offset: Operand, up: bool, pre: bool, writeback: bool },
    /// LDM/STM. `pc_value` is what storing the PC writes.
    Block { load: bool, rn: u8, list: u16, up: bool, pre: bool, writeback: bool, pc_value: u32 },
    Branch { target: u32, link: Option<u32> },
    /// Jump to a register, bit 0 choosing Thumb. `word_align` also clears
    /// bit 1 of an ARM target.
    Exchange { rm: Src, link: Option<u32>, word_align: bool },
    /// Jump within Thumb.
    Jump { to: Src },
    /// The second half of Thumb's BL: to LR plus `offset`.
    LongBranch { offset: u32, link: u32, to_arm: bool },
    Nop,
}

#[derive(Clone, Copy, Debug)]
pub struct Decoded {
    pub cond: u8,
    pub inst: Inst,
}

fn field(w: u32, at: u32, len: u32) -> u8 {
    ((w >> at) & ((1 << len) - 1)) as u8
}

fn bit(w: u32, at: u32) -> bool {
    w >> at & 1 != 0
}

/// Decode the ARM instruction `w` at `pc`, the way the interpreter reads it.
pub fn arm(w: u32, pc: u32) -> Option<Decoded> {
    let cond = (w >> 28) as u8;
    let always = |inst| Some(Decoded { cond: 14, inst });
    if cond == 15 {
        // BLX <imm> changes state; the rest of this space are hints.
        return if field(w, 25, 3) == 0b101 { None } else { always(Inst::Nop) };
    }
    let some = |inst| Some(Decoded { cond, inst });
    let rn = field(w, 16, 4);
    let rd = field(w, 12, 4);
    let rs = field(w, 8, 4);
    let rm = field(w, 0, 4);
    // A register read `ahead` bytes past the instruction when it is the PC.
    let read = |r: u8, ahead: u32| {
        if r == 15 {
            Src::Const(pc.wrapping_add(ahead))
        } else {
            Src::Reg(r)
        }
    };

    // ARMv5 additions come first, as in the interpreter.
    if w & 0x0fff_fff0 == 0x012f_ff30 {
        return some(Inst::Exchange { rm: read(rm, 4), link: Some(pc.wrapping_add(4)), word_align: false });
    }
    if w & 0x0fff_0ff0 == 0x016f_0f10 {
        return if rd == 15 || rm == 15 { None } else { some(Inst::Clz { rd, rm }) };
    }
    if w & 0x0f90_0ff0 == 0x0100_0050 || w & 0x0f90_0090 == 0x0100_0080 || w & 0x0e10_00d0 == 0x0000_00d0 {
        return None;
    }

    if w & 0x0e00_0000 == 0x0a00_0000 {
        let offset = ((w << 8) as i32 >> 6) as u32;
        return some(Inst::Branch {
            target: pc.wrapping_add(8).wrapping_add(offset),
            link: bit(w, 24).then(|| pc.wrapping_add(4)),
        });
    }
    if w & 0x0fff_fff0 == 0x012f_ff10 {
        return some(Inst::Exchange { rm: read(rm, 4), link: None, word_align: false });
    }
    // SWP and the status register moves.
    if w & 0x0fb0_0ff0 == 0x0100_0090 || w & 0x0fb0_0000 == 0x0320_0000 || w & 0x0f90_0ff0 == 0x0100_0000 {
        return None;
    }

    let data = w & 0x0e00_0010 == 0 || w & 0x0e00_0090 == 0x10 || w & 0x0e00_0000 == 0x0200_0000;
    if data {
        let op = field(w, 21, 4);
        let s = bit(w, 20);
        let by_reg = !bit(w, 25) && bit(w, 4);
        let operand = if bit(w, 25) {
            let rot = field(w, 8, 4) as u32 * 2;
            let imm = w & 0xff;
            // The interpreter clears C for an unrotated immediate.
            let carry = if rot == 0 { 0 } else { imm >> ((rot - 1) % 32) & 1 };
            Operand::Imm { value: imm.rotate_right(rot), carry: Some(carry) }
        } else if by_reg {
            if rs == 15 {
                return None;
            }
            Operand::ByReg { rm: read(rm, 12), kind: field(w, 5, 2), rs }
        } else {
            Operand::Shifted { rm: read(rm, 8), kind: field(w, 5, 2), amount: field(w, 7, 5) }
        };
        let writes = !(8..=11).contains(&op);
        if rd == 15 && (s || !writes) {
            return None;
        }
        return some(Inst::Data { op, s, rd, rn: read(rn, if by_reg { 12 } else { 8 }), operand });
    }

    if w & 0x0fc0_00f0 == 0x90 {
        // Rd is in the Rn position.
        let add = bit(w, 21).then_some(rd);
        if rn == 15 || rm == 15 || rs == 15 || add == Some(15) {
            return None;
        }
        return some(Inst::Mul { s: bit(w, 20), rd: rn, rm, rs, add });
    }
    if w & 0x0f80_00f0 == 0x0080_0090 {
        if rn == 15 || rd == 15 || rm == 15 || rs == 15 {
            return None;
        }
        return some(Inst::MulLong {
            signed: bit(w, 22),
            accumulate: bit(w, 21),
            s: bit(w, 20),
            hi: rn,
            lo: rd,
            rm,
            rs,
        });
    }

    let p = bit(w, 24);
    let up = bit(w, 23);
    let l = bit(w, 20);
    let writeback = !p || bit(w, 21);

    let single_imm = w & 0x0e00_0000 == 0x0400_0000;
    let single_reg = w & 0x0e00_0010 == 0x0600_0000;
    let half_reg = w & 0x0e40_0f90 == 0x90;
    let half_imm = w & 0x0e40_0090 == 0x0040_0090;
    if single_imm || single_reg || half_reg || half_imm {
        let (size, offset) = if single_imm || single_reg {
            let size = if bit(w, 22) { Size::Byte } else { Size::Word };
            let offset = if single_imm {
                Operand::Imm { value: w & 0xfff, carry: None }
            } else {
                if rm == 15 {
                    return None;
                }
                Operand::Shifted { rm: Src::Reg(rm), kind: field(w, 5, 2), amount: field(w, 7, 5) }
            };
            (size, offset)
        } else {
            let size = match (bit(w, 6), bit(w, 5)) {
                (false, true) => Size::Half,
                (true, false) if l => Size::SignedByte,
                (true, true) if l => Size::SignedHalf,
                _ => return None,
            };
            if !l && size != Size::Half {
                return None;
            }
            let offset = if half_reg {
                if rm == 15 {
                    return None;
                }
                Operand::Shifted { rm: Src::Reg(rm), kind: LSL, amount: 0 }
            } else {
                Operand::Imm { value: (rs as u32) << 4 | rm as u32, carry: None }
            };
            (size, offset)
        };
        if rn == 15 && writeback {
            return None;
        }
        return some(if l {
            if rd == 15 && size != Size::Word {
                return None;
            }
            Inst::Load { size, rd, rn: read(rn, 8), offset, up, pre: p, writeback: writeback && rd != rn }
        } else {
            if rn == 15 {
                return None;
            }
            Inst::Store { size, value: read(rd, 12), rn, offset, up, pre: p, writeback }
        });
    }

    if w & 0x0e00_0000 == 0x0800_0000 {
        let list = w as u16;
        // The user-bank forms and odd corners stay interpreted.
        if bit(w, 22) || list == 0 || rn == 15 {
            return None;
        }
        return some(Inst::Block {
            load: l,
            rn,
            list,
            up,
            pre: p,
            writeback: bit(w, 21),
            pc_value: pc.wrapping_add(12),
        });
    }
    None
}
