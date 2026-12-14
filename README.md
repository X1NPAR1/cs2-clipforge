<p align="center">
  <img src="public/brand/logo-dark.png" alt="CS2 ClipForge" width="360">
</p>

<p align="center">
  <b>Automated CS2 highlight & multi-POV clip generator</b><br>
  <b>Otomatik CS2 highlight ve çoklu POV klip oluşturucu</b>
</p>

<p align="center">
  <a href="https://github.com/X1NPAR1/cs2-clipforge/releases/latest"><img alt="Download" src="https://img.shields.io/github/v/release/X1NPAR1/cs2-clipforge?label=download&color=7C4DFF"></a>
  <img alt="Windows" src="https://img.shields.io/badge/platform-Windows%2010%2F11-111">
  <a href="LICENSE"><img alt="MIT" src="https://img.shields.io/badge/license-MIT-111"></a>
</p>

<p align="center">
  <a href="#english">🇬🇧 English</a> · <a href="#türkçe">🇹🇷 Türkçe</a>
</p>

<p align="center"><img src="docs/screenshots/home-dark.png" alt="ClipForge home screen" width="100%"></p>

## Screenshots / Ekran görüntüleri

| Broadcast HUD · Yayın HUD'u | Round won · Raunt sonu |
|---|---|
| ![Broadcast HUD](docs/screenshots/broadcast-hud.png) | ![Round won](docs/screenshots/broadcast-hud-round.png) |

| Match library & scoreboard · Maç kütüphanesi ve skor tablosu | Detailed stats · Detaylı istatistikler |
|---|---|
| ![Matches](docs/screenshots/matches-dark.png) | ![Stats](docs/screenshots/stats-dark.png) |

| Montage editor · Montaj düzenleyici | Clip library · Klip kütüphanesi |
|---|---|
| ![Montage](docs/screenshots/montage-dark.png) | ![Clips](docs/screenshots/clips-dark.png) |

| Match recap · Maç özeti | Light theme · Açık tema |
|---|---|
| ![Recap](docs/screenshots/recap-dark.png) | ![Light](docs/screenshots/home-light.png) |

| Settings · Ayarlar | Türkçe arayüz |
|---|---|
| ![Settings](docs/screenshots/settings-dark.png) | ![Turkish](docs/screenshots/home-tr.png) |

---

<a id="english"></a>

# 🇬🇧 English

Turn a Counter-Strike 2 demo into finished clips: your POV, the POV of every enemy you killed, a whole-match recap, or a full frag movie.

## What it does

1. **Import** a CS2 `.dem`: drag & drop, HLTV, **FACEIT**, or straight from your **Steam match history** (Premier / Competitive / Wingman). Parsing takes about a second.
2. **Pick any player** in the match. You are preselected when your SteamID is set; otherwise the top fragger is.
3. **Review the clip plan.** Every detected moment is listed (2K–ACE, clutches, wallbangs, no-scopes, through-smoke, entry kills, trades) and can be ticked on or off individually.
4. **Start clipping.** ClipForge records each moment frame-exact from the player's first-person view, plus the matching **enemy POVs** of the victims, and validates every file (duration, resolution, black frames). CS2 can run **in the background** while you keep using your PC.
5. **Edit.** Trim clips, or build a **frag movie** in the montage editor.

## Features

