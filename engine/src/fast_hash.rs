//! High-throughput, zero-dependency spatial containers and hashers for RSEngineMC.
//!
//! Pure `std` Rust, 100% `wasm32-unknown-unknown` compatible:
//! - [`FastHasher`] / [`FastBuildHasher`] / [`FastMap`] / [`FastSet`]: FX-style multiply-rotate
//!   hasher (~5–10× faster than `RandomState` SipHash1-3 on `Pos`, `i32`, and `u64` keys).
//! - [`DenseGrid3D`]: flat Y-Z-X contiguous 3D voxel array (`Vec<T>`) with O(1) direct indexing,
//!   zero hashing, cache-friendly layout, and fast slice copy/clone for simulator baseline resets.
//! - [`PosBitSet`]: compact flat `Vec<u64>` bitset over a 3D bounding box for allocation-free
//!   O(1) `visited`/`dirty` membership checks and bit-scanning iteration.
//! - [`PowerScratch`]: reusable per-simulator scratch buffers for `recompute_power_network` and
//!   instantaneous redstone propagation to eliminate per-tick heap allocations.

use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{BuildHasher, Hash, Hasher};

use crate::types::{Bounds, Pos};

/// 64-bit golden-ratio-derived FX multiplication constant.
const FX_SEED_K: u64 = 0x517c_c1b7_2722_0a95;

/// Non-cryptographic FX-style multiply-rotate hasher optimized for `Pos`, `i32`, and `u64` keys.
///
/// Uses 64-bit state on all targets (including `wasm32-unknown-unknown`) so hash outputs and
/// iteration behavior are deterministic across 32-bit and 64-bit architectures.
#[derive(Debug, Clone, Copy, Default)]
pub struct FastHasher {
    hash: u64,
}

impl FastHasher {
    #[inline]
    pub const fn new() -> Self {
        Self { hash: 0 }
    }

    #[inline]
    pub const fn with_seed(seed: u64) -> Self {
        Self { hash: seed }
    }

    #[inline]
    fn add_to_hash(&mut self, word: u64) {
        self.hash = (self.hash.rotate_left(5) ^ word).wrapping_mul(FX_SEED_K);
    }
}

impl Hasher for FastHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.hash
    }

    #[inline]
    fn write(&mut self, mut bytes: &[u8]) {
        while bytes.len() >= 8 {
            let chunk: [u8; 8] = [
                bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
            ];
            self.add_to_hash(u64::from_le_bytes(chunk));
            bytes = &bytes[8..];
        }
        if bytes.len() >= 4 {
            let chunk: [u8; 4] = [bytes[0], bytes[1], bytes[2], bytes[3]];
            self.add_to_hash(u32::from_le_bytes(chunk) as u64);
            bytes = &bytes[4..];
        }
        if bytes.len() >= 2 {
            let chunk: [u8; 2] = [bytes[0], bytes[1]];
            self.add_to_hash(u16::from_le_bytes(chunk) as u64);
            bytes = &bytes[2..];
        }
        if !bytes.is_empty() {
            self.add_to_hash(bytes[0] as u64);
        }
    }

    #[inline]
    fn write_u8(&mut self, i: u8) {
        self.add_to_hash(i as u64);
    }

    #[inline]
    fn write_u16(&mut self, i: u16) {
        self.add_to_hash(i as u64);
    }

    #[inline]
    fn write_u32(&mut self, i: u32) {
        self.add_to_hash(i as u64);
    }

    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.add_to_hash(i);
    }

    #[inline]
    fn write_u128(&mut self, i: u128) {
        self.add_to_hash(i as u64);
        self.add_to_hash((i >> 64) as u64);
    }

    #[inline]
    fn write_usize(&mut self, i: usize) {
        self.add_to_hash(i as u64);
    }

    #[inline]
    fn write_i8(&mut self, i: i8) {
        self.add_to_hash(i as u8 as u64);
    }

    #[inline]
    fn write_i16(&mut self, i: i16) {
        self.add_to_hash(i as u16 as u64);
    }

    #[inline]
    fn write_i32(&mut self, i: i32) {
        self.add_to_hash(i as u32 as u64);
    }

    #[inline]
    fn write_i64(&mut self, i: i64) {
        self.add_to_hash(i as u64);
    }

    #[inline]
    fn write_i128(&mut self, i: i128) {
        let u = i as u128;
        self.add_to_hash(u as u64);
        self.add_to_hash((u >> 64) as u64);
    }

    #[inline]
    fn write_isize(&mut self, i: isize) {
        self.add_to_hash(i as u64);
    }
}

/// Zero-sized [`BuildHasher`] producing [`FastHasher`] instances.
#[derive(Debug, Clone, Copy, Default)]
pub struct FastBuildHasher;

impl BuildHasher for FastBuildHasher {
    type Hasher = FastHasher;

    #[inline]
    fn build_hasher(&self) -> Self::Hasher {
        FastHasher::new()
    }
}

/// Fast `HashMap` backed by [`FastBuildHasher`].
pub type FastMap<K, V> = HashMap<K, V, FastBuildHasher>;

/// Fast `HashSet` backed by [`FastBuildHasher`].
pub type FastSet<K> = HashSet<K, FastBuildHasher>;

/// Create an empty [`FastMap`].
#[inline]
pub fn fast_map<K, V>() -> FastMap<K, V> {
    HashMap::with_hasher(FastBuildHasher)
}

/// Create an empty [`FastMap`] with pre-allocated capacity.
#[inline]
pub fn fast_map_with_capacity<K, V>(cap: usize) -> FastMap<K, V> {
    HashMap::with_capacity_and_hasher(cap, FastBuildHasher)
}

/// Create an empty [`FastSet`].
#[inline]
pub fn fast_set<K>() -> FastSet<K> {
    HashSet::with_hasher(FastBuildHasher)
}

/// Create an empty [`FastSet`] with pre-allocated capacity.
#[inline]
pub fn fast_set_with_capacity<K>(cap: usize) -> FastSet<K> {
    HashSet::with_capacity_and_hasher(cap, FastBuildHasher)
}

/// Direct `const` FX hash of a 3D [`Pos`] (matches `Pos::hash` with [`FastHasher`]).
#[inline]
pub const fn hash_pos(pos: Pos) -> u64 {
    let h = (pos.x as u32 as u64).wrapping_mul(FX_SEED_K);
    let h = (h.rotate_left(5) ^ (pos.y as u32 as u64)).wrapping_mul(FX_SEED_K);
    (h.rotate_left(5) ^ (pos.z as u32 as u64)).wrapping_mul(FX_SEED_K)
}

