# Thiết lập bảng tin Discord

Launcher đọc snapshot JSON công khai tại `public/discord-news.json`. GitHub Actions lấy dữ liệu Discord mỗi 5 phút; launcher tự làm mới snapshot mỗi 60 giây. Bot token chỉ được sử dụng trong runner của GitHub Actions và không được đưa vào source, frontend hoặc bản cài launcher.

## Kênh được đồng bộ

| Phân mục | Channel ID |
| --- | --- |
| Thông báo | `1529468998482264115` |
| Cập nhật máy chủ | `1554114432701833246` |
| Cập nhật cửa hàng | `1530221890147192842` |
| Sự kiện | `1537046771442786355` |

## Cấu hình bắt buộc một lần

1. Tạo hoặc chọn Discord bot thuộc ứng dụng Discord của máy chủ và mời bot vào đúng guild.
2. Cấp cho bot quyền `View Channel` và `Read Message History` trên cả bốn kênh ở bảng trên. Không cần quyền gửi tin nhắn.
3. Trong Discord Developer Portal, bật `Message Content Intent` cho bot.
4. Mở repository `kingjar367/Cobblemon-SMP-Launcher-v2` → **Settings** → **Secrets and variables** → **Actions** → **New repository secret**.
5. Tạo secret tên chính xác `DISCORD_BOT_TOKEN`, dán bot token vào trường secret rồi lưu. Không commit token, không đặt token trong `.env` của launcher và không gửi token trong chat.
6. Mở tab **Actions** → **Sync Discord news** → **Run workflow** để chạy lần đầu. Nếu workflow báo 401, token sai/đã bị reset. Nếu báo 403, bot thiếu quyền đọc ít nhất một kênh.

Sau khi chạy thành công, workflow tạo/cập nhật `public/discord-news.json`. Các lần chạy lịch tiếp theo cập nhật snapshot tự động. Nếu không có tin mới, workflow không tạo commit dư thừa.

## Dữ liệu và bảo mật

- Script chỉ gọi endpoint messages của bốn channel ID cố định ở trên.
- Snapshot công khai chỉ chứa nội dung bài đăng, tên hiển thị, thời gian, embed cơ bản và URL attachment HTTPS; không chứa token.
- Launcher hiển thị nội dung như text, không diễn giải HTML/Markdown từ Discord thành mã thực thi.
- Workflow cần quyền repository `contents: write` để commit snapshot. Không cấp quyền ghi cho bot Discord.
- Tần suất đồng bộ nguồn: 5 phút; tần suất làm mới trong launcher: 60 giây.
