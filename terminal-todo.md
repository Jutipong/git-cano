# Terminal — ปรับ Split เป็น Group Tab (เสร็จแล้ว)

งานปรับพฤติกรรม split ของ terminal panel: จาก split layout เดี่ยวที่จำไว้
(แต่ละ tab ยังอยู่บนแถบแยกกัน) ให้เป็น **Group Tab** — tab บนแถบคือ entry
(เดี่ยวหรือ group) ข้างใน group มีหลาย terminal เป็น pane เรียงตามตำแหน่งที่ลากไปวาง

## ข้อตกลงที่ยืนยันแล้ว

- [x] ลาก tab ไปรวม group ด้วยการวางบน **ขอบ pane ในพื้นที่ terminal เท่านั้น** (ถามใหม่หลังรอบแรก: เดิมใช้วิธีนี้อยู่แล้ว; วางบน pill บนแถบ tab ไม่ group)
- [x] `Ctrl+W` ขณะ focus อยู่ใน pane ของ group = ปิดเฉพาะ pane ที่ active (ปิดทั้ง group ใช้ ✕ ที่ pill หรือเมนู Close group)
- [x] Context menu (คลิกขวา) มีทั้งที่ tab และที่ pane chip
- [x] แยก terminal ออกจาก group ใช้ปุ่ม Remove from split เดิม + context menu เป็นหลัก (ไม่มี gesture ลาก chip ออกนอก pane)

## พฤติกรรมที่ต้องการ

### สร้าง group ด้วยการลากวางขอบ pane

- [x] มี `cmd1 cmd2 cmd3 cmd4` ลาก `cmd2` ไปวางรวมที่ `cmd1` → กลายเป็น tab เดียวชื่อ **Group 1**
- [x] ข้างใน group แสดง `cmd1 | cmd2` ตามตำแหน่งที่ลากไปวาง: วางที่ขอบซ้าย/ขวา/บน/ล่างของ pane `cmd1` = `cmd2` ไปอยู่ด้านนั้น (halve pane ที่ชี้)
- [x] วางที่ขอบ pane ใน group ที่มีอยู่แล้ว = เพิ่ม terminal นั้นเข้า group ตรง pane ที่ชี้ทันที
- [x] แถบ tab เป็น reorder อย่างเดียว (live reorder แบบเดิม) — วางบน pill ไม่เกิด group
- [x] tab ที่แสดงอยู่บนจอแล้ว หรือ pill ของ group วางที่ขอบ pane = blocked (กรอบเส้นประ + pill ข้อความ ไม่มี ghost)
- [x] ลาก pill ของ group ไปวาง = reorder อย่างเดียว ไม่ merge สอง group เข้าด้วยกัน (นอกขอบเขต — ยุบ all แล้วค่อยรวมใหม่)
- [x] Gesture หลักคือแบบเดิม "ลาก tab pill ไปวางขอบ pane ใน `.terminal-views`" พร้อม ghost แบบ NEW ที่ครึ่งใหม่
- [x] คง gesture เดิมของ pane chip ภายใน group ไว้: ลากไปขอบ pane = ย้าย pane, ลากลงกลาง pane อื่น = สลับที่ พร้อม result ghost
- [x] มีได้หลาย group ต่อ repo, ชื่อเริ่มต้น `Group N` เลขผูกตอนสร้างเหมือนเลขของ terminal (ไม่เปลี่ยนตามลำดับบนแถบ)

### Rename สองระดับ

- [x] `Alt+R` และ double-click ที่ pill = rename **tab** เหมือนเดิม (ถ้าเป็น group คือ rename ชื่อ group)
- [x] double-click ที่ pane chip และ `Shift+Alt+R` = rename **terminal ใน pane นั้น** (`TerminalTab.name` เดิม)
- [x] ช่อง rename ของ pane แสดงแทน chip ใน pane bar; Enter/blur บันทึก, Esc ยกเลิก, Enter/Esc คืน focus ให้ shell
- [x] กฎเดิมยังคงอยู่: ไม่แก้ช่องเลย = ไม่ pin ชื่อที่ derive ไว้ (ชื่อไม่หยุดตาม shell/title), ช่องว่าง = กลับไปใช้ชื่อ derive
- [x] ถ้า active entry เป็นเดี่ยว `Shift+Alt+R` rename tab ตัวนั้น (ผลลัพธ์เดียวกับ `Alt+R`)

