# งานบน macOS (ทำบนเครื่อง Mac)

งานบน Windows (ดู [`tauri-spike.md`](./tauri-spike.md)) แตะโค้ดที่ทำงานเฉพาะ macOS หรือทำงานต่างกันบน macOS ซึ่งทดสอบบนเครื่อง
Windows ไม่ได้ ไฟล์นี้คือทุกอย่างที่ต้องทำบน Mac ทั้ง **Electron** และ **Tauri** — ทำตามลำดับ แล้วจดผลลงตาราง "ผลทดสอบ" ท้ายไฟล์

ข้อมูลจริงของคุณ: ข้อ 6.5 ตั้งใจให้ Tauri อ่านข้อมูลของ Electron ตัวที่ติดตั้งจริง (อ่านอย่างเดียว ไม่แก้ไฟล์ของ Electron) ข้ออื่นใช้ได้ตามปกติ

---

## 0. เตรียมเครื่อง (ครั้งเดียว)

| ต้องมี | ตรวจด้วย | ถ้าไม่มี |
|---|---|---|
| Xcode Command Line Tools | `xcode-select -p` | `xcode-select --install` |
| Node.js 22 + pnpm | `node -v`, `pnpm -v` | ตัวเดียวกับที่ใช้ build Electron |
| Rust | `rustc --version` | `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \| sh` แล้วเปิด terminal ใหม่ |

## 1. เอาโค้ดมา, build และเทสต์อัตโนมัติ

```sh
git switch tauri && git pull
pnpm install
pnpm exec playwright install webkit                 # e2e ของ Tauri บน Mac ใช้ WebKit (เครื่อง Windows ยังไม่ได้ลง build ใหม่นี้)
cargo check --manifest-path src-tauri/Cargo.toml    # menu.rs คอมไพล์เฉพาะ macOS — ยังไม่เคยคอมไพล์บน Mac จริง
cargo build --manifest-path src-tauri/Cargo.toml    # ต้องมาก่อน cargo test (เทสต์ interactive rebase ใช้ตัวแอป)
cargo test --manifest-path src-tauri/Cargo.toml
pnpm test:e2e:tauri                                 # e2e บน WebKit กับ backend Rust
pnpm test                                           # ชุดเต็มของ Electron (lint + typecheck + unit + e2e)
```

ถ้า `cargo check` ไม่ผ่าน ให้หยุดตรงนี้แล้วส่ง error กลับมา (ข้อ 8)

แล้วเปิดแอปทั้งสองตัวไว้เทียบกัน: Electron `pnpm build && pnpm start`, Tauri `pnpm tauri:dev`

## 2. เมนู (ทั้ง Electron และ Tauri)

Windows/Linux ไม่มีแถบเมนูแล้ว แต่ macOS ยังมี (แถบบนจอต้องมีเมนูเสมอ และ Cmd+C/V ต้องใช้ Edit menu) โดยตัด Reload / DevTools ออก

| # | ลอง | สิ่งที่ควรเห็น |
|---|---|---|
| 2.1 | ดูแถบเมนู | Git Cano / File / Edit / View / Window — **ไม่มี** Reload, Force Reload, Toggle Developer Tools; Git Cano ไม่มี About |
| 2.2 | Cmd+R, Cmd+Shift+R, Alt+Cmd+I | ไม่เกิดอะไร (ไม่รีโหลด, ไม่เปิด DevTools) — Tauri ตัว `tauri:dev` เปิด DevTools ได้เป็นปกติของ debug build ให้ลองซ้ำในข้อ 7 |
| 2.3 | Cmd+C / Cmd+V / Cmd+X / Cmd+A / Cmd+Z ในช่อง commit message (รวมข้อความไทย) | ใช้ได้ทุกตัว |
| 2.4 | Cmd+W ตอนเปิด repo อยู่ | ขึ้น confirm ปิด tab ของ repo (ไม่ใช่ปิดหน้าต่าง) |
| 2.5 | Cmd+Shift+W | ปิดหน้าต่าง แอปยังอยู่ใน Dock |
| 2.6 | คลิก Dock หลังปิดหน้าต่าง | หน้าต่างกลับมา |
| 2.7 | View → Enter Full Screen (Ctrl+Cmd+F) | เต็มจอ / ออกจากเต็มจอได้ |
| 2.8 | Window → What's new | เปิด changelog |
| 2.9 | Window → About Git Cano | เปิดหน้า GitHub ของ repo ใน browser |
| 2.10 | Cmd+Q | ออกจากแอป, shell ใน terminal ปิดหมด |

