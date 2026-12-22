import type { Lang } from './ui';

/** Text with inline code: plain strings and `{ code }` runs, rendered in order. */
export type Rich = readonly (string | { code: string })[];

/** One installer: the button label and its file name on the latest release. */
export interface Asset {
  label: string;
  file: string;
}

export interface Platform {
  name: string;
  assets: readonly Asset[];
  detail: string;
  requires: Rich;
}

export interface Note {
  title: string;
  body: Rich;
}

export interface DownloadStrings {
  title: string;
  description: string;
  heading: string;
  lead: string;
  cta: string;
  ctaNote: string;
  appHeading: string;
  appIntro: string;
  platforms: readonly Platform[];
  updates: string;
  cliHeading: string;
  cliIntro: Rich;
  brewLabel: string;
  brewNote: string;
  cargoLabel: string;
  cargoNote: string;
  archiveLabel: string;
  archiveBefore: Rich;
  archiveLink: string;
  archiveAfter: Rich;
  unsignedHeading: string;
  unsignedIntro: string;
  notes: readonly Note[];
  nextBefore: string;
  nextLink: string;
  nextAfter: string;
}

export const LATEST_RELEASE = 'https://github.com/dante241/sendrook/releases/latest';
// Release assets carry no version (releaseAssetNamePattern in release.yml), so these always fetch the newest one.
export const assetUrl = (file: string) => `${LATEST_RELEASE}/download/${file}`;
const MAC_ARM = 'Sendrook_aarch64.dmg';
const MAC_INTEL = 'Sendrook_x64.dmg';
const WINDOWS = 'Sendrook_x64.msi';
const APPIMAGE = 'Sendrook_amd64.AppImage';
const DEB = 'Sendrook_amd64.deb';
export const BREW = 'brew install dante241/tap/sendrook';
export const CARGO = 'cargo install --git https://github.com/dante241/sendrook sendrook-cli --locked';
const ARCHIVE = 'sendrook-<version>-<target>.tar.gz';

