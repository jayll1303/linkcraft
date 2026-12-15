# Phase 5: Mermaid `erDiagram` + `classDiagram`

**Repo:** `jayll1303/linkcraft` · **Branch mới từ `main` (sau PR #8, tốt nhất sau phase 2):** `feat/mermaid-er-class`

## Mục tiêu

Developer dán schema DB hoặc class diagram (thường do AI sinh) vào là có hình chỉnh được, rồi xuất ngược lại Mermaid mà vẫn giữ layout. Đã có sẵn shape `Kind::Class` (UML Class/Entity).

## Context

- `src/mermaid.rs`: `decode` hiện chỉ nhận header `flowchart`/`graph`, phần round-trip layout (`%% @pos`, `Node.key`, `decode_with_prior`, `restore_layout`) đã có từ PR #8 và phải dùng chung.
- `Kind::Class` vẽ 3 ngăn (tên, thuộc tính, phương thức) qua `details()` trong `src/model.rs`. Cần kiểm tra cách text nhiều dòng hiển thị trong ngăn để quyết định định dạng `Node.text`.
- Auto-layout: `layout::apply(&mut sheet, dir)`.

## Việc cần làm

1. Tách parser theo loại sơ đồ: đặt `src/mermaid/er.rs` và `src/mermaid/class.rs` (hoặc `mermaid_er.rs`, `mermaid_class.rs`), còn `decode` thì dispatch theo header. Mục đích là hạn chế conflict với test ở phase 2.
2. **erDiagram**:
   - Entity `CUSTOMER { string name PK "comment" }` thành `Kind::Class`, tên ở dòng đầu và mỗi thuộc tính một dòng (`name: string PK`).
   - Quan hệ `CUSTOMER ||--o{ ORDER : places`: tạo link có label `places`, lưu cardinality để export lại đúng (ví dụ trong label `||--o{` hoặc một field mới trên `Link`; chọn cách ít xâm lấn nhất và ghi lý do vào PR). Quan hệ non-identifying (`..`) thì dùng nét đứt.
3. **classDiagram**:
   - `class Animal { +String name +eat() void }` và cú pháp `Animal : +age int`.
   - Quan hệ `<|--`, `*--`, `o--`, `-->`, `..>`, `..|>`, `--`, `..` cùng label `: text` và cardinality `"1" --> "*"`. Mỗi loại map sang kiểu mũi tên hoặc nét đứt hiện có. Nếu `Link` chưa có kiểu mũi tên (tam giác rỗng, kim cương), thêm enum đầu mũi tên tối thiểu và vẽ trong canvas cộng export SVG.
   - Annotation `<<interface>>` thì giữ trong text.
4. **Export**: `encode` chọn kiểu sơ đồ. Đề xuất: ghi `%% @type er|class|flowchart` trong khối layout, và khi không có dấu đó thì sheet toàn `Kind::Class` sẽ xuất ra `classDiagram`. MCP `to_mermaid` nhận thêm tham số `flavor` để ép kiểu.
5. Bổ sung tool MCP (`from_mermaid` nhận cả 3 loại) và README (một dòng trong bullet Mermaid, kèm ví dụ ER).

## Acceptance

- Test: parse ER và class mẫu (lấy từ docs Mermaid, kể cả comment và attribute có key/comment), round-trip `decode(encode(x))` giữ nguyên entity, thuộc tính, quan hệ, cardinality và layout (`%% @pos`); sơ đồ sau auto-layout không có chồng lấn.
- Nếu phase 2 đã merge: thêm generator ER/class vào property test round-trip.
- Flowchart cũ không đổi hành vi; toàn bộ test hiện có vẫn qua.
- 3 cổng kiểm tra trong `plan.md` đều xanh.

## Rủi ro

- Thêm field vào `Link` thì phải sửa chỗ tạo `Link` trong `drawio.rs`/`vsdx.rs` và lưu field đó vào `.drawio` (style `lcHead=`), nếu không đi vòng qua `.drawio` sẽ mất.
- Sequence diagram nằm ngoài phạm vi (cần kiểu layout khác hẳn).
