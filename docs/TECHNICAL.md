# TabScreen

**v1.0.0** · [github.com/EymenAkcan/TabScreen](https://github.com/EymenAkcan/TabScreen) · MIT

## English

TabScreen is a small, fast tool that turns an old Android tablet (like the
Alcatel 1T 10 / 8082: 1280x800, 1 GB RAM) into a second screen over Wi-Fi.

> **Security note (1.0.0):** anyone on the same network can connect; there is
> no password/PIN yet. Do not use it on untrusted networks; keep the Windows
> firewall on and run it only on your own network.
>
> **Signing:** the Windows exe is unsigned (SmartScreen may warn "Unknown
> publisher"); the Android APK is signed with a debug key (fine for normal
> installation, not for the Play Store).

A single Rust binary runs on the PC: it captures the screen, encodes H.264 and
serves it from its own minimal HTTP/WebSocket server. The tablet no longer needs
a browser: install **TabScreen.apk**, the app finds the PC on the network,
connects and opens the fullscreen stream. If the virtual monitor driver (VDD)
is installed on the PC, the tablet becomes a **second desktop**; otherwise it
mirrors the primary screen.

The tablet panel is 1280x800. The default stream is **1280x800 @ 30 fps**:
because the MT6580 hardware decoder tops out at 720 rows per slice, the PC
splits the picture into two **1280x400** slices and the tablet joins them with
two hardware decoders. The picture is 1:1 on the panel (no scaling).

Even though both codecs share one VPU it is stable at 30 fps: in a 60 s test
`net=59-60/s dec=59-60/s drop=0 push=2-7ms`, no `ISR_TIMEOUT`. The watchdog
tracks each slice separately; a dropped frame asks for an IDR at once, and if
needed only that slice's decoder is rebuilt (2.5 s tolerance at startup, codec
setup does not trip the watchdog).

```
Windows (Rust)                              Tablet (TabScreen.apk)
+---------------------+   H.264 / WS, /raw  +---------------------+
| DXGI duplication    | ------------------> | MediaCodec x2 (sync)|
| rayon box + I420    |                     | GL composite        |
| OpenH264 x2 slices  | <------------------ | touch -> input      |
| cursor composition  |   JSON input        | settings screen     |
+---------------------+   UDP 8100 discovery+---------------------+
```

### Why it is light

- One exe, no external services, only standard Win32 + OpenH264.
- No WebView on the tablet: the app reads the `/raw` TCP stream and decodes it
  with `MediaCodec`, joining both slices in a single GL frame (MT6580 hardware
  decoder). At 800 rows the stream is two slices drawn on one `GLSurfaceView`.
- "Newest frame wins": a single-slot mailbox on the capture side, a 1-frame
  queue on the client. Latency never builds up.
- TCP_NODELAY, an IDR every 4 seconds, instant keyframe on client request,
  a 900 ms stall watchdog.
- DXGI produces no frames on an idle desktop; the encoder repeats the last
  frame every 400 ms, so a newly connected tablet sees the desktop in ~1 s
  instead of a black screen.
- Settings can change at runtime (`{"t":"set",...}`): the encoder restarts and
  the client decoder switches to the new resolution.
- Quality: QP is clamped to 18-30 (the default RC let it drift to 40) and a
  light unsharp mask is applied to luma after scaling. Encoding both slices
  takes ~16 ms in total. Baseline profile, because High made the MT6580
  decoder hit ISR timeouts.

### No yellow border

Windows Graphics Capture does not let you turn the capture border off on
Windows 10 19045 ("Toggling the capture border is not supported"). So capture
uses **DXGI Desktop Duplication**, which draws no border. The price is that the
desktop image has no cursor; the cursor is composited ourselves every frame
from the live cursor bitmap (colour / monochrome, hotspot included).

### Requirements

- Windows 10 1903+ (DXGI Desktop Duplication), Rust stable (msvc)
- Tablet: Android 8+ (minSdk 26), armv7. No WebView needed.
- Same Wi-Fi network. Best result: 5 GHz or USB (`adb reverse`).

### Build

`tools\nasm-2.16.03` ships with the repository; on PATH it makes OpenH264's
SIMD path ~3x faster:

```
set PATH=%CD%\tools\nasm-2.16.03;%PATH%
cargo build --release
copy target\release\tabscreen.exe tabscreen.exe
```

Result: **`tabscreen.exe`** in the repository root (one file, no DLLs next to
it; OpenH264 is embedded). `target\release\tabscreen.exe` is the same file.

### Run

Double-click `tabscreen.exe`. A console opens and prints its settings. Nothing
else is needed.

```
capture : monitor #6 1280x800
stream  : 1280x800 @ 30 fps, 16.0 Mbit/s
usb     : adb ready, tablet connects directly when the cable is plugged in

  tablet app  : found automatically (UDP 8100)
  browser     : http://192.168.1.104:8099/
```

The tablet side lists PCs like spacedesk, but on Wi-Fi you start the connection:

- On the same Wi-Fi network: at launch the app finds the PC via UDP 8100 and
  lists its name and IP; **it does not connect by itself**. Tap the entry to
  connect, no IP typing needed. Settings therefore stay reachable at all times.
- With the cable plugged in (USB debugging on): `tabscreen.exe` sets up
  `adb reverse` and puts the app **straight into the stream** on the tablet
  (`127.0.0.1:8099`); no tap needed. **Back** returns to the settings/list
  screen. The forwarding is refreshed every 4 s (so it survives an adb server
  restart) and a replug reconnects.

#### Autostart at login

To have the server start by itself when the PC boots (user login, no admin
rights needed):

```
powershell -ExecutionPolicy Bypass -File tools\install-autostart.ps1
```

It places `TabScreen.lnk` in the `Startup` folder; the target is
`tabscreen.exe --hidden` (no console window). To remove it:

```
powershell -ExecutionPolicy Bypass -File tools\remove-autostart.ps1
```

The virtual screen may still be attached at login; the server removes the
second screen **immediately** when no client is connected and reattaches it
when the tablet connects. No orphan second desktop is left behind.

### Second display (not mirroring)

Without a real monitor for the tablet, Windows can only **mirror**. A second
desktop needs a signed IddCx virtual display driver; the repository installs
one with `tools\vdd-install.ps1` (VDD by MTT, MIT licensed):

```
powershell -ExecutionPolicy Bypass -File tools\vdd-install.ps1   # admin
```

After installation Windows shows a second monitor: `1280x800 @ 60 Hz`. Move it
where you want in Windows display settings ("Extend"); `tabscreen.exe` does not
care about its position and with the default `--monitor 0` picks the screen
named **VDD by MTT**, or mirrors the primary screen if there is none.
The files live in `C:\ProgramData\screen-vdd`; to remove the driver:

```
C:\ProgramData\screen-vdd\devcon.exe remove *MttVDD*
```

#### Full panel (1280x800)

This is the default. Because the MT6580 decoder tops out at 720 rows in **one**
stream (above that it falls back to a software path and no frames come out), the
PC splits the picture vertically:

```
PC : capture 1280x800 -> two 1280x400 I420 -> two H.264 streams (part=0, part=1)
APK: two MediaCodec -> two SurfaceTexture, joined on one GLSurfaceView
```