### แยกออกจาก group (Remove from split)

- [x] ปุ่ม "Remove from split" ใน pane bar: ถอด pane นั้นออกเป็น tab เดี่ยว, ยังเหลือ ≥2 pane = ยังเป็น group เดิม
- [x] ตอนแยกออกมา tab ใช้**ชื่อจาก chip name** (`terminalTabLabel` ของ member นั้น ไม่ว่าจะตั้งจาก chip rename หรือ derive)
- [x] ถอดจน group เหลือ 1 member ให้ยุบ group เป็น tab เดี่ยวทันที (ชื่อ group ทิ้ง, ใช้ชื่อ member)
- [x] tab ที่แยกออกลงบนแถบถัดจาก group

### ปิด group

- [x] ✕ ที่ pill ของ group → confirm dialog แสดงชื่อ group + รายชื่อ shells ข้างใน → kill terminal shell ทั้งหมดใน group ทิ้ง (รายตัวผ่าน `terminalDispose`)
- [x] `Ctrl+W` ใน pane = ปิดเฉพาะ pane ที่ active ผ่าน confirm เดิม, group ที่เหลือยุบตามกฎข้างบน
- [x] Shell exit เอง (exit/Ctrl+D) เอาเฉพาะ member นั้นออก, group เหลือ 1 = ยุบเป็นเดี่ยว
- [x] ปิด group/เดี่ยวที่ active แล้ว activeEntry ตกลง entry ที่ index เดิม (หรือตัวสุดท้าย) และ focus กลับ shell

### Context menu (คลิกขวา)

ไฟล์ใหม่ `TerminalTabContextMenu.vue` ตามแพทเทิร์นเดิม (Teleport to body, `useMenuKeyboard`, `.ctx-*`, `MenuHeader`):

- [x] คลิกขวาที่ pill ของ group: Rename, **Remove from split all**, Close group (danger)
- [x] คลิกขวาที่ pill ของเดี่ยว: Rename, Close terminal (danger)
- [x] คลิกขวาที่ pane chip: Rename terminal, Remove from split, **Remove from split all**, Close terminal (danger)
- [x] "Remove from split all" = ยุบ group เป็น tab เดี่ยวทุกตัว เรียงตามลำดับ pane ใน layout แทนที่ตำแหน่งเดิมของ group; shells และชื่อไม่เปลี่ยน; ถ้า member ที่ active เป็นของ group นั้น ให้เป็น activeEntry ของ tab ที่แยกออกมา
- [x] คลิกขวาไม่สลับ active entry/pane ก่อนเปิดเมนู (target ของเมนูเป็นอิสระจากตัวที่ active)
- [x] เมนูปิดแล้วคืน focus ให้ shell ที่ active (`focusActiveAfterLayout`), ยกเว้นคำสั่ง rename ที่ focus ไปช่อง rename แทน

### Keyboard และการนำทางอื่น

- [x] `Ctrl+Tab` / `Ctrl+Shift+Tab` และ `Alt+←→` วนตาม entry บนแถบ แล้ว focus pane ที่ group จำไว้ล่าสุด (ไม่มี = pane แรกตาม reading order) — `Alt+←→` แทน `Alt+Shift+←→` เดิมตามงานสลับ shortcut ด้านล่าง (ยังไม่ลงมือ)
- [x] `Alt+Shift+↑↓←→` ย้าย focus ระหว่าง pane ภายใน group ที่ active เท่านั้น; เดี่ยว = ปล่อย key ให้ shell เหมือนเดิม — `Alt+Shift+` แทน `Alt+` เดิมตามงานสลับ shortcut ด้านล่าง (ยังไม่ลงมือ)
- [x] `Ctrl+T` / ปุ่ม `+` สร้าง tab เดี่ยวใหม่เสมอ ไม่เข้า group ปัจจุบันอัตโนมัติ; cap ต่อ repo ยังนับจำนวน shells
- [x] Badge จำนวน terminal (repo tab และ graph toolbar) ยังนับจำนวน shells ไม่ใช่จำนวน entry

