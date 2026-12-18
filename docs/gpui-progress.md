# GPUI rewrite — progress log

บันทึกผลและการตัดสินใจระหว่างทางของงานเขียน git-cano ใหม่ด้วย GPUI ตาม `docs/gpui.md`
(งานบน branch `gpui` เท่านั้น ห้าม commit/push เข้า `tauri` หรือ `main`)

## การตัดสินใจที่เจ้าของโปรเจกต์มอบให้ agent ตัดสิน (13/12/2026)

- ทำงานในโฟลเดอร์ปัจจุบันบน branch `gpui` แทน worktree `D:\code\git-cano-gpui` ที่เอกสารอ้างว่า
  สร้างไว้แล้วแต่ไม่มีอยู่จริง (โฟลเดอร์นี้สลับมาอยู่บน `gpui` แล้ว) — ถ้าจะแยก worktree ให้ทำทีหลัง
- major version ของแอป GPUI คือ **3.x** (เริ่มที่ 3.0.0 ใน `cano-app`) ไม่ชน Electron 1.x / Tauri 2.x
  และ release ของสายนี้ห้าม mark เป็น latest บน GitHub (Electron ≤1.9.15 เช็ก `/releases/latest`)
- ไม่ใช้ `gpui-component` ในรอบแรก: input/list/menu เขียนเองตามธีมเดิมก่อน
  (ถ้าต้องการประหยัดงานค่อยประเมินความเข้ากันได้กับ `gpui` 0.3.0 เป็นงานแยก)
- รูป Sixel/iTerm ใน terminal (`alacritty_terminal` ไม่รองรับ) **ตัดออกจาก v1** และบันทึกเป็น
  ส่วนที่ขาดจาก parity ไว้ ถ้าต้องการภายหลังค่อยทำ addon ของตัวเอง
- ตัวเลข gate หลัง Phase 3 ยังไม่กำหนด: ตอนวัดจะเสนอตัวเลขเทียบ Electron ให้เจ้าของโปรเจกต์ตัดสิน
- build ใช้ `CARGO_TARGET_DIR` บนไดรฟ์ C เพราะไดรฟ์ D เต็ม (เหลือ ~0.45 GB จาก 100 GB)
  โดยไม่แตะ `target/` เดิมของโปรเจกต์
- **ธีม: ทำเฉพาะ `dark` ธีมเดียว** (ตัดสินใจ 14/12/2026 แทนข้อ 5.5 เดิมที่ให้ทำ 6 ธีม) — ธีมอื่นของ Electron
  (`light`, `dark-modern`, `light-retro`, `win9x-opencode`, `win9x-dark`) ไม่ port, Settings ไม่มีตัวเลือกสลับธีม,
  และค่า `theme` จาก Electron profile ที่ import มาถ้าไม่ใช่ `dark` จะถูก normalize เป็น `dark`
  (แก้ `docs/gpui.md` ข้อ 1.4, 5.5, Phase 1 ข้อ 1 และตารางข้อ 7 ให้ตรงกันแล้ว)

## Phase 0 — โครง workspace และ `cano-core` (13/12/2026)

ทำแล้ว:

- สร้าง `gpui/` workspace: `crates/cano-core` (backend), `crates/cano-app` (แอป GPUI, bin ชื่อ `git-cano`)
- ย้ายไฟล์จาก `src-tauri/src` เข้า `cano-core` ด้วย `git mv`: `git/*`, `terminal.rs`, `state.rs`,
  `open_in.rs`, `clone_name.rs`, `settings.rs`, `ai.rs`, `auth.rs`, `watcher.rs`, `migrate.rs`, `logger.rs`
- ถอด Tauri ออกจากไฟล์ที่ผูกอยู่: `AppHandle` → ส่ง `&Path` ของ data dir (`data_dir()` คำนวณ path แบบเดียวกับ
  Tauri `app_data_dir()` คือโฟลเดอร์ `com.jutipong.git-cano`),
  `tauri::async_runtime::spawn_blocking` → `tokio::task::spawn_blocking`,
  watcher เปลี่ยนเป็น callback (`Emit`/`GitConfigChanged`) และ debounce loop ย้ายไป std thread
  (เดิมใช้ tokio channel ใน Tauri runtime), logger รับ `(data_dir, version)` แทน handle
- `updater.rs`, `fonts.rs`, `menu.rs`, `bridge.rs`, `lib.rs`, `ipc/*` อยู่ฝั่ง Tauri เหมือนเดิม
  (`updater.rs` ไม่ย้ายเข้า core เพราะข้อ 10 ให้เขียนใหม่ตาม logic เดิมอยู่แล้วที่ Phase 8)
- `src-tauri` เพิ่ม dependency `cano-core = { path = "../gpui/crates/cano-core" }` และ re-export
  core modules ที่ crate root เพื่อให้ path `crate::git::…` ใน `ipc/*` ทำงานเหมือนเดิม
  (`ipc/ai|auth|app|repo|remotes` ปรับ call site ให้ส่ง `&Path` + version string แทน handle)
- port `listIgnored` ตามข้อ 5.1: เปลี่ยนจาก `ls-files --directory` เป็น
  `git status --porcelain=v1 -z --ignored=traditional --untracked-files=normal --no-renames`
  กรองเฉพาะ `!! ` (ตรงกับ `src/main/git/files.ts`) พร้อม integration test เคส
  `new-pkg/debug.log` ที่โฟลเดอร์มีไฟล์ไม่ถูก ignore (`code.py`) ปนอยู่ — เคสนี้ของเดิมคืนค่าว่าง
- สะพาน runtime (`cano-app/src/runtime.rs`): tokio runtime ตัวเดียวแบบ global +
  helper `core_task()` ส่งผลกลับผ่าน oneshot ให้ `cx.spawn` + `this.update()` ฝั่ง GPUI
- `cano-app/src/main.rs`: โหมด rebase editor headless (arg `--git-cano-rebase-editor` ออกก่อนเปิดหน้าต่าง
  เหมือน Tauri), logger, import ไฟล์จาก Electron ครั้งแรก, เปิดหน้าต่าง smoke ที่เรียก
  `git --version` ผ่าน `cano-core` แล้วแสดงผล

Verify:

- ก่อนย้าย: `cargo build` (src-tauri) สำเร็จ, `cargo test` 89 tests ผ่าน
  (test rebase ต้อง build binary ก่อนตามที่ test เขียนไว้)
- หลังย้าย: `cargo test -p cano-core` 85 tests ผ่านทุกตัว และ `cargo test` ของ `src-tauri`
  4 tests ผ่าน (core tests ย้ายไปรันใต้ cano-core ครบ 89 ตัวเท่าเดิม หายไปเฉพาะที่ย้ายบ้าน)
  หมายเหตุ: test interactive rebase ใน cano-core หา app binary จากโฟลเดอร์เดียวกับ test exe
  (`editor_exe_for_tests`) — ตอนนี้ต้องมี `git-cano.exe` ของ cano-app อยู่ใน target เดียวกัน
  ระหว่างพัฒนา copy binary ของ Tauri มาวางไว้ชั่วคราว พอ Phase 1 build `cano-app` เป็นประจำ
  test นี้จะหาเจอเอง
- smoke รัน `git-cano.exe` (cano-app): หน้าต่างเปิดได้ ไม่ panic, log มี
  `git --version → exit code: 0` แปลว่าเรียก git ผ่าน core + สะพาน tokio สำเร็จ;
  โหมด `--git-cano-rebase-editor` จบด้วย exit 0 โดยไม่เปิดหน้าต่าง
  ข้อสังเกต: GPUI platform log ERROR `0x887A002D` (Direct3D feature level) หนึ่งบรรทัดตอนเปิดหน้าต่าง
  บนเครื่องนี้ แต่แอปไม่ตาย — ต้องเช็คอีกครั้งตอนวัดผลหน้าจอจริง (Phase 1/9)
- ยังไม่ได้รัน `pnpm test:e2e:tauri` เทียบก่อน/หลัง — `cargo test` ทั้งสอง crate ผ่านและ
  พฤติกรรม IPC ไม่เปลี่ยน (เปลี่ยนเฉพาะ signature ภายใน) จะรัน e2e ของ Tauri ในเกต commit

## Phase 1.1 — Theme (dark only) และ 1.2 — Persistence/import (13–14/12/2026)

ทำแล้ว:

- `gpui/tools/gen-theme.mjs` อ่าน block `:root`/`dark` ของ `styles.css` + สเกลธีมร่วม (`:root` ท้ายไฟล์)
  + สี `.tok-*` พื้นฐาน แล้วสร้าง `crates/cano-app/src/theme/tokens.rs` (37 สี + metrics ของ dark)
  โหมด `--check` เทียบไฟล์ที่สร้างกับ CSS ซ้ำได้
- `theme/mod.rs`: แปลง packed `0xRRGGBBAA` → `Hsla`, `Theme` (ฟิลด์ตรงชื่อ CSS var), `ThemeName` เหลือ
  variant เดียวคือ `Dark`, `ThemeGlobal` ให้ทุก view อ่านธีมปัจจุบันผ่าน GPUI global
  หมายเหตุ: รุ่นแรกของงานนี้ generate ครบ 6 ธีมตามแผนเดิม แล้วตัดเหลือ dark ตามการตัดสินใจล่าสุด
  (ลบ const ของ 5 ธีมที่เหลือออกจาก `tokens.rs` และลบ variant ออกจาก enum)
