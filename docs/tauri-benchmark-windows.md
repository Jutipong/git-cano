# Electron เทียบ Tauri บน Windows: CPU / RAM ตอนใช้งานหนัก (11/12/2026)

## การตัดสินใจ

**Electron (`1.x`, branch `main`) ยังเป็นตัวหลักไปอีกระยะ** ส่วน Tauri (`2.x`, branch `tauri`) ออกเป็น pre-release `2.0.0-preview.N`
เท่านั้น งานแก้และ release ให้ Electron มาก่อน งานฝั่ง Tauri คือจูนให้ทัน Electron โดยไม่มีกำหนดเลิกใช้ Electron

เหตุผล: บน Windows ตัว Tauri เบากว่า Electron น้อยมาก (รายละเอียดด้านล่าง) จุดแข็งจริงของ Tauri คือขนาดไฟล์ติดตั้ง และ RAM บน macOS

## วิธีวัด

- เครื่อง: Windows 11 Pro (build 26300), AMD Ryzen 5 4600H (6 core / 12 thread), RAM 16 GB
- แอป: Electron 1.9.16 (`release/win-unpacked`) และ Tauri 2.0.0-preview.1 (`src-tauri/target/release`) เป็น release build ทั้งคู่
- ใช้ data แยกจาก profile จริง (Electron `--user-data-dir`, Tauri `GIT_CANO_DATA_DIR` + `WEBVIEW2_USER_DATA_FOLDER`) และใช้ CPU rendering ซึ่งเป็นค่าเริ่มต้นของ Windows ทั้งสองตัว
- ควบคุมแอปผ่าน CDP (Playwright `connectOverCDP`)
- เปิด 3 repo: git/git (83k commits), git-cano และ vuetify-autoimport
- RAM คือ private working set (คอลัมน์ Memory ใน Task Manager) รวมทุก process ของแอป ไม่นับ shell และ git ที่รันใน terminal
- CPU 100% = 1 core

ลำดับการทดสอบ:
1. เปิดแอปแล้วรอ 15 วินาที
2. ปล่อย idle 15 วินาที
3. เลื่อน graph 25 ครั้ง
4. คลิก commit 40 ครั้ง
5. สลับ tab repo 9 ครั้ง
6. เปิด terminal (pwsh)
7. รัน `git --no-pager log --stat --color=always -n 40000` ใน terminal
8. พักหลัง output จบ 15 วินาที
9. พักอีก 15 วินาทีโดย focus อยู่ที่ terminal

## ผล

| ช่วง | Electron CPU / RAM | Tauri CPU / RAM |
|---|---|---|
| เปิดแอปแล้วรอ 15 วินาที | 2–3% / 152–164 MB | 2.5–3.9% / 137–140 MB |
| idle | 1.2–1.6% / 139–145 MB | 1.2–2.0% / 126–130 MB |
| เลื่อน graph | 2.5–3.4% / 132–140 MB | 3.4–6.6% / 120–128 MB |
| คลิก commit 40 ครั้ง | 14–15% / 140–142 MB | 16–19% / 126–133 MB |
| สลับ tab repo | 91–94% / 186–188 MB | 87–99% / 162–275 MB (แกว่งมาก) |
| เปิด terminal | 15–16% / 183–187 MB | 17–20% / 159–264 MB |

Terminal ตอน output หนัก:

| | Electron | Tauri ก่อนแก้ | Tauri หลังแก้ |
|---|---|---|---|
| CPU ระหว่าง output | 237–244% | 412% | **170–176%** |
| เวลาจนจบ | 151–171 วินาที | 215 วินาที | **139 วินาที** |
| RAM สูงสุด | 422–436 MB | 1,807 MB | 655–703 MB |
| RAM หลังจบ 15 วินาที | 141–180 MB | 729 MB | 282–305 MB |
| CPU ตอนพัก (focus อยู่ที่ terminal) | 6.0–6.4% | 5.5% | 8.4–11.5% |

