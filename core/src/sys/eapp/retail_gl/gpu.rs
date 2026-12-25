//! Draws through the host's graphics chip instead of the software rasteriser.
//!
//! The host supplies the `fw_gpu_*` routines. It holds the frame, so the
//! software framebuffer is only filled when the game reads it back. The
//! per-draw rules are those of `fill_triangle`; blending is premultiplied,
//! which matches its alpha-weighted texture filtering.

use std::ffi::c_void;

use super::{round_u8, RetailGl, Vertex, FB_HEIGHT, FB_WIDTH};

/// One corner: position in frame pixels, premultiplied colour, and texture
/// coordinates from 0 to 1.
#[repr(C)]
#[derive(Clone, Copy)]
struct Corner {
    x: f32,
    y: f32,
    rgba: [u8; 4],
    u: f32,
    v: f32,
}

/// The chip's largest texture side. A bigger one is held as slices, each
/// starting a multiple of `STEP` in, so anything `STEP` wide fits in one.
const LIMIT: usize = 1024;
const STEP: usize = 512;

extern "C" {
    fn fw_gpu_reset();
    fn fw_gpu_clear(r: u8, g: u8, b: u8);
    /// `rgba` is straight alpha, rows top first. Null if it cannot be held.
    fn fw_gpu_texture(w: u32, h: u32, rgba: *const u8, alpha_only: bool) -> *mut c_void;
    fn fw_gpu_texture_free(texture: *mut c_void);
    /// Triangles; pixels below `alpha_ref` are dropped.
    fn fw_gpu_draw(
        texture: *const c_void,
        linear: bool,
        additive: bool,
        alpha_ref: u8,
        corners: *const Corner,
        count: u32,
    );
    fn fw_gpu_present();
    fn fw_gpu_read(rgb: *mut u8);
}

/// A texture the host holds.
pub(super) struct Held(*mut c_void);

// SAFETY: only the thread running the game touches the graphics chip.
unsafe impl Send for Held {}

impl Drop for Held {
    fn drop(&mut self) {
        // SAFETY: the pointer came from `fw_gpu_texture`.
        unsafe { fw_gpu_texture_free(self.0) }
    }
}

pub(super) fn reset() {
    // SAFETY: no arguments.
    unsafe { fw_gpu_reset() }
}

impl RetailGl {
    pub(super) fn gpu_clear(&mut self, rgb: [u8; 3]) {
        // SAFETY: plain values.
        unsafe { fw_gpu_clear(rgb[0], rgb[1], rgb[2]) }
    }

    /// The game's frame is complete: show it.
    pub fn gpu_present(&mut self) {
        // SAFETY: no arguments.
        unsafe { fw_gpu_present() }
    }

    /// Copy the frame back into `framebuffer`.
    pub(super) fn gpu_read_back(&mut self) {
        debug_assert_eq!(self.framebuffer.len(), FB_WIDTH * FB_HEIGHT * 3);
        // SAFETY: the buffer holds a whole frame.
        unsafe { fw_gpu_read(self.framebuffer.as_mut_ptr()) }
    }

    /// The host's copy of the part of texture `name` starting at (`x`, `y`),
    /// with that part's size.
    fn held(&mut self, name: u32, x: usize, y: usize) -> Option<(*const c_void, usize, usize)> {
        let texture = self.textures.get(&name)?;
        let (w, h) = ((texture.w - x).min(LIMIT), (texture.h - y).min(LIMIT));
        let held = self.held_textures.entry((name, x, y)).or_insert_with(|| {
            let whole = (w, h) == (texture.w, texture.h);
            let part: Vec<u8> = if whole {
                Vec::new()
            } else {
                (y..y + h)
                    .flat_map(|row| texture.rgba[(row * texture.w + x) * 4..][..w * 4].iter().copied())
                    .collect()
            };
            let pixels = if whole { texture.rgba.as_ptr() } else { part.as_ptr() };
            // SAFETY: `pixels` is `w * h * 4` bytes and copied by the call.
            Held(unsafe { fw_gpu_texture(w as u32, h as u32, pixels, texture.alpha_only) })
        });
        Some((held.0 as *const c_void, w, h)).filter(|held| !held.0.is_null())
    }