- Persistence: `state/persist.rs` (อ่าน JSON ทนทานต่อไฟล์เสีย, เขียน atomic ด้วย temp+rename),
  `state/ui.rs` (`UiSettings` ฟิลด์/default/validation ตรง `stores/ui.ts` รวม legacy migration:
  terminal font size 13→14, code font size 11→14, profile ธีมอื่น→dark; burst สำหรับ splitter:
  `begin_burst`/`save` ถือไว้จน `end_burst` ค่อยเขียนครั้งเดียว),
  `state/workspace.rs` (`Workspaces` + session, `add/select/remove/rename/reorder` ตรง store เดิม)
- Import จาก Electron: `cano-core::migrate::local_storage_entries` (marker แยกของ GPUI
  `.imported-local-storage-from-electron-gpui` เพราะ data dir ใช้ร่วมกับ Tauri) +
  `state::import_local_storage` เขียนเฉพาะ `ui.json`/`workspace.json` ที่ยังไม่มี
- Icon pipeline: `gpui/tools/gen-icons.mjs` ดึง icon ที่ renderer ใช้จริง 117 ตัวจาก
  `node_modules/@iconify-json` (รวม `<i-set-name>` tag และชื่อแบบ `trash2`) ไปไว้
  `cano-app/assets/icons/` + โลโก้ `cano.png`; `ui/icon.rs` ให้ `icon()` (วาดจาก bytes ตรง,
  multi-color เก็บสีเดิม) และ asset source สำหรับ `img()`

Verify:

- `node gpui/tools/gen-theme.mjs --check` ผ่าน: `tokens.rs` ตรงกับ `styles.css` ทุกตัว (37 สี)
- `cargo test -p cano-app`: theme test (dark spot-check + ธีมอื่น resolve เป็น None), UiSettings
  normalize/round-trip/burst, Workspaces fallback, import test ที่สร้าง LevelDB จำลองของ Electron
  (`ui` = light-retro, `workspace` มีชื่อไทย) แล้วเช็คว่า import เข้า `ui.json`/`workspace.json` ครั้งเดียว
  และ theme ถูก normalize เป็น dark ตามการตัดสินใจ — ผ่านทุกตัว
- `cargo test -p cano-core`: 86 tests ผ่าน (เพิ่ม migrate entries test; แก้ temp copy dir ของ
  LevelDB ให้ unique ต่อการเรียกเพราะ test สองตัวอ่าน DB พร้อมกันแล้วชนกัน)

## Phase 1.3 — Shell (tab bar/workspace/open repo/empty state/feedback/shortcuts) และ 1.4 — Text input (14/12/2026)

ทำแล้ว:

- `state/shortcuts.rs`: port ตาราง `utils/shortcuts.ts` ครบ (customizable 9 ตัว + sync aliases + fixed combos +
  reserved combos + normalize/prune/validate/format ตรงต้นฉบับ) แปลง canonical combo เป็น GPUI keystroke
  (`Ctrl+Shift+ArrowDown` → `ctrl-shift-down`, `Ctrl+\`` → `ctrl-\``)
- `state/feedback.rs`: entity เดียวคุม toast/error dialog/confirm/prompt ตามกฎ Vue (error → dialog เสมอ,
  `notify` ไม่มี type ใช้ keyword inference) พร้อม busy gate และ generation guard สำหรับ auto-dismiss
- `state/repo.rs`: `RepoStore` (tabs, active, watcher → channel → entity update, `open_on_core` rollback
  แบบ Tauri `open_repo`, close แบบ `repo:close` IPC)
- `views/actions.rs`: GPUI actions + bindings ทั้ง customizable (จาก override ใน ui.json), sync aliases และ fixed
  (Ctrl+W, Ctrl+B, zoom, Alt+Enter, terminal tab/pane keys) — handler ของ terminal/fullscreen เป็น stub
  จนถึง Phase 4/6 โดยตั้งใจให้ binding กลืนคีย์ไว้ ไม่ให้ตกไป text input
- `views/app.rs`: tab bar (workspace pill + เมนูสลับ/เพิ่ม workspace, repo tabs + ปุ่มปิดถามยืนยันก่อน,
  ปุ่ม + เปิดเมนู Open/Clone, ปุ่ม Open-in วงกลม), empty state design 7A (โลโก้, การ์ด Open/Clone พร้อม kbd
  คีย์ลัดจริง, แถว Workspace, hint Ctrl+P), โมดัล error/confirm/prompt/clone (clone ใช้ core `git::remotes::clone`
  + auth env แล้วเปิด repo ให้เลย), toast แบบ segmented (kind pill + ข้อความ + action + ปุ่มปิด),
  โมดัล shortcuts แสดงตารางจริงจาก `SHORTCUTS` (Settings/palette เป็น placeholder จน Phase 7),
  watcher → refresh สถานะของ repo ที่ active และนับ `graph_dirty` (Phase 2 ใช้ต่อ)
- `ui/text_input.rs`: single/multiline input ตาม protocol `EntityInputHandler` ของ GPUI (IME ผ่าน
  `replace_and_mark_text_in_range`), selection/clipboard/undo-redo (snapshot), word jump, Home/End รายบรรทัด,
  Ctrl+Home/End ทั้งเอกสาร, read-only, placeholder, scroll ตาม caret (single แนวตั้ง/แนวนอน, multi wrap
  เป็น hard-line + soft-wrap), caret ไม่กะพริบตามกฎข้อ 3.9
- `ui/icon.rs`: เปลี่ยนจาก `svg().data()` เป็น `svg().path()` ผ่าน asset source เพราะ data() ที่ intrinsic
  size เป็นศูนย์ทำให้ icon ไม่แสดง (เจอตอน screenshot empty state — `can't render at a zero size`)

Verify:

- `cargo test` ทั้ง workspace: `cano-app` 18 tests + `cano-core` 86 tests ผ่าน รวม shortcuts table/validation,
  feedback classification, text-input boundary helpers และ GPUI `TestAppContext` tests ของ IME
  (mark → อัปเดต composition ไทย → commit), undo/redo, read-only, `set_value`
- Screenshot (launch จริง): หน้าต่าง GPUI เปิดได้, tab bar + ปุ่ม workspace แสดง, restore session จาก
  `workspace.json` ที่ seed ไว้เปิด repo `D:\code\git-cano` ให้ (log: `reopen` + status exit 0),
  empty state แสดงโลโก้/การ์ดสองใบพร้อม icon และ kbd `Ctrl+O`/`Ctrl+N` ไม่ล้นการ์ด
  (console ของ debug build บังหน้าต่างบางส่วนในการถ่าย และ GPUI log ERROR `0x887A002D`/zero-size
  บางตัวในเครื่องนี้ — หน้าต่างยังวาดและโต้ตอบได้)
- ยังไม่ verify ด้วยมือ: การพิมพ์ไทยผ่าน IME จริงบน Windows (test ระดับ handler ผ่าน แต่ต้องลองพิมพ์จริง
  บนเครื่องที่ตั้ง Thai keyboard — บันทึกเป็นงานค้างปลาย Phase 1), toast ทุกชนิดแบบ visual,
  macOS smoke (ไม่มีเครื่อง Mac ใน session นี้)

## Phase 2 — Graph และ commit view (14/12/2026)

ทำแล้ว:

- `graph/palettes.rs`: ชุดสี lane ธีม dark จาก `lanePalettes.ts` พร้อม test เรื่อง contrast และระยะห่างสีใน OKLab
  (ยกเว้น lane ที่โฟกัสซึ่งตั้งใจให้แยก)
- `graph/geometry.rs`: คำนวณ segment ต่อแถว (vertical/top curve/bottom curve/merge out) จาก edges ของ
  `assign_lanes` ใน core (port ของ `lanes.ts`) และวาดด้วย custom element `LaneRow` (canvas ต่อแถว ไม่ใช่
  canvas เดียวทั้งกราฟ)
- `graph/format.rs`: format วันที่ตาม pattern (`dd/MM/yyyy HH:mm` ฯลฯ) ด้วย chrono (dependency ใหม่
  feature `clock`)
- `RepoStore.graph`: commits + haystack สำหรับค้นหา, details cache แบบ MRU, solo branch, paging
  (`has_more`/`load_more`), `sameLog` กันโหลดซ้ำเมื่อ watcher ยิงแต่ log ไม่เปลี่ยน
- `views/graph.rs`: `uniform_list` แถวสูงสม่ำเสมอ 30px (ต่างจาก Vue ที่แถว chips สูง 48px แบบ two-line —
  uniform_list ต้องใช้ความสูงเดียวทั้งลิสต์ เลยใช้ 30px แถวเดียวและ chip อยู่ในแถว subject),
  ref chips (HEAD solid, local/tag tint, remote outline), avatar วงกลมพร้อมตัวอักษร, คอลัมน์
  author/hash/date วัดความกว้างจาก log ทั้งชุดเหมือน Vue, คีย์บอร์ดขึ้น/ลง/Home/End/PageUp/PageDown,
  search (`Ctrl+F` + ปุ่มแว่นขยาย) พร้อม highlight, solo chip (ตั้ง solo จาก Sidebar ใน Phase 5 ตาม Vue),
  popover ข้อความเต็มแบบ lazy โหลด body เมื่อกาง (วาง popover ไว้ก้นคอลัมน์กราฟแทน anchor ที่แถว —
  ข้อจำกัดของ uniform_list ที่ไม่มี anchor ต่อแถว)
