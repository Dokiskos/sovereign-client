# Sovereign Client — Privacy Policy

Effective: December 5, 2026 · Version 1.3

Sovereign Client ("Sovereign") is a free game launcher for Windows. This page explains what information Sovereign uses and what it connects to.

## In short
- **No accounts, no ads, no usage tracking (telemetry).**
- The information Sovereign uses **stays on your computer**. We have no server, and no data about you reaches us.
- Sovereign connects to the services listed below only to make a feature work.

## Read on your computer
- **Installed games:** install records and files of Steam, Epic Games, GOG, EA, Ubisoft Connect, Battle.net, Xbox, Riot, Roblox and Minecraft.
- **Profile card:** your Steam display name and avatar from Steam's local files, or your Windows user name if Steam is not installed. Only shown on screen.
- **Running programs:** to notice when a game you launched has closed. The list is not stored.
- **Minecraft:** Sovereign adds its profiles to the official Minecraft Launcher's `launcher_profiles.json`, taking a backup before its first change. Sovereign never reads or stores Microsoft or Minecraft account details, passwords or sign-in tokens.

## Stored on your computer
In the `%APPDATA%\Doki Launcher` folder:
- game list, your settings, cover-art cache
- your SteamGridDB API key, if you entered one
- your Minecraft profiles, their mods and mod history (for undo)
- a log file (`logs\sovereign.log`) of what the app did and any errors, for troubleshooting; it is never sent anywhere

You can choose to delete this folder when uninstalling Sovereign.

## Services Sovereign connects to
Only when you use the related feature. Requests to these services are covered by their own privacy policies.

| Service | Used for | What is sent |
|---|---|---|
| Steam store and CDN | Cover art | Game name or ID |
| SteamGridDB (optional) | Cover art | Game name and your API key |
| Mojang / Minecraft | Version list and version art | No personal information |
| Fabric, Forge, NeoForge | Mod loader installation | Requested Minecraft and loader version |
| Modrinth | Mod search and downloads | Your search text, Minecraft version, loader |
| Microsoft (winget) and minecraft.net | Installing the official Minecraft Launcher (only if you click Install) | Windows' own install request |
| GitHub (Dokiskos/sovereign-client releases) | Checking for and downloading Sovereign updates (can be turned off in Settings) | Sovereign's version in the request header |
| Discord app on your computer (Rich Presence) | Showing on your Discord profile that you use Sovereign and which game you are playing (can be turned off in Settings) | The game's name and when it started; Discord shares this with people who can see your profile |

As with any internet request, your IP address is visible to these services. Sovereign adds no personal information.

## Children
Sovereign does not knowingly collect any personal data, so there is no age-specific data processing.

## Changes
If features such as accounts, chat or a friends list are added, this policy will be updated (including for Turkey's personal data protection law, KVKK No. 6698) and the change will be announced in Sovereign.

## Contact
Questions: https://github.com/Dokiskos/sovereign-client/issues

---

# Sovereign Client — Gizlilik Politikası (Türkçe)

Yürürlük tarihi: 5 Aralık 2026 · Sürüm 1.3

Sovereign Client ("Sovereign"), Windows için ücretsiz bir oyun başlatıcısıdır. Bu metin Sovereign'in hangi bilgileri kullandığını ve nereye bağlandığını anlatır.

## Kısaca
- **Hesap yok, reklam yok, kullanım takibi (telemetri) yok.**
- Sovereign'in kullandığı bilgiler **senin bilgisayarında** kalır. Bizim bir sunucumuz yoktur. Senin hakkında bize hiçbir veri gelmez.
- Sovereign, aşağıda listelenen servislere yalnızca bir özelliği çalıştırmak için bağlanır.

## Bilgisayarında okunan bilgiler
- **Kurulu oyunlar:** Steam, Epic Games, GOG, EA, Ubisoft Connect, Battle.net, Xbox, Riot, Roblox ve Minecraft'ın kurulum kayıtları ve dosyaları okunur.
- **Profil kartı:** Steam'in bilgisayarındaki dosyalarından kullanıcı adın ve avatarın. Steam yoksa Windows kullanıcı adın. Sadece ekranda gösterilir.
- **Çalışan programlar:** başlattığın oyunun ne zaman kapandığını anlamak için. Liste kaydedilmez.
- **Minecraft:** resmî Minecraft Launcher'ın `launcher_profiles.json` dosyasına Sovereign profilleri eklenir. İlk değişiklikten önce dosyanın bir yedeği alınır. Sovereign, Microsoft ya da Minecraft hesap bilgilerini, şifreleri veya giriş anahtarlarını okumaz ve saklamaz.

## Bilgisayarına kaydedilenler
`%APPDATA%\Doki Launcher` klasöründe tutulurlar:
- oyun listesi, ayarların, kapak görselleri önbelleği
- girdiysen SteamGridDB API anahtarın
- Minecraft profillerin, modları ve mod geçmişi (geri alma için)
- sorun çözmek için uygulamanın ne yaptığını ve hataları yazan bir günlük dosyası (`logs\sovereign.log`); hiçbir yere gönderilmez

Sovereign'i kaldırırken bu klasörü silmeyi seçebilirsin.

## Bağlanılan servisler
Sovereign yalnızca ilgili özelliği kullandığında şu servislere bağlanır. Bu servislere giden istekler kendi gizlilik politikalarına tabidir.

| Servis | Ne için | Ne gönderilir |
|---|---|---|
| Steam mağazası ve CDN | Oyun kapakları | Oyun adı ya da kimliği |
| SteamGridDB (isteğe bağlı) | Oyun kapakları | Oyun adı ve senin API anahtarın |
| Mojang / Minecraft | Sürüm listesi ve sürüm görselleri | Hiçbir kişisel bilgi |
| Fabric, Forge, NeoForge | Mod yükleyicisi kurulumu | İstenen Minecraft ve yükleyici sürümü |
| Modrinth | Mod arama ve indirme | Arama kelimen, Minecraft sürümü, yükleyici |
| Microsoft (winget) ve minecraft.net | Resmî Minecraft Launcher kurulumu (sadece sen "Kur"a basarsan) | Windows'un kendi kurulum isteği |
| GitHub (Dokiskos/sovereign-client sürümleri) | Sovereign güncellemelerini kontrol etme ve indirme (Ayarlar'dan kapatılabilir) | İstek başlığında Sovereign'in sürümü |
| Bilgisayarındaki Discord uygulaması (Rich Presence) | Discord profilinde Sovereign'i kullandığını ve hangi oyunu oynadığını göstermek (Ayarlar'dan kapatılabilir) | Oyunun adı ve başlama zamanı. Discord bunu profilini görebilen kişilere gösterir |

Bu isteklerde, internetin doğası gereği IP adresin ilgili servise görünür. Sovereign ayrıca hiçbir kişisel bilgi eklemez.

## Çocuklar
Sovereign bilerek hiçbir kişisel veri toplamaz. Bu yüzden yaşa özel bir veri işlemi de yoktur.

## Değişiklikler
İleride hesap, sohbet ya da arkadaş listesi gibi özellikler eklenirse bu politika, **6698 sayılı Kişisel Verilerin Korunması Kanunu (KVKK)** dahil olmak üzere güncellenir ve değişiklik Sovereign'de duyurulur.

## İletişim
Soruların için: https://github.com/Dokiskos/sovereign-client/issues
