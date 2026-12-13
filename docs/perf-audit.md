# ตรวจหาจุดลด CPU / RAM (12/12/2026)

ไล่อ่านทั้งโปรเจกต์ (main process, store, component ที่หนัก, timer, watcher) เพื่อหาจุดที่ยังลด CPU / RAM ได้
หลังงานรอบก่อน ([`commit-graph.md`](./commit-graph.md) และ docs บน branch `tauri`: `terminal-perf.md`, `terminal-memory.md`,
`repo-switch-perf.md`) เจอ 6 จุด ทำ 3 จุด และวัดแล้วไม่เอา 2 จุด อีก 1 จุดตรวจผิดเพราะทำไว้แล้ว

## สิ่งที่แก้

1. **ไม่เขียนทับรายชื่อ branch ถ้าไม่มีอะไรเปลี่ยน** (`stores/repo.ts`, `sameBranches()`)
   - เดิม `refresh()` แทน `branchList` ด้วย object ใหม่ทุกครั้ง แม้ watcher หรือ focus จะไม่เจออะไรใหม่
     Sidebar จึงต้องเทียบทุกแถวใหม่ และ CommandPalette ต้องคำนวณรายการใหม่ทุกครั้ง
   - ตอนนี้เทียบ name / current / detached / commitHash / ahead / behind ก่อน แบบเดียวกับที่ `sameLog()` ทำกับ log
2. **Toast นับถอยหลังด้วย CSS แทน ticker 50 ms** (`stores/uiTransient.ts`, `App.vue`, `modern-ui.css`)
   - เดิมมี `setInterval` 50 ms สร้าง array `toasts` ใหม่และวาดวงแหวนใหม่ ~20 ครั้ง/วินาที ตลอดที่ยังมี toast ค้างอยู่ (ไม่เกิน 15 วินาที)
     (ค้างอยู่ในหัวข้อ "ที่ยังเหลือ" ของ `terminal-perf.md`)
   - ตอนนี้ toast แต่ละตัวมี `setTimeout` ตัวเดียว ส่วนวงแหวนเป็น CSS animation ที่เล่นครั้งเดียวจบ
     (`pathLength="100"` ระยะเวลามาจาก `--toast-life`) และหยุดตาม class `paused` ตัวเดียวกับที่หยุด timer
   - animation นี้จบเองเมื่อ toast หาย จึงไม่ใช่ animation วนไม่หยุด และได้รับยกเว้นจากกฎ reduced-motion ของทั้งแอป
     เพราะวงแหวนบอกเวลาที่เหลือ ไม่ได้มีไว้ตกแต่ง
3. **local / remote branch วาดเฉพาะแถวที่เห็น** (`Sidebar.vue`, `useListWindow()`)
   - ปัญหาเดียวกับ TAGS ก่อนแก้ (`repo-switch-perf.md`): repo ที่มี remote branch หลายร้อยตัว ต้องสร้าง DOM ใหม่ทั้งหมดทุกครั้งที่สลับ tab
   - ย้าย windowing ของ TAGS ไปเป็น helper เดียวกันทั้ง 3 รายการ ทั้ง overscan 8 แถว ระยะห่างแถวที่วัดจาก DOM และ Home / End ที่ไปถึงแถวแรก / แถวสุดท้ายจริง

ทั้ง 3 ข้อผ่าน e2e ครบชุด (190 passed) **ยังไม่ได้วัดเป็นตัวเลข** ผลจะเห็นชัดใน repo ที่มี branch เยอะ หรือตอนที่ toast ค้างอยู่

## สิ่งที่วัดแล้วไม่เอา

### 1. กรอง event ของ worktree watcher ที่มาจากไฟล์ที่ git ignore

อาการ: ระหว่าง `pnpm install` / build ใน repo ที่เปิดอยู่ ไฟล์ใน `node_modules` / `out/` ทำให้ watcher สั่ง `git status`
ทุก 2 วินาที (max-wait ของ `emitRepoChanged`) แล้วผลลัพธ์ถูกทิ้งเพราะ status ไม่เปลี่ยน
ส่วน repo ที่ไม่ได้เปิดอยู่ก็ยังส่ง event ข้าม IPC มาให้ renderer ทิ้ง

วัดบน repo นี้ (277 ไฟล์ Windows) เฉลี่ย 10 ครั้ง:

| คำสั่ง | เวลา |
|---|---|
| `git status --porcelain=v2 -b -u` | 71 ms (59–95) |
| `git check-ignore --stdin` | 56 ms |

