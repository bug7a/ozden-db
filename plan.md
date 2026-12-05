# Ozden DB: plan

Küçük, ücretsiz bir MySQL veritabanı editörü. Masaüstü uygulaması (macOS önce, sonra Windows ve Linux), OzdenUI minimal
tema. Kurallar: [CLAUDE.md](CLAUDE.md), komutlar: [docs/api.md](docs/api.md).

## Kararlar

| Tarih | Karar | Neden |
|---|---|---|
| 2026-12-05 | **Tauri 2** (Rust + sistemin web görünümü) | Küçük uygulama (birkaç MB), üç sistem için tek kod; sayfa basic.js ile yazılır, veritabanı işi Rust'ta. |
| 2026-12-05 | Adı **Ozden DB**, klasörü `__projects/ozden-db/`, kendi git'i | js-components'tan ayrı bir ürün; OzdenUI bileşenlerini kopya olarak taşır. |
| 2026-12-05 | **Apache 2.0**, ücretsiz | OzdenUI ile aynı lisans. |
| 2026-12-05 | **Başka veritabanları için yapı şimdiden**: `Driver` trait'i, her tür bir sürücü | Yeni tür = yeni sürücü; sayfa ve komutlar değişmez. Bugün yalnız MySQL. |
| 2026-12-05 | **Web sürümü için yapı şimdiden**: `core` crate'i Tauri bilmez, komutlar yalnız JSON alıp verir, sayfa tek yerden çağırır (`ui/backend.js`) | Web sürümü = aynı core üstünde küçük bir web sunucusu + `Backend.call()`'un tek satırı. |
| 2026-12-05 | Hücre değerleri **metin** (mysql_async metin protokolü) | 2^53 üstü BIGINT ve DECIMAL JavaScript sayısında yuvarlanır; sunucunun yazdığı metin aynen gelir. |
| 2026-12-05 | Şifreler **sistemin anahtar deposunda** (Keychain / Credential Manager / Secret Service), dosyada asla | Ayar dosyası kopyalansa da şifre gitmez. |
| 2026-12-05 | Testler **projenin kendi MySQL'inde** (port 3307, `tools/test-mysql.sh`) | Bilgisayardaki asıl MySQL'e (3306) hiçbir test dokunmaz. |
| 2026-12-05 | Düzenleme **birincil anahtarla**, kaydetme **tek transaction** | Anahtarsız tablo ve view salt okunur (pencere nedenini söyler); bir satır bulunamazsa hiçbir şey kaydedilmez. |
| 2026-12-05 | Windows'ta test sunucusu **MySQL 8.4 ZIP'i** + `tools/test-mysql.ps1` | winget'in MySQL paketlerinin indirme adresleri 404 (Oracle eski sürümleri arşive taşıyor); ZIP kurulum ve servis istemiyor, tek klasörde duruyor. |
| 2026-12-05 | Pencere ortada açılır (`"center": true`) | winpc'de sol üst köşede açılıyordu. |
| 2026-12-05 | Stop: `cancel_query` true / false döner, sayfa 100 ms arayla 20 kez sorar | Run'dan hemen sonra basılan Stop sorgu sunucuya varmadan gelebiliyordu ve kayboluyordu (pencere kontrolü buldu). |

## v0.1 (2026-12-05): bitti

- Bağlantı listesi: ekle, düzenle, sil, dene; şifre saklama ya da her açılışta sorma; TLS.
- Ağaç: veritabanları, tablolar, view'lar; filtre.
- Tablo satırları: sayfa başına 100 satır, WHERE koşulu (tek ifade, `;` reddedilir), sütuna göre sıralama.
- Hücre düzenleme: çift tık ya da sağ tık menüsü (düzenle, NULL yap, geri al, kopyala); değişen hücre sarı;
  Kaydet / Vazgeç; kaybolacak değişiklik varsa önce sorar.
- SQL sekmesi: CodeEditor (minimal görünüm, js-components'a eklendi), seçili metni ya da hepsini çalıştırır, her
  ifadenin sonucu, hatalı ifadenin hatası, Stop.
- Kısayollar: ⌘R / F5, ⌘↵, ⌘S, ⌘T. Açık ve koyu tema (sistemden).
- Kontroller: `cargo test` (8 birim, 6 sürücü, 5 proje testi), clippy temiz, pencere kontrolü 32 PASS.
- Windows (2026-12-05, winpc): kurulum dosyası derlendi ve kuruldu (masaüstü kısayolu), `cargo test` ve pencere
  kontrolü MySQL 8.4.11 ile ALL PASS. Pencere kontrolünün güvenlik politikası denemesi WebView2'de yanlış FAIL
  veriyordu (kontrol betiği DevTools ile çalışır, o sürece metin kod olarak çalışabilir): deneme sonraki bir göreve alındı.

## Sırada

1. **Linux'ta denemek**: pencere kontrolü Linux sanal makinesinde. macOS ve Windows'ta denendi.
2. **GitHub deposu ve CI**: `tests.yml` (Linux ve macOS'ta MySQL 8.4 ile, Windows'ta sunucusuz testler) ve
   `build.yml` (etiketle sürüm) yazıldı ama **hiç çalışmadı**: depo açılınca ilk koşuda düzeltilecekler çıkabilir.
3. **İmzalama**: uygulama imzasız; macOS'ta Developer ID + notarization, Windows'ta kod imzalama sertifikası.
   İmzasız sürümde kullanıcı bir kez "yine de aç" der (README'de yazıyor).
4. **SSH tüneli**: uzak sunuculara güvenli bağlanmak için en çok istenecek özellik.
5. **İçe / dışa aktarma**: bir tabloyu ya da sonucu CSV / SQL olarak dışa vermek; CSV içe almak.
6. **Şema düzenleme**: tablo oluşturma, sütun ekleme / değiştirme, indeksler.
7. **Satır ekleme ve silme**: v0.1 yalnız var olan hücreleri değiştirir.
8. **Başka veritabanları**: PostgreSQL ve SQLite ilk adaylar (`docs/api.md` "Another kind of database").
9. **Web sürümü**: aynı core üstünde bir web sunucusu (axum); şifreler, oturum ve erişim kararları o sürümün işi
   (`docs/api.md` "A web version").
