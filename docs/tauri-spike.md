# Tauri spike — ผลวัด

แผนงานอยู่ที่ [`tauri-plan.md`](./tauri-plan.md)

## Phase 0 — Baseline (Electron 45, git-cano 1.9.11)

เครื่อง: macOS (Apple Silicon), build `out/` จาก `pnpm build`
วิธีวัด: `GITCANO_BENCH=1 pnpm exec playwright test tests/e2e/memory-bench.spec.ts`
(fixture repos: `main-repo`, `bulk-repo` 5,000 commits, `huge-repo` ไฟล์ 100k บรรทัด)

**osMemory** = memory ของทุก process ในแอปรวมกัน (macOS `footprint` — ตัวเลขเดียวกับคอลัมน์ Memory ใน Activity Monitor)
วัดด้วย `tests/e2e/proc-stats.ts` ซึ่งจะใช้วัด Tauri ด้วยวิธีเดียวกัน

### Memory

| Scenario | osMemory (ทั้งแอป) | main RSS | main heap | renderer heap | processes |
|---|---|---|---|---|---|
| boot (เปิด 3 repo) | **271 MB** | 187 MB | 8.5 MB | 7.5 MB | 4 |
| คลิก commit ไป-กลับ 10 ครั้ง | 312 MB | 186 MB | 7.2 MB | 8.1 MB | 4 |
| เลื่อน log 5,000 commits | 348 MB | 189 MB | 7.9 MB | 9.0 MB | 4 |
| entire-file diff 100k บรรทัด (inline) | 425 MB | 208 MB | 7.3 MB | 10.7 MB | 4 |
| entire-file diff 100k บรรทัด (split) | 410 MB | 208 MB | 7.3 MB | 10.8 MB | 4 |
| entire-file 25k บรรทัด | 381 MB | 212 MB | 8.1 MB | 11.0 MB | 4 |
| image diff | **449 MB** | 218 MB | 7.4 MB | 9.3 MB | 4 |

ข้อสังเกต: JS heap ของทั้ง main และ renderer เล็กมาก (< 20 MB) — memory ส่วนใหญ่คือ overhead ของ Chromium/Node
(main RSS ~190 MB ทั้งที่ heap ~8 MB) ซึ่งเป็นส่วนที่ Tauri ตัดออกได้

### CPU ตอน idle

| สถานะ | CPU (100% = 1 core) |
|---|---|
| ไม่ได้เปิด repo | ~0% |
| เปิด repo แล้วปล่อยนิ่ง 15 วินาที | **~26–28%** (GPU process ~15% + renderer ~11%) |

**ต้นเหตุ (ยืนยันแล้ว):** animation `active-dot-pulse` ของ `.branch-active-dot`
(`src/renderer/src/modern-ui.css`) เป็น `infinite` และ animate `box-shadow` ทำให้ต้อง repaint ทุกเฟรมตลอดเวลา

| ปิด animation ของ | CPU idle |
|---|---|
| ไม่ปิด | ~25% |
| `.commit-selection-ring` | ~22% (แทบไม่ต่าง) |
| `.branch-active-dot` | **0%** |

> ปัญหานี้ไม่เกี่ยวกับ Electron — ย้ายไป Tauri ก็จะตามไปด้วย ควรแก้บน `main` แยกต่างหาก
> (เช่นเปลี่ยนเป็น animate `transform`/`opacity` ของ pseudo-element, เล่นจำนวนรอบจำกัด หรือหยุดเมื่อหน้าต่างไม่ได้ focus)

### ขนาด

| | ขนาด |
|---|---|
| `.dmg` (arm64) | 112 MB |
| `Git Cano.app` หลังติดตั้ง | 281 MB |
| Windows `setup.exe` | ยังไม่ได้วัด (ต้อง build บน Windows) |

### ยังไม่ได้วัด

1. Windows ทั้งหมด (ต้องรันบนเครื่อง Windows)
2. Startup time — จะวัดพร้อม Tauri ใน Phase 4 ด้วยสคริปต์ตัวเดียวกัน เพื่อให้เทียบกันได้

## Phase 1 — Scaffold ✅

1. Tauri 2.13 (`@tauri-apps/cli`, `@tauri-apps/api`) + crate `src-tauri/` (`git-cano`, lib `git_cano_lib`)
2. `vite.tauri.config.ts` build เฉพาะ renderer → `out-tauri/` (dev server พอร์ต 5174 ไม่ชน electron-vite ที่ 5173)
3. Scripts: `pnpm tauri:dev`, `pnpm tauri:build`, `pnpm tauri:web` (build เฉพาะหน้าเว็บ)
4. หน้าต่างตั้งค่าเหมือน Electron (1400×900, min 1000×600, พื้นหลัง `#0f0f14`), identifier `com.jutipong.git-cano`, icon สร้างจาก `build/icons/cano.png`
5. CSP เดียวกับ `index.html` + `ipc:` สำหรับ Tauri IPC
6. Build แรก 48 วินาที, build ต่อ ๆ ไป 3–10 วินาที

## Phase 2 — API adapter ✅ (โครง)

1. **`src/shared/api.ts`** — ย้าย `window.api` ทั้งหมดออกจาก preload เป็น `createApi(transport)`
   - Electron: `src/preload/index.ts` เหลือแค่ transport บน `ipcRenderer`/`webFrame` (~30 บรรทัด)
   - Tauri: `src/renderer/src/api/tauri.ts` transport บน `invoke()`/`listen()`/`setZoom()`
   - type `Api` มาจาก `@shared/api` แล้ว (`env.d.ts` ไม่ import จาก preload อีก)
