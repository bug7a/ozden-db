# Ozden DB hata raporu

2026-12-15 · Sürüm 0.4.5 ve sonrası · 25. tur · `4af8d98` üzerinde `37c8d92`, `24f7dca`, `23883e7`

**Durum (15 Aralık 2026):** iki bulgu da `37c8d92`'nin gerilemesiydi. Düzeltilmedi, düzenek kaldırıldı (Buğra: "1A yap"): MySQL ve MariaDB'de kapanışta sıra yok, iptaller hemen ve birlikte gider; sıra yalnız PostgreSQL'de. Ne yapıldığı: [plan.md](plan.md), "Veri kaybettiren hatalar", 25. tur.

MySQL 8'de kilit listesinin yanıtı gecikince kapanışta bekleyen DELETE satırı silebiliyor. Kaybı ayrı bağlantıdan doğruladım.

## P0 — İlk düzeltilmesi gerekenler

### 1. MySQL 8 · Kilit listesi gecikince kapanışta satır siliniyor

- **Nasıl oluşur** — Bir SQL sekmesinde 1 numaralı satırı uzun bir UPDATE ile kilitleyin. İkincide aynı satırı silin. DELETE beklerken bağlantıyı kapatın. Kilit listesinin cevabı yarım saniyeyi aşarsa UPDATE önce durabiliyor ve DELETE kaydediliyor.
- **Ne sıklıkla** — İki sekme aynı satırda takılmışken bağlantı değiştiren kullanıcı, o sırada sunucu ya da ağ kısa süre yavaşlarsa bu kaybı yaşayabilir.
- **Doğrulama** — Geçici `ozden-db-core` testi `codex25::close_case` ile MySQL 8.4.11'de `UPDATE orders SET qty=99+SLEEP(5) WHERE id=1` çalıştırdım. Diğer sekmenin DELETE'inin bu kilidi beklediğini sunucudan gördüm. Yalnız kilit listesinin cevabını 620 ms geciktirdim. İki KILL aynı bağlantıdan gitti. UPDATE'in önce durduğu **5 denemenin 4'ünde** başka bağlantıdan yalnız 2 numaralı satırı okuyabildim. Aynı denemede `37c8d92` öncesinde (`e5a2a81`) kayıp 0/5 oldu.
- **Neden** — [500 ms sınırı](core/src/grid.rs#L40) dolunca [kilit listesi boş sayılıyor ve sorunun bağlantısı bırakılıyor](core/src/mysql.rs#L441). [İptaller](core/src/grid.rs#L142) kalan tek bağlantıdan [sırayla gidiyor](core/src/mysql.rs#L235). İlkini kilit ilişkisi yerine anahtarların sırası belirliyor.
- **Düzeltme** — Giriş kısa sürdüyse üç saniyelik çıkış süresinden kilit bilgisine daha fazla pay verin. Testte yanıt 620 ms sürse de önce DELETE durmalı ve iki satır da kalmalı.
- **Riski** — Yanıt hiç gelmezse KILL için süre kalmayabilir. Tek boş bağlantı, yavaş giriş ve tek sekmeyle çıkışı da sınayın.

### 2. MySQL 8 · Tek boş bağlantı varken iki bağımsız güncellemeden biri durmuyor

- **Nasıl oluşur** — Sunucu bir bağlantı daha kabul edebiliyorken iki sekmede farklı satırları güncelleyin. İki UPDATE de sürerken bağlantıyı kapatın. Kilit sorgusu zaman aşımına uğrarsa iptallerden biri sunucuya ulaşmayabiliyor.
- **Ne sıklıkla** — Bağlantı kotasına yaklaşmış, yoğun bir sunucuda uzun işlemleri birlikte durdururken satırlar birbirini beklemese bile görülebilir.
- **Doğrulama** — MySQL 8.4.11'de `close_case` ile iki satırda dört saniyelik UPDATE çalıştırdım. Test aracısı tek yeni bağlantıya izin verdi ve kilit cevabını 620 ms geciktirdi. Dört giriş denemesinden yalnız bir KILL çıktı. Kapanış 3,85 saniye sürdü. Ayrı bağlantıdan okuduğum ikinci miktar **6 yerine 99** oldu.
- **Neden** — [Süre dolunca tek ortak bağlantı bırakılıyor](core/src/mysql.rs#L445). [Ortak bağlantı kalmayınca](core/src/mysql.rs#L236) her iptal [kendi girişini yapıyor](core/src/mysql.rs#L493). İlk açılanı paylaşmıyorlar. Diğer giriş reddedilince [kapanış iptal hatasını dikkate almıyor](core/src/grid.rs#L151).
- **Düzeltme** — Yedek girişi de kapanışın ortak bağlantılarına katın. Testte bir boş yerle iki farklı sorgunun da KILL almasını ve iki değerin de değişmemesini kontrol edin.
- **Riski** — Yarım kalan cevabı taşıyan bağlantıyı yeniden kullanmayın. Sunucu hiç yer açmazsa veya bağlantının veritabanı silinmişse yedek girişlerin çıkışı uzatmadığını sınayın.
