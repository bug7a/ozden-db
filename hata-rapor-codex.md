# Ozden DB hata raporu

2026-12-15 · Sürüm 0.4.5 ve sonrası · İncelenen commit `32ad662` · 24. tur

**Durum (15 Aralık 2026):** 1. ve 2. bulgu `32ad662`'nin gerilemesiydi; doğrulandı (önce burada kırmızı testle) ve düzeltildi (`37c8d92`). 3. bulgu (kuyruktaki RENAME'in verilmemiş EXCLUSIVE kilidi) önceki sürümlerde de vardı; düzeltilmedi, bilinen sınır olarak yazıldı. Ne yapıldığı: [plan.md](plan.md), "Veri kaybettiren hatalar", 24. tur.

MySQL'de doğruladığım üç P0 bulgusundan ikisi bu değişiklikle geldi. Yavaş girişte tek sekmenin UPDATE'i çıkıştan sonra kaydedilebiliyor, bağlantı kotasına yaklaşınca da kilit bekleyen DELETE satırı silebiliyor. Tablo kilidi kuyruğundaki üçüncü kayıp yolu önceki sürümde de vardı.

## P0 — İlk düzeltilmesi gerekenler

### 1. MySQL · Tek sekmedeki UPDATE uygulama kapandıktan sonra kaydediliyor