2. **ใช้ channel เดิมทั้งหมด** — Rust มี command เดียว `ipc(channel, args)` dispatch ด้วยชื่อ channel เดียวกับ `src/main/ipc/*`
   ทำให้ย้ายทีละ channel ได้; channel ที่ยังไม่ port ตอบ `Not implemented in the Tauri shell yet: <channel>`
3. `main.ts` ติดตั้ง adapter เฉพาะใน Tauri build (`import.meta.env.GIT_CANO_SHELL`) — Electron bundle ไม่มีโค้ด Tauri ติดไป (ตรวจแล้ว)
4. **ไม่ต้องแก้ 5 ไฟล์ที่คิดว่า import `electron`** — ตรวจแล้วเป็นแค่คำว่า electron ในคอมเมนต์ renderer ไม่ผูกกับ Electron เลย
5. Channel ที่ทำแล้วใน Rust: `app:getVersion`, `recent:list`, `app:log` และค่า default ชั่วคราวของ settings บางตัว

**ทดสอบ:**
- Tauri: เปิดแอปได้, renderer เรียก `recent:list` / `app:getVersion` สำเร็จ, channel ที่ยังไม่ทำได้ error ตามคาด
- Electron (หลังแก้ preload): `app`, `open-repo`, `settings`, `watcher`, `terminal` specs ผ่าน
- `app.spec.ts › inline, split and compare share the same margins` ล้ม (ขอบขวา 13 แทน 12 px) — **ล้มบน `main` ด้วย** ไม่เกี่ยวกับงานนี้

**ยังไม่ได้ตรวจด้วยตา:** ภาพหน้าจอ Tauri (terminal ไม่มีสิทธิ์ Screen Recording) — เปิดดูเองด้วย `pnpm tauri:dev`

## Phase 3 — Rust core ✅

1. **`git/runner.rs`** — เรียก `git` CLI ผ่าน `tokio::process`
   - env เหมือน `baseEnv()`: ตัด `git*` + ตัวแปรอันตราย (EDITOR, PAGER, GIT_CONFIG*…), ตั้ง `GIT_OPTIONAL_LOCKS=0`
   - error แบบ simple-git: exit ≠ 0 + มี stderr → error เป็นข้อความ stderr; exit ≠ 0 แต่ stderr ว่าง → ถือว่าสำเร็จ
   - Windows: `CREATE_NO_WINDOW` กันหน้าต่าง console กะพริบ
2. **`git/registry.rs`** — repo ที่เปิดอยู่ + active repo, ข้อความ error เดียวกับ `getRepo()` / `getRepoFor()`
3. **`git/status.rs`** — parse `status --porcelain -b -u --null` เลียนแบบ simple-git ทุกจุด รวมถึงพฤติกรรมเดิมที่ไฟล์ untracked
   ได้ `staged: "A"` และถูกจัดอยู่กลุ่มเดียวกับ staged
   - ลำดับไฟล์ใช้ตัวเปรียบเทียบที่ใกล้เคียง `Intl.Collator` (ไม่เหมือน 100% ในกรณีอักขระพิเศษ)
4. **`git/log.rs`** — port `parseLog`, `normalizeRef`, `orderParentsAfterChildren`, `assignLanes`, log cache (6 repo / 1000 commits)
5. **`settings.rs`** — `settings.json` / `recent.json` ใน app data dir ของ Tauri (คนละที่กับ Electron — ยังไม่ migrate)
6. **เทสต์ Rust 25 ตัว** (`cargo test`): port เคสจาก `parsers.test.ts` / `lanes.test.ts` + integration test รัน git จริงบน repo ชั่วคราว;
   `cargo clippy` สะอาด

## Phase 4 — repo → history ✅ ⚠️ จุดตัดสินใจ

**Channel ที่ทำแล้ว:** `repo:openPath`, `repo:init`, `repo:pickAndOpen`, `repo:pickDir`, `repo:setActive`, `repo:status`, `repo:close`,
`repo:log`, `repo:logCached`, `repo:logPage`, `repo:logSolo`, `repo:logSoloPage`, `commit:body`, `recent:add`,
`app:get/setStatusAccelerators`, `app:get/setWorktreeWatcher`

**Watcher (`watcher.rs`)** — crate `notify` (FSEvents บน macOS / ReadDirectoryChangesW บน Windows); filter และ debounce เหมือน Electron
(300ms, worktree รอไม่เกิน 2s, ข้าม `index` / `*.lock` / `FETCH_HEAD`, toggle worktree ได้โดยไม่แตะ `.git`)

**Test hook:** `GIT_CANO_E2E_SEED=<path1>:<path2>` เปิด repo เป็น workspace `Main` ตอนเริ่ม (แบบเดียวกับ `tests/e2e/launch.ts`)

### ผลวัด (macOS, release build, เปิด 3 fixture repo เหมือน memory-bench)

| | Electron 1.9.12 | Tauri | ต่าง |
|---|---|---|---|
| Memory ทั้งแอปหลังเปิด 3 repo | 267–271 MB | **154 MB** | **−43%** |
| └ แยก process | main 187 / renderer+GPU+utility ที่เหลือ | WebContent 102 · git-cano 30 · GPU 16 · Networking 7 | |
| CPU idle | ~1.4% (หลังแก้ animation) | **0.3%** | |
| `.dmg` | 112 MB | **4.3 MB** | **−96%** |
| `.app` หลังติดตั้ง | 281 MB | **5.1 MB** | **−98%** |
| Release build (Rust, LTO) | — | ~1.5–2 นาที | |

**ข้อควรระวังในการอ่านตัวเลข memory:**
1. Tauri ยังไม่ได้ port branch / tag / stash / remote — sidebar ของ Tauri จึงโหลดข้อมูลน้อยกว่า (ส่วนนี้เป็น JS heap ระดับไม่กี่ MB
   ตามที่ Phase 0 วัดไว้ จึงไม่น่าทำให้ตัวเลขเปลี่ยนมาก)
