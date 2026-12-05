# Doki Launcher — Gizlilik Politikası

Yürürlük tarihi: 5 Aralık 2026 · Sürüm 1.3

Doki Launcher ("Doki"), Windows için ücretsiz bir oyun başlatıcısıdır. Bu metin Doki'nin hangi bilgileri kullandığını ve nereye bağlandığını anlatır.

## Kısaca
- **Hesap yok, reklam yok, kullanım takibi (telemetri) yok.**
- Doki'nin kullandığı bilgiler **senin bilgisayarında** kalır. Bizim bir sunucumuz yoktur. Senin hakkında bize hiçbir veri gelmez.
- Doki, aşağıda listelenen servislere yalnızca bir özelliği çalıştırmak için bağlanır.

## Bilgisayarında okunan bilgiler
- **Kurulu oyunlar:** Steam, Epic Games, GOG, EA, Ubisoft Connect, Battle.net, Xbox, Riot, Roblox ve Minecraft'ın kurulum kayıtları ve dosyaları okunur.
- **Profil kartı:** Steam'in bilgisayarındaki dosyalarından kullanıcı adın ve avatarın. Steam yoksa Windows kullanıcı adın. Sadece ekranda gösterilir.
- **Çalışan programlar:** başlattığın oyunun ne zaman kapandığını anlamak için. Liste kaydedilmez.
- **Minecraft:** resmî Minecraft Launcher'ın `launcher_profiles.json` dosyasına Doki profilleri eklenir. İlk değişiklikten önce dosyanın bir yedeği alınır. Doki, Microsoft ya da Minecraft hesap bilgilerini, şifreleri veya giriş anahtarlarını okumaz ve saklamaz.

## Bilgisayarına kaydedilenler
`%APPDATA%\Doki Launcher` klasöründe tutulurlar:
- oyun listesi, ayarların, kapak görselleri önbelleği
- girdiysen SteamGridDB API anahtarın
- Minecraft profillerin, modları ve mod geçmişi (geri alma için)

Doki'yi kaldırırken bu klasörü silmeyi seçebilirsin.

## Bağlanılan servisler
Doki yalnızca ilgili özelliği kullandığında şu servislere bağlanır. Bu servislere giden istekler kendi gizlilik politikalarına tabidir.

| Servis | Ne için | Ne gönderilir |
|---|---|---|
| Steam mağazası ve CDN | Oyun kapakları | Oyun adı ya da kimliği |
| SteamGridDB (isteğe bağlı) | Oyun kapakları | Oyun adı ve senin API anahtarın |
| Mojang / Minecraft | Sürüm listesi ve sürüm görselleri | Hiçbir kişisel bilgi |
| Fabric, Forge, NeoForge | Mod yükleyicisi kurulumu | İstenen Minecraft ve yükleyici sürümü |
| Modrinth | Mod arama ve indirme | Arama kelimen, Minecraft sürümü, yükleyici |
| Microsoft (winget) ve minecraft.net | Resmî Minecraft Launcher kurulumu (sadece sen "Kur"a basarsan) | Windows'un kendi kurulum isteği |

Bu isteklerde, internetin doğası gereği IP adresin ilgili servise görünür. Doki ayrıca hiçbir kişisel bilgi eklemez.

## Çocuklar
Doki bilerek hiçbir kişisel veri toplamaz. Bu yüzden yaşa özel bir veri işlemi de yoktur.

## Değişiklikler
İleride hesap, sohbet ya da arkadaş listesi gibi özellikler eklenirse bu politika, **6698 sayılı Kişisel Verilerin Korunması Kanunu (KVKK)** dahil olmak üzere güncellenir ve değişiklik Doki'de duyurulur.

## İletişim
Soruların için: https://github.com/Dokiskos/doki-launcher/issues

---

# Doki Launcher — Privacy Policy (English)

Effective: December 5, 2026 · Version 1.3

- **No accounts, no ads, no telemetry.** Doki has no server of its own and sends no data about you to us.
- **Read locally:** installed games (launcher registries and manifests), your Steam display name and avatar (from local Steam files) or your Windows user name, the running process list (only to detect when a launched game exits), and the official Minecraft Launcher's `launcher_profiles.json`, to which Doki adds its own profiles after taking a backup. Doki never reads or stores Microsoft or Minecraft credentials or tokens.
- **Stored locally** in `%APPDATA%\Doki Launcher`: game list, settings, art cache, your optional SteamGridDB API key, Minecraft profiles, mods and mod history.
- **Network services, contacted only when the related feature is used:** Steam store/CDN (cover art), SteamGridDB (optional, with your key), Mojang (version list and art), Fabric/Forge/NeoForge (loader installers), Modrinth (mod search and downloads), Microsoft winget and minecraft.net (installing the official Minecraft Launcher, only when you click Install). Your IP address is visible to these services as with any internet request; Doki adds no personal data.
- **Changes:** if accounts, chat or friends are added, this policy will be updated (including for Turkey's KVKK) and the change announced in Doki.
- **Contact:** https://github.com/Dokiskos/doki-launcher/issues
