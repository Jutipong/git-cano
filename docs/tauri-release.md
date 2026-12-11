# Release ฝั่ง Tauri และการอัปเดตในแอป (Windows)

อัปเดตในแอปของ Tauri ทำงานแบบเดียวกับ Electron: เฉพาะแอปที่ติดตั้งบน Windows ที่ดาวน์โหลดและติดตั้งเองได้ ส่วน macOS และ dev build
ใช้ปุ่มเปิดหน้า release (`src-tauri/src/updater.rs` ↔ `src/main/updater.ts`)

ความต่างจาก Electron: ไฟล์อัปเดตต้อง**เซ็น**ด้วย private key ของเรา แอปตรวจลายเซ็นด้วย public key ที่ฝังอยู่ในแอป
(`plugins.updater.pubkey` ใน `src-tauri/tauri.conf.json`) ถ้า `pubkey` ว่าง แอปจะไม่เสนออัปเดตอัตโนมัติเลย (`update:canAuto` = `false`)

## ครั้งเดียว: สร้าง key

รันเองใน PowerShell (มีถามรหัสผ่าน — ตั้งไว้และเก็บให้ดี):

```powershell
pnpm tauri signer generate -w "$env:USERPROFILE\.tauri\git-cano.key"
```

- `git-cano.key` = **private key** — ห้าม commit, ห้ามแปะในแชต/issue; สำรองไว้ที่ปลอดภัย (password manager)
  **ถ้าหาย** แอปที่ติดตั้งไปแล้วจะรับอัปเดตที่เซ็นด้วย key ใหม่ไม่ได้ ผู้ใช้ต้องโหลด installer ไปติดตั้งเอง
- `git-cano.key.pub` = public key — เอาเนื้อหาไปใส่ `plugins.updater.pubkey` ใน `src-tauri/tauri.conf.json` แล้ว commit ได้

## ทุก release

1. ตั้งเวอร์ชันใน `package.json` (Tauri อ่านเวอร์ชันจากไฟล์นี้)
2. ตั้งรหัสผ่านของ key ใน session นี้ (ไม่ต้องเขียนลงไฟล์):
   ```powershell
   $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = Read-Host -MaskInput 'key password'
   ```
   key อ่านจาก `%USERPROFILE%\.tauri\git-cano.key` (หรือตั้ง `TAURI_SIGNING_PRIVATE_KEY` เป็น path/เนื้อหา key)
3. `pnpm tauri:release` → ได้ใน `release/`:
   - `git-cano-tauri-<version>-setup.exe` — installer
   - `git-cano-tauri-<version>-setup.exe.sig` — ลายเซ็น
   - `latest.json` — feed ที่แอปอ่าน (`releases/latest/download/latest.json`) ชี้ไปที่ installer ของ tag `v<version>`
4. สร้าง GitHub release ของ tag `v<version>` แนบ **ทั้งสามไฟล์** (ชื่อไฟล์ต้องตรงกับ URL ใน `latest.json`)
5. ตรวจ: `https://github.com/Jutipong/git-cano/releases/latest/download/latest.json` ได้ไฟล์ที่มีเวอร์ชันใหม่

สคริปต์เปิด `createUpdaterArtifacts` เฉพาะตอน release (ผ่าน `--config`) — `pnpm tauri:build` / `tauri:dev` ปกติจึงไม่ต้องมี key

## ยังต้องตัดสินใจก่อนออก Tauri ให้ผู้ใช้จริง

- **ผู้ใช้ Electron จะย้ายมาอย่างไร:** updater ของ Electron อ่าน `latest.yml` ส่วน Tauri อ่าน `latest.json` — อยู่ใน release เดียวกันได้
  แต่ installer ของสองตัวเป็นคนละแอปในสายตา Windows: Tauri ติดตั้งที่ `%LOCALAPPDATA%\Git Cano` และลง uninstall ชื่อ `Git Cano`
  ส่วน electron-builder ใช้โฟลเดอร์และ uninstall key ของตัวเอง — แต่ทั้งคู่สร้าง shortcut `Git Cano.lnk` ใน Start Menu ชื่อเดียวกัน
  (ตัวที่ติดตั้งทีหลังทับ) ถ้าให้ Electron อัปเดตไปเป็น installer ของ Tauri ผู้ใช้จะมีสองแอปค้างอยู่ — ต้องเลือกว่าจะให้ installer ของ
  Tauri ถอน Electron ออก, หรือให้ Electron รุ่นสุดท้ายบอกให้ไปโหลด Tauri เอง (ข้อมูลผู้ใช้ย้ายเองได้แล้วตอนเปิด Tauri ครั้งแรก —
  `src-tauri/src/migrate.rs`)
- **ชื่อไฟล์:** ตอนนี้ใช้ `git-cano-tauri-…` เพื่อไม่ทับ installer ของ Electron ใน `release/` — เปลี่ยนได้เมื่อเลิกออก Electron
