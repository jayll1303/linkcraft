//! AWS, Azure and Google Cloud services as shapes.
//!
//! The vendors' icons may not be redistributed inside an application, so only the
//! service names and draw.io's ids for them are bundled (`docs/icon-licences.md`).
//! LinkCraft draws a coloured tile with the initials of the service; the id is
//! kept in the file, so draw.io shows the official icon.
//!
//! An icon is identified by a set and an id, such as `aws/lambda`,
//! `gcp/compute_engine` or `azure/compute/Function_Apps.svg`.

use crate::model::{Id, Kind, LabelSide, Node};
use eframe::egui::{vec2, Pos2, Rect, Vec2};
use std::sync::OnceLock;

/// Icon prefixes and the draw.io style each stands for. The sets that can be
/// searched come first; the others only occur in files made with draw.io.
const FORMS: [(&str, &str); 8] = [
    (
        "aws/",
        "shape=mxgraph.aws4.resourceIcon;resIcon=mxgraph.aws4.",
    ),
    ("azure/", "image;aspect=fixed;image=img/lib/azure2/"),
    ("gcp/", "shape=mxgraph.gcp2.hexIcon;prIcon="),
    (
        "aws-product/",
        "shape=mxgraph.aws4.productIcon;prIcon=mxgraph.aws4.",
    ),
    ("aws-shape/", "shape=mxgraph.aws4."),
    ("gcp-shape/", "shape=mxgraph.gcp2."),
    // Two older Azure sets.
    ("azure-shape/", "shape=mxgraph.azure."),
    ("azure-mscae/", "shape=mxgraph.mscae."),
];
/// Shapes of these sets that are frames or need another key to mean anything.
const NOT_ICONS: [&str; 7] = [
    "group",
    "groupCenter",
    "group2",
    "resourceIcon",
    "productIcon",
    "hexIcon",
    "doubleRect",
];
/// Width and height of a newly placed icon.
pub const SIZE: Vec2 = vec2(64., 64.);

/// A cloud service that can be searched and placed.
#[derive(Debug, PartialEq)]
pub struct Service {
    /// Set and draw.io id, the value of [`Node::icon`].
    pub icon: String,
    pub name: &'static str,
    /// Colour of its tile.
    pub fill: u32,
    /// Lower-case text a search looks through.
    words: String,
}
impl Service {
    /// The vendor, as shown next to the name.
    pub fn vendor(&self) -> &'static str {
        match self.icon.split('/').next() {
            Some("aws") => "AWS",
            Some("azure") => "Azure",
            _ => "Google Cloud",
        }
    }
    pub fn node(&self, id: Id, center: Pos2) -> Node {
        let mut n = Node::new(id, Kind::Round, center, 0);
        n.rect = Rect::from_center_size(center, SIZE);
        n.text = self.name.into();
        n.size = 13.;
        n.look.nowrap = true;
        self.apply(&mut n);
        n
    }
    /// Turn an existing shape into this service, keeping its place and label.
    pub fn apply(&self, n: &mut Node) {
        n.icon.clone_from(&self.icon);
        n.kind = kind(&self.icon);
        n.fill = self.fill;
        // draw.io paints the AWS glyph in the line colour; the others have none.
        n.stroke = 0xffffff;
        n.look.no_stroke = self.vendor() != "AWS";
        n.look.no_fill = false;
        n.label_below = true;
    }
}

/// Turn a shape that was only described in words, as in Mermaid, into the tile
/// of `icon`. Ids that draw.io would not know are ignored.
pub fn dress(n: &mut Node, icon: &str) {
    if style(icon).is_none() {
        return;
    }
    n.rect = Rect::from_center_size(n.rect.center(), SIZE);
    n.size = 13.;
    n.look.nowrap = true;
    if let Some(s) = find(icon) {
        return s.apply(n);
    }
    n.icon = icon.into();
    n.kind = kind(icon);
    n.label_below = true;
}

