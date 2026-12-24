//! A recompiler from ARM to 32-bit PowerPC, for the Wii. Blocks of guest
//! code are translated once and then run natively; whatever it does not
//! handle is left to the interpreter.
//!
//! The host supplies `fw_jit_sync(start, bytes)`, which makes freshly written
//! code visible to the instruction cache.

mod emit;
mod ir;
mod ppc;
pub mod selftest;
mod thumb;

use std::ffi::c_void;

use armv4t_emu::Cpu;

use crate::memory::Memory;

/// Room for translated code, in words.
const CODE_WORDS: usize = 1 << 20;
const SLOTS: usize = 1 << 14;
const MAX_INSTS: usize = 32;
/// Code is only translated inside one window this size, whose writes are
/// watched at `LINE` granularity.
const WINDOW: u32 = 1 << 24;
const LINE: u32 = 256;

/// What a block and its memory routines share. The first fields are read by
/// the generated code at the offsets in [`emit`].
#[repr(C)]
pub struct Ctx {
    regs: *mut u32,
    fault: u32,
    flush: u32,
    scratch: [u32; 16],
    mem: *mut c_void,
    window: u32,
    /// One flag per `LINE` of the window that holds translated code.
    lines: *const u8,
}

#[derive(Clone, Copy)]
struct Slot {
    pc: u32,
    /// Instructions in the block; 0 when the first one is not translatable.
    len: u32,
    code: u32,
}

const EMPTY: Slot = Slot { pc: u32::MAX, len: 0, code: 0 };

pub struct Jit {
    /// Never grows, so blocks stay where they were written.
    code: Vec<u32>,
    slots: Vec<Slot>,
    lines: Vec<u8>,
    window: Option<u32>,
}

impl std::fmt::Debug for Jit {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Jit({} words)", self.code.len())
    }
}

/// Translated code belongs to one machine: a copy starts with none.
impl Clone for Jit {
    fn clone(&self) -> Jit {
        Jit::new()
    }
}

impl Default for Jit {
    fn default() -> Self {
        Self::new()
    }
}

impl Jit {
    pub fn new() -> Jit {
        Jit {
            code: Vec::with_capacity(CODE_WORDS),
            slots: vec![EMPTY; SLOTS],
            lines: vec![0; (WINDOW / LINE) as usize],
            window: None,
        }
    }

    /// Forget every block.
    pub fn flush(&mut self) {
        self.code.clear();
        self.slots.iter_mut().for_each(|s| *s = EMPTY);
        self.lines.iter_mut().for_each(|l| *l = 0);
    }

    /// Run translated blocks from the current PC, at most `limit`
    /// instructions, stopping before any address `barrier` claims. Returns
    /// how many ran; 0 means the interpreter must take the next one.
    pub fn run<M: Memory>(
        &mut self,
        cpu: &mut Cpu,
        mem: &mut M,
        barrier: impl Fn(u32) -> bool,
        limit: u64,
    ) -> u64 {
        if !cfg!(target_arch = "powerpc") {
            return 0;
        }
        let mut ctx = Ctx {
            regs: cpu.regs_ptr(),
            fault: 0,
            flush: 0,
            scratch: [0; 16],
            mem: mem as *mut M as *mut c_void,
            window: 0,
            lines: self.lines.as_ptr(),
        };
        let mut ran = 0;
        while ran < limit {
            let pc = cpu.pc();
            if barrier(pc) {
                break;
            }
            let slot = self.slot(mem, pc, cpu.thumb_mode(), &barrier);
            if slot.len == 0 || slot.len as u64 > limit - ran {
                break;
            }
            ctx.window = self.window.unwrap_or(0);
            // SAFETY: `slot.code` indexes a whole function written by
            // `translate`, and `ctx` outlives the call.
            let done = unsafe { enter(self.code.as_ptr().add(slot.code as usize), &mut ctx) };
            ran += done as u64;
            if ctx.flush != 0 {
                ctx.flush = 0;
                self.flush();
            }
            if ctx.fault != 0 || done == 0 {
                break;
            }
        }
        ran
    }

    fn slot<M: Memory>(&mut self, mem: &mut M, pc: u32, thumb: bool, barrier: &impl Fn(u32) -> bool) -> Slot {
        let index = (pc >> 1) as usize % SLOTS;
        // Instructions are halfword aligned: bit 0 tells the states apart.
        let key = pc | thumb as u32;
        if self.slots[index].pc != key {
            let found = self.translate(mem, pc, thumb, barrier);
            // Translating may have flushed the table.
            self.slots[index] = Slot { pc: key, ..found };
        }
        self.slots[index]
    }

