# Sovereign Client — Privacy Policy

Effective: December 8, 2026 · Version 1.8

Sovereign Client ("Sovereign") is a free game launcher for Windows. This page explains what information Sovereign uses and what it connects to.

## In short
- **No accounts, no ads, no usage tracking (telemetry).**
- The information Sovereign uses **stays on your computer**. We have no server, and no data about you reaches us.
- Sovereign connects to the services listed below only to make a feature work.

## Read on your computer
- **Installed games:** install records and files of Steam, Epic Games, GOG, EA, Ubisoft Connect, Battle.net, Xbox, Riot, Roblox and Minecraft.
- **Profile card:** your Steam display name and avatar from Steam's local files, or your Windows user name if Steam is not installed. Only shown on screen.
- **Running programs:** to notice when a game you launched has closed. The list is not stored.
- **Screen and sound (Clips, off unless you turn it on):** while what you chose to record is on screen (a game launched from Sovereign, the whole screen always, or one app while it runs), the last seconds of your main screen and of your PC's sound are kept in a temporary folder that is overwritten as you play and deleted when recording stops. A clip is saved only when you press the clip key, into your clips folder (`Videos\Sovereign Client` unless you choose another). Clips are never uploaded.
- **Microphone (Clips by voice, off unless you turn it on):** while clips are recording, your default microphone is heard by a speech recognizer running on this computer, which only listens for the phrases you set. The microphone sound is not stored, not recorded into clips (unless you also turn on the setting below) and never leaves your computer. A mic sign shows in Sovereign's top bar while it listens.
- **Microphone in clips ("Record my microphone", off unless you turn it on):** while clips are recording, your default microphone is mixed into the clip sound, so it is in the temporary clip buffer and in the clips you save. Like all clips, it stays on your computer.
- **Minecraft:** Sovereign adds its profiles to the official Minecraft Launcher's `launcher_profiles.json`, taking a backup before its first change. Sovereign never reads or stores Microsoft or Minecraft account details, passwords or sign-in tokens.

## Stored on your computer
In the `%APPDATA%\Doki Launcher` folder:
- game list, your settings, cover-art cache
- your SteamGridDB API key, if you entered one
- your Minecraft profiles, their mods and mod history (for undo), and the worlds of servers you start
- the Stockfish chess engine and its license, once you open Chess
- the playit.gg program and your playit agent key, once you link playit for a server
- the ffmpeg program and its license, once you turn on Clips, and the temporary clip buffer while recording
- the Vosk speech recognizer and its English model, once you turn on Clips by voice
- a log file (`logs\sovereign.log`) of what the app did and any errors, for troubleshooting; it is never sent anywhere

You can choose to delete this folder when uninstalling Sovereign.

## Services Sovereign connects to
Only when you use the related feature. Requests to these services are covered by their own privacy policies.

| Service | Used for | What is sent |
|---|---|---|
| Steam store and CDN | Cover art | Game name or ID |
| SteamGridDB (optional) | Cover art | Game name and your API key |
| Mojang / Minecraft | Version list | No personal information |
| Fabric, Forge, NeoForge | Mod loader and server installation | Requested Minecraft and loader version |
| Modrinth | Mod search and downloads | Your search text, Minecraft version, loader |
| Microsoft (winget) and minecraft.net | Installing the official Minecraft Launcher (only if you click Install) | Windows' own install request |
| GitHub (Dokiskos/sovereign-client releases) | Checking for and downloading Sovereign updates (can be turned off in Settings) | Sovereign's version in the request header |
| GitHub (official-stockfish/Stockfish releases) | Downloading the Stockfish chess engine the first time you open Chess | No personal information |
| GitHub (GyanD/codexffmpeg releases) | Downloading the ffmpeg program the first time you turn on Clips | No personal information |
| GitHub (alphacep/vosk-api releases) and alphacephei.com | Downloading the Vosk speech recognizer and its model the first time you turn on Clips by voice | No personal information; no microphone sound is ever sent |
| e4mc | A public address for your world, so friends can join (when you open to LAN in the game) | The game traffic of players who join; anyone with the address can try to connect |
| playit.gg (and its GitHub releases) | Linking your free playit account, its program, and a stable public address for the servers you start | The link request and your playit agent key; the game traffic of players who join; anyone with the address can try to connect |
| Discord app on your computer (Rich Presence) | Showing on your Discord profile that you use Sovereign and which game you are playing (can be turned off in Settings) | The game's name and when it started, and where in it you are: the Minecraft server's address (never a bare IP address) or the Roblox experience; Discord shares this with people who can see your profile |
| Roblox (apis.roblox.com, games.roblox.com) | The name of the Roblox experience you joined, for your Discord status | The experience's place number |

