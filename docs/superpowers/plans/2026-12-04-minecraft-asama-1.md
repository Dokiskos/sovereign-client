# Minecraft Bölümü, 1. Aşama: Uygulama Planı

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Doki'nin içinde Minecraft profilleri (Doki Client, Özel: Sıfırdan / .mrpack) oluşturmak, Modrinth'ten mod eklemek ve oyunu resmî Minecraft Launcher üzerinden açmak.

**Architecture:** Yeni bir Rust crate'i (`crates/aurum-minecraft`) profilleri, Mojang/Fabric/Modrinth istemcilerini, mod indeksini ve resmî launcher köprüsünü (`launcher_profiles.json`) tutar. `app/src-tauri` bunları `mc_*` komutlarıyla açar; başlatma, mevcut `launch_game` yolunu (tepsiye gizlenme + izleme) paylaşan bir yardımcıya taşınır. React tarafında yeni bir Minecraft sayfası (liste + sahne) ve "Yeni profil" penceresi gelir.

**Tech Stack:** Rust 2021 (reqwest blocking + rustls, serde, sha1/sha2, zip), Tauri 2, React 19 + TypeScript, vitest, mockito.

**Spec:** `docs/superpowers/specs/2026-12-04-minecraft-launcher-design.md`

## Global Constraints

- Doki Client: Fabric, **1.16.5 ile 26.3 arasındaki bütün release sürümler**; manifestte `verified: false` olan sürüm arayüzde "yakında" görünür.
- 1. aşama kapsamı: Doki Client, Modrinth, Özel → "Sıfırdan" ve "Dosyadan" (yalnızca `.mrpack`). CurseForge ve Rust kartları **kapalı, "yakında" etiketli**, gizli değil.
- Oyun resmî Minecraft Launcher üzerinden açılır. Doki hiçbir Microsoft/Minecraft jetonu tutmaz. Başka bir launcher'ın uygulama kimliği ve çevrimdışı hesap **hiçbir derlemede** kullanılmaz.
- Java: 1. aşamada oyunun Java'sını resmî launcher seçer ve indirir (sürüm JSON'undaki `javaVersion`). Doki yalnızca Forge/NeoForge kurucusunu çalıştırmak için resmî launcher'ın indirdiği Java'yı bulur. Doki'nin kendi Java yönetimi, kendi girişimize geçilen aşamada gelir.
- OneLauncher (GPL-3.0) kodundan kopya yok.
- Gizli anahtar koda gömülmez. Günlükler erişim jetonu ya da gizli ortam değişkeni içermez.
- Mod dosyaları kaynağından (Modrinth CDN) indirilir ve **sha512** ile doğrulanır. Bizim sunucumuzdan mod dağıtılmaz.
- Sürüm görselleri çalışırken `https://launchercontent.mojang.com/v2/javaPatchNotes.json` kaynağından çekilir, uygulamaya gömülmez. Görsel yoksa düz renk/desen yedeği kullanılır.
- Dosya yazımı `write_atomic` deseniyle yapılır (`crates/aurum-library/src/lib.rs`).
- Veri kökü: `%APPDATA%\Doki Launcher\minecraft\` (`instances\<id>\`, `cache\`).
- Etiket renkleri: Doki `#ff5fa2`, Özel `#8fd0ff`, Modpack `#9be29b`, Rust `#ff9a4d`. Tema: `app/src/theme.css`.
- Arayüz metinleri Türkçe.
- CARGO_TARGET_DIR kısa yol olmalı: `C:/t/aurum`.

## Review Focus

1. **Resmî launcher açıkken profil dosyası değişirse:** launcher kapanırken `launcher_profiles.json`'u kendi kopyasıyla ezebilir. Beklenen: Doki her OYNA'da profili yeniden yazar, böylece kayıp kalıcı olmaz. Test: Task 3'te `upsert_is_idempotent_and_refreshes_last_used`.
2. **İndirme yarıda kesilirse:** ağ kopması ya da yanlış hash olur. Beklenen: profil yarım kalmaz, `.part` dosyası silinir, "yeniden dene" çalışır. Test: Task 5'te `bad_hash_leaves_no_file`.
3. **Kullanıcı adında Türkçe karakter veya boşluk:** örneğin `C:\Users\Çağrı Ş\...`. Beklenen: `gameDir` ve `javaArgs` bozulmaz. Test: Task 3'te `unicode_game_dir_round_trips`.
4. **Bulunamayan bağımlılık:** eklenen modun bu sürüm ya da yükleyici için dosyası yoksa veya zorunlu bağımlılığı bulunamıyorsa. Beklenen: hiçbir dosya kurulmaz, açık mesaj gösterilir. Test: Task 5'te `missing_required_dependency_installs_nothing`.
5. **Kötü niyetli `.mrpack`:** `../` içeren yollar (zip slip) ya da mutlak yollar. Beklenen: içe aktarma reddedilir, profil klasörü dışına hiçbir şey yazılmaz. Test: Task 7'de `rejects_path_traversal`.

---

### Task 0: Git deposu ve temel çizgi

Yedekte git yok. Commit adımlarının çalışması için depo gerekiyor.

**Files:**
- Create: `.gitignore` (kökte: `node_modules/`, `target/`, `dist/`, `kurulum/`, `.superpowers/`, `build-installer.log`, `c.json`)

