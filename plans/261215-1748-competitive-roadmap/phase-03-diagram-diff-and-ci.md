# Phase 3: `linkcraft diff` + GitHub Action render sơ đồ trong PR

**Repo:** `jayll1303/linkcraft` · **Branch mới từ `main` (sau khi PR #8 merge):** `feat/diagram-diff-ci`

## Mục tiêu

Review sơ đồ trong git: nhìn được node và link nào được thêm, xoá hay sửa giữa hai phiên bản. DiaCraft và LayoutCraft đều chưa có.

## Context

- CLI vào qua `linkcraft::mcp::run_cli(&args)` (`src/main.rs` → `src/mcp.rs`). Hiện có `inspect`, `export`, `layout`, `mcp`. Đọc file bất kỳ định dạng bằng `load_any(path)` trong `mcp.rs`.
- Export SVG/PNG không phụ thuộc font hệ thống: `src/export.rs` (`export::svg(&Sheet)`).
- Match node: dùng `Node.key` (thêm ở PR #8, lưu trong `.drawio` qua `lcKey`), rồi đến id `.drawio`, rồi đến label giống hệt (chỉ dùng khi label là duy nhất).

## Việc cần làm

1. `src/diff.rs` (module mới, export trong `lib.rs`):
   - `pub fn diff(old: &Sheet, new: &Sheet) -> SheetDiff`. Node chia thành `added`, `removed`, `changed` (gồm moved, resized, relabelled, restyled, reparented, kèm danh sách field đổi) và `unchanged`. Link match theo cặp đầu mút (sau khi đã match node) cộng chỉ số thứ tự; link được tính là changed khi label, kiểu hoặc waypoint đổi.
   - `pub fn render_svg(old, new, &SheetDiff) -> String`: vẽ sơ đồ mới, viền xanh lá cho node thêm, vàng cho node đổi, và vẽ "bóng mờ" đỏ đứt nét cho node bị xoá tại vị trí cũ. Link dùng màu tương tự. Thêm chú thích (legend) ở góc. Dùng lại code vẽ của `export.rs`, không viết renderer thứ hai.
   - Hàm tóm tắt dạng JSON và Markdown (bảng đếm cộng danh sách tên).
2. CLI: `linkcraft diff <old> <new> [--page N] [--svg out.svg] [--png out.png] [--json] [--markdown]`. Exit code bằng 0 kể cả khi có khác biệt (đây là công cụ báo cáo, không phải gate). Thêm vào phần help của CLI.
3. MCP tool `diff_diagrams` (`old_path`, `new_path`, `page`) trả về tóm tắt JSON để AI tự kiểm tra thay đổi của chính nó.
4. GitHub Action:
   - `action.yml` ở root repo (composite action): tải binary Linux từ release mới nhất (hoặc `cargo install --git`), tìm các file `*.drawio`, `*.mmd`, `*.vsdx` đổi trong PR, `git show base:path` ra file tạm, chạy `linkcraft diff --png --markdown`, upload ảnh làm artifact, và đăng hoặc cập nhật một comment PR duy nhất (gắn marker ẩn `<!-- linkcraft-diff -->`) gồm bảng tóm tắt và link artifact.
   - Ví dụ dùng: `docs/diagram-diff-action.md` cộng workflow mẫu. Repo này tự dùng nó trên `templates/` hoặc file ví dụ, nếu có.
   - Quyền tối thiểu: `contents: read`, `pull-requests: write`. Không dùng `pull_request_target` với code từ fork.
5. README: thêm một mục ngắn "Review diagrams in pull requests".

## Acceptance

- Unit test cho `diff`: thêm, xoá, di chuyển, đổi label, reparent, link đổi kiểu; sheet giống hệt cho ra 0 khác biệt; đổi thứ tự node không tạo ra khác biệt giả.
- Test CLI trên 2 file tạm: SVG chứa đúng số marker thêm/xoá.
- Workflow chạy được trên một PR thử trong repo, có ảnh chụp comment trong mô tả PR.
- 3 cổng kiểm tra trong `plan.md` đều xanh.

## Rủi ro

- Sơ đồ không có key (vsdx, drawio cũ): match theo label có thể nhầm, nên đánh dấu "low-confidence match" trong JSON.
- Ảnh trong comment PR không nhúng trực tiếp được từ artifact: dùng link artifact. Không commit ảnh vào branch của người dùng.