- `views/changes.rs`: commit mode — คลิก commit แล้วโหลด `commit_details` ผ่าน core แสดงผู้แต่ง/วันที่,
  hash chip คัดลอกได้, ข้อความ commit (read-only) และรายการไฟล์พร้อม +count/−count
- ผูกเข้า shell: layout สามคอลัมน์ (sidebar placeholder Phase 5 + graph + แผงขวา), observe repos,
  watcher เหตุการณ์ `.git` → refresh log, restore/tab switch → ensure log โหลด
- icon: `gen-icons.mjs` สแกน `icon("set/name")` ฝั่ง GPUI ด้วย (เดิมสแกนเฉพาะ renderer) ได้ 119 icons
  (รวม `lucide/terminal` ที่ toolbar ใช้แต่ renderer ไม่มี)

Deviations จาก Vue ที่บันทึกไว้:

- แถวสูงสม่ำเสมอ 30px แทน two-line 48px (ดูด้านบน) — commit ที่ไม่มี refs จะเห็นแถวเตี้ยเท่าเดิมพอดี
- popover ข้อความเต็มเลื่อนตามก้นคอลัมน์แทน anchor ที่แถว commit
- คอลัมน์ hash ไม่แสดงเมื่อค่าตั้งค่าเริ่มต้นของ ui.json ที่ seed ไว้ปิดไว้ (พฤติกรรมอ่านค่าตั้งค่าตรงกัน)

Verify:

- `cargo test` ทั้ง workspace: cano-app 28 tests (เพิ่ม 10: palettes/geometry/format/repo graph) และ
  cano-core 87 tests (เพิ่ม deterministic lanes test) ผ่านหมด
- Screenshot แอปจริงกับ repo ทดสอบที่มี branch + merge + tag: กราฟแสดง lane/เส้นโค้ง merge ถูกต้อง,
  chips (tag `v1.0.0`, HEAD `main`, local `feature`) แสดงและอ่านได้, avatar/author/date ครบ,
  คลิกแถวแล้วเลือก commit ได้ (highlight + วงแหวน) และแผงขวาโชว์รายละเอียด commit + ไฟล์,
  `Ctrl+F` เปิดช่องค้นหา พิมพ์ `feature` แล้วกรองเหลือ 2 commits พร้อม highlight และคำนวณ lane ใหม่ตามชุดที่กรอง
- เจอบั๊ก layout ระหว่าง verify: `uniform_list` ใน flex container ได้ bounds สูง 0 (visible range `0..0`)
  แม้ container จะสูงเต็ม — แก้ด้วย `.h_full().w_full()` บน list (flex_1 ไม่ grow ให้ measured list)
  ยืนยันด้วย range callback เป็น `0..9` แล้วภาพกราฟขึ้นจริง
- ยังไม่ verify ด้วยมือ: solo (รอ Sidebar Phase 5), load-more paging กับ repo ใหญ่ (git/git 83k commits
  ยังไม่ได้เปิดใน session นี้), watcher refresh ระดับเวลา (โค้ดต่อไว้แล้ว รอวัดใน Phase 3 พร้อม Changes)

## Phase 3 — Changes และ commit (14/12/2026)

ทำแล้ว:

- `views/changes.rs` เขียนใหม่เป็นสองโหมด: commit mode (เดิมจาก Phase 2, เพิ่มหัว "Committed History"
  + ปุ่มปิดกลับ workdir + หัวกลุ่ม Changed files + tree/flat) และ workdir mode เต็มรูปแบบ:
  กลุ่ม Conflicted/Staged/Unstaged(+untracked รวมตาม Vue) แบ่งตามกฎของ `FilePanel.vue:92-105,198`
  (ไฟล์ MM อยู่ Staged อย่างเดียว), tree/flat (`fileTree.ts` port เป็น Rust พร้อม unit test:
  folder ก่อนไฟล์, นับ recursive, fold แยกชุด changed/all), ปุ่ม stage/unstage ต่อไฟล์และต่อโฟลเดอร์,
  Stage all/Unstage all, Discard ต่อไฟล์/โฟลเดอร์/ทั้งหมดหลัง confirm, Mark resolved,
  กล่อง Ignored (โหลด lazy, ขยายโฟลเดอร์ทีละระดับ พับไว้ก่อน), มุมมอง All files (พับทุกโฟลเดอร์ทุกครั้งที่เข้า view),
  ปุ่ม refresh
- Commit box: ข้อความเดียว (บรรทัดแรกคือ summary) + ตัวนับ 50/72 แบบ soft ตาม Vue, ปุ่ม Commit /
  Commit & Push (disabled เมื่อข้อความว่างหรือไม่มี staged, guard ซ้ำใน handler พร้อม toast เตือน),
  `Ctrl+Enter` ส่ง commit, ปุ่ม Amend เฉพาะตอน rebase หยุดแบบไม่มี conflict,
  draft ถูกล้างเมื่อสลับ repo และหลัง commit สำเร็จ, push พังหลัง commit แล้วขึ้น error dialog
  แบบ "Committed, but push failed: …" (dialog ตัดบรรทัด fatal เป็นหัวข้อตามเดิม)
- Undo: commit ธรรมดา (ไม่ push) ได้ toast Undo ที่ pin (repo, journal id) ไว้ — กด Undo ข้ามการสลับ tab
  ไป undo ที่ repo เดิมผ่าน journal (`AppState.undo`) แล้ว refresh status/log; push ไม่เสนอ Undo ตาม Vue
- AI: ปุ่ม bot + caret เลือกโหมด (Generate Only / Auto Commit / Auto Commit & Push, เก็บใน
  `ui.aiCommitMode`), แสดงชื่อโมเดล, กดระหว่าง generate = cancel (`AiCalls.cancel` ด้วย repo path เป็น key),
  สลับ tab ระหว่าง generate แล้วทิ้งผลพร้อม toast เตือนและไม่ auto-commit (repo pinning ตาม Vue),
  โหมด auto stage-all ของ repo ที่ pin ก่อน commit, error ที่มีคำว่า cancel เป็น warning toast
  แสดงเฉพาะเมื่อตั้งค่า provider+token ไว้ (panel อ่าน config ตอนสร้าง — Settings แก้ทีหลังต้องเปิดแอปใหม่
  จนกว่า Phase 7 จะผูก cache ให้)
- Shell layout: คอลัมน์กราฟได้ความกว้างตายตัวจาก window bounds ลบ panel สองข้างที่รู้ค่า
  (entity ของ child view วัดกว้างตามเนื้อหาใน flex/absolute ของ GPUI 0.3 ทำให้แผงขวาล้นจอที่หน้าต่างเล็ก)

Deviations จาก Vue ที่บันทึกไว้:

- คลิกไฟล์ใน Changes ยังเป็น toast "Diff arrives in Phase 4" (Phase 4 ทำ DiffView แล้วค่อยต่อสาย)
- context menu ของไฟล์/โฟลเดอร์ (Phase 5), solo dimming ของแถว workdir (รอ solo จาก Sidebar Phase 5
  และ core ยังไม่มี listSoloFiles), Continue/Abort merge-rebase flow (Phase 5),
  drag ปรับขนาด summary/ignored box (ค่าจาก settings ใช้ได้, ตัวลากไว้ phase หลัง),
  keyboard navigation ใน file list (Vue มี listbox arrows/←→ พับโฟลเดอร์ — รอบนี้ใช้เมาส์อย่างเดียว),
  การนำทาง diff ด้วย keyboard ก็ยังไม่มี

Verify (ทำด้วยมือบน repo ทดสอบที่ seed สถานะ staged/unstaged/untracked/ignored ไว้):

- Screenshot workdir mode: กลุ่ม Staged/Unstaged แสดงถูก, badge สีตามสถานะ, ปุ่ม +/−/↺,
  ตัวนับ 23/72 ขึ้นเมื่อพิมพ์, ปุ่ม Commit disabled เมื่อข้อความว่างแล้วเปิดใช้เมื่อพิมพ์
- คลิก Stage all → ทุกไฟล์เข้า Staged; พิมพ์ข้อความ + Commit → commit ถูกสร้าง (เห็นในกราฟ),
  ข้อความถูกล้าง, toast "Committed successfully" พร้อมปุ่ม Undo
- Commit & Push โดยไม่มี remote → commit ถูกสร้างและ error dialog ขึ้นแบบ push failed ตามที่ออกแบบ
- คลิก ↺ ที่โฟลเดอร์ → confirm dialog "Discard all changes in folder …?" → Discard → ไฟล์กลับเป็นเวอร์ชัน committed
  และ toast "Changes discarded"
- ยัง verify ด้วยมือไม่ครบ: ปุ่ม + ต่อไฟล์เดี่ยวแบบ pixel-click (automation คลาดเป้าแถวข้างเคียงหลายครั้ง —
  handler ใช้ `run_simple` เส้นเดียวกับ Stage all ที่พิสูจน์แล้ว และ logic การแบ่งกลุ่ม/tree มี unit test),
  ปุ่ม Undo ใน toast (toast แสดงและ pin ถูกต้อง แต่คลิกพลาดเป้าในการทดสอบอัตโนมัติ),
  AI ทั้งสามโหมด (ไม่มี token จริงในเครื่องนี้ — โค้ดต่อกับ `ai::generate_commit_message` ตรง ๆ),
  ignored box และ all-files view (โค้ดพร้อม ยังไม่ได้เปิดดูด้วยตา)
