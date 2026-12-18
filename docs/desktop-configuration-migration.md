# Đặc tả chuẩn hóa cấu hình desktop

Ngày rà soát 2026-12-18 · Baseline `0ce101a07e19e8c09b34e58682d44f7040e98d06` · Đặc tả triển khai

Phạm vi gồm frontend desktop, native shell Rust/Tauri trên Windows x64, build, format, lint, test và các cổng CI tương ứng. Rà soát bắt đầu trên working tree có thay đổi ở `cbc79d79`. Các kiểm tra baseline được xác minh lại trên `0ce101a0` sau khi những thay đổi đó được commit. Đặc tả này ghi quyết định cho đợt chuyển đổi. Khi triển khai, cập nhật các tài liệu hiện hành tương ứng cùng code và test. [Chỉ mục tài liệu](INDEX.md) · [Desktop tooling](desktop-tooling.md) · [Biên kiểu dữ liệu](desktop-type-boundary.md) · [Rust toolchain](rust-toolchain-policy.md) · [CI topology](ci-validation-topology.md) · [Tauri packaging](v4-tauri-packaging.md)

## Cấu hình đích

Mỗi giá trị hoặc quy tắc có một nguồn sở hữu. File của công cụ tiêu thụ thể hiện cách dùng nguồn đó. Giữ các lớp kiểm tra có mục tiêu khác nhau, ví dụ kiểm tra kiểu, test hành vi trong trình duyệt và xác minh gói Windows.

| Trách nhiệm | Nguồn cấu hình chuẩn | Bên sử dụng |
| --- | --- | --- |
| Compiler, target Rust và Bun | `rust-toolchain.toml`, `.bun-version` | Rustup, setup CI, các bước xác minh pin |
| Dependency và resolution | `Cargo.toml` và `Cargo.lock` ở root, `apps/desktop/package.json` và `bun.lock` của desktop | Cargo `--locked`, Bun `--frozen-lockfile` |
| Endpoint dev desktop | `build.devUrl` trong `tauri.conf.json` | Tauri dùng URL, Vite đọc host và port khi chạy dev |
| Frontend build | `vite.config.ts`, các script desktop và đầu ra mặc định `dist` của Vite | Tauri đọc `frontendDist`, browser smoke phục vụ `dist` |
| Alias `@/*` và chính sách kiểm tra kiểu | `apps/desktop/tsconfig.json` | TypeScript, Vite và Vitest cùng dùng `paths` |
| Format và lint tổng quát | `apps/desktop/biome.json` | `format`, `format:check`, `lint:biome` |
| React Hooks và React Compiler | Preset chính thức của `eslint-plugin-react-hooks` | ESLint chặn lỗi trong `lint:safety`, được gọi bởi `lint` |
| Ranh giới import Tauri | Rule theo phạm vi trong `biome.json` sau khi đối chiếu với ESLint | `lint:biome`, test hợp đồng import |
| Unit và component test | `vitest.config.ts`, `src/test/setup.ts` | `test`, `test:watch`, `check` |
| Browser test và trace | `playwright.config.ts`, các runner desktop và môi trường do CI cấp | E2E dev, bundle smoke, ảnh thủ công |
| Cấu hình artifact native | Profile `dist` trong Cargo, feature trong manifest shell, bundle trong `tauri.conf.json` | `tauri:build`, CI package, release controller |
| Chọn và tổng hợp lane CI | `cargo xtask ci classify` và `.github/workflows/ci.yml` | CI required status, provenance và diagnostics |

Baseline thư viện đã đối chiếu gồm Vite `8.4.4`, `@vitejs/plugin-react` `6.3.1`, React `19.3.1`, Tailwind `4.3.5`, TypeScript `7.1.2`, Vitest `5.1.2`, Playwright `1.66.1`, Biome `2.6.11`, ESLint `10.17.0`, Tauri CLI/Rust `2.13.1`, Tauri JS API `2.13.0`, Rust `1.100.1` và Bun `1.4.5`. Nâng phiên bản, đổi lockfile do nâng phiên bản, website Astro, nghiệp vụ desktop và release authority nằm ngoài đợt chuẩn hóa. [Manifests desktop](../apps/desktop/package.json) · [Manifest native shell](../apps/desktop/src-tauri/Cargo.toml) · [Pin Rust](../rust-toolchain.toml) · [Pin Bun](../.bun-version)

