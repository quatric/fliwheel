//! Run random instructions through the recompiler and the interpreter and
//! compare registers, flags and memory. Only meaningful on PowerPC.

use armv4t_emu::{reg, Cpu, Mode};

use super::{emit, ir, thumb, Jit};
use crate::error::MemResult;
use crate::memory::{armv4t_adaptor::MemoryAdapter, Memory};

const CODE: u32 = 0x1800_0000;
const DATA: usize = 0x1000;

/// Every data address lands in one small array, so random bases are safe.
struct Bus {
    code: Vec<u8>,
    data: Vec<u8>,
}

impl Bus {
    fn at(addr: u32) -> usize {
        addr as usize % DATA
    }
    fn read<const N: usize>(&self, addr: u32) -> [u8; N] {
        std::array::from_fn(|i| self.data[Bus::at(addr.wrapping_add(i as u32))])
    }
    fn write<const N: usize>(&mut self, addr: u32, v: [u8; N]) {
        for (i, &b) in v.iter().enumerate() {
            self.data[Bus::at(addr.wrapping_add(i as u32))] = b;
        }
    }
}

impl Memory for Bus {
    fn r8(&mut self, a: u32) -> MemResult<u8> {
        Ok(self.read::<1>(a)[0])
    }
    fn r16(&mut self, a: u32) -> MemResult<u16> {
        Ok(u16::from_le_bytes(self.read(a)))
    }
    fn r32(&mut self, a: u32) -> MemResult<u32> {
        Ok(u32::from_le_bytes(self.read(a)))
    }
    fn w8(&mut self, a: u32, v: u8) -> MemResult<()> {
        self.write(a, [v]);
        Ok(())
    }
    fn w16(&mut self, a: u32, v: u16) -> MemResult<()> {
        self.write(a, v.to_le_bytes());
        Ok(())
    }
    fn w32(&mut self, a: u32, v: u32) -> MemResult<()> {
        self.write(a, v.to_le_bytes());
        Ok(())
    }
    // Past the program: a software interrupt, which ends a block.
    fn x16(&mut self, a: u32) -> MemResult<u16> {
        let at = a.wrapping_sub(CODE) as usize;
        Ok(self.code.get(at..at + 2).map_or(0xdf00, |b| u16::from_le_bytes([b[0], b[1]])))
    }
    fn x32(&mut self, a: u32) -> MemResult<u32> {
        let at = a.wrapping_sub(CODE) as usize;
        Ok(self.code.get(at..at + 4).map_or(0xef00_0000, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])))
    }
}

struct Random(u32);

impl Random {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }
    /// A register value, often one of the awkward ones.
    fn value(&mut self) -> u32 {
        const EDGES: [u32; 10] =
            [0, 1, 2, 31, 32, 33, 0x7fff_ffff, 0x8000_0000, 0xffff_ffff, 0x100];
        let v = self.next();
        if v & 3 == 0 {
            EDGES[(v >> 8) as usize % EDGES.len()]
        } else {
            self.next()
        }
    }
    /// A translatable Thumb instruction of the wanted class.
    fn half(&mut self, at: u32, jump: bool) -> u16 {
        loop {
            let w = self.next() as u16;
            match thumb::thumb(w, at) {
                Some(d) if emit::ends_block(&d.inst) == jump && !matches!(d.inst, ir::Inst::Nop) => {
                    return w
                }
                _ => {}
            }
        }
    }
    /// A translatable instruction of the wanted class.
    fn inst(&mut self, at: u32, jump: bool) -> u32 {
        loop {
            let w = self.next();
            let pick = self.next() % 10;
            let w = match pick {
                // Data processing: immediate, shifted and register-shifted.
                0 => w & 0xf1ff_ffff | 0x0200_0000,
                1 => w & 0xf1ff_ffef,
                2 => w & 0xf1ff_ff7f | 0x10,
                // Multiplies.
                3 => w & 0xf0ff_ff0f | 0x90,
                // Single and halfword transfers.
                4 => w & 0xf1ff_ffff | 0x0400_0000,
                5 => w & 0xf1ff_ffef | 0x0600_0000,
                6 => w & 0xf1ff_ffff | 0x90,
                7 => w & 0xf1ff_ffff | 0x0800_0000,
                8 => w & 0xf000_0f0f | 0x016f_0f10 & !0xf000_f00f | (w & 0xf000),
                _ => w,
            };
            // Mostly unconditional.
            let w = if self.next() & 1 == 0 { w & 0x0fff_ffff | 0xe000_0000 } else { w };
            match ir::arm(w, at) {
                Some(d) if emit::ends_block(&d.inst) == jump && !matches!(d.inst, ir::Inst::Nop) => {
                    return w
                }
                _ => {}
            }
        }
    }
}