2. Electron วัดผ่าน Playwright (มี CDP ต่ออยู่), Tauri วัดด้วยสคริปต์ `footprint` โดยนับ process WebKit ที่เกิดใหม่หลังเปิดแอป
3. ยังไม่ได้วัดฉากที่หนัก (log 5,000 commits, diff 100k บรรทัด) เพราะ diff/commit details ยังไม่ได้ port — จะวัดหลัง Phase 5
4. Windows ยังไม่ได้วัด — WebView2 เป็น Chromium จึงคาดว่าลดได้น้อยกว่า macOS

## Phase 5 — slice ที่เหลือ (กำลังทำ)

**ความคืบหน้า: 65 / 149 channel** — ทุก channel ที่ UI เรียกตอนเปิด repo ทำแล้ว ยกเว้น settings ของ auth / AI / open-in

### ทำแล้วรอบนี้
1. **อ่าน:** `branch:list` / `branch:cached` / `branch:soloFiles`, `tag:list`, `stash:list`, `remote:has`, `repo:state`
2. **Changes:** `file:diff`, `file:diffMeta`, `file:content`, `file:image`, `file:stage` / `stageAll` / `unstage` / `unstageAll`,
   `file:discard` / `discardUnstaged`
3. **Commit:** `commit:details`, `file:commitDiff` / `commitDiffWithMeta` / `diffWorktree` / `commitImage` / `commitContent`,
   `commit:message`, `commit:revert`, `commit:checkout`, `git:undoPeek` / `git:undo` (undo journal 10 รายการต่อ repo)
4. **History:** `reflog:list` / `reflog:restore`, `file:history`, `file:blame`
5. **Branch / stash / tag (local):** `branch:create` / `checkout` / `checkoutRemote` (stash → checkout → reapply ตรวจด้วย stash tip
   เหมือนเดิม), `branch:delete`, `stash:create` / `apply` / `drop` (+ undo), `tag:create` / `delete`
6. **Adapter:** แปลง `GitImage.data` จาก array ใน JSON กลับเป็น `Uint8Array` (ไม่งั้น `new Blob([data])` จะพัง)
7. **เทสต์ Rust 43 ตัว** — เพิ่ม parser ของ diff / commit show / blame / reflog / file history (port จาก Vitest) และ integration test
   ของ stage → commit → undo, checkout พร้อม stash (ทั้งกรณี conflict และไม่ conflict), stash drop → undo

### รอบที่ 2: network + auth ✅ (92 / 149 channel)
1. **`auth.rs`** — `auth.json` (GitHub token + SSH key ที่เลือก, chmod 600), จัดการ key ใน `~/.ssh` (list / generate / delete / test),
   ยืนยัน token กับ GitHub API (`ureq`) + cache profile/avatar, `auth_git_env()` ใส่ credential ให้เฉพาะคำสั่ง network
2. **`git/remotes.rs`** — fetch / push / pull, push/pull ราย branch (pull branch อื่นแบบ fast-forward โดยไม่ checkout), ลบ branch/tag
   บน remote, push tag, `ls-remote` tag, `remote -v` / add / set-url / test URL, clone
   - force push ใช้ `--force-with-lease` เทียบกับ remote-tracking ref เหมือนเดิม และแปลข้อความ "(stale info)"
3. **`repo:clone`** (ตรวจชื่อโฟลเดอร์ด้วย port ของ `shared/clone.ts`), **`app:openExternal` / `app:openInFolder`** ผ่าน `tauri-plugin-opener`
4. **แก้ runner ให้ข้อความ error = stdout + stderr** ตาม `getErrorMessage` ของ simple-git — เจอตอนเทสต์ force push:
   `git push --porcelain` เขียน "(stale info)" ลง stdout ถ้าใช้แค่ stderr ข้อความอธิบายจะไม่ขึ้น
5. **เทสต์ Rust 52 ตัว** — เพิ่ม integration test กับ bare repo ในเครื่อง: clone → push → fetch → pull, push/pull ราย branch,
   ลบ branch บน remote, push/list/ลบ tag, force push ที่ต้องถูกปฏิเสธเพราะ remote มี commit ที่ยังไม่ได้ fetch
6. **ภาพจากแอปจริง** (repo ที่มี remote): remote branch `main` และ chip `origin/main` แสดงถูก; ตอนเปิดเหลือ "Not implemented"
   แค่ `ai:getConfig` และ `app:getOpenInTargets`

### รอบที่ 3: merge / conflict / rebase ✅ (112 / 149 channel)
1. **`git/merge.rs`** — dry-run ด้วย `merge-tree --write-tree` (merge + cherry-pick), `mergeInto` (fast-forward ref ตรง ๆ, merge ใน
   worktree ชั่วคราว, ถ้า conflict ค่อย checkout แล้ว merge ใน repo หลัก), conflict (`ours`/`theirs`, อ่าน 3 stage, บันทึกผล, mark
   resolved), merge continue/abort, cherry-pick (+ continue/abort), `ref:reset`, squash (plan + run), interactive rebase (plan / start /
   continue / abort)
2. **Undo** เพิ่มชนิด `BranchTip` (`update-ref` แบบ compare-and-swap) สำหรับ merge ที่ขยับ branch อื่นโดยไม่ checkout
3. **Interactive rebase editor:** Electron ใช้ Node helper ผ่าน `ELECTRON_RUN_AS_NODE` — Tauri ใช้ binary ของแอปเองแทน
   (`git-cano --git-cano-rebase-editor <file>` จัดการใน `main.rs` ก่อนเปิดหน้าต่าง แล้วออกทันที) เขียน todo และ message จาก
   `.git/git-cano-rebase-plan.json` ด้วย logic เดิม
