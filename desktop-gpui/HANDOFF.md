# Hoffle GPUI: handoff for whoever continues (human or AI)

Last updated 2026-12-10, at commit 8be9783 on branch `gpui-client`.

Read this file first, then `PARITY.md` (the feature-by-feature checklist) and `README.md` (build details).

---

## 1. The goal

**Make this native Rust/GPUI desktop client a 1:1 copy of the Hoffle web app.** The owner's words: "keep going until everything is 1:1". That means:
- **Pixels:** the same layout, spacing, colours, fonts, radii and icons as the web, at 1180×760, Cozy theme, Turkish locale. It's checked by screenshot comparison.
- **Behaviour:** the same flows, API calls, hub events, keyboard handling and edge cases.
- **Text:** the same strings, in the same 7 languages, using the web's own i18n keys. Where the web shows hard-coded English, native shows the same English. Don't translate more than the web does.

The web app is the source of truth. When unsure, read the web code; never invent UI.

## 2. Where things are

| What | Where |
|---|---|
| Native source (working copy, builds here) | Mac: `/Users/mac/hoffle-gpui` (not a git repo) |
| Git home of this code | `ssh home` → `~/huddle-gpui` (a worktree of `~/huddle`), folder `desktop-gpui/`, branch `gpui-client` |
| Web app source (truth, read-only) | `ssh home` → `~/huddle`, branch `main`: `app/` (React), `app/globals.css`, `lib/i18n*`. Read with `git show main:<path>`. The working tree there is often dirty with other sessions' work, so don't trust it and never edit it. |
| Installed app the owner uses | `/Applications/Hoffle GPUI.app` |
| Feature checklist | `PARITY.md` (✅ done · 🟡 native but not 1:1 · ⬜ not started) |

Code map, all in `src/`:
- `main.rs`: the window and `Root`.
- `login.rs`: the sign-in gate, which is the web's own page in a WKWebView.
- `api.rs`: the HTTP client and cookies.
- `i18n.rs`: `t`, `tv`, `tc`, and the `Upper` trait for Turkish İ.
- `theme.rs`, `input.rs` / `textarea.rs`: text boxes.
- `webview.rs`: the WKWebView overlays for the living room, dice, battlemap, PDF, activities, profile effects, the gate and TTS.
- `voice.rs`: LiveKit through libwebrtc.
- `shell/*.rs`: every screen. `mod.rs` holds the Shell state and `members.rs` the root render, the key handling and most dev hooks.

`resources/`:
- `i18n/*.json`: exported from the web.
- `icons/`: Lucide SVGs.
- `web/`: bundled web pages.
- `data/`.

## 3. Hard rules (the owner set these; don't break them)

**Git**
- Commit messages are short and plain. Never mention Claude/AI, and add no `Co-Authored-By` lines.
- Commit and push when a piece is done. Pushing does NOT deploy anything. Never deploy the web without asking.
- Never commit `reference/` or anything with real people's names or messages.

