<img src="docs/logo.png" width="88" alt="TabScreen logo">

# TabScreen

**v1.0.0** · [Releases](https://github.com/EymenAkcan/TabScreen/releases) · [Technical docs](docs/TECHNICAL.md) · MIT

## English

Turn an old Android tablet into a second screen for Windows.

TabScreen streams your Windows desktop to an old Android tablet over Wi-Fi
or USB. The PC runs one small Rust binary; the tablet app decodes the stream
with its own hardware decoder and shows it 1:1 on a 1280x800 panel.

- `tabscreen.exe` (PC, Windows 10+): captures the desktop, encodes H.264, serves it on port 8099.
- `TabScreen.apk` (tablet, Android 8+, armv7): finds the PC, connects, shows the stream. English by default, Turkish with one tap.
- With the virtual display driver (VDD) the tablet is a real **second desktop**; without it the primary screen is mirrored.
- Tablet touch is forwarded as real touch input; after you lift your finger the PC cursor is put back where it was.

### Quick start

1. Download `tabscreen.exe` and `TabScreen.apk` from [Releases](https://github.com/EymenAkcan/TabScreen/releases).
2. Run `tabscreen.exe` on the PC (unsigned: SmartScreen may warn).
3. Install the APK and open TabScreen. Same Wi-Fi network, or plug the USB cable in with USB debugging enabled - the cable connects it directly.
4. On Wi-Fi, tap the PC in the list to connect.

### Notes

- Second desktop: run `powershell -ExecutionPolicy Bypass -File tools\vdd-install.ps1` as admin, then set the display to "Extend" in Windows.
- Start at login: `tools\install-autostart.ps1` (remove with `tools\remove-autostart.ps1`).
- Default stream is 1280x800 @ 30 fps; 720p (single slice) is smoother, up to 40 fps.
- Build: `cargo build --release` (put `tools\nasm-2.16.03` on PATH for speed); APK: `android\build.ps1`.
- No Android SDK needed on the PC: adb is bundled inside `tabscreen.exe` and unpacked once to `%LOCALAPPDATA%\TabScreen`.
- No password yet: use it only on your own network.

## Turkce

Eski bir Android tableti Windows icin ikinci ekrana cevir.

TabScreen Windows masaustunu Wi-Fi veya USB uzerinden eski bir Android
tablete yayinlar. PC'de tek kucuk Rust binary'si calisir; tablet uygulamasi
akisi kendi donanim cozucusuyle cozer ve 1280x800 panelde 1:1 gosterir.

- `tabscreen.exe` (PC, Windows 10+): ekrani yakalar, H.264'e cevirir, 8099 portundan yayinlar.
- `TabScreen.apk` (tablet, Android 8+, armv7): PC'yi bulur, baglanir, akisi gosterir. Varsayilan Ingilizce, tek dokunusla Turkce.
- Sanal ekran surucusu (VDD) ile tablet gercek **ikinci masaustu** olur; surucu yoksa birincil ekran aynalanir.
- Tablet dokunmatigi gercek dokunmatik girdi olarak iletilir; parmagini kaldirinca PC imleci eski yerine konur.

### Hizli baslangic

1. [Releases](https://github.com/EymenAkcan/TabScreen/releases) sayfasindan `tabscreen.exe` ve `TabScreen.apk` indir.
2. PC'de `tabscreen.exe` calistir (imzasiz: SmartScreen uyarabilir).
3. APK'yi kur ve TabScreen'i ac. Ayni Wi-Fi agi ya da USB hata ayiklama acikken kabloyu tak - kablo dogrudan baglar.
4. Wi-Fi'de listedeki PC'ye dokunarak baglan.

### Notlar

- Ikinci masaustu: yonetici olarak `powershell -ExecutionPolicy Bypass -File tools\vdd-install.ps1`, sonra Windows'ta ekrani "Genislet" yap.
- Giriste baslat: `tools\install-autostart.ps1` (kaldir: `tools\remove-autostart.ps1`).
- Varsayilan akis 1280x800 @ 30 fps; 720p (tek dilim) daha akici, en fazla 40 fps.
- Derleme: `cargo build --release` (hiz icin `tools\nasm-2.16.03` PATH'e); APK: `android\build.ps1`.
- PC'de Android SDK gerekmez: adb `tabscreen.exe` icinde gomulu, ilk calismada `%LOCALAPPDATA%\TabScreen` altina acilir.
- Henuz sifre yok: yalnizca kendi aginda kullan.

## Lisans / License

MIT - see [LICENSE](LICENSE).
