# Ozden DB hata raporu

2026-12-11 · Sürüm `0.4.2` · İncelenen commit `e48aac1`

Yedi hata doğrulandı. Beşi yanlış satıra yazma, yanlış değer kaydetme ya da satır kaybıyla sonuçlanıyor. Diğer ikisi PostgreSQL çıktısının geri yüklenmesini ve SQL sonuçlarının sayısal sıralamasını bozuyor.

**Durum (11 Aralık 2026):** yedisi de doğrulandı ve düzeltildi; her birinin eski kodda kırmızı olan bir testi var. Ne yapıldığı: [plan.md](plan.md), "Codex'in ikinci hata raporu". Aşağıdaki satır numaraları incelenen commit'e aittir.

## P0 — İlk düzeltilmesi gerekenler

### 1. MySQL · Sütun türü değiştirilince ondalık değerler sessizce yuvarlanıyor

- **Nasıl oluşur** — Structure ekranında `12.345` içeren bir `DECIMAL(8,3)` sütununun türünü `DECIMAL(8,2)` yap ve Change'e bas.
- **Doğrulama** — MySQL 3307'de `table_structure` ile sütun tanımını aldım, türünü değiştirip `change_schema` çağırdım. Çağrı `Ok(())` döndü ve sonraki okumada `12.35` saklanmıştı.
- **Neden** — Sürücü katı SQL modunda doğrudan `ALTER TABLE` çalıştırıyor. MySQL bu yuvarlamayı hata saymadığı için sonuç başarılı geliyor ve arayüz değişikliğin tamamlandığını bildiriyor. [mysql.rs, yapı değişikliği](core/src/mysql.rs#L1332) · [schema-dialog.js, Change sonucu](ui/schema-dialog.js#L136)
- **Düzeltme** — Türü değiştirmeden önce mevcut değerlerin yeni ölçekte kayıpsız saklanacağını doğrula. Test, `12.345` için işlemin durduğunu ve hem eski türün hem değerin korunduğunu kontrol etmeli.

### 2. SQLite · Kaydet, silinmiş satırın yerine başka bir satırı değiştiriyor

- **Nasıl oluşur** — Türü belirtilmemiş birincil anahtarda sayı `5` ve metin `'5'` olan iki satır bulunsun. İkisinin de notu aynı olsun. Metin anahtarlı satır ızgarada açıkken başka bir bağlantı o satırı silsin. Izgaradan silinen satırın notunu düzenle ve kaydet.
- **Doğrulama** — Geçici SQLite dosyasında ızgaraya gelen anahtarı `table_page` ile aldım. İkinci bağlantı metin anahtarlı satırı sildikten sonra `save_changes` bir satır kaydettiğini döndürdü. Sayı anahtarlı satırın notu değişmişti.
- **Neden** — Okuma, iki anahtarı da aynı `"5"` metnine indiriyor. Kaydet bu metinden hem sayıyı hem metni üretip ikisini de anahtar olarak arıyor. Kalan satırın eski notu da eşleştiğinde tek satır denetimi geçiyor. [sqlite.rs, hücre dönüşümü](core/src/sqlite.rs#L321) · [sqlite.rs, anahtar adayları](core/src/sqlite.rs#L409) · [sqlite_save.rs, anahtarla satır bulma](core/src/sqlite_save.rs#L51)
- **Düzeltme** — SQLite anahtarının saklama türünü ızgara ile sürücü arasında taşı ve yalnız o türde eşleşme ara. Test, hedef satır silinince kaydın hata verdiğini ve diğer satırın notunun aynı kaldığını kontrol etmeli.

### 3. CSV · Tek sütunlu dosyada NULL satırları aktarımda kayboluyor

- **Nasıl oluşur** — Tek sütunlu `NULL`, `x`, `NULL` ve boş metin içeren bir sonucu CSV olarak dışa aktar. Dosyayı boş bir tabloya içe aktar.
- **Doğrulama** — SQLite'ta sorgu sonucunu, MySQL 3307 ve PostgreSQL 5433'te tek sütunlu tabloyu `ozden-db-core` ile dışa aktarıp geri okudum. Üçü de dört satır dışa aktardı, iki satır içe aktardığını bildirdi. Yalnız `x` ve boş metin kaldı.
- **Neden** — Yazıcı, tek başına duran NULL'u boş bir CSV satırı olarak yazıyor. Üç motorun ortak okuyucusu tek değeri NULL olan her satırı atlıyor. [export.rs, NULL yazımı](core/src/export.rs#L274) · [import.rs, satır atlama](core/src/import.rs#L123)
- **Düzeltme** — Önizleme ve içe aktarmada tek sütunlu kaydın boş alanını NULL olarak koru. Test, baştaki ve aradaki NULL satırlarıyla tırnaklı boş metnin sırasını ve satır sayısını doğrulamalı.

### 4. MySQL · Kaydet, başka bir bağlantının eklediği sondaki boşluğu görmüyor

- **Nasıl oluşur** — Izgarada bir VARCHAR hücresi `A` iken başka bir bağlantı değeri `A ` yapsın. Izgarayı yenilemeden aynı hücreye `B` yaz ve kaydet.
- **Doğrulama** — MySQL 3307'de iki bağlantı kullandım. İkinci bağlantının yazdığı sondaki boşluğu ızgara verisinde gördüm. İlk bağlantı eski `A` değeriyle `save_changes` çağırınca `Ok(1)` döndü ve `B` saklandı.
- **Neden** — Eski değer denetimi boşluk doldurma kuralı olan `utf8mb4_bin` karşılaştırmasını kullanıyor. Bu karşılaştırma `A` ile `A ` değerini eşit sayıyor. [mysql.rs, eski metin karşılaştırması](core/src/mysql.rs#L767) · [mysql.rs, güncelleme koşulu](core/src/mysql.rs#L808)
- **Düzeltme** — Metinleri ortak kodlamaya dönüştürüp bayt bayt karşılaştır. Test, yalnız sondaki boşluk değiştiğinde çakışma bildirildiğini ve ikinci bağlantının değerinin korunduğunu kontrol etmeli.

### 5. Izgara · Dışarıdan kopyalanan “NULL” metni SQL NULL oluyor

- **Nasıl oluşur** — Izgarada bir NULL hücresini kopyala. Başka bir uygulamadan dört harfli `NULL` metnini kopyala. Ozden DB'de NULL alabilen bir metin hücresine klavyeyle yapıştır ve kaydet.
- **Doğrulama** — Node'da gerçek kopyalama, yapıştırma ve kaydetme isteği hazırlama işlevlerini çalıştırdım. Pano metni iki kopyalamada da `NULL` idi. Önceki kopya bellekteyken `makeEdits` değeri JSON `null` olarak, bellek temizken `"NULL"` olarak hazırladı.
- **Neden** — Klavyeyle yapıştırma, pano metninin önceki Ozden DB kopyasına eşit olmasını aynı kopyalama işleminin sürdüğüne kanıt sayıyor. Önceki hücrenin türünü bu yanlış eşleşmeden alıyor. [table-tab.js, kopyalama](ui/table-tab.js#L2086) · [table-tab.js, pano eşleşmesi](ui/table-tab.js#L2123) · [table-tab.js, kayıt isteği](ui/table-tab.js#L1754)
- **Düzeltme** — Hücre türünü yalnız panoda Ozden DB'ye ait tür bilgisi varsa geri yükle. Düz metni hedef sütunun kurallarıyla işle. Test, dışarıdan kopyalanan `NULL` metniyle ızgaradan kopyalanan SQL NULL'u ayırt etmeli.

## P1 — Sonraki sürümden önce düzeltilmesi gerekenler

### 6. PostgreSQL · Bölümlenmiş tablonun SQL çıktısı geri yüklenemiyor

- **Nasıl oluşur** — İçinde veri olan bölümlenmiş bir tabloyu aç. SQL with CREATE TABLE biçiminde dışa aktar ve dosyayı tablonun bulunmadığı bir şemada, çıktının beklediği adlarla çalıştır.
- **Doğrulama** — PostgreSQL 5433'te bir aralık bölümü ve bir satırı olan tabloyu `export_table` ile dışa aktardım. Yalnız deneme tablosunu silip çıktıyı aynı şemada çalıştırdım. Tablo oluştu, satır `23514` ve “no partition of relation … found for row” hatasıyla reddedildi.
- **Neden** — Çıktı üst tablo için `PARTITION BY` yazıyor ve alt bölümlerdeki satırları alıyor. Satırlar eklenmeden önce alt bölümleri oluşturan `PARTITION OF` ifadeleri üretilmiyor. [pg_schema.rs, bölüm anahtarı](core/src/pg_schema.rs#L536) · [postgres.rs, yapı ve satırların dışa aktarımı](core/src/postgres.rs#L1443)
- **Düzeltme** — Satırlardan önce alt bölümleri sınırlarıyla birlikte oluştur. Test, dosyayı boş hedefe uygulayıp bölüm yapısını ve satırların geri geldiğini doğrulamalı.

### 7. SQL sekmesi · Büyük tamsayılar yanlış sıralanıyor

- **Nasıl oluşur** — SQL sekmesinde `9007199254740993` ve `9007199254740992` değerlerini bu sırayla döndüren bir BIGINT sorgusu çalıştır. Sonuç sütununa artan sıralama uygula.
- **Doğrulama** — Node'da `QueryTab.makeColumn` ile sütunu oluşturdum ve uygulamanın yüklediği DataTable karşılaştırıcısını iki sonuç metni üzerinde çalıştırdım. Artan sıralamada `9007199254740993` ilk sırada kaldı.
- **Neden** — SQL sekmesi sütunu sayısal olarak işaretliyor. DataTable karşılaştırmadan önce `parseFloat` ile iki farklı metni aynı JavaScript sayısına yuvarlıyor. [query-tab.js, sonuç sütunu](ui/query-tab.js#L692) · [components.min.js, sıralama karşılaştırıcısı](ui/comp/components.min.js#L42)
- **Düzeltme** — SQL sonuçlarındaki sayısal metinleri hassasiyet kaybı olmadan karşılaştır. Test, JavaScript'in kesin tamsayı sınırını aşan komşu değerlerin hem artan hem azalan sırada doğru yerleştiğini kontrol etmeli.

## Doğrulama kapsamı

Üç motorun gezinme, kayıt, SQL oturumu, yapı ve aktarım yolları incelendi. Tauri komutları, ayarlar, dosyalar, SSH güven denetimi ve arayüzdeki ızgara, sekme, kapanış ve geç yanıt akışları kaynak üzerinden izlendi. Bulgular `ozden-db-core` ve Node ile doğrulandı. Cargo çevrimdışı ve bu kopyanın `target/` diziniyle çalıştı. Sunucu denemeleri ayrı `codex_` veritabanı ve şemalarında, SQLite denemeleri geçici dosyalarda yapıldı.

MariaDB, SSH, sistem parola deposu ve yerel pencere çalışma zamanında denenmedi. Tam test paketleri çalıştırılmadı.