- `cargo test` ทั้ง workspace: cano-app 32 tests + cano-core 87 tests ผ่าน

### Gate วัดผลหลัง Phase 3 (14/12/2026)

วัดด้วย release build (`cargo build --release`) บนเครื่องเดิม (Ryzen 5 4600H) กับ repo `git-cano`
(1,003 commits, หน้าแรก 500 รายการ) วิธีเดียวกันโดยย่อจาก `docs/tauri-benchmark-windows.md`
(RAM = private working set, CPU 100% = 1 core):

| ช่วง | GPUI CPU / RAM | Electron (เอกสารเดิม, repo git/git 83k) |
|---|---|---|
| startup + โหลด graph | — / 70 MB | 2–3% / 152–164 MB |
| idle (พัก 10 วิ) | 1.7% / 70 MB | 1.2–1.6% / 139–145 MB |
| เลื่อน graph (wheel ต่อเนื่อง ~9 วิ) | 2.2% / 71 MB | 2.5–3.4% / 132–140 MB |
| คลิก commit 40 ครั้ง (~5 วิ) | 29.2% / 72 MB | 14–15% / 140–142 MB |

หมายเหตุ: ตัวเลข Electron/Tauri เป็นของ repo git/git (83k commits) ซึ่งไม่มีบนเครื่องนี้รอบนี้
และจังหวะคลิก commit ของเอกสารเดิมช้ากว่า (CPU% จึงเทียบตรง ๆ ไม่ได้ — ของ GPUI คือโหลด details
ติดกัน 40 ครั้งใน 5 วินาที) RAM ของ GPUI ต่ำกว่า Electron ราวครึ่งหนึ่งทุกช่วงและคงที่ไม่กระโดดตอนสลับ/เลื่อน
ตามข้อร้องเรียนเดิมของ Tauri ส่วน CPU ตอนพักและเลื่อนอยู่ระดับเดียวกับ Electron

ตามคำสั่งเจ้าของโปรเจกต์รอบนี้ ("ทำทั้งให้จบได้เลย") จึงไม่หยุดรอตัดสินที่ gate นี้
และไปต่อ Phase 4 ทันที บันทึกตัวเลขไว้เทียบอีกครั้งที่ Phase 9

## Phase 4 — Diff view, preview, blame, file history (14/12/2026)

ทำแล้ว:

- `views/diffplan.rs`: port ของ `diffPlan.ts` ครบ (build_split_plan/split_row_at/build_compare_plan/
  compare_row_at/compare_side_offset) พร้อม fuzz tests ชุดเดิม (mulberry32, reference oracle) ผ่าน
- `views/diff.rs`: DiffView overlay (inline/split/compare, hunk staging, find พร้อม highlight และ
  observer recompute ตอนพิมพ์, toggles headers/wrap/hide-whitespace/full-file, pane heads +
  Copy all + Full width, ปุ่ม Editor/VS Code/Preview/Blame/History), fullscreen Alt+Enter,
  source ครบ Workdir(staged/unstaged)/Commit/Stash
- `views/preview.rs`: FilePreview (markdown subset: headings/lists/tables/code fence/blockquote,
  JSON coloring, Open in browser), `views/blame.rs` (blocks/heat/initials/Show in graph/hash copy),
  `views/history.rs` (lane rail + change bars + This commit/vs working tree), `GraphView::reveal_commit`
- wiring: คลิกไฟล์ใน Changes เปิด diff ตาม source (staged/unstaged/commit/stash), overlay stack
  diff < history < blame < preview ใน `views/app.rs`

Deviations จาก Vue ที่บันทึกไว้:

- ไม่ port syntax highlight (ใช้ plain mono + word marks แบบ prefix/suffix)
- compare ไม่มี wrap/fractional interpolation (scroll บน split rows)
- ไม่มี minimap
- blame lens กลายเป็น Blame modal เปิดจากปุ่มใน DiffView header; history เปิดจาก header เช่นกัน
- รูปใน diff/preview ไม่ decode แสดงผล, ลิงก์ markdown เป็นสีอย่างเดียวคลิกไม่ได้
- ปุ่ม VS Code แสดงเสมอ (core ไม่มี field นั้นใน OpenInTargets)

บั๊กที่เจอและแก้ระหว่าง verify ปลาย Phase 4:

- Stage hunk พัง: ordinal ใน view เป็น 1-based แต่ core `stage_hunks` ใช้ 0-based —
  แปลงที่จุดเรียกฝั่ง UI (แก้ใน diff.rs `stage_hunk`)
- Error dialog ทิ้งข้อความบรรทัดเดียว: title กลายเป็น "Error" และ body ว่าง — port logic
  `parseErrorMessage` (title = บรรทัด `fatal:`/`error:` แรก หรือบรรทัดแรก, strip level prefix ซ้ำ)
  มาใช้ใน `error_dialog_modal`
- icon scanner พลาด icon ที่ส่งเป็น argument (เช่น `lucide/file-text`, `maximize-2`) —
  ขยาย regex ใน gen-icons.mjs ให้จับ string `"set/name"` ทุกตัว และเปลี่ยน maximize-2/minimize-2
  เป็น maximize/minimize ที่มีไฟล์จริง (124 icons)
- คีย์บอร์ดตายเมื่อไม่มี element ไหนถูก focus (ตอน start): GPUI ทิ้ง keydown ทั้งหมด —
  RootView focus ตัวเองในเฟรมแรก (track_focus ที่ app-root) และรับ Escape routing ที่ root
  (ปิด overlay บนสุดทีละตัว preview > blame > history > diff; diff ปิด find ก่อนปิดตัวเอง)
  ส่วน Ctrl+F ให้ RootView route ไป `DiffView::open_find` ผ่าน SearchCommits action
- แถวใน uniform_list (diff/history/blame) หดตามเนื้อหาเพราะไม่มี w_full — เติมให้ทุก row root

Verify (repo ทดสอบ gpui-changes-repo เพิ่ม notes.md/data.json):

- คลิกไฟล์เปิด DiffView ได้ทั้งสามโหมด (inline/split/compare แสดงแถวและพื้นหลังเต็มความกว้าง),
  Stage hunk ใน inline ทำให้ไฟล์เข้า Staged จริง (ยืนยันด้วย git status), find พิมพ์แล้ว highlight
  และนับ 1/1 ถูกต้อง, Escape ปิด diff ได้จาก cold start
- Preview เปิด notes.md แสดง heading/ลิสต์ถูกต้อง, Blame แสดงบล็อกพร้อม author/hash/Show in graph
  (รวมบรรทัด Not Committed Yet), History แสดง commit + diff ของ "This commit"
- `cargo test` ทั้ง workspace: cano-app 41 tests + cano-core 87 tests ผ่าน

## Phase 5 — Sidebar, เมนูทุกชนิด, sync และ ConflictView (14/12/2026)

ทำแล้ว:

- `ui/menu.rs`: ContextMenu แบบ generic (header/labels/danger zone/submenu/swatches/แป้นพิมพ์/
  คลิกนอกปิด) ใช้ร่วมทุกเมนู — RootView ต้อง `observe` entity เมนู ไม่งั้นเมนูที่เปิดจาก entity อื่น
  จะไม่ถูก render เข้า shell (เจอตอน verify: open ทำงานแต่ไม่มีอะไร paint)
- `views/sidebar.rs`: 4 sections (LOCAL/REMOTE/TAGS/STASHES) + search + คีย์บอร์ดลิสต์ + เมนูครบทุกชนิด
  (sync/merge/rebase-stub/create branch·tag/solo/force push/delete/copy), repo data ผ่าน
  `RepoStore.ensure_refs` (branches/tags/stashes/background remote-tags/solo_files) — Sidebar เรียก
  `ensure_refs` ใน render ด้วยเพราะ observe อย่างเดียวไม่พอตอน repo เปิดครั้งแรก
- `views/ops.rs`: `run_git_op` (busy gate/toast/undo pinning ตามแบบ Vue), merge/cherry-pick preflight
  (dirty → confirm สร้าง stash, conflict/Fast-forward/สะอาด → confirm), checkout flow ที่พับ
  local-changes mode จาก `ui.local_changes_mode` เป็น confirm เดียวพร้อมข้อความระบุ mode
- `state/feedback.rs`: Confirm/Prompt actions ชุด Phase 5 และ execution ฝั่ง `app.rs`
  (delete branch/tag/stash, force push, checkout confirmed, merge/cherry-pick แบบ conflict-aware
  ที่จบด้วย warning toast ไม่ใช่ error dialog, revert/reset, create branch/tag/stash prompts)
- tab bar: sync pill (Push/Pull + ahead/behind count) + ปุ่ม Fetch/Stash กลมตาม TabBar.vue ของเดิม
  และ Fetch/Pull/Push shortcut actions ใช้ flow เดียวกัน
- `views/graph.rs`: commit context menu (checkout branch ที่ tip/detached, create branch/tag,
  cherry-pick onto HEAD, revert, reset submenu, copy hash) เปิดด้วยคลิกขวาและ Shift+F10/ContextMenu
- `views/changes.rs`: file context menu ครบ (Explorer/Reveal, history/blame/preview/browser,
  Open in editors, ignored-by แบบ async reopen, Add to .gitignore submenu), คลิกขวาแถว ignored,
  stash view mode, solo dimming, Continue/Abort banner สำหรับ merge/rebase/cherry-pick ที่ค้างอยู่