export const download: Record<Lang, DownloadStrings> = {
  en: {
    title: 'Download Sendrook',
    description:
      'Download the Sendrook desktop app for macOS, Windows and Linux, or install the sendrook CLI with Homebrew or cargo.',
    heading: 'Download Sendrook',
    lead: 'The desktop app for macOS, Windows and Linux, and the sendrook command line tool. Free and open source.',
    cta: 'All files on GitHub',
    ctaNote: 'Need another file? The release page always shows the newest version, with every installer, the CLI archives and their checksums.',
    appHeading: 'Desktop app',
    appIntro: 'Each button downloads the newest installer for that system.',
    platforms: [
      {
        name: 'macOS',
        assets: [
          { label: 'Apple silicon (.dmg)', file: MAC_ARM },
          { label: 'Intel (.dmg)', file: MAC_INTEL },
        ],
        detail: 'Apple silicon for Macs with an M chip, Intel for older Macs.',
        requires: ['macOS 11 or later.'],
      },
      {
        name: 'Windows',
        assets: [{ label: 'Installer (.msi)', file: WINDOWS }],
        detail: 'A standard Windows installer.',
        requires: ['Windows 10 or later.'],
      },
      {
        name: 'Linux',
        assets: [
          { label: 'AppImage', file: APPIMAGE },
          { label: 'Debian, Ubuntu (.deb)', file: DEB },
        ],
        detail: 'The .AppImage runs on any distribution; the .deb installs on Debian and Ubuntu.',
        requires: ['Needs ', { code: 'webkit2gtk-4.1' }, '.'],
      },
    ],
    updates:
      'The app checks for a new version once a day and installs it only when you ask. You can turn the check off in Settings › Privacy.',
    cliHeading: 'Command line',
    cliIntro: ['The ', { code: 'sendrook' }, ' CLI runs the same collections as the app, in a terminal or in CI.'],
    brewLabel: 'Homebrew',
    brewNote: 'macOS and Linux x86_64.',
    cargoLabel: 'From source',
    cargoNote: 'Needs Rust 1.98 or later.',
    archiveLabel: 'Archive',
    archiveBefore: ['Download ', { code: ARCHIVE }, ' (', { code: '.zip' }, ' on Windows) from '],
    archiveLink: 'the latest release',
    archiveAfter: [', check it against its ', { code: '.sha256' }, ' file, and put ', { code: 'sendrook' }, ' on your ', { code: 'PATH' }, '.'],
    unsignedHeading: 'Opening the app the first time',
    unsignedIntro: 'Release builds are not signed with a developer certificate yet, so each system warns once.',
    notes: [
      {
        title: 'macOS Gatekeeper',
        body: [
          'Gatekeeper blocks the first open. Go to System Settings › Privacy & Security, choose Open Anyway for Sendrook, then open it again.',
        ],
      },
      {
        title: 'Windows SmartScreen',
        body: ['SmartScreen may warn about the installer. Choose More info, then Run anyway.'],
      },
    ],
    nextBefore: 'Installed? Send your first request with the ',
    nextLink: 'quick start',
    nextAfter: '.',
  },
  vi: {
    title: 'Tải Sendrook',
    description:
      'Tải ứng dụng Sendrook cho macOS, Windows và Linux, hoặc cài công cụ dòng lệnh sendrook bằng Homebrew hay cargo.',
    heading: 'Tải Sendrook',
    lead: 'Ứng dụng cho macOS, Windows và Linux, cùng công cụ dòng lệnh sendrook. Miễn phí và mã nguồn mở.',
    cta: 'Mọi tệp trên GitHub',
    ctaNote: 'Cần tệp khác? Trang phát hành luôn trỏ tới phiên bản mới nhất, có đủ bộ cài, tệp nén CLI và checksum.',
    appHeading: 'Ứng dụng',
    appIntro: 'Mỗi nút tải thẳng bộ cài mới nhất cho hệ điều hành đó.',
    platforms: [
      {
        name: 'macOS',
        assets: [
          { label: 'Apple silicon (.dmg)', file: MAC_ARM },
          { label: 'Intel (.dmg)', file: MAC_INTEL },
        ],
        detail: 'Apple silicon cho máy Mac chip M, Intel cho máy Mac đời cũ hơn.',
        requires: ['macOS 11 trở lên.'],
      },
      {
        name: 'Windows',
        assets: [{ label: 'Bộ cài (.msi)', file: WINDOWS }],
        detail: 'Bộ cài Windows thông thường.',
        requires: ['Windows 10 trở lên.'],
      },
      {
        name: 'Linux',
        assets: [
          { label: 'AppImage', file: APPIMAGE },
          { label: 'Debian, Ubuntu (.deb)', file: DEB },
        ],
        detail: 'Tệp .AppImage chạy trên mọi bản phân phối; gói .deb cài trên Debian và Ubuntu.',
        requires: ['Cần ', { code: 'webkit2gtk-4.1' }, '.'],
      },
    ],
    updates:
      'Ứng dụng kiểm tra bản mới mỗi ngày một lần và chỉ cài khi bạn đồng ý. Bạn có thể tắt việc kiểm tra trong Cài đặt › Quyền riêng tư.',
    cliHeading: 'Dòng lệnh',
    cliIntro: ['CLI ', { code: 'sendrook' }, ' chạy đúng những collection bạn dùng trong ứng dụng, ngay trong terminal hoặc CI.'],
    brewLabel: 'Homebrew',
    brewNote: 'macOS và Linux x86_64.',
    cargoLabel: 'Từ mã nguồn',
    cargoNote: 'Cần Rust 1.98 trở lên.',
    archiveLabel: 'Tệp nén',
    archiveBefore: ['Tải ', { code: ARCHIVE }, ' (', { code: '.zip' }, ' trên Windows) từ '],
    archiveLink: 'bản phát hành mới nhất',
    archiveAfter: [', đối chiếu với tệp ', { code: '.sha256' }, ' đi kèm, rồi đặt ', { code: 'sendrook' }, ' vào ', { code: 'PATH' }, '.'],
    unsignedHeading: 'Mở ứng dụng lần đầu',
    unsignedIntro: 'Các bản phát hành chưa được ký bằng chứng chỉ nhà phát triển, nên mỗi hệ điều hành sẽ cảnh báo một lần.',
    notes: [
      {
        title: 'Gatekeeper trên macOS',
        body: [
          'Gatekeeper chặn lần mở đầu tiên. Vào Cài đặt hệ thống › Quyền riêng tư & Bảo mật, chọn Vẫn mở cho Sendrook, rồi mở lại ứng dụng.',
        ],
      },
      {
        title: 'SmartScreen trên Windows',
        body: ['SmartScreen có thể cảnh báo bộ cài. Chọn Thông tin thêm, rồi Vẫn chạy.'],
      },
    ],
    nextBefore: 'Cài xong rồi? Gửi request đầu tiên theo ',
    nextLink: 'hướng dẫn bắt đầu nhanh',
    nextAfter: '.',
  },
};
