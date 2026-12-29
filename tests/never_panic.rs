//! Parsers must return `Ok` or `Err`, never panic, for any input: random
//! strings and "almost valid" documents spliced together from real seeds.

use linkcraft::{
    drawio, mcp, mermaid,
    model::{Link, Sheet},
    vsdx,
};
use proptest::prelude::*;

const MERMAID_SEEDS: &[&str] = &[
    include_str!("../fuzz/seeds/mermaid_decode/services.mmd"),
    include_str!("../fuzz/seeds/mermaid_decode/layout.mmd"),
    include_str!("../fuzz/seeds/mermaid_decode/template0.mmd"),
    include_str!("../fuzz/seeds/mermaid_decode/sequence_checkout.mmd"),
    include_str!("../fuzz/seeds/mermaid_decode/cloud_services.mmd"),
    include_str!("../fuzz/seeds/mermaid_decode/multi_line.mmd"),
    include_str!("../fuzz/seeds/mermaid_decode/class_bodies.mmd"),
];
const DRAWIO_SEEDS: &[&str] = &[
    include_str!("../fuzz/seeds/drawio_decode/template0.drawio"),
    include_str!("../fuzz/seeds/drawio_decode/compressed.drawio"),
    include_str!("../fuzz/seeds/drawio_decode/bare_model.xml"),
    include_str!("../fuzz/seeds/drawio_decode/hidden.drawio"),
];
const VDX_SEEDS: &[&str] = &[include_str!("../fuzz/seeds/vdx_decode/legacy.vdx")];
const VSDX_SEEDS: &[&[u8]] = &[
    include_bytes!("../fuzz/seeds/vsdx_decode/stored.vsdx"),
    include_bytes!("../fuzz/seeds/vsdx_decode/deflated.vsdx"),
];
const MCP_SEEDS: &[&str] = &[
    include_str!("../fuzz/seeds/mcp_request/initialize.json"),
    include_str!("../fuzz/seeds/mcp_request/call_numbers.json"),
    include_str!("../fuzz/seeds/mcp_request/nested.json"),
];

fn config() -> ProptestConfig {
    ProptestConfig {
        // PROPTEST_CASES overrides the default for longer local runs.
        cases: std::env::var("PROPTEST_CASES")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(256),
        failure_persistence: None,
        ..ProptestConfig::default()
    }
}

#[derive(Clone, Debug)]
enum Edit {
    Cut(usize, usize),
    Insert(usize, String),
    Splice(usize, usize, usize),
    Repeat(usize, usize, u8),
}

fn edit() -> impl Strategy<Value = Edit> {
    let junk = prop_oneof![
        Just("-->".to_string()),
        Just("subgraph ".to_string()),
        Just("end\n".to_string()),
        Just("\nactivate A\n".to_string()),
        Just("->>+".to_string()),
        Just("%% @pos bar.1 5 5 0.04 0.04\n".to_string()),
        Just("%% @pos A 1e39 -0 NaN 5\n".to_string()),
        Just("%% @icon A aws/lambda\n".to_string()),
        Just("%% @route A A ,, 1,2,3\n".to_string()),
        Just("[\"".to_string()),
        Just("{{".to_string()),
        Just("<mxCell id=\"2\" parent=\"2\" vertex=\"1\"/>".to_string()),
        Just("<![CDATA[".to_string()),
        Just("&#xFFFF;&amp;".to_string()),
        Just("\u{0}\u{FEFF}é🚀".to_string()),
        Just("\"\\u12".to_string()),
        ".{0,6}",
    ];
    prop_oneof![
        (any::<usize>(), any::<usize>()).prop_map(|(a, b)| Edit::Cut(a, b)),
        (any::<usize>(), junk).prop_map(|(a, s)| Edit::Insert(a, s)),
        (any::<usize>(), any::<usize>(), any::<usize>())
            .prop_map(|(a, b, c)| Edit::Splice(a, b, c)),
        (any::<usize>(), any::<usize>(), 1u8..8).prop_map(|(a, b, n)| Edit::Repeat(a, b, n)),
    ]
}

