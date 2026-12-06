# ทดสอบ Tauri บน Windows

แผนนี้ใช้กับ branch `tauri` บนเครื่อง Windows จริง เพื่อปิดความเสี่ยงที่ทดสอบบน Mac หรือ CI ไม่ได้ ได้แก่ WebView2 ตัวจริง, ภาษาไทยใน
terminal (ConPTY), pwsh/cmd และการเปิดแอปภายนอก

ทำตามทีละส่วน แล้วจดผลลงตาราง "ผลทดสอบ" ท้ายไฟล์ (หรือ copy ผลมาวางในแชต)

---

## 0. เตรียมเครื่อง (ทำครั้งเดียว)

| ต้องมี | วิธีเช็ค | ถ้ายังไม่มี |
|---|---|---|
| Git | `git --version` | https://git-scm.com |
| Node.js 22 + pnpm | `node -v`, `pnpm -v` | ใช้ตัวเดียวกับที่ build Electron |
| Rust | `rustc --version` | ดาวน์โหลด `rustup-init.exe` จาก https://rustup.rs แล้วกด Enter ตามค่าเริ่มต้น |
| Visual Studio C++ Build Tools | — | ถ้าตัวติดตั้ง Rust ถามหา ให้ติดตั้ง และเลือก "Desktop development with C++" |
| WebView2 | — | Windows 10/11 รุ่นใหม่มีอยู่แล้ว |

ติดตั้งเสร็จแล้ว **ปิด PowerShell แล้วเปิดใหม่** หนึ่งครั้ง

## 1. เอาโค้ดมา

```powershell
cd <โฟลเดอร์ git-cano>
git fetch
git switch tauri
git pull
pnpm install
```

## 2. เทสต์ Rust (สำคัญที่สุด)

```powershell
cargo build --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
```

(`cargo build` ก่อน เพราะเทสต์ interactive rebase ใช้ตัวแอปเป็น editor ของ git)

- ครั้งแรก compile นานหลายนาที
- **ผ่าน:** บรรทัดท้าย ๆ ขึ้น `test result: ok. N passed; 0 failed`
- **ล้ม:** copy ทุกบรรทัดที่มี `FAILED`, `panicked at`, `left:`, `right:` พร้อมข้อความรอบ ๆ มาให้ Claude

## 3. เทสต์ e2e กับ backend Rust

```powershell
pnpm exec playwright install chromium
$env:GITCANO_E2E_BROWSER = "chromium"
pnpm test:e2e:tauri
Remove-Item Env:GITCANO_E2E_BROWSER
```

- ใช้ Chromium ซึ่งเป็น engine เดียวกับ WebView2
- จดจำนวน `passed` / `failed` และชื่อเทสต์ที่ล้ม (บรรทัดที่ขึ้น `✘`)

## 4. ลองใช้แอปจริง

```powershell
pnpm tauri:dev
```

ครั้งแรกจะ compile นาน แล้วหน้าต่าง Git Cano (Tauri) จะเปิดขึ้นมา ลองตามรายการนี้:

