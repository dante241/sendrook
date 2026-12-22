import type { Lang } from './ui';

/** One app screenshot on the home page: what it shows, for screen readers. */
export type Shot = 'main' | 'apidesign' | 'git' | 'assistant';

interface Showcase {
  shot: Exclude<Shot, 'main'>;
  title: string;
  body: string;
}

export interface HomeStrings {
  title: string;
  description: string;
  heroTitle: string;
  heroLead: string;
  ctaDownload: string;
  ctaQuickStart: string;
  featuresTitle: string;
  features: { title: string; body: string }[];
  showcase: Showcase[];
  privacyTitle: string;
  privacyLead: string;
  privacyPoints: string[];
  closingTitle: string;
  closingLead: string;
  alt: Record<Shot, string>;
}

export const home: Record<Lang, HomeStrings> = {
  en: {
    title: 'Sendrook: a local-first API client',
    description:
      'Sendrook is an open-source, local-first API client for macOS, Windows and Linux. Requests are YAML files in your git repository; the app and the CLI share one engine.',
    heroTitle: 'Your API requests, as files you own.',
    heroLead: 'Local-first API client for macOS, Windows and Linux. Every request is a plain YAML file next to your code.',
    ctaDownload: 'Download',
    ctaQuickStart: 'Quick start',
    featuresTitle: 'From the first request to CI',
    features: [
      { title: 'More than REST', body: 'GraphQL, gRPC, WebSocket, SSE, MQTT, Socket.IO, SOAP and MCP sit in the same sidebar.' },
      { title: 'Collections in YAML', body: 'Each request is a .req.yaml file. Read it in a diff, review it in a pull request.' },
      { title: 'git built in', body: 'Commit, pull and push from the app. Merge conflicts resolve field by field.' },
      { title: 'The same engine in a CLI', body: 'Run a collection in CI with sendrook run and keep JUnit or JSON reports.' },
      { title: 'Specs and mocks', body: 'Edit OpenAPI with problems shown as you type, then serve a mock server from the spec.' },
      { title: 'Environments', body: 'Switch between Development and Staging. Undefined variables are flagged before you send.' },
    ],
    showcase: [
      {
        shot: 'apidesign',
        title: 'Design the API, then mock it',
        body: 'Check an OpenAPI 3.1 spec while you edit it, and start a mock server with added latency and error rate.',
      },
      {
        shot: 'git',
        title: 'Review requests like code',
        body: 'A conflict in a .req.yaml shows yours and theirs per field. Pick one, mark it resolved, push.',
      },
      {
        shot: 'assistant',
        title: 'An assistant that shows what it sends',
        body: 'Bring your own key. Before anything leaves, you see the exact request with auth and secrets masked.',
      },
    ],
    privacyTitle: 'Private by default',
    privacyLead: 'No account, no sign-in, no telemetry.',
    privacyPoints: [
      'Collections, environments and history stay on your disk.',
      'The app goes online only when you send a request, pull or push with git, or ask the assistant.',
      'The assistant calls the provider you chose, with your own key.',
      'The app checks for updates, and you can turn that off.',
    ],
    closingTitle: 'Put your first request in git',
    closingLead: 'Free and open source, for macOS, Windows and Linux.',
    alt: {
      main: 'Sendrook main window: the collection sidebar, a POST request with a JSON body, and its 200 OK response.',
      apidesign: 'OpenAPI editor with a list of problems next to the spec and the traffic of a running mock server.',
      git: 'Merge conflict in a request file, resolved field by field with Mine and Theirs, above the recent commits.',
      assistant: 'Assistant panel proposing three response checks and showing the request it sent, with secrets masked.',
    },
  },
  vi: {
    title: 'Sendrook: ứng dụng gọi API local-first',
    description:
      'Sendrook là ứng dụng gọi API mã nguồn mở, local-first, cho macOS, Windows và Linux. Request là file YAML trong repo git của bạn; ứng dụng và CLI dùng chung một engine.',
    heroTitle: 'Request API là file của chính bạn.',
    heroLead: 'Ứng dụng gọi API local-first cho macOS, Windows và Linux. Mỗi request là một file YAML nằm cạnh mã nguồn.',
    ctaDownload: 'Tải về',
    ctaQuickStart: 'Bắt đầu nhanh',
    featuresTitle: 'Từ request đầu tiên đến CI',
    features: [
      { title: 'Không chỉ REST', body: 'GraphQL, gRPC, WebSocket, SSE, MQTT, Socket.IO, SOAP và MCP nằm chung một thanh bên.' },
      { title: 'Collection dạng YAML', body: 'Mỗi request là một file .req.yaml. Đọc được trong diff, review được trong pull request.' },
      { title: 'Có sẵn git', body: 'Commit, pull và push ngay trong ứng dụng. Xung đột merge được xử lý theo từng trường.' },
      { title: 'Cùng engine trong CLI', body: 'Chạy collection trong CI bằng sendrook run và lưu báo cáo JUnit hoặc JSON.' },
      { title: 'Spec và mock', body: 'Soạn OpenAPI, thấy lỗi ngay khi gõ, rồi chạy mock server từ chính spec đó.' },
      { title: 'Environment', body: 'Chuyển giữa Development và Staging. Biến chưa khai báo được báo trước khi gửi.' },
    ],
    showcase: [
      {
        shot: 'apidesign',
        title: 'Thiết kế API rồi mock ngay',
        body: 'Kiểm tra spec OpenAPI 3.1 trong lúc soạn và chạy mock server có thêm độ trễ, tỉ lệ lỗi.',
      },
      {
        shot: 'git',
        title: 'Review request như review code',
        body: 'Xung đột trong file .req.yaml hiện bản của bạn và bản kia theo từng trường. Chọn một bản, đánh dấu đã xử lý, rồi push.',
      },
      {
        shot: 'assistant',
        title: 'Trợ lý cho bạn thấy những gì nó gửi',
        body: 'Dùng key của chính bạn. Trước khi gửi, bạn thấy đúng request sẽ đi, auth và secret đã được che.',
      },
    ],
    privacyTitle: 'Riêng tư ngay từ đầu',
    privacyLead: 'Không cần tài khoản, không đăng nhập, không telemetry.',
    privacyPoints: [
      'Collection, environment và lịch sử nằm trên ổ đĩa của bạn.',
      'Ứng dụng chỉ ra mạng khi bạn gửi request, pull hoặc push với git, hoặc nhờ trợ lý.',
      'Trợ lý gọi nhà cung cấp bạn chọn, bằng key của chính bạn.',
      'Ứng dụng kiểm tra bản mới, và bạn có thể tắt việc này.',
    ],
    closingTitle: 'Đưa request đầu tiên vào git',
    closingLead: 'Miễn phí, mã nguồn mở, cho macOS, Windows và Linux.',
    alt: {
      main: 'Cửa sổ chính của Sendrook: thanh bên collection, một request POST có body JSON và response 200 OK.',
      apidesign: 'Trình soạn OpenAPI với danh sách lỗi cạnh spec và lưu lượng của một mock server đang chạy.',
      git: 'Xung đột merge trong một file request, xử lý theo từng trường bằng Mine và Theirs, phía trên các commit gần đây.',
      assistant: 'Bảng trợ lý đề xuất ba phép kiểm response và hiện request nó đã gửi, secret đã được che.',
    },
  },
};
