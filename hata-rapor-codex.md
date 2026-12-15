# Ozden DB hata raporu

2026-12-15 · Sürüm 0.4.5 ve sonrası · İncelenen commit `daec41c` · 22. tur (`deac503..daec41c`)

**Durum (15 Aralık 2026):** bulgu doğrulandı (önce burada kırmızı bir denemeyle) ve düzeltildi (`c01f51c`). Tur OpenAI'nin siber filtresine takılıp kesildi: "Doğrulama kapsamı" yazılmadı, kapsamın kalanına 23. tur bakar. Ne yapıldığı: [plan.md](plan.md), "Veri kaybettiren hatalar", 22. tur.

Bağlantı değiştirirken kilit bekleyen bir DELETE, kullanıcı durdurmayı onayladıktan sonra kalıcı olabiliyor. PostgreSQL ve MySQL’de aynı işlemi doğrudan sürücü kapanışıyla sınadığımda satır korundu.

## P0 — İlk düzeltilmesi gerekenler

### 1. PostgreSQL ve MySQL · Bağlantı değiştirirken durdurulan DELETE satırı silebiliyor

- **Nasıl oluşur** — `t(id INT PRIMARY KEY, n INT)` tablosunda (1,0) ve (2,0) olsun. İlk SQL sekmesinde 1’i değiştiren uzun bir UPDATE başlatın. İkinci sekmede otomatik kayıt açıkken `DELETE FROM t WHERE id=1; UPDATE t SET n=2 WHERE id=2` çalıştırın. DELETE kilidi beklerken başka bir bağlantıya geçip iki sorgunun durdurulmasını onaylayın.
- **Ne sıklıkla** — Aynı satıra yazan iki sekme varken bağlantı değiştiren kullanıcı, ilk sekmenin iptali önce ulaşırsa satırı kaybedebilir.
- **Doğrulama** — Node’da gerçek `leaveOpenConnection` ve sekme işlevleri sırasıyla `save_tabs`, iki `cancel_query` ve `close_connection` çağırdı. Geçici `ozden-db-core` testinde ilk UPDATE’i PostgreSQL’de `RETURNING pg_sleep(3)`, MySQL’de `SET n=1+SLEEP(3)` ile uzattım. Ayrı oturumdan kilit bekleyişini doğrulayıp iki iptali ve kapanışı bu sırayla, birbirini bekletmeden başlattım. PostgreSQL’de 10/10, MySQL’de 3/10 denemede yalnız (2,0) kaldı. İkinci betik bir sonuç ve durdurma hatası döndürdü. Yalnız `Driver::close` çağrıldığında iki motorda da 3/3 denemede iki satır korundu.
- **Neden** — [Bağlantı kapanışı](ui/app.js#L1797) Rust’a ulaşmadan önce [sekmeleri tek tek kapatıyor](ui/app.js#L1220). [Oturum sonlandırma](ui/query-tab.js#L563) toplu kapanışı gözetiyor ama [çalışan sekmenin Stop çağrısı](ui/query-tab.js#L158) hemen gidiyor. İlk iptal kilidi bırakınca sunucu bekleyen DELETE’i tamamlayabiliyor. Sonradan çalışan [sıralama](core/src/grid.rs#L135) bu iptalleri denetleyemiyor.
- **Düzeltme** — Toplu kapanışta çalışan sekmelerin iptalini tek başına sürücüye bırakın. Testte sayfanın bağlantı değiştirme yolunu kullanın ve iki satırın da değişmeden kaldığını ayrı oturumdan okuyun.
- **Riski** — Tek sekmeyi kapatma ve Stop düğmesi hâlâ hemen çalışmalı. Bağlantı değişiminde SQLite da durmalı. Sunucu yanıt vermediğinde veya yeni bağlantı açılamadığında eski bağlantının durumu ayrıca sınanmalı.