The picture is 1:1 on the panel (no scaling) and the difference at the slice
boundary is ~1/255 brightness. Both slices are drawn in the same GL frame, so
fast motion (video) can no longer show one half a frame apart.
Both codecs share one VPU, which is why the sliced stream is capped at 30 fps.
A single slice (720p) reaches 40: at 55 the MTK decoder wedges. For a smaller
picture or a single codec use `--height 720` (or pick 720 in the app): one
slice, ~11% softer scaling, less VPU load.

The virtual screen mode can occasionally fall back to a default mode (when the
driver restarts). To restore it:

```
powershell -ExecutionPolicy Bypass -File tools\vdd-mode.ps1
```

The script fixes **only the mode**; it does not touch the screen layout
(position). If it is already 1280x800 @ 60 Hz nothing changes. To force the
position too, pass it explicitly: `-X -1280 -Y 278`.

#### Options

| option | default | description |
| --- | --- | --- |
| `--monitor N` | 0 | 1-based monitor index; 0 = auto (virtual VDD screen if present, else primary) |
| `--list-monitors` | | list monitors and exit |
| `--width N` | 1280 | stream width |
| `--height N` | 800 | 0 = keep the monitor aspect ratio. Above 720 the stream is split into two slices |
| `--fps N` | 30 | target frame rate (at most 30 sliced, 40 for one slice) |
| `--bitrate N` | 16000000 | H.264 bitrate (bit/s) |
| `--port N` | 8099 | HTTP/WebSocket port |
| `--no-cursor` | | do not composite the cursor into the stream |
| `--no-discover` | | disable the UDP 8100 discovery responder |
| `--no-usb` | | do not open the app when the cable is plugged in (`adb reverse` + `am start`) |
| `--keep-display` | | keep the virtual screen attached while the tablet is away. Default: removed immediately without a client and reattached when the tablet connects (the primary screen blinks ~1 s on each topology change) |

The tablet app sends its own settings; resolution / fps / bitrate can change
without restarting the PC side.

### Tablet app (TabScreen.apk)

Build (no Gradle; SDK build-tools + JDK is enough):

```
powershell -ExecutionPolicy Bypass -File android\build.ps1
```

Output: `android\TabScreen.apk`. Install:

```
C:\Android\sdk\platform-tools\adb.exe install -r android\TabScreen.apk
```

You must enable USB debugging on the tablet and trust the computer. You can
also copy the APK to the tablet and install it from a file manager.

The app:

- **Language**: the interface defaults to **English**; the button at the top
  switches to Turkish (the choice is remembered).
- **Found PCs list**: searches for the PC at launch and lists hits by name +
  IP; **it does not connect by itself**. Tap the PC in the list to connect, so
  settings can be adjusted first. The one exception: with the cable plugged in
  the PC opens the app with an `auto` request and goes straight into the stream
  (Back returns to settings). Without/behind a blocked Wi-Fi `127.0.0.1`
  (USB cable + `adb reverse`) also appears in the list as "USB (cable)".
- **Find**: restarts the search and refreshes the list; again it does not
  connect.
- **PC IP**: type it by hand if discovery fails, then **Connect**.
- **Connect**: connects directly to the address in the IP field.
- **Back**: one Back from the stream returns to the settings/list screen; the
  second screen closes and the PC cursor stays normal.
- **Width / Height**: 1280 / 800 by default (full panel 1:1), taken from the
  tablet's own panel on first run. Lower height = single slice + scaling, less
  VPU load. Height 0 = keep the PC aspect ratio.
- **Match this device**: fills width/height with this tablet's panel size and
  the fps it sustains (30 above 720 rows, 40 at or below).
- **Bitrate slider**: 2-30 Mbit/s; 16 is a good start (there is a QP clamp
  anyway). Lower it to 10 if the connection stutters.
- **Touch = forward to PC**: on by default. One finger = real touch (tap +
  drag), press-and-hold = Windows' right-click menu, two fingers = a second
  real contact (pan/pinch as far as the app supports it). Detail: **Touch**
  section.
- **FPS**: 30 by default. A single 720p slice holds 40; at 800p the picture is
  split into two slices and the app and the server clamp it to 30. Forcing more
  makes the halves drift apart and the picture breaks.
- **Port**: must match `--port` on the PC (8099 by default).

Every field is saved in `SharedPreferences` and remembered the next time.

### Browser (new devices only)

If you do not want to install the app, open `http://<PC-IP>:8099/` in Chrome
and tap **Start**. That path needs WebCodecs (Chrome 94+); the Alcatel 8082's
WebView is stuck at 70, so it **does not work on this tablet** - use the APK.
Settings can be passed in the URL:

```
http://192.168.1.104:8099/?w=1280&h=720&fps=30&bitrate=10000000
```

The browser path has a single codec and therefore shows only one slice; use
the APK for the full 1280x800.

### Touch

On by default. The tablet normalises the finger position and sends it; the
server converts it to virtual-screen coordinates and applies it with Windows'
**real touch injection** (`InitializeTouchInjection` + `InjectTouchInput`).
What reaches the PC is a real finger contact, not mouse input:

- One finger: the app's own touch behaviour (down, drag, up). Tapping does not
  move the cursor; apps that support touch receive `WM_POINTER`.
- Press-and-hold: Windows' own right-click menu. While the contact is down,
  `mv` / `dn` / `up` / `click` commands are ignored so the app's long press does
  not right-click the PC cursor.
- Two fingers: a real second contact. Pan/pinch works as far as the app
  supports it (Chrome/Edge, Photos, UWP).
- At most 2 contacts at once: `InitializeTouchInjection(2, ...)`; `pointerId`
  must always be 1..2, anything larger fails the call with
  `ERROR_INVALID_PARAMETER (87)`.

Field rule (the detail that cost hours): only `ptPixelLocation` may be filled.
Setting `touchMask`, `InputState`, `rcContact` or the raw/himetric coordinate
copies makes `InjectTouchInput` reject every sample with 87.
`POINTER_FLAG_PRIMARY` also fails with 87. It is initialised with
`TOUCH_FEEDBACK_DEFAULT`.

Cursor: in classic Win32 windows (Paint, Explorer, Notepad) Windows promotes
touch to mouse and warps the pointer onto the finger during the contact. The
server leaves that alone while the finger is down (fighting it broke clicks and
drags), and puts the pointer back after the last contact: the warp is an
accelerated move that can stop tens of pixels short of the contact, so the
saved spot is re-applied for up to ~1.5 s while the pointer is heading to the
contact. A new gesture stops the retry, so it never fights the user's own mouse
movement. This only repositions the pointer; no input is synthesised.
Touch-aware apps (Chrome/Edge, Settings, UWP) never move the cursor in the
first place.

Input resilience:

- The app coalesces touch lines per write; `d`/`u` (down/up) are never
  dropped, only the newest intermediate move of the same finger is queued.
  A momentary Wi-Fi stall therefore never leaves a contact pressed.
- If the connection drops and comes back, the server releases pressed
  contacts (`reset_touch`): it sends a real `POINTER_FLAG_UP` per contact and
  restores the pointer.
