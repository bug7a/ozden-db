# Ozden DB hata raporu

2026-12-15 · Sürüm 0.4.5 ve sonrası · 29. tur · `41351ce` ve `fbe0ab7`

**Durum (15 Aralık 2026):** bulgu `41351ce`'nin gerilemesiydi; doğrulandı (önce burada kırmızı testle) ve düzeltildi (`2d80618`): Stop düğmesi KILL'in cevabını bekler ve sorgu sürdükçe yeniden gönderir, toplam 3 s; kapanış 1 s'lik sınırını korur. Ne yapıldığı: [plan.md](plan.md), "Veri kaybettiren hatalar", 29. tur.

MySQL’de Stop isteği, UPDATE’in son baytından önce sunucuya ulaşabiliyor. İlk iptalin yanıtı bir saniyeden fazla gecikince `41351ce` sonrasında sürücü ikinci iptali göndermiyor. Böylece Stop anında henüz başlamamış UPDATE sonradan çalışıp kaydedilebiliyor.

## P0 — İlk düzeltilmesi gerekenler

### 1. MySQL · Aktarım sırasında durdurulan UPDATE sonradan kaydediliyor

- **Nasıl oluşur** — Otomatik kaydetme açıkken uzun bir `WHERE id IN (…)` listesiyle UPDATE çalıştırın. Liste hâlâ gönderilirken Stop’a basın. Sunucu henüz UPDATE’i almayı bitirmediği için ilk KILL boşa gider. KILL yanıtı yolda bir saniyeden fazla kalırsa güncelleme sonuna kadar çalışır.
- **Ne sıklıkla** — Uzak sunucuda büyük ve uzun süren bir güncellemeyi hemen durdururken iptal yanıtı da gecikirse yaşanabilir.
- **Doğrulama** — Geçici `ozden-db-core` testi `partial_upload` ile 30 bin kimlik içeren UPDATE paketinin ilk 16 baytını ilettim. MySQL ilk KILL’i yanıtladıktan sonra kalanını gönderdim. Güncellemeyi `SLEEP(2.2)` ile uzattım. KILL yanıtını 1,1 saniye geciktirince `41351ce` öncesinde üç denemede de ikinci KILL gitti ve değer 10 kaldı. Şimdi üçünde de tek KILL gitti ve ayrı oturumda 12 okudum. 900 ms’de iki sürüm de değeri 10’da tuttu. Betiğin ikinci UPDATE’i hiç çalışmadı.
- **Neden** — [Bir saniyelik süre dolunca](core/src/mysql.rs#L337) sürücü [aynı sorgunun hâlâ çalışıp çalışmadığını denetlemeden](core/src/grid.rs#L102) dönüyor. [İstek kabul edildiği için](core/src/mysql.rs#L2519) [sekme yeniden sormuyor](ui/query-tab.js#L446).
- **Düzeltme** — Kullanıcı Stop’a bastığında aynı sorgu sürüyorsa ilk KILL yanıtını [üç saniyelik toplam süreyi](docs/api.md#L518) aşmadan bekleyin. Yanıt gelince [iptal döngüsü](core/src/mysql.rs#L350) devam edebilsin. Testte 900 ve 1100 ms’de değer 10 kalmalı.
- **Riski** — Yanıt hiç gelmezse Stop süresiz beklememeli. Bağlantı kapanırken bir saniyelik sınır korunmalı ve geciken iptal aynı sekmenin yeni sorgusunu kesmemeli.

## Doğrulama kapsamı

- MySQL 8.4.11 (3307) ve PostgreSQL 18.7 (5433) üzerinde geçici `ozden-db-core` testleri çalıştırdım. İki motorda da yedi deyim yedi sonuç verdi. Yazılan değerleri ayrı oturumdan okudum. MySQL’de SQL modunu ve FLOAT’ı, PostgreSQL’de RETURNING’i, başarılı ve başarısız COMMIT’i sınadım.
- SQL modu, deyim hazırlığı ve PostgreSQL’in SAVEPOINT ile RELEASE yanıtlarını geciktirdim. Stop, sekme ve bağlantı kapanışında sonraki yazma çalışmadı. Hazırlanmış deyim açık kalmadı. Çalışan sorguyu kesen KILL’in yanıtı 3,1 saniye geciktiğinde kapanış yaklaşık 1 saniyede bitti ve kilit kalktı.
- Node’da `ui/query-tab.js` ve `ui/app.js` ile tek ve çok sekmeli kapanış sorularını, açık işlemi, bekleyen COMMIT ve Save’i birlikte sınadım. Stop isteği `true` döndüğünde sekme, sorgunun kendi yanıtı gelene kadar çalışıyor göründü.
- Gecikmeleri yerel test bağlantısında oluşturdum. Gerçek pencereyi açmadım. MariaDB ve Windows’ta denemedim.
