# Ozden DB: plan

Küçük, ücretsiz bir MySQL veritabanı editörü. Masaüstü uygulaması (macOS önce, sonra Windows ve Linux), OzdenUI minimal
tema. Kurallar: [CLAUDE.md](CLAUDE.md), komutlar: [docs/api.md](docs/api.md).

## Kararlar

| Tarih | Karar | Neden |
|---|---|---|
| 2026-12-05 | **Tauri 2** (Rust + sistemin web görünümü) | Küçük uygulama (birkaç MB), üç sistem için tek kod; sayfa basic.js ile yazılır, veritabanı işi Rust'ta. |
| 2026-12-05 | Adı **Ozden DB**, klasörü `__projects/ozden-db/`, kendi git'i | js-components'tan ayrı bir ürün; OzdenUI bileşenlerini kopya olarak taşır. |
| 2026-12-05 | **Apache 2.0**, ücretsiz | OzdenUI ile aynı lisans. |
| 2026-12-05 | **Başka veritabanları için yapı şimdiden**: `Driver` trait'i, her tür bir sürücü | Yeni tür = yeni sürücü; sayfa ve komutlar değişmez. Bugün yalnız MySQL. |
| 2026-12-05 | **Web sürümü için yapı şimdiden**: `core` crate'i Tauri bilmez, komutlar yalnız JSON alıp verir, sayfa tek yerden çağırır (`ui/backend.js`) | Web sürümü = aynı core üstünde küçük bir web sunucusu + `Backend.call()`'un tek satırı. |
| 2026-12-05 | Hücre değerleri **metin** (mysql_async metin protokolü) | 2^53 üstü BIGINT ve DECIMAL JavaScript sayısında yuvarlanır; sunucunun yazdığı metin aynen gelir. |
| 2026-12-05 | Şifreler **sistemin anahtar deposunda** (Keychain / Credential Manager / Secret Service), dosyada asla | Ayar dosyası kopyalansa da şifre gitmez. |
| 2026-12-05 | Testler **projenin kendi MySQL'inde** (port 3307, `tools/test-mysql.sh`) | Bilgisayardaki asıl MySQL'e (3306) hiçbir test dokunmaz. |
| 2026-12-05 | Düzenleme **birincil anahtarla**, kaydetme **tek transaction** | Anahtarsız tablo ve view salt okunur (pencere nedenini söyler); bir satır bulunamazsa hiçbir şey kaydedilmez. |
| 2026-12-05 | Windows'ta test sunucusu **MySQL 8.4 ZIP'i** + `tools/test-mysql.ps1` | winget'in MySQL paketlerinin indirme adresleri 404 (Oracle eski sürümleri arşive taşıyor); ZIP kurulum ve servis istemiyor, tek klasörde duruyor. |
| 2026-12-05 | Pencere ortada açılır (`"center": true`) | winpc'de sol üst köşede açılıyordu. |
| 2026-12-05 | Stop: `cancel_query` true / false döner, sayfa 100 ms arayla 20 kez sorar | Run'dan hemen sonra basılan Stop sorgu sunucuya varmadan gelebiliyordu ve kayboluyordu (pencere kontrolü buldu). |
| 2026-12-05 | Yeni / silinen satırlar da **aynı tek transaction**'da (önce değişen hücreler, sonra silinenler, sonra yeniler) | Biri başarısız olursa hiçbiri yazılmaz; yeni satır yalnız verilen sütunları yazar, kalanlar sunucunun varsayılanını alır. |
| 2026-12-05 | Dışa aktarma **Rust'ta, satır satır dosyaya** (tablo: koşulun bütün sayfaları; sorgu: tek okuma ifadesi, salt okunur transaction'da yeniden çalışır) | Milyonlarca satır belleğe alınmaz; sorgu sonucunun ilk 1000 satırıyla sınırlı kalmaz; bir UPDATE iki kez çalışamaz. Dosya `.part` olarak yazılıp sonda taşınır. |
| 2026-12-05 | Kaydetme / açma penceresi: `tauri-plugin-dialog`, yalnız `dialog:allow-save` ve `dialog:allow-open` | Eklentinin mesaj / soru pencereleri sayfaya açılmaz. Eklenti Tauri'yi 2.13.0'a çekti. |
| 2026-12-05 | Sorgu geçmişi `history.json`'da (ayarlar klasörü), sayfanın localStorage'ında değil | Pencere kontrolü kendi klasörünü kullanır, kişinin geçmişine yazmaz; şifre içerebilecek sorgu (`IDENTIFIED`, `PASSWORD`) hiç yazılmaz. |
| 2026-12-05 | SSH tüneli **russh** (saf Rust, `ring`) ile, çekirdekte | aws-lc-rs CMake ister; OpenSSH programına bağlı kalınmaz, üç sistemde aynı kod. |
| 2026-12-05 | SSH sunucu anahtarı: `~/.ssh/known_hosts` (yalnız okunur) + uygulamanın `known_hosts`'u; bilinmeyen anahtar parmak iziyle kişiye sorulur, değişen anahtar reddedilir | Ortadaki adam saldırısına karşı; kişinin kendi `known_hosts` dosyası değiştirilmez. |
| 2026-12-05 | Hata ayıklama derlemesinde kütüphaneler hata ayıklama bilgisiz (`[profile.dev.package."*"] debug = false`) | `target/` 12.7 GB'tan 2.2 GB'a indi; projenin kendi kodu bilgisini korur. |
| 2026-12-05 | GitHub deposu **herkese açık**: `bug7a/ozden-db`; her push'ta `tests.yml` üç sistemde | Ücretsiz, açık kaynak bir uygulama; Linux'ta pencere kontrolü CI'da (xvfb) koşuyor. |
| 2026-12-05 | Şifre deposu **kendi iş parçacığında** kullanılır | Linux'ta Secret Service'e zbus ile gidiliyor; async bir komutun içinden çağrılınca çöküyordu (ilk CI koşusu buldu). CI'da pencere kontrolü için gnome-keyring başlatılır. |
| 2026-12-05 | **Veri güvenliği**: Save katı `sql_mode`'da; SQL sekmesi `sql_safe_updates` ile (her satırı değiştirebilecek ifade önce sorulur); bir Run'ın açık bıraktığı transaction geri alınır ve söylenir; MyISAM'da birden çok değişiklik önce sorulur; sunucunun uyarıları gösterilir | Buğra'nın "kullanıcının veritabanını bozabilir mi?" sorusu: kayıt yolları zaten anahtarla ve tek transaction'laydı; açıklar yanlış bir SQL'in, katı olmayan sunucunun ve MyISAM'ın sessiz zararıydı. Her biri testli (`core/tests/strict.rs` sunucuyu bir süre katı olmayan moda alır). |
| 2026-12-06 | **Web sitesi** bu deponun dışında: js-components `__projects/webpage-ozden-db/` (koyu, minimalDark, OzdenUI bileşenleri); canlı demo uygulamanın kendisi (`ui/index.html?dark`, örnek cevaplar) | Buğra: "webpage-ozden-db klasörünü kullan; gerekirse başka OzdenUI nesneleri de". Ailenin diğer siteleri gibi: taslak sürümsüz durur, yayın kopyası `tools/make-site.sh` ile yapılır; sitenin değişiklikleri uygulamanın geçmişine ve CI'sına karışmaz. Önce `site/` olarak buraya konmuştu, aynı gün kaldırıldı. |
| 2026-12-05 | SSH testleri **projenin kendi test SSH sunucusuyla** (`ssh_test_server.rs`, yalnız testlerde ve pencere kontrolünde) | Bilgisayarın SSH sunucusu (Uzak Oturum Açma) açılmaz, kimsenin `authorized_keys`'ine dokunulmaz; Windows'ta da aynı test çalışır. |
| 2026-12-06 | Sitede ve README'de **farklar öne çıkar**: küçüklük ve veriyi koruyan varsayılanlar | Buğra'nın kararı. Ücretsiz rakipler güçlü (Sequel Ace: Mac; Beekeeper Studio: açık kaynak, üç sistem; DBeaver); farklar ilk bakışta görünmezse Ozden DB "bir editör daha" kalır. İşi: "Daha sonra" 5. |
| 2026-12-06 | İlk yayın **v0.3.1** (v0.3.0 taslağı yeniden etiketlenmedi) | v0.3.0 derlendikten sonra 10 düzeltme geldi; aynı numaralı başka bir derleme winpc'de kurulu 0.3.0'ın `.msi`'sinin üstüne kurulmazdı (onarım ister), yeni numara güncelleme olarak kurulur; eski taslak silinmeden kalır. Buğra'nın kararı. Aynı gün v0.3.1 taslağından sonra CI bağlantı seçiminde bir yarış buldu ve hücre alanı kitin TextAreaField'ı oldu: ilk yayın **v0.3.2** (Buğra'nın kararı). |
| 2026-12-07 | **Web sürümü şimdilik yok**; sıradaki işler ızgara, SSH agent, SQLite, PostgreSQL ("Sıradaki işler") | Buğra: "Web sürümünü yapmayacağız, belki sonra." Core'un Tauri bilmemesi kuralı kalır: ucuz, kapıyı açık tutar. |
| 2026-12-07 | JSON hücresi **JsonEditor ile değil**, değer penceresinde girintili metin olarak düzenlenir | JsonEditor değeri `JSON.parse` ile nesneye çevirir: 2^53'ten büyük bir sayıyı yuvarlar (9007199254740993 → ...992), `1.0`'ı `1` yazar, sayı gibi anahtarları başa alır, aynı adlı iki anahtardan birini atar; Kaydet'te bu kayıp sunucuya giderdi. Pencere metni harf harf girintiler (yalnız boşluklar değişir), Apply'da JSON mu diye bakar. Buğra'nın sorusu ("önerirsen yap") üzerine. Aynı gün, Buğra'nın sorusuyla ("kusurları düzeltilirse kullanır mısın?"): JsonEditor'ün kendisi düzeltilmez (kendi ayrıştırıcısı ve anahtar çiftleri modeli gerekirdi; `getValue` JavaScript değeri verir, Python / Go / Ruby sarmalayıcıları da ona bağlı); pencerede **Text \| Table** olur, Table yalnız JavaScript'in harf harf geri yazdığı değerde açılır, 2^53'ten uzun bir sayı tabloda yazılınca reddedilir. |
| 2026-12-07 | **v0.4.0** tek sürüm: ızgara, SSH agent, SQLite, PostgreSQL; sayfa 500 satır; sıralama anahtarla biter | Buğra'nın kararı (önerilen v0.4 / v0.5 / v0.6 yerine). Sayfa 100'den 500'e (başka bir oturumun önerisi: DataTable yalnız görünen satırları yapar, sayfa çevirmek 5 kat azalır). Bir sütuna göre sıralı sayfaların sonuna anahtar eklenir (`ORDER BY "title", "id"`): eşit değerli satırların kendi sırası yoktu, bir satır iki sayfada ya da hiçbirinde görünebiliyordu (MySQL testi eski kodla "id 1 on two pages" verdi). |
| 2026-12-08 | **Ayarlar penceresi**: tema (Sistem / Açık / Koyu; bir sonraki açılışta) ve yazı boyutu (%100 / %110 / %125, ⌘+ / ⌘− / ⌘0, hemen) | Buğra'nın seçimi ("1'i yap"). Yazı boyutu webview'in zoom'u (Tauri `set_zoom`), basic.js'in `page.zoom`'u değil: o bir CSS `transform`, fare ve `getBoundingClientRect` yerleri her bileşende düzeltme ister (hücre düzenleme alanı, TreeView, DataTable). Ayarlar `preferences.json`'da (Rust): pencere denetimi kendi klasörünü kullanır, localStorage kişinin uygulamasıyla aynı yerde olurdu. Pencereyi Rust yapar (`create: false`), sayfa seçimleri betiklerinden önce alır. Tema canlı değişmez: her şey sabitlerle bir kez kurulur, sayfayı yeniden yüklemek açık transaction'ları düşürür. Renkli üçüncü tema önce taslakta denenecek (Buğra'nın kararı bekleniyor). |
| 2026-12-08 | **İki renkli koyu tema**: Night blue ve Warm brown (taslakta `colorDark`, `colorWarm`), Ayarlar'ın tema listesinde | Buğra iki taslağı da beğendi, ikisi de girdi. Bileşenler kit'in MinimalAccent'iyle (yeni dördüncü değer `darkGround`: koyu paketlerin zemini ve onun bir tık üstündeki yüzeyler bu renge geçer) mavi vurguyla yapılır: bileşene dokunulmadı. Anlam renkleri (sayı, tarih, JSON, anahtar, veritabanı) yalnız bu temalarda, `getMeaningColor`. Yan panel bir ton koyu; macOS'ta başlık çubuğu temanın renginde (şeffaf başlık çubuğu + pencere rengi), Windows ve Linux'ta koyu. Koyu temalar artık pencereyi de koyu açar (önceden sistem açıkken zorla Koyu seçilince başlık çubuğu açık kalıyordu). Kit'in MinimalAccent'i bileşenleri `Function()` ile buluyordu: uygulamanın CSP'si bunu reddetti (pencere kontrolü Warm brown'da başlatılınca yakaladı), kit'te düzeltildi (js-components da8aa91), CSP'ye dokunulmadı. Koyu temada tablo başlığındaki anahtar simgesi soluk çıkıyordu (DataTable başlık simgelerini ters çevirir): artık istenen renkte. |
| 2026-12-08 | Yapı diyaloglarının ifadesi **renkli, ama CodeEditor değil**: bir Label, renkleri kit'in `CodeEditor.colorHtml`'i (js-components de9d608) | Buğra renksiz sorguların CodeEditor ile renkli gösterilmesini sordu. Renksiz kalan tek okunacak SQL bu ifadeydi (SQL sekmesi, Structure, Show SQL zaten CodeEditor). Bir editör burada uzun satırı kaydırmaz (ALTER'ın sonu yana kayar), sabit bir yükseklik ister ve okunacak bir metne imleç, satır numarası, odak getirir; colorHtml aynı renkleri editörsüz verir, metin sarar, etiket metni kadar uzar. Geçmiş menüsü (tek satır, kısaltılmış) ve WHERE alanı (yazılan bir alan) renksiz kalır: menüde renk okumayı zorlaştırır, alana renk bir editör katmanı ister. |
| 2026-12-08 | **/hatabul'un dört hatası düzeltildi**: açık bağlantıyı silmek sorar, Save / sayfa beklerken hücreler değişmez, yorumlu WHERE'de "Filter by this value", dar pencerede alt çubuk | Buğra: "Hepsini düzelt". (1) Açık bağlantı silinince değişen hücreler ve açık transaction sessizce gidiyordu: başka bağlantı seçmekteki soru burada da sorulur. (2) Save ya da sayfa beklerken yazılan hücre, eklenen / silinen satır, satırlar yeniden okununca kayboluyordu: o sırada reddedilir, durum çubuğu nedenini yazar (değer penceresi Apply'da da). (3) `id > 5 -- not` gibi bir koşulda yorum `AND` ve değeri gizliyordu: Rust önce satır yorumlarını atar (MySQL / SQLite `--` ve `#`, PostgreSQL yalnız `--`); WHERE alanı tek satır olduğu için `(...\n)` yeterli değildi. (4) %125 yazıda en küçük pencere 820 px'lik sayfayı 656 px'e indiriyordu: en küçük pencere yazıyla büyür (1025 × 600); alt çubukta sayfa sayısı tek satır, adlı düğmeler 860 px'in altında simge (780'de 1020 px'lik pencere "Add ro", "Impo" kesiyordu), dar sekmede aralık 4 px. |
| 2026-12-08 | Kesilen metin (seçili bağlantı, ağaçta uzun bir ad) **kayan yazı değil, fare üstündeyken bir balon**: kit'in `Tooltip.show`'u, yalnız metin kesikken | Buğra kayan yazıyı sordu ("eleştir ve önerini uygula"). Sürekli kayan yazı saatlerce kullanılan bir araçta gözü çeker, okumak için beklenir, hareket istemeyen kişiye de zorla gelir; üzerine gelince kayan yazı (About'taki ScrollingText) uzun bir adı birkaç saniyede gösterir ve kit'in SelectBox'ında yoktur. Balon hemen okunur, hareketsizdir, bağlantının adresine de yer vardır. Açılan liste adları zaten sarar; sekmeler adın tamamını yazar. |
| 2026-12-08 | Save ya da sayfa beklerken hücre **reddedilir, sıraya alınmaz** | Buğra kararı bana bıraktı. Sıraya almak, satırlar yeniden okunduktan sonra bekleyen değişikliği doğru satıra yazmayı ister: satır sırası değişebilir (değişen sütuna göre sıralı sayfa), anahtar değişebilir, satırı bir tetikleyici silebilir; yanlış satıra yazılan bir değer bir veritabanı aracında en kötü hatadır. Kazanç küçük: yerel sunucuda Save bir an sürer, uzak sunucuda bir iki saniye ve durum çubuğu nedenini yazar. |
| 2026-12-08 | Açılışta **kapanırken açık olan bağlantı** açılır (kayıtlı tek bağlantı değil) | Buğra: "Son açık olanı açsın". Önceden tek kayıtlı bağlantı açılışta kendiliğinden açılıyordu: winpc'deki kurulu kopyada bu canlı bir sunucuydu (89.19.29.114) ve kişi açmak istemeden bağlanılıyordu. Şimdi bağlantı açılınca / kapatılınca Rust `preferences.json`'a `openConnection` yazar (`remember_open_connection`), sayfa açılışta onu seçer; kapatıp çıkan kişi boş bir pencere bulur. Ayarlar'ın Save'i bu değeri sayfadan almaz, dosyadakini korur (ikisi aynı anda yazmasın diye bir kilit). Bir sonraki sürümle gider. |
| 2026-12-08 | **v0.4.1**, v0.4.0'dan birkaç saat sonra: açılışta son açık bağlantı, %125 yazıda ağaçta gereksiz çubuk yok | Buğra'nın kararı ("Evet, v0.4.1"). v0.4.0 kayıtlı tek bağlantıyı açılışta kendiliğinden açıyor: o bir canlı sunucu olabilir; beklemek bunu yeni indirenlere taşırdı. |
| 2026-12-08 | **Microsoft Store: MSIX** (Partner Center'da "Ozden DB", Store ID 9PLJ5MVM6JXT), imzalı EXE / MSI değil | Buğra'nın seçimi ("MSIX ile"). EXE / MSI'yı Store'a koymak, tanınmış bir kuruluştan ücretli, yıllık bir kod imzalama sertifikası ister; MSIX'i Store kendisi imzalar. Paket yayındaki `ozden-db.exe`'yi bayt bayt taşır (msix.yml kurulumu kurup oradan alır), `runFullTrust` ile masaüstü programı olarak çalışır; ayarları Windows paketin klasörüne yönlendirir. WACK: geçti, yalnız isteğe bağlı "Blocked executables" kaldı (S modu). Yasal soru üzerine iki eksik kapatıldı: `PRIVACY.md` (Store gizlilik adresi ister) ve `THIRD-PARTY-NOTICES.txt` (MIT / BSD / Apache her kopyada lisans metni ister; şimdilik MSIX'te, dmg / deb / exe'ye ve About'a sonraki sürümde). |
| 2026-12-08 | **Store'un ilk gönderimi** (Submission 1) dolduruldu; **yaş derecelendirmesi ve "Submit for certification" Buğra'nın** | Ücretsiz (fiyat 0), bütün pazarlar, herkese açık ve aranınca bulunur; Developer tools > Database. Kişisel bilgi sorusuna "evet" (bağlantı adları, sorgu geçmişi) ve gizlilik adresi `PRIVACY.md`. "OneDrive'a otomatik yedek" kapalı: `PRIVACY.md` "yalnız bilgisayarında" diyor, geçmişte hassas sorgu olabilir. `runFullTrust`'ın gerekçesi Submission options'ta (500 harf sınırı). Liste İngilizce: açıklama, 12 özellik, 7 anahtar kelime, MySQL / PostgreSQL'in markalarına ve bağlı olmadığımıza bir satır, Apache 2.0 notu, 4 ekran görüntüsü (2732x1536), logolar `src-tauri/app-icon.svg`'den (1080 kutu, 300 / 150 / 71 kare). Test edenlere not: sunucusuz, bir SQLite dosyasıyla nasıl deneneceği. Yaş formu ve son gönderim yasal beyan: Buğra'nın elinde. |
| 2026-12-08 | **Lisans notları her pakette ve About'ta** (sonraki sürümle çıkar) | Buğra: "Evet, sonraki sürümde". `THIRD-PARTY-NOTICES.txt`, `LICENSE.txt`, `NOTICE.txt` tauri.conf.json'un `bundle.resources`'ı ile dmg / deb / rpm / AppImage / exe / msi'ye girer (macOS `.app`'in Resources'ında görüldü; Windows ve Linux paketleri bir sonraki etiketin CI'ında). About'ta **Licenses** satırı dosyayı uygulamanın değer penceresinde gösterir (notices.rs; ağ yok, opener izni değişmedi). Yolda bulunan: Open Sans 1.10'un lisansı OFL yazılıydı, dosyası Apache-2.0 diyor; make-notices.py artık pencerenin iki parçasının lisans metnini de koyar (fontunki Google'ın telif satırını taşır). Sonraki sürüme kadar GitHub indirmeleri boş kalmasın diye `THIRD-PARTY-NOTICES.txt` v0.4.1 sürüm sayfasına ek dosya olarak kondu (Buğra: "Evet, ekle"; v0.4.1'den beri Cargo.lock değişmedi, liste aynı). |
| 2026-12-09 | **v0.4.2**: hücre düzenleyicileri, yapıştır, yabancı anahtar listesi, baytlar ve resim, sistemden açılan SQLite dosyası, **Try a sample** (temiz örnek dükkân, sürümde `sample-shop.sqlite`), lisans notları her pakette | Buğra'nın kararı ("Öneri 1A, 3 yap"). Yeni özellikler kullanıcıya ancak bir sürümle gider; MSIX bildirimi (dosya türleri) de bu sürümün paketiyle Store'a gider. |
| 2026-12-09 | **Microsoft Store: 0.4.2** (Submission 2) gönderildi; Store'da 0.4.1 yayında | Buğra: "Sen gönder". Yeni sürüm = Start update, Packages'a `msix.yml`'nin `msix-store` paketi, Save, Submit. |
| 2026-12-09 | **Flathub değil** | Flathub'ın kuralları ("Generative AI policy", Mayıs 2026): yapay zekâyla yazılmış kod bildirilir ve reddedilebilir, manifest yapay zekâyla hiç yazılamaz, PR'ı yapay zekâ açamaz; tekrarı kalıcı yasak. Ozden DB Claude Code ile yazıldı: başvuru yapılmadı. |
| 2026-12-09 | **Linux'ta Snap Store** (Ubuntu App Center): `snap/snapcraft.yaml`, `snap.yml`, `tools/snap-check.sh` | Buğra'nın seçimi ("Snap Store"). Ubuntu'nun mağazasında aranıp bulunur; kaynaktan amd64 + arm64, yaklaşık 5 MB. Pencere kontrolü snap'in içinde ALL PASS. Yükleme ve izin istekleri Buğra'nın hesabıyla. Ad `ozden-db` kaydedildi, 0.4.2 yüklendi (Buğra: "Evet, yükle"): rev 1 (amd64) tek pencerenin D-Bus adı (dbus slot) yüzünden elle incelemede, rev 2 (arm64) onun bitmesini bekliyor. |
| 2026-12-09 | **Store simgesi düzeltildi** (dosyalarda; Store'daki 0.4.2 bir sonraki güncellemeye kadar eski simgeyle) | Buğra: Store'a kâğıt gemi gitmiş, olmamalıydı. `msix/Assets` ve Store sayfasının logoları `src-tauri/app-icon.svg`'den (basic.js'in kâğıt gemisi) yapılmıştı; o dosya silindi, tek kaynak artık logonun kendisi: `src-tauri/app-icon.png` (1024 px, `icon.icns`'ten). Store'daki simge "şimdilik değişmesin" (Buğra): bir sonraki güncellemede MSIX doğru simgeyle gider, Store sayfasının logoları o zaman yeniden yüklenir. |
| 2026-12-12 | **v0.4.3**: yalnız düzeltme sürümü (yedi Codex raporunun 61 bulgusu) | Buğra'nın kararı ("1, 3 yap"). 40'ı ciddiydi (veri kaybı ya da sessizce değişen değer) ve hepsi 0.4.2'de vardı; sürüm notu bunu açıkça söyler: güncelleme önemli. Yayınlamak, Store'a ve Snap'e göndermek Buğra'nın. Dokuzuncu Codex turu yerine: her türü her yoldan geçiren sistemli test (`core/tests/round_trip/`). |
| 2026-12-12 | **v0.4.4**, v0.4.3 yayınlanmadan onun yerine | Buğra'nın kararı ("1A yap"). Sistemli test, 0.4.3 taslağında da olan ciddi hatalar buldu (sessizce değişen değerler, MySQL'de boşa giden Stop): kullanıcı tek güncellemeyle hepsini alır. 0.4.3 taslak kaldı; sürüm notu 0.4.2'den beri olan her şeyi söyler. Yayınlamak, Store'a ve Snap'e göndermek Buğra'nın. **Yayınlandı (2026-12-12)**: `.dmg` Mac'e kurulup açıldıktan sonra; 0.4.3 taslağı silindi, etiketi duruyor. |
| 2026-12-12 | **Warm brown'ın vurgusu mavi yerine açılmış cadetblue** (#7FBFC2) ve **yeni tema Forest green** (zemin #14211A, altın vurgu #E3C15A) | Buğra'nın isteği: mavi kahverengiye yabancıydı, cadetblue önerisi onundu; yeşil temada altın da onun fikri. İkisini taslakta gördü (`_designs/ozden-db.htm`: yedi ve altı vurgu, dört yeşil zemin, nedenleriyle), "1A yap" dedi. cadetblue'nun kendisi (#5F9EA0, 5.6:1) yanındaki yazıdan sönüktü: aynı ton, daha açık (8.2:1). **Bir renk tek şey söyler**: vurguya yakın olanlar o temada yer değiştirir. Warm brown'da tarih (ve koddaki fonksiyon) mavi; Forest green'de sayı mavi, kaydedilmemiş değişiklik turuncu (altın, sayı, anahtar ve değişiklik dört sarıydı). Yeşilin üstünde ince kırmızı ve turuncu griye döner, fare altındaki satıra benzerdi: iki dolgu orada daha güçlü. Seçili hücrenin ve klavyenin halkası da vurgunun renginde: kit'in MinimalAccent'ine beşinci değer (`darkFocus`, js-components e725bcc). Night blue, Dark ve Light aynı kaldı (bütün renkleri ve paketleri eskisiyle karşılaştırıldı). |
| 2026-12-12 | **Temaların renkleri uygulamada kalır**, kit'in nesnelerine taşınmaz; kit'in MinimalAccent'i onları **adlandırılmış değerlerle** alır | Buğra sordu, öneriyi onayladı ("1, 2 yap"). Nesnelerin içinde üç tema 36 nesnede 108 ayrı kayıt olurdu (boyut sorun değil, üç tema yaklaşık 13 KB; bir tonu değiştirmek 36 dosya demekti); "sayı", "tarih", "kaydedilmemiş değişiklik" de bu uygulamanın kavramları, bir düğmenin değil. İkinci bir proje isterse kit'te tek bir isteğe bağlı dosya olur (`comp/minimal-themes.js`). Beş sıralı değer okunmuyordu ve kodun renkleri sonradan değiştiriliyordu: şimdi `{ dark: { accent, ground, focus, danger, code } }`, açık pencerenin hiç çizilmeyen rengi de istenmez. |
| 2026-12-12 | **Yeni tema Deep teal** (zemin #0D2A35, yan panel #09202A, başlık çubuğu #143746, sarı vurgu #D9B656) | Buğra'nın gönderdiği bir editör resminden: üç zemin resmin kendisi, vurgu sarısının açılmışı. Taslakta önce mercan vurguyla çizildi, Buğra adaylardan sarıyı seçti. Forest green'deki gibi sayı mavi, kaydedilmemiş değişiklik turuncu. Hatanın kırmızısı öteki temalarınki: mercan için düşünülen gül kırmızısı yeni satırdaki "required" yazısında 3,6:1 kalıyordu (ortak kırmızı 5,7:1). Satır dolguları petrolün üstünde ayrışsın diye kendine özgü, yazı okunsun diye ölçülü. |
| 2026-12-12 | **Buğra'nın kullanırken gördüğü dokuz iş** (listesinden "1–9'u yap" dedi) | (1) Açılmayan bağlantı seçili kalır, düzenleme penceresi hatasıyla açılır; açık olan bağlantı yenisi gerçekten açılınca kapanır. Uygulama açılırken pencere çıkmaz: aynı bilgi sayfada durur (Edit / Try again). Yanlış bağlantının düzenlenmesi de böylece bitti. (2) Bağlantı listesi daha geniş, yol başından kısalır (dosyanın adı görünür), yalnız farenin altındaki satır kayar. (3) "Filter by this value" aynı koşulu ikinci kez eklemez, AND'lerin çevresine parantez koymaz (`conditions.rs`; OR, BETWEEN, yorum, tırnağı açık metin gibi düz olmayan her şey olduğu gibi tek koşul kalır). (4) WHERE alanının içinde uygula ve temizle; aradaki üçüncü düğme koşul penceresiyle gelecek. (5) Yabancı anahtar listesinde kimlik yuvarlak bir hapta, ad yanında, tek satır. (6) Alt çubuk sığmayınca önce Discard, en son Save simgeye iner (genişlik ölçülür, sabit bir sınır değil). (7) Licenses metninin paragraflarında sabit satır sonu yok. (8) Koyu temada pencere ilk kareden temanın renginde: gerçek pencerede altı denemede eski sürüm önce grinin bir tonuyla (1E1E1E) açıldı, yenisi hiç; **beyaz kare bu Mac'te yakalanamadı**, Windows ve Linux denenmedi. (9) Tema seçilince "şimdi yeniden başlat" sorusu; kaydedilmemiş değişiklikler önce sorulur. Yolda kitte iki hata bulundu ve orada düzeltildi (SelectBox: minimal paketlerde kendi satırları, açıkken gelen yeni seçenekler; js-components 343f24d, 208840b). |
| 2026-12-13 | **v0.4.5**: yeni özellikler (dışa / içe aktarma, koşul penceresi, salt okunur bağlantı, geri al, iki tema) ve 0.4.4'ten beri bulunan veri hataları (Codex'in 18. turuna kadar) | Buğra'nın kararı ("öneri 1, 2 yap"). 18. tur temiz çıkmadı (6 bulgu, hepsi düzeltildi), ama hatalar giderek seyrekleşiyor ve 0.4.4'te bu düzeltmelerin hiçbiri yok: temiz bir turu beklemek kullanıcıyı daha hatalı sürümde tutar. 19. turu Codex değil Claude yaptı, Codex'inki sonraya kaldı ("Daha sonra" 11); bulduğu 4 hata etiketten önce bittiği için 0.4.6'yı beklemeden bu sürüme girdi. GitHub'da yayında (2026-12-13, Buğra: "sürümü sen yayınla"); Site aynı gün v0.4.5 (gh-pages `633e19e`). |
| 2026-12-13 | **v0.4.5'in mağazaları**: Snap'e yüklendi, elle incelemede; Microsoft Store'a gönderildi, sertifikada | Buğra: "evet, gönder". **Snap**: rev 5 (amd64) ve rev 6 (arm64), `--release=stable`, ikisi de elle incelemede ("human review required due to 'deny-connection' constraint": dbus slot). Önce rev 3 ve 4 yüklendi, 0.4.2'nin (rev 1) 9 Aralık'tan beri süren incelemesini beklediler; Buğra rev 1'i sıradan çıkarınca dördü de reddedildi. Mağaza aynı dosyayı ikinci kez almıyor (`binary_sha3_384`), bu yüzden iki snap v0.4.5 etiketinden `snap.yml` ile yeniden derlendi. Forumdaki izin isteği (D-Bus adı) henüz gönderilmedi; metni rev 5 ve 6'ya göre. İnceleme bitince `snapcraft status ozden-db` stable'da 0.4.5'i göstermezse `snapcraft release ozden-db 5 stable`, sonra 6. **Microsoft Store**: Buğra kendisi gönderdi (2026-12-13; Start update, Packages'a `OzdenDB_0.4.5.0_x64.msix`, Store listing'de "What's new" ve logolar, artık `src-tauri/app-icon.png`'den; Submit for certification). Onaylanınca kendiliğinden yayınlanır. Yüklenen dosyalar ve forum metni `~/Downloads/ozden-db-0.4.5/` içinde. |
| 2026-12-14 | **Snap'in durumu**: rev 1–6'nın hepsi reddedildi, incelemede hiçbir sürüm yok | Dashboard'da bakıldı. Rev 1'i Buğra 13 Aralık'ta geri çekti ("user rejected the revision"); mağaza aynı denetimden kalan sonrakileri (2–6, 0.4.5'in rev 5 ve 6'sı dahil) aynı gün kendiliğinden reddetti ("Rejected automatically after manual rejection from revision 1"). Bir üstteki satırdaki "ikisi de elle incelemede" bu yüzden doğru değil. Kalan tek engel D-Bus izni (otomatik incelemede 54 geçen, 1 kalan); forumdaki izin isteği gönderilmedi (forumda `ozden-db` diye konu yok). `snapcraft status ozden-db`: "no released revisions". |
| 2026-12-14 | **Snap Store'da yayında**: 0.4.5, rev 7 (amd64) ve rev 8 (arm64), stable | Buğra'nın kararı ("Öneri 1A yap"): D-Bus izni için insan incelemesini beklemek yerine snap'te tek pencere eklentisi kapalı (`main.rs`, `is_in_snap`), `snapcraft.yaml`'da dbus slot yok. Otomatik inceleme geçti, ikisi de hemen stable'a çıktı; sayfa: https://snapcraft.io/ozden-db. Bedeli: snap'te uygulama açıkken bir SQLite dosyası açılırsa kendi penceresi açılır (ayar dosyaları her değişiklikte yeniden okunur, iki pencere birbirinin üstüne yazmaz). Snap, 0.4.5 etiketinin kodu + PasswordField'ın yeni kopyası + bu değişiklik (`3320897`, `snap.yml` run 49366514278: iki mimaride deneme ve snap içinde pencere kontrolü geçti). Yüklenen dosyalar `~/Downloads/ozden-db-0.4.5/snap-no-dbus/`. |
| 2026-12-15 | **`.sqlite` dosyalarında macOS'ta ikinci açıcı** (`rank: Alternate`), Ayarlar'da bir anahtar değil | Buğra sordu ("varsayılan açıcı olmayı açıp kapatan bir checkbox?"), öneriyi onayladı ("öneri 1 yap"). `Default` sırası, başka bir program (DBeaver, DB Browser) kuruluyken de çift tıklamayı alıyordu: bu Mac'te `.sqlite`'ın açıcısı DBeaver kurulu iken Ozden DB'ydi. Bir anahtar her sistemde çalışmazdı: Windows bir uygulamanın kendini varsayılan yapmasına izin vermez, macOS'ta beyan paketin içinde sabit. Sahte bir uzantıyla denendi: tek açıcı `Alternate` iken çift tık onu açar; `Default` bir program gelince varsayılan o olur, Ozden DB "Birlikte aç"ta kalır. İsteyen Finder'da Bilgi Al → Birlikte aç → Tümünü Değiştir ile seçer (bu seçim korunur). Windows ve Linux'ta değişen bir şey yok: orada bir kurulum kişinin seçimini zaten değiştiremez. Bir sonraki sürümle gelir. |
| 2026-12-15 | **Sürüm çıtası**: bir sürüm ancak üçü birden tutunca çıkar: (1) son sürümden beri yapılan düzeltmelere bakan dar bir tur (`checks/codex-round.md`) `plan.md`'de yazılı bilinen sınırların dışında P0 bulmaz (2026-12-15, Buğra: "2 yap": kapanışta iki sekmenin aynı satırda beklemesi gibi bir aile her turda yeni bir zamanlama kenarı verebilir): turu düzeltmeleri yazmamış bağımsız bir Claude ajanı yapar (2026-12-23, Buğra: "3A yap"; önceden Codex, o çalışamazsa ajan); (2) rastgele testler çok tohumda temiz geçer: durdurma (`OZDEN_DB_SEEDS=1-300 ... --test random_stops`), SQL sekmesi (`random_session`), veritabanı (`random_database`, `OZDEN_DB_SEEDS=1-200`), rastgele kullanıcı (`checks/random-user/`, `--seeds 1-20`); (3) CI'ın iki işi (`tests.yml`, `servers.yml`) yeşil. Turlar yalnız sürümden önce; aradaki yeri rastgele testler alır | Buğra ("öneri 1 yap"): "günün sonunda kullanıcıların bu uygulamayı güvenle kullanacakları bir seviyede olması şart". 14 – 21. turlar (13, 13, 9, 5, 6, 4, 9, 4 bulgu) her biri bir öncekinin düzeltmesinde hata buldu: döngü kendi kendine bitmiyor, ölçülebilir bir çıta ister. Yeni bulgular giderek dar zamanlama pencerelerinde; sıradan yollar sistemli testlerle kapalı. |
| 2026-12-15 | **v0.4.6**: yalnız düzeltme sürümü (20 – 30. turların ve rastgele durdurma testinin bulguları) | Buğra'nın kararı ("1A yap. ardından 3 yap", "Öneri 1A yap"): sürüm çıtası tuttu: 30. turun P0'ı geri alınan kodda, 29. turunki bilinen sınır; rastgele testler çok tohumda temiz (durdurma 3 × 300, SQL sekmesi 200, veritabanı 200 / 60, rastgele kullanıcı 20 × 150); CI yeşil. Kapanışta "kesin durdurma" sözü kaldırıldı, sorular dürüst. Taslak hazır (2026-12-16, `v0.4.6` = `6bcc3da`): dört sistemin 10 dosyası, notlar; `.deb` temiz Ubuntu 22.04 ve 24.04'te kurulup açıldı (`try-deb.yml`); macOS derlemeleri GitHub'ın kapasitesi yüzünden bir kez yeniden başlatıldı. GitHub'da yayında (2026-12-16, Buğra: "Taslağı yayımla ve bırak"); Microsoft Store, Snap, site ve IndexNow sonra, Buğra'nın sözüyle. |
| 2026-12-16 | **v0.4.6'nın site ve mağazaları** | Buğra: "web sayfasını ve yeni sürümlerini yayınla, Windows ve Linux için marketlerdeki sürümü güncelle". **Site**: gh-pages `ae19dac` (sürüm, dosya boyutları, önizleme resmi, demo 0.4.6'nın penceresi), IndexNow (`--since 2026-12-16 --only ozden-db`, 200). **Microsoft Store**: `msix.yml` from=v0.4.6 (run 49804818250, yeşil), Submission 4: `OzdenDB_0.4.6.0_x64.msix` (doğrulandı; runFullTrust uyarısı her zamanki gibi), "What's new" 0.4.6'nın notlarıyla, sertifikaya gönderildi (Claude, Buğra'nın isteğiyle); geçince kendiliğinden yayınlanır. **Snap**: `snap.yml` --ref v0.4.6 (run 49804824664: iki mimaride deneme ve snap içinde pencere kontrolü yeşil), rev 9 (amd64) ve rev 10 (arm64) `--release=stable`, otomatik inceleme geçti, ikisi de stable'da. Yüklenen dosyalar `~/Downloads/ozden-db-0.4.6/`. Kurulu kopyalar da 0.4.6: Mac (`/Applications`, sürümün `aarch64.app.tar.gz`'ı; boş profille açılıp denendi) ve winpc (sürümün `setup.exe`'si, `/S`). |
| 2026-12-16 | `test-postgres.sh` ve `.ps1` her başlatmada **log'u boş açar** | `pg_ctl` log'a yalnız ekler, testler de bilerek binlerce hata üretir: 9 günde 1 GB olmuştu. MySQL'inki küçük kalıyor (0,1 MB). |
| 2026-12-19 | **SourceForge'da**: https://sourceforge.net/projects/ozden-db/ (hesap `bug7a`) | Buğra'nın isteği ("Başla: 1, 2A, 3, 4"): daha çok görünürlük (program dizini, Google). GitHub'ın içe aktarma aracıyla yalnız sürüm dosyaları alındı (kod, hata kayıtları, wiki GitHub'da kalır; destek bağlantısı GitHub Issues). SourceForge'da yalnız son sürüm durur: 0.4.6 dışındaki altı klasör silindi (0.4.2 ve öncesi veri kaybettiren hatalar taşıyor). Üç sistemin dosyasının (`x64-setup.exe`, `aarch64.dmg`, `amd64.deb`) SHA-256'sı GitHub'dakiyle aynı. Açıklamanın başında Microsoft Store / Snap ve imzasız paketi açma adımları. GitHub açıklaması da düzeltildi (yalnız "MySQL editor" diyordu). **Yeni sürümler kendiliğinden gelir** (Buğra'nın "1A" kararı, aynı gün): deponun webhook'u (yalnız Release olayı, gizli anahtarı Buğra yapıştırdı) `sourceforge.net/p/<proje>/files-sf/github_webhook`'a gider; SourceForge'un otomatik kurulumu GitHub'da `write:repo_hook` (bütün depolar) istediği için seçilmedi. Elle seçilen varsayılan indirme dosyaya bağlı kalır, yeni sürüme geçmez: varsayılanlar kaldırıldı, düğmeyi SourceForge kendisi seçer (en yeni `.msi`, `aarch64.dmg`, `.AppImage`). Eski sürüm klasörleri SourceForge'da birikir; silmek isteğe bağlı. |
| 2026-12-23 | **/hatabul'un altı hatası düzeltildi** (yeni sürüm yok, sonraki sürümle çıkar) | Buğra: "Önerdiğin şekilde tüm hataları düzelt". (1) "Change every row?" sorusunun altında ikinci ⌘↵ bir soru daha açıyordu, iki "evet" UPDATE'i iki kez çalıştırıyordu; açık pencerenin altında ⌘S ve ⌘R de satırları yeniden okuyordu: pencere açıkken uygulamanın kısayolları çalışmaz (yazı boyutu hariç). (2, 6) Değer penceresinde, New table'da ve New connection'da yazılan, Escape ya da yana tıklamayla sessizce gidiyordu: artık sorulur; pencerenin kendi Cancel'ı sormaz. (3) SQL editöründe ⇧Tab ve ⌘/ satırı seçili bırakıyordu, sonraki harf satırı siliyordu: kit'te düzeltildi (js-components f7475c1). (4) JSON hücresi klavyeyle uygulanamıyordu (editörde Tab boşluk yazar): ⌘↵ uygular, metin değiştiyse ilk Escape Apply'a gider. (5) İlk sayfası gelmeyen tabloda Export hata veriyordu: satırlar gelene kadar düğme yok. Yeni kit kopyasıyla SQL editörüne **bul ve değiştir** (⌘F) geldi: çubuğundaki ⌘↵ "hepsini değiştir"dir, sorguyu çalıştırmaz (`isInFindBar`). Aynı kopya ızgarada tıklamadan sonra ok tuşlarını ve yapıştırmayı bozuyordu; rastgele kullanıcı buldu, kit'te düzeltildi (bcc0ca6), hiçbir sürüme girmedi. Rastgele kullanıcı artık Windows'ta da birden çok tohumla koşuyor. |
| 2026-12-23 | **Simge Windows ve Linux'ta kenardan kenara**, macOS'ta aynı | Buğra simgenin küçük göründüğünü söyledi. macOS'taki kare sistemin kendi simgeleriyle aynı boyda (256'da 206 px); Windows ve Linux dosyaları ise macOS'un boşluğunu taşıyordu (48 px'te 38). `tools/make-icons.sh` ikisini ayrı yapar (Ozden Files ve Ozden FTP gibi); Store'un küçük simgeleri de tam boy. `bundle.icon`'da 128 px olan ilk sırada: Linux'ta pencerenin simgesi listedeki ilk PNG'dir. |
| 2026-12-23 | **İkinci /hatabul'un iki hatası düzeltildi** | Buğra: "Tüm önerilerini uygula". (1) Alt çubuktaki hata bağlantı değişene kadar kalıyordu: reddedilen bir Save'den sonra doğru olanın "Saved"ı 4 sn görünüp eski "Error 1062" geri geliyordu, öteki sekmelerde de. Artık bir hatadan sonra gelen her mesaj onun yerini alır; satırlar yeniden okununca, yeni bir sorguda ve Refresh'te de gider (`endStatusError`), çubuk bağlantıyı söyler. (2) SQL editörünün önerdiği ad tırnaksız yazılıyordu, PostgreSQL'de `Users`, MySQL'de `order` çalışmıyordu. Rust adı sorguda yazılacağı gibi de verir (`name_sql.rs`: PostgreSQL'in `quote_ident`'i, SQLite'ın kendi kelime listesi, MySQL / MariaDB'nin ayrılmış kelimeleri), yalnız gerekince tırnaklı; kit'in CodeEditor'ü `insertText`'i yazar (js-components 00d1a35). Testi (`common/offered.rs`) sunucunun bütün anahtar kelimelerini sütun adı yapıp önerildiği gibi çalıştırır. JOIN ... ON önerisi tırnak isteyen adları hâlâ atlar. |
| 2026-12-23 | **v0.4.7**: iki /hatabul'un ve 31. turun düzeltmeleri, bul ve değiştir, Windows ile Linux'un simgesi | Buğra: "Tüm önerilerini uygula" (öneri 4A: "Bu iki düzeltmeden sonra çıkaralım"). Sürüm çıtası tuttu: 31. tur P0 bulmadı, 1 P1'i (basılı tutulan ⌘↵) düzeltildi; rastgele testler temiz (durdurma 3 × 300, SQL sekmesi 3 × 200, veritabanı MySQL 200, SQLite 200, PostgreSQL 60, rastgele kullanıcı 3 × 20 × 150); CI'ın iki işi `5670d8f` üzerinde yeşil. Rastgele kullanıcının tek düşmesi (PostgreSQL, tohum 20) testin beklentisiydi (`f4aaf10`): sunucu yokken F5, tablo listesinin hatasını "Let the changes go?" sorusunun üstüne açıyor (yalnız metni 90 harften uzunsa, Ex: Türkçe Windows), soru altında duruyor; v0.4.6'da da böyle. GitHub'da yayında (`v0.4.7` = `5670d8f`, 10 dosya); `.deb` temiz Ubuntu 22.04 ve 24.04'te açıldı; macOS derlemeleri GitHub'da boş bilgisayar olmadığı için iki kez yeniden başlatıldı; SourceForge dosyaları kendiliğinden aldı. Microsoft Store, Snap, site ve IndexNow aynı gün sonra. |
| 2026-12-23 | **v0.4.7'nin site ve mağazaları** | Buğra: "1A yap". **Site**: gh-pages `1bb839f` (sürüm, SQL kartına bul ve değiştir, önizleme resmi, demo 0.4.7'nin penceresi), IndexNow (`--since 2026-12-23 --only ozden-db`, 200). **Microsoft Store**: `msix.yml` from=v0.4.7 (run 51348038860, yeşil), Submission 5: `OzdenDB_0.4.7.0_x64.msix` (doğrulandı), "What's new" 0.4.7'nin notlarıyla, sertifikaya gönderildi (Claude, Buğra'nın isteğiyle); geçince kendiliğinden yayınlanır. **Snap**: `snap.yml` --ref v0.4.7 (run 51348045381: iki mimaride deneme ve snap içinde pencere kontrolü yeşil), rev 11 (amd64) ve rev 12 (arm64) stable'da. Kurulu kopyalar da 0.4.7: Mac (`aarch64.app.tar.gz`, boş profille açılıp denendi) ve winpc (`setup.exe` `/S`, bağlantı dosyası aynı kaldı). Yüklenen dosyalar `~/Downloads/ozden-db-0.4.7/`. |
| 2026-12-23 | **Üç küçük pürüz düzeltildi** (sonraki sürümle çıkar, `180c84c`) | Buğra: "2A yap". (1) JSON tablosunda sütunun yeni adı yazılırken ⌘↵ adı almadan uyguluyordu: tablo açıkken ⌘↵ odağı önce Apply'a verir, tıklama gibi. (2) Koşul penceresi Escape ya da yana tıklamayla yazılanı sormadan bırakıyordu: değişen koşul varsa sorar, kendi Cancel'ı sormaz. (3) Sunucu yokken F5'te soldaki listenin hatası "Let the changes go?" sorusunun üstüne pencere açıyordu: açık bir pencere varken liste hatasını yalnız alt çubuk söyler (`showListError`). |
| 2026-12-23 | **İnceleme turlarını bağımsız bir Claude ajanı yapar** | Buğra: "3A yap". `gpt-6.3-astra` artık ChatGPT hesabıyla çalışmıyor; ajan 31. turu aynı istemle yaptı ve gerçek bir hata buldu. İstem ve kopya aynı (`checks/codex-round.md`); düzeltmeleri yazan oturum turu kendisi yapmaz. |
| 2026-12-23 | **Geliştirmeye uzun bir ara** | Buğra: "1A yap ... uzun süre artık bunun üzerinde geliştirme yapmayacağız". `180c84c`'deki üç küçük düzeltme sürüm beklemez: v0.4.8 yeni düzeltmeler birikince çıkar. Derleme klasörleri (Mac 4,2 GB, winpc 25,3 GB) ve Mac'teki test sunucularının verisi silindi: ilk derleme birkaç dakika sürer, `tools/test-mysql.sh start` ve `tools/test-postgres.sh start` deneme verisini yeniden kurar. |

