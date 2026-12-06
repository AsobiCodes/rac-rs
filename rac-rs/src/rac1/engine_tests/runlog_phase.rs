//! Engine `runlog::Phase` (rac-rs#126): the stall notes' step text of a thread marker.
use rac_engine::runlog::Phase;

static STEPS: &[&str] = &["a", "b"];

#[test]
fn phase_text_names_step_and_lap() {
	let p = Phase::new(STEPS);
	assert_eq!(p.text(), "not started");
	p.set(0);
	p.set(1);
	assert_eq!(p.text(), "b (lap 1)");
	p.set(0);
	assert_eq!(p.text(), "a (lap 2)");
	p.set(7);
	assert_eq!(p.text(), "step 7 (lap 2)");
}

#[test]
fn watch_twice_keeps_one_entry() {
	static P: Phase = Phase::new(STEPS);
	rac_engine::runlog::watch(&P);
	rac_engine::runlog::watch(&P);
	rac_engine::runlog::watch_names(&["ee", "ee"]);
}
