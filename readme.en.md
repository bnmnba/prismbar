English · [中文](./readme.md)

# Prismbar · 彩虹柱

## In one sentence

A pomodoro timer (with eye-rest reminders), a timer that counts up or down in seconds through years, screenshots, a color picker, an arbitrary-precision calculator, and a to-do list — all of it in one portable Windows app under 10 MB. Double-click to run, optionally start with Windows.

## What it is and what it's built on

Open the app and a **very narrow colored strip** appears along one screen edge. The filled length is the time already elapsed (one bar for the pomodoro timer; timers can fill anywhere from 0 to 1), and the color is the current phase. Nothing extra to look at, nothing extra taking up space. Left-click opens the panel; right-click pauses or resumes the pomodoro timer.

Local-first: no sign-in, no network, no telemetry. Your data stays on your own disk.

Stack: Vue 3, TypeScript, Tauri 2, Rust.
The code should build for Linux and other operating systems too; only the Windows build is prebuilt so far.

## Screenshots

The bar hugging the bottom-right corner of the screen (the edge is draggable — top, bottom, left, right; the screenshot shows Windows 10, bottom-right):

Bar running ![彩虹柱](./screenshot/彩虹柱-柱体.png)  
Bar paused ![彩虹柱](./screenshot/彩虹柱-柱体暂停.png)

The panel that opens when you click the bar:
![彩虹柱](./screenshot/prismbar.png)

The full-screen eye-rest mask the pomodoro timer puts up:
![番茄钟 遮屏护眼提醒](./screenshot/prismbar-mask.png)

## 1. What it does today

V0.1 is in development; everything below is already in the code (progress and open verification items live in `TODO.md`):

| Module | What it does |
|---|---|
| **Pomodoro** | Focus / short break / long break rotate automatically; the bar fills in 1% steps. Right-click the bar to start / pause / resume. Durations, round counts and auto-start are all configurable. |
| **Eye rest** | When every Nth pomodoro ends and a break begins, each monitor gets a full-screen mask asking you to look into the distance for 20 seconds. It can be turned off, ended early, or locked for a while first — **it never locks the screen and never forces a break**. |
| **To-do** | A page in the panel: promote to top, complete into an archive, click the text to edit in place, restore from history. |
| **Timers** | One entry = a start point plus a period (1 second to ten years; leave the period blank to count up only). Entries with a period can **go on the bar** — an extra blue bar follows them and turns red once the deadline passes. |
| **Calculator** | A BigInt rational engine: `0.1+0.2` really is `0.3`, and `1/3` comes back as a 20-digit approximation. After `=`, pressing a digit starts a new expression instead of silently computing the wrong thing. |
| **Color picker** | A full-screen eyedropper: click anywhere, the color goes straight to the clipboard. Comes with 26 well-known named colors. |
| **Screenshots and pins** | Select any region in the toolbox (across two monitors too); `Ctrl+Alt+S` (changeable, cancellable) starts a region selection without opening the panel. The result becomes a pin sitting where you took it — draggable, annotatable, one click to copy or save. |
| **Pin annotation** | Draw directly on a pin: pen, rectangle, ellipse, arrow, three colors, `Ctrl+Z` / `Ctrl+Y` to undo and redo. Exported images keep the annotations. |

A few things at the foundation:

- **The bar sticks to one of four edges.** Dragging snaps it into place and the position is remembered. It stays on top but **never takes focus** — clicking it, switching windows, typing are all unaffected.
- **Portable.** Config lives next to the exe (`prismbar.json`); copy the exe plus that one file to another machine and you have the whole setup. Optional start with Windows; launching a second copy only shows a notice instead of opening a second app.
- **Quiet.** Not a single animation anywhere in the program; every tick lands on the whole second. The bar is a native window drawn with GDI, created in milliseconds, with no WebView involved.
- **Small.** Main executable about 4 MB, installers 1–2 MB (v0.1.0 build).
- **Bilingual UI.** Chinese and English; the first launch follows the system language, and you can switch any time under **More → App settings**.

## 2. Is it for you

Yes, if —

- you are on Windows 10 / 11 and don't mind a thin colored strip living at the screen edge;
- you want a pomodoro timer, timers and eye-rest reminders, but you hate popup bombardment and forced breaks (here **every reminder can be turned off or postponed**);
- you care that your data is yours: no sign-in, no network, no telemetry, settings and data are local files;
- you also want the small extras — color picking, screenshots, annotated pins — without installing separate tools.

Not yet, if —

