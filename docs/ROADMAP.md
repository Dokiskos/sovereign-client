# Sovereign Client yol haritası

Son güncelleme: 6 Aralık 2026. (Eski adı Doki Launcher.)

## Bitenler

1. Kütüphane: oyunları bulma, kapaklar, OYNA
2. Ad ve görünüm: önce Doki Launcher, 1.4.0'dan beri **Sovereign Client** (Rank amblemi, 13 tema, varsayılan Imperial)
3. Ek platformlar (Roblox, Ubisoft, EA, Battle.net, Xbox), oyun sırasında tepsiye gizlenme
4. 0.2.1 düzeltmeleri ve Epic ile diğer oyunların kapakları
5. Özel kurulum ekranı
6. **Minecraft, 1. aşama:** Sovereign Client profilleri, Modrinth, özel profiller ("Sıfırdan", `.mrpack`, CurseForge uygulaması instance'ı), mod/resource pack/shader tarayıcısı, resmî launcher üzerinden başlatma, wiki'den geniş sürüm görselleri
7. **Kendi kendini güncelleme:** imzalı sürümler GitHub'dan (Dokiskos/sovereign-client)
8. **Discord Rich Presence**
9. **Games | Minecraft** ikiye bölünmüş arayüz
10. Kütüphanede oyun gizleme
11. FPS Profilleri (tek düğmeli gruplar, Sovereign Client'ta otomatik), oyun süresi, favoriler ve sıralama, Windows ile başlama ve tepsi, hata günlüğü, gamepad, kullanım koşulları ve gizlilik
12. **Minecraft:** e4mc ("LAN'a aç" internetten), launcher'dan ücretsiz sunucu (kendi dünyan, zorluk, oyun modu, PvP), Dünyalar paneli (yedek ve geri yükleme), modpack kapakları
13. **Satranç (botlara karşı):** kendi kural motorumuz, Kolay/Orta (kendi motorumuz), Zor/Usta (Stockfish), chess.com tarzı hamle işaretleri ve doğruluk, geri gitme, sesler, sürükle-bırak

## Sıradakiler

17. **Minecraft, 2. aşama:** CurseForge (anahtar onayı bekleniyor), kendi Microsoft girişimiz (Azure kaydı ve Mojang başvurusu gerekiyor; kişisel hesapta Azure için ücretsiz Azure hesabı açmak gerekiyor), Rust profili (Horizon, playhorizon.dev).
18. **Akıcılık motoru:** kare üretme (×2), FSR/NIS büyütme. **Otomatik mod (varsayılan):** gerçek FPS monitörün yenileme hızının altına düşünce kare üretme açılır, üstüne çıkınca kapanır (titreşmesin diye arada bir pay bırakılır). Oyun başına "her zaman açık / her zaman kapalı / otomatik" seçimi ve PvP için düşük gecikmeli tahmin modu.
19. **Sosyal kısım** (botlara karşı satranç bitti; arkadaşa karşı satranç kaldı): sunucular, grup sohbeti, ses odaları, satranç (1+1, 5 dk, süresiz; ayrıca kolay / orta / zor botlara karşı oynama, internetsiz de çalışır; motor Stockfish, ayrı program olarak ve lisansıyla birlikte; hamle değerlendirmesi: arkadaşa karşı oyunda oyun sırasında hiçbir motor bilgisi gösterilmez (hile olur), işaretler yalnızca oyun bitince "oyun özeti"nde çıkar; bota karşı oyunda oyun sırasında da varsayılan olarak açık (ayarlardan kapatılabilir). İşaretler hamlelere "parlak, en iyi, iyi, hata, büyük hata" gibi işaretler, kendi ikonlarımızla). Fotoğraf ve video paylaşımı sonraya.

20. **Asistan (yerel yapay zeka):** uygulamanın içinde sohbet asistanı. Açık lisanslı (tercihen Apache-2.0) küçük bir model, tamamen bilgisayarda ve internetsiz çalışır (llama.cpp). Yalnızca yazışırken belleğe yüklenir (~4-5 GB), birkaç dakika boşta kalınca bellekten tamamen çıkar; oyun açıkken hiç yüklenmez. Model dosyası ilk kullanımda bir kez indirilir (~4-5 GB disk). Kendi adı ve kişiliği olur (kullanıcı ayarlardan değiştirebilir). Samimi konuşur: argo ve küfür serbest (ayardan kapatılabilir); gruplara yönelik nefret söylemi ve tehlikeli içerik yok. Türkçesi güçlü bir model seçilir. Kullanım sınırı ve ücreti yok; sohbet hafızası modelin bağlam penceresiyle sınırlı (uzun sohbetlerde eski kısımlar özetlenir).

21. **Spotify:** Doki içinden Spotify hesabıyla giriş (resmî Web API, OAuth PKCE). Çalma listelerini görme, şarkı arama, listeye şarkı ekleme/çıkarma; bilgisayardaki Spotify uygulamasını kumanda etme (oynat/durdur/sonraki, Premium gerekir). Sesin Doki'nin içinden çalınması (Web Playback SDK) WebView2'de DRM nedeniyle büyük ihtimalle çalışmaz, denenecek. Spotify Developer Dashboard'da ücretsiz uygulama kaydı gerekir; geliştirme modunda kullanıcılar e-postayla tek tek eklenir (arkadaş grubu için yeterli).

23. **Hesap:** e-postayla hesap açma (doğrulama e-postası, şifre sıfırlama) ya da Discord/Microsoft ile giriş. Sosyal kısımla (sunucu, sohbet, arkadaşlar, kozmetikler) birlikte yapılır, çünkü sunucu gerektiriyor.
24. **Tanıtım videoları:** client yeterince iyi olunca TikTok, YouTube ve Instagram için kısa videolar (yaklaşık 30 saniye, dikey; ilk 5 saniyede izleyiciyi yakalayan bir giriş; uygulamadan ekran kayıtları: oyunlar, satranç, Minecraft sunucusu).

## Şimdilik yok

- Kod imzalama (ücretli).
- Satranç koçu (Doki'yi bir satranç uygulamasına çevirir; oyun özetindeki "burada şu oynanabilirdi" önerisi yeterli).
- Reklam (5-10 kullanıcıyla kazandırmıyor; ileride herkese açılırsa yeniden düşünülür).
