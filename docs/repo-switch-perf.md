# ลด CPU ตอนสลับ tab repo (12/12/2026)

ต่อจาก [`terminal-perf.md`](./terminal-perf.md) ที่ยังเหลือเรื่องสลับ tab repo กิน CPU ~80–90% ทั้งสองตัว
วัดด้วย Electron build `out/` และ 3 repo เดิม (git/git, git-cano, vuetify-autoimport)

## หาสาเหตุ

สลับ tab 10 ครั้ง แต่ละครั้งเสร็จใน 0.1–0.35 วินาที แต่ใช้ CPU รวมราว 0.7 CPU-วินาทีต่อครั้ง
แยกตาม process: renderer ~95%, GPU process ~35% (วาดจอด้วย CPU), main ~23% (spawn git)
JS ใน renderer มีแค่ ~12% ที่เหลือคืองาน style / layout / paint ของ Chromium

ทดลองปิดทีละส่วน (CPU รวมของแอป ช่วงสลับ tab):

| ทดลอง | CPU รวม |
|---|---|
| ปกติ | ~152% |
| พับ section TAGS | ~110% |
| ปิด shimmer ของ `ThinkSpinner` | ~130% |
| ปิด CSS transition ทั้งแอป | ~123% |
| พับ TAGS + ปิด animation ทั้งหมด | ~78% |
| `content-visibility: auto` ที่แถวใน sidebar | ~148% (ไม่ช่วย) |

1. **TAGS ไม่ได้ทำ virtual list:** git/git มี 1,021 tag ≈ 6,000 element ทุกครั้งที่สลับเข้า/ออก repo นี้ Vue รื้อแล้วสร้างแถวใหม่ทั้งหมด
   Chromium จึงคำนวณ style ใหม่ทั้งเอกสาร (trace: `UpdateLayoutTree` 6,134 element ครั้งละ 65–70 ms) แล้วตามด้วย layout
   `content-visibility` ไม่ช่วยเพราะต้นทุนอยู่ที่การสร้าง DOM เอง
2. **shimmer ของ `ThinkSpinner`:** ทุกการสลับจะมี `Loading tags…` → `Loading remote tags…` (รอ network ~0.3 วินาที)
   และบางครั้ง `Loading repository…` ซึ่งเป็น CSS animation วนไม่หยุด ทำให้วาดจอใหม่ ~54 frame/วินาทีตลอดช่วงรอ
3. **transition ตอนสลับ tab** (`.tab-slider` เลื่อน 250 ms, สี tab และปุ่ม sync) ยังเก็บไว้ เพราะเป็นหน้าตาที่ออกแบบไว้

## สิ่งที่แก้

1. **TAGS วาดเฉพาะแถวที่เห็น** (`Sidebar.vue` + `uniformWindow()` ใน `utils/virtual.ts`)
   - วาดเฉพาะแถวในจอบวก overscan 8 แถว ระหว่าง spacer บนและล่างที่รักษาความสูงของ scroll ไว้
   - ระยะห่างแถววัดจากแถวจริง เพราะแต่ละ theme ให้ `.branch-row` สูงไม่เท่ากัน
   - Home / End เลื่อนไปแถวแรก / แถวสุดท้ายของทั้งรายการ ส่วนลูกศรใช้ `handleListKeydown` เดิม
     (`focus()` เลื่อนจอแล้ว window ก็ตามไป)
2. **ข้อความของ `ThinkSpinner` เป็นตัวอักษรนิ่ง** ไม่มี shimmer แล้ว ส่วนจุด braille ยังหมุนอยู่

## ผล

`cpu-switch` (สลับ 10 ครั้ง × 2 รอบ × 3 launch):

| | ก่อน | หลัง |
|---|---|---|
| CPU รวม | ~152% | **~111% (−27%)** |
| renderer | ~95% | ~59% (−38%) |
| GPU process | ~35% | ~27% |
| main | ~23% | ~24% |

benchmark เต็มชุดเดิม (2 รอบ):

| ช่วง | ก่อน | หลัง |
|---|---|---|
| สลับ tab repo: CPU | 78.5–79.6% | **52.0–56.6% (−31%)** |
| สลับ tab repo: RAM | 184–185 MB | 155–160 MB |
| idle: RAM | 139–142 MB | **110–116 MB (−19%)** |
| idle: CPU | 1.2–1.7% | 1.1–1.6% |

RAM ตอน idle ลดเพราะไม่มีแถว tag ~1,000 แถวค้างอยู่ใน DOM อีก
ช่วง terminal ไม่ได้แตะในรอบนี้ ตัวเลขที่ต่างจากรอบก่อนจึงเป็นการแกว่งระหว่างรอบ

