# Kế hoạch giảm công việc sau deadline gửi phím

## Phạm vi và quyền quyết định

- Làm việc local trên `perf/dispatch-compact-diagnostics`. Mốc rà soát ban đầu là
  `55569b7f3b81069af395faa2aa4661b59d0db3e4`. Khi chốt spec, working tree đã có
  thay đổi về vòng spin, bằng chứng transport, thứ tự scheduler/journal/metrics
  và [hợp đồng playback](playback-engine.md). Giữ các thay đổi đó. Kiểm tra
  `git status`, `git diff` và `git diff --cached` trước khi sửa. Báo nếu checkout
  có thay đổi khác hoặc có xung đột quyền sở hữu.
- Implementation agent chịu trách nhiệm code, test, lint, format, migration caller
  và gỡ cơ chế bị thay thế. Agent được chọn tên private, cách bố trí code và cách
  sử dụng seam test hiện có. Leader quyết định phạm vi, ngữ nghĩa, public/wire
  contract, timing policy, tiêu chuẩn bằng chứng, mở rộng Win32 và việc giữ ứng
  viên. Báo điểm cần quyết định cùng bằng chứng và tiếp tục phần độc lập.
- Tạo các commit local nhỏ theo các bước dưới đây, giữ mốc sạch cho A/B. Bàn giao
  SHA cho leader ngay khi có diff nhất quán. Leader bắt đầu review ngay cả khi
  hosted CI chưa xanh. Push, PR, merge, release và credential cần quyền riêng.
- Chỉ chạy kiểm thử no-send trong gói này. Physical `SendInput`, ReceiveOnly và
  gameplay cần ủy quyền riêng cho máy, receiver và phạm vi theo
  [runbook](playback-verification.md). Việc build binary hoặc có tool sẵn không
  cấp quyền chạy nó.

## Căn cứ và quyết định thiết kế

Hiện tại worker lấy quyết định `Wait`, chờ bằng QPC và high-resolution waitable
timer, rồi dùng QPC thực tế khi thức để chọn lại intent, dựng `INPUT` và chạy
final admission. Một wake muộn có thể làm thêm Up hoặc Down đến hạn. Gói phải
được chọn theo QPC thực tế để các Up độc lập vẫn tiến triển và hợp âm Down giữ
nguyên. [Worker](../crates/sky_player/src/engine/worker/dispatch_loop.rs) ·
[Executor](../crates/sky_dispatch_core/src/executor.rs) ·
[Hybrid waiter](../crates/sky_dispatch_win32/src/wait/hybrid.rs)