ขนาดไฟล์ติดตั้ง: Tauri 3.6 MB, Electron 121 MB

## ทำไม Tauri บน Windows ไม่เบากว่าอย่างที่คาด

1. **ทั้งสองตัวใช้ Chromium วาดหน้าจอเหมือนกัน** WebView2 คือ Chromium ของ Edge UI ชุดเดียวกันจึงกิน RAM ใน renderer เท่า ๆ กัน
   Tauri ตัดได้แค่ main process ที่เป็น Node.js (Rust ใช้ ~12 MB)
2. **WebView2 มี process ของตัวเอง** ได้แก่ browser ~25 MB, GPU ~13 MB, utility 2 ตัว และ crashpad ส่วนที่ประหยัดได้จาก Rust
   จึงถูกกลบไปเกือบหมด ช่วง idle ต่างกันแค่ 10–20 MB
3. **IPC ของ Tauri แพงกว่าเมื่อส่งข้อมูลถี่ ๆ** Electron ส่งผ่าน IPC แบบ binary ของ Chromium โดยตรง ส่วน Tauri ต้องแปลงเป็น JSON
   แล้วส่งเป็น script หรือ fetch terminal ส่งข้อมูลมากที่สุด จึงเห็นผลชัดที่สุดตรงนี้
4. **RAM ส่วนเกินส่วนใหญ่เป็นขยะที่ GC ยังไม่เก็บ ไม่ใช่ leak** หลังสั่ง GC เอง JS heap ลดจาก 125 MB เหลือ 15 MB
   แต่ Task Manager นับรวมขยะด้วย

บน macOS ต่างกันชัดกว่า เพราะ Tauri ใช้ WebKit ของระบบ ([`tauri-mac-test.md`](./tauri-mac-test.md) ข้อ 7.4: ~151 MB เทียบ ~237 MB)

## สิ่งที่แก้จากการวัดรอบนี้ (branch `tauri`)

- **Terminal ส่งข้อมูลผ่าน `tauri::ipc::Channel` แทน Tauri event** (`src-tauri/src/ipc/terminal.rs`, `src/renderer/src/api/tauri.ts`)
  - event ของ Tauri ส่งเป็น script ที่ฝังข้อมูลไว้ทุกก้อน ตอน output หนักทำให้ WebView2 renderer โตถึง 1.8 GB
  - channel ส่งก้อนใหญ่ทาง fetch แทน
  - `terminal:exit` ใช้ช่องเดียวกัน เพื่อไม่ให้ exit มาถึงก่อน output ก้อนสุดท้าย
- **รวม output ที่ออกมาติดกันภายใน 4 ms เป็นก้อนเดียว** (สูงสุด 256 KB) ใน `src-tauri/src/terminal.rs` ช่วงหน่วงนี้สั้นกว่า 1 frame จึงไม่กระทบการพิมพ์
- **CSP:** meta CSP ใน `index.html` (ใช้ร่วมกับ Electron) ไม่มี `ipc:` / `http://ipc.localhost` ทำให้ invoke ทุกตัวถูกบล็อกจาก fetch
  แล้วถอยไปใช้ `postMessage` ที่ช้ากว่า ตอนนี้ build ของ Tauri เติมให้แล้วใน `vite.tauri.config.ts`

## ที่ยังเหลือ

- RAM ของ terminal ยังสูงกว่า Electron ~1.6 เท่า และ CPU ตอนพักสูงกว่าเล็กน้อย
  (CPU ตอนพักแก้แล้ว และการส่ง bytes ดิบที่ลองแล้วไม่ได้ผล ดู [`terminal-perf.md`](./terminal-perf.md))
- พบระหว่างวัด และเป็นทั้งใน Electron และ Tauri: repo ที่มี lane เยอะมาก (เช่น git/git) ทำให้ช่อง graph กว้างจนชื่อ commit ตกขอบจอ
  เพราะ `graphW` ใน `GraphView.vue` ไม่มีเพดาน **ตัดสินใจปล่อยไว้ก่อน**
