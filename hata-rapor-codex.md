# Ozden DB hata raporu

2026-12-15 · Sürüm 0.4.5 ve sonrası · 28. tur · İncelenen commit’ler `ee28dc9` ve `28819f2`

**Durum (15 Aralık 2026):** beş bulgunun beşi de doğrulandı ve düzeltildi: 1 – 4 önce burada kırmızı testle (`41351ce`: durdurma işaretine sürücünün gönderdiği her deyimden hemen önce bakılır; KILL'in cevabı en çok 1 s beklenir), 5 tarayıcıda (`fbe0ab7`). Ne yapıldığı: [plan.md](plan.md), "Veri kaybettiren hatalar", 28. tur.

Üç durumda sürücü, [durdurma işaretini koyduktan sonra](plan.md#L882) sunucuya UPDATE veya COMMIT gönderdi. Üçü de `ee28dc9` öncesinde vardı ve hâlâ tekrarlanıyor. Ayrıca `ee28dc9` sonrasında geciken bir KILL yanıtı MySQL’de bağlantı geçişini engelliyor ve `28819f2` açık işlemde çalışan sorguların kapanış uyarısını eksik bırakıyor.

## P0 — İlk düzeltilmesi gerekenler

### 1. PostgreSQL · Durdurulan betik açık işlemi kaydediyor

- **Nasıl oluşur** — `BEGIN; UPDATE t SET v=99 WHERE id=1; COMMIT; INSERT INTO t VALUES (2,88)` çalıştırın. UPDATE bittiğinde, sürücü işlem durumunu sorarken bağlantıyı kapatın.
- **Ne sıklıkla** — Uzak sunucuda durdurma isteği COMMIT öncesindeki iki ağ gidiş dönüşünden birine denk gelirse yaşanabilir.
- **Doğrulama** — `pg_probe` testinde SAVEPOINT yanıtını 65 ms geciktirdim. Stop, sekme kapanışı ve bağlantı kapanışında önce iptal, sonra COMMIT gitti. “The query was stopped.” yanıtına rağmen ayrı oturumda 10 yerine 99 okudum. INSERT çalışmadı.
- **Neden** — [Son kontrolden](core/src/postgres.rs#L288) sonra sürücü [SAVEPOINT ve RELEASE yanıtlarını](core/src/postgres.rs#L1158) bekliyor. [Kapanış işaretini](core/src/postgres.rs#L2018) yeniden okumadan [COMMIT gönderiyor](core/src/postgres.rs#L301).
- **Düzeltme** — İşlem durumu öğrenilince işareti yeniden okuyun. Testte iki yanıtı ayrı ayrı geciktirin. İptalden sonra COMMIT gitmemeli ve kapanışta eski değer korunmalı.
- **Riski** — Stop sonrasında açık kalan işlem sekmede görünmeli. Normal COMMIT ile hatalı işlemi geri alan COMMIT’in sonuçlarını da sınayın.

### 2. MySQL · Betik başlamadan durdurulsa da ilk UPDATE kaydediliyor

- **Nasıl oluşur** — Otomatik kaydetme açıkken `UPDATE t SET note='one\ntwo' WHERE id=1; DELETE FROM t WHERE id=1` çalıştırın. Sürücü ters eğik çizgiyi nasıl okuyacağını sunucuya sorarken bağlantıyı kapatın.
- **Ne sıklıkla** — Uzak sunucuda satır sonu veya dosya yolu içeren bir betiği başlatıp hemen durdururken yaşanabilir.
- **Doğrulama** — `my_mode` testinde `sql_mode` yanıtını 65 ms geciktirdim. Üç denemede de iptal öncesinde sıfır, sonrasında bir UPDATE gönderildi. Ayrı oturumda `old` yerine iki satırlı yeni metni okudum. DELETE çalışmadı.
- **Neden** — Sürücü [işareti okuduktan](core/src/mysql.rs#L297) sonra [SQL modunu bekliyor](core/src/mysql.rs#L357). [Deyim öncesindeki kontrol](core/src/mysql.rs#L366) yalnız `ran > 0` iken yapıldığı için [kapanış işareti](core/src/mysql.rs#L2492) ilk deyimi durdurmuyor.
- **Düzeltme** — İşareti ilk deyimden önce de okuyun. Testte mod yanıtı beklenirken durdurun ve sunucuya hiçbir kullanıcı deyiminin gitmediğini doğrulayın.
- **Riski** — Sonuçta çalışmış deyim görünmemeli. Normal çalıştırmayı varsayılan modda ve `NO_BACKSLASH_ESCAPES` açıkken sınayın.

### 3. MySQL ve PostgreSQL · Hazırlık sırasında durdurulan UPDATE sonradan çalışıyor

- **Nasıl oluşur** — `SELECT 1; WITH chosen AS (SELECT 1 AS id) UPDATE t SET v=99 WHERE id=(SELECT id FROM chosen); DELETE FROM t WHERE id=1` çalıştırın. İkinci deyim hazırlanmışken, çalıştırma isteği gitmeden durdurun.
- **Ne sıklıkla** — Uzak sunucuda `WITH` ile başlayan bir güncelleme hazırlık yanıtı yoldayken durdurulursa yaşanabilir.
- **Doğrulama** — `my_prepare` ve `pg_prepare` testlerinde hazırlık yanıtını 65 ms geciktirdim. Altı denemede de sırasıyla hazırlık, iptal ve çalıştırma istekleri gitti. Ayrı oturumda 10 yerine 99 okudum. DELETE çalışmadı.
- **Neden** — [MySQL](core/src/mysql_exact.rs#L33) ve [PostgreSQL](core/src/postgres.rs#L1292) sonuç türlerini öğrenmek için deyimi hazırlıyor. Hazırlık satırı değiştirmiyor. Ardından [MySQL](core/src/mysql.rs#L708) ve [PostgreSQL](core/src/postgres.rs#L1330) durdurma işaretini okumadan deyimi çalıştırıyor.
- **Düzeltme** — Hazırlık dönüşünde işareti okuyun. Test her iki motorda iptalden sonra çalıştırma isteği gitmediğini ve satırın korunduğunu doğrulasın.
- **Riski** — Hazırlanmış deyim açık kalmamalı. MySQL’de FLOAT döndüren SELECT, PostgreSQL’de RETURNING ve iki motorda normal WITH sorguları denenmeli.

## P1 — Sonraki sürümden önce düzeltilmesi gerekenler

### 4. MySQL · İptal yanıtı gecikince bağlantı geçişi bekliyor ve satır kilitli kalıyor

- **Nasıl oluşur** — Bir sekmede işlem açıkken diğer iki sekmede sorgu çalıştırıp bağlantı değiştirin. İki KILL de sunucuya ulaşsın, birinin yanıtı bağlantı kopmadan yolda kalsın.
- **Ne sıklıkla** — Uzak sunucuda birden fazla sorgu kapatılırken ağ tek bir iptal yanıtını geciktirirse yaşanabilir.
- **Doğrulama** — `my_close_wait` testinde bir KILL yanıtını tuttum. `ee28dc9` öncesinde kapanış 1,11 saniyede bitti. Şimdi iki betik de 3 ms içinde bittiği hâlde 4,2 saniye sonra kapanış sürüyordu. Ayrı oturum `FOR UPDATE NOWAIT` ile 3572 aldı. Yanıtı bırakınca kapanış bitti ve kilit kalktı.
- **Neden** — Bir saniyelik yanıt sınırı kaldırıldı. [Girişin süresi sınırlı](core/src/mysql.rs#L534) ama [KILL yanıtının](core/src/mysql.rs#L333) süre sınırı yok. [Oturumların kapanması](core/src/mysql.rs#L2493) ve [yeni bağlantıya geçiş](ui/app.js#L1683) bu [yanıtı bekliyor](ui/app.js#L1808).
- **Düzeltme** — Kapanışta KILL yanıtını beklemeye süre sınırı koyun. Testte bir yanıtı hiç iletmeyin. Sorgular bittikten sonra oturumların kapandığını ve kilidin kalktığını doğrulayın.
- **Riski** — Süre sınırı yavaş girişi kesmemeli. Sunucu yanıt vermediğinde, havuz doluyken ve uygulamanın üç saniyelik çıkışında da sınayın.

### 5. SQL sekmesi · Açık işlemde çalışan bir sorgu diğer sekmelerin uyarısını da kaldırıyor

- **Nasıl oluşur** — Bir sekmede `BEGIN` çalıştırın. İkincide otomatik kaydedilen bir UPDATE sürerken ilkinde uzun bir sorgu başlatın. Pencereyi veya bağlantıyı kapatmayı deneyin.
- **Ne sıklıkla** — Önceki çalıştırmadan açık işlemi kalan bir sekme sorgu çalıştırırken her kapanış sorusunda görülüyor.
- **Doğrulama** — Node’da `QueryTab.run`, `confirmClose`, `onWindowClose` ve `confirmLeave` ile soru metinlerini aldım. İlk sekme boşta iken UPDATE için “may still finish and be saved” yazdı. İlk sekme de çalışınca “Stop 2 running queries?” altında “is stopped” çıktı. İlk sekmeyi tek başına kapatırken de “The query is stopped” yazdı.
- **Neden** — [Tek sekme sorusu](ui/query-tab.js#L526) [eski kesin ifadeyi](ui/query-tab.js#L77) seçiyor. [Toplu soruda](ui/app.js#L1393) tek bir sekme bu ifadeyi hepsi için seçtiriyor. İki metin de yalnız daha önce bitmiş işlemleri istisna tutuyor.
- **Düzeltme** — Başlamış bir deyimin hâlâ kaydedilebileceğini her iki soruda da söyleyin. Kapanışta açık kalan işlemin geri alınacağını ayrıca belirtin. Tek sekme ve karma sekme sorularını sınayın.
- **Riski** — Yanıtı beklenen COMMIT veya Save ile boşta duran sekmenin açık işlemi birbirine karışmamalı.

## Doğrulama kapsamı

- MySQL 8.4.11 (3307) ve PostgreSQL 18.7 (5433) üzerinde geçici `ozden-db-core` testleri kullandım. Yerel aracıyla yalnız kendi isteklerimin sırasını izleyip yanıtları geciktirdim. Her P0 yolunu Stop, sekme kapanışı ve bağlantı kapanışıyla, `ee28dc9` öncesinde ve sonrasında denedim.
- MySQL’de havuz doluyken Stop çalıştı ve geç gelen iptalde 1094 başarı sayıldı. Sıradaki beşinci sayfanın okunması iki sürümde de kapanışı 5 saniye bekletti. Bu eski okuma davranışını gerileme saymadım.
- PostgreSQL’de oturum açılırken kapanışı, tek sekmenin iptalini ve diğer sekmenin açık işleminin kapanışta geri alınmasını sınadım.
- Arayüzü Node’da `ui/app.js` ve `ui/query-tab.js` ile denedim. Gerçek pencereyi açmadım. MariaDB ve Windows’ta çalıştırmadım. Sunucunun çalıştırmaya başladığı deyimin sonradan bitmesini bulgu saymadım.