- If injection is refused for a window (UIPI), the contact falls back to the
  `SendInput` path that moves the pointer, and to `PostMessageW` if that is
  refused too.

Limits:

- Classic Win32 apps receive touch through Windows' mouse promotion: the
  position is right, press-and-hold is a right click, dragging works; but the
  app knows no real pinch.
- Touch-aware apps get real contacts: press-and-hold, pan, pinch at the app's
  own speed.
- Elevated (admin) windows: injection hits UIPI; the fallback paths only work
  for simple Win32 apps.
- No 3+ fingers (two contacts).
- Status line in the top left: resolution @ fps (disappears after 4 s).

### Measurements (Ryzen 7 5700X, virtual screen 1280x800 -> 1280x800 @ 30, two slices)

| stage | time |
| --- | --- |
| DXGI capture + copy | ~2 ms |
| cursor composition | <0.1 ms |
| scaling + I420 (rayon, two slices) | ~2 ms |
| OpenH264 screen-content encode (baseline, QP 18-30, both slices) | ~12-13 ms |
| PC total | ~15-16 ms (33 ms budget at 30 fps) |
| USB (adb reverse) | 1-3 ms |
| tablet decode + draw (two codecs) | ~10 ms |

Record: 1280x800 @ 30 fps, 60 s, `net=59-60/s dec=59-60/s drop=0`, `push=2-7 ms`,
`16-21 KB/frame` (moving video), no `ISR_TIMEOUT`, no stalls, no crashes.

On a moving scene DXGI produces up to ~130 frames/s; the encoder locks to the
target fps and the surplus frames are overwritten in the mailbox. On an idle
desktop DXGI produces nothing: `net` drops to 4-8/s, which is normal (the
picture is not changing).

### Limits / next steps

- **Second desktop** uses the virtual screen installed by
  `tools\vdd-install.ps1`; without the driver the primary screen is mirrored.
- **FPS ceiling**: a single codec at 720p carries 40 fps (at 55 the MTK
  decoder wedges); at 800p two codecs are stable at 30 on the shared VPU. The
  server clamps `fps` accordingly.
- No keyboard input (yet). No sound.
- Software encoder (OpenH264). Adding NVENC would lower CPU further.
- Very weak tablet: `--width 960 --height 600 --fps 30 --bitrate 4000000`
  (no slicing, one codec).

### USB testing (lowest latency)

If the tablet's Wi-Fi is weak, the USB cable is enough. Plug it in while
`tabscreen.exe` runs and the rest is automatic: `adb reverse` + putting the app
**straight into the stream**. No tap needed; **Back** returns to the
settings/list screen. To do it by hand:

```
adb reverse tcp:8099 tcp:8099
adb shell am start -n com.eymen.tabscreen/.MainActivity --ez auto true --es ip 127.0.0.1
```

Without `--ez auto true` the app shows the list and needs a tap to connect.
To skip settings and open the stream directly:

```
adb shell am start -n com.eymen.tabscreen/.DisplayActivity --es ip 127.0.0.1 --ez touch true
```

`--ez touch true` enables touch (also available in the app settings).
If you do not want the automatic open, run `tabscreen.exe --no-usb`.

If the adb server restarts itself, the forwarding is lost; automatic mode
reinstalls it within 4 s, manual mode needs the command again.

Motion test (does not move the mouse; slides a window on the virtual screen):

```
powershell -ExecutionPolicy Bypass -File tools\motion3.ps1 -Seconds 30
```

`motion3.ps1` slides a Paint window 1 px per frame. The old version that
opened its own WinForms window with `Show()` never appeared; a static window
only presents one frame, so the stream looked frozen. Do not launch it with
`-WindowStyle Hidden`: the command is hidden, the Paint window is not.

To try the touch path end to end on a real tablet (restarts the app in `touch`
mode, opens Paint on the virtual screen, sends finger gestures over adb and
reports whether paint appeared and whether the left button stayed stuck):

```
powershell -ExecutionPolicy Bypass -File tools\touchtest.ps1
node tools\touchsend.mjs            # single-finger tap
$env:DOUBLE="1"; node tools\touchsend.mjs   # double-click attempt
```

`touchsend.mjs` sends the same JSON the app sends to the `/stream` WebSocket
and verifies the real touch injection on the server (including the pointer
restore). Pass `NX`/`NY` for a single-finger tap, or use `tools\touchdrag.mjs`
for a one-finger drag or two contacts:

```
$env:NX="0.5"; $env:NY="0.3"; node tools\touchsend.mjs
$env:X1="0.4"; $env:Y1="0.4"; $env:X2="0.7"; $env:Y2="0.6"; node tools\touchdrag.mjs
```

The virtual screen closes when the last WS client disconnects (it stays with
`--keep-display`); use `--keep-display` in automated tests. At startup with no
client the screen is removed at once, without waiting for GRACE (no orphan
second screen at login); it comes back when a client connects.

### /raw protocol

The app opens the raw TCP stream with `GET /raw`. Frame format:
`[u8 type][u32 length LE][body]`, type 1 = cfg JSON
(`w/h/fps/bitrate/parts/partH`), type 2 = `[u8 key][u8 part][u32 seq LE][annex-b H.264]`.
`part` says which vertical slice of the frame it is; the client keeps a
separate decoder per slice. **All slices of a frame are sent at once**: the
server does not queue slices one by one, it encodes all of them and sends one
packet. It used to queue each slice separately and when the 2-slot queue filled
only one half was dropped; the result was "top half from one moment, bottom
half from another" and corruption. `seq` is a per-slice frame counter: if the
server drops a frame because the connection is slow, the app sees the skip at
once and asks for an IDR; a broken picture does not wait for the next keyframe.
JSON from the client to the server, one per line: `{"t":"mv","x":0.5,"y":0.5}`,
`{"t":"dn","b":0}`, `{"t":"set",...}`, `{"t":"key"}`. In touch mode it is
instead `{"t":"touch","ph":"d|m|u","i":0|1,"x":0.5,"y":0.5}`: `i` is the finger
slot, `x/y` are 0..1 inside the monitor. The server injects it as a real touch
contact (`InjectTouchInput`), not as a mouse message.

The WebSocket path (`/`) has a single codec and therefore only sends
`part == 0` frames.

The `/raw` format changed: an old APK does not work with a new server (or the
other way round). Rebuild the APK with `android\build.ps1` and update it
together with `tabscreen.exe`.

### Troubleshooting

- **Blocks/artefacts in the picture**: a missed delta frame loses the codec
  reference. The APK tracks each slice's `seq` counter and asks for an IDR as
  soon as it sees a skip (at most once per 600 ms); the server also requests at
  most one keyframe per second for a client whose queue is full. If it happens
  often, lower fps (30) or height from 800 to 720.
- **Cursor freezes on the second screen / leaves a trail on the primary**: an
  idle virtual desktop produces no DXGI frames. The server now keeps the last
  desktop image; when the cursor position changes it redraws only the cursor and
  sends a frame (~30/s), so the cursor does not freeze and its trail is erased
  when you move back to the main screen. Can be turned off with `--no-cursor`.