/// Every service, sorted by set and id.
pub fn services() -> &'static [Service] {
    static LIST: OnceLock<Vec<Service>> = OnceLock::new();
    LIST.get_or_init(|| {
        include_str!("../assets/cloud-services/services.tsv")
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|line| {
                let mut part = line.split('\t');
                let (set, fill, id, name) =
                    (part.next()?, part.next()?, part.next()?, part.next()?);
                let (alias, base) = match set {
                    "aws" => ("aws amazon", 0x232f3d),
                    "azure" => ("azure microsoft", 0x0078d4),
                    _ => ("gcp google cloud", 0x5184f3),
                };
                Some(Service {
                    icon: format!("{set}/{id}"),
                    name,
                    fill: u32::from_str_radix(fill, 16).unwrap_or(base),
                    words: format!("{name} {alias} {id}").to_lowercase(),
                })
            })
            .collect()
    })
}
pub fn find(icon: &str) -> Option<&'static Service> {
    services().iter().find(|s| s.icon == icon)
}
/// Services that contain every word of `query`, best matches first.
pub fn search(query: &str) -> Vec<&'static Service> {
    let query = query.trim().to_lowercase();
    if query.chars().count() < 2 {
        return vec![];
    }
    let mut hits: Vec<_> = services()
        .iter()
        .filter(|s| query.split_whitespace().all(|w| s.words.contains(w)))
        .collect();
    hits.sort_by_cached_key(|s| {
        let name = s.name.to_lowercase();
        let id = s.icon.rsplit('/').next().unwrap_or("");
        let rank = match () {
            _ if name == query || id == query || initials(s.name).to_lowercase() == query => 0,
            _ if name.starts_with(&query) => 1,
            _ if name.split([' ', '(']).any(|w| w.starts_with(&query)) => 2,
            _ if name.contains(&query) => 3,
            _ => 4,
        };
        (rank, name.len())
    });
    hits
}
/// The service meant by an icon id or a name such as `AWS Lambda`. The error
/// lists the closest ones.
pub fn resolve(text: &str) -> Result<&'static Service, String> {
    let text = text.trim();
    if let Some(s) = find(text) {
        return Ok(s);
    }
    let lower = text.to_lowercase();
    let (sets, name): (&[&str], &str) = [
        ("aws ", "AWS"),
        ("amazon ", "AWS"),
        ("azure ", "Azure"),
        ("microsoft ", "Azure"),
        ("gcp ", "Google Cloud"),
        ("google ", "Google Cloud"),
    ]
    .iter()
    .find_map(|(p, set)| Some((std::slice::from_ref(set), lower.strip_prefix(p)?)))
    .unwrap_or((&["AWS", "Azure", "Google Cloud"], &lower));
    let same: Vec<_> = services()
        .iter()
        .filter(|s| sets.contains(&s.vendor()) && s.name.to_lowercase() == name.trim())
        .collect();
    match same[..] {
        // One set may list a service under several headings.
        [first, ref rest @ ..] if rest.iter().all(|s| s.vendor() == first.vendor()) => Ok(first),
        _ => {
            let near = if same.is_empty() { search(text) } else { same };
            let near: Vec<_> = near
                .iter()
                .take(8)
                .map(|s| format!("{} ({})", s.icon, s.name))
                .collect();
            Err(if near.is_empty() {
                format!("Unknown icon '{text}'. Use a cloud service name such as 'AWS Lambda'.")
            } else {
                format!("Unknown icon '{text}'. Did you mean: {}?", near.join(", "))
            })
        }
    }
}