4. **Merge conflict** คืนข้อความแบบ simple-git (`CONFLICTS: a.txt:content`) ทั้งที่ git exit 1 แต่ stderr ว่าง
5. **เทสต์ Rust 57 ตัว** — เพิ่ม: fast-forward branch อื่น + undo, merge ใน worktree ชั่วคราว, cherry-pick + undo, reset mixed,
   merge conflict + `repo:state`, interactive rebase จริง (squash พร้อมข้อความใหม่ + reword) ผ่าน editor ตัวใหม่

### รอบที่ 4: ไฟล์อื่น ๆ + AI + Open in ✅ (139 / 149 channel — Phase 5 ครบ)
1. **`git/files.rs`** — ไฟล์ใน stash (รวม untracked ใน parent ที่ 3), รายการไฟล์ / ไฟล์ที่ ignore (โฟลเดอร์ที่ ignore ทั้งก้อนเป็นรายการ
   เดียว), แหล่งที่มาของ ignore rule, เพิ่ม rule ลง `.gitignore` (append อย่างเดียว, escape glob, กันซ้ำ), stage ทีละ hunk,
   รูปใน markdown (port `resolveMarkdownImagePath`)
2. **`ai.rs`** — port `opencode.ts` ครบ: 3 API family, fallback ของ reasoning effort (`minimal → low → none`), ขยาย budget ครั้งเดียว
   เมื่อหมด token, header `x-opencode-session` + user agent, ยกเลิกระหว่างรอ (คืน "Generation cancelled" ทันที), รายการ model
   (OpenCode Go / OpenRouter + fallback รายการล่าสุด), port `getChangesContext()`
3. **`open_in.rs`** — terminal ภายนอก, VS Code, Kiro, Rider (รวม JetBrains Toolbox), Visual Studio (`vswhere`), Notepad++/Nextpad++,
   editor เริ่มต้น, เปิดไฟล์ใน browser; ตรวจหา `.sln` เดียวแบบเดิม
4. **เทสต์ Rust 68 ตัว** — เพิ่ม: stash file views, ignore rules, stage hunk ที่ 2 จาก 2, path ของรูปใน markdown, request body /
   การดึงข้อความ / error ของ AI, ตรวจ C# solution
5. **เปิดแอปจริง 3 repo:** ไม่มี channel ไหนตอบ "Not implemented" แล้ว

**ยังไม่ได้ทดสอบกับบริการจริง:** GitHub API, OpenCode Go / OpenRouter (ต้องใช้ token ของผู้ใช้) และการเปิดแอปภายนอกจริง

### ยังเหลือ (นอก Phase 5)
- ~~`terminal:*` (7) → Phase 6~~ ✅
- `update:*` (3) → Phase 8

## Phase 6 — Terminal ✅ (146 / 149 channel)

1. **`terminal.rs`** — `portable-pty` (ตัวเดียวกับ WezTerm), 1 shell ต่อ terminal id, ไม่ผูกกับอายุ repo
   - `create` ซ้ำด้วย id เดิม → ได้ shell เดิม (resize แทน); clamp ขนาด 0 ตอน panel ซ่อน
   - Windows: บังคับ UTF-8 (`chcp 65001` / `UTF8Encoding($false)`), `pwsh` ไม่มี → ใช้ cmd, ตรวจ pwsh แบบรองรับ Store alias
   - เติม PATH ด้วย user bin ที่มีจริง (port `mergePathValue`), `TERM` / `COLORTERM` / `LANG`
   - ถอด UTF-8 ข้ามรอบการอ่าน (ไทยไม่ขาดกลางตัว), ส่ง `terminal:data` / `terminal:exit`, ปิดทุก shell ตอนออกจากแอป
2. **แก้ระหว่างทาง:** ตั้ง `PWD` = repo — ไม่งั้น zsh เห็น `PWD` ที่สืบทอดจาก process แม่ไม่ตรงกับ cwd แล้วแสดง
   `/private/var/…` แทน `/var/…` (เจอจากการเทียบภาพกับ Electron)
3. **Windows / ไทยใน TUI:** `portable-pty` ใช้ `conpty.dll` + `OpenConsole.exe` ที่วางข้าง exe ก่อน ConPTY ของระบบ
   (เทียบเท่า `useConptyDll: true` ของ Electron) → **Phase 8 ต้องแนบสองไฟล์นี้ไปกับ installer**; ยังไม่ได้ทดสอบบน Windows
4. **เทสต์:** PTY จริงบน macOS — spawn, echo, id เดิมได้ shell เดิม, ไทยผ่าน, exit code 3 กลับมา, session ถูกล้าง; ภาพจากแอปจริง:
   เปิด terminal, `echo สวัสดี จาก Tauri`, `git log`, `pwd` ตรงกับ Electron
5. **Test hook ใหม่:** `GIT_CANO_E2E_SCRIPT` — JS ที่รันตอนโหลดหน้า (ใช้คลิก/พิมพ์สำหรับ smoke test + ภาพ)
6. ไอคอนใน prompt เป็นสี่เหลี่ยมทั้ง Tauri และ Electron (prompt ต้องใช้ Nerd Font) — ไม่ใช่ปัญหาของ Tauri

## Phase 7 — App shell ✅

1. **`menu.rs`** — เมนูแบบเดียวกับ `setupMenu()`:
   - macOS app menu เขียนเอง (ไม่มี About ของระบบ), **Edit menu** (undo/redo/cut/copy/paste/select all — ถ้าไม่มี Cmd+C/V/A จะไม่
     ทำงานใน WebView บน macOS), View (reload, force reload, devtools, fullscreen), Window (What's new → `changelog:open`,
     About Git Cano → เปิด repo)
   - ไม่มี accelerator ของ zoom (zoom เป็นของ ui store), **Cmd/Ctrl+W ปล่อยให้ renderer ปิด tab**, ปิดหน้าต่างเป็น Cmd/Ctrl+Shift+W
