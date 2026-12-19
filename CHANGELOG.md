# Changelog

## 1.0.0 - 2026-12-17

Ilk surum.

- Rust PC sunucusu: DXGI Desktop Duplication, iki dilimli H.264 (OpenH264,
  dilimler paralel kodlanir), WebSocket `/stream` ve ham TCP `/raw` yayinlari.
- Windows ikinci ekran (VDD) yalnizca istemci bagliyken takili kalir.
- Tablet uygulamasi (Android 8+, armv7): MediaCodec x2, tek GL yuzeyinde
  birlestirilir, 800p'de 1:1 goruntu.
- Gercek dokunmatik enjeksiyonu (`InjectTouchInput`), tek/iki parmak; PC imleci
  parmagi takip etmez.
- Wi-Fi kesfi (UDP 8100) ve USB kablo destegi (`adb reverse` + dogrudan baglanti).
- Giriste otomatik baslatma (`tools\install-autostart.ps1`).
- Tarayici istemcisi (WebCodecs destekli yeni cihazlar icin).
- 800p'de 30 fps, tek dilimde 40 fps tavan.
