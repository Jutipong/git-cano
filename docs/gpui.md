# แผนเขียน git-cano ใหม่ด้วย GPUI (UI + terminal)

> เขียนเมื่อ 13/12/2026
> **ทำงานบน branch `gpui`** (แตกจาก `tauri` ที่ `21f3db2`) ดูวิธีจัดการ branch ในข้อ 3.1
> เอกสารนี้เป็นคำสั่งงานสำหรับ agent ที่จะลงมือทำ อ่านให้จบก่อนเริ่ม และอ่าน `AGENTS.md` ที่ root ด้วย
> ผลวัดที่เป็นที่มาของแผนนี้: [`terminal-gpui-spike.md`](./terminal-gpui-spike.md)

## 1. เป้าหมาย

เขียน UI ทั้งหมดของ git-cano ใหม่ด้วย [GPUI](https://github.com/zed-industries/gpui) (Rust, วาดด้วย GPU ไม่มี webview)
รวมถึง terminal และใช้ backend Rust ที่มีอยู่แล้วใน `src-tauri/src` ต่อ

สิ่งที่ต้องได้ (วัดผลได้):

1. **CPU ของ terminal ตอน output หนัก** ใกล้กับ spike: ~20% (Electron 161–164%, Tauri 152–155%)
2. **RAM ทั้งแอปตอนเปิด repo ใหญ่** ต่ำกว่า Electron อย่างชัดเจน ตัวเลขเป้าให้เจ้าของโปรเจกต์ตัดสินที่ gate ของ Phase 3 (ดูข้อ 9)
3. **ฟีเจอร์ครบเท่าแอป Electron ปัจจุบัน** (`main`, release 1.9.17) ตามรายการในข้อ 7
4. **หน้าตาใกล้เคียงของเดิม** ใช้ design token ชุดเดิม (ธีม `dark` เพียงธีมเดียว ตามการตัดสินใจ 13/12/2026 ดูข้อ 5.5) ส่วนที่ทำให้เหมือนเป๊ะไม่ได้ให้บันทึกไว้ (ข้อ 6.6)
5. รองรับ Windows (x64) และ macOS (arm64) เหมือนเดิม

สิ่งที่ไม่ใช่เป้าหมาย:
- ไม่เพิ่มฟีเจอร์ใหม่ระหว่างย้าย และไม่ redesign หน้าจอ
- ไม่ลบหรือแก้แอป Electron (`src/`) หรือ Tauri (`src-tauri/`) ที่ใช้อยู่

## 2. ข้อมูลที่รู้แล้ว (อย่าวัดซ้ำ)

จาก [`terminal-gpui-spike.md`](./terminal-gpui-spike.md) และการสำรวจโค้ด 13/12/2026:

| เรื่อง | ข้อเท็จจริง |
|---|---|
| GPUI | `gpui` 0.3.0 + `gpui_platform` 0.3.0 บน crates.io, Apache-2.0, ยังไม่ถึง 1.0 (API เปลี่ยนได้), Windows ใช้ DirectX 11 / DirectWrite |
| Terminal ใน GPUI | spike `spikes/gpui-term/` (GPUI + `alacritty_terminal` 0.26 + `portable-pty` 0.9) ใช้ CPU 18–19% ตอน output หนัก, RAM 30 MB ตอนพัก, 39 MB สูงสุด |
| Parse อย่างเดียว | `alacritty_terminal` ใช้ CPU 4–5% ต้นทุนหลักของ terminal เดิมคือ IPC + การวาดใน webview |
| ConPTY | conhost ใช้ CPU ~22–26% เท่ากันทุกแบบ ลดไม่ได้บน Windows |
| ภาษาไทย | alacritty parse ถูก (สระอำมี cell ของตัวเอง วรรณยุกต์ครบ) GPUI วาดไม้เอกที่ยกสูงได้ แต่ที่ 13px เล็กมาก เท่ากับ xterm |
| Backend Rust | `src-tauri/src` ~10k บรรทัด รองรับ IPC channel ครบ 151 ตัวตาม `src/shared/api.ts` |
| ส่วน backend ที่ไม่ผูกกับ Tauri | `git/*` (ทุกไฟล์), `terminal.rs`, `state.rs`, `open_in.rs`, `clone_name.rs` ไม่ import `tauri` เลย |
| ส่วน backend ที่ผูกกับ Tauri | `ai.rs`, `auth.rs` (ใช้ `tauri::async_runtime::spawn_blocking` + `AppHandle`), `settings.rs`, `watcher.rs` (ใช้ `Emitter`), `updater.rs`, `migrate.rs`, `logger.rs`, `fonts.rs`, `menu.rs`, `bridge.rs`, `lib.rs`, `ipc/*` |
| Runtime ของ backend | ใช้ `tokio` (`process`, `sync`, `time`, `rt`) GPUI มี executor ของตัวเอง ไม่ใช่ tokio |
| ขนาด UI เดิม | Vue SFC 60 ไฟล์ + CSS (`styles.css` 2,255 บรรทัด, `modern-ui.css` 12,672 บรรทัด) รวม renderer ~24.8k บรรทัด |
| Test เดิม | e2e Playwright 26 spec (ใช้กับ GPUI ไม่ได้เพราะไม่มี DOM) และ unit Vitest 37 ไฟล์ (logic ล้วน port ได้) |
| Widget สำเร็จรูป | `gpui-component` 0.13 (Longbridge, Apache-2.0) มี 60+ component แต่ยังไม่ได้ตรวจว่าใช้กับ `gpui` 0.3.0 ได้หรือไม่ |
| License ต้องระวัง | โค้ด `terminal_view` และ editor ของ Zed เข้าใจว่าเป็น GPL **ห้าม copy** มาใส่ git-cano (MIT) ใช้ได้แค่ crate ที่เป็น Apache-2.0/MIT |

## 3. กฎสำหรับ agent ที่ทำงานนี้

1. **ห้ามแตะแอปเดิม:** `src/`, `src-tauri/`, `tests/` และ `package.json` ห้ามแก้ ยกเว้นตอนแยก core crate ใน Phase 0
   ที่ต้องเปลี่ยน `src-tauri` ให้ไปใช้ crate ใหม่ ซึ่งต้องไม่เปลี่ยนพฤติกรรม และ `cargo test` ของ `src-tauri` ต้องผ่านเหมือนเดิม
2. **โค้ดใหม่ทั้งหมดอยู่ใต้ `gpui/`** (cargo workspace ของตัวเอง ดูข้อ 5.1)
3. **ห้าม commit เอง** commit เฉพาะเมื่อเจ้าของโปรเจกต์สั่ง (`AGENTS.md` → Conventions)
4. **ห้ามเพิ่ม dependency นอกรายการในข้อ 5.4 โดยไม่ถามก่อน**
5. **ห้าม copy โค้ดจาก Zed นอกจาก crate `gpui*`** (ดู license ในข้อ 2) ดูเป็นตัวอย่างแนวคิดได้ แต่ต้องเขียนเอง
6. **pin เวอร์ชัน `gpui`** ให้ตรงตัว (`=0.3.0`) อัปเกรดเมื่อมีเหตุผลและบันทึกใน doc เท่านั้น
7. **คอมเมนต์ในโค้ดเป็นภาษาอังกฤษ** ตามสไตล์ของ `src-tauri` ส่วนเอกสารใน `docs/` เป็นภาษาไทย
8. **ทุก Phase ต้องมีเกณฑ์ผ่านที่ตรวจได้** (ข้อ 8) ห้ามข้ามไป Phase ถัดไปถ้ายังไม่ผ่าน
9. **ห้ามใส่ animation ที่วนไม่หยุด** (spinner ที่หมุนตลอดเวลาตอนไม่ได้ทำงาน, cursor กระพริบ) เพราะกิน CPU ตอนพัก
   ซึ่งเป็นการตัดสินใจเดิมของโปรเจกต์ (ดู `terminal-perf.md`: ปิด `cursorBlink` เพราะกิน CPU ~6%)
10. **icon แบบชิป/ปุ่ม icon เป็นวงกลมเสมอ** ไม่ใช่สี่เหลี่ยมมุมโค้ง (การตัดสินใจเดิมของ UI)
11. บันทึกผลและการตัดสินใจระหว่างทางลง `docs/gpui-progress.md` (ภาษาไทย) ทุกครั้งที่จบ Phase

### 3.1 Branch

- **ทำงานบน `gpui` เท่านั้น** ห้าม commit หรือ push เข้า `tauri` หรือ `main`
- สายการไหลของโค้ดคือ `main → tauri → gpui` เจ้าของโปรเจกต์ merge `main` เข้า `tauri` เอง ส่วนฝั่ง `gpui` ให้
  `git merge tauri` เป็นระยะ (อย่างน้อยก่อนเริ่มแต่ละ Phase) เพื่อรับ bug fix ของ backend และกติกา UI ล่าสุด
  ถ้า conflict ให้หยุดและรายงาน ห้ามเลือกฝั่งเอง
- การแก้ `src-tauri` ใน Phase 0 (ให้ใช้ `cano-core`) อยู่บน `gpui` จนกว่าเจ้าของโปรเจกต์จะสั่งให้นำกลับเข้า `tauri`
- ห้าม rebase หรือ force push `gpui` หลังจากที่ push ขึ้น origin แล้ว ใช้ merge อย่างเดียว
- ถ้าใช้เครื่องเดียวกับเจ้าของโปรเจกต์ ให้ทำงานใน worktree `D:\code\git-cano-gpui` (สร้างไว้แล้ว) ห้ามสลับ branch ใน
  `D:\code\git-cano` เพราะเป็นโฟลเดอร์ที่เจ้าของใช้ทำงานบน `tauri`

## 4. ภาพรวมสถาปัตยกรรม

```
gpui/                                   cargo workspace ใหม่
├── Cargo.toml                          [workspace] members = ["crates/*"]
├── crates/
│   ├── cano-core/                      backend ที่แยกออกมาจาก src-tauri (ไม่มี tauri)
│   │   └── src/{git/, terminal.rs, settings.rs, ai.rs, auth.rs, watcher.rs,
│   │            updater.rs, open_in.rs, clone_name.rs, logger.rs, migrate.rs, state.rs}
│   ├── cano-term/                      terminal model + element (alacritty_terminal + portable-pty)
│   └── cano-app/                       แอป GPUI (bin)
│       ├── src/main.rs                 สร้าง Application, เปิดหน้าต่าง, โหลด settings
│       ├── src/runtime.rs              สะพาน tokio ↔ GPUI
│       ├── src/state/                  entity แทน Pinia store
│       ├── src/theme/                  design token + ธีม dark
│       ├── src/ui/                     component ระดับล่าง (button, input, list, menu, modal, toast)
│       ├── src/views/                  หน้าจอ (tab bar, sidebar, graph, changes, diff, terminal, settings …)
│       └── assets/                     icon SVG, font (ถ้าต้อง bundle)
```

การไหลของข้อมูล (แทน `component → window.api → IPC → main → git`):

```
View (GPUI element) → Entity (state) → cano-core (async fn บน tokio) → git CLI
                     ↑ cx.notify()     ↓ ผลกลับผ่าน channel → entity.update()
watcher / terminal output → channel → entity.update() → cx.notify()
```

ไม่มี IPC อีกต่อไป เรียกฟังก์ชันของ `cano-core` ตรงๆ ผ่านสะพาน runtime (ข้อ 5.2)

## 5. รายละเอียดทางเทคนิค

### 5.1 แยก `cano-core` ออกจาก `src-tauri`

- **ทำไม:** ไม่ต้องเขียน git backend ใหม่ ใช้ของที่ port ครบ 151 channel และมี integration test อยู่แล้ว (`git/integration_tests.rs`)
- **วิธี:**
  1. ย้าย (`git mv`) `git/`, `terminal.rs`, `state.rs`, `open_in.rs`, `clone_name.rs` ไปที่ `gpui/crates/cano-core/src/` ได้ทันที
     เพราะไม่มี `tauri`
  2. ไฟล์ที่ผูกกับ Tauri ให้แยกส่วน logic ออกมาไว้ใน core แล้วตัดการพึ่ง Tauri ออก
     - `tauri::async_runtime::spawn_blocking` → `tokio::task::spawn_blocking`
     - `AppHandle` ที่ใช้หา data dir → ส่ง `&Path` ของ data dir เข้ามาเป็น argument
     - `Emitter::emit` ใน `watcher.rs` → callback `Arc<dyn Fn(WatchEvent) + Send + Sync>` ให้ฝั่งแอปส่งเข้ามา
  3. `src-tauri/Cargo.toml` เพิ่ม `cano-core = { path = "../gpui/crates/cano-core" }` แล้วให้ `ipc/*` เรียกจาก core
     ตัว Tauri ต้อง build และทำงานได้เหมือนเดิม
  4. ห้ามเปลี่ยน signature/พฤติกรรมของฟังก์ชัน git ระหว่างย้าย การย้ายรอบนี้เป็นการย้ายที่เท่านั้น
- **ข้อควรรู้:** ส่วน Rust ยังตามหลังบั๊กฟิกซ์ของ Electron อยู่หนึ่งจุด ซึ่งพบตอน merge 13/12:
  `main` เปลี่ยน `listIgnored` เป็น `git status --porcelain=v1 -z --ignored=traditional --untracked-files=normal --no-renames`
  (ดู `src/main/git/files.ts`) แต่ `src-tauri/src/git/files.rs` `list_ignored` ยังใช้ `ls-files --directory`
  ให้ port ตามก่อนเริ่ม Phase 2 และเขียน test ที่จับเคส `new-pkg/debug.log`
- **ข้อห้ามที่ต้องยกตามมาด้วย** (อยู่ใน `src/main/AGENTS.md` ทั้งหมด ให้อ่านก่อนแตะ git):
  `GIT_OPTIONAL_LOCKS=0` / `--no-optional-locks`, การลบ env ที่ถูก guard (`GUARDED_AMBIENT_ENV_KEYS`),
  การ pin repo ด้วย `dir` (ห้ามใช้ active repo ที่เปลี่ยนได้สำหรับงานที่ใช้เวลานาน), ref name ที่กำกวม (`refname:lstrip=2`),
  force push lease บน remote-tracking ref, การไม่เชื่อ exit code ของ `git stash pop`

### 5.2 สะพาน tokio ↔ GPUI

- สร้าง `tokio::runtime::Runtime` แบบ multi-thread หนึ่งตัวตอนเปิดแอป เก็บเป็น global ใน `cano-app/src/runtime.rs`
- งาน backend: `runtime.spawn(async { core::... })` แล้วส่งผลกลับด้วย `futures::channel::oneshot`
  ฝั่ง GPUI รอผลใน `cx.spawn(async move |this, cx| { let r = rx.await; this.update(cx, |s, cx| { ...; cx.notify() }) })`
- ทำ helper เดียว เช่น `fn run<T>(cx, fut) -> Task<Result<T>>` ทุก view ใช้ตัวนี้ ห้ามสร้าง runtime ซ้ำ
- งานที่ต้องยกเลิกได้ (AI generate, fetch/pull) ใช้ `CancellationToken` หรือ `AbortHandle` แบบเดียวกับ `AiCalls` ใน `ai.rs`

### 5.3 State (แทน Pinia store)

แต่ละ store ใน `src/renderer/src/stores/` เป็น GPUI `Entity` หนึ่งตัว อ่าน `stores/AGENTS.md` ก่อน เพราะมีกติกาด้านประสิทธิภาพที่ต้องรักษา

| Store เดิม | Entity ใหม่ | หมายเหตุ |
|---|---|---|
| `repo.ts` | `RepoStore` | tab ของ repo, commit/file/stash ที่เลือก, branch/tag, solo, การโหลดทั้งหมด ต้องรักษา: cache รายละเอียด commit (MRU 30), โหลดทีละ request, `sameLog`, refresh แยกระดับ (index/worktree/full), dedupe ของ watcher |
| `ui.ts` | `UiSettings` | ค่าที่ persist ทั้งหมด (theme, font, zoom, ขนาด panel, shortcut override, AI mode, blame lens, ค่าของ terminal) |
| `workspace.ts` | `Workspaces` | workspace ที่ตั้งชื่อ แต่ละตัวมี session ของ repo tab |
| `terminal.ts` | `Terminals` | shell ต่อ repo, layout split (สูงสุด 4 pane), hidden/expanded, ไม่ persist session |
| `uiTransient.ts` | `Feedback` | toast + error dialog ทั้งหมดต้องผ่านตัวนี้ตัวเดียว |
| `updater.ts` | `Updater` | ไม่ persist ทุกครั้งที่เปิดเริ่มที่ `idle` |
| `ai.ts`, `auth.ts`, `sync.ts`, `confirm.ts`, `prompt.ts`, `switch.ts` | entity ชื่อเดียวกัน | dialog ยืนยัน/ถามค่าเป็น entity ที่ view หลักเปิด modal ตาม |

- ข้อมูลใหญ่ที่แทนทั้งก้อน (commit list, status, branch list) ให้เก็บเป็น `Arc<[T]>` แล้วแทนทั้งก้อน ไม่แก้ทีละตัว
  ซึ่งตรงกับกติกา `markRaw`/`shallowRef` เดิม
- **Persistence:** แทน `localStorage` ด้วยไฟล์ JSON ใน data dir เดียวกับ backend (`ui.json`, `workspace.json`)
  เขียนแบบ atomic (เขียนไฟล์ชั่วคราวแล้ว rename) และระหว่างลาก splitter ให้รวมการเขียนเป็นครั้งเดียวตอนปล่อยเมาส์
  ซึ่งเทียบเท่า `beginPersistenceBurst` เดิม
- **ย้ายข้อมูลผู้ใช้:** `migrate.rs` อ่าน localStorage ของ Electron จาก LevelDB ได้อยู่แล้ว (`rusty-leveldb`)
  ให้ใช้ตัวนี้ import ค่า UI และ workspace ตอนเปิดครั้งแรก (copy อย่างเดียว ห้ามแก้ไฟล์ของ Electron) และ import
  `settings.json`, `auth.json`, `opencode.json`, `recent.json` ตามรายการ `FILES` เดิม

### 5.4 Dependency ที่อนุญาต

| crate | ใช้ทำอะไร |
|---|---|
| `gpui = "=0.3.0"`, `gpui_platform = "=0.3.0"` | UI |
| `alacritty_terminal = "0.26"` | terminal emulator (Apache-2.0) |
| `portable-pty = "0.9"` | PTY (ตัวเดียวกับ `src-tauri`) |
| `tokio`, `futures`, `serde`, `serde_json`, `notify`, `ureq` และอื่นๆ ที่ `src-tauri` ใช้อยู่แล้ว | backend เดิม |
| `pulldown-cmark` | แสดง markdown ใน FilePreview **ต้องถามก่อนเพิ่ม** |
| `gpui-component` | **ต้องถามก่อน** และต้องตรวจก่อนว่าใช้กับ `gpui` 0.3.0 ได้ ถ้าได้จะประหยัดงาน input/list/menu มาก |

### 5.5 Theme และ design token

- **ตัดสินใจ 13/12/2026: ทำเฉพาะธีม `dark` ธีมอื่น (`light`, `dark-modern`, `light-retro`, `win9x-opencode`, `win9x-dark`) ไม่ port** —
  ค่า `theme` ที่ import มาจาก Electron profile ถ้าไม่ใช่ `dark` ให้ normalize เป็น `dark` และ Settings ไม่มีตัวเลือกธีม
  (การตัดนี้อยู่นอก parity ของข้อ 7 โดยตั้งใจ และบันทึกไว้ใน `docs/gpui-progress.md`)
- ที่มา: block `:root`/`dark` ใน `src/renderer/src/styles.css` (token พื้นฐาน) และ rule พื้นฐาน `.tok-*` ในไฟล์เดียวกัน
  (component override ของ `modern-ui.css` เฉพาะธีมอื่นไม่ถูกใช้)
- ทำ `struct Theme { canvas, surface_0.., text, text_secondary, line_soft, teal, green, … }` ให้ชื่อตรงกับตัวแปร CSS
  (`--canvas` → `canvas`) เพื่อให้เทียบได้ทีละตัว
- ทำ script ใน `gpui/tools/` ที่อ่านค่าตัวแปร CSS ของธีม dark แล้วสร้างไฟล์ Rust ให้ ห้ามพิมพ์ค่าสีเองทีละตัว
- ระยะห่าง ขนาดตัวอักษร และมุมโค้ง ให้ทำเป็นค่าคงที่ชุดเดียวกัน (ทำหน้าที่แทน `check:styles` ที่คุม raw color / font size นอกสเกล)

### 5.6 Icon

- ของเดิมใช้ `unplugin-icons` จากหลายชุด (`lucide`, `codicon`, `catppuccin`, `devicon`, `fluent-emoji-flat`, …) ใน ~54 ไฟล์
- GPUI `svg()` วาด SVG ด้วยสีเดียวตามสีตัวอักษร ใช้ได้กับ icon แบบ `currentColor` (lucide, codicon)
- icon หลายสี (catppuccin folder, devicon, editor icon ใน `EDITOR_ICONS`) ต้องวาดเป็นรูป ให้ตรวจก่อนว่า `img()` ของ GPUI 0.3.0
  วาด SVG หลายสีได้หรือไม่ ถ้าไม่ได้ให้แปลงเป็น PNG ตอน build
- ทำ script ที่ดึงเฉพาะ icon ที่โค้ดเดิมใช้ (ค้น `~icons/<set>/<name>` ใน `src/renderer`) ไปไว้ที่ `cano-app/assets/icons/`

### 5.7 ช่องกรอกข้อความ

GPUI 0.3.0 ไม่มี text input สำเร็จรูป มีแค่ตัวอย่าง `examples/input.rs` แต่แอปใช้ input/textarea ราว 24 ไฟล์
(commit message, search, settings, prompt, rename) ทำเป็น component เดียวที่ต้องรองรับ:
- พิมพ์ภาษาไทยผ่าน IME ของ Windows/macOS (บังคับ ต้องทดสอบด้วย IME จริง)
- selection, copy/cut/paste, undo/redo, เลื่อนด้วยคีย์บอร์ด (Home/End, Ctrl+←/→)
- แบบหลายบรรทัด สำหรับ commit message (มีตัวนับ title 50/72)
- placeholder, read-only (commit mode), disabled

ถ้า `gpui-component` ใช้ได้ ให้เสนอใช้ input ของมันแทน (ต้องถามก่อนตามข้อ 5.4)

### 5.8 Terminal

เริ่มจาก `spikes/gpui-term/src/main.rs` แต่ต้องปรับดังนี้:
- **วาดด้วย custom element:** เปลี่ยนจาก `StyledText` ต่อแถว (ซึ่ง spike ใช้เพื่อวัดผล) เป็น element ที่ shape ข้อความทีละ run
  แล้ว paint ใน `paint()` เอง แคชแถวที่ไม่เปลี่ยน (ใช้ damage tracking ของ `alacritty_terminal`)
- รวมการวาดไม่เกิน 1 ครั้งต่อ frame แบบเดียวกับ spike (`FRAME` 8 ms) ห้าม poll ตอนไม่มี output
- ฟีเจอร์ที่ต้องมีให้ครบตาม `TerminalView.vue`, `TerminalPanel.vue` และ `utils/terminal*.ts`:
  - เลือก shell ตาม `terminal.rs` (Windows: cmd ที่ตั้ง `chcp 65001` / powershell / pwsh, macOS/Linux: `$SHELL`) และ env/PATH
    แบบเดิม (`terminal_env`, `merge_path_value`)
  - tab ต่อ repo (เริ่มต้นสูงสุด 6 ตั้งค่าได้), rename, ลากเรียง, split สูงสุด 4 pane พร้อมอัตราส่วน
  - docked panel (ปรับความสูงได้ 120px ถึงเต็มจอ) / full window / `Ctrl+`` / `Alt+Enter` ตามกติกาใน `src/renderer/AGENTS.md` → Terminal panel
  - copy/paste, selection, link (`terminalLinks.ts`), เลื่อนดู scrollback (2000 แถว), `Ctrl +/-/0` เปลี่ยนขนาดตัวอักษร
  - การวาด block art/rail (`terminalBars.ts`), scheme สี (`terminalSchemes.ts`), ฟอนต์ (`terminalFont.ts`), พื้นหลังที่ตั้งเองได้
  - ภาษาไทย: ใช้ข้อความทดสอบ `echo สวัสดี น้ำที่นี่ จำ กิ๊ก ปู่ ฤๅษี` และวิธีเทียบ pixel แบบใน spike
  - รูป Sixel/iTerm (xterm ใช้ image addon) `alacritty_terminal` ไม่รองรับ **ให้ถามเจ้าของโปรเจกต์ว่าจะตัดออกหรือทำเอง**
  - ปิด repo tab ต้องถามยืนยันก่อน kill shell ของ repo นั้น ส่วนการเปลี่ยน workspace ห้าม kill
- ห้ามทำ cursor กระพริบ (กฎข้อ 3.9)

### 5.9 Commit graph

- port `src/shared/lanes.ts` (การวาง lane) เป็น Rust แล้วเขียน unit test ให้ผลตรงกับของเดิมทุกเคสใน `tests/unit`
- รายการ commit ใช้ `uniform_list` (virtualized) ส่วนเส้น lane วาดด้วย path ของ GPUI ใน element ของแต่ละแถว
- ต้องรักษาจากของเดิม: โหลดเพิ่มทีละหน้า (`repo:logPage`), solo mode, search haystack ต่อ commit ที่สร้างไว้ล่วงหน้า,
  ความกว้างคอลัมน์ author/date คิดจาก log ทั้งหมด, popover ข้อความ commit ที่โหลด body ทีหลัง (`commit:body`),
  palette สี lane (`lanePalettes.ts`, light theme ต้องได้ contrast 3:1 บน canvas)
- ทดสอบกับ git/git (83k commits) ตั้งแต่ Phase 2

### 5.10 Diff view

`DiffView.vue` (2,275 บรรทัด) และ `utils/diffPlan.ts`, `wrapRows.ts`, `highlight.ts` เป็นส่วนที่ซับซ้อนที่สุด ให้อ่าน
`components/AGENTS.md` → DiffView ทั้งหมดก่อนเริ่ม
- 3 โหมด: Inline / Split / Compare (ribbon แบบ SmartGit, ค่าเริ่มต้นคือ Compare)
- Headers toggle, Wrap, Hide whitespace (`git diff -w`), Blame, Full file, ค้นหาใน diff, ตัวนับการเปลี่ยนแปลง, minimap, stage ทีละ hunk
- `diffPlan.ts` เป็น logic ล้วน ให้ port เป็น Rust พร้อม unit test เดิม
- syntax highlight: `highlight.ts` (1,243 บรรทัด, tokenizer ที่เขียนเอง) ให้ port ตรงๆ เพื่อให้สีเหมือนเดิม
  ห้ามเปลี่ยนไปใช้ tree-sitter โดยไม่ถาม
- แถว virtualized ที่ความสูงแปรผัน (wrap, แถบ "N unchanged lines") ต้องผ่าน prefix ความสูงเหมือนเดิม (`layoutPrefix`)

### 5.11 File preview

- markdown: เดิมใช้ `marked` + `DOMPurify` ใน GPUI ต้อง render เอง (heading, list, code block, table, link, รูปจาก `markdown:image`)
  link ต้องเปิดใน browser ของระบบเท่านั้น
- JSON: pretty print + สีของ token
- HTML/PDF: เปิดด้วยโปรแกรมของระบบเหมือนเดิม (`openFileInBrowser`) ไม่ render ในแอป
- รูป: แสดงจาก bytes (`GitImage`)

## 6. หน้าจอและ component ที่ต้องทำ

รายการนี้ได้จาก `src/renderer/src/components/` (หลัง merge 13/12/2026) ทุกตัวต้องมีคู่ใน GPUI ก่อนปิด Phase 7

### 6.1 โครงแอป
`App.vue` (shell, global keydown, toast/error), `TabBar.vue` (repo tab, slider, sync bar Push/Pull/Fetch/Stash, รายการ repo ตอน tab ล้น),
`WorkspaceButton.vue`, `WorkspaceSwitchSplash.vue`, `OpenRepoButton.vue`, `OpenRepoMenu.vue`, `OpenInButton.vue`,
empty state (design 7A อยู่ใน `App.vue`), `KittScanner.vue`, `ThinkSpinner.vue`

### 6.2 Sidebar
`Sidebar.vue` (LOCAL / REMOTE / TAGS / STASHES, list แบบ window, section ปรับความสูงได้), `SidebarRail.vue` (mini sidebar 64px, `Ctrl+B`),
`BranchChip.vue`, `StashPanel.vue`, `CollapseAllButton.vue`

### 6.3 Graph และ Changes
`GraphView.vue`, `GraphSettingsModal.vue`, `FilePanel.vue` (Changes: staged/unstaged/ignored/commit, tree, commit box, AI),
`ConflictView.vue`

### 6.4 Overlay และ modal
`DiffView.vue`, `FilePreviewModal.vue`, `BlameModal.vue`, `FileHistoryModal.vue`, `ReflogModal.vue`, `RebaseEditor.vue`,
`SquashModal.vue`, `StashCreateModal.vue`, `TagCreateModal.vue`, `CloneRepoModal.vue`, `OpenRepoModal.vue`, `RemoteManager.vue`,
`ChangelogModal.vue`, `ShortcutsModal.vue`, `ConfirmDialog.vue`, `PromptDialog.vue`, `SwitchDialog.vue`, `ErrorDialog.vue`,
`ToolsModal.vue` + `settings/` (General, Appearance, Remotes, AI, Terminal, Shortcuts), `CommandPalette.vue`

### 6.5 Context menu
`CommitContextMenu.vue`, `LocalBranchContextMenu.vue`, `TagContextMenu.vue`, `StashContextMenu.vue`, `RepoTabContextMenu.vue`,
`FileContextMenu.vue`, `ContextMenu.vue` (เมนูทั่วไป), `MenuHeader.vue`
- ใช้หน้าตาชุดเดียว (`.ctx-*` ใน `modern-ui.css`): แถว pill 30px, icon ในวงกลม 22px, label เป็นสีกลางจนกว่าจะ hover,
  โซน danger, submenu, คีย์บอร์ดตาม `utils/menuKeyboard.ts`
- เมนูต้องลอยอยู่เหนือทุกอย่าง (ใช้ deferred/overlay ของ GPUI) ซึ่งตรงกับ `<Teleport to="body">` เดิม

### 6.6 ส่วนที่ทำให้เหมือนเดิมเป๊ะไม่ได้ (ต้องบันทึกใน `gpui-progress.md` ว่าทำแทนอย่างไร)
- CSS ที่ GPUI 0.3.0 ไม่มี: `clip-path` (การ reveal ของ mini sidebar ใช้), `backdrop-filter`, `filter`, `mask`, `radial-gradient`,
  `color-mix` (คำนวณสีล่วงหน้าแทน), `text-box: trim-both` (จัดกึ่งกลาง label ของ toast)
- CSS transition: GPUI มี animation API แต่ไม่ใช่ transition อัตโนมัติ ต้องทำทีละจุด (slider ของ tab, การเลื่อนของปุ่มใน mini sidebar)
- การวาดตัวอักษร: DirectWrite ตรงๆ แทน Chromium ใช้ฟอนต์เดียวกันแต่ไม่เหมือนทุก pixel

### 6.7 คีย์ลัด
- ที่มาเดียวคือ `utils/shortcuts.ts` (27 รายการ ผู้ใช้แก้ได้ใน Settings → Shortcuts) ให้ port เป็นตารางเดียวกัน
  แล้วผูกกับ action ของ GPUI (`actions!` + `KeyBinding`)
- กติกาพิเศษเดิม (เช่น `Ctrl+B` ส่งต่อให้ shell เมื่อ focus อยู่ที่ terminal, `Ctrl+`` คือ "พาไปที่ terminal") อยู่ใน `src/renderer/AGENTS.md`

