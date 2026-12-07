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

เครื่อง: Windows 11 Pro (build 26300), CPU AMD Ryzen 5 4600H, RAM 16 GB

| ส่วน | ผล (✅ / ❌ / ⏭ ข้าม) | หมายเหตุ |
|---|---|---|
| 2. `cargo test` | ✅ | passed 75 / failed 0 |
| 3. e2e (Chromium) | ✅ | passed 147 / failed 0 (skipped 40) — ต้องแก้ test harness 2 จุด: ให้ permission clipboard กับ Chromium และวัด margin จากขอบขวาจริงแทน `clientWidth` ที่ถูกปัดเศษ |
| 4.1 เปิด repo | ✅ | Ctrl+O เปิด dialog `Select Folder` ของ Windows; graph / branch / วันที่ `dd/mm/yyyy hh:mm` ครบ |
| 4.2 diff / ชื่อไฟล์ | ✅ | ชื่อ ASCII ไม่ถูกตัดหาง; ชื่อไฟล์ภาษาไทยใน commit เคยขึ้นเป็น `"\340\270..."` และ diff ว่าง — แก้แล้วทั้งสองฝั่ง (`-c core.quotepath=false` ทุกคำสั่ง: `runner.rs` / simple-git `config` ใน `repo.ts`) |
| 4.3 watcher | ✅ | ไฟล์ใหม่ขึ้นใน Changes ใน ~0.9 วินาที |
| 4.4 commit + undo | ✅ | |
| 4.5 fetch / push / pull | ✅ | push / pull กับ bare remote ในเครื่อง; fetch กับ GitHub (HTTPS + token) |
| 4.6 เปิด terminal | ✅ | |
| 4.7 pwsh | ✅ | `pwsh 1` |
| 4.8 cmd | ✅ | `cmd 1`; บรรทัดคำสั่งที่ cmd echo กลับมาไม่มีสระบน/ล่าง (`สวสด`) แต่ output ถูก — pwsh ไม่เป็น |
| 4.9 ไทยใน terminal | ✅ | |
| 4.10 ไทยใน opencode | ✅ | พิมพ์ยาว + backspace ไม่มีข้อความหายหรือค้าง (เช็คจาก buffer ของ xterm) |
| 4.11 Open in | ✅ | VS Code (ไม่มี Rider / Visual Studio ในเครื่อง) |
| 4.12 AI test | ⚠️ | ส่งถึง OpenRouter แต่ตอบ `User not found.` = key ไม่ถูกต้อง/ถูกยกเลิก (key เดียวกับ Electron) และ Electron ยังไม่ได้เลือก model |
| 4.13 copy / paste | ✅ | รวมข้อความไทย |
| 4.14 Ctrl+W | ✅ | confirm "Close repo" แล้วปิด tab + จบ shell หน้าต่างยังอยู่ |
| 4.15 ซูม | ✅ | 125% ทั้งหน้า; ดับเบิลคลิกใน terminal เลือกคำตรงตำแหน่ง |

ข้อ 4 ทดสอบโดยควบคุม WebView2 ตัวจริงผ่าน CDP (`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=…`) ไม่ใช่การพิมพ์ด้วยมือ — การพิมพ์ไทยผ่าน IME จริงยังไม่ได้ลอง
| 5. installer ติดตั้งได้ | ✅ | `Git Cano_1.9.12_x64-setup.exe` 3.49 MiB (Electron 121.3 MiB) ติดตั้งแบบ `/S` ไปที่ `%LOCALAPPDATA%\Git Cano` อยู่ร่วมกับตัว Electron ได้ |
| 5. memory Electron | ✅ | 189.1 MB (4 process), CPU 0.02 % |
| 5. memory Tauri | ✅ | 147.8 MB (`git-cano.exe` 13.6 + WebView2 6 process), CPU 0.03 % — น้อยกว่า Electron ~22 % |

ข้อ 5 วัดด้วย repo ชุดเดียวกัน 8 ตัว (session `Main` ของตัว Electron, active = git-cano) หลังเปิดแอปและปล่อยไว้ ~1 นาที โดยรวม private working
set (คอลัมน์ Memory ของ Task Manager) ของทุก process ใต้แอป และวัด CPU เฉลี่ย 15 วินาที เทียบกับทุก core
