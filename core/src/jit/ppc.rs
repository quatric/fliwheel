//! The 32-bit PowerPC instructions the recompiler emits, as words.

pub type R = u32;

pub struct Asm {
    pub code: Vec<u32>,
}

const LR: u32 = 8;
const XER: u32 = 1;
const CTR: u32 = 9;

/// A forward branch waiting for its target.
#[derive(Clone, Copy)]
pub struct Fixup(usize);

impl Asm {
    pub fn new() -> Asm {
        Asm { code: Vec::with_capacity(512) }
    }

    fn put(&mut self, w: u32) {
        self.code.push(w);
    }

    fn d(&mut self, op: u32, rt: R, ra: R, imm: u32) {
        self.put(op << 26 | rt << 21 | ra << 16 | (imm & 0xffff));
    }

    fn x(&mut self, rt: R, ra: R, rb: R, xo: u32, rc: bool) {
        self.put(31 << 26 | rt << 21 | ra << 16 | rb << 11 | xo << 1 | rc as u32);
    }

    pub fn addi(&mut self, rd: R, ra: R, imm: i32) {
        self.d(14, rd, ra, imm as u32);
    }
    pub fn addic(&mut self, rd: R, ra: R, imm: i32) {
        self.d(12, rd, ra, imm as u32);
    }
    pub fn subfic(&mut self, rd: R, ra: R, imm: i32) {
        self.d(8, rd, ra, imm as u32);
    }
    pub fn li32(&mut self, rd: R, v: u32) {
        if (v as i32) >= -0x8000 && (v as i32) < 0x8000 {
            self.d(14, rd, 0, v);
        } else {
            self.d(15, rd, 0, v >> 16);
            if v & 0xffff != 0 {
                self.ori(rd, rd, v);
            }
        }
    }
    pub fn ori(&mut self, ra: R, rs: R, imm: u32) {
        self.d(24, rs, ra, imm);
    }
    pub fn xoris(&mut self, ra: R, rs: R, imm: u32) {
        self.d(27, rs, ra, imm);
    }
    pub fn andi_(&mut self, ra: R, rs: R, imm: u32) {
        self.d(28, rs, ra, imm);
    }
    pub fn andis_(&mut self, ra: R, rs: R, imm: u32) {
        self.d(29, rs, ra, imm);
    }
    pub fn lwz(&mut self, rd: R, off: i32, ra: R) {
        self.d(32, rd, ra, off as u32);
    }
    pub fn stw(&mut self, rs: R, off: i32, ra: R) {
        self.d(36, rs, ra, off as u32);
    }
    pub fn stwu(&mut self, rs: R, off: i32, ra: R) {
        self.d(37, rs, ra, off as u32);
    }
    pub fn lmw(&mut self, rd: R, off: i32, ra: R) {
        self.d(46, rd, ra, off as u32);
    }
    pub fn stmw(&mut self, rs: R, off: i32, ra: R) {
        self.d(47, rs, ra, off as u32);
    }
    pub fn cmpwi(&mut self, ra: R, imm: i32) {
        self.d(11, 0, ra, imm as u32);
    }
    pub fn cmplwi(&mut self, ra: R, imm: u32) {
        self.d(10, 0, ra, imm);
    }

    // Arithmetic: rd = ra ? rb.  `o` also records overflow in XER.
    fn arith(&mut self, rd: R, ra: R, rb: R, xo: u32, o: bool, rc: bool) {
        self.x(rd, ra, rb, xo | (o as u32) << 9, rc);
    }
    pub fn add(&mut self, rd: R, ra: R, rb: R) {
        self.arith(rd, ra, rb, 266, false, false);
    }
    pub fn addc(&mut self, rd: R, ra: R, rb: R, o: bool, rc: bool) {
        self.arith(rd, ra, rb, 10, o, rc);
    }
    pub fn adde(&mut self, rd: R, ra: R, rb: R, o: bool, rc: bool) {
        self.arith(rd, ra, rb, 138, o, rc);
    }
    /// rd = a - b
    pub fn sub(&mut self, rd: R, a: R, b: R) {
        self.arith(rd, b, a, 40, false, false);
    }
    /// rd = a - b, with the carry (no borrow) in XER.
    pub fn subc(&mut self, rd: R, a: R, b: R, o: bool, rc: bool) {
        self.arith(rd, b, a, 8, o, rc);
    }
    /// rd = a - b - !carry
    pub fn sube(&mut self, rd: R, a: R, b: R, o: bool, rc: bool) {
        self.arith(rd, b, a, 136, o, rc);
    }
    pub fn mullw(&mut self, rd: R, ra: R, rb: R) {
        self.arith(rd, ra, rb, 235, false, false);
    }
    pub fn mulhw(&mut self, rd: R, ra: R, rb: R) {
        self.arith(rd, ra, rb, 75, false, false);
    }
    pub fn mulhwu(&mut self, rd: R, ra: R, rb: R) {
        self.arith(rd, ra, rb, 11, false, false);
    }

