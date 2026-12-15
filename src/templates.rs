use crate::model::{Id, Kind, Link, Node, Sheet};
use eframe::egui::{pos2 as p, vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TemplateKind {
    SystemArchitecture,
    ApprovalFlowchart,
    SwimlaneProcess,
}

pub const TEMPLATES: [TemplateKind; 3] = [
    TemplateKind::SystemArchitecture,
    TemplateKind::ApprovalFlowchart,
    TemplateKind::SwimlaneProcess,
];

impl TemplateKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::SystemArchitecture => "System Architecture",
            Self::ApprovalFlowchart => "Approval Flowchart",
            Self::SwimlaneProcess => "Swimlane Process",
        }
    }

    pub fn menu_label(self) -> &'static str {
        match self {
            Self::SystemArchitecture => "Template: System Architecture",
            Self::ApprovalFlowchart => "Template: Approval Flowchart",
            Self::SwimlaneProcess => "Template: Swimlane Process",
        }
    }

    pub fn build(self) -> Vec<Sheet> {
        match self {
            Self::SystemArchitecture => vec![system_architecture()],
            Self::ApprovalFlowchart => vec![approval_flowchart()],
            Self::SwimlaneProcess => vec![swimlane_process()],
        }
    }
}

fn add_node(
    s: &mut Sheet,
    kind: Kind,
    bounds: (f32, f32, f32, f32),
    color: usize,
    text: &str,
    parent: Option<Id>,
) -> Id {
    let (x, y, w, h) = bounds;
    let id = s.next();
    let mut n = Node::new(id, kind, p(x, y), color);
    n.rect = eframe::egui::Rect::from_min_size(p(x, y), vec2(w, h));
    n.text = text.into();
    n.bold = true;
    n.parent = parent;
    s.nodes.push(n);
    id
}

fn add_link(s: &mut Sheet, from: Id, to: Id, text: &str, dashed: bool) -> Id {
    let id = s.next();
    let mut l = Link::new(id, from, to);
    l.text = text.into();
    l.dashed = dashed;
    s.links.push(l);
    id
}

/// Cloud-native web application architecture with edge, services container, and data layer.
pub fn system_architecture() -> Sheet {
    let mut s = Sheet::blank("System Architecture");

    let client = add_node(
        &mut s,
        Kind::Actor,
        (48., 196., 96., 112.),
        2,
        "Web & Mobile",
        None,
    );
    let edge = add_node(
        &mut s,
        Kind::Cloud,
        (204., 204., 164., 96.),
        7,
        "CDN & API Gateway",
        None,
    );

    let cluster = add_node(
        &mut s,
        Kind::Container,
        (432., 64., 264., 396.),
        1,
        "Core Services",
        None,
    );
    let auth = add_node(
        &mut s,
        Kind::Round,
        (464., 122., 200., 66.),
        0,
        "Auth & Identity",
        Some(cluster),
    );
    let api = add_node(
        &mut s,
        Kind::Round,
        (464., 220., 200., 66.),
        0,
        "Diagram Engine API",
        Some(cluster),
    );
    let worker = add_node(
        &mut s,
        Kind::Step,
        (464., 318., 200., 66.),
        0,
        "Export Worker",
        Some(cluster),
    );

    let db = add_node(
        &mut s,
        Kind::Store,
        (764., 116., 152., 86.),
        6,
        "PostgreSQL",
        None,
    );
    let cache = add_node(
        &mut s,
        Kind::Store,
        (764., 230., 152., 86.),
        5,
        "Redis Cache",
        None,
    );
    let storage = add_node(
        &mut s,
        Kind::Document,
        (764., 344., 152., 84.),
        4,
        "Object Storage",
        None,
    );

    add_link(&mut s, client, edge, "HTTPS", false);
    add_link(&mut s, edge, auth, "JWT", false);
    add_link(&mut s, edge, api, "REST", false);
    add_link(&mut s, api, worker, "Jobs", true);
    add_link(&mut s, auth, db, "", false);
    add_link(&mut s, api, cache, "Read/Write", false);
    add_link(&mut s, worker, storage, "SVG / PDF", false);

    s
}