- **Top/bottom half show different moments, tearing/corruption**: at 800p the
  picture is split into two slices. Two causes used to exist: slices were queued
  separately and only one was dropped, and at high fps both codecs could not
  keep up on one VPU. Now all slices are sent as one frame, 800p is fixed to
  30 fps, and both halves are drawn in a single GL frame (stats line `mix=` must
  stay 0). An old `tabscreen.exe` or APK does not include this; update both.
- **Occasional half-second freeze (800p)**: two codecs share one VPU. The
  watchdog rebuilds only the stuck slice and asks for an IDR; there is a 2.5 s
  tolerance at startup. If it happens often, use `--height 720` (one codec).
- **No picture / "dec=0"**: the codec did not start. Keep `fps` at 30 for 800p,
  40 for 720p. The watchdog asks for a keyframe after 700-900 ms and rebuilds
  the decoder if needed.
- **Slice offset at the seam**: could be an old APK; rebuild and install with
  `android\build.ps1`. If the stats line shows `mix=` above 0, the halves were
  presented apart - report it with the log line.
- **Tablet black but connected**: the virtual screen mode may be off;
  run `tools\vdd-mode.ps1` (fixes only the mode, keeps the position).
- **Tablet mirrors the PC screen**: no virtual monitor. If
  `tabscreen.exe --list-monitors` has no `VDD by MTT`, run
  `tools\vdd-install.ps1`; in Windows the second screen must be "Extend", not
  "Duplicate".
- **No connection**: allow TCP 8099 and UDP 8100 inbound for `tabscreen.exe` in
  Windows Firewall. The network profile must be "Private".
- **"Find" does not work**: the Wi-Fi AP may block broadcasts; type the IP by
  hand.
- **Freeze, then recovery**: Wi-Fi packet loss; the client asks for a keyframe
  every 1.2 s. Switch to 5 GHz or lower the bitrate.
- **Connection drops and returns**: after `AccessLost` (UAC prompt, lock
  screen, mode change) the DXGI session is re-established automatically. When
  the second screen connects the server repaints the desktop once; otherwise
  nobody paints the virtual screen, DXGI gives no new frames and the tablet
  stays black.
- **The tablet reconnects by itself after a server restart** (it retries every
  1.2 s and rebuilds the decoders). An old APK lacked this: after one
  disconnect the tablet stayed black until the app was killed.
- **Cursor not visible**: the server may have been started with `--no-cursor`.
- **Touch does not click**: if the target window runs elevated, UIPI blocks
  injection; the fallback paths only work in simple Win32. Normal desktop apps
  work. Check that touch is on in the app settings (`--ez touch true`).
- **Cursor moves on touch**: in classic Win32 windows Windows promotes touch
  to mouse; the server puts the pointer back during and after the contact (see
  Touch). Touch-aware apps (Chrome/Edge, Settings, UWP) do not move it at all.
  The server log shows each restore with `TABSCREEN_TOUCH_DEBUG=1`
  (`touch : imlec X,Y geri X,Y`).
- **Two fingers do not scroll**: the app may not support real contacts
  (classic Win32). The contact is still sent; use the app's own scrollbar.
- **Wheel does not work**: the wheel is only used on the fallback (UIPI) path;
  the main path is a real contact, so scrolling is the app's own behaviour.

## Turkce

Eski bir Android tableti (Alcatel 1T 10 / 8082 gibi, 1280x800, 1 GB RAM) Wi-Fi
uzerinden ikinci ekran gibi kullanmak icin kucuk ve hizli bir arac.

> **Guvenlik notu (1.0.0):** Ayni agdaki herkes baglanabilir; henuz sifre/PIN
> dogrulamasi yok. Guvenilmeyen aglarda kullanma; Windows Guvenlik Duvari'ni
> acik tut ve yalnizca kendi aginda calistir.
>
> **Imzalama:** Windows exe'si imzasiz (SmartScreen "Bilinmeyen yayinci"
> uyarabilir); Android APK'si debug anahtariyla imzali (normal kurulum icin
> yeterli, Play Store'a uygun degil).

PC tarafinda tek bir Rust binary calisir: ekrani yakalar, H.264'e cevirir ve
kendi minimal HTTP/WebSocket sunucusundan yayinlar. Tablette artik Chrome'a
adres yazmak gerekmez: **TabScreen.apk** kurulur, uygulama PC'yi agda bulur,
baglanir ve tam ekran yayini acar. PC'de sanal monitor surucusu (VDD) kuruluysa
tablet **ikinci masaustu** olur, yoksa birincil ekrani aynalar.

Tablet paneli 1280x800. Varsayilan akis **1280x800 @ 30 fps**: MT6580 donanim
cozucusu tek parcada 720 satirda tavan yaptigi icin PC goruntuyu iki **1280x400**
dilime bolup yollar, tablet iki donanim cozucuyle birlestirir. Goruntu panelde
1:1 (olcekleme yok).

Iki codec ayni VPU'yu paylassa da 30 fps'te kararli: 60 s testte
`net=59-60/s dec=59-60/s drop=0 push=2-7ms`, `ISR_TIMEOUT` yok. Bekci her dilimi
ayri izler; kare duserse aninda IDR ister, gerekirse yalnizca o dilimin cozucusunu
yeniden kurar (acilista 2.5 s tolerans, codec kurulumu bekciyi tetiklemez).

```
Windows (Rust)                              Tablet (TabScreen.apk)
+---------------------+   H.264 / WS, /raw  +---------------------+
| DXGI duplication    | ------------------> | MediaCodec x2 (sync)|
| rayon box + I420    |                     | GL birlestirme      |
| OpenH264 x2 dilim   | <------------------ | dokunmatik -> girdi |
| imlec kompozisyonu  |   JSON input        | ayarlar ekrani      |
+---------------------+   UDP 8100 kesif    +---------------------+
```

### Neden hafif

- Tek exe, harici servis yok, sadece standart Win32 + OpenH264.
- Tablet tarafinda WebView yok: uygulama `/raw` TCP akisini alir ve
  `MediaCodec` ile cozer, iki dilimi tek GL karesinde birlestirir (MT6580
  donanim cozucusu). 800 satirlik akista iki dilim, tek `GLSurfaceView`.
- "En yeni kare kazanir" politikasi: yakalama tarafinda tek slotlu posta kutusu,
  istemcide 1 karelik kuyruk. Gecikme birikmez.
- TCP_NODELAY, 4 saniyede bir IDR, istemci istegiyle anlik keyframe, 900 ms
  takilma bekcisi.
- Bos masaustunde DXGI kare uretmez; encoder son kareyi 400 ms'de bir tekrar
  kodlar, boylece yeni baglanan tablet siyah ekran yerine ~1 s'de masaustunu
  gorur.
- Ayarlar calisirken degistirilebilir (`{"t":"set",...}`): encoder yeniden
  baslatilir, istemci decoder'i yeni cozunurluge gecirir.
- Kalite: QP 18-30 araligina sabitlenir (varsayilan RC metinleri QP 40'a kadar
  eziyordu), olceklemeden sonra luma icin hafif unsharp mask uygulanir. Iki
  dilimde toplam encode ~16 ms. High profile MT6580 cozucusunde ISR timeout'a
  yol actigi icin baseline kullanilir.