/// Single-shot fast hash of any `Hash` value (drop-in replacement for `DefaultHasher`).
#[inline]
pub fn fast_hash_one<T: Hash>(value: &T) -> u64 {
    let mut hasher = FastHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

// ============================================================================
// Bounds Geometry Helper
// ============================================================================

#[inline]
fn compute_grid_dims(min: Pos, max: Pos) -> (usize, usize, usize, usize, usize) {
    if max.x < min.x || max.y < min.y || max.z < min.z {
        return (0, 0, 0, 0, 0);
    }
    let sx_u64 = (max.x as i64 - min.x as i64 + 1) as u64;
    let sy_u64 = (max.y as i64 - min.y as i64 + 1) as u64;
    let sz_u64 = (max.z as i64 - min.z as i64 + 1) as u64;

    let sx = usize::try_from(sx_u64).expect("DenseGrid3D sx overflow");
    let sy = usize::try_from(sy_u64).expect("DenseGrid3D sy overflow");
    let sz = usize::try_from(sz_u64).expect("DenseGrid3D sz overflow");
    let stride_y = sx.checked_mul(sz).expect("DenseGrid3D stride_y overflow");
    let total = stride_y.checked_mul(sy).expect("DenseGrid3D volume overflow");
    (sx, sy, sz, stride_y, total)
}

#[inline(always)]
fn flat_index_checked(
    pos: Pos,
    min_x: i32,
    min_y: i32,
    min_z: i32,
    sx: usize,
    sy: usize,
    sz: usize,
    stride_y: usize,
) -> Option<usize> {
    let dx = pos.x.wrapping_sub(min_x) as u32;
    let dy = pos.y.wrapping_sub(min_y) as u32;
    let dz = pos.z.wrapping_sub(min_z) as u32;
    if dx < sx as u32 && dy < sy as u32 && dz < sz as u32 {
        Some((dy as usize) * stride_y + (dz as usize) * sx + (dx as usize))
    } else {
        None
    }
}

#[inline]
fn pos_from_flat_index(
    idx: usize,
    min_x: i32,
    min_y: i32,
    min_z: i32,
    sx: usize,
    stride_y: usize,
) -> Pos {
    let y = idx / stride_y;
    let rem = idx - y * stride_y;
    let z = rem / sx;
    let x = rem - z * sx;
    Pos::new(min_x + x as i32, min_y + y as i32, min_z + z as i32)
}

// ============================================================================
// DenseGrid3D<T>: Flat Contiguous Y-Z-X 3D Voxel Storage
// ============================================================================

/// Compact flat contiguous 3D voxel array over an inclusive bounding box
/// `(min_x..=max_x, min_y..=max_y, min_z..=max_z)`.
///
/// Layout is Y-major -> Z -> X:
/// `index = (y - min_y) * (sx * sz) + (z - min_z) * sx + (x - min_x)`.
/// This provides O(1) zero-hash lookups, tight spatial locality along horizontal layers,
/// and direct slice copy/clone for fast baseline resets in `verify_truth_table`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DenseGrid3D<T> {
    min_x: i32,
    min_y: i32,
    min_z: i32,
    sx: usize,
    sy: usize,
    sz: usize,
    stride_y: usize,
    data: Vec<T>,
}

impl<T> Default for DenseGrid3D<T> {
    #[inline]
    fn default() -> Self {
        Self::empty()
    }
}

impl<T> DenseGrid3D<T> {
    /// Construct an empty grid with zero volume.
    #[inline]
    pub const fn empty() -> Self {
        Self {
            min_x: 0,
            min_y: 0,
            min_z: 0,
            sx: 0,
            sy: 0,
            sz: 0,
            stride_y: 0,
            data: Vec::new(),
        }
    }

    /// Construct a bounded grid over `min..=max` filled with `fill`.
    pub fn new(min: Pos, max: Pos, fill: T) -> Self
    where
        T: Clone,
    {
        let (sx, sy, sz, stride_y, total) = compute_grid_dims(min, max);
        Self {
            min_x: min.x,
            min_y: min.y,
            min_z: min.z,
            sx,
            sy,
            sz,
            stride_y,
            data: vec![fill; total],
        }
    }

    /// Construct a bounded grid from `bounds` filled with `fill`.
    #[inline]
    pub fn from_bounds(bounds: Bounds, fill: T) -> Self
    where
        T: Clone,
    {
        Self::new(bounds.min, bounds.max, fill)
    }

    /// Construct a bounded grid padded by `pad` blocks on every side (useful for pistons/fluids).
    #[inline]
    pub fn from_bounds_padded(bounds: Bounds, pad: i32, fill: T) -> Self
    where
        T: Clone,
    {
        let p = pad.max(0);
        Self::new(bounds.min.add(-p, -p, -p), bounds.max.add(p, p, p), fill)
    }

    /// Inclusive `(min, max)` bounds of this grid.
    #[inline]
    pub fn bounds(&self) -> Bounds {
        if self.data.is_empty() {
            Bounds::new(
                Pos::new(self.min_x, self.min_y, self.min_z),
                Pos::new(
                    self.min_x.saturating_sub(1),
                    self.min_y.saturating_sub(1),
                    self.min_z.saturating_sub(1),
                ),
            )
        } else {
            Bounds::new(
                Pos::new(self.min_x, self.min_y, self.min_z),
                Pos::new(
                    self.min_x + self.sx as i32 - 1,
                    self.min_y + self.sy as i32 - 1,
                    self.min_z + self.sz as i32 - 1,
                ),
            )
        }
    }

    /// Dimensions `(sx, sy, sz)`.
    #[inline]
    pub const fn dims(&self) -> (usize, usize, usize) {
        (self.sx, self.sy, self.sz)
    }