/// Classic release approval flowchart with decision branching and rework loop.
pub fn approval_flowchart() -> Sheet {
    let mut s = Sheet::blank("Approval Flowchart");

    let start = add_node(
        &mut s,
        Kind::Terminal,
        (88., 76., 152., 54.),
        2,
        "Proposal Draft",
        None,
    );
    let review = add_node(
        &mut s,
        Kind::Round,
        (328., 68., 176., 70.),
        1,
        "Technical Review",
        None,
    );
    let decision = add_node(
        &mut s,
        Kind::Decision,
        (338., 206., 156., 104.),
        5,
        "Approved?",
        None,
    );
    let revise = add_node(
        &mut s,
        Kind::Round,
        (596., 223., 172., 70.),
        4,
        "Revise & Update",
        None,
    );
    let assets = add_node(
        &mut s,
        Kind::Store,
        (88., 382., 152., 84.),
        7,
        "Release Assets",
        None,
    );
    let deploy = add_node(
        &mut s,
        Kind::Process,
        (328., 390., 176., 68.),
        1,
        "Publish Release",
        None,
    );
    let done = add_node(
        &mut s,
        Kind::Terminal,
        (596., 397., 172., 54.),
        6,
        "Live in Production",
        None,
    );

    add_link(&mut s, start, review, "", false);
    add_link(&mut s, review, decision, "", false);
    add_link(&mut s, decision, revise, "Changes", false);
    add_link(&mut s, revise, review, "Resubmit", true);
    add_link(&mut s, decision, deploy, "Yes", false);
    add_link(&mut s, assets, deploy, "Checksums", true);
    add_link(&mut s, deploy, done, "", false);

    s
}

/// Cross-functional swimlane workflow with three team containers.
pub fn swimlane_process() -> Sheet {
    let mut s = Sheet::blank("Swimlane Process");

    let lane_prod = add_node(
        &mut s,
        Kind::Container,
        (56., 56., 252., 412.),
        2,
        "Product",
        None,
    );
    let lane_eng = add_node(
        &mut s,
        Kind::Container,
        (344., 56., 252., 412.),
        1,
        "Engineering",
        None,
    );
    let lane_qa = add_node(
        &mut s,
        Kind::Container,
        (632., 56., 252., 412.),
        6,
        "QA & Release",
        None,
    );

    let spec = add_node(
        &mut s,
        Kind::Document,
        (92., 122., 180., 78.),
        0,
        "Write Spec",
        Some(lane_prod),
    );
    let prioritize = add_node(
        &mut s,
        Kind::Round,
        (92., 256., 180., 68.),
        0,
        "Prioritize Scope",
        Some(lane_prod),
    );

    let design = add_node(
        &mut s,
        Kind::Round,
        (380., 126., 180., 68.),
        0,
        "Architecture",
        Some(lane_eng),
    );
    let build = add_node(
        &mut s,
        Kind::Step,
        (380., 256., 180., 68.),
        0,
        "Implement & Test",
        Some(lane_eng),
    );

    let verify = add_node(
        &mut s,
        Kind::Decision,
        (680., 238., 156., 104.),
        5,
        "Checks Pass?",
        Some(lane_qa),
    );
    let ship = add_node(
        &mut s,
        Kind::Terminal,
        (672., 382., 172., 54.),
        6,
        "Ship Release",
        Some(lane_qa),
    );

    add_link(&mut s, spec, prioritize, "", false);
    add_link(&mut s, prioritize, design, "Handoff", false);
    add_link(&mut s, design, build, "", false);
    add_link(&mut s, build, verify, "PR", false);
    add_link(&mut s, verify, build, "Fix", true);
    add_link(&mut s, verify, ship, "Pass", false);

    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{drawio, export};

    #[test]
    fn all_templates_are_valid_and_roundtrip_drawio_and_svg() {
        for kind in TEMPLATES {
            let pages = kind.build();
            assert_eq!(pages.len(), 1);
            let sheet = &pages[0];
            assert!(
                sheet.nodes.len() >= 6,
                "{} should have rich sample nodes",
                kind.name()
            );
            assert!(
                sheet.links.len() >= 5,
                "{} should have connectors",
                kind.name()
            );

            let xml = drawio::encode(&pages);
            let decoded = drawio::decode(&xml).expect("template drawio roundtrip");
            assert_eq!(decoded.pages.len(), 1);
            assert_eq!(decoded.pages[0].nodes.len(), sheet.nodes.len());
            assert_eq!(decoded.pages[0].links.len(), sheet.links.len());

            let svg = export::svg(sheet).expect("template svg export");
            assert!(svg.contains("<svg"));
        }
    }
}
