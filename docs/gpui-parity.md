# GPUI parity audit (14/12/2026, อัปเดต UI parity 18/12/2026)

ตรวจ GPUI shell (branch `gpui`) เทียบกับ Electron 1.9.17 บน fixture repo ชุดเดียวกับ e2e
(`tests/e2e/fixtures.ts`): เปิดทั้งสองแอปคู่กันที่ 1400×900 แล้วไล่เทียบทีละจอ (graph, changes,
diff ทุกโหมด, preview, context menu, conflict repo, tree repo, workspace menu)

## วิธีทดสอบ

- `cargo test --workspace` (ต้อง `cargo build` ก่อน — integration test ของ cano-core เรียก binary)
- GPUI: ตั้ง `GIT_CANO_DATA_DIR` ไปที่โฟลเดอร์ทดสอบที่มี `workspace.json` ชี้ fixture repos
- Electron: `launchApp` จาก `tests/e2e/launch.ts` บน `out/` เดียวกัน
- ขับ GPUI ด้วย SendInput + PrintWindow (คลิก/ลาก/พิมพ์/จับภาพ) แล้วเทียบภาพกับ Electron

## บั๊กที่แก้แล้ว

| จุด | อาการเดิม | แก้ |
| --- | --- | --- |
| Overlay ทุกตัว (diff, preview, blame, history, settings, palette, modal, เมนู, popover) | คลิกทะลุไปโดน graph ข้างหลัง (เลือก commit อื่น) | `.occlude()` ที่ root ของ overlay |
| คลิก commit | ช่อง message ว่าง | graph `cx.notify()` หลัง cache details + `sync_summary` จำ hash เฉพาะเมื่อได้ message แล้ว |
| Compare diff | แถวซ้ำ, เลขบรรทัดฝั่งเก่าผิด, แถวว่างบนสุดตอนปิด headers | วาดสองฝั่งแบบต่อเนื่องจาก anchor แถวแรกที่มองเห็น (เหมือน `compare_side_offset` ของ Vue), ตัด meta header, hunk เป็นเส้นคั่น "⋯ N unchanged lines" |
| Diff | ไม่มี syntax highlight, word mark เป็นแบบ prefix/suffix | port `highlight.ts` ทั้งไฟล์ (`views/highlight.rs`: script/CSS/HTML/Vue/JSON + LCS `markChangedLines`) cache ต่อ diff ที่โหลด |
| Diff gutter | ไม่มี `+`/`−`, inline มีเลขเดียว, ปุ่ม Stage hunk ซ้ำทุก change block | marker `+`/`−`, inline มีเลข old/new สองคอลัมน์, ปุ่มเดียวต่อ hunk |
| Mono font | ใช้ฟอนต์ระบบแทน Cascadia | GPUI ไม่ไล่ font stack แบบ CSS — กรอง stack เหลือฟอนต์ที่ติดตั้งจริงตอนเปิดแอป |
| Untracked file | แสดง `?` | แสดง `A` สีเขียว, R/C ใช้สีเดียวกับ M (Vue `badgeClass`) |
| Graph row | ไฮไลต์ไม่เต็มแถว, author/date ไม่ชิดขวา, chevron body อยู่ขวาสุด | แถว `w_full`, subject `flex_initial` |
| Graph right-click | ไม่เลือก commit | เลือกก่อนเปิดเมนู (Vue `openMenuAt`) |
| Graph header | ไม่มีหัวข้อ | "History N commits" (ระหว่างค้นหา "V of N commits"), ลำดับปุ่ม search → settings → terminal; snapshot สร้างรอบเดียว (เดิมกรอง+สร้าง edge สองรอบทุก render) |
| Changes file row | ปุ่ม +/↺ โชว์ตลอด, ไม่มีแถวที่เลือก | ปุ่มโชว์เมื่อ hover หรือแถวที่เปิด diff อยู่, แถวที่เลือกมีพื้น + ขอบซ้าย teal; หัวกลุ่มตัวพิมพ์ใหญ่ |
| ตัวเลขบรรทัด | `+6000` | `+6,000` / `−N` (`toLocaleString`) |
| Shortcut rebind | key เก่ายังทำงานจน restart, Reset shortcuts ไม่คืนค่าจน restart | `rebind_all_keys` ล้าง keymap แล้ว bind ใหม่ทั้งชุด ทั้งตอน rebind และ reset |
| Markdown preview | ข้อความกับ run ไม่ตรงกัน (ส่ง markdown ดิบพร้อม run ที่ตัด marker แล้ว), ลิงก์คลิกไม่ได้, heading ไม่หนา | สร้างข้อความแสดงผลคู่กับ run, ลิงก์ http(s) เปิด browser (relative/mailto เงียบเหมือน Vue), heading bold |
| เปิดไฟล์/URL ภายนอก (Windows) | ใช้ `cmd /c start "" <path>` — ชื่อไฟล์หรือ URL ที่มี `&` จะรันคำสั่งต่อท้ายได้ | ใช้ `explorer.exe <path>` (argument เดียว ไม่ผ่าน cmd) ทั้ง diff, preview, updater |
| Window | ไม่มี title, ไม่มีขนาดต่ำสุด | title "Git Cano", min 1000×600 ตาม Electron |
| Workspace menu | rename/delete/reorder มีใน store แต่ไม่มี UI | ปุ่ม rename/delete โชว์ตอน hover (ลบตัวสุดท้ายไม่ได้), ลบ workspace ที่ active จะสลับไปตัวอื่นก่อน, ลากแถวเพื่อเรียงใหม่ |
| Splitter sidebar/right panel | ไม่มี | ลากปรับขนาดได้ ใช้ `compute_panel_widths` (port `panelLayout.ts`, `views/panel_layout.rs`), บันทึกครั้งเดียวตอนปล่อยเมาส์ (`begin_burst`/`end_burst`) |
| Watch working tree toggle | เปลี่ยนค่าแล้ว watcher ไม่เปิด/ปิดตาม | เรียก `set_worktree_watcher` ทั้งตอน toggle และ Reset general |
| Settings → Updates | ข้อความคงที่ ไม่มีปุ่มดาวน์โหลด | สถานะสด (Checking…/Update available/Downloading N%/Ready to install/up to date/Check failed) + ปุ่ม Download (หรือเปิดหน้า release เมื่อติดตั้งเองไม่ได้) / Restart to install |
| Repo tab | คลิกขวาไม่มีเมนู ตั้งสี tab ไม่ได้ | เมนูแบบ RepoTabContextMenu: swatch 16 สี, Clear color, Kill all terminals |
| Context menu | คลิกในการ์ดทะลุไปโดน graph | `.occlude()` ที่การ์ดและ submenu (คลิกนอกเมนูยังปิดเมนูและทะลุไปตาม Electron) |
| Mini sidebar peek | panel ถูก graph วาดทับ เห็นแค่ความกว้าง rail, Escape ไม่ปิด | วาดด้วย `deferred` ให้ลอยเหนือ graph (z-index: 8 ของ Vue), Escape ปิด peek |
| พื้นหลัง | conflict pane, code block ใน markdown, JSON preview ใช้พื้นเดียวกับ panel | ใช้ `diff_bg` ตาม CSS ของ Vue |
| Menu header `mono` | ไม่มีผล | title ใช้ฟอนต์ mono |
| Compiler warnings | 54 ตัว | 0 — ลบโค้ดที่ไม่ได้ใช้จริง (token ธีม, helper สี, field `repos`/`core`/rail, method ที่ซ้ำกับ graph, `placeholder_modal`, `is_truncation_marker` ที่ตรวจ prefix ผิด) และต่อสายตัวที่เป็นฟีเจอร์ตามรายการด้านบน; `build.rs` หยุด build ถ้าฝัง icon/manifest ไม่สำเร็จ; dev-dep `minisign` ใช้ใน test ตรวจลายเซ็น updater |