    /// Total cell count (`sx * sy * sz`).
    #[inline]
    pub fn len(&self) -> usize {
        self.data.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    /// Fast O(1) bounds test.
    #[inline(always)]
    pub fn in_bounds(&self, pos: Pos) -> bool {
        let dx = pos.x.wrapping_sub(self.min_x) as u32;
        let dy = pos.y.wrapping_sub(self.min_y) as u32;
        let dz = pos.z.wrapping_sub(self.min_z) as u32;
        dx < self.sx as u32 && dy < self.sy as u32 && dz < self.sz as u32
    }

    /// Compute flat array index `(y - min_y) * sx * sz + (z - min_z) * sx + (x - min_x)`.
    #[inline]
    pub fn index_of(&self, pos: Pos) -> Option<usize> {
        flat_index_checked(
            pos,
            self.min_x,
            self.min_y,
            self.min_z,
            self.sx,
            self.sy,
            self.sz,
            self.stride_y,
        )
    }

    /// Convert a valid flat index `0..self.len()` back into a 3D [`Pos`].
    #[inline]
    pub fn pos_of(&self, idx: usize) -> Pos {
        debug_assert!(idx < self.data.len());
        pos_from_flat_index(idx, self.min_x, self.min_y, self.min_z, self.sx, self.stride_y)
    }

    /// O(1) immutable reference lookup.
    #[inline]
    pub fn get(&self, pos: Pos) -> Option<&T> {
        let idx = self.index_of(pos)?;
        self.data.get(idx)
    }

    /// O(1) mutable reference lookup.
    #[inline]
    pub fn get_mut(&mut self, pos: Pos) -> Option<&mut T> {
        let idx = self.index_of(pos)?;
        self.data.get_mut(idx)
    }

    /// O(1) lookup returning `fallback` when `pos` lies outside grid bounds.
    #[inline]
    pub fn get_or<'a>(&'a self, pos: Pos, fallback: &'a T) -> &'a T {
        match self.index_of(pos) {
            Some(idx) => &self.data[idx],
            None => fallback,
        }
    }

    /// Direct flat-index immutable access (for pre-indexed hot loops).
    #[inline]
    pub fn get_idx(&self, idx: usize) -> &T {
        &self.data[idx]
    }

    /// Direct flat-index mutable access (for pre-indexed hot loops).
    #[inline]
    pub fn get_idx_mut(&mut self, idx: usize) -> &mut T {
        &mut self.data[idx]
    }

    /// Direct flat-index copy access (for pre-indexed hot loops).
    #[inline(always)]
    pub fn get_idx_copy(&self, idx: usize) -> T
    where
        T: Copy,
    {
        self.data[idx]
    }

    /// If `pos` is strictly inside `[min + margin ..= max - margin]`, returns
    /// `(flat_idx, [delta_N, delta_E, delta_S, delta_W, delta_U, delta_D])` so 1-hop/2-hop
    /// neighbor probes can index `as_slice()` directly with zero 3D-to-1D arithmetic!
    #[inline(always)]
    pub fn interior_idx(&self, pos: Pos, margin: i32) -> Option<(usize, [isize; 6])> {
        let dx = pos.x - self.min_x;
        let dy = pos.y - self.min_y;
        let dz = pos.z - self.min_z;
        let m = margin;
        if dx < m
            || dy < m
            || dz < m
            || dx >= (self.sx as i32) - m
            || dy >= (self.sy as i32) - m
            || dz >= (self.sz as i32) - m
        {
            return None;
        }
        let idx = (dy as usize) * self.stride_y + (dz as usize) * self.sx + (dx as usize);
        let sx = self.sx as isize;
        let sy = self.stride_y as isize;
        // Order matches Dir::North(0), East(1), South(2), West(3), Up(4), Down(5)
        Some((idx, [-sx, 1, sx, -1, sy, -sy]))
    }

    /// Single-check margin-1 index returning `(idx, deltas, has_margin2)` with ZERO duplicate bounds math!
    #[inline]
    pub fn interior_idx_1_or_2(&self, pos: Pos) -> Option<(usize, [isize; 6], bool)> {
        let dx = pos.x - self.min_x;
        let dy = pos.y - self.min_y;
        let dz = pos.z - self.min_z;
        let sxi = self.sx as i32;
        let syi = self.sy as i32;
        let szi = self.sz as i32;
        if dx < 1 || dy < 1 || dz < 1 || dx >= sxi - 1 || dy >= syi - 1 || dz >= szi - 1 {
            return None;
        }
        let m2 = dx >= 2 && dy >= 2 && dz >= 2 && dx < sxi - 2 && dy < syi - 2 && dz < szi - 2;
        let idx = (dy as usize) * self.stride_y + (dz as usize) * self.sx + (dx as usize);
        let sx = self.sx as isize;
        let sy = self.stride_y as isize;
        Some((idx, [-sx, 1, sx, -1, sy, -sy], m2))
    }

    /// Re-anchor bounds and fill with `val`, reusing the existing `Vec` allocation whenever possible.
    #[inline]
    pub fn reset_bounds_fill(&mut self, min: Pos, max: Pos, val: T)
    where
        T: Clone,
    {
        let sx = (max.x - min.x + 1).max(0) as usize;
        let sy = (max.y - min.y + 1).max(0) as usize;
        let sz = (max.z - min.z + 1).max(0) as usize;
        let vol = sx.saturating_mul(sy).saturating_mul(sz);
        self.min_x = min.x;
        self.min_y = min.y;
        self.min_z = min.z;
        self.sx = sx;
        self.sy = sy;
        self.sz = sz;
        self.stride_y = sx.saturating_mul(sz);
        self.data.clear();
        self.data.resize(vol, val);
    }

    /// Resize and fill the grid, or skip filling when `precleared == true` and bounds match!
    #[inline]
    pub fn reset_bounds_precleared(&mut self, min: Pos, max: Pos, val: T, precleared: bool)
    where
        T: Clone,
    {
        let sx = (max.x - min.x + 1).max(0) as usize;
        let sy = (max.y - min.y + 1).max(0) as usize;
        let sz = (max.z - min.z + 1).max(0) as usize;
        let vol = sx.saturating_mul(sy).saturating_mul(sz);
        if precleared
            && self.min_x == min.x
            && self.min_y == min.y
            && self.min_z == min.z
            && self.sx == sx
            && self.sy == sy
            && self.sz == sz
            && self.data.len() == vol
        {
            return;
        }
        self.min_x = min.x;
        self.min_y = min.y;
        self.min_z = min.z;
        self.sx = sx;
        self.sy = sy;
        self.sz = sz;
        self.stride_y = sx.saturating_mul(sz);
        self.data.clear();
        self.data.resize(vol, val);
    }

    /// Write `val` at `pos`. Returns `true` if `pos` is in bounds, `false` otherwise.
    #[inline]
    pub fn set(&mut self, pos: Pos, val: T) -> bool {
        if let Some(idx) = self.index_of(pos) {
            self.data[idx] = val;
            true
        } else {
            false
        }
    }

    /// Alias for [`Self::set`] (explicitly documents bounded write semantics).
    #[inline(always)]
    pub fn set_if_in_bounds(&mut self, pos: Pos, val: T) -> bool {
        self.set(pos, val)
    }

    /// True if two grids have identical origin and dimensions.
    #[inline(always)]
    pub fn same_bounds_as(&self, other: &Self) -> bool {
        self.min_x == other.min_x
            && self.min_y == other.min_y
            && self.min_z == other.min_z
            && self.sx == other.sx
            && self.sy == other.sy
            && self.sz == other.sz
    }

    /// Swap `val` into `pos`, returning the previous value if in bounds.
    #[inline]
    pub fn replace(&mut self, pos: Pos, val: T) -> Option<T> {
        let idx = self.index_of(pos)?;
        Some(std::mem::replace(&mut self.data[idx], val))
    }

    /// Fill the entire grid with `val` in-place (zero allocation).
    #[inline]
    pub fn clear_fill(&mut self, val: T)
    where
        T: Clone,
    {
        self.data.fill(val);
    }

    /// Expose the underlying contiguous slice.
    #[inline]
    pub fn as_slice(&self) -> &[T] {
        &self.data
    }

    /// Expose the underlying contiguous mutable slice.
    #[inline]
    pub fn as_mut_slice(&mut self) -> &mut [T] {
        &mut self.data
    }

    /// Ultra-fast `memcpy` overwrite from a same-length slice (for `Copy` cell types).
    #[inline]
    pub fn copy_from_slice(&mut self, src: &[T])
    where
        T: Copy,
    {
        self.data.copy_from_slice(src);
    }

    /// Fast overwrite from a same-length slice without reallocating `self.data` (for `Clone` types).
    #[inline]
    pub fn clone_from_slice(&mut self, src: &[T])
    where
        T: Clone,
    {
        self.data.clone_from_slice(src);
    }

    /// Overwrite `self` from `other`, reusing existing `Vec` allocation whenever possible.
    #[inline]
    pub fn copy_from_grid(&mut self, other: &Self)
    where
        T: Copy,
    {
        self.min_x = other.min_x;
        self.min_y = other.min_y;
        self.min_z = other.min_z;
        self.sx = other.sx;
        self.sy = other.sy;
        self.sz = other.sz;
        self.stride_y = other.stride_y;
        if self.data.len() == other.data.len() {
            self.data.copy_from_slice(&other.data);
        } else {
            self.data.clear();
            self.data.extend_from_slice(&other.data);
        }
    }

    /// Overwrite `self` from `other` for `Clone` cell types (e.g., `Block`), reusing capacity.
    #[inline]
    pub fn clone_from_grid(&mut self, other: &Self)
    where
        T: Clone,
    {
        self.min_x = other.min_x;
        self.min_y = other.min_y;
        self.min_z = other.min_z;
        self.sx = other.sx;
        self.sy = other.sy;
        self.sz = other.sz;
        self.stride_y = other.stride_y;
        if self.data.len() == other.data.len() {
            self.data.clone_from_slice(&other.data);
        } else {
            self.data.clear();
            self.data.extend(other.data.iter().cloned());
        }
    }

    /// Iterate all `(Pos, &T)` cells in cache-friendly Y -> Z -> X order.
    #[inline]
    pub fn iter_pos(&self) -> impl Iterator<Item = (Pos, &T)> {
        let min_x = self.min_x;
        let min_y = self.min_y;
        let min_z = self.min_z;
        let sx = self.sx;
        let stride_y = self.stride_y;
        self.data.iter().enumerate().map(move |(idx, val)| {
            (
                pos_from_flat_index(idx, min_x, min_y, min_z, sx, stride_y),
                val,
            )
        })
    }
}

// ============================================================================
// PosBitSet: Flat Vec<u64> 3D Bitset for Zero-Allocation Visited / Dirty Sets
// ============================================================================

/// Compact flat `Vec<u64>` bitset indexed over a 3D bounding box.
///
/// Supports O(1) insert/contains/remove with zero hashing and zero heap allocations during
/// BFS or `recompute_power_network`, plus O(K) sparse clearing via [`PosBitSet::clear_positions`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PosBitSet {
    min_x: i32,
    min_y: i32,
    min_z: i32,
    sx: usize,
    sy: usize,
    sz: usize,
    stride_y: usize,
    total_bits: usize,
    words: Vec<u64>,
}

