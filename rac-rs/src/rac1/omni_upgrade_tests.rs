use super::*;

#[test]
fn wanted_rule() {
	assert!(!wanted_at(100, 0), "never read");
	assert!(wanted_at(100, 100));
	assert!(wanted_at(130, 100));
	assert!(!wanted_at(131, 100));
	assert!(wanted_at(5, u32::MAX - 3), "field counter wrap");
}

#[test]
fn request_counter() {
	let a = next_request(0, 15);
	assert_eq!(a, (1 << 8) | 15);
	let b = next_request(a, 16);
	assert_eq!(b, (2 << 8) | 16);
	// The 24-bit counter wraps past 0 to 1 (0 stays "never pressed").
	assert_eq!(next_request(0xffff_ff00, 10) >> 8, 1);
	assert_eq!(next_request(0, 0x1_0a) & 0xff, 0x0a);
}

#[test]
fn press_then_read() {
	let before = read_request();
	press(15);
	let after = read_request();
	assert_eq!(after & 0xff, 15);
	assert_ne!(after, before);
	assert!(wanted(), "a read just now keeps the button wanted");
}
