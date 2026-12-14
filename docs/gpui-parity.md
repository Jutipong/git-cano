# GPUI parity audit (14/12/2026)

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

ผลทดสอบล่าสุด: `cargo build` ไม่มี warning, `cargo test --workspace` ผ่าน — cano-app 58, cano-core 87
(เพิ่ม test highlighter 8, thousands 1, markdown link 1, panel layout 4, ลายเซ็น updater 1)

## ยังต่างจาก Electron (ยังไม่ได้แก้)

ฟังก์ชัน:

- Terminal: ไม่มี split pane, ลากเรียง tab, IME preview, mouse reporting, Ctrl+click link, block-art
- Diff: ไม่มี minimap, compare ไม่รองรับ wrap, ไม่แสดงรูปใน diff/preview, ไม่มีช่อง find แบบ inline
  ใน toolbar (เป็นปุ่มเปิด), overlay ไม่คลุม tab bar
- Blame lens เป็น modal (Vue เป็น lens ในบรรทัด)
- Conflict view เลือกได้ทั้ง block เท่านั้น; ระหว่าง merge ยังโชว์ช่อง commit message (Vue ซ่อนและมีปุ่ม
  Continue/Abort merge ด้านล่าง)
- Checkout ใช้ confirm แทน SwitchDialog
- Sidebar: ไม่มีตัวลากปรับขนาด section, ไม่มีลาก branch เพื่อ merge, ไม่มีปุ่มพับ sidebar สีฟ้า
- Changes: ไม่มี keyboard navigation ในรายการไฟล์, ปรับขนาดกล่อง summary/ignored ไม่ได้
- Palette ไม่ virtualize, settings ไม่ตรวจฟอนต์ที่ติดตั้ง
- Tab color ไม่มีช่อง "Custom color…" (Vue ใช้ `<input type="color">`), peek ไม่ปิดเมื่อคลิกนอก sidebar
- Settings → Updates สถานะ Available/Downloading/Ready ยังไม่ได้ทดสอบจริง (ต้องมี release ที่ใหม่กว่า)
- ค้นหา stash ใน sidebar กรองแค่ข้อความ (Vue กรองวันที่/branch ด้วย)

หน้าตา:

- panel ไม่เป็นการ์ดมุมมนมีช่องไฟ, graph แถวเดียว 30 px (Vue สองบรรทัด 48 px) ไม่มีแถบสี lane/เส้นคั่นแถว
- Commit / Commit & Push ไม่เป็น pill เดียว; โหมดดู commit ของ Vue วางไฟล์ด้านบนและ message + chip
  author/hash ด้านล่าง
- diff toolbar เป็นปุ่มข้อความ (Vue เป็นไอคอน), ช่องค้นหา sidebar ไม่มี placeholder "Search...",
  ลำดับปุ่ม tab bar/fetch ต่างเล็กน้อย, preview ไม่มีหัว "Preview `file` · working tree"
