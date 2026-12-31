# AlterC

[English](README.md) | [فارسی](README.fa.md) | [العربية](README.ar.md) | [简体中文](README.zh-CN.md) | [Français](README.fr.md) | [Deutsch](README.de.md) | [Türkçe](README.tr.md)

**AlterC**, macOS için yerel-öncelikli bir komut katmanıdır. Bir kısayola basın, yazın ya da konuşun; AlterC isteği Mac'inizde doğrulanmış bir eyleme dönüştürür — Ayarlar panellerini açmaktan görünümü değiştirmeye, kendi yapay zekâ sağlayıcınızla planlanan günlük işlere kadar.

[AlterMode](https://altermode.xyz) tarafından geliştirildi. AGPL-3.0-or-later lisansıyla özgür yazılım.

![AlterC dock'unda “set volume to 25%” komutu ve doğrulanmış rapor kartı](docs/assets/screenshots/hero-tr.png)

## Ne yapar

Mac otomasyonu genelde ya ezberlenmiş kısayollardır ya da körlemesine tıklayan bir yardımcıdır. AlterC ikisinin arasında durur: küçük, yüzer bir dock komutu klavyeden, sesten veya ekrandan alınan metinden yakalar; varsa yerel iş akışını gerçek bir doğrulamayla çalıştırır, yoksa görevi sizin kontrol ettiğiniz bir planlayıcıya devreder. Sonuç doğrulanmadan hiçbir iş "tamamlandı" olarak gösterilmez.

- **Her yerden çağırın.** Global kısayol, koyu dock'u geçerli ekranda açar; yazın, yapıştırın veya mikrofonu kullanın.
- **Cihazda konuşun.** TinyASR dil paketleri yerelde çalışır, her kayıtta konuşulan dili algılar ve yeni bir sesli komutu otomatik çalıştırır; mevcut bir taslağa eklenen metin düzenleyip göndermeni bekler. آوا/tiny-ava ile sesli okuma isteğe bağlıdır.
- **Doğrulanmış yerel iş akışları.** Açık/koyu görünüm, Ayarlar panelleri, uygulama açma veya öne getirme, ses seviyesi ve gömülü Docs Pack herhangi bir model ya da ağ çağrısından önce Mac'inizde çalışır; doğrulama başarısız olursa gerçek hata gösterilir.
- **Kendi modelinizi getirin.** OpenAI uyumlu veya Anthropic anahtarı ekleyin (macOS Anahtar Zinciri'nde saklanır) ya da yerel Ollama'yı etkinleştirin. Takip istekleri son altı kabul edilmiş alışverişi bağlam olarak tutar ve bir görev çalışırken gönderilen mesaj sonraki adım için yönlendirme talimatı olarak kuyruğa alınır. Başarılı görevler, siz onaylayana kadar bekleyen öğrenilmiş tariflere dönüşebilir.
- **Ekrandan metin alın.** Bir bölge seçin; OCR metni bir sonraki isteğe eklenir.
- **İsteğe bağlı ajan köprüsü.** stdio MCP sunucusu, ajan koşucularının AlterC'nin yerel iş akışlarını ve araçlarını çağırmasını sağlar; Settings'te açana kadar kapalıdır.
- **Yerel öncelikli.** Telemetri yok, yükleme yok, otomatik güncelleme uç noktası yok. Arayüz İngilizce, Farsça, Arapça ve Çince; RTL/LTR, açık/koyu tema, klavye gezinmesi ve Reduce Motion desteği var.

## İndirme ve kurulum

Apple silicon Mac (arm64) ve macOS 13 Ventura veya daha yenisi gerekir.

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
3. İlk açılış: Genel derlemeler henüz notarize edilmemiştir, bu yüzden Gatekeeper uygulamayı engelleyebilir. **System Settings → Privacy & Security → Open Anyway** yolunu izleyin veya `AlterC.app`'e sağ tıklayıp **Open** seçin. Homebrew kurulumlarında normalde tarayıcı karantina bayrağı olmaz; Homebrew kurulumu yine engellenirse bir kez Open Anyway kullanın veya `brew install --cask --no-quarantine alterc` ile yeniden kurun. 1.0.3'ten itibaren sürümler tek bir kararlı imzalama kimliği kullanır; böylece sonraki güncellemeler izinlerini korur. 1.0.0–1.0.2'den yükseltme son bir izin veya Anahtar Zinciri için bir kez **Allow** isteyebilir.
4. Dört adımlı karşılamayı izleyin: indirilecek ses dillerini seçin (veya atlayın), global kısayolu kaydedin (⌃⌥C önerilir) ve AlterC'yi açın. Daha sonra `Settings → General → Run welcome again` ile tekrar çalıştırabilirsiniz.
5. **Settings → Permissions** bölümünde gerektiğinde Ekran Kaydı, Erişilebilirlik ve Mikrofon izinlerini verin. Ekran Kaydı **Relaunch AlterC** sonrasında etkin olur; bazı iş akışları Automation izni de ister.

Başlamak için hesap veya API anahtarı gerekmez. Yerel komutlar ve iş akışları çevrimdışı çalışır — `help`, `dark mode` veya `recipe list` deneyin. Ses paketleri ve isteğe bağlı modeller yalnızca Install'a bastıktan sonra indirilir.

## Belgeler

Kılavuzlar, başvuru ve sorun giderme **[AlterC Wiki](https://github.com/AlterMode/alterc/wiki)** üzerindedir (şimdilik İngilizce; çeviriler sonra eklenecek):

- [Getting Started](https://github.com/AlterMode/alterc/wiki/Getting-Started) — kurulum, karşılama, izinler
- [Using AlterC](https://github.com/AlterMode/alterc/wiki/Using-AlterC) — dock, ses girişi, görevler ve raporlar
- [Settings](https://github.com/AlterMode/alterc/wiki/Settings) — sekiz Ayarlar bölümü
- [Voice & Speech](https://github.com/AlterMode/alterc/wiki/Voice-and-Speech) — TinyASR paketleri, dil algılama, sesli okuma
- [Models & Providers](https://github.com/AlterMode/alterc/wiki/Models-and-Providers) — Ollama, bulut anahtarları, model gereksinimleri
- [Recipes & Workflows](https://github.com/AlterMode/alterc/wiki/Recipes-and-Workflows) — yerel komutlar, Docs Pack, öğrenilmiş tarifler
- [Agents & MCP](https://github.com/AlterMode/alterc/wiki/Agents-and-MCP) — isteğe bağlı stdio MCP sunucusu
- [Privacy & Data](https://github.com/AlterMode/alterc/wiki/Privacy-and-Data) — nelerin nerede saklandığı ve kaldırma adımları
- [Reference](https://github.com/AlterMode/alterc/wiki/Reference) — komutlar, kısayollar, sınırlar
- [Troubleshooting](https://github.com/AlterMode/alterc/wiki/Troubleshooting) ve [FAQ](https://github.com/AlterMode/alterc/wiki/FAQ)

## Geliştiriciler için

Derleme, test, arayüz denetimi, paketleme, imzalama ve sürüm adımları [DEVELOPMENT.md](DEVELOPMENT.md) dosyasında. Katkı kuralları [CONTRIBUTING.md](CONTRIBUTING.md), güvenlik bildirimi [SECURITY.md](SECURITY.md), macOS yan araçlarının ajan becerisi [SKILL.md](SKILL.md) dosyasında.

## Lisans

AlterC — Copyright (c) 2026 Morteza Bahmani (@mortezabahmani), AlterMode. **AGPL-3.0-or-later** altında lisanslıdır; [LICENSE](LICENSE) ve [NOTICE](NOTICE) dosyalarına bakın. Üçüncü taraf bileşenler kendi lisanslarını korur ([THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)). Her ikili sürüm aynı etikete ait kaynak arşiviyle yayımlanır.
