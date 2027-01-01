# AlterC

[English](README.md) | [فارسی](README.fa.md) | [العربية](README.ar.md) | [简体中文](README.zh-CN.md) | [Français](README.fr.md) | [Deutsch](README.de.md) | [Türkçe](README.tr.md)

**AlterC**, macOS için yerel-öncelikli bir komut katmanı ve etkileşimli masaüstü asistanıdır. Bir kısayola basın, yazın ya da konuşun; AlterC isteği Mac'inizde doğrulanmış bir eyleme dönüştürür — belirleyici yerel iş akışlarından kendi yapay zekâ sağlayıcınızla çok adımlı oturumlara kadar.

[AlterMode](https://altermode.xyz) tarafından geliştirildi. AGPL-3.0-or-later lisansıyla özgür yazılım.

![AlterC dock'unda “set volume to 60%” komutu ve doğrulanmış rapor kartı](docs/assets/screenshots/hero-tr.png)

## Ne yapar

Mac otomasyonu genelde ya ezberlenmiş kısayollardır ya da körlemesine tıklayan bir yardımcıdır. AlterC ikisinin arasında durur: küçük, yüzer bir dock komutu klavyeden, sesten veya ekrandan alınan metinden yakalar; yerel kuralları ve iş akışlarını gerçek doğrulamayla çalıştırır, kalan işi sizin kontrol ettiğiniz bir planlayıcıyla etkileşimli oturuma dönüştürür. Sonuç doğrulanmadan hiçbir iş "tamamlandı" olarak gösterilmez.

- **Her yerden çağırın.** Global kısayol, koyu dock'u geçerli ekranda açar; yazın, yapıştırın veya mikrofonu kullanın.
- **Tek seferlik istemler değil, etkileşimli oturumlar.** Takip istekleri son altı kabul edilmiş alışverişi bağlam olarak tutar ve bir görev çalışırken gönderilen mesaj sonraki adımı yönlendirir. Uyarlanabilir bütçeler yumuşak sınırlarda veya ilerlemesiz turlarda açık bir **Continue** için duraklar ve sert sınırları asla aşmaz; izleyiciler planlayıcıyı çağırmadan yerelde pencere, öğe, uygulama, bölge, zamanlayıcı veya kısayol koşulunu bekleyebilir.
- **Demoyla öğret, sonra doğrula.** Settings → Skills tıklamaları, tuşları ve uygulama geçişlerini süreç içinde kaydeder, erişilebilirlik verileriyle zenginleştirir ve güvenli alan karakterlerini veya ekran görüntülerini asla saklamaz. Demo bir **Draft** beceriye derlenir; yalnızca bağımsız **Test & verify** çalıştırması tüm kanıtlarla geçerse **Verified** olur. Geçmiş **Run again** ve **Teach from this** ekler.
- **Cihazda konuşun, isteğe bağlı eller serbest.** TinyASR dil paketleri yerelde çalışır, her kayıtta konuşulan dili algılar ve yeni bir sesli komutu otomatik çalıştırır; mevcut taslağa eklenen metin düzenleyip göndermeni bekler. İsteğe bağlı **Hands-free sessions** mikrofonu yalnızca Listening sırasında açar, Waiting sırasında kapalı tutar (ve planlayıcıyı çağırmaz); آوا/tiny-ava ile sesli okuma isteğe bağlıdır.
- **Doğrulanmış yerel iş akışları ve yerel Anımsatıcılar.** Görünüm, Settings panelleri, uygulama açma/öne getirme, ses seviyesi ve gömülü Docs Pack herhangi bir model ya da ağ çağrısından önce Mac'inizde çalışır. Belirleyici kurallar parametresiz ayar/görünüm niyetlerini İngilizce, Farsça, Arapça ve Çince'de model veya indirme olmadan işler. "remind me in 20 minutes to call Ali" gibi istekler EventKit ile süreç içinde planlayıcı olmadan yerel bir anımsatıcı oluşturur.
- **Yazılı ve eller serbest satranç.** `e2 to e4` veya `e2 به e4` gibi somut bir hamle Chess'i başlatır ve mikrofon ya da planlayıcı çağrısı olmadan kalibre edilmiş tek hamleyi oynar; hamlesiz oyun isteği tahmin etmek yerine kalibrasyon durumunu gösterir. Eller serbest oturumlar isteğe bağlıdır. Tahtayı bir kez `AlterC --calibrate-chess <x> <y> <w> <h>` ile kalibre edin.
- **Kendi modelinizi getirin veya Ollama kullanın.** OpenAI uyumlu veya Anthropic anahtarı ekleyin (macOS Anahtar Zinciri'nde saklanır) ya da yerel Ollama'yı etkinleştirin. Sağlayıcı ayarı token sınırlarını, akıl yürütme düzeyini, sıcaklığı ve ek body alanlarını kapsar; token kullanımı günlüklerde görünür. Ekran görüntüleri yalnızca hem `privacy.share_screenshots` hem sağlayıcının görü ayarı açıksa ve bir araç açıkça isterse paylaşılır.
- **Permissions Doctor ve süreç içi otomasyon.** Erişilebilirlik, menü eylemleri, giriş, mikrofon, ekran görüntüleri ve Teach'in tümü AlterC.app içinde çalışır; sürüm paketinde yardımcı ikili dosya veya model ağırlığı yoktur. Settings → Permissions paket/imza kimliğini, kopya ve ad-hoc uyarılarını, Ekran Kaydı, Erişilebilirlik, Mikrofon, Giriş İzleme ve Anımsatıcılar için canlı probları ve yalnızca AlterC'nin kendi paket kimliği için hizmet başına sıfırlama düğmelerini gösterir.
- **İsteğe bağlı ajan köprüsü.** stdio MCP sunucusu yerel iş akışı, URL ve tarif araçlarını sunar; eski sidecar araçları `ALTERC_LEGACY_UI=1` olmadan gizli kalır. Settings'te açana kadar kapalıdır.
- **Yerel öncelikli.** Telemetri yok, yükleme yok, uygulama içi otomatik güncelleme uç noktası yok. Arayüz İngilizce, Farsça, Arapça ve Çince; RTL/LTR, açık/koyu tema, klavye gezinmesi ve Reduce Motion desteği var.

## İndirme ve kurulum

Apple silicon Mac (arm64) ve macOS 14 Sonoma veya daha yenisi gerekir.

**Homebrew:**

```sh
brew tap AlterMode/alterc
brew trust altermode/alterc   # Homebrew 7+ üçüncü taraf tap güven onayı
brew install --cask alterc
```

Tap deposu: [AlterMode/homebrew-alterc](https://github.com/AlterMode/homebrew-alterc). Tek komutla da kurabilirsiniz: `brew install --cask AlterMode/alterc/alterc`. Güncelleme: `brew upgrade --cask alterc`; kaldırma: `brew uninstall --cask alterc` (`brew uninstall --zap --cask alterc` yapılandırma, geçmiş ve indirilen ses modellerini de siler).

**GitHub Releases'ten DMG veya ZIP:**

1. [GitHub Releases](https://github.com/AlterMode/alterc/releases/latest) sayfasını açın ve en son **DMG**'yi (`AlterC-<version>-macos-arm64.dmg`) veya ZIP'i indirin. Her sürüm ayrıca `SHA256SUMS-<version>.txt` ve ilgili kaynak arşivini içerir.
2. DMG'yi açın ve **AlterC**'yi Applications klasörüne sürükleyin.
3. İlk açılış: Genel derlemeler henüz notarize edilmemiştir, bu yüzden Gatekeeper uygulamayı engelleyebilir. **System Settings → Privacy & Security → Open Anyway** yolunu izleyin veya `AlterC.app`'e sağ tıklayıp **Open** seçin. Homebrew kurulumlarında normalde tarayıcı karantina bayrağı olmaz; Homebrew kurulumu yine engellenirse bir kez Open Anyway kullanın. 1.0.3'ten itibaren sürümler tek bir kararlı imzalama kimliği kullanır; böylece sonraki güncellemeler izinlerini korur. 1.0.0–1.0.2'den yükseltme son bir izin veya Anahtar Zinciri için bir kez **Allow** isteyebilir.
4. Dört adımlı karşılamayı izleyin: indirilecek ses dillerini seçin (veya atlayın), global kısayolu kaydedin (⌃⌥C önerilir) ve AlterC'yi açın. Daha sonra `Settings → General → Run welcome again` ile tekrar çalıştırabilirsiniz.
5. **Settings → Permissions** bölümünde gerektiğinde Ekran Kaydı, Erişilebilirlik, Mikrofon, Giriş İzleme (Teach modu) ve Anımsatıcılar (yerel anımsatıcılar) izinlerini verin. Ekran Kaydı **Relaunch AlterC** sonrasında etkin olur; bazı iş akışları Automation izni de ister. Sayfa süreç içi probları gösterir ve yalnızca AlterC'nin kendi paket kimliği için hizmet başına sıfırlama/yeniden izin verme sunar.

Başlamak için hesap veya API anahtarı gerekmez. Yerel komutlar ve iş akışları çevrimdışı çalışır — `help`, `dark mode` veya `recipe list` deneyin. Ses paketleri ve isteğe bağlı modeller yalnızca Install'a bastıktan sonra indirilir.

## Belgeler

Kılavuzlar, başvuru ve sorun giderme **[AlterC Wiki](https://github.com/AlterMode/alterc/wiki)** üzerindedir (şimdilik İngilizce; çeviriler sonra eklenecek):

- [Getting Started](https://github.com/AlterMode/alterc/wiki/Getting-Started) — Homebrew veya DMG kurulumu, karşılama, izinler
- [Using AlterC](https://github.com/AlterMode/alterc/wiki/Using-AlterC) — dock, ses girişi, görevler, raporlar ve duraklat/devam et
- [Settings](https://github.com/AlterMode/alterc/wiki/Settings) — dokuz Ayarlar bölümü
- [Voice & Speech](https://github.com/AlterMode/alterc/wiki/Voice-and-Speech) — TinyASR paketleri, dil algılama, sesli okuma ve eller serbest oturumlar
- [Models & Providers](https://github.com/AlterMode/alterc/wiki/Models-and-Providers) — Ollama, bulut anahtarları, planlayıcı araçları, bütçeler ve gizlilik kapısı
- [Recipes & Workflows](https://github.com/AlterMode/alterc/wiki/Recipes-and-Workflows) — yerel kurallar, Docs Pack, Anımsatıcılar ve tarifler
- [Skills & Teach](https://github.com/AlterMode/alterc/wiki/Skills-and-Teach) — demo kaydı, Draft/Verified beceriler, Test & verify
- [Sessions & Chess](https://github.com/AlterMode/alterc/wiki/Sessions-and-Chess) — oturumlar, izleyiciler, eller serbest ses, satranç kalibrasyonu
- [Agents & MCP](https://github.com/AlterMode/alterc/wiki/Agents-and-MCP) — isteğe bağlı stdio MCP sunucusu ve varsayılan araçları
- [Privacy & Data](https://github.com/AlterMode/alterc/wiki/Privacy-and-Data) — nelerin nerede saklandığı ve kaldırma adımları
- [Reference](https://github.com/AlterMode/alterc/wiki/Reference) — komutlar, kısayollar, izinler ve sınırlar
- [Troubleshooting](https://github.com/AlterMode/alterc/wiki/Troubleshooting) ve [FAQ](https://github.com/AlterMode/alterc/wiki/FAQ)

## Geliştiriciler için

Derleme, test, paketleme, imzalama, sürüm akışları, süreç içi GUI arka ucu ve oturum/beceri notları [DEVELOPMENT.md](DEVELOPMENT.md) dosyasında. Katkı kuralları [CONTRIBUTING.md](CONTRIBUTING.md), güvenlik bildirimi [SECURITY.md](SECURITY.md). Eski sidecar araçları (yalnızca `ALTERC_LEGACY_UI=1` hata ayıklaması için) [SKILL.md](SKILL.md) dosyasında anlatılır.

## Lisans

AlterC — Copyright (c) 2026 Morteza Bahmani (@mortezabahmani), AlterMode. **AGPL-3.0-or-later** altında lisanslıdır; [LICENSE](LICENSE) ve [NOTICE](NOTICE) dosyalarına bakın. Üçüncü taraf bileşenler kendi lisanslarını korur ([THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)). Her ikili sürüm aynı etikete ait kaynak arşiviyle yayımlanır.
