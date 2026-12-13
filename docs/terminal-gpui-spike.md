# Spike: terminal แบบ native ด้วย GPUI + alacritty_terminal (13/12/2026)

ต่อจาก [`terminal-memory.md`](./terminal-memory.md) และ [`terminal-perf.md`](./terminal-perf.md) ปัญหาที่เหลือคือ **ตอน output หนัก
terminal หน่วงและ CPU สูง** spike นี้วัดว่าถ้าย้ายทั้งการ parse และการวาดไปเป็น native ใน Rust (ไม่มี webview และไม่มี IPC)
จะลด CPU ได้แค่ไหน เพื่อใช้ตัดสินว่าควรกลับไปพัฒนาต่อบน Tauri หรือไม่

โค้ดอยู่ที่ `spikes/gpui-term/` และไม่ได้เป็นส่วนหนึ่งของแอป ทั้ง pnpm และ `src-tauri` ไม่ build มัน

## สรุป

- **CPU ตอน output หนักลดจาก ~150–165% เหลือ ~18–19%** (ลดลงราว 8–9 เท่า) RAM สูงสุดของ terminal อยู่ที่ 39 MB
  output จบเร็วขึ้นด้วย (41 วินาที เทียบกับ Tauri 49 และ Electron 54 วินาที)
- **การ parse ไม่ใช่ต้นทุนหลัก** `alacritty_terminal` parse อย่างเดียวใช้ CPU แค่ 4–5% และ RAM 16 MB
  ต้นทุนจริงอยู่ที่การส่ง output ข้าม IPC กับการวาดใน webview
