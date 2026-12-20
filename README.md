# Cobblemon SMP Launcher

Launcher Windows do đội ngũ Cobblemon SMP phát triển riêng cho người chơi máy chủ.

> **Ngôn ngữ mặc định:** Tiếng Việt  
> **Máy chủ:** `vinamc.net`  
> **Minecraft:** `1.21.1`  
> **Mod loader:** Fabric `0.20.1`  
> **Java:** 21  
> **Nền tảng mục tiêu:** Windows 10/11, 64-bit

## Mục tiêu

- Cài đặt và cập nhật bộ modpack Cobblemon SMP tự động.
- Kiểm tra tệp, phát hiện tệp thiếu hoặc sai mã SHA-256 và hỗ trợ sửa chữa an toàn.
- Tải Java 21 khi máy chưa có môi trường phù hợp.
- Khởi chạy Minecraft 1.21.1 với Fabric và kết nối máy chủ `vinamc.net`.
- Giữ nguyên thế giới lưu, ảnh chụp màn hình, thiết lập cá nhân và dữ liệu không do launcher quản lý.
- Hiển thị tiến trình, nhật ký, trạng thái máy chủ và thông báo bằng tiếng Việt.

## Trạng thái phát triển

Repository này là dự án launcher độc lập của Cobblemon SMP. `vinamc.net` chỉ là địa chỉ kết nối máy chủ, không phải tên sản phẩm hay đơn vị phát hành launcher.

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

Launcher sẽ nhận một manifest có phiên bản, danh sách đường dẫn được quản lý, kích thước, URL tải và SHA-256 của từng tệp. Tệp tải về được kiểm tra trong thư mục tạm trước khi áp dụng. Các tệp cá nhân và thư mục không nằm trong danh sách quản lý không bị sửa hoặc xóa.

Phiên bản modpack được công bố qua [GitHub Releases](https://github.com/kingjar367/Cobblemon-SMP-Launcher/releases). Mỗi release ổn định cần có một ZIP mang tên `Cobblemon-SMP-VinaMC-X.Y.Z.zip`; launcher lấy release mới nhất đã publish và xác minh SHA-256 do GitHub cung cấp trước khi cài đặt. Các dependency được khai báo trong `manifest.json` vẫn được tải từ CurseForge.

Không đưa dữ liệu tài khoản, token, khóa API, `.env`, `node_modules`, `saves`, `servers.dat`, `options.txt` cá nhân hoặc thư mục cache vào gói phát hành.

## Bảng tin Discord

Bảng tin launcher lấy snapshot do GitHub Actions đồng bộ từ bốn kênh Discord được chỉ định. Thiết lập bot, quyền đọc kênh và repository secret `DISCORD_BOT_TOKEN` theo [hướng dẫn cấu hình bảng tin](docs/DISCORD_NEWS_SETUP.md). Bot token chỉ được lưu trong GitHub Actions Secrets, không được nhúng vào launcher.

## Ghi công và giấy phép

Launcher kế thừa một phần mã nguồn từ dự án của FoxStudio. Giữ nguyên thông báo bản quyền và giấy phép MIT đi kèm trong `LICENSE`. Các thành phần Cobblemon SMP bổ sung thuộc phạm vi đóng góp riêng của dự án này. Minecraft là thương hiệu của Mojang Studios/Microsoft; Cobblemon SMP Launcher không phải sản phẩm chính thức của Mojang hoặc Microsoft.