### Sari cerceve yok

Windows Graphics Capture, Windows 10 19045'te yakalama cercevesini kapatmaya
izin vermiyor ("Toggling the capture border is not supported"). Bu yuzden
yakalama **DXGI Desktop Duplication** ile yapilir: cerceve cizilmez. Bedeli,
masaustu goruntusunde imlecin olmamasi; imlec her karede canli imlec
bitmap'inden (renkli / tek renk, hotspot dahil) kendimiz kompoze ediyoruz.

### Gereksinimler

- Windows 10 1903+ (DXGI Desktop Duplication), Rust stable (msvc)
- Tablet: Android 8+ (minSdk 26), armv7. WebView gerekmez.
- Ayni Wi-Fi agi. En iyi sonuc: 5 GHz veya USB (`adb reverse`).

### Derleme

`tools\nasm-2.16.03` depoda duruyor; PATH'e eklenince OpenH264'nin SIMD yolu
~3x hizlanir:

```
set PATH=%CD%\tools\nasm-2.16.03;%PATH%
cargo build --release
copy target\release\tabscreen.exe tabscreen.exe
```

Sonuc: depo kokunde **`tabscreen.exe`** (tek dosya, yaninda DLL yok; OpenH264
icine gomulu). `target\release\tabscreen.exe` de ayni dosyadir.

### Calistirma

`tabscreen.exe` dosyasina cift tikla. Konsol acilir, ayarlar yazilir. Baska bir
sey yapmak gerekmez.

```
capture : monitor #6 1280x800
stream  : 1280x800 @ 30 fps, 16.0 Mbit/s
usb     : adb hazir, kablo takilinca tablet dogrudan baglanir

  tablet app  : otomatik bulur (UDP 8100)
  tarayici    : http://192.168.1.104:8099/
```

Tablet tarafi spacedesk gibi listeler, ama Wi-Fi'de baglanmayi sen baslatirsin:

- Ayni Wi-Fi agindaysa: uygulama acilista PC'yi UDP 8100 ile bulur, isim ve
  IP'sini listeye yazar; **kendisi baglanmaz**. Listeye dokununca baglanir, IP
  yazmak gerekmez. Ayarlar boylece her zaman erisilebilir kalir.
- Kablo takiliysa (USB hata ayiklama acik): `tabscreen.exe` `adb reverse` kurar ve
  tablette uygulamayi **dogrudan akisa** sokar (`127.0.0.1:8099`); dokunmak
  gerekmez. **Geri** tusu ayarlar/liste ekranina doner.
  Yonlendirme her 4 s'de bir tazelenir (adb sunucusu yeniden baslarsa kaybolup
  baglantiyi koparmasin), kablo cikarilip tekrar takilirsa da yeniden baglanir.

#### Giriste otomatik baslatma

PC acilinca sunucunun kendiliginden calismasi icin (kullanici girisi, yonetici
hakki gerekmez):

```
powershell -ExecutionPolicy Bypass -File tools\install-autostart.ps1
```

`Baslangic` klasorune `TabScreen.lnk` koyar; hedef `tabscreen.exe
--hidden` (konsol penceresi yok). Kaldirmak icin:

```
powershell -ExecutionPolicy Bypass -File tools\remove-autostart.ps1
```

Giriste sanal ekran surucu tarafindan yine takili gelebilir; sunucu istemci
baglantisi yoksa ikinci ekrani **hemen** kaldirir, tablet baglaninca geri acar.
Yani masaustunde sahipsiz ikinci ekran kalmaz.

### Ikinci ekran (aynalama degil)

Windows'ta tablet icin gercek bir monitor yoksa **aynalama** olur. Ikinci
masaustu icin imzali bir IddCx sanal ekran surucusu gerekir; depo bunu
`tools\vdd-install.ps1` ile kurar (VDD by MTT, MIT lisansli):

```
powershell -ExecutionPolicy Bypass -File tools\vdd-install.ps1   # yonetici
```

Kurulumdan sonra Windows'ta ikinci monitor belirir: `1280x800 @ 60 Hz`.
Ekrani Windows ayarlarindan istedigin kenara ("Genislet") tasi; `tabscreen.exe`
konumu umursamaz, varsayilan `--monitor 0` ile adinda **VDD by MTT** gecen
ekrani secer; yoksa birincil ekrani aynalar.
Dosyalar `C:\ProgramData\screen-vdd`; kaldirmak icin:

```
C:\ProgramData\screen-vdd\devcon.exe remove *MttVDD*
```

#### Tam panel (1280x800)

Varsayilan tam panel. MT6580 cozucusu **tek akista** 720 satirda tavan yaptigi
icin (ustunde yazilim yola duser, kare gelmez) PC goruntuyu dikeyde ikiye boler:

```
PC : capture 1280x800 -> iki 1280x400 I420 -> iki H.264 akisi (part=0, part=1)
APK: iki MediaCodec -> iki SurfaceTexture, tek GLSurfaceView'da birlestirilir
```

Panelde goruntu 1:1 (olcekleme yok), dilim sinirindaki fark ~1/255 parlaklik. Iki
dilim ayni GL karesinde cizilir: hareketli videoda yarimlar arasinda kare farki
kalmaz.
Iki codec ayni VPU'yu paylasir; bu yuzden dilimli akista fps 30 ile sinirlanir.
Tek dilimde (720p) tavan 40: 55'te MTK cozucusu kilitleniyor. Daha kucuk
goruntu/tek codec istersen `--height 720` ver (veya uygulamada 720 sec): tek
dilim, ~%11 yumusak olcekleme, daha az VPU yuku.

Sanal ekran modu bazen (surucu yeniden baslarken) 1280x800 yerine varsayilan bir
moda dusebiliyor. Modu geri almak icin:

```
powershell -ExecutionPolicy Bypass -File tools\vdd-mode.ps1
```

Script **yalnizca modu** duzeltir; ekranin yerlesimine (konumuna) dokunmaz.
Zaten 1280x800 @ 60 Hz ise hicbir sey degistirmez. Konumu da zorlamak istersen
acikca ver: `-X -1280 -Y 278`.

#### Secenekler

| secenek | varsayilan | aciklama |
| --- | --- | --- |
| `--monitor N` | 0 | 1 tabanli monitor indeksi; 0 = otomatik (sanal VDD ekrani varsa onu, yoksa birincil) |
| `--list-monitors` | | monitorleri listeler ve cikar |
| `--width N` | 1280 | akis genisligi |
| `--height N` | 800 | 0 = monitor orani korunur. 720 ustunde akis otomatik iki dilime bolunur |
| `--fps N` | 30 | hedef kare hizi (dilimli akista en fazla 30, tek dilimde 40) |
| `--bitrate N` | 16000000 | H.264 bit hizi (bit/s) |
| `--port N` | 8099 | HTTP/WebSocket portu |
| `--no-cursor` | | imleci yayina ekleme |
| `--no-discover` | | UDP 8100 kesif yanitini kapat |
| `--no-usb` | | kablo takilinca uygulamanin dogrudan baglanmasini (`adb reverse` + `am start`) kapat |
| `--keep-display` | | sanal ekran tablet yokken de takili kalsin. Varsayilan: istemci yoksa hemen kaldirilir, tablet baglaninca acilir (gecislerde birincil ekran ~1 sn kararir) |

