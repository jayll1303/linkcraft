//! Hand-picked inputs at the edges of the Mermaid, `.drawio` and JSON-RPC parsers.

use linkcraft::{drawio, mcp, mermaid, model::Kind, vsdx};

#[test]
fn mermaid_chained_edges_create_one_link_per_hop() {
    let s = mermaid::decode("flowchart LR\n  A --> B -.-> C ==> D --- E").unwrap();
    assert_eq!(s.nodes.len(), 5);
    assert_eq!(s.links.len(), 4);
    assert!(s.links[1].dashed);
    assert!(!s.links[3].arrow);
}

#[test]
fn mermaid_self_loops_are_dropped_like_everywhere_else() {
    let s = mermaid::decode("flowchart TD\n  A --> A\n  A --> B").unwrap();
    assert_eq!(s.links.len(), 1);
}

#[test]
fn mermaid_unclosed_and_extra_end_are_tolerated() {
    let s = mermaid::decode("flowchart TD\n subgraph G\n A --> B\n").unwrap();
    assert_eq!(
        s.nodes.iter().filter(|n| n.kind == Kind::Container).count(),
        1
    );
    let s = mermaid::decode("flowchart TD\n A --> B\n end\n end\n").unwrap();
    assert_eq!(s.nodes.len(), 2);
}

#[test]
fn mermaid_without_nodes_is_an_error_not_a_blank_sheet() {
    for src in ["", "flowchart LR", "%% only a comment", "graph TD\n   \n;;"] {
        assert!(mermaid::decode(src).is_err(), "{src:?}");
    }
}

#[test]
fn mermaid_ignores_styling_directives() {
    let s = mermaid::decode(
        "flowchart LR\n classDef hot fill:#f00\n class A hot\n style A fill:#fff\n linkStyle 0 stroke:#f00\n click A \"https://x\"\n A --> B",
    )
    .unwrap();
    assert_eq!(s.nodes.len(), 2);
    assert_eq!(s.links.len(), 1);
}

#[test]
fn mermaid_edge_operators_inside_labels_are_text() {
    let s =
        mermaid::decode("flowchart LR\n A[\"x --> y\"] -->|\"a --- b\"| B(\"(p) [q]\")").unwrap();
    assert_eq!(s.nodes[0].text, "x --> y");
    assert_eq!(s.nodes[1].text, "(p) [q]");
    assert_eq!(s.links[0].text, "a --- b");
}

#[test]
fn mermaid_bad_layout_comments_fall_back_to_auto_layout() {
    let src =
        "flowchart LR\n A --> B\n%% @pos A NaN inf 0 -5\n%% @pos B 1e30 1 2\n%% @route A B x,y ,\n";
    let s = mermaid::decode(src).unwrap();
    assert!(s.nodes.iter().all(|n| n.rect.is_finite()));
    assert!(linkcraft::layout::validate_sheet(&s)
        .overlapping_pairs
        .is_empty());
}

#[test]
fn mermaid_bare_node_ids_declare_nodes() {
    let s = mermaid::decode("flowchart LR\n A\n B_2\n A --> C").unwrap();
    let keys: Vec<&str> = s.nodes.iter().map(|n| n.key.as_str()).collect();
    assert_eq!(keys, ["A", "B_2", "C"]);
}

#[test]
fn mermaid_huge_layout_sizes_are_clamped() {
    let s = mermaid::decode("flowchart LR\n A\n%% @pos A 0 0 999999 999999\n").unwrap();
    assert!(s.nodes[0].rect.width() <= linkcraft::model::MAX_EXTENT);
}

#[test]
fn drawio_rejects_non_diagrams_with_errors() {
    for xml in [
        "",
        "<html/>",
        "<mxfile/>",
        "<mxfile><diagram>!!notbase64</diagram></mxfile>",
        "<mxfile><diagram>AAAA</diagram></mxfile>",
    ] {
        assert!(drawio::decode(xml).is_err(), "{xml:?}");
    }
}

