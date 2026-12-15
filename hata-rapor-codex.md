# Ozden DB hata raporu

2026-12-15 · Sürüm 0.4.5 ve sonrası · İncelenen commit `ce3bb97` · 23. tur (`deac503..ce3bb97`'nin düzeltmeleri, önce `c01f51c`)

**Durum (15 Aralık 2026):** bu turu Codex yapamadı (siber filtresi iki kez başta kesti); aynı istemle, düzeltmeleri yazmamış bağımsız bir Claude ajanı yaptı. Bulgu doğrulandı (önce burada kırmızı bir testle) ve düzeltildi (`32ad662`); yanında MySQL 8'de yakın sunucuda da görülmeyen bir bekleme bulundu ve düzeltildi. Ne yapıldığı: [plan.md](plan.md), "Veri kaybettiren hatalar", 23. tur.

Bir bulgu var, P0. 21. turun kapanış sırası düzeltmesi (`557422c`) MySQL'de yalnız sunucu yakınsa işliyor. Kimin kimi beklediğini soran yeni bağlantı ve üç sorgu 500 ms'ye sığmalı; gidiş dönüş 70–80 ms'yi geçince sığmıyor. O zaman iptaller eskisi gibi aynı anda gidiyor ve kilit bekleyen DELETE yazılabiliyor. Öteki düzeltmelerde (`c01f51c`, SQLite'ın iki düzeltmesi, sekme kimlikleri, kapanış soruları, 1094) ciddi bir hata bulamadım.

## P0 — İlk düzeltilmesi gerekenler

### 1. MySQL · Uzaktaki bir sunucuda bağlantı kapanırken kilit bekleyen DELETE yine yazılıyor