    fn translate<M: Memory>(&mut self, mem: &mut M, pc: u32, thumb: bool, barrier: &impl Fn(u32) -> bool) -> Slot {
        let window = *self.window.get_or_insert(pc & !(WINDOW - 1));
        let size = if thumb { 2 } else { 4 };
        let mut insts = Vec::new();
        let mut at = pc;
        while insts.len() < MAX_INSTS && at.wrapping_sub(window) < WINDOW && !barrier(at) {
            let decoded = if thumb {
                mem.x16(at).ok().and_then(|half| self::thumb::thumb(half, at))
            } else {
                mem.x32(at).ok().and_then(|word| ir::arm(word, at))
            };
            let Some(d) = decoded else { break };
            let last = emit::ends_block(&d.inst);
            insts.push(d);
            at = at.wrapping_add(size);
            if last {
                break;
            }
        }
        if insts.is_empty() {
            return Slot { pc, len: 0, code: 0 };
        }
        let helpers = emit::Helpers {
            load32: load32::<M> as usize as u32,
            load16: load16::<M> as usize as u32,
            load8: load8::<M> as usize as u32,
            store32: store32::<M> as usize as u32,
            store16: store16::<M> as usize as u32,
            store8: store8::<M> as usize as u32,
        };
        let block = emit::block(&insts, pc, size, &helpers);
        if self.code.len() + block.len() > CODE_WORDS {
            self.flush();
        }
        let start = self.code.len();
        self.code.extend_from_slice(&block);
        // SAFETY: the range was just written.
        unsafe { sync(self.code.as_ptr().add(start), block.len() * 4) };
        for line in (pc - window) / LINE..=(at - 1 - window) / LINE {
            self.lines[line as usize] = 1;
        }
        Slot { pc, len: insts.len() as u32, code: start as u32 }
    }
}

#[cfg(target_arch = "powerpc")]
unsafe fn enter(code: *const u32, ctx: &mut Ctx) -> u32 {
    let f: extern "C" fn(*mut Ctx) -> u32 = std::mem::transmute(code);
    f(ctx)
}

#[cfg(not(target_arch = "powerpc"))]
unsafe fn enter(_code: *const u32, _ctx: &mut Ctx) -> u32 {
    0
}

#[cfg(target_arch = "powerpc")]
unsafe fn sync(start: *const u32, bytes: usize) {
    extern "C" {
        fn fw_jit_sync(start: *const u32, bytes: u32);
    }
    fw_jit_sync(start, bytes as u32);
}

#[cfg(not(target_arch = "powerpc"))]
unsafe fn sync(_start: *const u32, _bytes: usize) {}

// The memory routines blocks call. A failed access sets `fault`, and the
// block returns for the interpreter to do it again and report it. Unaligned
// words behave as the interpreter's alignment wrapper has them.

unsafe fn load<M: Memory, T: Default>(
    ctx: *mut Ctx,
    access: impl FnOnce(&mut M) -> crate::error::MemResult<T>,
) -> T {
    access(&mut *((*ctx).mem as *mut M)).unwrap_or_else(|_| {
        (*ctx).fault = 1;
        T::default()
    })
}

unsafe fn store<M: Memory>(
    ctx: *mut Ctx,
    addr: u32,
    access: impl FnOnce(&mut M) -> crate::error::MemResult<()>,
) {
    if access(&mut *((*ctx).mem as *mut M)).is_err() {
        (*ctx).fault = 1;
    }
    let at = addr.wrapping_sub((*ctx).window);
    if at < WINDOW && *(*ctx).lines.add((at / LINE) as usize) != 0 {
        (*ctx).flush = 1;
    }
}

unsafe extern "C" fn load32<M: Memory>(ctx: *mut Ctx, addr: u32) -> u32 {
    load(ctx, |m: &mut M| m.r32(addr & !3)).rotate_right((addr & 3) * 8)
}

unsafe extern "C" fn load16<M: Memory>(ctx: *mut Ctx, addr: u32) -> u32 {
    load(ctx, |m: &mut M| m.r16(addr & !1)) as u32
}

unsafe extern "C" fn load8<M: Memory>(ctx: *mut Ctx, addr: u32) -> u32 {
    load(ctx, |m: &mut M| m.r8(addr)) as u32
}

unsafe extern "C" fn store32<M: Memory>(ctx: *mut Ctx, addr: u32, value: u32) {
    store(ctx, addr, |m: &mut M| m.w32(addr & !3, value))
}

unsafe extern "C" fn store16<M: Memory>(ctx: *mut Ctx, addr: u32, value: u32) {
    store(ctx, addr, |m: &mut M| m.w16(addr & !1, value as u16))
}

unsafe extern "C" fn store8<M: Memory>(ctx: *mut Ctx, addr: u32, value: u32) {
    store(ctx, addr, |m: &mut M| m.w8(addr, value as u8))
}