impl Default for PosBitSet {
    fn default() -> Self {
        Self::empty()
    }
}

impl PosBitSet {
    /// Construct an empty bitset (zero capacity).
    #[inline]
    pub const fn empty() -> Self {
        Self {
            min_x: 0,
            min_y: 0,
            min_z: 0,
            sx: 0,
            sy: 0,
            sz: 0,
            stride_y: 0,
            total_bits: 0,
            words: Vec::new(),
        }
    }

    /// Construct an all-zero bitset covering `min..=max`.
    pub fn new(min: Pos, max: Pos) -> Self {
        let (sx, sy, sz, stride_y, total_bits) = compute_grid_dims(min, max);
        let word_len = (total_bits + 63) / 64;
        Self {
            min_x: min.x,
            min_y: min.y,
            min_z: min.z,
            sx,
            sy,
            sz,
            stride_y,
            total_bits,
            words: vec![0u64; word_len],
        }
    }

    /// Construct an all-zero bitset covering `bounds`.
    #[inline]
    pub fn from_bounds(bounds: Bounds) -> Self {
        Self::new(bounds.min, bounds.max)
    }

    /// Construct an all-zero bitset covering `bounds` expanded by `pad` blocks on every side.
    #[inline]
    pub fn from_bounds_padded(bounds: Bounds, pad: i32) -> Self {
        let p = pad.max(0);
        Self::new(bounds.min.add(-p, -p, -p), bounds.max.add(p, p, p))
    }

    /// Resize/re-anchor to `bounds` and clear all bits, skipping memset if `already_clean` and bounds match!
    #[inline]
    pub fn reset_bounds_clean(&mut self, bounds: Bounds, already_clean: bool) {
        let (sx, sy, sz, stride_y, total_bits) = compute_grid_dims(bounds.min, bounds.max);
        let word_len = (total_bits + 63) / 64;
        if already_clean
            && self.min_x == bounds.min.x
            && self.min_y == bounds.min.y
            && self.min_z == bounds.min.z
            && self.sx == sx
            && self.sy == sy
            && self.sz == sz
            && self.words.len() == word_len
        {
            return;
        }
        self.min_x = bounds.min.x;
        self.min_y = bounds.min.y;
        self.min_z = bounds.min.z;
        self.sx = sx;
        self.sy = sy;
        self.sz = sz;
        self.stride_y = stride_y;
        self.total_bits = total_bits;
        self.words.clear();
        self.words.resize(word_len, 0u64);
    }

    /// Resize/re-anchor to `bounds` and clear all bits, reusing existing `words` capacity.
    pub fn reset_bounds(&mut self, bounds: Bounds) {
        let (sx, sy, sz, stride_y, total_bits) = compute_grid_dims(bounds.min, bounds.max);
        self.min_x = bounds.min.x;
        self.min_y = bounds.min.y;
        self.min_z = bounds.min.z;
        self.sx = sx;
        self.sy = sy;
        self.sz = sz;
        self.stride_y = stride_y;
        self.total_bits = total_bits;
        let word_len = (total_bits + 63) / 64;
        self.words.clear();
        self.words.resize(word_len, 0u64);
    }

