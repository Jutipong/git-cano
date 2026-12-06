# แผนย้าย git-cano จาก Electron ไป Tauri 2

> Branch: `tauri` (แตกจาก `main` ที่ `66a62ba`, release 1.9.11)
> สถานะ: Phase 0–7 เสร็จ, Phase 8 เสร็จส่วนที่ทำบน Mac ได้ (ผลวัดและบันทึกอยู่ใน [`tauri-spike.md`](./tauri-spike.md)) — Phase 9 เสร็จบน macOS; รอ signing key + build/ทดสอบบน Windows; ถัดไป Phase 10 (สรุป)

## เป้าหมาย

1. ลด RAM / CPU / ขนาด installer ของแอปให้ชัดเจนเมื่อเทียบกับ Electron
2. รองรับ macOS (arm64) และ Windows เหมือนเดิม
3. ใช้ UI เดิม (Vue 3, ~29k บรรทัด) ต่อให้มากที่สุด — เขียนใหม่เฉพาะ backend (~6k บรรทัด) เป็น Rust

## หลักการ

1. **Electron ต้องรันได้ตลอดบน branch นี้** — Tauri อยู่แยกใน `src-tauri/` ไม่แตะ `src/main` จนกว่าจะตัดสินใจ merge
2. **Renderer แก้น้อยที่สุด** — ทำ adapter ที่สร้าง `window.api` จาก `invoke()` โดยใช้ type เดิมใน `shared/types.ts`; Vue ไม่ต้องรู้ว่ารันบน Electron หรือ Tauri
3. **มีจุดตัดสินใจหลัง Phase 4** — ถ้าตัวเลขไม่คุ้ม หยุดได้โดยเสียของน้อย
4. **ไม่ commit จนกว่าเจ้าของโปรเจกต์สั่ง** (ตาม `AGENTS.md`)

## ข้อมูลตั้งต้นจากโค้ดปัจจุบัน

1. `window.api` มี ~140 method — จุดเชื่อมเดียวระหว่าง renderer กับ backend
2. Event จาก main → renderer มี 7 ตัว: `repo:changed`, `terminal:data`, `terminal:exit`, `update:progress`, `update:downloaded`, `update:error`, `changelog:open`
3. ~~ไฟล์ renderer ที่ import `electron` มี 5 ไฟล์~~ — ตรวจแล้วเป็นแค่คำในคอมเมนต์ renderer ไม่ผูกกับ Electron
4. IPC แบ่งเป็น slice: `repo`, `history`, `changes`, `branches`, `remotes`, `stash`, `commits`, `conflicts`, `rebase`, `auth`, `ai`, `terminal`, `core`, `app`
5. มี `tests/e2e/memory-bench.spec.ts` อยู่แล้ว — ใช้วัด baseline ได้
6. เครื่อง dev มี Rust 1.100 พร้อมใช้

---

## Phase 0 — วัด baseline (Electron)

1. เลือก repo ทดสอบขนาดใหญ่ (เช่น vscode หรือ linux) และ repo ขนาดกลาง 1 ตัว
2. วัดค่าต่อไปนี้บน macOS และ Windows:
   1. RAM ตอน idle (รวมทุก process ของแอป)
   2. RAM ตอนเลื่อน history ยาว ๆ
   3. CPU ตอน refresh / ตอน watcher ทำงาน
   4. เวลา startup จนเห็น repo tab
   5. ขนาด installer และขนาดหลังติดตั้ง
3. บันทึกผลลงตารางใน `docs/tauri-spike.md`

**ผลลัพธ์:** ตัวเลขอ้างอิงสำหรับเทียบใน Phase 4 และ Phase 10

## Phase 1 — Scaffold

1. สร้าง `src-tauri/` (Tauri 2, crate `git-cano`)
2. สร้าง `vite.tauri.config.ts` ที่ build เฉพาะ `src/renderer` โดยใช้ alias และ plugin เดิม (`~icons`, `@shared`, unplugin-icons)
3. เพิ่ม scripts: `tauri:dev`, `tauri:build`
4. ตั้งค่า window (ขนาด, title, icon จาก `build/icons/`)
5. ทดสอบเปิดบน macOS (WKWebView) — ตรวจ CSS เบื้องต้นตั้งแต่ตอนนี้

**ผลลัพธ์:** เปิดหน้าต่าง Tauri แล้วเห็น UI เดิม (ข้อมูลยังว่าง)

## Phase 2 — API adapter

