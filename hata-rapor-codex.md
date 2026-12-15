# Ozden DB hata raporu

2026-12-15 · Sürüm 0.4.5 ve sonrası · 26. tur · İncelenen commit `bd1556f`

**Durum (15 Aralık 2026):** bulgu `bd1556f`'nin gerilemesiydi; doğrulandı (önce burada kırmızı testle) ve düzeltildi (`6287e46`): kapanışın KILL'leri ortak bir kuyruktan gider, açılan her bağlantı bekleyen bir sonrakini gönderir; sıra yok. "Doğrulama kapsamı"ndaki gecikmeli Stop'un aynı sekmenin yeni betiğini kesmesi önceki sürümlerde de vardı. Ne yapıldığı: [plan.md](plan.md), "Veri kaybettiren hatalar", 26. tur.

MySQL 8’de bir P0 gerilemesi doğruladım. Kapanışta bir iptal bağlantısı geç açılırsa iki sorgudan biri yazmaya devam edebiliyor. Sekmeler farklı satırlarda çalışıyordu ve sunucu iki girişi de kabul etti.

## P0 — İlk düzeltilmesi gerekenler

### 1. MySQL 8 · Bağlantıyı kapatıp durdurmayı onayladıktan sonra bir satır silinebiliyor

- **Nasıl oluşur** — Başka bir oturum 1 ve 2 numaralı satırları kilitli tutsun. Otomatik kaydetme açıkken bir SQL sekmesinde 1’i, diğerinde 2’yi silin. İkisi de beklerken bağlantıyı kapatıp durdurmayı onaylayın. Dışarıdaki oturum iki iptal arasında kilitleri bırakırsa bir satır siliniyor.
- **Ne sıklıkla** — Uzak sunucuda birkaç uzun sorguyu birlikte durduran kullanıcı, iptal bağlantılarından biri diğerinden yavaş açıldığında bu kaybı yaşayabilir.
- **Doğrulama** — MySQL 8.4.11’de geçici `ozden-db-core` testi `two_deletes` ile girişleri 50 ve 1.200 ms geciktirdim. 650 ms sonra dışarıdaki oturumda ROLLBACK yaptım. Ayrı bağlantıdan **yalnız 1 ve 3 numaralı satırları** okudum. Önceki kodda (`4af8d98`) kapanış 215 ms sürdü ve üç satır da kaldı. `uneven_login` testinde kilit beklemeyen iki UPDATE 1,3 saniye sürüyordu. Girişleri 50 ve 1.900 ms geciktirince **üç denemede de** 5 veya 6 olan miktarlardan biri 99’a değişti. Önceki kod iki değeri de her seferinde korudu.
- **Neden** — [Kapanış](core/src/mysql.rs#L2492) tüm betiklere durdurma işareti koyuyor. [Her KILL kendi bağlantısını bekliyor](core/src/mysql.rs#L2483). İlk açılan bağlantı yalnız kendi sorgusunu durduruyor. [İşaret](core/src/mysql.rs#L366) betiğin sonraki deyimini engelliyor. Sunucuya ulaşmış DELETE ise kilit kalkınca çalışıyor.
- **Düzeltme** — Kilit sırasını geri getirmeden, açılan her iptal bağlantısı kendi KILL’inden sonra hâlâ giriş bekleyen bir sorgunun iptalini de üstlenebilsin. Testte her iki satır korunmalı ve tek yavaş giriş uygulamanın çıkışını üç saniyenin ötesine taşımamalı.
- **Riski** — Bir KILL’in yanıtı gecikirse diğer hazır bağlantılar onu beklememeli. Geç açılan bağlantı aynı iptali tekrarlamamalı. Sunucuya ulaşılamadığında çıkış süresini, tek sekmede Stop’u ve MariaDB’de bağlantıların kapandığını da sınayın.

## Doğrulama kapsamı

- **Uygulamadan çıkış** — `end_of_app` testinde iki UPDATE 4,2 saniyelikti. Bir girişe 50 ms, diğerine 3.600 ms gecikme verdim. [Üç saniyelik sınırda](src-tauri/src/connections.rs#L34) test süreci çıktıktan sonra sunucuda bir UPDATE hâlâ çalışıyordu ve 6’yı 99 yaptı. Önceki kod iki sorguyu 167 ms’de durdurdu.
- **Tek sekme ve havuz** — Giriş sırasında Stop, açık işlemde Stop ve sekme kapatmayla çakışan Stop’u denedim. Sunucunun 1094 yanıtını sürücü başarı saydı. Dört sayfa havuzu doldururken iki SQL sekmesiyle birlikte altı iptal girişi ikişer saniye gecikti. Kapanış 2,11 saniye sürdü. Satırlar korundu, açık bağlantı kalmadı.
- **Yanlış hedef** — `next_sql` testinde [1,8 saniye geciken Stop](core/src/mysql.rs#L2475), aynı sekmedeki yeni betiğin INSERT’ini 1317 hatasıyla kesti. Betiğin DELETE’i kaydedilmişti. Node ile [sekmenin Stop yanıtını beklemeden yeni sorguyu başlattığını](ui/query-tab.js#L406) doğruladım. Sorun `4af8d98` üzerinde de vardı, bu yüzden bu tura ait bir gerileme saymadım.
- **PostgreSQL 18.7** — Zincir halinde birbirini bekleyen üç sekmenin sorguları 149 ms’de durdu. Üçü de 57014 döndürdü, üç satır korundu. [Ortak koddaki değişiklik](core/src/grid.rs#L37) yalnız açıklama satırlarında.
- MySQL 5.7 ve MariaDB’de çalıştıramadım. Giriş gecikmelerini yerel bir aracıyla verdim. Uygulama penceresini açmadım.
