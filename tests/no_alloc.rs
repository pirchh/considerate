//! The untraced hot path must not allocate once the state is sized.
//!
//! This test binary installs a counting global allocator, so it lives in its
//! own file.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

use considerate::{Action, Curve, Reasoner, ReasonerState, Selection};

struct Counting;

static ALLOCS: AtomicUsize = AtomicUsize::new(0);

// SAFETY: forwards to the system allocator and only adds a counter.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::SeqCst);
        // SAFETY: same contract as the caller's.
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: same contract as the caller's.
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::SeqCst);
        // SAFETY: same contract as the caller's.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

fn reasoner(selection: Selection) -> Reasoner<[f32; 8]> {
    let mut b = Reasoner::builder().selection(selection).fallback("a0");
    for a in 0..10 {
        let mut action = Action::new(format!("a{a}"))
            .with_inertia(0.1)
            .with_cooldown(if a % 3 == 0 { 1.0 } else { 0.0 });
        for c in 0..4 {
            let i = (a + c) % 8;
            action = action.consider(
                format!("c{c}"),
                move |v: &[f32; 8]| v[i],
                Curve::logistic(8.0, 0.5),
            );
        }
        b = b.action(action);
    }
    b.build().unwrap()
}

#[test]
fn decide_does_not_allocate() {
    let selections = vec![
        Selection::HighestScore,
        #[cfg(feature = "rand")]
        Selection::WeightedRandomTopN { n: 3 },
        #[cfg(feature = "rand")]
        Selection::WeightedRandomBand { band: 0.2 },
    ];
    for selection in selections {
        let r = reasoner(selection);
        let mut state = ReasonerState::with_capacity(r.actions().len(), 1);
        let contexts: Vec<[f32; 8]> = (0..64)
            .map(|i| core::array::from_fn(|j| ((i * 7 + j * 13) % 17) as f32 / 16.0))
            .collect();

        let before = ALLOCS.load(Ordering::SeqCst);
        let mut chosen = 0usize;
        for ctx in &contexts {
            let d = r.decide(ctx, &mut state);
            chosen += d.action.map_or(0, |id| id.index());
            state.advance(0.25);
        }
        let after = ALLOCS.load(Ordering::SeqCst);
        assert_eq!(after - before, 0, "{selection:?} allocated");
        assert!(chosen > 0);
    }
}
