# Ozden DB hata raporu

2026-12-11 · Sürüm 0.4.2 · İncelenen commit `9f08173`

Dördüncü turda tablo yapısı değişikliklerini, CSV içe aktarmayı ve uygulama dosyalarını inceledim. Üç motoru da deneyerek toplam 13 hata doğruladım. Bunlar arasında başka tablolardaki kayıtların silinmesi, değerlerin sessizce değişmesi ve seçilmeyen bir dosyanın üzerine yazılması var.

**Durum (11 Aralık 2026):** on üçü de doğrulandı ve düzeltildi. Sürücüdeki dokuzunun test sunucusunda testi var (sekizi eski kodda kırmızı; tetikleyicininki yeni bir alanı sınar), sayfadaki üçü pencere kontrolünde, dosya yazımınınki uygulamanın birim testinde. Ne yapıldığı: [plan.md](plan.md), "Codex'in dördüncü hata raporu". Aşağıdaki satır numaraları incelenen commit'e aittir.

## P0 — İlk düzeltilmesi gerekenler

### 1. SQLite · Tablo silme, başka tablolardaki kayıtları da siliyor

- **Nasıl oluşur** — Sipariş kalemleri sipariş tablosuna `ON DELETE CASCADE` ile bağlıyken yapı menüsünden sipariş tablosunu sil. Onay penceresi yalnız seçilen tablonun ve satırlarının silineceğini söylüyor.
- **Doğrulama** — ozden-db-core ile `schema_sql` yalnız `DROP TABLE "main"."orders"` döndürdü. `change_schema` başarıyla bitti. Yerinde kalan `items` tablosunun satır sayısı 2’den 0’a düştü.
- **Neden** — SQLite bağlantısında yabancı anahtarlar etkin. `DROP TABLE` satırları da sildiğinden yabancı anahtarın silme kuralı çalışıyor. Diyalog bu etkiyi göstermiyor. [sqlite.rs, yabancı anahtarlar](core/src/sqlite.rs#L148) · [sqlite_schema.rs, tablo silme](core/src/sqlite_schema.rs#L622) · [schema-dialog.js, onay](ui/schema-dialog.js#L589)
- **Düzeltme** — Bağlı kayıtları etkileyen silmeyi durdur veya etkilenecek tabloları gösterip ayrıca onay al. Test, kullanıcı ek onay vermediğinde iki tablonun da aynı kaldığını doğrulamalı.

### 2. SQLite · CSV’deki çakışma eski kaydı ve bağlı satırlarını siliyor

- **Nasıl oluşur** — `UNIQUE ON CONFLICT REPLACE` kullanan bir tabloda, mevcut bir kodla aynı koda sahip ama farklı kimlikli bir CSV satırı aktar. Örneğin müşteri kodu benzersizdir ve rezervasyonlar müşterinin kimliğine bağlıdır.
- **Doğrulama** — ozden-db-core, `2,A` satırı için 1 kayıt aktarıldığını döndürdü. Kodu `A` olan eski müşteri ve notu kayboldu, yeni müşterinin notu NULL oldu. Eski müşteriye bağlı rezervasyon sayısı 1’den 0’a düştü.
- **Neden** — SQLite düz `INSERT` için tablonun `REPLACE` kuralını uyguluyor. Çakışan satırı siliyor ve silme kuralı bağlı satıra da işliyor. Sürücünün eklenen satır sayısı denetimi bu silmeleri görmüyor. [sqlite_save.rs, INSERT](core/src/sqlite_save.rs#L428) · [sqlite_save.rs, satır sayısı denetimi](core/src/sqlite_save.rs#L489)
- **Düzeltme** — CSV aktarımında çakışmayı `INSERT OR ABORT` ile hata say ve işlemin tamamını geri al. Test, önce geçerli bir satır geldiğinde bile eski kaydın ve bağlı satırlarının korunduğunu doğrulamalı.

### 3. Dosyaya kaydetme · Seçilmeyen bir dosya siliniyor

- **Nasıl oluşur** — Bir dışa aktarmayı `rows.csv` olarak kaydet. Aynı klasörde başka bir aktarımın kullandığı `rows.csv.part` dosyası varsa onun içeriği de kaybolur. Hücreden dosyaya kaydetmede de aynı durum oluşur.
- **Doğrulama** — İki Rust yazma yordamını kaynaklarından alıp geçici bir Cargo örneğinde çalıştırdım. Her ikisi de hazır duran komşu `.part` dosyasını sildi. Aynı hedefe giden iki dışa aktarmanın adımlarını iç içe yürüttüm. İlki başarı bildirdi, ikincisi hata verdi ve hedefte iki çıktının karışımı kaldı.
- **Neden** — İki yol da geçici dosya adını hedefe sabit `.part` ekleyerek seçiyor. Açarken var olan dosyanın içeriğini siliyor, sonunda aynı dosyayı hedefe taşıyor. [connections.rs, dışa aktarma dosyası](src-tauri/src/connections.rs#L476) · [cell_files.rs, hücre dosyası](src-tauri/src/cell_files.rs#L170) · [settings.rs, dosyaya yazma](src-tauri/src/settings.rs#L99)
- **Düzeltme** — Hedef klasörde her işlem için benzersiz bir geçici dosya oluştur. Test, var olan komşu dosyayı korumalı ve örtüşen iki yazmanın çıktısının birbirine karışmadığını doğrulamalı.

### 4. PostgreSQL · Sütun daraltılırken kodun son karakteri kayboluyor

- **Nasıl oluşur** — Noktalama işaretlerini karşılaştırmada önemsiz sayan bir ICU collation kullanan `varchar(8)` sütununa `AB-` yaz. Yapı penceresinde türünü `varchar(2)` yap.
- **Doğrulama** — ozden-db-core ile değişiklik başarıyla tamamlandı. Sorgu, önce `AB-` ve uzunluk 3, sonra `AB` ve uzunluk 2 döndürdü. Önizlemede collation korunuyordu.
- **Neden** — Tür denetimi dönüştürülen metni sütunun kendi collation’ıyla karşılaştırıyor. Bu karşılaştırmada `AB-` ve `AB` eşit sayılıyor. [pg_schema.rs, tür denetiminin karşılaştırması](core/src/pg_schema.rs#L1024)
- **Düzeltme** — Dönüşüm öncesi ve sonrası metinleri `COLLATE "C"` ile karşılaştır. Test, noktalama işareti kaybolacaksa değişikliğin durduğunu ve genişletmenin çalıştığını doğrulamalı.

### 5. MySQL · Metin JSON türüne çevrilirken sayı hassasiyeti kayboluyor

- **Nasıl oluşur** — Bir TEXT sütununda `{"amount": 123456789.123456789}` gibi yüksek hassasiyetli tutarlar varsa yapı penceresinden sütunun türünü JSON yap.
- **Doğrulama** — MySQL 8.4.11’de ozden-db-core ile değişiklik başarıyla tamamlandı. JSON alanındaki tutar `123456789.12345679` oldu.
- **Neden** — Tür denetimi, hedef tip JSON olduğunda dönüşümü kayıpsız kabul edip satırları sınamıyor. MySQL bu sayıyı JSON’da aynı hassasiyetle tutmadı. [mysql_type.rs, denetimin atlanması](core/src/mysql_type.rs#L66) · [mysql_type.rs, JSON dönüşümü](core/src/mysql_type.rs#L269)
- **Düzeltme** — JSON’a dönüşümde sayıları hassasiyet kaybı olmadan karşılaştır ve kayıp varsa ALTER’ı durdur. Test, boşluk düzeni değişse bile sayıları aynı kalan bir JSON’u kabul etmeli ve bu örneği reddetmeli.

### 6. MySQL ve PostgreSQL · Sütun türü değişince varsayılan tutar sessizce yuvarlanıyor

- **Nasıl oluşur** — `DECIMAL(8,3) DEFAULT 12.345` sütununda mevcut kayıtların tümü iki ondalık basamağa sığıyorsa türü `DECIMAL(8,2)` yap. Varsayılan alanını değiştirmeden kaydet.
- **Doğrulama** — ozden-db-core ile iki motorda ALTER başarılı oldu. Eski `12.300` kaydı sayısal değerini korudu. Ardından tutar vermeden eklediğim satır, eski varsayılan `12.345` yerine `12.35` aldı.
- **Neden** — İki tür denetimi de tablonun mevcut satırlarını okuyor. MySQL tanımdaki varsayılanı yeni türle yeniden yazıyor. PostgreSQL varsayılanı yerinde bırakıyor ve yeni satır eklenirken değeri yeni türe uyduruyor. [mysql_type.rs, denetlenen satırlar](core/src/mysql_type.rs#L111) · [mysql_schema.rs, varsayılanın yazılması](core/src/mysql_schema.rs#L276) · [pg_schema.rs, tür ve varsayılan planı](core/src/pg_schema.rs#L1024)
- **Düzeltme** — Mevcut sabit varsayılanı da yeni türe karşı denetle. Değer değişiyorsa kullanıcıdan yeni varsayılanı açıkça seçmesini iste. Test, tablonun satırları yeni türe sığsa bile kayıplı varsayılanın sessizce uygulanmadığını doğrulamalı.

### 7. CSV · MySQL ve PostgreSQL, içe aktarılan tutarı uyarısız yuvarlıyor

- **Nasıl oluşur** — `12.345` içeren bir CSV’yi `DECIMAL(8,2)` ya da `numeric(8,2)` sütununa aktar.
- **Doğrulama** — İki motorda ozden-db-core 1 satır yazıldığını bildirdi. İkisinde de sorgu `12.35` döndürdü ve aktarım uyarı vermedi.
- **Neden** — PostgreSQL eklenen satır sayısını denetliyor. MySQL katı modda yazıyor ve başarılı INSERT’in ardından satırları sayıyor. İki yol da sunucunun ondalık değeri yuvarladığını denetlemiyor. [mysql.rs, katı oturum modu](core/src/mysql.rs#L1631) · [mysql_import.rs, yazma ve sayım](core/src/mysql_import.rs#L232) · [pg_save.rs, yazma ve sayım](core/src/pg_save.rs#L519)
- **Düzeltme** — Kesin ondalık değerleri hedef sütunun ölçeğine karşı kayıpsız olarak denetle. Test, `12.500` değerini kabul etmeli, `12.345` yüzünden önceki geçerli satırlar dahil tüm aktarımı geri almalı.

### 8. MySQL · CSV’deki 0 kimliği başka bir kimlikle yazılıyor

- **Nasıl oluşur** — Eski bir tablodan gelen CSV’de kimliği `0` olan kayıt varsa dosyayı `AUTO_INCREMENT` kimlik sütunuyla eşleyerek aktar.
- **Doğrulama** — Deneme oturumunda `NO_AUTO_VALUE_ON_ZERO` ile kaynak kaydın kimliğini 0 olarak yazdım. Aynı tablo tanımına `0,original` satırını ozden-db-core ile aktardım. İçerik yazıldı ama kimlik 1 oldu.
- **Neden** — İçe aktarma mevcut MySQL moduna katı modu ekliyor. `NO_AUTO_VALUE_ON_ZERO` yoksa sunucu CSV’de açıkça verilen 0’ı yeni kimlik isteği sayıyor. [mysql.rs, katı mod ayarı](core/src/mysql.rs#L56) · [mysql.rs, aktarım oturumu](core/src/mysql.rs#L1636) · [mysql_import.rs, CSV değerlerinin bağlanması](core/src/mysql_import.rs#L103)
- **Düzeltme** — İçe aktarma oturumunda açıkça verilen 0’ı koruyan modu etkinleştir. Test, 0’ın aynen yazıldığını, NULL ve eşlenmemiş kimliğin hâlâ otomatik üretildiğini doğrulamalı.

### 9. MySQL · Başarısız içe aktarma, günlüğe yazdığı satırları geri almıyor

- **Nasıl oluşur** — CSV’yi, ekleme tetikleyicisi MyISAM günlük tablosuna yazan bir InnoDB tablosuna aktar. Dosyanın önce geçerli, sonra hatalı satırları olsun.
- **Doğrulama** — ozden-db-core ile 500 geçerli satırdan sonra NOT NULL hatası oluşturdum. Yanıt `Nothing is imported` dedi. Hedef tabloda 0, tetikleyicinin günlüğünde 500 satır kaldı.
- **Neden** — İşlem garantisi yalnız hedef tablonun motoruna göre veriliyor. ROLLBACK, tetikleyicinin MyISAM yazılarını geri alamıyor. [mysql.rs, tablo motorundan karar verme](core/src/mysql.rs#L1220) · [mysql_import.rs, geri alma ve hata](core/src/mysql_import.rs#L182) · [mysql_import.rs, sonuç metni](core/src/mysql_import.rs#L242) · [import-dialog.js, işlem garantisi](ui/import-dialog.js#L51)
- **Düzeltme** — Geri alınamayan tetikleyici yazıları saptanırsa işlemi önceden durdur veya kullanıcıyı uyar. Yan etki denetlenemiyorsa kesin geri alma garantisi verme. Test, InnoDB hedefiyle MyISAM günlüğünü birlikte kullanan örneği kapsamalı.

### 10. PostgreSQL · CSV verisi yanlış sütuna yazılıyor

- **Nasıl oluşur** — Hedef tabloda `sku` ve `"SKU"` adlı iki ayrı sütun varken başlığı `SKU` olan dosyayı otomatik eşlemeyle içe aktar.
- **Doğrulama** — Node’da arayüzün gerçek eşleme işlevi `sku` seçti. Bu eşlemeyi ozden-db-core’a verdim. `AB-17` küçük harfli sütuna yazıldı, `"SKU"` NULL kaldı.
- **Neden** — Arayüz başlığı ve sütun adlarını küçük harfe çevirip ilk eşleşmeyi seçiyor. Tam yazımı aynı olan sütuna öncelik vermiyor. [import-dialog.js, otomatik eşleme](ui/import-dialog.js#L154) · [import-dialog.js, seçilen eşlemenin gönderilmesi](ui/import-dialog.js#L177)
- **Düzeltme** — Önce tam adla eşle. Harf farkı yok sayıldığında birden çok aday varsa seçimi kullanıcıya bırak. Test hem tam eşleşmeyi hem birden çok aday çıkmasını kapsamalı.

### 11. Sekmeler · Yazma hatasından sonra pencere kapanıyor ve SQL taslağı kayboluyor

- **Nasıl oluşur** — Bir SQL taslağını düzenle ve disk doluyken pencereyi kapat. Yeniden açınca son düzenleme gelmez.
- **Doğrulama** — Node’da gerçek sekme yazma ve kapanış işlevlerini çalıştırdım. Son taslağı alan kayıt köprüsüne disk doluluğu hatası döndürttüm. Kapanışa izin verildi, bekleyen yazma işareti silindi ve hata yalnız konsola gitti.
- **Neden** — Rust dosya yazma hatasını döndürüyor. Arayüz, kayıt tamamlanmadan bekleyen yazma işaretini siliyor ve hatayı kapanış işlevine iletmiyor. [tabs.rs, sekme dosyasını yazma](src-tauri/src/tabs.rs#L79) · [app.js, yazma sonucu](ui/app.js#L870) · [app.js, kapanış kararı](ui/app.js#L1297)
- **Düzeltme** — İşareti yalnız kayıt başarıyla bittikten sonra sil. Hata olursa kapanışı beklet, kullanıcıya bildir ve yeniden deneme olanağı ver. Test, yazma reddedildiğinde taslağın açık kaldığını doğrulamalı.

## P1 — Sonraki sürümden önce düzeltilmesi gerekenler

### 12. Yapı penceresi · Önizlemedeki SQL ile çalıştırılan değişiklik ayrışıyor

- **Nasıl oluşur** — Sütun değişikliğinde SQL önizlemesi çıktıktan sonra türü yeniden düzenle ve önizleme yenilenmeden onayla.
- **Doğrulama** — Node’da gerçek yapı diyaloğunu sahte Backend ile çalıştırdım. Etikette `VARCHAR(120)` varken türü `VARCHAR(20)` yaptım. Yeni önizleme henüz beklerken düğme `VARCHAR(20)` değişikliğini gönderdi.
- **Neden** — Düzenleme önizlemeyi 250 ms geciktiriyor ve onay düğmesi açık kalıyor. Düğme, gösterilen SQL’e ait değerler yerine alanların son hâlini okuyor. [schema-dialog.js, önizleme gecikmesi](ui/schema-dialog.js#L66) · [schema-dialog.js, onayda alanları yeniden okuma](ui/schema-dialog.js#L136)
- **Düzeltme** — Alan değiştiği anda eski önizlemeyi geçersiz kıl. Güncel SQL görünene kadar onaya izin verme. Test, geciken ve ters sırada gelen önizleme yanıtlarında yalnız ekranda gösterilen değişikliğin çalıştırıldığını doğrulamalı.

### 13. SQLite · İndeks silme, bağlı tabloya kayıt eklemeyi bozuyor

- **Nasıl oluşur** — Bir yabancı anahtar, üst tablonun ayrı bir `UNIQUE INDEX` ile benzersiz yapılan sütununa işaret etsin. Bu indeksi yapı menüsünden sil.
- **Doğrulama** — ozden-db-core ile `DROP INDEX` başarılı oldu. Bağlı tabloya, üst tabloda mevcut bir kodla kayıt eklemek artık `foreign key mismatch` hatası veriyordu.
- **Neden** — SQLite sürücüsü, indeksin bir yabancı anahtar için gerekli olup olmadığını denetlemeden `DROP INDEX` üretiyor. SQLite silmeyi kabul edip uyuşmazlığı sonraki yazmada bildiriyor. [sqlite_schema.rs, indeks silme](core/src/sqlite_schema.rs#L604)
- **Düzeltme** — İndeks silmeyi bir işlem içinde yap ve yabancı anahtarları geçersiz bırakıyorsa geri al. Test, gerekli indeksin korunduğunu ve bağımsız bir indeksin silinebildiğini doğrulamalı.

## Doğrulama kapsamı

Şema değişiklikleri, CSV ayrıştırma ve eşleme, içe aktarma işlemleri, bağlantı listesi, sekmeler, geçmiş, tercihler ve dosya yazımı incelendi. Sürücü denemeleri, çevrimdışı Cargo ve bu kopyanın `target/` diziniyle ozden-db-core üzerinden tek tek yürütüldü. MySQL 8.4.11’de 3307 portunda ayrı `codex_` veritabanları, PostgreSQL 18.7’de 5433 portunda ayrı `codex_` şemaları, SQLite 3.50.2’de geçici dosyalar kullanıldı. Üç motorda da normal bir hatalı CSV satırının hedef tablodaki önceki eklemeleri geri alması doğrulandı. SQLite’ta sütun adı değiştirme ve kullanılmayan sütunu silme denemesinde görünüm, tetikleyici, indeks, bağlı kayıt, varsayılan değer ve AUTOINCREMENT sayacı korundu.

Arayüz bulguları gerçek JavaScript işlevleriyle Node’da doğrulandı. Dosya çakışması denemesinde uygulamanın Rust yazma yordamları geçici dosyalarda çalıştırıldı. Tauri penceresi, MariaDB ve tam test paketleri çalıştırılmadı. Güvenlik incelemesi kapsam dışıydı.
