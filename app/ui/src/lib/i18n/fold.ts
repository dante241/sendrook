/** Accent- and case-insensitive search key: `Đăng nhập` → `dang nhap`. */
export function fold(s: string): string {
  return s.normalize('NFD').replace(/\p{M}/gu, '').replace(/[đĐ]/g, 'd').toLowerCase();
}