Một thử nghiệm trên kiến trúc cũ đã mang proof của coordinator qua wait. Median
paired giảm 0,3 µs ở dense và 0,4 µs ở Mixed, nhưng pooled p99 wake-to-pre-call
tăng ở cả hai workload. Đợt này thử chuyển **chỉ việc dựng bytes** vào cửa sổ
spin hiện hữu. Đo riêng chi phí khi reuse, khi bỏ payload và khi thức quá muộn.
[Thử nghiệm lịch sử #475](https://github.com/pumni/Sky-Auto-Player/blob/96f95cfc28a71ecf6767187f120472fc770fad6c/docs/rt-dispatch-timing-evidence.md#prepared-commit-pre-wait-experiment-for-issue-475)

`SendInput` chèn vào luồng input Windows chung. Kiểm tra foreground/liveness và
syscall là các thao tác riêng. Chốt xác minh mới giữ ở sát sender. Foreground
WinEvent tiếp tục là tín hiệu đánh thức. So sánh hiệu năng Windows bằng A/B có
receiver và đo hành vi Sky là hai việc riêng.
[Microsoft SendInput](https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-sendinput) ·
[Microsoft WinEvent](https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-setwineventhook)

Giữ nguyên `H`, completion anchor, quyền cho phép `I == H`, thứ tự Up trước
Down, preflight vật lý, modifier, tuổi lease cho cả Up-only, foreground HWND/PID,
retained liveness, cờ control, journal, cleanup và quyền recovery sau join. Giữ
profile QoS Default, preroll hiện tại, spin 1 ms, timer/event hiện tại và schema
telemetry 28. Ngoài phạm vi gồm policy khoảng nhả `G`, affinity, MMCSS,
`RegisterRawInputDevices`, theo dõi bàn phím nền và sửa `SECURITY.md`. Không thêm
feature production, config switch, hàng đợi, thread, dependency hay quyền Win32.

## Bước 1 · Chốt baseline và xác thực bằng chứng wake

1. Kiểm tra và ghi nhận phần thay đổi có sẵn từ lượt trước bằng một commit local
   riêng, chỉ stage nội dung thuộc nhánh này. Kiểm tra lại thứ tự physical attempt
   → attribution bắt buộc → scheduler commit → journal commit → metrics. Tham
   chiếu [kế hoạch attribution đã lưu](HISTORY.md#compact-dispatch-attribution-and-process-qos-trial) khi phân
   biệt dữ liệu còn dùng với cơ chế đã thay thế.
2. Trong `worker/wait.rs`, `WaitDeadline.physical_target_qpc` là bắt buộc ở tất cả
   caller hiện hành. Đổi nó thành `QpcTicks`, migrate mọi caller và xóa nhánh
   `None` cùng binding trùng. Giữ phân biệt giữa deadline đã đến có QPC thật lấy
   ngay trước wait và deadline nhận từ waiter. Một `WaitOutcome::Deadline`
   thiếu `wake_qpc` hoặc có `wake_qpc < target_qpc` là bằng chứng mâu thuẫn.
   Đi qua `record_wait_failure(WaitFailure::Clock, …)` rồi `Exit`; không lấy
   deadline để điền vào vị trí quan sát thực. `Interrupted` vẫn đi theo đường
   xử lý control/replan. Bước này sửa biên normal dispatch, còn modifier
   maintenance tiếp tục dùng QPC mới ở vòng kế tiếp để chọn việc đến hạn.
3. Thêm test với waiter-result seam hiện có cho thiếu wake và `Deadline` sớm,
   kiểm tra `Exit`, đúng một clock failure và không có lần gọi sender từ quyết
   định đó. Giữ các ca QPC bằng/muộn hơn deadline và interrupt trước deadline.
   Nơi kiểm tra không gửi cần chứng minh quyết định đã được xử lý bằng kết quả
   đồng bộ hoặc acknowledgement. Tạm khôi phục phép thay `None` bằng target
   để test mới chứng minh regression, sau đó gỡ mutation.
4. Cập nhật đoạn wait trong hợp đồng playback về yêu cầu quan sát QPC. Commit
   riêng phần này. SHA sạch sau bước 1 là **baseline A** cho bước 2.

## Bước 2 · Ứng viên dựng gói trước spin

Thay đổi ở đúng đường `Wait` của normal dispatch. Một wait có thể giữ tối đa một
payload packet, trong biến local của lượt dispatch đó. Sơ đồ dữ liệu:

```text
Wait(deadline) -> pre-wait admission -> timer/event -> vào cửa sổ spin
    -> thử dựng payload cho selector tại deadline, một lần -> QPC/interrupt
    -> Due(wake_qpc thực) -> selector tại wake_qpc thực
    -> dùng payload khớp toàn intent hoặc dựng payload hiện tại
    -> admission mới -> sender -> scheduler commit -> journal commit
```

1. Thêm điểm gọi một lần vào **chính** vòng chờ tick-domain của `HybridWaiter`,
   khi đã vào cửa sổ spin hiện tại và QPC vẫn trước deadline. Dùng callback
   generic `FnOnce` với `Option::take` hoặc cách biểu đạt tương đương bằng Rust
   an toàn. Các caller không dựng payload dùng cùng vòng chờ. Không dùng một
   timer thứ hai, không thức sớm thêm, không thêm lần đọc QPC chỉ để đo hay mở
   rộng timer/interrupt provenance. Cho interrupt đang được quan sát đi qua
   đường phân loại wake trước khi dựng payload. Sau callback, lấy mẫu QPC hiện
   hành và kiểm tra interrupt qua đường chờ hiện có; nếu đã đến hạn thì
   đi qua `Due` và final admission bình thường. Kiểm tra generation ngay ở
   vòng spin đầu tiên, kể cả callback bị preempt. Nếu waiter vào sau deadline,
   interrupt sớm hoặc chỉ chờ đuôi timeline với spin bằng 0 thì bỏ qua callback.
2. Callback chỉ được mượn bất biến executor, epoch và profile đã materialize.
   Dùng cùng `evaluate_at(deadline, epoch)` và cùng builder
   `PreparedPhysicalPacket::try_new_with_profile`. Chỉ giữ cặp intent/payload
   nếu dự báo trả `Send` và dựng thành công. Lỗi trong dự báo không ghi terminal
   error, không đổi cursor, không sửa metrics, không thêm retry. Nếu intent có
   thật sau wake, các lỗi được xử lý ở đường authoritative hiện có. Callback
   không gọi preflight, modifier, target/owner, lease, diagnostics, journal,
   sender hoặc Win32 mới. Một dự báo không có gói để slot local rỗng; không có
   buffer thứ hai sống qua wait. Payload giữ inline với kích thước cố định.
3. Luôn chạy selector tại `wake_qpc` thật sau `Due`. Reuse chỉ khi intent bằng
   nhau **toàn bộ** theo `DispatchSendIntent::Eq`, bao gồm Up mask/floor,
   Down chord và mốc authored. Epoch/profile được giữ trong cùng lượt worker;
   payload không sống qua replan, vòng lặp mới, Pause, Resume, Stop, Skip, Panic,
   suspend, lỗi clock hoặc target invalidation. Wake muộn thêm Up hoặc Down
   phải dựng gói hiện tại từ selector. Đường already-due dựng một lần theo
   cùng builder và không arm timer. Không thêm fast path dựa vào mask hoặc
   chỉ số chord riêng lẻ.
4. Tích hợp reuse vào `prepare_dispatch_candidate` tại chỗ dựng packet. Giữ
   preflight/cache chính thức, strict observer attribution và final admission
   ở đường sau wake; lỗi attribution bắt buộc vẫn chặn trước sender. Giữ một
   đường dựng bytes và một đường kiểm tra/dispatch authoritative. Mixed bị
   modifier chặn vẫn dùng Up prefix đã viết sẵn và tái admission Up-only.
   `capture_send_attribution` cho production vẫn chạy sau sender khi nguồn của
   Up còn sống. Một transport anomaly vẫn kết thúc theo đường hiện hành.
5. Kiểm tra diff mỗi lần thấy một helper hay kiểu dữ liệu mới. Giữ public Rust
   surface tối thiểu giữa hai crate, không mở API ra IPC. Mọi caller cũ đi vào
   cùng vòng waiter và builder. Nếu cần một đường thực thi thứ hai, đổi
   semantics, thêm observer event hoặc chạm audit, dừng phần đó và báo leader.
   Commit B cập nhật cùng đoạn normal wait trong hợp đồng playback, gồm vị trí
   dựng payload và lý do vẫn chọn intent theo QPC thực tế sau wake.

## Ma trận kiểm thử hồi quy

| Ca | Bằng chứng bắt buộc |
| --- | --- |
| Down-only, Up-only và Mixed tại đúng deadline | Đúng packet và thứ tự; reuse một lần, builder không chạy lần hai; floors và QPC đúng; commit một lần. |
| Late wake làm thêm Up đến hạn hoặc biến Up-only thành Mixed | Hủy dự báo; sender nhận đủ mask theo QPC thực và đúng source chord; không replay hoặc tách hợp âm. |
| Không có spin, hết hạn trước khi callback bắt đầu, đuôi lịch | Không dựng dự báo, không phát sớm. Already-due sử dụng sample thật và một lần dựng. |
| Interrupt trước spin, trong lúc callback, và control ngay sau `Due` | Callback tối đa một lần; payload chỉ sống trong lần chờ; control đến sát sender vẫn chặn đúng như trước. Dùng seam/checkpoint hiện có; không dựa vào `sleep` để chứng minh race. |
| Pause/Resume, focus A→B→A, owner invalidation, lease hết và suspend | Không phát stale Down, không chuyển bytes cũ sang epoch mới; cleanup và terminal evidence theo hợp đồng. |
| Strict observer và Mixed bị modifier chặn | Dữ liệu wait và packet giữ đúng nguồn; Up prefix không dựng lại; fresh Up-only gate vẫn chạy; Down bị chặn chưa được attempt. |
| Raw-zero, partial, QPC failure và unwind | Coverage có sẵn cho anomaly, cleanup, journal và no-replay tiếp tục qua; giữ phân biệt `needs_up`/`needs_probe`. |

Mở rộng test hiện có trong `dispatch_loop_deadline_*`, `dispatch_loop_direct_*`,
`wait.rs` và `rt_dispatch_no_alloc`. Expected masks/floors/timestamps tính độc
lập. Một ca late wake phải fail khi tạm ép reuse theo dự báo. Một ca control
sau stage phải fail khi tạm bỏ nhánh kiểm tra tương ứng. Khôi phục cả hai
mutation rồi chạy lại test. Giữ test kiểm tra không dự báo cho đường thuần
diagnostics hoặc already-due nếu assertion đó còn áp dụng. Khi retire assertion
cấm dự báo ở normal wait, chỉ ra test behavior thay thế, gồm số lần dựng,
QPC thật, stale rejection và admission mới. Xóa fixture/seam mồ côi trong cùng
commit. Các test sender thật vẫn theo phạm vi của runbook.

## Bằng chứng và tiêu chí giữ ứng viên

1. Tạo **candidate B** từ baseline A, build cùng pin/profile `dist`. Chạy A/B
   no-send bằng Windows waiter thật và writer no-send/mock trong code path tương
   đương. Lấy QPC thật tại emitter no-send và ghi đúng đây là biên **mock**.
   Timestamp tiêm sẵn chỉ dùng cho regression test. Nếu cần driver đo, dùng
   harness tạm trong scratch ngoài source và cùng instrumentation hai build.
   So sánh sparse Down, dense alternating, Mixed
   15 slot, same-key repeat, overshoot khiến dự báo đổi, và tải CPU. Dùng xen kẽ
   AB/BA, ghi bản Windows, CPU, power plan, QPC frequency, số phiên/packet, cấu
   hình build, tải và số lần stage/reuse/drop. Giữ mẫu cực trị và số mẫu thiếu.
   Nếu chỉ đo component theo batch thì ghi rõ `ns/packet` của batch mean, giữ
   kết quả đó tách khỏi p99 theo từng packet. Dọn toàn bộ driver tạm khỏi diff.
2. Tách `timer_return − timer_arm_target`, `wake − deadline`, `pre_call − wake`,
   `pre_call − packet_not_before`, `completion − pre_call`, và CPU worker.
   Ghi p50/p95/p99/max và số mẫu hợp lệ, riêng theo loại packet và tải. Không
   trừ các percentile với nhau, điền timestamp thiếu, hoặc gán toàn bộ chênh
   lệch cho Win32 lock. Nếu có trace ETW cục bộ no-send, đối chiếu Ready Time,
   context switch, DPC/ISR trước khi kết luận về scheduler.
   [Microsoft WPA CPU Analysis](https://learn.microsoft.com/windows-hardware/test/wpt/cpu-analysis)
3. Thẩm định source B trước khi quyết định giữ. Điều kiện để đề xuất native A/B
   là các invariant và audit qua, có reuse thực tế, và cải thiện p99 sau wake
   lặp lại qua các lượt đổi thứ tự mà không đổi phân bố packet, tăng sample
   missing hoặc làm xấu p99 so với packet floor một cách lặp lại. Báo cả chiều
   và độ lớn chênh lệch. Nếu nhiễu lấn hiệu ứng, vẫn bàn giao kết quả và SHA
   để leader quyết định. Chỉ leader quyết định gỡ hay giữ B để chạy qualification.
   Không giữ cả A và B trong runtime, kể cả dưới một cờ thử nghiệm.
4. Để gọi B là cải thiện production về latency, cần một đợt ReceiveOnly riêng
   sau ủy quyền. Giữ cùng máy/receiver, workload, profile, observer, cài đặt
   nguồn và tiêu chí mẫu như A/B. Yêu cầu không có thay đổi thứ tự/mask, nốt bị
   thiếu, vi phạm hold, cleanup residual, anomaly hay sample drop do B; p99
   phải cải thiện lặp lại dưới tải đã định. Điều kiện không đạt thì loại phương
   án B khỏi production diff. Đợt đo riêng về Sky mới có thể làm căn cứ cho
   thay đổi `H`, `G` hoặc mặc định FPS. Source/mock/assembly không thay thế hai
   loại bằng chứng này. Ghi rõ `NOT RUN` khi chưa có ủy quyền.

## Lệnh cục bộ và bàn giao

Tại root với Rust pin. Dùng coverage của lệnh rộng thay cho lệnh trùng nếu log
chứng minh đúng feature và test. Đối với assembly, lấy file `.s` vừa sinh từ
đúng candidate trong target directory của Cargo, kể cả layout `dist/build`
trên toolchain hiện tại. Không dùng output từ SHA khác.

```powershell
cargo fmt --all -- --check
cargo test --locked -p sky_player -p sky_dispatch_win32 -p sky_dispatch_core --features sky_player/test-support -- --test-threads=1
cargo test --locked -p sky_player --features test-support --test rt_dispatch_no_alloc -- --test-threads=1
cargo clippy --locked -p sky_player -p sky_dispatch_win32 -p sky_dispatch_core --all-targets --features sky_player/test-support -- -D warnings
cargo xtask check static
cargo rustc --locked -p sky_player --lib --target x86_64-pc-windows-msvc --profile dist -- --emit=asm
cargo rustc --locked -p sky_dispatch_win32 --lib --target x86_64-pc-windows-msvc --profile dist -- --emit=asm
cargo xtask audit assembly dispatch --assembly-path <sky-player-asm>
cargo xtask audit assembly modifier-guard --sky-player-assembly-path <sky-player-asm> --win32-assembly-path <win32-asm>
git diff --check
```

Sau commit sạch, tạo và xác thực offline lifecycle v4 theo
[runbook](playback-verification.md#current-offline-lifecycle-evidence). Báo bằng
chứng `native_sendinput_calls=0`. Khi gate hiện có fail, ghi đúng điều kiện fail
và nguồn chứng minh. Không nới audit, assertion hay bỏ check để tạo kết quả xanh.

Bàn giao branch, SHA A và B, trạng thái tree, các lệnh và exit code, số test và
ignore/filter, mutation đã khôi phục, đường dẫn evidence và giới hạn A/B. Kèm
bảng **cơ chế cũ → caller còn sống hoặc nơi thay thế**. Rà bằng `rg` các endpoint
wait, builder, helper preflight/observer, fixture, feature, module registration
và doc link. Không để shadow implementation, wrapper không caller, kiểu kết quả
không người đọc, fallback cờ A/B, benchmark scratch hay log đo trong commit.

Leader review lần lượt bằng chứng wake, quyền sở hữu payload và tuổi thọ,
equivalence lúc reuse, late/interrupt/control, admission và hậu xử lý. Nếu B
bị loại, gỡ toàn bộ mã/test dự báo chỉ phục vụ B và khôi phục đoạn hợp đồng
tương ứng, đồng thời giữ bước 1 và các regression test độc lập còn áp dụng.
Leader đối chiếu [hợp đồng playback](playback-engine.md) với đường chạy đã chọn
trước khi đóng work order theo [quy tắc docs](AGENTS.md). Việc review, qualification native và
merge readiness có tiêu chí riêng trong [hợp đồng CI](ci-validation-topology.md).

## Kết quả no-send ngày 2026-12-18

Baseline `84c4bd09`, logic production của ứng viên `044924a`. Hai bản dùng Rust
`1.100.1`, profile `dist`, Windows 11 Pro build 26300, Ryzen 5 5600, power plan
Balanced và QPC 10 MHz. Cùng cấu hình high-resolution timer, cửa sổ spin 1 ms,
observer bật và emitter mock lấy QPC thật. Mỗi workload và mức tải có tám cặp
đảo thứ tự AB/BA, mỗi phiên có 32 hợp âm. Tải dùng tám luồng CPU. Tổng cộng 128
phiên và 8.191 gói. P99 tính theo nearest rank, đơn vị µs.

| Workload | Wake đến mock khi rảnh A → B | Wake đến mock có tải A → B | Floor đến mock có tải A → B |
| --- | ---: | ---: | ---: |
| Sparse | 21,0 → 13,0 | 23,2 → 15,1 | 23,4 → 15,1 |
| Dense | 22,7 → 14,0 | 23,0 → 15,0 | 23,0 → 15,5 |
| Hợp âm xen kẽ 7/8 phím | 20,9 → 13,8 | 24,6 → 16,0 | 24,9 → 19,7 |
| Lặp cùng phím tại `I = H` | 24,4 → 14,8 | 25,1 → 18,0 | 314,0 → 299,9 |

B có P99 wake-to-mock thấp hơn trong 63/64 cặp. Các packet đã đến hạn khi
worker chọn việc có thể thiếu wake. Chúng được tính trong phép đo từ floor
khi có sample, còn phân phối wake-to-mock chỉ dùng sample thực. Median lần
lặp có tải từ floor đến mock tăng từ 7,4 lên 14,9 µs.

Đợt phụ 32 phiên và 2.002 gói giảm khoảng onset 7/8 phím từ 17.195 xuống
17.169 µs để tạo thêm gói Mixed 15 phím. A có 36 gói Mixed, B có 10. Cả hai
đợt đều hoàn tất với đúng số cạnh Down/Up theo lịch, không có transport
anomaly hoặc drop quan sát. Phân bố Mixed khác nhau nên phép đo chưa đủ cho
kết luận P99 riêng của Mixed. Giữ B làm ứng viên trên nhánh. ReceiveOnly,
gameplay và phát hành vẫn chờ qualification phù hợp. Trace, thống kê và
driver no-send nằm trong `target/dispatch-deadline-review`, ngoài git.