## v0.1 (2026-12-05): bitti

- Bağlantı listesi: ekle, düzenle, sil, dene; şifre saklama ya da her açılışta sorma; TLS.
- Ağaç: veritabanları, tablolar, view'lar; filtre.
- Tablo satırları: sayfa başına 100 satır, WHERE koşulu (tek ifade, `;` reddedilir), sütuna göre sıralama.
- Hücre düzenleme: çift tık ya da sağ tık menüsü (düzenle, NULL yap, geri al, kopyala); değişen hücre sarı;
  Kaydet / Vazgeç; kaybolacak değişiklik varsa önce sorar.
- SQL sekmesi: CodeEditor (minimal görünüm, js-components'a eklendi), seçili metni ya da hepsini çalıştırır, her
  ifadenin sonucu, hatalı ifadenin hatası, Stop.
- Kısayollar: ⌘R / F5, ⌘↵, ⌘S, ⌘T. Açık ve koyu tema (sistemden).
- Kontroller: `cargo test` (8 birim, 6 sürücü, 5 proje testi), clippy temiz, pencere kontrolü 32 PASS.
- Windows (2026-12-05, winpc): kurulum dosyası derlendi ve kuruldu (masaüstü kısayolu), `cargo test` ve pencere
  kontrolü MySQL 8.4.11 ile ALL PASS. Pencere kontrolünün güvenlik politikası denemesi WebView2'de yanlış FAIL
  veriyordu (kontrol betiği DevTools ile çalışır, o sürece metin kod olarak çalışabilir): deneme sonraki bir göreve alındı.

## v0.2 (2026-12-05): bitti

- **Satır ekleme ve silme**: Add row (gerekli hücreler kırmızı "required", otomatik / varsayılan değerler soluk),
  Delete tuşu ya da menü; yeni satır yeşil, silinen kırmızı ve üstü çizili; hepsi tek Save'de.
- **Tablo yapısı**: Rows / Structure düğmesi; sütunlar (tip, null, anahtar, varsayılan, extra, yorum) ve `CREATE`
  ifadesi (indeksleriyle).
- **Dışa aktarma**: tablonun (koşulun bütün sayfaları) ya da sorgu sonucunun CSV'si (Excel için UTF-8 işareti) veya
  SQL `INSERT` ifadeleri.
- **Sorgu geçmişi**: araç çubuğunda History; bağlantının son 25 sorgusu, yaşlarıyla; seçilen sorgu boş sekmeye ya da
  yeni sekmeye gelir; bağlantının geçmişi silinebilir.
- **SSH tüneli**: anahtar dosyası (parolalı ya da parolasız) veya şifreyle; SSH sırrı Keychain'de; bilinmeyen sunucu
  anahtarı için "Trust this SSH server?" sorusu; TLS tünel üstünden gerçek sunucu adıyla doğrulanır.
- Kontroller: `cargo test` (18 birim, 10 sürücü, 5 proje testi; tünel testleri kendi SSH sunucusuyla), clippy temiz,
  pencere kontrolü macOS ve Windows'ta (winpc) ALL PASS.

## v0.3 (2026-12-05): bitti

Konu: her gün kullanılan bir editör ve ilk indirilebilir sürüm. Buğra'nın onayı: 2026-12-05.

0. **Veri güvenliği** (bitti, 2026-12-05): yukarıdaki karar; README'de "Your data".
1. **İlk indirilebilir sürüm** (taslak hazır, 2026-12-05): `build.yml` ilk koşusunda dört sistemde geçti; `v0.2.1`
   etiketi taslak Release'i yaptı (9 dosya: macOS `.dmg` Intel ve Apple Silicon, Windows `-setup.exe` 2.9 MB / `.msi`,
   Linux `.deb` / `.rpm` 4.3 MB, `.AppImage` 79 MB: WebKitGTK içinde). `v0.3.0` taslağı 2026-12-05'te yapıldı,
   yayınlanmadı (v0.3.1 de); v0.3 düzeltmelerinden sonra ilk yayın `v0.3.2` (kararlar tablosu). Kalan, Buğra'nın
   onayıyla yayınlandı (2026-12-06): önce winpc'de kurulu 0.3.0'ın üstüne kuruldu (güncelleme olarak, pencere temiz),
   yayın notu ilk sürüm için yazıldı (indirme, imzasız uygulamanın sorusu, ne yaptığı).
