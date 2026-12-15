#![no_main]
use libfuzzer_sys::fuzz_target;
use linkcraft::vsdx;

fuzz_target!(|data: &[u8]| {
    if data.len() > 1 << 20 {
        return;
    }
    let _ = vsdx::decode(data);
});