| | |
|---|---|
| 📺 **Broadcast HUD** | Optional e-sports overlay in every mode: minimap (from your CS2 install), score bar with round/bomb timer and "round won" banner, players alive, both team panels (HP, armour, money, weapons, utility, kit) and the watched player's box with photo, flag, K/A/D/ADR and ammo |
| 🎥 **Full match (broadcast director)** | Records every round with automatic camera cuts to the player about to act; finishes with a 7 s fade and the e-sports ending scenes |
| 🌍 **Logos, photos, flags** | From the HLTV match page (opened in an in-app window), FACEIT nicknames/countries, or the Steam profile country |
| 🩻 **X-ray** | Spectator X-ray on or off while recording |
| 🎯 **Multi-POV clips** | Killer POV plus each victim's POV, aligned to the same kills |
| 🧑‍🤝‍🧑 **Any player** | Clip yourself, a teammate or a pro from any demo |
| 🎬 **Match recap** | Every round and every player: kills, plants and defuses from the acting POV. Dead time is skipped and everything is joined into one video |
| ✂️ **Montage editor** | Timeline, per-clip in/out, slow motion, 16 transitions, music with a selectable range (e.g. 2:31–4:54) and fade in/out, temperature and saturation controls, colour looks, cinematic bars, title card, one-click *frag movie* preset |
| 📐 **Export quality** | 144p up to 4K, 30 to 240 fps, H.264/H.265, GPU encoders (NVENC/AMF/QSV) |
| 🌙 **Background recording** | CS2 stays behind your windows and muted on your speakers; only CS2's own picture and sound end up in the clip |
| 📊 **Detailed stats** | Rating 1.0, K/D/A, ADR, KAST, HS%, entries, trades, multi-kills, clutches, utility damage, flashes, plants/defuses; sortable per team. Coloured scoreboard with Steam avatars and half scores |
| 🔗 **FACEIT & Steam** | List your FACEIT matches or your Steam Game history and download + import a demo in one click |
| 🖥️ **HUD control** | Clean footage without HUD; kill feed hidden, normal or **persistent**, optionally only the highlighted player's kills |
| 🛡️ **Your settings stay yours** | Your CS2 config is backed up before recording and restored afterwards, so the game opens with your own settings |
| 🗺️ **Map art** | Read at runtime from *your* CS2 install; no Valve assets are shipped |
| 🌐 **English / Türkçe** | Switch in Settings |
| 🔄 **Auto-update** | Checks GitHub Releases on every launch; updates are signature-verified |

## Install