/// Apply edits to `seed` at char boundaries; `Splice` copies a slice of the
/// document over another position, `Repeat` duplicates a slice.
fn mutate(seed: &str, edits: &[Edit]) -> String {
    let mut s: Vec<char> = seed.chars().collect();
    let at = |i: usize, len: usize| if len == 0 { 0 } else { i % (len + 1) };
    for e in edits {
        let len = s.len();
        match e {
            Edit::Cut(a, b) => {
                let (a, b) = (at(*a, len), at(*b, len));
                let (a, b) = (a.min(b), a.max(b).min(a.min(b) + 64));
                s.drain(a..b);
            }
            Edit::Insert(a, text) => {
                let a = at(*a, len);
                s.splice(a..a, text.chars());
            }
            Edit::Splice(a, b, c) => {
                let (a, b) = (at(*a, len), at(*b, len));
                let (a, b) = (a.min(b), a.max(b).min(a.min(b) + 200));
                let piece: Vec<char> = s[a..b].to_vec();
                let c = at(*c, len);
                s.splice(c..c, piece);
            }
            Edit::Repeat(a, b, n) => {
                let (a, b) = (at(*a, len), at(*b, len));
                let (a, b) = (a.min(b), a.max(b).min(a.min(b) + 40));
                let piece: Vec<char> = s[a..b].to_vec();
                for _ in 0..*n {
                    s.splice(b..b, piece.iter().copied());
                }
            }
        }
    }
    s.into_iter().collect()
}

fn near(seeds: &'static [&'static str]) -> impl Strategy<Value = String> {
    (
        prop::sample::select(seeds),
        prop::collection::vec(edit(), 1..6),
    )
        .prop_map(|(seed, edits)| mutate(seed, &edits))
}

/// Canvas edits on whatever was read must give a text that draws the same shapes.
fn patch_mermaid(src: &str, mut sheet: Sheet) {
    let source = mermaid::Source::new(src, &sheet);
    assert_eq!(source.patch(&sheet).text, src);
    let (first, last) = (sheet.nodes[0].id, sheet.nodes[sheet.nodes.len() - 1].id);
    sheet.nodes[0].text = "Renamed \"é\"".into();
    if first != last {
        let link = Link::new(sheet.next(), last, first);
        sheet.links.push(link);
    }
    let _ = source.patch(&sheet);
    // Trading the paths of two connectors moves messages of a sequence.
    if let [first, .., last] = &mut sheet.links[..] {
        std::mem::swap(&mut first.waypoints, &mut last.waypoints);
    }
    let _ = source.patch(&sheet);
    sheet.remove(&[first]);
    let new = source.patch(&sheet);
    if new.scope == mermaid::Scope::Kept {
        assert!(new.text == src && !new.lost.is_empty());
        return;
    }
    let text = new.text;
    let left = mermaid::decode(&text).map_or(0, |s| s.nodes.len());
    assert!(left <= sheet.nodes.len(), "{src:?} -> {text:?}");
}

fn exercise_mermaid(src: &str) {
    if let Ok(sheet) = mermaid::decode(src) {
        let text = mermaid::encode(&sheet);
        assert!(
            mermaid::decode(&text).is_ok(),
            "encoded Mermaid does not decode:\n{text}"
        );
        let _ = mermaid::decode_with_prior(src, Some(&sheet));
        patch_mermaid(src, sheet);
    }
}

fn exercise_drawio(xml: &str) {
    if let Ok(doc) = drawio::decode(xml) {
        let again = drawio::encode(&doc.pages);
        assert!(drawio::decode(&again).is_ok(), "re-encoded .drawio fails");
        // What is not shown stays the same, however often the file is written.
        let full = drawio::encode_with(&doc.pages, &doc.unread);
        let back = drawio::decode(&full).unwrap_or_else(|e| panic!("{e}\n{xml}\n{full}"));
        let count = |d: &drawio::Loaded| d.unread.iter().map(Vec::len).collect::<Vec<_>>();
        assert_eq!(count(&back), count(&doc), "{xml}\n{full}");
        assert_eq!(drawio::encode_with(&back.pages, &back.unread), full);
    }
}

const D2_SEEDS: &[&str] = &[
    include_str!("../fuzz/seeds/d2_decode/architecture.d2"),
    include_str!("../fuzz/seeds/d2_decode/tables.d2"),
    include_str!("../fuzz/seeds/d2_decode/classes.d2"),
];

const PLANTUML_SEEDS: &[&str] = &[
    include_str!("../fuzz/seeds/plantuml_decode/checkout.puml"),
    include_str!("../fuzz/seeds/plantuml_decode/zoo.plantuml"),
    include_str!("../fuzz/seeds/plantuml_decode/deployment.pu"),
];

fn exercise_d2(src: &str) {
    exercise_import(src, linkcraft::d2::decode(src));
}
fn exercise_plantuml(src: &str) {
    exercise_import(src, linkcraft::plantuml::decode(src));
}