- ทั้งหมดคิดเป็นราว 3–4% ของ CPU 1 core และเกิดเฉพาะตอน build / install (~5 ครั้งต่อการ build หนึ่งรอบ)
- เรียก `check-ignore` ก่อน `status` ไม่ประหยัดอะไร เพราะบน Windows เวลาส่วนใหญ่หมดไปกับการเปิด process ของ git
- วิธีเดียวที่ประหยัดจริงคือเก็บรายชื่อโฟลเดอร์ที่ถูก ignore ไว้ใน main แต่ต้องเรียก git เพิ่มต่อ repo
  และต้องคอยอัปเดตเมื่อ `.gitignore` เปลี่ยนหรือมีโฟลเดอร์ใหม่ ซึ่งไม่คุ้มกับที่ได้
- event ของ repo ที่ไม่ได้เปิดอยู่ไม่ได้เรียก git เลย เสียแค่ IPC ครั้งเดียวต่อช่วงที่มีไฟล์เปลี่ยนเป็นชุด
- ไม่กระทบกล่อง Ignored ใน Changes panel เพราะกล่องนั้นไม่ได้โหลดใหม่จาก watcher อยู่แล้ว

**อย่าลองซ้ำ** เว้นแต่จะเจอ repo ที่ `git status` ใช้เวลาเป็นวินาที (หลักหมื่นไฟล์ขึ้นไป)

### 2. เลิกโหลด overlay ทั้ง 11 ตัวล่วงหน้าตอนแอปว่าง

`App.vue` โหลด chunk ของ DiffView, ConflictView, ToolsModal, CommandPalette และตัวอื่นด้วย `requestIdleCallback`
ไว้ก่อน เพื่อให้เปิดครั้งแรกไม่ต้องรอ ลองปิดส่วนนี้แล้ววัด build `out/` (เปิดแอปกับ repo เดียว รอ 8 วินาที, GC แล้ววัด, อย่างละ 3 รอบ):

| | โหลดล่วงหน้า (เดิม) | ไม่โหลดล่วงหน้า |
|---|---|---|
| JS heap ของ renderer | 7.8 MB | 7.3 MB |
| RAM ของ renderer (private) | 52.8–60.7 MB | 53.5–55.6 MB |
| RAM รวมทั้งแอป | 124.8–132.3 MB | 124.6–126.5 MB |
| เปิด Settings ครั้งแรก | 6–10 ms | 16–44 ms |
| เปิด palette ครั้งแรก | 25–54 ms | 33–68 ms |

- ที่ลดลงแน่นอนคือ heap 0.5 MB ส่วน RAM ของ renderer และ RAM รวม ช่วงตัวเลขของสองแบบซ้อนกันจนแยกจากการแกว่งไม่ได้
- ใช้งานจริงจะลดได้น้อยกว่านี้อีก เพราะ DiffView ถูกเปิดแทบทุกครั้งที่คลิกไฟล์ ส่วนที่ประหยัดได้จริงมีแค่ overlay ที่ไม่เคยเปิดเลยทั้ง session
- ฝั่งที่เสียไปเห็นได้ทุกรอบ: Settings เปิดครั้งแรกช้าลง 10–35 ms

วิธีวัด: spec ชั่วคราวเปิดแอปผ่าน `launchApp` อ่าน RAM จาก `app.getAppMetrics()` และ heap ผ่าน CDP
(`HeapProfiler.collectGarbage` + `Runtime.getHeapUsage`) แล้วจับเวลาเปิด overlay ด้วย `MutationObserver` + `page.keyboard.press`
spec นี้ไม่ได้เก็บไว้ ข้อควรรู้ถ้าจะเขียนใหม่:

- หน้าต่าง e2e อยู่นอกจอ ทำให้ `requestAnimationFrame` ไม่ทำงานเลย จึงใช้ rAF จับเวลาไม่ได้
- `KeyboardEvent` ที่ dispatch เองเปิด palette ไม่ขึ้น เพราะ App มี handler `keydown` สองตัวที่รับ Ctrl+P
  event จริงที่ถูก `preventDefault` แล้วจะไม่ถูกตัวที่สองสลับปิด ต้องกดผ่าน `page.keyboard.press`

## ตรวจผิด

- **ConflictView** ตอนตรวจนึกว่าวาดทุกบรรทัด แต่จริงๆ ทั้ง ours / theirs / output ใช้ `windowFor()` อยู่แล้ว