- `views/conflict.rs`: ConflictView แบบ block-level (ours/output/theirs + navigator 220px,
  Use ours/theirs/both ต่อบล็อก, All <side>, Mark resolved, Save resolved) ย้ายเข้า overlay stack
  และ Alt+Enter fullscreen ทำงานผ่าน chain เดิม

Deviations จาก Vue ที่ตัดสินใจระหว่างทาง:

- ConflictView เป็น block-level picking ไม่มี per-line picking/manual edit;
  binary conflict ใช้ปุ่ม Keep ours/theirs ตรง ๆ
- checkout local-changes เป็น confirm เดียวที่ระบุ mode จาก `ui.local_changes_mode`
  แทน SwitchDialog แบบ segmented
- section drag-resizers และ branch/commit drag-drop ตัดออก (pinned heights ใช้ได้, เมนูมี merge/cherry-pick แทน drag)
- Squash และ Interactive rebase editor เลื่อนไป Phase 7 (เมนู Rebase แสดง toast เตือนไว้ก่อน)

Verify (repo ทดสอบ gpui-p5-repo: conf/dev/main, tag v1.0, bare remote, stash 2 อัน):

- sidebar โหลดครบ 4 sections, เมนู branch เปิดได้, Merge แบบ dirty หยุดที่ confirm
  "stash or commit first" → Create stash prompt → สร้าง stash จริง (stash list +1)
- Merge สะอาดผ่าน preflight confirm → merge commit + toast, Push จาก pill ทำให้ ahead หาย
- Merge แบบ conflict: preflight บอก conflict → warning toast + banner Continue/Abort,
  เปิด ConflictView เลือก theirs → Save resolved (ไฟล์ staged) → Continue → merge commit เสร็จ ไม่มี MERGE_HEAD
- commit menu และ file menu เปิดจากคลิกขวาแสดงครบทุกกลุ่ม, stash view เปิดจากแถว stash ได้,
  mini rail (sidebarMini=true) แสดง rail 64px ถูกต้อง, double-click checkout แบบ stash mode
  สลับ branch + นำ dirty กลับมาด้วย (stash ชั่วคราวถูก pop สะอาด)
- หมายเหตุ automation: SendKeys แบบ Ctrl+อักษรไม่เข้า GPUI keybinding ใน harness นี้
  (Ctrl+B/F/W ไม่ยิง action) — เป็นข้อจำกัดของตัวขับทดสอบ ไม่ใช่เส้นทางโค้ด (Enter ใน prompt ยิงได้ปกติ)
- `cargo test` ทั้ง workspace: cano-app 41 tests + cano-core 87 tests ผ่าน

## Phase 6 — Terminal panel (14/12/2026)

ทำแล้ว:

- crate ใหม่ `gpui/crates/cano-term`: `session` (PTY ของ cano-core ป้อน `alacritty_terminal`
  ผ่าน raw-bytes callback ใหม่ `Terminals::create_raw`/`write_bytes` ใน cano-core — ไม่แตะ
  พฤติกรรม Emit แบบ JSON เดิมของ Tauri) และ `element` (custom GPUI element วาดกริดเอง:
  shape line ต่อแถว, background quad ต่อ segment, cursor block ตันไม่กะพริบ, วัด cell จากฟอนต์
  ใน prepaint และ resize grid+PTY ตาม bounds จริง)
- `cano-app`: `state/terminal.rs` (TerminalsStore — tabs ต่อ repo ใน memory, ไม่ persist,
  shell ไม่ spawn จนเปิด panel), `views/terminal_view.rs` (pane ต่อแท็บ: wake loop หน่วง 8ms
  รวม paint, คีย์→escape encoding ครบชุด, IME commit ส่งตัวอักษรเข้า PTY, selection ลากคลุม +
  copy/paste ตามกฎ terminalCopy (Ctrl+C มี selection = copy ไม่งั้น ^C, bracketed paste),
  wheel scroll scrollback, "Starting shell…" ระหว่าง ConPTY ถือหน้าจอแรก),
  `views/terminal_panel.rs` (header: tab pills + ปิดรายแท็บหลัง confirm, ปุ่ม + ตาม cap,
  A−/A+, hide/maximize/✕, splitter ลากปรับความสูง 120..window-66)
