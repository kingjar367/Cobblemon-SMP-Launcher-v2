# Phát hành launcher và bộ modpack

## Tách mã nguồn khỏi dữ liệu phân phối

Repository `kingjar367/Cobblemon-SMP-Launcher` đang ở chế độ **Private**. Đây là nơi lưu mã nguồn và cấu hình phát triển; người chơi không thể tải bản phát hành hoặc bộ modpack từ repository này nếu không được cấp quyền.

Không nhúng GitHub Personal Access Token, GitHub App token hoặc khóa API vào launcher. Token nằm trong ứng dụng Windows có thể bị trích xuất và dùng để truy cập tài nguyên riêng tư.

Kênh phát hành cho người chơi phải là một nguồn công khai riêng, ví dụ GitHub Releases công khai hoặc máy chủ lưu trữ tệp có HTTPS. Có thể giữ repository mã nguồn ở chế độ Private.

## Manifest bộ modpack

Manifest cần có:

- `schemaVersion`: phiên bản cấu trúc manifest.
- `packVersion`: phiên bản bộ modpack.
- `minecraftVersion`: phải là `1.21.1`.
- `loader`: phải là `fabric`.
- `loaderVersion`: phải là `0.20.1`.
- `files`: danh sách tệp do launcher quản lý; mỗi tệp có đường dẫn tương đối, kích thước, SHA-256 và URL HTTPS.

Ví dụ một mục tệp:

```json
{
  "path": "mods/example-mod.jar",
  "size": 123456,
  "sha256": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
  "url": "https://downloads.example.invalid/cobblemon/mods/example-mod.jar"
}
```

Đây chỉ là ví dụ cấu trúc, không phải URL tải thật.

## Quy tắc bảo vệ dữ liệu

- Chỉ cập nhật tệp nằm trong danh sách manifest và các thư mục được cho phép.
- Tải vào thư mục tạm, xác minh kích thước và SHA-256 rồi mới áp dụng.
- Nếu áp dụng thất bại, khôi phục bản sao lưu của các tệp đã thay đổi.
- Không xóa tệp không do launcher quản lý.
- Không ghi đè `saves/`, `screenshots/`, `options.txt`, `servers.dat` hoặc dữ liệu tài khoản.
- Tệp mod cũ chỉ được xóa khi launcher chứng minh đó là tệp do phiên bản trước quản lý và nội dung vẫn khớp hash đã ghi nhận.

## Trạng thái hiện tại

Luồng đồng bộ ZIP cũ đã bị vô hiệu hóa vì có thể xóa hàng loạt `config/`, `mods/`, `kubejs/`, `shaders/` và `resourcepacks/`. Tự cập nhật launcher và tải modpack cũng đang tắt cho đến khi có nguồn phân phối công khai. Launcher sẽ không cho khởi chạy một profile chưa xác minh bộ modpack.
