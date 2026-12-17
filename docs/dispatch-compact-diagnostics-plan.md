# Kế hoạch tối ưu chẩn đoán vòng gửi phím

## Phạm vi và bàn giao

- Nhánh duy nhất `perf/dispatch-compact-diagnostics`. Mốc so sánh mã nguồn `d09638a9a28f5894dc8cdef17808b298b55519b5`, đã có tối ưu dựng `INPUT` theo slot.
- Giao **một gói hoàn chỉnh** gồm reducer chẩn đoán trong `sky_dispatch_core`, tích hợp đường production và observer trong `sky_player`, kiểm thử hồi quy, so sánh chi phí offline và cập nhật `playback-engine.md`. Không chia thành các đợt bàn giao theo từng file.
- Implementation agent tự xử lý chi tiết Rust, format, test và sửa lỗi do thay đổi. Leader quyết định ngữ nghĩa, phạm vi và nghiệm thu. Cần báo leader nếu muốn đổi chính sách, API có caller ngoài phạm vi, wire/schema, yêu cầu kiểm thử, ranh giới an toàn hoặc cách xử lý lỗi. Tiếp tục phần độc lập trong khi chờ quyết định.
- Chỉ làm việc local trên nhánh này. Commit đề xuất sau khi đã kiểm tra và báo SHA để leader review ngay. Hosted CI có thể còn pending khi review bắt đầu. Merge readiness là bước riêng, theo [hợp đồng CI](ci-validation-topology.md). Push, PR, merge, release và thao tác với credential cần quyền riêng.

## Quyết định thiết kế

Production hiện gọi `capture_send_diagnostics` sau transport. Hàm này dựng danh sách `UpSlotTiming` inline, duyệt lại tìm mốc Up lớn nhất để kiểm tra intent, rồi duyệt lần nữa để chiếu các mốc danh nghĩa. Worker chỉ lấy `.send`. Khi danh nghĩa bị tràn, worker còn gọi `first_up_source_action_index`, hiện dựng lại cả danh sách. Observer thực sự tiêu thụ chi tiết từng slot. Vì vậy, gói này bỏ chi phí tạo danh sách cho production và hợp nhất phép kiểm và tính tổng hợp trong một lần duyệt các slot Up đã chọn. Không đổi đường trước `SendInput`.

