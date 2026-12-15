#![no_main]
use libfuzzer_sys::fuzz_target;
use linkcraft::drawio;

fuzz_target!(|data: &[u8]| {
    let Ok(xml) = std::str::from_utf8(data) else {
        return;
    };
    if let Ok(doc) = drawio::decode(xml) {
        let again = drawio::encode(&doc.pages);
        drawio::decode(&again).expect("re-decoding encoded .drawio failed");
    }
});