### 6.8 การเข้าถึง (a11y)
ของเดิมมี e2e `a11y.spec.ts` GPUI 0.3.0 มีตัวอย่าง `a11y.rs` (AccessKit) ให้ตรวจว่ารองรับ role/name ได้แค่ไหน แล้วตั้งชื่อปุ่ม icon ทุกตัว

## 7. ฟีเจอร์ที่ต้องครบ (checklist ความเท่ากัน)

ใช้ README ของ `main` และ e2e spec เป็นตัวอ้างอิงว่าฟีเจอร์ทำงานอย่างไร (spec หนึ่งไฟล์ต่อหนึ่งด้าน):

| ด้าน | spec ที่ใช้อ้างอิงพฤติกรรม |
|---|---|
| เปิด/clone/init repo, recent | `open-repo.spec.ts`, `clone.spec.ts`, `app.spec.ts` |
| workspace | `workspace.spec.ts` |
| graph, commit view, search | `commit-view.spec.ts`, `commit-chip.spec.ts`, `history-ops.spec.ts` |
| changes, file tree, ignored | `file-tree.spec.ts`, `watcher.spec.ts` |
| branch, merge, cherry-pick, conflict | `merge-branch.spec.ts`, `cherry-pick.spec.ts`, `conflict.spec.ts` |
| stash, tag | `stash-tag.spec.ts` |
| remote, push/pull/fetch | `remote.spec.ts` |
| preview | `preview.spec.ts` |
| palette, keyboard | `palette.spec.ts`, `keyboard.spec.ts` |
| settings, sizing | `settings.spec.ts`, `sizing.spec.ts`, `redesign.spec.ts`, `sidebar-mini.spec.ts` (`theme.spec.ts` ไม่ใช้แล้ว: ตัดการสลับธีมออกตามข้อ 5.5) |
| terminal | `terminal.spec.ts` |
| a11y | `a11y.spec.ts` |

