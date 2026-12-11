# ทดสอบบน macOS (ค้างไว้)

งานบน Windows ในรอบ "ปรับให้พฤติกรรมเท่า Electron" (ดูท้าย [`tauri-spike.md`](./tauri-spike.md)) แตะโค้ดที่ทำงานเฉพาะ macOS หรือทำงาน
ต่างกันบน macOS ซึ่งทดสอบบนเครื่อง Windows ไม่ได้ ไฟล์นี้คือรายการที่ต้องทำบนเครื่อง Mac ทั้ง **Electron** และ **Tauri**

ทำตามทีละส่วน แล้วจดผลลงตาราง "ผลทดสอบ" ท้ายไฟล์

---

## 0. เอาโค้ดมาและ build

```sh
git switch tauri && git pull
pnpm install
cargo check --manifest-path src-tauri/Cargo.toml   # menu.rs คอมไพล์เฉพาะ macOS — ยังไม่เคยคอมไพล์บน Mac จริง
cargo test --manifest-path src-tauri/Cargo.toml
pnpm test:e2e:tauri                                 # e2e บน WebKit กับ backend Rust
```

แล้วเปิดแอปทั้งสองตัว: Electron `pnpm dev` (หรือ `pnpm build && pnpm start`), Tauri `pnpm tauri:dev`

## 1. เมนู (ทั้ง Electron และ Tauri)

Windows/Linux ไม่มีแถบเมนูแล้ว แต่ macOS ยังมี (แถบบนจอต้องมีเมนูเสมอ และ Cmd+C/V ต้องใช้ Edit menu) โดยตัด Reload / DevTools ออก

| # | ลอง | สิ่งที่ควรเห็น |
|---|---|---|
| 1.1 | ดูแถบเมนู | Git Cano / File / Edit / View / Window — **ไม่มี** Reload, Force Reload, Toggle Developer Tools; Git Cano ไม่มี About |
| 1.2 | Cmd+R, Cmd+Shift+R, Alt+Cmd+I | ไม่เกิดอะไร (ไม่รีโหลด, ไม่เปิด DevTools) |
| 1.3 | Cmd+C / Cmd+V / Cmd+X / Cmd+A / Cmd+Z ในช่อง commit message (รวมข้อความไทย) | ใช้ได้ทุกตัว |
| 1.4 | Cmd+W ตอนเปิด repo อยู่ | ขึ้น confirm ปิด tab ของ repo (ไม่ใช่ปิดหน้าต่าง) |
| 1.5 | Cmd+Shift+W | ปิดหน้าต่าง แอปยังอยู่ใน Dock |
| 1.6 | คลิก Dock หลังปิดหน้าต่าง | หน้าต่างกลับมา |
| 1.7 | View → Enter Full Screen (Ctrl+Cmd+F) | เต็มจอ / ออกจากเต็มจอได้ |
| 1.8 | Window → What's new | เปิด changelog |
| 1.9 | Window → About Git Cano | เปิดหน้า GitHub ของ repo ใน browser |
| 1.10 | Cmd+Q | ออกจากแอป, shell ใน terminal ปิดหมด |

## 2. ลิงก์ `target="_blank"` (ทั้งสองตัว)

Settings → AI → เลือก OpenRouter → คลิกลิงก์ `openrouter.ai/keys`

| # | ลอง | สิ่งที่ควรเห็น |
|---|---|---|
| 2.1 | คลิกลิงก์ | เปิด **หน้าต่างใหม่ในแอป** (ไม่ใช่ Safari/Chrome) title เป็นชื่อหน้าเว็บ — Tauri: บน macOS หน้าต่างลูกต้องใช้ webview configuration เดียวกับหน้าต่างหลัก ถ้าไม่ขึ้นเลยให้ดู log |
| 2.2 | คลิกลิงก์ซ้ำ | ได้หน้าต่างที่สอง |
| 2.3 | กด Cmd+Shift+W ตอนหน้าต่างลิงก์ focus อยู่ | ปิดเฉพาะหน้าต่างลิงก์ หน้าต่างหลักยังอยู่ |

## 3. อื่น ๆ ที่ทำงานต่างกันบน macOS (Tauri)

| # | ลอง | สิ่งที่ควรเห็น |
|---|---|---|
| 3.1 | copy screenshot (Cmd+Ctrl+Shift+4) แล้วแปะใน terminal ที่รัน opencode / Claude Code | TUI ได้รับรูป (`arboard` อ่านรูปจาก clipboard ของ macOS) |
| 3.2 | ดูไฟล์ log `~/Library/Application Support/com.jutipong.git-cano/logs/git-cano.log` | มีไฟล์ บรรทัดรูปแบบ `<ISO เวลา> INFO  [app] ready (version …)` เหมือน Electron |
| 3.3 | Clone / เลือกโฟลเดอร์ | หน้าต่างเลือกโฟลเดอร์มีปุ่ม New Folder |
| 3.4 | `GIT_CANO_LOG_LEVEL=debug pnpm tauri:dev` | log มีบรรทัด DEBUG และ URL ที่มี token ถูกซ่อนเป็น `https://***@…` |
| 3.5 | ใช้ Electron ที่ติดตั้งจริงสักพัก (เปลี่ยน theme, เปิดหลาย tab) แล้วปิด จากนั้นเปิด Tauri ครั้งแรก | theme / tab / workspace เหมือนใน Electron; log มี `imported localStorage from the Electron build: ...`; อ่านจาก `~/Library/Application Support/git-cano/Local Storage/leveldb` |

---

## ผลทดสอบ

เครื่อง:

| ส่วน | Electron | Tauri | หมายเหตุ |
|---|---|---|---|
| 0. cargo check / test / e2e | — | | |
| 1.1–1.10 เมนู | | | |
| 2.1–2.3 ลิงก์ | | | |
| 3.1–3.5 อื่น ๆ | — | | |
