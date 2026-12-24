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
        // Writing back canvas edits must not panic either; no edit changes nothing.
        let source = mermaid::Source::new(src, &sheet);
        assert_eq!(source.patch(&sheet).text, src);
        let mut edited = sheet.clone();
        edited.nodes[0].text.push_str(" edited");
        let _ = source.patch(&edited);
        // Trading the paths of two connectors moves messages of a sequence.
        if let [first, .., last] = &mut edited.links[..] {
            std::mem::swap(&mut first.waypoints, &mut last.waypoints);
            last.text.push_str(" moved");
        }
        let _ = source.patch(&edited);
        edited.remove(&[sheet.nodes[0].id]);
        let _ = source.patch(&edited);
    }
});
