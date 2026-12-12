# RAM ของ terminal ตอน output หนัก (12/12/2026)

ต่อจาก `docs/terminal-perf.md` (branch `tauri`) ซึ่งยังไม่รู้ว่า RAM ที่ขึ้นตอน output หนักไปอยู่ที่ process ไหน และค้างอยู่หรือไม่
รอบนี้วัดแยกตาม process ดูทั้ง timeline หลัง output จบ แล้วลอง 4 วิธี: สั่ง GC เอง, ส่ง output เป็น bytes, xterm WebGL addon
และเปลี่ยน emulator เป็น ghostty-web

**สรุป:** ไม่มี RAM ค้าง ทั้ง main และ renderer คืนเองภายใน ~20 วินาทีหลัง output จบ ปัญหาจริงมีแค่ช่วงที่ output ไหลอยู่
ซึ่ง RAM ขึ้นชั่วคราว ~140 MB มีแค่ ghostty-web ที่ลดได้ (~50 MB) แต่วาดภาษาไทยผิด ทั้ง 4 วิธีจึงไม่ได้เก็บไว้
โค้ดของแอปยังเหมือนเดิม

## วิธีวัด

- spec: `tests/e2e/terminal-memory-bench.spec.ts` ต้อง `pnpm build` ก่อน แล้วรันด้วย
  `GITCANO_BENCH=1 GITCANO_BENCH_LABEL=<ชื่อ> pnpm exec playwright test tests/e2e/terminal-memory-bench.spec.ts`
  (ตัวเลือกอื่นอยู่ที่หัวไฟล์ spec: GPU render, เปิด/ไม่เปิด `--expose-gc`, ภาพหน้าจอภาษาไทย)
- เปิด terminal (cmd) แล้วรัน `git log --stat --color=always` ของ repo นี้ 20 รอบติดกัน (ราว 12 MB, 266k บรรทัด)
  spec ส่งคำสั่งเข้า PTY ตรงๆ ผ่าน `window.api.terminalWrite` และจับว่า output จบจาก stream ไม่ได้อ่านจากจอ
  เพื่อให้ใช้ได้กับ emulator ทุกตัว
- RAM คือ private bytes จาก `app.getAppMetrics()` แยกตามชนิด process: Browser = main, Tab = renderer, GPU
- จุดวัด: เปิด terminal แล้ว 5 วินาที, ค่าสูงสุดระหว่าง output (วัดทุก 1 วินาที) และทุก 5 วินาทีนับจากที่ marker ท้าย output มาถึง
  renderer ไปจนครบ 60 วินาที
- Electron build `out/` ยังไม่ได้ package, CPU render (ค่าเริ่มต้นบน Windows) เว้นแต่ระบุไว้, วัดอย่างละ 2 รอบ
- ระหว่างวัด working tree ถูกสลับจาก `main` ไป `tauri` (15:23) รอบหลังจากนั้นจึงเป็น Electron build ของ branch `tauri`
  แต่เส้นทางของ output terminal เหมือนกันทั้งสอง branch: `src/main/terminal.ts` และ `terminalStream.ts` ตรงกันทุกบรรทัด
  และ `TerminalView.vue` ต่างแค่การโหลดฟอนต์ ตัวเลขจึงเทียบกันได้

## RAM ไปอยู่ที่ไหน

| ช่วง | รวม | main | renderer | GPU |
|---|---|---|---|---|
| เปิด terminal | 166–169 MB | 62–65 | 78–81 | 23 |
| สูงสุดระหว่าง output | 306–336 MB | 117–122 | 170–193 | 23 |
| หลัง output จบ 10 วินาที | 220–332 MB | 115–121 | 82–189 | 23 |
| หลัง output จบ 20 วินาที | 163–166 MB | 58–61 | 80–85 | 23 |
| หลัง output จบ 60 วินาที | 160–164 MB | 57–60 | 80–85 | 22–23 |

(4 รอบที่ไม่มีการสั่ง GC: เปิดแอปปกติ 2 รอบ และเปิดด้วย `--js-flags=--expose-gc` 2 รอบ ผลไม่ต่างกัน)

- **renderer** ขึ้น ~90 MB ระหว่าง output ส่วนนี้ไม่ได้อยู่ใน JS heap (สูงสุดแค่ ~25 MB) แต่เป็นหน่วยความจำฝั่ง Blink
  ที่มาจาก DOM renderer ของ xterm ซึ่งสร้าง `<span>` ใหม่ทุกแถวทุก frame xterm ยังวาดตามหลัง stream อยู่ได้ถึง ~10 วินาที
  หลัง output ชุดสุดท้ายมาถึง แล้วจึงคืน RAM
