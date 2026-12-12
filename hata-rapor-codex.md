# Ozden DB hata raporu

**2026-12-12 · v0.4.2 · İncelenen commit `bac6da6`**

**Durum (12 Aralık 2026):** sekiz bulgunun sekizi de doğrulandı ve düzeltildi. Sürücüdekilerin test sunucusunda testi var, sayfadakilerin pencere kontrolünde adımı; hepsi eski kodda kırmızı. Aynı kayıpların başka yolları da kapandı (Save'de `SET` ve çift anahtarlı JSON, PostgreSQL `jsonb`, sonradan AUTO_INCREMENT yapılan sütun, büyük PostgreSQL tablosunda sıralamasız sayfalar). Ne yapıldığı: [plan.md](plan.md), "Codex'in sekizinci hata raporu". Aşağıdaki satır numaraları incelenen commit'e aittir.

Yapı değişikliği, CSV içe aktarma ve tablo sayfalarında dört P0 ve dört P1 hata doğrulandı. En ciddi bulgu, SQLite'ta bir tablo silinirken uygulamanın korumasının bağlı tablodaki kayıt kaybını engelleyememesi.

## P0 — İlk düzeltilmesi gerekenler

### 1. SQLite · Tablo silme bağlı satış kayıtlarını da siliyor

- **Nasıl oluşur** Aynı SQLite dosyasında `Ürün` ve `ürün` tabloları olsun. `sales.product_id`, `Ürün.id` sütununa `ON DELETE CASCADE` ile bağlıyken ağaçtan `Ürün` tablosunu sil.
- **Ne sıklıkla** Yalnız SQLite'ın ayrı saydığı, ASCII dışı büyük ve küçük harfle ayrılan tablo adları aynı dosyadayken ve silinen tabloya kayıtlar bağlıyken olur.
- **Doğrulama** SQLite 3.50.2'de iki tabloya da birer ürün, `sales` tablosuna da `Ürün` tablosuna bağlı bir satış ekledim. `table_structure` bağlantıyı yanlışlıkla `ürün` olarak gösterdi. Önizleme `DROP TABLE "main"."Ürün"` gösterdi. İşlem başarılı döndü ve satış sayısı 1'den 0'a indi.
- **Neden** Tablo adları haritaya Unicode küçük harfle yazıldığı için iki ayrı ad aynı anahtara dönüşüyor. Bağlı tablo denetimi bu yanlış eşleşmeyi alınca silmeyi engellemiyor. [sqlite_schema.rs, tablo adları](core/src/sqlite_schema.rs#L328), [gelen anahtarlar](core/src/sqlite_schema.rs#L368), [silme denetimi](core/src/sqlite_schema.rs#L529)
- **Düzeltme** Tablo adlarını SQLite'ın ASCII harf eşleştirmesiyle karşılaştır. Test, yabancı anahtarın `Ürün` olarak gösterildiğini, silmenin reddedildiğini ve satış satırının korunduğunu kontrol etmeli.

### 2. MySQL · Save, yeni satıra girilen 0 kimliğini değiştiriyor

- **Nasıl oluşur** `AUTO_INCREMENT` kimlikli bir tabloda **Add row** ile yeni satır aç, kimliğe açıkça `0` gir ve **Save**'e bas.
- **Ne sıklıkla** Eski bir kaydı elle taşırken veya numaralandırmayı 0'dan başlatan bir kaynağın kimliğini korumak isterken görülür.
- **Doğrulama** MySQL 8.4.11'de son kimlik 17 iken `save_changes` ile açıkça `id=0` gönderdim. Bir satır kaydedildi yanıtı geldi, ızgaranın yeniden okuduğu kimlik 18 oldu. Izgaranın 0 girişini kabul ettiğini Node'da da doğruladım.
- **Neden** Save'in oturumu katı modu açıyor. Aynı sürücünün CSV içe aktarmada kullandığı `NO_AUTO_VALUE_ON_ZERO` Save'de etkinleştirilmiyor. [mysql.rs, Save](core/src/mysql.rs#L1670), [CSV oturum ayarı](core/src/mysql.rs#L1850)
- **Düzeltme** Save ve Show SQL'de açıkça verilen 0'ı koru. Test, 0'ın 0 kaldığını ve kimlik boş bırakıldığında sıradaki sayının verildiğini kontrol etmeli.

### 3. MySQL · CSV'deki sayısal durum kodu başka bir değer olarak yazılıyor

- **Nasıl oluşur** Durum sütunu `ENUM('new','done')` olan tabloya, bu sütunda `2` bulunan bir CSV içe aktar.
- **Ne sıklıkla** Kaynak sistem durumları sayı kodlarıyla, hedef tablo metin etiketleriyle tuttuğunda görülür.
- **Doğrulama** MySQL 8.4.11'de `id,status` başlıklı ve `1,2` satırlı dosyayı `import_csv` ile aktardım. İşlem bir satır bildirdi ve `table_page` durum hücresini `done` olarak okudu.
- **Neden** Sürücü izin verilen ENUM etiketlerini okuyor. İçe aktarma değerin bu etiketlerden biri olduğunu denetlemeden metni sunucuya veriyor. MySQL, katı modda da `2` metnini ikinci etiket olarak yorumluyor. [mysql.rs, ENUM etiketleri](core/src/mysql.rs#L1384), [mysql_import.rs, değer denetimi](core/src/mysql_import.rs#L116)
- **Düzeltme** CSV değerini ENUM etiketleriyle eşleştir ve bilinmeyen etikette dosya satırını bildir. Test, `2` etiketi varsa aynen yazıldığını, yalnız `new` ve `done` varsa işlemin geri alındığını doğrulamalı.

### 4. MySQL · TEXT sütunu JSON'a çevrilince aynı adlı alanlardan biri kayboluyor

- **Nasıl oluşur** Bir `TEXT` sütununda `{"status":"pending","status":"shipped"}` bulunan tabloyu aç. Structure'dan sütunu `JSON` türüne çevir.
- **Ne sıklıkla** Birleştirilmiş JSON kayıtlarında aynı nesne alanı iki kez geçiyorsa tür dönüşümünde yaşanır.
- **Doğrulama** MySQL 8.4.11'de örneği `change_schema` ile dönüştürdüm. Başarı yanıtından sonra `table_page` yalnız `{"status": "shipped"}` döndürdü. İlk değer artık sütunda yoktu.
- **Neden** Metinden MySQL JSON türüne geçişin ön denetimi, yuvarlanabilecek sayıları arıyor. MySQL aynı adlı alanlardan yalnız sonuncusunu sakladığı halde denetim bu kaybı görmüyor. [mysql_type.rs, JSON denetimi](core/src/mysql_type.rs#L176), [sayı taraması](core/src/mysql_type.rs#L224), [mysql.rs, ALTER'ın çalışması](core/src/mysql.rs#L1622)
- **Düzeltme** Dönüşümden önce aynı nesnede tekrarlanan alanları denetle ve satırı belirterek işlemi durdur. Test, kısa örnek ile iç içe nesnedeki tekrarın reddedildiğini ve özgün metnin kaldığını doğrulamalı.

## P1 — Sonraki sürümden önce düzeltilmesi gerekenler

### 5. MySQL ve PostgreSQL · Anahtarsız tabloda bazı satırlar iki kez görünürken bazıları atlanıyor

- **Nasıl oluşur** Birincil anahtarı olmayan birkaç bin satırlık bir içe aktarma tablosunu aç. Çok tekrarlanan bir sütuna göre sırala ve 500'er satırlık sayfaları gez.
- **Ne sıklıkla** Anahtarsız hazırlık tablolarında, örneğin tek bir partinin kayıtları aynı durum değerini taşıdığında görülür.
- **Doğrulama** `table_page` ile değişmeyen tabloları baştan sona okudum. MySQL 8.4.11'de sayaç 12.501 gösterirken 11.501 farklı kimlik geldi ve 1.000 kayıt ikinci kez göründü. PostgreSQL 18.7'de sayaç 2.501 gösterirken 2.500 farklı kimlik geldi. Aynı denemede birincil anahtarlı tabloda her kimlik bir kez geldi.
- **Neden** Sayfa sorgusu, eşit sıralama değerlerini birincil anahtarla ayırıyor. Anahtarsız tabloda ek sıra ölçütü kalmadığı için ayrı `LIMIT/OFFSET` sorgularında eşit kayıtların sırası değişebiliyor. [grid.rs, sayfa sırası](core/src/grid.rs#L174), [mysql.rs, sayfa sorgusu](core/src/mysql.rs#L608), [postgres.rs, sayfa sorgusu](core/src/postgres.rs#L870)
- **Düzeltme** Önce varsa benzersiz ve NULL kabul etmeyen bir anahtarla eşitlikleri çöz. Diğer tablolara motorun desteklediği kararlı bir okuma sırası ver. Test, yazma yapılmadan gezilen sayfalarda her kaydın tam bir kez göründüğünü ve toplamın doğru kaldığını kontrol etmeli.

### 6. PostgreSQL · Sütun daraltma başarılı görünüyor ama tablonun varsayılanıyla yeni satır eklenemiyor

- **Nasıl oluşur** Varsayılanı `ABCDEFGHIJ` olan `varchar(10)` sütununda, mevcut bütün metinler 5 karaktere sığıyorken türü `varchar(5)` yap. Sonra o sütunu boş bırakarak yeni satır ekle.
- **Ne sıklıkla** Bir metin sütununun uzunluğu azaltılırken mevcut satırlar sığıyor ama varsayılan metin uzun kalıyorsa görülür.
- **Doğrulama** PostgreSQL 18.7'de mevcut değer `okay` iken `change_schema` başarılı döndü. Structure, `varchar(5)` sütununda eski varsayılanı göstermeye devam etti. Sütunu atlayan sonraki `INSERT`, `22001` hatası verdi.
- **Neden** Tür denetimi mevcut satırları tarıyor. Varsayılan için yalnız sayısal ve zamansal yuvarlama denetimi çağrılıyor. Değiştirilmemiş uzun metin varsayılanı yeni tanımda kalıyor. [pg_schema.rs, tür ve varsayılan denetimi](core/src/pg_schema.rs#L1013), [varsayılanın yazılması](core/src/pg_schema.rs#L1047)
- **Düzeltme** Tür değişirken varsayılanın da yeni sütuna sığdığını doğrula. Test, uzun varsayılanla yapı değişikliğinin durduğunu ve aynı işlemde kısa bir varsayılan verildiğinde sonraki satırın yazılabildiğini kontrol etmeli.

### 7. CSV · Geçerli bir dosya ayraç seçimine ulaşmadan reddediliyor

- **Nasıl oluşur** Başında boş satır bulunan, noktalı virgülle ayrılmış ve `"id";"c1"` gibi tırnaklı başlıkları olan bir CSV'yi **Import** ile seç. İlk tırnaklı alanı 8 KiB'ı aşan başlıksız bir dosyada da aynı sorun oluşabiliyor.
- **Ne sıklıkla** Ayraç ilk fiziksel satırda ya da okunan ilk tamponda yer almadığında görülür.
- **Doğrulama** `csv_preview` ilk örnekte 2. satırda, 9.000 karakterlik tırnaklı örnekte 1. satırda hata verdi. Aynı dosyaları açıkça `;` ile önizleyince sütunlar doğru okundu. Node'da gerçek `ImportDialog.start` kodunu ilk önizlemenin hata yanıtıyla çalıştırdım. Ayraç seçiminin bulunduğu pencere açılmadı.
- **Neden** Otomatik algılama yalnız ilk tamponun ilk fiziksel satırını inceliyor ve ayraç bulamazsa virgül seçiyor. İlk önizleme hata verince arayüz, kullanıcının ayracı seçebileceği pencereyi açmadan çıkıyor. [import.rs, ayraç algılama](core/src/import.rs#L245), [import-dialog.js, pencerenin açılması](ui/import-dialog.js#L37)
- **Düzeltme** İlk dolu mantıksal kaydı tırnakları hesaba katarak oku ve otomatik önizleme başarısızsa ayraç seçimini aç. Test, baştaki boş satır, BOM ve 8 KiB'ı aşan ilk tırnaklı alanla geçerli dosyanın aktarılabildiğini doğrulamalı.

### 8. Yapı penceresi · Tablo yeniden adlandırılınca açık bağlı sekme eski adı kullanıyor

- **Nasıl oluşur** `orders` sekmesi açıkken ağaçtan, siparişlerin yabancı anahtarla işaret ettiği `customers` tablosunu `clients` yap. Sipariş satırının menüsünden bağlı müşteriyi aç.
- **Ne sıklıkla** Bir tablo yeniden adlandırılırken ona bağlı bir tablonun sekmesi zaten açıksa görülür.
- **Doğrulama** Üç motorda `change_schema` sonrasında taze `table_page` çağrısı, hedefi yeni adla döndürdü ve eski adla okuma başarısız oldu. Node'da gerçek `onSchemaChanged`, `findRowLinks` ve `openLink` kodunu çalıştırdım. Ağaç ve yeniden adlandırılan sekme yenilendi, açık sipariş sekmesinin bağlantısı hâlâ `customers` tablosunu istedi.
- **Neden** Yapı değişikliği yalnız adı değiştirilen tablonun sekmelerini yeniliyor. Sipariş menüsü, sekmenin belleğinde kalan yabancı anahtar hedefini kullanıyor. [app.js, yapı değişikliğinden sonra yenileme](ui/app.js#L817), [table-tab.js, bağlantının hedefi](ui/table-tab.js#L2009)
- **Düzeltme** Yeniden adlandırmada etkilenen yabancı anahtar bilgilerini açık Rows ve Structure sekmelerinde yenile. Test, açık bir bağlı sekmenin kaydedilmemiş hücrelerini korurken menünün yeni tabloyu açtığını doğrulamalı.

## Doğrulama kapsamı

- Geçici `ozden-db-core` örneğiyle MySQL 8.4.11 (3307), PostgreSQL 18.7 (5433) ve SQLite 3.50.2 çalıştırıldı. Tablo oluşturma, sütun ve indeks ekleme/silme, sütun adı ve desteklenen tür/varsayılan değişiklikleri, tablo adı ve ağaç kontrolleri denendi. Yabancı anahtar ekleme/silme MySQL ve PostgreSQL'de SQL ile, SQLite'ta tablo tanımıyla denendi.
- 25 sütunlu, 219,6 MB'lık CSV'de BOM, CRLF, boş satırlar, 2.048 karakterlik hücreler ve satır sonu olmayan son kayıt kullanıldı. Üç motor da 100.003 satır yazdı. Ayrı denemede 30.001'inci veri satırındaki birincil anahtar çakışmasından sonra yalnız önceden eklenen satır kaldı. Başarılı aktarımlar yerel hata ayıklama derlemesinde yaklaşık 11–20 saniye sürdü. İkinci denemede örnek işleminin tepe bellek kullanımı MySQL için 42, PostgreSQL için 12, SQLite için 16 MiB oldu.
- `WHERE`, sıralama, toplam, son sayfa ve farklı sayfalarda değiştirip kaydetme, satır ekleme/silme ile SQLite'ın anahtarsız `rowid` yolu denendi. Kaydedilmemiş değişiklik varken sayfa, sıra ve filtre değişikliklerinin iptali Node'da çalıştırıldı. SQLite'ta NULL birincil anahtarlı satırın Save işlemi açık hatayla ve veri değişmeden durdu.
- MariaDB'nin `CHECK` ve JSON dalları ile PostgreSQL 14'ü etkileyen yapı yolları koddan incelendi. Bu sürümler ve uygulama penceresi çalıştırılmadı. Bu nedenle pencerenin gerçek tepkisi ve ilerleme göstergesinin görünümü ölçülmedi. Sürücülerin sayfa sorgularında `LIMIT/OFFSET` kullanımı ve toplamı yeniden sayma koşulları koddan izlendi. CSV'nin bitişinde raporlanan satır sayısının durum çubuğuna aynen geldiği Node'da doğrulandı.
