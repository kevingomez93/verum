//! Measures explicit collections with ten rooted survivors per batch.
use std::time::Instant;
use verum_runtime::gc::Heap;

fn main() {
    let mut heap = Heap::new(usize::MAX, false);
    let base = heap.enter(10).unwrap();
    let mut pauses = Vec::new();
    let mut survived = 0usize;
    let mut before_collection = 0usize;
    let start = Instant::now();
    for _ in 0..1000 {
        for i in 0..100 {
            let id = heap.apply(0, i, 0).unwrap();
            if i % 10 == 0 {
                heap.root(base + (i / 10) as usize, id);
            }
        }
        before_collection += heap.stats.live;
        let before = Instant::now();
        heap.collect().unwrap();
        pauses.push(before.elapsed().as_nanos() as u64);
        survived += heap.stats.live;
    }
    let elapsed = start.elapsed().as_nanos();
    pauses.sort_unstable();
    let s = &heap.stats;
    println!(
        "{{\"allocations\":{},\"elapsed_ns\":{},\"collections\":{},\"live\":{},\"peak_heap_bytes\":{},\"survival_rate\":{},\"pause_p50_ns\":{},\"pause_p95_ns\":{},\"pause_p99_ns\":{},\"pause_max_ns\":{}}}",
        s.allocations,
        elapsed,
        s.collections,
        s.live,
        s.peak_bytes,
        survived as f64 / before_collection as f64,
        pauses[499],
        pauses[949],
        pauses[989],
        pauses[999]
    );
}