    pub(super) fn gpu_draw(&mut self, v: &[Vertex], tris: &[[usize; 3]], textured: bool, one_to_one: bool) {
        let colour_array = self.attr_enabled[2] && self.arrays[2].is_some();
        let texture_only = matches!(self.pipeline, 13 | 14 | 18 | 39);
        if self.modulate == [0.0; 4] && !colour_array && !texture_only {
            return;
        }
        let name = self.bound_texture_u0;
        let (size, alpha_only) = match self.textures.get(&name) {
            Some(t) if textured => ((t.w, t.h), t.alpha_only),
            _ => ((0, 0), false),
        };
        let modulated = self.modulate != [1.0; 4]
            && (!self.no_modulate
                || matches!(self.pipeline, 1 | 8 | 10 | 16 | 17)
                || (alpha_only && !colour_array));
        let tint = if modulated { self.modulate } else { [1.0; 4] };
        let alpha_ref = if (textured || modulated) && !self.ignore_colour_key { 8 } else { 1 };
        let additive = self.additive_pipes.contains(&self.pipeline);
        let flip = !(self.proj_flips_y && !self.transforming());
        // `from` and `span` place the texture slice being drawn.
        let corner = |p: &Vertex, from: (usize, usize), span: (usize, usize)| {
            let alpha = (p.a.clamp(0.0, 1.0) * tint[3]).clamp(0.0, 1.0);
            let channel = |i: usize| round_u8((p.rgb[i].clamp(0.0, 1.0) * tint[i]).clamp(0.0, 1.0) * alpha * 255.0);
            Corner {
                x: p.x,
                y: if flip { FB_HEIGHT as f32 - p.y } else { p.y },
                rgba: [channel(0), channel(1), channel(2), round_u8(alpha * 255.0)],
                u: (p.u - from.0 as f32) / span.0 as f32,
                v: (p.w - from.1 as f32) / span.1 as f32,
            }
        };
        // Runs of triangles that filter alike and share a texture go out
        // together.
        let mut batch: Vec<Corner> = Vec::with_capacity(tris.len() * 3);
        let mut linear = false;
        let mut texture: *const c_void = std::ptr::null();
        let send = |batch: &mut Vec<Corner>, texture: *const c_void, linear: bool| {
            // 65535 is the most one primitive takes, and a multiple of 3.
            for part in batch.chunks(65535) {
                // SAFETY: `part` is that many corners, copied by the call.
                unsafe {
                    fw_gpu_draw(texture, linear, additive, alpha_ref, part.as_ptr(), part.len() as u32)
                }
            }
            batch.clear();
        };
        for t in tris {
            let three = [&v[t[0]], &v[t[1]], &v[t[2]]];
            let nearest = !textured || one_to_one || {
                let extent = |f: fn(&Vertex) -> f32| {
                    let (lo, hi) = three
                        .iter()
                        .map(|p| f(p))
                        .fold((f32::MAX, f32::MIN), |(l, h), x| (l.min(x), h.max(x)));
                    hi - lo
                };
                let (pw, ph) = (extent(|p| p.x), extent(|p| p.y));
                let (uw, vh) = (extent(|p| p.u), extent(|p| p.w));
                pw > 0.5 && ph > 0.5 && (uw / pw - 1.0).abs() < 0.02 && (vh / ph - 1.0).abs() < 0.02
            };
            let (mut from, mut span, mut held) = ((0, 0), (1, 1), std::ptr::null());
            if textured {
                // Where the slice holding this triangle's texels starts.
                let start = |least: f32, side: usize| {
                    if side <= LIMIT {
                        0
                    } else {
                        (least.max(0.0) as usize).min(side - 1) / STEP * STEP
                    }
                };
                let least = |f: fn(&Vertex) -> f32| three.iter().map(|p| f(p)).fold(f32::MAX, f32::min);
                from = (start(least(|p| p.u), size.0), start(least(|p| p.w), size.1));
                let Some((part, w, h)) = self.held(name, from.0, from.1) else { continue };
                (held, span) = (part, (w, h));
            }
            if (linear == nearest || held != texture) && !batch.is_empty() {
                send(&mut batch, texture, linear);
            }
            (linear, texture) = (!nearest, held);
            if nearest {
                batch.extend(three.iter().map(|p| corner(p, from, span)));
            } else {
                for piece in confined(three) {
                    for i in 1..piece.len() - 1 {
                        for p in [&piece[0], &piece[i], &piece[i + 1]] {
                            batch.push(corner(p, from, span));
                        }
                    }
                }
            }
        }
        send(&mut batch, texture, linear);
    }
}