## 1. Hợp nhất Vite và Tauri

1. Trong `package.json`, đặt `dev` là `vite`. Trong `tauri.conf.json`, đặt `beforeDevCommand` là `bun run dev`. Giữ `build.devUrl` là `http://127.0.0.1:1420`. `vite.config.ts` import cấu hình JSON tĩnh và lấy `hostname` cùng `port` từ `new URL(tauriConfig.build.devUrl)`. `strictPort: true` giữ lỗi xung đột cổng rõ ràng, `clearScreen: false` giữ log Rust. Các overlay Tauri hiện hành phục vụ build hoặc test giữ đúng phạm vi của chúng. Nếu về sau có dev overlay đổi endpoint, phải đánh giá lại cách hai công cụ cùng nhận URL. [Vite config](../apps/desktop/vite.config.ts) · [Tauri config](../apps/desktop/src-tauri/tauri.conf.json) · [Tauri và Vite](https://v2.tauri.app/start/frontend/vite/) · [Vite server options](https://vite.dev/config/server-options)
2. Giữ `beforeBuildCommand: "bun run build"`, `build` gọi typecheck rồi `build:web`, và `build:web` gọi `vite build`. Giữ `frontendDist: "../dist"` vì đây là đường dẫn Tauri dùng để lấy kết quả của Vite. Bundle preview vẫn xem `dist/index.html` là điều kiện tối thiểu cho chế độ reuse. Chế độ build mới chạy Vite đúng một lần trong tiến trình được runner quản lý. [Desktop scripts](../apps/desktop/package.json) · [Bundle runner](../apps/desktop/scripts/run-bundle-e2e.mjs) · [Vite build options](https://vite.dev/config/build-options.html)
3. Bật `resolve.tsconfigPaths: true` trong Vite và Vitest, rồi bỏ hai `resolve.alias` và các import/biến dùng riêng để tính đường dẫn `src`. `paths` trong TypeScript là nơi duy nhất chứa ánh xạ `@/*`. Giữ cấu hình Vitest riêng để giới hạn pipeline test. Kiểm tra import alias trong app và test, import động nếu đang dùng alias, Vite production build và danh sách test được khám phá. Với import ngoài TS/JS, kiểm tra phạm vi `include` theo tài liệu Vite trước khi đổi. [Vite shared options](https://vite.dev/config/shared-options#resolve-tsconfigpaths) · [Vitest configuration](https://vitest.dev/config/)
4. Giữ `tailwindcss()`, `react()` và `babel({ presets: [reactCompilerPreset()] })` theo cấu hình hiện hành. React đã bỏ tùy chọn inline `react({ babel: ... })` từ plugin React v6. Vite 8 đã chuyển sang Rolldown/Oxc. Cấu hình hiện tại đã tránh các tùy chọn legacy `build.rollupOptions` và `build.minify: 'esbuild'`. Giữ build target mặc định hiện hành của Vite trong đợt này. Mọi thay đổi browser target cần dựa trên chính sách WebView2 của Windows và bằng chứng chạy gói native. [React Compiler installation](https://react.dev/learn/react-compiler/installation) · [Tailwind với Vite](https://tailwindcss.com/docs/installation/using-vite) · [Vite 8 migration](https://vite.dev/guide/migration.html) · [Tauri WebView versions](https://v2.tauri.app/reference/webview-versions/)
5. Xóa `focus: true`, `resizable: true`, `maximizable: true` và `transparent: false` trong cấu hình cửa sổ chính. Schema đi kèm CLI `2.13.1` xác nhận cả bốn mặc định. Giữ `visible: false`, `decorations: false`, kích thước, màu nền, capability, CSP và danh sách watch native. Giữ `nsis.installMode: "currentUser"` như khai báo phạm vi cài đặt, dù trùng mặc định. `bundle.active` và `createUpdaterArtifacts` có mặc định `false` theo schema nên giá trị `true` hiện hành có tác dụng. [Tauri config](../apps/desktop/src-tauri/tauri.conf.json) · [Tauri config reference](https://v2.tauri.app/reference/config/)

Ví dụ phần endpoint trong `vite.config.ts` sau khi chuyển đổi:

```ts
import tauriConfig from './src-tauri/tauri.conf.json' with { type: 'json' };

const devUrl = new URL(tauriConfig.build.devUrl);

// Trong defineConfig
// server: { host: devUrl.hostname, port: Number(devUrl.port), strictPort: true },
// resolve: { tsconfigPaths: true },
```

## 2. Chuẩn hóa TypeScript

- Giữ `noEmit: true` trong `tsconfig.json` và đổi script `typecheck` thành `tsc`. `build:web` vẫn là bước emit của Vite. Giữ `target: "ES2024"`, `lib`, `moduleResolution: "Bundler"`, JSX runtime, `verbatimModuleSyntax`, `paths` và danh sách entry của app. `target` của TypeScript phục vụ ngữ nghĩa và kiểm tra kiểu. Browser target của Vite phục vụ mã đầu ra. [Cấu hình TypeScript](../apps/desktop/tsconfig.json) · [TSConfig Reference](https://www.typescriptlang.org/tsconfig/) · [Vite build target](https://vite.dev/config/build-options.html#build-target)
- Xóa `strict: true`, `noUncheckedSideEffectImports: true`, `forceConsistentCasingInFileNames: true` và `useDefineForClassFields: true`. Giữ `module: "ESNext"` vì TypeScript `7.1.2` báo `TS2823` tại JSON import attribute của cấu hình Vite khi bỏ khai báo này. Đối chiếu `tsc --showConfig` và hành vi trước/sau. Chỉ xem xét bỏ `resolveJsonModule` và `isolatedModules` khi đã xác nhận hiệu lực với cấu hình `Bundler`, `verbatimModuleSyntax` và JSON import mới. [Thay đổi mặc định TypeScript 6](https://www.typescriptlang.org/docs/handbook/release-notes/typescript-6-0.html) · [TSConfig Reference](https://www.typescriptlang.org/tsconfig/)
- Giữ `noUncheckedIndexedAccess`, `exactOptionalPropertyTypes`, `noImplicitOverride`, `noImplicitReturns`, kiểm tra biến/tham số không dùng và các kiểm tra chủ ý khác. Chỉ xem xét `skipLibCheck` riêng khi khai báo upstream tương thích. Duy trì kiểm tra bindings sinh bởi `ts-rs` và biên IPC hiện hành. [Biên kiểu dữ liệu desktop](desktop-type-boundary.md)
- Kiểm tra kiểu cho Playwright là đợt tiếp theo. Tạo `tsconfig.playwright.json` trong desktop, `extends` cấu hình app, giới hạn `include` vào Playwright config và các test/fixture đang được discovery. Dùng `tsc -p tsconfig.playwright.json` để kiểm tra kiểu. Chạy khám phá Playwright để xác định phạm vi dev, bundle và suite thủ công trước khi quyết định đưa suite thủ công vào cổng bắt buộc. Xử lý lỗi nullable, index và fixture bằng kiểm tra điều kiện thực hoặc kiểu đúng. Khi cấu hình test strict qua, gọi script typecheck test từ `check`. Baseline hiện có 67 dòng chẩn đoán khi thử mở rộng strict typecheck ra toàn bộ `tests/**/*.ts` và `tests/**/*.tsx`. Giữ phạm vi typecheck app hiện tại trong đợt bỏ default. [Playwright TypeScript](https://playwright.dev/docs/test-typescript) · [Hướng dẫn test desktop](../apps/desktop/tests/AGENTS.md)

## 3. Hợp nhất formatter và dọn phạm vi lint

### Format và khai báo mặc định

- Biome tiếp tục là formatter desktop duy nhất trong script và CI. Bỏ `apps/desktop/prettier.config.mjs` và `apps/desktop/.prettierignore` sau khi xác nhận các hướng dẫn hoặc setting editor sử dụng Biome cho desktop. Bỏ tham chiếu lịch sử đang được trình bày như cấu hình hiện hành trong `desktop-tooling.md`. Website vẫn dùng formatter của chính nó. [Desktop tooling](desktop-tooling.md) · [Biome migration guide](https://biomejs.dev/installation/migrate-from-other-tools/) · [Prettier configuration](https://prettier.io/docs/configuration.html)
- Xóa các mặc định Biome đã xác nhận trong config đang dùng, gồm `formatter.enabled`, `linter.enabled`, `linter.rules.preset: "recommended"`, `formatter.bracketSpacing: true` và `formatter.trailingNewline: true`. Trong JS formatter, bỏ `jsxQuoteStyle: "double"`, `semicolons: "always"`, `trailingCommas: "all"`, `arrowParentheses: "always"`, `quoteProperties: "asNeeded"`, `operatorLinebreak: "after"`, `attributePosition: "auto"` và `bracketSpacing: true`. Với `indentWidth: 2`, LF hoặc các mục CSS trùng chính sách chung, thử bỏ theo nhóm và đối chiếu kết quả formatter trên bản cài được ghim. Giữ khoảng trắng, độ rộng 100, nháy đơn cho JS/CSS, parser Tailwind và phạm vi file đã duyệt. Cú pháp cũ `linter.rules.recommended` đã bị deprecate. Repo đang dùng `preset` và có thể dùng mặc định của preset này. [Biome config](../apps/desktop/biome.json) · [Biome configuration reference](https://biomejs.dev/reference/configuration/)
- Giữ ngoại lệ lint hiện hành đến khi lý do của từng ngoại lệ được kiểm chứng lại. `files.ignoreUnknown: true` và `css.linter.enabled: false` là lựa chọn có tác dụng. `vcs.useIgnoreFile: false` giữ phạm vi theo danh sách Biome đang duyệt. Chỉ bỏ các khai báo này khi phạm vi file và diagnostics vẫn tương đương. Dùng `bun run format:check` trước và sau, xác minh không có thay đổi định dạng hàng loạt hoặc file sinh tự động bị format. [Desktop tooling](desktop-tooling.md) · [Biome file selection](https://biomejs.dev/reference/configuration/#files)

### Chọn công cụ sở hữu từng lint

- Giữ `eslint-plugin-react-hooks` preset chính thức và `--max-warnings 0`. Giữ Babel parser cùng các preset TS/JSX trong ESLint khi nó còn phân tích TSX. Vai trò Babel trong ESLint và React Compiler trong build là hai điểm tiêu thụ riêng. Bỏ global ignore `node_modules/**` trong ESLint vì flat config đã bỏ qua thư mục đó. [ESLint config](../apps/desktop/eslint.config.js) · [ESLint ignores](https://eslint.org/docs/latest/use/configure/ignore) · [React Hooks lint](https://react.dev/reference/eslint-plugin-react-hooks)
- Lấy cấu hình ESLint hiệu lực cho file JS script, TS config, TSX trong `src` và TS trong browser test bằng `eslint --print-config`. Đối chiếu từng rule của `@eslint/js` định bỏ với rule Biome còn bật hoặc kiểm tra TypeScript đang bao phủ đúng file. Ma trận review ghi rule, file áp dụng, mức lỗi/cảnh báo, điều kiện kích hoạt, cổng còn lại và bằng chứng. Giữ các rule ESLint có khác biệt hữu ích hoặc thiếu đối chứng. Chỉ bỏ preset khi các phần cần thiết đã có nơi sở hữu rõ ràng và toàn bộ tập file liên quan còn được kiểm tra. [Biome migration guide](https://biomejs.dev/installation/migrate-from-other-tools/) · [ESLint rules](https://eslint.org/docs/latest/use/configure/rules)
- Chuyển rule import Tauri về Biome sau khi đối chiếu cả hai bộ matcher hiện tại. Xác minh Tauri package root và subpath, cả import value và type thuộc phạm vi được repo chặn, kèm trường hợp hợp lệ trong `src/bridge` và `src/platform`. Dùng fixture độc lập với matcher, và xác minh `src/bridge/generated` vẫn bị loại khỏi phạm vi lint. Giữ ESLint rule đến khi Biome chặn đầy đủ những trường hợp đang được bảo vệ. Cập nhật các assertion và mô tả trong cùng thay đổi. [Tooling policy tests](../apps/desktop/scripts/tooling-policy.test.mjs) · [Biên kiểu dữ liệu desktop](desktop-type-boundary.md)
- Ưu tiên eslint-plugin-react-hooks sở hữu quy tắc Hooks đang chồng lấn. Chỉ tắt rule Biome tương ứng sau khi đối chiếu cùng phạm vi TS/TSX và diagnostics. Giữ các đối chứng Hooks gọi có điều kiện và cập nhật state khi render. Với một cơ chế bị bỏ, chuyển hoặc xóa assertion nhắm riêng cơ chế đó sau khi đã chứng minh cổng sống sót vẫn bắt hành vi sai. Giữ các test tooling có mục tiêu độc lập như provenance và vòng đời tiến trình. [Tooling policy tests](../apps/desktop/scripts/tooling-policy.test.mjs) · [Desktop tooling](desktop-tooling.md)

## 4. Test trình duyệt và CI

| Thiết lập | Quyết định triển khai |
| --- | --- |
| Vitest `environment`, `setupFiles`, `include` | Giữ `jsdom`, setup `@testing-library/jest-dom/vitest` và `scrollTo` polyfill, giữ glob dưới `src`. Vitest mặc định dùng môi trường Node và discovery rộng hơn. |
| Vitest `testTimeout: 15_000` | Giữ trong đợt đầu. Mặc định Node là 5 giây. Chỉ bỏ khi thử chạy suite đầy đủ với 5 giây trên Windows và lane CI, và xác định timeout ngoại lệ tại test cụ thể nếu có nhu cầu thực. |
| Playwright `outputDir` | Dùng `process.env.PLAYWRIGHT_OUTPUT_DIR` trực tiếp để Playwright áp dụng mặc định `test-results` khi thiếu biến môi trường. Giữ override của hai lane và hai thư mục artifact hiện tại. |
| Playwright discovery, browser và trace | Giữ `testDir` mặc định `./tests/e2e`, override cho bundle và thủ công, browser preset Desktop Chrome, `colorScheme: 'dark'` và `trace: 'retain-on-failure'`. Chính sách hiện tại thu trace của lần lỗi đầu mà không cần retry. |
| CLI Playwright | Dùng cùng entry `node_modules/@playwright/test/cli.js` cho version check, cài Chromium và test. So phiên bản với `devDependencies['@playwright/test']`. Giữ `playwright` là devDependency trực tiếp vì hai script profiling import `chromium` từ package đó. Hai pin cùng phiên bản để chia sẻ browser revision. |
| Runner browser | Giữ dev/preview loopback với cổng `0`, URL được truyền bằng `PLAYWRIGHT_BASE_URL` và cleanup do runner sở hữu. Không dùng endpoint Tauri cố định cho E2E. Workflow tiếp tục reuse đúng bundle được build qua `check` trong chính job đó. |

[Vitest configuration](https://vitest.dev/config/) · [Vitest timeout](https://vitest.dev/config/testtimeout) · [Playwright TestConfig](https://playwright.dev/docs/api/class-testconfig) · [Playwright CI](https://playwright.dev/docs/ci) · [Playwright best practices](https://playwright.dev/docs/best-practices) · [Playwright config](../apps/desktop/playwright.config.ts) · [Browser runners](../apps/desktop/scripts) · [Desktop CI](../.github/workflows/ci.yml)

Giữ `bun run check` là điểm chạy chung cho local desktop và `desktop_web`. Giữ `cargo xtask check desktop-native` cho cấu hình native, kiểm tra bindings, frozen install, kiểm chứng pin và lane package/updater theo hợp đồng hiện hành. Khi đổi đường dẫn CLI Playwright, cập nhật marker CLI trong `xtask/src/checks/ci_contracts.rs` cùng workflow. Giá trị được kiểm tra phải vẫn là CLI local đã ghim và đúng browser revision. Giữ tên job, selector, điều kiện upload diagnostics, kết quả required status và pin SHA của GitHub Actions. [CI contract source](../xtask/src/checks/ci_contracts.rs) · [CI topology](ci-validation-topology.md) · [GitHub Actions secure use](https://docs.github.com/en/actions/reference/security/secure-use)

## 5. Rust và build desktop native

- `rust-toolchain.toml` giữ pin compiler và target Windows MSVC. Giữ Rust Edition `2024`, `resolver = "3"` cho virtual workspace, MSRV workspace `1.99` và ngoại lệ `sky_windows_security` `1.100`. Giữ lints workspace, cấu hình rustfmt có chủ ý, alias xtask locked và môi trường xuất binding. [Cargo workspace](../Cargo.toml) · [Rust toolchain policy](rust-toolchain-policy.md) · [Cargo Workspaces](https://doc.rust-lang.org/cargo/reference/workspaces.html)
- Có thể xóa `lto = false`, `codegen-units = 16` và `panic = "unwind"` khỏi `[profile.release]` sau khi đối chiếu profile mặc định của Cargo. Giữ `opt-level = 2`, `strip = "symbols"` và `overflow-checks = true` trong `release`. Giữ `dist` kế thừa `release` với `opt-level = 3`, Thin LTO, một codegen unit, `debug = false` và `debug-assertions = false`. Kênh artifact vẫn truyền `--locked --profile dist`. [Cargo profiles hiện hành](../Cargo.toml) · [Cargo Profiles](https://doc.rust-lang.org/cargo/reference/profiles.html) · [Hợp đồng Tauri build](../xtask/src/checks/tauri_metadata.rs)
- Giữ `desktop-runtime` cho Wry, `packaged-assets` cho custom protocol và compression, cùng chế độ `tauri-test` và updater fixture hiện hành. `build.rs` tiếp tục sở hữu Windows manifest, allowlist lệnh IPC cho Tauri và metadata compiler/commit. Override frontend thành `null` chỉ dùng đúng lane test/lint đã có. Kiểm tra shell release lấy asset đã nhúng và vẫn khởi động khi Vite server không chạy trong lane package được phép. [Native shell features](../apps/desktop/src-tauri/Cargo.toml) · [Tauri build script](../apps/desktop/src-tauri/build.rs) · [Cargo Features](https://doc.rust-lang.org/cargo/reference/features.html)
- Giữ identifier, publisher, icon, resources, NSIS hook, Authenticode policy, updater public key và `createUpdaterArtifacts` theo luồng hiện hành. Release controller vẫn tạo override tắt updater artifact ở bước unsigned build, đi qua các cổng provenance, SBOM, kiểm tra chữ ký và qualification hiện hành. Việc chuẩn hóa cấu hình không tạo artifact release hoặc cấp quyền chạy installer/updater trên máy người dùng. [Tauri packaging](v4-tauri-packaging.md) · [Release authority](v4-release-authority.md) · [Release controller](../xtask/src/release_v4.rs)

## 6. Thứ tự triển khai và nghiệm thu

1. **Ghi baseline.** Ghi commit, trạng thái working tree và các pin. Thu danh sách test bằng tên suite/file, kết quả `tsc --showConfig`, format và lint hiện hành. Lưu output thử nghiệm ngoài file tracked hoặc trong artifacts theo hợp đồng CI. Nếu một cổng đã lỗi trước khi đổi, ghi lại chẩn đoán và tách nó khỏi lỗi do đợt thay đổi đưa vào.
2. **Dọn mặc định và gom cấu hình.** Thực hiện endpoint, alias, script typecheck, cấu hình cửa sổ, formatter, ignore, Playwright output/CLI và profile Cargo. So sánh config hiệu lực và danh sách discovery trước/sau. Với endpoint, xác minh cả `bun run dev` và luồng Tauri dev dùng đúng loopback/port, xung đột cổng trả lỗi và preview E2E vẫn độc lập. Với Tauri Windows, dùng lane package hiện có để chứng minh startup, asset, cấu hình cửa sổ và manifest. Đợt này không cần đổi phiên bản hoặc thêm runtime/config loader.
3. **Thu hẹp lint trùng.** Chuyển từng nhóm rule sau khi ma trận độ phủ và các fixture hiện hành được đối chiếu. Chạy `test:tooling` và hai linter. Chứng minh lỗi import, lỗi Hooks và lỗi React Compiler vẫn có cổng chặn. Dùng mutation tạm hoặc fixture lỗi cho regression có ngữ nghĩa khó thấy. Xóa dữ liệu và mã thử tạm sau đối chiếu. Cập nhật tài liệu sở hữu và giữ các kiểm tra có hành vi riêng.
4. **Mở rộng typecheck Playwright.** Xử lý diagnostics sẵn có theo một thay đổi riêng, giữ assertion và discovery. Thêm vào `check` sau khi cả typecheck và hai suite browser liên quan qua. Không làm phẳng chính sách strict chỉ để báo xanh.
5. **Nghiệm thu.** Sau frozen install, chạy các điểm vào desktop sau đây từ `apps/desktop`. Browser được cài bằng CLI local ghim cho môi trường thử nghiệm. Build/package và installer/updater qualification dùng các lane và quyền đang quy định trong tài liệu đóng gói.

```powershell
bun install --frozen-lockfile
bun run check
bun node_modules/@playwright/test/cli.js install chromium
bun run test:e2e
bun run test:e2e:bundle:existing
```

Từ root chạy `cargo xtask check all` cho các nhóm static, Rust và desktop. Dùng `cargo xtask check desktop-native` khi cần xác minh tập trung các cấu hình shell trong lúc triển khai, rồi đối chiếu kết quả với lần chạy tổng hợp. Bằng chứng merge gồm exact PR HEAD, selector và trạng thái từng hosted job bắt buộc, test discovery/skips, cùng package/provenance khi classifier yêu cầu. Giữ đường dẫn artifact riêng cho từng browser lane. [CI topology](ci-validation-topology.md) · [Tauri packaging](v4-tauri-packaging.md) · [Contribution evidence](../CONTRIBUTING.md)

Điều kiện chấp nhận là cùng cổng dev và nội dung artifact, cùng phạm vi test và các quy tắc đang được bảo vệ, mỗi giá trị hoặc quy tắc đã hợp nhất còn đúng một nơi sở hữu. Đợt sửa chỉ giữ các thay đổi cần cho migration. Nếu một thử nghiệm đổi discovery, resolution, định dạng hoặc phạm vi lint, phục hồi riêng thay đổi đó trước khi tiếp tục các mục độc lập. Đưa các quyết định đã thực thi vào tài liệu hiện hành tương ứng, sau đó lưu liên kết bất biến tới bản đặc tả trong `HISTORY.md` khi đóng đợt triển khai. [Chỉ mục tài liệu](INDEX.md) · [Lịch sử](HISTORY.md)

## Bằng chứng đã thu trong lượt rà soát

| Phép kiểm tra | Kết quả |
| --- | --- |
| `bun run typecheck`, `bun run lint`, `bun run format:check` | Qua trên `0ce101a0`. Biome lint báo 225 file, format báo 224 file. |
| `vitest list --filesOnly` | 53 file. Cấu hình tạm dùng `resolve.tsconfigPaths` khám phá đúng cùng danh sách. |
| Vite `createServer` và resolver, không gọi `listen()` | Cấu hình tạm đọc được Tauri JSON, thu `127.0.0.1:1420` với `strictPort: true` và resolve `@/app/App` tới module hiện hành. |
| Playwright CLI `test --list` | 187 test dev trong 21 file, một bundle smoke trong một file. Chỉ khám phá test. |
| TypeScript 7.1.2 với cấu hình app tạm | Typecheck qua khi bỏ bảy flag trên cấu hình cũ. Khi nghiệm thu cấu hình Vite mới, JSON import attribute yêu cầu giữ `module: "ESNext"`. |
| TypeScript 7.1.2 với cấu hình strict tạm cho `tests/**/*.ts` và `tests/**/*.tsx` | Exit `2`, 67 dòng chẩn đoán, có lỗi giá trị có thể `null` hoặc `undefined`. |
| Schema đi kèm Tauri CLI | Xác nhận bốn mặc định cửa sổ, mặc định `currentUser`, `bundle.active = false` và `createUpdaterArtifacts = false`. |

Các thử nghiệm cấu hình tạm được thực hiện trên working tree ban đầu. Kết quả discovery Vitest/Playwright và số dòng chẩn đoán strict của browser test được xác minh lại tại `0ce101a0`.

## Nghiệm thu working tree triển khai

Nghiệm thu trên working tree chưa commit dựa trên `0ce101a0`. MSRV workspace giữ `1.99`, compiler dùng pin `1.100.1`. TypeScript giữ `module: "ESNext"` sau khi build thử phát hiện `TS2823` với import JSON. ESLint tiếp tục chạy preset tổng quát trên JS/TS để bảo toàn độ phủ. Đối chứng `throw new Error(String(err))` trong `catch` bị ESLint chặn với `preserve-caught-error`, còn cấu hình Biome hiện hành cho qua. Biome sở hữu ranh giới import Tauri. ESLint sở hữu React Hooks và React Compiler. [Cấu hình ESLint](../apps/desktop/eslint.config.js) · [Biome useErrorCause](https://biomejs.dev/linter/rules/use-error-cause/javascript/)

| Phép kiểm tra | Kết quả |
| --- | --- |
| Vite endpoint, HTTP và xung đột cổng | Cấu hình hiệu lực khớp URL trong Tauri. Một Vite server do phép thử sở hữu phục vụ HTTP trên cổng loopback được cấp và server thứ hai báo lỗi khi dùng lại cổng đó. |
| Desktop web check | Frozen install, app và Playwright typecheck, lint, format, 18 tooling test, 587 Vitest test trên 53 file và Vite production build đều qua. Lint, format, tooling và typecheck được chạy lại sau các chỉnh sửa liên quan. |
| Browser | Lần đầu `cargo xtask check desktop` có 183 bài qua và 4 bài lỗi trong E2E. Bốn bài đều qua khi chạy tập trung với một worker. Lượt đầy đủ `bun run test:e2e --workers=2` qua 187 bài. Browser smoke của bundle production qua 1 bài. |
| Rust và native desktop | `cargo xtask check rust` và `cargo xtask check desktop-native` qua. Cổng native xác nhận các cấu hình shell và đối chiếu 89 DTO cùng metadata lệnh. Suite dùng bộ lọc xuất bindings và các bài `ignored` theo chính sách hiện hành. |
| NSIS build-only | `tauri build --ci --bundles nsis --config <unsigned-config> -- --locked --profile dist` tạo đúng một installer `Sky Auto Player_4.8.0_x64-setup.exe` trong `CARGO_TARGET_DIR` cô lập. Trình kiểm tra Authenticode của repo xác nhận `NotSigned`. SHA-256 `d86583dd6f01e1e89dc756564a9cb4f1b52890db59a9dbd814665f4f77c98024`. |
| Static và supply chain | `cargo xtask check all` dừng ở `cargo vet` với 72 dependency thiếu audit. `cargo audit` trả thành công với 8 cảnh báo được chính sách hiện tại cho phép. Static chạy độc lập với `--skip-supply-chain` qua sau khi chuyển output Playwright ra ngoài repo để tránh xung đột với trình quét file. Supply chain vẫn là cổng chưa đạt. |

Nghiệm thu local xác nhận cấu hình phát triển, kiểm tra kiểu, kiểm thử và build-only. Điều kiện merge/release vẫn cần bằng chứng supply chain và hosted CI ở đúng SHA. Installer và updater chưa được chạy trong lượt này.
