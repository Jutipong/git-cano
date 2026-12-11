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
(หาด้วย `find ~/Library/WebKit -maxdepth 1 -iname '*git-cano*'` — ยังไม่ได้ยืนยันตำแหน่งบน Mac จริง ดูก่อนลบ) แล้วเปิดใหม่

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

เครื่อง (รุ่น / macOS):

| ส่วน | Electron | Tauri | หมายเหตุ |
|---|---|---|---|
| 1. cargo check / build / test, e2e, pnpm test | | | |
| 2.1–2.10 เมนู | | | |
| 3.1–3.5 ลิงก์ | | | |
| 4.1–4.2 ขนาดหน้าต่าง | | | |
| 5.1–5.3 Reveal in Finder | | | |
| 6.1–6.6 อื่น ๆ | — | | |
| 7.1–7.4 dmg | — | | |