    #[inline]
    pub fn bounds(&self) -> Bounds {
        if self.total_bits == 0 {
            Bounds::new(
                Pos::new(self.min_x, self.min_y, self.min_z),
                Pos::new(
                    self.min_x.saturating_sub(1),
                    self.min_y.saturating_sub(1),
                    self.min_z.saturating_sub(1),
                ),
            )
        } else {
            Bounds::new(
                Pos::new(self.min_x, self.min_y, self.min_z),
                Pos::new(
                    self.min_x + self.sx as i32 - 1,
                    self.min_y + self.sy as i32 - 1,
                    self.min_z + self.sz as i32 - 1,
                ),
            )
        }
    }

    #[inline]
    pub const fn dims(&self) -> (usize, usize, usize) {
        (self.sx, self.sy, self.sz)
    }

    #[inline]
    pub const fn bit_capacity(&self) -> usize {
        self.total_bits
    }

    #[inline(always)]
    pub fn in_bounds(&self, pos: Pos) -> bool {
        let dx = pos.x.wrapping_sub(self.min_x) as u32;
        let dy = pos.y.wrapping_sub(self.min_y) as u32;
        let dz = pos.z.wrapping_sub(self.min_z) as u32;
        dx < self.sx as u32 && dy < self.sy as u32 && dz < self.sz as u32
    }

    #[inline]
    pub fn index_of(&self, pos: Pos) -> Option<usize> {
        flat_index_checked(
            pos,
            self.min_x,
            self.min_y,
            self.min_z,
            self.sx,
            self.sy,
            self.sz,
            self.stride_y,
        )
    }

    #[inline]
    pub fn pos_of(&self, idx: usize) -> Pos {
        debug_assert!(idx < self.total_bits);
        pos_from_flat_index(idx, self.min_x, self.min_y, self.min_z, self.sx, self.stride_y)
    }

    #[inline]
    pub fn contains_idx(&self, idx: usize) -> bool {
        let word = idx >> 6;
        let bit = 1u64 << (idx & 63);
        (self.words[word] & bit) != 0
    }

    #[inline]
    pub fn insert_idx(&mut self, idx: usize) -> bool {
        let word = idx >> 6;
        let bit = 1u64 << (idx & 63);
        let prev = self.words[word];
        self.words[word] = prev | bit;
        (prev & bit) == 0
    }

    #[inline]
    pub fn remove_idx(&mut self, idx: usize) -> bool {
        let word = idx >> 6;
        let bit = 1u64 << (idx & 63);
        let prev = self.words[word];
        self.words[word] = prev & !bit;
        (prev & bit) != 0
    }

    /// Returns `true` if `pos` is in bounds and currently set.
    #[inline]
    pub fn contains(&self, pos: Pos) -> bool {
        match self.index_of(pos) {
            Some(idx) => self.contains_idx(idx),
            None => false,
        }
    }

    /// Bounds-distinguishing lookup: `None` if `pos` is out of bounds.
    #[inline]
    pub fn try_contains(&self, pos: Pos) -> Option<bool> {
        self.index_of(pos).map(|idx| self.contains_idx(idx))
    }

    /// Set bit for `pos`. Returns `true` if newly inserted, `false` if already set or out of bounds.
    #[inline]
    pub fn insert(&mut self, pos: Pos) -> bool {
        match self.index_of(pos) {
            Some(idx) => self.insert_idx(idx),
            None => false,
        }
    }

    /// Direct flat-index bounds-checked insert (`O(1)` bit op without 3D->1D stride math!).
    #[inline(always)]
    pub fn try_insert_idx(&mut self, idx: usize) -> Option<bool> {
        if idx < self.total_bits {
            Some(self.insert_idx(idx))
        } else {
            None
        }
    }

    /// Direct flat-index bounds-checked remove (`O(1)` bit op without 3D->1D stride math!).
    #[inline(always)]
    pub fn try_remove_idx(&mut self, idx: usize) -> bool {
        if idx < self.total_bits {
            self.remove_idx(idx)
        } else {
            false
        }
    }

    /// Bounds-distinguishing insert: returns `Some(true)` if newly set, `Some(false)` if already
    /// set, or `None` if `pos` is out of bounds (allowing fallback to a sparse overflow set).
    #[inline]
    pub fn try_insert(&mut self, pos: Pos) -> Option<bool> {
        self.index_of(pos).map(|idx| self.insert_idx(idx))
    }

    /// Clear bit for `pos`. Returns `true` if the bit was previously set.
    #[inline]
    pub fn remove(&mut self, pos: Pos) -> bool {
        match self.index_of(pos) {
            Some(idx) => self.remove_idx(idx),
            None => false,
        }
    }

    /// Clear all bits in-place (zero allocation).
    #[inline]
    pub fn clear(&mut self) {
        self.words.fill(0);
    }

    /// Sparse O(K) clear for a known list of previously inserted positions.
    #[inline]
    pub fn clear_positions(&mut self, positions: &[Pos]) {
        for &pos in positions {
            if let Some(idx) = self.index_of(pos) {
                self.words[idx >> 6] &= !(1u64 << (idx & 63));
            }
        }
    }

    /// Sparse O(K) clear for a known list of previously inserted flat indices.
    #[inline]
    pub fn clear_indices(&mut self, indices: &[usize]) {
        for &idx in indices {
            if idx < self.total_bits {
                self.words[idx >> 6] &= !(1u64 << (idx & 63));
            }
        }
    }

    /// Count total set bits via hardware `popcnt`.
    #[inline]
    pub fn count_ones(&self) -> usize {
        self.words.iter().map(|w| w.count_ones() as usize).sum()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.words.iter().all(|&w| w == 0)
    }

    /// Iterate all set positions using fast `trailing_zeros` word bit-scanning.
    #[inline]
    pub fn iter_ones_pos(&self) -> PosBitSetIter<'_> {
        let cur_word = self.words.first().copied().unwrap_or(0);
        PosBitSetIter {
            set: self,
            word_idx: 0,
            cur_word,
        }
    }
}

/// Fast bit-scanning iterator over set [`Pos`] entries in a [`PosBitSet`].
pub struct PosBitSetIter<'a> {
    set: &'a PosBitSet,
    word_idx: usize,
    cur_word: u64,
}

impl<'a> Iterator for PosBitSetIter<'a> {
    type Item = Pos;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        while self.cur_word == 0 {
            self.word_idx += 1;
            if self.word_idx >= self.set.words.len() {
                return None;
            }
            self.cur_word = self.set.words[self.word_idx];
        }
        let tz = self.cur_word.trailing_zeros() as usize;
        self.cur_word &= self.cur_word - 1;
        let flat_idx = (self.word_idx << 6) + tz;
        Some(self.set.pos_of(flat_idx))
    }
}

// ============================================================================
// PowerScratch: Zero-Allocation Reusable Buffers for Power & Propagation Loops
// ============================================================================

