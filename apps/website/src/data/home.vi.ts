import type { HomeContent } from './home.types';

export const homeVi: HomeContent = {
  locale: 'vi',
  downloadCta: 'Tải cho Windows',
  seo: {
    title: 'Sky Auto Player — Trình phát sheet nhạc Sky trên Windows 11',
    description:
      'Trình phát sheet nhạc miễn phí, mã nguồn mở cho Sky trên Windows 11. Dùng sheet của bạn hoặc chọn bài từ thư viện tích hợp.',
  },
  hero: {
    eyebrow: 'Miễn phí và mã nguồn mở',
    titleStart: 'Âm nhạc của bạn',
    titleEnd: 'trong Sky',
    description:
      'Tự động chơi nhạc trong Sky: Children of the Light từ bài có sẵn hoặc sheet nhạc của bạn.',
    secondaryCta: 'Bắt đầu',
    meta: 'Windows 11 64-bit · GitHub Releases',
    riskNote:
      'Dự án không chính thức. Tự động phát nhạc có thể xung đột với Điều khoản Dịch vụ của Sky.',
  },
  product: {
    title: 'Khám phá trình phát',
    fullSizeLabel: 'Xem ảnh đầy đủ',
    captureNote:
      'Dữ liệu mẫu · Mô phỏng trong trình duyệt, không phải ảnh chụp ứng dụng',
    features: [
      {
        title: 'Dùng bản nhạc của riêng bạn',
        description:
          'Nhập tệp hoặc thư mục chứa sheet nhạc tương thích vào danh sách phát. Các tệp gốc vẫn ở nguyên vị trí.',
      },
      {
        title: 'Kiểm tra trước khi phát',
        description:
          'Kiểm tra khả năng tương thích của sheet, chọn bè nhạc hoặc cao độ khi được hỗ trợ và xem những phần có thể bị mất khi chuyển đổi.',
      },
    ],
    shot: {
      alt: 'Ảnh xem trước bằng browser mock của cửa sổ Workbench desktop với Library Navigator, Track Browser và Inspector đang mở cùng lúc, hiển thị bài hát mẫu Blue Bird đã chọn và chi tiết sheet.',
      caption: 'Duyệt bài hát và kiểm tra chi tiết sheet trong cùng một cửa sổ.',
      src: '/assets/images/desktop-workbench-expanded-browser-preview-1366x768.webp',
      width: 1366,
      height: 768,
    },
  },
  playback: {
    kicker: 'Điều khiển phát nhạc',
    demoTitle: 'Minh họa phát nhạc',
    title: 'Chủ động với nhịp điệu',
    description:
      'Phát nốt đơn, hợp âm và nốt ngân theo sheet nhạc. Tùy chỉnh tốc độ và thời gian giữ phím.',
    dryRunTitle: 'Chạy thử trước khi chơi',
    dryRunNote: 'Trong ứng dụng desktop, Test playback (no input) chạy thử mà không gửi phím.',
    eventTypes: { chord: 'Hợp âm', note: 'Nốt đơn', hold: 'Nốt ngân' },
    controlsLabel: 'Điều khiển minh họa phát nhạc',
    play: 'Chạy minh họa',
    resume: 'Tiếp tục',
    pause: 'Tạm dừng',
    replay: 'Phát lại',
    previous: 'Sự kiện trước',
    next: 'Sự kiện tiếp theo',
    progressLabel: 'Tiến trình đoạn nhạc',
    keyboardLabel: 'Phím',
    initialStatus: 'Sẵn sàng. Đoạn nhạc gồm một hợp âm, một nốt đơn và một nốt ngân.',
    playingStatus: 'Đang phát',
    pausedStatus: 'Đã tạm dừng',
    completeStatus: 'Đã phát xong. Không có phím nào đang hoạt động.',
    manualOnly: 'Đang bật giảm chuyển động. Dùng nút Trước và Tiếp để chuyển từng phần.',
    demoNote: 'Minh họa 2,6 giây, không có âm thanh và không đo thời điểm gửi phím trong game.',
    timingLinkLabel: 'Cách tính thời gian phát',
    secondsAbbreviation: 'giây',
  },
  quickStart: {
    eyebrow: 'Bắt đầu sử dụng',
    title: 'Từ sheet đến bản nhạc',
    description: 'Cài đặt trình phát, chọn bản nhạc và bắt đầu chơi trong Sky.',
    items: [
      {
        title: 'Cài đặt ứng dụng',
        description: 'Cài đặt bản phát hành Windows ổn định từ trang GitHub Releases chính thức.',
      },
      {
        title: 'Chọn bản nhạc',
        description: 'Chọn bài từ thư viện có sẵn hoặc nhập sheet nhạc tương thích.',
      },
      {
        title: 'Phát nhạc trong Sky',
        description:
          'Mở nhạc cụ 15 phím tương thích trong Sky. Nhấn Play trong ứng dụng rồi chuyển lại cửa sổ Sky.',
      },
    ],
    setupGuideLabel: 'Đọc hướng dẫn cài đặt',
    setupGuideHref: '/vi/guides/windows-setup/',
    formatsLabel: 'Định dạng sheet hỗ trợ',
    formats: ['.json', '.skysheet', '.txt'],
    formatsNote: 'Tệp TXT phải chứa dữ liệu JSON tương thích.',
    formatsLinkLabel: 'Xem hướng dẫn định dạng',
    formatsHref: '/vi/guides/sheet-formats/',
  },
  trust: {
    beforeDownloadTitle: 'Trước khi tải xuống',
    beforeDownloadDescription: 'Chọn đúng bộ cài và hiểu các giới hạn của việc phát nhạc tự động.',
    title: 'Sẵn sàng chơi nhạc?',
    platformSummary: 'Windows 11 64-bit · Miễn phí, mã nguồn mở',
    releaseLinkLabel: 'Tải cho Windows',
    releaseDestinationNote: 'Mở GitHub Releases',
    installationTitle: 'Chọn đúng bộ cài',
    installerGuidance: 'Chọn bộ cài Windows ổn định có tên kết thúc bằng',
    installerSuffix: '_x64-setup.exe',
    signatureNote: 'Tệp .exe.sig dành cho trình cập nhật, không cần khi cài thủ công.',
    installScope: 'Cài đặt cho tài khoản Windows hiện tại.',
    signingValue:
      'Bộ cài không có chữ ký Authenticode; Windows có thể hiển thị Unknown Publisher hoặc SmartScreen.',
    safetyNote: 'Ứng dụng gửi phím qua Windows SendInput.',
    safetyBoundary: 'Không đọc bộ nhớ hoặc sửa tệp game.',
    safetyRisk: 'Cách này không bảo đảm an toàn tài khoản.',
    safetyTitle: 'An toàn tài khoản',
    safetyLink: 'Đọc về rủi ro tài khoản',
    supportLabel: 'Bạn cần trợ giúp?',
    supportDescription: 'Tìm câu trả lời trước khi bắt đầu hoặc cách xử lý nếu phát nhạc gặp sự cố.',
    supportLinks: [
      {
        label: 'Câu hỏi thường gặp',
        description: 'Cài đặt, định dạng, tương thích và an toàn tài khoản.',
        href: '/vi/faq/',
      },
      {
        label: 'Khắc phục sự cố phát nhạc',
        description: 'Xử lý lỗi phát nhạc, thời gian phát và gửi phím.',
        href: '/vi/guides/troubleshooting/',
      },
    ],
  },
};
