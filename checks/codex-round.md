# Hata turu: istem

Ozden DB'nin hata turlarının istemi (`plan.md`, "Daha sonra" 11: Buğra söylemeden çalıştırılmaz). `{...}` yerleri her tur
doldurulur; gerisi her turda aynı kalır. Bir turun raporu `hata-rapor-codex.md`'ye girer, her bulgu önce burada kırmızı bir
testle gösterilir, sonra düzeltilir.

**Turu kim yapar:** 2026-12-23'ten beri düzeltmeleri yazmamış bağımsız bir Claude ajanı (Buğra: "3A yap"; `gpt-6.3-astra` artık
ChatGPT hesabıyla çalışmıyor). 1. ve 2. adım aynı; 3. adımın yerine ajan aşağıdaki istemi alır: yalnız kopyanın içinde
çalışır, filtreyle ilgili satırlar onun için geçmez. Codex komutu, bir gün yeniden kullanılırsa diye duruyor.

**Nasıl çalıştırılır**

1. Reponun uzak bağlantısı olmayan bir kopyası (scratchpad'de), `hata-rapor-codex.md` boşaltılmış:
   `git clone --no-hardlinks <repo> <kopya>`, `git remote remove origin`, `: > hata-rapor-codex.md`.
2. Derleme klasörü klonla (macOS, APFS: yer kaplamaz): `cp -c -R <repo>/target/debug <kopya>/target/`, sonra
   `incremental/` ve `bundle/` silinir; testler bir kez `--no-run` ile derlenir (`-p ozden-db-core`, `-p ozden-db --bin
   ozden-db`). Diskte en az 3 GB boş yer olmalı.
3. (Yalnız Codex'le) Kopyanın içinde, aşağıdaki istem stdin'den:

```sh
codex exec --ignore-user-config -m gpt-6.3-astra -c 'model_reasoning_effort="xhigh"' --enable network_proxy \
  -c 'default_permissions="review"' -c 'permissions.review.extends=":workspace"' \
  -c 'permissions.review.network.enabled=true' -c 'permissions.review.network.mode="limited"' \
  -c 'permissions.review.network.allow_local_binding=true' \
  -c 'permissions.review.network.domains={"localhost"="allow","127.0.0.1"="allow"}' \
  -o <son-cevap.md> - < <istem.md> > <codex.log> 2>&1
```

OpenAI'nin siber filtresi bir turu kesebilir: rapor bulgular doğrulandıkça yazıldığı için kesilen turun raporu da okunur.
Tur hiç bulgu yazmadan kesildiyse bir kez yeniden çalıştırılır; yine kesilirse turu aynı istemle, düzeltmeleri yazmamış
bağımsız bir Claude ajanı yapar (filtreyle ilgili satırlar onun için geçmez; kopyanın dışına çıkmaz).

**İstem**

Görev: Ozden DB projesindeki gerçek hataları bul, doğrula ve bu klasördeki `hata-rapor-codex.md` dosyasına Türkçe bir rapor olarak yaz. Yalnız inceleme: hiçbir hatayı düzeltme, kaynak dosyaları değiştirme.

## Nerede çalışıyorsun
- Bu klasör projenin yalnız senin için yapılmış bir kopyası (main, son commit). Asıl proje klasörüne dokunma; orada başka biri çalışıyor.
- Önce `CLAUDE.md`'yi oku ("Never" bölümü her zaman geçerli), sonra `docs/api.md` ve `plan.md`. `plan.md` bilerek yapılmış seçimleri anlatır: bilerek öyle bırakılmış bir davranış hata değildir.
- `hata-rapor-codex.md` bilerek boş. Önceki {N - 1} turda bulunan hatalar düzeltildi; anlatımları ve bilerek bırakılan sınırlar `plan.md`'nin "Veri kaybettiren hatalar" maddesinde (her turun "Bilinen sınırlar" satırı da). Bunları yeniden yazma. Bir önceki turun raporu `git show {commit}:hata-rapor-codex.md`.
- `checks/random-user/` rastgele bir kullanıcıyı ızgarada oynatır (bu klasörde Chrome'suz çalışmaz), `core/tests/random_database/` rastgele bir veritabanını dosyaya yazıp geri alır, hücre kaydeder, yapıyı değiştirir, `core/tests/trigger_judge.rs` trigger'ları her yapı değişikliğiyle sunucunun kendisine sorar. Onların kapsadığını yeniden deneme, kendi yolunla ara.

## Kapsam
Yalnız gerçekten düzeltilmesi gereken hatalar: sıradan bir kullanıcının makul bir kullanımda karşılaşabileceği ve şunlardan birine yol açanlar:
- veri kaybı, yanlış satıra ya da yanlış değer yazma, verinin sessizce değişmesi;
- yapılmamış bir işi yapılmış gösterme ya da yanlış sonuç gösterme;
- çökme, donma, kaydedilmemiş değişikliğin kaybı;
- belgelenmiş bir ana özelliğin çalışmaması (bağlanma, gezinme, düzenleme, kaydetme, SQL sekmesi, dışa / içe aktarma, yapı değişikliği).

Kapsam dışı: güvenlik incelemesi (sunucu anahtarının denetimi, parola saklama: bunlara ayrıca bakılıyor), kod stili, adlandırma, yeniden düzenleme, eksik özellik, yeni özellik önerisi, test eksikliği, küçük görünüş kusurları, kuramsal ya da çok uç durumlar, başka bir açık hata mesajıyla zaten zararsızca duran durumlar. Emin olamadığın bir şeyi hata diye yazma. Sayı doldurmaya çalışma: bulgu sayısı için bir hedef yok; iki gerçek hata, on zayıf bulgudan iyidir. Hiç yoksa bunu açıkça yaz, bu da değerli bir sonuçtur.

Bu {N}. tur ve DAR: yalnız bir önceki turun düzeltmeleri (`git log --oneline {önceki}..{son}`; her birinin mesajı neyi düzelttiğini anlatır, `git show <commit>` ne yazıldığını). Yalnız `plan.md`, `CLAUDE.md`, `docs/api.md` ya da rapor değiştiren commit'ler kapsam dışı. Her düzeltme için iki soru sor:
1. Düzeltme tam mı? Aynı **veri kaybının** hâlâ oluştuğu, sıradan bir kullanımda karşılaşılan bir yol kalmış mı?
2. Düzeltme yeni bir şey bozmuş mu? Önceden çalışan, sıradan bir kullanım artık reddediliyor, yanlış sonuç veriyor, bekliyor ya da kilitlenip kalıyor mu?

Sırayla bak (önce veri yazanlar):
- {commit'ler}: {dosyalar ve işlevler}: {sorular}

Zamanın ve kotan az: bulduğun her hatayı **doğrular doğrulamaz** `hata-rapor-codex.md`'ye ekle, sonda düzenle. Bu başlıkların dışına çıkma. Hata yoksa "bu düzeltmelerde ciddi hata yok" demek beklenen ve iyi bir sonuçtur.

## Doğrulama
- Her bulguyu çalıştırarak doğrula; çalıştırarak gösteremediğin bir şüpheyi rapora koyma, yalnız "Doğrulama kapsamı"nda bir satırla an: `ozden-db-core` üzerinden geçici bir test ya da örnek yaz ve sonucu gör. Yalnız arayüzde olanı ilgili JavaScript'i Node ile çalıştırarak doğrula ve raporda hangisi olduğunu söyle. Doğrulamaya çalışıp çürüttüğün bulguyu rapora koyma.
- cargo: `cargo ... --offline` (internet kapalı), yalnız bu klasörün `target/` klasörü. `target/` hazır: kütüphaneler derlenmiş, `cargo test -p ozden-db-core --offline --no-run` bir kez çalıştı. Diskte yaklaşık {GB} GB boş yer var: her cargo komutunu `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0` ile çalıştır, `--workspace` kullanma, `-p ozden-db-core` yeter, bir test dosyasını tek başına çalıştır (`--test <ad>`). `src-tauri/` testleri: `cargo test -p ozden-db --offline --bin ozden-db <ad>` (derlenmiş; iki uygulamalı testler kendi geçici klasörlerini kurar, `settings::tests`, `tabs::tests`). Uygulama penceresi açma (`cargo tauri dev`, pencere kontrolü yok).
- `core/tests/common/cable.rs`'i ve onu kullanan testleri açma, çalıştırma: testlerin kendi yerel bağlantısını kesen bu yardımcı bir içerik filtresine takılıyor (21. turun ilk denemesi onda durdu); cevabı kaybolan bir Save'i `core/src/doubt.rs` ve sürücülerden izle.
- Test sunucuları açık: MySQL 127.0.0.1:3307, PostgreSQL 127.0.0.1:5433. Başka bir oturum da kullanıyor. Onları durdurma, başlatma, sıfırlama, `seed` etme; `shop` veri tabanını ve `ozden_test` içindeki var olan şeyleri yalnız oku. Kendi denemelerini adı `codex_` ile başlayan ayrı bir veri tabanında / şemada yap ve iş bitince yalnız onları sil. MySQL ve PostgreSQL'in tam test paketlerini çalıştırma; kendi testlerini tek tek çalıştır.
- 3306 ve 5432 portlarına, kullanıcının kendi SQLite dosyalarına, anahtar zincirine, `~/.ssh` içeriğine dokunma. SQLite için geçici dosyalar kullan. Hiçbir SSH sunucusuna bağlanma.
- E-posta adresi içeren satırları yazdırma (CLAUDE.md).

## Rapor (`hata-rapor-codex.md`)
Dosyanın tamamını sen yaz, sade ve kısa bir Türkçeyle:
- Başlık `# Ozden DB hata raporu`; altında tarih ({tarih}), sürüm ({sürüm}), incelenen commit ve iki üç cümlelik özet.
- Öncelik bölümleri: `## P0 — İlk düzeltilmesi gerekenler` (veri kaybı, yanlış yazma), `## P1 — Sonraki sürümden önce düzeltilmesi gerekenler`. Boş bölümü yazma; P2 yok.
- Her hata: `### N. Motor ya da bölüm · Kullanıcının gördüğü sonuç` ve altı madde: **Nasıl oluşur**, **Ne sıklıkla** (sıradan bir kullanıcı bunu ne zaman yaşar; tek cümle), **Doğrulama** (ne çalıştırdın, ne gördün), **Neden** (kod satırlarına göreli bağlantılarla), **Düzeltme** (önerin ve testin neyi kontrol etmesi gerektiği), **Riski** (önerdiğin düzeltme neyi bozabilir: hangi sıradan kullanım, öteki motor ya da ekran ayrıca denenmeli; düzeltme yeni bir bekleme, bağlantı, kilit ya da dosya getiriyorsa onun ters gittiği durum: sunucuya ulaşılamaması, silinmiş bir veritabanı, iki uygulama, Windows).
- Sonda `## Doğrulama kapsamı`: neye baktın, neye bakamadın.

`plan.md`'de "Bilinen sınırlar" olarak yazılı olan bir durum bulgu değildir. Bitirmeden önce: raporu baştan oku, her bulguya "bunu düzeltmezsek sıradan bir kullanıcı gerçekten zarar görür mü?" diye sor ve cevabı hayır olanı çıkar. Geçici test dosyalarını sil (`target/` kalsın, onu ben silerim), `git status` yalnız `hata-rapor-codex.md`'yi göstermeli.