#[test]
fn deeply_nested_xml_is_an_error_not_a_stack_overflow() {
    let nest = |tag: &str| {
        format!(
            "{}{}",
            format!("<{tag}>").repeat(200_000),
            format!("</{tag}>").repeat(200_000)
        )
    };
    let run = move || {
        for tag in ["mxCell", "a"] {
            let inner = nest(tag);
            assert!(drawio::decode(&format!("<mxfile><diagram><mxGraphModel><root>{inner}</root></mxGraphModel></diagram></mxfile>")).is_err());
            assert!(vsdx::decode_vdx(&format!("<VisioDocument>{inner}</VisioDocument>")).is_err());
        }
    };
    // What the main thread has on Windows and in a browser.
    let thread = std::thread::Builder::new().stack_size(1 << 20);
    thread.spawn(run).unwrap().join().unwrap();
}

#[test]
fn drawio_duplicate_ids_and_parent_cycles_do_not_hang() {
    assert!(drawio::decode(
        r#"<mxGraphModel><root><mxCell id="2" vertex="1"><mxGeometry/></mxCell><mxCell id="2" vertex="1"><mxGeometry/></mxCell></root></mxGraphModel>"#
    )
    .is_err());
    let cyc = drawio::decode(
        r#"<mxGraphModel><root><mxCell id="2" parent="3" vertex="1"><mxGeometry x="1"/></mxCell><mxCell id="3" parent="2" vertex="1"><mxGeometry x="2"/></mxCell></root></mxGraphModel>"#,
    )
    .unwrap();
    assert_eq!(cyc.pages[0].nodes.len(), 2);
}

#[test]
fn vdx_and_vsdx_reject_garbage() {
    assert!(vsdx::decode_vdx("").is_err());
    assert!(vsdx::decode_vdx("<VisioDocument/>").is_err());
    assert!(vsdx::decode(b"").is_err());
    assert!(vsdx::decode(b"PK\x05\x06").is_err());
}

#[test]
fn json_rpc_unknown_method_and_id_shapes() {
    let r = mcp::handle_line(r#"{"jsonrpc":"2.0","id":"abc","method":"nope"}"#).unwrap();
    assert!(r.contains("-32601") && r.contains("\"id\":\"abc\""), "{r}");
    let r = mcp::handle_line(r#"{"jsonrpc":"2.0","id":null,"method":"ping"}"#).unwrap();
    assert!(r.contains("\"result\""), "{r}");
    let r =
        mcp::handle_line(r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":7}"#).unwrap();
    assert!(r.contains("\"isError\":true"), "{r}");
}

#[test]
fn json_parser_rejects_malformed_and_deep_input() {
    for bad in ["", "[1,]", "{\"a\"}", "\"\\ud800\"x", "1e", "tru"] {
        assert!(mcp::parse_json(bad).is_err(), "{bad:?}");
    }
    let deep = "[".repeat(100_000);
    assert!(mcp::parse_json(&deep).is_err());
}

#[test]
fn mermaid_subgraphs_that_name_each_other_do_not_form_a_cycle() {
    let src = "flowchart TD\nsubgraph a\nsubgraph b\nsubgraph a\nx\nb\nend\nend\nend\n";
    let sheet = mermaid::decode(src).unwrap();
    for n in &sheet.nodes {
        let up = std::iter::successors(Some(n.id), |id| sheet.node(*id).unwrap().parent);
        assert!(up.take(10).count() < 10, "cycle at {}", n.key);
    }
    let source = mermaid::Source::new(src, &sheet);
    let mut edited = sheet.clone();
    edited.remove(&[sheet.nodes[0].id]);
    let _ = source.patch(&edited);
}

#[test]
fn mermaid_relations_with_one_readable_name_do_not_bring_a_deleted_shape_back() {
    for src in [
        "classDiagram\n  class A\n  class B\n  A --> class B { }\n",
        "erDiagram\n  A\n  B\n  A ||--o{ B C D : has\n",
    ] {
        let mut sheet = mermaid::decode(src).unwrap();
        assert_eq!(sheet.nodes.len(), 2, "{src}");
        let source = mermaid::Source::new(src, &sheet);
        let gone = sheet.nodes[0].id;
        sheet.remove(&[gone]);
        let text = source.patch(&sheet).text;
        let left = mermaid::decode(&text).unwrap();
        assert_eq!(left.nodes.len(), 1, "{text}");
        assert_eq!(left.nodes[0].key, "B");
    }
}