2. **macOS:** ปิดหน้าต่างแล้วแอปยังอยู่ (เหมือน Electron), คลิก Dock แล้วหน้าต่างกลับมา; ทุก OS ปิด shell ทั้งหมดตอนออก
3. **DevTools ใน release** — เปิด feature `devtools` ของ Tauri (Electron มี Toggle DevTools ใน View menu ทุก build)
4. **ไม่ทำ:** single-instance และจำตำแหน่งหน้าต่าง — Electron ไม่มีทั้งสองอย่าง จึงคงพฤติกรรมเดิม
5. **ตรวจแล้ว:** ภาพแถบเมนู macOS ขึ้น app menu → File → Edit → View → Window
   (ชื่อแอปเป็น `git-cano` เพราะรัน binary ตรง ๆ — `.app` ที่ bundle แล้วจะเป็น "Git Cano")
6. **ยังไม่ได้ตรวจ:** shortcut ผ่านเมนู (Cmd+C/V, Cmd+Shift+W) และ Dock reopen — ต้องกดคีย์จริง

## Phase 8 — Updater + packaging (ส่วนที่ทำบน Mac ได้) ✅

1. **`updater.rs`** — `tauri-plugin-updater` แทน electron-updater, พฤติกรรมเดิม: ดาวน์โหลด/ติดตั้งในแอปเฉพาะ Windows ที่ติดตั้งแล้ว
   (release build), macOS/dev เปิดหน้า release; retry 3 ครั้งเมื่อ error ชั่วคราว (5xx, timeout), ข้อความ error สั้น,
   ส่ง `update:progress` / `update:downloaded` / `update:error` → **149 / 149 channel**
2. **Feed:** `latest.json` บน GitHub release ล่าสุด (คนละไฟล์กับ `latest.yml` ของ Electron จึงอยู่ release เดียวกันได้)
3. **ยังปิด auto-update ไว้จนกว่าจะมี signing key:** `plugins.updater.pubkey` ว่าง → `update:canAuto` = false และ
   `createUpdaterArtifacts: false` — build ที่ไม่มี key จึงไม่มีทางเสนออัปเดตที่ตรวจลายเซ็นไม่ได้
4. **Windows (`tauri.windows.conf.json`):** แนบ `conpty.dll` + `OpenConsole.exe` จาก node-pty (`prebuilds/win32-x64/conpty/`, ชุด
   เดียวกับที่ Electron ใช้) ไปวางข้าง exe; NSIS ติดตั้งแบบ per-user เหมือนเดิม
   - ถ้าเลิกใช้ Electron/node-pty ในอนาคต ต้องย้ายสองไฟล์นี้มาเก็บเอง (เช่น `build/windows/`)

### ผลวัดเทียบ Electron (macOS, release build, ฉากเดียวกับ memory-bench)

| | Electron 1.9.12 | Tauri | ต่าง |
|---|---|---|---|
| เปิด 3 repo | 271 MB | **112 MB** | **−59%** |
| เลื่อน log 5,000 commits | 348 MB | **146 MB** | **−58%** |
| diff ทั้งไฟล์ 100k บรรทัด | 410–425 MB | **183 MB** | **−56%** |
| `.dmg` | 112 MB | **5.9 MB** | −95% |
| `.app` | 281 MB | **7.9 MB** | −97% |

- Tauri แยก process: WebContent (หน้า Vue) 65–103 MB, backend Rust 27–59 MB, GPU ~16 MB, Networking ~6 MB
- ตอนนี้ sidebar โหลดข้อมูลครบแล้ว (ตัวเลข Phase 4 ที่ 154 MB วัดตอนยังไม่ครบ — ความต่างมาจาก run ต่อ run ด้วย)
- ฉาก Tauri ขับด้วย `GIT_CANO_E2E_SCRIPT` (`bench-tauri.sh`), Electron ด้วย `memory-bench.spec.ts` — ขั้นตอนใกล้เคียงแต่ไม่เหมือน
  100% (Electron คลิก commit ไปมาก่อนเลื่อน log); ยืนยันด้วยภาพว่า diff 100k บรรทัดเปิดอยู่จริงตอนวัด

### ยังเหลือใน Phase 8 (ต้องใช้เจ้าของโปรเจกต์)
1. **Signing key:** `pnpm tauri signer generate -w ~/.tauri/git-cano.key` → ใส่ public key ใน `plugins.updater.pubkey`, เปิด
   `createUpdaterArtifacts`, ตั้ง `TAURI_SIGNING_PRIVATE_KEY` / `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` ตอน build
2. **Build Windows:** `pnpm tauri build` บนเครื่อง Windows (ต้องมี Rust + WebView2) → `src-tauri/target/release/bundle/nsis/`
   แล้วทดสอบ: terminal ภาษาไทยใน TUI, pwsh/cmd, เปิด VS Code/Rider, วัด memory
3. **ทางย้ายผู้ใช้ Electron → Tauri:** ตัดสินใจหลัง Phase 10 (ตัวเลือก: Electron รุ่นสุดท้ายเปิดหน้าดาวน์โหลด Tauri installer, หรือ
   ออก Tauri เป็นแอปแยกช่วงเปลี่ยนผ่าน) + migrate `settings.json` / `auth.json` / `opencode.json` / `recent.json` และ localStorage

## Phase 9 — Tests ✅ (macOS)

1. **Test bridge** (`src-tauri/src/bridge.rs`, cargo feature `e2e` — ไม่เข้า release): WebSocket บน localhost ที่ใช้ dispatcher ตัวเดียวกับ
   `invoke()` และส่งต่อทุก event; โหมดนี้ไม่เปิดหน้าต่าง