- **Nasıl oluşur** — MySQL sunucusu uygulamadan uzakta: gidiş dönüş yaklaşık 70–80 ms'yi geçiyor (başka bir bölgedeki bulut sunucusu gibi). Kullanıcının sys şemasını okuma hakkı var (yönetici). Birinci SQL sekmesi 1. satırı da değiştiren uzun bir UPDATE çalıştırıyor. İkinci sekmede `DELETE FROM waits WHERE id = 1; UPDATE waits SET data = data + 1 WHERE id = 2` o satırın kilidini bekliyor. Kullanıcı başka bir bağlantıya geçiyor ya da pencereyi kapatıyor ve iki sorgunun durdurulmasını onaylıyor. Kilidi tutanın KILL'i, bekleyeninkinden birkaç ms önce ulaşırsa DELETE yazılıyor ve satır gidiyor.
- **Ne sıklıkla** — Bu kullanıcı, bir sekmesi ötekinin satırını beklerken bağlantıyı ya da uygulamayı kapatırsa, satırın kalıp kalmaması iki KILL'in sunucuya varış sırasına kalır.
- **Doğrulama** — Uygulamayla test sunucusu (3307) arasına geçici bir test (`core/tests/`) bir tel kurdu: tel her parçayı iki yönde de aynı süre geciktirdi. Kurgu `stops.rs`'teki testinki: tutan sekmede `UPDATE ... SLEEP(3)`, bekleyen betik, sürücünün `close()`'u, ardından satırlar uygulamanın dışından okundu. Sonuçlar:
  - Her yeni bağlantı rastgele 0–20 ms geç geldi (`random_stops/wire.rs`'in aralığı). Tek yön 0 ms'de 20 denemede 0 kayıp, kapanış ~165 ms. Tek yön 40 ms'de (80 ms gidiş dönüş) **20 denemenin 3'ünde 1. satır silindi** (`["2 0"]`), kapanış ~1 s.
  - Bekleyenin KILL'i telde 30 ms geç bırakıldı. Tek yön 0 ms'de 10 denemede 0 kayıp. Tek yön 30 ms'de 10'da 0 kayıp (soru sığdı, kapanış ~1,13 s). Tek yön 40 ms'de **10 denemenin 10'unda** satır silindi.
  - `lock_waits`'in sorusu (yeni bağlantı + üç SELECT) aynı telde ölçüldü. Tek yön 0 / 20 / 30 / 40 / 60 ms'de sırasıyla 175 / 307 / 428 / 583 / 822 ms sürdü; sınır 500 ms.
  - PostgreSQL'de aynı tel ve aynı bekletmeyle tek yön 100 ms'de bile 5 denemede 0 kayıp. Orada soru havuzda açık duran bağlantıdan soruluyor.
  - Deneme veritabanı `codex_wait` her çalışmanın sonunda silindi.
- **Neden** — Kapanış, kimin kimi beklediğini sormak için [her seferinde yeni bir bağlantı açıyor](core/src/mysql.rs#L351) ve [üç sorguyu](core/src/mysql.rs#L112) sırayla gönderiyor. Hepsi [500 ms'ye](core/src/grid.rs#L39) sığmazsa [bekleme listesi boş dönüyor](core/src/mysql.rs#L360) ve [`cancel_all`](core/src/grid.rs#L135) bütün KILL'leri aynı anda gönderiyor: 21. turun yarışı geri geliyor. Süre şöyle doluyor: MySQL girişi birkaç gidiş dönüş, ardından üç sorgu (MySQL 8'de hep hata veren MariaDB sorgusu da bir gidiş dönüş), üstüne sys görünümleri yerelde bile ~120 ms. `plan.md`'deki bilinen sınır yalnız hakları anlatıyor (sys / PROCESS). Oysa hakları olan kullanıcıda da düzeltme uzak sunucuda hiç devreye girmiyor. TLS'li ya da SSH tünelli bağlantıda giriş daha uzun sürdüğü için eşik daha düşük olmalı; bunu ölçmedim.
- **Düzeltme** — Sorunun süresini girişten bağımsız yapın. İki yol var:
  - MySQL bağlantısı açıkken havuzun dışında bir "denetim" bağlantısı tutun. Bu soru ve KILL'ler onu kullanır; kopmuşsa yeniden açılır.
  - Ya da kapanışın başında girişi bütün KILL bağlantılarıyla birlikte paralel başlatın, soruyu açılan ilk bağlantıda sorun, KILL'leri sırası gelince zaten açık bağlantılardan gönderin.

  Her iki yolda soruyu tek gidiş dönüşe indirin: MySQL'de iki sys görünümü tek bir `UNION ALL`'da, MariaDB'de `information_schema`'nınki (sürücü hangisine bağlı olduğunu biliyor). Test: `a_statement_that_waits_for_another_tab_is_stopped_first`'ü tek yönde 40 ms ve 100 ms geciktiren bir telden çalıştırın; bekleyenin iptali yine geç bırakılsın. İki satır da kalmalı ve kapanış 3 s'nin (`END_LIMIT`) altında bitmeli.
- **Riski** — Yalnız 500 ms'yi büyütmek tehlikeli. Uygulamanın sonunda 3 s var; soru uzadıkça KILL'lere kalan süre kısalır. Uzak sunucuda tutanın KILL'i süreç bitmeden ulaşmazsa onun UPDATE'i uygulama kapandıktan sonra kaydedilir (20. turun "60 satırın 60'ı"). Tutulan bir denetim bağlantısının da riskleri var, ayrıca denenmeli:
  - Sunucunun `max_connections` / `max_user_connections` sınırında her açık bağlantı için bir yer daha tutar (paylaşımlı barındırma).
  - `wait_timeout`'un ya da NAT'ın kopardığı bağlantıda yeniden açma yolu çalışmalı.
  - Salt okunur bağlantı, SSH tüneli ve MariaDB'de de denenmeli.

  Tek sorgu çalışırken yapılan kapanış (soru sorulmuyor), Stop düğmesi ve tek sekme kapatma eskisi gibi hemen durdurmalı.

## Doğrulama kapsamı

Baktıklarım:

- **`c01f51c` (22. turun bulgusu).** Okudum: `closeConnection`, `closeAllTabs`, `view.close`, `QueryTab.stop`, `endSession`, `askToCloseTab`, `onConnectionSaved`, `onConnectionDeleted`, `onWindowClose`; Rust'ta `close_connection`, `close_all` ve `RunEvent::Exit`.
  - Bütün sekmeleri `App.isClosingTabs` ile kapatan tek yol `closeConnection`. Ardından `close_connection` hep gönderiliyor; Rust'ta bu komut hata vermiyor.
  - Bağlantı değiştirme, düzenleme ve silme bu yoldan geçiyor; pencere kapanınca `close_all` var.
  - Tek sekme kapatmak ve Stop düğmesi hâlâ hemen Stop gönderiyor. Yapı değişikliğinden sonra yalnız tablo sekmeleri kapanıyor.
  - SQLite'ın `close`'u bütün izlenen işleri kesiyor ve oturumların bitmesini bekliyor.
- **`557422c`, `4e437f4`, `a257c64`.** Yukarıdaki bulgu. Ayrıca:
  - Yerelde iki sorgulu MySQL kapanışı ~150–200 ms sürüyor; 60 ms gidiş dönüşte, soru sığarken ~1,13 s. Uygulama sonundaki 3 s'ye sığıyor.
  - Bekleyen 1 s'de bitmezse tutanın iptali de girişle başladığı için MySQL'de sıra yine korunuyor.
  - PostgreSQL'de `pg_backend_pid` hatası bağlantının açılmasını bozmuyor (`.ok()`, 0); salt okunur oturumda yalnız `SET` var.
  - 1094'ü (`ER_NO_SUCH_THREAD`) yutmak, ancak KILL başka bir sunucuya giderse (Galera'nın önünde round-robin dağıtıcı) bir hatayı gizler. Uç durum sayıp denemedim.
- **`86bfb67`, `3b953e5`.** Okudum: `run_statements`, `check_stop`, `is_interrupt`, `Stop::TakenBack`; SQLite'ın `sqlite3VdbeHalt` kuralı da (yalnız yazan deyimin kesilmesi bütün transaction'ı geri alır).
  - Okuyan bir SELECT'in kesilmesi transaction'ı açık bırakıyor, not çıkmıyor: doğru.
  - Kesilen COMMIT, RELEASE ve SAVEPOINT okuyan deyim sayılıyor; geri alma yok, not da yok: doğru.
  - Not yalnız yazan deyim gerçekten geri aldırdığında çıkıyor; sayfa bunu hatayla birlikte gösteriyor, transaction işaretini düşürüyor.
  - Dar bir yolu yalnız okudum: `sqlite_names.rs`'in ALTER yolunda (`SAVEPOINT texts`) kesilen bir ALTER'da `ROLLBACK TO texts` hatası asıl kesme hatasının yerine geçer, not çıkmaz. Yalnız çift tırnaklı eski bir view / trigger metni varken olur; uç durum sayıp denemedim.
  - Kilitli dosyayı bekleyen deyim (busy handler) `plan.md`'nin bilinen sınırı.