Tabletteki uygulama kendi ayarlarini gonderir; PC'yi yeniden baslatmadan
cozunurluk / fps / bitrate degistirilebilir.

### Tablet uygulamasi (TabScreen.apk)

Derleme (Gradle gerekmez; SDK build-tools + JDK yeter):

```
powershell -ExecutionPolicy Bypass -File android\build.ps1
```

Cikti: `android\TabScreen.apk`. Kurulum:

```
C:\Android\sdk\platform-tools\adb.exe install -r android\TabScreen.apk
```

Tablette USB hata ayiklamayi acip bilgisayara guven vermen gerekir. APK'yi
dogrudan tablete kopyalayip dosya yoneticisinden de kurabilirsin.

Uygulama:

- **Dil**: arayuz varsayilan **Ingilizce**; ustteki dugme Turkce'ye gecirir
  (secim hatirlanir). Turkce metinler asagidaki gibi.
- **Bulunan PC'ler listesi**: acilista PC'yi arar, bulduklarini ad + IP ile
  listeler; **kendiliginden baglanmaz**. Baglanmak icin listedeki PC'ye dokun.
  Boylece once ayarlar yapilabilir. Tek istisna: kablo takilinca PC uygulamayi
  `auto` istegiyle acar ve dogrudan akisa girer (Geri ile ayarlara donulur).
  Wi-Fi yoksa/engelliyse `127.0.0.1` (USB kablo + `adb reverse`) listede
  "USB (kablo)" olarak da gorunur.
- **Bul**: aramayi elle tekrar baslatir, listeyi yeniler; yine baglanmaz.
- **PC IP**: otomatik bulunamazsa elle girilir, sonra **Baglan**.
- **Baglan**: IP alanindaki adrese dogrudan baglanir.
- **Geri**: akistan tek Geri ile ayarlar/liste ekranina doner; ikinci ekran
  kapanir, PC imleci normal kalir.
- **Genislik / Yukseklik**: ilk acilista tabletin kendi paneli (en fazla
  1280x800), tam panel 1:1. 720'ye dusurursen tek dilim + olcekleme olur, daha az
  VPU yuku. Yukseklik 0 = PC'nin orani korunur.
- **Cihaza gore ayarla**: genislik/yuksekligi bu tabletin panelinden, fps'i
  panelin tasiyabildiginden doldurur (720 satir ustunde 30, altinda 40).
- **Mbit/s kaydiricisi**: 2-30 Mbit/s; 16 iyi baslangic (QP siniri zaten var).
  Takilma varsa 10'a dus.
- **Dokunmatik = PC'ye bagla**: varsayilan **acik**. Tek parmak = gercek
  dokunmatik (tik + surukleme), basili tutma = Windows'un sag tik menusu, iki
  parmak = ikinci gercek kontak (uygulamanin destekledigi kadar kaydirma/pinch).
  Ayrinti: **Dokunmatik** bolumu.
- **FPS**: 30 (varsayilan). 720p tek dilimde en fazla 40; 800p'de goruntu iki
  dilime bolundugu icin uygulama ve sunucu 30'a sabitler. Daha yuksegi zorlarsan
  iki yari birbirinden kopar (biri ileride, digeri geride) ve goruntu bozulur.
- **Port**: PC tarafindaki `--port` ile ayni olmali (varsayilan 8099).

Tum alanlar `SharedPreferences`'a kaydedilir, uygulama bir dahaki acilista
hatirlar.

### Tarayici (yalnizca yeni cihazlar)

Uygulama kurmak istemezsen Chrome'da `http://<PC-IP>:8099/` ac ve **Baslat**'a
dokun. Bu yol WebCodecs (Chrome 94+) ister; Alcatel 8082'nin WebView'i 70'te
kaldigi icin **bu tablette calismaz**, APK kullan. Ayarlar URL'den verilebilir:

```
http://192.168.1.104:8099/?w=1280&h=720&fps=30&bitrate=10000000
```

Tarayici yolu tek codec oldugu icin yalnizca tek dilim gosterir; tam 1280x800
icin APK kullan.

### Dokunmatik

Varsayilan **acik**. Tablet parmak konumunu normalize edip yollar; sunucu noktayi
sanal ekran koordinatina cevirip Windows'un **gercek dokunmatik enjeksiyonu** ile
uygular (`InitializeTouchInjection` + `InjectTouchInput`). PC'ye ulasan sey fare
girdisi degil, gercek bir parmak kontagidir:

- Tek parmak: uygulamanin kendi dokunma davranisi (bas, surukle, birak). Tiklama
  imleci tasimaz; uygulama dokunmatigi destekliyorsa `WM_POINTER` alir.
- Basili tutma: Windows'un kendi sag tik menusu. Kontak basiliyken `mv` / `dn` /
  `up` / `click` komutlari yok sayilir, boylece uygulamanin uzun basmasi PC
  imlecine sag tik atmaz.
- Iki parmak: ikinci gercek kontak. Kaydirma/pinch uygulamanin kendi destekledigi
  kadar dogal calisir (Chrome/Edge, Fotograflar, UWP).
- Ayni anda en fazla 2 kontak: `InitializeTouchInjection(2, ...)`; `pointerId`
  daima 1..2 olmali, buyugu cagriyi `ERROR_INVALID_PARAMETER (87)` ile dusurur.

Alan kurali (saatler kaybettiren ayrinti): yalnizca `ptPixelLocation` doldurulur.
`touchMask`, `InputState`, `rcContact` veya ham/himetrik koordinat kopyalari
doldurulursa `InjectTouchInput` her ornekte 87 ile reddeder. `POINTER_FLAG_PRIMARY`
de 87 verir. `TOUCH_FEEDBACK_DEFAULT` ile baslatilir.

Imlec: Windows, dokunmatigi fareye terfi ettirdigi klasik Win32 pencerelerinde
(Paint, Explorer, Notepad) kontak sirasinda imleci parmaga tasir. Sunucu parmak
basiliyken buna karismaz (karismak tiklama ve suruklemeyi bozuyordu), son konkat
birakildiktan sonra imleci eski yerine koyar: tasima hizlanmis bir hareket
oldugu icin kontaga onlarca piksel uzakta durabilir; bu yuzden imlec kontaga
dogru giderken ~1.5 s boyunca eski konum tekrar uygulanir. Yeni bir jest
baslarsa tekrar durur (kullanicinin kendi imlec hareketiyle savasmaz). Bu
yalnizca imleci tasir, uygulamaya girdi uretmez. Dokunmatigi destekleyen
uygulamalarda (Chrome/Edge, Ayarlar, UWP) imlec hic oynamaz.

Girdi dayanikliligi:

- Uygulama dokunma satirlarini tek yazmada toplar; `d`/`u` (bas/birak) asla
  atilmaz, ayni parmagin ara hareketlerinden yalnizca en yenisi kuyruga girer.
  Boylece Wi-Fi bir anlik takilsa da kontak basili kalmaz, "arada takilma"
  olmaz.