นอกจากนี้ยังต้องมี: AI commit message (`ai.rs`: provider/model, Generate / Auto commit / Auto commit + push, cancel, repo pinning),
GitHub auth (`auth.rs`), undo (`git:undo`), reflog restore, interactive rebase, squash, hunk staging, open in editor/folder/terminal,
in-app update (ดูข้อ 10)

## 8. Phase และเกณฑ์ผ่าน

แต่ละ Phase เขียนในรูป `ขั้นตอน → verify` ถ้าเกณฑ์ไม่ผ่าน ให้หยุดแล้วรายงาน อย่าข้าม

### Phase 0 — โครง workspace และ `cano-core`
1. สร้าง `gpui/` workspace และแยก `cano-core` ตามข้อ 5.1 → verify: `cargo test` ใน `gpui/` ผ่าน
   (รวม `integration_tests.rs`) และ `cargo build --manifest-path src-tauri/Cargo.toml` ผ่าน
2. Tauri ใช้ core แล้วพฤติกรรมไม่เปลี่ยน → verify: `pnpm test:e2e:tauri` ผ่านเท่ากับก่อนแยก (บันทึกจำนวนที่ผ่านก่อนเริ่ม)
3. port `listIgnored` ตามข้อ 5.1 → verify: test ใหม่ที่จับเคส `new-pkg/debug.log` ผ่าน
4. สะพาน runtime (ข้อ 5.2) + หน้าต่างเปล่าที่เรียก `git --version` ผ่าน core แล้วแสดงผล → verify: รันแล้วเห็นผล ไม่มี panic