| # | ลอง | สิ่งที่ควรเห็น |
|---|---|---|
| 4.1 | เปิด repo (Ctrl+O) | graph, branch, รายการไฟล์ขึ้นครบ วันที่เป็น `dd/mm/yyyy hh:mm` |
| 4.2 | คลิก commit / คลิกไฟล์ | diff ขึ้น ชื่อไฟล์ไม่ถูกตัดหาง (g, y, p, j) |
| 4.3 | แก้ไฟล์นอกแอป | รายการ Changes อัปเดตเองภายใน ~1 วินาที |
| 4.4 | stage → commit → กด Undo ใน toast | commit แล้ว undo ได้ |
| 4.5 | Fetch / Push / Pull (repo ที่มี remote) | ทำงานได้ ใช้ GitHub token / SSH key จาก Settings → Authentication |
| 4.6 | เปิด terminal (ปุ่มรูป terminal ในแถบ History) | shell เปิดในโฟลเดอร์ repo |
| 4.7 | Settings → Terminal เลือก **pwsh** แล้วเปิด terminal ใหม่ | tab ขึ้น `pwsh 1` (ถ้าไม่มี pwsh ต้องขึ้น `cmd 1`) |
| 4.8 | เลือก **cmd** | tab ขึ้น `cmd 1` |
| 4.9 | พิมพ์ `echo สวัสดี ทดสอบภาษาไทย` ใน terminal | ภาษาไทยแสดงถูก ไม่เป็นตัวต่างดาว |
| 4.10 | **ถ้ามี opencode:** เปิด `opencode` ใน terminal แล้วพิมพ์ไทยยาว ๆ ในช่อง prompt เช่น `สวัสดี ยังทำงานอยู่ไหม` | ข้อความไม่หาย ไม่มีเศษข้อความเก่าค้าง (**จุดเสี่ยงที่สุด**) |
| 4.11 | เมนู Open in → VS Code / Rider / Visual Studio (ที่มีในเครื่อง) | แอปนั้นเปิดขึ้นมา |
| 4.12 | Settings → AI กด Test (ถ้ามี token) | ขึ้น "Connected" |
| 4.13 | Ctrl+C / Ctrl+V ในช่อง commit message | copy/paste ได้ |
| 4.14 | Ctrl+W | ปิด tab repo (ไม่ใช่ปิดหน้าต่าง) |
| 4.15 | ซูม (Settings หรือปุ่ม 100% ล่างซ้าย) | ทั้งหน้าซูมตาม ตำแหน่งคลิกใน terminal ยังตรง |

**ถ้าเจอปัญหา:** ถ่ายภาพหน้าจอ และ copy ข้อความจากหน้าต่าง PowerShell ที่รัน `pnpm tauri:dev` (log ของ backend อยู่ที่นั่น
บรรทัดที่มี `WARN` / `ERR` สำคัญที่สุด)

## 5. Build installer แล้ววัด memory (ถ้าสะดวก)

```powershell
pnpm tauri build --bundles nsis
```

- ไฟล์อยู่ที่ `src-tauri\target\release\bundle\nsis\Git Cano_<version>_x64-setup.exe`
- ติดตั้ง (แอป Tauri กับแอป Electron อยู่คนละที่ ติดตั้งพร้อมกันได้)
- ตอนเปิดครั้งแรก แอป Tauri จะ **คัดลอก** settings / token / ตั้งค่า AI / recent จาก Git Cano ตัว Electron มาเอง (ไม่แก้ของเดิม)
  แต่ tab ของ workspace จะไม่ตามมา ต้องเปิด repo เอง

วัด memory ใน Task Manager (แท็บ Details):
1. เปิด repo เดียวกัน 3 ตัวในทั้งสองแอป ปล่อยทิ้งไว้ 1 นาที
2. **Electron:** รวม Memory ของทุก process ชื่อ `Git Cano.exe`
3. **Tauri:** รวม `git-cano.exe` + ทุก `msedgewebview2.exe` ที่เกิดหลังเปิดแอป (ดูคอลัมน์ Command line ว่ามีคำว่า `git-cano`)
4. ดู CPU ตอนปล่อยทิ้งไว้ด้วย

## 6. ส่งผลกลับ

`git pull` ก่อน แล้วกรอกตารางด้านล่าง แล้ว commit + push กลับมา หรือ copy ตารางมาวางในแชตก็ได้

---

## ผลทดสอบ

เครื่อง: Windows ___ (build ___), CPU ___, RAM ___

| ส่วน | ผล (✅ / ❌ / ⏭ ข้าม) | หมายเหตุ |
|---|---|---|
| 2. `cargo test` | | passed ___ / failed ___ |
| 3. e2e (Chromium) | | passed ___ / failed ___ |
| 4.1 เปิด repo | | |
| 4.2 diff / ชื่อไฟล์ | | |
| 4.3 watcher | | |
| 4.4 commit + undo | | |
| 4.5 fetch / push / pull | | |
| 4.6 เปิด terminal | | |
| 4.7 pwsh | | |
| 4.8 cmd | | |
| 4.9 ไทยใน terminal | | |
| 4.10 ไทยใน opencode | | |
| 4.11 Open in | | |
| 4.12 AI test | | |
| 4.13 copy / paste | | |
| 4.14 Ctrl+W | | |
| 4.15 ซูม | | |
| 5. installer ติดตั้งได้ | | |
| 5. memory Electron | | ___ MB, CPU ___ % |
| 5. memory Tauri | | ___ MB, CPU ___ % |