As with any internet request, your IP address is visible to these services. Sovereign adds no personal information.

## Children
Sovereign does not knowingly collect any personal data, so there is no age-specific data processing.

## Changes
If features such as accounts, chat or a friends list are added, this policy will be updated (including for Turkey's personal data protection law, KVKK No. 6698) and the change will be announced in Sovereign.

## Contact
Questions: https://github.com/Dokiskos/sovereign-client/issues

---

# Sovereign Client — Gizlilik Politikası (Türkçe)

Yürürlük tarihi: 8 Aralık 2026 · Sürüm 1.8

Sovereign Client ("Sovereign"), Windows için ücretsiz bir oyun başlatıcısıdır. Bu metin Sovereign'in hangi bilgileri kullandığını ve nereye bağlandığını anlatır.

## Kısaca
- **Hesap yok, reklam yok, kullanım takibi (telemetri) yok.**
- Sovereign'in kullandığı bilgiler **senin bilgisayarında** kalır. Bizim bir sunucumuz yoktur. Senin hakkında bize hiçbir veri gelmez.
- Sovereign, aşağıda listelenen servislere yalnızca bir özelliği çalıştırmak için bağlanır.

## Bilgisayarında okunan bilgiler
- **Kurulu oyunlar:** Steam, Epic Games, GOG, EA, Ubisoft Connect, Battle.net, Xbox, Riot, Roblox ve Minecraft'ın kurulum kayıtları ve dosyaları okunur.
- **Profil kartı:** Steam'in bilgisayarındaki dosyalarından kullanıcı adın ve avatarın. Steam yoksa Windows kullanıcı adın. Sadece ekranda gösterilir.
- **Çalışan programlar:** başlattığın oyunun ne zaman kapandığını anlamak için. Liste kaydedilmez.
- **Ekran ve ses (Klipler, sen açmadıkça kapalı):** kaydetmeyi seçtiğin şey ekrandayken (Sovereign'den başlattığın bir oyun, her zaman tüm ekran ya da çalıştığı sürece bir uygulama) ana ekranının ve bilgisayarının sesinin son saniyeleri, oynadıkça üzerine yazılan ve kayıt bitince silinen geçici bir klasörde tutulur. Klip yalnızca klip tuşuna bastığında klip klasörüne (başka birini seçmediysen `Videos\Sovereign Client`) kaydedilir. Klipler hiçbir yere yüklenmez.
- **Mikrofon (Sesle klip, sen açmadıkça kapalı):** klipler kaydedilirken varsayılan mikrofonun, bu bilgisayarda çalışan ve yalnızca belirlediğin ifadeleri dinleyen bir konuşma tanıyıcıya verilir. Mikrofon sesi saklanmaz, kliplere kaydedilmez (aşağıdaki ayarı da açmadıysan) ve bilgisayarından hiç çıkmaz. Dinlerken Sovereign'in üst çubuğunda bir mikrofon işareti görünür.
- **Kliplerde mikrofon ("Mikrofonumu da kaydet", sen açmadıkça kapalı):** klipler kaydedilirken varsayılan mikrofonunun sesi klip sesine karıştırılır; bu yüzden geçici klip arabelleğinde ve kaydettiğin kliplerde bulunur. Tüm klipler gibi bilgisayarında kalır.
- **Minecraft:** resmî Minecraft Launcher'ın `launcher_profiles.json` dosyasına Sovereign profilleri eklenir. İlk değişiklikten önce dosyanın bir yedeği alınır. Sovereign, Microsoft ya da Minecraft hesap bilgilerini, şifreleri veya giriş anahtarlarını okumaz ve saklamaz.

## Bilgisayarına kaydedilenler
`%APPDATA%\Doki Launcher` klasöründe tutulurlar:
- oyun listesi, ayarların, kapak görselleri önbelleği
- girdiysen SteamGridDB API anahtarın
- Minecraft profillerin, modları ve mod geçmişi (geri alma için) ve açtığın sunucuların dünyaları
- Satranç'ı açtığında Stockfish satranç motoru ve lisansı
- sunucu için playit'i bağladığında playit.gg programı ve playit anahtarın
- Klipler'i açtığında ffmpeg programı ve lisansı; kayıt sürerken geçici klip arabelleği
- Sesle klip'i açtığında Vosk konuşma tanıyıcı ve İngilizce modeli
- sorun çözmek için uygulamanın ne yaptığını ve hataları yazan bir günlük dosyası (`logs\sovereign.log`); hiçbir yere gönderilmez

Sovereign'i kaldırırken bu klasörü silmeyi seçebilirsin.

## Bağlanılan servisler
Sovereign yalnızca ilgili özelliği kullandığında şu servislere bağlanır. Bu servislere giden istekler kendi gizlilik politikalarına tabidir.

| Servis | Ne için | Ne gönderilir |
|---|---|---|
| Steam mağazası ve CDN | Oyun kapakları | Oyun adı ya da kimliği |
| SteamGridDB (isteğe bağlı) | Oyun kapakları | Oyun adı ve senin API anahtarın |
| Mojang / Minecraft | Sürüm listesi | Hiçbir kişisel bilgi |
| Fabric, Forge, NeoForge | Mod yükleyicisi ve sunucu kurulumu | İstenen Minecraft ve yükleyici sürümü |
| Modrinth | Mod arama ve indirme | Arama kelimen, Minecraft sürümü, yükleyici |
| Microsoft (winget) ve minecraft.net | Resmî Minecraft Launcher kurulumu (sadece sen "Kur"a basarsan) | Windows'un kendi kurulum isteği |
| GitHub (Dokiskos/sovereign-client sürümleri) | Sovereign güncellemelerini kontrol etme ve indirme (Ayarlar'dan kapatılabilir) | İstek başlığında Sovereign'in sürümü |
| GitHub (official-stockfish/Stockfish sürümleri) | Satranç'ı ilk açtığında Stockfish satranç motorunu indirme | Hiçbir kişisel bilgi |
| GitHub (GyanD/codexffmpeg sürümleri) | Klipler'i ilk açtığında ffmpeg programını indirme | Hiçbir kişisel bilgi |
| GitHub (alphacep/vosk-api sürümleri) ve alphacephei.com | Sesle klip'i ilk açtığında Vosk konuşma tanıyıcıyı ve modelini indirme | Hiçbir kişisel bilgi; mikrofon sesi asla gönderilmez |
| e4mc | Arkadaşlarının girebilmesi için dünyana herkese açık bir adres (oyunda LAN'a açtığında) | Bağlanan oyuncuların oyun trafiği; adresi bilen herkes bağlanmayı deneyebilir |
| playit.gg (ve GitHub'daki sürümleri) | Ücretsiz playit hesabını bağlama, programı ve başlattığın sunucular için sabit, herkese açık bir adres | Bağlama isteği ve playit anahtarın; bağlanan oyuncuların oyun trafiği; adresi bilen herkes bağlanmayı deneyebilir |
| Bilgisayarındaki Discord uygulaması (Rich Presence) | Discord profilinde Sovereign'i kullandığını ve hangi oyunu oynadığını göstermek (Ayarlar'dan kapatılabilir) | Oyunun adı, başlama zamanı ve oyunda nerede olduğun: Minecraft sunucusunun adresi (çıplak IP adresi asla) ya da Roblox deneyimi. Discord bunu profilini görebilen kişilere gösterir |
| Roblox (apis.roblox.com, games.roblox.com) | Discord durumun için girdiğin Roblox deneyiminin adı | Deneyimin yer numarası |

Bu isteklerde, internetin doğası gereği IP adresin ilgili servise görünür. Sovereign ayrıca hiçbir kişisel bilgi eklemez.

## Çocuklar
Sovereign bilerek hiçbir kişisel veri toplamaz. Bu yüzden yaşa özel bir veri işlemi de yoktur.

## Değişiklikler
İleride hesap, sohbet ya da arkadaş listesi gibi özellikler eklenirse bu politika, **6698 sayılı Kişisel Verilerin Korunması Kanunu (KVKK)** dahil olmak üzere güncellenir ve değişiklik Sovereign'de duyurulur.

## İletişim
Soruların için: https://github.com/Dokiskos/sovereign-client/issues
