#![no_main]
use libfuzzer_sys::fuzz_target;
use linkcraft::mcp;

fuzz_target!(|data: &[u8]| {
    let Ok(line) = std::str::from_utf8(data) else {
        return;
    };
    if let Some(resp) = mcp::handle_line(line) {
        // Every response must itself be valid JSON.
        mcp::parse_json(&resp).expect("server produced invalid JSON");
    }
});