/// `None` if `trials` random programs behaved the same both ways, else what
/// differed first.
pub fn run(seed: u32, trials: u32) -> Option<String> {
    let mut rng = Random(seed | 1);
    let mut jit = Jit::new();
    for trial in 0..trials {
        // Short programs first, so a failure names few instructions.
        let body = 1 + (trial * 8 / trials) as usize;
        let thumb = trial & 1 != 0;
        let size = if thumb { 2 } else { 4 };
        let count = body + (rng.next() & 1) as usize;
        let mut code = Vec::new();
        for i in 0..count {
            let at = CODE + (i * size) as u32;
            if thumb {
                code.extend_from_slice(&rng.half(at, i == body).to_le_bytes());
            } else {
                code.extend_from_slice(&rng.inst(at, i == body).to_le_bytes());
            }
        }
        let data: Vec<u8> = (0..DATA).map(|_| rng.next() as u8).collect();
        let mut start = Cpu::new();
        for r in 0..15 {
            start.reg_set(Mode::User, r, rng.value());
        }
        start.reg_set(Mode::User, reg::PC, CODE);
        start.reg_set(Mode::User, reg::CPSR, rng.next() & 0xf000_0000 | 0x10 | (thumb as u32) << 5);
        let initial: Vec<u32> = (0..17).map(|r| start.reg_get(Mode::User, r)).collect();

        let mut slow = (start, Bus { code: code.clone(), data: data.clone() });
        for _ in 0..count {
            let at = slow.0.pc();
            if at.wrapping_sub(CODE) >= code.len() as u32 || slow.0.thumb_mode() != thumb {
                break;
            }
            let mut mem = MemoryAdapter::new(&mut slow.1);
            slow.0.step(&mut mem);
        }

        let mut fast = Cpu::new();
        for r in 0..17 {
            fast.reg_set(Mode::User, r, initial[r as usize]);
        }
        let mut bus = Bus { code: code.clone(), data };
        jit.flush();
        // A taken branch may land back inside the program; run it once.
        let ran = jit.run(&mut fast, &mut bus, |_| false, count as u64);

        let differs: Vec<String> = (0..17u8)
            .filter(|&r| fast.reg_get(Mode::User, r) != slow.0.reg_get(Mode::User, r))
            .map(|r| {
                format!("r{}={:08x} want {:08x}", r, fast.reg_get(Mode::User, r), slow.0.reg_get(Mode::User, r))
            })
            .collect();
        let memory = bus.data.iter().zip(&slow.1.data).position(|(a, b)| a != b);
        if !differs.is_empty() || memory.is_some() {
            let words: Vec<String> = code
                .chunks(size)
                .map(|c| c.iter().rev().map(|b| format!("{:02x}", b)).collect())
                .collect();
            let regs: Vec<String> = initial.iter().map(|v| format!("{:x}", v)).collect();
            return Some(format!(
                "trial {} ran {} code [{}] {} memory at {:x?} from [{}]",
                trial,
                ran,
                words.join(" "),
                differs.join(", "),
                memory,
                regs.join(" ")
            ));
        }
    }
    None
}
