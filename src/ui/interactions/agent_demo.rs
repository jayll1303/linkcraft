//! Records `docs/screenshots/ai-demo.gif` without opening a window.
//!
//! A real `linkcraft mcp` process edits a `.drawio` file over stdio while the
//! real editor, driven by the headless `Window`, live-reloads it. The editor's
//! egui output is rasterized in memory. The strip on top prints the requests and
//! responses as they went over the pipe, minus the temporary folder's path.
//!
//! ```text
//! cargo build --release --locked
//! cargo test --release --locked --bin linkcraft -- --ignored record_agent_demo
//! ffmpeg -y -f concat -i target/agent-demo/frames.txt -fps_mode vfr \
//!   -vf "split[a][b];[a]palettegen=stats_mode=full[p];[b][p]paletteuse=dither=none:diff_mode=rectangle" \
//!   docs/screenshots/ai-demo.gif
//! ```
use super::*;
use eframe::egui::epaint::{ImageData, Primitive};
use linkcraft::mcp::{parse_json, Json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

const SIZE: Vec2 = vec2(940., 620.);
const STRIP: f32 = 124.;
const FILE: &str = "checkout.drawio";

/// CPU painter for egui output, blending in gamma space like the glow backend.
#[derive(Default)]
pub(super) struct Raster {
    textures: HashMap<TextureId, ([usize; 2], Vec<Color32>)>,
}
impl Raster {
    fn load(&mut self, set: Vec<(TextureId, eg::epaint::ImageDelta)>) {
        for (id, delta) in set {
            let ([w, h], pixels) = match &delta.image {
                ImageData::Color(i) => (i.size, i.pixels.clone()),
                ImageData::Font(i) => (i.size, i.srgba_pixels(None).collect()),
            };
            if let Some([x, y]) = delta.pos {
                let (whole, target) = self.textures.get_mut(&id).unwrap();
                for row in 0..h {
                    let at = (y + row) * whole[0] + x;
                    target[at..at + w].copy_from_slice(&pixels[row * w..(row + 1) * w]);
                }
            } else {
                self.textures.insert(id, ([w, h], pixels));
            }
        }
    }
    pub(super) fn paint(&mut self, ctx: &Context, out: FullOutput, size: Vec2) -> Vec<Color32> {
        self.load(out.textures_delta.set);
        let (w, h) = (size.x as usize, size.y as usize);
        let mut image = vec![Color32::BLACK; w * h];
        for item in ctx.tessellate(out.shapes, 1.) {
            let Primitive::Mesh(mesh) = item.primitive else {
                panic!("paint callbacks cannot be rasterized");
            };
            let clip = item
                .clip_rect
                .intersect(Rect::from_min_size(Pos2::ZERO, size));
            let texture = &self.textures[&mesh.texture_id];
            for t in mesh.indices.as_chunks::<3>().0 {
                let v = t.map(|i| mesh.vertices[i as usize]);
                triangle(&mut image, w, clip, v, texture);
            }
        }
        for id in out.textures_delta.free {
            self.textures.remove(&id);
        }
        image
    }
}

fn triangle(
    image: &mut [Color32],
    width: usize,
    clip: Rect,
    mut v: [eg::epaint::Vertex; 3],
    (size, texels): &([usize; 2], Vec<Color32>),
) {
    let cross = |a: Pos2, b: Pos2, p: Pos2| (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
    let mut area = cross(v[0].pos, v[1].pos, v[2].pos);
    if area == 0. {
        return;
    }
    if area < 0. {
        v.swap(1, 2);
        area = -area;
    }
    let bounds = Rect::from_points(&v.map(|v| v.pos)).intersect(clip);
    // Shared edges belong to exactly one triangle, so translucent fills have no seams.
    let owns_edge = [(1, 2), (2, 0), (0, 1)].map(|(a, b)| {
        let d = v[b].pos - v[a].pos;
        d.y < 0. || (d.y == 0. && d.x > 0.)
    });
    let texel = |x: f32, y: f32| {
        let x = x.clamp(0., size[0] as f32 - 1.) as usize;
        let y = y.clamp(0., size[1] as f32 - 1.) as usize;
        texels[y * size[0] + x].to_array().map(f32::from)
    };
    for y in (bounds.top() - 0.5).ceil().max(0.) as usize..(bounds.bottom() + 0.5).max(0.) as usize
    {
        for x in
            (bounds.left() - 0.5).ceil().max(0.) as usize..(bounds.right() + 0.5).max(0.) as usize
        {
            let p = pos2(x as f32 + 0.5, y as f32 + 0.5);
            let k = [
                cross(v[1].pos, v[2].pos, p),
                cross(v[2].pos, v[0].pos, p),
                cross(v[0].pos, v[1].pos, p),
            ];
            if (0..3).any(|i| k[i] < 0. || (k[i] == 0. && !owns_edge[i])) || !clip.contains(p) {
                continue;
            }
            let k = k.map(|k| k / area);
            let mix = |f: &dyn Fn(usize) -> f32| k[0] * f(0) + k[1] * f(1) + k[2] * f(2);
            let tx = mix(&|i| v[i].uv.x) * size[0] as f32 - 0.5;
            let ty = mix(&|i| v[i].uv.y) * size[1] as f32 - 0.5;
            let (x0, y0) = (tx.floor(), ty.floor());
            let (fx, fy) = (tx - x0, ty - y0);
            let corners = [
                (texel(x0, y0), (1. - fx) * (1. - fy)),
                (texel(x0 + 1., y0), fx * (1. - fy)),
                (texel(x0, y0 + 1.), (1. - fx) * fy),
                (texel(x0 + 1., y0 + 1.), fx * fy),
            ];
            let source: [f32; 4] = std::array::from_fn(|c| {
                let tint = mix(&|i| f32::from(v[i].color.to_array()[c]));
                tint * corners.iter().map(|(t, k)| t[c] * k).sum::<f32>() / 255.
            });
            let under = &mut image[y * width + x];
            let below = under.to_array();
            let c = std::array::from_fn::<u8, 4, _>(|c| {
                (source[c] + f32::from(below[c]) * (1. - source[3] / 255.)).round() as u8
            });
            *under = Color32::from_rgba_premultiplied(c[0], c[1], c[2], c[3]);
        }
    }
}

/// The shipped binary running `linkcraft mcp --root <dir>`.
struct Server {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    root: String,
}
impl Server {
    fn start(root: &Path) -> Self {
        // The test runs from somewhere below target/<profile>, which holds the binary.
        let name = format!("linkcraft{}", std::env::consts::EXE_SUFFIX);
        let test = std::env::current_exe().unwrap();
        let mut candidates = test.ancestors().skip(1).map(|dir| dir.join(&name));
        let bin = candidates.find(|p| p.is_file());
        let mut child = Command::new(bin.expect("run `cargo build --release` first"))
            .args(["mcp", "--root"])
            .arg(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        Self {
            input: child.stdin.take().unwrap(),
            output: BufReader::new(child.stdout.take().unwrap()),
            child,
            root: std::fs::canonicalize(root).unwrap().display().to_string(),
        }
    }
    /// Sends one `tools/call` and returns the text the tool answered with.
    fn call(&mut self, tool: &str, args: &str) -> String {
        writeln!(self.input, r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"{tool}","arguments":{args}}}}}"#).unwrap();
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        assert!(line.contains(r#""isError":false"#), "{line}");
        let reply = parse_json(&line).unwrap();
        let text = field(field(&reply, "result"), "content");
        let Json::Arr(parts) = text else {
            panic!("{line}")
        };
        let Json::Str(text) = field(&parts[0], "text") else {
            panic!("{line}")
        };
        // Results name the file by absolute path; keep the temporary folder out of the docs.
        let root = self.root.replace('\\', "\\\\");
        text.replace(&format!("{root}\\\\"), "")
            .replace(&format!("{root}/"), "")
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
fn field<'a>(json: &'a Json, name: &str) -> &'a Json {
    let Json::Obj(fields) = json else {
        panic!("{name}: not an object")
    };
    &fields[name]
}

struct Recorder {
    w: Window,
    app: Raster,
    strip_ctx: Context,
    strip: Raster,
    dir: PathBuf,
    list: String,
    last: Vec<Color32>,
    frames: usize,
    held: usize,
}
impl Recorder {
    /// Runs the editor for `tenths` of a second, storing each picture that differs.
    fn play(&mut self, tenths: usize, tool: &str, args: &str, result: Option<&str>) {
        for _ in 0..tenths {
            // The editor runs at 20 fps; every second frame is stored.
            self.w.e.poll_live_reload(&self.w.ctx);
            let skipped = self.w.run(vec![]);
            self.app.load(skipped.textures_delta.set);
            self.w.e.poll_live_reload(&self.w.ctx);
            let out = self.w.run(vec![]);
            let mut picture = self.app.paint(&self.w.ctx, out, SIZE);
            let size = vec2(SIZE.x, STRIP);
            let raw = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                ..Default::default()
            };
            let out = self
                .strip_ctx
                .run(raw, |ctx| transcript(ctx, tool, args, result));
            let mut image = self.strip.paint(&self.strip_ctx, out, size);
            image.append(&mut picture);
            if image != self.last {
                self.flush();
                self.last = image;
            }
            self.held += 1;
        }
    }
    fn flush(&mut self) {
        if self.held == 0 {
            return;
        }
        let name = format!("{:04}.png", self.frames);
        let file = std::fs::File::create(self.dir.join(&name)).unwrap();
        let mut png = png::Encoder::new(file, SIZE.x as u32, (SIZE.y + STRIP) as u32);
        png.set_color(png::ColorType::Rgb);
        let bytes: Vec<u8> = self
            .last
            .iter()
            .flat_map(|c| [c.r(), c.g(), c.b()])
            .collect();
        png.write_header()
            .unwrap()
            .write_image_data(&bytes)
            .unwrap();
        self.list += &format!("file {name}\nduration {:.1}\n", self.held as f32 / 10.);
        self.frames += 1;
        self.held = 0;
    }
}

fn transcript(ctx: &Context, tool: &str, args: &str, result: Option<&str>) {
    let mono = |text: &str, color| RichText::new(text).monospace().size(12.5).color(color);
    let frame = Frame::new().fill(rgb(0x1d2943)).inner_margin(12.);
    CentralPanel::default().frame(frame).show(ctx, |ui| {
        ui.spacing_mut().item_spacing.y = 5.;
        ui.label(mono("agent > linkcraft mcp --root .", rgb(0x8fa3c4)));
        if !tool.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label(mono(tool, rgb(0x5fd6e4)));
                ui.label(mono(args, Color32::WHITE));
            });
        }
        if let Some(result) = result {
            ui.label(mono(result, rgb(0x8fdc9a)));
        }
    });
}

