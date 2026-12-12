#![no_main]
// Deliberately failing control; never run as a production target or count as PASS.
libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    assert!(data.first() != Some(&b'A'), "seeded oracle-control defect");
});