- you use macOS or Linux (V0.1 is Windows only);
- you need a phone app or multi-device sync (that is a V2.0 question, see the roadmap);
- you want a plugin ecosystem or third-party extensions — **explicitly out of scope**, every module is built in;
- you often play borderless full-screen games or watch full-screen video — the bar will sit on top of the picture. That is the price of "always visible"; moving it to a less obtrusive edge, or turning the fallback bar off in settings, helps.

## 3. Download and run

**No installer has been published yet.** The first version number is set to `v0.1.0-beta.1` (release conditions are in `docs/ADR-008` §2). To try it now, build from source:

```bash
pnpm install
pnpm tauri build --no-bundle
# output: src-tauri/target/release/prismbar.exe — a single file, double-click to run
```

Requirements: Node 24 + pnpm 10, Rust 1.100 stable-msvc, VS2022 with the Windows SDK, WebView2 Runtime (bundled with Windows 11).

For day-to-day work use `pnpm tauri dev`; the full command list is in the "Development" section at the end.

Once the Releases page is ready it will offer: an NSIS installer, an MSI, and a portable exe.

## 4. Roadmap

Scope was frozen on 2026-11-28: **V0.1 is the complete scope of this product** — local time management plus a small toolbox, and what exists today is all there will be. `v0.1.0-beta.1` ships once on-device verification is clear.

Everything from the old V0.2 and later (task center, calendar and anniversaries, notes and a knowledge base, global search, a statistics center, backup and data safety, multi-device sync) has been cut, together with SQLite persistence, statistics and the tray. "Why it was cut, and what would bring it back" is recorded per item in `docs/暂不实现.md`.

## 5. Five underlying principles

1. **One entry point.** The bar is the only high-frequency entry; anything complex goes in the panel.
2. **Never interrupt.** No screen locking, no forced breaks by default; every reminder can be turned off or postponed.
3. **Local only.** No sign-in, no network, no telemetry — the concept of "the cloud" does not exist here.
4. **A single-file archive.** `prismbar.json` is the only source of truth; exe plus that one file is the whole dataset.
5. **Quiet.** No animation anywhere, ticks land on whole seconds, windows never steal focus.

## 6. Document index

The filename describes the content. **Find things by filename, not by memory.** All documents are written in Chinese.

| File | Content |
|---|---|
| `AGENTS.md` | Working principles, prohibitions, engineering rules, document index |
| `TODO.md` | Current progress and open items |
| `docs/GLOSSARY-术语表.md` | The single agreed wording for every term |
| `docs/ADR-*.md` | All design detail; the filename describes the content |

## 7. Design background

### 7.1 Related products

| Product | What was borrowed |
|---|---|
| Minmento / Fokus | The shape of a floating timer and a fast workflow |
| TickTick | How time and tasks fit together |
| Obsidian | Local Markdown data and the idea of backlinks |
| DeepHUD / Pausetta / Pomotroid / LockIn | See section 14 of the technical baseline (license red lines included) |

### 7.2 Decision records

**2026-11-21 · Shape: floating ring → edge bar**

| | Ring | Edge bar |
|---|---|---|
| Shape | ~160×160 transparent window | 18×350 by default, on one of four edges |
| Why transparent | To hollow out the ring; the center must click through to the desktop | Only for 4px rounded corners and side padding |
| Click-through | **Per-pixel hit testing required** | **Not needed**; padding is the hot area |
| Screen area | ~25.6k px², 85% of it non-visible | ~6.3k px², 33% of it hot |
| Progress | SVG ring stroke | One `div` with `transform: scaleY` |
| Position | Absolute coordinates plus scale | `edge + offsetRatio + monitorId` |

The cost: giving up "show the current time in the ring", which moves to the tray; the bar can only show remaining minutes, exact `mm:ss` lives in the panel and the tooltip.

Conclusion: the stack stays Tauri 2 + Vue 3 + Rust, but "transparent window" drops from a mandatory path to a fallback option.

**2026-11-22 · Bar height semantics: remaining → elapsed**

Bar height changed from "how much is left" to "how much has passed" (`fill = elapsed / total`). Growing reads as direction more easily than shrinking, and it no longer looks like a low battery. The host only knows a 0..1 completed ratio; how that number is computed belongs to the timer module (ADR-003 §2.3, ADR-004 §7).

**2026-11-22 · Shape narrows again: bar → very thin strip, several side by side**

The "18×350 bar" in the table above was the shape earlier that same day; what shipped is a **3 vpx × 90 vpx strip**, with each module owning one strip and up to four strips side by side. The reason was screen area: a thin strip takes about 270 px² by default, 1% of the ring. It also removed the three-zone end caps, edge click-through and cursor polling — "not in the way" became a matter of the user picking which edge the bar sits on. ADR-003 is authoritative for the current shape; the implementation vehicle later became a native window (ADR-018).