- **main** ขึ้น ~55 MB ทั้งที่ JS heap มีแค่ 6–8 MB ส่วนนี้คือ buffer ฝั่ง native (socket ของ PTY และข้อความ IPC)
  แล้ว V8 คืนเองที่ 15–20 วินาทีหลัง output จบ
- **GPU** ไม่เปลี่ยนเลย

## สิ่งที่ลองแล้วไม่เอา

### 1. ให้ main สั่ง `gc()` เองเมื่อ output เงียบไป 3 วินาที

ใช้ `v8.setFlagsFromString('--expose-gc')` + `vm.runInNewContext('gc')` แล้วเรียกเมื่อ output เกิน 1M ตัวอักษรและเงียบไป 3 วินาที
ตอนแรกดูเหมือนได้ผล เพราะวัดแค่จุดเดียวที่ 15 วินาทีหลังจอแสดงผลครบ: ไม่มี GC ได้ 221–229 MB มี GC ได้ 162 MB
แต่พอวัดเป็น timeline ทุก 5 วินาที ทั้งแบบที่มีและไม่มี GC คืน RAM ที่จุดเดียวกัน (15–20 วินาทีหลัง output จบ) และลงไปที่ ~162 MB เท่ากัน
ตัวเลขชุดแรกจึงเป็นแค่จังหวะที่บังเอิญวัดตรงก่อนหรือหลังที่ V8 คืน RAM ไม่ได้เป็นผลจาก GC ที่เพิ่ม **ถอดออกแล้ว อย่าลองซ้ำ**

### 2. ส่ง output เป็น bytes แทน string

main แปลงก้อน output เป็น `Buffer` (UTF-8) ก่อน `webContents.send` แล้ว renderer ส่ง `Uint8Array` ให้ `term.write` decode เอง
(node-pty บน Windows บังคับ decode เป็น UTF-8 string และตั้ง `encoding: null` ไม่ได้ main จึงต้องแปลงกลับเป็น bytes เอง)

| | string | bytes |
|---|---|---|
| สูงสุดระหว่าง output: รวม | 307–310 MB | 312–320 MB |
| สูงสุดระหว่าง output: renderer | 172–173 MB | 179–181 MB |
| เวลาจนจบ | 90.5–90.6 วินาที | 90.6–100.3 วินาที |

ไม่ลดลงเลย เพราะ RAM ที่ขึ้นระหว่าง output มาจาก DOM ไม่ได้มาจาก string ที่ส่งข้าม IPC **อย่าลองซ้ำ**

### 3. xterm WebGL addon (`@xterm/addon-webgl` 0.19.0) แทน DOM renderer

WebGL ใช้ได้แม้ตอน CPU render (Chromium วาด WebGL ด้วย CPU แทน) ข้อความ `echo` ภาษาไทยออกมาอ่านได้
แต่ไม่ได้ทดสอบ TUI เพราะตัวเลข RAM ตัดสินไปแล้ว

| | DOM, CPU render | WebGL, CPU render | DOM, GPU render | WebGL, GPU render |
|---|---|---|---|---|
| เปิด terminal: รวม | 166–169 MB | 265–268 MB | 371–376 MB | 416–417 MB |
| เปิด terminal: GPU process | 23 | **117–118** | 228–236 | 270–272 |
| สูงสุดระหว่าง output: รวม | 306–336 MB | 370–375 MB | 453–460 MB | 429–434 MB |
| สูงสุดระหว่าง output: renderer | 170–193 | 147–149 | 168–170 | 148–149 |
| หลัง output จบ (คืน RAM แล้ว) | ~162 MB | 254–256 MB | 297–298 MB | 304–307 MB |
| เวลาจนจบ | 78–108 วินาที | 127–145 วินาที | 97–98 วินาที | 86–89 วินาที |

- renderer ลดลงแค่ ~25 MB ช่วง output แต่ GPU process เพิ่มขึ้น ~95 MB ตลอดเวลาที่เปิด terminal อยู่ จึงแย่ลงทั้งตอนพักและตอนสูงสุด
- ตอน CPU render ยังช้าลง ~40% ด้วย
- **ถอดออกแล้ว อย่าลองซ้ำ** (ส่วนเรื่องภาษาไทยใน TUI ดู `src/renderer/src/components/AGENTS.md`)

