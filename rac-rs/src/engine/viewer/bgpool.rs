//! [PC] Background threads with a rayon pool of their own: the level-prefetch thread (scene build) and the vegetation replan run
//! their par_iters there, not on the global frame worker pool (`startup.rs` `init_pool`).
//!
//! Why: the render thread is worker 0 of the global pool (`use_current_thread`), so while it waits inside a `join` / `par_iter`
//! of a frame (`interp::par`, `marker_clip` refresh / selective, `gpuhero::set_poses`, prop skinning) it steals other queued jobs
//! instead of sleeping. With a background `par_iter` on the same pool it could steal a long slice of that and the frame took
//! several ms longer (a 1%-low spike).
//!
//! `spawn` starts a new named thread as before (its thread-locals start fresh, as `retail::defer_*` and the particle `Rng` copy
//! need) and makes it worker 0 of a pool built for that thread alone; the pool's other workers run at below-normal priority
//! (`hot::idle`) and end with the thread. Work started there never reaches the global injector. The results of every parallel
//! collect keep their order, so the output does not depend on which pool ran it. The thread itself runs pieces of its own par_iters
//! too (worker 0): a parallel closure must not use its thread-locals (`retail::defer_*`, the particle `Rng::shared()` copy); none does.

/// Pool size for `frame` frame-pool threads: as many (at least one), so a level prefetch builds as fast as it did on the frame pool;
/// below normal priority, the extra workers only take the cores the frame's threads leave free.
pub fn threads_for(frame: usize) -> usize {
	frame.max(1)
}

/// `std::thread::Builder::new().name(name).stack_size(stack).spawn(f)`, with `f`'s rayon work on a pool of its own (see the module
/// doc). Its workers get the same stack size. Without a pool (the build failed) `f` runs as before, on the global pool.
pub fn spawn<T: Send + 'static>(name: &str, stack: usize, f: impl FnOnce() -> T + Send + 'static) -> std::io::Result<std::thread::JoinHandle<T>> {
	let n = threads_for(rayon::current_num_threads());
	let tag = name.to_string();
	std::thread::Builder::new().name(name.into()).stack_size(stack).spawn(move || {
		let pool = rayon::ThreadPoolBuilder::new()
			.num_threads(n)
			.use_current_thread()
			.stack_size(stack)
			.thread_name(move |i| format!("{tag}-{i}"))
			// Not called for the current thread (index 0): it keeps its priority.
			.start_handler(|_| crate::hot::idle())
			.build();
		match pool {
			Ok(p) => p.install(f),
			Err(_) => f(),
		}
	})
}

/// Most threads of the frame worker pool `frame_pool_init` builds (R&C1's `startup.rs` `init_pool` uses the same cap).
pub const FRAME_POOL_MAX: usize = 4;

/// Size of the frame worker pool: RAC_THREADS when set (> 0), else the hardware threads up to `FRAME_POOL_MAX`.
pub fn frame_pool_threads(env: Option<&str>, hw: usize) -> usize {
	env.and_then(|v| v.trim().parse::<usize>().ok()).filter(|&n| n > 0).unwrap_or_else(|| hw.clamp(1, FRAME_POOL_MAX))
}

/// [PC] [b55 N1] Builds the global rayon pool as the frame worker pool, with the CALLING thread as worker 0 (call it from the render
/// thread before any rayon work; a second call keeps the first pool). For a game whose host did not build one (R&C1 builds its own
/// in `startup.rs` and does not call this).
/// Why (R&C2, measured on the user's Aranos session, build 55 N1): without it the render thread's per-frame par_iters (`clip_props`,
/// `set_metal_props`, ...) went to rayon's default pool of one worker per hardware thread (24 on a Ryzen 9 7900) while the render
/// thread slept on a latch: a piece that landed on a worker preempted by the game / GS threads held the frame for a scheduler
/// quantum (props_clip / props_metal 0.2 ms -> 8-50 ms, the 1% lows).
pub fn frame_pool_init() {
	let hw = std::thread::available_parallelism().map_or(1, |n| n.get());
	let n = frame_pool_threads(std::env::var("RAC_THREADS").ok().as_deref(), hw);
	match rayon::ThreadPoolBuilder::new().num_threads(n).use_current_thread().thread_name(|i| format!("frame-worker-{i}")).build_global() {
		Ok(()) => eprintln!("frame pool: {n} workers, the render thread is worker 0"),
		Err(e) => eprintln!("frame pool: kept the pool already built ({e})"),
	}
}

#[cfg(test)]
mod tests {
	use rayon::prelude::*;

	#[test]
	fn frame_pool_size() {
		assert_eq!(super::frame_pool_threads(None, 24), 4);
		assert_eq!(super::frame_pool_threads(None, 2), 2);
		assert_eq!(super::frame_pool_threads(None, 0), 1);
		assert_eq!(super::frame_pool_threads(Some("6"), 24), 6);
		assert_eq!(super::frame_pool_threads(Some("0"), 3), 3);
		assert_eq!(super::frame_pool_threads(Some("x"), 24), 4);
	}

	#[test]
	fn as_many_threads_at_least_one() {
		assert_eq!([0, 1, 2, 3, 4, 8].map(super::threads_for), [1, 1, 2, 3, 4, 8]);
	}

	/// `f` runs on the spawned thread itself (worker 0 of its own pool), its par_iter keeps its order, and the work ran on that pool.
	#[test]
	fn spawn_runs_on_its_own_thread_and_pool() {
		let h = super::spawn("bgtest", 8 << 20, || {
			let name = std::thread::current().name().map(str::to_string);
			let v = (0..5000u32).into_par_iter().map(|x| x * 2).collect::<Vec<_>>();
			let workers = (0..64u32).into_par_iter().map(|_| std::thread::current().name().unwrap_or("").to_string()).collect::<Vec<_>>();
			(name, rayon::current_thread_index(), v, workers)
		});
		let (name, idx, v, workers) = h.unwrap().join().unwrap();
		assert_eq!(name.as_deref(), Some("bgtest"));
		assert_eq!(idx, Some(0));
		assert!(v.iter().enumerate().all(|(i, &x)| x == i as u32 * 2));
		assert!(workers.iter().all(|w| w == "bgtest" || w.starts_with("bgtest-")), "{workers:?}");
	}
}
