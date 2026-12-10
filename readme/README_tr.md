<div align="center">

  <a href="https://enesehs.dev/konvert">
    <img src="../assets/hero_compressed.webp" alt="Konvert Banner" width="100%" />
  </a>

  <h1>Konvert</h1>

  <p>
    <b>Linux için hızlı, çevrimdışı, sağ tık dosya dönüştürücü ve optimize edici.</b><br>
    Dolphin, Nemo, Thunar, Nautilus ve terminal üzerinden çalışır.
  </p>

  <a href="https://enesehs.dev/konvert">
    <img src="https://img.shields.io/badge/Etkileşimli_Demo_ve_SSS-enesehs.dev%2Fkonvert-007ebf?style=for-the-badge&logo=googlechrome&logoColor=white&labelColor=1a1a2e" alt="Etkileşimli Demo ve SSS" />
  </a>

  <br><br>

  [![CI](https://img.shields.io/github/actions/workflow/status/enesehs/konvert/build.yml?branch=main&style=for-the-badge&logo=githubactions&logoColor=white&label=CI)](https://github.com/enesehs/konvert/actions/workflows/build.yml)
  [![GitHub Release](https://img.shields.io/github/v/release/enesehs/konvert?style=for-the-badge&logo=github&color=3daee9)](https://github.com/enesehs/konvert/releases)
  [![AUR](https://img.shields.io/aur/version/konvert-bin?style=for-the-badge&logo=archlinux&color=1793d1)](https://aur.archlinux.org/packages/konvert-bin)
  [![Lisans](https://img.shields.io/badge/Lisans-GPL--3.0--or--later-2ecc71?style=for-the-badge)](https://www.gnu.org/licenses/gpl-3.0.html)
  [![Architecture diagram](https://gitdiagram.com/diagram-badge.svg)](https://gitdiagram.com/enesehs/konvert?utm_source=readme&utm_medium=badge)
  [![Ask DeepWiki](https://deepwiki.com/badge.svg)](https://deepwiki.com/enesehs/konvert)

  <br>

  [English](../README.md) • **Türkçe**

  <p align="center">
    <a href="#hızlı-başlangıç">Hızlı Başlangıç</a> •
    <a href="#neden-konvert">Neden Konvert?</a> •
    <a href="#performans-ve-kıyaslama">Performans</a> •
    <a href="#ekran-görüntüleri">Ekran Görüntüleri</a> •
    <a href="#özellikler">Özellikler</a> •
    <a href="#kurulum">Kurulum</a> •
    <a href="#cli-kullanımı">CLI Kullanımı</a> •
    <a href="#desteklenen-formatlar">Formatlar</a> •
    <a href="#mimari">Mimari</a> •
    <a href="#güvenlik">Güvenlik</a>
  </p>

</div>

---

## Hızlı Başlangıç

Saniyeler içinde kullanmaya başlayın:

```bash
# 1. Kurulum (Arch AUR veya GitHub Releases üzerinden .deb / .rpm / AppImage)
yay -S konvert-bin

# 2. Herhangi bir dosyayı anında dönüştürün veya optimize edin (CLI veya sağ tık ile)
konvert -t webp gorsel.png

# 3. Yerel Qt6 ve Breeze ayarlar panelini açın
konvert
```

---

## Neden Konvert?

Gizli dosyalarınızı çevrimiçi dönüştürücü sitelerine yüklemekten, tarayıcı sekmeleriyle uğraşmaktan veya hantal Electron uygulamalarının açılmasını beklemekten sıkıldınız mı?

* <img src="icons/konvert-shield.svg" width="16" height="16" align="absmiddle" /> **Sıfır Telemetri & %100 Gizlilik:** Her bir bayt yalnızca yerel donanımınızda işlenir; tüm dönüştürmeler sıfır telemetri ile %100 çevrimdışı çalışır (ağ bağlantısı yalnızca kullanıcı açıkça `--check-update` çalıştırırsa kurulur).
* <img src="icons/konvert-layers.svg" width="16" height="16" align="absmiddle" /> **Yerel Sağ Tık Menüleri:** **KDE Dolphin**, **Cinnamon Nemo**, **XFCE Thunar** ve **GNOME Nautilus** üzerinde doğrudan sağ tıklayarak dönüştürün.
* <img src="icons/konvert-zap.svg" width="16" height="16" align="absmiddle" /> **Yerel Paralel Orkestratör:** Boşta 0 MB arka plan servisi ve ~25 MB taban RSS ile çok çekirdekli Rust + Rayon toplu işleme (`--jobs`).
* <img src="icons/konvert-compress.svg" width="16" height="16" align="absmiddle" /> **Matematiksel Hedef Boyutlandırma:** Videoları (iki geçişli H.264/AAC `.mp4`) ve görselleri ikili MiB sınırlarına (Discord 20 MiB, E-posta 25 MiB veya özel `--target-size`) otomatik sığdırın.
* <img src="icons/konvert-monitor.svg" width="16" height="16" align="absmiddle" /> **Canlı D-Bus İlerleme Bildirimleri:** Masaüstü bildirim merkezinizde dinamik animasyonlu ilerleme çubuğu ve anlık kalan süre (ETA) tahmini.
* <img src="icons/konvert-scaling.svg" width="16" height="16" align="absmiddle" /> **Görsel Geçmiş ve Tasarruf Takibi:** Toplam disk alanı tasarrufunu izleyin, 80×80 küçük resim önizlemelerine bakın ve dosyaları tek tıkla açın.

<img src="icons/konvert-globe.svg" width="16" height="16" align="absmiddle" /> *Kapsamlı etkileşimli karşılaştırma ve detaylar için: [enesehs.dev/konvert](https://enesehs.dev/konvert).*

---

## Performans ve Kıyaslama

AMD Ryzen 7 7800X3D (8 çekirdek / 16 iş parçacığı) üzerinde [`scripts/benchmark.py`](../scripts/benchmark.py) ile ölçülmüştür.

### Paralel Toplu İşleme ve Hızlanma (12.7 MB 4K `3840x2160` PNG)

| İşlem | Kip / Ayar | Çıktı Boyutu | Disk Tasarrufu | Yalın Araç (Tek Dosya) | Konvert (Tek Dosya) | Konvert (Rayon `-j 8` ×50) |
|---|---|---|---|---|---|---|
| **JPEG XL (`.jxl`)** | `--lossless` | 12.4 MB | **%2.4** | 1.02 sn (`cjxl`) | 1.02 sn | **43.89 sn** (Seri `cjxl`'e göre ~1.2×) |
| **WebP (`.webp`)** | `-q 85` | 849.2 KB | **%93.5** | 604 ms (`magick`) | 600 ms | **4.62 sn** (Seri `magick`'e göre ~6.5×) |
| **JPEG (`.jpg`)** | `-q 90` | 2.2 MB | **%82.3** | 194 ms (`magick`) | **187 ms** (`image-rs`) | **1.52 sn** (Seriye göre ~6.2×) |
| **Unix Boru Hattı (`-`)** | Stdin -> Stdout (1080p) | Akış | — | — | **152 ms** gecikme | — |

- **Doğrudan Yerel Orkestrasyon:** JPEG çıktıları harici süreç açmadan bellekte Rust `image-rs` (`JpegEncoder`) ile işlenir. WebP, JXL, video, ses ve belgelerde kabuk sarmalayıcı olmadan POSIX `exec` ile yerel araçlar (`magick`, `cjxl`, `ffmpeg`, `gs`) çağrılır. 50 dosyada Rayon (`-j 8`), tek iş parçacıklı kodlayıcılarda ~6.2–6.5× hızlanma sağlar (`cjxl` dahili çoklu iş parçacığı kullanır).
- **Düşük Bellek İzi:** Rust çekirdek süreci için ~24–28 MB taban RSS (Electron/JVM yok). 4K video veya büyük PDF işlemlerindeki tepe bellek kullanımını FFmpeg ve Ghostscript alt süreçleri belirler.

### Kalite ve Sadakat (1080p Referans Medya)

#### Görsel Kalite

| Format / Profil | Çıktı Boyutu | Disk Tasarrufu | Süre | PSNR (dB) | SSIM |
|---|---|---|---|---|---|
| **WebP (`-q 85`)** | 70.6 KB | **%97.3** | 128.8 ms | 37.67 dB | **0.9985** |
| **JPEG XL (`.jxl`)** | 72.7 KB | **%97.3** | 140.8 ms | 40.14 dB | **0.9984** |
| **AVIF (`-q 80`)** | 35.4 KB | **%98.7** | 1106.6 ms | 42.31 dB | **0.9983** |
| **JPEG (`-q 90`)** | 212.2 KB | **%92.0** | 54.9 ms | 42.67 dB | **0.9989** |
| **WebP (`--lossless`)** | 820.5 KB | **%69.1** | 49.7 ms | 61.59 dB | **1.0000** |

#### Video, Ses ve Belge Sadakati

| Hedef / Profil | Referans | Çıktı Boyutu | Disk Tasarrufu | Kalite Metriği |
|---|---|---|---|---|
| **Discord 8MB Profili** | 1080p MP4 (20.6 MB) | 6.98 MB | **%66.1** | **40.05 dB PSNR** / **0.9906 SSIM** |
| **MP3 (320 kbps)** | 48 kHz WAV (375 KB) | 158.5 KB | **%57.7** | **74.18 dB SNR** |
| **MP3 (192 kbps)** | 48 kHz WAV (375 KB) | 95.1 KB | **%74.6** | **30.46 dB SNR** |
| **FLAC Ses** | 48 kHz WAV (375 KB) | 97.2 KB | **%74.1** | **Kayıpsız (Tam Eşleşme)** |
| **DOCX -> TXT** | `source_doc.docx` | 682 B | — | **%100 Kelime / Karakter Doğruluğu** |
| **UDF (UYAP) -> TXT** | `source_court.udf` | 519 B | — | **%100 Kelime / Karakter Doğruluğu** |

*Hız ölçümlerini yerel ortamınızda dilediğiniz an `python3 scripts/benchmark.py` ile tekrarlayabilirsiniz.*

---

## Ekran Görüntüleri

<div align="center">
  <sub><b>Masaüstü Sağ Tık Bağlam Menüsü Entegrasyonu</b></sub><br>
  <a href="../assets/screenshots/screenshot_context_menu_compressed.webp">
    <img src="../assets/screenshots/screenshot_context_menu_compressed.webp" alt="Masaüstü Sağ Tık Bağlam Menüsü Entegrasyonu" width="90%" />
  </a>
</div>

<br>

<table align="center" width="100%">
  <tr>
    <td width="33.3%" align="center" valign="top">
      <sub><b>Görsel Dönüştürme ve Profiller</b></sub><br>
      <a href="../assets/screenshots/screenshot_conver_image_compressed.webp">
        <img src="../assets/screenshots/screenshot_conver_image_compressed.webp" alt="Görsel Dönüştürme Arayüzü" width="100%" />
      </a>
    </td>
    <td width="33.3%" align="center" valign="top">
      <sub><b>Video Dönüştürme ve Hazır Ayarlar</b></sub><br>
      <a href="../assets/screenshots/screenshot_convert_video_compressed.webp">
        <img src="../assets/screenshots/screenshot_convert_video_compressed.webp" alt="Video Dönüştürme Arayüzü" width="100%" />
      </a>
    </td>
    <td width="33.3%" align="center" valign="top">
      <sub><b>Qt6 & Breeze Ayarlar</b></sub><br>
      <a href="../assets/screenshots/screenshot_settings_compressed.webp">
        <img src="../assets/screenshots/screenshot_settings_compressed.webp" alt="Ayarlar Arayüzü" width="100%" />
      </a>
    </td>
  </tr>
</table>

<table align="center" width="100%">
  <tr>
    <td width="50%" align="center" valign="top">
      <sub><b>Dönüşüm Geçmişi ve Tasarruf Paneli</b></sub><br>
      <a href="../assets/screenshots/screenshot_history_compressed.webp">
        <img src="../assets/screenshots/screenshot_history_compressed.webp" alt="Geçmiş Paneli" width="100%" />
      </a>
    </td>
    <td width="50%" align="center" valign="top">
      <sub><b>KDE Geliştirici Hakkında İletişim Kutusu</b></sub><br>
      <a href="../assets/screenshots/screenshot_about_compressed.webp">
        <img src="../assets/screenshots/screenshot_about_compressed.webp" alt="Hakkında Penceresi" width="100%" />
      </a>
    </td>
  </tr>
</table>

---

## Özellikler

| Özellik | Açıklama |
|---|---|
| <img src="icons/konvert-layers.svg" width="16" height="16" align="absmiddle" /> **Çoklu Masaüstü Desteği** | Dolphin, Nemo, Thunar ve Nautilus için MIME türü kirliliği yaratmayan Fotoğraf, Video, Müzik ve Belge bağlam eylemleri. |
| <img src="icons/konvert-zap.svg" width="16" height="16" align="absmiddle" /> **Paralel Yerel Orkestratör** | Yapılandırılabilir iş parçacığı bütçeleri (`--jobs`), doğrudan POSIX `exec` işlem hatları ve LTO optimizasyonlu ikili dosya ile paralel toplu işleme. |
| <img src="icons/konvert-compress.svg" width="16" height="16" align="absmiddle" /> **Hazır ve Özel Profiller** | Yerleşik profiller (`web`, `balanced`, `archive`, `lossless`) ve `config.toml` dosyasına kaydedilen özel profil yönetimi (`--save-profile <isim>`). |
| <img src="icons/konvert-terminal.svg" width="16" height="16" align="absmiddle" /> **Unix Boru Hattı Akışı (`-`)** | Kabuk boru hatları (pipeline) için otomatik sihirli bayt format tespiti ile doğrudan stdin/stdout akış desteği. |
| <img src="icons/konvert-shield.svg" width="16" height="16" align="absmiddle" /> **Atomik Veri Güvenliği** | Geçici `.part` dosyaları ile atomik yazma, çakışma koruması (`_2`, `_3`) ve isteğe bağlı `.bak` yedekleme (`--backup`). |
| <img src="icons/konvert-image.svg" width="16" height="16" align="absmiddle" /> **Yeni Nesil Görsel Formatları** | JPEG XL (`.jxl`), AVIF, QOI, WebP, HEIC, ICO, BMP, TIFF, GIF desteği ve `potrace` ile SVG vektörel izleme (yoksa otomatik bitmap gömme yedeği). |
| <img src="icons/konvert-document.svg" width="16" height="16" align="absmiddle" /> **Belge ve PDF Araçları** | Tablo ve başlıkları koruyan doğrudan UDF (UYAP) ve DOCX -> PDF/TXT dönüşümü ve çoklu görselden PDF birleştirme. |
| <img src="icons/konvert-globe.svg" width="16" height="16" align="absmiddle" /> **Çok Dilli (i18n) Destek** | Komut satırı, `--doctor` ve çekirdek hata mesajları 9 dilde yerelleştirilmiştir (`--lang <code>`: EN, TR, DE, FR, ES, IT, RU, ZH, JA); Qt6 Ayarlar arayüzü **6 dilde (EN, TR, DE, FR, ES, RU)** yerelleştirilmiş olup 9 dil seçimi sunar. |

---

## Kurulum

[![Paketleme durumu](https://repology.org/badge/vertical-allrepos/konvert.svg)](https://repology.org/project/konvert/versions)

### Yöntem 1: Arch Linux / AUR (Önerilen)

```bash
# Hazır derlenmiş ikili paket (en hızlı)
yay -S konvert-bin

# Veya kaynaktan derleyin
yay -S konvert

# (paru da aynı şekilde çalışır: paru -S konvert-bin)

# Veya PKGBUILD ile yerelden derleyin:
cd packaging
makepkg -si
```

### Yöntem 2: Debian / Ubuntu (`.deb` Paketi)

[GitHub Releases](https://github.com/enesehs/konvert/releases/latest) sayfasından `.deb` paketini indirin veya yerel olarak derleyin:

```bash
# İndirilen paketi kurun:
sudo dpkg -i konvert_*.deb
sudo apt-get install -f

# Veya depodan derleyin:
./packaging/build-deb.sh
```

### Yöntem 3: Fedora / openSUSE (`.rpm` Paketi)

[GitHub Releases](https://github.com/enesehs/konvert/releases/latest) sayfasından `.rpm` paketini indirin veya yerel olarak derleyin:

```bash
# Fedora / RHEL tabanlı:
sudo dnf install ./konvert-*.rpm

# openSUSE:
sudo zypper install ./konvert-*.rpm

# Veya depodan derleyin:
./packaging/build-rpm.sh
```

### Yöntem 4: Bağımsız AppImage

[Releases sayfasından](https://github.com/enesehs/konvert/releases/latest) en güncel `.AppImage` dosyasını indirin, çalıştırma izni verin ve başlatın:

```bash
chmod +x Konvert-*.AppImage
./Konvert-*.AppImage

# Veya AppImage paketini kendiniz derleyin:
./packaging/build-appimage.sh
```

### Yöntem 5: Flatpak (Flathub Manifesti)

```bash
flatpak-builder --user --install --force-clean build-dir packaging/io.github.enesehs.konvert.json
```

### Yöntem 6: Kaynaktan Yerel Derleme

```bash
git clone https://github.com/enesehs/konvert.git
cd konvert
./scripts/install.sh
```

### Alternatif: Betik Kurucu (Çalıştırmadan Önce Denetleyin)

Yukarıdaki paket formatlarının uygun olmadığı dağıtımlar için kurulum betiğini indirip inceleyebilir ve SHA-256 özetini doğruladıktan sonra çalıştırabilirsiniz. `enesehs.dev/konvert/install.sh` adresindeki betik doğrudan bu repodaki [`docs/public/install.sh`](../docs/public/install.sh) dosyasından yayınlanır (GitHub Release arşivini doğrular ve [`scripts/install.sh`](../scripts/install.sh) ile aynı kurulum adımlarını uygular):

```bash
curl -fsSL https://enesehs.dev/konvert/install.sh -o /tmp/install.sh
curl -fsSL https://enesehs.dev/konvert/install.sh.sha256 -o /tmp/install.sh.sha256
(cd /tmp && sha256sum -c install.sh.sha256)
less /tmp/install.sh
bash /tmp/install.sh
```

---

## CLI Kullanımı

Konvert, tam bayrak doğrulama ve korumaya sahip temiz ve öngörülebilir bir komut satırı arayüzü sunar:

```bash
# ── Hazır Profiller ve Boru Hattı ──────────────────────────────────────
konvert --profile web -t webp foto.png        # Web profilini uygula (%80 kalite, 150 DPI)
konvert --profile archive -t jpg foto.png      # Arşiv profili (%95 kalite, 600 DPI)
konvert --profile lossless -t webp foto.png   # Kayıpsız kodlama modu
konvert --list-profiles                        # Kullanılabilir hazır ve kullanıcı profillerini listele
cat foto.png | konvert -t webp - > cikti.webp # Stdin/stdout boru hattı üzerinden dönüştür

# ── Akıllı Hedef Boyut Sıkıştırma ──────────────────────────────────────
konvert -t discord_20mb video.mp4              # Videoyu matematiksel olarak 20 MB altına sıkıştır
konvert -t email_25mb video.mp4                # Videoyu 25 MB e-posta sınırına sıkıştır
konvert --target-size 15MB video.mp4           # Özel hedef boyut sınırı belirle

# ── Görsel Dönüştürme ve Optimizasyon ──────────────────────────────────
konvert -t webp -q 90 foto.png                 # Belirli kalite ayarı ile WebP dönüşümü
konvert -t jxl --lossless foto.png             # Kayıpsız JPEG XL dönüşümü
konvert -t jxl --naming append foto.png        # Orijinal uzantıyı koru (foto.png.jxl)
konvert -t avif foto.png                       # AVIF yeni nesil dönüşüm
konvert -t svg foto.png                        # Raster görseli SVG vektör konturlarına dönüştür
konvert -t resize_50 foto.png                  # Çözünürlüğü %50 küçült
konvert -t resize_1080p foto.jpg               # Full HD (1920x1080) sınırına sığdır
konvert -t strip-metadata foto.jpg             # EXIF, GPS ve sensör meta verilerini temizle
konvert --rotate 90 foto.jpg                   # Görseli saat yönünde döndür (90, 180 veya 270)
konvert --flip horizontal foto.png             # Görseli yatay veya dikey çevir
konvert --decode-qr bilet.png                  # QR kodu çevrimdışı çöz ve panoya kopyala

# ── Belge, PDF ve Altyazı Araçları ─────────────────────────────────────
konvert --merge-pdf s1.png s2.jpg s3.webp      # Birden çok görseli tek bir PDF olarak birleştir
konvert --split-pdf rapor.pdf                  # PDF'i sayfa başına ayrı dosyalara böl (<ad>_pages/)
konvert --pdf-pages 1-3,5,r1 rapor.pdf         # PDF sayfalarını ayıkla veya yeniden sırala
konvert -t pdf belge.udf                       # UDF (UYAP) belgesini doğrudan PDF'e çevir
konvert -t txt belge.docx                      # DOCX belgesinden biçimlendirilmiş metin ve tablo çıkar
konvert -t txt altyazi.srt                     # SRT/VTT altyazılarını temiz düz metne dönüştür

# ── Video ve Ses Araçları ──────────────────────────────────────────────
konvert -t gif video.mp4                        # Yüksek kaliteli iki geçişli paletli GIF üret
konvert -t 3gp video.mp4                        # Mobil uyumlu 3GP (H.264 baseline + AAC)
konvert -t extract-audio video.mp4              # Ses akışını MP3 olarak dışa aktar
konvert -t remove-audio video.mp4               # Videoyu kayıpsız sessize al (-c:v copy -an)
konvert --extract-frames video.mp4              # Video karelerini klasöre PNG olarak çıkar
konvert -t normalize podcast.mp3                # EBU R128 (-16 LUFS) ses yüksekliği normalleştirme
konvert -t audio-to-video sarki.mp3             # Sesten dalga formu görselleştirmeli MP4 video üret

# ── Karışık Medya, Toplu Kuyruk, İzleme Modu ve İş Kontrolü ────────────
konvert -t webp -j 4 *.png                     # 4 CPU çekirdeği ile paralel toplu dönüşüm
konvert --target-image webp --target-video mp4 --ignore-unsupported *  # Karışık seçimi türe göre yönlendir
konvert -t mp4 --hwaccel auto video.mkv        # GPU donanım hızlandırma (VA-API / NVENC)
konvert -r -t webp ./fotograflar               # Klasörleri özyinelemeli tara ve dönüştür
konvert --dry-run -t webp *.jpg                 # Çıktı yollarını ve çakışma planını önizle
konvert --backup -f -t png foto.jpg            # Otomatik .bak yedeği ile güvenli üzerine yazma
konvert -t webp --skip-same-ext --skip-if-larger --delete-original *  # Eşleşen/büyük çıktıları atla; orijinalleri Çöp'e taşı
konvert --quick-convert foto.png video.mp4     # Tek seferlik "Seçeneklerle Dönüştür..." Qt6 penceresini aç
konvert --batch-add *.png && konvert --batch-open  # Farklı klasörlerden dosyaları Toplu Kuyruk'ta biriktir
konvert --watch ~/İndirilenler/Dönüştür --watch-interval 1500 -t webp  # Ön plan izleme klasörü otomatik dönüşümü
konvert --doctor                               # Araç zincirini, GPU kodlayıcılarını ve ortamı doğrula
konvert --check-update                          # GitHub güncellemelerini denetle
konvert --pause                                # Arka planda süren işlemi duraklat
konvert --resume                               # Duraklatılan işlemi devam ettir
konvert --cancel                                # Arka planda süren işlemi güvenle iptal et
konvert                                        # Qt6 Ayarlar Arayüzünü Aç
```

> [!NOTE]
> **İsteğe Bağlı İzleme Modu (`--watch`):** Konvert varsayılan olarak **hiçbir arka plan servisi (daemon) çalıştırmaz**. `--watch <DİZİN>`, yalnızca kullanıcı çalıştırdığında ön planda çalışan (2 yoklamalı boyut/mtime kararlılık denetimi ve girdi/çıktı tekilleştirmesi kullanan) bir klasör izleme modudur. Oturum açılışında otomatik izleme isterseniz `~/.config/systemd/user/konvert-watch.service` dosyasını oluşturabilirsiniz:
> ```ini
> [Unit]
> Description=Konvert Watch Folder
>
> [Service]
> ExecStart=/usr/bin/konvert --watch %h/Downloads/Convert --watch-interval 1500 -t webp --skip-if-larger
> Restart=on-failure
>
> [Install]
> WantedBy=default.target
> ```
> Ardından `systemctl --user enable --now konvert-watch.service` komutuyla etkinleştirin.

---

## Desteklenen Formatlar

| Kategori | Girdi Formatları | Hedef Formatlar | Motor Yetenekleri |
|---|---|---|---|
| <img src="icons/konvert-image.svg" width="16" height="16" align="absmiddle" /> **Fotoğraflar** | PNG, JPG, JPEG, WebP, AVIF, JXL, SVG, BMP, ICO, TIFF, QOI, HEIC, HEIF, GIF | WebP, PNG, JPG, SVG, ICO, HEIC, BMP, AVIF, JXL, TIFF, QOI | EXIF Otomatik Yönlendirme, EXIF Temizleme, Döndürme (90°/180°/270°) & Çevirme, %50 ve 1080p Yeniden Boyutlandırma, Çoklu Görselden PDF, Potrace SVG Vektörleme, Çevrimdışı QR Kod Çözme |
| <img src="icons/konvert-video.svg" width="16" height="16" align="absmiddle" /> **Videolar** | MP4, MKV, WebM, AVI, MOV, FLV, TS, WMV, M4V, 3GP, 3G2 | MP4, MKV, WebM, AV1, 3GP, GIF | Discord 20 MB, E-posta 25 MB, Özel Hedef Boyutlandırma, Kayıpsız Metadata Temizleme, Kayıpsız Ses Kaldırma (`remove-audio`), Kare/Ses Ayıklama, İki Geçişli GIF |
| <img src="icons/konvert-audio.svg" width="16" height="16" align="absmiddle" /> **Müzik / Ses** | MP3, WAV, FLAC, OGG, Opus, AAC, M4A, WMA, AIFF | MP3, WAV, FLAC, OGG, Opus, AAC, M4A | Yapılandırılabilir Bit Hızı (`128k` - `320k`), EBU R128 (`-16 LUFS`) Normalleştirme, Kayıpsız Metadata Temizleme, Dalga Formu Videoları (MP4) Üretimi |
| <img src="icons/konvert-document.svg" width="16" height="16" align="absmiddle" /> **Belgeler** | UDF (UYAP), DOCX, PDF | PDF, PNG, JPG, TXT, HTML | Çoklu DPI Sayfa Çizimi (36-1200 DPI), Ghostscript Optimizasyonu, PDF Sayfa Bölme ve Sıralama (`qpdf`/`pdfseparate`/`gs`), DOCX/UDF Tablo, Metin ve HTML Çıkarımı |
| <img src="icons/konvert-terminal.svg" width="16" height="16" align="absmiddle" /> **Altyazılar** | SRT, VTT | TXT, SRT, VTT | Saf Rust ile Altyazı Format Dönüşümü ve Temiz Düz Metin Çıkarımı (Sıra Numarası, Zaman Damgası ve Etiket Temizleme) |

---

## Mimari

[![Architecture diagram of enesehs/konvert](https://gitdiagram.com/enesehs/konvert/diagram.png)](https://gitdiagram.com/enesehs/konvert?utm_source=readme&utm_medium=picture)

```mermaid
flowchart TD
    FM["Masaüstü Dosya Yöneticileri ve Kabuk Boru Hatları<br><b>(KDE Dolphin • Cinnamon Nemo • XFCE Thunar • GNOME Nautilus)</b>"] --> CORE["<b>Rust 2024 Yerel Orkestratörü (konvert)</b><br>• Rayon Paralel Toplu İş Parçacığı Havuzu (--jobs)<br>• FFmpeg, ImageMagick, cjxl ve Ghostscript İşlem Hatları<br>• D-Bus Dinamik Bildirim ve İlerleme Entegrasyonu (JobViewV2)<br>• Atomik G/Ç ve Güvenli Yedekleme (.part / .bak)"]
    FM -.->|"konvert"| GUI["<b>Qt6 & Breeze Ayarlar Arayüzü</b><br>• Kalite, Profil ve Format Yapılandırması<br>• Toplam Disk Tasarrufu ve Görsel Geçmiş<br>• Canlı Süreç İzleyici"]
    CORE <--> GUI
```

**Neden Rust + Qt6/Breeze?** CLI ve dosya yöneticisi orkestratörü hızlı açılış, sıfır boşta bellek tüketimi, güvenli süreç/sinyal yönetimi ve atomik G/Ç için Rust ile yazılmıştır. İsteğe bağlı ayarlar/geçmiş arayüzü ise Electron veya tarayıcı motoru paketlemeden KDE Plasma'nın Breeze temasını, renk paletini ve HiDPI ölçeklemesini doğrudan devralmak için yerel Qt6 Widgets kullanır.

> [!NOTE]
> **Hedef Boyut Birimleri ve Kapsayıcı Davranışı:** Boyut bayrakları (`--target-size`, `discord_20mb`, `email_25mb`) platform yükleme sınırlarıyla uyumlu olacak şekilde ikili 1024 tabanlı birimleri (`KB/KiB = 1024`, `MB/MiB = 1024^2`, `GB/GiB = 1024^3`) kullanır. Hedef boyutlu video sıkıştırma, Discord, e-posta istemcileri ve tarayıcılarda evrensel oynatılabilirlik için H.264 + AAC kodlamalı `.mp4` (`+faststart`) çıktısı üretir.

---

## Güvenlik

Konvert, sıfır telemetri ve %100 çevrimdışı çalışma prensibiyle tasarlanmıştır. Bununla birlikte, belirli dosya türlerinde sistemdeki harici araçlar delegatör olarak kullanıldığından, kullanıcıların ve sistem yöneticilerinin aşağıdaki güvenlik hususlarını dikkate alması önerilir:

* **Harici Delegatör Güvenliği:** Doküman ve vektör dönüşümleri sistemdeki harici ikililere (`gs` / Ghostscript, `magick` / ImageMagick, `soffice` / LibreOffice) devredilir. İnternetten indirilen veya güvenilmeyen kaynaklardan gelen dosyaları dönüştürürken bu araçların güncel tutulduğundan ve `/etc/ImageMagick-7/policy.xml` üzerindeki güvenlik kısıtlamalarının aktif olduğundan emin olunmalıdır.
* **Girdi Sanitizasyonu ve Enjeksiyon Koruması:** Konvert hiçbir harici komutu kabuk (`sh -c`) üzerinden çalıştırmaz. Tüm alt süreçler doğrudan POSIX `exec` dizi argümanlarıyla çağrılır ve dosya yolları katı bir sanitizasyondan geçirilir.
* **Hizmet Engelleme (DoS / Zip-Bomb) Koruması:** UDF ve DOCX XML ayrıştırmalarında zip-bomb saldırılarını önlemek için 50 MB'lık katı bir dekompresyon sınırı uygulanır.
* **Sistem Teşhisi:** Kurulu delegatörlerin durumunu, yollarını ve sürümlerini denetlemek için dilediğiniz zaman `konvert --doctor` komutunu çalıştırabilirsiniz.
* **Güvenlik Açığı Bildirimi:** Desteklenen sürümler ve özel güvenlik bildirimi süreci için [`SECURITY.md`](../SECURITY.md) dosyasına göz atın.

---

## Bilinen Sorunlar

- **KDE Frameworks KIO 6.29.0 (Hata 524239):** KDE Frameworks / KIO `6.29.0` sürümünü (`6.30` öncesi) kullanan sistemlerde Dolphin alt menü görünümü veya Çöp Kutusu işlemleri [KDE Bug 524239](https://bugs.kde.org/show_bug.cgi?id=524239) hatasından etkilenebilir. Menü için geçici çözüm olarak `config.toml` içinde `context_menu.dolphin_flat_menu = true` ayarını etkinleştirin (veya **Ayarlar -> Masaüstü Entegrasyonu** altından **Dolphin alt menüsünü düzleştir** seçeneğini açın) ve KDE Frameworks >= `6.30` sürümüne güncelleyin.

---

## Yol Haritası

### v0.5.2 (Sertleştirme ve Hata Düzeltmeleri)
- [x] `src/dispatcher/` içindeki sahte ilerleme eğrisini (`15 + 6t`) belirsiz/geçen süre gösterimine çekmek ve tekli/birleştirme `recv_timeout` döngüsünü tek yardımcıya indirmek.
- [x] Kalan sabit metinleri (`dispatcher`, `doctor`, `update`, `main`, `converter`) `i18n` kapsamına almak ve Rust (`src/i18n_generated.rs`) + Qt6 (`gui/src/translator.h`) çevirilerini `i18n/translations.json` tek kaynağında birleştirmek (`scripts/gen-i18n.py --check`).
- [x] `FORCE_OVERWRITE` ve `CREATE_BACKUP` global static'lerini `ConvertOptions` / `OutputPolicy` yapısına taşıyarak `GLOBAL_FLAG_TEST_LOCK` bağımlılığını kaldırmak.
- [x] Kayıplı JXL için `cjxl -q` yerine `-d` (distance) ve stderr aktarımı, kayıpsız JXL için `dosya.jxl` varsayılan adı, `--naming replace|append` seçeneği ve dosya yöneticilerine Opus/FLAC/OGG/AAC/M4A ses hedeflerini eklemek (Issue #1).
- [x] Doğrulanan dönüşüm sonrası orijinal dosyaları kalıcı silmeden Çöp Kutusu'na taşıyan `--delete-original` ve hedef uzantıyla eşleşenleri atlayan `--skip-same-ext` seçeneklerini CLI, `config.toml` ve Qt6 Ayarlar'a eklemek (Issue #2).
- [x] `scripts/uninstall.sh` ve `docs/public/uninstall.sh` kopyalarını tek kaynakta birleştirip CI senkronizasyon kontrolü eklemek (`scripts/sync-public-scripts.sh --check`).
- [x] Video ve ses için gerçek E2E dönüştürme testleri ile `magic-byte`, XML, DOCX ve UDF ayrıştırıcıları için edge-case/bozuk girdi testleri eklemek.
- [x] Büyüyen dosyaları (`gui/src/mainwindow*.cpp`, `src/converter/{paths,detect,video/}`, `src/dispatcher/`) modülerleştirip kod yorumlarını İngilizce standardında toplamak.

### v0.6.0 (Özellikler ve Deneyim)
- [x] GNOME Files (Nautilus) sağ tık menü hiyerarşisini düzeltmek (`nautilus-python` `NESTED` basamaklı alt menüleri + hiyerarşik betik yedeği).
- [x] CLI ve sağ tık menülerinde görsel döndürme ve çevirme eylemleri (`--rotate` 90°/180°/270°, `--flip` yatay/dikey).
- [x] Dolphin (`X-KDE-Priority=TopLevel` + sabitlenen eylemler), Nemo (`actions-tree.json`), Thunar (`<submenu>`) ve Nautilus için hiyerarşik sağ tık alt menüleri (`Dönüştür`, `Sıkıştır`, `Döndür / Düzenle`, `Ayıkla`, `Araçlar`).
- [x] İlk GUI açılışında eksik masaüstü entegrasyonlarını algılayıp tek tıkla `--install-all` kurulumu sunmak.
- [x] PDF sayfa bölme/sıralama araçları (`--split-pdf`, `--pdf-pages`), çevrimdışı QR çözme (`--decode-qr`), EBU R128 ses normalleştirme (`-t normalize`), kayıpsız video sessize alma (`-t remove-audio`), altyazı dönüşümü (`.srt`/`.vtt` <-> `.txt`), `3GP` desteği ve isteğe bağlı ön plan `--watch` klasör izleme modu.
- [x] Tek seferlik "Seçeneklerle Dönüştür..." penceresi (`--quick-convert`), klasörler arası Toplu Kuyruk (`--batch-add`/`--batch-open`), karışık medya yönlendirmesi (`--target-*`), `--skip-if-larger`, Çöp Kutusu uyumlu dosya adı koruma ve Rusça Qt6 Ayarlar arayüzü yerelleştirmesi.

### v0.7.0 (Planlanan)
- [ ] Kalan seçici dilleri (`it`, `zh`, `ja`) için Qt6 Ayarlar arayüzü yerelleştirmesi.
- [ ] `konvert-settings` içinde isteğe bağlı sürükle-bırak toplu hazırlık sekmesi ve profil düzenleyici.
- [ ] Ek kayıpsız PDF sayfa döndürme/filigran araçları ve donanım hızlandırmalı `AV1` / `HEVC` profil iyileştirmeleri.

---

## Katkıda Bulunma

Katkılarınız memnuniyetle karşılanır! Değişiklik göndermeden önce [`CONTRIBUTING.md`](../CONTRIBUTING.md) dosyasına göz atın.

### Katkı Kuralları

- **Hata Yönetimi ve Güvenlik:** Üretim Rust kodunda `.unwrap()` / `.expect()` kullanmayın; dış komutları asla `sh -c` ile çağırmayın (doğrudan `Command` argüman dizisi kullanın); tüm dosya yazımlarını atomik tutun (`.part` / `.bak`).
- **Çevrimdışı İlkesi:** Sıfır telemetri; tüm dönüştürmeler %100 çevrimdışı kalmalıdır.
- **Kalite Kontrolleri:** Tüm Pull Request'ler aşağıdaki kontrolleri uyarısız geçmelidir:
  - `cargo fmt -- --check`
  - `cargo clippy --all-targets -- -D warnings`
  - `cargo test`
  - Qt6 arayüz değişiklikleri `cmake -B gui/build -S gui -DCMAKE_BUILD_TYPE=Release && cmake --build gui/build` ile hatasız derlenmelidir.

### İş Akışı

1. Depoyu forklayın.
2. Özellik dalınızı oluşturun (`git checkout -b feat/harika-ozellik`).
3. Değişikliklerinizi Conventional Commits biçiminde işleyin (`git commit -m 'feat: harika ozellik ekle'`).
4. Yukarıdaki kontrolleri çalıştırıp her şeyin geçtiğinden emin olun.
5. Dalınıza gönderin (`git push origin feat/harika-ozellik`) ve bir **Pull Request** açın.

### Katkıda Bulunanlar

[![Katkıda Bulunanlar](https://contrib.rocks/image?repo=enesehs/konvert)](https://github.com/enesehs/konvert/graphs/contributors)

---

## Yıldız Geçmişi

<a href="https://www.star-history.com/#enesehs/konvert&Date">
 <picture>
   <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=enesehs/konvert&type=Date&theme=dark" />
   <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/svg?repos=enesehs/konvert&type=Date" />
   <img alt="Star History Chart" src="https://api.star-history.com/svg?repos=enesehs/konvert&type=Date" />
 </picture>
</a>

---

## Lisans

Bu proje **GNU Genel Kamu Lisansı v3.0 veya üstü (GPL-3.0-or-later)** ile lisanslanmıştır. Detaylar için [LICENSE](../LICENSE) dosyasına göz atabilirsiniz.

---

<div align="center">
  <b>Geliştirici:</b> <a href="https://github.com/enesehs">enesehs</a> &bull;
  <b>Web Sitesi:</b> <a href="https://enesehs.dev">https://enesehs.dev</a><br>
  <sub>Linux ve Açık Kaynak Topluluğu için tutkuyla geliştirildi.</sub>
</div>
