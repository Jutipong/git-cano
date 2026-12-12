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

## ที่ยังเหลือ

- LOCAL / REMOTE BRANCHES ยังวาดทุกแถว ถ้าเจอ repo ที่มี branch หลายร้อยตัวให้ใช้ `uniformWindow()` แบบเดียวกับ TAGS
- Transition ตอนสลับ tab คิดเป็น ~20% ของ CPU ช่วงนี้ ถ้าจะเอาออกต้องตัดสินใจเรื่องหน้าตาก่อน
