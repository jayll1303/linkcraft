#![no_main]
use libfuzzer_sys::fuzz_target;
use linkcraft::{drawio, mermaid, plantuml};

fuzz_target!(|data: &[u8]| {
    let Ok(src) = std::str::from_utf8(data) else {
        return;
    };
    if let Ok(read) = plantuml::decode(src) {
        // Whatever is read can be saved and exported.
        let sheet = read.sheet;
        assert!(sheet.nodes.iter().all(|n| n.rect.is_finite()));
        let xml = drawio::encode(std::slice::from_ref(&sheet));
        let back = drawio::decode(&xml).expect("saved PlantUML import does not open");
        assert_eq!(back.pages[0].nodes.len(), sheet.nodes.len());
        mermaid::decode(&mermaid::encode(&sheet)).expect("exported Mermaid does not decode");
    }
});
