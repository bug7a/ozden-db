# Ozden DB hata raporu

2026-12-11 · Sürüm 0.4.2 · İncelenen commit `19cfcd9`

**Durum (12 Aralık 2026):** sekizi de doğrulandı ve düzeltildi. Sürücüdeki dördünün test sunucusunda ya da geçici bir SQLite dosyasında testi var (dördü de eski kodda kırmızı), SSH'ninki tünelin birim testinde (kesilip onarılan bir kablo), bağlantılarınki pencere kontrolünde (beş adım; dördü eski kodda kırmızı, beşincisi orada koşamadı). Ne yapıldığı: [plan.md](plan.md), "Codex'in beşinci hata raporu". Aşağıdaki satır numaraları incelenen commit'e aittir.

Beşinci turda sekiz hata doğrulandı. Bağlantı değişiklikleri eski hedefi etkin bırakabiliyor, son seçimi geçersiz kılabiliyor veya SQL taslağını silebiliyor. CSV ve yapı işlemlerinde de sessiz yuvarlama ve geçerli işlemlerin reddedilmesi görüldü.

## P0 — İlk düzeltilmesi gerekenler

### 1. Kayıtlı bağlantılar · Düzenleme ya da silme sonrası eski hedef etkin kalabiliyor

- **Nasıl oluşur** Açılması zaman alan bir bağlantıyı seç. Bağlanırken Edit ile hedefi değiştirip kaydet. Eski açılış kayıt listesi yenilenirken biterse seçili bağlantının yeni adresi görünür, sorgular eski hedefe gider. Aynı sırada kayıt silinirse gecikmiş açılış silinen bağlantıyı etkinleştirebilir.
- **Ne sıklıkla** Ara sıra, yavaş açılan bir bağlantının ayarları açılış sürerken değiştirilirse.
- **Doğrulama** Node’da gerçek açma, kaydetme ve silme işlevlerini çalıştırıp arka uç yanıtlarının sırasını denetledim. Listede `second.sqlite` görünürken sorguların kullanacağı bağlantı tanıtıcısı `first.sqlite` dosyasına bağlı kaldı. Silme denemesinde de listeden çıkarılan kaydın tanıtıcısı sonradan etkin oldu.
- **Neden** Rust açılışın başında kayıtlı ayarları alıyor. Sayfa geç yanıtı yalnız başka bir açılış isteği başladıysa eliyor. Düzenleme ve silme, henüz tamamlanmamış açılışı geçersiz kılmıyor. Seçim de aynı kayıt kimliğini görünce yeniden açmayı atlıyor. [connections.rs, ayarları okuma](src-tauri/src/connections.rs#L168) · [app.js, seçim ve açılış](ui/app.js#L1128) · [app.js, kaydetme sonrası](ui/app.js#L1295) · [app.js, silme sonrası](ui/app.js#L1325)
- **Düzeltme** Açma isteğini kayıt kimliği ve ayar sürümüyle izle. Düzenlenen veya silinen kaydın eski yanıtıyla gelen bağlantıyı kapat. Gecikmeli açılış testinde yalnız güncel hedefin etkinleştiğini ve silinen kaydın geri gelmediğini doğrula.

### 2. Sekmeler · Bağlantı değiştirince SQL taslağı kaybolabiliyor

- **Nasıl oluşur** SQL taslağı olan A bağlantısını aç ve sekmeleri yüklenmeden B’ye geç. A’ya döndüğünde taslak yoktur. A’da yeni metin yazıp sekme dosyası yazılamazken B’ye geçmek de son düzenlemeyi kaybettirir.
- **Ne sıklıkla** Ara sıra, sekmeler geç yüklenirken bağlantı hızla değiştirilirse veya disk doluyken sekme kaydı başarısız olursa.
- **Doğrulama** Node’da A’nın sekme yanıtını geciktirdim. B’ye geçiş A’nın kayıtlı `SELECT 77` taslağının yerine boş liste yazdı. Ayrı denemede arka uç yazma hatası döndürdü. A’nın düzenleyicisindeki `SELECT 22` kapandı, kayıtta yalnız önceki `SELECT 11` kaldı ve durum çubuğu B’yi bağlı gösterdi.
- **Neden** `closeConnection` sekme yüklemesinin bitmesini beklemeden mevcut listeyi yazıyor ve düzenleyicileri kaldırıyor. Yazma hatasının sonucunu kullanmıyor. Boş liste, Rust tarafında kayıtlı sekmeleri siliyor. [app.js, sekmeleri yükleme](ui/app.js#L896) · [app.js, yazma sonucu](ui/app.js#L872) · [app.js, bağlantıyı kapatma](ui/app.js#L1243) · [tabs.rs, boş listeyi kaydetme](src-tauri/src/tabs.rs#L125)
- **Düzeltme** Yüklenmemiş sekmelerin üstüne yazmayı engelle. Yazılamayan bir taslak varsa düzenleyiciyi açık tutup yeniden deneme veya vazgeçme olanağı ver. Geciken okuma ve başarısız yazma için iki ayrı geçiş testi ekle.

### 3. MySQL · Ayraçsız tarih ve saatler sessizce yuvarlanıyor

- **Nasıl oluşur** Saniye kesri tutmayan bir `DATETIME` sütununa CSV’den `20261211123456.600` aktar veya aynı değeri sütunun varsayılanı yap. Her iki işlem de başarılı görünür ve değer `2026-12-11 12:34:57` olur.
- **Ne sıklıkla** Tarih ve saatleri ayraçsız biçimde üreten bir kaynaktan CSV alındığında veya aynı biçimde bir varsayılan girildiğinde.
- **Doğrulama** MySQL 8.4.11’de `ozden-db-core` üzerinden CSV içe aktarma bir satır yazdığını bildirdi. Yapı değişikliği de uygulandı. İki değeri okuyunca saniyenin 57 olduğunu gördüm. Ayraçlı `2026-12-11 12:34:56.600` aynı sütunda doğru biçimde reddedildi.
- **Neden** Ortak kesir denetimi noktadan önce `:ss` arıyor. MySQL’in kabul ettiği ayraçsız tarih ve saatlerde bu eşleşme yok, dolayısıyla değer sunucuya denetlenmeden gidiyor. [grid.rs, saniye kesri](core/src/grid.rs#L444) · [grid.rs, varsayılan değer](core/src/grid.rs#L460) · [mysql_import.rs, CSV denetimi](core/src/mysql_import.rs#L117)
- **Düzeltme** MySQL’in kabul ettiği ayraçsız biçimlerde de saniye kesrini denetle. CSV ve yapı testlerinde `.600` reddedilirken `.000` ile aynı saniyenin korunduğunu doğrula.

### 4. PostgreSQL · CSV’deki tutar en yakın binliğe sessizce yuvarlanıyor

- **Nasıl oluşur** `numeric(2,-3)` türündeki bir tutar sütununa CSV’den `12500` aktar. Uygulama bir satırın eklendiğini bildirir, tabloda `13000` görünür.
- **Ne sıklıkla** Negatif ölçekle yüzlüğe veya binliğe yuvarlayan sütunlara daha ayrıntılı tutarlar aktarıldığında.
- **Doğrulama** PostgreSQL 18.7’de `ozden-db-core` ile `12500` aktarıldı ve geri okunan değer `13000` oldu. Aynı sütuna aktarılan `12000` değişmeden kaldı.
- **Neden** Tür parametreleri işaretsiz sayı olarak ayrıştırıldığından `-3` atılıyor. Kalan `2` tek başına görülünce ölçek sıfır sayılıyor ve bütün tam sayılar denetimden geçiyor. [grid.rs, tür parametreleri ve ölçek](core/src/grid.rs#L364) · [pg_save.rs, içe aktarma denetimi](core/src/pg_save.rs#L530)
- **Düzeltme** PostgreSQL’in ölçeğini işaretli olarak oku. Negatif ölçek için tam kısmın son basamaklarını denetle. Aynı sütunda `12500` reddedilirken `12000` kabul edilmeli.

## P1 — Sonraki sürümden önce düzeltilmesi gerekenler

### 5. Bağlantı seçimi · Önceki düzenleme son seçilen bağlantıyı kapatıyor

- **Nasıl oluşur** Açık A bağlantısının ayarlarını kaydet. A kapanırken B’yi seç. B açıldıktan sonra A’nın kapatma işlemi biterse uygulama B’yi kapatır ve A’yı yeniden açar.
- **Ne sıklıkla** Ara sıra, düzenlenen bağlantının kapanması sürerken kullanıcı başka bir bağlantıya geçtiğinde.
- **Doğrulama** Node’da A’nın kapatma yanıtını bekletip gerçek seçim ve düzenleme işlevlerini çalıştırdım. B etkin olduktan sonra A’nın bekleyen yanıtını verdim. Açılış sırası B, A oldu ve etkin bağlantı A’ya döndü.
- **Neden** Düzenleme sonrası akış, kapatma beklemesi bitince A’yı seçiyor. Bekleme sırasında kullanıcının daha yeni bir seçim yapıp yapmadığını denetlemiyor. [app.js, düzenleme sonrası yeniden açma](ui/app.js#L1295) · [app.js, kayıt listesinden seçim](ui/app.js#L980)
- **Düzeltme** Düzenleme sonrası otomatik açılışı, o sırada geçerli olan kullanıcı seçimine bağla. A’nın kapanışı geç tamamlandığında yeni seçilen B’nin açık kaldığını doğrula.

### 6. MySQL ve PostgreSQL · Ağ geri gelse de açık SSH bağlantısı çalışmıyor

- **Nasıl oluşur** SSH üzerinden bağlan ve bir SQL sekmesi aç. VPN veya ağ kesilip geri geldikten sonra aynı sekmede sorgu çalıştır. Yeniden denemeler hata vermeye devam eder ve bağlantıyı yeniden açmak gerekir.
- **Ne sıklıkla** SSH oturumunu düşüren bir ağ kesintisinden sonra.
- **Doğrulama** Projenin SSH test sunucusuna giden TCP akışını kestim ve geri açtım. İki motorda da yeni bağlantı sorguyu çalıştırdı. Eski bağlantıda hem SQL sekmesi hem havuz üzerinden çalışan sorgu hata verdi. Sekmedeki sorguyu iki kez denedim.
- **Neden** Tünel dinleyicisi ilk SSH oturumunu elinde tutuyor ve yerel porta gelen her bağlantıyı o oturuma göndermeye devam ediyor. İki sürücünün yeniden bağlanma yolu da aynı yerel portu kullanıyor. [tunnel.rs, yönlendirme](core/src/tunnel.rs#L380) · [mysql.rs, yerel port](core/src/mysql.rs#L131) · [mysql_sessions.rs, oturumu yeniden açma](core/src/mysql_sessions.rs#L138) · [postgres.rs, oturumu yeniden açma](core/src/postgres.rs#L316)
- **Düzeltme** Kopan SSH oturumunu algıla ve bir sonraki açma girişiminde tüneli yeniden kur. Kaybolan SQL oturumu ve açık işlem kullanıcıya bildirilmeli. Kesinti testinde kesilen yazma yeniden yürütülmeden yeni bir okuma çalışabilmeli.

### 7. SQLite · NOCASE indeks kalınca yabancı anahtar bozuluyor

- **Nasıl oluşur** Yabancı anahtarın başvurduğu `TEXT` sütununa iki benzersiz indeks ekle. Birinde sütunun kendi karşılaştırması (`BINARY`), diğerinde `COLLATE NOCASE` olsun. Structure’dan ilk indeksi sil. Bağlı tablo geçerli bir anahtarla bile yeni kayıt kabul etmez.
- **Ne sıklıkla** Aynı sütunda yabancı anahtar için ve farklı harf karşılaştırmasıyla arama için ayrı indeksler kullanıldığında, normal indeks kaldırılırsa.
- **Doğrulama** Geçici SQLite dosyasında `ozden-db-core` ile silme SQL’ini aldım ve yapı değişikliğini uyguladım. Önceden çalışan ekleme `foreign key mismatch` hatası verdi. Normal indeksi geri ekleyince aynı kayıt yazıldı.
- **Neden** Denetim kalan indeksin yalnız benzersizliğine ve sütun adlarına bakıyor. SQLite ise yabancı anahtara dayanak olan indeksin sütunun tanımındaki karşılaştırma kuralını kullanmasını istiyor. [sqlite_schema.rs, okunan indeks bilgisi](core/src/sqlite_schema.rs#L152) · [sqlite_schema.rs, yerine geçebilecek indeks](core/src/sqlite_schema.rs#L584)
- **Düzeltme** Alternatif indeksin yabancı anahtar için gerçekten geçerli olduğunu denetle. Aynı sütunlar üzerinde farklı karşılaştırma kuralları olan iki indeksle, gerekli olanın silinemediğini ve diğerinin silinebildiğini doğrula.

### 8. MySQL · Uzun metin içeren geçerli belge JSON türüne dönüştürülemiyor

- **Nasıl oluşur** Örneğin uzun bir ek veya açıklama taşıyan geçerli JSON belgelerinin bulunduğu `LONGTEXT` sütununu Structure’dan `JSON` türüne çevir. Dönüşüm düzenli ifade zaman aşımıyla durur.
- **Ne sıklıkla** Bir JSON alanı yüzlerce kilobayt metin içerdiğinde, metin sütunu JSON’a dönüştürülürken.
- **Doğrulama** MySQL 8.4.11’de `ozden-db-core`, 200.000 karakterlik metin ve `3.141592653589793` içeren bir belgeyi `Error 3699` ile reddetti. Aynı tabloda doğrudan `ALTER TABLE` başarılı oldu. Metnin uzunluğu ve sayı değişmedi.
- **Neden** Sayı hassasiyeti denetimi, adayları seçmeden önce düzenli ifadeyle belgedeki bütün JSON dizgelerini çıkarmaya çalışıyor. Uzun dizgede MySQL’in düzenli ifade zaman sınırı doluyor. [mysql_type.rs, JSON dizesi deseni](core/src/mysql_type.rs#L47) · [mysql_type.rs, adayları seçen sorgu](core/src/mysql_type.rs#L219)
- **Düzeltme** Uzun dizgeleri sunucuda düzenli ifadeyle ayıklamadan sayı belirteçlerini tara. Uzun metinli geçerli belgenin dönüştüğünü ve sayı hassasiyeti gerçekten değişecek belgenin durduğunu aynı testte doğrula.

## Doğrulama kapsamı

- Kayıtlı bağlantı oluşturma, düzenleme, silme, seçim, başarısız açılış ve sekme geri yükleme akışlarını inceledim. Node’da gerçek arayüz işlevleriyle gecikmeli yanıtlar ve yazma hatası denendi. Sekme ve geçmiş dosyalarının kayıt kimliğine göre tutulmasını ve silme akışını kaynak üzerinden izledim. Bu sürümde ayrı bir bağlantı kopyalama komutu bulunmuyor.
- Sürücü denemeleri `ozden-db-core` ile tek tek yapıldı. Çevrimdışı Cargo bu kopyanın `target/` dizinini kullandı. MySQL 8.4.11 ve PostgreSQL 18.7 için 3307 ve 5433 portlarında ayrı `codex_` veritabanı veya şemaları, SQLite için geçici dosyalar kullanıldı.
- Projenin yerel SSH test sunucusuyla her sunucu motorunda iki eşzamanlı tünel, birini kapatınca diğerinin çalışması, Stop, SQL sekmesinin oturumu, 2,5 MB’lık sorgu sonucu ve aynı oturumdan CSV çıktısı denendi.
- Dördüncü tur düzeltmelerinde ayrıca tam saklanan ondalık ve zaman değerlerini, SQLite’ta boş yabancı anahtarlarla tablo silmeyi, CSV başlığının harf büyüklüğüne göre eşleşmesini, Structure’da ikinci basışın güncel SQL’i çalıştırmasını ve geçici çıktı dosyalarının birbirine karışmamasını sınadım.
- Tauri penceresi açılmadı. Sistem anahtar zinciri, MariaDB ve tam test paketleri kullanılmadı. SSH denemesi yerel test sunucusu ve denetimli TCP kesintisiyle sınırlıydı.