1. สร้าง `src/renderer/src/api/tauri.ts` implement interface `Api` ครบทุก method
   1. method ที่ยังไม่ทำ → throw `NotImplemented` แล้วแสดงเป็น toast
   2. event → ใช้ `listen()` ของ Tauri ให้ signature เหมือน `ipcRenderer.on` เดิม
2. ติดตั้ง adapter เป็น `window.api` เมื่อรันใน Tauri
3. ~~แก้ 5 ไฟล์ที่ import `electron`~~ — ไม่จำเป็น
4. ย้าย `webFrame` (zoom) ไปใช้ `webview.setZoom()`
5. (ทำจริง) แยก `window.api` เป็น `src/shared/api.ts` → `createApi(transport)` ใช้ร่วมกันทั้งสอง shell; Rust มี command เดียว
   `ipc(channel, args)` ที่ใช้ชื่อ channel เดิม

**ผลลัพธ์:** renderer รันได้ทั้งบน Electron และ Tauri โดยไม่แยกโค้ด

## Phase 3 — Rust core

1. **Git runner**
   1. เรียก `git` CLI ผ่าน `tokio::process`
   2. ตั้ง env/config ให้เหมือน simple-git ปัจจุบัน (ดู `src/main/AGENTS.md`)
   3. คิวต่อ repo เพื่อกัน `index.lock` ชนกัน
   4. resolve repo จาก `dir` param ตามกฎ `getRepoFor` (ไม่ใช้ active-repo global)
2. **Parsers** — port `src/main/parsers.ts` เป็น Rust พร้อม `cargo test` ใช้ fixture ชุดเดียวกับ Vitest
3. **Error mapping** — แปลง error ให้รูปแบบเดิม เพื่อให้ error dialog / toast ทำงานเหมือนเดิม
4. **Logger** — ตาม `GIT_CANO_LOG_LEVEL` เดิม

**ผลลัพธ์:** แกนกลางที่ทุก slice ใช้ร่วมกัน พร้อม unit test

## Phase 4 — Slice แรก: repo → history ⚠️ จุดตัดสินใจ

1. `repo` — open, state, recent
2. `history` — log + ข้อมูลสำหรับ commit graph (`shared/lanes.ts` อยู่ฝั่ง TS ใช้ต่อได้เลย)
3. Watcher — crate `notify` + debounce → emit `repo:changed`
4. ย้าย e2e spec แรก: `open-repo`, `watcher`, `history-ops` (ดู Phase 9)
5. **วัดผลเทียบ Phase 0** ด้วยวิธีเดียวกันทุกข้อ
6. **ตัดสินใจ:** ไปต่อ / หยุด

## Phase 5 — Slice ที่เหลือ

ทำตามลำดับความสำคัญ แต่ละข้อย้าย e2e spec ที่เกี่ยวข้องมาด้วย:

1. `changes` — status, diff, stage/unstage, commit
2. `branches`, `tags`, `remotes`, `stash`
3. `commits`, cherry-pick, `conflicts`
4. `rebase` (interactive — port กลไก sequence editor ให้ตรงของเดิม), `undo` journal, reflog
5. `preview`, `files`, `commitContent`
6. `auth`, `ai` (opencode), `openIn`

## Phase 6 — Terminal

1. ใช้ `portable-pty` (ConPTY บน Windows)
2. ส่ง output ผ่าน Tauri `Channel` (เร็วกว่า event สำหรับ stream)
3. xterm.js และ addon ทั้งหมดใช้เดิม
4. ย้าย `terminal.spec.ts`

## Phase 7 — App shell

1. Plugins: `dialog`, `opener`, `single-instance`, `window-state`, `clipboard-manager`
2. Menu และ event `changelog:open`
3. ข้อมูล persist (pinia-plugin-persistedstate / localStorage) — origin เปลี่ยน ข้อมูลเดิมไม่ตามมาเอง → ทำ migration จาก userData ของ Electron ถ้าจำเป็น
4. ตรวจ shortcuts ทั้งหมดใน `utils/shortcuts.ts` บน WebKit / WebView2

## Phase 8 — Updater และ packaging

1. `tauri-plugin-updater` + สร้าง signing key + feed `latest.json` (คนละรูปแบบกับ `latest.yml`)
2. **ทางย้ายผู้ใช้เดิม** — Electron เวอร์ชันสุดท้ายต้องดาวน์โหลดและติดตั้ง Tauri installer ได้
3. Build `.dmg` (arm64) และ NSIS `.exe`
4. Code signing (macOS / Windows) ตามที่ใช้อยู่
5. เทียบขนาด installer กับ Phase 0
6. ปรับขั้นตอน release ใน `AGENTS.md`

