# Phase 2: proptest round-trip + cargo-fuzz cho parser

**Repo:** `jayll1303/linkcraft` · **Branch mới từ `main` (sau khi PR #8 merge):** `test/roundtrip-fuzz`

## Mục tiêu

Không parser nào panic với input bất kỳ, và các phép encode/decode là round-trip đúng. Đây là chỗ AI và người dùng đưa dữ liệu lạ vào nhiều nhất.

## Context

- Parser nằm ở `src/mermaid.rs` (`decode`, `decode_with_prior`, `encode`), `src/drawio.rs` (`decode(&str) -> Result<Loaded>`, `encode(&[Sheet])`), `src/vsdx.rs` (`decode(&[u8])`, `decode_vdx(&str)`), `src/mcp.rs` (JSON-RPC: request parse và `call_tool`).
- Crate có lib (`src/lib.rs` export `drawio, export, layout, mcp, mermaid, model, templates, vsdx`), nên fuzz target gọi thẳng `linkcraft::...` được.
- Hiện có khoảng 50 `#[test]`. Phần sửa Mermaid có 3 + 7 test, layout có 1, vsdx 2, mcp 2.

## Việc cần làm

1. **Proptest** (dev-dependency `proptest`):
   - Viết generator `Sheet` hợp lệ: 1–40 node, kind ngẫu nhiên lấy từ `model::KINDS`, label Unicode (có cả tiếng Việt, `"`, `|`, `<br>`, chuỗi rỗng), key trùng nhau hoặc là từ khoá (`end`), container lồng tới 3 cấp, link có hoặc không có waypoint, rect toạ độ hữu hạn.
   - Thuộc tính Mermaid: `decode(encode(s))` giữ nguyên số node, số link, label (đã qua `clean_label`), kind (với các kind Mermaid biểu diễn được), quan hệ cha con, rect (sai số ≤ 0.1), waypoint. Và `encode(decode(encode(s))) == encode(s)`.
   - Thuộc tính drawio: `drawio::decode(drawio::encode(pages))` giữ nguyên node, link, rect, key và cha con.
   - Thuộc tính layout: sau `layout::apply`, `validate_sheet(..).overlapping_pairs` rỗng với mọi đồ thị sinh ra (kể cả có chu trình), và container bao đủ con.
   - `decode_with_prior`: node có key trong prior giữ đúng rect của prior; node mới không chồng lên node cũ.
2. **Never-panic proptest** cho `mermaid::decode`, `drawio::decode` và `vsdx::decode_vdx` với chuỗi tuỳ ý, cộng các chuỗi "gần hợp lệ" (ghép mảnh từ input hợp lệ).
3. **cargo-fuzz** (`fuzz/` riêng, nightly): các target `mermaid_decode`, `drawio_decode`, `vsdx_decode` (bytes zip), `vdx_decode`, `mcp_request` (một dòng JSON-RPC bất kỳ; dùng API xử lý request trong `mcp.rs`, nếu chưa có hàm public thuần thì tách ra một hàm `pub fn handle_line(&str) -> Option<String>` không đụng I/O). Seed corpus lấy từ test hiện có và `templates.rs`.
   - Chạy mỗi target ≥ 10 phút. Mỗi crash tìm được thì sửa ở code nguồn và thêm test hồi quy với input tối giản.
4. **CI**: thêm `.github/workflows/fuzz.yml`, chạy theo lịch hằng tuần và `workflow_dispatch`, mỗi target 120 giây trên nightly. Không gắn vào CI của PR để PR không bị chậm.
5. Thêm một dòng vào README, phần "Headless E2E UI Tests" hoặc phần test: nói rằng parser được fuzz và có property test round-trip.

## Acceptance

- Tổng số test (kể cả property test) ≥ 90; 3 cổng kiểm tra trong `plan.md` đều xanh.
- Không crash sau ≥ 10 phút mỗi target. Ghi thời gian chạy và số exec vào mô tả PR.
- Mọi bug fuzz/proptest tìm ra đều có test hồi quy riêng; không nới lỏng assertion để test qua.

## Rủi ro

- Waypoint/rect có thể lệch do `fmt_num` làm tròn 0.1: generator sinh toạ độ bội số 0.1, hoặc so sánh có sai số.
- `vsdx::decode` có zip/deflate: giới hạn kích thước input trong fuzz (≤ 1 MB), và nếu thấy zip bomb thì thêm giới hạn giải nén trong code.
