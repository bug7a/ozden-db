# Ozden DB hata raporu

2026-12-15 · Sürüm 0.4.5 ve sonrası · 30. tur · `2d80618`

**Durum (15 Aralık 2026):** bulgu `2d80618`'in gerilemesiydi; düzeltilmedi, `2d80618` geri alındı (Buğra'nın kararı): MySQL'in `KILL QUERY`'si bağlantıda o an çalışan deyimi durdurduğu için yeniden gönderilen geç bir KILL sonraki betiği kesebiliyordu. Stop yine `41351ce`'deki gibi KILL'in cevabını en çok 1 s bekler, cevap gelmezse yeniden göndermez; 29. turun bulgusu bilinen sınır oldu. Ne yapıldığı: [plan.md](plan.md), "Veri kaybettiren hatalar", 30. tur.

MySQL’de Stop ve durdurulan sorgu yanıt verdikten sonra bile ikinci KILL aynı sekmenin yeni betiğini kesebiliyor. Aynı gecikmelerle commit öncesinde iki stok güncellemesi de kaydedildi. `2d80618` ile yalnız ilki kaydedildi.

## P0 — İlk düzeltilmesi gerekenler

### 1. MySQL · Önceki Stop yeni betiğin ikinci güncellemesini kesiyor

- **Nasıl oluşur** — Uzun bir sorguyu durdurun. Durduğunu görünce aynı sekmede otomatik kaydetme açıkken bir depodan 5 düşen, diğerine 5 ekleyen iki UPDATE çalıştırın. İlk değişiklik kaydedildikten sonra eski sorgunun ikinci KILL’i eklemeyi keserse toplam stok 5 eksik kalır.
- **Ne sıklıkla** — Bağlantının aksadığı sırada sorguyu durdurup hemen başka bir betik çalıştıran kullanıcı, ikinci KILL gecikirse bunu yaşayabilir.
- **Doğrulama** — Geçici `ozden-db-core` testi `following_both_answers` ile ilk KILL yanıtını 2,5 s, kesilen sorgunun sonucunu 2,8 s, ikinci KILL’in gidişini 1,25 s geciktirdim. Sorgunun sonucundan 600 ms sonra yeni betiği başlattım. Stop da `Ok(true)` dönmüştü. İkinci UPDATE’i `SLEEP(1.1)` ile uzattım. `2d80618^` ile üç denemede de tek KILL gitti ve ayrı oturumda `[5, 25]` okudum. `2d80618` ile üçünde de ikinci UPDATE 1317 hatası verdi ve stoklar `[5, 20]` kaldı.
- **Neden** — İlk KILL sorguyu durduruyor. Sonuç hâlâ yoldayken [sürücü sorguyu çalışıyor sayıp](core/src/grid.rs#L105) [ikinci KILL’i gönderiyor](core/src/mysql.rs#L361). [Yanıt süresi dolsa da](core/src/mysql.rs#L363) [Stop `true` dönüyor](core/src/mysql.rs#L2553). [Yeni betik aynı bağlantıyı kullanıyor](core/src/mysql.rs#L2393). KILL sunucuya ulaştığında o anda çalışan deyimi kesiyor.
- **Düzeltme** — [100 ms bekledikten](core/src/grid.rs#L109) sonra süre bittiyse yeni KILL göndermeyin. Yoldaki KILL sonuçlanana kadar aynı oturumda yeni iş başlatmayın. Süre dolarsa o oturumu kullanım dışı bırakıp kullanıcıya nedenini bildirin. Testte Stop döndükten sonra ulaşan KILL yeni betiği kesmemeli ve stoklar `[5, 25]` olmalı.
- **Riski** — Oturumu kapatmak açık işlemi geri alabilir ve geçici tabloları silebilir. Yanıt hiç gelmediğinde yeni sorgunun ve bağlantı değişiminin süresiz beklemediğini, yeniden bağlantı kurulamazsa açık işlemin durumunun doğru bildirildiğini sınayın.

## Doğrulama kapsamı

- MySQL 8.4.11 (3307) üzerinde geçici `ozden-db-core` testleri çalıştırdım. Gecikmeleri yerel bağlantıda oluşturdum. `timed_out_retry` testinde ilk KILL yanıtı 2,95 s gecikti. İkinci KILL ilkinden 3,059 s sonra yola çıktı. Stop 3,061 s sürdü. İki yanıtı da bekleyip başlattığım betikte ikinci UPDATE satır kilidini beklerken kesildi. Commit öncesinde ikisi de tamamlandı.
- Büyük UPDATE’in üçte biri iletilmişken Stop’a basmayı ve sekmeyi kapatmayı sınadım. İlk KILL yanıtı 1,17 ve 1,42 s geciktiğinde ikinci KILL, iki iptal erken ulaştığında üçüncüsü yazmayı durdurdu. İlk bağlantı açılırken Stop, KILL göndermeden ilk UPDATE’i engelledi.
- KILL yanıtını 6 s tuttum. Stop ve sekme kapanışı yaklaşık 3 s sürdü. [İptal bağlantısının açılışı](core/src/mysql.rs#L2545) bu süreye ekleniyor. Girişi 630 ms geciktirince Stop 3,64 s sürdü. Bağlantı kapanışı, Stop sürerken de yaklaşık 1 s içinde bitti ve satır kilidi kalktı.
- Node’da `ui/query-tab.js` ve `ui/app.js` ile sorgu sonucu gelince Stop hâlâ beklerken Run’ın açıldığını ve bağlantı değişiminde sayfanın tek kapanış çağrısını beklediğini doğruladım. Gerçek pencereyi açmadım. MariaDB ve Windows’ta denemedim.