## สลับ branch แล้วค้าง (Changes panel)

อาการ: ใน repo นี้ สลับจาก branch tauri ไป main แล้วแอปค้างไปหลายวินาที

- บน tauri `src-tauri/target` (build ของ Rust ราว 14,000 ไฟล์) และ `out-tauri/` ถูก ignore แต่ main ไม่ได้ ignore
  สลับไป main แล้วจึงกลายเป็น untracked ทั้งหมด
- simple-git สั่ง `git status -u` ซึ่ง list untracked file ทุกไฟล์แยกกัน ตัว git เองใช้แค่ 0.42 วินาที
- แต่ Changes panel วาดทุกไฟล์เป็นแถว: repo ทดสอบที่มี 14,200 ไฟล์ + 1,031 โฟลเดอร์ ได้ DOM ราว 174,000 node
  หน้าจอค้าง 4.1–4.5 วินาทีโดยไม่ขึ้นเฟรมเลย (JS ราว 0.9 วินาที ที่เหลือเป็น style / layout / paint)

สิ่งที่แก้:

1. **Changes panel วาดเฉพาะแถวที่เห็น** (`FilePanel.vue`) ทั้ง 5 กลุ่ม (all files, staged, unstaged, ignored, commit)
   - ใช้ `buildPrefix` / `windowFor` เดิม เพราะแถวโฟลเดอร์กับแถวไฟล์อาจสูงไม่เท่ากันในบาง theme
   - ระยะห่างแถววัดแยกตามกลุ่มและชนิดแถวจาก DOM จริง
   - Home / End ไปถึงแถวแรก / แถวสุดท้ายจริง ส่วนกลุ่ม conflicted ไม่ทำ เพราะสั้นเสมอ
2. **`.gitignore` ของ main** เพิ่ม `out-tauri/`, `src-tauri/target/`, `src-tauri/gen/` ให้ตรงกับ tauri

ผล (repo ทดสอบ 14,200 untracked file):

| | ก่อน | หลัง |
|---|---|---|
| ค้างนานสุด (ช่องว่างระหว่างเฟรม) | 4,100–4,517 ms | **17 ms** |
| DOM ทั้งหน้า | ~174,000 node | ~720 node |

ตรวจแล้วว่าเลื่อนได้ทั้งรายการโดยไม่มีช่องว่าง Home / End / ลูกศรทำงานถูกต้อง
พับ / กางโฟลเดอร์ได้ โหมด flat และ theme win9x ใช้ได้ และ e2e ที่เกี่ยวข้องผ่าน 104/104

## สลับ repo แล้วไม่เช็ค tag บน remote ซ้ำ

เดิมทุกครั้งที่เปิดหรือสลับ repo จะรัน `git ls-remote --tags origin` (ออก network) เพื่อดูว่า tag ไหนอยู่บน remote แล้ว
คำสั่งนี้ไม่ได้ดึง tag ลงมา แค่ดึงรายชื่อมาเทียบ

ตัดสินใจ (product decision): เช็ค remote เฉพาะตอน Fetch / Pull, ตอน push หรือลบ tag และตอนกดปุ่ม refresh ของ TAGS

- `repo.ts` จำผล `ls-remote` ล่าสุดของแต่ละ repo ไว้ใน memory (`remoteTagsByRepo` แยกตาม path ไม่ persist)
  ตอนสลับ repo จะใช้ผลที่จำไว้
- repo ที่ยังไม่เคยเช็คเลยในรอบที่เปิดแอปอยู่ จะเช็คครั้งเดียวตอนเปิด
- ไม่ล้างรายการเป็นค่าว่างแทนการเช็ค เพราะเมนูคลิกขวาของ tag จะขึ้นว่า local only และเสนอ Push ให้ tag ที่ push ไปแล้ว
- ข้อแลก: tag ที่ push จากเครื่องอื่นหรือจาก CI จะยังไม่ขึ้นว่าอยู่บน remote จนกว่าจะกด Fetch หรือ refresh

## ที่ยังเหลือ

- LOCAL / REMOTE BRANCHES ยังวาดทุกแถว ถ้าเจอ repo ที่มี branch หลายร้อยตัวให้ใช้ `uniformWindow()` แบบเดียวกับ TAGS
- Transition ตอนสลับ tab คิดเป็น ~20% ของ CPU ช่วงนี้ ถ้าจะเอาออกต้องตัดสินใจเรื่องหน้าตาก่อน