    // Logic: ra = rs ? rb.
    pub fn and(&mut self, ra: R, rs: R, rb: R, rc: bool) {
        self.x(rs, ra, rb, 28, rc);
    }
    pub fn or(&mut self, ra: R, rs: R, rb: R, rc: bool) {
        self.x(rs, ra, rb, 444, rc);
    }
    pub fn xor(&mut self, ra: R, rs: R, rb: R, rc: bool) {
        self.x(rs, ra, rb, 316, rc);
    }
    pub fn andc(&mut self, ra: R, rs: R, rb: R, rc: bool) {
        self.x(rs, ra, rb, 60, rc);
    }
    pub fn nor(&mut self, ra: R, rs: R, rb: R, rc: bool) {
        self.x(rs, ra, rb, 124, rc);
    }
    pub fn mr(&mut self, ra: R, rs: R) {
        if ra != rs {
            self.or(ra, rs, rs, false);
        }
    }
    pub fn slw(&mut self, ra: R, rs: R, rb: R) {
        self.x(rs, ra, rb, 24, false);
    }
    pub fn srw(&mut self, ra: R, rs: R, rb: R) {
        self.x(rs, ra, rb, 536, false);
    }
    pub fn sraw(&mut self, ra: R, rs: R, rb: R) {
        self.x(rs, ra, rb, 792, false);
    }
    pub fn srawi(&mut self, ra: R, rs: R, sh: u32) {
        self.x(rs, ra, sh, 824, false);
    }
    pub fn cntlzw(&mut self, ra: R, rs: R) {
        self.x(rs, ra, 0, 26, false);
    }
    pub fn extsb(&mut self, ra: R, rs: R) {
        self.x(rs, ra, 0, 954, false);
    }
    pub fn extsh(&mut self, ra: R, rs: R) {
        self.x(rs, ra, 0, 922, false);
    }
    /// Rotate left by `sh`, keep bits `mb..=me` (bit 0 is the top one).
    pub fn rlwinm(&mut self, ra: R, rs: R, sh: u32, mb: u32, me: u32) {
        self.put(21 << 26 | rs << 21 | ra << 16 | (sh & 31) << 11 | mb << 6 | me << 1);
    }
    /// The same, inserted into `ra` under the mask.
    pub fn rlwimi(&mut self, ra: R, rs: R, sh: u32, mb: u32, me: u32) {
        self.put(20 << 26 | rs << 21 | ra << 16 | (sh & 31) << 11 | mb << 6 | me << 1);
    }
    pub fn rotlw(&mut self, ra: R, rs: R, rb: R) {
        self.put(23 << 26 | rs << 21 | ra << 16 | rb << 11 | 31 << 1);
    }

    pub fn mfcr(&mut self, rd: R) {
        self.x(rd, 0, 0, 19, false);
    }
    fn spr(&mut self, r: R, spr: u32, xo: u32) {
        self.put(31 << 26 | r << 21 | (spr & 31) << 16 | (spr >> 5) << 11 | xo << 1);
    }
    pub fn mfxer(&mut self, rd: R) {
        self.spr(rd, XER, 339);
    }
    pub fn mflr(&mut self, rd: R) {
        self.spr(rd, LR, 339);
    }
    pub fn mtlr(&mut self, rs: R) {
        self.spr(rs, LR, 467);
    }
    pub fn mtctr(&mut self, rs: R) {
        self.spr(rs, CTR, 467);
    }
    pub fn bctrl(&mut self) {
        self.put(0x4e80_0421);
    }
    pub fn blr(&mut self) {
        self.put(0x4e80_0020);
    }

    /// Branch, to be bound later, when CR0's `bit` is (or is not) set.
    /// Bits: 0 less, 1 greater, 2 equal.
    pub fn bc(&mut self, if_set: bool, bit: u32) -> Fixup {
        let bo = if if_set { 12 } else { 4 };
        self.put(16 << 26 | bo << 21 | bit << 16);
        Fixup(self.code.len() - 1)
    }
    pub fn b(&mut self) -> Fixup {
        self.put(18 << 26);
        Fixup(self.code.len() - 1)
    }
    pub fn bind(&mut self, f: Fixup) {
        let off = ((self.code.len() - f.0) * 4) as u32;
        let w = &mut self.code[f.0];
        if *w >> 26 == 18 {
            *w |= off & 0x03ff_fffc;
        } else {
            debug_assert!(off < 0x8000);
            *w |= off & 0xfffc;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Words from powerpc-eabi-as.
    #[test]
    fn encodings() {
        let mut a = Asm::new();
        a.addi(3, 4, -1);
        a.addc(3, 4, 5, true, true);
        a.sub(3, 4, 5);
        a.or(3, 4, 5, false);
        a.rlwinm(3, 4, 5, 6, 7);
        a.mfxer(11);
        a.mtctr(12);
        a.stwu(1, -112, 1);
        a.mfcr(0);
        a.srawi(3, 4, 5);
        assert_eq!(
            a.code,
            [
                0x3864_ffff, 0x7c64_2c15, 0x7c65_2050, 0x7c83_2b78, 0x5483_298e,
                0x7d61_02a6, 0x7d89_03a6, 0x9421_ff90, 0x7c00_0026, 0x7c83_2e70,
            ]
        );
    }
}
