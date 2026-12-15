# Ozden DB hata raporu

2026-12-15 · Sürüm 0.4.5 · İncelenen commit `8d87123` · Aralık `566d5b9..8d87123`

**Durum (15 Aralık 2026):** dokuz bulgunun dokuzu da doğrulandı (her biri önce burada kırmızı bir testle) ve düzeltildi. Ne yapıldığı: [plan.md](plan.md), "Veri kaybettiren hatalar", 20. tur. Codex'in son ayıklaması yapılmadı: tur, OpenAI'nin siber filtresine takılıp sonda kesildi. Aşağıdaki satır numaraları incelenen commit'e aittir.

Kilit bekleyen betikler, kapanış onayından sonra da satır silebiliyor. Her iki motorda da sonucu ayrı bir bağlantıdan okudum.

## P0 — İlk düzeltilmesi gerekenler

### 1. PostgreSQL ve MySQL · Pencere kapanırken kilidi bekleyen betik silme işlemini kaydedebiliyor

- **Nasıl oluşur** — Bir sekmede uzun bir UPDATE çalışırken ikinci sekmede aynı satırı güncelleyen, başka bir satırı silen ve COMMIT ile biten bir transaction başlatın. İki sorgu da sürerken pencereyi kapatıp durdurmayı onaylayın.
- **Ne sıklıkla** — İki sekme aynı kaydı kullanırken kapanış önce kilidi tutan sorguyu iptal ederse olur.
- **Doğrulama** — `ozden-db-core` ile ilk UPDATE'i PostgreSQL'de `RETURNING pg_sleep(6)`, MySQL'de ikinci satırda `SLEEP(6)` ile uzattım. İki sorgu da bitmeden `Driver::close` çağırdım. PostgreSQL'de 8 denemenin 3'ünde, MySQL'de 6 denemenin 3'ünde ikinci sekme dört deyimi de tamamladı. Öncesinde `(1,0), (2,0)` olan tabloda yalnız `(1,1)` kaldı.
- **Neden** — [Pencere çıkışı](src-tauri/src/main.rs#L147) [her sürücüyü kapatıyor](src-tauri/src/connections.rs#L81). [PostgreSQL](core/src/postgres.rs#L2015) ve [MySQL](core/src/mysql.rs#L2471) sekmeleri sırayla iptal ediyor. İlk iptal kilidi bırakınca [100 ms beklerken](core/src/grid.rs#L109) ikinci betik henüz durdurma işareti almadığı için DELETE ve COMMIT'e geçebiliyor.
- **Düzeltme** — İlk iptali göndermeden bütün çalışan sorguları durduruldu olarak işaretleyin ve iptalleri paralel gönderin. Test her iki iptal sıralamasında da ikinci sekmenin DELETE ve COMMIT'e geçmediğini ve iki satırın korunduğunu denetlesin.

### 2. SQLite · Dosya açılırken bekleyen betik bağlantı kapatılırken çalışabiliyor

- **Nasıl oluşur** — Başka bir bağlantı dosyayı `BEGIN EXCLUSIVE` ile tutarken yeni bir SQL sekmesinde silme ve ekleme içeren bir betik çalıştırın. Bağlantıyı kapatıp durdurmayı onaylayın. Dosya kilidi kısa süre sonra kalksın.
- **Ne sıklıkla** — Başka bir programın yazdığı dosyada yeni sekmenin ilk sorgusu kilit beklerken bağlantıyı kapatan kişi yaşayabilir.
- **Doğrulama** — Geçici dosyada `ozden-db-core` ile `BEGIN`, 1'i silme, 2'yi ekleme ve `COMMIT` çalıştırdım. 260 ms sonra iptal `false` döndü. `close` başladıktan 210 ms sonra kilidi bıraktım. Dört deyim hatasız bitti, yeniden okuyunca 1 yerine 2 vardı.
- **Neden** — [İlk açılış](core/src/sqlite.rs#L1447) [şemayı okurken](core/src/sqlite.rs#L198) bekliyor. Sorgu [durdurulabilecekler listesine](core/src/sqlite.rs#L1045) henüz girmediğinden [kapanış](core/src/sqlite.rs#L1660) onu atlıyor. [Arayüz](ui/app.js#L1781) bağlantıyı bırakınca [iptal denemeleri](ui/query-tab.js#L433) de bitiyor.
- **Düzeltme** — Oturumu dosyayı açmadan önce iptal edilebilir yapın ve açılış sırasında gelen kapatma isteğini ilk deyimden önce kontrol edin. Testte kilit kapanış başladıktan sonra kalksın, hiçbir deyim çalışmasın ve ilk satır kalsın.

### 3. MySQL · Pencere kapandıktan sonra durdurulan UPDATE kaydedilebiliyor

- **Nasıl oluşur** — Uzun bir UPDATE çalışırken dört tablo sekmesi de yavaş sayfalar okuyor olsun. Pencereyi kapatıp sorguyu durdurmayı onaylayın.
- **Ne sıklıkla** — Birkaç büyük tablo aynı anda yüklenirken, özellikle eski sekmeler yeniden açıldığında, havuz üç saniyeden uzun süre dolu kalırsa olur.
- **Doğrulama** — Ayrı bir test sürecinde `ozden-db-core` ile 60 satırlık UPDATE'i satır başına 80 ms, dört `table_page` okumasını altışar saniye beklettim. `close_all` gövdesini Tokio ile çalıştırdım. 3,005 saniyede döndü, beş iş de sürüyordu. Süreç çıktığında diğer bağlantıda 60 değer de 0 idi. 2,5 saniye sonra 60'ı da 7 olmuştu.
- **Neden** — [Dört bağlantılık havuzu](core/src/mysql.rs#L80) [sayfalar](core/src/mysql.rs#L2172) doldurunca [iptal de aynı havuzda sıra bekliyor](core/src/mysql.rs#L2458). [Çıkışta üç saniye dolduğunda](src-tauri/src/connections.rs#L90) iptal henüz sunucuya ulaşmamış oluyor.
- **Düzeltme** — İptal için sayfa okumalarından bağımsız bağlantı kullanın. Testte havuz doluyken süreci kapatıp UPDATE'in normal bitiş süresinden sonra başka bağlantıdan hiçbir satırın değişmediğini doğrulayın.

### 4. Snap · İkinci pencere ilkinde yazılan SQL taslağını silebiliyor

- **Nasıl oluşur** — Aynı kayıtlı bağlantıyı iki pencerede açın. İlkinde SQL metnini değiştirip sekmelerin kaydedilmesini bekleyin. İkincide yalnız bir tablo açın. İlk pencereyi başka değişiklik yapmadan kapatın ve bağlantıyı yeniden açın.
- **Ne sıklıkla** — İki pencere aynı bağlantıyı kullanıyorsa yazımlar farklı zamanlarda bile olsa son kaydedilen sekme listesi geçerli oluyor.
- **Doğrulama** — Geçici klasörde iki Rust süreciyle gerçek `load_tabs` ve `save_tabs` gövdelerini çalıştırdım. İkisi de `SELECT 0` okudu. İlk süreç `SELECT 123 AS draft` yazdıktan sonra ikincisi tablo ekledi. İki yazım da kayıp bildirmedi. Dosyada tabloyla birlikte yalnız eski `SELECT 0` kaldı.
- **Neden** — [Snap ikinci süreci açıyor](src-tauri/src/main.rs#L48). [Her pencere kendi sekmelerinin tamamını gönderiyor](ui/app.js#L1259). [Dosya yeniden okunsa da](src-tauri/src/tabs.rs#L165) aynı bağlantının bütün sekmeleri değiştiriliyor. [Değişiklik kalmadıysa](ui/app.js#L1872) kapanış tekrar yazmıyor.
- **Düzeltme** — Bağlantı başına son okunan sürümü karşılaştırın. Çakışmada iki taslağı da koruyun. Testte ikinci pencere yalnız bir tablo açtığında ilk pencerenin yeni SQL metni geri gelmeli.

### 5. Snap · Farklı bağlantıların eşzamanlı kayıtlarından biri sessizce kaybolabiliyor

- **Nasıl oluşur** — İki pencerede farklı bağlantılarla çalışırken sekmelerin otomatik kaydı veya sorgu geçmişine ekleme aynı ana denk gelsin. İki bağlantı kaydı da çakışabilir.
- **Ne sıklıkla** — Aynı dosyaya yazan iki pencere de ilk yazım bitmeden eski listeyi okursa olur.
- **Doğrulama** — İki ayrı Rust sürecinde geçici ayar klasörüne 16'şar farklı kimlikle `change_list`, `add_history` ve `save_tabs` çalıştırdım. Tüm çağrılar başarılıydı. 32 yeni kayıttan bağlantı, geçmiş ve sekme dosyalarının her birinde 16'sı kaldı.
- **Neden** — [Bağlantı](src-tauri/src/settings.rs#L116), [geçmiş](src-tauri/src/history.rs#L95) ve [sekme](src-tauri/src/tabs.rs#L162) kilitleri yalnız kendi süreçlerinde geçerli. [Dosyanın tek seferde değiştirilmesi](src-tauri/src/settings.rs#L104) eski listeyi yazan ikinci süreci engellemiyor.
- **Düzeltme** — Dosya başına süreçler arası kilidi okumadan önce alın ve yeni dosya yerine geçene kadar tutun. Test iki süreçte farklı kimliklerle başarılı olan yazımların tamamını geri okumalı.

### 6. SQL sekmesi · SELECT durdurulurken önceki çalıştırmanın da geri alınacağı söylenmiyor

- **Nasıl oluşur** — Bir sekmede `BEGIN` ve INSERT çalıştırın. Kaydetmeden aynı sekmede uzun bir SELECT başlatın. Sekmeyi veya pencereyi kapatıp sorguyu durdurmayı kabul edin. İlk çalıştırmadaki INSERT de gider.
- **Ne sıklıkla** — Bir transaction içinde değişikliklerini sorguyla kontrol ederken sorgu bitmeden çıkan kişi yaşayabilir.
- **Doğrulama** — Node'da gerçek `QueryTab.run`, `askToCloseTab` ve `onWindowClose` işlevlerini çalıştırdım. Hem `inTransaction` hem `isRunning` doğruyken iki soru da yalnız “Stop the running query?” dedi. Açıklama yalnız çalışan sorgunun değişikliklerinden söz etti. Geçici SQLite dosyasında `ozden-db-core` ile ilk çalıştırma 3 satır gördü. SELECT sırasında `close_session` sonrası 2 satır kaldı. Aynı SELECT'i yalnız Stop ile kesince işlem açık kaldı ve önceki ekleme kaydedilebildi.
- **Neden** — [Sekme](ui/query-tab.js#L506) sorgu sürüyorsa durdurma onayını yeterli görüyor. [Pencere ve bağlantı](ui/app.js#L1344) çalışan sekmeyi açık transaction sayısına katmıyor. [Soru](ui/app.js#L1378) önceki çalıştırmaların kaybını belirtmiyor.
- **Düzeltme** — Sorgu sürerken bu sekmede önceden açılmış transaction varsa onun da hâlâ açıksa geri alınacağını açıkça söyleyin. Testte önceki INSERT ile sonraki SELECT ayrı çalıştırılsın. Sekme ve pencere soruları kaybı bildirsin, betiğin o sırada tamamladığı COMMIT için geri alma sözü vermesin.

## P1 — Sonraki sürümden önce düzeltilmesi gerekenler

### 7. SQLite · Başvurulan tamsayı anahtarında özel sıralama varsa liste açılamıyor

- **Nasıl oluşur** — Başka uygulamadan gelen bir dosyada `id INTEGER PRIMARY KEY COLLATE LOCALIZED` sütununu gösteren bir yabancı anahtar hücresini açın.
- **Ne sıklıkla** — Özel sıralama kuralının tamsayı anahtarına da yazıldığı dosyalarda bu listenin her açılışında olur.
- **Doğrulama** — Geçici SQLite dosyasında projenin testi gibi şema metnine `COLLATE LOCALIZED` ekledim. `ozden-db-core` ile düz sayfa 11 numaralı Ankara satırını okudu. Aynı sayfa `listedFor` ile `no such collation sequence: LOCALIZED` verdi. Aynı anahtarı `save_changes` ile kaydedince bir satır yazıldı.
- **Neden** — [Bellekteki denemede](core/src/sqlite_reach.rs#L85) yalnız gösteren sütunun sıralaması kaldırılıyor. SQLite gerçek tabloda bu tamsayıyı rowid ile bulabiliyor. [Deneme tablosu](core/src/sqlite_reach.rs#L62) anahtarı sıradan bir sütun olarak oluştururken tanımadığı sıralamayı istiyor.
- **Düzeltme** — Gerçekten rowid olan hedeflerde gereksiz sıralamayı taşımayın. Testte listenin açıldığını ve seçilen anahtarın aynı satırı bulduğunu doğrulayın. Metin anahtarlarının karşılaştırmasını değiştirmeyin.

### 8. MySQL · Vardiya saatini okuyan trigger'ın kullandığı sütun silinebiliyor

- **Nasıl oluşur** — Vardiya tablosunda `hour` sütununda `08:30` tutun. Rezervasyon eklendiğinde hatırlatma saatini `SELECT DATE_ADD(NEW.work_date, INTERVAL hour HOUR_MINUTE) FROM shifts WHERE id=NEW.shift_id` ile hesaplayan bir trigger kullanın. Yapı ekranından `shifts.hour` sütununu silin.
- **Ne sıklıkla** — Saati ve dakikayı aynı alanda tutan bir uygulama bu alanı `hour` diye adlandırıp MySQL'in `HOUR_MINUTE` birimiyle kullandığında olur.
- **Doğrulama** — `ozden-db-core` ile ilk rezervasyon 08.30 için hatırlatma oluşturdu. `schema_sql` ve `change_schema` silmeye izin verdi. Sonraki rezervasyon `1054 Unknown column 'hour'` hatasıyla durdu.
- **Neden** — [Birim listesi](core/src/trigger_text.rs#L161) yalnız tek sözcüklü zaman birimlerini içeriyor. [İleriye bakan denetim](core/src/trigger_text.rs#L702) `HOUR_MINUTE` birimini tanımayınca [INTERVAL'dan hemen sonraki](core/src/trigger_text.rs#L677) `hour` sütununu birim sayıyor.
- **Düzeltme** — Birleşik MySQL birimlerini de tanıyın. Test bu sorgunun kullandığı sütunu silmeyi ve yeniden adlandırmayı reddetmeli, trigger sonraki rezervasyonu kaydedebilmeli.

### 9. Kapanış sorusu · Sonucu belirsiz kalan Save için “kaydedilmedi” deniyor

- **Nasıl oluşur** — MySQL'de bir işin anahtarı numara ve durum olsun. Save'in COMMIT cevabı kaybolsun. Başka bir oturum işi alıp durumunu değiştirdikten sonra Save ile yeniden kontrol edin. Sonuç hâlâ belirsizken pencereyi kapatmayı deneyin.
- **Ne sıklıkla** — Bağlantı koptuktan sonra sunucuya ulaşılabildiği hâlde satır değiştiği için kaydın sonucu belirlenemediğinde olur.
- **Doğrulama** — `ozden-db-core` ve testteki `Cable` ile `-0007` numaralı iş yazıldıktan sonra cevabı kestim. Yeniden kontrolde Rust doğru biçimde belirsizlik uyarısı verdi. İki yanıtı Node'da `TableTab.saveChanges` ve `onWindowClose` ile işledim. İlk soru belirsizliği bildirdi, ikincisi “They are not saved to the database” dedi. Bu son soruya güvenip kapanışı iptal ederek tekrar Save yapınca `isAgain=false` gitti. Çekirdekte bu çağrı aynı işi hem `running` hem `ready` olarak bıraktı.
- **Neden** — [Sonuç belirlenemeyince](core/src/doubt.rs#L148) hata `SAVE_IN_DOUBT` işareti taşımıyor. [Sayfa](ui/table-tab.js#L2254) belirsizliği kaldırdığı için [kapanış sorusu](ui/app.js#L1374) kaydın yapılmadığını söylüyor.
- **Düzeltme** — Sunucuya erişilemeyen durumla artık doğrulanamayan kaydı ayrı tutun. İkincisinde de kapanış belirsizliği söylemeli. Testte yeniden kontrol sonrası kapanış sorusu ilk uyarıyla çelişmemeli ve aynı ekleme kontrolsüz tekrarlanmamalı.