- Baglanti kopup yeniden kurulursa sunucu basil kalmis kontaklari birakir
  (`reset_touch`): her kontak icin gercek `POINTER_FLAG_UP` yollar ve imleci geri
  koyar.
- Enjeksiyon bir pencere icin reddedilirse (UIPI) kontak, imleci tasiyan
  `SendInput` yoluna, o da reddedilirse `PostMessageW` yoluna duser.

Sinirlar:

- Klasik Win32 uygulamalari dokunmatigi Windows'un fare terfisi ile alir: konum
  dogru, basili tutma sag tik, surukleme calisir; ama uygulama gercek pinch
  bilmez.
- Dokunmatik destekli uygulamalar gercek kontak alir: basili tutma, kaydirma,
  pinch uygulamanin kendi hizinda.
- Yukseltilmis (yonetici) pencereler: enjeksiyon UIPI'ye takilir; yedek yollar
  yalnizca basit Win32 uygulamalarinda ise yarar.
- 3+ parmak yok (iki kontak).
- Sol ustte durum yazisi: cozunurluk @ fps (4 s sonra kaybolur).

### Olcumler (Ryzen 7 5700X, sanal ekran 1280x800 -> 1280x800 @ 30, iki dilim)

| asama | sure |
| --- | --- |
| DXGI yakalama + kopya | ~2 ms |
| imlec kompozisyonu | <0.1 ms |
| olcekleme + I420 (rayon, iki dilim) | ~2 ms |
| OpenH264 screen-content encode (baseline, QP 18-30, iki dilim toplam) | ~12-13 ms |
| toplam PC | ~15-16 ms (30 fps butcesi 33 ms) |
| USB (adb reverse) | 1-3 ms |
| tablet decode + cizim (iki codec) | ~10 ms |

Kayit: 1280x800 @ 30 fps, 60 s, `net=59-60/s dec=59-60/s drop=0`, `push=2-7 ms`,
`16-21 KB/kare` (hareketli video), `ISR_TIMEOUT` yok, takilma yok, crash yok.

Hareketli sahnede DXGI ~130 kare/sn'ye kadar uretir; encoder hedef fps'e
kilitlenir, fazla kareler posta kutusunda ezilir. Masaustu bosken DXGI kare
uretmez: `net` 4-8/s'ye duser, bu normaldir (goruntu degismiyor).

### Sinirlar / sonraki adimlar

- **Ikinci masaustu** icin `tools\vdd-install.ps1` ile kurulan sanal ekran
  kullanilir; surucu yoksa birincil ekran aynalanir.
- **Fps tavani**: 720p'de tek codec 40 fps tasiyor (55'te MTK cozucusu kilitlenir);
  800p'de iki codec paylasimli VPU'da 30 fps'te kararli. Sunucu `fps` degerini
  buna gore kirpar.
- Klavye girisi yok (henuz). Ses yok.
- Encoder yazilim tabanli (OpenH264). NVENC eklenirse CPU daha da duser.
- Tablet cok zayifsa `--width 960 --height 600 --fps 30 --bitrate 4000000`
  (dilim gerekmez, tek codec).

### USB ile test (en dusuk gecikme)

Tablet Wi-Fi'si zayifsa USB kablo yeter. `tabscreen.exe` acikken kablo takilirsa
geri kalanini kendisi yapar: `adb reverse` + uygulamayi **dogrudan akisa** sokma.
Dokunmak gerekmez; **Geri** ayarlar/liste ekranina doner. Elle yapmak istersen:

```
adb reverse tcp:8099 tcp:8099
adb shell am start -n com.eymen.tabscreen/.MainActivity --ez auto true --es ip 127.0.0.1
```

`--ez auto true` olmadan uygulama listeyi gosterir ve baglanmak icin dokunmak
gerekir. Ayni sekilde ayarlari atlayip akisi dogrudan acmak icin:

```
adb shell am start -n com.eymen.tabscreen/.DisplayActivity --es ip 127.0.0.1 --ez touch true
```

`--ez touch true` dokunmatigi acar (uygulama ayarindan da acilabilir).
Otomatik acma istenmiyorsa `tabscreen.exe --no-usb`.

adb sunucusu kendini yeniden baslatirsa yonlendirme duser; otomatik mod 4 s
icinde tekrar kurar, elle modda komutu tekrar ver.

Hareket testi icin (fareyi oynatmaz, sanal ekranda kayan bir pencere acar):

```
powershell -ExecutionPolicy Bypass -File tools\motion3.ps1 -Seconds 30
```

`motion3.ps1` Paint penceresini her karede 1 px kaydirir. Kendi WinForms
penceresini `Show()` ile acan eski surum hic gorunmuyordu; sabit bir pencere de
tek kare urettigi icin akis durgun gorunuyordu.
`-WindowStyle Hidden` ile baslatma: komut gizlenir, Paint penceresi gorunur.

Dokunmatik yolunu gercek tablette bastan sona denemek icin (uygulamayi
`touch` modunda yeniden baslatir, sanal ekrana Paint acar, adb ile parmak
hareketleri gonderir ve boya olusup olusmadigini, sol tusun takili kalip
kalmadigini yazar):

```
powershell -ExecutionPolicy Bypass -File tools\touchtest.ps1
node tools\touchsend.mjs            # tek parmak dokunus
$env:DOUBLE="1"; node tools\touchsend.mjs   # cift tik denemesi
```

`touchsend.mjs` uygulamanin gonderdigi JSON'un aynisini `/stream` WebSocket'ine
atar; sunucudaki gercek dokunmatik enjeksiyonunu dogrular (imlecin geri donusu
dahil). Tek parmak dokunus icin `NX`/`NY` ver, tek parmak surukleme ya da iki
kontak icin `tools\touchdrag.mjs`:

```
$env:NX="0.5"; $env:NY="0.3"; node tools\touchsend.mjs
$env:X1="0.4"; $env:Y1="0.4"; $env:X2="0.7"; $env:Y2="0.6"; node tools\touchdrag.mjs
```

Sanal ekran bir WS istemcisi kapaninca kapanir (`--keep-display` ile kapanmaz);
otomatik testte `--keep-display` kullan. Sunucu acilirken istemci yoksa ekran
GRACE suresi beklenmeden hemen kaldirilir (giriste sahipsiz ikinci ekran
kalmasin); istemci baglaninca geri gelir.

### /raw protokolu