## 3. ลิงก์ `target="_blank"` (ทั้งสองตัว)

Settings → AI → เลือก OpenRouter → คลิกลิงก์ `openrouter.ai/keys`

| # | ลอง | สิ่งที่ควรเห็น |
|---|---|---|
| 3.1 | คลิกลิงก์ | เปิด **หน้าต่างใหม่ในแอป** (ไม่ใช่ Safari/Chrome) title เป็นชื่อหน้าเว็บ — Tauri: ถ้าไม่ขึ้นเลยให้ดู log |
| 3.2 | คลิกลิงก์ซ้ำ | ได้หน้าต่างที่สอง |
| 3.3 | กด Cmd+Shift+W ตอนหน้าต่างลิงก์ focus อยู่ | ปิดเฉพาะหน้าต่างลิงก์ หน้าต่างหลักยังอยู่ |
| 3.4 | ขนาดหน้าต่างลิงก์ (ข้อ 4 บอกวิธีวัด) | 800×600 เท่ากันทั้งสองตัว |
| 3.5 | หน้าเว็บที่ไม่มี `<title>` (ถ้าเจอ) | title หน้าต่างเป็นชื่อแอป ไม่ใช่ URL |

## 4. ขนาดหน้าต่างหลัก (ทั้งสองตัว)

Electron ใช้ 1400×900 และขั้นต่ำ 1000×600 เป็นขนาด**กรอบนอก** (รวม title bar) Tauri ถูกแก้ให้วัดกรอบแล้วตั้งให้เท่ากัน — บน Windows
ตรงกันแล้ว ส่วน macOS ยังไม่ได้วัด

วัดขนาดหน้าต่างหน้าสุดของแต่ละแอป (ต้องให้ Terminal มีสิทธิ์ Accessibility):

```sh
osascript -e 'tell application "System Events" to get size of front window of process "Electron"'    # pnpm start
osascript -e 'tell application "System Events" to get size of front window of process "git-cano"'    # pnpm tauri:dev
```

| # | ลอง | สิ่งที่ควรเห็น |
|---|---|---|
| 4.1 | เปิดแอปครั้งแรก (โฟลเดอร์ข้อมูลใหม่) | ทั้งสองตัว 1400, 900 |
| 4.2 | ลากมุมขวาล่างย่อจนสุด | ทั้งสองตัวหยุดที่ 1000, 600 |

## 5. Reveal in Finder (ทั้งสองตัว — ของใหม่จาก main 1.9.15)

| # | ลอง | สิ่งที่ควรเห็น |
|---|---|---|
| 5.1 | คลิกขวาไฟล์ใน file tree หรือ changes → Reveal in Finder | Finder เปิดโฟลเดอร์และ**เลือกไฟล์นั้น**ไว้ |
| 5.2 | คลิกขวาโฟลเดอร์ใน file tree | มี Open folder (ไม่มี Reveal) |
| 5.3 | ไฟล์ที่ถูกลบ (สถานะ deleted) | ไม่มี Reveal in Finder ในเมนู |

## 6. อื่น ๆ ที่ทำงานต่างกันบน macOS (Tauri)

| # | ลอง | สิ่งที่ควรเห็น |
|---|---|---|
| 6.1 | copy screenshot (Cmd+Ctrl+Shift+4) แล้วแปะใน terminal ที่รัน opencode / Claude Code | TUI ได้รับรูป (`arboard` อ่านรูปจาก clipboard ของ macOS) |
| 6.2 | ดูไฟล์ log `~/Library/Application Support/com.jutipong.git-cano/logs/git-cano.log` | มีไฟล์ บรรทัดรูปแบบ `<ISO เวลา> INFO  [app] ready (version …)` เหมือน Electron |
| 6.3 | Clone / เลือกโฟลเดอร์ | หน้าต่างเลือกโฟลเดอร์มีปุ่ม New Folder |
| 6.4 | `GIT_CANO_LOG_LEVEL=debug pnpm tauri:dev` | log มีบรรทัด DEBUG และ URL ที่มี token ถูกซ่อนเป็น `https://***@…` |
| 6.5 | ย้ายข้อมูลจาก Electron: ใช้ Electron ที่**ติดตั้งจริง**สักพัก (เปลี่ยน theme, เปิดหลาย tab) แล้วปิด จากนั้นเปิด Tauri ครั้งแรก | theme / tab / workspace / settings / token เหมือนใน Electron; log มี `imported localStorage from the Electron build: ...` |
| 6.6 | Settings → ตรวจอัปเดต (ตอนมีเวอร์ชันใหม่กว่าบน GitHub) | ทั้งสองตัวมีแค่ปุ่มเปิดหน้า release — macOS ไม่ดาวน์โหลดเอง (เหมือนกัน) |

