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

## Kết quả kiểm tra gói client hiện có

- `Cobblemon SMP VinaMC (FULL FILE).zip` có 219 JAR trong `mods/`.
- `Cobblemon SMP VinaMC (IMPORT).zip` chứa thư mục `_IAS_ACCOUNTS_DO_NOT_SEND_TO_ANYONE`, `options.txt` và `servers.dat`. Tuyệt đối không phát hành các mục này.
- Bản IMPORT có một Fabric Loader JAR cũ `0.19.5`; launcher phải tự cài đúng Fabric Loader `0.20.1`, không chép thư mục `libraries/` từ gói cũ.
- JAR `ATM x MSD [v5.0].jar` không có trong danh sách CurseForge của manifest IMPORT. Metadata ghi `ALLTHEMONS LICENSE v3.2`. Người dùng xác nhận đã có văn bản cho phép vận hành máy chủ công khai; quyền phân phối riêng JAR trong launcher/CDN vẫn cần được xác minh riêng hoặc lấy dependency qua nền tảng được tác giả cho phép.
- Manifest IMPORT chỉ ghi `name=Cobblemon SMP VinaMC`, `version=7.0.0`, `author=KingJar`; không chứa CurseForge Project ID. Không tìm thấy bằng chứng đây là project đã xuất bản trên CurseForge. ID cũ `1354886` không trả về file phù hợp và đã bị loại bỏ để tránh tải nhầm modpack của bên khác.
- Chưa có Project ID CurseForge của chính modpack hoặc URL HTTPS công khai. Không dùng repository mã nguồn Private làm CDN và không bật tải modpack tự động cho đến khi có nguồn phân phối chính thức.

## Trạng thái hiện tại

Luồng đồng bộ ZIP cũ đã bị khóa ở backend vì có thể xóa hàng loạt `config/`, `mods/`, `kubejs/`, `shaders/` và `resourcepacks/`. Mặc định `dataSyncEnabled` cũng đã chuyển sang `false`; việc bật lại tùy chọn này không mở khóa endpoint cũ.

Bộ cài an toàn đã được viết để dùng manifest CurseForge sau khi modpack của Cobblemon SMP có Project ID riêng. Nó kiểm tra Minecraft 1.21.1 và Fabric 0.20.1, tải toàn bộ dependency bắt buộc vào staging, chỉ nhận các thư mục override được allowlist, ghi SHA-256 cho từng tệp launcher quản lý và áp dụng có rollback. Tệp `mods/` do người chơi tự thêm, `saves/`, `options.txt`, `servers.dat` và dữ liệu tài khoản không bị xóa hoặc ghi đè. Nếu một tệp launcher quản lý đã bị người chơi chỉnh sửa, quá trình cập nhật dừng và báo xung đột thay vì tự ghi đè.

Đã kiểm thử cục bộ với IMPORT: nhận đúng 193 dependency, 32 mod JAR trong overrides và 1.739 tệp override an toàn; dữ liệu `_IAS_ACCOUNTS_DO_NOT_SEND_TO_ANYONE`, `options.txt` và `servers.dat` không được trích xuất. Đã kiểm thử thao tác cài mới, cập nhật, giữ mod người chơi tự thêm và từ chối ghi đè tệp đã bị người chơi sửa. Chưa kiểm thử tải trực tiếp từ CurseForge hoặc khởi chạy Minecraft end-to-end. Tải tự động vẫn khóa cho đến khi cấu hình Project ID chính thức của modpack Cobblemon SMP.
