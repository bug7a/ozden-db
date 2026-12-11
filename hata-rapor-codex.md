# Ozden DB hata raporu

2026-12-11 · Sürüm `0.4.2` · İncelenen commit `27e446a`

Üçü P0, dördü P1 olmak üzere yedi hata doğrulandı. En ciddi bulgular SQLite’ta tüm tabloya onaysız yazılması, PostgreSQL’de Stop’a basıldıktan sonra güncellemenin çalışması ve MySQL’de yeniden bağlantının sonraki yazmayı otomatik kaydetmesi.

**Durum (11 Aralık 2026):** yedisi de doğrulandı ve düzeltildi. Sürücüdeki beşinin eski kodda kırmızı olan bir testi var, sayfadaki ikisi pencere kontrolünde. Ne yapıldığı: [plan.md](plan.md), "Codex'in üçüncü hata raporu". Aşağıdaki satır numaraları incelenen commit'e aittir.

## P0 — İlk düzeltilmesi gerekenler

### 1. SQLite · UPDATE FROM tüm hedef satırları onaysız değiştiriyor

- **Nasıl oluşur** — SQL sekmesinde fiyatları bir katsayıyla güncellemek için `UPDATE products SET price = price * factor FROM rates WHERE rates.id = 1` çalıştır. Koşul katsayıyı seçerken hedef tablonun tüm satırları güncellenir.
- **Doğrulama** — Geçici SQLite dosyasında sorguyu ozden-db-core ile, onay verilmeden çalıştırdım. Plan `rates` için `SEARCH`, `products` için `SCAN` gösterdi. `everyRow` değeri `false` döndü ve fiyatlar 10, 20’den 20, 40’a çıktı.
- **Neden** — Plan denetimi herhangi bir üst düzey SEARCH satırını yeterli sayıyor. Aranan tablonun UPDATE hedefi olup olmadığını denetlemiyor. [sqlite.rs, plan denetimi](core/src/sqlite.rs#L768) · [sqlite.rs, onay kararı](core/src/sqlite.rs#L739)
- **Düzeltme** — Plan düğümünü güncellenen hedef tabloyla eşleştir. Test, yalnız kaynak tablo anahtarla aranıyorsa onay alınana kadar fiyatların aynı kaldığını, hedef satır anahtarla seçiliyorsa normal çalıştırmanın sürdüğünü doğrulamalı.

### 2. PostgreSQL · Stop’a basıldıktan sonra bekleyen güncelleme yazılıyor

- **Nasıl oluşur** — Bir SQL sekmesinde `BEGIN` ardından `ALTER TABLE` çalıştırarak tablo kilidini tut. İkinci sekmede aynı tabloda anahtarla bir satırı güncelle, kilidi beklerken Stop’a bas ve ilk işlemi geri al.
- **Doğrulama** — PostgreSQL 5433’te ozden-db-core ile pg_stat_activity üzerinden EXPLAIN’in kilit beklediğini gördüm. Arayüzdeki 20 iptal denemesini çekirdekte tekrarladım. Hepsi `false` döndü. Kilidi bırakınca UPDATE başarılı oldu ve değer 10’dan 20’ye çıktı.
- **Neden** — Sürücü EXPLAIN’i iptal anahtarını kaydetmeden çalıştırıyor. Bu aşamada Stop çalışan sorgu bulamıyor. Arayüz denemeleri bitirince, plan yanıtını alan sürücü yazmaya devam ediyor. [postgres.rs, çalıştırma sırası](core/src/postgres.rs#L240) · [postgres.rs, iptal](core/src/postgres.rs#L1511) · [query-tab.js, Stop](ui/query-tab.js#L400)
- **Düzeltme** — İptali Run’ın EXPLAIN dahil tüm aşamalarına uygula ve iptal edilen planın ardından asıl ifadeyi çalıştırma. Test, kilit beklerken Stop aldıktan sonra kilit bırakılsa bile satırın değişmediğini doğrulamalı.

### 3. MySQL · Yeniden bağlantıdan sonra Roll back eklenen satırı geri almıyor

- **Nasıl oluşur** — Bir SQL sekmesinde `SET autocommit = 0` çalıştır. İlk yazmadan önce oturum zaman aşımına uğrasın. Aynı sekmede bir satır ekle ve `ROLLBACK` çalıştır.
- **Doğrulama** — MySQL 3307’de ozden-db-core ile yalnız deneme oturumunun zaman aşımını iki saniyeye ayarladım. Sonraki Run sessizce yeni sunucu oturumunda çalıştı ve autocommit 0’dan 1’e döndü. `INSERT` ve `ROLLBACK` hata vermedi. Satırın tabloda kaldığını ikinci bağlantıdan doğruladım.
- **Neden** — Sürücü yalnız açık işlem bayrağını saklıyor. Elle kayıt modu açık olsa bile henüz yazma yapılmadıysa bu bayrak kapalı. Yeniden bağlantı sunucunun varsayılan otomatik kayıt ayarıyla kuruluyor ve bekleyen ifade hemen çalışıyor. [mysql.rs, işlem bayrağı](core/src/mysql.rs#L483) · [mysql_sessions.rs, yeniden bağlantı](core/src/mysql_sessions.rs#L79) · [docs/api.md, SQL oturumu](docs/api.md#L241)
- **Düzeltme** — Elle kayıt modunu oturum durumunda izle. Böyle bir oturum koparsa sıradaki komutu çalıştırmadan kullanıcıya bildir. Test, bağlantı koptuktan sonra gönderilen ilk INSERT’in otomatik kaydedilmediğini doğrulamalı.

## P1 — Sonraki sürümden önce düzeltilmesi gerekenler

### 4. MySQL · Ekranda satır gösteren sorgunun CSV dosyası boş çıkıyor

- **Nasıl oluşur** — SQL sekmesinde `SET @minimum_amount = 100` çalıştır. Ayrı bir Run’da `SELECT id, amount FROM orders WHERE amount >= @minimum_amount` sorgusunu çalıştır ve sonucu CSV olarak dışa aktar.
- **Doğrulama** — MySQL 3307’de ozden-db-core ile sorguyu aynı sekme oturumunda çalıştırdım. Sonuçta tutarı 120 olan sipariş vardı. Aynı sorgunun `export_query` çağrısı başarıyla 0 döndü ve çıktıda yalnız sütun başlıkları vardı.
- **Neden** — Export, sorguyu ayrı bir havuz bağlantısında yeniden çalıştırıyor. Orada oturum değişkeni NULL olduğu için hiçbir satır koşulu sağlamıyor. Arayüz dışa aktarımı başarılı gösteriyor. [query-tab.js, dışa aktarma](ui/query-tab.js#L587) · [mysql.rs, sorgunun yeniden çalıştırılması](core/src/mysql.rs#L1600) · [app.js, sonuç bildirimi](ui/app.js#L379)
- **Düzeltme** — Sorguyu aynı oturum bağlamında salt okunur olarak yeniden çalıştır veya o bağlamın korunamadığını dosya yazmadan bildir. Test, oturum değişkenine dayanan sonucu dışa aktarırken ekranda bulunan satırın dosyaya geldiğini ya da açık bir hata verildiğini doğrulamalı.

### 5. MySQL ve PostgreSQL · Ek dosya sütunu olan tablonun ızgarası tüm dosyaları belleğe alıyor

- **Nasıl oluşur** — PDF veya resimleri BLOB ya da bytea sütununda tutan bir tabloyu Rows görünümünde aç. Izgara dosya başına 16 baytlık bir önizleme gösterse de bir sayfada 500 satıra kadar dosya okur.
- **Doğrulama** — MySQL 3307 ve PostgreSQL 5433’te ozden-db-core üzerinden `table_page` çağrısıyla 24 adet 1 MiB değer okudum. Yanıt her dosyanın yalnız ilk 16 baytını içerdi. Rust ayırıcısında tepe bellek artışı MySQL’de 48,0 MiB, PostgreSQL’de 92,9 MiB oldu. Aynı büyüklükte dosyalarla dolu bir sayfada bu davranış bellek baskısı yaratıyor.
- **Neden** — MySQL tam BLOB değerlerini, PostgreSQL ise bytea değerlerinin tam onaltılık metnini getiriyor. Sürücüler sayfayı bellekte topladıktan sonra önizlemeyi kesiyor. [table-tab.js, sayfa boyutu](ui/table-tab.js#L29) · [mysql.rs, sayfanın okunması](core/src/mysql.rs#L617) · [postgres.rs, metne dönüştürme](core/src/postgres.rs#L649) · [postgres.rs, sayfanın okunması](core/src/postgres.rs#L719)
- **Düzeltme** — Izgara sorgusunda ikili sütundan yalnız bayt sayısını ve ilk 16 baytı getir. Test, aynı sayıda daha büyük dosya okunurken ızgaranın bellek tüketiminin dosya boyutuyla artmadığını ve hücreden dosyaya kaydetmenin tam içeriği verdiğini doğrulamalı.

### 6. Pencere kapanışı · SQL taslağının son değişikliği kayboluyor

- **Nasıl oluşur** — Açık işlem yokken SQL sekmesindeki sorguyu değiştir ve hemen pencereyi kapat. Uygulamayı yeniden açınca sekmenin eski metni gelir.
- **Doğrulama** — Node’da gerçek sekme saklama ve pencere kapanış işlevlerini çalıştırdım. `SELECT 1` saklandıktan sonra metni `SELECT 2` yaptım. 800 ms’lik yazma hâlâ beklerken kapanışa izin verildi ve köprüye son metin gönderilmedi.
- **Neden** — Editör değişikliklerini gecikmeli yazıyor. Bağlantıyı kapatma yolu bekleyen sekmeleri yazar, pencereyi kapatma yolu yalnız kaydedilmemiş hücreleri ve açık işlemleri denetler. [query-tab.js, editör değişikliği](ui/query-tab.js#L111) · [app.js, gecikmeli yazma](ui/app.js#L858) · [app.js, pencere kapanışı](ui/app.js#L1293) · [backend.js, kapanış köprüsü](ui/backend.js#L111)
- **Düzeltme** — Onaylanan pencere kapanışında son sekme durumunun yazılmasını bekle. Test, gecikme süresi dolmadan pencere kapatıldığında ve yeniden açıldığında son SQL metninin geldiğini doğrulamalı.

### 7. Yabancı anahtar listesi · Arama mevcut kaydı bulamıyor

- **Nasıl oluşur** — Yabancı anahtar hücresinin listesini aç ve ilk yükleme bitmeden bir kayıt adı yaz. Eşleşen kayıt arama sonucunda görünmez.
- **Doğrulama** — Node’da gerçek arama ve seçenek oluşturma işlevlerini, ilk liste yanıtını geciktiren bir Backend ile çalıştırdım. Ankara için ilk arama yalnız `id` sütununu kullandı ve boş liste gösterdi. Ad sütunu öğrenildikten sonra aynı arama 71 numaralı kaydı buldu.
- **Neden** — İlk yanıt gelene kadar arama yalnız anahtar sütununu kullanıyor. Arama başladıysa ilk yanıt eski sayılıp atılıyor. Arama yanıtından ad sütunu öğrenilse bile aynı metinle yeniden arama yapılmıyor. [table-tab.js, arama sütunları](ui/table-tab.js#L1435) · [table-tab.js, geç yanıt ve ad sütunu](ui/table-tab.js#L1461)
- **Düzeltme** — Aramayı ad sütunu bilindiğinde başlat veya ad sütunu öğrenildiği anda son aramayı yenile. Test, ilk liste beklerken yazılan adın tekrar yazmaya gerek kalmadan eşleşen kaydı gösterdiğini doğrulamalı.

## Doğrulama kapsamı

`core/src`, `src-tauri/src` ve `ui/` içindeki bağlantı düzenleme, yeniden bağlanma, gezinme, düzenleme, kaydetme, SQL oturumu ve geçmişi, dosya ve aktarım, yapı değişikliği ve kapanış akışlarını inceledim. Önceki iki raporu proje planındaki kararlarla karşılaştırdım.

Sürücü denemelerini ozden-db-core üzerinden tek tek, Cargo’yu çevrimdışı ve bu kopyanın `target/` diziniyle kullanarak yaptım. SQLite için geçici dosyalar, MySQL 3307 için ayrı `codex_` veritabanları, PostgreSQL 5433 için ayrı `codex_` şemaları kullandım. İki arayüz bulgusunu Node’da doğruladım. Bellek ölçümü sürücü sürecindeki ayırmaları kapsadı. Yerel uygulama penceresi, MariaDB ve tam test paketleri çalıştırılmadı. Güvenlik incelemesi kapsam dışıydı.