ข้อ 6.5 ทำได้ครั้งเดียวต่อโฟลเดอร์ข้อมูลของ Tauri ถ้าจะลองซ้ำ ให้ลบ `~/Library/Application Support/com.jutipong.git-cano/` (ของ Tauri
เท่านั้น ห้ามลบ `~/Library/Application Support/git-cano/` ซึ่งเป็นของ Electron) และ localStorage ของ Tauri ใน WebKit
(`~/Library/WebKit/com.jutipong.git-cano/` — ยืนยันบน Mac จริงแล้ว) แล้วเปิดใหม่

## 7. Build `.dmg` แล้วติดตั้งจริง (Tauri)

```sh
pnpm tauri build --bundles dmg       # ต้องผ่านโดยไม่ต้องมี signing key ของ updater
open src-tauri/target/release/bundle/dmg/
```

| # | ลอง | สิ่งที่ควรเห็น |
|---|---|---|
| 7.1 | build | ได้ `Git Cano Preview_<version>_aarch64.dmg` ไม่มี error เรื่อง signing key / pubkey |
| 7.2 | ติดตั้งจาก dmg ลง Applications แล้วเปิด (อยู่คู่กับ `Git Cano.app` ของ Electron ได้) | เปิดได้ (ad-hoc signed — ถ้า Gatekeeper กันให้คลิกขวา → Open ครั้งแรก) |
| 7.3 | Cmd+R, Alt+Cmd+I ในตัวที่ติดตั้ง | ไม่รีโหลด ไม่เปิด DevTools (release build ไม่มี DevTools) |
| 7.4 | Activity Monitor: memory รวมของ Tauri เทียบ Electron ตอนเปิด repo เดียวกัน | จดตัวเลขไว้ (ไม่มีเกณฑ์ผ่าน/ไม่ผ่าน) |

## 8. ส่งผลกลับ

กรอกตารางข้างล่าง แล้วเลือกทางใดทางหนึ่ง:
- commit ไฟล์นี้ (`docs: record macOS test results`) แล้ว push ขึ้น branch `tauri`
- หรือแปะข้อที่ไม่ผ่าน + error / log ที่เกี่ยวข้องมาในแชต (log ของ Tauri: ข้อ 6.2, ของ Electron:
  `~/Library/Application Support/git-cano/logs/git-cano.log`)

---

## ผลทดสอบ

เครื่อง (รุ่น / macOS): MacBookAir10,1 (M1) / macOS 27.2.1 — Rust 1.100.0, Node 26.13.1, pnpm 12.21.0