ผลทดสอบล่าสุด: `cargo build` ไม่มี warning, `cargo test --workspace` ผ่าน — cano-app 59, cano-core 87
(เพิ่ม test highlighter 8, thousands 1, markdown link 1, panel layout 4, ลายเซ็น updater 1, refresh interval 1)

## ยังต่างจาก Electron (ยังไม่ได้แก้)

ฟังก์ชัน:

- Terminal: ไม่มี split pane, ลากเรียง tab, IME preview, mouse reporting, Ctrl+click link, block-art
- Diff: ไม่มี minimap, compare ไม่รองรับ wrap, ไม่แสดงรูปใน diff/preview, ไม่มีช่อง find แบบ inline
  ใน toolbar (เป็นปุ่มเปิด), overlay ไม่คลุม tab bar
- Blame lens เป็น modal (Vue เป็น lens ในบรรทัด)
- Conflict view เลือกได้ทั้ง block เท่านั้น (ไม่มี per-line pick / manual output edit และ splitter
  ปรับความสูง OUTPUT ยังลากไม่ได้); ระหว่าง merge ยังโชว์ช่อง commit message (Vue ซ่อนและมีปุ่ม
  Continue/Abort merge ด้านล่าง)
- Checkout ใช้ confirm แทน SwitchDialog
- Sidebar: ไม่มีตัวลากปรับขนาด section, ไม่มีลาก branch เพื่อ merge, ไม่มีปุ่มพับ sidebar สีฟ้า
- Changes: ไม่มี keyboard navigation ในรายการไฟล์, ปรับขนาดกล่อง summary/ignored ไม่ได้
- Palette ไม่ virtualize, settings ไม่ตรวจฟอนต์ที่ติดตั้ง
- Tab color ไม่มีช่อง "Custom color…" (Vue ใช้ `<input type="color">`), peek ไม่ปิดเมื่อคลิกนอก sidebar
- Settings → Updates สถานะ Available/Downloading/Ready ยังไม่ได้ทดสอบจริง (ต้องมี release ที่ใหม่กว่า)
- ค้นหา stash ใน sidebar กรองแค่ข้อความ (Vue กรองวันที่/branch ด้วย)

