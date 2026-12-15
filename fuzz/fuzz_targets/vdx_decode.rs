#![no_main]
use libfuzzer_sys::fuzz_target;
use linkcraft::vsdx;

fuzz_target!(|data: &[u8]| {
    if let Ok(xml) = std::str::from_utf8(data) {
        let _ = vsdx::decode_vdx(xml);
    }
});
