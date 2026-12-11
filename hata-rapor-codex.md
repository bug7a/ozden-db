# Ozden DB hata raporu

2026-12-11 · Sürüm 0.4.2 · İncelenen commit `52d161c`

**Durum (12 Aralık 2026):** on bir bulgudan sekizi doğrulandı ve düzeltildi (1, 2, 3, 4, 7, 8, 10, 11). Sürücüdekilerin test sunucusunda testi var, sayfadakilerin pencere kontrolünde adımı; hepsi eski kodda kırmızı. Açık kalan üçü: 5 (CSV'nin doğası: SQL dosyası türleri korur), 6 (türsüz SQLite sütununda kopyalanan metin `'5'`) ve 9 (kit'in `JsonEditor`'ü). Ne yapıldığı: [plan.md](plan.md), "Codex'in altıncı hata raporu". Aşağıdaki satır numaraları incelenen commit'e aittir.

Altıncı turda değerlerin okunmasını, kopyalanmasını, kaydedilmesini ve dosyadan geri yüklenmesini inceledim. Üç motorda da değerlerin uyarı verilmeden değişebildiğini gösteren toplam 11 hata doğruladım.

## P0 — İlk düzeltilmesi gerekenler

### 1. MySQL · FLOAT değeri kopyalanınca ve geri yüklenince basamak kaybediyor

- **Nasıl oluşur** Bir `FLOAT` sütununa `1.23456789` yaz. Izgaradan başka bir hücreye kopyala veya tabloyu CSV ya da SQL olarak dışa aktarıp geri yükle.
- **Ne sıklıkla** Ölçüm veya hesaplama sonucu gibi altı anlamlı basamaktan uzun `FLOAT` değerleri kopyalanırken ya da aktarılırken.
- **Doğrulama** MySQL 8.4.11’de `ozden-db-core` ızgara ve sorgu sonucunda `1.23457` döndürdü. Kopyalanan metni Save ile yazınca, CSV’yi içe alınca ve SQL’i çalıştırınca aynı fark oluştu. Sunucuda `f+0` ile görünür kılınan değer kaynakta `1.2345678806304932`, üç kopyada da `1.234570026397705` oldu. Örnekteki `DOUBLE` aynı kaldı.
- **Neden** Sürücü MySQL’in metin protokolüyle verdiği kısaltılmış `FLOAT` gösterimini hücrenin değeri ve dosyanın içeriği olarak kullanıyor. [mysql.rs, hücreye çevrim](core/src/mysql.rs#L421) · [mysql.rs, dosyaya yazılan değer](core/src/mysql.rs#L709)
- **Düzeltme** `FLOAT` değerini geriye aynı sayıyı verecek hassasiyetle oku. Izgaradan alınan değer, CSV ve SQL için kaynak ve hedefi sunucuda sayısal olarak karşılaştır.

### 2. MySQL · TIMESTAMP geri yüklemede saat dilimi kadar kayıyor

- **Nasıl oluşur** Bir `TIMESTAMP` sütununu dışa aktar, dosyayı farklı saat dilimindeki oturumda geri yükle. Aynı sorun UTC’ye ayarlanmış bir SQL sekmesinden alınan CSV, yerel saat dilimini kullanan içe aktarma oturumuna verildiğinde de oluşur.
- **Ne sıklıkla** UTC ile yerel saat kullanan oturumlar veya sunucular arasında zaman damgaları taşındığında.
- **Doğrulama** MySQL 8.4.11’de `ozden-db-core` ile `+03:00` oturumundan çıkan SQL’i UTC’de çalıştırınca UNIX zamanı `1796986862.654321` yerine `1796997662.654321` oldu. Ters yönde, UTC’deki sorgudan çıkan CSV’yi `+03:00` oturumunda içe alınca `1796976062.654321` yazıldı. İki işlem de başarılı döndü.
- **Neden** MySQL `TIMESTAMP` sonucunu oturumun yerel saatiyle ve saat dilimi bilgisi olmadan veriyor. Dosya bu metni taşıyor. SQL başlığı karakter kodlamasını ayarlıyor, CSV içe aktarma da hedef oturumun saat dilimini kullanıyor. [mysql.rs, dışa aktarma satırları](core/src/mysql.rs#L709) · [export.rs, SQL başlığı](core/src/export.rs#L171) · [mysql.rs, CSV içe aktarma oturumu](core/src/mysql.rs#L1720)
- **Düzeltme** `TIMESTAMP` dışa aktarımında zaman dilimini koruyan bir gösterim kullan. SQL ve CSV testinde iki farklı saat diliminde UNIX zamanının ve mikrosaniyelerin eşit kaldığını, `DATETIME` değerinin yerel saatinin ise değişmediğini doğrula.

### 3. PostgreSQL · Escape biçimindeki bytea başka baytlarla geri yükleniyor

- **Nasıl oluşur** SQL sekmesinde `SET bytea_output = 'escape'` çalıştır. Bir `bytea` sütununu sorgula, sonucu CSV veya SQL olarak kaydet ve geri yükle.
- **Ne sıklıkla** Bağlantı ya da SQL oturumu eski istemcilerle uyumluluk için `bytea_output=escape` kullanıyorsa.
- **Doğrulama** PostgreSQL 18.7’de `ozden-db-core` sorgu sonucunda `00FF5C` baytlarını kaçışlı metin olarak döndürdü. Üretilen CSV’yi içe alınca ve SQL’i çalıştırınca iki hedefte de `encode(bb,'hex')` sonucu `5c3030305c3337375c5c` oldu. Varsayılan `hex` biçimiyle aynı baytlar korundu.
- **Neden** `bytea_bytes` yalnız on altılık çıktı biçimini çözüyor. Sorgu sonucu kaçışlı değeri metin olarak gösteriyor, dışa aktarma ise bu metnin karakterlerini ikili veri diye yazıyor. [postgres.rs, hücre ve bytea çözümü](core/src/postgres.rs#L783) · [postgres.rs, dışa aktarmada bytea](core/src/postgres.rs#L1167)
- **Düzeltme** İki PostgreSQL çıktı biçimini de çöz veya bu yollarda standart bir ikili gösterim al. Sıfır baytı, ters eğik çizgi ve ASCII dışı bayt içeren bir değerin ekranda ve iki dosya biçiminde korunduğunu doğrula.

### 4. PostgreSQL · Tarih geri yüklenirken gün ve ay yer değiştiriyor

- **Nasıl oluşur** `DateStyle='SQL, DMY'` kullanan bir SQL sekmesinden 3 Nisan 2026 tarihini CSV veya SQL olarak dışa aktar. Dosyayı `ISO, MDY` kullanan bağlantıda geri yükle.
- **Ne sıklıkla** Gün-ay ve ay-gün biçimlerini kullanan bağlantılar arasında, iki parçası da 12’yi aşmayan tarihler taşındığında.
- **Doğrulama** PostgreSQL 18.7’de `ozden-db-core` ile çıktıda `03/04/2026` oluştu. CSV bir satır ekledi, SQL hatasız çalıştı ve iki hedefte de `2026-03-04` okundu.
- **Neden** Dışa aktarma oturumun tarih biçimindeki metni olduğu gibi yazıyor. CSV içe aktarma ve SQL dosyası bunu hedef oturumun kendi biçimiyle yorumlamasına bırakıyor. [postgres.rs, sorgunun oturumunda dışa aktarma](core/src/postgres.rs#L1593) · [postgres.rs, yazılan değerler](core/src/postgres.rs#L1167) · [export.rs, SQL başlığı](core/src/export.rs#L171)
- **Düzeltme** Tarih ve zamanları dosyaya oturumdan bağımsız biçimde yaz. İki farklı `DateStyle` ile gün ve ayı yer değiştirebilen bir tarihi CSV ve SQL üzerinden geri yükleyip kaynakla karşılaştır.

### 5. SQLite · CSV geri yüklemede metin, sayı ve BLOB birbirine dönüşüyor

- **Nasıl oluşur** Türü belirtilmemiş bir sütunda metin `'5'`, sayı `5` ve BLOB `X'414243'` bulunsun. Tabloyu CSV olarak kaydet ve aynı yapıdaki boş tabloya aktar.
- **Ne sıklıkla** Aynı sütunda farklı SQLite değer türleri bulunan dosyalar CSV üzerinden taşınırken.
- **Doğrulama** Geçici SQLite 3.50.2 dosyasında `ozden-db-core` üç satırı da içe aktardı. `typeof()` ve `quote()` kontrollerinde `'5'` tam sayıya, `X'414243'` metin `'ABC'`ye dönüştü. Ayrıca `BLOB` tanımlı sütundaki metin `'ABC'` geri dönüşte BLOB oldu. Aynı örnekte SQL dosyası üç türü de korudu.
- **Neden** CSV yazıcısı SQLite’ın her hücre için verdiği türü ayırmadan baytları sütunun tanımına göre yazar. İçe aktarma da hedef sütunun tanımına göre tür seçer. [export.rs, SQLite CSV satırı](core/src/export.rs#L209) · [export.rs, CSV alanı](core/src/export.rs#L282) · [sqlite_save.rs, CSV bağlama](core/src/sqlite_save.rs#L440)
- **Düzeltme** Karışık türleri kayıpsız temsil eden bir CSV yolu sun veya değer türleri korunamayacaksa dosya yazılmadan önce bunu bildir. Aynı sütunda `'5'` ile `5` ve `'ABC'` ile `X'414243'` için geri okunan türü ve değeri kontrol et.

### 6. SQLite · Sayı görünümlü metin hücreden kopyalanınca tam sayıya dönüşüyor

- **Nasıl oluşur** Türü belirtilmemiş bir sütundaki metin `'5'` hücresini kopyala. Aynı sütunun başka bir satırına yapıştır ve Save’e bas.
- **Ne sıklıkla** Serbest tür kullanan SQLite tablolarında sayıyla yazılmış bir kod veya etiket hücreden hücreye kopyalanırken.
- **Doğrulama** Geçici SQLite dosyasında `ozden-db-core` kaynak metni ızgaraya `"5"` olarak verdi. Node’da gerçek yapıştırma denetimi aynı metni kabul etti. Save’den sonra hedef `typeof()` sonucu `integer`, kaynak sonucu `text` idi.
- **Neden** SQLite sürücüsü metin `'5'` ve tam sayı `5` için sayfaya aynı metni veriyor. Kopyalanan hücrenin saklama türü Save’e ulaşmadığı için sürücü `"5"` metninden tam sayı üretiyor. [sqlite.rs, hücreye çevrim](core/src/sqlite.rs#L319) · [table-tab.js, yapıştırma](ui/table-tab.js#L2196) · [sqlite_save.rs, Save değeri](core/src/sqlite_save.rs#L94) · [sqlite.rs, sayı seçimi](core/src/sqlite.rs#L346)
- **Düzeltme** Hücre içi kopyalamada SQLite saklama türünü değerle birlikte taşı. Bir metin kodu ve aynı rakamlara sahip tam sayı kopyalandığında iki hedefin `typeof()` değerini kontrol et.

### 7. SQLite · Hücreyi açıp kapatmak tarihin saklanan metnini değiştiriyor

- **Nasıl oluşur** `DATE` sütununda `' 2026-12-11 '` gibi başında veya sonunda boşluk olan bir metin olsun. Hücreyi düzenlemeye aç, hiçbir şey yazmadan başka hücreye geç ve Save’e bas.
- **Ne sıklıkla** Eski bir SQLite dosyasındaki boşluklu tarih metni ızgarada incelenirken.
- **Doğrulama** Node’da `TableTab.readEditor` işlevine alanın değiştirilmemiş metnini verdim. İşlev `2026-12-11` değerini değişiklik olarak döndürdü. Geçici SQLite dosyasında `ozden-db-core` bu değişikliği kaydetti ve `quote(dy)` sonucun boşlukları kaybettiğini gösterdi.
- **Neden** Satır içi düzenleyici, dolu metnin değişmediğine bakmadan tür denetimine gönderiyor. Tarih ve sayı temizliği baştaki ve sondaki boşlukları atıyor. [table-tab.js, alanı kapatma ve değeri okuma](ui/table-tab.js#L1566) · [table-tab.js, tür denetimine gönderme](ui/table-tab.js#L1602) · [cell-values.js, metni temizleme](ui/cell-values.js#L172)
- **Düzeltme** Alanın ilk metniyle son metnini temizlemeden önce karşılaştır. Tarih hücresini değiştirmeden açıp kapatınca Save listesine girmediğini ve aynı satırda başka bir alan kaydedilirken metnin baytlarının korunduğunu doğrula.

### 8. Değer penceresi · Copy, NULL ve Windows satır sonlarını değiştiriyor

- **Nasıl oluşur** Değer penceresinden Copy ile bir SQL `NULL` değeri veya `CRLF` satır sonlu bir metin kopyala. Başka bir metin hücresine yapıştırıp kaydet.
- **Ne sıklıkla** Kullanıcı uzun bir metni ya da boş bir değeri ızgara menüsü yerine değer penceresinden kopyalarken.
- **Doğrulama** Node’da gerçek Copy ve ızgaranın yapıştırma işlevini bir pano taklidiyle çalıştırdım. `NULL` boş metne, `ç😀\r\nson` ise `ç😀\nson` metnine dönüştü. `ozden-db-core` ile SQLite’a kaydedince `IS NULL` yanlış döndü ve çok satırlı metinde `0D0A` yerine yalnız `0A` kaldı.
- **Neden** Pencere `NULL` için boş metin, `CRLF` için `LF` gösteriyor. Copy bu düzenleyici metnini panoya yazıyor ve ızgaraya gerçek hücre değerini aktarmıyor. [value-dialog.js, gösterilen metin](ui/value-dialog.js#L259) · [value-dialog.js, Copy](ui/value-dialog.js#L325) · [table-tab.js, panodan yapıştırma](ui/table-tab.js#L2143)
- **Düzeltme** Düzenlenmemiş bir değerin Copy işleminde özgün metni ve uygulama içindeki kopyalama için `NULL` bilgisini koru. Boş metin, SQL `NULL`, `LF` ve `CRLF` değerlerini ayrı ayrı kopyalayıp kaydet.

### 9. JSON değer penceresi · Table görünümünde girilen ondalık sayı yuvarlanıyor

- **Nasıl oluşur** PostgreSQL’de bir `jsonb` hücresine `{"n":1}` yaz. Değer penceresindeki Table görünümünde `n` alanına `0.123456789012345678` gir ve sırasıyla Apply ve Save’e bas.
- **Ne sıklıkla** JSON içindeki yüksek hassasiyetli ölçüm veya hesaplama sonuçları Table görünümünde düzenlenirken.
- **Doğrulama** Node’da bileşenin sayı okuma işleviyle pencerenin gerçek `readTable` ve Apply akışını çalıştırdım. Pencere `0.12345678901234568` değerini kabul etti. PostgreSQL 18.7’de `ozden-db-core` ile kaydedip bu yuvarlanmış değeri okudum. Aynı sayıyı Text yolundaki gibi metin olarak Save’e verince tüm basamaklar korundu.
- **Neden** Tablo bileşeni girilen ondalığı JavaScript `Number` değerine çeviriyor. Pencere dönüştürülmüş sayıda yalnız büyüklük sınırını denetliyor ve bu aralıktaki hassasiyet kaybını görmeden sonucu JSON’a yazıyor. [components.min.js, JsonEditor](ui/comp/components.min.js#L60) · [value-dialog.js, kaydetme ve sayı sınırı](ui/value-dialog.js#L197)
- **Düzeltme** Sayıyı JavaScript’e çevirmeden önce girilen basamakları koru veya hassasiyet değişecekse Apply sırasında Text görünümüne yönlendir. Testte aynı büyüklükte tam korunan ve yuvarlanan iki sayı kullan.

### 10. MySQL · JSON’a yazılan uzun ondalık uyarısız değişiyor

- **Nasıl oluşur** Bir MySQL `JSON` sütununa değer penceresinin Text görünümünden `{"n":123456789.123456789}` yaz veya aynı belgeyi CSV’den içe aktar.
- **Ne sıklıkla** Hassas ondalık sayıları JSON sayısı olarak taşıyan belgeler kaydedilirken ya da içe alınırken.
- **Doğrulama** MySQL 8.4.11’de `ozden-db-core` Save ve CSV içe aktarma için birer satır yazdığını bildirdi. İkisinde de sunucudan `123456789.12345679` geri geldi. Sayfaya ve sürücüye verilen giriş metninde bütün basamaklar vardı.
- **Neden** JSON sözdizimi geçtikten sonra Save ve CSV metni doğrudan sunucuya bağlar. MySQL, JSON içindeki bu sayıyı kayan noktalı olarak saklıyor ve katı modda da yuvarlamayı yazma hatası saymıyor. [value-dialog.js, JSON denetimi](ui/value-dialog.js#L355) · [mysql.rs, Save parametresi](core/src/mysql.rs#L811) · [mysql_import.rs, CSV parametresi](core/src/mysql_import.rs#L108)
- **Düzeltme** Kaydetme ve içe alma öncesinde MySQL’in JSON sayısını tam koruyup koruyamayacağını denetle. Hassasiyet kaybını satır veya hücre adıyla bildir. Tam korunan büyük tam sayı ve hassasiyeti değişen ondalık için iki yazma yolunu da test et.

### 11. MySQL · SQL dosyasındaki satır sonları düz metne dönüşüyor

- **Nasıl oluşur** İçinde satır sonu bulunan bir metni SQL olarak dışa aktar. Dosyayı `NO_BACKSLASH_ESCAPES` kullanan bir hedef oturumda çalıştır.
- **Ne sıklıkla** SQL çıktısı ters eğik çizgi kaçışlarını kapatan bir MySQL oturumunda geri yüklenirse.
- **Doğrulama** MySQL 8.4.11’de `ozden-db-core` ile bir metin tablosunun SQL dosyasını ürettim. Hedef oturumdaki çalıştırma başarılı oldu. `HEX(txt)` kontrolünde kaynak `0D0A` satır sonu hedefte `5C725C6E` oldu. Bu baytlar düz `\r\n` karakterlerini temsil ediyor.
- **Neden** SQL yazıcısı metinleri ters eğik çizgiyle kaçırıyor. Dosya başlığı hedefin karakter setini ayarlıyor ama bu kaçışların nasıl okunacağını belirlemiyor. [export.rs, SQL başlığı](core/src/export.rs#L171) · [export.rs, MySQL metin kaçışları](core/src/export.rs#L344)
- **Düzeltme** SQL çıktısındaki metinleri hedefin kaçış ayarından bağımsız yaz. Satır sonu, ters eğik çizgi, tek tırnak, sekme ve emoji içeren metni iki mod altında yükleyip baytları karşılaştır.

## Doğrulama kapsamı

- MySQL 8.4.11 ve PostgreSQL 18.7 için 3307 ve 5433 portlarında yalnız bu incelemeye ait `codex_` veritabanı veya şeması kullanıldı. SQLite 3.50.2 denemeleri geçici dosyadaydı. `ozden-db-core` örneği çevrimdışı Cargo ile bu kopyanın `target/` dizininde derlendi ve motorlar ayrı ayrı çalıştırıldı.
- Izgara ve SQL sonucu ile CSV ve SQL geri yüklemelerinde ilgili motorlarda büyük ve işaretsiz tam sayılar, ondalık ve kayan noktalı değerler, saat dilimleri, MySQL sıfır tarihi, BIT, ENUM/SET, boolean, ikili veri, JSON/JSONB, PostgreSQL dizisi, `uuid`, `money`, `interval`, boş metin, `NULL`, emoji, sekme ve `CRLF` örnekleri kullanıldı. SQLite’ta aynı sütundaki farklı değer türleri ayrıca karşılaştırıldı. MySQL ve PostgreSQL’de JSON güncellenirken aynı satırın diğer örnek değerleri de geri okundu.
- Arayüz doğrulamaları gerçek JavaScript işlevleriyle Node’da yapıldı. Pano ve pencere bileşeni için taklit kullanıldı. Yerel pano, Tauri penceresi, MariaDB ve farklı işletim sistemi yerel ayarları bu denemelere dahil değildi.
- Dosya aktarımında CSV ve SQL sınandı. Bu sürümün dışa aktarma menüsünde JSON dosyası seçeneği bulunmadığından JSON değerleri bu iki biçimin içinde ve değer penceresinde sınandı. [app.js, aktarım biçimleri](ui/app.js#L358)
