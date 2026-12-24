//! Byte storage behind [`Ram`](super::Ram).
//!
//! Flat by default. With `sparse-ram` a page is allocated on its first
//! non-zero write, for hosts whose memory is smaller than the guest's address
//! space (consoles). Unwritten memory reads as zero there.

use std::convert::TryInto;
use super::ram::{PAGE_SHIFT, PAGE_SIZE};

#[cfg(not(feature = "sparse-ram"))]
pub struct Store(Vec<u8>);

#[cfg(not(feature = "sparse-ram"))]
impl Store {
    pub fn new(size: usize) -> Store {
        Store(vec![b'-'; size]) // non-zero value to make it easier to spot bugs
    }
    #[inline(always)]
    pub fn len(&self) -> usize {
        self.0.len()
    }
    #[inline(always)]
    pub fn read<const N: usize>(&self, offset: usize) -> [u8; N] {
        self.0[offset..offset + N].try_into().unwrap()
    }
    #[inline(always)]
    pub fn write<const N: usize>(&mut self, offset: usize, v: [u8; N]) {
        self.0[offset..offset + N].copy_from_slice(&v);
    }
    pub fn copy_in(&mut self, offset: usize, data: &[u8]) {
        self.0[offset..offset + data.len()].copy_from_slice(data);
    }
    pub fn copy_out(&self, offset: usize, data: &mut [u8]) {
        data.copy_from_slice(&self.0[offset..offset + data.len()]);
    }
    pub fn fill_zero(&mut self) {
        self.0.fill(0);
    }
}

#[cfg(feature = "sparse-ram")]
pub struct Store {
    len: usize,
    pages: Vec<Option<Box<[u8; PAGE_SIZE]>>>,
}

#[cfg(feature = "sparse-ram")]
impl Store {
    pub fn new(size: usize) -> Store {
        let mut pages = Vec::new();
        pages.resize_with(size.div_ceil(PAGE_SIZE), || None);
        Store { len: size, pages }
    }
    #[inline(always)]
    pub fn len(&self) -> usize {
        self.len
    }
    #[inline(always)]
    pub fn read<const N: usize>(&self, offset: usize) -> [u8; N] {
        assert!(offset + N <= self.len);
        let at = offset & (PAGE_SIZE - 1);
        if at + N <= PAGE_SIZE {
            match &self.pages[offset >> PAGE_SHIFT] {
                Some(p) => p[at..at + N].try_into().unwrap(),
                None => [0; N],
            }
        } else {
            let mut v = [0; N];
            self.copy_out(offset, &mut v);
            v
        }
    }
    #[inline(always)]
    pub fn write<const N: usize>(&mut self, offset: usize, v: [u8; N]) {
        assert!(offset + N <= self.len);
        let at = offset & (PAGE_SIZE - 1);
        match &mut self.pages[offset >> PAGE_SHIFT] {
            Some(p) if at + N <= PAGE_SIZE => p[at..at + N].copy_from_slice(&v),
            _ => self.copy_in(offset, &v),
        }
    }
    pub fn copy_in(&mut self, mut offset: usize, mut data: &[u8]) {
        assert!(offset + data.len() <= self.len);
        while !data.is_empty() {
            let at = offset & (PAGE_SIZE - 1);
            let n = (PAGE_SIZE - at).min(data.len());
            let slot = &mut self.pages[offset >> PAGE_SHIFT];
            if slot.is_some() || data[..n].iter().any(|&b| b != 0) {
                slot.get_or_insert_with(new_page)[at..at + n].copy_from_slice(&data[..n]);
            }
            offset += n;
            data = &data[n..];
        }
    }
    pub fn copy_out(&self, mut offset: usize, mut data: &mut [u8]) {
        assert!(offset + data.len() <= self.len);
        while !data.is_empty() {
            let at = offset & (PAGE_SIZE - 1);
            let n = (PAGE_SIZE - at).min(data.len());
            let (head, tail) = data.split_at_mut(n);
            match &self.pages[offset >> PAGE_SHIFT] {
                Some(p) => head.copy_from_slice(&p[at..at + n]),
                None => head.fill(0),
            }
            offset += n;
            data = tail;
        }
    }
    pub fn fill_zero(&mut self) {
        self.pages.iter_mut().for_each(|p| *p = None);
    }
}

#[cfg(feature = "sparse-ram")]
fn new_page() -> Box<[u8; PAGE_SIZE]> {
    // Built on the heap: console stacks are small.
    vec![0u8; PAGE_SIZE].into_boxed_slice().try_into().unwrap()
}