แถม: **GPU render (Settings → Rendering) ทำให้ GPU process ใหญ่ขึ้น ~210 MB** ตั้งแต่ยังไม่มี output เลย
ค่าเริ่มต้นที่เป็น CPU render บน Windows จึงถูกแล้วในแง่ RAM

### 4. ghostty-web 0.4.0 (Coder) แทน xterm.js

prototype แบบชั่วคราวใน `TerminalView.vue`: สร้าง terminal ด้วย ghostty-web แล้วใช้ `FitAddon` ของมันแทน `fitGrid()`
ส่วนที่ ghostty-web ไม่มี (unicode11, image addon, web-links, character joiner ภาษาไทย, `onRender` สำหรับ `markBars()`,
`minimumContrastRatio`, `refresh()`) ปิดไว้ทั้งหมด จุดที่ต้องรู้ถ้าจะลองอีก:

- loader ที่มากับ package โหลด WASM จาก `data:` URL ซึ่ง CSP ของแอป (`connect-src 'self'`) บล็อก
  ต้อง import `ghostty-web/ghostty-vt.wasm?url` แล้วส่ง `Ghostty.load(url)` เข้า option `ghostty` เอง (asset ~423 KB)
- ghostty-web ไม่รับคีย์บอร์ดผ่าน `.xterm-helper-textarea` spec จึงเปลี่ยนไปส่งคำสั่งเข้า PTY ตรงๆ ผ่าน `terminalWrite`

| | DOM (xterm) | ghostty-web |
|---|---|---|
| เปิด terminal: รวม | 166–169 MB | 186 MB |
| เปิด terminal: renderer | 78–81 | 98–102 |
| สูงสุดระหว่าง output: รวม | 306–336 MB | **262–269 MB** |
| สูงสุดระหว่าง output: renderer | 170–193 | **127–132** |
| หลัง output จบ (คืน RAM แล้ว) | 160–164 MB | 161–164 MB |
| เวลาจนจบ | 78–108 วินาที | 81–83 วินาที |

- ค่าสูงสุดลดลง ~50 MB (มาจาก renderer ทั้งหมด) แต่ตอนเปิด terminal เฉยๆ ใช้มากกว่า ~20 MB หลังจบเท่ากัน
- **ภาษาไทยผิด** (ทดสอบด้วย `echo สวัสดี น้ำที่นี่ จำ กิ๊ก ปู่ ฤๅษี`):
  - `น้ำที่นี่` กลายเป็น `น้ที่นี่` เพราะสระอำหายและวรรณยุกต์ซ้อนกัน
  - `จำ กิ๊ก` ช่องว่างหายจนติดกันเป็น `จำกิ๊ก` แปลว่านับความกว้างของสระอำไม่ตรงกับ shell
  - วรรณยุกต์ที่อยู่เหนือสระบนถูกตัดออก (`ปู่` ไม่มีไม้เอก)
- ยังขาดของที่แอปใช้อยู่อีกมาก (Sixel/iTerm image, joiner, การวาด block art/rail, contrast) และมี bug เรื่อง grapheme เปิดอยู่
  (#200, #215)
- **ถอดออกแล้ว** จะกลับมาดูใหม่ก็ต่อเมื่อ ghostty-web วาดข้อความไทยชุดข้างบนได้ถูก เพราะ RAM ที่ลดได้มีแค่ค่าสูงสุดชั่วคราว

## ที่ยังเหลือ

- ค่าสูงสุดระหว่าง output (~+140 MB ชั่วคราว) แบ่งเป็น renderer ~+90 MB (DOM ของ xterm) และ main ~+55 MB
  ส่วนของ main ไม่ขึ้นกับว่าใช้ emulator ตัวไหน (ghostty-web ก็ขึ้นเท่ากัน)
- ตัวเลือกที่ยังไม่ได้ลองมีแค่ wterm (Vercel Labs, DOM ที่อัปเดตเฉพาะแถวที่เปลี่ยน, API ของตัวเอง, ยังติดป้าย experiment)
  ต้องเขียน `TerminalView` ใหม่ทั้งหมด และยังไม่มีหลักฐานว่าวาดภาษาไทยได้
- flow control ลองไปแล้วใน `docs/terminal-perf.md` (ช้าลง 18–26% และ RAM สูงสุดไม่ลด)