/// Reusable scratch workspace owned by `Simulator` (or passed into `recompute_power_network` /
/// `propagate_instant_ex`) to eliminate repeated per-tick `HashSet`/`HashMap`/`Vec` allocations.
///
/// Automatically uses O(1) [`PosBitSet`] membership for all positions inside the padded circuit
/// bounding box and seamlessly falls back to [`FastSet`] overflow if pistons/fluids push blocks
/// outside the initial box.
#[derive(Debug)]
pub struct PowerScratch {
    /// Reusable BFS queue for wire / power level propagation.
    pub wire_bfs_queue: VecDeque<(Pos, u8)>,
    /// Reusable 16-level radix bucket queues for O(V + E) redstone dust propagation (levels 0..=15).
    pub buckets: [Vec<Pos>; 16],
    /// Current-pass dirty / changed positions.
    pub dirty_vec: Vec<Pos>,
    /// Next-pass dirty / changed positions (for double-buffered swaps).
    pub next_dirty_vec: Vec<Pos>,
    /// Reusable buffer for dust positions or collected changed outputs.
    pub dust_positions: Vec<Pos>,
    /// Reusable buffer for deduplicated, deterministically sorted update targets.
    pub sorted_targets: Vec<Pos>,
    /// Wave 17 Perf P5: Cached `(Pos, flat_fast_grid_idx)` pairs for zero-lookup fast-grid evaluation!
    pub sorted_targets_idx: Vec<(Pos, u32)>,
    /// Reusable log of positions inserted into `visited_bits` (enables O(K) sparse clearing).
    pub visited_vec: Vec<Pos>,
    /// O(1) bounded dirty/target membership bitset.
    pub dirty_bits: PosBitSet,
    /// O(1) bounded visited membership bitset.
    pub visited_bits: PosBitSet,
    /// Sparse overflow fallback for out-of-bounds dirty positions.
    pub dirty_overflow: FastSet<Pos>,
    /// Sparse overflow fallback for out-of-bounds visited positions.
    pub visited_overflow: FastSet<Pos>,
    /// Reusable fast map for computed dust power levels.
    pub power_map: FastMap<Pos, u8>,
    /// Reusable fast map for causal trace attribution (only populated when tracing is enabled).
    pub cause_map: FastMap<Pos, Pos>,
    /// Reusable buffer for pending Sculk vibrations emitted during a propagation pass.
    pub pending_vibs: Vec<(Pos, u8)>,
    /// Optional bounds for lazy `dirty_bits` allocation (deferred until `mark_target` spills past 8).
    dirty_bounds: Option<Bounds>,
    /// True once `sorted_targets` spills past small inline dedup (`>= 8`) into `dirty_bits`.
    using_dirty_bits: bool,
}

impl Default for PowerScratch {
    fn default() -> Self {
        Self::new()
    }
}

/// Lightweight `Clone`: preserves bounding-box dimensions with clean empty scratch buffers so
/// cloning a `Simulator` (e.g., per vector in `verify_truth_table`) never copies transient buffers.
impl Clone for PowerScratch {
    fn clone(&self) -> Self {
        if self.visited_bits.bit_capacity() > 0 && self.dirty_bits.bit_capacity() > 0 {
            Self::with_bounds(self.dirty_bits.bounds())
        } else if let Some(b) = self.dirty_bounds {
            Self::with_dirty_bounds(b)
        } else if self.dirty_bits.bit_capacity() > 0 {
            Self::with_dirty_bounds(self.dirty_bits.bounds())
        } else {
            Self::new()
        }
    }
}

impl PowerScratch {
    /// Construct an empty scratch workspace (all operations gracefully use fast overflow sets
    /// until [`Self::reset_bounds`] is called).
    pub fn new() -> Self {
        Self {
            wire_bfs_queue: VecDeque::new(),
            buckets: Default::default(),
            dirty_vec: Vec::new(),
            next_dirty_vec: Vec::new(),
            dust_positions: Vec::new(),
            sorted_targets: Vec::new(),
            sorted_targets_idx: Vec::new(),
            visited_vec: Vec::new(),
            dirty_bits: PosBitSet::empty(),
            visited_bits: PosBitSet::empty(),
            dirty_overflow: fast_set(),
            visited_overflow: fast_set(),
            power_map: fast_map(),
            cause_map: fast_map(),
            pending_vibs: Vec::new(),
            dirty_bounds: None,
            using_dirty_bits: false,
        }
    }

    /// Construct a scratch workspace with O(1) bitsets sized to `bounds`.
    pub fn with_bounds(bounds: Bounds) -> Self {
        Self {
            wire_bfs_queue: VecDeque::new(),
            buckets: Default::default(),
            dirty_vec: Vec::new(),
            next_dirty_vec: Vec::new(),
            dust_positions: Vec::new(),
            sorted_targets: Vec::new(),
            sorted_targets_idx: Vec::new(),
            visited_vec: Vec::new(),
            dirty_bits: PosBitSet::from_bounds(bounds),
            visited_bits: PosBitSet::from_bounds(bounds),
            dirty_overflow: fast_set(),
            visited_overflow: fast_set(),
            power_map: fast_map(),
            cause_map: fast_map(),
            pending_vibs: Vec::new(),
            dirty_bounds: Some(bounds),
            using_dirty_bits: false,
        }
    }

    /// Construct a scratch workspace recording `bounds` lazily — allocates ZERO bitset memory
    /// until `mark_target` actually spills past 8 targets!
    pub fn with_dirty_bounds(bounds: Bounds) -> Self {
        Self {
            wire_bfs_queue: VecDeque::new(),
            buckets: Default::default(),
            dirty_vec: Vec::new(),
            next_dirty_vec: Vec::new(),
            dust_positions: Vec::new(),
            sorted_targets: Vec::new(),
            sorted_targets_idx: Vec::new(),
            visited_vec: Vec::new(),
            dirty_bits: PosBitSet::empty(),
            visited_bits: PosBitSet::empty(),
            dirty_overflow: fast_set(),
            visited_overflow: fast_set(),
            power_map: fast_map(),
            cause_map: fast_map(),
            pending_vibs: Vec::new(),
            dirty_bounds: Some(bounds),
            using_dirty_bits: false,
        }
    }

    /// Construct a scratch workspace padded by `pad` blocks on every side of `bounds`.
    pub fn with_bounds_padded(bounds: Bounds, pad: i32) -> Self {
        let p = pad.max(0);
        Self::with_bounds(Bounds::new(
            bounds.min.add(-p, -p, -p),
            bounds.max.add(p, p, p),
        ))
    }

    /// Construct a scratch workspace with padded `dirty_bits` only (lazy `dirty_bits` & `visited_bits`).
    pub fn with_dirty_bounds_padded(bounds: Bounds, pad: i32) -> Self {
        let p = pad.max(0);
        Self::with_dirty_bounds(Bounds::new(
            bounds.min.add(-p, -p, -p),
            bounds.max.add(p, p, p),
        ))
    }

