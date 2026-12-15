# Thanh Git ở cuối sidebar của cửa sổ chính, và chữ trạng thái của các hàng sidebar.

# Số commit trước / sau nhánh upstream (chỉ khi lớn hơn 0), rồi số file đã thay đổi.
git-bar-summary = { $ahead ->
        [0] {""}
       *[other] ↑{ $ahead } ·{" "}
    }{ $behind ->
        [0] {""}
       *[other] ↓{ $behind } ·{" "}
    }{ $count ->
        [0] không có thay đổi
       *[other] { $count } thay đổi
    }
git-bar-clean = Không có thay đổi
git-bar-commit = Tạo commit…
git-bar-no-repo = Không phải kho Git
git-bar-init = Khởi tạo
# Tiêu đề thẻ lỗi khi Khởi tạo thất bại.
git-bar-init-failed = Không khởi tạo được kho Git
git-bar-missing = Chưa cài Git

# Tên trạng thái của hàng, là title và tên truy cập của chữ trạng thái.
git-mark-new = Mới
git-mark-modified = Đã sửa
git-mark-conflicted = Xung đột

# Chữ trạng thái, giống nhau ở mọi ngôn ngữ.
git-letter-new = A
git-letter-modified = M
git-letter-conflicted = !