#[test]
#[ignore = "writes the README demo frames to target/agent-demo"]
fn record_agent_demo() {
    let project = tempfile::tempdir().unwrap();
    let path = project.path().join(FILE);
    let mut server = Server::start(project.path());
    server.call("create_diagram", &format!(r#"{{"path":"{FILE}"}}"#));

    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/agent-demo");
    std::fs::create_dir_all(&dir).unwrap();
    let context = || {
        let ctx = Context::default();
        widgets::setup(&ctx);
        ctx
    };
    let mut r = Recorder {
        w: Window {
            ctx: context(),
            e: Editor::new(),
            size: SIZE,
            time: 0.,
        },
        app: Raster::default(),
        strip_ctx: context(),
        strip: Raster::default(),
        dir,
        list: String::new(),
        last: vec![],
        frames: 0,
        held: 0,
    };
    r.w.e.open(path.clone());
    // Let fonts, panels and the page fit settle before the first stored picture.
    r.play(5, "", "", None);
    r.held = 0;
    r.play(10, "", "", None);

    let mut step = |tool: &str, args: String, hold: usize| {
        r.play(9, tool, &args, None);
        let result = server.call(tool, &args);
        r.play(hold, tool, &args, Some(&result));
        // What the editor shows must be what the agent wrote to disk.
        assert_eq!(r.w.e.sheet(), &drawio::load(&path).unwrap().pages[0]);
        r.w.e.sheet().clone()
    };
    let flow = r"flowchart LR\n web[Web shop] --> api[API gateway]\n api --> orders[Orders]\n orders --> db[(Orders DB)]";
    step(
        "from_mermaid",
        format!(r#"{{"path":"{FILE}","mermaid":"{flow}"}}"#),
        26,
    );
    let sheet = step(
        "from_mermaid",
        format!(
            r#"{{"path":"{FILE}","mermaid":"{flow}\n api --> pay[Payments]\n pay --> bank{{{{Bank API}}}}"}}"#
        ),
        28,
    );
    let id = |key: &str| sheet.nodes.iter().find(|n| n.key == key).unwrap().id;
    step(
        "group_nodes",
        format!(
            r#"{{"path":"{FILE}","ids":[{},{}],"label":"Services"}}"#,
            id("orders"),
            id("pay")
        ),
        24,
    );
    step(
        "update_node",
        format!(
            r#"{{"path":"{FILE}","id":{},"text":"PostgreSQL","color":3}}"#,
            id("db")
        ),
        24,
    );
    step("validate_diagram", format!(r#"{{"path":"{FILE}"}}"#), 32);

    r.flush();
    // The concat demuxer only honours the last duration when a file follows it.
    r.list += &format!("file {:04}.png\n", r.frames - 1);
    std::fs::write(r.dir.join("frames.txt"), &r.list).unwrap();
}