หน้าตา (อัปเดต 18/12/2026 — ปรับตาม Electron 1.9.18 ครบ Phase 0–4 ของแผน UI):

- แก้แล้ว: shell/tab bar/การ์ด/ระยะห่าง, sidebar (rail/toolbar/section/row pills/bottom bar),
  graph header + แถว 28 px มีแถบสี lane และเส้นคั่นแถว, changes (heading icon, view controls pill,
  group header flat 30 px, file/dir row pill, commit box + commit-group pill, AI pill, details mode
  โหมด commit/stash แบบ green header + meta pills + readonly textarea), diff/preview/blame/history/
  conflict/settings/graph settings/reflog/squash/rebase/changelog, palette, context menu,
  terminal panel, text inputs (placeholder `text_muted`) — ดูรายละเอียดใน `docs/gpui-progress.md`
- ยังต่างโดยตั้งใจ/ข้อจำกัดของ GPUI (ยอมรับแล้ว): `backdrop-filter`, `filter`, `mask`,
  `radial-gradient`, CSS transition/animation (ไม่มีใน GPUI และห้าม idle animation),
  `color-mix()` (ใช้ `theme::mix`/`theme::tint` แทน), `text-box: trim-both`,
  `:focus-within` (กรอบ teal ของ terminal ตอนโฟกัส), ฟอนต์/metric ของ DirectWrite,
  SVG ที่ใช้ filter/mask (เช่น ไอคอน VS Code แสดงสีจาง), ไอคอน CloseX แบบวงกลมใช้ `x` ของ lucide
- ยังต่างเชิงฟังก์ชันตามรายการ "ฟังก์ชัน" ด้านบน (terminal split pane, blame lens, ConflictView
  block-level, Changes keyboard navigation/ลากปรับกล่อง, palette ไม่ virtualize, ฯลฯ)
- ตรวจซ้ำ 18/12/2026: ถ่าย screenshot เทียบ Electron ครบ 1000×600 (main, diff, preview, settings)
  และทุก overlay (palette, preview, blame, history, conflict, reflog, squash, rebase, changelog,
  graph settings) พร้อมแก้ตามผลตรวจ — graph ซ่อนคอลัมน์เมื่อแคบ, diff toolbar wrap 2 แถว
  (ยืนยันด้วย `gpui-1000x600-diff.png` เทียบ Electron), preview/blame/history/reflog/squash/
  rebase/changelog/graph settings ปรับโครงสร้างตาม CSS, conflict ใช้ชื่อ branch
  (รายละเอียดใน `docs/gpui-progress.md` หัวข้อ "ตรวจซ้ำทุก overlay + 1000×600")
- ปิดส่วนต่างเชิงโครงสร้างแล้ว (18/12/2026): ConflictView เป็น OURS | THEIRS ด้านบน + OUTPUT
  ด้านล่าง + footer รวม + navigator 220 px ตาม Electron; Settings → REFRESH แสดงเป็นนาที
  (3m–30m) และรับค่า `ui.json` ชุดเดิมได้ (ดูหัวข้อ "ปิดส่วนต่าง ConflictView + REFRESH
  และหลักฐาน 1000×600" ใน `docs/gpui-progress.md`)
- ยังต่างเชิงฟังก์ชันที่บันทึกไว้: ConflictView เลือกระดับ block, ไม่มี manual edit และ splitter
  ลากไม่ได้; Settings → REFRESH ยังไม่มี timer auto-refresh ตามค่า (watcher ทำงานเหมือนเดิม)