## โมเดลข้อมูล (`stores/terminal.ts`, `utils/terminalTabs.ts`)

แทน `RepoTerminals.layout` (split เดียว) ด้วย entry/group โดย `TerminalTab` และ PTY id เดิมไม่เปลี่ยน — ไม่แตะ main/preload/shared:

```ts
interface TerminalGroup {
    id: string // "g1", "g2"… แยก namespace จาก tab id "t1"…
    name: string | null // ชื่อที่ rename; null = "Group N"
    number: number // ผูกตอนสร้าง
    layout: PaneLayout // split tree ข้างใน (≥2 leaves) ใช้ของเดิม
    activeId: string // pane terminal ล่าสุดของ group
}

interface RepoTerminals {
    tabs: TerminalTab[] // shells ทั้งหมดแบบ flat เหมือนเดิม
    groups: TerminalGroup[]
    entryOrder: string[] // ลำดับบนแถบ: tab id หรือ group id
    activeEntryId: string | null
    activeId: string | null // terminal ที่ focus (pane ใน group หรือ tab เดี่ยว)
    hidden: boolean
    expanded: boolean
}
```

Invariant ที่ต้องรักษาทุก mutation:

- ทุก shell เป็น single entry หรืออยู่ group ใด group หนึ่งพอดี ครบใน `entryOrder`
- `layout` ของ group มีอย่างน้อย 2 leaves เสมอ (เหลือ 1 = ยุบเป็นเดี่ยว)
- `activeId` ต้องเป็น member ของ `activeEntryId` (หรือตัวเดี่ยวเอง) และ group ทุกตัวมี `activeId` ที่ยังเป็น member

Pure helpers ที่ต้องเพิ่มใน `utils/terminalTabs.ts`:

- [x] `groupLabel(group)` — rename หรือ `Group ${number}`
- [x] `nextGroupNumber(groups)` — สูงสุด + 1
- [x] ใช้ `splitPaneAtEdge` เดิม halve pane ที่ชี้ตามขอบที่วาง (สร้าง group จาก leaf เดี่ยว หรือ split leaf ใน group)
- [x] `groupOfTerminal(groups, tabId)` — หา group ที่ member อยู่
- [x] ใช้ `removePaneFromLayout` / `paneLayoutIds` เดิมตัดสินตอน detach/ยุบ

Store actions ใน `stores/terminal.ts`:

- [x] `openTerminalTab` — append single entry ใหม่เป็น active
- [x] `setActiveEntry(path, entryId)` — สลับ entry; group ใช้ `activeId` ที่จำไว้หรือ leaf แรก
- [x] `setActiveTerminal(path, terminalId)` — ปรับเป็นหา entry จาก terminal แล้วตั้งทั้งคู่ (ใช้กับ pane `@focusin` และ Alt+Arrow)
- [x] `dropTerminalPane` รองรับสอง gesture: pill ของ tab เดี่ยววางขอบ pane (สร้าง/เข้า group) และ pane chip ย้ายภายใน group
- [x] `removeTerminalPane(path, terminalId)` — ถอดหนึ่ง pane; เหลือ leaf เดียว = ยุบ group เป็น single ใน `entryOrder`
- [x] `dissolveTerminalGroup(path, groupId)` — "Remove from split all": แทน group entry ด้วย member entries ตาม reading order
- [x] `renameTerminalGroup(path, groupId, name)`, `entryLabel(path, entryId)`
- [x] `closeTerminalGroup(path, groupId)` — dispose ทุก member แล้วลบ tabs/group/entry
- [x] `closeTerminalTab(path, terminalId)` — รู้เรื่อง group: member ถูกปิด เหลือ 1 = ยุบ, เหลือ 0 ใน group เป็นไปไม่ได้เพราะ group มี ≥2
- [x] `reorderEntries(path, from, to)` แทน `reorderTerminals` บน `entryOrder`
- [x] `tabLabel` เดิมคงไว้ (label ราย terminal สำหรับทุกที่ที่แสดงชื่อ shell)

