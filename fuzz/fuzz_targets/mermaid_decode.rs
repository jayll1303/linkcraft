#![no_main]
use libfuzzer_sys::fuzz_target;
use linkcraft::mermaid;

fuzz_target!(|data: &[u8]| {
    let Ok(src) = std::str::from_utf8(data) else {
        return;
    };
    if let Ok(sheet) = mermaid::decode(src) {
        // Whatever decodes must encode and decode again.
        let text = mermaid::encode(&sheet);
        mermaid::decode(&text).expect("re-decoding encoded Mermaid failed");
        let _ = mermaid::decode_with_prior(src, Some(&sheet));
    }
});