| ส่วน | Electron | Tauri | หมายเหตุ |
|---|---|---|---|
| 1. cargo check / build / test, e2e, pnpm test | ✅ | ✅ | cargo check ผ่าน (menu.rs คอมไพล์บน Mac ได้); cargo test 89 ผ่าน; e2e Tauri/WebKit 152 ผ่าน, Electron `pnpm test` 152 ผ่าน — 40 skipped ทั้งคู่ตามตั้งใจ (terminal = Windows/Electron เท่านั้น, memory bench ต้องเปิดเอง). แก้ warning `unused mut` ใน `lib.rs` ที่ขึ้นเฉพาะนอก Windows |
| 2.1–2.10 เมนู | ✅ | ✅ | ทดสอบผ่าน Accessibility (osascript) กับ Electron ที่ build จากโค้ดปัจจุบัน และ Tauri ที่ติดตั้งจาก dmg. ไม่มี Reload / DevTools และ Cmd+R, Cmd+Shift+R, Alt+Cmd+I ไม่ทำอะไร; Cut / Copy / Paste / Undo / Select All ใช้กับข้อความไทยได้; Cmd+W ขึ้น confirm ปิด repo; Cmd+Shift+W ปิดหน้าต่างแต่แอปยังอยู่ เรียกกลับจาก Dock ได้; Cmd+Q ปิด zsh ของ terminal หมด. ต่างกันเล็กน้อย: Electron เขียน "Hide/Quit git-cano" ส่วน Tauri "Hide/Quit Git Cano". Full Screen บน macOS 27 ใช้ Fn+F (ไม่ใช่ Ctrl+Cmd+F) ทั้งคู่ — ทดสอบผ่านเมนูแทน |
| 3.1–3.5 ลิงก์ | ✅ | ✅ | เปิดหน้าต่างในแอป title `Sign In \| OpenRouter` ขนาด 800×600, กดซ้ำได้หน้าต่างที่สอง, Cmd+Shift+W ปิดเฉพาะหน้าต่างลิงก์. 3.5: ชี้ลิงก์ชั่วคราวไปที่ `raw.githubusercontent.com/…/LICENSE` (text/plain ไม่มี `<title>`) — โหลดเนื้อหาได้ และ title หน้าต่างเป็นชื่อแอป ไม่ใช่ URL (Tauri "Git Cano", Electron "git-cano" ตามชื่อแพ็กเกจ เหมือนเมนู) |
| 4.1–4.2 ขนาดหน้าต่าง | ✅ | ✅ | ทั้งคู่ 1400×900 ตอนเปิด และย่อได้ต่ำสุด 1000×600 |
| 5.1–5.3 Reveal in Finder | ✅ | ✅ | Finder เปิดโฟลเดอร์ของ repo และเลือกไว้ 1 ไฟล์; โฟลเดอร์มี Open folder ไม่มี Reveal; ไฟล์สถานะ deleted ไม่มี Reveal |
| 6.1–6.6 อื่น ๆ | — | 6.1 ✅ 6.2 ✅ 6.3 ✅ 6.5 ✅ 6.6 ✅ | 6.1: แปะ screenshot ใน opencode ได้รูป `[Image 1]` และเปิดดูได้ (ผู้ใช้ทดสอบเอง). 6.2: log อยู่ที่ path ตามข้อ รูปแบบตรงกับ Electron. 6.3: หน้าต่างเลือกโฟลเดอร์มี New Folder (Electron **ไม่มี** — dialog ไม่ได้ตั้ง `createDirectory`). 6.4: มีบรรทัด DEBUG ✅ ส่วนการซ่อน token ยังไม่ได้ลอง (repo ที่เปิดไม่มี token ใน URL). 6.5: log `imported from the Electron build: settings.json, opencode.json, recent.json` + `imported localStorage …: ui, workspace`; เปิด repo จาก workspace ที่ import มาได้; `opencode.json` ได้สิทธิ์ 0600. มี `DEBUG [tauri_runtime_wry] web content process terminated` ครั้งเดียวตอนเปิด ก่อนหน้าโหลด — ไม่มีผลต่อแอป. 6.6: ทั้งสองตัวมีปุ่ม `Get update v1.9.16 — opens the release page` เปิดหน้า release ใน browser ไม่ดาวน์โหลดเอง. เพิ่มเติม: ฟอนต์ที่ติดตั้งใน `~/Library/Fonts` (Maple / JetBrains / OpenMono / Cascadia) ขึ้นว่าไม่ได้ติดตั้งและ terminal ช่องกว้างผิด — WKWebView ซ่อนฟอนต์ของ user จาก canvas; แก้แล้วด้วย `src-tauri/src/fonts.rs` + `utils/nativeFonts.ts` (โหลดผ่าน `FontFace`) ✅ |
| 7.1–7.4 dmg | — | 7.1 ✅ 7.2 ⚠️ 7.3 ✅ 7.4 📝 | 7.1: `Git Cano_1.9.15_aarch64.dmg` 6.1 MB ไม่มี error เรื่อง signing key. 7.2: เปิดได้เมื่อ copy เอง แต่ถ้าดาวน์โหลดมา (มี quarantine) Gatekeeper ขึ้น **"damaged and can't be opened"** เพราะลายเซ็น ad-hoc ไม่ครบ (`code has no resources but signature indicates they must be present`) — Electron 1.9.15 ที่ติดตั้งอยู่ก็ลายเซ็นแบบเดียวกัน; ลอง `codesign --force --deep -s -` แล้วกลายเป็น "Not Opened" ซึ่งกด Open Anyway ได้ → ควรตั้ง `bundle.macOS.signingIdentity: "-"`. 7.3: ไม่รีโหลด ไม่มี DevTools. 7.4 (footprint): Tauri ~151 MB (app 64 + WebContent 65 + GPU 15 + Networking 7, repo vibe-buddy) เทียบ Electron ~237 MB (main 70 + GPU 83 + renderer 65 + อื่น ๆ 19, repo git-cano) |