`ProductionHoldForensics` dùng timestamp sender độc lập với quyết định scheduler, còn journal và scheduler sở hữu hai loại trạng thái khác nhau. Giữ cả ba. Đợt đo lịch sử cho thấy chi phí forensics nhỏ trên revision cũ. Thử nghiệm pre-wait cũ cũng chưa chứng minh giảm p99 ổn định. Hai kết quả này định hướng phạm vi, nhưng không định lượng bản hiện tại. [Forensics lịch sử](https://github.com/pumni/Sky-Auto-Player/blob/1287031bfcd4d438b8d7db05166e7dc252d66076/docs/dispatch-forensics-cost-qualification.md) · [Thử nghiệm pre-wait lịch sử](https://github.com/pumni/Sky-Auto-Player/blob/96f95cfc28a71ecf6767187f120472fc770fad6c/docs/rt-dispatch-timing-evidence.md#prepared-commit-pre-wait-experiment-for-issue-475)

### Reducer và hai caller

1. Dùng **chung một lần duyệt có kiểm tra** các bit Up theo thứ tự slot tăng dần. Giữ kiểm tra mask, slot đang active, scan code đăng ký, source chord còn thuộc cursor và source chord thực sự chứa slot. Trong cùng lượt, giữ source index của slot đầu tiên, max của `release_not_before_qpc`, min của nominal Up và `hold_floor_mask`. Giữ kiểm tra mốc Up của intent và kiểm tra toàn bộ Down intent hiện tại. Cả lỗi cấu trúc tìm thấy sau một phép cộng nominal bị tràn vẫn phải được phát hiện. Hoàn tất kiểm tra cấu trúc trước khi trả kết quả nominal unavailable cho caller.
2. Production nhận kết quả tổng hợp nhỏ, gồm source index Up đã kiểm tra và kết quả timing có thể không khả dụng. Lỗi cấu trúc đi qua đường lỗi riêng. Đường này không tạo `SmallVec` hoặc buffer chi tiết theo slot, không dựng danh sách rồi bỏ, không duyệt lại để tìm source index sau nominal overflow. Down-only không duyệt Up. Có thể giữ chữ ký và kiểu lỗi hiện tại của capture chi tiết bằng cách chuyển kết quả dùng chung ở biên observer.
3. Đường observer thu chi tiết `UpSlotTiming` từ chính lượt duyệt có kiểm tra và tiếp tục reject trước transport nếu attribution bắt buộc không dùng được. Giữ `up_slot_timings` nếu caller thực sự cần danh sách. `first_up_source_action_index` vẫn có caller cho thông báo lỗi admission và phải kiểm tra **mọi** slot được chọn, kể cả slot sau slot đầu tiên. Migrate nó sang phép duyệt chung, không dựng danh sách chỉ để lấy phần tử đầu.
4. Sau send, lấy kết quả tổng hợp khi executor còn giữ các Up đang được commit. Giữ thứ tự ghi nhận physical attempt → phân loại transport/timing/cấu trúc → scheduler commit → journal commit. Không trì hoãn việc kiểm tra cấu trúc qua commit và không thêm hàng đợi, cache hoặc state sống dài hơn một packet. Không thêm cờ runtime, đường fallback sang projector cũ hay API thử nghiệm cho phép chọn kiến trúc cũ.

Điểm vào cần rà và migrate là [executor](../crates/sky_dispatch_core/src/executor.rs), [admission error và post-send](../crates/sky_player/src/engine/worker/dispatch_loop.rs), các caller observer/test-support và [hợp đồng hiện hành](playback-engine.md). Chọn tên private và cách truyền quan sát theo slot sao cho dễ đọc. Giới hạn public mới trong Rust ở thứ `sky_player` cần gọi. Không thêm dependency.

### Ngữ nghĩa nghiệm thu

| Trường hợp | Kết quả bắt buộc |
| --- | --- |
| Down-only, Up-only, Mixed hợp lệ | Giữ nguyên intent, thứ tự Up trước Down, QPC floors, nominal rounding và packet attribution. Up floor là max của các floor thực thi. Nominal Up được tính từ offset đã chuẩn bị bằng phép cộng kiểm tra overflow. Với Mixed, `timing_window.authored_target_qpc` là min giữa nominal Up và authored Down, còn source index ưu tiên Down. Với Up-only, source index là của **slot đầu theo thứ tự slot**, có thể khác slot có nominal Up nhỏ nhất. |
| Modifier chặn phần Down của Mixed | Dùng prefix Up đã materialize, cùng actual Up floor. Chạy lại đầy đủ final admission cho Up-only. Attribution phải theo Up-only và không còn trường của Down. Không reselect scheduler hay dựng packet lần nữa. |
| Nominal Up không biểu diễn được, cấu trúc hợp lệ | Production xử lý theo intent, vẫn giữ source Up đã kiểm tra và authored Down nếu có. Giữ đúng hành vi hiện hành của packet timing availability, anomaly counter và sample counters. Không phát minh timestamp để điền chỗ thiếu. Observer giữ lỗi trước transport. |
| Lỗi cấu trúc, kể cả đồng thời có nominal overflow | Lỗi cấu trúc ưu tiên. Observer reject trước send. Production ghi nhận attempt nếu đã xảy ra, không commit musical action như thành công, đi vào đối soát và cleanup hiện có. Không replay onset. |
| Raw-zero, short insert hoặc QPC lỗi | Giữ quyết định và evidence hiện tại, kể cả zero tạo nghĩa vụ khác với short insert. Không thay đổi journal `needs_up`/`needs_probe`, budget, quarantine, Resume hay hậu kiểm sau join. |

Giữ nguyên QPC pre-call/completion, completion anchor `completion_qpc + H_ticks`, observer schema 28, field availability, lịch publish, counters và các báo cáo downstream. Kiểm tra giá trị ở call site thay vì dựa vào tên biến giống cũ. Ranh giới fresh foreground HWND/PID, retained process liveness, modifier, tuổi lease và cờ điều khiển vẫn theo [Playback Engine](playback-engine.md) và [Security Policy](../SECURITY.md). Timer/spin/QoS, focus watcher, admission, format sheet và registry phím nằm ngoài gói. Chuyển chuẩn bị qua wait, đổi hold hoặc thêm khoảng nhả sẽ cần đề xuất riêng có dữ liệu.

## Kiểm chứng và đo offline

1. Chạy bộ test scheduler/golden/property, các test `dispatch_loop_diagnostic_separation_tests`, direct-dispatch, raw-zero và integration không cấp phát. Ưu tiên mở rộng test hiện có. Bổ sung hai ca còn thiếu nếu chưa được chứng minh độc lập ở mốc gốc:
   - Nhiều Up từ các source chord khác nhau, với source index của slot đầu khác slot nominal sớm nhất. Dùng mask, timestamps và expected literal tự tính, kiểm tra max floor, min nominal, hold mask, nguồn của Up-only và của Mixed. Không dùng output của projector kia làm oracle duy nhất.
   - Slot hợp lệ đầu tiên gây nominal overflow và slot sau có nguồn sai. Kiểm tra kết quả là lỗi cấu trúc. Có thể mở rộng test sẵn có thay vì thêm fixture lớn. Khi có regression không hiển nhiên, tạm mutation bỏ validate slot sau overflow hoặc lấy source theo nominal sớm nhất, xác nhận assertion tương ứng fail rồi khôi phục. Không để mutation trong commit.
2. Chạy benchmark **không gửi phím** bằng harness tạm ở thư mục scratch/ignored, cùng toolchain, profile tối ưu và workload trên base và candidate. Gọi API production tương ứng ở mỗi revision, chuẩn bị executor, intent và storage ngoài khoảng đo, dùng batch và `black_box` cho đầu vào/đầu ra. Đo Down-only 1 và 15, Up-only 1/5/15 và Mixed gần đủ 15 slot. Có ca Up từ nhiều source chord. Giữ observer chi tiết như ca kiểm soát chi phí. Luân phiên base/candidate nhiều lượt, ghi host/build/toolchain, số batch, số phép tính mỗi batch, p50/p95/p99 của **batch mean**, đơn vị ns/packet và điều kiện tải. Báo số và mức nhiễu thực tế. Kết quả chồng nhiễu chỉ chứng minh việc loại bỏ thao tác ở cấp mã, chưa chứng minh latency giảm. Báo leader nếu thấy hồi quy lặp lại; không tự đặt ngưỡng hoặc chọn bỏ outlier. Không commit harness tạm, report thô hay dependency benchmark mới.
3. Chạy các lệnh pinned dưới đây ở root. `cargo xtask check rust` tự chạy các nhóm mà repo cấu hình. Nếu lệnh rộng đã bao phủ một lệnh hẹp và log chứng minh đúng feature/filter, dùng log đó, tránh chạy trùng chỉ để đánh dấu đủ mục.

```powershell
cargo fmt --all -- --check
cargo test --locked -p sky_dispatch_core --features test-support
cargo test --locked -p sky_player --features test-support --lib dispatch_loop::tests::diagnostic_separation
cargo test --locked -p sky_player --features test-support --lib dispatch_loop::tests::direct_dispatch
cargo test --locked -p sky_player --features test-support --lib dispatch_loop::tests::raw_zero
cargo test --locked -p sky_player --features test-support --test rt_dispatch_no_alloc -- --test-threads=1
cargo xtask check rust
git diff --check
```

4. Sau khi có commit sạch, chạy `cargo xtask qualification lifecycle --output <absolute-external-new-json-path>` và `cargo xtask qualification validate --report <absolute-json-path>`. Đây là bằng chứng mock cho chính SHA đề xuất. Kiểm tra `native_sendinput_calls=0`. Chạy audit assembly trên output **Windows x64 `dist` của đúng SHA**, production features mặc định, dùng đường dẫn rõ ràng khi có nhiều artifact. Tham chiếu [hợp đồng và audit](ci-validation-topology.md#deterministic-evidence-tools) và `cargo xtask audit assembly`:

```powershell
cargo rustc --locked -p sky_player --lib --target x86_64-pc-windows-msvc --profile dist -- --emit=asm
cargo rustc --locked -p sky_dispatch_win32 --lib --target x86_64-pc-windows-msvc --profile dist -- --emit=asm
cargo xtask audit assembly dispatch --assembly-path <sky_player-hash.s>
cargo xtask audit assembly modifier-guard --sky-player-assembly-path <sky_player-hash.s> --win32-assembly-path <sky_dispatch_win32-hash.s>
```

Audit giữ bằng chứng đường admission → sender → scheduler commit → journal commit và biên QPC quanh đúng một `SendInput`. Nếu kiểm tra đối với assembly thực sự fail, báo chính điều kiện fail kèm đường gọi/symbol và kết quả trên base khi có thể. Không nới audit, sửa expectation để qua kiểm tra hoặc dùng artifact cũ thay cho candidate.

Physical input, ReceiveOnly, gameplay và benchmark latency Windows end-to-end nằm ngoài gói này. Các lệnh kiểm chứng trên không cấp quyền chạy chúng. Thí nghiệm native riêng cần điều kiện máy, receiver và phạm vi theo [runbook](playback-verification.md).

## Gói gửi leader review

- Báo branch, base SHA, candidate SHA, working-tree status và phạm vi diff. Gửi lệnh, profile/features, test count, ignore/filter, exit code, đường dẫn evidence và giới hạn. Tách kết quả offline khỏi native `NOT RUN`. Có thể gửi SHA khi hosted CI còn chạy. Ghi rõ gate local đang chạy hoặc bị chặn.
- Kèm bảng ngắn **cơ chế cũ → nơi đã thay thế hoặc caller còn sống**. Đối chiếu bằng `rg` cho `capture_send_diagnostics`, `first_up_source_action_index`, `up_slot_timings`, `project_send_timing`, `validate_send_intent` và các kiểu chứa kết quả. Riêng hàm hoặc kiểu còn sống vì observer/test có lý do cụ thể. Xóa các cơ chế đã thay thế, import, fixture, feature hoặc test helper mồ côi do thay đổi. Giữ coverage có oracle riêng, các trường công khai đang dùng và audit đang áp dụng. Không xóa legacy khác chỉ vì thấy tên cũ.
- Cập nhật đúng đoạn diagnostics trong [hợp đồng playback](playback-engine.md) theo mã đã sửa. Không lập contract thứ hai. File này là work order cho nhánh. Khi đóng việc, leader quyết định lưu bằng commit bất biến và xử lý file kế hoạch theo quy tắc [docs](AGENTS.md).
- Leader review diff ngay khi nhận SHA, độc lập với CI. Tiêu chí chấp nhận gồm cùng ngữ nghĩa và evidence, không có đường production cũ song song, không tạo chi tiết theo slot trên production, giữ no-alloc và audit. Leader trực tiếp kiểm tra lỗi cấu trúc có thắng nominal overflow, thứ tự commit, nguồn dữ liệu của Up-prefix và mức độ kết luận hiệu năng phù hợp với số đo. Implementation agent sửa các phát hiện trên **cùng nhánh**, báo SHA mới và chạy lại các check bị ảnh hưởng. Leader giữ quyết định kết thúc, mở phạm vi hoặc tiến tới merge.