- **Nasıl oluşur** — Yeni bağlantı açmanın yaklaşık iki saniye sürdüğü bir sunucuda uzun bir UPDATE çalıştırın. Tek SQL sekmesi açıkken uygulamadan çıkın ve sorguyu durdurmayı onaylayın.
- **Ne sıklıkla** — Yeni bağlantıların yavaş açıldığı bir sunucuda kullanıcı uzun bir sorguyu uygulamadan çıkarak durdurduğunda iki giriş denemesi çıkış süresini tüketebiliyor.
- **Doğrulama** — `mysql_exit` testinde sürücüyü ayrı bir süreçte çalıştırdım. Yalnız kapanışta açılan bağlantıları 1,65 saniye geciktirdim. Dört saniyelik `UPDATE orders SET qty=99+SLEEP(4) WHERE id=1` sürerken `close()` için üç saniye verip süreci sonlandırdım. Hiç KILL gitmedi. Başka bağlantıdan okuduğum miktar çıkış anında **4**, 1,5 saniye sonra **99** idi. Önceki sürümde kapanış, yeni sürümde Durdur ve tek sekmeyi kapatma yaklaşık 1,76 saniyede sorguyu kesti. Değer 4 kaldı.
- **Neden** — Tek sorguda [kilit listesi sorulmuyor](core/src/mysql.rs#L362) ama [iptal bağlantısının açılması](core/src/mysql.rs#L390) yine 1,5 saniyede kesiliyor. [İkinci deneme](core/src/mysql.rs#L413) tamamlanmadan [uygulamanın üç saniyesi](src-tauri/src/connections.rs#L34) doluyor.
- **Düzeltme** — Tek sorguda [Durdur yolunu](core/src/mysql.rs#L2564) kullanın. Birden çok sorguda da kilit listesinin süresi dolunca başlamış girişleri koruyun. Testte KILL üç saniye içinde ulaşmalı, süreç çıktıktan sonra değer değişmemeli.
- **Riski** — Sunucuya ulaşılamazsa bağlantı değiştirme uzayabilir. Uygulamanın çıkış süresini, giriş sırasında biten sorguları ve iki sekmenin iptal sırasını ayrıca sınayın.

### 2. MySQL · Bağlantı kotasına yaklaşınca kilit bekleyen DELETE kapanışta satırı siliyor

- **Nasıl oluşur** — İlk sekmede 1 numaralı satırı uzun bir UPDATE ile kilitleyin. İkincide `DELETE FROM orders WHERE id=1` gönderin. Sunucu iki yeni bağlantı daha kabul edebiliyorken bağlantıyı kapatın. İki KILL bağlantısı da kilit sorgusundan önce açılır ve UPDATE önce durursa satır siliniyor.
- **Ne sıklıkla** — Paylaşımlı sunucuda iki sekme aynı satırda takılmışken kullanıcı bağlantı değiştirirse sonuç son iki boş yeri hangi bağlantıların aldığına bağlı.
- **Doğrulama** — `quota_fair` testinde yerel aracı beş bağlantıdan sonra MySQL 1040 hatası döndürdü. Üç bağlantı zaten açıktı. Her girişe ve her KILL'e bağımsız 0–12 ms gecikme verdim. **24 denemenin 2'sinde** satır silindi. İki kayıpta da sunucuya iki KILL ulaştı, kilit sorgusu hiç gitmedi. Önceki sürümde kayıp 0/24. Aynı kotayla yalnız girişleri 0–12 ms ve DELETE iptalini 15 ms geciktirdiğim ikinci testte kayıp 5/15, önceki sürümde 0/15 oldu.
- **Neden** — [Kapanış](core/src/mysql.rs#L2572) iki [KILL bağlantısını](core/src/mysql.rs#L388) ve kilit sorgusunun bağlantısını birlikte açıyor. [Kilit sorgusu bağlantı bulamazsa](core/src/mysql.rs#L371) hazır bağlantılar kullanılmıyor. Bekleme listesi boş dönüyor ve [iki iptal birlikte gidiyor](core/src/grid.rs#L143).
- **Düzeltme** — Kilitleri açılan ilk bağlantıdan sorun, sonra onu da iptalde kullanın. İki boş yerle giriş sırası ne olursa olsun bekleyen DELETE önce durmalı ve satır kalmalı.
- **Riski** — Kilit sorgusu gecikirse iptallere az zaman kalabilir. Tek boş yerle, okuma izni olmadan ve uzak sunucuda üç saniyelik çıkış sınırını sınayın.

### 3. MySQL · Tabloya yeni ad verilmesini bekleyen DELETE kapanışta satırı siliyor

- **Nasıl oluşur** — Aynı bağlantının ilk sekmesinde `START TRANSACTION; SELECT * FROM orders` çalıştırıp işlemi açık bırakın. İkincide `RENAME TABLE orders TO archived`, o beklerken üçüncüde `DELETE FROM orders WHERE id=1` çalıştırın. Bağlantıyı kapatın. Ad değişikliği önce durursa tablo eski adını koruyor ama 1 numaralı satır gidiyor.
- **Ne sıklıkla** — Açık bir işlem ad değişikliğini bekletirken aynı tablodan satır silmeye çalışıp takılan sekmeleri birlikte kapatan kullanıcı bu kaybı yaşayabilir.
- **Doğrulama** — `local_queue` testinde kapanıştan önce iki isteğin de `PENDING` olduğunu sunucudan doğruladım. Ek gecikme olmadan 20 denemede kayıp olmadı. DELETE'in iptali 10 ms gecikince **5 denemenin 5'inde** satır silindi. Betiğin sonraki UPDATE'i çalışmadı. 25 ms gecikmeyle önceki sürümde de aynı kaybı gördüm.
- **Neden** — [Tablo kilidi sorgusu](core/src/mysql.rs#L120) bekleyenleri yalnız `GRANTED` kilitlerle eşliyor. İlk sekmenin okuma kilidi silmeye izin veriyor. Silmeyi bekleten, sıradaki ad değişikliğinin henüz verilmemiş `EXCLUSIVE` kilidi. [İptal sırası](core/src/grid.rs#L143) bu bağı görmüyor. Ad değişikliği kuyruktan çıkınca DELETE çalışıyor.
- **Düzeltme** — Bekleyen bir `EXCLUSIVE` isteğini iptal etmeden önce, o istek yüzünden bekleyen yazmaları durdurun. Üç sekmeli testte DELETE'in iptali geç ulaşsa da iki satır ve tablo adı korunmalı.
- **Riski** — Bütün bekleyenleri birbirine bağlamak döngü yaratabilir. Aynı tabloya bağımsız yazmaları, `ALTER TABLE` ile beklemeyi ve [bir saniyelik sınırı](core/src/grid.rs#L158) ayrıca sınayın.

## Doğrulama kapsamı

- Geçici `ozden-db-core` testlerini MySQL 8.4.11 (3307) ve PostgreSQL (5433) üzerinde çalıştırdım. Satırları ayrı bağlantıdan okudum. Üç bulguyu da `32ad662` öncesindeki `f838c47` ile karşılaştırdım. Gecikme, kota ve izin hatasını yalnız test trafiğinde canlandırdım.
- MySQL'de boşta, tek sorguyla, iki bağımsız sorguyla ve salt okunur bağlantıyla kapanışı denedim. Kilit sorgusuna 1142 hatası döndüğünde de iki bağımsız sorgu durdu. Sunucuda açık test bağlantısı kalmadı. Kilit sorgusu sürerken işlerden biri bittiğinde kullanılmayan KILL bağlantısı da kapandı. Durdur ve tek sekme kapatma diğer sekmeyi kesmedi. Satır kilidi denemesinde 80 ve 200 ms gidiş dönüşte iki satır da korundu.
- PostgreSQL'de tek sekme ve salt okunur bağlantı kapandı. Kilit sorgusunu 850 ms geciktirince iki satır da kaldı. İki bağımsız sorguda 1,5 saniyelik sınır dolunca iki iptal de gitti ve kapanış 1,60 saniye sürdü.
- MariaDB ve MySQL 5.7 yollarını yalnız koddan inceledim. Gerçek kısıtlı hesap, TLS, SSH ve uygulama penceresiyle denemedim.
