# Release ฝั่ง Tauri และการอัปเดตในแอป (Windows)

อัปเดตในแอปของ Tauri ทำงานแบบเดียวกับ Electron: เฉพาะแอปที่ติดตั้งบน Windows ที่ดาวน์โหลดและติดตั้งเองได้ ส่วน macOS และ dev build
ใช้ปุ่มเปิดหน้า release (`src-tauri/src/updater.rs` ↔ `src/main/updater.ts`)

ความต่างจาก Electron: ไฟล์อัปเดตต้อง**เซ็น**ด้วย private key ของเรา แอปตรวจลายเซ็นด้วย public key ที่ฝังอยู่ในแอป
(`plugins.updater.pubkey` ใน `src-tauri/tauri.conf.json`) ถ้า `pubkey` ว่าง แอปจะไม่เสนออัปเดตอัตโนมัติเลย (`update:canAuto` = `false`)

## สองสายเวอร์ชันใน repo เดียว

| | Electron | Tauri |
|---|---|---|
| เวอร์ชัน | `1.x` (หยุดที่ 1.x) | `2.x` ขึ้นไป |
| ตั้งเวอร์ชันที่ | `package.json` | `src-tauri/tauri.conf.json` |
| ชื่อแอป / ติดตั้งที่ | `Git Cano` | `Git Cano Preview` (`%LOCALAPPDATA%\Git Cano Preview`) |
| release บน GitHub | ติ๊ก "Set as the latest release" ตามปกติ | **ห้ามติ๊ก** "Set as the latest release" |

ติดตั้งคู่กันได้ (คนละโฟลเดอร์ / รายการ uninstall / shortcut) ผู้ใช้จะเก็บ Electron ไว้หรือถอนออกก็ได้

แต่ละแอปเห็นเฉพาะสายของตัวเอง:
- **ปุ่มเช็คอัปเดตและ What's new** (renderer ที่ใช้ร่วมกัน): อ่านรายการ release แล้วเก็บเฉพาะ major เดียวกับแอปที่รันอยู่
  (`releasesForApp` ใน `src/renderer/src/stores/updater.ts`) — pre-release เห็นเฉพาะในแอปที่เป็น pre-release เอง
- **Electron ดาวน์โหลด**: electron-updater ตาม release ที่ติดป้าย latest และ `src/main/updater.ts` ปฏิเสธเวอร์ชันคนละ major อีกชั้น
- **Tauri ดาวน์โหลด**: อ่าน `latest.json` จาก tag ที่การเช็คเจอ (`releases/download/<tag>/latest.json`) ไม่ใช้ `releases/latest`
- **Electron ≤ 1.9.15 ที่ติดตั้งไปแล้ว** ยังเช็คกับ `/releases/latest` แบบเดิม — สิ่งเดียวที่กันไม่ให้เห็น 2.x คือ**ไม่ติดป้าย latest ให้
  release ของ Tauri** (ป้าย latest อยู่กับ 1.x ตัวล่าสุดเสมอ)

ข้อมูล: Tauri ดึง settings / token / tab / theme จาก Electron ครั้งแรกที่เปิด (`src-tauri/src/migrate.rs`) หลังจากนั้นสองแอปแยกกัน

## ตอนนี้: preview (ผู้ใช้โหลดไปติดตั้งเอง)

เวอร์ชัน `2.0.0-preview.N` เป็น GitHub pre-release ผู้ใช้ preview ได้รับแจ้งเมื่อมี preview ใหม่หรือ `2.0.0` ตัวจริง

1. ตั้ง `version` ใน `src-tauri/tauri.conf.json` (เช่น `2.0.0-preview.2`) แล้ว commit
2. `pnpm tauri build --bundles nsis` (ไม่ต้องมี key) → `src-tauri/target/release/bundle/nsis/Git Cano Preview_<version>_x64-setup.exe`
   — macOS: `pnpm tauri build --bundles dmg` บนเครื่อง Mac
3. `git tag v<version>` บน branch `tauri` แล้ว push branch + tag
4. สร้าง GitHub release จาก tag นั้น **ติ๊ก "Set as a pre-release"** (ไม่ติ๊ก latest) แนบ installer (+ `.dmg`)

ถ้าสร้าง key และใส่ `pubkey` ก่อนออก preview ตัวแรก ผู้ใช้ preview จะอัปเดตในแอปได้ (Windows) ทั้ง preview ถัดไปและตัวจริง — ใช้
`pnpm tauri:release` แทนข้อ 2 แล้วแนบ `.sig` + `latest.json` ด้วย ถ้ายังไม่มี key ผู้ใช้ต้องโหลด installer ไปติดตั้งเองทุกครั้ง

## ครั้งเดียว: สร้าง key

รันเองใน PowerShell (มีถามรหัสผ่าน — ตั้งไว้และเก็บให้ดี):

```powershell
pnpm tauri signer generate -w "$env:USERPROFILE\.tauri\git-cano.key"
```

- `git-cano.key` = **private key** — ห้าม commit, ห้ามแปะในแชต/issue; สำรองไว้ที่ปลอดภัย (password manager)
  **ถ้าหาย** แอปที่ติดตั้งไปแล้วจะรับอัปเดตที่เซ็นด้วย key ใหม่ไม่ได้ ผู้ใช้ต้องโหลด installer ไปติดตั้งเอง
- `git-cano.key.pub` = public key — เอาเนื้อหาไปใส่ `plugins.updater.pubkey` ใน `src-tauri/tauri.conf.json` แล้ว commit ได้

## Release ที่อัปเดตในแอปได้ (มี key แล้ว)

1. ตั้ง `version` ใน `src-tauri/tauri.conf.json`
2. ตั้งรหัสผ่านของ key ใน session นี้ (ไม่ต้องเขียนลงไฟล์):
   ```powershell
   $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = Read-Host -MaskInput 'key password'
   ```
   key อ่านจาก `%USERPROFILE%\.tauri\git-cano.key` (หรือตั้ง `TAURI_SIGNING_PRIVATE_KEY` เป็น path/เนื้อหา key)
3. `pnpm tauri:release` → ได้ใน `release/`:
   - `git-cano-tauri-<version>-setup.exe` — installer
   - `git-cano-tauri-<version>-setup.exe.sig` — ลายเซ็น
   - `latest.json` — feed ของ release นี้ ชี้ไปที่ installer ของ tag `v<version>`
4. สร้าง GitHub release ของ tag `v<version>` แนบ **ทั้งสามไฟล์** (ชื่อไฟล์ต้องตรงกับ URL ใน `latest.json`) — **ไม่ติ๊ก latest**
   (pre-release ติ๊ก "Set as a pre-release")
5. ตรวจ: `https://github.com/Jutipong/git-cano/releases/download/v<version>/latest.json` ได้ไฟล์ที่มีเวอร์ชันนี้

สคริปต์เปิด `createUpdaterArtifacts` เฉพาะตอน release (ผ่าน `--config`) — `pnpm tauri:build` / `tauri:dev` ปกติจึงไม่ต้องมี key