### Phase 1 — โครงแอป
1. Theme token ธีม dark จาก script (ข้อ 5.5) → verify: เทียบสีกับ CSS ด้วย script (`gen-theme.mjs --check`) แล้วตรงกันทุกตัว
2. Persistence + import จาก Electron (ข้อ 5.3) → verify: เปิดด้วย profile ทดสอบที่ copy มาจาก Electron แล้ว workspace/recent ตรงกับเดิม และ theme ที่ไม่ใช่ dark ถูก normalize เป็น dark
3. Tab bar, workspace, เปิด repo (ใช้ native dialog), empty state, toast/error dialog, ระบบคีย์ลัด → verify: เปิด/ปิด/สลับ repo ได้
   และ toast ทุกชนิดแสดงได้
4. Text input component (ข้อ 5.7) → verify: พิมพ์ไทยผ่าน IME, copy/paste, undo ได้บน Windows

### Phase 2 — Graph และ commit view (อ่านอย่างเดียว)
1. Graph + lane + load more + search + solo → verify: unit test ของ lane ผ่าน และเปิด git/git ได้ เลื่อนลื่น
2. คลิก commit แล้วเห็นไฟล์ + ข้อความใน Changes panel (commit mode) → verify: กดลูกศรค้างแล้วไม่สร้างคำสั่ง git ต่อแถว (ตรวจจาก log)
3. Watcher → refresh แบบแยกระดับ (ข้อ 5.3) → verify: แก้ไฟล์จากข้างนอกแล้ว Changes อัปเดตภายใน ~0.5 วินาที