Uygulama `GET /raw` ile ham TCP akisi acar. Cerceve bicimi:
`[u8 tip][u32 uzunluk LE][govde]`, tip 1 = cfg JSON
(`w/h/fps/bitrate/parts/partH`), tip 2 = `[u8 key][u8 part][u32 seq LE][annex-b H.264]`.
`part`, karenin hangi dikey dilimi oldugunu soyler; istemci her dilim icin ayri
decoder besler. Bir karenin **tum dilimleri tek seferde** gonderilir: sunucu
dilimleri tek tek kuyruga koymaz, once hepsini kodlayip tek paket olarak yayar.
Eskiden her dilim ayri kuyruga giriyordu ve 2 slotlu kuyruk dolunca yalnizca bir
yarisi dusuyordu; sonuc "ust yari baska an, alt yari baska an" gorunumu ve
bozulmaydi. `seq` dilim basina kare sayacidir: yavas baglanti yuzunden sunucu
kare dusururse uygulama atlamayi aninda gorup IDR ister; bozuk goruntu bir
sonraki keyframe'i beklemez. Istemciden sunucuya satir basina JSON:
`{"t":"mv","x":0.5,"y":0.5}`, `{"t":"dn","b":0}`, `{"t":"set",...}`,
`{"t":"key"}`. Dokunmatik modunda bunun yerine
`{"t":"touch","ph":"d|m|u","i":0|1,"x":0.5,"y":0.5}` gelir: `i` parmak yuvasi,
`x/y` monitor icinde 0..1. Sunucu bunu gercek dokunmatik kontak olarak enjekte
eder (`InjectTouchInput`), fare mesaji olarak degil.

WebSocket yolu (`/`) tek codec oldugu icin yalnizca `part == 0` karelerini
gonderir.

`/raw` bicimi degisti: eski APK yeni sunucuyla (veya tersi) calismaz. APK'yi
`android\build.ps1` ile yeniden derleyip `tabscreen.exe` ile birlikte guncelle.

### Sorun giderme

- **Goruntude kare/blok bozulmalari**: kacirilan delta kare yuzunden codec
  referansini kaybediyor. APK her dilimin `seq` sayacini izler, atlamayi gorunce
  hemen IDR ister (600 ms'de en fazla bir kez); sunucu da kuyrugu tasan istemci
  icin saniyede en fazla bir keyframe ister. Sik oluyorsa fps'i dusur (30) veya
  yuksekligi 800'den 720'ye al.
- **Imlec ikinci ekranda donuyor / ana ekrana gecince iz kaliyor**: sanal
  masaustu bosken DXGI kare uretmez. Sunucu artik son masaustu goruntusunu
  saklar; imlec konumu degisince yalnizca imleci yeniden cizip kare yollar
  (~30/s), boylece imlec donmaz ve ana ekrana gecerken izi silinir.
  `--no-cursor` ile tamamen kapatilabilir.
- **Ust/alt yari farkli an gosteriyor, yirtilma/bozulma**: 800p'de goruntu iki
  dilime bolunur. Iki neden vardi: dilimler ayri kuyruga girip yalnizca biri
  dusuyordu, ve yuksek fps'te iki codec ayni VPU'da yetismiyordu. Artik tum dilimler
  tek kare olarak gonderilir, 800p 30 fps'e sabitlenir ve iki yari tek GL
  karesinde cizilir (istatistik satirinda `mix=` 0 kalmali). Eski
  `tabscreen.exe` veya eski APK ile bu duzelmez; ikisini de guncelle
  (`cargo build --release` + `android\build.ps1`).
- **Arada yarim saniye donma (800p)**: iki codec ayni VPU'yu paylasiyor. Bekci
  yalnizca takilan dilimi yeniden kurar ve IDR ister; acilista 2.5 s tolerans
  vardir. Sik oluyorsa `--height 720` (tek codec) kullan.
- **Ekran gelmiyor / "dec=0"**: codec baslamadi. 800p'de `fps` 30'da, 720p'de
  40'ta kal. Bekci 700-900 ms sonra keyframe ister, gerekirse cozucuyu yeniden kurar.
- **Alt/ust dilim kaymasi**: eski APK olabilir; `android\build.ps1` ile yeniden
  derleyip kur. Istatistik satirinda `mix=` 0'dan buyukse yarimlar ayri
  sunulmus demektir; log satiriyla birlikte bildir.
- **Tablet siyah ama baglanti var**: sanal ekran modu sapmis olabilir;
  `tools\vdd-mode.ps1` calistir (yalnizca modu duzeltir, konumu korur).
- **Tablet PC ekranini aynaliyor**: sanal monitor yok. `tabscreen.exe
  --list-monitors` ciktisinda `VDD by MTT` yoksa `tools\vdd-install.ps1`
  calistir; Windows'ta ikinci ekran "Genislet" olmali, "Yinele" degil.
- **Baglanti yok**: Windows Guvenlik Duvari'nda `tabscreen.exe` icin TCP 8099 ve
  UDP 8100 gelen izinlerini ver. Ag profili "Ozel" olmali.
- **"Bul" calismiyor**: Wi-Fi AP'si broadcast'i engelliyor olabilir; IP'yi elle
  gir.
- **Donma, sonra duzelme**: Wi-Fi paket kaybi; istemci 1.2 s'de bir keyframe
  ister. 5 GHz'e gec veya bitrate dusur.
- **Baglanti kopup geri geliyor**: `AccessLost` (UAC ekrani, kilit ekrani, mod
  degisimi) sonrasi DXGI oturumu otomatik yeniden kurulur. Ikinci ekran
  baglandiginda sunucu masaustunu bir kez yeniden cizer; aksi halde sanal ekran
  kimse cizmedigi icin DXGI yeni kare vermez ve tablet siyah kalir.
- **Sunucuyu yeniden baslatinca tablet kendi kendine baglanir** (1.2 s'de bir
  dener, decoderlari yeniden kurar). Eski APK'da bu yol kapaliydi: baglanti bir
  kez kopunca tablet siyah kalir, uygulamayi elle kapatmak gerekirdi.
- **Imlec gorunmuyor**: `--no-cursor` ile baslatilmis olabilir.
- **Dokunma tiklamiyor**: hedef pencere yonetici olarak calisiyorsa UIPI
  enjeksiyonu engeller; yedek yollar yalnizca basit Win32'de ise yarar. Normal
  masaustu uygulamalarinda calisir. Uygulama ayarinda dokunmatik acik mi bak
  (`--ez touch true`).
- **Dokunmada imlec oynuyor**: klasik Win32 penceresinde Windows dokunmatigi
  fareye terfi ettirir; sunucu imleci kontak sirasinda ve sonrasinda eski yerine
  koyar (ayrinti: Dokunmatik). Dokunmatik destekli uygulamalarda (Chrome/Edge,
  Ayarlar, UWP) imlec hic oynamaz. Sunucu gunlugu her geri koymayi
  `TABSCREEN_TOUCH_DEBUG=1` ile `touch : imlec X,Y geri X,Y` satirinda gosterir.
- **Iki parmak kaydirmiyor**: uygulama gercek kontagi desteklemiyor olabilir
  (klasik Win32). Kontak yine gonderilir; kaydirma yerine uygulamanin kendi
  kaydirma cubugunu kullan.
- **Tekerlek calismiyor**: tekerlek yalnizca yedek (UIPI) yolda kullanilir; ana
  yol gercek kontak oldugu icin kaydirma uygulamanin kendi davranisidir.

## Lisans

MIT — bkz. [LICENSE](LICENSE). Copyright (c) 2026 Eymen Akcan.

Gomulu bilesenler: OpenH264 (BSD, Cisco), IddCx ornek surucusunden turetilen
VDD bilesenleri kendi lisanslarina tabidir (`C:\ProgramData\screen-vdd`).