2. **Adapter:** `?bridge=<port>` → transport ผ่าน WebSocket (คำขอก่อน socket เปิดจะถูกต่อคิว)
3. **`tests/e2e/launch.ts`:** `GITCANO_E2E_TARGET=tauri` → เปิด backend (แยก `GIT_CANO_DATA_DIR`), serve `out-tauri/`, เปิดใน
   Playwright WebKit (หรือ Chromium) แล้วคืน `page` แบบเดิม — spec ไม่ต้องแก้
4. **`pnpm test:e2e:tauri`** = build หน้าเว็บ + backend (`--features e2e`) + รัน Playwright กับ Tauri
5. **`GIT_CANO_DATA_DIR`** — โฟลเดอร์ข้อมูลของแอป override ได้ (เทสต์ไม่แตะ settings / token จริง)

### ผล (WebKit, backend Rust จริง)

| | ผล |
|---|---|
| spec ที่ใช้แค่ `page` (20 ไฟล์) | **112 / 112 ผ่าน** |
| ชุดเดียวกันบน Chromium (4 ไฟล์ ตัวอย่าง) | 18 / 18 ผ่าน |
| Electron (หลังแก้ `launch.ts` / `theme.spec.ts`) | ผ่านเหมือนเดิม |

- **เจอระหว่างทาง:** หน้า Vue ว่างเพราะ CSP (`connect-src`) บล็อก WebSocket → server ของเทสต์เติม `ws://127.0.0.1:*` ให้หน้าเทสต์
  (CSP ของ production ไม่เปลี่ยน)
- **`theme.spec.ts`:** WebKit คืนค่า custom property ต่างจาก Chromium (`"SF Mono"` vs `'SF Mono'`, `#111` vs `#111111`) — ปรับให้
  เทียบแบบ normalize; ไม่ใช่บั๊กของแอป
- **ยังรันกับ Tauri ไม่ได้:** `app.spec.ts` (heap ของ main process), `sizing.spec.ts` (`BrowserWindow`), `open-repo.spec.ts` (stub dialog),
  `memory-bench.spec.ts` (ใช้ `bench-tauri.sh` แทน), `terminal.spec.ts` (Windows-only) — ต้องเพิ่ม test command ฝั่ง Rust ถ้าจะครอบคลุม
- **ยังไม่ได้ทำ:** Windows แบบต่อแอปจริงผ่าน CDP (WebView2) + job ใน CI

## Phase 10 — สรุปและข้อเสนอ

### ภาพรวม

Branch `tauri` (10 commit จาก `main` 1.9.12) ทำให้ git-cano รันบน Tauri 2 ได้ครบทุกฟีเจอร์ โดยใช้ UI Vue ชุดเดิมทั้งหมด — Electron
ยังรันได้เหมือนเดิมใน branch เดียวกัน (renderer และ `window.api` ใช้ร่วมกันผ่าน `createApi(transport)`)

- Backend Rust ~9,000 บรรทัด (`src-tauri/src`) แทน `src/main` ~6,000 บรรทัด TypeScript
- **149 / 149 channel**, ชื่อ channel / argument / ข้อความ error เหมือน Electron (renderer ไม่ต้องรู้ว่ารันบนอะไร)

### ตัวเลขเทียบ Electron (macOS arm64, release build)

| | Electron 1.9.12 | Tauri | ต่าง |
|---|---|---|---|
| Memory: เปิด 3 repo | 271 MB | 112 MB | **−59%** |
| Memory: เลื่อน log 5,000 commits | 348 MB | 146 MB | **−58%** |
| Memory: diff ทั้งไฟล์ 100k บรรทัด | 410–425 MB | 183 MB | **−56%** |
| CPU ตอนเปิดทิ้งไว้ | ~1.4% (หลังแก้ animation บน `main`) | ~0.3% | |
| `.dmg` | 112 MB | 5.9 MB | −95% |
| `.app` หลังติดตั้ง | 281 MB | 7.9 MB | −97% |

ระหว่างทางยังได้ของที่ใช้กับ Electron ด้วย: แก้ animation ที่กิน CPU ~25% (ออกไปแล้วใน 1.9.12) และแก้วันที่ / ชื่อไฟล์ให้แสดงถูกบน WebKit

### ความมั่นใจ

| ด้าน | หลักฐาน |
|---|---|
| ตรรกะ git | เทสต์ Rust 74 ตัว (parser ที่ port จาก Vitest + integration test บน git จริง: commit/undo, stash, merge, cherry-pick, interactive rebase, push/pull/force-with-lease, terminal PTY จริง) |
| UI + backend ร่วมกัน | e2e เดิม 112 เทสต์ผ่านกับ backend Rust บน WebKit (และตัวอย่างบน Chromium) |
| หน้าตา | เทียบภาพกับ Electron ทุก slice — เจอและแก้ความต่างของ WebKit 2 จุด |

### ความเสี่ยงที่ยังเหลือ