- **conhost (ConPTY) ใช้ CPU ~22–26% เท่ากันทุกตัว** ส่วนนี้ไม่มีวิธีไหนลดได้บน Windows
- **ภาษาไทยออกมาเท่ากับ xterm** parse ถูกต้องครบ ไม้เอกที่ต้องยกสูงก็ถูกวาด แต่ที่ 13px เล็กมาก ซึ่ง xterm ก็เป็นแบบเดียวกัน
- spike นี้ยังไม่ตอบเรื่อง **การฝัง terminal เข้าไปในหน้าต่างแอป** ดู [ทางต่อ](#ทางต่อ)

## วิธีวัด

- เครื่องเดียวกับ [`tauri-benchmark-windows.md`](./tauri-benchmark-windows.md) (Windows 11 Pro build 26300, Ryzen 5 4600H)
- workload เดียวกับ `tests/e2e/terminal-memory-bench.spec.ts`
  1. เปิด cmd ใน repo นี้ รอ prompt แล้วรออีก 5 วินาที
  2. รัน `git log --stat --color=always` 20 รอบติดกัน แล้ว `echo BENCH-DONE`
  3. รออีก 65 วินาทีหลัง marker มาถึง
- ทุกตัววัดด้วยสคริปต์เดียวกัน `spikes/gpui-term/bench.ps1` ซึ่ง sample ทุก process ของแอป (รวม process ลูก) ทุก 1 วินาที
  - CPU คิดจาก CPU time ที่เพิ่มขึ้น (100% = 1 core)
  - RAM คือ private bytes ตัวเดียวกับใน `terminal-memory.md`
  - แยก process ตามหน้าที่: main / renderer / gpu / webview (process browser ของ WebView2) / conhost / git
  - "ช่วง output" คือตั้งแต่ `git.exe` ตัวแรกถึงตัวสุดท้ายที่รันใต้ cmd ทุกตัวจึงถูกตัดช่วงด้วยวิธีเดียวกัน
- ตัวที่วัด:
  - **GPUI**: `gpui-term.exe` ใช้ GPUI 0.3.0 + `alacritty_terminal` 0.26 + `portable-pty` 0.9 (ตัวเดียวกับ Tauri)
    หน้าต่าง 120×30 วาดทุกแถวด้วย `StyledText` รวมการวาดเป็น 1 ครั้งต่อ 8 ms
  - **parse อย่างเดียว**: binary เดียวกันกับ `--headless` คือ parse เข้า grid ของ alacritty แต่ไม่เปิดหน้าต่าง
  - **Electron**: `out/` ของ branch `tauri` (`pnpm build`) ขับด้วย Playwright spec เดิม
  - **Tauri**: release build (`pnpm tauri build --no-bundle`) ขับผ่าน CDP เข้า WebView2 ตัวจริงด้วย `tauri-driver.mjs`
    (ไม่ใช้ e2e target เพราะตัวนั้นใช้ WebSocket bridge แทน IPC ของ Tauri ตัวเลขจึงจะไม่ตรงกับของจริง)
- วัดตัวละ 2 รอบ ตัวเลขในตารางเป็นช่วงของทั้งสองรอบ

## ผล

ตัวเลขของ GPUI และ parse อย่างเดียวคือ process ของ terminal ตัวเดียว ส่วน Electron/Tauri คือทั้งแอป
แต่ส่วนที่เพิ่มขึ้นระหว่าง output มาจาก terminal ทั้งหมด

| | GPUI | parse อย่างเดียว | Electron | Tauri |
|---|---|---|---|---|
| CPU เฉลี่ยช่วง output | **18–19%** | 4–5% | 161–164% | 152–155% |
| CPU สูงสุด (ต่อวินาที) | 27–30% | 8–13% | 192–204% | 190–193% |
| เวลาตั้งแต่เริ่มจนแอปกลับมานิ่ง | **41–42 วินาที** | 40–44 วินาที | 54–55 วินาที | 49–50 วินาที |
| RAM ก่อน output (เปิด terminal แล้ว) | 30 MB | 10 MB | 168–173 MB | 164–169 MB |
| RAM สูงสุด | 39 MB | 16 MB | 318–321 MB | 378–380 MB |
| RAM หลัง output จบ 60 วินาที | 38 MB | 16 MB | 162 MB | 199–201 MB |

CPU เฉลี่ยช่วง output แยกตาม process:

| | GPUI | Electron | Tauri |
|---|---|---|---|
| ตัวแอป / main | 18–19% | main 82–85% | main 37–38% |
| renderer | — | 60–61% | 74–76% |
| GPU process | — | 18–19% | 23–24% |
| process browser ของ WebView2 | — | — | 18–19% |
| conhost (ConPTY) | 25–26% | 23–26% | 23% |
| git (workload) | 49–51% | 54–57% | 53–56% |

- **Electron:** main ใช้ CPU มากที่สุด (node-pty + ส่ง IPC) รองลงมาคือ renderer (xterm parse + วาด DOM)
- **Tauri:** main ใน Rust ใช้น้อยกว่า Electron ครึ่งหนึ่ง แต่ renderer ใช้มากขึ้น และมีต้นทุนของ WebView2 เพิ่มเข้ามา
  ผลรวมจึงใกล้กับ Electron
- **Tauri หลัง output จบ RAM ไม่กลับไปเท่าก่อนเริ่ม** (+~35 MB ยังค้างที่ 60 วินาที) ส่วน Electron กลับลงมาเท่าเดิม
- **ข้อจำกัดของการเทียบ:** หน้าต่างของ spike มีขนาดคงที่ 120×30 ส่วน Electron/Tauri ใช้ขนาด panel ตาม layout เริ่มต้นของแอป
  จำนวนแถวที่ต้องวาดต่อ frame จึงไม่เท่ากันพอดี แต่ไม่ได้ต่างกันหลายเท่า

## ภาษาไทย

ทดสอบด้วย `echo สวัสดี น้ำที่นี่ จำ กิ๊ก ปู่ ฤๅษี` (ชุดเดียวกับที่ ghostty-web ไม่ผ่านใน `terminal-memory.md`)

- **parse ถูกต้องครบ** (ตรวจจาก cell ใน grid ด้วย `GPUI_TERM_DEBUG_THAI=1`)
  - `ที่` อยู่ใน cell เดียวเป็น ท + ี + ่
  - สระอำมี cell ของตัวเอง ช่องว่างระหว่าง `จำ กิ๊ก` จึงอยู่ครบ
  - ไม้ตรีบน `กิ๊ก` และวรรณยุกต์บน `ปู่` ถูกเก็บไว้ครบ
- **การวาด:** ไม้เอกที่ต้องยกขึ้นเหนือสระบน (`ที่`, `นี่`) หรือเลื่อนหลบหางตัวอักษร (`ปู่`) ที่ 13px เหลือเพียงราว 2×2 pixel
  ดูด้วยตาแล้วเหมือนหายไป
  - ยืนยันว่าถูกวาดจริงด้วยการเทียบภาพหน้าจอระหว่างข้อความที่มีกับไม่มี U+0E48 (`GPUI_TERM_PROBE_NO_MAI_EK=1`)
    ต่างกันตรงตำแหน่งไม้เอกครบทุกคำ ทั้งใน grid ของ terminal และในข้อความที่ GPUI วาดตรงๆ ที่ 13/16/20/32px
  - xterm ใน Electron (ภาพจาก `GITCANO_BENCH_SHOT`) ก็ออกมาแบบเดียวกัน
  - สรุปคือเท่ากับของเดิม ไม่ใช่ข้อบกพร่องของ GPUI
- ยังไม่ได้ทดสอบ: TUI ที่มีภาษาไทย, การพิมพ์ผ่าน IME, ฟอนต์อื่นที่ผู้ใช้ตั้งเอง (spike ใช้ Cascadia Mono แล้วปล่อยให้ DirectWrite เลือก fallback สำหรับภาษาไทยเอง)

## สิ่งที่ spike ยังไม่มี

spike วาดแค่ตัวอักษรกับสีพื้นหลัง ยังไม่มี:
- cursor, ตัวหนา/ขีดเส้นใต้, selection/copy
- เลื่อนดู scrollback, link, รูป (Sixel/iTerm), การวาด block art แบบที่ `TerminalView.vue` ทำ
- การรับคีย์บอร์ด/IME และการ resize

ส่วนที่ทำงานตลอดเวลาตอน output ไหล (parse + วาด) มีครบแล้ว ของที่ขาดส่วนใหญ่ทำงานเฉพาะตอนผู้ใช้โต้ตอบ
จึงไม่น่าทำให้ CPU ตอน output หนักขึ้นมาก แต่ยังไม่ได้วัด

## ทางต่อ

เรื่องที่ spike ยังไม่ตอบคือจะเอา terminal แบบนี้เข้าไปในแอปอย่างไร

**A. GPUI ทั้ง terminal (ตัวเลขชุดนี้)**
- GPUI กับ Tauri ต่างต้องคุม event loop บน main thread (โดยเฉพาะบน macOS) จึงน่าจะต้องแยกเป็น sidecar process
- จากนั้นต้องเอาหน้าต่างไปซ้อนบนตำแหน่งของ panel ซึ่งต้องตามตำแหน่ง ขนาด DPI และ focus เอง
- HTML ของแอป (context menu, modal, toast) จะวาดทับบริเวณ terminal ไม่ได้
- ต้องเขียนส่วนที่ขาดตามหัวข้อข้างบนเองทั้งหมด
- ห้าม copy โค้ด terminal ของ Zed (`terminal_view`) มาใช้ก่อนตรวจ license เพราะเข้าใจว่าเป็น GPL ซึ่งใช้ร่วมกับ git-cano (MIT) ไม่ได้
  (ยังไม่ได้ตรวจ) ส่วนที่ใช้ได้แน่คือ `gpui` และ `alacritty_terminal` (Apache-2.0 ทั้งคู่)
- GPUI ยังไม่ถึง 1.0 API เปลี่ยนได้

**B. parse ใน Rust แล้วส่งเฉพาะหน้าจอไปให้ webview วาด**
- ใช้ `alacritty_terminal` ใน `src-tauri` ที่มีอยู่แล้ว ส่งเฉพาะแถวที่เปลี่ยนไม่เกิน ~60 ครั้ง/วินาทีแทน output ดิบ
  ปริมาณที่ข้าม IPC จะขึ้นกับขนาดจอ ไม่ขึ้นกับปริมาณ output
- ไม่มีปัญหาซ้อนหน้าต่าง ทำงานเหมือนกันทุก OS และภาษาไทยยังวาดด้วย browser เหมือนเดิม
- ต้นทุนที่รู้แล้ว: parse 4–5% (ตัวเลขจาก headless)
- ต้นทุนที่ยังไม่รู้: renderer ของ webview วาด 30 แถวต่อ frame กินเท่าไหร่ เพราะ 74–76% ของ renderer ใน Tauri ตอนนี้รวมทั้ง parse,
  การรับ IPC และการวาดของ xterm อยู่ด้วยกัน แยกออกจากกันไม่ได้
- ต้องเขียนตัววาดแทน xterm เอง (selection, link, scrollback, image)

ถ้าจะไปต่อ ควรวัดข้อ B ก่อน เพราะต้นทุนการรวมเข้าแอปต่ำกว่ามาก แล้วค่อยเลือกข้อ A ถ้าผลของ B ยังไม่พอ

## วิธีรันซ้ำ

```powershell
cd spikes\gpui-term
cargo build --release
pwsh -File bench.ps1 -Mode gpui        # หรือ headless
pwsh -File bench.ps1 -Mode electron    # ต้อง pnpm build ก่อน
pwsh -File bench.ps1 -Mode tauri       # ต้อง pnpm tauri build --no-bundle ก่อน
# ภาษาไทย: target\release\gpui-term.exe --thai --repo <repo>  แล้ว screenshot.ps1 -ProcessId <id> -OutFile <png>
```

ผลดิบ (CSV ต่อวินาที) อยู่ที่ `spikes/gpui-term/results/` ซึ่งไม่ถูก commit