## UI (`TerminalPanel.vue`)

- [x] แถบ tab render จาก `entryOrder` (pill ของ group แสดงตามชื่อ group + badge `columns-2` ที่ตัว pill ของ group แทน badge บนทุก tab เดิม)
- [x] Slider/คีย์บอร์ดบนแถบอิง `activeEntryId`; `scrollIntoView` ตาม activeEntry, focus shell ตาม activeId
- [x] Views ยังคง `v-for` จาก `tabs[]` ทุกตัวใน DOM order เดิม ห้าม re-key/re-parent (กัน xterm remount/PTY หลุด) — โชว์เฉพาะ pane ของ activeEntry ด้วย `v-show`, rects/handles/splitters มาจาก layout ของ group ที่ active
- [x] Pane bar (chip + ปุ่ม Remove) แสดงเมื่อ activeEntry เป็น group เท่านั้น
- [x] Double-click pill → rename entry; double-click chip (`.terminal-pane-label`) → rename terminal, ต้อง `@dblclick.stop` ไม่ให้ชน drag ของ chip
- [x] Drag บนแถบ: reorder ล้วนแบบเดิมทั้งแถบ (ไม่มีโซน group บน pill)
- [x] คง tab-to-views drop ไว้เป็นวิธีรวม group วิธีเดียว: `checkDrop`/`dropHint`/ghost แบบ NEW สำหรับ tab drag, chip drag ใช้ ghost แบบ MOVED/swap ใน views
- [x] Expose `renameActivePane()` เพิ่มจาก `renameActive()` เดิม
- [x] ทุก gesture ที่เปลี่ยน layout (group, remove, dissolve, drop บน pane) ต้องคืน keyboard ให้ shell ด้วย `focusActiveAfterLayout()` เหมือนเดิม (drawer watcher ยิงเฉพาะตอน activeId เปลี่ยนอย่างเดียวไม่พอ)

## App-level (`App.vue`, `shortcuts.ts`)

- [x] Capture handler: เช็ก `Shift+Alt+R` ก่อน `Alt+R` (canonical combo คือ `Shift+Alt+R`) ทั้งคู่ต้องอยู่ใต้เงื่อนไข panel focused เหมือนเดิม
- [x] `SHORTCUTS` เพิ่ม entry `terminalRenamePane` = "Rename terminal in split" (`Shift+Alt+R` ทั้ง mac/win) และใส่ combo ลง `RESERVED_COMBOS`
- [x] `confirmCloseTerminalGroup(path, groupId)` — dialog ชื่อ `Close <ชื่อ group>`, rows เป็นรายชื่อ member, ปุ่มยืนยัน `Close group`
- [x] `cycleTerminalTab` วนตาม entry ids ของ repo แล้ว `setActiveEntry`
- [x] `moveTerminalPane` (เดิม Alt+Arrow → เปลี่ยนเป็น Alt+Shift+Arrow ตามงานสลับ shortcut ด้านล่าง) ใช้ layout ของ activeGroup และคืน false เมื่อไม่ใช่ group
- [x] `closeActiveTerminalTabByKeyboard` (`Ctrl+W`) ยังคงปิด activeId (pane เดียว) ตามข้อตกลง
- [x] Type ของ `terminalPanels` เพิ่ม `renameActivePane`

## CSS (`modern-ui.css`)

- [x] ไม่มี highlight โซนกลาง pill แล้ว (ตัดออกตามข้อตกลงรอบสอง); ghost/blocked บน pane ใช้ CSS เดิม
- [x] สไตล์ input rename บน pane chip ให้ตรง chip เดิม (สูง 20px, 11px semibold uppercase)
- [x] Badge `columns-2` ย้ายมาติด pill ของ group; ปรับตัวเลือก `.terminal-tab-split` ให้อยู่กับ group pill

