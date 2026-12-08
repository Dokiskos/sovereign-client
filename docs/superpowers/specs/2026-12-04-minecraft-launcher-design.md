# Doki Launcher: Minecraft bölümü (tasarım)

Tarih: 4 Aralık 2026. Durum: kullanıcı onayladı (4 Aralık 2026).

## Amaç ve neden

Doki Launcher'ın içinde, OneClient (Polyfrost) tarzı bir Minecraft launcher'ı. Kullanıcı ayrı bir program kurmadan, istediği sürüm ve modlarla Minecraft'ı Doki'den açar.

Kullanıcı ve arkadaşları FPS'e önem veren oyuncular. Bugün mod yönetimi için başka launcher'lar kullanıyorlar. Doki zaten kütüphane, tepsiye gizlenme ve FPS profilleri sunuyor. Minecraft'ı da içine almak, her şeyin tek yerde toplanması demek.

Yol haritasındaki yeri: 8. madde. Sıra değişti: Minecraft, sosyal kısımdan önce yapılacak. Sosyal kısım (sohbet, sunucular, ses, satranç) ayrı bir proje olarak sonra tasarlanacak.

## Hedefler

1. **Profil sistemi.** Her profil kendi Minecraft sürümüne, mod yükleyicisine ve mod klasörüne sahip ayrı bir kurulumdur.
2. **Üç profil türü:**
   - **Doki Client:** Fabric üzerinde hazır FPS ve HUD paketi. Lisansı toplu dağıtıma açıkça izin vermeyen modlar (Entity Culling, LambDynamicLights, LambdaBetterGrass) pakete girmez, ama profil oluşturulurken "isteğe bağlı modlar" olarak **işaretsiz** onay kutularıyla sunulur. Kullanıcı seçerse Modrinth'ten indirilir (kullanıcının kararı, 4 Aralık 2026). **1.16.5 ile 26.3 arasındaki bütün sürümler** desteklenir (kullanıcının kararı, yaklaşık 40 sürüm). Her biri için ayrı manifest ve ayrı doğrulama gerekir. Kurucu, yeni ve çok oynanan sürümlerden başlayıp geriye doğru ilerleyebilir; doğrulanmamış sürümler "yakında" görünür. Kullanıcı sadece sürümü seçer.
   - **Özel:** kullanıcının kendi kurduğu profil. Dört başlangıç yolu var:
     - CurseForge'dan modpack
     - Modrinth'ten modpack
     - Dosyadan içe aktarma (.zip / .mrpack)
     - Sıfırdan (Minecraft sürümü ve Fabric / Forge / NeoForge ile sürümü seçilir. Quilt bu turda yok. *Claude'un kararı.*)
   - **Rust:** Rust motorlu Minecraft 26.3 (Horizon). Mod yok. Ayrı bir profil türüdür, Java profillerindeki bir anahtar değil. Varsayılan adı "Rust", alt yazısı "Rust motoru · 26.3".
3. **Mod tarayıcısı.** Profilin içinde "Mod ekle" düğmesi. Modrinth ve CurseForge'da arama yapılır, sürüme ve yükleyiciye uygun dosya otomatik seçilir, bağımlılıklar da kurulur. Mod kaldırma ve güncelleme de buradan yapılır.
4. **Microsoft hesabıyla giriş.** Lisanslı oyun şart.
5. **Hiç çökmemesi.** Kullanıcının tek kesin şartı bu. Aşağıda ayrı bölümde.

## Hedef dışı (bu turda yok)

- Forge ve NeoForge için "FPS paketi" ya da otomatik FPS modu önerisi. Kullanıcı açıkça istemedi. Özel profillere sadece kullanıcının seçtiği modlar girer.
- Doki Client'ın Forge sürümü.
- Doki sohbetine oyun içinden yazma, kozmetikler, kendi Doki modlarımız. Bunlar sosyal kısmın sunucusuyla birlikte gelecek. Tasarım bunlara kapı açık bırakmalı (bkz. "Sonraya hazırlık").
- 1.16.5'ten eski sürümler (1.8.9 dahil) için Doki Client.
- Rust profilinde mod, Doki sohbeti ya da kozmetik.

## Kesin hayırlar

- **Crack ya da lisanssız oyun yok.** Çevrimdışı ("offline") hesap ile oyun açtırma yok. Bu tartışıldı ve kapandı.
- **OneLauncher'dan (GPL-3.0) kod kopyalamak yok.** Sadece fikir alınır. Kullanıcı açık kaynak kararını sonraya bırakmak istiyor; GPL kodu bu seçeneği kapatır.
- **Gizli anahtarlar koda gömülmez** (CurseForge API anahtarı vb.). Kod ileride açılabilir.
- **Erişim jetonları günlüğe yazılmaz.** Başlatma günlükleri jetonları ve ortam değişkenlerindeki gizli değerleri maskeler.

## "Çökmesin" kuralı

Kullanıcının söylediği tek kırmızı çizgi bu. Hem launcher'ın kendisi hem de Doki'nin kurduğu oyun çökmemeli. Bunun anlamı:

1. **Doğru Java.** Doki Java'yı kendisi indirir ve profil başına doğru sürümü seçer. Hangi Minecraft sürümünün hangi Java'yı istediği Mojang'ın sürüm bilgisinden (`javaVersion`) okunur, elle tablo tutulmaz. Kullanıcının sistemindeki Java'ya güvenilmez. (Resmî launcher üzerinden açılan ilk aşamada bu işi resmî launcher yapar; Doki'nin kendi Java yönetimi kendi girişimize geçince gelir.) Bilinen hatalı Java derlemeleri kullanılmaz. Örnek: OneClient, G1 çöp toplayıcı hatası yüzünden 25.0.5'ten eski Java 25 derlemelerini değiştiriyor.
2. **Doki Client paketleri sürüm başına sabitlenir.** Her desteklenen Minecraft sürümü için hangi modun hangi dosyasının kurulacağı bir manifest dosyasında tutulur. "En son sürümü indir" yapılmaz. Manifest, o sürümde oyunu gerçekten açıp ana menüye ve bir dünyaya girerek doğrulanmadan yayınlanmaz.
3. **Mod eklerken çakışma ve bağımlılık kontrolü.** Bir mod eklenirken gereken bağımlılıklar da eklenir. Bilinen bir uyumsuzluk varsa kurulmadan önce kullanıcı uyarılır. Modrinth ve CurseForge bu bilgiyi kısmen veriyor.
4. **Geri alınabilir değişiklik.** Mod ekleme, kaldırma ve güncelleme öncesinde profilin mod listesi kaydedilir. "Son değişikliği geri al" tek tıkla çalışır.
5. **Oyun çökerse anlaşılır mesaj.** Doki çökme raporunu okur ve "X modu çöktürdü" gibi sade bir açıklama, ardından "geri al" ya da "modu kapat" seçeneği sunar. Çiğ günlüğü göstermekle yetinmez.
6. **RAM varsayılanı.** Profile ayrılacak RAM bilgisayarın belleğine ve mod sayısına göre otomatik seçilir. Ne çok az (çökme) ne çok fazla (takılma) olmalı. Kullanıcı değiştirebilir.
7. **Launcher'ın kendisi.** İndirme ve kurulum hataları (ağ kesilmesi, yarım dosya, dolu disk) launcher'ı çökertmez. Yarım kalan kurulum yeniden denenebilir. Dosyalar özet değeriyle (hash) doğrulanır. Mevcut koddaki `write_atomic` deseni sürer.

## Arayüz

Görsel taslaklar: `C:\DokiLauncher\.superpowers\brainstorm\1556-1796407925\content\` (`profiller.html`, `yeni-profil.html`). Seçilen düzenler aşağıda.

### Minecraft sayfası (seçilen: B, "liste ve sahne")

- Soldaki ana menüde zaten "Minecraft" düğmesi var (`app/src/components/Rail.tsx`, şu an "yakında" ve kapalı). Bu düğme açılır.
- **Sol sütun:** en üstte "+ Yeni profil" düğmesi, altında iki grup: "Doki Client" ve "Benim profillerim". Her satırda küçük bir görsel, profil adı ve tür/yükleyici bilgisi var. Rust profillerinin alt yazısı turuncu.
- **Sağ taraf, "sahne":**
  - Seçili profilin büyük görseli
  - Tür etiketi (DOKI / ÖZEL / MODPACK / RUST)
  - Büyük başlık
  - Bilgi kutucukları: yükleyici, mod sayısı, son oynama
  - Altta OYNA, Modlar, Ayarlar ve ⋯ düğmeleri
- Görünüm Doki'nin mevcut "Sahne" temasını izler (`app/src/theme.css`: koyu zemin, pembe `--brand`, Krona One başlıklar). Seçili profilin görseli arka planı bulanık olarak renklendirir, kütüphanedeki gibi.
- Etiket renkleri: Doki pembe, Özel açık mavi, Modpack yeşil, Rust turuncu.

### Yeni profil (seçilen: A, açılır pencere ve adımlar)

- Profil sayfasının üstünde açılır pencere, arkası bulanık. Üstte adım çubuğu var.
- **Adım 1:** tür seçimi, üç kart: Doki Client / Özel / Rust.
- **Adım 2:**
  - **Doki Client:** sürüm seçimi (1.16.5–26.3).
  - **Özel:** dört kaynak kartı (CurseForge, Modrinth, Dosyadan, Sıfırdan), ardından seçime göre:
    - Sıfırdan: ad, Minecraft sürümü, yükleyici ve sürümü
    - Modpack aramaları: arama listesi
  - **Rust:** ek seçim yok (yalnızca 26.3), ad alanı.
- Son düğme "Oluştur". Kurulum ilerlemesi profil satırında ve sahnede görünür. Kullanıcı beklerken pencereyi kapatabilir.

### Profilin içi

- **Modlar:** yüklü modlar listesi (aç/kapat, kaldır, güncelle). "Mod ekle" ile Modrinth/CurseForge araması açılır. Doki Client profillerinde paketteki modlar işaretli görünür. Kullanıcı bunları kapatabilir ama kaldıramaz, kendi modlarını da ekleyebilir.
- **Ayarlar:** RAM (otomatik / elle), Java (otomatik / elle), pencere boyutu, ek JVM argümanları (gelişmiş), profil adı ve görseli, profil klasörünü aç, profili sil.
- **Görsel (kullanıcının kararı):** profil kartlarında Mojang'ın resmî sürüm görselleri kullanılır, OneClient'taki gibi.
  - Görseller uygulamaya gömülmez. Çalışırken Mojang'ın kendi sunucularından çekilir: resmî launcher'ın yama notu verisinde her sürümün görseli var. Kurucu bu kaynağı doğrular. Steam kapaklarının Steam'den gelmesiyle aynı mantık.
  - Görsel bulunamazsa yedek olarak düz renk veya desen kullanılır.
  - Kullanıcı kendi resmini de seçebilir. Bu, kütüphanedeki "art override" mantığına benzer.
  - Not: Doki ileride para kazanan, herkese açık bir ürüne dönüşürse bu karar yeniden gözden geçirilmeli.

## Kararlaşmış teknik çerçeve

- Mevcut yığın sürer: Tauri 2 + React arayüz, Rust iş mantığı. Minecraft mantığı `aurum-library`'nin yanında yeni bir crate'te durur (öneri: `crates/aurum-minecraft`). Arayüz komutları `app/src-tauri/src/commands.rs` üzerinden açılır.
- Başlatılan Minecraft, Doki'nin mevcut oyun izleme ve tepsiye gizlenme davranışını kullanır (`watch.rs`). 0.2.1'de Minecraft kütüphaneden gizlendi. Minecraft artık bu sayfadan yönetilir, kütüphanede ayrıca görünmez.
- Veriler `%APPDATA%\Doki Launcher\minecraft\` altında tutulur. Sürümler, kütüphaneler, assetler ve Java ortak bir önbellekte durur; profiller kendi klasörlerinde.
- Mod kaynakları:
  - **Modrinth:** açık API, anahtar gerekmez.
  - **CurseForge:** üçüncü taraf launcher'lar için API anahtarı başvurusu gerekir (bkz. "Dış bağımlılıklar"). Yazarı üçüncü taraf indirmeye izin vermeyen (`allowModDistribution: false`) modlar otomatik indirilmez. Kullanıcıya CurseForge sayfası açılır, indirdiği dosya profile alınır.
- Microsoft girişi (ikinci adımda, kendi girişimize geçince): oturum yenileme jetonu Windows'un güvenli deposunda (Credential Manager / DPAPI) tutulur, düz dosyada tutulmaz.

## Dış bağımlılıklar ve riskler

1. **Microsoft / Minecraft API izni.** Yeni bir uygulama kimliği (Azure) ile Minecraft hizmetlerine giriş yapabilmek için Mojang'a başvuru gerekiyor. Onay süresi birkaç gün ile bir hafta arası. Kullanıcı başvuruyu sonraya bıraktı. Bu yüzden ilk sürüm oyunu resmî launcher üzerinden açar (bkz. "Oyunu başlatma ve giriş"), böylece hiçbir şey başvuruyu beklemez.
2. **CurseForge API anahtarı.** Başvuru gerekiyor (docs.curseforge.com'daki "3rd party" formu). Konsolda "Generate" ile alınan anahtar, başvuru onaylanmadan 403 dönüyor (4 Aralık 2026'da denendi). 16 Temmuz 2026'dan beri CurseForge CDN'inden (`edge.forgecdn.net`) dosya indirmek de `x-api-key` başlığı istiyor, yani mod dosyalarını indirirken de anahtar gönderilmeli. Gelmezse ilk sürüm yalnızca Modrinth ile çıkar, CurseForge sonra eklenir.
3. **Horizon (Rust motoru).**
   - **Doğru proje: https://playhorizon.dev/** (kullanıcının verdiği bağlantı; aynı adı taşıyan başka projelerle karıştırılmamalı).
   - Önceki oturumdaki araştırmaya göre: açık kaynak, resmî olmayan, Minecraft Java 26.3'ün Rust ile yeniden yazılmış hâli. Bu bilgiler playhorizon.dev üzerinden yeniden doğrulanmalı. Oyun dosyalarını dağıtmıyor, kullanıcının satın aldığı kopyadan kaynakları alıyor.
   - Rust profili ilk oluşturulduğunda Doki motoru arka planda indirir, kullanıcı ayrı bir program kurmaz.
   - **Yapımcının lisansı, motoru otomatik indirmeye ve başka bir launcher'dan başlatmaya izin vermeli.** Bu doğrulanmadan Rust profili yayınlanmaz.
   - Horizon'un nasıl başlatıldığı, hesap ve oturum bilgisini nasıl aldığı ve güncelleme kanalı plan aşamasında araştırılır.
4. **Doki Client mod listesi.** Paketin kesin içeriği plan aşamasında sürüm sürüm araştırılır. Aday kaynaklar:
   - **FPS:** Sodium, Lithium, Entity Culling, ImmediatelyFast, FerriteCore
   - **HUD:** OneClient'ın listesindeki EvergreenHUD, VanillaHUD, Custom Scoreboard, Detail Armor Bar ve benzerleri
   - **Kullanım kolaylığı:** Zoomify ve benzerleri

   Her modun hangi sürümleri desteklediği Modrinth'ten doğrulanır; 1.16.5 gibi eski sürümlerde bazıları yok. Paketteki her modun lisansı, modu kullanıcının bilgisayarına Modrinth'ten indirmemize izin vermeli. Modlar bizim sunucumuzdan değil, kaynağından indirilir.
5. **OneConfig.** OneClient'taki "tüm mod ayarları tek ekranda" deneyimi OneConfig'ten geliyor: LGPL-3.0 artı ek şartlar, yalnızca 1.21.1–26.3 Fabric ve 1.8.9. Doki Client paketine girip giremeyeceği (ek şartlar, sürüm kapsamı) plan aşamasında incelenir. Girmezse sürüm başına en iyi ayar ekranı modu (örneğin Mod Menu) kullanılır.

## Sonraya hazırlık

- Sosyal kısım gelince Doki sohbeti oyun içinden yazılabilecek. Kozmetikler de oyunda görünecek. İkisi de kendi Fabric modumuzla olacak. Profil ve paket sistemi, Doki Client paketine ileride bizim modumuzu eklemeye uygun kurulmalı.
- Fotoğraf ve video paylaşımı sosyal kısmın konusu, burada yok.

## Okuyucu kontrolünden sonra verilen kararlar

Aşağıdakiler *Claude'un kararı*; kullanıcı belgeyi okurken değiştirebilir.

- **İlk sürüm ve aşamalar:**
  - **1. aşama:** Doki Client, Modrinth mod tarayıcısı, Özel profilde "Sıfırdan" ve "Dosyadan" seçenekleri.
  - **2. aşama:** CurseForge, anahtar gelince.
  - **3. aşama:** Rust, Horizon lisansı doğrulanınca.

  Henüz hazır olmayan seçenekler ilgili adımda kapalı ve "yakında" etiketiyle görünür, gizlenmez. Ana menüdeki Minecraft düğmesi 1. aşama bitince açılır.
- **Dosyadan içe aktarma:** `.mrpack` 1. aşamada. CurseForge modpack `.zip`'i 2. aşamada, çünkü içindeki modları çözmek için CurseForge API anahtarı gerekiyor. Prism/MultiMC örnekleri ve mevcut launcher'lardan dünya taşıma bu turda yok.
- **Oyunu başlatma ve giriş (kullanıcının kararı, iki adım):**
  - **Şimdi: resmî launcher üzerinden.** Doki profili hazırlar: sürüm, yükleyici, modlar ve ayrı oyun klasörü. Sonra profili resmî Minecraft Launcher'ın profil listesine (`launcher_profiles.json`, `gameDir` profilin klasörü) ekler, Fabric ve Forge kurucularının yaptığı gibi.
    - OYNA'ya basınca resmî launcher açılır ve Doki profili seçili gelir. Kullanıcı orada "Oyna"ya basar.
    - Giriş ve hesap tamamen resmî launcher'da kalır. Doki hiçbir jeton tutmaz, başvuru gerekmez.
    - Resmî launcher kurulu değilse Doki bunu söyler ve indirme sayfasını açar.
    - Oyun süreci yine Doki tarafından izlenir (tepsiye gizlenme, çökme mesajı).
    - Kurucu, resmî launcher'ın belirli bir profili seçili açtırma yolunu araştırır. Yoksa Doki profilini en son kullanılan yaparak listenin başına koyar.
  - **Sonra: Doki'nin kendi Microsoft girişi.** Kullanıcı Azure kaydını ve Mojang başvurusunu yapıp onay gelince Doki doğrudan, tek tıkla başlatmaya geçer. Bu aşamada:
    - Birden çok hesap desteklenir.
    - Hesap, sol sütunun altında görünür.
    - Giriş ilk OYNA'da istenir.
    - Jeton Windows'un güvenli deposunda tutulur.

    Başlatma kodu, ikinci yolun sonradan takılabileceği şekilde ayrı tutulmalı.
  - Hiçbir aşamada başka bir launcher'ın uygulama kimliği kullanılmaz, çevrimdışı hesapla oyun açılmaz.
- **Başvurular:** Azure uygulama kaydı, Mojang'a Minecraft API başvurusu ve CurseForge API anahtarı başvurusu kullanıcının hesabıyla yapılır. Kullanıcı bunları sonraya bıraktı; **Claude, 1. aşama bitince kullanıcıya hatırlatmalı.**

## Kurucuya kalanlar

- Crate ve modül yapısı, veri dosyalarının biçimi, indirme kuyruğu, paralellik.
- Doki Client manifestinin biçimi ve güncellenme yolu: uygulamayla birlikte mi gelir, sunucudan mı çekilir.
- RAM otomatik seçim formülü (makul sınırlar içinde).
- Çökme raporu ayrıştırmanın kapsamı (en sık görülen nedenlerle başlamak yeterli).
- Varsayılan profil görselleri.
- Test stratejisi. Mevcut projede TDD ve gerçek sistemde uçtan uca deneme alışkanlığı var, sürdürülmeli.