### Phase 3 — Changes และ commit
1. stage/unstage/discard, tree, ignored box, commit box + ตัวนับ, undo → verify: ทำตามขั้นตอนใน `file-tree.spec.ts` ด้วยมือได้ครบ
2. AI commit message ทั้ง 3 โหมด + cancel → verify: ยกเลิกกลางทางได้และ repo pinning ถูก (สลับ tab ระหว่าง generate แล้วข้อความถูกทิ้ง)
3. **Gate วัดผล:** วัด RAM/CPU ตอนพักและตอนเลื่อน graph ด้วย git/git เทียบกับ Electron ด้วยวิธีใน `tauri-benchmark-windows.md`
   → verify: บันทึกตารางลง `gpui-progress.md` แล้ว **หยุดรอเจ้าของโปรเจกต์ตัดสินใจว่าจะไปต่อหรือไม่**

### Phase 4 — Diff, preview, blame, history
1. DiffView ครบตามข้อ 5.10 → verify: unit test ของ `diffPlan` ที่ port มาผ่าน และไฟล์ 20k บรรทัดเลื่อนได้ลื่น
2. FilePreview, Blame, File history → verify: markdown ที่มีรูป, JSON ใหญ่, และรูปแสดงได้

### Phase 5 — Sidebar และ sync
1. Sidebar ทุก section + mini sidebar + context menu ทั้งหมด (ข้อ 6.5) → verify: คีย์บอร์ดในเมนูทำงานตาม `menuKeyboard.ts`
2. Push/Pull/Fetch/Stash, force push lease, merge, cherry-pick, conflict view → verify: ทำตามขั้นตอนใน `remote.spec.ts`,
   `merge-branch.spec.ts`, `conflict.spec.ts` ด้วยมือได้ครบ