| # | ความเสี่ยง | ระดับ | ทางจัดการ |
|---|---|---|---|
| 1 | **Windows ยังไม่ได้ทดสอบเลย** (build, WebView2, ConPTY + ไทยใน TUI, pwsh, Open in, memory) | สูง | build + ทดสอบบนเครื่อง Windows; เพิ่ม job CI (Playwright ต่อ WebView2 ผ่าน CDP) |
| 2 | **ย้ายผู้ใช้ Electron → Tauri**: identifier เดียวกันแต่โฟลเดอร์ข้อมูลคนละที่; localStorage (workspace, ตั้งค่า UI) อยู่ใน leveldb ของ Electron | สูง | Electron รุ่นสุดท้าย export ข้อมูล (ไฟล์ใน userData + localStorage เป็น JSON) → Tauri import ตอนเปิดครั้งแรก, แล้วให้ updater ของ Electron พาไปหน้า/ไฟล์ของ Tauri |
| 3 | **Signing key ของ updater** ยังไม่มี | กลาง | `pnpm tauri signer generate` แล้วเก็บ private key ไว้นอก repo |
| 4 | **macOS ad-hoc signing**: สิทธิ์ระบบ (เช่น Screen Recording) และ Gatekeeper ไม่จำข้ามอัปเดต — เป็นทั้ง Electron และ Tauri | กลาง | ถ้าจะจริงจังกับ macOS ต้องมี Developer ID + notarization |
| 5 | **WebKit ≠ Chromium** บน macOS: อาจมีจุด CSS/JS อื่นที่ต่างอีก | กลาง | e2e บน WebKit จับได้แล้ว 2 จุด — รันชุดเต็มบน WebKit เป็นประจำ |
| 6 | spec ที่ยังรันกับ Tauri ไม่ได้ 5 ไฟล์ (heap main, `BrowserWindow`, dialog stub, memory-bench, terminal Windows) | ต่ำ | เพิ่ม test command ฝั่ง Rust เฉพาะ feature `e2e` |
| 7 | ยังไม่ได้ทดสอบกับบริการจริง: GitHub API, OpenCode Go / OpenRouter | ต่ำ | ลองใน Settings ด้วย token จริง |

### ข้อเสนอ

**ไปต่อ — แต่ยังไม่ merge เข้า `main`** ตัวเลขคุ้มชัดเจนและความครบของฟีเจอร์/เทสต์เพียงพอ ที่ขาดคือ Windows กับการย้ายผู้ใช้
ซึ่งต้องมีก่อนปล่อยจริง ลำดับที่แนะนำ:

1. **ทดสอบบน Windows** (ข้อ 1) — ถ้าเจอปัญหาใหญ่ที่ WebView2/ConPTY ค่อยทบทวนอีกที
2. **Signing key + feed** (ข้อ 3)
3. **Migration** (ข้อ 2) — export ใน Electron รุ่นสุดท้าย + import ใน Tauri รุ่นแรก
4. **ออก Tauri เป็น 2.0.0** (เปลี่ยน shell = headline change) ผ่าน GitHub release เดิม; Electron 1.9.x รุ่นสุดท้ายแจ้งผู้ใช้ให้อัปเดต
5. **หลัง 2.0.0 นิ่งแล้ว** ลบ Electron ออก: `src/main`, `src/preload`, electron-vite / electron-builder / electron-updater / simple-git /
   node-pty (ย้าย `conpty.dll` + `OpenConsole.exe` มาเก็บเอง), และย้ายกติกาใน `src/main/AGENTS.md` ไปไว้กับ `src-tauri/`

ทางเลือกอื่น:
- **รันคู่กันระยะยาว** — ไม่แนะนำ: ทุกฟีเจอร์ใหม่ต้องเขียน backend สองรอบ (TS + Rust)
- **หยุด** — ถ้าทดสอบ Windows แล้วเจอปัญหาที่แก้ไม่ได้ (เช่น ไทยใน TUI บน ConPTY) ยังเก็บของที่ได้ไว้ได้ (`createApi`, แก้ WebKit,
  เทสต์ที่ normalize แล้ว)

## หลัง Phase 10 — งานที่ทำได้โดยไม่ต้องรอ

1. **ย้ายไฟล์ตั้งค่าจาก Electron (`migrate.rs`)** — ตอนเปิดครั้งแรก คัดลอก `settings.json`, `auth.json`, `opencode.json`, `recent.json`,
   `github-profile.json`, `github-avatar.bin` จาก `userData` ของ Electron (`~/Library/Application Support/git-cano`,
   `%APPDATA%\git-cano`, `~/.config/git-cano`) มาไว้ในโฟลเดอร์ของ Tauri
   - คัดลอกอย่างเดียว ไม่แตะไฟล์ของ Electron; ไม่ทับไฟล์ที่ Tauri มีอยู่แล้ว; ทำครั้งเดียว (ไฟล์ marker); ไฟล์ที่มี token ตั้งสิทธิ์ 600
   - ข้ามเมื่อตั้ง `GIT_CANO_DATA_DIR` (เทสต์ไม่อ่านไฟล์จริงของผู้ใช้)
   - **localStorage** (tab ของ workspace, ค่าตั้ง UI): Tauri อ่านเองจาก `Local Storage/leveldb` ของ Electron ด้วย `rusty-leveldb` —
     copy โฟลเดอร์ไป temp ก่อนเปิด (Electron เปิดค้างได้ และ DB ของ Electron ไม่ถูกเขียน), เอาเฉพาะ key ของ origin `file://`
     (แอปที่ติดตั้ง), แล้วใส่ให้หน้าต่างหลักผ่าน `initialization_script` เฉพาะตอน localStorage ของ Tauri ยังว่าง; ทำครั้งเดียว (marker
     `.imported-local-storage-from-electron`); อ่านไม่ได้ก็ log warn แล้วลองใหม่รอบหน้า ไม่ต้องแก้ฝั่ง Electron
   - เทสต์ชี้ไปที่โปรไฟล์ Electron ทดสอบได้ด้วย `GIT_CANO_ELECTRON_DIR` (ใช้คู่กับ `GIT_CANO_DATA_DIR` ได้)
   - `workspace.json` ใน `userData` เป็นไฟล์เก่าที่ไม่มีโค้ดไหนใช้แล้ว จึงไม่ย้าย
