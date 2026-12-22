---
title: LinkCraft competitive roadmap (diagram-as-code ↔ visual, AI-native)
status: in-progress
created: 2026-12-15
branch-base: main
---

# Plan: vượt DiaCraft / LayoutCraft bằng "visual editor cho sơ đồ do code và AI sinh ra"

## Outcome

LinkCraft trở thành công cụ mà developer và AI agent dùng để đi vòng text ↔ hình
mà không mất công chỉnh tay, có thể review sơ đồ trong git, và cài vào AI client
bằng một dòng. Không đua tính năng Visio (ghi `.vsdx`, stencil, in ấn).

## Non-goals

- Ghi `.vsdx`, thư viện stencil Visio, pixel-parity ribbon.
- Control protocol kiểu DiaCraft `--connect` (file-watch live reload đã có trên `main`).
- D2 / PlantUML trước khi Mermaid round-trip hoàn chỉnh.

## Phases

| # | Phase | Status | Branch | Depends on | File |
|---|-------|--------|--------|------------|------|
| 1 | Giữ layout khi round-trip Mermaid | done, merged ([#8](https://github.com/jayll1303/linkcraft/pull/8)) | `feat/mermaid-layout-roundtrip` | — | [phase-01](phase-01-mermaid-layout-roundtrip.md) |
| 2 | Proptest round-trip + cargo-fuzz parser | done, merged ([#11](https://github.com/jayll1303/linkcraft/pull/11)) | `test/roundtrip-fuzz` | 1 merged | [phase-02](phase-02-roundtrip-and-fuzz-tests.md) |
| 3 | `linkcraft diff` + GitHub Action render PR | done, merged ([#12](https://github.com/jayll1303/linkcraft/pull/12)) | `feat/diagram-diff-ci` | 1 merged | [phase-03](phase-03-diagram-diff-and-ci.md) |
| 4 | Phân phối: cài MCP 1 dòng, `.mcpb`, registry | done, merged ([#9](https://github.com/jayll1303/linkcraft/pull/9)) | `feat/mcp-distribution` | — | [phase-04](phase-04-mcp-distribution.md) |
| 5 | Mermaid `erDiagram` + `classDiagram` | done, merged ([#13](https://github.com/jayll1303/linkcraft/pull/13)) | `feat/mermaid-er-class` | 1 merged; tốt nhất sau 2 | [phase-05](phase-05-mermaid-er-class.md) |

## Thứ tự chạy trên cloud

1. **Phase 1** phải merge trước: nó thêm `Node.key` và định dạng `%% @pos`, phase 2, 3, 5 đều dựa vào.
2. Sau khi phase 1 merge: chạy **2, 3, 4 song song** (3 session cloud). Chúng không đụng cùng file:
   - 2: `Cargo.toml` (dev-deps), test modules, thư mục `fuzz/`, workflow fuzz mới.
   - 3: `src/diff.rs` mới, nhánh CLI trong `src/mcp.rs::run_cli`, workflow/action mới.
   - 4: `README.md`, `.github/workflows/release.yml`, `manifest.json` / `server.json` mới.
   - Điểm có thể đụng nhau: 2 và 3 cùng có thể sửa `Cargo.toml`, 3 và 4 cùng sửa `README.md`. Merge theo thứ tự 2 → 3 → 4 và rebase phần sau.
3. **Phase 5** sau khi 2 merge, vì cả hai sửa `src/mermaid.rs` (phase 5 nên để parser ER/class ở module riêng).

Phase 4 không phụ thuộc code của phase 1, có thể chạy ngay từ đầu nếu muốn.

## Môi trường chung cho mọi session cloud

- Linux: `sudo apt-get install -y libgtk-3-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxkbcommon-dev libssl-dev fonts-dejavu-core`
- Rust stable kèm `rustfmt`, `clippy`. Phase 2 cần thêm nightly cho `cargo fuzz`.
- Cổng kiểm tra giống CI (`.github/workflows/ci.yml`):
  - `cargo fmt --all -- --check`
  - `cargo clippy --release --locked --all-targets -- -D warnings`
  - `cargo test --release --locked -- --test-threads=1`
- Thêm dependency thì cập nhật `Cargo.lock` trong cùng commit (CI dùng `--locked`).
- Conventional commits, không nhắc AI trong message; không ghi plan ID hoặc số phase vào code, tên test hay commit.
- Mỗi phase một branch và một PR vào `main`. Không tự merge.

## Acceptance (toàn plan)

- Kéo node → export Mermaid → AI sửa text → import lại: node cũ đứng yên, node mới không chồng lên node khác.
- Không parser nào panic với input bất kỳ (fuzz ≥ 10 phút mỗi target không ra crash).
- PR đổi `.drawio`/`.mmd` có comment tự động với ảnh diff.
- `claude mcp add linkcraft -- linkcraft mcp` có trong README; release đính kèm `.mcpb`.
- `erDiagram` và `classDiagram` import và export được, có test round-trip.

## Việc chỉ bạn làm được (không giao cho cloud)

- Publish lên MCP registry (`mcp-publisher login github` cần tài khoản của bạn).
- Đăng Show HN / r/rust.
