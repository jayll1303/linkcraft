# Phase 1: giữ layout khi round-trip Mermaid

**Repo:** `jayll1303/linkcraft` · **Branch:** `feat/mermaid-layout-roundtrip` · **PR:** https://github.com/jayll1303/linkcraft/pull/8

## Đã xong (commit `c904227`, đã rebase lên `f056476`)

- `Node.key: String` trong `src/model.rs` (key Mermaid); lưu vào `.drawio` qua style `lcKey=` (`src/drawio.rs`).
- `src/mermaid.rs`:
  - `encode` giữ key gốc (hoặc slug từ label, hoặc `N<i>`; tránh từ khoá như `end`) và thêm các dòng `%% @pos KEY x y w h` / `%% @route A B x,y ...`.
  - `decode_with_prior(src, prior)` khôi phục vị trí theo thứ tự: comment trước, rồi đến sheet trước đó. Node mới được đặt cạnh node láng giềng theo hướng sơ đồ và trượt cho đến khi không chồng lên node nào. Container được nới ra để bao đủ con. Không có vị trí nào được lưu thì chạy `layout::apply`.
- Nút Import và live sync trong `src/ui.rs` truyền trang hiện tại làm prior. MCP `from_mermaid` dùng file đích đang có làm prior, trừ khi truyền `direction`.
- 7 test mới trong `src/mermaid.rs`. Trước khi rebase đã qua fmt, clippy và 49 test.

## Chưa xong (đang nằm ở máy local, chưa commit)

1. `src/ui.rs`: `load_path(p, prior: Option<&Sheet>)`. `open` truyền `None`, còn `reload_from_disk` truyền `Some(self.sheet())`, để file-watch reload `.mmd` (AI sửa file trên đĩa) không làm mất layout.
2. `src/ui/interactions.rs`: test `mermaid_reload_from_disk_keeps_arranged_nodes`.

Nếu bản local chưa được push khi session cloud bắt đầu, làm lại hai việc trên từ `origin/feat/mermaid-layout-roundtrip`:
- Rebase lên `origin/main`. Conflict duy nhất là `README.md`: lấy README của `main`, rồi nối câu về `%% @pos`/`%% @route` vào cuối bullet "2-Way Mermaid & Hierarchical Auto-Layout".
- Sau đó sửa `load_path` như mục 1 và thêm test ở mục 2.

## Validation

- Chạy 3 cổng kiểm tra trong `plan.md`. Test mới phải qua, và test cũ `live_reload_tracks_external_edits_and_protects_dirty_work` cũng phải qua.
- Push với `--force-with-lease` (branch đã rebase). PR #8 phải hết conflict và CI xanh trên cả 3 hệ điều hành.

## Rủi ro

- Live sync trước đây luôn auto-layout lại toàn bộ. Giờ node cũ giữ nguyên vị trí; muốn bố cục lại thì dùng Design > Auto Layout. Ghi rõ điều này trong mô tả PR.
- `encode` giờ luôn có comment layout, nên "Copy Mermaid" dán vào tài liệu sẽ kèm các dòng `%%`. Mermaid bỏ qua chúng nên vẫn hợp lệ.