### Phase 6 — Terminal
1. ย้าย spike เข้า `cano-term` พร้อม custom element (ข้อ 5.8) → verify: รัน `spikes/gpui-term/bench.ps1` แบบเดิมกับแอปใหม่
   (เพิ่มโหมด) แล้ว CPU ตอน output หนักไม่เกิน ~30% และภาษาไทยผ่านการเทียบ pixel
2. tab/split/full window/คีย์ลัด/link/copy → verify: ทำตามขั้นตอนใน `terminal.spec.ts` ด้วยมือได้ครบ

### Phase 7 — Modal ที่เหลือ
Settings ทั้ง 6 แท็บ, command palette (design B), clone, rebase editor, squash, reflog, remote manager, changelog, shortcuts
→ verify: ทุก component ในข้อ 6 มีคู่แล้ว (ทำตารางติ๊กใน `gpui-progress.md`)

### Phase 8 — Release
1. in-app update และ packaging (ข้อ 10) → verify: ติดตั้งบนเครื่องที่ไม่มี Rust ได้ และ update จากเวอร์ชันก่อนหน้าได้
2. log (`logger.rs`: 7 วัน, 5 MB) → verify: ไฟล์ log อยู่ที่ตำแหน่งเดิม

**decisions (เจ้าของอนุมัติ 14/12/2026):** installer = NSIS เขียนเอง (per-user,
`gpui/packaging/git-cano.nsi`); ชื่อ/identity เดิม (Git Cano, `com.jutipong.git-cano`);
signing = minisign (Ed25519, keypair ใหม่ เก็บนอก repo ที่ `%TEMP%\opencode\gpui-signing`);
release แรก = prerelease บน GitHub (ไม่ mark latest) และเพราะ `releasesForApp` กรอง
prerelease ทิ้งสำหรับ build ที่ไม่ใช่ prerelease สาย preview จึงใช้เวอร์ชัน `-beta.N`
(3.0.0-beta.1 → 3.0.1-beta.1 …) จนกว่าจะมี release เต็มตัวแรก; dependency เพิ่มที่อนุมัติ:
`minisign-verify` + `embed-resource`; macOS = pipeline `.app`/`.dmg` (`gpui/scripts/build-mac.sh`)
เผื่อไว้แต่ยังไม่ได้ smoke test บนเครื่องจริง

