# TabScreen

![TabScreen](docs/banner.png)

**v1.0.0** · [github.com/EymenAkcan/TabScreen](https://github.com/EymenAkcan/TabScreen) · MIT

## English

TabScreen turns an old Android tablet (1280x800 class, e.g. Alcatel 1T 10 / 8082,
1 GB RAM) into a low-latency second screen for Windows over Wi-Fi or USB.

- **PC:** a single Rust binary, `tabscreen.exe`. It captures the desktop with
  DXGI Desktop Duplication, encodes H.264 (OpenH264) and serves it over
  HTTP/WebSocket and raw TCP on port 8099; tablet discovery is answered on
  UDP 8100.
- **Tablet:** `TabScreen.apk` (Android 8+, armv7) finds the PC, connects and
  decodes the stream with MediaCodec, shown 1:1 on the 1280x800 panel.
- With the virtual display driver (VDD) installed the tablet becomes a real
  second desktop; without it the primary screen is mirrored.
- Touch on the tablet is injected as real touch input on the PC, so it does not
  drag the mouse cursor around.

Download `tabscreen.exe` and `TabScreen.apk` from the
[releases page](https://github.com/EymenAkcan/TabScreen/releases). The Windows
binary is unsigned (SmartScreen may warn); the APK is signed with a debug key.
The rest of this document is in Turkish.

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

## Neden hafif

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

## Sari cerceve yok

Windows Graphics Capture, Windows 10 19045'te yakalama cercevesini kapatmaya
izin vermiyor ("Toggling the capture border is not supported"). Bu yuzden
yakalama **DXGI Desktop Duplication** ile yapilir: cerceve cizilmez. Bedeli,
masaustu goruntusunde imlecin olmamasi; imlec her karede canli imlec
bitmap'inden (renkli / tek renk, hotspot dahil) kendimiz kompoze ediyoruz.

## Gereksinimler

- Windows 10 1903+ (DXGI Desktop Duplication), Rust stable (msvc)
- Tablet: Android 8+ (minSdk 26), armv7. WebView gerekmez.
- Ayni Wi-Fi agi. En iyi sonuc: 5 GHz veya USB (`adb reverse`).

## Derleme

`tools\nasm-2.16.03` depoda duruyor; PATH'e eklenince OpenH264'nin SIMD yolu
~3x hizlanir:

```
set PATH=%CD%\tools\nasm-2.16.03;%PATH%
cargo build --release
copy target\release\tabscreen.exe tabscreen.exe
```

Sonuc: depo kokunde **`tabscreen.exe`** (tek dosya, yaninda DLL yok; OpenH264
icine gomulu). `target\release\tabscreen.exe` de ayni dosyadir.

## Calistirma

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

### Giriste otomatik baslatma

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

## Ikinci ekran (aynalama degil)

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

### Tam panel (1280x800)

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

### Secenekler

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

## Tablet uygulamasi (TabScreen.apk)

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
- **Genislik / Yukseklik**: 1280 / 800 (varsayilan, tam panel 1:1). 720'ye
  dusurursen tek dilim + olcekleme olur, daha az VPU yuku. Yukseklik 0 = PC'nin
  orani korunur.
- **Dokunmatik = PC'ye bagla**: varsayilan **acik**. Tek parmak = gercek
  dokunmatik (tik + surukleme), basili tutma = Windows'un sag tik menusu, iki
  parmak = ikinci gercek kontak (uygulamanin destekledigi kadar kaydirma/pinch).
  Klasik pencerelerde jest sirasinda PC imleci parmagin altina gelir, birakinca
  eski yerine doner (ayrinti: **Dokunmatik** bolumu).
- **FPS**: 30 (varsayilan). 720p tek dilimde en fazla 40; 800p'de goruntu iki
  dilime bolundugu icin uygulama ve sunucu 30'a sabitler. Daha yuksegi zorlarsan
  iki yari birbirinden kopar (biri ileride, digeri geride) ve goruntu bozulur.
- **Mbit/s**: 16 iyi baslangic (detay icin QP siniri var). Takilma varsa 10'a dus.
- **Port**: PC tarafindaki `--port` ile ayni olmali (varsayilan 8099).
- **Baglan**: tam ekran, ekran kapanmaz, immersive mod.

Tum alanlar `SharedPreferences`'a kaydedilir, uygulama bir dahaki acilista
hatirlar.

## Tarayici (yalnizca yeni cihazlar)

Uygulama kurmak istemezsen Chrome'da `http://<PC-IP>:8099/` ac ve **Baslat**'a
dokun. Bu yol WebCodecs (Chrome 94+) ister; Alcatel 8082'nin WebView'i 70'te
kaldigi icin **bu tablette calismaz**, APK kullan. Ayarlar URL'den verilebilir:

```
http://192.168.1.104:8099/?w=1280&h=720&fps=30&bitrate=10000000
```

Tarayici yolu tek codec oldugu icin yalnizca tek dilim gosterir; tam 1280x800
icin APK kullan.

## Dokunmatik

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
(Paint, Explorer, Notepad) kontak sirasinda imleci parmaga tasir; parmak kalkinca
sunucu imleci onceki konumuna geri koyar. Dokunmatigi destekleyen uygulamalarda
(Chrome/Edge, Ayarlar, UWP) imlec hic oynamaz. Imleci her ornekte geri cekmek
denendi: suruklenen uygulamaya sahte `WM_MOUSEMOVE` uretiyor ve Paint'te zikzak
cizgi biraktigi icin kaldirildi.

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

## Olcumler (Ryzen 7 5700X, sanal ekran 1280x800 -> 1280x800 @ 30, iki dilim)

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

## Sinirlar / sonraki adimlar

- **Ikinci masaustu** icin `tools\vdd-install.ps1` ile kurulan sanal ekran
  kullanilir; surucu yoksa birincil ekran aynalanir.
- **Fps tavani**: 720p'de tek codec 40 fps tasiyor (55'te MTK cozucusu kilitlenir);
  800p'de iki codec paylasimli VPU'da 30 fps'te kararli. Sunucu `fps` degerini
  buna gore kirpar.
- Klavye girisi yok (henuz). Ses yok.
- Encoder yazilim tabanli (OpenH264). NVENC eklenirse CPU daha da duser.
- Tablet cok zayifsa `--width 960 --height 600 --fps 30 --bitrate 4000000`
  (dilim gerekmez, tek codec).

## USB ile test (en dusuk gecikme)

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

## /raw protokolu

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

## Sorun giderme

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
  tek kare olarak gonderilir ve 800p 30 fps'e sabitlenir. Eski `tabscreen.exe` veya
  eski APK ile bu duzelmez; ikisini de guncelle (`cargo build --release` +
  `android\build.ps1`).
- **Arada yarim saniye donma (800p)**: iki codec ayni VPU'yu paylasiyor. Bekci
  yalnizca takilan dilimi yeniden kurar ve IDR ister; acilista 2.5 s tolerans
  vardir. Sik oluyorsa `--height 720` (tek codec) kullan.
- **Ekran gelmiyor / "dec=0"**: codec baslamadi. 800p'de `fps` 30'da, 720p'de
  40'ta kal. Bekci 700-900 ms sonra keyframe ister, gerekirse cozucuyu yeniden kurar.
- **Alt/ust dilim kaymasi**: eski APK olabilir; `android\build.ps1` ile yeniden
  derleyip kur (paket iki dilimi esit agirlikla dizer).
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
  fareye terfi ettirir; kontak sirasinda imlec parmagin altina gelir, parmak
  kalkinca eski yerine doner. Dokunmatik destekli uygulamalarda (Chrome/Edge,
  Ayarlar, UWP) imlec hic oynamaz. Sunucu gunlugu `touch : imlec X,Y geri X,Y`
  satiriyla bunu gosterir (`TABSCREEN_TOUCH_DEBUG=1`). Imlec hic donmuyorsa surum
  eski olabilir.
- **Iki parmak kaydirmiyor**: uygulama gercek kontagi desteklemiyor olabilir
  (klasik Win32). Kontak yine gonderilir; kaydirma yerine uygulamanin kendi
  kaydirma cubugunu kullan.
- **Tekerlek calismiyor**: tekerlek yalnizca yedek (UIPI) yolda kullanilir; ana
  yol gercek kontak oldugu icin kaydirma uygulamanin kendi davranisidir. Uygulama
  iki parmagi desteklemiyorsa kaydirma cubugunu kullan.

## Lisans

MIT — bkz. [LICENSE](LICENSE). Copyright (c) 2026 Eymen Akcan.

Gomulu bilesenler: OpenH264 (BSD, Cisco), IddCx ornek surucusunden turetilen
VDD bilesenleri kendi lisanslarina tabidir (`C:\ProgramData\screen-vdd`).