- wiring: ปุ่ม terminal ใน graph toolbar (toggle ธรรมดา + badge จำนวน shell + glyph เขียวเมื่อมี shell
  รอดอยู่), Ctrl+` gesture (spawn/โฟกัส/ซ่อนตาม focus), Ctrl+T/Tab/Shift+Tab/Alt+R/Alt+F4 เฉพาะตอน
  focus ใน panel, Ctrl+W ปิดแท็บ terminal เมื่อ focus ใน panel (confirm เดียวกับ ✕ ของแท็บ),
  Ctrl+B คืนให้ shell เมื่อ focus ใน panel, Alt+Enter สลับ full height เมื่อ focus ใน panel
  (นอกนั้นเป็น fullscreen ของ overlay ตามเดิม), dispose_all ตอนแอปปิดผ่าน `cx.on_app_quit`

Deviations จาก Vue ที่ตัดสินใจระหว่างทาง:

- **ไม่มี split panes** ในรอบนี้ (แท็บละ pane เดียว; Alt+ลูกศรและ drag แบ่ง pane เลื่อนไปเป็นงานแยก)
- ไม่มี drag เรียงแท็บ, ไม่มี IME composition preview ในกริด (commit อย่างเดียว — ตัวอักษรไทย
  ที่ commit แล้วแสดงผลถูกต้อง), ไม่มี TUI mouse reporting (คลิกใช้ทำ selection อย่างเดียว),
  ไม่มีลิงก์คลิก/OSC8, ไม่มี block-art/rail painting แบบ Vue (ก้อนอักขระวาดเป็น glyph ตรง ๆ),
  รูป Sixel/iTerm ตัดตามการตัดสินใจเดิม
- terminal background รองรับ theme/soft/paper/custom แล้วในระดับสีพื้น+ink แต่ยังไม่มี color picker ใน Settings (Phase 7)

Verify (repo ทดสอบ gpui-p5-repo):

- เปิด panel จากปุ่ม graph: pwsh 1 ขึ้น, prompt จริง, พิมพ์ `whoami` ได้ output จริง + prompt ใหม่,
  cursor อยู่ท้าย prompt ถูกต้อง (map Line ของ alacritty ผ่าน unit dump: Line(0)=บรรทัดบนสุด)
- ไทย: `echo สวัสดี น้ำที่นี่ จำ กิ๊ก ปู่ ฤๅษี` พิมพ์และแสดงผลถูกต้องทั้งบรรทัดคำสั่งและ output
  (`echo` ไฮไลต์เหลืองตาม PSReadLine ปกติ)
- แท็บที่สองด้วยปุ่ม +, badge บนปุ่ม graph เป็น 2, ขยายเต็มจอใต้ tab bar ได้, hide แล้วเปิดใหม่ด้วย
  ปุ่ม graph ได้ shell เดิมและหน้าจอเดิมอยู่ครบ
- บั๊กที่เจอและแก้ระหว่างทาง: ตัวอักษรพิมพ์ธรรมดาไม่ผ่าน keydown ใน GPUI 0.3 (ต้องลงทะเบียน
  `ElementInputHandler` ใน paint ของ element เหมือน TextInput), focus() ใน mouse_down ทำให้
  คีย์ตาย (GPUI auto-blur ทับ) — ย้ายไป focus ใน mouse_up
- `cargo test` ทั้ง workspace: cano-app 41 tests + cano-core 87 tests ผ่าน

## Phase 7 — Settings, palette, advanced modals (14/12/2026)

ทำแล้ว:

- `views/settings.rs` — SettingsModal ครบ 6 แท็บ (General/Appearance/Remotes+Auth/AI/Terminal/
  Shortcuts recording) + `TextInput.password` masking สำหรับ token fields; sidebar gear ส่งแท็บถูกตัว
  (ล่าง=General, remote header=Remotes, rail=General); ปุ่ม "What's new" ในแถว Updates เปิด ChangelogModal
- `views/graph_settings.rs` — GraphSettingsModal; `views/reflog.rs` — ReflogModal (group ตามวัน,
  filter All/Commits/Checkouts/Resets, Restore → confirm mixed reset ผ่าน `ConfirmAction::ResetTo`)
- `views/squash.rs` — SquashModal (ต่อจาก commit context menu "Squash N commits…", ใช้ `squash_plan`/
  `squash_commits` ใน cano-core merge) — verify จริง: squash 4 commits เหลือ 2 (second รวม third+fourth) บน repo ทดสอบเส้นตรง
- `views/palette.rs` — CommandPalette (ค้น + Enter รัน action) — verify: พิมพ์ "bran" กรองรายการได้
  (บั๊กที่เจอ: field row ไม่มี `h_full` ทำให้ TextInput ยุบเป็น 0px — text มองไม่เห็นแต่พิมพ์เข้าและกรองได้;
  แก้ให้ field_row และ wrapper เป็น `h_full`)
- `views/rebase.rs` — RebaseEditor (plan `base..HEAD` จาก `rebase_plan`, command chip วน
  pick→reword→squash→fixup→edit→drop เมื่อคลิก, message แก้ไขได้สำหรับ reword/squash, ปุ่ม ↑↓,
  preview ผลลัพธ์แบบสองคอลัมน์ PLAN/RESULT จาก port ของ `previewRebase`, guard orphan squash/fixup,
  รันจริงผ่าน `start_interactive_rebase` + headless `--git-cano-rebase-editor`) — ต่อสายจากเมนู
  branch "Rebase onto this…" ใน sidebar (แทน toast stub เดิม) — verify: เปิดจากเมนู branch dev บน
  repo ทดสอบ แสดง 3 commits → 3 พร้อมรายการถูกต้อง
- `views/changelog.rs` — ChangelogModal แบบอ่านอย่างเดียว: fetch GitHub Releases (ไม่ใช้
  `/releases/latest`), กรอง major ตรงกับเวอร์ชันที่รัน (`releasesForApp` port), `compareVersions` port,
  parse release notes แบบ plain text (`parseReleaseNotes`/`stripMarkdown` port), ปุ่ม Download เป็น
  toast stub รอ Phase 8; auto-open เมื่อ `lastSeenVersion` ไม่ว่างและต่างจากเวอร์ชันปัจจุบัน (fresh
  install ไม่เปิด) — verify: ตั้ง lastSeenVersion=2.9.0 แล้วเปิดแอปได้ modal "No 3.x releases yet."
  (ถูกต้อง: ยังไม่มี release v3.x จริง) และ lastSeenVersion ถูกบันทึกเป็น 3.0.0
- TEMP-DEBUG env `GIT_CANO_OPEN_MODAL` ใน `views/app.rs` ถูกลบออกแล้วหลัง verify ครบ

Deviations จาก Vue ที่ตัดสินใจระหว่างทาง:

- ไม่มี theme picker (dark only ตามคำสั่งเจ้าของ), ไม่มีแถว CPU/GPU rendering
- ไม่มี font-installed detection (preset chips ไม่มี dot วัดจริง — dot แสดงตาม active), custom font ใช้
  ปุ่ม Apply แทน Enter/blur commit
- model picker เป็น list แสดงตลอดแทน dropdown on-focus
- ~~shortcut rebind เป็นแบบ append binding~~ — แก้แล้ว (ดู `docs/gpui-parity.md`)
- palette list render ตรง ๆ ไม่ virtualize
- cross-workspace repo pick ลงที่ active tab ของ session ที่ restore (pending_activate_path)

Verify:

- Settings ทั้ง 6 แท็บ screenshot ผ่านครบ, palette พิมพ์กรองได้, Squash รันจริงสำเร็จ (ดูประวัติ repo),
  RebaseEditor เปิดและแสดง plan ถูกต้อง, Reflog render กลุ่มตามวันถูกต้อง + ปุ่ม Restore ครบทุกแถว
- Reflog Restore click-through ยัง verify ด้วย automation ไม่ได้: Ctrl+P ผ่าน SendKeys ไม่เข้า GPUI
  keybinding ใน harness นี้ (เช่นเดียวกับ Ctrl+B/F/W ใน Phase 5) — โค้ด Restore ไปทาง confirm
  `ResetTo` เดียวกับ reset flow ที่ verify แล้วใน Phase 5
- `cargo test` ทั้ง workspace: cano-app 41 tests + cano-core 87 tests ผ่าน (รันล่าสุดหลังต่อสาย Changelog)

## Phase 8 — Release: in-app update + packaging (14/12/2026)

decisions จากเจ้าของ (ดู `docs/gpui.md` Phase 8): NSIS เขียนเอง, identity เดิม,
minisign keypair ใหม่, release แรกเป็น prerelease, อนุมัติ `minisign-verify` +
`embed-resource`, macOS pipeline เผื่อไว้

ทำแล้ว:

- `state/updater.rs` — UpdaterStore: check (release list → `releasesForApp` กรอง major 3,
  silent ตอนเปิดแอป +30s แล้วทุก `updateCheckHours`, manual จาก Settings → "Check now"),
  download asset `git-cano-<ver>-setup.exe` + `.sig` แบบ streaming มี progress,
  verify ลายเซ็น minisign (Ed25519) ด้วย public key ที่ฝังตอน build (`CANO_UPDATER_PUBKEY`),
  install แบบ silent แล้ว quit (NSIS `/S`); `can_auto` = Windows + release + มี pubkey
  เท่านั้น ที่เหลือเปิดหน้า release ในเบราว์เซอร์ (กติกาเดียวกับ Tauri shell)
- UI: ปุ่มเขียวในแถวล่าง sidebar (available → download, downloading → `%`, downloaded →
  install & restart, ไอคอนเดียวกับ Vue), ปุ่มใน footer ของ Changelog ต่อกับ updater
  (Download update → Downloading n% → Install & restart), Settings "Check now" ใช้ได้จริง
- `cano-app/build.rs` + `git-cano.rc` — ฝังไอคอน `build/icons/cano.ico` ใน exe
- `examples/sign_update.rs` — เครื่องมือ gen/sign/verify ของ packaging (ไม่ ship ในแอป)
- keypair จริง: สร้างที่ `%TEMP%\opencode\gpui-signing\` (minisign.key + sign-password.txt
  อยู่นอก repo — **ต้องย้ายไปเก็บที่ปลอดภัยกว่านี้ก่อน public release จริง** เพราะ public key
  ที่ฝังในแอปผูกกับคู่นี้ถาวร)
- `gpui/packaging/git-cano.nsi` — installer per-user (`%LOCALAPPDATA%\Programs\Git Cano`),
  shortcut Start Menu/Desktop, uninstaller + ARP entry, `Sleep 2000` ตอนเริ่มติดตั้งรอแอปเดิมออกจาก updater
- `gpui/scripts/build-win.ps1` (release build → NSIS → sign, `gpui/release/git-cano-<ver>-setup.exe[.sig]`),
  `gpui/scripts/publish-release.ps1` (สร้าง **prerelease** + อัปโหลด asset ผ่าน REST API,
  token ไม่พิมพ์ออกจอ), `gpui/scripts/build-mac.sh` (`.app` + `.dmg` arm64 — ยังไม่ได้รันบนเครื่องจริง)

จุดที่ต้องรู้เรื่องเวอร์ชัน: `releasesForApp` (port จาก Vue) กรอง GitHub prerelease ทิ้ง
สำหรับ build ที่เวอร์ชันไม่มี `-` — ลอง publish `v3.0.0` เป็น prerelease แล้วแอป 3.0.0 มองไม่เห็น
(verify ด้วยตา: ปุ่มอัปเดตไม่ขึ้น) จึงเปลี่ยนสาย preview เป็นเวอร์ชัน beta:
`v3.0.0-beta.1` → `v3.0.1-beta.1` (publish เป็น prerelease ทั้งคู่, **latest ยังเป็น v1.9.17**)
release เต็มตัวแรกของสาย 3.x (ไม่มี `-beta`) จะกลายเป็น latest ของ repo ทันที — ต้องเคลียร์
เรื่อง Electron 1.x ที่ poll `/releases/latest` ก่อนวันนั้น

Verify:

- installer 4.3 MB ติดตั้งแบบ `/S` ได้ (exit 0, ARP DisplayVersion ตรง), uninstall `/S` ลบไฟล์ +
  registry สะอาด, ติดตั้งกลับได้
- ลายเซ็น: `sign_update verify` ตรวจ setup.exe ทั้งสองเวอร์ชันผ่าน
- **update จริงครบวงจร:** ติดตั้ง 3.0.0-beta.1 → เปิดแอป (ปุ่มเขียวขึ้นหลัง silent check) →
  Changelog "Download update" → log `download requested (can_auto=true)` →
  `download verified` → คลิก Install & restart → log `installing update from ...` →
  แอปปิด, NSIS ติดตั้งทับ, `DisplayVersion = 3.0.1-beta.1`
- log อยู่ที่เดิม (`logs/git-cano.log`, 7 วัน/5 MB ใน `cano-core/src/logger.rs` ไม่ได้แตะ)
- บั๊ก packaging ที่เจอและแก้: VIProductVersion รับ suffix `-beta` ไม่ได้ (ตัดทิ้งเหลือ 4 ส่วนตัวเลข),
  curl config ใน publish อ่าน backslash เป็น escape (ใช้ `/`), pwsh กิน `?name` หลังตัวแปรในสตริง
  (`${uploadUrl}?name=...`), `.ps1` ห้ามมี em-dash (PS 5.1 อ่าน UTF-8 ไม่มี BOM เพี้ยน)
- `cargo test` ทั้ง workspace: cano-app 43 tests (เพิ่ม compareVersions/releasesForApp 2 ตัว) +
  cano-core 87 tests ผ่าน

## Phase 9 — วัดผลรวม (14/12/2026)

วิธีวัด: เครื่องเดิมกับ `docs/tauri-benchmark-windows.md` (Ryzen 5 4600H, RAM 16 GB),
เปิด 3 repo (git/git 83,264 commits โคลนใหม่ที่ไดรฟ์ C, git-cano, gpui-p5-repo)
ลำดับขั้นเดียวกับรอบ Electron/Tauri (startup 15s → idle 15s → scroll graph 25 ครั้ง →
commit 40 ครั้ง → สลับ tab 9 ครั้ง → terminal output หนัก → พัก 15s + 15s)
CPU 100% = 1 core, RAM = private working set ของ process แอป

- **GPUI** วัดสดด้วย sampler ของตัวเอง (เก็บ CPU time + PrivateMemorySize64 ของ
  process แอปทุก 500ms) ขับ UI ด้วยเมาส์/คีย์บอร์ดสังเคราะห์แบบ harness เดิม
  (ไม่มี CDP สำหรับ GPUI) — 3 รอบ ตัวเลขแกว่งน้อย ยกเว้น idle CPU
- **Electron** คอลัมน์ช่วงทั่วไปใช้ตารางเดิม 11/12/2026 (1.9.16; binary ปัจจุบัน 1.9.17
  ต่างกัน patch เดียว) ส่วน terminal วัดสดวันนี้ด้วย `spikes/gpui-term/bench.ps1 -Mode electron`
- **Tauri** ใช้ตารางเดิมหลังแก้ 11/12/2026 — ลองวัดสดวันนี้ workload จบในตัว driver 107s
  แต่ตัว sampler ของ bench.ps1 ค้างวนลูป (CPU ของตัว sampler เองพุ่ง) จนไม่มี CSV สรุป
  binary ปัจจุบัน build 13/12 22:09 (ใหม่กว่าที่วัด 11/12 เล็กน้อย) จึงถือว่าตัวเลขเดิมเป็นค่าประมาณ

| ช่วง | Electron CPU / RAM | Tauri CPU / RAM | GPUI CPU / RAM |
|---|---|---|---|
| เปิดแอปแล้วรอ 15 วินาที (โหลด 3 repo) | 2–3% / 152–164 MB | 2.5–3.9% / 137–140 MB | 0.9–1.9% / 50–59 MB |
| idle | 1.2–1.6% / 139–145 MB | 1.2–2.0% / 126–130 MB | 0.9–3.4% / 50–55 MB |
| เลื่อน graph ×25 | 2.5–3.4% / 132–140 MB | 3.4–6.6% / 120–128 MB | 0.8–2.3% / 50–52 MB |
| คลิก/เลื่อน commit ×40 | 14–15% / 140–142 MB | 16–19% / 126–133 MB | 18–20% / 52–55 MB |
| สลับ tab ×9 | 91–94% / 186–188 MB | 87–99% / 162–275 MB | 14–17% / 53–77 MB (peak ตอนสลับ) |
| เปิด terminal | 15–16% / 183–187 MB | 17–20% / 159–264 MB | (รวมในแถวถัดไป) |

Terminal ตอน output หนัก — คนละ workload กันเล็กน้อย ระบุใต้ตาราง:

| | Electron (สด 14/12, bench.ps1: git-cano log ×20 ผ่าน cmd) | Tauri (11/12 หลังแก้) | GPUI (git-git `log --stat -n 40000`, 142,925 บรรทัด) |
|---|---|---|---|
| CPU ระหว่าง output | avg 183% (peak 242%) | 170–176% | avg 1.2–4.5% (peak ~31%) |
| เวลาจนจบ | 69 วินาที | 139 วินาที | ~36–45 วินาที (raw git อย่างเดียว 36s) |
| RAM สูงสุด | 314 MB | 655–703 MB | ~71 MB |
| RAM หลังจบ +20s | 164 MB | 282–305 MB (+15s) | ~68 MB (ค้างที่ scrollback bound) |
| CPU ตอนพัก focus ที่ terminal | (Electron 6.0–6.4% ในตารางเดิม) | 8.4–11.5% | 1–3% |

หมายเหตุ workload ของ GPUI แถว terminal เป็น `git log -n 40000` บน git/git ครั้งเดียว
ส่วน Electron/Tauri เป็น log ของ repo git-cano วน 20 รอบผ่าน harness เดิม — ตัวเลข
"เวลาจนจบ" จึงเทียบตรง ๆ ไม่ได้ แต่ CPU/RAM ของ process แอปเทียบกันได้
(Generation ของ git เองกิน CPU นอก process แอปทั้งสามตัว ไม่ได้นับในตาราง)

ขนาดติดตั้ง: GPUI setup.exe 4.1 MB, Tauri 3.6 MB, Electron 121 MB

ข้อสังเกต:

- RAM ของ GPUI นิ่งที่ ~50 MB ทุกช่วงเพราะไม่มี Chromium/WebView2 เลย — ต่ำกว่า
  Electron ราว 3 เท่า และต่ำกว่า Tauri บน Windows ราว 2.5 เท่า
- สลับ tab คือจุดที่ GPUI ชนะขาด (14–17% เทียบ 87–99%) เพราะ graph ของแต่ละ tab ถูก cache ไว้
  และวาดเฉพาะแถวที่เห็น ส่วน commit ×40 สูสีกับอีกสองตัว (งานโหลดรายละเอียด commit จริงเหมือนกัน)
- terminal: GPUI วาดเฉพาะบรรทัดใน viewport (grid ของ alacritty) และ scrollback มีเพดาน
  จึงไม่โตตาม output — ตรงข้ามกับ xterm.js ที่วาดทุกบรรทัดที่ไหลผ่าน
- ระหว่างวัดเจอว่า graph ของ git/git กว้างจนหัวข้อ commit หล่นขอบจอ (lane ไม่มีเพดาน)
  เป็นอาการเดียวกับที่บันทึกไว้ใน `tauri-benchmark-windows.md` ตั้งแต่รอบก่อน — ยังไม่แก้
- `cargo test` ทั้ง workspace: cano-app 43 + cano-core 87 ผ่าน (รันล่าสุดหลัง Phase 9)

## UI parity กับ Electron 1.9.18 (18/12/2026)

ปรับหน้าตา GPUI (dark only) ให้เหมือน Electron ตามแผนที่ตกลง ทำครบ Phase 0–4 ของงาน UI

การตัดสินใจ:

- **merge `main` เข้า `gpui` โดยตรง** (commit `71f783b` "Merge branch `main` into `gpui`") แทนกฎ
  `main → tauri → gpui` ในเอกสาร — เจ้าของโปรเจกต์อนุมัติ (ได้ busy ring, tab drag reorder,
  release 1.9.18 เข้ามาใน branch `gpui`)
- ใช้ token จาก `styles.css` ผ่าน `gpui/tools/gen-theme.mjs` เท่านั้น (ไม่พิมพ์สีมือ) — `--check` ผ่าน;
  ผูก token ที่ยังไม่มี view ใช้ (`glass_*`, `conflict_*`, `diff_inline_bg`, `focus_offset`) ด้วย
  `#[allow(dead_code)]` บน `Theme` พร้อมคอมเมนต์เหตุผล