/// Ids go into a style, so nothing that could end the value is let through.
fn valid(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 160
        && !id.contains("..")
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_-./()".contains(c))
}
/// The icon a draw.io style stands for, if it is one of these sets.
pub fn from_style(s: &str) -> Option<String> {
    let val = |key: &str| {
        s.split(';')
            .filter_map(|t| t.split_once('='))
            .rfind(|(k, _)| *k == key)
            .map(|(_, v)| v)
    };
    if val("container") == Some("1") {
        return None;
    }
    let aws = |key: &str| val(key).and_then(|v| v.strip_prefix("mxgraph.aws4."));
    let (set, id) = match val("shape").unwrap_or("") {
        "mxgraph.aws4.resourceIcon" => ("aws/", aws("resIcon")?),
        "mxgraph.aws4.productIcon" => ("aws-product/", aws("prIcon")?),
        "mxgraph.gcp2.hexIcon" => ("gcp/", val("prIcon")?),
        shape if shape == "image" || shape.is_empty() && s.starts_with("image;") => {
            let path = val("image")?.trim_start_matches('/');
            ("azure/", path.strip_prefix("img/lib/azure2/")?)
        }
        shape => {
            let (set, id) = FORMS.iter().find_map(|(set, style)| {
                let id = shape.strip_prefix(style.strip_prefix("shape=")?)?;
                (!style.contains(';')).then_some((*set, id))
            })?;
            if NOT_ICONS.contains(&id) {
                return None;
            }
            (set, id)
        }
    };
    valid(id).then(|| format!("{set}{id}"))
}
/// The draw.io style of an icon.
pub fn style(icon: &str) -> Option<String> {
    let (id, style) = FORMS
        .iter()
        .find_map(|(p, style)| Some((icon.strip_prefix(p)?, style)))?;
    valid(id).then(|| format!("{style}{id}"))
}
/// The shape an icon counts as where icons do not exist, such as Mermaid.
pub fn kind(icon: &str) -> Kind {
    let lower = icon.to_lowercase();
    let mut words = lower.split(|c: char| !c.is_ascii_alphanumeric()).skip(1);
    words
        .find_map(|w| match w {
            "s3" | "rds" | "storage" => Some(Kind::Store),
            "user" | "users" | "actor" => Some(Kind::Actor),
            _ if w.starts_with("dynamo") || w.starts_with("database") || w.contains("sql") => {
                Some(Kind::Store)
            }
            _ => None,
        })
        .unwrap_or(Kind::Round)
}
/// Name of the service, made from its id when it is not in the list.
pub fn name(icon: &str) -> String {
    if let Some(s) = find(icon) {
        return s.name.into();
    }
    let last = icon.rsplit('/').next().unwrap_or(icon);
    let last = last.trim_end_matches(".svg");
    let last = last.rsplit('.').next().unwrap_or(last);
    let mut out = last.trim_end_matches("_icon").replace(['_', '-'], " ");
    if let Some(first) = out.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    out
}
/// Up to four letters that stand for a service: `S3`, `EC2`, `La`, `CS`.
fn initials(name: &str) -> String {
    let caps = |w: &str| {
        (2..=4).contains(&w.len())
            && w.chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
    };
    let (name, extra) = name.split_once('(').unwrap_or((name, ""));
    let extra = extra.trim_end_matches(')');
    if caps(extra) {
        return extra.into();
    }
    let words: Vec<&str> = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    match words[..] {
        [one] if caps(one) => one.into(),
        [one] => one.chars().take(2).collect(),
        _ => words
            .iter()
            .filter(|w| !matches!(**w, "for" | "and" | "of" | "on"))
            .filter_map(|w| w.chars().next())
            .take(3)
            .flat_map(char::to_uppercase)
            .collect(),
    }
}
/// The letters on the tile of an icon, their colour and their size. There are
/// none when the label itself is written there.
pub fn badge(n: &Node) -> Option<(String, u32, f32)> {
    let inside = !n.below() && n.look.side == LabelSide::Inside && !n.text.trim().is_empty();
    if n.icon.is_empty() || inside {
        return None;
    }
    let text = initials(&name(&n.icon));
    let side = n.rect.width().min(n.rect.height());
    let size = side * if text.len() > 2 { 0.32 } else { 0.4 };
    let [r, g, b] = [16, 8, 0].map(|s| (n.fill >> s & 0xff) as f32);
    let dark = !n.look.no_fill && 0.299 * r + 0.587 * g + 0.114 * b < 170.;
    Some((text, if dark { 0xffffff } else { 0x1d2943 }, size))
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;
    use std::collections::HashSet;

    #[test]
    fn every_service_has_an_id_that_survives_a_style() {
        let all = services();
        assert!(all.len() > 1100, "{}", all.len());
        let mut seen = HashSet::new();
        for s in all {
            assert!(!s.name.trim().is_empty(), "{}", s.icon);
            assert!(seen.insert(&s.icon), "{} is listed twice", s.icon);
            let style = style(&s.icon).unwrap_or_else(|| panic!("{}", s.icon));
            assert_eq!(from_style(&style).as_ref(), Some(&s.icon));
            assert!(!initials(s.name).is_empty(), "{}", s.name);
        }
    }

    #[test]
    fn services_are_found_by_name_vendor_and_short_name() {
        let first = |q: &str| search(q).first().map(|s| s.icon.as_str());
        assert_eq!(first("lambda"), Some("aws/lambda"));
        assert_eq!(first("s3"), Some("aws/s3"));
        assert_eq!(first("compute engine"), Some("gcp/compute_engine"));
        assert_eq!(
            first("virtual machine"),
            Some("azure/compute/Virtual_Machine.svg")
        );
        assert!(search("azure sql").iter().all(|s| s.vendor() == "Azure"));
        assert!(search("google storage")
            .iter()
            .any(|s| s.icon == "gcp/cloud_storage"));
        assert!(search("a").is_empty(), "one letter is not a search");
        assert!(search("no such service").is_empty());
    }

    #[test]
    fn names_and_ids_resolve_or_suggest() {
        assert_eq!(resolve("AWS Lambda").unwrap().icon, "aws/lambda");
        assert_eq!(resolve(" lambda ").unwrap().icon, "aws/lambda");
        assert_eq!(resolve("aws/ec2").unwrap().name, "EC2");
        assert!(resolve("cloud stor")
            .unwrap_err()
            .contains("gcp/cloud_storage"));
        assert!(resolve("zzz").unwrap_err().contains("Unknown icon"));
    }

    #[test]
    fn only_icons_are_taken_from_a_style() {
        let icon = |s: &str| from_style(s);
        assert_eq!(
            icon("sketch=0;shape=mxgraph.aws4.user;fillColor=#232F3D").as_deref(),
            Some("aws-shape/user")
        );
        assert_eq!(
            icon("shape=mxgraph.gcp2.compute_engine_icon").as_deref(),
            Some("gcp-shape/compute_engine_icon")
        );
        assert_eq!(
            icon("shape=mxgraph.mscae.cloud.azure_load_balancer").as_deref(),
            Some("azure-mscae/cloud.azure_load_balancer")
        );
        assert_eq!(
            icon("image;html=1;image=img/lib/azure2/compute/Disks.svg;").as_deref(),
            Some("azure/compute/Disks.svg")
        );
        for other in [
            "rounded=1",
            "shape=mxgraph.aws4.group;grIcon=mxgraph.aws4.group_vpc",
            "shape=mxgraph.aws4.resourceIcon",
            "shape=mxgraph.aws4.user;container=1",
            "image;image=https://example.com/a.png",
            "image;image=img/lib/azure2/../../a.svg",
            "label;image=img/lib/azure2/compute/Disks.svg",
            "shape=mxgraph.aws4.a b",
        ] {
            assert_eq!(icon(other), None, "{other}");
        }
        assert_eq!(style("aws/a;fillColor=red"), None);
        assert_eq!(style("other/lambda"), None);
    }

    #[test]
    fn tiles_carry_short_readable_letters() {
        for (name, short) in [
            ("Simple Storage Service (S3)", "S3"),
            ("EC2", "EC2"),
            ("Lambda", "La"),
            ("Cloud Storage", "CS"),
            ("Cloud Services (Classic)", "CS"),
        ] {
            assert_eq!(initials(name), short);
        }
        assert_eq!(
            name("azure-mscae/cloud.azure_load_balancer"),
            "Azure load balancer"
        );
        let mut n = find("aws/lambda").unwrap().node(2, pos2(0., 0.));
        assert_eq!(badge(&n).unwrap().1, 0xffffff);
        n.fill = 0xf3f4f6;
        assert_eq!(badge(&n).unwrap().1, 0x1d2943);
        n.label_below = false;
        assert!(
            badge(&n).is_none(),
            "the label takes the place of the letters"
        );
    }
}
