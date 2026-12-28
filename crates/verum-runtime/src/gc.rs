//! Single-mutator heap. Zero is an empty root/edge, never a source handle.
//! An individually allocated cell stays in place when the slot table grows.
use std::cell::RefCell;
type Result<T> = std::result::Result<T, &'static str>;
const OOM: &str = "managed heap exhausted";
struct Descriptor {
    pointers: &'static [usize],
}
static NODE: Descriptor = Descriptor { pointers: &[1] };
struct Cell {
    descriptor: &'static Descriptor,
    marked: bool,
    words: [i64; 2],
}
const SIZE: usize = std::mem::size_of::<Cell>();
#[derive(Default, Debug)]
pub struct Stats {
    pub allocations: usize,
    pub live: usize,
    pub reclaimed: usize,
    pub collections: usize,
    pub live_bytes: usize,
    pub peak_bytes: usize,
}
pub struct Heap {
    cells: Vec<Vec<Cell>>,
    free: Vec<usize>,
    roots: Vec<i64>,
    work: Vec<usize>,
    threshold: usize,
    limit: usize,
    stress: bool,
    pub stats: Stats,
}
impl Default for Heap {
    fn default() -> Self {
        let limit = std::env::var("VERUM_GC_LIMIT")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(usize::MAX);
        Self::new(limit, std::env::var_os("VERUM_GC_STRESS").is_some())
    }
}
impl Heap {
    pub fn new(limit: usize, stress: bool) -> Self {
        Self {
            cells: vec![],
            free: vec![],
            roots: vec![],
            work: vec![],
            threshold: 256,
            limit,
            stress,
            stats: Stats::default(),
        }
    }
    pub fn enter(&mut self, n: usize) -> Result<usize> {
        let base = self.roots.len();
        self.roots.try_reserve(n).map_err(|_| OOM)?;
        self.roots.resize(base + n, 0);
        Ok(base)
    }
    pub fn root(&mut self, pos: usize, id: i64) {
        self.roots[pos] = id;
    }
    pub fn leave(&mut self, base: usize) {
        self.roots.truncate(base)
    }
    fn idx(&self, id: i64) -> Result<usize> {
        let i = (id as usize).wrapping_sub(1);
        self.cells
            .get(i)
            .filter(|s| !s.is_empty())
            .map(|_| i)
            .ok_or("invalid managed reference")
    }
    fn mark(&mut self, id: i64) -> Result<()> {
        if id != 0 {
            let i = self.idx(id)?;
            if !self.cells[i][0].marked {
                self.cells[i][0].marked = true;
                self.work.push(i);
            }
        }
        Ok(())
    }
    pub fn validate(&self) -> Result<()> {
        let mut live = 0;
        for slot in &self.cells {
            if let Some(c) = slot.first() {
                live += 1;
                if c.marked {
                    return Err("dirty mark");
                }
                for &p in c.descriptor.pointers {
                    if c.words[p] != 0 {
                        self.idx(c.words[p])?;
                    }
                }
            }
        }
        for &r in &self.roots {
            if r != 0 {
                self.idx(r)?;
            }
        }
        if live != self.stats.live
            || live + self.free.len() != self.cells.len()
            || live * SIZE != self.stats.live_bytes
            || self.stats.reclaimed + live != self.stats.allocations
        {
            return Err("invalid heap accounting");
        }
        Ok(())
    }
    pub fn collect(&mut self) -> Result<()> {
        if cfg!(debug_assertions) || self.stress {
            self.validate()?;
        }
        // Reserve both buffers before mutating mark bits.
        self.work.try_reserve(self.stats.live).map_err(|_| OOM)?;
        self.free.try_reserve(self.stats.live).map_err(|_| OOM)?;
        for i in 0..self.roots.len() {
            self.mark(self.roots[i])?;
        }
        while let Some(i) = self.work.pop() {
            for &p in self.cells[i][0].descriptor.pointers {
                self.mark(self.cells[i][0].words[p])?;
            }
        }
        for (i, slot) in self.cells.iter_mut().enumerate() {
            if let Some(c) = slot.first_mut() {
                if c.marked {
                    c.marked = false;
                } else {
                    *slot = Vec::new();
                    self.free.push(i);
                    self.stats.live -= 1;
                    self.stats.reclaimed += 1;
                }
            }
        }
        self.stats.live_bytes = self.stats.live * SIZE;
        self.stats.collections += 1;
        self.threshold = self.stats.live.saturating_mul(2).max(256);
        if cfg!(debug_assertions) || self.stress {
            self.validate()?;
        }
        Ok(())
    }
    fn alloc(&mut self, n: i64) -> Result<i64> {
        if self.stress || self.stats.live >= self.threshold.min(self.limit) {
            self.collect()?;
        }
        if self.stats.live >= self.limit {
            return Err(OOM);
        }
        let mut slot = Vec::new();
        slot.try_reserve_exact(1).map_err(|_| OOM)?;
        slot.push(Cell {
            descriptor: &NODE,
            marked: false,
            words: [n, 0],
        });
        let i = if let Some(i) = self.free.pop() {
            self.cells[i] = slot;
            i
        } else {
            self.cells.try_reserve(1).map_err(|_| OOM)?;
            self.cells.push(slot);
            self.cells.len() - 1
        };
        self.stats.live += 1;
        self.stats.allocations += 1;
        self.stats.live_bytes = self.stats.live * SIZE;
        self.stats.peak_bytes = self.stats.peak_bytes.max(self.stats.live_bytes);
        Ok((i + 1) as i64)
    }
    pub fn apply(&mut self, op: u32, a: i64, b: i64) -> Result<i64> {
        match op {
            0 => self.alloc(a),
            1 => Ok(self.cells[self.idx(a)?][0].words[0]),
            2 => {
                let i = self.idx(a)?;
                self.idx(b)?;
                self.cells[i][0].words[1] = b;
                Ok(0)
            }
            3 => {
                let next = self.cells[self.idx(a)?][0].words[1];
                if next == 0 {
                    Err("empty managed edge")
                } else {
                    Ok(next)
                }
            }
            4 => {
                self.collect()?;
                Ok(0)
            }
            5 => Ok(self.stats.live as i64),
            6 => Ok(self.stats.collections as i64),
            _ => Err("invalid GC operation"),
        }
    }
}
thread_local! {static HEAP:RefCell<Heap>=RefCell::new(Heap::default());}
fn checked<T>(result: Result<T>) -> T {
    result.unwrap_or_else(|msg| {
        eprintln!("[E0307] Error: {msg}");
        std::process::exit(1)
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn vr1_gc_enter(n: usize) -> usize {
    HEAP.with_borrow_mut(|h| checked(h.enter(n)))
}
#[unsafe(no_mangle)]
pub extern "C" fn vr1_gc_root(pos: usize, id: i64) {
    HEAP.with_borrow_mut(|h| h.root(pos, id))
}
#[unsafe(no_mangle)]
pub extern "C" fn vr1_gc_leave(base: usize) {
    HEAP.with_borrow_mut(|h| h.leave(base))
}
#[unsafe(no_mangle)]
pub extern "C" fn vr1_gc_op(op: u32, a: i64, b: i64) -> i64 {
    HEAP.with_borrow_mut(|h| checked(h.apply(op, a, b)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deep_nonmoving_chain_and_cycle() {
        let mut h = Heap::new(50000, false);
        h.enter(1).unwrap();
        let first = h.alloc(2).unwrap();
        let addr = h.cells[0].as_ptr();
        h.root(0, first);
        let mut last = first;
        for i in 1..50000 {
            let next = h.alloc(i).unwrap();
            h.apply(2, last, next).unwrap();
            last = next;
        }
        h.apply(2, last, first).unwrap();
        h.collect().unwrap();
        h.collect().unwrap();
        assert_eq!(addr, h.cells[0].as_ptr());
        assert_eq!(h.stats.live, 50000);
        assert_eq!(h.alloc(0), Err(OOM));
        h.leave(0);
        h.collect().unwrap();
        assert_eq!(h.stats.reclaimed, 50000);
        assert_eq!(h.stats.live_bytes, 0);
        h.validate().unwrap();
    }
    #[test]
    fn scalar_payload_is_not_a_root() {
        let mut h = Heap::new(2, true);
        h.enter(1).unwrap();
        let first = h.alloc(2).unwrap();
        h.root(0, first);
        for _ in 0..1000 {
            h.alloc(1).unwrap();
        }
        h.collect().unwrap();
        assert_eq!(h.stats.live, 1);
        assert_eq!(h.stats.collections, 1002);
        assert_eq!(h.stats.peak_bytes, 2 * SIZE);
    }
}
