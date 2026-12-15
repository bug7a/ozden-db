# Ozden DB hata raporu

2026-12-15 · Sürüm 0.4.5 ve sonrası · İncelenen commit `deac503` · 21. tur (`8d87123..deac503`)

**Durum (15 Aralık 2026):** dört bulgunun dördü de doğrulandı (her biri önce burada kırmızı bir testle) ve düzeltildi. Ne yapıldığı: [plan.md](plan.md), "Veri kaybettiren hatalar", 21. tur. Aşağıdaki satır numaraları incelenen commit'e aittir.

20. turun düzeltmelerinde üç P0 ve bir P1 doğruladım. Üç motorda da kilit beklerken durdurulan bir silme işlemi kalıcı olabiliyor. Ayrıca Snap’te bir SQL taslağı kaybolabiliyor ve kapanış sorusu kaydedilmiş bir işlemin geri alınacağını söyleyebiliyor.

## P0 — İlk düzeltilmesi gerekenler

### 1. SQLite · Açık sekmede durdurulan betik kilit kalkınca satırı siliyor

- **Nasıl oluşur** — `t(id INTEGER PRIMARY KEY)` tablosunda yalnız 1 olsun. SQL sekmesinde `SELECT * FROM t` çalıştırın. Başka bir bağlantı dosyayı `BEGIN EXCLUSIVE` ile tutarken aynı sekmede `DELETE FROM t WHERE id=1; INSERT INTO t VALUES (2)` çalıştırın. Beklerken Stop’a basın veya sekmeyi ya da bağlantıyı kapatın. Sonra kilidi bırakın.
- **Ne sıklıkla** — Başka bir program dosyayı kilitlediğinde, önceden açık bir sekmede bekleyen silmeyi iptal etmek bu sonuca yol açabiliyor.
- **Doğrulama** — Geçici dosyada `ozden-db-core` ile 110 ms sonra iptal istedim, 140 ms daha bekleyip kilidi bıraktım. Stop `true` döndü. Üç yolda da bir deyim tamamlandı, ardından “The query was stopped.” geldi. Ayrı bağlantıdan okuduğum tablo boştu. Yeni sekmede üçünde de 1 kaldı. Tek DELETE ile de iki denemede satır silindi. Plan kontrolünü atlayan `allowEveryRow=true` ile satır korundu.
- **Neden** — [Açık oturum](core/src/sqlite.rs#L1471) dosyayı yeniden açmıyor. Betik [işareti okuduktan](core/src/sqlite.rs#L912) sonra [plan kontrolünde](core/src/sqlite_plan.rs#L51) kilit bekleyebiliyor. Bu sırada [Stop işareti konursa](core/src/sqlite.rs#L1085) kilit kalkınca tekrar bakmadan [DELETE’i çalıştırıyor](core/src/sqlite.rs#L923).
- **Düzeltme** — Plan kontrolünden sonra, deyimi çalıştırmadan hemen önce işareti yeniden okuyun. Üç iptal yolunda da daha önce kullanılan sekmede sıfır deyim tamamlandığını ve tabloda yalnız 1’in kaldığını sınayın.

### 2. Snap · Bir sorgunun kopyasını düzenlemek ilk penceredeki taslağı silebiliyor

- **Nasıl oluşur** — Aynı bağlantıyı iki pencerede açın. İlkinde `year=2025` koşullu bir sorgu yazıp otomatik kaydı bekleyin. Çalıştırmadan ikinci pencerede yeni bir SQL sekmesine kopyalayın. Otomatik kaydı bekleyin. İlk pencerede bir tablo açıp kaydı bekleyin. İkinci pencerede sorgunun yılını değiştirin. Kayıttan sonra ikinci pencereyi, ardından ilkini kapatın. Yeniden açınca yalnız değiştirilen sürüm geliyor.
- **Ne sıklıkla** — Aynı sorgunun iki sürümünü yan yana hazırlarken kopya metin [800 ms sonraki otomatik kayda](ui/app.js#L1229) kadar değişmeden kalırsa yaşanabilir.
- **Doğrulama** — Geçici klasörde `load_tabs_in` ve `save_tabs_in` işlevlerini iki Rust sürecinde, `ui/app.js` kayıt ve kapanış işlevlerini Node’da çalıştırdım. İki kapanış kontrolü de uyarısız onay verdi. Üçüncü süreç `year=2026` ve `orders` tablosunu okudu, `year=2025` kayboldu. İkinci pencereye doğrudan farklı metin yazınca iki taslak da kaldı.
- **Neden** — [Birleştirme](src-tauri/src/tabs.rs#L208), [metinleri aynı olan iki ayrı SQL sekmesini](src-tauri/src/tabs.rs#L221) tek sekme sayıyor. İkinci pencere eski metni daha önce gördüğü için ilk pencere onu yeniden yazsa bile eliyor. [İlk pencere kapanırken](ui/app.js#L1877) yeni değişiklik yoksa tekrar yazmıyor.
- **Düzeltme** — Ayrı oluşturulan SQL sekmelerini kalıcı kimlikle ayırın ve başka pencerenin açık kopyasını koruyun. İki pencerede aynı metin otomatik kaydedildikten sonra bir kopyayı değiştirin. Yeniden açınca iki sürümün de birer kez geldiğini sınayın.

### 3. PostgreSQL ve MySQL · Pencere kapanırken kilitte bekleyen DELETE kalıcı olabiliyor

- **Nasıl oluşur** — `t(id INT PRIMARY KEY, data INT)` tablosunda `(1,0)` ve `(2,0)` olsun. Bir sekmede ilk satırı değiştiren uzun bir UPDATE başlatın. İkinci sekmede `autocommit` açıkken `DELETE FROM t WHERE id=1; UPDATE t SET data=data+1 WHERE id=2` çalıştırın. DELETE kilidi beklerken pencereyi kapatıp durdurmayı onaylayın.
- **Ne sıklıkla** — İki sekme aynı satıra yazarken pencereyi kapatan kullanıcı, kilidi tutan sorgunun iptali önce ulaşırsa satırı kaybedebilir.
- **Doğrulama** — `ozden-db-core` ile ilk UPDATE’i PostgreSQL’de `RETURNING pg_sleep(3)`, MySQL’de `SET data=data+1+SLEEP(3)` ile uzattım. İki sorgu sürerken üçüncü oturum 1’i okudu. [Pencere çıkışında çağrılan](src-tauri/src/connections.rs#L84) `Driver::close` sonrasında PostgreSQL’de 8 denemenin 3’ünde, MySQL’de 8 denemenin 1’inde yalnız `(2,0)` kaldı. Betik bir sonuç ve durdurma hatası döndürdü. İkinci UPDATE çalışmadı.
- **Neden** — [Durdurma işareti](core/src/grid.rs#L115) sonraki deyimi engelliyor. Burada [PostgreSQL’e](core/src/postgres.rs#L303) veya [MySQL’e](core/src/mysql.rs#L364) zaten gönderilmiş olan DELETE kilidi bekliyor. [PostgreSQL](core/src/postgres.rs#L2017) ve [MySQL](core/src/mysql.rs#L2482) iptalleri birlikte gönderse de kilit önce kalkarsa DELETE kendi iptali gelmeden kaydedilebiliyor.
- **Düzeltme** — Tüm betikleri işaretledikten sonra aynı bağlantıda kilit bekleyen sorguların iptalini, kilidi tutan sorguyu durdurmadan önce doğrulayın. Sonuç kesin değilse kapanışta bunu belirtin. Testte bekleyen ilk deyim otomatik kaydedilen DELETE olsun ve kapanıştan sonra iki satır da olduğu gibi kalsın.

## P1 — Sonraki sürümden önce düzeltilmesi gerekenler

### 4. SQL sekmesi · Kapanış sorusu kaydedilmiş işlemi geri almayı teklif ediyor

- **Nasıl oluşur** — MySQL’de boş `t(id INT PRIMARY KEY)` tablosunda `BEGIN; INSERT INTO t VALUES (1)` çalıştırın. Aynı sekmede `CREATE TABLE summary AS SELECT id, SLEEP(4) AS elapsed FROM t` çalıştırın. Sorgu sürerken sekmeyi veya pencereyi kapatmayı deneyin. Soru önceki işlemin geri alınacağını söylüyor. Kullanıcı eklediği satırın kalıcı olduğunu fark etmeden çıkabiliyor.
- **Ne sıklıkla** — Açık işlem varken uzun bir sorgunun sonucundan tablo oluşturan kullanıcı, kendisi COMMIT yazmasa da bu uyarıyla karşılaşabilir.
- **Doğrulama** — `ozden-db-core` ile ayrı oturumdan önce boş tabloyu, sorgu sürerken 1’i okudum. İlk çalıştırmanın yanıtını Node’da `QueryTab.run`’a verdim ve ikinci yanıt beklenirken “Stop the running query and roll back the open transaction?” sorusunu aldım. `close_session` çağrısı sorguyu 1317 hatasıyla kesti, 1 kaldı. `COMMIT; SELECT SLEEP(4)` ile de aynı yanlış soru çıktı.
- **Neden** — MySQL tabloyu oluşturmaya başlarken önceki işlemi kaydetti. [Sekme durumu](ui/query-tab.js#L397) ancak bütün betiğin yanıtı gelince güncelleniyor. [Sekme sorusu](ui/query-tab.js#L522) ve [pencerenin işlem sayısı](ui/app.js#L1351) önceki yanıtı hâlâ geçerli sayıyor. Açıklamada kaydedilenlerin kalacağı yazsa da soru bu işlemi geri alınabilir gösteriyor.
- **Düzeltme** — Çalışan sorgunun önceki işlemi bitirmiş olabileceğini, yalnız hâlâ açık olanın geri alınacağını söyleyin. Kesin sayıya yalnız durumu bilinen işlemleri katın. Hem uzun SELECT hem de önceki işlemi kaydeden uzun sorgu sırasında soruyu ayrı oturumun gördüğü satırlarla karşılaştırın.

## Doğrulama kapsamı

- Yalnız belirtilen on kod değişikliğini inceledim. Geçici Rust testlerinde MySQL `127.0.0.1:3307`, PostgreSQL `127.0.0.1:5433` ve geçici SQLite dosyaları kullandım. Stop, sekme ve bağlantı kapanışı, kalan satırlar ve sonraki çalıştırmayı kontrol ettim.
- Geçici ayar klasöründe tek ve iki süreçle sekmeleri, kilitlerin yeniden alınmasını ve eşzamanlı yazmayı denedim. 80 bağlantı, 80 geçmiş kaydı ve 80 sekme listesi korundu. Tercihlerde açık bağlantıyı koruma testini çalıştırdım.
- Node’da gerçek sayfa işlevleriyle kapanış sorularını ve sekme sayılarını denedim. `doubt.rs` dosyasını yalnız okudum. `SAVE_IN_DOUBT` yanıtını Node’da vererek tekrar Save, Discard, yeniden okuma hatası ve kapanışı kontrol ettim.
- SQLite’ta `WITHOUT ROWID`, birleşik anahtar, `INT PRIMARY KEY` ve `INTEGER PRIMARY KEY DESC` dahil altı tanımda kaydedilen 111 seçim doğru satıra ulaştı. MySQL’de beş trigger’da kullanılan sütunun silinmesi engellendi. İlgisiz sütun silinince hesaplanan değerler değişmedi.
- Uygulama penceresi açmadım. Windows’ta dosya değiştirmeyi ve Snap paketini doğrudan denemedim. İki pencereyi macOS’ta ayrı süreçlerle sınadım.
