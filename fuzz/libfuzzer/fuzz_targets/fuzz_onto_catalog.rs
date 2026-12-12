#![no_main]
libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    plugness_fuzz_checks::check("fuzz_onto_catalog", data);
});
