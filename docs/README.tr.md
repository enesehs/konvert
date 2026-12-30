<div align="center">

  <a href="https://enesehs.dev/konvert">
    <img src="media/hero.webp" alt="Konvert Banner" width="100%" />
  </a>

  <h1>Konvert</h1>

  <p>
    <b>Linux için hızlı, çevrimdışı, sağ tık dosya dönüştürücü ve optimize edici.</b><br>
    Dolphin, Nemo, Thunar, Nautilus ve terminal üzerinden çalışır.
  </p>

  <br><br>

  [![CI](https://img.shields.io/github/actions/workflow/status/enesehs/konvert/build.yml?branch=main&style=for-the-badge&logo=githubactions&logoColor=white&label=CI)](https://github.com/enesehs/konvert/actions/workflows/build.yml)
  [![GitHub Release](https://img.shields.io/github/v/release/enesehs/konvert?style=for-the-badge&logo=github&color=3daee9)](https://github.com/enesehs/konvert/releases)
  [![AUR](https://img.shields.io/aur/version/konvert-bin?style=for-the-badge&logo=archlinux&color=1793d1)](https://aur.archlinux.org/packages/konvert-bin)
  [![Lisans](https://img.shields.io/badge/Lisans-GPL--3.0--or--later-2ecc71?style=for-the-badge)](https://www.gnu.org/licenses/gpl-3.0.html)
  [![İndirme](https://img.shields.io/github/downloads/enesehs/konvert/total?style=for-the-badge&logo=github&color=3daee9&label=%C4%B0ndirme)](https://github.com/enesehs/konvert/releases)

  <br>

  [English](../README.md) • **Türkçe**

  <p align="center">
    <a href="#hızlı-başlangıç">Hızlı Başlangıç</a> •
    <a href="#ekran-görüntüleri">Ekran Görüntüleri</a> •
    <a href="#neden-konvert">Neden Konvert?</a> •
    <a href="#özellikler">Özellikler</a> •
    <a href="#desteklenen-formatlar">Formatlar</a> •
    <a href="#cli-kullanımı">CLI Kullanımı</a> •
    <a href="#kurulum">Kurulum</a> •
    <a href="#bağımlılıklar">Bağımlılıklar</a> •
    <a href="#performans-ve-kıyaslama">Performans</a> •
    <a href="#mimari">Mimari</a> •
    <a href="#güvenlik">Güvenlik</a> •
    <a href="#bilinen-sorunlar">Bilinen Sorunlar</a> •
    <a href="#yol-haritası">Yol Haritası</a> •
    <a href="#katkıda-bulunma">Katkı</a>
  </p>

</div>

---

> [!TIP]
> **v0.6.3 Hız Sıçraması (v0.6.2'ye göre):** Hibrit `avifenc` ile 1080p PNG → AVIF dönüşümünde **26.9× hızlanma** (`2075 ms → 77 ms`), doğrudan bellek içi `image-rs` kodlayıcıları ile 8'li toplu BMP'de **1.65×** (`67 ms → 41 ms`), tekil 1080p BMP'de **1.44×** (`29 ms → 20 ms`) ve 1080p ICO'da **1.26×** (`28 ms → 22 ms`). Detaylar için [Performans ve Kıyaslama](#performans-ve-kıyaslama) bölümüne bakın.

## Konvert Tanıtım Videosu

https://github.com/user-attachments/assets/70c54778-4b5c-4352-922e-a185d6808902

## Hızlı Başlangıç

Dağıtımınızın paket yöneticisiyle kurun (AppImage, Flatpak ve kaynaktan derleme için [Kurulum](#kurulum) bölümüne bakın), araçları ve sağ tık menülerini doğrulayıp hemen dönüştürün:

```bash
# 1. Kurulum
yay -S konvert-bin                   # Arch Linux / AUR
# sudo apt install ./konvert_*.deb   # Debian / Ubuntu (GitHub Releases)
# sudo dnf install ./konvert-*.rpm   # Fedora / openSUSE (GitHub Releases)

# 2. Harici araçları ve dosya yöneticisi sağ tık entegrasyonunu doğrula (gerekirse: konvert --install-all)
konvert --doctor

# 3. Terminalden veya Dolphin / Nemo / Thunar / Nautilus sağ tık menüsünden dönüştür
konvert -t webp gorsel.png

# 4. Yerel Qt6 ve Breeze ayarlar panelini aç
konvert
```

---

## Ekran Görüntüleri

<p align="center">
  <sub><b>Masaüstü Sağ Tık Bağlam Menüsü Entegrasyonu</b></sub><br>
  <a href="media/screenshots/screenshot_context_menu_compressed.webp">
    <img src="media/screenshots/screenshot_context_menu_compressed.webp" alt="Masaüstü Sağ Tık Bağlam Menüsü Entegrasyonu" width="90%" />
  </a>
</p>

<p align="center">
  <a href="media/screenshots/screenshot_conver_image_compressed.webp" title="Görsel Dönüştürme ve Profiller">
    <img src="media/screenshots/screenshot_conver_image_compressed.webp" alt="Görsel Dönüştürme ve Profiller" width="280" />
  </a>
  <a href="media/screenshots/screenshot_convert_video_compressed.webp" title="Video Dönüştürme ve Hazır Ayarlar">
    <img src="media/screenshots/screenshot_convert_video_compressed.webp" alt="Video Dönüştürme ve Hazır Ayarlar" width="280" />
  </a>
  <a href="media/screenshots/screenshot_settings_compressed.webp" title="Qt6 & Breeze Ayarlar">
    <img src="media/screenshots/screenshot_settings_compressed.webp" alt="Qt6 & Breeze Ayarlar" width="280" />
  </a>
  <br>
  <a href="media/screenshots/screenshot_history_compressed.webp" title="Dönüşüm Geçmişi ve Tasarruf Paneli">
    <img src="media/screenshots/screenshot_history_compressed.webp" alt="Dönüşüm Geçmişi ve Tasarruf Paneli" width="280" />
  </a>
  <a href="media/screenshots/screenshot_about_compressed.webp" title="KDE Geliştirici Hakkında Penceresi">
    <img src="media/screenshots/screenshot_about_compressed.webp" alt="KDE Geliştirici Hakkında Penceresi" width="280" />
  </a>
</p>

<p align="center">
  <sub><i>Tam boyut görmek için herhangi bir görsele tıklayın: Görsel Profilleri • Video Ayarları • Qt6 Ayarlar • Dönüşüm Geçmişi • Hakkında Penceresi</i></sub>
</p>

---

## Neden Konvert?

Çevrimiçi dönüştürücüler, tek amaçlı Dolphin servis menüleri, yalnızca arayüz odaklı Converseen gibi araçlar veya kişisel `ffmpeg`/`magick` kabuk betikleri arasında bölünmek yerine tek bir tutarlı sağ tık ve CLI akışı isteyen Linux kullanıcıları için tasarlandı:

* <img src="media/icons_readme/konvert-shield.svg" width="16" height="16" align="absmiddle" /> **Çevrimdışı ve Sıfır Telemetri:** Tüm dönüşümler %100 yerel donanımınızda çalışır; ağ erişimi yalnızca açıkça `--check-update` çalıştırdığınızda gerçekleşir.
* <img src="media/icons_readme/konvert-layers.svg" width="16" height="16" align="absmiddle" /> **Dört Dosya Yöneticisi, Tek Yapılandırma:** **KDE Dolphin** (isteğe bağlı yerel KF6 eklentisi dahil), **Cinnamon Nemo**, **XFCE Thunar** ve **GNOME Nautilus** için ortak sağ tık entegrasyonu.
* <img src="media/icons_readme/konvert-zap.svg" width="16" height="16" align="absmiddle" /> **Varsayılan Olarak Paralel ve Atomik:** Rust + Rayon toplu işleme (`--jobs`), geçici `.part` atomik yazma, çakışma koruması (`_2`, `_3`), yalnızca Çöp Kutusu'na taşıyan `--delete-original` ve boşta sıfır arka plan servisi.
* <img src="media/icons_readme/konvert-compress.svg" width="16" height="16" align="absmiddle" /> **Boyut Duyarlı Hedef Sıkıştırma:** İki geçişli H.264/AAC `.mp4` ve görsel sıkıştırma (`config.toml` üzerinden yapılandırılabilen `discord` profili — varsayılan `10MB` ve yükleme payı; 25 MiB `email_25mb` veya özel `--target-size`). `--skip-if-larger` varsayılan olarak açıktır: sıkıştırmalarda büyüyen çıktıları otomatik atlar, format dönüşümlerinde ise `general.larger_convert_policy` (`ask`/`keep`/`skip`) ilkesini uygular.
* <img src="media/icons_readme/konvert-monitor.svg" width="16" height="16" align="absmiddle" /> **Masaüstüne Yerel Deneyim:** Canlı D-Bus ilerleme bildirimleri, disk tasarrufu takibine sahip görsel geçmiş ve hafif Qt6 & Breeze ayarlar paneli (tek seferlik `--quick-convert` penceresi dahil).

<img src="media/icons_readme/konvert-globe.svg" width="16" height="16" align="absmiddle" /> *Kapsamlı etkileşimli karşılaştırma ve detaylar için: [enesehs.dev/konvert](https://enesehs.dev/konvert).*

---

## Özellikler

| Özellik | Açıklama |
|---|---|
| <img src="media/icons_readme/konvert-compress.svg" width="16" height="16" align="absmiddle" /> **Hazır Profiller ve Otomatik Metadata Temizleme** | Yerleşik profiller (`web`, `balanced`, `archive`, `lossless`) ve `config.toml` dosyasına kaydedilen özel profil yönetimi (`--save-profile <isim>`), ayrıca dönüşüm sırasında EXIF/GPS/kapsayıcı etiketlerini otomatik temizleyen `--auto-strip-metadata` (`general.auto_strip_metadata`). |
| <img src="media/icons_readme/konvert-terminal.svg" width="16" height="16" align="absmiddle" /> **Unix Boru Hattı (`-`)** | Kabuk boru hatları (pipeline) için otomatik sihirli bayt format tespitiyle stdin/stdout akış desteği (özel `0600` geçici dosyada 512 MiB sınırına kadar arabellekleme). |
| <img src="media/icons_readme/konvert-layers.svg" width="16" height="16" align="absmiddle" /> **Dizinler Arası Kuyruk ve İzleme Modu** | Kalıcı `flock` korumalı toplu kuyruk (`--batch-add`, `--batch-remove`, `--batch-open`) ve isteğe bağlı ön plan klasör otomasyonu (`--watch <DİZİN>`). |
| <img src="media/icons_readme/konvert-document.svg" width="16" height="16" align="absmiddle" /> **Yerel UDF (UYAP) ve Belge Araçları** | Linux'ta UYAP `.udf` ve `.docx` dosyaları için yerel destek (saf Rust ile metin/tablo/HTML çıkarımı, LibreOffice ile `.pdf` dışa aktarımı), Ghostscript sıkıştırma ve PDF birleştirme/bölme/sıralama (`--merge-pdf`, `--split-pdf`, `--pdf-pages`). |
| <img src="media/icons_readme/konvert-globe.svg" width="16" height="16" align="absmiddle" /> **Çok Dilli (i18n) Destek** | Komut satırı, `--doctor`, çekirdek hata mesajları, Qt6 Ayarlar arayüzü ve masaüstü sağ tık menüleri **9 dilde yerelleştirilmiştir (`--lang <code>`: EN, TR, DE, FR, ES, IT, RU, ZH, JA)**. |

---

## Desteklenen Formatlar

| Kategori | Girdi Formatları | Hedef Formatlar | Motor Yetenekleri |
|---|---|---|---|
| <img src="media/icons_readme/konvert-image.svg" width="16" height="16" align="absmiddle" /> **Fotoğraflar** | PNG, JPG, JPEG, WebP, AVIF, JXL, SVG, BMP, ICO, TIFF, QOI, HEIC, HEIF, GIF | WebP, PNG, JPG, SVG, ICO, HEIC, BMP, AVIF, JXL, TIFF, QOI | EXIF Otomatik Yönlendirme, EXIF Temizleme (`--strip-metadata` / `--auto-strip-metadata`), Döndürme (90°/180°/270°) & Çevirme, %50 ve 1080p Yeniden Boyutlandırma, Çoklu Görselden PDF, Potrace SVG Vektörleme, Çevrimdışı QR Kod Çözme |
| <img src="media/icons_readme/konvert-video.svg" width="16" height="16" align="absmiddle" /> **Videolar** | MP4, MKV, WebM, AVI, MOV, FLV, TS, WMV, M4V, 3GP, 3G2 | MP4, MKV, WebM, AV1 (SVT-AV1), 3GP, GIF | Discord (yapılandırılabilir, varsayılan `10MB`), E-posta 25 MiB, Özel Hedef Boyutlandırma, Kayıpsız Metadata Temizleme, Kayıpsız Ses Kaldırma (`remove-audio`), Kare/Ses Ayıklama, İki Geçişli GIF |
| <img src="media/icons_readme/konvert-audio.svg" width="16" height="16" align="absmiddle" /> **Müzik / Ses** | MP3, WAV, FLAC, OGG, Opus, AAC, M4A, WMA, AIFF | MP3, WAV, FLAC, OGG, Opus, AAC, M4A | Yapılandırılabilir Bit Hızı (`128k` - `320k`), EBU R128 (`-16 LUFS`) Normalleştirme, Kayıpsız Metadata Temizleme, Dalga Formu Videoları (MP4) Üretimi |
| <img src="media/icons_readme/konvert-document.svg" width="16" height="16" align="absmiddle" /> **Belgeler** | UDF (UYAP), DOCX, PDF | PDF, PNG, JPG, TXT, HTML | Çoklu DPI Sayfa Çizimi (36-1200 DPI), Ghostscript Optimizasyonu, PDF Sayfa Bölme ve Sıralama (`qpdf`/`pdfseparate`/`gs`), DOCX/UDF Tablo, Metin ve HTML Çıkarımı |
| <img src="media/icons_readme/konvert-terminal.svg" width="16" height="16" align="absmiddle" /> **Altyazılar** | SRT, VTT | TXT, SRT, VTT | Saf Rust ile Altyazı Format Dönüşümü ve Temiz Düz Metin Çıkarımı (Sıra Numarası, Zaman Damgası ve Etiket Temizleme) |

---

## CLI Kullanımı

<p align="center">
  <img src="media/cli_demo.webp" alt="Konvert CLI Demosu" width="85%" />
</p>

Temel örnekler (tüm bayraklar için `konvert --help` veya `man konvert` çalıştırın; kayıt betiği [`docs/media/demo.tape`](media/demo.tape)):

```bash
konvert -t webp -q 85 foto.png                       # Belirli kaliteyle görsel dönüştür
konvert -t jxl --lossless foto.png                   # Kayıpsız JPEG XL
konvert -t discord video.mp4                         # Videoyu Discord için iki geçişte sıkıştır (varsayılan 10 MB; yapılandırılabilir)
konvert --target-size 15MB video.mp4                 # Özel hedef boyut (1024 tabanlı MiB)
konvert -t webp --auto-strip-metadata foto.jpg       # Dönüşüm sırasında EXIF/GPS/kapsayıcı etiketlerini temizle
konvert --rotate 90 foto.jpg                         # Döndür (90/180/270) veya --flip horizontal|vertical
konvert --merge-pdf s1.png s2.jpg                    # Görselleri PDF birleştir (--split-pdf / --pdf-pages destekli)
konvert -t pdf belge.udf                             # UYAP UDF (veya DOCX) -> PDF (saf Rust metin için -t txt)
konvert -t webp -j 4 --no-skip-if-larger *.png       # Paralel toplu işlem; çıktı büyüse de sakla (--skip-if-larger varsayılan açık)
konvert --target-image webp --target-video mp4 -- *  # Karışık medya türlerini tek komutta güvenli yönlendir
cat foto.png | konvert -t webp - > cikti.webp        # Unix stdin/stdout boru hattı
konvert --quick-convert foto.png video.mp4           # Tek seferlik "Seçeneklerle Dönüştür..." penceresi
konvert --doctor                                     # Harici araçları, libheif kodeklerini, GPU kodlayıcılarını ve menüleri doğrula
konvert                                              # Qt6 Ayarlar arayüzünü aç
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

[GitHub Releases](https://github.com/enesehs/konvert/releases/latest) sayfasından `.deb` paketini indirin veya yerel olarak derleyin (`dpkg-deb` ile önceden derlenmiş `target/release/konvert` ve `gui/build/konvert-settings` ikilileri gerekir):

```bash
# İndirilen paketi kurun (bağımlılıkları otomatik çözer):
sudo apt install ./konvert_*.deb

# Veya depodan derleyin (önce Rust CLI + Qt6 GUI derleyin):
cargo build --release --locked
cmake -B gui/build -S gui -GNinja -DCMAKE_BUILD_TYPE=Release && ninja -C gui/build
./packaging/build-deb.sh
```

### Yöntem 3: Fedora / openSUSE (`.rpm` Paketi)

[GitHub Releases](https://github.com/enesehs/konvert/releases/latest) sayfasından `.rpm` paketini indirin veya yerel olarak derleyin (`rpm` / `rpm-build` ile önceden derlenmiş `target/release/konvert` ve `gui/build/konvert-settings` ikilileri gerekir):

```bash
# Fedora / RHEL tabanlı:
sudo dnf install ./konvert-*.rpm

# openSUSE:
sudo zypper install ./konvert-*.rpm

# Veya depodan derleyin (önce Rust CLI + Qt6 GUI derleyin):
cargo build --release --locked
cmake -B gui/build -S gui -GNinja -DCMAKE_BUILD_TYPE=Release && ninja -C gui/build
./packaging/build-rpm.sh
```

> [!TIP]
> **Kurulum sonrası doğrulama:** Yerel paketler dosya yöneticisi sağ tık menülerini otomatik kaydeder. Kurulu araçları ve menüleri doğrulamak için `konvert --doctor`, sağ tık eylemlerini kaydetmek/yenilemek için `konvert --install-all` çalıştırabilirsiniz.

<details>
<summary><b>Diğer kurulum yöntemleri (AppImage, Flatpak, Kaynaktan Derleme, Betik Kurucu)</b></summary>

#### Yöntem 4: Bağımsız AppImage

[Releases sayfasından](https://github.com/enesehs/konvert/releases/latest) en güncel `.AppImage` dosyasını indirin, çalıştırma izni verin ve başlatın (not: taşınabilir AppImage tek başına çalışır; sistem geneli sağ tık menüleri için yerel paket veya `konvert --install-all` kullanın):

```bash
chmod +x Konvert-*.AppImage
./Konvert-*.AppImage

# Veya AppImage paketini kendiniz derleyin:
./packaging/build-appimage.sh
```

#### Yöntem 5: Flatpak (Yerel Manifestten Derleme)

```bash
flatpak-builder --user --install --force-clean build-dir packaging/io.github.enesehs.konvert.json
```

#### Yöntem 6: Kaynaktan Yerel Derleme

```bash
git clone https://github.com/enesehs/konvert.git
cd konvert
./scripts/install.sh
```

#### Alternatif: Betik Kurucu (Çalıştırmadan Önce Denetleyin)

Yukarıdaki paket formatlarının uygun olmadığı dağıtımlar için kurulum betiğini indirip SHA-256 özetini doğrulayın. Betik doğrudan `main` dalındaki [`scripts/web-install.sh`](../scripts/web-install.sh) dosyasından sunulur (SHA-256 özetli GitHub Release arşivini indirir ve [`scripts/install.sh`](../scripts/install.sh) ile aynı kurulum adımlarını uygular):

```bash
# 1. İndir ve SHA-256 özetini doğrula
curl -fsSL https://raw.githubusercontent.com/enesehs/konvert/main/scripts/web-install.sh -o /tmp/web-install.sh
curl -fsSL https://raw.githubusercontent.com/enesehs/konvert/main/scripts/web-install.sh.sha256 -o /tmp/web-install.sh.sha256
(cd /tmp && sha256sum -c web-install.sh.sha256)

# 2. Çalıştırmadan önce incele (isteğe bağlı: less /tmp/web-install.sh), sonra kur
bash /tmp/web-install.sh
```

</details>

---

## Bağımlılıklar

Konvert; JPEG kodlamayı (`image-rs`), `.srt`/`.vtt` altyazılarını, `.udf`/`.docx` → `.txt`/`.html` çıkarımını ve QR çözmeyi saf Rust içinde yapar; diğer formatları standart sistem araçlarına devreder. Sisteminizdeki araçları görmek için `konvert --doctor` çalıştırabilirsiniz.

| Araç / Paket | Durum | Kullanım Alanı |
|---|---|---|
| `ffmpeg` / `ffprobe` | **Zorunlu (Video ve Ses)** | Video/ses dönüştürme, hedef boyut sıkıştırma, GIF, ses normalleştirme |
| `imagemagick` (`magick`) | **Zorunlu (JPEG hariç görseller)** | Görsel dönüştürme, döndürme/çevirme, boyutlandırma, EXIF temizleme (HEIC/AVIF için `libheif` gerektirir; `konvert --doctor` ile kontrol edilir) |
| `qt6-base`, `qt6-svg` | **Zorunlu (GUI)** | Yerel Qt6 & Breeze Ayarlar / Hızlı Dönüştür / Toplu Kuyruk arayüzü |
| `ghostscript` (`gs`), `poppler` (`pdftoppm`), `qpdf` | İsteğe bağlı | PDF sıkıştırma, sayfa çizimi, bölme/sıralama (Ubuntu'nun kısıtlı ImageMagick PDF politikasından etkilenmez) |
| `libreoffice` (`soffice`) | İsteğe bağlı | `.docx` ve `.udf` (UYAP) → `.pdf` dışa aktarımı |
| `libjxl` (`cjxl`/`djxl`) | İsteğe bağlı | JPEG XL kodlama ve çözme |
| `potrace`, `oxipng` | İsteğe bağlı | Raster → SVG vektörleştirme ve kayıpsız PNG optimizasyonu |
| `python-nautilus` | İsteğe bağlı | GNOME Files (Nautilus) içinde dinamik alt menüler |
| `kio`, `kcoreaddons` (KF6) | İsteğe bağlı | Yerel KDE Plasma 6 Dolphin iç içe alt menü eklentisi (`integration/kde/`) |

---

## Performans ve Kıyaslama

AMD Ryzen 7 7800X3D (8 çekirdek / 16 iş parçacığı) üzerinde [`scripts/qa/benchmark.py`](../scripts/qa/benchmark.py) ile ölçülmüştür (toplu sütunda `-j 8` açıkça verilmiştir; varsayılan `--jobs` değeri `4`'tür).

| İşlem | Kip / Ayar | Çıktı Boyutu | Disk Tasarrufu | Yalın Araç (Tek Dosya) | Konvert (Tek Dosya) | Konvert (Rayon `-j 8` ×50) |
|---|---|---|---|---|---|---|
| **JPEG XL (`.jxl`)** | `--lossless` | 12.4 MiB | **%2.4** | 1.02 sn (`cjxl`) | 1.02 sn | **43.89 sn** (Seri `cjxl`'e göre ~1.2×) |
| **WebP (`.webp`)** | `-q 85` | 849.2 KiB | **%93.5** | 604 ms (`magick`) | 600 ms | **4.62 sn** (Seri `magick`'e göre ~6.5×) |
| **JPEG (`.jpg`)** | `-q 90` | 2.2 MiB | **%82.3** | 194 ms (`magick`) | **187 ms** (`image-rs`) | **1.52 sn** (Seriye göre ~6.2×) |
| **Unix Boru Hattı (`-`)** | Stdin -> Stdout (1080p) | Akış | — | — | **152 ms** gecikme | — |

- **Bellek İçi ve Alt Süreç Orkestrasyonu:** JPEG, BMP ve ICO çıktıları harici süreç açmadan bellekte Rust `image-rs` (`JpegEncoder`, BMP/ICO kodlayıcıları) ile işlenir. AVIF, `magick`/`libheif` ve saf Rust `rav1e` öncesinde çoklu iş parçacıklı `avifenc` (`-j`) aracını tercih eder; WebP kuruluysa `cwebp -mt` kullanır; JXL, video, ses ve belgelerde kabuk sarmalayıcı olmadan PATH arama önbelleği ve iş başına çekirdek bütçesi (`per_job_threads()`) ile yerel araçlar (`magick`, `cjxl`, `ffmpeg`, `gs`) çağrılır. 50 adet 4K PNG (`12.7 MiB`, `3840x2160`) üzerinde Rayon (`-j 8`), tek iş parçacıklı kodlayıcılarda ~6.2–6.5× hızlanma sağlar (`cjxl` dahili çoklu iş parçacığı kullanır).
- **Düşük Bellek İzi:** Rust çekirdek süreci için ~24–28 MiB taban RSS (Electron/JVM yok). 4K video veya büyük PDF işlemlerindeki tepe bellek kullanımını FFmpeg ve Ghostscript alt süreçleri belirler.

#### v0.6.2 → v0.6.3 Hız Karşılaştırması (1080p, izole headless yapılandırma, 16 iş parçacığı)

| Senaryo | v0.6.2 (ms) | v0.6.3 (ms) | Hızlanma | Değişim |
|---|---:|---:|---:|---:|
| **PNG → AVIF (1080p)** | 2,074.72 | **77.09** | **26.91×** | **-96.3%** |
| **8× Toplu BMP (`-j 4`)** | 67.44 | **40.86** | **1.65×** | **-39.4%** |
| **PNG → BMP (1080p)** | 29.14 | **20.21** | **1.44×** | **-30.6%** |
| **PNG → ICO (1080p)** | 27.80 | **22.07** | **1.26×** | **-20.6%** |
| **8× Toplu WebP (`-j 4`)** | 194.05 | **188.51** | **1.03×** | **-2.9%** |
| **RGBA PNG → JPG (1080p)** | 43.83 | **43.37** | **1.01×** | **-1.0%** |
| **8× Toplu RGBA JPG (`-j 4`)** | 84.63 | **84.08** | **1.01×** | **-0.6%** |
| **8× Toplu JXL (`-j 4`, 4×4 sınır)** | 486.76 | 512.11 *(med)* | 0.95× | +5.2% |
| **8× Toplu AVIF (`-j 4`)** | ~5,000+ tahmini | **257.40** *(med)* | ~20× | ~32 ms/görsel |

*Not: Test makinesinde `cwebp` ve `oxipng` kurulu olmadığı için WebP değerleri `image-rs`/`magick` üzerinden `libwebp` yolunu yansıtır. `cwebp` kurulu sistemlerde kayıplı WebP ek olarak `cwebp -mt` hızlı yolunu kullanır.*

*Hız ölçümlerini yerel ortamınızda dilediğiniz an `python3 scripts/qa/benchmark.py` ile tekrarlayabilirsiniz.*

---

## Mimari

[![Architecture diagram](https://gitdiagram.com/diagram-badge.svg)](https://gitdiagram.com/enesehs/konvert?utm_source=readme&utm_medium=badge)
[![Ask DeepWiki](https://deepwiki.com/badge.svg)](https://deepwiki.com/enesehs/konvert)

```mermaid
flowchart TD
    DESK["<b>Masaüstü Entegrasyonu</b><br>• Algılayıcı ve masaüstü girdisi (<i>detector.rs, entry.rs</i>)<br>• Dolphin (<i>desktop/dolphin/</i>), Nemo, Thunar, Nautilus<br>• Yerel KF6 Dolphin eklentisi (<i>integration/kde/</i>)"]
    FM["<b>Dosya Yöneticileri ve Kabuk Boru Hatları</b><br>KDE Dolphin • Cinnamon Nemo<br>XFCE Thunar • GNOME Nautilus"]
    ENTRY["<b>Giriş ve Dağıtım</b><br>• CLI ayrıştırıcı, toplu kuyruk, izleyici (<i>cli.rs, batch_queue.rs, watch.rs</i>)<br>• Dağıtıcılar (<i>dispatcher/{single,batch,mixed,stdin,integrations}.rs</i>)"]
    CORE["<b>Dönüştürme Çekirdeği</b><br>• Dönüştürücüler (<i>converter/{image/,document/,video/,audio.rs}</i>)<br>• Dağıtım, tespit, şema ve yollar (<i>dispatch.rs, detect.rs, paths.rs, formats_generated.rs</i>)"]
    GUI["<b>Qt6 ve Breeze Ayarlar Arayüzü</b><br>• Ana pencere, Hızlı Dönüştür ve Toplu Kuyruk (<i>gui/src/</i>)<br>• Üretilmiş başlıklar (<i>translator.h, formats_data.h</i>)"]
    PLAT["<b>Platform Desteği</b><br>• Yapılandırma (<i>config/{schema,io}.rs</i>), geçmiş, i18n, günlük<br>• D-Bus bildirimleri, izlenen süreçler (<i>notification.rs, process.rs</i>)<br>• Doctor, deps, güncelleme, GUI başlatıcı"]
    EXT["<b>Sistem Araçları</b><br>ffmpeg • magick • cjxl • gs • qpdf<br>LibreOffice • potrace"]

    DESK -->|"sağ tık menülerini kurar"| FM
    DESK -.->|"Dolphin eklentisi başlatır"| ENTRY
    FM -->|"sağ tık, CLI, boru hattı"| ENTRY
    ENTRY -->|"devreder"| CORE
    ENTRY -->|"geçmiş, ilerleme, süreçler"| PLAT
    CORE -->|"araçları çalıştırır"| PLAT
    GUI -.->|"yapılandırma eşitler"| PLAT
    PLAT -.->|"çalıştırır"| EXT
    ENTRY ~~~ GUI

    classDef desktop fill:#d3f9d8,stroke:#37b24d,color:#1a1a2e
    classDef neutral fill:#e7f5ff,stroke:#339af0,color:#1a1a2e
    classDef entry fill:#dbe4ff,stroke:#5c7cfa,color:#1a1a2e
    classDef core fill:#ffe8cc,stroke:#f08c00,color:#1a1a2e
    classDef gui fill:#ffdeeb,stroke:#e64980,color:#1a1a2e
    classDef platform fill:#e5dbff,stroke:#7950f2,color:#1a1a2e
    classDef ext fill:#f1f3f5,stroke:#868e96,color:#1a1a2e

    class DESK desktop
    class FM neutral
    class ENTRY entry
    class CORE core
    class GUI gui
    class PLAT platform
    class EXT ext
```

Modül düzeyindeki görünüm için aşağıdaki bölümlerden birini açın. Kesikli gri kutular bağlam için gösterilen diğer katman modülleridir.

<details>
<summary><b>1. Giriş ve dağıtım</b> — bir isteğin içeri alınıp yönlendirilmesi</summary>

```mermaid
flowchart LR
    USER(["Linux Kullanıcısı"])
    DPLUG["<b>Dolphin Eklentisi</b><br><i>integration/kde/</i>"]
    MAIN["<b>Rust Giriş Noktası</b><br><i>main.rs</i>"]
    CLI["<b>CLI, Kuyruk ve İzleyici</b><br><i>cli.rs • batch_queue.rs • watch.rs</i>"]
    DISPS["<b>Tekli, Toplu ve Karışık</b><br><i>dispatcher/{mod,single,batch,mixed}.rs</i>"]
    STDIN["<b>Stdin Dönüşümü</b><br><i>dispatcher/stdin.rs</i>"]
    INTEG["<b>Entegrasyon Komutları</b><br><i>dispatcher/integrations.rs</i>"]

    ENGINE["Dönüştürme Çekirdeği (converter/)"]
    HIST["Dönüşüm Geçmişi"]
    PROC["İzlenen Süreç Çalıştırıcı"]
    NOTIF["Masaüstü Bildirimleri"]
    DDET["Masaüstü Algılayıcı"]

    USER -.->|çağırır| MAIN
    DPLUG -.->|başlatır| MAIN
    MAIN -->|ayrıştırır| CLI
    MAIN -.->|yönlendirir| DISPS
    MAIN -.->|akar| STDIN
    MAIN -.->|menü yönetir| INTEG
    DISPS -->|devreder| ENGINE
    STDIN -->|devreder| ENGINE
    DISPS -->|kaydeder| HIST
    DISPS -->|kullanır| PROC
    DISPS -->|bildirir| NOTIF
    INTEG -->|yapılandırır| DDET

    classDef entry fill:#dbe4ff,stroke:#5c7cfa,color:#1a1a2e
    classDef desktop fill:#d3f9d8,stroke:#37b24d,color:#1a1a2e
    classDef ref fill:#f8f9fa,stroke:#adb5bd,stroke-dasharray:4 3,color:#495057
    classDef actor fill:#fff3bf,stroke:#f59f00,color:#1a1a2e

    class MAIN,CLI,DISPS,STDIN,INTEG entry
    class DPLUG desktop
    class ENGINE,HIST,PROC,NOTIF,DDET ref
    class USER actor
```

Mavi kutular giriş ve dağıtım katmanıdır.

</details>

<details>
<summary><b>2. Dönüştürme çekirdeği</b> — dönüştürücüler, format şeması/tespiti, dağıtım ve yollar</summary>

```mermaid
flowchart TD
    DISPREF["Dağıtıcılar<br>single • batch • mixed • stdin"]
    DOCTOR["Sistem Teşhisi (Doctor)"]
    DEPS["Bağımlılık Denetleyici"]
    PROC["İzlenen Süreç Çalıştırıcı"]

    subgraph CORE["Dönüştürme Çekirdeği"]
        ENGINE["<b>Dönüştürücü API ve Dağıtım</b><br><i>converter/{mod,dispatch,options}.rs</i>"]
        IMG["<b>Görsel Dönüştürücü</b><br><i>converter/image/{formats,transform,target_size,pdf,qr}.rs</i>"]
        VID["<b>Video Dönüştürücü</b><br><i>converter/video/{mod,hwaccel,target_size}.rs</i>"]
        AUDIO["<b>Ses Dönüştürücü</b><br><i>converter/audio.rs</i>"]
        DOC["<b>Belge ve Altyazı</b><br><i>converter/document/{mod,office,pdf,subtitle}.rs</i>"]
        PATHS["<b>Yollar ve Komut Oluşturucular</b><br><i>converter/paths.rs</i>"]
        DETECT["<b>Format Tespiti</b><br><i>converter/detect.rs</i>"]
        FMTS["<b>Üretilmiş Format Şeması</b><br><i>formats_generated.rs</i>"]
    end

    DISPREF -->|devreder| ENGINE
    ENGINE -->|dönüştürür| IMG
    ENGINE -->|dönüştürür| VID
    ENGINE -->|dönüştürür| AUDIO
    ENGINE -->|dönüştürür| DOC
    ENGINE -->|yol çözer| PATHS
    ENGINE -->|sınıflandırır| DETECT
    DETECT -->|tablo okur| FMTS

    IMG -->|çalıştırır| PROC
    VID -->|çalıştırır| PROC
    AUDIO -->|çalıştırır| PROC
    DOC -->|çalıştırır| PROC
    IMG -->|araç denetler| DEPS
    DOCTOR -->|inceler| VID

    classDef core fill:#ffe8cc,stroke:#f08c00,color:#1a1a2e
    classDef ref fill:#f8f9fa,stroke:#adb5bd,stroke-dasharray:4 3,color:#495057

    class ENGINE,IMG,VID,AUDIO,DOC,PATHS,DETECT,FMTS core
    class DISPREF,DOCTOR,DEPS,PROC ref

    style CORE fill:#fff4e6,stroke:#f08c00,color:#1a1a2e
```

</details>

<details>
<summary><b>3. Platform desteği</b> — yapılandırma, geçmiş, bildirimler, i18n ve süreç kontrolü</summary>

```mermaid
flowchart TD
    DISP["Dağıtıcılar"]
    CONV["Dönüştürücüler ve Oluşturucular"]
    GCM["GUI Yapılandırma Yöneticisi"]
    DOLP["Dolphin Entegrasyonu"]

    subgraph PLATFORM["Platform Desteği"]
        CFG["<b>Çekirdek Yapılandırma</b><br><i>config/{mod,schema,io}.rs</i>"]
        HIST["<b>Dönüşüm Geçmişi</b><br><i>history.rs</i>"]
        NOTIF["<b>Masaüstü Bildirimleri</b><br><i>notification.rs</i>"]
        PROC["<b>Süreç Çalıştırıcı ve FileLock</b><br><i>process.rs</i>"]
        DOCTOR["<b>Sistem Teşhisi (Doctor)</b><br><i>doctor.rs</i>"]
        DEPS["<b>Bağımlılık Denetleyici</b><br><i>deps.rs</i>"]
        I18N["<b>Yerelleştirme Çalışma Zamanı</b><br><i>i18n.rs</i>"]
        TRANS["<b>Üretilmiş Çeviriler</b><br><i>i18n_generated.rs</i>"]
        WATCH["<b>Klasör İzleyici</b><br><i>watch.rs</i>"]
        LOGGER["<b>Dosya Günlüğü</b><br><i>logger.rs</i>"]
        UTIL["<b>GUI Başlatıcı ve Güncelleme</b><br><i>gui.rs • update.rs</i>"]
    end

    DISP -->|kaydeder| HIST
    DISP -->|kullanır| PROC
    DISP -->|bildirir| NOTIF
    CONV -->|çalıştırır| PROC
    NOTIF -->|çalıştırır| PROC
    CFG -->|kilitler| PROC
    LOGGER -->|döndürür| PROC
    DOCTOR -->|denetler| DEPS
    I18N -->|sorgular| TRANS
    GCM -.->|yapılandırma eşitler| CFG
    CFG -->|yapılandırır| DOLP

    classDef platform fill:#e5dbff,stroke:#7950f2,color:#1a1a2e
    classDef ref fill:#f8f9fa,stroke:#adb5bd,stroke-dasharray:4 3,color:#495057

    class CFG,HIST,NOTIF,PROC,DOCTOR,DEPS,I18N,TRANS,WATCH,LOGGER,UTIL platform
    class DISP,CONV,GCM,DOLP ref

    style PLATFORM fill:#f3f0ff,stroke:#7950f2,color:#1a1a2e
```

</details>

<details>
<summary><b>4. Ayarlar arayüzü</b> — Qt6 ve Breeze ön yüzü</summary>

```mermaid
flowchart TD
    CFG["Çekirdek Yapılandırma (config/)"]

    subgraph GUI["Ayarlar Arayüzü (Qt6 — gui/src/)"]
        QTMAIN["<b>Qt GUI Girişi</b><br><i>main.cpp</i>"]
        QCD["<b>Hızlı Dönüştür ve Kuyruk</b><br><i>quickconvertdialog.cpp</i>"]
        MW["<b>Ana Pencere ve Sekmeler</b><br><i>mainwindow*.cpp</i>"]
        GCM["<b>GUI Yapılandırma Yöneticisi</b><br><i>configmanager.cpp</i>"]
        GUIGEN["<b>Üretilmiş Arayüz Verisi</b><br><i>translator.h • formats_data.h</i>"]
    end

    QTMAIN -->|açar| QCD
    QTMAIN -->|açar| MW
    MW -->|kullanır| GCM
    MW -->|okur| GUIGEN
    QCD -->|okur| GUIGEN
    GCM -.->|yapılandırma eşitler| CFG

    classDef gui fill:#ffdeeb,stroke:#e64980,color:#1a1a2e
    classDef ref fill:#f8f9fa,stroke:#adb5bd,stroke-dasharray:4 3,color:#495057

    class QTMAIN,QCD,MW,GCM,GUIGEN gui
    class CFG ref

    style GUI fill:#fff0f6,stroke:#e64980,color:#1a1a2e
```

</details>

<details>
<summary><b>5. Masaüstü entegrasyonu</b> — dosya yöneticisi kurucuları ve yerel Dolphin eklentisi</summary>

```mermaid
flowchart TD
    INTEG["Entegrasyon Komutları"]
    CFG["Çekirdek Yapılandırma"]
    FMTS["Üretilmiş Format Şeması"]
    MAIN["Rust Giriş Noktası"]

    subgraph DESKTOP["Masaüstü Entegrasyonu"]
        DDET["<b>Algılayıcı ve Masaüstü Girdisi</b><br><i>desktop/{detector,entry}.rs</i>"]
        DPLUG["<b>Dolphin KF6 Eklentisi</b><br><i>integration/kde/{konvertfileitemaction.cpp,actions_data.h,formats_data.h}</i>"]
        DOLP["<b>Dolphin Entegrasyonu</b><br><i>desktop/dolphin/{mod,actions,menu,install}.rs</i>"]
        NAUT["<b>Nautilus Entegrasyonu</b><br><i>desktop/nautilus.rs</i>"]
        NEMO["<b>Nemo Entegrasyonu</b><br><i>desktop/nemo.rs</i>"]
        THUN["<b>Thunar Entegrasyonu</b><br><i>desktop/thunar.rs</i>"]
    end

    INTEG -->|yapılandırır| DDET
    DDET -->|kurar| DOLP
    DDET -->|kurar| NAUT
    DDET -->|kurar| NEMO
    DDET -->|kurar| THUN
    NAUT -->|eylemleri kullanır| DOLP
    NEMO -->|eylemleri kullanır| DOLP
    THUN -->|eylemleri kullanır| DOLP
    DOLP -->|kategori okur| FMTS
    NAUT -->|tablo gömer| FMTS
    NEMO -->|uzantı okur| FMTS
    THUN -->|kategori okur| FMTS
    CFG -->|yapılandırır| DOLP
    DPLUG -.->|başlatır| MAIN

    classDef desktop fill:#d3f9d8,stroke:#37b24d,color:#1a1a2e
    classDef ref fill:#f8f9fa,stroke:#adb5bd,stroke-dasharray:4 3,color:#495057

    class DDET,DPLUG,DOLP,NAUT,NEMO,THUN desktop
    class INTEG,CFG,FMTS,MAIN ref

    style DESKTOP fill:#ebfbee,stroke:#37b24d,color:#1a1a2e
```

</details>

**Neden Rust + Qt6/Breeze?** CLI ve dosya yöneticisi orkestratörü hızlı açılış, sıfır boşta bellek tüketimi, güvenli süreç/sinyal yönetimi ve atomik G/Ç için Rust ile yazılmıştır. İsteğe bağlı ayarlar/geçmiş arayüzü ise Electron veya tarayıcı motoru paketlemeden KDE Plasma'nın Breeze temasını, renk paletini ve HiDPI ölçeklemesini devralmak için yerel Qt6 Widgets kullanır. KDE Plasma 6 üzerinde isteğe bağlı yerel `KAbstractFileItemActionPlugin` (`integration/kde/` içindeki `konvertfileitemaction`) canlı iç içe alt menüler (`Konvert ▸ Döndür ve Çevir ▸ ...`) sunar; diğer ortamlarda `.desktop` ServiceMenu yedeği otomatik devreye girer.

> [!NOTE]
> **Hedef Boyut Birimleri ve Kapsayıcı Davranışı:** Boyut bayrakları (`--target-size`, `email_25mb`) ve `parse_size_bytes` ikili 1024 tabanlı birimleri (`KB/KiB = 1024`, `MB/MiB = 1024^2`, `GB/GiB = 1024^3`) kullanır. `discord` hedefi `config.toml` içindeki `general.discord_target_size` değerini (varsayılan `"10MB"`, yapılandırılabilir) okur ve Discord'un ondalık MB yükleme sınırını aşmamak için güvenli yükleme payı uygular (`discord_20mb` ve `discord_8mb` takma adları da desteklenmeye devam eder). Hedef boyutlu video sıkıştırma, Discord, e-posta istemcileri ve tarayıcılarda evrensel oynatılabilirlik için H.264 + AAC kodlamalı `.mp4` (`+faststart`) çıktısı üretir.

---

## Güvenlik

Konvert, sıfır telemetri ve %100 çevrimdışı çalışma prensibiyle tasarlanmıştır. Bununla birlikte, belirli dosya türlerinde sistemdeki harici araçlar delegatör olarak kullanıldığından, kullanıcıların ve sistem yöneticilerinin aşağıdaki güvenlik hususlarını dikkate alması önerilir:

* **Harici Delegatör Güvenliği:** Doküman, görsel ve vektör dönüşümleri sistemdeki harici ikililere (`gs` / Ghostscript, `magick` / ImageMagick, `ffmpeg`, `soffice` / LibreOffice) devredilir. İnternetten indirilen veya güvenilmeyen kaynaklardan gelen dosyaları dönüştürürken bu araçların güncel tutulduğundan ve `/etc/ImageMagick-7/policy.xml` üzerindeki güvenlik kısıtlamalarının aktif olduğundan emin olunmalıdır.
* **Kabuksuz Süreç Çalıştırma ve Argüman Sertleştirme:** Konvert hiçbir harici komutu kabuk (`sh -c`) üzerinden çalıştırmaz; tüm alt süreçler `std::process::Command` (`exec`) argüman dizileriyle çağrılır. Göreli girdi yolları `sanitize_cli_path` ile `./` öneki alır (baştaki `-` bayraklarını, göreli `:` protokol/kodlayıcı öneklerini ve `@` liste sözdizimini etkisizleştirir), desteklenen araçlarda yolların önüne `--` seçenek sonlandırıcı eklenir (Çöp Kutusu yardımcıları `gio trash`/`kioclient`/`trash-put`, `qpdf` ve Nautilus eklenti çağrıları), `ffmpeg`/`ffprobe` çağrıları `-nostdin -protocol_whitelist file,pipe` ile çalışır, Ghostscript `-dSAFER` kullanır ve `im_input_arg` ImageMagick'e geçilen girdi yollarındaki `[...]`, `*` ve `?` karakterlerini kaçışlar.
* **Hizmet Engelleme (DoS / Zip-Bomb) Koruması:** UDF ve DOCX XML ayrıştırmalarında zip-bomb saldırılarını önlemek için 50 MiB (`50 * 1024 * 1024` bayt) katı bir dekompresyon sınırı uygulanır; stdin boru hatları ise özel `0600` geçici dosyalarda 512 MiB (`MAX_STDIN_BYTES`) ile sınırlandırılır.
* **Sistem Teşhisi:** Kurulu delegatörlerin durumunu, yollarını, sürümlerini ve ImageMagick `libheif` desteğini denetlemek için dilediğiniz zaman `konvert --doctor` komutunu çalıştırabilirsiniz.
* **Sürüm Kökeni ve Özet Doğrulama:** Release arşivleri, `.deb`, `.rpm` ve `.AppImage` paketleri `SHA256SUMS.txt` ve GitHub Actions SLSA Build Provenance doğrulaması ile yayınlanır (`gh attestation verify <dosya> --repo enesehs/konvert`).
* **Güvenlik Açığı Bildirimi:** Desteklenen sürümler ve özel güvenlik bildirimi süreci için [`SECURITY.md`](../SECURITY.md) dosyasına göz atın.

---

## Bilinen Sorunlar

- **KDE Frameworks KIO 6.29.0 (Hata 524239):** KDE Frameworks / KIO `6.29.0` sürümünü (`6.30` öncesi) kullanan sistemlerde Dolphin alt menü görünümü veya Çöp Kutusu işlemleri [KDE Bug 524239](https://bugs.kde.org/show_bug.cgi?id=524239) hatasından etkilenebilir. Menü için geçici çözüm olarak `config.toml` içinde `context_menu.dolphin_flat_menu = true` ayarını etkinleştirin (veya **Ayarlar -> Masaüstü Entegrasyonu** altından **Dolphin alt menüsünü düzleştir** seçeneğini açın) ve KDE Frameworks >= `6.30` sürümüne güncelleyin.

---

## Yol Haritası

Tamamlanan sürümler ve ayrıntılı sürüm notları (`v0.6.3` dahil — FFmpeg/ImageMagick girdi sertleştirmesi, 9 dilde tam GUI paritesi, hibrit `avifenc` ve bellek içi BMP/ICO hızlı yolları, `toml_edit` yorum koruyan kayıt ve birleşik `integration/` masaüstü eklentileri) [`CHANGELOG.md`](../CHANGELOG.md) dosyasında tutulmaktadır.

### Planlanan (v0.7.0 ve Ekosistem)
- [ ] **Zincirlenebilir Özel Profiller ve Profil Düzenleyici (`Presets 2.0`):** Çok adımlı iş akışlarını (ör. EXIF sil -> boyutlandır -> WebP -> orijinali Çöp Kutusu'na taşı) tek tıkla sağ-tık eylemi olarak çalıştırma, ayrıca `konvert-settings` içinde görsel profil düzenleyici ve sürükle-bırak toplu hazırlık sekmesi.
- [ ] **Pano Dönüştürme ve Tiling-WM Drop Zone:** Wayland/X11 panosundaki ekran görüntülerini doğrudan sıkıştırma/dönüştürme veya QR çözme (`--from-clipboard`), ayrıca Hyprland, Sway ve Niri kullanıcıları için isteğe bağlı mini sürükle-bırak penceresi (`--drop-zone`) ve başlatıcı eklentileri (KRunner / Walker / Rofi).
- [ ] **Kayıpsız Kırpma ve Genişletilmiş PDF Araçları:** Yeniden kodlamadan FFmpeg video/ses kesimi (`--trim baslangic..bitis`), `qpdf` ile PDF şifreleme/şifre çözme, kayıpsız PDF sayfa döndürme/filigran ve taranmış PDF'ler için isteğe bağlı çevrimdışı OCR (`ocrmypdf` / `tesseract`).
- [ ] **NDJSON İlerleme Akışı ve Kural Tabanlı İzleme Modu:** Betikler ve harici arayüzler için makine okunabilir `--json` NDJSON ilerleme akışı ile alt klasör destekli (`--watch --recursive`) uzantı bazlı otomatik yönlendirme kuralları.
- [ ] **GPU Oturum Havuzu ve Hızlı Önizleme:** Yüksek `-j` toplu işlerinde NVENC/VA-API eşzamanlı oturum sınırını gözeten otomatik havuz ve CPU yedeği, donanım `AV1` / `HEVC` profil iyileştirmeleri ve Hızlı Dönüştür penceresinde canlı boyut tahmini.
- [ ] **Mağaza, Dağıtım Paketleri ve CI Kıyaslama Kapısı:** Flathub ve KDE Store (`store.kde.org`) yayını, NixOS Flake (`flake.nix`), Fedora COPR/OBS paketlemesi ve CI üzerinde otomatik performans regresyon kıyaslamaları ile `cargo-audit` / `cargo-deny` güvenlik kontrolleri.

---

## Katkıda Bulunma

Katkılarınız memnuniyetle karşılanır! Değişiklik göndermeden önce [`CONTRIBUTING.md`](../CONTRIBUTING.md) dosyasına göz atın.

> [!TIP]
> **Hızlı İnceleme ve Düzenleme:** Kod tabanını tarayıcıda açmak için [`github.dev/enesehs/konvert`](https://github.dev/enesehs/konvert), tek tıkla LLM dostu depo özeti almak için [`gitingest.com/enesehs/konvert`](https://gitingest.com/enesehs/konvert) kullanabilirsiniz.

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

## Lisans

Bu proje **GNU Genel Kamu Lisansı v3.0 veya üstü (GPL-3.0-or-later)** ile lisanslanmıştır. Detaylar için [LICENSE](../LICENSE) dosyasına göz atabilirsiniz.

---

<div align="center">
  <a href="https://enesehs.dev/konvert">
    <img src="media/sign.webp" alt="Konvert" width="160" />
  </a>
  <br><br>
  <b>Geliştirici:</b> <a href="https://github.com/enesehs">enesehs</a> &bull;
  <b>Web Sitesi:</b> <a href="https://enesehs.dev">https://enesehs.dev</a>
</div>
