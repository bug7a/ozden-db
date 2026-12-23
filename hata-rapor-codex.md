# Ozden DB hata raporu

2026-12-23 · Sürüm v0.4.6 sonrası, v0.4.7 adayı · 31. tur · `v0.4.6..a4af52f`

Bu düzeltmelerin hiçbiri yeni bir şey bozmamış ve P0 yok. Bir P1 var: `aff3cc9`'un kapattığı "UPDATE iki kez çalıştı" ailesinden bir yol açık kalmış. ⌘↵ / Ctrl+Enter yarım saniyeden uzun basılı tutulursa aynı ifade art arda çalışıyor. Bu, v0.4.6'da da vardı; bu turun gerilemesi değil, düzeltmesi tek satır.

**Durum (23 Aralık 2026):** düzeltildi (`aaa181f`): basılı tuşun tekrarları sorguyu çalıştırmaz, editöre de bir şey yazmaz; pencere kontrolünde bir adımı var. Turu düzeltmeleri yazmamış bağımsız bir Claude ajanı yaptı (Codex'in `gpt-6.3-astra`'sı bu hesapta artık çalışmıyor). Ne yapıldığı: [plan.md](plan.md), "Veri kaybettiren hatalar", 31. tur.

## P1 — Sonraki sürümden önce düzeltilmesi gerekenler

### 1. SQL sekmesi · Basılı tutulan ⌘↵ aynı UPDATE'i ya da INSERT'i birkaç kez çalıştırıyor

- **Nasıl oluşur** — SQL sekmesine `UPDATE stock SET qty = qty - 5 WHERE id = 1` yazın ve ⌘↵'a basıp tuşu yarım saniyeden biraz uzun tutun. Sistem tuşu tekrarlar, biten her çalıştırmanın ardından gelen tekrar ifadeyi yeniden çalıştırır. Sekme yalnız son çalıştırmayı gösterir: "1 row changed".
- **Ne sıklıkla** — Seyrek: normal bir basış (150 ms) bir kez çalışır; tuşun sistemin tekrar süresinden (genelde 0,4 - 0,5 s) uzun basılı kalması gerekir. Olduğunda kullanıcıya hiçbir şey söylenmez.
- **Doğrulama** — Yalnız arayüzde: uygulamanın kendi sayfasını (`ui/` dosyaları, kit ile) Node'da küçük bir DOM taklidiyle çalıştırdım. Tuşu, ilk basıştan 500 ms sonra 33 ms'de bir `repeat: true` olan `keydown`'larla verdim; `run_query`'yi MySQL 8.4.11'de (3307) kendi veritabanıma gönderdim. 150 ms: 1 çalıştırma. 700 ms: UPDATE 6 kez (`qty` 95 → 65), INSERT 3 kez. 1000 ms: UPDATE 13 kez (65 → 0), INSERT 15 kez (4 → 19 satır). v0.4.6'nın sayfası da 700 ms'de 5'er kez çalıştırdı. Gerçek pencerede denemedim.
- **Neden** — [`onShortcutKey`](ui/app.js#L2052) Enter'ın tekrarına bakmıyor. [`QueryTab.run`](ui/query-tab.js#L375) yalnız sürmekte olan bir çalıştırmayı reddediyor; kısa bir ifade iki tekrar arasında bitiyor. Değer penceresindeki aynı tuş [tekrarı atlıyor](ui/value-dialog.js#L112), kit'in düğmeleri de.
- **Düzeltme** — `onShortcutKey`'de `if (!event.repeat) runActiveQuery();`. `preventDefault` ve `stopPropagation` tekrarda da kalmalı, yoksa basılı tuş editöre satır yazar. Geçici bir kopyada denedim: 1000 ms basılı tutunca UPDATE de INSERT de bir kez çalıştı. Test: `repeat: true` olan ⌘↵ `run_query` göndermemeli ve metni değiştirmemeli, ardından gelen ayrı bir basış çalıştırmalı.
- **Riski** — Çok küçük: yeni bir bekleme, bağlantı ya da dosya yok. Bul ve değiştir çubuğundaki ⌘↵ bu satırdan önce ayrılıyor, etkilenmez. Windows'ta Ctrl+Enter ayrıca denenmeli.

## Doğrulama kapsamı

- **`aff3cc9`**: Sayfayı Node'da aynı DOM taklidiyle oynattım. "Change every row?" altında ikinci ⌘↵, F5, ⌘T ve ⌘, bir şey yapmıyor; "evet"ten sonra gelen tuşlar ikinci kez çalıştırmıyor; pencere kapanınca kısayollar geri geliyor. Değer penceresi (metin, JSON, JSON tablosu), New table, New connection, bağlantı düzenleme, yeni veritabanı ve ad değiştirme: değişmemişse Escape kapatıyor, yazılmışsa soruyor, "hayır" metni koruyor, "evet" kapatıyor. JSON tablosunda yazılmakta olan hücre ⌘↵ ile uygulanıyor. Satırları gelmeyen tabloda Export yok, gelende var.
- Çalıştırarak gördüğüm ama hata saymadığım bir durum: JSON tablosunda sütun adı değiştirilirken (Rename alanı) Enter yerine doğrudan ⌘↵'a basılırsa pencere yeni ad yazılmadan kapanıyor (fareyle Apply'da yazılıyor). Çok seyrek, veritabanına yanlış bir şey yazılmıyor.
- Filtre penceresi Escape'te sormadan kapanır (koddan okudum); giden yalnız bir koşuldur, veri değil.
- **`408f6c6`**: Yanıtı kaybolan COMMIT sonraki mesajla alt çubuktan gidiyor ama sekmenin sonucunda kalıyor. Açılmayan bağlantının hatası sonraki mesajdan ve Refresh'ten sonra geri geliyor. Reddedilen Save'in değişiklikleri tabloda işaretli kalıyor (koddan). Yapılmamış bir iş yapılmış görünmüyor.
- **`a4af52f`**: MySQL 8.4.11'de tırnaksız yazılan 480'den çok anahtar sözcüğü ve adı 14 ayrı yerde (SELECT, WHERE, GROUP BY, UPDATE, INSERT, FROM, JOIN, takma ad) sunucuya sordum. Sıradan bir adı bozan yok; yalnız `_utf8mb4` gibi karakter kümesi adları ve tek başına `sql_no_cache` / `sql_buffer_result` açık bir hata veriyor. PostgreSQL 18.7'de `quote_ident`'li sorguyu büyük harfli, boşluklu, tırnaklı ve Türkçe harfli adlarla çalıştırdım. SQLite testi ve `name_sql` birim testleri geçti. Editörde yarım tırnak, kapalı tırnak, `tablo.` sonrası ve tam yazılmış `ORDER` doğru yazıldı.
- **`db48d70`, `444c165`**: Yalnız uygulamanın kullandığı yerler: bul çubuğundaki Enter, ⌘↵ ve Escape değer penceresini kapatmıyor, sorgu çalıştırmıyor. ⇧Tab ve ⌘/ kodunu yalnız okudum.
- Bakamadıklarım: gerçek pencere (WebKit, WebView2), Windows, MySQL 8.0, MariaDB ve PostgreSQL 14 (bu bilgisayarda açık değiller), ızgarada ok tuşları ve yapıştırma.