2. **SQL tamamlama** (bitti, 2026-12-05): CodeEditor v26.12'ye öneri listesi eklendi (js-components `ce60a69`,
   davranış testleriyle); Ozden DB sekmenin veritabanının tablolarını, sütunlarını (tek sorgu: `database_columns`) ve
   MySQL fonksiyonlarını verir. `customers.` yazınca o tablonun sütunları türleriyle; yapı değişince adlar yenilenir.
   Not: macOS'ta Ctrl+Space iki klavye düzeninde dil değiştirir; liste yazarken zaten açılıyor.
3. **Şema düzenleme** (bitti, 2026-12-05): Structure'da "Change" menüsü (sütun ekle, indeks ekle / sil, tabloyu
   yeniden adlandır / sil), bir sütuna çift tık veya sağ tık (değiştir, sonrasına ekle, sil), ağaçta sağ tık (yeni
   tablo). İfadeyi Rust yazar (`core/src/mysql_schema.rs`: tür kelime kelime okunur, kişinin yazdığı olduğu gibi
   girmez), diyalog onu gösterir, düğmeyle çalışır. Katı `sql_mode`'da: değeri kesecek bir tür değişikliği hata verir,
   veri kalır. Tam yazılamayan sütun (generated, başka ifade varsayılanı, spatial) kilitli: SQL sekmesinde değişir.
   Kanıt: örnek tabloların her sütunu yeniden yazılınca tablo hiç değişmiyor (`core/tests/schema.rs`).
4. **CSV içe alma** (bitti, 2026-12-05): tablonun altında "Import": dosya, ilk satır başlık mı, ayraç (ilk satırdan
   bulunur), ilk 10 satırın önizlemesi, her değerin gideceği sütun (adına göre eşlenir). Tek transaction'da 500'lük
   `INSERT`'ler, katı `sql_mode`: kötü bir değer hepsini durdurur, satırının numarası söylenir, hiçbiri yazılmaz.
   MyISAM'da satır satır yazılır, kaç satırın kaldığı söylenir. Sadece UTF-8 (Excel'de "CSV UTF-8"). Kanıt: dışa
   aktarılan tablolar geri alınınca sağlama toplamları aynı (`core/tests/import.rs`). `LOAD DATA LOCAL` değil.
