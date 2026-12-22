# Plan review 1 — lens: hợp đồng + mệnh đề (M14-website)

Verdict: NEEDS-FIX (3 fixes, 2 nits). Luật trích: AR-20/21/24/72/112/123/126 đã so với ARCHITECTURE.md dòng 186/187/190/259/306/318/321, khớp nguyên văn. `[manual]` chỉ có AC-03.h (nhìn), AC-05.h (cần release thật), AC-15.a–d (domain/DNS/Pages): đúng phạm vi. THEN/ví dụ/biên của AC-01..AC-15 đều có mệnh đề.

## Cần sửa

1. **Mệnh đề biên AC-02.e không bắt được bản fallback** (M14-CONTEXT dòng 64, giả định ở dòng 276). Starlight đặt thông báo fallback (`FallbackContentNotice`, chuỗi i18n vi "Nội dung này … chưa có … ngôn ngữ của bạn") BÊN TRONG `<main>`. Trang vi fallback vì vậy có text main khác bản en và có dấu tiếng Việt, nên vượt qua cả hai điều kiện của AC-02.e. Sửa: thêm vào AC-02.e (và vào kind `parity` hoặc `locale-links` của T7) điều kiện "`<h1>`/`<title>` của trang vi khác bản en" hoặc "main của trang vi không chứa thông báo fallback của Starlight". Fixture T7 dùng đúng trang en + thông báo đó.
2. **Hợp đồng T7/T8 thiếu ngữ nghĩa field mà test assert** (M14-01-PLAN dòng 24, 26; CONTEXT dòng 211, 213). `Finding.file` không nói là đường dẫn tương đối với dist (`vi/download/index.html`), URL (`/vi/download/`) hay đường dẫn tuyệt đối. Test T8 assert "1 finding `hscroll` đúng file + rộng" nhưng `Finding = {kind,file,message}` không có field cho độ rộng/theme, nên test đỏ trước phải đoán định dạng `message`. Sửa: chốt `file` = đường dẫn tương đối với dist, `/` làm dấu phân cách; với layout, thêm `width: number`, `theme: 'light'|'dark'` vào finding của layout (hoặc chốt định dạng `message`, ví dụ `375 light: scrollWidth 412 > 375`).
3. **Quy tắc miễn trừ "nút chuyển ngôn ngữ" của `locale-links` chưa thành tên cụ thể** (AC-02.f dòng 65; T7 dòng 24). Test fixture cần biết check-dist nhận ra nút đó bằng cách nào. Sửa: chốt "`<a>` có thuộc tính `hreflang` = nút chuyển ngôn ngữ (Base); `<option value>` của Starlight không phải `<a href>` nên nằm ngoài quy tắc".

## Nên sửa

4. **AC-06.b/.c: tách text chưa rõ trên Expressive Code** (dòng 96–97). Starlight 0.43 dựng code block bằng Expressive Code: mỗi dòng là một `<div class="ec-line">` và không có `\n` giữa các dòng. Vì thế "mọi dòng trong `<pre>`" sau khi bỏ thẻ dính liền nhau (`sendrook initsendrook send`), làm test đỏ giả. Với AC-06.b, vị trí của *link* trong text không xác định được. Sửa: định nghĩa dòng = mỗi `.ec-line` (hoặc thay mỗi thẻ đóng block bằng `\n` trước khi bỏ thẻ), có giải mã entity. Vị trí của link = chỉ số trong chuỗi HTML của main.
5. **AC-14.d/.e "`if` loại `pull_request`" chưa có biểu thức chốt** (dòng 150–151; T9 dòng 28). Sửa: chốt nguyên văn `if: github.event_name != 'pull_request'` trong Hợp đồng chung › Workflow để `test_workflows.py`/`test_ci.py` assert được.

Các tên còn lại test cần đã có trong hợp đồng: đường dẫn script/test, `--self-test`/`--only`/`--src`/`--dist`/`--out`, `report.json {combos,findings}`, `id="sendrook-<c>"`, `id="features"`, export `cliCommands`/`missingCommands`/`checkDist`/`run`, `SITE_DIST`, `doc.get('on', doc.get(True))`, tên ảnh (`main-light.png`, `main-dark-dark.png` có trong M12A evidence).