## Phase 9 — Tests (Playwright)

1. **Vitest** — ใช้เดิมได้ทั้งหมด
2. **Rust** — integration test รัน git จริงบน fixture repo
3. **E2E ด้วย Playwright สองโหมด**

   | | Windows (CI) | macOS (เครื่อง dev) |
   |---|---|---|
   | วิธีต่อ | `chromium.connectOverCDP()` เข้าแอป Tauri จริง (เปิดผ่าน `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222`) | Playwright **WebKit** เปิด renderer + test bridge ไปหา Rust backend จริง |
   | Backend | Rust + git จริง | Rust + git จริง |
   | Engine | WebView2 (ตรงกับผู้ใช้) | WebKit (ใกล้ WKWebView) |

   ที่ macOS ต้องใช้ bridge เพราะ WKWebView ไม่มี debug protocol ให้ Playwright ต่อได้

4. **Test bridge** — cargo feature `e2e` เปิด WebSocket บน localhost เรียก command ชุดเดียวกับ `invoke()`; adapter เลือกใช้เมื่อ URL มี `?bridge=`; ไม่ติดไปกับ release build
5. **`tests/e2e/launch.ts`** — เพิ่มตัวเลือก `target: 'electron' | 'tauri'`; `AppHandle` ยังคืน `page` เหมือนเดิม → spec ส่วนใหญ่ไม่ต้องแก้
6. **แทน `app.evaluate(...)`** (dialog stub, `BrowserWindow`, memory) ด้วย test command ใน feature `e2e` เช่น `e2e_stub_dialog`, `e2e_window_state`
7. **Workspace seeding** ผ่าน `addInitScript` + localStorage ใช้ได้เหมือนเดิม
8. **`memory-bench.spec.ts`** — วัด RSS ของ process แอป + WebView จาก OS (เทียบ Electron/Tauri ได้ยุติธรรม)
9. ลำดับย้าย spec: `open-repo` → `watcher` → `history-ops` → `commit-view` → … → `terminal`
10. CI — เพิ่ม job Windows สำหรับ Tauri แยกจาก job Electron
11. อัปเดต `AGENTS.md` และ `tests/AGENTS.md`

## Phase 10 — สรุปผล

1. ตารางเทียบ Phase 0 vs Tauri (RAM, CPU, startup, ขนาด)
2. รายการ regression / ฟีเจอร์ที่ยังขาด
3. ตัดสินใจ: merge เข้า `main` / รันคู่กันช่วงเปลี่ยนผ่าน / หยุด

---

## ความเสี่ยงและวิธีรับมือ

| # | ความเสี่ยง | วิธีรับมือ |
|---|---|---|
| 1 | CSS ต่างกันบน WKWebView (Safari engine) | ทดสอบ macOS ตั้งแต่ Phase 1 |
| 2 | Commit graph ช้าบน WebKit | วัดใน Phase 4 ก่อนลงทุนต่อ |
| 3 | E2E บน macOS ต่อแอปจริงไม่ได้ | Playwright WebKit + test bridge |
| 4 | ผู้ใช้เดิมต้องย้ายจาก Electron | วางทางย้ายใน Phase 8 |
| 5 | Interactive rebase ใช้ editor script | port กลไก sequence editor ให้ตรงของเดิม |
| 6 | Rust learning curve / compile ช้า | เริ่มจาก slice เล็ก, ใช้ `cargo check` ระหว่างพัฒนา |
| 7 | WebView2 บน Windows ลด RAM ได้น้อยกว่า macOS | ตั้งความคาดหวังตามตัวเลข Phase 0/4 |

## Mapping: Electron → Tauri

| ปัจจุบัน | Tauri 2 |
|---|---|
| `window.api` (preload + IPC) | adapter → `invoke()` / `listen()` |
| `simple-git` | `git` CLI ผ่าน `tokio::process` (เพิ่ม `gix` เฉพาะงานอ่านที่ต้องเร็ว ถ้าจำเป็น) |
| `node-pty` | `portable-pty` |
| `electron-updater` + `latest.yml` | `tauri-plugin-updater` + `latest.json` |
| เรียก opencode | `tauri-plugin-shell` / `Command` |
| `dialog`, `shell.openExternal` | `tauri-plugin-dialog`, `tauri-plugin-opener` |
| `webFrame` zoom | `webview.setZoom()` |
| electron-builder | `tauri build` |
| Playwright `_electron` | Playwright CDP (Windows) / WebKit + bridge (macOS) |