- **`3dcbc3d`, `8e551f3`.** `tabs.rs`'in birleştirmesini ve sayfanın yazma yollarını okudum. `tabs::tests` (iki süreçli testler dahil) geçti: 10'da 10.
  - Tek pencerede sekme ikilenmiyor. Kapatılan sekme geri gelmiyor. 0.4.5'in kimliksiz dosyası tek pencerede ikilenmiyor.
  - Okunamamış sekmeler değişiklik yokken yazılmıyor (`tabsNotRead`); henüz okunmamış sekmeler `App.tabsRead` beklenerek yazılıyor.
  - İki uç durumu yalnız okudum: iki pencere 0.4.5 dosyasını ilk yazıştan önce birlikte okursa sekmeler ikilenebilir. İki pencerenin toplamı 40'ı geçerse dosya 40'ı aşar ve kapanış sorusu, dosyada kalan metinleri "kaybolur" diye sayar. İkisinde de veri kaybı yok.
- **`9c37a53`.** `sortLostTabs`, `describeLoss`, `confirmLeave` ve `askToStop`'u okudum. Başlık yalnız bilinen transaction'ları sayıyor; metin, sorgunun kendi bitirmiş olabileceğini söylüyor. Motorların davranışıyla tutarlı.

Bakamadıklarım:

- Pencere, `checks/random-user/` ve `cargo tauri dev` (kurallar gereği). Arayüz için Node denemesi yapmadım; yalnız okudum.
- pgbouncer gibi bir bağlantı havuzunun arkasındaki PostgreSQL, MariaDB ve TLS'li ya da SSH tünelli MySQL.
- Uygulamanın, süren bir `close_connection` bitmeden kapanması. `close_all` haritadan alınmış sürücüyü beklemiyor ve `557422c` iptallerden önceki süreyi soru ve bekleme kadar uzattı; ama bunu çalıştırarak göstermedim.
- Projenin MySQL ve PostgreSQL tam test paketleri (kurallar gereği). Kendi denemelerim `codex_wait` adlı veritabanında / şemadaydı; sonunda ikisinin de kalmadığını denetledim.