**Building and installing**
- Build on the Mac.
- After every committed version that builds, install it with `tools/install-app.sh`. It swaps the app in `/Applications` without killing a running copy, and the owner reopens it to get the new version. Then tell the owner what's new to try.
- Never `pkill "Hoffle GPUI"` (the owner's running app). Tests run the `hoffle-lite` binary from `target/`.

**Testing**
- Tests use ONLY the local test copy and fake users.
  - Always pass `HOFFLE_SESSION=<QA token>`. The Mac's saved session is the owner's real account.
  - Never write the app's shared config (`~/Library/Application Support/Hoffle Lite/`). Use `HOFFLE_THEME`, `HOFFLE_LOCALE` and the dev env overrides instead.
- Never touch hoffle.online. Never send friend requests or post messages to real people.
- Voice tests: empty rooms only, `HOFFLE_DEV_MUTED=1`, quit cleanly.
- Never put production LiveKit keys in the test copy.

**Secrets and privacy**
- Never print session tokens or secrets in output or docs.
- Screenshots: capture only the app window (`tools/shot.sh` does that). Delete any capture that shows the owner's private screen.

**Remote commands**
- Use `ssh -o ClearAllForwardings=yes home` for commands. The ssh config has many port forwards that clash otherwise.
- Stop servers by PID. Never use `pkill -f <path>` over ssh.

## 4. Test setup (how to get a working loop)

Everything runs on the home server and is reached from the Mac through ssh tunnels (cloudflared ProxyCommand). The Mac can't reach home's LAN ports directly.

**Test copy of the web app + API**
- This is wrangler dev with its own empty database: fake users, a test server "hangout", a DM, messages, a When2Meet poll, 3 self-pick roles, one bot widget.
  - State lives on home in `~/.cache/hoffle-gpui-qa/state` and vars in `~/.cache/hoffle-gpui-qa/dev-safe.vars`: PUBLIC_URL plus dev-only LiveKit keys.
  - The built web is in `~/.cache/huddle-build`.
- Start it on home with:
  ```
  cd ~/.cache/huddle-build && setsid nohup ~/huddle/node_modules/.bin/node ~/huddle/node_modules/wrangler/bin/wrangler.js dev \
    --config dist/server/wrangler.json --persist-to ~/.cache/hoffle-gpui-qa/state \
    --env-file ~/.cache/hoffle-gpui-qa/dev-safe.vars --port 8756 --ip 127.0.0.1 \
    > ~/.cache/hoffle-gpui-qa/server.log 2>&1 < /dev/null & disown
  ```
  The ssh call that starts it may hang. Run it in the background and don't wait on it.
- To restart: find the PID on 127.0.0.1:8756 (`ss -ltnp`), kill its **node parent first**, then the workerd. Killing workerd alone leaves the port bound.

**Users (all fake)**
- `qa-user-1` "QA Tester" (owner of hangout) and `qa-user-2` "QA Friend" (plain member).
- `authnative1` and `authnative2` were made by a sign-up test.
- Make a session token with `tools/qa-session.sh qa-user-1 > <private file>`. It inserts a session row directly, so no password is needed. Keep the file out of the repo.

**Test voice**
- A throwaway LiveKit container `qa-livekit` runs on home: `--network host`, config `~/.cache/hoffle-gpui-qa/lk/livekit.yaml`, port 17880, RTC TCP 17881, dev-only keys.
- The production container `hoffle-livekit` (7880-7882) must never be touched.
- libwebrtc ignores loopback ICE candidates, so `node_ip` is set to the Mac's LAN IP (`ipconfig getifaddr en0`) and a special tunnel carries 17881. If the Mac's IP changes, update `node_ip`, then run `docker restart qa-livekit`.

**Tunnels (run on the Mac)**
- Take the host, user, key and ProxyCommand from `ssh -G home`. The ssh alias `home` lives in the Mac's `~/.ssh/config`; it isn't written here because this repo is public.
- Then run, with `<proxy>`, `<key>` and `<user@host>` from that output:
```
P="-F /dev/null -o ExitOnForwardFailure=yes -o ProxyCommand='<proxy>' -i <key>"
eval ssh -f -N $P -L 18756:127.0.0.1:8756 -L 17880:127.0.0.1:17880 -L 17881:127.0.0.1:17881 <user@host>
eval ssh -f -N $P -L <mac-lan-ip>:17881:<home-lan-ip>:17881 <user@host>
```
(`-F /dev/null` skips the ssh config's forwards; `ClearAllForwardings=yes` would drop the `-L`s too.) Check with `curl http://127.0.0.1:18756/api/auth/session`, which should give 200.

**Cleanup when the whole effort ends**
- Stop wrangler by PID.
- `docker rm -f qa-livekit`.
- Kill the two tunnels by PID.
- Remove `~/.cache/hoffle-gpui-qa` on home.

## 5. The working loop

1. **Build:** `cd /Users/mac/hoffle-gpui && cargo build --release 2>&1 | grep -E '^error' -A12`
2. **Native screenshot:** `tools/shot.sh` renders a frame from the app itself, so no screen recording is needed.
   ```
   HOFFLE_URL=http://127.0.0.1:18756 HOFFLE_SESSION=$(cat <token file>) HOFFLE_DEV_MUTED=1 HOFFLE_THEME=cozy HOFFLE_LOCALE=tr \
   [HOFFLE_DEV_<HOOK>=…] lockf -k /tmp/shot.lock tools/shot.sh out-nat.png 9 target/release/hoffle-lite
   ```
   `shot.sh` kills any running `hoffle-lite`. When several agents work at once, always wrap it in `lockf`.
3. **Web screenshot:** Playwright with Chrome, from `~/.cache/hoffle-guide/node_modules/playwright-core`, at 1180×760 @2x, tr-TR, QA cookie.
   ```
   QA_TOKEN_FILE=<token file> [PRE='<js>'] [UI=simple] node tools/webref/shot.cjs out-web.png /hangout '<playwright js; return x>'
   python3 -c "from PIL import Image; Image.open('out-web.png').convert('RGB').resize((1180,760)).save('out-web-1x.png')"
   ```
   It clicks away the test copy's "add email" prompt. Pass `"$(cat tools/webref/spec.js)"` as the js to dump every painted element's box, colours, font, radius and borders as JSON, so you get exact numbers instead of guessing.
4. **Compare:** `python3 tools/compare.py out-web-1x.png out-nat.png cmp.png [x,y,w,h]`, then look at `cmp.png`.
5. Fix, rebuild, re-shoot until it matches. Then update `PARITY.md`, commit, push and install (section 3).

**Dev hooks**
- `grep -rhoE 'HOFFLE_DEV_[A-Z_]+' src | sort -u` lists about 130 of them. They open any screen or state at start-up, for example:
  - `HOFFLE_DEV_SETTINGS=<page>`, `HOFFLE_DEV_SERVER_SETTINGS=<tab>`, `HOFFLE_DEV_SS_ROLE=<n>`;
  - `HOFFLE_DEV_JOIN="AFK Sofa"`, `HOFFLE_DEV_STAGE=afk-sofa`;
  - `HOFFLE_DEV_PLAYER=<tab>` with `HOFFLE_DEV_PLAYER_ANY=1` and `HOFFLE_DEV_PLAYER_ALBUMS=1`;
  - `HOFFLE_DEV_WIDGETS=customize[:id]`, `HOFFLE_DEV_EMOJI=1`, `HOFFLE_DEV_ACH`, `HOFFLE_DEV_CTX`, `HOFFLE_DEV_HELP`, `HOFFLE_DEV_DIRECTORY`.
- `HOFFLE_SESSION=signedout` shows the sign-in gate.
- `HOFFLE_DEBUG=1` writes more to the `.log` next to the screenshot.
- Add new hooks next to the existing ones in `shell/members.rs`.

**Translations**
- Re-export the catalogs when the web adds keys. Run this on home, from a CLEAN copy of main (the main tree is dirty):
  ```
  git -C ~/huddle worktree add --detach /tmp/i18n-wt main && cd /tmp/i18n-wt && ln -s ~/huddle/node_modules .
  ~/huddle/node_modules/.bin/node <this repo>/tools/export-i18n.mjs /tmp/i18n-out
  git -C ~/huddle worktree remove --force /tmp/i18n-wt
  ```
  Then copy `/tmp/i18n-out/*.json` into `resources/i18n/`. Check that no keys disappeared.

## 6. GPUI gotchas (each cost hours once)

**Rendering**
- Opacity in GPUI is per shape, not group opacity like CSS. Fade a whole button by mixing colours: `crate::theme::mix(fg, a, bg)`.
- Widths must include the 1px border, or grids get the wrong column count.
- There's no `self_start` / `self_end`: wrap the element in a flex div.

**Rust and closures**
- Closures that capture `cx` won't compile; take `cx` as a parameter.
- In sidebar code, `t` is often shadowed by a local such as `let t = &s.tts`. Write `crate::i18n::t(...)` there.

**Web views and input**
- **WKWebView overlays and the keyboard:** a web view that becomes first responder steals every key from GPUI text boxes, even though the GPUI caret still shows. Region web views now accept first responder only on a mouse press inside their region (`webview.rs`, fixed for the voice-call typing bug in 3f79096). New overlays must keep that rule.
- Synthetic keys don't reach a test `hoffle-lite` at all: `osascript keystroke` and `CGEvent postToPid` both fail. Typing can't be tested automatically, so ask the owner to try it.

**Translation strings**
- Uppercase from CSS (`text-transform`) has to be done in code with `.upper()`, which handles Turkish İ.
- Don't translate values that are compared with, or sent to, the server: command names, bot names, `/roll` suffixes.

## 7. Where we are (2026-12-10)

**Done and matching (see PARITY.md for detail)**
- Screens:
  - the main shell (the 17 Nov redesign), channels, DMs, Simple mode;
  - the composer and pickers, cards, threads, side panels;
  - Help, the tabletop dock, 2nd Screen, the party stash, When2Meet polls;
  - the account switcher, Eco Mode, the server directory;
  - all user Settings pages, all Server Settings tabs, including the role editor, the role-picker *editor* and the templates;
  - the voice stage, connected panel, soundboard and control bar.
- Music player: albums in search and drag/keyboard reorder of Up next.
- The sign-in, sign-up and 2FA gate (the web's own page). Passkeys hand off to the browser.
- Widgets, partly: bot widgets, the Music widget, all 5 areas mounted, and the Customize tray opened from Settings → Appearance → Layout.
- Translations: about 800 strings moved to the web's keys this round. The rest are hard-coded English on the web too.

**Known small visual gaps**
- No backdrop blur behind dialogs.
- Offline emoji avatars are not greyed.
- Quiet-hours fields are text boxes where the web uses a time picker.
- Some wraps are one word off where font widths differ: the Safety tab, and "18+" in Access.

## 8. What to do next (priority order)

1. **Role picker, member side.** Port `app/components/role-picker.tsx` (`RolePickerDialog`, `RolePickList`, `.role-pick*` CSS).
   - The API: GET/POST `/api/servers/{id}/role-picker` with `{roleIds}`, saved on every tap. Keys are `rolePicker.*`.
   - Add a server menu entry after "Mark as Read", with the Tags icon and the key `sidebar.menu.pickRoles`, shown only when roles are offered.
   - Test as QA Friend: hangout offers 3 roles.
2. **Welcome gate:** `WelcomeGate` on the web, shown to newcomers. It isn't ported.
3. **Community Bot card** in Integrations (`integrations.rs`). Its "Open Dashboard" opens `{base}/dashboard/{server id}` in the browser.
4. **D&D session recording bar:** `recording-director.tsx`, shown when `features.recordSessions` is on. It has a banner, consent, setup, director and summary. A big port.
5. **Widgets:**
   - the 8 other music widgets (controls, queue, history, cover, lyrics, search, playlists, rooms) and the 13 D&D widgets;
   - the Customize tray's Layout ("Düzen") and Buttons ("Düğmeler") tabs;
   - Esc to close the tray or drop a picked widget;
   - drag and drop.
   The D&D widgets need hub hooks for `lounge-shared` and dice rolls in `mod.rs`.
6. **Compare on screen:** the DM call view and incoming card, the live captions overlay, and the stage's "…" menu. A web shot of the calling state exists, but no comparison was made yet.
7. **Retro skins** (MSN, Winamp, TeamSpeak: `msn-chrome.tsx`, `retro-chrome.tsx`) and anything ⬜ in PARITY.md:
   - profile effects / voice rings / join flourishes;
   - Hoffy idle animation;
   - name/decoration animations.
8. Camera and screen share sending in DM calls.
9. Keep `PARITY.md` honest: flip rows to ✅ only after a screenshot comparison.

## 9. Working with several agents (how this round was run)

The owner prefers long grind work split across cheaper sub-agents (Sonnet for porting, Haiku for read-only inventories), with one lead that plans, reviews, commits and installs.
- Give every agent a shared brief: this file covers it.
- Give each agent a **disjoint set of files**. Shared files (`mod.rs`, `members.rs`) get only tiny additions.
- Every agent must keep the crate compiling after each edit. If the build breaks in someone else's file, wait and retry; don't touch it.
- Screenshots go through `lockf`.
- Agents never commit; the lead does, one piece at a time.
- Before committing, check that the committed files don't depend on another agent's uncommitted edits.

## 10. Left for next week (wrap-up 2026-12-13)

Main was merged into gpui-client on 2026-12-13. The web-vs-native delta from that day is in the lead's scratchpad (main-delta.md); the items below are what is still open. Many were written but never seen on screen: look at them first.

- **Owner to test:** the mic test ("Kontrol edelim") in the owner's own app, and the deep voice with AirPods (rate watcher in voice.rs). If the app crashes, read ~/Library/Logs/Hoffle GPUI/crash.log. The mouse-up objc paths in webview.rs, desktop.rs, capture.rs and fx.rs still need `objc_exception::r#try`.
- **3D dice:** layout CSS is now inlined in dice.html, and the roll waits until the overlay is placed, so dice are the web's size. Not checked: the result overlay (values, TOTAL) and dice stacking at the edge. `HOFFLE_DEV_ROLL="/roll 2d20" HOFFLE_DEV_DICE_SHOT=<png> HOFFLE_DEV_DICE_SHOT_MS=<ms>` gives the overlay's own picture.
- **Voice (set2):** written but not run: autotune, character voice (measure + design), whisper (key, ear, banner), the mic-test recording tap. No UI yet: record-a-sample panel, character race picker, delay slider (static mock), relay check. Use `HOFFLE_DEV_MIC_TONE=1` for audible tests.
- **Themes:** second round not seen on screen: Creepster, Minecraft textures, cyberpunk cut corner, dark-academia fonts, gradient panels. Not swept yet: amber, midnight, light, linen, linen-dark, legacy, msn, winamp, teamspeak. Missing: star-wars lightsaber, letter-spacing, glows.
- **Retro skins:** not seen on screen: Ruffle winks (loaded from /hangout/ruffle and /hangout/winks), handwriting pad, Winamp members/composer, MSN left column. Remove the `HOFFLE_DEV_MSN_WINK` eprintln debug in msn_extras.rs. Not started: voice rings, join flourishes, profile-card tilt/glare/holo.
- **Avatar rings:** cosmetics.rs rewrite (neon, rainbow, cyber, gold, sakura, diamond). The gold ring looked fine in a shot; check the others, and revert to the early return if they look wrong.
- **Bundles:** the PDF viewer paints blank pages in the app but not in Chrome; pdf.js warnings are now forwarded to the log (HOFFLE_DEBUG=1). Activity tiles look disabled (grey) in the app but not in Chrome.
- **Music / watch (P5):** lyrics timing nudge and borrow, blurred cover, hover preview on the film row, the connection modal stream tab. Watch hide, theater, fullscreen and queue are written but not run.
- **Song suggestions:** the QA copy has no /api/music/suggest; test with `HOFFLE_DEV_SONGS="a|b|c"`. The /ic toggle is not tested in a real call with a character.
- **Message column:** 15px narrower than the web; this is the scrollbar lane (GUTTER in chat.rs). Check whether the web lane is really 5px.
- **Build hygiene:** never delete target/; a wipe costs a 250 MB webrtc download. The auto-install loop is stopped; restart it with `tools/auto-install.sh 10 &` if wanted.