2. ~~**CI บน Windows (`.github/workflows/tauri.yml`)**~~ — เพิ่มแล้วลบออก: ทดสอบบนเครื่อง Windows จริงแทนตาม
   [`tauri-windows-test.md`](./tauri-windows-test.md) (CI รอบที่รันไปเจอว่าเทสต์ interactive rebase ต้อง `cargo build` ก่อน
   `cargo test` — แก้แล้วและอยู่ในแผน Windows)
3. **`pnpm test:e2e:tauri`** เปลี่ยนเป็น `scripts/test-e2e-tauri.mjs` ให้ใช้ได้บน Windows ด้วย (รับชื่อ spec ต่อท้ายได้)
4. integration test ของ Rust ตั้ง `core.autocrlf=false` เพื่อให้ผลเหมือนกันบน Windows
5. **ปิดช่องว่างความเสี่ยงข้อ 6:** helper ใน `launch.ts` ที่ใช้ได้ทั้งสอง shell — `stubOpenDialog()` (Tauri ผ่าน test channel
   `e2e:stubDialog` ของ bridge), `setWindowSize()` (Tauri ปรับ viewport), `mainProcessBytes()` (Tauri วัด process backend จาก OS)
   - `open-repo.spec.ts`, `sizing.spec.ts`, `app.spec.ts` รันกับ Tauri ได้แล้วและยังผ่านบน Electron (11 + 23 เทสต์ทั้งสองฝั่ง)
   - ที่ยังเฉพาะ Electron: `terminal.spec.ts` (Windows, ดัก `webContents.send` / `shell.openExternal`), `memory-bench.spec.ts`
   - `app.spec.ts › …share the same margins` ได้ 13 แทน 12 px **ทั้งบน Electron และ Tauri/WebKit บน macOS** — เป็นเรื่อง layout ของ
     macOS ไม่ใช่ของ shell (บน Windows CI ผ่าน)

## ปรับให้พฤติกรรมเท่า Electron (Windows)

audit โค้ดสองฝั่ง แล้วทดสอบกับแอปจริงผ่าน CDP + คีย์จริงจาก OS

1. **Rust backend:** ตรวจรูปใน clipboard ได้ (`arboard`, แปะ screenshot ลง TUI ใน terminal ได้), log แบบเดียวกับ Electron
   (`logger.rs` แทน `tauri-plugin-log`), ตัด `error:` นำหน้า error ของ IPC, ล้าง cache `remote:has` เมื่อ `.git/config` เปลี่ยน,
   ทิ้ง event `repo:changed` ที่ค้างตอนปิด repo / ปิด watcher, `opencode.json` ที่มี model เสียบางตัวไม่ลบ token ทิ้ง
2. **ลิงก์ `target="_blank"`:** เปิดหน้าต่างใหม่ในแอป (title ตามหน้าเว็บ) เหมือน Electron — ปิด `open_js_links_on_click` ของ opener
   plugin และสร้างหน้าต่างเองใน `on_new_window` (ต้องใช้ `additional_browser_args` ชุดเดียวกับหน้าต่างหลัก ไม่งั้น WebView2 สร้างไม่ได้);
   หน้าต่างนี้ไม่ได้สิทธิ์ IPC (Electron ส่ง preload ไปให้หน้าต่างลูกด้วย — ไม่ได้ลอกมา)
3. **ปุ่มลัดของ WebView2:** `browserAcceleratorKeys: false` — F5 / F12 / Alt+Left ไม่ทำงานเหมือน Electron; Ctrl+C/V/A ยังใช้ได้
4. **เอาแถบเมนูออก (ทั้ง Electron และ Tauri) บน Windows/Linux** — ไม่มีใครใช้; macOS ยังมีเมนู (ไม่มี Reload / DevTools) จึงตัด feature
   `devtools` ของ Tauri ออกด้วย
   - เจอระหว่างทาง: wry ไม่ส่งต่อ accelerator ของ WebView2 ให้เมนู — คีย์ลัดของเมนูไม่ทำงานเลยตอน focus อยู่ในหน้าเว็บ (Ctrl+R / Ctrl+Shift+I ที่เคย
     ใช้ได้มาจาก WebView2 เอง), `is_focused()` ของ tao เป็น false เมื่อ focus อยู่ใน WebView2, `PredefinedMenuItem::fullscreen` ไม่รองรับ
     Windows, และ WebView2 ไม่มี API ปิด DevTools
5. **ปิด terminal:** process ที่ผูกกับ console ของ terminal ตายตามทั้งตอนปิด tab / ปิดแอป; process ที่แยก console เอง (`Start-Process`)
   รอดทั้งสอง shell (node-pty kill เฉพาะ console process list)

**ค้างทดสอบบน macOS:** รายการอยู่ที่ [`tauri-mac-test.md`](./tauri-mac-test.md)

### merge `main` 1.9.15

port ของใหม่ฝั่ง main process: `app:revealInFolder` (เมนูไฟล์ → Show in Explorer / Reveal in Finder, ใช้ `reveal_item_in_dir` ของ opener
plugin; ไฟล์ที่ไม่มีแล้วเปิดโฟลเดอร์แทน) และหา pwsh ที่ตำแหน่งติดตั้งมาตรฐานเมื่อ PATH เก่า (spawn ด้วย path เต็ม) — ที่เหลือเป็นของ renderer

ขนาดหน้าต่าง: Electron ใช้ width/height/min เป็นกรอบนอก ส่วน Tauri ใช้เป็นขนาดด้านใน หน้าต่างหลักจึงวัดกรอบหลังสร้างแล้วตั้งขนาดใหม่
(1400×900, ขั้นต่ำ 1000×600) เหมือนหน้าต่างลิงก์ (800×600) หน้าต่างลิงก์ที่หน้าเว็บไม่มี `<title>` ใช้ชื่อแอปแทน URL ที่ WebView2 รายงาน