## เอกสารประกอบ (AGENTS.md)

- [x] `src/renderer/src/components/AGENTS.md` — หัวข้อ Terminal panel: เปลี่ยนจาก split layout เดี่ยวที่จำไว้ เป็น group entries, กฎ rename สองระดับ, pane-edge drop, context menu
- [x] `src/renderer/src/stores/AGENTS.md` — สรุป `terminal.ts` ให้ตรงโมเดล entry/group
- [x] `src/renderer/AGENTS.md` — รายการ shortcut เพิ่ม `Shift+Alt+R`

## Tests

Unit (`tests/unit/terminalTabs.test.ts`):

- [x] `groupLabel` / `nextGroupNumber` (รวมเคส rename ทับและเลขไม่วนกลับ)
- [x] `splitPaneAtEdge` เดิมครอบคลุมการ halve ทั้งสี่ขอบ (test เดิม) — ไม่ต้องเพิ่ม helper ใหม่
- [x] `groupOfTerminal` พบ/ไม่พบ
- [x] detach จนเหลือ leaf เดียวคืนค่าให้ยุบเป็นเดี่ยวได้ (ใช้ helper เดิม `removePaneFromLayout`)

E2E (`tests/e2e/terminal.spec.ts`, Windows) — แก้ test split เดิม (edge drops) เป็น group flow:

- สถานะ: รันผ่านครบ 42 tests บน Windows (`pnpm build` แล้ว `pnpm exec playwright test tests/e2e/terminal.spec.ts`); macOS โหลด spec ได้แต่ข้ามทั้ง suite (Windows-only)

- [x] สร้าง 2 shells, ลาก pill ตัวที่สองไปวางขอบขวาของ pane ตัวแรก → เหลือ 1 tab "Group 1", 2 panes ลำดับซ้าย→ขวาตรงตามที่วาง, active pane เป็นตัวที่ลาก
- [x] วางขอบซ้ายสลับลำดับ pane ได้, เพิ่มตัวที่สามเข้า group ผ่านขอบ pane ใน group
- [x] `Alt+R` ตั้งชื่อ group, double-click chip และ `Shift+Alt+R` ตั้งชื่อ terminal ข้างใน (ยืนยัน input ได้ focus ก่อน fill)
- [x] ปุ่ม Remove from split แยก pane ออกเป็น tab ที่ใช้ชื่อจาก chip; remove จนเหลือ 1 ยุบ group
- [x] คลิกขวา pill ของ group → "Remove from split all" ยุบครบทุกตัวเรียงตาม layout; คลิกขวา chip → Remove from split ทีละตัว
- [x] ปิด group ด้วย ✕: cancel ไม่ kill, confirm แล้ว shells ใน group ตายหมด badge ลดถูกต้อง, tab อื่นของ repo ไม่ถูกแตะ
- [x] `Ctrl+Tab` วน entry, `Alt+Shift+Arrow` ย้าย pane ใน group, `Ctrl+W` ปิด pane เดียวใน group (ในรอบนี้ยังเป็น `Alt+Arrow` ย้าย pane; สลับปุ่มตามงานด้านล่าง)
- [x] Focus กลับ shell หลังทุก gesture ข้างต้น (group/remove/dissolve/close จากเมนู)

## งานถัดไป: สลับ Alt+Arrow ↔ Alt+Shift+Arrow (ยังไม่ลงมือ)

ตกลงแล้ว: สลับหน้าที่ของสองชุดนี้จากพฤติกรรมด้านบน (ปัจจุบัน `Alt+←→` = ย้าย pane,
`Alt+Shift+←→` = สลับ tab) ให้เป็น:

- [ ] `Alt+←/→` = สลับ terminal tab/entry ก่อนหน้า-ถัดไป (wrap เหมือนเดิม) เฉพาะตอน keyboard
  อยู่ใน terminal panel; `Alt+↑/↓` ไม่เกี่ยว — ปล่อยให้ shell เหมือนเดิม