5. **Yabancı anahtarlar** (bitti, 2026-12-05): Structure'da "Foreign keys" listesi (tablonun anahtarları ve ona
   işaret edenler, ON DELETE / ON UPDATE; çift tık öbür tabloyu açar). Bir hücreye sağ tık: "Open customers where
   id = 8" ve "Open orders where customer_id = 8": bağlı satırlar kendi sekmesinde, koşulu Rust yazar
   (`core/src/mysql_links.rs`: tırnak, ters bölü, satır sonu, baytlar her `sql_mode`'da aynı anlamda). Silinen bir
   satıra ON DELETE CASCADE / SET NULL ile işaret eden tablo varsa Save önce sorar ("The rows of order_items ... are
   deleted too"). Kanıt: `core/tests/links.rs`, pencere kontrolünde Cancel hiçbir şey yazmıyor, Save zinciri siliyor.
6. **Sekmeleri hatırlamak** (bitti, 2026-12-05): bağlantı yeniden açılınca açık tablolar (koşullarıyla), SQL
   sekmeleri (metinleriyle) ve açık olan sekme geri gelir. `tabs.json`'da bağlantı başına (`src-tauri/src/tabs.rs`);
   değişiklik durulunca ve bağlantı kapanırken yazılır. Parola taşıyabilecek bir metin (geçmişin kuralı) yazılmaz;
   bağlantı silinince sekmeleri de silinir. Pencere kontrolünde kapatıp açınca geri geliyor.
7. **Aynı anda düzenleme** (bitti, 2026-12-05): Save, değişen her hücreyi ızgaranın okuduğu değerle karşılaştırır
   (`RowChange.old`, `<=>`; metin ikili collation'da, harfin büyüklüğü de sayılır). Başka bir oturum o hücreyi
   değiştirdiyse hiçbir şey yazılmaz, hata satırı ve sütunu söyler; satır silindiyse "not in the table any more".
   Float, JSON ve baytlar karşılaştırılmaz (metinleri yazılan değer olmayabilir). Kanıt: `core/tests/conflicts.rs`
   (örnek tabloların her hücresi ve zor türler okunduğu değerle kaydedilince yanlış çakışma yok: float, latin1, enum,
   en büyük BIGINT, saniye kesirleri, eski tabloların sıfır tarihleri...; büyük-küçük harf değişikliği yakalanıyor).
8. **SQL sekmesine kendi oturumu** (bitti, 2026-12-05): her SQL sekmesi ilk Run'da kendi bağlantısını açar (havuzdan
   değil: havuz 4 bağlantı) ve sekme kapanana dek tutar (`core/src/mysql_sessions.rs`). `START TRANSACTION` ile
   `COMMIT` ayrı Run'larda olabilir; açık transaction sonuç başlığında "Transaction open · Roll back · Commit" olarak
   görünür. Sekme, bağlantı veya pencere kapanırken sorulur (pencere için `core:window:allow-destroy`); oturumu
   bitiren her şey açık transaction'ı geri alır, asla commit etmez. Sunucunun kapattığı oturum: transaction yoksa
   sessizce yeniden açılır, varsa o Run hiçbir şey çalıştırmaz ve kaybı söyler. Açık transaction varken sorgunun
   dışa aktarımı reddedilir (başka bağlantıdan okur, değişiklikleri görmez). macOS'ta ⌘Q da sorar: uygulama
   menüsünün Quit'i bizim (`src-tauri/src/menu.rs`), pencereyi kapatma düğmesi gibi kapatır; sistemin Quit'i
   durdurulamıyordu. Dock'un Quit'i ve oturum kapatma hâlâ sormaz (sistem beklemez); sunucu transaction'ı geri alır.
   Kanıt: `core/tests/sessions.rs` (5 test), pencere kontrolünde sekme, bağlantı, pencere ve menünün Quit soruları.
9. **Logo** (bitti, 2026-12-05): Codex çizdi (gpt-6.1-sol): koyu kare içinde bir veritabanı silindiri, orta katmanı
   sarı (düzenlenen hücre, minimal temanın değişiklik rengi). Yuvarlak köşeli 824 px gövde, 1024 tuval;
   `cargo tauri icon` ile `src-tauri/icons/`; sayfada `ui/images/logo.png`, README'de `docs/images/logo.png`.
10. **Hakkında** (bitti, 2026-12-05): araç çubuğunun sağında ⓘ: sürüm, "Made with" (basic.js, OzdenUI, OzdenUI for
    Tauri, OzdenUI skill, Tauri ve Rust), Buğra Özden (bug7a.github.io), kaynak kod. Bağlantılar sistemin
    tarayıcısında: `tauri-plugin-opener`, izin yalnızca `bug7a.github.io`, `github.com/bug7a` ve `tauri.app`
    adreslerine (pencere kontrolü başka bir adresin reddedildiğini sınar). README'de "Made with" bölümü.
- Kontroller: `cargo test` (31 birim, 23 sürücü, 5 proje testi; katı olmayan sunucu ve `NO_BACKSLASH_ESCAPES`
  kanıtları), clippy temiz, pencere kontrolü macOS'ta ve Windows'ta (winpc, 59 adım) ALL PASS, CI üç sistemde yeşil.
  winpc'de 0.3.0 kurulu.
- **v0.3 düzeltmeleri** (2026-12-06, /hatabul'un 6 hatası ve CSV): satır sonlu değer çok satırlı bir alanda açılır
  (tek satırlık alan satır sonunu siliyordu; ⇧Enter yeni satır, `\r\n` korunur, karışık satır sonu SQL sekmesinde
  değişir), ⌘S iki kez tek kayıt, geç açılan bağlantı sonra seçilenin yerini almaz (handle'ı kapatılır), Enter / F2 /
  menü tuşuyla hücre düzenleme, Cancel'dan sonra WHERE alanı uygulanan koşulu gösterir, şifre saklama kutusu sonradan
  işaretlenince şifre sorulur ve kayıtlı şifreye 1045 gelince yeniden sorulur; CSV içe alma uzun satırları
  max_allowed_packet'e göre böler (`core/tests/packet.rs`). Pencere kontrolü penceresi üstte açılır (macOS onu başka
  uygulamanın arkasında açınca WebKit kare çizmiyordu).
- **v0.3.2** (2026-12-06, v0.3.1 taslağından sonra): çok satırlı hücrenin alanı kitin TextAreaField'ı (çıplak görünüm:
  başlıksız, sayaçsız, en az harf yok, sınır yok, minimal ScrollBar; js-components `ad2cda4`, `maxLength: 0` = sınır
  yok); el yapımı textarea kalktı. Bağlantı seçimi: sıra numarası artık açık bağlantı kapanmadan önce alınıyor (SSH
  tüneli yavaş kapanırken seçilen ikinci bağlantı kaybediyordu; macOS CI buldu).

## Web sitesi (2026-12-06)

- Bu depoda değil: js-components `__projects/webpage-ozden-db/` (dosyalar, demo, yayın, yeni sürüm adımları onun
  `readme.md`'sinde). **Yayında** (2026-12-06, v0.3.2 ile): https://bug7a.github.io/ozden-db/ (bu deponun `gh-pages`
  dalı, `tools/make-site.sh`'ın kopyası). SEO: başlık ve açıklama farkları söylüyor (3-5 MB, tek transaction), hreflang
  (en, `?lang=tr`), canonical dile göre (`site.js`), JSON-LD (son sürüm, logo, ekran görüntüsü), `sitemap.xml` (kök
  `robots.txt`'de, bug7a.github.io), demo `noindex`, deponun "website" alanı siteye gider.
- **v0.4.0 için hazır, yayında değil** (2026-12-07): metinler üç türü söylüyor (başlık "Your database, in a quiet window"), boyutlar 4-6 MB, `SITE_CONFIG` 0.4.0 ve dosya boyutları, og-image, sitemap. Yayın sırası: önce Buğra v0.4.0 taslağını yayınlar, sonra "yayınla" deyince site `gh-pages`'e gider (indirme bağlantıları v0.4.0'a gider: taslakta çalışmaz).
- Demo bu pencere: `ui/index.html?dark` ve `ui/sample.js`. Sitenin çağırdığı adlar: `App.tree.expand`, `databaseKey`,
  `openTableTab`, `App.open`.

## Sıradaki işler (2026-12-07, Buğra'nın seçtiği üç iş)

Sıra: önce ızgara, sonra SSH agent, sonra SQLite, en son PostgreSQL. Her iş bitince commit + push; bir sürüm
(etiket, taslak, yayın) her seferinde Buğra'ya sorulur. Önerilen sürümler v0.4 / v0.5 / v0.6 idi; Buğra
dördünü tek sürümde istedi: **v0.4.0** (kararlar tablosu).

1. **Izgara** (bitti, 2026-12-07; "Daha sonra" 6): ilk o, çünkü uygulamanın en çok kullanılan yeri ve veritabanının türünden bağımsız:
   SQLite ile PostgreSQL bitmiş bir ızgaraya gelir. Bugün DataTable tek satır seçiyor (oklar, Home / End, Enter);
   `ui/table-tab.js` çift tıkla hücreyi yazdırıyor, sağ tıkla tek değeri kopyalıyor. Yapılacak üç şey:
   - sütun genişliğini başlığın kenarından sürüklemek (genişlik, tablonun sekmesiyle hatırlanır);
   - birden çok satır seçmek (Shift / Cmd-Ctrl + tık, Shift + ok, Cmd-Ctrl + A) ve Cmd-Ctrl + C ile TSV olarak
     kopyalamak (bir tabloya yapıştırılır; sütun adları seçenekle);
   - hücreler arasında klavyeyle gezmek (oklar hücreden hücreye, Tab sonrakine, Enter / F2 yazar, Escape bırakır).

   Önce kit: js-components `comp/data-table.js`, her biri davranış testiyle; sonra buradaki `components.min.js`
   yenilenir. Kiti kullanan diğer uygulamalar da kazanır.

   Yapıldı (2026-12-07, js-components `868d38d`): DataTable'a `multiple` (Shift / ⌘-Ctrl + tık ya da ok, ⌘A),
   `canSelectCell` (seçili hücrede halka; ←/→, Tab, Shift+Tab), ⌘C ve tarayıcının copy olayı (TSV; tek satırda
   seçili hücre), `getSelectedText(1)` / `copySelection(1)` sütun adlarıyla, sütunda `resizable` (başlığın kenarı,
   başlığının sığdığından dar olmaz), `setColumnWidth`, `scrollToRow`; örnek `data-table-6.htm`, 3 davranış testi.
   Burada: tablo sekmesi ve SQL sonucu bunları kullanıyor; Enter / F2 seçili hücreyi yazar (ilk seçimde kişinin
   yazdığı ilk sütun, otomatik id değil); Delete seçili satırların hepsini işaretler (hepsi işaretliyse geri alır);
   sağ tık menüsü seçili satırlarla çalışır ("Copy the 3 rows", "... with the column names", "Delete the 3 rows");
   sürüklenen genişlikler sekmeyle `tabs.json`'a yazılır (`widths`, v0.3'ün dosyası da okunur: Rust testi). Pencere
   kontrolüne 6 adım. Odak halkası (tablo klavyeyle odaklanınca) satırların altında kalıyor, yarı saydam seçili
   satırların solunda ince bir çizgi olarak görünüyordu: aynı gün düzeldi, halka artık satırların üstünde bir kutu,
   tablonun çevresinde her yerde aynı (DataTable, js-components'te kendi commit'i).
2. **SSH agent** (bitti, 2026-12-07; "Daha sonra" 2): küçük ve kendi başına bir iş. russh 0.66'nın `AgentClient`'ı hazır: macOS ve
   Linux'ta `SSH_AUTH_SOCK` soketi, Windows'ta OpenSSH agent'ın borusu (`\\.\pipe\openssh-ssh-agent`) ve Pageant.
   Bağlantı formunda SSH'ın kimlik seçeneklerine üçüncüsü: "SSH agent". Windows'ta "OpenSSH Authentication Agent"
   servisi varsayılan olarak kapalı: bulunmazsa pencere bunu söyler. Test projenin kendi test SSH sunucusuyla ve
   testin başlattığı geçici bir agent'la (geçici bir anahtar); kişinin agent'ına ve anahtarlarına dokunulmaz.
   PostgreSQL'den önce, çünkü onun bağlantıları da aynı tünelden geçer.
   Yapıldı (2026-12-07): dosyanın yerine değil, yanına (Buğra'nın sorusu: dosyayı seçen hep olur, AWS'nin `.pem`
   dosyası, agent'ı olmayan bir bilgisayar, agent'ta çok anahtar). `SshSettings.useAgent` (v0.3'ün dosyasında yok:
   false). Formda SSH kullanıcısının yanında "Log in with": Password / Key file / SSH agent; agent'ta dosya ve şifre
   alanları gizli, yerine bir cümle; SSH sırrı ne sorulur ne saklanır (önceden saklanan Save'de silinir). Rust:
   `connect_agent` (macOS / Linux `SSH_AUTH_SOCK`; Windows'ta `SSH_AUTH_SOCK`'un ya da OpenSSH'ın borusu, sonra
   Pageant), agent'ın anahtarları sırayla sunulur (sertifikalar da), agent imzalar; agent yoksa, boşsa, sunucu hiçbir
   anahtarı kabul etmezse ya da birkaç anahtardan sonra keserse (MaxAuthTries) ne yapılacağını söyleyen bir hata.
   Testler `TestSshAgent` ile (Unix: testin klasöründe bir soket): iki anahtardan ikincisi girer, tanınmayan anahtar
   ve boş agent; pencere kontrolü `SSH_AUTH_SOCK`'u kendi agent'ına çevirir: test bağlantısı, kayıt (`useAgent`), şifre
   sorulmadan açılış ve satırlar. Windows'ta agent elle denenmedi (winpc'de OpenSSH agent servisi açılınca).
3. **SQLite** (bitti, 2026-12-07; "Daha sonra" 3; uygulamayı yaklaşık 1 MB büyütür): `Driver` trait'inin sunucusuz ilk denemesi.
   Bağlantı bir dosya (şifre, SSH, port yok); ağaçta tek veritabanı (dosya), altında tablolar ve view'lar. Test için
   sunucu gerekmez: geçici bir dosya, üç sistemde CI. Karar gerekecek: birincil anahtarı olmayan tablo MySQL'deki
   gibi salt okunur mu, yoksa `rowid` ile mi düzenlenir (`WITHOUT ROWID` tablolar hariç). SQLite'ta
   `sql_safe_updates` yok: SQL sekmesinde her satırı değiştirebilecek ifadeyi kendimiz bulup sorarız.
   Yapıldı (2026-12-07; Buğra "Önce SQLite": v0.4 etiketinden önce, sürüm yine sorulur): rusqlite 0.37 `bundled`
   (SQLite 3.50, uygulamanın içinde). Karar: anahtarsız tablo `rowid` ile düzenlenir (DB Browser for SQLite gibi);
   ızgarada bir sütun olarak görünür (bir sütunun adı `rowid` ise `_rowid_` ya da `oid`). Rust: `core/src/sqlite.rs`
   (dosya, ağaç: tek veritabanı `main`, sayfalar, değerler: tam sayı ve metin olduğu gibi, real en kısa tam metniyle,
   blob bayt; her SQL sekmesine kendi bağlantısı, Stop `interrupt`), `sqlite_save.rs` (Save tek `BEGIN IMMEDIATE`,
   her ifade tam bir satır, eski değer hem değer hem metin olarak karşılaştırılır: `COLLATE NOCASE` bir sütunda harf
   büyüklüğü de görülür; import), `sqlite_schema.rs` (yapı, indeksler, yabancı anahtarlar, `row_filter`, yapı
   değişikliği: sütun yalnız sona eklenir, değiştirmek yalnız ad: tip / NULL / varsayılan yeni tablo ister, pencere
   SQL sekmesini söyler). "Her satır" denetimi: `UPDATE` / `DELETE` için `EXPLAIN QUERY PLAN`, üst katta `SEARCH`
   yoksa sorulur. MySQL ile ortak ızgara parçaları `core/src/grid.rs`'e taşındı; SQL dışa aktarma SQLite'ın
   okuduğu biçimde (`SqlDialect`). Dosya yoksa hata, asla boş bir veritabanı açılmaz; yeni dosya ayrı bir komut
   (`new_sqlite_file`, var olan dosyanın üstüne yazmaz). Pencere: bağlantı formunda Kind (MySQL / SQLite); SQLite'ta
   sunucu alanlarının yerine File, "Choose..." ve "New file..." (sistemin açma / kaydetme penceresi, yeni izin yok);
   şifre ne sorulur ne saklanır, SSH yok; durum çubuğu "SQLite 3.50.2 · dosya"; SQL tamamlamada SQLite'ın
   fonksiyonları; yapı penceresinde SQLite'ın yapamadığı alanlar gizli. Testler: `core/tests/sqlite.rs` (16 test,
   sunucusuz; CI'da Windows'ta da), pencere kontrolüne 13 adım (yeni dosya, aynı dosya ikinci kez yapılmaz, Test,
   olmayan dosya, kayıt, şifresiz açılış, sorguyla iki tablo, Refresh'te ağaç, ızgarada `0.1`, Save, `rowid` ile
   Save). Yolda bulunan: Refresh (F5) açık bir veritabanını tablolarıyla yeniden çizmiyordu (MySQL'de de): ağaç
   onları bir daha istemiyordu; `loadDatabases` açık ve tablosuz veritabanının tablolarını yükler.
   Boyut (macOS, release): uygulama 7.4 MB'tan 9.1 MB'a, sıkıştırılmış 3.6 MB'tan 4.6 MB'a (6 Aralık yapısına göre;
   ızgara ve SSH agent da içinde): SQLite yaklaşık 1 MB indirme; README'deki "3 to 5 MB" geçerli, kurulu 9 MB.
4. **PostgreSQL** (bitti, 2026-12-07; "Daha sonra" 3): ağaca bir kat eklenir (veritabanı, şema, tablo); başka bir
   veritabanı başka bir bağlantı demek; Stop sunucunun iptal anahtarıyla; değerler yine metin. SQLite'ta yazılan
   "her satır" denetimi burada da kullanılır. Testler projenin kendi PostgreSQL'inde (MySQL'deki gibi kendi portu,
   ör. 5433); bilgisayardaki bir PostgreSQL'e (5432) hiçbir test dokunmaz.
   Yapıldı (2026-12-07; Buğra "Go to PostgreSQL"; sürüm yine sorulur): tokio-postgres 0.7 (saf Rust; TLS rustls +
   ring + webpki-roots, SSH tünelinde sertifika sunucunun adıyla). Kararlar: bir bağlantı tek veritabanı açar (boşsa
   `postgres`); ağaçta MySQL'in veritabanlarının yerinde şemalar (`pg_*` ve `information_schema` yok), sayfa
   `public`'i açar; birincil anahtarı olmayan tablo salt okunur (`ctid` güncellemede değişir). Rust:
   `core/src/postgres.rs` (bağlantı havuzu, sayfalar: her sütun `::text`, extended protocol, koşulda ikinci ifade
   olamaz; SQL sekmesi simple query, `NOTICE`'lar uyarı; oturumlar, Stop iptal anahtarıyla; dışa aktarma `READ ONLY`
   bir cursor'la), `pg_save.rs` (Save tek transaction, `lock_timeout` 10 s: başka oturumun tuttuğu satırda sonsuza
   dek beklemez; her ifade tam bir satır; eski değer metniyle karşılaştırılır; değerler metin parametresi; import),
   `pg_schema.rs` (yapı katalogdan, `createSql` katalogdan yazılır; yapı değişikliği tek transaction, `lock_timeout`
   5 s; sütun tipi değişmeden önce değerler denenir: kesilecek ya da yuvarlanacak bir değer varsa sayısı ve bir
   örneğiyle durur; auto increment = identity, eklenince sıradaki sayı en büyük değerden sonra), `pg_sql.rs`
   (ifadeleri PostgreSQL gibi böler: `$$` metinler, `E''`, iç içe yorumlar). "Her satır" denetimi: `UPDATE` /
   `DELETE` / `WITH` için `EXPLAIN (FORMAT JSON)` (`enable_seqscan` kapalı, geri alınan bir transaction ya da
   savepoint içinde: hiçbir şey çalışmaz), değiştirilen tablo baştan sona taranıyorsa sorulur. Pencere: Kind'da
   PostgreSQL (port 5432, kullanıcı `postgres`; tür değişince öbür türün portu ve kullanıcısı kendiliğinden
   değişir), SQL tamamlamada PostgreSQL fonksiyonları, yapı penceresinde yer ve ON UPDATE gizli, `name(10)` örneği
   yalnız MySQL'de. Testler: `core/tests/postgres.rs` (13 test; `shop` yalnız okunur, yazanlar `ozden_test`
   veritabanında kendi şemalarında), pencere kontrolüne 14 adım (Test, olmayan veritabanı, kayıt, açılış, şemalar,
   durum çubuğu, değerler, Save ve geri, her satır sorusu, oturum, yapı, SSH tüneli). CI: Linux'ta `postgres:18`
   konteyneri, macOS'ta Homebrew `postgresql@18` + `tools/test-postgres.sh`; Windows'ta `tools/test-postgres.ps1`
   (sonradan, aynı gün: CI'da runner'ın PostgreSQL'i, winpc'de EnterpriseDB ZIP'i 18.7: 13 test geçti).
   Yolda bulunan (pencere kontrolü buldu): sayfa sorgusu sütunları `::text` ile okuyunca `ORDER BY "id"` sonucun
   metin sütununa gidiyordu (1, 10, 100, 1000...); her değer kendi adını alıyor (`value_0`...), sıra tablonun
   sütunuyla. Boyut (macOS, release): uygulama 9.1 MB'tan 9.6 MB'a (+0.5 MB), `gzip -9`
   ile 4.9 MB: README'deki "3 to 5 MB" indirme geçerli, kurulu uygulama 10 MB.
5. **Yayından önce son işler** (bitti, 2026-12-07; Buğra'nın seçtiği: /hatabul'un dört hatası, ızgaranın dört eksiği,
   iki öneri, sitede bir satır):
   - Hatalar (`a4a9500`): VACUUM'un yeniden numaraladığı bir rowid başka bir satırı değiştirebiliyordu (artık her hücre
     okunan değerle karşılaştırılır ve silmede de); sıralanan sütun adı değişince sayfa açılmıyordu (anahtara döner);
     PostgreSQL'de json / xml / point... sütununa göre sıralama hata veriyordu (`::text`); sayfa değişince satırlar
     yeniden sayılıyordu (sayı yalnız gerektiğinde: `knownTotal`).
   - Izgara: uzun süren sayfada LoadingScreen (minimal) ve **Stop**; yeni bir sayfa eskisinin sorgusunu durdurur
     (`a2d2403`; MySQL `KILL QUERY`, PostgreSQL iptal anahtarı, SQLite `progress_handler` + durdurma bayrağı); hücre
     menüsünde **Filter by this value** (koşulu Rust yazar), **First** / **Last** sayfa düğmeleri (`459c79b`).
   - **New table** diyaloğunda sütunlar baştan yazılır (ad, tür, Required; `0bdc1fd`); `createTable` `columns` alır.
   - Demoda MySQL'in yanında PostgreSQL ve SQLite örnek bağlantıları (aynı tablolar, her türün tırnakları, türleri ve
     ifadeleri; ilki açılışta seçilir: `c637f0e`). "Yeni sürüm var" bildirimi istenmedi.
   - Sitenin meta satırına "No account, no tracking" / "Hesap yok, izleme yok" (yayımlanmadı).
   - Stop'un boşluğu kapandı (aynı gün, Buğra'nın seçtiği): MySQL ve PostgreSQL'de satırlar ile COUNT arasına düşen bir
     Stop sunucuda hiçbir şey bulmuyordu, COUNT sonuna kadar koşuyordu. Artık Stop sayfanın kaydını işaretler
     (`grid::Running`), sayfa her ifadesinden önce bakar.