1. Download **`CS2.ClipForge_x.y.z_x64-setup.exe`** from the [latest release](https://github.com/X1NPAR1/cs2-clipforge/releases/latest) and run it. It installs per user, so no admin rights are needed.
2. On first start, open **Settings → CS2 & tools** and click **Install tools**. This downloads [HLAE](https://github.com/advancedfx/advancedfx) and [FFmpeg](https://github.com/BtbN/FFmpeg-Builds) from their official GitHub releases.
3. Optionally, enter your SteamID64 in Settings so you are preselected in every match.

New versions install themselves: on launch the app checks this repository's releases and offers *Install and restart*.

## Steam match history

Go to **Integrations → Steam → Sign in with Steam** and sign in on Steam's own page. ClipForge never sees your password. Your Premier, Competitive and Wingman matches are then listed with their GOTV replays. Click **Download & import** and the match is ready to clip. Valve keeps these replays for only a few weeks.

## Is it VAC-safe?

Recording never touches online play:

- CS2 runs as a **separate, offline instance** with `-insecure`. In this mode it cannot join VAC-secured servers. The code refuses to build a launch command without `-insecure` or with any `connect`, and tests enforce this.
- ClipForge **refuses to start while CS2 is already running**, so it never injects into your normal game session.
- Every recording **backs up your CS2 settings first and restores them afterwards** (convars, binds, crosshair, video settings). If the app crashes mid-recording, the backup is restored before the next recording starts.

See [docs/adr/0003-capture-hlae.md](docs/adr/0003-capture-hlae.md) and [docs/LIMITATIONS.md](docs/LIMITATIONS.md).

## Requirements

- Windows 10/11 x64
- Counter-Strike 2, installed through Steam
- About 2 GB of free disk space for tools and clips
- A GPU encoder (NVENC/AMF/QSV) is used when available

## Build from source

```bash
npm ci
npm run tauri dev        # run
cd src-tauri && cargo t  # Rust tests
npm run tauri build      # NSIS installer in src-tauri/target/release/bundle/nsis
```

Stack: Tauri 2 (Rust) · React 19 + TypeScript + Tailwind · SQLite · [demoparser2](https://github.com/LaihoE/demoparser) · HLAE · FFmpeg. Architecture decisions are recorded in [docs/adr](docs/adr).

## Credits & legal

ClipForge is not affiliated with or endorsed by Valve. Counter-Strike and CS2 are trademarks of Valve Corporation. Map previews are read from your local game files and never redistributed. HLAE (MIT) and FFmpeg (GPL builds) are downloaded from their official releases at your request and are not bundled. Licensed under the [MIT License](LICENSE).

---

<a id="türkçe"></a>

# 🇹🇷 Türkçe

Bir Counter-Strike 2 demosunu hazır kliplere dönüştürür: senin POV'un, öldürdüğün her rakibin POV'u, tüm maçın özeti ya da tam bir frag movie.

## Ne yapar?

1. **Demoyu içe aktar:** sürükle-bırak, HLTV, **FACEIT** ya da doğrudan **Steam maç geçmişinden** (Premier / Rekabetçi / Yoldaş). Ayrıştırma yaklaşık bir saniye sürer.
2. **Maçtaki herhangi bir oyuncuyu seç.** SteamID'n ayarlıysa sen, değilse en çok kill alan oyuncu otomatik seçilir.
3. **Klip planını incele.** Tespit edilen her an listelenir (2K–ACE, clutch, wallbang, no-scope, smoke içinden, entry, trade); her birini tek tek açıp kapatabilirsin.
4. **Klip almaya başla.** ClipForge her anı oyuncunun birinci şahıs görüşünden kare kare kaydeder; kurbanların **rakip POV'larını** da kaydeder ve her dosyayı doğrular (süre, çözünürlük, siyah kare). İstersen CS2 **arka planda** çalışır, sen bilgisayarını kullanmaya devam edersin.
5. **Düzenle.** Klipleri kırp ya da montaj düzenleyicide **frag movie** hazırla.

## Özellikler

| | |
|---|---|
| 📺 **Yayın HUD'u** | Her modda açılıp kapatılabilen e-spor arayüzü: mini harita (CS2 kurulumundan), raunt/bomba sayaçlı skor çubuğu ve "roundu kazandı" bandı, hayatta olanlar, iki takım paneli (can, zırh, para, silahlar, bombalar, kit) ve izlenen oyuncu kutusu (fotoğraf, bayrak, K/A/D/ADR, mermi) |
| 🎥 **Tam maç (yayın rejisi)** | Her raundu, aksiyona girecek oyuncuya otomatik kamera geçişleriyle kaydeder; 7 sn kararma ve e-spor bitiş sahneleriyle biter |
| 🌍 **Logo, fotoğraf, bayrak** | HLTV maç sayfasından (uygulama içi pencere), FACEIT nick/ülke ya da Steam profil ülkesi |
| 🩻 **X-ray** | Kayıt sırasında izleyici X-ray'i açık/kapalı |
| 🎯 **Çoklu POV klipler** | Öldürenin POV'u ve aynı kill'lere hizalanmış her kurbanın POV'u |
| 🧑‍🤝‍🧑 **Her oyuncu** | Kendini, takım arkadaşını ya da herhangi bir demodaki bir profesyoneli klipleyebilirsin |
| 🎬 **Maç özeti** | Her raunt, her oyuncu: kill, bomba kurma ve imha anları, olayı yapan oyuncunun POV'undan. Boş anlar atlanır, hepsi tek videoda birleşir |
| ✂️ **Montaj düzenleyici** | Zaman çizelgesi, klip başına giriş/çıkış, ağır çekim, 16 geçiş efekti, müzikte aralık seçimi (örn. 2:31–4:54) ve fade in/out, sıcaklık ve doygunluk ayarı, renk stilleri, sinematik bantlar, başlık kartı, tek tıkla *frag movie* hazır ayarı |
| 📐 **Dışa aktarma kalitesi** | 144p'den 4K'ya, 30'dan 240 fps'ye; H.264/H.265, GPU kodlayıcılar (NVENC/AMF/QSV) |
| 🌙 **Arka planda kayıt** | CS2 pencerelerinin arkasında kalır ve hoparlörde sessizdir; klibe yalnızca CS2'nin kendi görüntüsü ve sesi girer |
| 📊 **Detaylı istatistik** | Rating 1.0, K/D/A, ADR, KAST, HS%, entry, trade, çoklu kill, clutch, utility hasarı, flash, bomba kurma/imha; takım içinde sıralanabilir. Steam avatarlı, devre skorlu renkli skor tablosu |
| 🔗 **FACEIT ve Steam** | FACEIT maçlarını ya da Steam oyun geçmişini listele; demoyu tek tıkla indir ve içe aktar |
| 🖥️ **HUD kontrolü** | HUD'suz temiz görüntü; killfeed gizli, normal ya da **kalıcı**, istersen yalnızca seçilen oyuncunun kill'leri |
| 🛡️ **Ayarların korunur** | CS2 ayarların kayıttan önce yedeklenir, sonra geri yüklenir; oyunu açtığında kendi ayarlarınla devam edersin |
| 🗺️ **Harita görselleri** | Çalışırken *senin* CS2 kurulumundan okunur; Valve dosyası dağıtılmaz |
| 🌐 **Türkçe / English** | Ayarlar'dan değiştirilir |
| 🔄 **Otomatik güncelleme** | Her açılışta GitHub Releases kontrol edilir; güncellemelerin imzası doğrulanır |

## Kurulum

1. [Son sürümden](https://github.com/X1NPAR1/cs2-clipforge/releases/latest) **`CS2.ClipForge_x.y.z_x64-setup.exe`** dosyasını indirip çalıştır. Kullanıcı bazında kurulur, yönetici izni gerekmez.
2. İlk açılışta **Ayarlar → CS2 ve araçlar** bölümünde **Araçları kur**'a tıkla. Bu adım [HLAE](https://github.com/advancedfx/advancedfx) ve [FFmpeg](https://github.com/BtbN/FFmpeg-Builds) araçlarını resmi GitHub sürümlerinden indirir.
3. İstersen Ayarlar'a SteamID64'ünü gir; her maçta otomatik olarak sen seçilirsin.

Yeni sürümler kendiliğinden kurulur: uygulama açılışta bu reponun sürümlerini kontrol eder ve *Kur ve yeniden başlat* seçeneğini sunar.

## Steam maç geçmişi

**Entegrasyonlar → Steam → Steam ile giriş yap** yolunu izleyip Steam'in kendi sayfasında giriş yap. ClipForge şifreni asla görmez. Ardından Premier, Rekabetçi ve Yoldaş maçların GOTV kayıtlarıyla listelenir. **İndir ve içe aktar**'a tıkladığında maç klip almaya hazır olur. Valve bu kayıtları yalnızca birkaç hafta saklar.

## VAC açısından güvenli mi?

Kayıt sırasında çevrimiçi oyuna hiç dokunulmaz:

- CS2, `-insecure` parametresiyle **ayrı ve çevrimdışı bir oturum** olarak açılır. Bu modda VAC korumalı sunuculara bağlanılamaz. Kod, `-insecure` içermeyen ya da `connect` içeren bir başlatma komutu oluşturmayı reddeder ve bu testlerle zorunlu tutulur.
- ClipForge, **CS2 zaten açıkken kayda başlamaz**; böylece normal oyun oturumuna asla müdahale etmez.
- Her kayıtta **CS2 ayarların önce yedeklenir, kayıttan sonra geri yüklenir** (konsol değişkenleri, tuş atamaları, crosshair, görüntü ayarları). Uygulama kayıt sırasında çökerse, yedek bir sonraki kayıttan önce geri yüklenir.

Ayrıntılar için [docs/adr/0003-capture-hlae.md](docs/adr/0003-capture-hlae.md) ve [docs/LIMITATIONS.md](docs/LIMITATIONS.md) dosyalarına bakabilirsin.

## Gereksinimler

- Windows 10/11 x64
- Steam üzerinden kurulu Counter-Strike 2
- Araçlar ve klipler için yaklaşık 2 GB boş disk alanı
- Varsa GPU kodlayıcı (NVENC/AMF/QSV) kullanılır

## Kaynaktan derleme

```bash
npm ci
npm run tauri dev        # çalıştır
cd src-tauri && cargo t  # Rust testleri
npm run tauri build      # NSIS kurulum dosyası: src-tauri/target/release/bundle/nsis
```

Altyapı: Tauri 2 (Rust) · React 19 + TypeScript + Tailwind · SQLite · [demoparser2](https://github.com/LaihoE/demoparser) · HLAE · FFmpeg. Mimari kararlar [docs/adr](docs/adr) klasöründe kayıtlıdır.

## Haklar ve yasal bilgi

ClipForge'un Valve ile bir bağlantısı yoktur ve Valve tarafından onaylanmamıştır. Counter-Strike ve CS2, Valve Corporation'ın ticari markalarıdır. Harita önizlemeleri senin yerel oyun dosyalarından okunur ve asla yeniden dağıtılmaz. HLAE (MIT) ve FFmpeg (GPL derlemeleri), isteğin üzerine resmi sürümlerinden indirilir ve uygulamayla birlikte dağıtılmaz. [MIT Lisansı](LICENSE) ile lisanslanmıştır.
