use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

use quantulum_rs::{AnnotatedQuantity, Quantity, SourceMetadata, parse, parse_with_metadata};

struct CountingAlloc;

static ALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);
static ALLOC_BYTES: AtomicUsize = AtomicUsize::new(0);

#[allow(unsafe_code)]
unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        ALLOC_BYTES.fetch_add(layout.size(), Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

fn measure<F: FnOnce()>(f: F) -> (usize, usize) {
    let c0 = ALLOC_COUNT.load(Ordering::Relaxed);
    let b0 = ALLOC_BYTES.load(Ordering::Relaxed);
    f();
    let c1 = ALLOC_COUNT.load(Ordering::Relaxed);
    let b1 = ALLOC_BYTES.load(Ordering::Relaxed);
    (c1 - c0, b1 - b0)
}

fn main() {
    // Warm up shared LazyLock parser/registry/regexes before measuring
    let _ = parse("150 km/h").unwrap();
    let _ = parse_with_metadata("150 km/h").unwrap();
    let _ = parse("between 1 and 2 million dollars").unwrap();
    let _ = parse_with_metadata("between 1 and 2 million dollars").unwrap();

    println!(
        "size_of Quantity={}, SourceMetadata={}, AnnotatedQuantity={}",
        std::mem::size_of::<Quantity>(),
        std::mem::size_of::<SourceMetadata>(),
        std::mem::size_of::<AnnotatedQuantity>(),
    );

    let (c_simple_plain, b_simple_plain) = measure(|| {
        let _ = parse("150 km/h").unwrap();
    });
    let (c_simple_meta, b_simple_meta) = measure(|| {
        let _ = parse_with_metadata("150 km/h").unwrap();
    });

    let (c_range_plain, b_range_plain) = measure(|| {
        let _ = parse("between 1 and 2 million dollars").unwrap();
    });
    let (c_range_meta, b_range_meta) = measure(|| {
        let _ = parse_with_metadata("between 1 and 2 million dollars").unwrap();
    });

    println!(
        "simple: plain=({c_simple_plain} allocs, {b_simple_plain} B) vs meta=({c_simple_meta} allocs, {b_simple_meta} B)"
    );
    println!(
        "range:  plain=({c_range_plain} allocs, {b_range_plain} B) vs meta=({c_range_meta} allocs, {b_range_meta} B)"
    );
}
