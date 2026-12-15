# Phase 4: phân phối MCP (cài một dòng, `.mcpb`, registry)

**Repo:** `jayll1303/linkcraft` · **Branch mới từ `main`:** `feat/mcp-distribution` · Không phụ thuộc phase khác.

## Mục tiêu

Người dùng Claude Code, Claude Desktop, Cursor hay Codex cài LinkCraft MCP trong dưới một phút. Lỗ hổng lớn nhất hiện tại là phân phối (0★), không phải tính năng.

## Context

- Server MCP: `linkcraft mcp` (stdio JSON-RPC, không dependency), code ở `src/mcp.rs`. `Cargo.toml` đã có `[package.metadata.artcraft] mcp_command = ["linkcraft", "mcp"]`.
- Release: `.github/workflows/release.yml` build binary cho Linux, macOS và Windows. Version hiện tại `0.3.0`.
- DiaCraft đã có `.mcpb` và sandbox thư mục. Tham khảo cách làm, không copy.

## Việc cần làm

1. **Kiểm tra spec hiện hành trước khi viết** (spec thay đổi nhanh): định dạng manifest MCPB (`manifest_version`, `server.type: "binary"`, `platforms`, `user_config`) và `server.json` của MCP registry (`$schema`, `name` dạng `io.github.jayll1303/linkcraft`, `packages`). Đọc repo `modelcontextprotocol/mcpb` và `modelcontextprotocol/registry`.
2. **Sandbox thư mục** (điều kiện để quảng bá an toàn): thêm cờ `linkcraft mcp --root <dir>` (lặp được). Khi có `--root`, mọi `path` vào hoặc ra của tool phải nằm trong root sau canonicalize, nếu không thì trả lỗi rõ ràng. Không có `--root` thì giữ hành vi cũ. Test: đường dẫn `..`, symlink ra ngoài, đường dẫn tuyệt đối khác ổ đĩa.
3. **`.mcpb`**: `mcpb/manifest.json`, có `user_config` cho thư mục làm việc (truyền thành `--root`). Thêm bước trong `release.yml` đóng gói binary từng nền tảng thành `linkcraft-<os>-<arch>.mcpb` và đính kèm vào release.
4. **Registry**: `server.json` ở root, trỏ tới asset release (hoặc MCPB). Ghi hướng dẫn publish (`mcp-publisher login github` rồi `mcp-publisher publish`) vào `docs/mcp-install.md`. Bước publish do chủ repo tự chạy.
5. **README, mục "Use with AI agents"** (ngắn, đặt ngay sau Features):
   - `claude mcp add linkcraft -- linkcraft mcp --root .`
   - Snippet JSON cho Claude Desktop, `.cursor/mcp.json`, và `~/.codex/config.toml`.
   - Một ví dụ prompt: "vẽ kiến trúc repo này bằng from_mermaid rồi validate_diagram".
   - Chỗ trống `docs/screenshots/ai-demo.gif` cho GIF demo; chủ repo tự quay.
6. Kiểm tra `tools/list` trả về description đủ rõ để agent tự biết dùng `from_mermaid` thay vì tự đoán toạ độ.

## Acceptance

- Test cho `--root`: chặn được `..` và đường dẫn ngoài root, cho phép đường dẫn bên trong.
- `release.yml` chạy thử bằng `workflow_dispatch` (hoặc tag thử trên fork) tạo ra các file `.mcpb` mở được bằng `mcpb info`/`unpack`, nếu CLI đó có.
- `server.json` validate được với schema registry hiện hành.
- 3 cổng kiểm tra trong `plan.md` đều xanh.

## Chủ repo tự làm

- `mcp-publisher publish`, quay GIF, đăng Show HN / r/rust.
