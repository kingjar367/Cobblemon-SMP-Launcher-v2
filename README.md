# Cobblemon SMP Launcher

Launcher Windows do đội ngũ Cobblemon SMP phát triển riêng cho người chơi máy chủ.

> **Ngôn ngữ mặc định:** Tiếng Việt
> **IP chính:** `play.mineclubvn.com`
> **Minecraft:** `1.21.1`
> **Mod loader:** Fabric `0.20.1`
> **Java:** 21
> **Nền tảng mục tiêu:** Windows 10/11, 64-bit

## Mục tiêu

- Cài đặt và cập nhật bộ modpack Cobblemon SMP tự động.
- Kiểm tra tệp, phát hiện tệp thiếu hoặc sai mã SHA-256 và hỗ trợ sửa chữa an toàn.
- Tải Java 21 khi máy chưa có môi trường phù hợp.
- Khởi chạy Minecraft 1.21.1 với Fabric và kết nối máy chủ `play.mineclubvn.com`.
- Giữ nguyên thế giới lưu, ảnh chụp màn hình, thiết lập cá nhân và dữ liệu không do launcher quản lý.
- Hiển thị tiến trình, nhật ký, trạng thái máy chủ và thông báo bằng tiếng Việt.

## Trạng thái phát triển

Repository này là dự án launcher độc lập của Cobblemon SMP.

Các luồng cài đặt/cập nhật modpack chỉ được bật khi có manifest phiên bản và mã SHA-256 cho từng tệp. Không dùng cơ chế giải nén đè toàn bộ thư mục hoặc xóa hàng loạt `config`, `mods`, `saves`, `options.txt` để sửa lỗi.

## Chạy từ mã nguồn

Yêu cầu Node.js LTS và Git.

```powershell
npm ci
npm run electron:dev
```

Kiểm tra mã nguồn:

```powershell
npm run lint
npm run build
```

Đóng gói Windows:

```powershell
npm run electron:build
```

## Cấu trúc phân phối modpack

Launcher kiểm tra GitHub Releases khi mở trang chính. Khi có bản mới, launcher xóa toàn bộ Minecraft instance cũ trước, tải một ZIP chứa toàn bộ instance, xác minh kích thước và SHA-256, rồi giải nén mọi tệp vào thư mục staging để cài đặt. Không còn import CurseForge manifest, `overrides`, tải dependency riêng, lọc thư mục cho phép, đồng bộ delta hay bảo toàn tệp cũ. `options.txt`, `servers.dat`, cấu hình Iris, resource pack, shader pack và các thư mục khác được chép nguyên trạng từ ZIP.

Release ZIP đầy đủ phải có tên `CobblemonSMP-Full-X.Y.Z.zip` và được đính kèm trong GitHub Release đã publish. Dùng `scripts/package-full-instance.ps1` để đóng gói nội dung của `C:\Users\admin\AppData\Roaming\.CobblemonSMPLauncher\instances\cobblemon-smp`, sau đó dùng `scripts/publish-modpack-release.ps1` để tải lên GitHub. Script đóng gói bỏ cache nội bộ và marker của launcher, kiểm tra `mods/*.jar`, `options.txt`, `servers.dat`, đọc lại mọi entry để xác minh CRC và từ chối các tệp có khả năng chứa thông tin đăng nhập.

Không đưa token, khóa API, dữ liệu tài khoản hoặc tệp `_IAS_ACCOUNTS_DO_NOT_SEND_TO_ANYONE` vào ZIP công khai. GitHub Release asset có giới hạn 2 GiB; script đóng gói sẽ từ chối gói vượt giới hạn này.

## Bảng tin Discord

Bảng tin launcher lấy snapshot do GitHub Actions đồng bộ từ bốn kênh Discord được chỉ định. Thiết lập bot, quyền đọc kênh và repository secret `DISCORD_BOT_TOKEN` theo [hướng dẫn cấu hình bảng tin](docs/DISCORD_NEWS_SETUP.md). Bot token chỉ được lưu trong GitHub Actions Secrets, không được nhúng vào launcher.

## Ghi công và giấy phép

Launcher kế thừa một phần mã nguồn từ dự án của FoxStudio. Giữ nguyên thông báo bản quyền và giấy phép MIT đi kèm trong `LICENSE`. Các thành phần Cobblemon SMP bổ sung thuộc phạm vi đóng góp riêng của dự án này. Minecraft là thương hiệu của Mojang Studios/Microsoft; Cobblemon SMP Launcher không phải sản phẩm chính thức của Mojang hoặc Microsoft.