### Phase 9 — วัดผลรวม
วัดแบบ `tauri-benchmark-windows.md` + `terminal-gpui-spike.md` ครบทุกช่วง (startup, idle, graph, commit click, switch tab, terminal)
→ verify: ตารางเทียบ Electron / Tauri / GPUI ใน `gpui-progress.md`

## 9. การทดสอบ

- **backend:** `cargo test` ของ `cano-core` (รวม integration test ที่สร้าง repo จริง)
- **logic:** unit test ของ Vitest 37 ไฟล์ใน `tests/unit` ส่วนที่ทดสอบ logic ล้วน (เช่น `lanes`, `lanePalettes`, `diffPlan`,
  `wrapRows`, `format`, `shortcuts`)
  ให้ port เป็น Rust test โดยใช้ input/expected ชุดเดิม
- **UI:** Playwright ใช้ไม่ได้ ให้ใช้ `TestAppContext` ของ GPUI (feature `test-support`) ทดสอบ entity และการตอบสนองต่อ action
  repo ของ GPUI มี crate `gpui_visual_tests` ให้ตรวจว่าใช้ทำ screenshot test ได้หรือไม่ก่อนเริ่ม Phase 1
- **ด้วยมือ:** ทุก Phase ที่เขียนว่า "ทำตามขั้นตอนใน spec ด้วยมือ" ให้บันทึกผลเป็น checklist ใน `gpui-progress.md`
- **วัดผล:** `spikes/gpui-term/bench.ps1` (เพิ่มโหมดของแอปใหม่) สำหรับ terminal และวิธีใน `tauri-benchmark-windows.md` สำหรับทั้งแอป