    /// Re-anchor bitsets to `bounds` while keeping all `Vec`/`FastMap` heap capacities intact.
    pub fn reset_bounds(&mut self, bounds: Bounds) {
        self.dirty_bounds = Some(bounds);
        if self.dirty_bits.bit_capacity() > 0 {
            self.dirty_bits.reset_bounds_clean(bounds, !self.using_dirty_bits);
        }
        if self.visited_bits.bit_capacity() > 0 {
            self.visited_bits.reset_bounds_clean(bounds, self.visited_vec.is_empty());
        }
        self.dirty_overflow.clear();
        self.visited_overflow.clear();
        self.dirty_vec.clear();
        self.next_dirty_vec.clear();
        self.visited_vec.clear();
        self.sorted_targets.clear();
        self.sorted_targets_idx.clear();
        self.using_dirty_bits = false;
    }

    /// Mark `pos` as dirty/targeted with its cached flat `fast_grid` cell index (`u32::MAX` if OOB).
    /// Wave 19 Perf P0.4: Uses direct `flat_idx` bit ops when `dirty_bits` matches `fast_grid` bounds!
    #[inline]
    pub fn mark_target_idx(&mut self, pos: Pos, flat_idx: u32) -> bool {
        if !self.using_dirty_bits {
            if self.sorted_targets_idx.iter().any(|&(p, _)| p == pos) {
                return false;
            }
            if self.sorted_targets_idx.len() < 8 {
                self.sorted_targets_idx.push((pos, flat_idx));
                return true;
            }
            self.using_dirty_bits = true;
            if self.dirty_bits.bit_capacity() == 0 {
                if let Some(b) = self.dirty_bounds {
                    self.dirty_bits = PosBitSet::from_bounds(b);
                }
            }
            for &(existing, eidx) in &self.sorted_targets_idx {
                let ins = if eidx != u32::MAX && self.dirty_bits.bit_capacity() > (eidx as usize) {
                    debug_assert_eq!(self.dirty_bits.index_of(existing), Some(eidx as usize));
                    self.dirty_bits.try_insert_idx(eidx as usize)
                } else {
                    self.dirty_bits.try_insert(existing)
                };
                if ins.is_none() {
                    self.dirty_overflow.insert(existing);
                }
            }
        }
        let inserted = if flat_idx != u32::MAX && self.dirty_bits.bit_capacity() > (flat_idx as usize) {
            debug_assert_eq!(self.dirty_bits.index_of(pos), Some(flat_idx as usize));
            self.dirty_bits.insert_idx(flat_idx as usize)
        } else {
            match self.dirty_bits.try_insert(pos) {
                Some(is_new) => is_new,
                None => self.dirty_overflow.insert(pos),
            }
        };
        if inserted {
            self.sorted_targets_idx.push((pos, flat_idx));
        }
        inserted
    }

    /// O(K) reset of `sorted_targets_idx`, `dirty_bits`, and `dirty_overflow` without freeing capacity.
    #[inline]
    pub fn clear_targets_idx(&mut self) {
        if self.using_dirty_bits {
            let cap = self.dirty_bits.bit_capacity();
            for &(p, fidx) in &self.sorted_targets_idx {
                if fidx != u32::MAX && (fidx as usize) < cap {
                    let _ = self.dirty_bits.remove_idx(fidx as usize);
                } else {
                    let _ = self.dirty_bits.remove(p);
                }
            }
            if !self.dirty_overflow.is_empty() {
                self.dirty_overflow.clear();
            }
            self.using_dirty_bits = false;
        }
        self.sorted_targets_idx.clear();
    }

    /// Mark `pos` as dirty/targeted. Returns `true` and pushes to `sorted_targets` if newly seen.
    /// Uses ultra-fast inline L1 linear scan while `< 8` targets, lazily allocating `dirty_bits` on spill!
    #[inline]
    pub fn mark_target(&mut self, pos: Pos) -> bool {
        if !self.using_dirty_bits {
            if self.sorted_targets.contains(&pos) {
                return false;
            }
            if self.sorted_targets.len() < 8 {
                self.sorted_targets.push(pos);
                return true;
            }
            self.using_dirty_bits = true;
            if self.dirty_bits.bit_capacity() == 0 {
                if let Some(b) = self.dirty_bounds {
                    self.dirty_bits = PosBitSet::from_bounds(b);
                }
            }
            for &existing in &self.sorted_targets {
                if self.dirty_bits.try_insert(existing).is_none() {
                    self.dirty_overflow.insert(existing);
                }
            }
        }
        let inserted = match self.dirty_bits.try_insert(pos) {
            Some(is_new) => is_new,
            None => self.dirty_overflow.insert(pos),
        };
        if inserted {
            self.sorted_targets.push(pos);
        }
        inserted
    }

    /// O(K) reset of `sorted_targets`, `dirty_bits`, and `dirty_overflow` without freeing capacity.
    #[inline]
    pub fn clear_targets(&mut self) {
        // Bits set through `mark_target_idx` must go too, or a recycled workspace starts out dirty.
        if self.using_dirty_bits {
            self.dirty_bits.clear_positions(&self.sorted_targets);
        }
        self.sorted_targets.clear();
        self.clear_targets_idx();
    }

    /// Mark `pos` as visited during BFS/traversal. Returns `true` if newly visited.
    #[inline]
    pub fn mark_visited(&mut self, pos: Pos) -> bool {
        let inserted = match self.visited_bits.try_insert(pos) {
            Some(is_new) => is_new,
            None => self.visited_overflow.insert(pos),
        };
        if inserted {
            self.visited_vec.push(pos);
        }
        inserted
    }

    /// Check whether `pos` is currently marked visited.
    #[inline]
    pub fn is_visited(&self, pos: Pos) -> bool {
        match self.visited_bits.try_contains(pos) {
            Some(v) => v,
            None => self.visited_overflow.contains(&pos),
        }
    }

    /// O(K) reset of `visited_bits`, `visited_overflow`, and `visited_vec` without freeing capacity.
    #[inline]
    pub fn clear_visited(&mut self) {
        self.visited_bits.clear_positions(&self.visited_vec);
        self.visited_overflow.clear();
        self.visited_vec.clear();
    }

    /// Clear all 16 dust propagation buckets without freeing capacity.
    #[inline]
    pub fn clear_buckets(&mut self) {
        for b in &mut self.buckets {
            b.clear();
        }
    }

