# Ozden DB hata raporu

2026-12-15 · Sürüm 0.4.5 ve sonrası · 27. tur · İncelenen commit `6287e46`

**Durum (15 Aralık 2026):** bulgu doğrulandı (önce burada kırmızı testle) ve düzeltildi (`b1292bc`): kuyruk yolda olan KILL'leri de sayar, iş bitmeden bağlantı çıkmaz, geri dönen KILL başka bir bağlantıdan gider. Ne yapıldığı: [plan.md](plan.md), "Veri kaybettiren hatalar", 27. tur.

MySQL 8.4.11’de bir iptal bağlantısı kopunca diğer bağlantı hâlâ açıkken bir UPDATE kaydedildi. İki sekme farklı satırlara yazıyordu ve sunucu iki iptal bağlantısını da kabul etti.

## P0 — İlk düzeltilmesi gerekenler

### 1. MySQL · Kapanışta kuyruğa geri dönen iptal gönderilmiyor ve bir satır değişiyor

- **Nasıl oluşur** — Otomatik kaydetme açıkken iki sekmede farklı satırları güncelleyin. İkisi de çalışırken bağlantıyı kapatıp durdurmayı onaylayın. İptal bağlantılarından biri KILL’i sunucuya ulaştıramadan koparsa ve diğeri bu sırada kendi iptalini tamamladıysa bir UPDATE devam edip kaydediliyor.
- **Ne sıklıkla** — Uzak sunucuda birden fazla sorguyu birlikte durdururken iptal bağlantılarından biri gönderim sırasında koparsa yaşanabilir.
- **Doğrulama** — Geçici `ozden-db-core` testi `returned_after_empty` ile iki UPDATE’i 950 ms sürdürecek şekilde çalıştırdım. İlk KILL’i iletmeden bağlantısını 45 ms sonra kestim. İlk denemede diğer bağlantı 15. ms’de yanıt aldı, kopma 50. ms’de belli oldu, sağlam bağlantı 117. ms’de ikinci KILL’i göndermeden kapandı. Üç denemenin üçünde de ayrı oturumdan okuduğum 5 ve 6 değerlerinden biri 99 oldu. Kopmayı ikinci girişten önceye alınca iki değer de korundu.
- **Neden** — [Gönderim döngüsü](core/src/mysql.rs#L369) kuyruğu boş görünce bitiyor. [Hata alan bağlantı](core/src/mysql.rs#L375) işi geri koyuyor. Sağlam bağlantı ise [yalnız kendi başarılı gönderimlerini kontrol ediyor](core/src/mysql.rs#L384). [Tüm bağlantılar bitince](core/src/mysql.rs#L397) kuyrukta iş kalsa da kapanış oturumları beklemeye geçiyor.
- **Düzeltme** — Henüz yanıtı gelmemiş gönderimleri sayın. Kuyruk boşken bunlardan biri hata verirse açık bir bağlantı geri dönen işi hemen alabilsin. Testte kopmayı diğer KILL’in yanıtından sonraya koyun ve iki satırın da korunduğunu doğrulayın.
- **Riski** — Tüm bağlantılar koparsa veya sunucu yanıt vermezse kapanış süresiz beklememeli. Tek boş bağlantı, geç açılan ikinci giriş ve uygulamanın üç saniyelik çıkış süresi MySQL ve MariaDB’de yeniden sınanmalı.

## Doğrulama kapsamı

- MySQL 8.4.11’de yerel bir aracıyla yalnız denemeye ait bağlantıların zamanlamasını değiştirdim. Sonucu ayrı bir oturumdan okudum.