6. **SQL'e iki kolaylık** (2026-12-07, Buğra'nın seçtiği 1A ve 1B; sürükle-bırak bir sorgu kurucusu yerine):
   - **JOIN ... ON önerisi**: SQL sekmesi veritabanının yabancı anahtarlarını da yükler (`database_foreign_keys`, en
     çok 5 000); `JOIN customers c ON` yazılıp boşluk basılınca liste kendiliğinden açılır, ilk satır anahtarın koşulu
     (`c.id = o.customer_id`, iki yönde de; çok sütunlu anahtar `AND` ile). Tırnak gerektiren bir ad önerilmez (sayfa
     SQL yazmaz; PostgreSQL'de büyük harfli ad da).
   - **Open as SQL**: tablo görünümünde `WHERE`'in yanında; görünen satırların `SELECT`'ini (koşul, sıra, anahtar,
     `LIMIT` / `OFFSET`) Rust yazar (`page_sql`, `grid::page_sql_text`), yeni bir SQL sekmesinde açılır.
7. **Tür alanına liste, dar sekme** (2026-12-07, Buğra'nın seçtiği 1A ve 2):
   - Sütun diyaloğunda ve New table satırlarında tür alanı serbest kalır (`varchar(80)`, `enum(...)`, kullanıcı
     türleri), yanındaki ▾ o türün sık türlerini açar (`COMMON_TYPES` in `schema-dialog.js`); seçilen türün uzunluğu
     seçili gelir, üzerine yazılır. Düz SelectBox seçilmedi: uzunluk, enum, dizi ve kullanıcı türlerini alamaz.
   - En dar pencerede (820 px) kaydedilmemiş bir değişiklik varken alt çubuk taşıyordu ("Ac", "In" kesik): alt çubuk
     780 px'ten darsa Add row, Import ve Export simge olur (adları balonda): SmartButton'un `setLabelText("")`'i
     onu simge düğmesine çevirir (js-components'te aynı gün eklendi; önce her birinin bir simge ikizi vardı). Aynı
     eşikte WHERE çubuğundaki Open as SQL de simge olur (adı altta balonda): 700 px'lik pencerede koşul alanı 130 px'ten
     224 px'e çıktı (Buğra'nın seçtiği 1A).
8. **Değer penceresi, Show SQL, yapıyla dışa aktarma, kesik başlıklar** (2026-12-07, /kalitekontrol'ün 1, 2 ve 3A'sı;
   Buğra'nın seçtiği):
   - **Değer penceresi** (`ui/value-dialog.js`): yazılamayan bir hücre (view, birincil anahtarı olmayan PostgreSQL
     tablosu, karışık satır sonu) çift tıkta artık yalnız durum çubuğunda neden yazılamadığını söylemiyor: değerin
     tamamı bir pencerede, okunur ve kopyalanır (Copy). JSON hücresi de çift tık / Enter ile bu pencerede açılır:
     seviyeleri ayrı satırlarda, sayılar sunucunun yazdığı gibi; Apply'da JSON değilse neden söylenir, değişiklik
     Save'e kadar bekler. Hücre menüsünde "Open the value…" / "Show the whole value…". SQL sonucunun hücresi çift tık
     ya da Enter ile aynı pencerede (yalnız okunur). JsonEditor neden değil: "Kararlar".
   - **Show SQL**: kaydedilmemiş değişiklik varken alt çubukta, Discard'ın yanında. Save'in çalıştıracağı ifadeler
     (`START TRANSACTION` / `BEGIN` ... `COMMIT`), değerleri içine yazılmış (Save onları parametre olarak ayrı
     gönderir); Rust yazar (`save_sql`: Save'in sınamaları önce, `grid::fill_marks`), pencerede Copy ve Save. MySQL'de
     satırlı metin tırnak içinde okunur; ters bölü ve diğer kontrol karakterleri hex (her `sql_mode`'da aynı anlam).
     Dar sekmede simge olur.
   - **SQL with CREATE TABLE…**: tablonun Export menüsünde (view'da ve sorgu sonucunda yok); önce tablonun `CREATE`'i
     (indeksleriyle; başka tabloya giden yabancı anahtar varsa "önce şu tabloları yapın" yorumu), sonra satırlar;
     `DROP TABLE` yazılmaz. SQLite'ta tablonun trigger'ları satırlardan sonra (testin bulduğu: önce yazılan bir
     trigger geri okunan her satırda çalışıp başka tabloyu değiştiriyordu; sqlite3 `.dump` ve mysqldump da böyle).
   - **Kesik başlıklar** (js-components `comp/data-table.js`): sütununa sığmayan bir başlığın tamamı fare üstüne
     gelince balonda (Tooltip, minimal / minimalDark); sığan başlıkta balon yok.
   - Testler: `core/tests/` her türde (SQLite'ta ve PostgreSQL'de gösterilen SQL çalıştırılınca Save ile aynı
     satırlar; yapılı dışa aktarma boş bir dosyada / şemada tabloyu yeniden yapar; view reddedilir), pencere kontrolüne
     adımlar (Show SQL, değer penceresi, JSON, menüler).
9. **SQL renkleri, DataTable'a taşınanlar, JSON tablosu** (2026-12-07 akşam, Buğra'nın üç sorusu):
   - **Show SQL** CodeEditor'de, SQL renkleriyle, yalnız okunur (pencere 860 px; Rust notları 72 harfte satır yapar).
     Kitte `START TRANSACTION` / `BEGIN` / `COMMIT` / `ROLLBACK` artık anahtar kelime (SQL sekmeleri de boyar).
   - **DataTable** (kit, hepsi varsayılan kapalı): `getCellOfEvent`, `onRowDoubleClick`, `onContextMenu` (sağ tık,
     menü tuşu / Shift+F10), `paintCell` + `paintCells()`, `sortRows: 0` (sıralamayı sunucu yapar). Ozden DB'nin
     kendi yazdıkları (findCell, keepPainted, sağ tık, menü tuşu) silindi.
   - **JSON tablosu**: değer penceresinde Text | Table (JsonEditor, `showViewSwitch: 0`: kitte yeni, kendi
     Table | JSON düğmesini gizler). Table, metin JavaScript'te harf harf geri yazılamıyorsa açılmaz ve nedenini
     durum satırında söyler (2^53'ten uzun sayı, `1.0`, sırası değişen ya da iki kez yazılan anahtar); tabloda
     9007199254740991'den uzun bir tam sayı reddedilir. Tablonun yazdığı Text'e döner, Apply ve Save onu yazar.
   - **macOS CI takılması: nedeni bulundu, WebKit'te** (asıl neden ve düzeltme: "Sıradaki işler (2026-12-12)" 21) (2026-12-08; 7a2048a'da "bulundu ve düzeltildi" erken
     yazılmıştı). 261422e'den beri macOS işi kabaca iki koşudan birinde düşüyordu (öncesinde 25 yeşil; runner imajı
     aynı). Sonsuz animasyonlar kalkınca seyrekleşti (sonraki koşularda kabaca dörtte bir), bitmedi. 11ceece'nin
     bütün iş parçacıklarının yığını gösterdi: ana iş parçacığı WebKit'in ekran yenilemesinde
     (`RemoteScrollingCoordinatorProxyMac::displayDidRefresh`) "WebCore: Scrolling" iş parçacığını bekliyor, o da
     (`RemoteLayerTreeEventDispatcher::mainThreadDisplayDidRefresh`) ana iş parçacığını; her karede süreli beklemeler.
     Async bir komutun cevabı tokio'nun bir işçisinden gider: wry orada `didReceiveResponse` çağırır, WebKit o işçiyi
     `WTF::callOnMainRunLoopAndWait` içinde ana döngü onu alana dek bekletir; ana döngü almaz, cevap sayfaya varmaz.
     Bizim kodumuz değil, veritabanı değil, IPC'nin postMessage'a geçmesi de değil (f7ce0f3'ün satırı hiç görünmedi).
     Yalnız ekran kartı olmayan bir macOS sanal makinesi gösteriyor; uygulama gerçek Mac'te sağlam. Tanı satırları
     (`TIMES`, `STACK`, `IPC`) pencere kontrolünde kalıyor. Kural CLAUDE.md'de ("No animation without end").
     `tests.yml`: macOS pencere kontrolü düşerse örnek veri (MySQL ve PostgreSQL) yeniden yüklenip en çok üç kez koşar
     (uyarıyla; 2026-12-11'de iki deneme üst üste düştü, üçüncü koşu geçti); gerçek bir hata her seferinde düşer.
   - **SQLite deneme dosyası** (2026-12-08, Buğra'nın seçtiği 1A): `./tools/test-sqlite.sh make` (Windows'ta
     `tools\test-sqlite.ps1 make`) `.test-sqlite/shop.sqlite`'ı yeniden yapar: test sunucularının dükkânı, aynı satırlar
     (`tools/sample-shop-sqlite.sql`, SQLite'ın türleriyle: NUMERIC, JSON, BLOB, DATETIME, izin verilen kelimeler için
     CHECK). Dosyayı uygulamanın SQLite'ı yapar (`core/examples/sample_sqlite.rs`): sqlite3 programı gerekmez; yalnız
     kendi sabit yolundaki dosyayı siler. Test: örnek uygulamanın SQLite'ında çalışır, satırları ve bağları tam.
   - **v0.4 Windows'ta** (2026-12-08, Buğra'nın seçtiği): winpc'de pencere kontrolü b82327c ile 198 adım, ALL PASS
     (ızgara, PostgreSQL, SQLite, Show SQL dahil; MySQL 8.4.11 ve PostgreSQL 18.7 test sunucuları, sonra kapatıldı).
     Windows derlemesinin tek uyarısı (kullanılmayan `rustc-demangle`) bcc6c41'de gitti. SSH agent Windows'ta hâlâ
     elle denenmedi.
   - **Başka sunucular** (2026-12-08, Buğra'nın seçtiği 1: sitede "çalıştığı sunucular" satırı, önce denenerek):
     `servers.yml` her push'ta çekirdeğin testlerini ve pencere kontrolünü MySQL 8.0, MariaDB 10.11 / 11.4 ve
     PostgreSQL 14 / 16 / 17'ye karşı koşar (GitHub konteynerleri; `tools/sample-shop.sql` artık MariaDB'ye de yüklenir:
     WITH RECURSIVE yerine sayı tablosu, JSON metin olarak, MariaDB'nin collation'ı kendi yorumunda). MySQL 8.0 ve
     PostgreSQL 14 / 16 / 17 ilk koşuda geçti. MariaDB üç gerçek hata gösterdi, düzeldi: JSON sütunu (`LONGTEXT` +
     `CHECK (json_valid())`) metin sanılıyordu (JSON penceresi açılmıyordu) ve sütun değiştirilince CHECK'i
     düşüyordu; kendi CHECK'i olan başka bir sütunda da düşerdi (artık kilitli); boş varsayılanı `NULL` yazısı olan
     VARBINARY sütunu gereksiz kilitleniyordu. Site ve README yalnız geçen sunucuları sayar.

10. **Hücre düzenleyicileri, yapıştır, yabancı anahtar, baytlar, sistemden açılan dosya** (2026-12-09, Buğra'nın
   "önerdiğin tüm geliştirmeleri yap"ı; kit değişiklikleri js-components c3cdf5d, 3d1b65f):
   - **Hücre düzenleyicisi** (4f12a41): hücre TextField minimal'de yazılır, yalnız sütunun aldığını alır
     (`ui/cell-values.js`: sayıda harf, olmayan gün, decimal(12,2)'ye sığmayan basamak, unsigned'da eksi, varchar'ın
     uzunluğu; uyarı noktası ve nedeni durum çubuğunda; boş sayı ya da tarih NULL; oklar tam sayıyı BigInt ile
     sayar). Kitte `maxLength: 0` sınırsız (c3cdf5d). PhoneField / NumberField / CurrencyField değil: kendi
     biçimlerini dayatırlar (34b2484 3e8bf0e'de geri alındı).
   - **Yapıştır** (4f12a41): satırlarda Cmd / Ctrl + V panodaki metni seçili hücreye yazar, yazılmış gibi denetlenir
     (JSON JSON olmalı, sayıda "NULL" NULL); hücre menüsünde Paste, Ozden DB'nin son kopyaladığı değerle (kopyalanan
     NULL, NULL kalır).
   - **ENUM ve evet / hayır** (4f12a41): SelectBox (MySQL'de türünden, PostgreSQL'de pg_enum'dan; tinyint(1),
     boolean, SQLite BOOLEAN; sütun alıyorsa NULL da listede).
   - **Tarih** (4f12a41): DatePicker düğmesi (Alt + Aşağı da); seçilen gün yalnız tarihi değiştirir, saat kalır.
   - **Yabancı anahtar** (4d206e9): tek sütunlu yabancı anahtarın hücresi o tablonun satırlarından seçilir (ilk 50
     satır, anahtar ve adını veren sütun); yazılan metni sunucu arar (`search_filter`, üç sürücüde), kısa listede
     COUNT okunmaz. Kitte SelectBox `onSearch(self, text)` (3d1b65f).
   - **Baytlar** (7e74159): hücre menüsünde "Load from a file…" ve "Save to a file…"; seçilen dosyanın baytları
     Rust'ta kalır (bir anahtarla, 64 MB'a kadar), sayfaya yalnız ilk 16 bayt gelir; Show SQL'de ilk 32 bayt ve
     uzunluk. Eski değer denetimi baytlarda da: uzunluk + ilk 16 bayt (aynı boyda ve aynı başlangıçlı başka bir dosya
     fark edilmez). Değer penceresinde resim (PNG, JPEG, GIF, BMP, WebP; 16 MB'a kadar). Üç türde test.
   - **Sistemden açılan SQLite dosyası** (07111cb): Finder / Explorer'da çift tık ya da "Birlikte aç": `.sqlite`,
     `.sqlite3`, `.db3` (macOS'ta ve MSIX'te `.db` de, yalnız seçenek olarak). Aynı dosyanın kayıtlı bağlantısı, yoksa
     dosyanın adıyla yeni bir bağlantı açılır. Tek uygulama (`tauri-plugin-single-instance`): ikinci açılış dosyasını
     açık olana verir. Her yerden gelebilen dosya için SQLite `trusted_schema` kapalı, `DEFENSIVE` açık (test:
     `writable_schema` reddedilir, trigger ve view çalışır). Gerçek çift tık elle denenmedi (pencere kontrolü
     yolu sayfaya verir); MSIX bildirimi değişti, Store'daki ilk gönderim eskisiyle.
   - **Örnek veri tabanı sürümün eki** (Buğra'nın seçtiği): depoya bir .sqlite konmadı (açıp değiştiren herkesin
     deposu "değişti" görünür, her güncelleme geçmişe 500 KB ekler, SQL ile dosya ayrılır). `build.yml`'ın `sample`
     işi `tools/sample-shop-sqlite.sql`'den uygulamanın SQLite'ıyla `sample-shop.sqlite`'ı yapar ve taslağa koyar
     ("Run workflow"da çalışmanın eki olarak kalır). README'de "Getting it"te, sürüm notunda bir satır. v0.4.1'den
     sonraki ilk sürümde gelir; o zaman sitenin indirme bölümüne de bir bağlantı (js-components
     `__projects/webpage-ozden-db`).
   - **Örnek veri tabanı uygulamanın içinde** (Buğra'nın seçtiği 1A; sürüm eki de kalır): ilk ekranda "New
     connection"ın yanında **Try a sample**, SQLite bağlantısının penceresinde **Sample shop**. Rust
     (`sample_sqlite_file`) dükkânı uygulamanın veri klasörüne `sample-shop.sqlite` olarak bir kez yapar (SQL
     uygulamanın içinde, yaklaşık 6 KB; `.part` dosyasıyla, yarım dosya kalmaz), sonra aynı dosya; sayfa "Sample shop"
     adlı bağlantıyla açar. Testler: çekirdekte dosya tam ve üzerine yazılmaz, pencere kontrolünde açılır ve ikinci
     basış yeni bağlantı yapmaz.
   - **Temiz örnek** (Buğra'nın seçtiği 1A): örnek artık testlerin dükkânı değil, `tools/sample-database.sql`: 600
     müşteri (24'ünün fotoğrafı: küçük PNG'ler), 40 ürün, 1.200 sipariş, 2.400 kalem, `order_totals` view'u;
     `odd "name`, `log_lines`, 2^53'ü aşan sayı yok. Sürümün `sample-shop.sqlite`'ı da bu (`sample_database`
     örneği); `./tools/test-sqlite.sh make` testlerin dükkânını yapmaya devam eder.
   - **Codex'in hata raporu** (2026-12-11, git geçmişinde: `git show e48aac1:hata-rapor-codex.md`): yedi bulgunun yedisi de gerçekti; her biri eski
     kodda kırmızı olan bir testle düzeltildi.
     - *SQLite, metin sütunu*: `1e20` gibi bir metin sayıya çevrilip `1.0e+20` oluyordu. Rapor yalnız anahtarı
       görmüştü (yanlış satıra yazma); aynı kök kaydedilen değeri, CSV'yi, çakışma denetimini, "Filter by this
       value"yu ve DEFAULT'u da bozuyordu. Artık değer sütunun türüne göre bağlanır (`column_value`).
     - *SQLite, SQL dosyası*: her değer hücrenin kendi türüyle yazılır (`StoredValue`), sütunun türüyle değil.
     - *PostgreSQL, hata alan transaction*: `COMMIT` sessizce geri alma oluyor, sayfa "Committed" diyordu. Şimdi "Not
       saved" der, sekme açık kalır ve çalıştırma orada durur (psql devam ederdi: kopyalandı sanılan satırları silen
       bir `DELETE` sonra gelebilir).
     - *SQL dosyası, üç tür*: üretilen sütunlar yazılmaz. PostgreSQL: `OVERRIDING SYSTEM VALUE`, serial'ın sequence'i
       ve sonraki numaralar dosyada (yalnız "SQL with structure"da: yalnız satırlar var olan bir tabloya gider, onun
       numarası ileride olabilir).
     - *İçe aktarma*: tablonun sessizce almadığı satır (`ON CONFLICT IGNORE`, trigger) içe aktarmayı durdurur; hiçbir
       şey yazılmaz. Satırı başka tabloya yönlendiren eski usul bir trigger da buna girer (Save zaten reddediyordu).
     - *PostgreSQL, `PRIMARY KEY ... INCLUDE`*: INCLUDE sütunları anahtar sayılmaz.
     - *Raporda yoktu*: `--yorum` (boşluksuz) ile başlayan WHERE'siz bir `DELETE`, "her satırı değiştirir" sorusu
       sorulmadan çalışıyordu (`first_word`).
     - *Bilerek yapılmadı*: SQL sekmesindeki bir sonucun SQL dosyası üretilen sütunları yazar (sonucun tablosu
       bilinmez; geri yüklerken açık bir hata verir). PostgreSQL'de ENUM gibi özel türler tablonun dosyasında yok.
   - **Codex'in ikinci hata raporu** (2026-12-11, git geçmişinde: `git show 190f790:hata-rapor-codex.md`): yedi bulgunun
     yedisi de gerçekti; her birinin eski kodda kırmızı olan bir testi var (yapıştırmanınki pencere kontrolünde).
     - *MySQL, yeni sütun türü*: sunucu katı modda da `12.345`'i `12.35` yapıyor, `DATE`'te saati atıyor, `CHAR`'da
       sondaki boşluğu siliyordu. `ALTER TABLE` geri alınamaz; değerler önce iki geçici tabloda yeni türe ve geri
       çevrilir, aynı dönmeyen varsa değişiklik durur (`mysql_type.rs`). Kuralları Rust'ta yazmak yerine sunucuya
       denetmek seçildi: her tür ve sürümde sunucunun kendi dönüşümü. Bir milyon satır yaklaşık 4 sn; kayıpsız
       olduğu belli türlerde (`VARCHAR(80)` → `VARCHAR(120)`) hiç okunmaz.
     - *SQLite, türsüz anahtar*: sayfada `5` ile `'5'` aynı görünür; böyle tablo artık `rowid` ile düzenlenir (ızgarada
       bir `rowid` sütunu çıkar, dosyalara yazılmaz). BLOB anahtarlı tablolar da böylece düzenlenebilir oldu.
       `WITHOUT ROWID` + türsüz anahtar eski hâliyle kaldı: rowid yok, çok nadir.
     - *CSV, tek sütun*: boş satır artık NULL'dur. Elle yazılmış bir dosyanın sonundaki fazla boş satır da NULL bir
       satır olur; sessizce satır kaybetmeye yeğlendi (PostgreSQL'in COPY'si de böyle okur).
     - *MySQL, sondaki boşluk*: eski değer bayt bayt karşılaştırılır (`utf8mb4_bin` boşlukları sayıyordu).
     - *"NULL" yapıştırma*: kopyadan sonra başka bir pencereye geçildiyse ya da sayfada bir metin kopyalandıysa sorulur:
       boş değer mi, "NULL" kelimesi mi. Panoya gizli bir tür koymak denenmedi: `writeText` onu taşımaz, üç web
       motorunda da ayrı denemek gerekirdi.
     - *PostgreSQL, bölümlenmiş tablo*: dosyada (ve Structure'daki CREATE'te) bütün bölümler, sınırları, kendi kısıtları
       ve indeksleriyle yazılır.
     - *SQL sekmesi, uzun sayılar*: düzeltme kitte (`DataTable.compareNumbers`), kit yeniden alındı.
     - *Raporda yoktu*: PostgreSQL'de büyük / küçük harfe bakmayan bir collation'da (`deterministic = false`) başka
       oturumun `a` → `A` değişikliği görülmüyordu.
     - *Sonra, Buğra'nın seçtiği*: PostgreSQL'in tür denetimi de aynı sayıyı kabul eder (`10` → `numeric(10,2)`'de
       `10.00`); metinden sayıya geçiş reddediliyordu. `0012`, `1e3`, `+5` yine durur: sayı o harfleri geri vermez.
   - **Codex'in üçüncü hata raporu** (2026-12-11, `hata-rapor-codex.md`'nin şimdiki hâli): yedi bulgunun yedisi de
     gerçekti. Güvenlik kapsam dışıydı (OpenAI'ın süzgeci ilk koşuyu durdurdu); o bölüme ayrıca bakıldı.
     - *SQLite, `UPDATE ... FROM`*: plandaki herhangi bir `SEARCH` yetiyordu; artık değişen tablonun kendisi anahtarla
       bulunmalı. Adı ifadenin metninden okunur (`sqlite_plan.rs`), çünkü plan takma adı yazar. Görünümde eski kural.
     - *Stop*: koşu baştan sona izlenir: bağlantı yeniden kurulurken (15 sn'ye kadar) ve PostgreSQL planı kilit
       beklerken de. Sayfa 20 denemeden sonra sessizce vazgeçiyordu; artık koşu bitene kadar sorar.
     - *MySQL, `autocommit = 0`*: kopan oturumun yerine açılan her ifadeyi hemen kaydeder; önce söylenir. Ayarı sessizce
       yeniden kurmak seçilmedi: değişkenler ve geçici tablolar da gitti, kişi bunu bilmeli.
     - *Sorgunun dışa aktarılması*: sekmenin oturumunda, salt okunur işlemde. Dosya yazılırken o sekmede Run çalışmaz,
       durum çubuğu nedenini söyler; başka bir SQL sekmesi kullanılır.
     - *Dosya sütunlu tablo*: sayfa ilk 16 baytı ve boyutu ister (120 fotoğraf × 2 MB: 247 MB geliyordu). Büyük
       dosyaları dosyanın kendisine göre sıralamak MySQL'de yine "Out of sort memory" verir: sunucunun sınırı.
     - *Pencere kapanışı*: sekmelerin bekleyen yazımı kapanmadan önce biter. *Yabancı anahtar listesi*: ilk liste
       gelmeden yazılan ad, adlar sütunu öğrenilince yeniden aranır.
     - *Güvenlik bölümünde bulunan*: SQL dosyasının başındaki yorumlara adlar olduğu gibi yazılıyordu; adında satır
       sonu olan bir tablo dosyaya komut katabiliyordu (mysqldump'taki CVE-2016-5483'ün aynısı).
     - *Yanında bulunan*: parola saklamayan bir bağlantı da parola deposuna gidiyordu; deposu olmayan bir Linux'ta
       hiçbir bağlantı, SQLite dosyası bile açılamıyordu. Ayar dosyaları artık bütün olarak yazılır (`.part`).
     - SSH anahtar denetimi, TLS, parolalar, sayfaya yazılan metinler ve SQL alıntılama okundu: sorun bulunmadı.
     - *Sonra, Buğra'nın seçtiği*: kopan oturum her yeniden açıldığında sonucun üstünde tek satır not (`sessionNote`):
       SET'ler, değişkenler ve geçici tablolar gitti. Hata değil, sorgu çalışır. `autocommit` kapalıysa eskisi gibi
       hiçbir şey çalışmadan söylenir. Yanında bulunan: ağ geç gelip ilk yeniden bağlanma başarısız olunca kopma
       unutuluyordu; `autocommit = 0` varken sonraki INSERT hemen kaydediliyor, ROLLBACK geri alamıyordu.
  - **Codex'in dördüncü hata raporu** (2026-12-11, `git show 029bf24:hata-rapor-codex.md`): kapsam geri alınamayan yazma yollarıydı (yapı değişikliği, CSV içe
    aktarma, uygulamanın kendi dosyaları). On üç bulgunun on üçü de gerçekti; her biri test sunucusunda ya da geçici
    bir SQLite dosyasında denendi.
    - *SQLite*: `UNIQUE ON CONFLICT REPLACE` eski satırı ve ona bağlı satırları siliyordu; Save ve içe aktarma
      `INSERT OR ABORT` / `UPDATE OR ABORT` yazar. `DROP TABLE` önce satırları sildiği için başka tablonun
      `ON DELETE CASCADE`'i onları da siliyordu: satırı bağlı bir tablo silinmez (NO ACTION zaten durdurur). Bir
      yabancı anahtarın kullandığı tek benzersiz indeks silinmez.
    - *Yuvarlama*: MySQL (katı modda da) ve PostgreSQL `12.345`'i `DECIMAL(8,2)`'ye `12.35`, `12.5`'i INT'e `13`,
      `10:00:00.6`'yı DATETIME'a `10:00:01` olarak hatasız yazar. İçe aktarma böyle bir değerde satırını söyleyip
      durur; varsayılan değer de türüne sığmazsa reddedilir (ortak kural: `grid.rs` `kept_digits`). Codex yalnız
      ondalığı bulmuştu; tam sayı ve saniye kesri yanında bulundu.
    - *MySQL, JSON*: metinden JSON'a geçişte 16+ basamaklı ondalık DOUBLE'a yuvarlanıyordu. Sunucu uzun sayılı
      satırları seçer, Rust her sayıyı DOUBLE'ın en kısa yazımıyla karşılaştırır: JavaScript'in yazdığı
      `0.30000000000000004` geçer, `123456789.123456789` durur. Yalnız düzenli ifade çok yanlış alarm veriyordu.
    - *MySQL*: içe aktarma oturumu `NO_AUTO_VALUE_ON_ZERO` (dosyadaki 0 kimliği korunur, mysqldump gibi).
      Tetikleyicisi MyISAM'a yazan InnoDB tablosu: hata mesajı ve içe aktarma penceresi orada kalanı söyler
      (`keptByTriggers`; tetikleyicinin metninde adı geçen tablolar, bir CALL'ın yazdığı görülmez).
    - *PostgreSQL*: tür denetimi metinleri `COLLATE "C"` ile karşılaştırır (noktalamayı yok sayan ICU collation'da
      `AB-` → `varchar(2)` kesiliyordu).
    - *Dosyalar*: her yazma kendi `.part` dosyasını açar (`<dosya>.<pid>-<n>.part`, yalnız yoksa): Firefox'un
      indirdiği `rows.csv.part` siliniyor, aynı hedefe iki dışa aktarma birbirine karışıyordu.
    - *Sayfa*: içe aktarma başlığı önce aynı yazılan sütuna gider (`sku` / `SKU`); sekmeler yazılamazsa hata görünür
      ve pencere kapanmadan sorar; yapı penceresi yalnız gösterdiği ifadenin değişikliğini çalıştırır (önizleme
      gelmeden basılan düğme önce yenisini gösterir).
    - *Aynı gün, `/hatabul` ile bulunan*: değer penceresi hücrenin reddettiğini (`12.345`) alıyordu; Delete'e basılan
      değişmiş satır Keep ile eski değerine dönüyordu.
  - **Codex'in beşinci hata raporu** (2026-12-12, `git show 52d161c:hata-rapor-codex.md`): kapsam kayıtlı
    bağlantılar, SSH tünelinin işleyişi ve dördüncü turun düzeltmeleriydi; her bulguya "ne sıklıkla" satırı da
    istendi. Sekiz bulgunun sekizi de gerçekti; çoğu iki işin üst üste binmesinde ya da nadir bir biçimde.
    - *SSH*: ağ gidip gelince (VPN, uyku) tünelin SSH oturumu ölüyor, sürücünün yeni bağlantıları hep ona gidiyordu:
      bağlantı yeniden açılana dek hiçbir sorgu çalışmıyordu. Tünel artık bir sonraki bağlantıda aynı anahtar
      denetimiyle yeniden giriş yapar (oturum kapalıysa ya da kanal 10 sn'de açılmazsa); SSH şifresi bağlantı açıkken
      bellekte kalır, veritabanının şifresi gibi. Test: kesilip onarılan bir kablo.
    - *Bağlantılar*: açılırken düzenlenen ya da silinen bağlantının geç gelen cevabı yerini alıyordu (eski sunucuya
      bağlı kalma, silinenin açılması); kapanırken başka bir bağlantı seçilince kaydetme eskisini geri seçiyordu;
      sekmeleri okunmadan bırakılan bağlantı boş bir listeyi onların üstüne yazıyordu; bağlantı değişirken yazılamayan
      sekmeler sessizce gidiyordu (artık sorar). Pencere kontrolünde beş adım.
    - *Dördüncü turun düzeltmelerinde kalanlar*: yuvarlama denetimi ayraçsız saati (`20261211123456.600`) ve
      PostgreSQL'in negatif ölçeğini (`numeric(2,-3)`: `12500` → `13000`) görmüyordu; SQLite'ta NOCASE bir benzersiz
      indeks, yabancı anahtarın dayandığının yerine sayılıyordu; MySQL'in JSON denetimi uzun metinli geçerli bir
      belgeyi zaman aşımıyla reddediyordu (sunucudaki düzenli ifade 50.000 harfte süresini dolduruyor: 8 KB'tan uzun
      metin artık Rust'ta denetlenir).
    - Yanında görülen: PostgreSQL, ağ gidip gelince ilk sorguda "connection closed" der, ikincisi yeni oturumda
      çalışır (SSH'siz de aynı; kopma hatayla söylenmiş olur).
  - **Codex'in altıncı hata raporu** (2026-12-12, `git show d0cd5c2:hata-rapor-codex.md`): kapsam değerlerin
    okunması, kopyalanması, kaydedilmesi ve dosyadan geri gelmesiydi. On bir bulgudan sekizi düzeltildi; üçü açık.
    - *MySQL*: düz `FLOAT` metin protokolünde 6 basamakla geliyordu (`16777217` → `16777200`): ızgara ve dışa aktarma
      onu `DOUBLE` olarak okuyup aynı FLOAT'un en kısa metnini yazar. SQL dosyası `NO_BACKSLASH_ESCAPES` olan bir
      oturumda satır sonlarını harf olarak bırakıyor, tırnakta duruyordu; `TIMESTAMP`'ler başka saat diliminde kayıyordu:
      dosya mysqldump gibi `sql_mode`'u (ters bölü kaçışları, `NO_AUTO_VALUE_ON_ZERO`) ve `time_zone` `+00:00`'ı kurar,
      sonda geri verir (TIMESTAMP'ler UTC okunur; CSV oturumunun diliminde kalır). JSON sütununa giden, `DOUBLE`'ın
      değiştireceği bir sayı (`123456789.123456789`) Save'de ve içe aktarmada artık durur.
    - *PostgreSQL*: sekmede `SET bytea_output = escape` ya da `DateStyle 'SQL, DMY'` dışa aktarmayı bozuyordu (baytlar
      harf olarak, 3 Nisan `03/04/2026`): dışa aktarma işlemi kendine ISO tarih, hex bytea ve tam float basamağı kurar
      (`SET LOCAL`); sonuç kaçışlı bytea'yı da bayt olarak okur.
    - *Sayfa*: boşluklu bir tarih (`' 2026-12-11 '`) hücrede açılıp kapanınca boşluksuz bir değişiklik oluyordu; değer
      penceresinin Copy'si NULL'u boş metin, `\r\n`'yi `\n` yapıyordu. Pencere kontrolünde iki adım.
    - *Açık kalan üçü de kapandı* (aynı gün, sekizinci turla): SQLite'ta tür taşımayan CSV'nin yazımından sonra
      hangi sütunların türünün kaybolacağı söylenir (`retyped`); türsüz sütunda kopyalanan metin `'5'` metin kalır
      (`numberTexts`, `isText`); JSON penceresinin Table görünümü JavaScript'in yuvarlayacağı sayıyı almaz (kit'in
      `JsonEditor`'üne `exactNumbers`), Text'te yazılır.
    - Yanında görülen: CI'ın sunucu matrisi (PostgreSQL 14) `numeric(2,-3)` testinde 5. turdan beri kırmızıydı
      (negatif ölçek 15'te geldi): o kısım artık 15 ve sonrasında çalışır.
  - **Yedinci tur** (2026-12-12): Codex'in turu (her satırı değiştiren sorguların sorulması, ifadelerin bölünmesi,
    birden çok ifadeli çalıştırma ve işlem durumu) OpenAI'nin siber filtresine takıldı, rapor yazmadı; bıraktığı
    denemeler üç sunucuda çalıştırıldı ve sonuçları tek tek doğrulandı.
    - *Düzeltilen*: PostgreSQL ilk kelimeyi MySQL'in tarayıcısıyla okuyordu: iç içe bir yorumdan sonraki
      `DELETE FROM t` sorulmadan çalışıyor, `COMMIT` notu susuyordu; `EXPLAIN ANALYZE DELETE FROM t` sorulmadan
      siliyordu; `BEGIN ATOMIC ...; END` gövdeli bir fonksiyon ilk `;`'de bölündüğü için yazılamıyordu; `\r` ile biten
      bir `--` yorumu arkasındaki ifadeleri sessizce yutuyordu. MySQL: `DELETE FROM t; -- not` sorulmak yerine
      "tek başına çalıştır" diyordu.
    - *Sonra kapandı*: MySQL metni sunucuya bir kerede veriyordu: Stop, `SLEEP()` / `BENCHMARK()`'ı hatasız bitiriyor ve
      sunucu arkasındaki ifadeleri (bir `COMMIT` de) çalıştırıyordu; `DELIMITER` bilinmiyordu. Artık ifadeler tek tek
      gönderilir (`mysql_sql.rs`); bedeli ifade başına bir gidiş geliş.
    - *Açık kalan*: SQLite'ta `INSERT OR ROLLBACK` ya da bir tetikleyicinin `RAISE(ROLLBACK)`'ı açık işlemi geri alır;
      hata görünür ama işlemin gittiği ayrıca söylenmez.
    - Tasarım gereği (değiştirilmedi): sunucunun kendi kuralı (`sql_safe_updates`: anahtarda aralık, `LIMIT`),
      tetikleyici, prosedür ve fonksiyon içindeki silme, `TRUNCATE`, `REPLACE` / `ON CONFLICT DO UPDATE`, bir birleşmeyle
      (`USING`, `FROM`) bulunan satırlar.

  - **Codex'in sekizinci hata raporu** (2026-12-12, `git show 817e925:hata-rapor-codex.md`): kapsam günlük
    yollardı (yapı penceresi, büyük dosya aktarma, binlerce satırlı tabloda sayfalar). Sekiz bulgunun sekizi de
    doğrulandı ve düzeltildi; her birinin testi ya da pencere adımı eski kodda kırmızı. 100.003 satırlık (220 MB) aktarma
    üç motorda da çalıştı (en fazla 42 MB bellek).
    - *Veri kaybı*: SQLite'ta `Ürün` ve `ürün` ayrı tablolardır, anahtar yanlışına bağlanınca silme denetimi susuyor ve
      CASCADE satırları siliyordu; MySQL'de yeni satıra yazılan 0 kimliği sıradaki sayı oluyordu (sütun sonradan
      AUTO_INCREMENT yapılırken de); CSV'deki `2`, `ENUM`'un ikinci değeri oluyordu (Save'de `SET` de); TEXT → JSON'da
      iki kez yazılmış anahtarın bir değeri kayboluyordu (Save ve aktarmada, PostgreSQL `jsonb`'de de).
    - *Sayfalar*: anahtarsız tabloda eşit değerli satırlar iki sayfada görünüyor, bazıları hiç görünmüyordu.
      PostgreSQL'de büyük tablo (`shared_buffers`'ın dörtte birinden fazla) hiç sıralanmadan da karışıyordu: tarama
      öncekinin kaldığı yerden başlıyor.
    - *Öbürleri*: PostgreSQL sütununa sığmayan varsayılan kabul ediliyor, sonraki yeni satır yazılamıyordu; boş satırla ya
      da 8 KB'tan uzun tırnaklı alanla başlayan CSV ayraç seçilemeden reddediliyordu; yeniden adlandırılan tablonun açık
      bağlı sekmesi eski adı açıyordu.
    - Yanında görülen: test sunucusunun MySQL'i ikili günlükle 5,6 GB biriktirip diski doldurmuştu (`--skip-log-bin`).

  - **Dokuzuncu tur yerine sistemli test** (2026-12-12, Buğra: "1, 3 yap"): `core/tests/round_trip/`. Her sütun türü
    (MySQL 40 kadar, PostgreSQL 55 kadar, SQLite 21) kendi değerleriyle ve 160 yazılı metinle her yoldan geçer:
    kopyala-yapıştır ve Save, Show SQL, CSV, SQL dosyası, sorgu sonucunun dosyası, varsayılan değer, yeni tür, anahtarla
    bulma, "bu değere göre süz". Kural tek: değer olduğu gibi varır ya da bir hatayla reddedilir.
    İlk çalışmada 36 yolun çoğu kırmızıydı; hepsi yeşil (yaklaşık 150 saniye). Bulunanlar **v0.4.3'te de var**:
    - *Yazılan değer*: hangi metnin sessizce başka bir değer olduğu tek tek kapatılıyordu (her tur birkaç tane). Artık üç
      motorun Save'i, CSV'si ve varsayılan değeri tek kapıdan geçer (`written.rs`): `11.12.2026` PostgreSQL'de 12 Kasım,
      `10:11:12` MySQL'in `DATE`'inde 2010-11-12 oluyordu; bir saat dilimi ya da saat sessizce düşüyordu; `money`'de `1,5`
      15 oluyordu; SQLite 64 biti aşan sayıyı yuvarlıyordu.
    - *Yeni tür* (MySQL): deneme `INSERT ... SELECT` ile yapılıyordu, `ALTER TABLE` ise bir FLOAT'u, DECIMAL'i, JSON'u
      başka türlü çevirir. Artık aynı `ALTER` geçici kopyada gidip gelir. PostgreSQL: `-1` → `oid` (4294967295),
      `time with time zone` → `time` durur.
    - *Yapı penceresi*: baytların varsayılanı (`0x41`) dört harf olarak yazılıyordu; emoji'li bir yorum MySQL'de `?`
      oluyordu; emoji'li `ENUM` ya da varsayılanı olan bir sütun yeniden yazılınca `?` oluyordu (artık kilitli); SQLite'ın
      STRICT tablosu türüne uymayan varsayılanı alıyor, sonraki her yeni satır yazılamıyordu; SQL sekmesinde silinen bir
      sütun yeniden eklenince "duplicate column name" diyordu.
    - *SQL sekmesi*: MySQL'in `FLOAT`'u sonuçta 6 basamakla geliyordu (`mysql_exact.rs`: ikili protokol).
    - *Süzme ve bulma*: FLOAT, JSON, sıfır tarih, türsüz sütunda `'5'`, UTF-8 olmayan metin kendi satırını bulmuyordu.
    - *Stop*: MySQL'de iki ifadenin arasına gelen bir Stop (sekmenin kendi sorguları, sorgunun hazırlanması) sunucuda boşa
      gidiyor, sorgu sonuna kadar çalışıyordu. Artık sorgu bitene kadar yinelenir (en çok 3 saniye); test onu 40 ayrı
      anda basar.
    - *Yalnız eski sunucularda* (CI'ın `servers.yml`'i buldu): MariaDB sığmayan bir `FLOAT(7,3)` varsayılanını 9999.999
      yapıyor, JSON olmayan bir varsayılanı JSON sütununa alıyor, `BIT(64)`'ü eksi sayı okuyordu.
    - Yanında görülen: MySQL havuzu boş bağlantı tutmuyordu, her istek yeni bağlantı açıyordu (bilgisayarın portları
      bitti): boş bağlantı artık 30 saniye durur.
    - Hücre bunların sık görülenlerini Save'den önce söyler (`cell-values.js`: saniyenin basamakları, `money`).

## Sıradaki işler (2026-12-12, Buğra'nın listesi)

Buğra'nın uygulamayı kullanırken yazdığı 20 fikirden kalanlar; numaralar o listenin numaralarıdır (1–9 bitti, yukarıdaki
karar tablosunda). Buğra: "tüm önerilerini plan'a ekle, 12A beğendim, önerdiğin sıra ile devam et". Sıra: 10, 11, koşul
penceresi (12–17), 18, 19, 20. Salt okunur bağlantı silmeden önce, yeni veritabanı içeri almadan önce gelir.

10. **Geri al (⌘Z)** (bitti, 2026-12-12: `ui/table-undo.js`; Discard da bir adım, ⇧⌘Z / Ctrl+Y yeniden yapar, alt çubukta bir
    düğme): kaydedilmemiş değişiklikleri adım adım geri alır: hücre, yeni satır, silme işareti, yapıştırma. Bir
    yapıştırma ya da çok satırlık bir silme tek adımdır. Save'den sonrasını kapsamaz: trigger'lar ve bağlı silmeler
    güvenle geri alınamaz. Yazılan bir alanın içinde ⌘Z metnin kendisinindir.
11. **Salt okunur bağlantı** (bitti, 2026-12-12: `core/src/read_only.rs`; SQL sekmesi yalnız okuyan ifadeleri çalıştırır,
    listede olmayan her ifade reddedilir): uygulama geneli değil, bağlantı başına (canlı sunucu kilitli, yerel olan açık). Adın yanında
    kilit. Engel düğmelerde değil, Rust'ta ve sunucu oturumunda. SQLite'ta tam koruma (dosya salt okunur açılır); MySQL ve
    PostgreSQL'de oturum salt okunur transaction'dadır, kesin güvence yine yalnız okuma yetkili kullanıcıdır: pencere
    bunu yazar.
12. **Koşul penceresi** (12–17 bitti, 2026-12-12: `core/src/filter.rs`, `ui/filter-dialog.js`, `ui/filter-values.js`; 12A,
    taslağı `_designs/ozden-db-where.htm`, js-components; Buğra beğendi): her koşul yerinde
    düzenlenen bir satır `[AND] [sütun] [ne sorulduğu] [değer] [×]`, altta Rust'ın yazdığı SQL'in önizlemesi. WHERE
    alanının üç düğmesinden ilki açar. SQL'i sayfa değil Rust yazar. Her tür ve her soru üç sunucuda denenir
    (`core/tests/round_trip`, `conditions`): sorulan değerin satırı bulunur, yazılan metin aynı koşula geri okunur.
13. **Sorular sütunun türüne göre**: hepsinde =, ≠, in a list, not in a list, is NULL, is not NULL; sayı ve tarihte <, ≤, >, ≥,
    between; metinde contains, starts with, ends with; JSON ve baytta yalnız NULL soruları. Saatli bir sütunda tek bir
    gün sorulunca satırın altında ne olduğu yazar ("Only the first moment of …", tek basışla bütün gün).
14. **In listesi**: bağlantılı sütunda id ve ad, ötekilerde sütundaki farklı değerler; aramalı, işaret kutulu, ilk 200 değer,
    okurken Stop. MySQL'de 64 KB'tan uzun bir metin listeye girmez (sıralama belleği yetmiyor).
15. **Üç tuzak**: AND ile OR karışınca parantezler açıkça yazılır (AND'ler bir çerçevede, çerçeve = parantez); between
    tarihte son günün saatlerini de kapsar; ≠ seçilince NULL satırların gizlendiği söylenir ve tek basışla eklenir.
16. **Elle yazılmış koşul**: pencere kendi yazdığını satır satır açar, tanımadığını tek bir SQL satırı olarak korur.
17. **Sağ tıkta** "Filter between…" ve "Filter by a list…": pencere, satırı hazır açılır.
18. **Yeni veritabanı ve silme** (bitti, 2026-12-12: `core/src/databases.rs`, `ui/database-dialog.js`; ağacın üstündeki + ya
    da sağ tık. PostgreSQL'in `CASCADE`'i başka bir şemadan bir şey götürürse silme geri alınır; MySQL'de bir yapı
    değişikliği başka bir oturumun kullandığı tabloyu artık 5 sn bekler, bir yıl değil): MySQL'de veritabanı, PostgreSQL'de ağaçta görünen şema (SQLite'ta yeni dosya zaten var).
    Silmek için adı elle yazılır; kaç tablo ve satır gideceği görünür, önce dışa aktarma önerilir. Sistem veritabanları
    silinemez; SQLite dosyası hiç silinmez, yalnız listeden çıkar.
19. **Veritabanını dışa aktarma** (bitti, 2026-12-12: `core/src/dump.rs` ve üç türün `*_dump.rs` dosyası,
    `ui/database-export.js`, `ui/work-dialog.js`; ağaçta sağ tık, silme penceresinde "Export it first…". Dosyayı `mysql`,
    `psql` ve `sqlite3` de çalıştırır; sonunda SHA-256 toplamı var. MySQL'in event'leri kapalı yazılır; rol adı geçen
    policy'ler, aggregate'ler ve SQLite'ın sanal tabloları dosyaya girmez ve söylenir): yapı + veri, yalnız yapı, yalnız veri; tablolar işaretlenerek seçilir. Hepsi aynı andaki
    hâliyle okunur. SQLite'ta doğrudan tam dosya kopyası da. Bitince tablo tablo satır sayısı ve dosyaya girmeyenler
    (kullanıcılar, yetkiler gibi). "Daha sonra" 9'un ayrıntıları geçerli: yabancı anahtar sırası, view'lar, trigger'lar.
20. **İçeri alma** (bitti, 2026-12-12: `core/src/restore.rs` ve üç türün `*_restore.rs` dosyası, `ui/database-import.js`;
    ağacın üstündeki + ya da sağ tık, "Import a database…"): varsayılan hedef yeni ve boş bir veritabanı (SQLite: yeni bir
    dosya), var olanın üstüne hiç yazılmaz; hata ya da Stop yarım kalanı kaldırır. "Yalnız veri" var olan tablolara tek
    transaction'da ekler, yalnız aynı ad ve türdeki sütunlara (dar bir sütun değeri sessizce yuvarlardı). Dosya önce baştan
    sona okunur: kesik, değiştirilmiş, başka türden ya da dışa aktarmanın yazmadığı bir deyim içeren dosya hiç başlamaz.
    İlk sürüm yalnız Ozden DB'nin yazdığı dosyaları alır (başka bir `.sql` dosyasının içinde `DROP DATABASE` bile
    olabilir). PostgreSQL'de dosyanın istediği eklenti kurulmaz, kuracak satır söylenir (bütün veritabanını ilgilendirir).
21. **macOS CI takılması: asıl neden ve düzeltme** (bitti, 2026-12-12): macOS zamanlayıcıları topluca çalıştırıyor
    (timer coalescing); GitHub'ın macOS 26 makinesinde 8 ms'lik bir bekleme 30 ms sürüyor (bu Mac'te 10 ms). WebKit çizdiği
    her karede ana iş parçacığında böyle süreli bekler: beklemeler bir kareden uzun olunca kuyrukta birikiyor, komutların
    cevapları arkalarında kalıyordu. `tests.yml` bu toplamayı kapatıyor (`sysctl kern.timer.coalescing_enabled=0`).
    Ölçüm (geçici bir dalda): eski ayarla 30 denemenin 22'si takıldı, yeni ayarla 48 denemenin hiçbiri. Üç deneme hakkı
    kalktı: kontrol bir kez koşar. Yanıp sönen imleç (WebKit, her yazı alanı) ekran yenilemesini sürekli çalıştırıyor, ama
    yalnız onu durdurmak takılmayı bitirmedi (18 denemenin 11'i yine takıldı). Pencere kontrolü "ResizeObserver loop"
    bildirimini artık hata saymıyor (48 denemenin birini düşürmüştü); beşten çok gelirse sayıyor.
22. **Soldaki filtre bütün veritabanlarına bakar** (bitti, 2026-12-12, Buğra: "öneri 1 yap"; `ui/app.js`,
    `readTablesForFilter`): açılmamış bir veritabanının tabloları yazmaya başlayınca birer birer okunur. Önce "No table has"
    deniyordu, tablo okunmamış bir veritabanındayken de. Okurken "Looking in the other databases…", okunamayan kalırsa
    "No table found, but 2 of 5 databases were not read". Okunamayan biri atlanır, üçüncü hatada durur. Yalnız adı tutan
    veritabanı tablolarının hepsini gösterir (boş açılıyordu); 500 tablodan sonra bulunanlar kapalı durur. Sistem
    veritabanları da aranır (`user`, `mysql`'de de bulunur).
23. **Veri kaybettiren hatalar: rastgele kullanıcı ve Codex** (2026-12-12, Buğra: "data kaybettirebilecek hatalar tamamen
    düzeltilmiş olmalı"). İki yol birlikte: **rastgele kullanıcı testi** (`checks/random-user/`: tohumlu, gerçek tuş ve
    fareyle ızgarayı kullanır; her adımda model, ekran ve tablo karşılaştırılır) ve **Codex** (gpt-6.3-astra) raporları.
    Her bulgu önce kırmızı bir testle gösterildi, sonra düzeltildi. En ciddileri:
    - Değer penceresi, sayfa arkada yenilenince değeri **başka bir satıra** yazıyordu.
    - COMMIT'in cevabı yolda kaybolunca Save "olmadı" diyordu; ikinci Save yeni satırları **iki kez** yazıyordu
      (`core/src/doubt.rs`: artık önce sunucuya sorulur). Bu düzeltmenin de açıkları vardı: aynı tabloyu açan ikinci bir
      sekmenin Save'i soruyu unutturuyordu; MySQL'de yeni satırın anahtarını değiştiren bir trigger ya da aynı Save'de silinip
      yeniden eklenen bir anahtar yanlış cevap veriyordu (`core/src/mysql_witness.rs`); SQL sekmesinin Commit düğmesi
      cevap kaybolunca "Not saved" diyordu.
    - ⌘S, sütunun kabul etmediği bir metni sessizce atıp "Saved" diyordu; Discard açık alanın metnini geri dönüşsüz
      siliyordu.
    - SQLite'ta çift tırnaklı yanlış bir sütun adı metin sayılıyordu: `DELETE ... WHERE id > 1 AND "stauts" <> 'done'`
      sorulmadan yanlış satırları siliyordu, bir view'un kullandığı sütun sessizce silinebiliyordu
      (`core/src/sqlite_names.rs`; `core/tests/random_database/` buldu). Dosyada çift tırnaklı metni olan eski bir view varsa
      aynı iki hata sürüyordu: kullanıcının yazdığı adlar artık o zaman da ad. `;;DELETE FROM t` sorulmadan çalışıyordu.
    - Silinen satır karşılaştırılmıyordu: başka bir oturumun o satırdaki değişikliği de gidiyordu.
    - Açık sekmelerin dosyası (`tabs.json`) bir an okunamazsa bütün bağlantıların SQL metinlerinin üzerine yazılıyordu;
      saklanmayan bir SQL metni (içinde "password" geçen, çok uzun) kapanışta sessizce gidiyordu: artık sorulur.
    - PostgreSQL 14 ve öncesinde bir sütun silinince ondan hesaplanan (generated) sütun da sessizce siliniyordu (rastgele
      veritabanı testi eski sunucuda buldu).
    - MariaDB'de bir `TIMESTAMP` sütunu NOT NULL yapılınca her NULL'a sessizce o anki saat yazılıyordu: NULL varken artık
      reddedilir (`mysql_type.rs`). Varsayılanı bayt olan bir tablo, MariaDB'nin dışa aktarmasını durduruyordu.
    - MySQL'de bir sütunun türü, başka bir oturum tabloyu açık bir transaction'da tutarken değiştirilince uygulama sonsuza dek
      bekliyordu (tabloyu okuyan herkes de arkasında): artık 5 saniye.
    - Veritabanı dosyası: PostgreSQL'de başka şemadaki partition'ların satırları eksikti, kalıtımlı tabloların satırları iki
      kez yazılıyordu; MySQL'de FLOAT varsayılanı 6 basamağa iniyordu; Stop'tan sonra trigger'ların yazdıkları
      söylenmiyordu.

    - Codex'in 13. turu (12 bulgu): önizlemeden sonra sütunlarının yeri değişen bir CSV dosyası değerleri **yanlış sütunlara**
      yazıyordu (`CsvImport.first_row`); PostgreSQL'de silinen bir sütun, başka sütunların da olduğu anahtarı, `CHECK`'i ya da
      indeksi sessizce götürüyordu; MySQL'de bir view'un ya da trigger'ın kullandığı sütunun (tablonun da) adı değişince view
      bozuluyor, trigger'lı tabloya hiç satır eklenemiyordu (`core/src/uses.rs`); satırlı bir açıklama, varsayılan ya da `ENUM`,
      yalnız sütunun adı değişince tek satıra iniyordu; koşullu bir SQL dosyası MySQL'de ekrandakinden **başka satırlar**
      yazıyordu (`core/src/mysql_moments.rs`); SQLite'ta bir satırı gösteren satırlar eksik görünüyordu (`link_filter`); hatalı
      bir koşuldan sonra ekrandaki satırlar yeni koşulun altında kalıyordu (dışa aktarma onu yazıyordu); koşul penceresi değişiklik
      yokken başka satır bulabiliyordu (`code = 0012`), bir domain'i metin olarak karşılaştırıyordu.
    - Codex'in 14. turu (13 bulgu) yalnız bu düzeltmelere baktı ve onların açıklarını buldu: cevabı kaybolan bir Save, yazdığı
      yeni satırlardan birini başka bir oturum silmişse "yazılmadı" sayılıp ötekileri iki kez yazıyordu (artık birkaç satıra
      birden bakılır); önizlemeden sonra değişen bir CSV, sütun adları aynıysa fark edilmiyordu (boyut ve saat de
      karşılaştırılır: `CsvFile`); `TIMESTAMP`'li bir sorgunun dosyası, tablo bu arada değişmişse eski sütunlarla yazılıyordu;
      PostgreSQL'de bir partition'ın kendi anahtarı, silinen sütunla gidiyordu; başka bir tablonun trigger'ının yazdığı sütun
      ya da tablo, adı değişince o trigger'ı bozuyordu (`uses.rs` metni artık kelime kelime okur); "ya da NULL" diyen iki
      sınır tek bir aralığa iniyor, NULL satırları kayboluyordu; SQLite'ta `'5'` ile `5`'in bağlantıları birbirinin satırını
      açıyordu, eklenen bir sütun eski bir view'un çift tırnaklı metninin yerine geçiyordu; COMMIT'ten sonra kendi kapanan
      bir oturum (`completion_type = 2`) "geri alındı" diye anlatılıyordu.
    - Codex'in 15. turu (13 bulgu) yine yalnız düzeltmelere baktı: cevabı kaybolan Save'in bakılan birkaç satırını başka bir
      oturum silmişse ötekiler iki kez yazılıyordu (artık "yazılmadı" demeden önce bütün yeni satırlar aranır); **okunurken**
      değişen bir CSV dosyasının yarısı eski, yarısı yeni yazılıyordu (`SteadyFile`); MySQL'de `USE`'dan sonra aynı metinli
      sorgu önceki veritabanının satırlarını gösteriyordu (hazırlanmış ifade saklanıyordu); Commit'e iki kez basınca ikincisi
      sonraki çalıştırmanın transaction'ını kapatabiliyordu; SQLite'ta `5` ile `'5'` bir anahtar listesinde birbirinin adını
      alıyordu. Yedisi trigger'ların anlatımıydı: `SELECT *` / `NEW.*` ile bütün satırı alan, tabloyu başka adla ya da `INTO`
      olmadan yazan, bir partition'ı kendi adıyla anan trigger'lar tanınmıyor, silinen bir **tablo** hiç sorulmuyor, başka
      oturumun tuttuğu bir tablo yüzünden ilgisiz bir değişiklik duruyordu (`core/src/trigger_text.rs`; `uses.rs` onunla küçüldü).
    - Codex'in 16. turu (9 bulgu: 3 P0, 6 P1) 15. turun düzeltmelerine baktı. Anahtarı bilinmeyen (varsayılanı olan bir sütun,
      anahtarı değiştiren bir trigger) bir yeni satır varken Save yine iki kez yazabiliyordu: öyle bir satır varsa artık
      "yazılmadı" denmez. SQLite'ta türü olan bir sütun, listede başka satırı gösterecek anahtarı sunuyordu
      (`TableTab.keepReachedRows`). Cevabı beklenen bir COMMIT durdurulamıyor, o sırada kapatılan sekme "geri alındı"
      diyebiliyordu. Dördü de **boşuna reddedilen** değişiklikti (bir sütunla aynı adlı tablo, `to_jsonb(NEW.*)`, SQLite'ın
      tanımadığı bir sanal tablo).
    - Codex'in 17. turu (5 bulgu: 3 P0, 2 P1) yalnız 16. turun düzeltmelerine baktı: anahtarında durum sütunu olan bir
      kuyrukta iş, cevap beklenirken başka oturumca alınırsa iki kez yazılıyordu (artık sunucunun verdiği numarayla da aranır);
      bir sekme COMMIT beklerken pencerenin sorusu öteki sekmelerin kaybını söylemiyordu; çalışan bir betik transaction'ı
      kendisi bitirdiği hâlde kapanan sekme "geri alındı" diyebiliyordu; SQLite'ta sayı sütunu, `'05'` anahtarlı satır
      seçilince `'5'`inkini kaydediyordu. Sonuncusu için pencere kontrolü artık listenin sunduğu **her** anahtarı kaydedip hangi
      satırı bulduğunu SQLite'a sorar (önceki sayfada 2022 öneriden 152'si başka satıra gidiyordu, şimdi hiçbiri).
      Beşincisi `date(...)` adlı işlevin aynı adlı sütun sanılmasıydı; hakem bunu üç motorda 19 boşuna redde çıkardı.
    - Codex'in 18. turu (6 bulgu: 3 P0, 3 P1), 17. turun düzeltmelerine bakan en dar tur: otomatik numaraya elle `0` yazılmış
      bir iş yine iki kez yazılabiliyordu (sunucu 0'ı ve eksi numarayı geri söylemez: artık yazılan numara da aranır);
      transaction'ı kendisi açan bir betik çalışırken sekme ya da pencere **sorulmadan** kapanıyor, yarıda kalan iş geri
      alınıyordu (çalışan her sorgu artık sorulur, yalnız okuyan bağlantıda sorulmaz); cevabı kaybolmuş bir Save için pencere
      "kaydedilmedi" diyordu; `INTERVAL '1 hour' * NEW.hour` gibi bir trigger'ın sütunu birim sanılıyordu. Hakeme sorunca
      Codex'in görmediği bir tanesi daha çıktı: `EXTRACT(MONTH FROM date)`, `TRIM(... FROM day)` ve `IS DISTINCT FROM`'un
      FROM'u tablo listesi sanılıyordu. SQLite'ta `ANY` ve `COLLATE RTRIM` sütunlarında anahtar listesi yine yanlıştı. Tür
      kuralları sayfada üç tur üst üste eksik çıktığı için kaldırıldı: satıra ulaşılıp ulaşılamadığını artık **SQLite'ın
      kendisi** söyler (`core/src/sqlite_reach.rs`; 182 tür çiftinde iki yönde de denendi).
    - 19. tur Claude'un (Codex'siz, Buğra'nın kararı): kodu okumak yerine uygulamanın **söylediğini veritabanında olanla**
      karşılaştıran denemeler. 4 bulgu, üçü 0.4.4'te de var ve 18 Codex turu görmemişti: SQLite'ta **Stop küçük deyimlerden
      oluşan bir betiği durdurmuyordu** (işarete 1000 adımda bir bakılıyor, bir INSERT ondan kısa; 30 denemenin 30'unda sonuna
      kadar yazdı); PostgreSQL'de kapanan bağlantı tek bir iptal gönderiyordu, iki deyim arasına düşerse betik sonuna kadar
      yazıyordu; **pencere kapanınca hiçbir bağlantı kapatılmıyordu**, sunucu da çalışan UPDATE'i bitirip kaydediyordu (60
      satırın 60'ı), soru ise "geri alınır" diyordu. Dördüncüsü 18. turun düzeltmesinden: `COLLATE LOCALIZED` sütunlu bir
      anahtarın listesi (Android'in dosyaları) açılmıyordu. Temiz çıkanlar: anahtar listesi 2000 rastgele tür çiftinde (36.000
      değer), durdurulan 1200 betikte söylenen sayı = yazılan, salt okunur bağlantıda 112 yol, 300 tohumluk SQL sekmesi.
    - 20. tur Codex'in (gpt-6.3-astra xhigh, 2026-12-15, Buğra: "Astra 6.3'e ver ... sen düzelt"; kapsam `566d5b9..8d87123`:
      18. ve 19. turların düzeltmeleri ve snap'in tek uygulama eklentisiz çalışması). 9 bulgu (6 P0, 3 P1); dokuzu da burada
      önce kırmızı bir testle gösterildi, sonra düzeltildi. Yedisi önceki düzeltmelerden çıktı, beşi 19. turunkilerden:
      "Daha sonra" 11'in dediği oldu. Tur, OpenAI'nin siber filtresine takılıp sonda kesildi; rapor bulgular doğrulandıkça
      yazıldığı için tamamdı, yalnız son ayıklaması yapılmadı. Rapor: `hata-rapor-codex.md`.
      - Durdurma tek başına değilken: kapanan bir bağlantıda iptaller sırayla gidiyordu, ilk iptal bir kilidi bırakınca
        onu bekleyen ikinci betik DELETE ve COMMIT'e geçiyordu (PostgreSQL, MySQL: artık hepsi ilk iptalden önce
        durduruldu sayılır, `Running::stop_all`, iptaller birlikte gider); SQLite'ta dosyası başka bir programca
        tutulurken açılan sekmenin betiği durdurulamıyordu (artık dosya açılmadan önce izlenir); MySQL'de uygulamanın
        sonundaki KILL yavaş sayfalarla dolu havuzda bekliyor, üç saniye bitince UPDATE kaydediliyordu (60 satırın 60'ı;
        KILL'in artık havuz dışında kendi bağlantısı var). `core/tests/stops.rs`.
      - Snap'te iki uygulama: ayar dosyalarının kilidi tek sürecindi, aynı anda yazan iki uygulamadan birinin kaydı
        kayboluyordu (80 bağlantıdan 44'ü kaldı; artık dosya başına uygulamalar arası kilit, `lock_file`,
        `preferences.json` da); aynı bağlantı iki pencerede açıkken birinin SQL taslağını ötekinin sekme listesi
        siliyordu (`SEEN_TABS`: iki pencerenin sekmeleri de kalır).
      - SQL sekmesi: önceki bir çalıştırmanın açtığı transaction'da çalışan sorgu durdurulunca transaction da geri
        alınıyordu, sorular yalnız sorgudan söz ediyordu.
      - Cevabı kaybolan Save'in sonucunu artık hiçbir şey söyleyemeyince hata düz bir hataydı: sayfa şüpheyi bitiriyor,
        kapanış sorusu "kaydedilmedi" diyor, sonraki Save yeni satırı ikinci kez yazıyordu (artık o da `SAVE_IN_DOUBT`).
      - SQLite'ta başka bir uygulamanın collation'ı yazılmış rowid anahtarının (`INTEGER PRIMARY KEY COLLATE LOCALIZED`)
        listesi açılmıyordu; MySQL'de `INTERVAL hour HOUR_MINUTE` gibi iki parçalı bir birimin önündeki sütun birim
        sanılıyordu (hakemde LOST: silme ve ad değiştirme geçiyordu).
      - Bilinen sınırlar: MySQL'de bir Stop artık bir giriş kadar sürer (yeni bir bağlantı), bağlantının ayarındaki
        veritabanı silinmişse iptal açılamaz; SQLite kilitli bir dosyayı beklerken (en çok 5 s) kesilemez, bağlantının
        kapanması onu bekler (uygulamanın sonunda üç saniye önce biter, süreç de onunla gider).
    - 21. tur Codex'in (aynı gün, yalnız 20. turun düzeltmeleri, `8d87123..deac503`; ilk denemesi siber filtreye takıldı:
      testlerin bağlantı kesen yardımcısı `core/tests/common/cable.rs` istemden çıkarılınca geçti). 4 bulgu (3 P0, 1 P1), dördü
      de önce kırmızı testle gösterilip düzeltildi; dördü de 20. turun düzeltmelerinin açığıydı:
      - SQLite: durdurma işaretine "her satır" sorusundan (EXPLAIN QUERY PLAN) önce bakılıyordu; o soru kilitli dosyayı
        beklerken gelen Stop'tan sonra DELETE çalışıyordu (SQLite bir kesmeyi sonraki deyim başlarken siler). İşarete artık
        deyimden hemen önce bir kez daha bakılır.
      - PostgreSQL / MySQL: kilit bekleyen, sunucuya gitmiş bir DELETE, kilidi tutanın iptali önce ulaşınca kendi iptalinden
        önce kaydediliyordu (iptallerin birlikte gitmesi yetmedi). Kapanış artık sunucuya kimin kimi beklediğini sorar
        (`pg_blocking_pids`; MySQL `sys.innodb_lock_waits`, `sys.schema_table_lock_waits`) ve kilidi tutanı, onu bekleyenler
        bittikten sonra iptal eder (`Running::cancel_all`).
      - Snap: aynı metinli iki SQL sekmesi tek sekme sayılıyordu, bir pencerenin kopyası ötekinin taslağını siliyordu. Her
        sekmenin artık kalıcı bir kimliği var (sayfa ilk yazışta yapar; 0.4.5'in kimliksiz dosyası da okunur). Yanında:
        pencere ya da bağlantı kapanırken sekmeler değişiklik olmasa da yazılır (öteki pencerenin kapattığı, bu pencerenin
        gösterdiği sekme kalsın).
      - SQL sekmesi: 20. turun sorusu, çalışan sorgunun içinde olduğu transaction'ı kesin açık sayıyordu; MySQL'de `CREATE
        TABLE ... AS SELECT` onu kendisi kaydetmişti. Soru artık "sorgu bitirmediyse geri alınır" der, başlık yalnız bilinen
        transaction'ları sayar.
      - Bilinen sınırlar: MySQL'de kimin kimi beklediğini okumak `sys` şemasını (MariaDB'de `information_schema`'nın
        `INNODB_LOCK_WAITS`'ini; MariaDB 10.11'de `sys` söylemiyordu, `servers.yml` yakaladı, eklendi) ve onu okuma hakkını
        ister (PROCESS; çoğu zaman yalnız yönetici); yoksa iptaller eskisi gibi birlikte gider ve yarış kalır. Uygulamanın iki ayrı bağlantısı arasındaki bekleme sıralanmaz; sorudan sonra başlayan bir bekleme
        görülmez. SQLite'ta işaretin son okunuşu ile deyimin başlaması arasına düşen bir Stop yine silinir (mikro saniyeler,
        gösterilemedi). Her PostgreSQL bağlantısı açılırken bir soru daha sorar (`pg_backend_pid`).
    - Altıncı yol: **rastgele durdurma** (`core/tests/random_stops/`, aynı gün, Buğra: "1A yap": turlar sürümden önceye kalsın,
      aradaki yeri bu test alsın). Rastgele bir betik (BEGIN, INSERT / UPDATE / DELETE, COMMIT, ROLLBACK, yavaş deyimler;
      bazen önceki bir çalıştırmanın açık bıraktığı transaction, bazen kilidini bekleyen ikinci bir sekme) rastgele bir anda
      biter: Stop, kapanan sekme, kapanan bağlantı, uygulamanın sonu. Her yeni bağlantı 0 – 20 ms geç gelir, iptaller her
      sırayla ulaşır; onsuz hiçbir yarış görülmedi. Uygulamanın dışından okunan tablo, cevapların söylediği olmalı. Her
      türde 300 tohum yaklaşık 2 dakika; `cargo test` her türde 6. Ailesini buluyor: 21. turun düzeltmesinden önceki kodda
      MySQL'de 300 tohumun 11'inde, PostgreSQL'de 17'sinde, 20. turunkinden önce türü başına yaklaşık 20'sinde kırmızı.
      İlk çalışmasında iki hata buldu, ikisi de düzeltildi: MySQL'de sekme kapanırken basılan Stop, sorgu durduğu hâlde
      "Unknown thread id" hatası gösteriyordu (KILL'in kendi bağlantısı kapanıştan sonra ulaşıyor; artık durdurulmuş
      sayılır); SQLite'ta açık transaction'daki bir yazmanın Stop'u bütün transaction'ı sessizce geri alıyordu (SQLite böyle
      yapar; artık cevap bunu söyler, `TAKEN_BACK_TEXT`). Şimdi 3 × 300 tohumda temiz.
    - 22. tur Codex'in (aynı gün, sürüm çıtasının ilk turu, "Riski" maddesiyle; kapsam `deac503..daec41c`'nin 8 düzeltmesi).
      1 P0, sonra siber filtreye takılıp kesildi (kapsamın ne kadarına baktığını yazamadı). Bulgu: başka bir bağlantıya
      geçerken sayfa sekmeleri tek tek kapatıyor, çalışan her sekme kendi Stop'unu hemen gönderiyordu; böylece sürücünün
      sıralı kapanışı devre dışı kalıyor, kilit bekleyen DELETE yazılıyordu (PostgreSQL 10/10, MySQL 3/10). Artık bağlantının
      tamamı kapanırken sekme Stop göndermez, sürücü hepsini sırasıyla durdurur (`c01f51c`; pencere kontrolü sayfanın
      Stop'larını sayar). Rastgele durdurma testi bunu göremezdi: sayfayı değil sürücüyü sınıyor. Çıta tutmadı (P0):
      23. tur bu düzeltmeye ve 22. turun bakamadığı kalanına bakar.
    - 23. tur: Codex'in siber filtresi iki kez başta kesti (proje belgelerini okurken); turu aynı istemle, düzeltmeleri
      yazmamış bağımsız bir Claude ajanı yaptı (Buğra: "1A yap"). Kapsamın kalanı temiz (bağlantı kapanışı, SQLite'ın notu,
      sekme kimlikleri, sorular); 1 P0: uzak bir MySQL sunucusunda (gidiş-dönüş 70 – 80 ms'den uzun) kapanışın "kim kimi
      bekliyor" sorusu (yeni bir giriş ve üç sorgu) 500 ms'ye sığmıyor, iptaller birlikte gidiyor, kilit bekleyen DELETE
      yazılıyordu (80 ms'de 20 denemenin 3'ü). Düzeltirken ikincisi: MySQL 8'de `sys.innodb_lock_waits` `INNODB_TRX`'i okur,
      InnoDB onu ancak 100 ms kimse okumazsa yeniler; başka biri okurken (bir izleme aracı, kapanan başka bir bağlantı)
      bekleme yakın sunucuda da görülmüyordu. Artık soru tek gidiş-dönüş: MySQL 8'de `performance_schema` (`data_lock_waits`,
      `metadata_locks`), MariaDB ve 5.7'de `information_schema.INNODB_LOCK_WAITS`; KILL bağlantıları soruyla aynı anda
      açılır; sınır 1,5 s (`32ad662`). Kapanış: MySQL yerelde 0,15 s, 80 ms'de 0,6 s, 200 ms'de 1,35 s. Bilinen sınırlar:
      MariaDB ve 5.7 yine o kopyayı okur (aynı anda okunursa bir bekleme kaçabilir); tek yönde 190 ms'den uzak sunucuda soru
      sığmaz, iptaller birlikte gider.
    - 24. tur Codex'in (bu kez filtreye takılmadan, kalıptan filtre cümlesi çıkarılınca; yalnız `32ad662`). 3 P0, hepsi MySQL'de:
      ikisi `32ad662`'nin gerilemesi. Yavaş girişte (bağlantı açmak yaklaşık 2 s: SSH tüneli, yavaş TLS) uygulama kapanırken
      tek sekmenin UPDATE'i bile durmuyordu (KILL'in girişi 1,5 s'de kesiliyordu; öncesinde 1,76 s'de duruyordu); bağlantı
      kotasının iki boş yeri kalmışken sorunun girişi yer bulamıyor, iptaller birlikte gidiyordu (24 denemenin 2'si). Düzeltme
      (`37c8d92`): tek çalışan sorgu düz Stop yolundan gider (soru yok, süre kesmesi yok); birkaçında her sorgu için bir giriş
      aynı anda açılır, soru ilk açılandan sorulur, KILL'ler kapanışın açık bağlantılarını paylaşır (tek boş yer sırayı korumaya
      yeter); `WAITS_ASK_LIMIT` yine 500 ms, MySQL'de yalnız sorunun cevabı için. Kapanış: yerelde 0,15 s, 80 ms'de 0,57 s, 2 s'lik
      girişte 2,15 s. Üçüncüsü önceden de vardı ve düzeltilmedi (bilinen sınır): açık bir transaction'ın arkasında bekleyen bir
      `RENAME TABLE`'ın verilmemiş EXCLUSIVE kilidi yüzünden bekleyen DELETE, kapanışta RENAME önce durursa yazılır (sıra
      yalnız verilmiş kilitleri görür).
      Değerlendirme: 21., 23. ve 24. turların hepsi aynı mekanizmada (kapanışta iptallerin sırası); her düzeltme yeni bir kenar
      açtı. Bu aile, aynı bağlantının iki sekmesi aynı satırda beklerken bağlantının kapanmasını ister; Buğra'ya daha sade bir
      yön soruldu.
    - Windows CI'ı (aynı gün): `557422c`'den sonra `tests.yml`'ın Windows işi 9 çalışmanın 6'sında, olmayan bir veritabanına
      bağlanma testinde düştü: runner'ın PostgreSQL'i reddettiği bağlantıyı hata okunmadan sıfırlıyordu (10054). winpc'de
      (PostgreSQL 18.7) 5'te 0. GitHub'da geçici dallarla: önceki commit 2'de 2 yeşil, `557422c` 2'de 1 kırmızı, bugünkü kod
      her yeni bağlantıdaki `SELECT pg_backend_pid()` olmadan 3'te 3 yeşil. Bağlantılar artık kendi `application_name`'leriyle
      bulunur, açılırken hiçbir şey sorulmaz (`24f7dca`); Windows yeşil. **Düzeltme (aynı gece):** bu sonuç yanlıştı; aynı test,
      bağlantı adları da kaldırılıp kod `557422c`'den önceki hâline dönünce de (`51badc5`) Windows'ta düştü. Denemelerdeki
      fark rastlantıydı. Neden runner'ın eski PostgreSQL'i: Windows'ta reddettiği bağlantıyı hata okunmadan kapatabiliyor.
      Etkisi yalnız mesaj (Windows'ta, olmayan bir veritabanı adında). Test Windows'ta bu sıfırlamayı da ret sayar. (Sıfırlanan bağlantıyı bir kez daha denemek işe
      yaramamıştı, geri alındı.) Aynı gün MariaDB 10.11'de iki bekleme testi birbirinin kapanışını bozuyordu (aynı anda iki
      kapanış, bilinen sınır): testler sunucuyu sırayla kullanır (`49725fb`). Uzak sunucu testi yine de 11.4'te düştü: MariaDB
      beklemeleri yalnız 100 ms'de bir yeniden yapılan kopyadan söylediği için uzaktaki bir MariaDB'de de bekleme kaçabilir
      (bilinen sınır); o test MariaDB'yi atlar, yakın sunucu testi MariaDB'de de koşar. Ardından yakın sunucu testi de 11.4'te
      düştü: satırlar korunmuştu ama kapanış 4,7 s sürdü, uygulamanın sonunun 3 s'inden uzun.
    - Karar (Buğra, aynı gün: "1A yap"): kapanışta iptallerin sırası yalnız sunucunun bekleyenleri olduğu gibi söylediği yerde:
      PostgreSQL (`pg_blocking_pids`) ve MySQL 8 (`performance_schema`). MariaDB ve MySQL 5.7'de iptaller 21. turdan önceki
      gibi hemen ve birlikte gider (`information_schema.INNODB_LOCK_WAITS` sorusu kalktı). Bilinen sınır: orada aynı
      bağlantının iki sekmesi aynı satırda beklerken bağlantı kapanırsa bekleyen deyim yazılabilir. Testler bu aileyi
      MariaDB'de denemez, rastgele durdurma orada sıranın sözünü aramaz (cevabın doğruluğunu yine arar).
    - 25. tur Codex'in (`37c8d92`, `24f7dca`, `23883e7`): 2 P0, ikisi de MySQL 8'de `37c8d92`'nin gerilemesi: "kim kimi
      bekliyor" sorusunun cevabı 500 ms'yi aşınca iptaller tek bağlantıdan, sırasız gidiyor, kilit bekleyen DELETE yazılıyordu
      (5'te 4; öncesinde 0); tek boş bağlantı yerinde, birbirini beklemeyen iki UPDATE'ten biri hiç durdurulmuyordu. Aynı gün
      `4af8d98`'de CI'ın altı işi de ilk kez yeşil.
    - Karar (Buğra, aynı gün: "1A yap"): MySQL 8'in sırası 23., 24. ve 25. turların her birinde bir gerileme verdi; koruduğu durum
      nadir. Kapanışta iptallerin sırası yalnız PostgreSQL'de kalır (sorusu açık bir havuz bağlantısından, iptalleri giriş
      istemez). MySQL 8, 5.7 ve MariaDB'de iptaller hemen ve birlikte, her biri kendi girişiyle gider (21. turdan önceki sade
      yol; `stop_all`, havuz dışındaki KILL ve 1094 kalır). Bilinen sınırlar: MySQL ve MariaDB'de aynı bağlantının iki sekmesi
      aynı satırda beklerken bağlantı kapanırsa bekleyen deyim yazılabilir; bağlantı kotası dolu bir sunucuda bir iptal
      bağlantı bulamayabilir.
    - 26. tur Codex'in (yalnız `bd1556f`): 1 P0, kaldırmanın gerilemesi: her KILL kendi girişini bekliyordu, bir giriş öbüründen
      çok yavaş açılınca (50 ms'ye karşı 1,2 – 3,6 s) o sorgu durmadan sürüyordu (bir DELETE yazıldı; uygulamanın sonunda bir
      UPDATE çıkıştan sonra yazıldı). Düzeltme (`6287e46`): kapanışın KILL'leri ortak bir kuyruk; açılan her bağlantı gönderilmemiş
      bir sonrakini alır, biri gönderilir gönderilmez öbürü; başarısız bir girişin KILL'i başkasına kalır; sıra yok. Tek boş
      bağlantı yerinde o bağlantı hepsini sırayla gönderir. Bir giriş 2 s geç kalınca kapanış 0,22 s. Ayrıca görüldü, önceden
      de vardı: gecikmeli bir Stop, aynı sekmede hemen başlatılan yeni betiğin ilk deyimini kesebiliyor (sayfa Stop'un cevabını
      beklemeden yeni sorguyu başlatıyor).
    - 27. tur Codex'in (yalnız `6287e46`): 1 P0, kuyruğun kendisinde: bir KILL'in bağlantısı gönderim sırasında kopunca iş kuyruğa
      dönüyordu, ama öbür bağlantı kuyruğu boş görüp çıkmıştı; dönen KILL gönderilmiyor, bir UPDATE yazılıyordu (3'te 3).
      Düzeltme (`b1292bc`): kuyruk yolda olan KILL'leri de sayar, bağlantı ancak bekleyen ve yolda olan iş kalmayınca çıkar; 1 s'de
      cevap almayan ya da bağlantısı kopan KILL başkasına kalır; kopan bağlantı bir kez daha giriş yapar; bitmiş bir sorguya KILL
      yeniden gitmez.
    - Karar (Buğra, aynı gün, "1A yap", sorusu: "bu sorunlar veri kaybettirir mi, özellik azaltarak kurtulabilir miyiz?"):
      21 – 27. turların kapanış ailesi, sunucuya gitmiş bir deyimin "durdur" denince yine de bitmesiydi: başka veri bozulmuyor,
      kişinin kendi çalıştırdığı deyim tamamlanıyordu. Bunu hiçbir araç tam garanti edemez (DBeaver, TablePlus, mysql istemcisi
      de vermez); garanti etmeye çalışan düzenek (iptal sırası, KILL kuyruğu, yeniden deneme, sunucuya "kim kimi bekliyor"
      sorusu) her turda yeni bir kenar verdi. Söz kaldırıldı (`ee28dc9`, yaklaşık 750 satır kod ve test gitti): kapanış önce
      hepsini durduruldu sayar (`stop_all`, hiçbir betik sonraki deyimini göndermez), sonra hepsini hemen iptal eder (MySQL'de
      havuz dışından, 1094 kuralıyla); sıra ve yeniden deneme yok. Sayfanın soruları dürüst (`28819f2`): "sunucunun başlamış
      olduğu bir deyim yine de bitip kaydedilebilir; ne yaptığını görmek için önce Stop'a basıp cevabını bekleyin". Bilinen
      sınır: aynı satırda bekleyen iki sekme, yavaş ya da kopan bir giriş, dolu bir bağlantı kotası, bir deyimin kapanıştan
      sonra bitmesine yol açabilir. Bugünün düzeltmelerinden bu aileye ait olmayanlar kaldı.
    - 28. tur Codex'in (sökme `ee28dc9` ve sorular `28819f2`): 3 P0, 2 P1; P0'ların üçü de tutulan sözü ("durdurulan betik
      sonraki deyimini göndermez") bozuyordu ve sökmeden önce de vardı: PostgreSQL transaction'ın durumunu sorarken gelen
      Stop'tan sonra COMMIT gönderiyordu; MySQL ilk deyimden önce `sql_mode`'u sorarken gelen Stop'tan sonra ilk UPDATE'i
      gönderiyordu; iki sunucuda da hazırlanan bir deyim, hazırlık sırasında gelen Stop'tan sonra çalıştırılıyordu. Düzeltme
      (`41351ce`): durdurma işaretine sürücünün gönderdiği her deyimden hemen önce bakılır (ilk deyim, hazırlanmış deyim,
      sürücünün kendi COMMIT'i dahil). P1: kapanışta cevabı yolda kalan bir KILL bağlantı değişimini bekletiyordu (KILL'in
      cevabı artık en çok 1 s beklenir, `KILL_ANSWER_LIMIT`; Stop düğmesi de); transaction'daki sekmenin sorusu eski kesin dili
      kullanıyordu (`fbe0ab7`).
    - 29. tur Codex'in (`41351ce`, `fbe0ab7`): 1 P0, `41351ce`'nin gerilemesi: KILL'in 1 s'lik cevap sınırı Stop düğmesine de
      uygulanmıştı; büyük bir UPDATE daha gönderilirken basılan Stop'un ilk KILL'i boşa gidip cevabı 1 s'den geç gelince ikinci
      KILL gitmiyor, UPDATE yazılıyordu. Düzeltme (`2d80618`): Stop yolu cevabı bekler ve sorgu sürdükçe yeniden gönderir,
      toplam 3 s (`STOP_LIMIT`); kapanış 1 s'lik sınırını korur.
    - 30. tur Codex'in (yalnız `2d80618`): 1 P0, onun gerilemesi: Stop'un yeniden gönderdiği geç bir KILL, aynı sekmede hemen
      başlatılan yeni betiğin bir deyimini kesiyordu (stoktan 5 düşen UPDATE yazıldı, öbür depoya 5 ekleyen kesildi). MySQL'in
      `KILL QUERY`'si belirli bir deyimi değil, bağlantıda o an çalışanı durdurur: yeniden göndermek bir sonraki betiği,
      göndermemek (29. tur) sunucuya daha giden büyük bir deyimi kaçırır. Karar (Buğra, aynı gece: "Yeniden göndermeyi
      kaldır"): `2d80618` geri alındı; Stop KILL'in cevabını en çok 1 s bekler, gelmezse yeniden göndermez. Bilinen sınır: çok
      yavaş bir ağda (KILL'in cevabı 1 s'den geç), Stop'a sunucuya daha gönderilen büyük bir deyim sırasında basılırsa deyim
      yine de çalışabilir; bu "başlamış bir deyim yine de bitebilir" sınırının aynı ailesidir, başka bir betiğe dokunmaz.
      Çıta: 29. turun tek P0'ı artık bilinen sınır, 30. turun P0'ı geri alınan kodda; çıtanın tur maddesi tuttu.
    - 31. tur (2026-12-23, v0.4.7'den önce; `v0.4.6..a4af52f`): bağımsız bir Claude ajanı aynı istemle yaptı, çünkü Codex
      "The 'gpt-6.3-astra' model is not supported when using Codex with a ChatGPT account" dedi. P0 yok, 1 P1: basılı tutulan
      ⌘↵, kısa bir sorguyu tuşun her tekrarında yeniden çalıştırıyordu (700 ms'de bir UPDATE 6 kez); v0.4.6'da da vardı.
      Düzeltme `aaa181f`. Aynı gün iki test boşluğu: MariaDB'nin kendi ayrılmış kelimeleri (`f7364f2`; sunucu hakem oldu) ve
      Windows'un MySQL'i tablo adlarını küçük harfle saklar, `random_database` orada büyük harfli adlarda düşüyordu (`cfc7e1e`;
      200 tohumun 23'ü, uygulama değil test).
    - Bu yüzden beşinci yol: **sunucu hakem** (`core/tests/trigger_judge.rs`). 113 trigger, her biri yapının her
      değişikliğiyle karşılaşır; uygulama "olur" dediyse trigger aynı şeyi yazmalı, "olmaz" dediyse değişiklik
      uygulamanın dışından yapılır ve trigger gerçekten bozulmalı. İlk çalışmada, 16. turdan sonra bile, 13 sessiz
      bozulma (JSON'dan adıyla okunan sütun; SQLite'ta silinen sütunun yerine geçen aynı adlı dış sütun) ve 51 boşuna
      ret buldu. Şimdi 8721 kararda üç motorla aynı şeyi söylüyor; metinden bilinemeyen üç yerde bilerek çekingen
      (`CAREFUL`). Eski sunuculardaki ilk çalışmasında MariaDB 10.11'in kendi hatasını da gösterdi: bir kez çalışan
      trigger `SELECT *`'ın sütunlarını adlarıyla saklıyor, sütunun adı değişince o trigger'ın tablosuna hiçbir satır
      yazılamıyordu. 11.2'den eski MariaDB'de bu ad değişikliği reddedilir. (10.11 bir trigger'da, okuduğu tablonun
      yapısı değişince kendisi de çöküyor; hakem onu orada atlar.)
    - Bilinen sınırlar: cevabı kaybolan Save'in yazdığı yeni satırların **hepsini**, bağlantı yokken, başka bir oturum
      sildiyse (ya da anahtarlarını, sunucunun verdiği numara dışında, değiştirdiyse) "yazılmadı"dan ayırt edilemez.
      Bir trigger'ın çağırdığı prosedürün ya da fonksiyonun içi okunmaz. Saatlerin geri alındığı gecenin iki kez
      yaşanan saatindeki bir `TIMESTAMP`, bir **sorgunun** SQL dosyasına yazılmaz (hata söylenir; tablonun kendi dışa
      aktarması ya da CSV yazar).

    Üçüncü yol **rastgele veritabanı testi** (`core/tests/random_database/`): her tür sütun, anahtar, indeks, view ve trigger'la
    rastgele bir veritabanı kurar; dosyaya yazıp geri alır, hücre kaydeder, yapıyı değiştirir; başka hiçbir şeyin
    değişmediğini uygulamanın dışından okuyarak denetler. 14. turdan sonra bir soru daha sorar (`alive.rs`): önce yazılabilen
    satır, değişiklikten sonra da yazılabiliyor mu? Trigger'ları artık sütunları adıyla anar (`triggers.rs`). Bu ilk çalışmada üç
    hata buldu: MySQL trigger'ın metnini `information_schema`'da bozuk veriyor (`'it''s'` yerine `'it's'`), sonrasındaki adlar
    okunmuyordu (artık `SHOW CREATE TRIGGER`); satırları sütun adı vermeden yazan bir trigger'ın tablosuna sütun eklemek onu
    bozuyordu; SQLite, bir trigger'ın doldurduğu sütunu sessizce siliyordu. 15. turdan sonra tablo da siler ve 15. turun
    trigger biçimlerini kendisi kurar (`copy_of`). Bilinen sınır: MySQL, içinde 6 basamaktan uzun bir `FLOAT`
    varsayılanı olan tabloyu her `ALTER TABLE`'da kendisi 6 basamağa indirir (uygulamadan bağımsız).

    Dördüncü yol **rastgele SQL sekmesi** (`core/tests/random_session/`): rastgele betikler hem sekmede hem sunucunun kendi
    kitaplığında çalışır; sonuçlar, dışarıdan görünen satırlar ve "transaction açık mı" aynı olmalıdır. 12 000 betikte fark yok.

## Daha sonra

1. **İmzalama**: uygulama imzasız; macOS'ta Developer ID + notarization (Apple Developer, yıllık ücret), Windows'ta
   kod imzalama sertifikası. İmzasız sürümde kullanıcı bir kez "yine de aç" der (README'de yazıyor).
2. **SSH agent** (bitti: "Sıradaki işler" 2): anahtar dosyasının ve şifrenin yanına üçüncü yol, ssh-agent'ın
   anahtarları (macOS / Linux soketi, Windows'ta OpenSSH agent ya da Pageant).
3. **Başka veritabanları** (SQLite ve PostgreSQL bitti, 2026-12-07: "Sıradaki işler" 3, 4): PostgreSQL ve SQLite ilk adaylar
   (`docs/api.md` "Another kind of database"); ölçüldü: uygulamayı SQLite yaklaşık 1 MB, PostgreSQL yaklaşık 0.3 MB
   büyütür.
4. **Web sürümü** (şimdilik yok: Buğra, 2026-12-07, "belki sonra"): aynı core üstünde bir web sunucusu (axum);
   şifreler, oturum ve erişim kararları o sürümün işi (`docs/api.md` "A web version").

5 - 8, OzdenUI ve Tauri şablonu üzerine değerlendirmeden (2026-12-06; v0.1 - v0.3: 41 commit, ~13 saat; Rust 8.700
satır, sayfa 4.700; uygulama için kitte yalnız 3 değişiklik gerekti; emeğin çoğu Rust'a ve veri güvenliğine gitti):

5. **Farklar sitede ve README'de** (bitti, 2026-12-07; Buğra'nın kararı, yukarıda): Ozden DB'nin iki gerçek farkı ilk
   bakışta görünmeli:
   - **küçüklük**: 3-5 MB'lık bir indirme, macOS'ta kurulu uygulama 7.4 MB;
   - **veriyi koruyan varsayılanlar**: Save tek transaction'da ve katı `sql_mode`'da, başka bir oturumun değiştirdiği
     hücrenin üzerine yazılmaz, SQL sekmesi kendi oturumunda ve `sql_safe_updates` ile çalışır, açık bir transaction
     kapatmadan önce sorulur, SSH sunucusunun anahtarı denetlenir.

   Bugün ikisi de yazıyor ama arkada kalıyor: README'nin ilk cümlesi ve sitenin hero'su "nothing more" diyor; site
   boyutu yalnız küçük meta satırında söylüyor, "Your data comes first" bölümü aşağıda; README'de "Your data" "What it
   does"tan sonra. Yapılacak: ilk cümle bu iki farkı söylesin; hero'nun altında ve README'de "What it does"tan önce
   3-4 maddelik kısa bir "Neden Ozden DB". Site js-components `__projects/webpage-ozden-db/js/texts.js` (İngilizce ve
   Türkçe), README bu depoda.

   Yapıldı (2026-12-07): README'nin ve hero'nun ilk cümlesi "3-5 MB'lık bir indirme, verinizi koruyan
   varsayılanlarla" diyor ("nothing more" kalktı); README'de "What it does"tan önce "Why Ozden DB" (küçük, Save ya
   hepsi ya hiçbiri, üzerine yazılmaz, önce sorulur), sitede hero'nun düğmeleri ile demo arasında aynı dört madde (EN,
   TR; 390 px'te kesik yok). Sitenin meta satırından boyut çıktı (ilk cümlede), JSON-LD açıklaması ve `<noscript>` aynı
   cümleyle, bağlantı önizlemesi (`og-image.jpg`) yeniden. Site yayında (`gh-pages` `5cbe1eb`).
6. **Izgara** (bitti, 2026-12-07: "Sıradaki işler" 1): bir veritabanı editörünün en çok kullanılan yeri, günlük kullanımda
   eksiği ilk hissedilecek yer. Önce `ui/table-tab.js` ve DataTable'da olanı ve olmayanı listelemek. İlk bakışta eksik görünenler (liste
   doğrular): sütun genişliğini sürükleyerek değiştirmek, birden çok satır seçip kopyalamak (TSV: bir tabloya
   yapıştırılır; DataTable bugün tek satır seçiyor), hücreler arasında klavyeyle gezmek. Eksikler kite eklenir
   (js-components `comp/data-table.js`, davranış testleriyle), sonra `components.min.js` yenilenir: kiti kullanan diğer
   uygulamalar da kazanır.
7. **Bileşenlerin kısa API özeti** (bitti, 2026-12-07): basic.js ve OzdenUI modelin eğitiminde yok; bu depodaki bir oturum, bir
   bileşeni kullanmadan önce js-components'taki başlığını okuyor. `_make-standalone.sh` (js-components) kopyayla
   birlikte kullanılan bileşenlerin parametre ve setter özetini de yazsın (`ui/comp/API.md`; create-basicjs başlangıç
   projesinin `component-index.md`'si gibi): daha az okuma, uydurulan parametre riski daha düşük. İş js-components'ta.

   Yapıldı (2026-12-07): `_make-standalone.sh` (js-components `7bb29ce`) `comp/API.md`'yi kaynaklardan, tarayıcısız
   yazar: her parametre varsayılanı ve satırının notuyla, nesnenin fonksiyonları, stil paketleri, başlığın andığı
   bileşen fonksiyonları (`Dialog.confirm`...). Buradaki `ui/comp/API.md` 17 bileşen, 587 satır; `components.min.js`
   aynı kaldı (o an js-components'ta başka bir oturumun yarım değişiklikleri vardı: API.md, kopyanın yapıldığı
   commit'in kaynaklarından üretildi ve kopya bayt bayt aynı çıktı). CLAUDE.md: bir bileşenden önce API.md'deki
   bölümü okunur. `--no-api` siteler için (sitenin `make-site.sh`'ı ve demo kopyası onu almaz).
8. **Derslerin Tauri şablonuna taşınması** (bitti, 2026-12-07): js-components `04-templates/tauri-starter` Ozden DB'nin şu
   derslerini bilmiyor:
   - `[profile.dev.package."*"] debug = false` (`target/` 12.7 GB'tan 2.2 GB'a indi);
   - `.deb`'i temiz bir Ubuntu'da kurup başlatan `try-deb.yml`;
   - şifre deposunun Linux'ta kendi iş parçacığında kullanılması (zbus: async bir komutun içinden çöküyordu).

   Bir sonraki uygulama bunları baştan yaşamaz. Şablonun yayımlanan kopyası (`bug7a/ozdenui-tauri-template`) Buğra
   deyince güncellenir.

   Yapıldı (2026-12-07, js-components `ea42ae1`): şablonun `Cargo.toml`'unda `[profile.dev.package."*"]` (temiz bir dev
   + sürüm derlemesiyle `target/` 3,2 GB'tan 1,8 GB'a, Apple M1), `.github/workflows/try-deb.yml` (bu deponunkinin
   aynısı), şifre deposunun Linux'taki dersi handbook 11'de ve AGENTS.md'de (şablonda `keyring` yok: kod değil, not).
   Handbook iki dilde, README, sitenin handbook kopyası. Yayımlanan kopya değişmedi.
9. **Bütün veritabanını tek `.sql` dosyasına dışa aktarmak** (sıraya alındı: "Sıradaki işler (2026-12-12)" 19; /kalitekontrol 3B, Buğra: "daha sonra"): ağaçta
   veritabanının (PostgreSQL'de şemanın) menüsünde. Tablolar yabancı anahtarların sırasıyla (döngüde önce tablolar,
   sonra `ALTER TABLE ... ADD FOREIGN KEY`), sonra view'lar ve trigger'lar; satırlar tablo tablo, her biri bugünkü
   dışa aktarma gibi akarak. Üç sürücüde ayrı iş: MySQL `SHOW CREATE` (view, trigger, routine), PostgreSQL katalogdan
   (sequence'lar, türler), SQLite `sqlite_master`. Benzerlerinde var: Sequel Ace, HeidiSQL, TablePlus, DBeaver,
   DataGrip. Yedek almanın asıl yolu bu olur; bugün tablo tablo yapılıyor.
10. **Microsoft Store rozeti** (Buğra, 2026-12-08: "Öneri 1 yapmak üzere plan'a ekle"): uygulama Store'da yayınlanınca
    (sertifikadan sonra; Store ID 9PLJ5MVM6JXT) README'nin indirme satırına ve sitenin indirme bölümüne Microsoft'un
    resmî "Get it from Microsoft" rozeti, bağlantısı `https://apps.microsoft.com/detail/9PLJ5MVM6JXT`. Rozetin
    kurallarına uyulur (Microsoft'un verdiği görsel, değiştirilmeden). Sitede Windows kartının yanında üçüncü yol: Store
    (kendiliğinden güncellenir, imza uyarısı yok); README'de "Download" yanında. Site js-components
    `__projects/webpage-ozden-db/` (`js/texts.js` EN ve TR), README bu depoda. Yayınlandığını Buğra haber verir.
11. **Bir sonraki inceleme turu** (2026-12-23'ten beri bağımsız bir Claude ajanı yapar, Codex değil: Buğra, "3A yap"; Buğra, 2026-12-13: "artık codex kullanma ... plan.md'ye ekle, daha sonra çalıştırırız").
    Buğra söylemeden çalıştırılmaz. 20. tur yapıldı (2026-12-15, 9 bulgu: "Veri kaybettiren hatalar"); Buğra'nın kararı
    ("1A yap"): 21. tur yalnız onun düzeltmelerine bakar (yapıldı, aynı gün: 4 bulgu), sonra rastgele bir durdurma /
    kapatma testi kurulur ve turlar yalnız sürümden önceye kalır. Neden yine de gerekli: düzeltmeleri yazan ve deneyen aynı göz, kendi varsayımını ikinci
    kez de doğru sanır; 14 – 18. turların her biri bir öncekinin düzeltmelerinde, testler yeşilken, yeni hata buldu (13, 13,
    9, 5, 6). Kendi denemelerim de Codex'in görmediğini buldu (`EXTRACT(... FROM date)`), biri ötekinin yerini tutmaz.
    - Kapsam: `566d5b9` sonrasındaki commit'ler (18. turun düzeltmeleri ve ondan sonrakiler), her biri için iki soru:
      düzeltme tam mı, sıradan bir kullanımı bozdu mu? Güvenlik incelemesi kapsam dışı (OpenAI'nin siber filtresi).
    - Nasıl (Codex'le olan yolu; ajanınki `checks/codex-round.md`'de): reponun uzak bağlantısı olmayan bir kopyasında, boşaltılmış bir `hata-rapor-codex.md` ile, yalnız inceleme;
      `codex exec --ignore-user-config -m gpt-6.3-astra`, `model_reasoning_effort="xhigh"`, ağ yalnız 127.0.0.1 (test
      sunucuları 3307 ve 5433), yaklaşık 40 dakika. Her bulgu önce burada kırmızı bir testle gösterilir, sonra düzeltilir.
      İstemin kalıbı ve komut: `checks/codex-round.md`. Raporda her bulgunun bir **Riski** maddesi de var (2026-12-15,
      Buğra: "öneri 1 yap"): önerilen düzeltme neyi bozabilir, neyin ayrıca denenmesi gerekir. Neden: 20. turun
      önerilerinin 8'i aynen uygulandı; yeni bir hata önerinin kendisinden değil, öngörmediği yan etkiden çıkıyor (Ex: KILL'in
      kendi bağlantısı bir Stop'u bir giriş kadar uzattı, ayarındaki veritabanı silinmişse iptal açılamaz).