fn between(a: &Vertex, b: &Vertex, k: f32) -> Vertex {
    let mix = |a: f32, b: f32| a + (b - a) * k;
    Vertex {
        x: mix(a.x, b.x),
        y: mix(a.y, b.y),
        u: mix(a.u, b.u),
        w: mix(a.w, b.w),
        rgb: [mix(a.rgb[0], b.rgb[0]), mix(a.rgb[1], b.rgb[1]), mix(a.rgb[2], b.rgb[2])],
        a: mix(a.a, b.a),
    }
}

fn copy(p: &Vertex) -> Vertex {
    between(p, p, 0.0)
}

/// The two parts of a convex polygon on either side of `key == at`.
fn cut(polygon: &[Vertex], key: fn(&Vertex) -> f32, at: f32) -> [Vec<Vertex>; 2] {
    let mut parts = [Vec::new(), Vec::new()];
    for (i, p) in polygon.iter().enumerate() {
        let q = &polygon[(i + 1) % polygon.len()];
        let (from, to) = (key(p) - at, key(q) - at);
        if from <= 0.0 {
            parts[0].push(copy(p));
        }
        if from >= 0.0 {
            parts[1].push(copy(p));
        }
        if from * to < 0.0 {
            let crossing = between(p, q, from / (from - to));
            parts[0].push(copy(&crossing));
            parts[1].push(crossing);
        }
    }
    parts
}

/// A filtered triangle never reaches past the texels it maps, as
/// `fill_triangle` has it: atlas neighbours would bleed into stretched
/// sprites. The chip has no such limit, so cut the triangle where the limit
/// takes hold and hold the coordinates there.
fn confined(three: [&Vertex; 3]) -> Vec<Vec<Vertex>> {
    let range = |key: fn(&Vertex) -> f32| {
        let (lo, hi) = three.iter().map(|p| key(p)).fold((f32::MAX, f32::MIN), |(l, h), x| (l.min(x), h.max(x)));
        let first = lo.floor().max(0.0);
        (first + 0.5, (hi.ceil() - 1.0).max(first) + 0.5)
    };
    let u: fn(&Vertex) -> f32 = |p| p.u;
    let v: fn(&Vertex) -> f32 = |p| p.w;
    let (across, down) = (range(u), range(v));
    let mut pieces = vec![three.iter().map(|p| copy(p)).collect::<Vec<_>>()];
    for (key, at) in [(u, across.0), (u, across.1), (v, down.0), (v, down.1)] {
        pieces = pieces
            .iter()
            .flat_map(|piece| cut(piece, key, at))
            .filter(|piece| piece.len() >= 3)
            .collect();
    }
    for p in pieces.iter_mut().flatten() {
        p.u = p.u.clamp(across.0, across.1);
        p.w = p.w.clamp(down.0, down.1);
    }
    pieces
}