- ไม่ใช้ `gpui-kit`/`gpui-component` — ปรับ view เองตาม CSS; CSS ที่ GPUI ทำไม่ได้บันทึกใน
  `docs/gpui-parity.md`

ทำแล้ว:

- Phase 1 — shell: `.app` padding 6, tab bar 48, การ์ด radius 12 + border `line_soft` +
  shadow `0 3 14`, splitter 6px hover teal, empty state/toasts/loading/busy ring และ modal
  overlay geometry; terminal overlay เป็นการ์ดเดียวกับการ์ดอื่น
- Phase 2 — sidebar/graph/changes: mini rail 64px + toolbar ค้นหาแบบ pill + section/row pills +
  bottom bar; graph header 38px (count, solo chip, ช่องค้นหา, ปุ่ม icon 24px), แถว 28px พร้อม
  lane band tint, popover; changes heading icon teal + file-view-controls pill, group header 30px
  แบบ flat, file/dir row pill 26px, badge/spacer, commit box ใหม่ (MESSAGE pill, textarea
  `surface_0`, summary counter, commit-group pill + AI pill, merge-actions Continue/Abort) และ
  โหมด stash/commit เป็น details mode แบบ green header + commit totals + readonly commit box
  (meta pills + dashed textarea, placeholder "No commit message")
- Phase 4 — overlay/modals: diff (header 38px, segmented pill ชนิดข้อความ/ไอคอน, display options,
  find pill + change nav, pane heads OLD/NEW + ปุ่ม icon copy/full width, overlay offsets 6px),
  preview (หัว "Preview" + file chip + source + action pill), blame/history (file chip teal +
  action pill; history mode pill เขียว), conflict (header pills/chip ส้ม), settings (nav
  `surface_0` + ไอคอน + title, pane header เป็นชื่อแท็บ + description + ปุ่มปิดแดง, primitives
  segmented/switch/row/card/footer ใหม่ทั้ง 6 แท็บ, "What's new" ย้ายมา nav footer), graph settings,
  reflog/squash/rebase/changelog header/card, palette (field pill, section chip, item 32px,
  active tint, detail bar), context menu (`surface_2`, radius 12, `line_soft`, shadow), text input
  placeholder `text_muted`, terminal panel (header 47px, tab 30px active teal tint, branch chip,
  A−/A+ pill, actions pill, ปุ่ม + 30px), toast/confirm/prompt/error ตาม Phase 1

Verify:

- `cargo build` ผ่านโดยไม่มี warning; `cargo test --workspace` ผ่าน: cano-app 58, cano-core 87
- screenshot 1400×900 เทียบกับ Electron (อ้างอิงใน `parity-shots`): main, diff inline/split,
  settings (General/Appearance/Shortcuts/Terminal), terminal — โครงสร้าง/ระยะ/สีตรงกับ CSS
  (ต่างเฉพาะการ render ตัวอักษร DirectWrite และไอคอน SVG ที่ใช้ mask/filter)
- idle CPU วัดด้วย sampler เดียวกัน: 0.16% ของ 12 logical cores (~1.9% ของ 1 core), RAM 65 MB —
  ใกล้เคียง Phase 9 เดิม (0.9–3.4% ของ 1 core)