- [ ] มี entry เดียว (สลับไม่ได้): `Alt+←/→` ตกไป shell เหมือนตอนไม่มี pane ให้ย้าย
  (`Ctrl+Tab` / `Ctrl+Shift+Tab` ถือพฤติกรรมเดิม — กินปุ่มแม้สลับไม่ได้)
- [ ] `Alt+Shift+↑/↓/←/→` = ย้าย focus ระหว่าง pane/shell ใน active group เท่านั้น;
  ไม่มี pane ในทิศนั้น (หรือไม่ใช่ group) = ปล่อย key ให้ shell เหมือนเดิม
- [ ] นอก terminal panel: ทั้งสองชุดไม่ทำงานเหมือนเดิม (guard `isTerminalPanelFocused()`)

จุดที่แก้:

- [ ] `src/renderer/src/App.vue` — สลับสองบล็อกใน `handleAppShortcut` ให้ `Ctrl+Tab` คงพฤติกรรมกินปุ่มเดิม
  แยกจาก `Alt+Arrow` ที่กินเฉพาะตอนสลับได้จริง (`cycleTerminalTab` คืนค่า moved);
  `altPaneDirection()` เปลี่ยนเป็น `Shift+Alt+Arrow*` ครบ 4 ทิศ; อัปเดตคอมเมนต์หัวฟังก์ชัน
- [ ] `src/renderer/src/utils/shortcuts.ts` — `SHORTCUTS`: tab next/prev เป็น `Alt+→/←`,
  pane focus เป็น `Alt+Shift+↑↓←→` (ทั้ง mac/win); เพิ่ม `Shift+Alt+ArrowUp/Down` ใน
  `RESERVED_COMBOS` (คงของเดิมทั้งหมดไว้)
- [ ] เอกสาร: `src/renderer/AGENTS.md` (หัวข้อ Keyboard shortcuts + capture twin),
  `src/renderer/src/components/AGENTS.md` (หัวข้อ Terminal tab shortcuts),
  `tests/AGENTS.md` (bullet ของ `terminal.spec.ts`) — สลับคำอธิบาย Alt/Alt+Shift ให้ตรง
- [ ] Tests: `tests/e2e/terminal.spec.ts` สามจุด (cycle+pane ใน group, arrow twins +
  outside-panel, pane navigation 4 ทิศ) — บล็อก group ต้องเรียงเทสต์ใหม่ ไม่ใช่แค่เปลี่ยนปุ่ม
  (เดี่ยวใน group กด `Alt+←` หลังสลับจะสลับ tab ไม่ใช่ตกไป shell); `tests/unit/shortcuts.test.ts`
  เพิ่ม assert ว่า `Shift+Alt+ArrowUp/Down` ถูก reserve
- [ ] ไม่แตะ `paneInDirection` / `setActiveEntry` / ShortcutsModal (ดึง combo จาก `SHORTCUTS` เอง)
- [ ] Verify ตาม commit gate: `tsc` เฉพาะ web project, unit `shortcuts.test.ts`,
  `pnpm build` แล้วรัน `tests/e2e/terminal.spec.ts` ทั้งไฟล์ (spec เป็น serial ห้ามรัน test เดี่ยวด้วย `-g`)

## ข้อสมมติ / จุดที่ยังเปิดอยู่

- วางบนขอบ pane เท่านั้น (ยืนยันรอบสอง): แถบ tab เป็น reorder ล้วน ไม่มี pill drop; ตำแหน่ง pane ใน group กำหนดโดยขอบที่วางทั้งสี่ทิศ และ pane ที่ชี้เมื่อเพิ่มเข้า group
- ไม่ merge group เข้าด้วยกันด้วยการลาก (ทำได้เฉพาะเดี่ยว + เดี่ยว หรือเดี่ยว + group)
- ชื่อ group ซ้ำกันได้ ไม่ห้าม; ล้าง rename กลับไป "Group N" เลขเดิมที่ผูกไว้
- จำนวนใบอนุญาตสูงสุดของ terminal ต่อ repo (`terminalMaxTabs`) ยังนับ shells รวม ไม่นับ entry