- [ ] **Step 1:** Kullanıcıya depo açma ve commit izni sor. Onay gelmeden devam etme.
- [ ] **Step 2:** `C:\DokiLauncher\source` içinde `git init -b main` çalıştır, `.gitignore` yaz, `git add -A`, `git commit -m "chore: 0.2.1 temel çizgi (yedekten)"`.
- [ ] **Step 3:** Mevcut testlerin yeşil olduğunu doğrula. `$env:CARGO_TARGET_DIR="C:/t/aurum"; cargo test --workspace` ile Rust testlerini, `app` klasöründe `npm install` ve `npx vitest run` ile arayüz testlerini çalıştır. Beklenen: hepsi geçer (aurum-library'de 121 geçen, 2 atlanan).
- [ ] **Step 4:** Yeni dalı aç: `git checkout -b feat/minecraft-asama-1`.

### Task 1: `aurum-minecraft` crate'i, profil modeli ve deposu

**Files:**
- Create: `crates/aurum-minecraft/Cargo.toml` (bağımlılıklar: aurum-library ile aynı reqwest/serde/serde_json/log/thiserror sürümleri, ek olarak `sha2 = "0.10"`, `zip = "2"`, `time = { version = "0.3", features = ["formatting", "parsing"] }`. Dev: `tempfile`, `mockito`.)
- Create: `crates/aurum-minecraft/src/lib.rs`, `src/profile.rs`, `src/paths.rs`
- Modify: `Cargo.toml` (workspace `members` listesine ekle). `write_atomic`'i `aurum-library`'de `pub` yap ve burada kullan.

**Interfaces:**
- Produces:
  - `pub enum ProfileKind { DokiClient, Custom, Rust }`, serde `snake_case`
  - `pub enum Loader { Vanilla, Fabric, Forge, NeoForge }`, serde `snake_case`
  - `pub struct McProfile { pub id: String, pub name: String, pub kind: ProfileKind, pub from_modpack: Option<String>, pub mc_version: String, pub loader: Loader, pub loader_version: Option<String>, pub created: i64, pub last_played: Option<i64>, pub art: Option<PathBuf>, pub ram_mb: Option<u32>, pub jvm_args: Option<String>, pub resolution: Option<(u32, u32)>, pub launcher_version_id: Option<String> }`. Zaman alanları unix saniye. Diskte olmayan alanlar `#[serde(default)]`.
  - `pub struct McPaths { pub root: PathBuf }` ve metotları:
    - `instance(&self, id) -> PathBuf` → `root/instances/<id>`
    - `cache(&self) -> PathBuf`
    - `profiles_file(&self) -> PathBuf` → `root/profiles.json`
  - `pub struct ProfileStore { pub profiles: Vec<McProfile> }` ve metotları:
    - `load(path) -> Self`: dosya yoksa ya da bozuksa boş döner, bozuk dosyayı `.bak` olarak saklar.
    - `save(&self, path) -> io::Result<()>`
    - `get(&self, id)`, `upsert(&mut self, McProfile)`, `remove(&mut self, id) -> Option<McProfile>`
  - `pub fn new_profile_id(now_ms: u128) -> String` → `"p" + base36(now_ms)`

- [ ] **Step 1: Failing tests** (`src/profile.rs`):
  - `store_round_trips`: iki profil kaydedilip yüklenir ve eşit çıkar.
  - `corrupt_store_loads_empty_and_keeps_backup`: dosyaya `{bozuk` yazılır. `load` boş döner ve `profiles.json.bak` oluşur.
  - `old_file_without_new_fields_loads`: yalnızca `id`, `name`, `kind`, `mc_version`, `loader` ve `created` alanları olan JSON yüklenir. Kalan alanlar `None` gelir.
  - `id_is_prefixed_base36`: `new_profile_id(35)` sonucu `"pz"` olur.
- [ ] **Step 2:** `cargo test -p aurum-minecraft` çalıştır. Beklenen: derleme hatası ya da FAIL.
- [ ] **Step 3:** Yukarıdaki tipleri ve metotları yaz.
- [ ] **Step 4:** Testleri yeniden çalıştır. Beklenen: PASS.
- [ ] **Step 5:** Commit: `feat(minecraft): profil modeli ve deposu`

### Task 2: Mojang sürüm listesi, sürüm karşılaştırma, sürüm görselleri

**Files:**
- Create: `crates/aurum-minecraft/src/mojang.rs`, `src/version.rs`, `src/art.rs`

**Interfaces:**
- Produces:
  - `pub fn cmp_mc(a: &str, b: &str) -> Ordering`: release sürümlerini sayısal karşılaştırır. Örneğin `26.1 > 1.21.11 > 1.21.2 > 1.16.5`. Sürüm noktalarla parçalanır, eksik parça 0 sayılır.
  - `pub struct Mojang { base: String }` (üretimde `https://piston-meta.mojang.com`) ve metotları:
    - `release_versions(&self, min: &str, max: &str) -> Result<Vec<String>, McError>`: yeni sürüm başta. Kaynak `/mc/game/version_manifest_v2.json`, yalnızca `type == "release"` girdileri.
  - `pub struct PatchArt { base: String }` (üretimde `https://launchercontent.mojang.com`) ve metotları:
    - `image_for(&self, mc: &str, cache: &Path) -> Option<PathBuf>`: `/v2/javaPatchNotes.json` okunur. `type == "release"` ve `version == mc` olan girdinin `image.url` adresi `base` ile birleştirilir. Görsel `cache/art/<mc>.jpg` dosyasına indirilir, varsa önbellekten verilir. Tam eşleşme yoksa, görseli olan ve `mc`'den eski en yeni release kullanılır. Hiçbiri yoksa `None`.
  - `pub enum McError` (thiserror): `Network(String)`, `NotFound(String)`, `Hash { file: String }`, `Io(#[from] io::Error)`, `Invalid(String)`. Mesajları Türkçe, kullanıcıya gösterilebilir.

- [ ] **Step 1: Failing tests:**
  - `version.rs`: `cmp_mc("26.1", "1.21.11") == Greater`, `cmp_mc("1.21.10", "1.21.9") == Greater`, `cmp_mc("1.21", "1.21.0") == Equal`.
  - `mojang.rs`, mockito ile: `release_versions_filters_and_bounds`. Manifestte `1.16.4`, `1.16.5`, `26.3`, `26.4-snapshot-1` (snapshot) ve `26.4` var. `("1.16.5", "26.3")` çağrısının sonucu `["26.3", "1.16.5"]`.
  - `art.rs`, mockito ile:
    - `exact_version_image_downloaded_and_cached`: ikinci çağrıda ağ isteği yapılmaz (mock `.expect(1)`).
    - `falls_back_to_older_release_image`
    - `no_image_returns_none`
- [ ] **Step 2:** `cargo test -p aurum-minecraft` çalıştır. Beklenen: FAIL.
- [ ] **Step 3:** Tipleri yaz. İstekler `reqwest::blocking` ile, 10 saniye zaman aşımıyla yapılır.
- [ ] **Step 4:** Testleri yeniden çalıştır. Beklenen: PASS.
- [ ] **Step 5:** Commit: `feat(minecraft): mojang sürüm listesi ve sürüm görselleri`

### Task 3: Resmî launcher köprüsü (`launcher_profiles.json`)

**Files:**
- Create: `crates/aurum-minecraft/src/official.rs`

**Interfaces:**
- Consumes: `McProfile`, `McPaths` (Task 1)
- Produces:
  - `pub struct Official { pub dot_minecraft: PathBuf }`. Üretimde `%APPDATA%\.minecraft`.
  - `pub fn profile_key(id: &str) -> String` → `"doki-" + id`
  - `pub fn upsert_profile(&self, p: &McProfile, game_dir: &Path, now_iso: &str) -> Result<(), McError>`: `launcher_profiles.json` dosyasını `serde_json::Value` olarak okur. Bilinmeyen bütün alanları korur ve `profiles[profile_key]` kaydını yazar:
    - `name`: `"Doki · " + p.name`
    - `type`: `"custom"`
    - `lastVersionId`: `p.launcher_version_id`
    - `gameDir`: `game_dir`
    - `javaArgs`: `-Xmx{ram}M -Xms{ram/2}M`, ardından varsa `p.jvm_args`
    - `resolution`: varsa
    - `icon`: `"Furnace"`
    - `created`: yalnızca ilk yazışta
    - `lastUsed`: `now_iso`

    Dosya yoksa `{"profiles":{},"version":3}` ile oluşturur. Dosya JSON olarak okunamıyorsa **yazmaz**, `McError::Invalid` döner. İlk değişiklikten önce bir kez `launcher_profiles.json.doki-bak` yedeği alır.
  - `pub fn remove_profile(&self, id: &str) -> Result<(), McError>`
  - `pub fn auto_ram_mb(total_mb: u64, mod_count: usize) -> u32`. Kural:
    - Toplam bellek 8192 MB'tan azsa 2048
    - 16384 MB'tan azsa 4096
    - Değilse 6144
    - Mod sayısı 100'den fazlaysa +2048
    - Sonuç en fazla `total_mb / 2` olur.

- [ ] **Step 1: Failing tests:**
  - `upsert_keeps_unknown_fields`: girişte `settings`, `clientToken` ve başka bir profil var. Çıkışta üçü de aynen duruyor ve `profiles["doki-p1"]` yazılmış.
  - `upsert_is_idempotent_and_refreshes_last_used`: aynı profille iki kez çağrılır. Tek kayıt oluşur, `created` değişmez, `lastUsed` ikinci değeri alır.
  - `malformed_file_is_not_overwritten`: dosya `{x` içeriyor. `upsert` hata döner ve dosya içeriği aynı kalır.
  - `unicode_game_dir_round_trips`: `game_dir = C:\Users\Çağrı Ş\AppData\Roaming\Doki Launcher\minecraft\instances\p1`. Okunan `gameDir` aynı string olur.
  - `remove_deletes_only_ours`
  - `auto_ram_rules`: `(8000, 10)` → 2048, `(16000, 10)` → 4096, `(32768, 150)` → 8192, `(6000, 150)` → 3000.
- [ ] **Step 2:** Testleri çalıştır. Beklenen: FAIL.
- [ ] **Step 3:** Yaz. Dosya yazımında `write_atomic` kullanılır.
- [ ] **Step 4:** Testleri yeniden çalıştır. Beklenen: PASS.
- [ ] **Step 5:** Commit: `feat(minecraft): resmi launcher profil köprüsü`

### Task 4: Yükleyici kurulumu (Vanilla, Fabric, Forge, NeoForge)

**Files:**
- Create: `crates/aurum-minecraft/src/loader/mod.rs`, `fabric.rs`, `forge.rs`, `java.rs`

**Interfaces:**
- Consumes: `Official` (Task 3), `McError`
- Produces:
  - `pub fn loader_versions(loader: Loader, mc: &str) -> Result<Vec<String>, McError>`: önerilen sürüm başta gelir.
    - Fabric: `https://meta.fabricmc.net/v2/versions/loader/<mc>`. `stable == true` olanlar önce.
    - Forge: `https://maven.minecraftforge.net/net/minecraftforge/forge/maven-metadata.xml`, `<mc>-` önekiyle başlayanlar.
    - NeoForge: `https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml`. Önek kuralı: 1.X.Y için `"X.Y."`, 26.x için önce `"<mc>."`. **Kurucu bu kuralı gerçek metadata ile doğrular**, uymuyorsa düzeltip teste yazar. Yalnızca 1.20.2 ve sonrası desteklenir.
    - Vanilla: boş liste.
  - `pub fn install(loader, mc, loader_version: Option<&str>, official: &Official, java: &JavaFinder) -> Result<String, McError>`: resmî launcher'ın kullanacağı `lastVersionId` değerini döner.
    - Vanilla: `mc` değerini döner. Oyun dosyalarını resmî launcher kendisi indirir.
    - Fabric: `/v2/versions/loader/<mc>/<lv>/profile/json` JSON'unu `.minecraft/versions/<id>/<id>.json` dosyasına yazar. `id`, JSON'daki `id` alanıdır (`fabric-loader-<lv>-<mc>`).
    - Forge ve NeoForge: kurucu jar'ı `cache/installers/` klasörüne indirir ve `java -jar <installer> <istemci-kurulum-bayrağı> <dot_minecraft>` komutunu çalıştırır. **Bayrağı tahmin etme.** Jar'ı `--help` ile çalıştırıp listelenen istemci kurulum seçeneğini kullan, kullandığın bayrağı koda yorum olarak yaz. Kurulumdan sonra `versions/` altında yeni oluşan klasörün adı döndürülür. Komut 10 dakikada bitmezse süreç öldürülür ve hata döner.
  - `pub struct JavaFinder { pub candidates: Vec<PathBuf> }` ve metotları:
    - `find(&self) -> Option<PathBuf>`: ilk var olan `java.exe`.
    - `default_windows() -> Self`: resmî launcher'ın Java çalışma zamanı klasörlerini sırayla tarar:
      - `%APPDATA%\.minecraft\runtime\*\windows-x64\*\bin\java.exe`
      - `%LOCALAPPDATA%\Packages\Microsoft.4297127D64EC6_8wekyb3d8bbwe\LocalCache\Local\runtime\...`
      - `C:\Program Files (x86)\Minecraft Launcher\runtime\...`

      Bulunamazsa Forge/NeoForge kurulumu "Resmî launcher'da bu sürümü bir kez açman gerekiyor, sonra tekrar dene" mesajıyla hata verir. **1. aşamada Doki kendisi Java indirmez.**

- [ ] **Step 1: Failing tests** (mockito, `base` parametreli istemcilerle):
  - `fabric_lists_stable_first`
  - `fabric_install_writes_version_json`: dosya `versions/fabric-loader-0.16.10-1.21.1/fabric-loader-0.16.10-1.21.1.json` yolunda, içerik sunucunun döndürdüğüyle aynı.
  - `forge_versions_filtered_by_mc`: metadata'da `1.20.1-47.3.0`, `1.20.1-47.2.0`, `1.19.2-43.1.1` var. `1.20.1` için sonuç ilk ikisi.
  - `neoforge_prefix_rule`: `1.21.1` → `21.1.` önekli sürümler.
  - `vanilla_returns_mc_id`
  - `java_finder_picks_first_existing`
  - `forge_without_java_gives_hint`: hata mesajı `"bir kez aç"` içerir.
- [ ] **Step 2:** Testleri çalıştır. Beklenen: FAIL.
- [ ] **Step 3:** Yaz. Forge/NeoForge kurulumu birim testte gerçekten çalıştırılmaz; gerçek deneme Task 10'da.
- [ ] **Step 4:** Testleri yeniden çalıştır. Beklenen: PASS.
- [ ] **Step 5:** Commit: `feat(minecraft): yükleyici kurulumu`

### Task 5: Modrinth istemcisi, mod indeksi ve geri alma

**Files:**
- Create: `crates/aurum-minecraft/src/modrinth.rs`, `src/mods.rs`

**Interfaces:**
- Consumes: `McProfile`, `McPaths`, `McError`
- Produces:
  - `pub struct Modrinth { base: String }`. Üretimde `https://api.modrinth.com/v2`, istek başlığı `User-Agent: DokiLauncher/<sürüm>`.
  - `pub struct ModHit { pub project_id, pub slug, pub title, pub description, pub icon_url: Option<String>, pub downloads: u64 }`
  - `search(&self, query: &str, mc: &str, loader: Loader, project_type: &str, offset: u32) -> Result<Vec<ModHit>, McError>`: `facets=[["categories:<loader>"],["versions:<mc>"],["project_type:<type>"]]`, `limit=20`. `project_type` değeri `"mod"` ya da `"modpack"`.
  - `pub struct ModFile { pub project_id, pub version_id, pub file_name, pub url, pub sha512, pub size: u64 }`
  - `resolve(&self, project_id: &str, mc: &str, loader: Loader) -> Result<Vec<ModFile>, McError>`: verilen mod ve zorunlu (`dependency_type == "required"`) bağımlılıkları özyinelemeli olarak çözülür, her biri için en yeni uyumlu sürüm alınır. Bir tanesi bile bulunamazsa `NotFound("<ad> için <mc> <loader> sürümü yok")` döner, kısmi sonuç dönmez. Döngüye karşı ziyaret kümesi tutulur.
  - Uyumsuzluk kontrolü: çözülen sürümlerden birinin `dependency_type == "incompatible"` bağımlılığı profilde kurulu bir modu gösteriyorsa `resolve` hata döner: `Invalid("<ad>, <kurulu mod> ile uyumsuz")`. Bunun için `resolve`, kurulu `project_id` listesini ek parametre olarak alır: `resolve(&self, project_id, mc, loader, installed: &[String])`.
  - `latest_pack_file(&self, project_id: &str) -> Result<ModFile, McError>`: bir modpack projesinin en yeni sürümündeki birincil (`primary`) `.mrpack` dosyası. Yeni profil penceresindeki Modrinth modpack yolu bunu kullanır.
  - `download(&self, f: &ModFile, dest_dir: &Path) -> Result<PathBuf, McError>`: önce `<file>.part` dosyasına yazar, sha512'yi doğrular, sonra gerçek adına çevirir. Hash tutmazsa `.part` dosyası silinir ve `McError::Hash` döner.
  - `pub struct ModEntry { pub project_id, pub version_id, pub file_name, pub sha512, pub enabled: bool, pub bundled: bool }`. İndeks dosyası `instance/.doki/mods.json`.
  - `pub struct ModIndex` ve metotları:
    - `load(instance: &Path)`, `save`
    - `add(&mut self, files: Vec<ModFile>, bundled: bool)`
    - `set_enabled(&mut self, instance, project_id, on: bool)`: dosyayı `.jar` ile `.jar.disabled` arasında yeniden adlandırır.
    - `remove(&mut self, instance, project_id) -> Result<(), McError>`: `bundled` olan mod kaldırılamaz, `Invalid` hatası döner.
  - `pub fn snapshot(instance: &Path, label: &str) -> Result<(), McError>`: `mods.json` ve `mods/` içeriğinin listesini `.doki/history/<unix>-<label>/` klasörüne kaydeder. Kaldırılan ya da değiştirilen jar dosyaları silinmez, bu klasöre taşınır. Her mod değişikliğinden önce çağrılır. En yeni 10 kayıt tutulur.
  - `pub fn undo_last(instance: &Path) -> Result<(), McError>`: son kaydı geri yükler, yani `mods/` klasörünü ve `mods.json` dosyasını kaydedildiği hâline döndürür.

- [ ] **Step 1: Failing tests** (mockito):
  - `search_builds_facets`: istek URL'sinde `categories:fabric` ve `versions:1.21.1` geçer.
  - `resolve_includes_required_deps`: sodium, fabric-api'ye bağlı. Sonuçta ikisi de var.
  - `missing_required_dependency_installs_nothing`: bağımlılığın uyumlu sürümü yok. `NotFound` döner, mesajda bağımlılığın adı geçer.
  - `bad_hash_leaves_no_file`: ne `.part` ne `.jar` dosyası kalır.
  - `toggle_renames_file`
  - `bundled_cannot_be_removed`
  - `incompatible_with_installed_is_rejected`: çözülen modun sürümü kurulu `optifabric` için `incompatible` bildiriyor. Sonuç `Invalid` olur ve hiçbir dosya inmez.
  - `undo_restores_previous_mods`: A kurulu → snapshot → B eklenir, A kaldırılır → `undo_last` → yalnızca A var, A'nın jar dosyası yerinde.
- [ ] **Step 2:** Testleri çalıştır. Beklenen: FAIL.
- [ ] **Step 3:** Yaz.
- [ ] **Step 4:** Testleri yeniden çalıştır. Beklenen: PASS.
- [ ] **Step 5:** Commit: `feat(minecraft): modrinth, mod indeksi ve geri alma`

### Task 6: Doki Client manifesti ve üreticisi

**Files:**
- Create: `crates/aurum-minecraft/data/doki-client-candidates.json`: aday Modrinth slug listesi ve her birinin rolü (`fps` / `hud` / `qol` / `lib`)
- Create: `crates/aurum-minecraft/data/doki-client.json`: üretilen manifest, `include_str!` ile gömülür
- Create: `crates/aurum-minecraft/src/doki_client.rs`, `src/bin/gen-doki-client.rs`

**Interfaces:**
- Consumes: `Modrinth::resolve` (Task 5), `Mojang::release_versions` (Task 2)
- Produces:
  - Manifest biçimi: `{ "versions": [ { "mc": "1.21.1", "fabric_loader": "0.16.10", "verified": false, "mods": [ModFile...] } ] }`
  - `pub struct DokiClientVersion { pub mc: String, pub fabric_loader: String, pub verified: bool, pub mods: Vec<ModFile> }` (`ModFile` serde ile, Task 5)
  - `pub fn doki_client_versions() -> Vec<DokiClientVersion>`: gömülü manifest. Yeni sürüm başta.
  - `pub fn install_doki_client(v: &DokiClientVersion, instance: &Path, modrinth: &Modrinth) -> Result<(), McError>`: manifestteki dosyaları **sabitlenmiş** `version_id` ve `sha512` değerleriyle indirir. "En yeniyi bul" yapmaz. Dosyaları indekse `bundled: true` olarak ekler.
- Üretici (`cargo run -p aurum-minecraft --bin gen-doki-client`): 1.16.5–26.3 arasındaki her release için Fabric loader'ın en yeni stable sürümünü ve aday listesindeki her modun o sürüme uygun en yeni dosyasını çözer. O sürüm için yayınlanmamış modu atlar ve konsola "atlandı: <slug> <mc>" yazar. `fabric-api` zorunludur; o sürümde yoksa sürüm manifeste hiç yazılmaz. Önceki manifestte `verified: true` olan ve mod listesi değişmeyen sürümler `verified: true` kalır, listesi değişenler `false` olur.

- [ ] **Step 1: Araştırma (kod yok):** aday listesini çıkar.
  - **FPS:** `sodium`, `lithium`, `entityculling`, `immediatelyfast`, `ferrite-core`, `fabric-api` (lib), `modmenu` (ayar ekranı).
  - **HUD:** Fabric'te 1.16.5–26.3 aralığında çalışan HUD modlarını Modrinth'te araştır. Adaylar: OneClient listesindeki VanillaHUD, EvergreenHUD, Custom Scoreboard, Detail Armor Bar; ayrıca zoom için Zoomify.
  - Her modun lisansının ve Modrinth sayfasının üçüncü taraf indirmeye izin verdiğini kontrol et.
  - OneConfig'in ek şartlarını oku. Pakete alınabiliyorsa yalnızca 1.21.1 ve sonrası için ekle.
  - Kararlarını `doki-client-candidates.json` içindeki `note` alanlarına yaz.
- [ ] **Step 2: Failing tests:**
  - `embedded_manifest_parses_and_is_sorted`
  - `every_version_has_fabric_api_and_sodium_or_is_marked`: her sürümde `fabric-api` var. `sodium` yoksa o sürümün `mods` listesinde `entityculling` olmalı. Böylece hiçbir sürüm FPS modu olmadan çıkmaz.
  - `install_uses_pinned_hash`: mockito. Sunucu farklı içerik döndürürse kurulum `Hash` hatası verir.
- [ ] **Step 3:** Üreticiyi ve modülü yaz. Üreticiyi çalıştırıp `doki-client.json` dosyasını üret. Bütün sürümler `verified: false` başlar.
- [ ] **Step 4:** Testleri çalıştır. Beklenen: PASS.
- [ ] **Step 5:** Commit: `feat(minecraft): doki client manifesti ve üreticisi`

Sürümlerin `verified: true` yapılması Task 10'daki elle doğrulamayla olur.

### Task 7: `.mrpack` içe aktarma

**Files:**
- Create: `crates/aurum-minecraft/src/mrpack.rs`

**Interfaces:**
- Consumes: `Modrinth::download` (Task 5), `ModIndex`, `Loader`
- Produces:
  - `pub struct PackInfo { pub name: String, pub mc: String, pub loader: Loader, pub loader_version: Option<String>, pub files: Vec<ModFile> }`
  - `pub fn read_pack(path: &Path) -> Result<PackInfo, McError>`:
    - `modrinth.index.json` okunur.
    - `dependencies` alanındaki `minecraft`, `fabric-loader`, `forge` ve `neoforge` anahtarları profile çevrilir. `quilt-loader` varsa "Quilt şimdilik desteklenmiyor" hatası döner.
    - `env.client == "unsupported"` olan dosyalar atlanır.
    - Her dosyanın `path` alanı doğrulanır: göreli olmalı, `..` ya da kök içermemeli, `mods/`, `config/`, `resourcepacks/` ya da `shaderpacks/` altında olmalı.
  - `pub fn extract_overrides(path: &Path, instance: &Path) -> Result<(), McError>`: `overrides/` ve `client-overrides/` içeriği aynı yol kurallarıyla açılır. Kurallara uymayan tek bir girdi bile varsa **hiçbir şey yazılmaz**.

- [ ] **Step 1: Failing tests** (test içinde `zip` ile küçük paketler oluşturulur):
  - `reads_fabric_pack`
  - `skips_server_only_files`
  - `rejects_path_traversal`: `mods/../../evil.jar` ve `C:/x.jar` için ayrı ayrı denenir. `Invalid` döner, profil klasörünün dışında dosya oluşmaz.
  - `rejects_quilt`
  - `overrides_extracted`: `overrides/config/a.toml` dosyası `instance/config/a.toml` yoluna açılır.
- [ ] **Step 2:** Testleri çalıştır. Beklenen: FAIL.
- [ ] **Step 3:** Yaz.
- [ ] **Step 4:** Testleri yeniden çalıştır. Beklenen: PASS.
- [ ] **Step 5:** Commit: `feat(minecraft): mrpack içe aktarma`

### Task 8: Tauri komutları, başlatma ve çökme mesajı

**Files:**
- Create: `app/src-tauri/src/minecraft.rs`: komutlar
- Create: `crates/aurum-minecraft/src/crash.rs`
- Modify: `app/src-tauri/src/commands.rs`: `launch_game` içindeki gizle, izle ve geri getir mantığı yardımcıya taşınır
- Modify: `app/src-tauri/src/lib.rs`: `McState` yönetimi ve komut kayıtları
- Modify: `app/src-tauri/Cargo.toml`: `aurum-minecraft` bağımlılığı

**Interfaces:**
- Consumes: Task 1–7'deki her şey. Mevcut `find_game`, `watch_game`, `show_main`, `HIDDEN`.
- Produces (Rust):
  - `pub fn launch_and_watch(app: AppHandle, game: Game, event_id: String, on_end: Box<dyn FnOnce(WatchEnd) + Send>)` (`commands.rs`). `launch_game` artık bunu `on_end` = no-op ile çağırır, davranışı değişmez.
  - `crash.rs`:
    - `pub struct CrashSummary { pub description: String, pub suspects: Vec<String>, pub report: PathBuf }`
    - `pub fn latest_crash(instance: &Path, since_unix: i64) -> Option<CrashSummary>`: `crash-reports/crash-*.txt` dosyaları arasından değişiklik zamanı `since` sonrası olan en yenisini seçer.
      - `description`: `Description:` satırının değeri.
      - `suspects`: Fabric raporundaki `Suspected Mod`/`Suspected Mods` başlığının altındaki girintili satırlardan mod adları.
- Produces (Tauri komutları; hepsi `Result<_, String>`, hata metinleri Türkçe):
  - `mc_profiles() -> Vec<McProfileView>`: `McProfileView` = `McProfile` + `art_src: Option<String>` + `mod_count: usize` + `installing: bool`
  - `mc_versions(kind: ProfileKind) -> Vec<McVersionView { mc, available: bool }>`: Doki Client için manifestteki `verified` değeri, Özel için Mojang listesindeki 1.16.5 ve sonrası sürümler `available: true`.
  - `mc_loader_versions(mc, loader) -> Vec<String>`
  - `mc_create(req: CreateReq) -> McProfileView`. `CreateReq` = `{ name, kind, source: "doki" | "scratch" | "mrpack", mc?, loader?, loader_version?, mrpack_path? }`. Profil hemen listeye `installing: true` olarak eklenir. Kurulum arka plan iş parçacığında yürür ve `mc-progress` olayları yayar: `{ id, step: "loader" | "mods" | "overrides" | "done" | "error", percent, message? }`. Hata olursa profil `error` durumuyla kalır ve "Yeniden dene" mümkün olur.
  - `mc_retry(id)`, `mc_delete(id)` (profil klasörü + resmî launcher kaydı; ortak `versions/` dokunulmaz), `mc_update(id, patch: McSettingsPatch)` (ad, ram_mb, jvm_args, resolution, art)
  - `mc_search_mods(id, query, offset) -> Vec<ModHit>`, `mc_add_mod(id, project_id)`, `mc_toggle_mod(id, project_id, on)`, `mc_remove_mod(id, project_id)`, `mc_list_mods(id) -> Vec<ModEntry>`, `mc_undo(id)`
  - `mc_open_folder(id)`
  - `mc_launch(id)`:
    1. Resmî launcher kurulu değilse `"Resmî Minecraft Launcher kurulu değil"` hatası döner ve indirme sayfası açılır.
    2. `upsert_profile` çağrılır (`lastUsed` = şimdi).
    3. `minecraft:java` oyunu `launch_and_watch` ile başlatılır.
    4. Oyun bitince `latest_crash(instance, başlatma_zamanı)` çağrılır. Sonuç varsa `mc-crashed { id, description, suspects }` olayı yayılır.

    `last_played` güncellenir.

- [ ] **Step 1: Failing tests:**
  - `crash.rs`:
    - `parses_description_and_suspects`: test verisi `tests/data/crash-fabric.txt`, Fabric biçiminde ve `Suspected Mods: Sodium (sodium)` içerir.
    - `ignores_reports_older_than_launch`
  - `app/src-tauri`: `create_req_validation`: `source: "scratch"` ama `mc` yoksa hata döner. `source: "mrpack"` ama yol `.mrpack` ile bitmiyorsa hata döner.
- [ ] **Step 2:** `cargo test --workspace` çalıştır. Beklenen: FAIL.
- [ ] **Step 3:** Yaz. `launch_game`'in mevcut testleri ve davranışı aynı kalmalı.
- [ ] **Step 4:** `cargo test --workspace` çalıştır. Beklenen: PASS, eski testler dahil.
- [ ] **Step 5:** Commit: `feat(app): minecraft komutları, başlatma ve çökme özeti`

### Task 9: Arayüz (Minecraft sayfası, Yeni profil penceresi, Modlar ve Ayarlar)

**Files:**
- Modify: `app/src/api.ts`: Task 8 komutlarının sarmalayıcıları ve tipleri
- Modify: `app/src/components/Rail.tsx`: `Page` tipine `"minecraft"` eklenir, Minecraft düğmesi açılır
- Modify: `app/src/App.tsx`: sayfa yönlendirmesi
- Create: `app/src/components/minecraft/MinecraftPage.tsx`, `ProfileList.tsx`, `ProfileStage.tsx`, `NewProfileModal.tsx`, `ModsPanel.tsx`, `ProfileSettings.tsx`, `minecraft.css`
- Test: `app/src/__tests__/minecraft/*.test.tsx`

**Davranış (taslaklar: `.superpowers/brainstorm/1556-1796407925/content/profiller.html` B seçeneği, `yeni-profil.html` A seçeneği):**
- **Sol liste:** "+ Yeni profil" düğmesi ve iki grup, "Doki Client" ve "Benim profillerim". Satırda görsel, ad ve alt yazı (`<loader> · <n> mod`; Rust için turuncu `Rust motoru · 26.3`). Kurulmakta olan profilde ilerleme çubuğu, hatalı profilde "Yeniden dene" görünür.
- **Sahne:**
  - Seçili profilin görseli bulanık arka plan olarak kullanılır.
  - Tür etiketi gösterilir. Özel profil modpack'ten geldiyse `MODPACK` etiketi çıkar.
  - Başlık, bilgi kutucukları (yükleyici, mod sayısı, son oynama) ve OYNA, Modlar, Ayarlar, ⋯ düğmeleri vardır. ⋯ menüsü: klasörü aç, son değişikliği geri al, sil.
  - Kurulum sürerken ya da oyun açıkken OYNA kapalıdır.
- **Yeni profil penceresi:**
  - Adım 1: Doki Client / Özel / Rust. Rust kartı kapalı, "yakında" etiketli.
  - Adım 2, Doki Client: sürüm listesi. `available: false` olanlar kapalı ve "yakında" etiketli.
  - Adım 2, Özel: CurseForge (kapalı, "yakında"), Modrinth (modpack arama → seçilen paketin `.mrpack` dosyası indirilip `source: "mrpack"` olarak kurulur), Dosyadan (`pickFile("Modpack", ["mrpack"])`), Sıfırdan (ad, Minecraft sürümü, yükleyici, yükleyici sürümü). Forge/NeoForge sürüm listesi `mc_loader_versions` ile dolar.
  - "Oluştur" düğmesinden sonra pencere kapanır ve ilerleme listede görünür.
- **Modlar paneli:**
  - Yüklü modlarda aç/kapat anahtarı ve kaldır düğmesi var. `bundled` olanlarda kaldır yerine "Doki Client" rozeti görünür.
  - "Mod ekle" arama kutusu `mc_search_mods` çağırır. 300 ms bekletmeli. Sayfa sonunda "daha fazla" düğmesi var.
  - Hata mesajları mevcut `Toast` ile gösterilir.
- **Ayarlar paneli:** ad; RAM (otomatik anahtarı ve MB kaydırıcısı); ek JVM argümanları (gelişmiş, kapalı açılır bölüm); çözünürlük; görsel seçme (`pickImage`); profili sil (onay iletişim kutusuyla).
- **Çökme:** `mc-crashed` olayı gelince sahnede bir kutu açılır. İçinde açıklama, şüpheli modlar ve "Son değişikliği geri al", "Modu kapat" (şüpheli mod tekse) ve "Klasörü aç" düğmeleri var.
- **Resmî launcher bilgilendirmesi:** OYNA'ya ilk basışta bir kez "Resmî Minecraft Launcher açılacak, orada Oyna'ya bas" toast'u gösterilir.

- [ ] **Step 1: Failing tests (vitest + Testing Library, `invoke` mock'lanır):**
  - `Rail` testi güncellenir: Minecraft düğmesi açık ve tıklanınca sayfa `minecraft` olur.
  - `NewProfileModal`:
    - `rust_and_curseforge_are_disabled_yakinda`
    - `unavailable_doki_versions_disabled`
    - `scratch_sends_create_req`: beklenen gönderim `{ source: "scratch", mc: "1.21.1", loader: "fabric", ... }`.
  - `ProfileList`:
    - `groups_doki_and_mine`
    - `rust_subtitle_is_orange_and_named_rust`
  - `ModsPanel`:
    - `bundled_mod_has_no_remove`
    - `search_is_debounced`
  - `ProfileStage`: `play_disabled_while_installing`
- [ ] **Step 2:** `npx vitest run` çalıştır. Beklenen: FAIL.
- [ ] **Step 3:** Bileşenleri yaz. Stil `theme.css` değişkenlerini ve etiket renklerini kullanır.
- [ ] **Step 4:** `npx vitest run` ve `npm run build` çalıştır. Beklenen: PASS, tsc hatası yok.
- [ ] **Step 5:** Commit: `feat(ui): minecraft sayfası, yeni profil, modlar ve ayarlar`

### Task 10: Gerçek sistemde doğrulama ve kurulum paketi

Kullanıcının gerçek `launcher_profiles.json` dosyasına ve oyun verisine dokunmadan önce yedek alınır.

- [ ] **Step 1:** `%APPDATA%\.minecraft\launcher_profiles.json` dosyasını yedekle ve hash'ini not et.
- [ ] **Step 2:** Release derlemesiyle bir **Doki Client 26.3** profili oluştur.
  - OYNA'ya bas: resmî launcher açılmalı ve "Doki · …" profili listenin başında olmalı. Bu kısmı kullanıcının yapması gerekiyor, çünkü giriş onun hesabıyla.
  - Oyunda ana menüye ve bir dünyaya gir, sonra kapat.
  - Doki tepsiden geri gelmeli.
  - Bu sürümü `verified: true` yap.
- [ ] **Step 3:** Aynı denemeyi en az şu sürümlerde yap: **1.21.1, 1.20.1, 1.18.2, 1.16.5**. Kalan sürümler bu aşamada `verified: false` kalabilir ("yakında"). Doğrulanan listeyi rapora yaz.
- [ ] **Step 4:** Özel profilleri dene:
  - Sıfırdan Fabric 1.21.1, ardından Modrinth'ten Sodium ekle.
  - Sıfırdan NeoForge 1.21.1 kur.
  - Bir `.mrpack` içe aktar.
  - Bir modu bilerek bozup çöktür: çökme kutusu çıkmalı ve "geri al" çalışmalı.
- [ ] **Step 4b (genel incelemeden):** İki Forge/NeoForge profilini aynı anda kur; bir Doki Client sürümünde bütün isteğe bağlı modları işaretleyip aç; yeni bir profilde çökmeden hemen sonra "geri al"a bas (paket modları silinmemeli); `hide_on_launch` açıkken çökme kutusunun pencere geri gelince göründüğünü doğrula; Forge/NeoForge kurucu bayraklarının (`--installClient`, `--install-client`) gerçekten çalıştığını doğrula.
- [ ] **Step 5:** Ağ kapalıyken profil oluşturmayı dene: açık hata mesajı ve "Yeniden dene" görünmeli. Ağ açılınca tamamlanmalı.
- [ ] **Step 6:** `launcher_profiles.json` içinde yalnızca `doki-*` kayıtlarının eklendiğini kontrol et. Diğer alanlar yedekle aynı olmalı.
- [ ] **Step 7:** Sürümü `1.3.0` yap (arayüzde "1.3" olarak gösterilir; kullanıcının kararı) (`tauri.conf.json`, `package.json`, `Cargo.toml`) ve `scripts/build-installer.ps1` ile kurulum paketini üret.
- [ ] **Step 8:** Commit: `chore: sürüm 1.3.0`. Ardından kullanıcıya hatırlat: Azure kaydı ve Mojang başvurusu (2. adım: Doki'nin kendi girişi) ile CurseForge anahtarı başvurusu.