    /// Fast O(K) reset of all scratch buffers between propagation passes (zero deallocation).
    pub fn clear_pass(&mut self) {
        self.wire_bfs_queue.clear();
        self.clear_buckets();
        self.clear_targets();
        self.clear_visited();
        self.dirty_vec.clear();
        self.next_dirty_vec.clear();
        self.dust_positions.clear();
        self.power_map.clear();
        self.cause_map.clear();
        self.pending_vibs.clear();
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_clear_targets_leaves_no_marks_behind() {
        let mut ps = PowerScratch::with_dirty_bounds(Bounds::new(Pos::new(0, 0, 0), Pos::new(15, 3, 15)));
        // More than 8 targets, so the marks move from the short list into the bitset.
        let spots: Vec<Pos> = (0..12).map(|i| Pos::new(i, 1, 2)).collect();
        for &p in &spots {
            assert!(ps.mark_target_idx(p, u32::MAX));
        }
        ps.clear_targets();
        for &p in &spots {
            assert!(ps.mark_target_idx(p, u32::MAX), "{p:?} was still marked after clear_targets");
        }
        ps.clear_targets();
        for &p in &spots {
            assert!(ps.mark_target(p), "{p:?} was still marked after clear_targets");
        }
    }

    #[test]
    fn test_fast_hasher_and_collections() {
        let mut m: FastMap<Pos, u8> = fast_map_with_capacity(64);
        let mut s: FastSet<Pos> = fast_set_with_capacity(64);
        for x in -4..=4 {
            for y in -1..=2 {
                for z in -4..=4 {
                    let p = Pos::new(x, y, z);
                    assert_eq!(hash_pos(p), fast_hash_one(&p));
                    let v = ((x.abs() + y.abs() + z.abs()) % 16) as u8;
                    m.insert(p, v);
                    assert!(s.insert(p));
                }
            }
        }
        assert_eq!(m.len(), 9 * 4 * 9);
        assert_eq!(s.len(), 9 * 4 * 9);
        for x in -4..=4 {
            for y in -1..=2 {
                for z in -4..=4 {
                    let p = Pos::new(x, y, z);
                    let exp = ((x.abs() + y.abs() + z.abs()) % 16) as u8;
                    assert_eq!(m.get(&p), Some(&exp));
                    assert!(s.contains(&p));
                }
            }
        }

        // Verify byte-slice write path (strings / slices of every remainder length 0..17)
        let mut sm: FastMap<String, usize> = fast_map();
        for len in 0..=17 {
            let key: String = (0..len).map(|i| (b'a' + (i as u8 % 26)) as char).collect();
            sm.insert(key, len);
        }
        assert_eq!(sm.len(), 18);
        assert_eq!(sm.get("abcdefghi"), Some(&9));
    }

    #[test]
    fn test_dense_grid_3d_indexing_and_copy() {
        let min = Pos::new(-2, -1, -3);
        let max = Pos::new(3, 2, 1);
        let mut grid: DenseGrid3D<u8> = DenseGrid3D::new(min, max, 0u8);
        assert_eq!(grid.dims(), (6, 4, 5));
        assert_eq!(grid.len(), 120);
        assert_eq!(grid.bounds(), Bounds::new(min, max));

        // Verify exact formula: (y - min_y) * sx * sz + (z - min_z) * sx + (x - min_x)
        let probe = Pos::new(1, 2, -1);
        let expected_idx = (2 - (-1)) as usize * 6 * 5 + (-1 - (-3)) as usize * 6 + (1 - (-2)) as usize;
        assert_eq!(grid.index_of(probe), Some(expected_idx));
        assert_eq!(grid.pos_of(expected_idx), probe);

        // Out-of-bounds checks (including extremes)
        assert!(!grid.in_bounds(Pos::new(-3, 0, 0)));
        assert!(!grid.in_bounds(Pos::new(4, 0, 0)));
        assert!(!grid.in_bounds(Pos::new(i32::MIN, 0, 0)));
        assert!(!grid.in_bounds(Pos::new(i32::MAX, 0, 0)));
        assert_eq!(grid.get(Pos::new(100, 0, 0)), None);
        assert!(!grid.set(Pos::new(100, 0, 0), 9));

        assert!(grid.set(probe, 15));
        assert_eq!(grid.get(probe), Some(&15));
        *grid.get_mut(probe).unwrap() = 11;
        assert_eq!(grid.get_or(probe, &0), &11);
        assert_eq!(grid.get_or(Pos::new(99, 99, 99), &7), &7);

        let mut grid2: DenseGrid3D<u8> = DenseGrid3D::from_bounds(Bounds::new(min, max), 0);
        grid2.copy_from_slice(grid.as_slice());
        assert_eq!(grid2.get(probe), Some(&11));

        grid2.clear_fill(3);
        assert!(grid2.as_slice().iter().all(|&v| v == 3));

        grid2.copy_from_grid(&grid);
        assert_eq!(grid2, grid);
    }

    #[test]
    fn test_pos_bitset_and_power_scratch() {
        let b = Bounds::new(Pos::new(-1, 0, -2), Pos::new(4, 3, 2));
        let mut bs = PosBitSet::from_bounds(b);
        assert!(bs.is_empty());

        let pts = [
            Pos::new(-1, 0, -2),
            Pos::new(0, 1, 0),
            Pos::new(4, 3, 2),
            Pos::new(2, 2, -1),
        ];
        for &p in &pts {
            assert!(bs.insert(p));
            assert!(!bs.insert(p));
            assert!(bs.contains(p));
        }
        assert_eq!(bs.count_ones(), pts.len());

        // Out-of-bounds returns None on try_insert
        let oob = Pos::new(10, 10, 10);
        assert_eq!(bs.try_insert(oob), None);
        assert!(!bs.contains(oob));

        let iterated: FastSet<Pos> = bs.iter_ones_pos().collect();
        assert_eq!(iterated.len(), pts.len());
        for &p in &pts {
            assert!(iterated.contains(&p));
        }

        // Sparse clear
        bs.clear_positions(&pts);
        assert!(bs.is_empty());

        // PowerScratch handles both in-bounds and OOB seamlessly
        let mut sc = PowerScratch::with_bounds(b);
        assert!(sc.mark_target(pts[0]));
        assert!(!sc.mark_target(pts[0]));
        assert!(sc.mark_target(oob));
        assert!(!sc.mark_target(oob));
        assert_eq!(sc.sorted_targets.len(), 2);

        assert!(sc.mark_visited(pts[1]));
        assert!(sc.is_visited(pts[1]));
        assert!(sc.mark_visited(oob));
        assert!(sc.is_visited(oob));

        // Clone preserves bounds with clean empty scratch buffers
        let sc_clone = sc.clone();
        assert!(sc_clone.sorted_targets.is_empty());
        assert!(sc_clone.dirty_bits.is_empty());
        assert_eq!(sc_clone.dirty_bits.bounds(), b);

        sc.clear_pass();
        assert!(sc.sorted_targets.is_empty());
        assert!(sc.dirty_bits.is_empty());
        assert!(!sc.is_visited(pts[1]));
        assert!(!sc.is_visited(oob));
    }
}