## 10. Packaging และการส่งให้ผู้ใช้

- version line ใหม่ ห้ามชนกับ Electron `1.x` และ Tauri `2.x` เพราะ updater แยกกันด้วย major (`updater.ts` → `majorOf`)
  **ให้ถามเจ้าของโปรเจกต์ว่าจะใช้ major เท่าไหร่** (เสนอ `3.x`)
- release ของแอปนี้ห้ามถูก mark เป็น **latest** บน GitHub เพราะ Electron ที่ติดตั้งอยู่ (≤ 1.9.15) ยังเช็ก `/releases/latest` อยู่
  (ดู root `AGENTS.md` → Releasing ข้อ 7)
- Windows: installer **NSIS เขียนเอง** (`gpui/packaging/git-cano.nsi`, per-user ลง
  `%LOCALAPPDATA%\Programs\Git Cano`), icon จาก `build/icons/cano.ico` (ฝังใน exe ด้วย
  `embed-resource` + ใช้เป็นไอคอน installer/shortcut)
- macOS: `.app` + `.dmg` (arm64), icon `cano.icns`, ยังไม่ sign เหมือนเดิม
  (`gpui/scripts/build-mac.sh`)
- in-app update: ใช้ logic ของ `src-tauri/src/updater.rs` เป็นต้นแบบ (feed + signature)
  แต่ feed ของสาย GPUI คือ **release list + asset ลายเซ็น minisign แบบ detached**
  (`git-cano-<ver>-setup.exe` + `.exe.sig`, verify ด้วย public key ที่ฝังตอน build
  ผ่าน env `CANO_UPDATER_PUBKEY`) ไม่ใช่ `latest.json` ของ Tauri — สคริปต์:
  `gpui/scripts/build-win.ps1` (build → NSIS → sign) และ
  `gpui/scripts/publish-release.ps1` (สร้าง prerelease + อัปโหลด asset)

## 11. ความเสี่ยงและคำถามที่ต้องถามเจ้าของโปรเจกต์

| # | เรื่อง | ทำอย่างไร |
|---|---|---|
| 1 | GPUI ยังไม่ถึง 1.0 อัปเดตแล้ว API พัง | pin `=0.3.0` อัปเกรดเป็นงานแยกที่มีเหตุผล |
| 2 | ไม่มี widget สำเร็จรูป (input, list, menu) งานบานปลาย | ประเมิน `gpui-component` ใน Phase 0 ถ้าใช้ได้ให้ถามก่อนเพิ่ม |
| 3 | IME ภาษาไทยใน input ของ GPUI | ทดสอบตั้งแต่ Phase 1 ข้อ 4 ถ้าไม่ผ่านให้หยุดและรายงาน เพราะเป็นข้อบังคับ |
| 4 | e2e 26 spec ใช้ไม่ได้ ความมั่นใจในการ regress ลดลง | test ระดับ entity + checklist ด้วยมือ + ตรวจ `gpui_visual_tests` |
| 5 | รูปใน terminal (Sixel/iTerm) `alacritty_terminal` ไม่รองรับ | ถามว่าจะตัดออกหรือทำเอง |
| 6 | major version ของแอปใหม่ และรูปแบบ installer | ถามก่อน Phase 8 |
| 7 | gate หลัง Phase 3 ถ้า RAM/CPU ไม่ดีกว่า Electron ชัดเจน | หยุดและให้เจ้าของตัดสินใจ อย่าทำต่อเอง |
| 8 | macOS: GPUI ใช้ Metal ยังไม่เคยทดสอบในโปรเจกต์นี้ | ทดสอบบน Mac ตั้งแต่ Phase 1 (ต้องใช้เครื่อง Mac) |
| 9 | backend Rust ตามหลัง Electron (ตัวอย่าง: `listIgnored`) | ก่อนเริ่มแต่ละ Phase ให้เทียบ `git log` ของ `src/main` กับ `src-tauri`/`cano-core` ว่ามีบั๊กฟิกซ์ที่ยังไม่ได้ port หรือไม่ |

## 12. ไฟล์ที่ต้องอ่านก่อนเริ่ม

1. `AGENTS.md` (root), `src/main/AGENTS.md`, `src/renderer/AGENTS.md`, `src/renderer/src/components/AGENTS.md`,
   `src/renderer/src/stores/AGENTS.md`, `tests/AGENTS.md`: กติกาและการตัดสินใจของ UI ทั้งหมด ซึ่งต้องรักษาไว้ในแอปใหม่
2. `docs/terminal-gpui-spike.md` และ `spikes/gpui-term/`: ตัวเลขและโค้ด terminal ที่ใช้เป็นจุดเริ่มต้น
3. `docs/tauri-plan.md`, `docs/tauri-benchmark-windows.md`: วิธีย้ายและวิธีวัดผลรอบก่อน
4. `docs/terminal-memory.md`, `docs/terminal-perf.md`: สิ่งที่ลองแล้วไม่เวิร์ก อย่าลองซ้ำ
5. `src-tauri/src/` ทั้งหมด: backend ที่จะกลายเป็น `cano-core`
6. `src/shared/api.ts`, `src/shared/types.ts`: รายการ operation ทั้งหมด 151 ตัว และ type ของข้อมูล