### 7.3 Stack comparison

| Dimension | Tauri (WebView2) | JavaFX | Flutter | C# WPF | C++ Win32 | C++ Qt |
|---|---|---|---|---|---|---|
| Cold start | Medium (0.4–1.2s) | Slow (1.5–3s) | Medium (~1s) | Fast (0.3–0.8s) | Very fast (<0.1s) | Fast |
| Idle memory (order) | Medium 100–180MB | High 100–150MB+JRE | High 90–140MB | Low to medium 50–90MB | Very low 5–15MB | Low to medium 40–80MB |
| Bar progress animation | Good (transform) | Good | Very good | Good | Good (self-drawn) | Very good |
| Per-pixel transparency | Needs verification, **no longer required** | Supported | Needs a plugin | Supported | Full control | Supported |
| Click-through | **No longer needed** | — | — | — | — | — |
| Edge-anchored topmost window | Supported | Supported (mind HiDPI) | Needs a plugin | Supported | Full control | Supported |
| Clicks that don't take focus | Needs `WS_EX_NOACTIVATE` | Needs a focus policy | Needs native code | Native | Native | Supported |
| Tray / global hotkey | Supported / supported | Supported / needs extension | Plugin / plugin | Supported / Win32 | Roll your own / native | Supported / supported |
| Long-term scope (forms, lists, rich text, charts) | Very good | Medium | Medium | Good | Poor | Good |
| Productivity / cross-platform | High / good | Medium / good | High / good | High / poor | Low / poor | Medium / good |
| **Weighted score** (max 500) | **410** | 215 | 335 | 390 | 280 | 380 |

**Conclusion: Tauri 2 + Vue 3 + Rust.**

- 410 versus WPF's 390 is a 4% gap — a close call. The deciding factor was long-term fit: after V0.4 everything is forms, lists, a Markdown editor, search and charts, which is home turf for the web.
- What would flip it: raising the weight of "idle memory" above 35–40% (which amounts to admitting this is only ever a timer strip), or needing to run 24/7 on a 4GB machine.
- The escape hatch: `core/` and `services/` do not depend on the Tauri API, so swapping the rendering layer only means replacing `infrastructure/` and `commands/`. The bar already took that road — it is a plain Win32 + GDI native window that depends on no rendering layer at all.
- Ruled out on purpose: JavaFX (slow start, high memory, must ship a JRE, shrinking ecosystem), Flutter (desktop transparency and topmost still need plugins or native code, and text-heavy UI is weaker than the web), C++ (only fits the assumption of "always exactly one bar").

## 8. Development

### 8.1 Everyday commands

```bash
pnpm tauri dev              # run the app: starts Vite, compiles Rust, opens the bar window
pnpm check                  # frontend type check (vue-tsc --noEmit)
pnpm build                  # type check + frontend output (dist/)

cd src-tauri
cargo test                  # unit tests for the core state machines and geometry
cargo check --all-targets   # compile check (warnings are treated as failures)
```

`pnpm run dev` only starts the frontend dev server (`http://localhost:1420`); opened in a browser there is no desktop shell and every `invoke` fails. **Use `pnpm tauri dev` for real work.**

### 8.2 Building

```bash
pnpm tauri build                    # full release: release exe + msi + nsis installers
pnpm tauri build --no-bundle        # exe only, no installers
```

> Note: an exe from a bare `cargo build --release` **does not embed the frontend** (the `custom-protocol` feature is missing) and will try to load `http://localhost:1420` at runtime — a white window if Vite isn't running. **Only `pnpm tauri build` (with or without `--no-bundle`) produces something shippable.**

| Artifact | Path (relative to `src-tauri/target/release/`) | Measured on v0.1.0 |
|---|---|---|
| Executable | `prismbar.exe` | 4.3 MB |
| NSIS installer | `bundle/nsis/Prismbar_0.1.0_x64-setup.exe` | 1.4 MB |
| MSI installer | `bundle/msi/Prismbar_0.1.0_x64_en-US.msi` | 2.0 MB |

- `prismbar.exe` runs on its own: the frontend is embedded, no Vite and no node needed. Installers only add a Start menu entry, an uninstaller and an install directory.
- `bundle.targets = "all"` in `tauri.conf.json`, so `pnpm tauri build` produces both package types; ask for one with `--bundles nsis` or `--bundles msi`, or skip installers with `--no-bundle` (which also avoids downloading the bundling toolchain).
- The first installer build downloads the NSIS / WiX toolchain; later builds use the cache.
- Timings (`lto = true` + `codegen-units = 1` + `strip`): about 14 min from scratch; about 8 min when only the frontend changed, because Rust still relinks; Rust-only changes go incremental.
