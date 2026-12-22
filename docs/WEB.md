# Cuba in the browser

The same Cuba, not a separate app: one source, two builds.

**Goal:** the whole of Cuba runs inside the browser, on a computer and on a phone, without freezing or
feeling slow. Free, no account, designs stay on the device.

**Not included:** the MCP connection for AI agents. Very large assemblies are still better on a PC.

**Ways considered:** the real engine in the browser (chosen: every fix reaches both, works offline, no
server); a phone viewer without sketching (smaller, but not really Cuba); the engine on a server
(needs accounts, money and people's designs, so no).

## Steps
1. **Browser on a computer:** the full window, with open, save and export.
2. **Speed:** engine in the background on several cores, saved designs shown at once, small rebuilds.
3. **Phone layout** (done): one finger orbits, two zoom and pan, large buttons, panels that slide up. It is in `studio/src/gui/phone.rs`, and is used when the page is under 640 wide or 480 high.
4. **Offline:** opens without internet after the first visit, and installs on the home screen.

## How it works
- `studio/src/plat.rs`: files, threads and the clock. On a PC, the standard library. In a browser,
  files live in memory and threads are web workers sharing the program's memory.
- `studio/src/web.rs` and `web/app.js`: start-up, choosing files, downloads, and what the browser keeps
  (IndexedDB: saved designs, autosave, recent files, finished steps).
- The page's own thread may never wait. Commands that read the model wait until it is built; the
  interference check runs on a worker.
- Memory shared between workers needs the two headers in `web/_headers` wherever it is hosted.
- `bash web-build.sh` builds into `web/dist` (`PROFILE=release` to ship); `node web/serve.js` serves it here.