/// Whatever is read can be saved, exported and opened again.
fn exercise_import(src: &str, read: Result<linkcraft::text_import::Import, String>) {
    if let Ok(read) = read {
        let sheet = read.sheet;
        assert!(sheet.nodes.iter().all(|n| n.rect.is_finite()), "{src:?}");
        let xml = drawio::encode(std::slice::from_ref(&sheet));
        let back = drawio::decode(&xml).unwrap_or_else(|e| panic!("{e}\n{src:?}"));
        assert_eq!(back.pages[0].nodes.len(), sheet.nodes.len(), "{src:?}");
        let text = mermaid::encode(&sheet);
        assert!(mermaid::decode(&text).is_ok(), "{src:?}\n{text}");
    }
}

fn exercise_mcp(line: &str) {
    if let Some(resp) = mcp::handle_line(line) {
        assert!(mcp::parse_json(&resp).is_ok(), "invalid JSON reply: {resp}");
    }
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn mermaid_decode_never_panics_on_any_text(s in "\\PC{0,400}") {
        exercise_mermaid(&s);
    }

    #[test]
    fn mermaid_decode_never_panics_on_near_valid_text(s in near(MERMAID_SEEDS)) {
        exercise_mermaid(&s);
    }

    #[test]
    fn d2_decode_never_panics_on_any_text(s in "\\PC{0,400}") {
        exercise_d2(&s);
    }

    #[test]
    fn d2_decode_never_panics_on_near_valid_text(s in near(D2_SEEDS)) {
        exercise_d2(&s);
    }

    #[test]
    fn plantuml_decode_never_panics_on_any_text(s in "\\PC{0,400}") {
        exercise_plantuml(&s);
    }

    #[test]
    fn plantuml_decode_never_panics_on_near_valid_text(s in near(PLANTUML_SEEDS)) {
        exercise_plantuml(&s);
    }

    #[test]
    fn drawio_decode_never_panics_on_any_text(s in "\\PC{0,400}") {
        exercise_drawio(&s);
    }

    #[test]
    fn drawio_decode_never_panics_on_near_valid_xml(s in near(DRAWIO_SEEDS)) {
        exercise_drawio(&s);
    }

    #[test]
    fn vdx_decode_never_panics_on_any_text(s in "\\PC{0,400}") {
        let _ = vsdx::decode_vdx(&s);
    }

    #[test]
    fn vdx_decode_never_panics_on_near_valid_xml(s in near(VDX_SEEDS)) {
        let _ = vsdx::decode_vdx(&s);
    }

    #[test]
    fn vsdx_decode_never_panics_on_damaged_zips(
        seed in prop::sample::select(VSDX_SEEDS),
        flips in prop::collection::vec((any::<usize>(), any::<u8>()), 1..12),
        cut in any::<usize>(),
    ) {
        let mut bytes = seed.to_vec();
        for (i, b) in flips {
            let i = i % bytes.len();
            bytes[i] = b;
        }
        bytes.truncate(cut % (bytes.len() + 1));
        let _ = vsdx::decode(&bytes);
    }

    #[test]
    fn vsdx_decode_never_panics_on_random_bytes(bytes in prop::collection::vec(any::<u8>(), 0..512)) {
        let _ = vsdx::decode(&bytes);
    }

    #[test]
    fn mcp_never_panics_on_any_line(s in "\\PC{0,300}") {
        exercise_mcp(&s);
    }

    #[test]
    fn mcp_never_panics_on_near_valid_requests(s in near(MCP_SEEDS)) {
        exercise_mcp(&s);
    }
}

#[test]
fn seeds_decode_cleanly() {
    for s in MERMAID_SEEDS {
        mermaid::decode(s).unwrap();
    }
    for s in DRAWIO_SEEDS {
        drawio::decode(s).unwrap();
    }
    for s in VDX_SEEDS {
        vsdx::decode_vdx(s).unwrap();
    }
    for b in VSDX_SEEDS {
        vsdx::decode(b).unwrap();
    }
}

#[test]
fn handle_line_answers_protocol_methods_and_refuses_tools() {
    let init = mcp::handle_line(MCP_SEEDS[0]).unwrap();
    assert!(init.contains("\"protocolVersion\""));
    assert!(
        mcp::handle_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none()
    );
    let call = mcp::handle_line(
        r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"inspect_diagram","arguments":{"path":"/etc/passwd"}}}"#,
    )
    .unwrap();
    assert!(call.contains("\"isError\":true"), "{call}");
    assert!(call.contains("not available"), "{call}");
    let bad = mcp::handle_line("{").unwrap();
    assert!(bad.contains("-32700"), "{bad}");
}
