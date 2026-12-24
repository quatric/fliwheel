//! The Thumb decoder, again following the interpreter's reading of each form.

use super::ir::*;

fn field(w: u32, at: u32, len: u32) -> u8 {
    ((w >> at) & ((1 << len) - 1)) as u8
}

fn bit(w: u32, at: u32) -> bool {
    w >> at & 1 != 0
}

fn imm(value: u32) -> Operand {
    Operand::Imm { value, carry: None }
}

fn plain(rm: u8) -> Operand {
    Operand::Shifted { rm: Src::Reg(rm), kind: LSL, amount: 0 }
}

pub fn thumb(half: u16, pc: u32) -> Option<Decoded> {
    let w = half as u32;
    let always = |inst| Some(Decoded { cond: 14, inst });
    let data = |op: u8, s: bool, rd: u8, rn: Src, operand: Operand| {
        always(Inst::Data { op, s, rd, rn, operand })
    };
    let load = |size, rd, rn, offset| {
        always(Inst::Load { size, rd, rn, offset, up: true, pre: true, writeback: false })
    };
    let store = |size, rd, rn, offset| {
        always(Inst::Store { size, value: Src::Reg(rd), rn, offset, up: true, pre: true, writeback: false })
    };
    let next = pc.wrapping_add(2);
    let low = field(w, 0, 3);
    let mid = field(w, 3, 3);
    let high = field(w, 8, 3);

    // BL's second half in its BLX form.
    if w & 0xf800 == 0xe800 {
        let offset = (w & 0x7ff) << 1;
        return always(Inst::LongBranch { offset, link: next | 1, to_arm: true });
    }
    // B
    if w & 0xf800 == 0xe000 {
        let offset = ((w << 21) as i32 >> 20) as u32;
        return always(Inst::Branch { target: pc.wrapping_add(4).wrapping_add(offset), link: None });
    }
    // Add and subtract.
    if w & 0xf800 == 0x1800 {
        let other = field(w, 6, 3);
        let operand = if bit(w, 10) { imm(other as u32) } else { plain(other) };
        return data(if bit(w, 9) { 2 } else { 4 }, true, low, Src::Reg(mid), operand);
    }
    // Two-register ALU operations.
    if w & 0xfc00 == 0x4000 {
        let op = field(w, 6, 4);
        let shift = |kind| data(13, true, low, Src::Reg(low), Operand::ByReg { rm: Src::Reg(low), kind, rs: mid });
        return match op {
            2 => shift(LSL),
            3 => shift(LSR),
            4 => shift(ASR),
            7 => shift(ROR),
            9 => data(3, true, low, Src::Reg(mid), imm(0)),
            13 => always(Inst::Mul { s: true, rd: low, rm: low, rs: mid, add: None }),
            // The rest number their operations as ARM does.
            _ => data(op, true, low, Src::Reg(low), plain(mid)),
        };
    }
    // Shift by a constant.
    if w & 0xe000 == 0x0000 {
        let operand = Operand::Shifted { rm: Src::Reg(mid), kind: field(w, 11, 2), amount: field(w, 6, 5) };
        return data(13, true, low, Src::Reg(low), operand);
    }
    // MOV, CMP, ADD, SUB with an 8-bit immediate.
    if w & 0xe000 == 0x2000 {
        let op = [13, 10, 4, 2][field(w, 11, 2) as usize];
        return data(op, true, high, Src::Reg(high), imm(w & 0xff));
    }
    // High registers and BX.
    if w & 0xfc00 == 0x4400 {
        let rs = mid + 8 * bit(w, 6) as u8;
        let rd = low + 8 * bit(w, 7) as u8;
        let source = if rs == 15 { Src::Const(pc.wrapping_add(4)) } else { Src::Reg(rs) };
        let operand = match source {
            Src::Const(value) => imm(value),
            Src::Reg(r) => plain(r),
        };
        return match field(w, 8, 2) {
            3 => always(Inst::Exchange {
                rm: source,
                link: bit(w, 7).then_some(next | 1),
                word_align: true,
            }),
            2 if rd == 15 => always(Inst::Jump { to: source }),
            // The other forms read the PC oddly: interpreted.
            _ if rd == 15 => None,
            0 => data(4, false, rd, Src::Reg(rd), operand),
            1 => data(10, true, rd, Src::Reg(rd), operand),
            _ => data(13, false, rd, Src::Reg(rd), operand),
        };
    }
    // LDR from a literal pool.
    if w & 0xf800 == 0x4800 {
        let addr = pc.wrapping_add(4).wrapping_add((w & 0xff) * 4) & !3;
        return load(Size::Word, high, Src::Const(addr), imm(0));
    }
    // Loads and stores with a register offset.
    if w & 0xf000 == 0x5000 {
        let rd = low;
        let rn = Src::Reg(mid);
        let offset = plain(field(w, 6, 3));
        return if w & 0x0200 == 0 {
            let size = if bit(w, 10) { Size::Byte } else { Size::Word };
            if bit(w, 11) {
                load(size, rd, rn, offset)
            } else {
                store(size, rd, mid, offset)
            }
        } else {
            match (bit(w, 10), bit(w, 11)) {
                (false, false) => store(Size::Half, rd, mid, offset),
                (false, true) => load(Size::Half, rd, rn, offset),
                (true, false) => load(Size::SignedByte, rd, rn, offset),
                (true, true) => load(Size::SignedHalf, rd, rn, offset),
            }
        };
    }
    // Words, bytes and halfwords with an immediate offset.
    if w & 0xe000 == 0x6000 || w & 0xf000 == 0x8000 {
        let (size, scale) = if w & 0xf000 == 0x8000 {
            (Size::Half, 2)
        } else if bit(w, 12) {
            (Size::Byte, 1)
        } else {
            (Size::Word, 4)
        };
        let offset = imm(field(w, 6, 5) as u32 * scale);
        return if bit(w, 11) { load(size, low, Src::Reg(mid), offset) } else { store(size, low, mid, offset) };
    }
    // Relative to SP.
    if w & 0xf000 == 0x9000 {
        let offset = imm((w & 0xff) * 4);
        return if bit(w, 11) {
            load(Size::Word, high, Src::Reg(13), offset)
        } else {
            store(Size::Word, high, 13, offset)
        };
    }
    // ADD Rd, PC/SP, #imm
    if w & 0xf000 == 0xa000 {
        let value = (w & 0xff) * 4;
        return if bit(w, 11) {
            data(4, false, high, Src::Reg(13), imm(value))
        } else {
            data(13, false, high, Src::Reg(high), imm((pc.wrapping_add(4) & !2).wrapping_add(value)))
        };
    }
    // ADD SP, #±imm
    if w & 0xff00 == 0xb000 {
        let op = if bit(w, 7) { 2 } else { 4 };
        return data(op, false, 13, Src::Reg(13), imm((w & 0x7f) * 4));
    }
    // PUSH and POP.
    if w & 0xf600 == 0xb400 {
        let pop = bit(w, 11);
        let extra = if !bit(w, 8) { 0 } else if pop { 1 << 15 } else { 1 << 14 };
        let list = (w & 0xff) as u16 | extra;
        if list == 0 {
            return None;
        }
        return always(Inst::Block {
            load: pop,
            rn: 13,
            list,
            up: pop,
            pre: !pop,
            writeback: true,
            pc_value: 0,
        });
    }
    // LDMIA and STMIA.
    if w & 0xf000 == 0xc000 {
        let list = (w & 0xff) as u16;
        if list == 0 {
            return None;
        }
        return always(Inst::Block {
            load: bit(w, 11),
            rn: high,
            list,
            up: true,
            pre: false,
            writeback: true,
            pc_value: 0,
        });
    }
    // Conditional branches; condition 15 is SWI.
    if w & 0xf000 == 0xd000 {
        let cond = field(w, 8, 4);
        if cond == 15 {
            return None;
        }
        let offset = (w as u8 as i8 as u32) << 1;
        let target = pc.wrapping_add(4).wrapping_add(offset);
        return Some(Decoded { cond, inst: Inst::Branch { target, link: None } });
    }
    // BL, in two halves.
    if w & 0xf000 == 0xf000 {
        let offset = w & 0x7ff;
        return if bit(w, 11) {
            always(Inst::LongBranch { offset: offset << 1, link: next | 1, to_arm: false })
        } else {
            let high = ((offset << 21) as i32 >> 9) as u32;
            data(13, false, 14, Src::Reg(14), imm(pc.wrapping_add(4).wrapping_add(high)))
        };
    }
    None
}