- ยังไม่ได้ถ่าย screenshot ของ palette ผ่าน automation: SendKeys `Ctrl+P` ไม่เข้า GPUI
  keybinding (ข้อจำกัด harness เดิมใน Phase 5/7) — โค้ดผ่าน compile และใช้ CSS เดียวกับส่วนอื่น

ข้อจำกัดที่ยอมรับ (รายละเอียดใน `docs/gpui-parity.md`): backdrop-filter, filter, mask,
radial-gradient, CSS transition/animation (GPUI ไม่มี — และห้าม animation ตอน idle อยู่แล้ว),
`color-mix()` (ใช้ `theme::mix`/`theme::tint`), `text-box: trim-both`, `:focus-within`
(กรอบ teal ของ terminal ตอนโฟกัส), ฟอนต์/metric ของ DirectWrite และ SVG filter/mask
(ไอคอน VS Code แสดงสีจาง)

### ตรวจซ้ำทุก overlay + 1000×600 (18/12/2026)

ถ่าย screenshot GPUI เทียบ Electron ครบทุกหน้าจอที่ค้าง: 1000×600 (main, settings),
palette, preview, blame, history, conflict, reflog, squash, rebase, changelog, graph settings
(ฝั่ง Electron ถ่ายใหม่ด้วย `capture-electron-extra.mjs`; fixture conflict/rebase อยู่ใน temp)

แก้ส่วนที่ยังต่าง:

- **Graph**: ซ่อนคอลัมน์ author/hash/date เมื่อคอลัมน์กลางแคบกว่า 560 px (Electron ใช้แถว
  `min-width: 590px` แล้วเลื่อนแนวนอน — GPUI ปิดคอลัมน์แทนไม่ให้ทับ subject); subject มี `min_w(0)`
- **Diff**: toolbar ตัดเป็น 2 แถวเมื่อ overlay แคบกว่า 900 px (เหมือน flex-wrap ของ Electron);
  การ์ด overlay ทุกตัวมี `overflow_hidden`; source chip ใช้ข้อความแบบ Electron
  (`staged` / `working directory` / `abc1234 · commit` / `abc1234 · stash`) และ stash pane
  ด้านขวาเป็น `stash abc1234`
- **Preview**: source label `working tree` / `commit abc1234` / `stash abc1234`;
  markdown `.md-preview` กว้างสูงสุด 860 px จัดกลาง, bullet อยู่บรรทัดเดียวกับข้อความ,
  h1 24 px; padding body 16/20/32
- **Blame**: โครงสร้างใหม่ตาม CSS — heat stripe 4 px, gutter 116 px (initial circle 18 px
  แบบ tint 18% + age), เลขบรรทัด 40 px ชิดขวา, code คอลัมน์เดียวกันทุกบรรทัด, legend
  older/newer dots ใน header, hash copy + Show in graph เป็น hover chips (แทน hover card)
- **History**: header `History of` + file chip + count + scope pill + action pill; body เป็น
  2 คอลัมน์ (list 38% / diff ที่เหลือ), row เป็นการ์ดกับ rail/node แบบ Electron, diff head
  แสดง hash + scope, พื้น diff `diff_bg`; `ROW_H` 48 px
- **Reflog**: header icon วงกลมฟ้า + title/subtitle, filter pill พอดีเนื้อหา + toolbar
  border, dirty warning banner, row 40 px chip กลมสีตาม kind, action สี + message,
  hash mono ธรรมดา, เวลา 12 ชั่วโมง, current/Restore กว้าง 84 px (primary `teal_dark`,
  ลด opacity เมื่อ dirty); day label เป็นชื่อวันตัวพิมพ์ใหญ่
- **Graph settings**: ซ้าย 250 px แบบ flat (Graph/Message ล็อก, Author/Hash/Date switch),
  date preset เป็นการ์ดมี sample date, preview เป็นตารางมี header, lane tiles แนวนอน,
  footer มี Reset to defaults, ความสูง `min(84vh, 610)`; Preview row พื้นเรียบ
- **Squash**: กว้าง 560 px ดีไซน์ Before/After — header มี Onto `[branch] hash · every commit...`,
  การ์ด BEFORE (เรียงใหม่สุดก่อน) + ลูกศร + การ์ด AFTER ม่วง, message box 64 px,
  hint เขียว/ส้มตาม dirty, ปุ่ม Cancel/primary
- **Changelog**: 740×500 สองคอลัมน์ (nav 190 px `surface_0` + title, detail + footer ในคอลัมน์
  ขวา), ปุ่มปิดลอยมุมขวาบน, footer มี View on GitHub / Close, release note เป็นจุดสีตามกลุ่ม
- **Rebase**: กว้าง 800 px สูงตามจำนวนแถว (cap 84vh), pane 1.3fr/1fr, result พื้น `surface_0`
  + rail dots, command pills ตามสี CSS (pick เทา, reword ฟ้า, squash ม่วง, fixup ส้ม,
  edit เขียว, drop แดง), footer hint + ปุ่ม base/primary
- **Conflict**: ใช้ชื่อ branch (`main`, `side`) แทน `HEAD` ใน label/ปุ่ม (OURS main, Use main,
  All main)
- **Palette**: accent ไอคอน Pull ฟ้า / Push เขียว / Fetch ส้ม
- ตรวจด้วย env ชั่วคราว `GIT_CANO_DEBUG_MODAL` แล้วลบออกจาก `app.rs` ก่อนสรุป (ไม่มี hook ค้าง)

Verify:

- `gen-theme.mjs --check` ผ่าน (`tokens.rs matches styles.css`)
- `cargo build` ผ่านไม่มี warning; `cargo test --workspace` ผ่าน: cano-app 58, cano-core 87
- screenshot ชุดนี้เก็บใน `parity-shots` ของเครื่อง (ไม่ commit): `gpui-1000x600-main.png`,
  `gpui-1000x600-settings.png`, `electron-*-1000x600.png`, `gpui-{palette,reflog,graph-settings,
  squash,changelog,preview,blame,history,conflict,rebase}.png` เทียบ `electron-*` ชุดเดียวกัน

ยังต่างจาก Electron (ยอมรับ):

- **ConflictView** ยังเลือกได้ระดับ block (ไม่ใช่ per-line) ไม่มี manual output edit
  (ปุ่ม Edit manually แจ้งว่าไม่มีใน build นี้) และ splitter ปรับความสูง OUTPUT ยังลากไม่ได้
- ไอคอน SVG ที่ใช้ filter/mask (เช่น VS Code) แสดงสีจาง, ไม่มี `backdrop-filter/filter/mask`,
  `:focus-within`, CSS transition ตามข้อจำกัดเดิม

### ปิดส่วนต่าง ConflictView + REFRESH และหลักฐาน 1000×600 (18/12/2026)

- **ConflictView** (`views/conflict.rs`): เปลี่ยนเป็นเลย์เอาต์ Electron — OURS | THEIRS ด้านบน,
  splitter 7 px, OUTPUT ด้านล่าง (ความสูงจาก `ui.conflict_output_height`), navigator 220 px ขวา
  (CONFLICTS + progress + row 44 px เลขกลม/range/sizes/chip + WHOLE FILE/All), header path กิน
  พื้นที่ + Conflict pill + nav pill `1 / 1` + actions pill, footer 52 px
  Reset / Edit manually / `resolved of N resolved` / hint / Save & resolve; hunk banner 26 px
  พร้อมปุ่ม Use/Using, checkbox, แถบสี 2 px ตาม side, gap card 64 px ใน OUTPUT พร้อม segmented
  ปุ่ม main/Both/side; source labels ใช้ชื่อ branch (`main`, `side`); Mark resolved อยู่ header
  เฉพาะกรณีไม่มี conflict markers ตาม Electron
- **Settings → General → REFRESH**: เปลี่ยน label เป็นนาที `3m 5m 10m 15m 20m 24m 30m`
  ตรง Electron; ค่าใน `ui.json` เป็น option ชุดเดิม (3..30) จึงรองรับค่าเดิมได้โดยไม่ต้อง
  migrate — เพิ่ม unit test `refresh_interval_keeps_existing_option_values`
- **หลักฐาน 1000×600**: `gpui-1000x600-main.png`, `gpui-1000x600-diff.png`,
  `gpui-1000x600-settings.png`, `gpui-preview-1000x600.png`, `gpui-conflict.png` เทียบกับ
  `electron-main-1000x600.png`, `electron-diff-1000x600.png`,
  `electron-settings-general-1000x600.png`, `electron-preview-1000x600.png`,
  `electron-conflict.png` (Electron ถ่ายใหม่ด้วย `capture-electron-extra.mjs` โหมด `size`
  ที่เพิ่ม preview) — diff toolbar ตัด 2 แถวตรง Electron, preview/conflict layout ตรง;
  ไฟล์เก็บใน `parity-shots` (temp ไม่ commit)
- Verify: `gen-theme.mjs --check` ผ่าน (`tokens.rs matches styles.css`), `cargo build` ไม่มี
  warning, `cargo test --workspace` ผ่าน: cano-app 59, cano-core 87
- Gate ของ branch `gpui` ใช้ `cargo build` + `cargo test --workspace` + `gen-theme.mjs --check`
  (ไม่ใช้ `pnpm test` ของ Electron ซึ่งไม่ตรวจ Rust และ oxlint ไม่ครอบคลุม `gpui/` — แค่สแกน
  `gpui/tools/*.mjs`)
